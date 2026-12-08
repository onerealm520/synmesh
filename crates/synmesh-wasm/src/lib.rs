use synmesh_core::{run_400_hole_plate_bench, run_coplanar_fuzz_800, EvalReport, Scene};
use synmesh_export::{
    export_3mf, export_glb, export_obj, export_stl, export_svg_blueprint, render_named_view_png,
};
use synmesh_lang::{eval_script, COMPACT_SPEC, GBNF_GRAMMAR};
use serde_json::{json, Map as JsonMap, Value as JsonValue};
use std::alloc::{alloc, dealloc, Layout};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

const MAX_HISTORY: usize = 32;
const MAX_CHECKPOINTS: usize = 64;

#[derive(Default)]
struct WasmSession {
    history: Vec<(Rc<Scene>, EvalReport)>,
    checkpoints: HashMap<String, (Rc<Scene>, EvalReport)>,
    checkpoint_order: Vec<String>,
    revision: u64,
    last_rendered_rev: Option<u64>,
    last_exported_rev: Option<u64>,
}

impl WasmSession {
    fn sync_status_line(&self) -> Option<String> {
        let mut stale = Vec::new();
        if let Some(r) = self.last_rendered_rev
            && r < self.revision
        {
            stale.push(format!("render=r{}(stale)", r));
        }
        if let Some(e) = self.last_exported_rev
            && e < self.revision
        {
            stale.push(format!("export=r{}(stale)", e));
        }
        if stale.is_empty() {
            None
        } else {
            Some(format!("sync: rev=r{} {}", self.revision, stale.join(" ")))
        }
    }

    fn save_checkpoint(&mut self, name: &str, snap: (Rc<Scene>, EvalReport)) {
        if !self.checkpoints.contains_key(name) {
            self.checkpoint_order.push(name.to_string());
            if self.checkpoint_order.len() > MAX_CHECKPOINTS {
                let oldest = self.checkpoint_order.remove(0);
                self.checkpoints.remove(&oldest);
            }
        }
        self.checkpoints.insert(name.to_string(), snap);
    }
}

struct SessionStore {
    sessions: HashMap<u32, WasmSession>,
    next_id: u32,
}

impl SessionStore {
    fn new() -> Self {
        Self {
            sessions: HashMap::new(),
            next_id: 1,
        }
    }

    fn get_or_default(&mut self, sid: u32) -> &mut WasmSession {
        self.sessions.entry(sid).or_default()
    }
}

thread_local! {
    static STORE: RefCell<SessionStore> = RefCell::new(SessionStore::new());
    static LAST_OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static LAST_ERR: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn set_out(bytes: Vec<u8>) {
    LAST_OUT.with(|b| *b.borrow_mut() = bytes);
    LAST_ERR.with(|e| e.borrow_mut().clear());
}

fn set_err(msg: impl Into<String>) {
    LAST_ERR.with(|e| *e.borrow_mut() = msg.into().into_bytes());
}

/// Allocate `len` bytes in WASM linear memory for JS -> WASM strings/buffers.
#[unsafe(no_mangle)]
pub extern "C" fn synmesh_alloc(len: usize) -> *mut u8 {
    let size = len.max(1);
    let layout = Layout::from_size_align(size, 8).unwrap();
    unsafe { alloc(layout) }
}

/// Free previously allocated buffer.
///
/// # Safety
/// `ptr` must have been allocated by `synmesh_alloc` with the same `len`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn synmesh_dealloc(ptr: *mut u8, len: usize) {
    if ptr.is_null() {
        return;
    }
    let size = len.max(1);
    let layout = Layout::from_size_align(size, 8).unwrap();
    unsafe { dealloc(ptr, layout) }
}

