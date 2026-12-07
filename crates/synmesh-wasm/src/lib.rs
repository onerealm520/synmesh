use synmesh_core::{run_400_hole_plate_bench, run_coplanar_fuzz_800, Scene};
use synmesh_export::{
    export_3mf, export_glb, export_obj, export_stl, export_svg_blueprint, render_4view_png,
};
use synmesh_lang::{eval_script, COMPACT_SPEC, GBNF_GRAMMAR};
use serde_json::{json, Map as JsonMap, Value as JsonValue};
use std::alloc::{alloc, dealloc, Layout};
use std::cell::RefCell;

thread_local! {
    static ACTIVE_SCENE: RefCell<Option<Scene>> = const { RefCell::new(None) };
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

/// Evaluate SynMesh-Pipe source + optional JSON params string.
/// Returns 1 on success (JSON metadata in LAST_OUT), 0 on error (message in LAST_ERR).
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
            let payload = json!({
                "report": report,
                "summary": report.compact_summary(),
                "schema": scene.params_json_schema(),
                "values": scene.resolved_params,
            });
            ACTIVE_SCENE.with(|s| *s.borrow_mut() = Some(scene));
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

/// Export active evaluated Scene to "glb", "3mf", "stl", "svg", or "png" (4-view studio PNG).
/// Returns 1 on success (raw binary in LAST_OUT), 0 on error.
///
/// # Safety
/// `fmt_ptr`/`fmt_len` must point to a valid UTF-8 byte range.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn synmesh_export(fmt_ptr: *const u8, fmt_len: usize, size: u32) -> i32 {
    let fmt = match unsafe { read_utf8(fmt_ptr, fmt_len) } {
        Ok(s) => s.to_ascii_lowercase(),
        Err(e) => {
            set_err(e);
            return 0;
        }
    };

    ACTIVE_SCENE.with(|cell| {
        let borrow = cell.borrow();
        let Some(scene) = borrow.as_ref() else {
            set_err("no active scene (call synmesh_eval first)");
            return 0;
        };
        let res: Result<Vec<u8>, String> = match fmt.as_str() {
            "glb" => export_glb(scene),
            "3mf" => export_3mf(scene),
            "stl" => Ok(export_stl(scene)),
            "obj" => Ok(export_obj(scene).into_bytes()),
            "svg" => Ok(export_svg_blueprint(scene).into_bytes()),
            "png" => render_4view_png(scene, if size == 0 { 360 } else { size }),
            other => Err(format!("unsupported format '{}'", other)),
        };
        match res {
            Ok(bytes) => {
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

/// Run craftsmanship + pairwise contact-graph lint on the active scene.
#[unsafe(no_mangle)]
pub extern "C" fn synmesh_lint() -> i32 {
    ACTIVE_SCENE.with(|cell| {
        let borrow = cell.borrow();
        let Some(scene) = borrow.as_ref() else {
            set_err("no active scene (call synmesh_eval first)");
            return 0;
        };
        let lint = scene.lint();
        let payload = json!({
            "lint": lint,
            "summary": lint.compact_summary(),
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

/// Return compact LLM DSL spec (`gbnf == 0`) or GBNF constrained grammar (`gbnf != 0`).
#[unsafe(no_mangle)]
pub extern "C" fn synmesh_spec(gbnf: u32) -> i32 {
    let text = if gbnf != 0 { GBNF_GRAMMAR } else { COMPACT_SPEC };
    set_out(text.as_bytes().to_vec());
    1
}