#[unsafe(no_mangle)]
pub extern "C" fn synmesh_last_ptr() -> *const u8 {
    LAST_OUT.with(|b| b.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn synmesh_last_len() -> usize {
    LAST_OUT.with(|b| b.borrow().len())
}

#[unsafe(no_mangle)]
pub extern "C" fn synmesh_last_err_ptr() -> *const u8 {
    LAST_ERR.with(|e| e.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn synmesh_last_err_len() -> usize {
    LAST_ERR.with(|e| e.borrow().len())
}

unsafe fn read_utf8(ptr: *const u8, len: usize) -> Result<String, String> {
    if len == 0 || ptr.is_null() {
        return Ok(String::new());
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
    std::str::from_utf8(slice)
        .map(|s| s.to_string())
        .map_err(|e| format!("invalid utf-8: {}", e))
}

/// Create a new isolated modeling session ID (>= 1) inside the WASM module.
#[unsafe(no_mangle)]
pub extern "C" fn synmesh_session_new() -> u32 {
    STORE.with(|st| {
        let mut st = st.borrow_mut();
        let mut sid = st.next_id;
        if sid == 0 {
            sid = 1;
        }
        while st.sessions.contains_key(&sid) {
            sid = sid.wrapping_add(1).max(1);
        }
        st.next_id = sid.wrapping_add(1).max(1);
        st.sessions.insert(sid, WasmSession::default());
        sid
    })
}

/// Free a previously created modeling session. Returns 1 if removed, 0 otherwise.
#[unsafe(no_mangle)]
pub extern "C" fn synmesh_session_free(sid: u32) -> i32 {
    STORE.with(|st| i32::from(st.borrow_mut().sessions.remove(&sid).is_some()))
}

/// Evaluate SynMesh-Pipe source + optional JSON params string inside session `sid`.
/// Returns 1 on success (JSON metadata in LAST_OUT), 0 on error (message in LAST_ERR).
///
/// # Safety
/// `src_ptr`/`src_len` and `params_ptr`/`params_len` must point to valid UTF-8 byte ranges.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn synmesh_eval_session(
    sid: u32,
    src_ptr: *const u8,
    src_len: usize,
    params_ptr: *const u8,
    params_len: usize,
    strict: u32,
) -> i32 {
    let src = match unsafe { read_utf8(src_ptr, src_len) } {
        Ok(s) => s,
        Err(e) => {
            set_err(e);
            return 0;
        }
    };
    let params_str = match unsafe { read_utf8(params_ptr, params_len) } {
        Ok(s) => s,
        Err(e) => {
            set_err(e);
            return 0;
        }
    };

    let overrides: Option<JsonMap<String, JsonValue>> = if params_str.trim().is_empty() {
        None
    } else {
        match serde_json::from_str::<JsonValue>(&params_str) {
            Ok(JsonValue::Object(m)) => Some(m),
            Ok(_) => {
                set_err("params must be a JSON object");
                return 0;
            }
            Err(e) => {
                set_err(format!("invalid params JSON: {}", e));
                return 0;
            }
        }
    };

    match eval_script(&src, overrides.as_ref(), strict != 0) {
        Ok(scene) => {
            let report = scene.eval_report(0.0);
            let lint_warn = scene.lint().warn_only_summary();
            let schema = scene.params_json_schema();
            let values = scene.resolved_params.clone();
            let summary = report.compact_summary();

            let (delta_summary, revision, sync_status) = STORE.with(|st| {
                let mut st = st.borrow_mut();
                let sess = st.get_or_default(sid);
                let prev = sess.history.last().map(|(_, r)| r);
                let delta = report.delta_summary(prev);
                sess.revision += 1;
                let rev = sess.revision;
                let sync = sess.sync_status_line();
                sess.history.push((Rc::new(scene), report.clone()));
                if sess.history.len() > MAX_HISTORY {
                    sess.history.remove(0);
                }
                (delta, rev, sync)
            });

            let payload = json!({
                "report": report,
                "summary": summary,
                "delta_summary": delta_summary,
                "lint_warn": lint_warn,
                "schema": schema,
                "values": values,
                "revision": revision,
                "sync_status": sync_status,
            });
            match serde_json::to_vec(&payload) {
                Ok(bytes) => {
                    set_out(bytes);
                    1
                }
                Err(e) => {
                    set_err(e.to_string());
                    0
                }
            }
        }
        Err(e) => {
            set_err(e);
            0
        }
    }
}

/// Evaluate SynMesh-Pipe source + optional JSON params string in default session 0.
///
/// # Safety
/// `src_ptr`/`src_len` and `params_ptr`/`params_len` must point to valid UTF-8 byte ranges.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn synmesh_eval(
    src_ptr: *const u8,
    src_len: usize,
    params_ptr: *const u8,
    params_len: usize,
    strict: u32,
) -> i32 {
    unsafe { synmesh_eval_session(0, src_ptr, src_len, params_ptr, params_len, strict) }
}

/// Export active evaluated Scene from session `sid` to "glb", "3mf", "stl", "obj", "svg", or "png".
/// Returns 1 on success (raw binary in LAST_OUT), 0 on error.
///
/// # Safety
/// `fmt_ptr`/`fmt_len` and `view_ptr`/`view_len` must point to valid UTF-8 byte ranges.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn synmesh_export_session(
    sid: u32,
    fmt_ptr: *const u8,
    fmt_len: usize,
    view_ptr: *const u8,
    view_len: usize,
    size: u32,
) -> i32 {
    let fmt = match unsafe { read_utf8(fmt_ptr, fmt_len) } {
        Ok(s) => s.to_ascii_lowercase(),
        Err(e) => {
            set_err(e);
            return 0;
        }
    };
    let view_raw = match unsafe { read_utf8(view_ptr, view_len) } {
        Ok(s) => s,
        Err(e) => {
            set_err(e);
            return 0;
        }
    };
    let view = if view_raw.trim().is_empty() {
        "quad"
    } else {
        view_raw.trim()
    };

    STORE.with(|st| {
        let mut st = st.borrow_mut();
        let Some(sess) = st.sessions.get_mut(&sid) else {
            set_err("no active scene (call synmesh_eval_session first)");
            return 0;
        };
        let Some((scene, _)) = sess.history.last() else {
            set_err("no active scene (call synmesh_eval_session first)");
            return 0;
        };
        let is_render = fmt == "png";
        let res: Result<Vec<u8>, String> = match fmt.as_str() {
            "glb" => export_glb(scene),
            "3mf" => export_3mf(scene),
            "stl" => Ok(export_stl(scene)),
            "obj" => Ok(export_obj(scene).into_bytes()),
            "svg" => Ok(export_svg_blueprint(scene).into_bytes()),
            "png" => render_named_view_png(scene, view, if size == 0 { 360 } else { size }),
            other => Err(format!("unsupported format '{}'", other)),
        };
        match res {
            Ok(bytes) => {
                if is_render {
                    sess.last_rendered_rev = Some(sess.revision);
                } else {
                    sess.last_exported_rev = Some(sess.revision);
                }
                set_out(bytes);
                1
            }
            Err(e) => {
                set_err(e);
                0
            }
        }
    })
}

/// Export active evaluated Scene from default session 0 (backward-compatible entrypoint).
///
/// # Safety
/// `fmt_ptr`/`fmt_len` must point to a valid UTF-8 byte range.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn synmesh_export(fmt_ptr: *const u8, fmt_len: usize, size: u32) -> i32 {
    unsafe { synmesh_export_session(0, fmt_ptr, fmt_len, std::ptr::null(), 0, size) }
}

/// Transactional checkpoint / rollback / undo on session `sid`.
///
/// # Safety
/// `op_ptr`/`op_len` and `name_ptr`/`name_len` must point to valid UTF-8 byte ranges.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn synmesh_tx_session(
    sid: u32,
    op_ptr: *const u8,
    op_len: usize,
    name_ptr: *const u8,
    name_len: usize,
) -> i32 {
    let op = match unsafe { read_utf8(op_ptr, op_len) } {
        Ok(s) => s.to_ascii_lowercase(),
        Err(e) => {
            set_err(e);
            return 0;
        }
    };
    let name = match unsafe { read_utf8(name_ptr, name_len) } {
        Ok(s) => s,
        Err(e) => {
            set_err(e);
            return 0;
        }
    };

    STORE.with(|st| {
        let mut st = st.borrow_mut();
        let sess = st.get_or_default(sid);
        let payload_res: Result<JsonValue, String> = match op.as_str() {
            "undo" => {
                if sess.history.len() <= 1 {
                    Err("undo: no previous scene in history".to_string())
                } else {
                    sess.history.pop();
                    sess.revision += 1;
                    let (_, rep) = sess.history.last().unwrap();
                    Ok(json!({
                        "ok": true,
                        "op": "undo",
                        "revision": sess.revision,
                        "depth": sess.history.len(),
                        "summary": rep.compact_summary(),
                        "sync_status": sess.sync_status_line(),
                    }))
                }
            }
            "checkpoint" => {
                if name.trim().is_empty() {
                    Err("checkpoint requires a non-empty name".to_string())
                } else if let Some(cur) = sess.history.last().cloned() {
                    let depth = sess.history.len();
                    let rev = sess.revision;
                    let sum = cur.1.compact_summary();
                    sess.save_checkpoint(name.trim(), cur);
                    Ok(json!({
                        "ok": true,
                        "op": "checkpoint",
                        "name": name.trim(),
                        "revision": rev,
                        "depth": depth,
                        "summary": sum,
                        "sync_status": sess.sync_status_line(),
                    }))
                } else {
                    Err("checkpoint: no active scene (call eval first)".to_string())
                }
            }
            "rollback" => {
                let key = name.trim();
                if key.is_empty() {
                    Err("rollback requires a non-empty checkpoint name".to_string())
                } else if let Some(snap) = sess.checkpoints.get(key).cloned() {
                    let sum = snap.1.compact_summary();
                    sess.history.push((Rc::clone(&snap.0), snap.1));
                    if sess.history.len() > MAX_HISTORY {
                        sess.history.remove(0);
                    }
                    sess.revision += 1;
                    Ok(json!({
                        "ok": true,
                        "op": "rollback",
                        "name": key,
                        "revision": sess.revision,
                        "depth": sess.history.len(),
                        "summary": sum,
                        "sync_status": sess.sync_status_line(),
                    }))
                } else {
                    Err(format!("rollback: checkpoint '{}' not found", key))
                }
            }
            other => Err(format!("unknown tx op '{}'", other)),
        };

        match payload_res {
            Ok(v) => match serde_json::to_vec(&v) {
                Ok(bytes) => {
                    set_out(bytes);
                    1
                }
                Err(e) => {
                    set_err(e.to_string());
                    0
                }
            },
            Err(e) => {
                set_err(e);
                0
            }
        }
    })
}

/// Inspect active scene or single part (with optional section_z / clearance_with) on session `sid`.
///
/// # Safety
/// `part_ptr`/`part_len` and `other_ptr`/`other_len` must point to valid UTF-8 byte ranges.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn synmesh_inspect_part_session(
    sid: u32,
    part_ptr: *const u8,
    part_len: usize,
    section_z: f64,
    has_section: u32,
    other_ptr: *const u8,
    other_len: usize,
) -> i32 {
    let part_name = match unsafe { read_utf8(part_ptr, part_len) } {
        Ok(s) => s,
        Err(e) => {
            set_err(e);
            return 0;
        }
    };
    let other_name = match unsafe { read_utf8(other_ptr, other_len) } {
        Ok(s) => s,
        Err(e) => {
            set_err(e);
            return 0;
        }
    };

    STORE.with(|st| {
        let st = st.borrow();
        let Some(sess) = st.sessions.get(&sid) else {
            set_err("inspect: no active scene (call eval first)");
            return 0;
        };
        let Some((scene, report)) = sess.history.last() else {
            set_err("inspect: no active scene (call eval first)");
            return 0;
        };

        let pname = part_name.trim();
        let oname = other_name.trim();
        let mut text = if !pname.is_empty() && has_section == 0 && oname.is_empty() {
            let Some(pr) = report.parts.iter().find(|p| p.name == pname) else {
                set_err(format!("part '{}' not found", pname));
                return 0;
            };
            let sz = pr.bbox.size();
            let mut s = format!(
                "part '{}' [{}] WT={} tris={} g={} vol={:.2}cm3 pla~{:.1}g bbox_min=[{:.2},{:.2},{:.2}] bbox_max=[{:.2},{:.2},{:.2}] size={:.1}x{:.1}x{:.1}mm",
                pr.name,
                pr.material,
                pr.dfm.watertight,
                pr.dfm.triangles,
                pr.dfm.genus,
                pr.dfm.volume_cm3,
                pr.dfm.est_pla_grams,
                pr.bbox.min[0],
                pr.bbox.min[1],
                pr.bbox.min[2],
                pr.bbox.max[0],
                pr.bbox.max[1],
                pr.bbox.max[2],
                sz[0],
                sz[1],
                sz[2]
            );
            for w in &pr.dfm.warnings {
                s.push_str(&format!(" WARN({})", w));
            }
            s
        } else {
            let mut s = report.compact_summary();
            if !pname.is_empty() {
                let Some(p) = scene.parts.iter().find(|p| p.name == pname) else {
                    set_err(format!("part '{}' not found", pname));
                    return 0;
                };
                if has_section != 0 {
                    let sec = p.section(section_z);
                    s.push_str(&format!(
                        "\n  query section({}, z={:.2}) area={:.2} contours={} bounds=[{:.1}..{:.1}, {:.1}..{:.1}]",
                        pname,
                        section_z,
                        sec.area,
                        sec.contours,
                        sec.bounds_min[0],
                        sec.bounds_max[0],
                        sec.bounds_min[1],
                        sec.bounds_max[1]
                    ));
                }
                if !oname.is_empty() {
                    let Some(q) = scene.parts.iter().find(|p| p.name == oname) else {
                        set_err(format!("part '{}' not found", oname));
                        return 0;
                    };
                    let gap = p.clearance(q, 1000.0);
                    s.push_str(&format!(
                        "\n  query clearance({}, {})={:.3}mm",
                        pname, oname, gap
                    ));
                }
            }
            s
        };

        if let Some(sync) = sess.sync_status_line() {
            text.push('\n');
            text.push_str(&sync);
        }
        set_out(text.into_bytes());
        1
    })
}

/// Run craftsmanship + pairwise contact-graph lint on session `sid`.
#[unsafe(no_mangle)]
pub extern "C" fn synmesh_lint_session(sid: u32) -> i32 {
    STORE.with(|st| {
        let st = st.borrow();
        let Some(sess) = st.sessions.get(&sid) else {
            set_err("no active scene (call synmesh_eval_session first)");
            return 0;
        };
        let Some((scene, _)) = sess.history.last() else {
            set_err("no active scene (call synmesh_eval_session first)");
            return 0;
        };
        let lint = scene.lint();
        let payload = json!({
            "lint": lint,
            "summary": lint.compact_summary(),
            "warn_summary": lint.warn_only_summary(),
        });
        match serde_json::to_vec(&payload) {
            Ok(bytes) => {
                set_out(bytes);
                1
            }
            Err(e) => {
                set_err(e.to_string());
                0
            }
        }
    })
}

/// Run craftsmanship + pairwise contact-graph lint on default session 0.
#[unsafe(no_mangle)]
pub extern "C" fn synmesh_lint() -> i32 {
    synmesh_lint_session(0)
}

/// Run the live 800-box coplanar fuzz + 400-hole plate benchmark directly inside the browser!
#[unsafe(no_mangle)]
pub extern "C" fn synmesh_bench() -> i32 {
    let fuzz = run_coplanar_fuzz_800();
    let plate = run_400_hole_plate_bench();
    let payload = json!({
        "fuzz": fuzz,
        "plate": plate,
    });
    match serde_json::to_vec(&payload) {
        Ok(bytes) => {
            set_out(bytes);
            1
        }
        Err(e) => {
            set_err(e.to_string());
            0
        }
    }
}

/// Return compact LLM DSL spec (`gbnf == 0`) or GBNF constrained grammar (`gbnf != 0`).
#[unsafe(no_mangle)]
pub extern "C" fn synmesh_spec(gbnf: u32) -> i32 {
    let text = if gbnf != 0 { GBNF_GRAMMAR } else { COMPACT_SPEC };
    set_out(text.as_bytes().to_vec());
    1
}
