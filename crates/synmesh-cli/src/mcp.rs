use synmesh_core::{EvalReport, Scene};
use synmesh_export::{
    export_3mf, export_glb, export_obj, export_stl, export_svg_blueprint, render_named_view_png,
    render_turntable_frames,
};
use synmesh_lang::eval_script;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const MAX_HISTORY: usize = 32;
const MAX_CHECKPOINTS: usize = 64;

/// Compact 4-tool MCP schema with embedded DSL quick-reference, strictly < 750 tokens total.
pub fn tools_list_json() -> Value {
    json!([
        {
            "name": "eval",
            "description": "Evaluate SynMesh-Pipe DSL (mm, Z-up, 1-turn out[]/preview=true/lint=true, or undo/checkpoint/rollback). Keeps prior valid scene on error. DSL: param k=v [lo..hi step s] | [\"a\",\"b\"]; def f(x)=...; let tmp=...; part p=...; metric m=...; assert cond [\"msg\"]; [e for i in range(n)]. Primitives: box(x,y,z)|rounded_box|cyl(r,h)|cone(r1,r2,h)|sphere|torus|gear|thread|arc_tube|pipe|loft|extrude2d|revolve|text3d|hull. Ops (|): add|cut|intersect|shell(w,floor)|deform|bisect|move|rotate|scale|mirror|on|align|ground|pattern_grid|pattern_radial|mat(clear_acrylic|frosted_acrylic|neon_cyan|neon_pink|neon_amber|brushed_steel|matte_black|bambu_orange|oak_wood|gold|matte_white). Queries: clearance|grounded|watertight|intersects|vol_cm3.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "code": { "type": "string" },
                    "params": { "type": "object" },
                    "strict": { "type": "boolean", "default": true },
                    "lint": { "type": "boolean", "default": true },
                    "preview": { "type": "boolean", "default": false },
                    "undo": { "type": "boolean", "default": false },
                    "checkpoint": { "type": "string" },
                    "rollback": { "type": "string" },
                    "view": { "type": "string", "default": "quad" },
                    "out": { "type": "array", "items": { "type": "string" } },
                    "size": { "type": "integer", "default": 320 }
                }
            }
        },
        {
            "name": "inspect",
            "description": "Inspect active scene or single part DFM, bbox, metrics, lint, section_z, or clearance_with.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "part": { "type": "string" },
                    "lint": { "type": "boolean", "default": false },
                    "section_z": { "type": "number" },
                    "clearance_with": { "type": "string" }
                }
            }
        },
        {
            "name": "params",
            "description": "Get JSON Schema and resolved values for all declared params.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "export",
            "description": "Export active scene to .glb, .3mf, .stl, .obj, .svg, .png, or turntable dir.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "paths": { "type": "array", "items": { "type": "string" } },
                    "format": { "type": "string", "enum": ["glb", "3mf", "stl", "obj", "svg", "png", "turntable"] },
                    "view": { "type": "string", "default": "quad" },
                    "frames": { "type": "integer", "default": 24 },
                    "size": { "type": "integer", "default": 512 }
                }
            }
        }
    ])
}

#[derive(Default)]
pub struct McpSession {
    history: Vec<(Arc<Scene>, EvalReport)>,
    checkpoints: HashMap<String, (Arc<Scene>, EvalReport)>,
    checkpoint_order: Vec<String>,
    revision: u64,
    last_rendered_rev: Option<u64>,
    last_exported_rev: Option<u64>,
    call_seq: u64,
    log_file: Option<File>,
}

impl McpSession {
    pub fn with_log(log_path: Option<&str>) -> Result<Self, String> {
        let mut s = Self::default();
        let resolved = log_path
            .map(ToOwned::to_owned)
            .or_else(|| std::env::var("SYNMESH_MCP_LOG").ok())
            .filter(|p| !p.trim().is_empty());
        if let Some(p) = resolved {
            if let Some(parent) = Path::new(&p).parent()
                && !parent.as_os_str().is_empty()
            {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let f = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&p)
                .map_err(|e| format!("failed to open MCP log '{}': {}", p, e))?;
            s.log_file = Some(f);
        }
        Ok(s)
    }

    pub fn sync_status_line(&self) -> Option<String> {
        let mut stale_parts = Vec::new();
        if let Some(r) = self.last_rendered_rev
            && r < self.revision
        {
            stale_parts.push(format!("render=r{}(stale)", r));
        }
        if let Some(e) = self.last_exported_rev
            && e < self.revision
        {
            stale_parts.push(format!("export=r{}(stale)", e));
        }
        if stale_parts.is_empty() {
            None
        } else {
            Some(format!("sync: rev=r{} {}", self.revision, stale_parts.join(" ")))
        }
    }

    fn save_checkpoint(&mut self, name: &str, snap: (Arc<Scene>, EvalReport)) {
        if !self.checkpoints.contains_key(name) {
            self.checkpoint_order.push(name.to_string());
            if self.checkpoint_order.len() > MAX_CHECKPOINTS {
                let oldest = self.checkpoint_order.remove(0);
                self.checkpoints.remove(&oldest);
            }
        }
        self.checkpoints.insert(name.to_string(), snap);
    }

    fn log_call(&mut self, tool: &str, elapsed_ms: f64, ok: bool, summary_line: &str) {
        self.call_seq += 1;
        let Some(ref mut f) = self.log_file else {
            return;
        };
        let ts_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let entry = json!({
            "seq": self.call_seq,
            "ts_ms": ts_ms,
            "tool": tool,
            "rev": self.revision,
            "elapsed_ms": (elapsed_ms * 100.0).round() / 100.0,
            "ok": ok,
            "summary": summary_line,
        });
        let _ = writeln!(f, "{}", entry);
        let _ = f.flush();
    }
}

pub fn run_mcp_stdio(log_path: Option<&str>) -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut session = McpSession::with_log(log_path)?;

    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {}", e) }
                });
                let mut out = stdout.lock();
                writeln!(out, "{}", err_resp).map_err(|e| e.to_string())?;
                out.flush().map_err(|e| e.to_string())?;
                continue;
            }
        };

        let id = req.get("id").cloned();
        let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");

        // JSON-RPC notifications have no id and require no response
        if id.is_none() || id == Some(Value::Null) && !req.as_object().is_some_and(|o| o.contains_key("id")) {
            continue;
        }
        let id = id.unwrap_or(Value::Null);

        let resp = match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "synmesh", "version": env!("CARGO_PKG_VERSION") }
                }
            }),
            "ping" => json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
            "tools/list" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": { "tools": tools_list_json() }
            }),
            "tools/call" => {
                let params = req.get("params").cloned().unwrap_or(json!({}));
                let tool_name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                let t0 = Instant::now();
                let call_res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    handle_tool_call(tool_name, &args, &mut session)
                }));
                let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                match call_res {
                    Ok(Ok(content)) => {
                        let first_line = content
                            .as_array()
                            .and_then(|a| a.first())
                            .and_then(|b| b.get("text"))
                            .and_then(|t| t.as_str())
                            .and_then(|s| s.lines().next())
                            .unwrap_or("");
                        session.log_call(tool_name, elapsed_ms, true, first_line);
                        json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": { "content": content, "isError": false }
                        })
                    }
                    Ok(Err(msg)) => {
                        let first_line = msg.lines().next().unwrap_or("");
                        session.log_call(tool_name, elapsed_ms, false, first_line);
                        json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "content": [{ "type": "text", "text": format!("ERROR: {}", msg) }],
                                "isError": true
                            }
                        })
                    }
                    Err(_) => {
                        session.log_call(tool_name, elapsed_ms, false, "internal panic recovered");
                        json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "content": [{ "type": "text", "text": "ERROR: internal panic recovered; prior valid scene preserved" }],
                                "isError": true
                            }
                        })
                    }
                }
            }
            other => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("Method not found: {}", other) }
            }),
        };

        let mut out = stdout.lock();
        writeln!(out, "{}", resp).map_err(|e| e.to_string())?;
        out.flush().map_err(|e| e.to_string())?;
    }

    Ok(())
}

pub fn handle_tool_call(
    tool_name: &str,
    args: &Value,
    session: &mut McpSession,
) -> Result<Value, String> {
    match tool_name {
        "eval" => {
            if args.get("undo").and_then(|v| v.as_bool()).unwrap_or(false) {
                if session.history.len() <= 1 {
                    return Err("undo: no previous scene in history".to_string());
                }
                session.history.pop();
                session.revision += 1;
                let (_, rep) = session.history.last().unwrap();
                let mut text = format!(
                    "UNDO OK (rev=r{} depth={})\n{}",
                    session.revision,
                    session.history.len(),
                    rep.compact_summary()
                );
                if let Some(sync) = session.sync_status_line() {
                    text.push('\n');
                    text.push_str(&sync);
                }
                return Ok(json!([{ "type": "text", "text": text }]));
            }

            if let Some(cp_name) = args.get("rollback").and_then(|v| v.as_str()) {
                let snap = session
                    .checkpoints
                    .get(cp_name)
                    .cloned()
                    .ok_or_else(|| format!("rollback: checkpoint '{}' not found", cp_name))?;
                session.history.push((Arc::clone(&snap.0), snap.1.clone()));
                if session.history.len() > MAX_HISTORY {
                    session.history.remove(0);
                }
                session.revision += 1;
                let mut text = format!(
                    "ROLLBACK OK '{}' (rev=r{})\n{}",
                    cp_name,
                    session.revision,
                    snap.1.compact_summary()
                );
                if let Some(sync) = session.sync_status_line() {
                    text.push('\n');
                    text.push_str(&sync);
                }
                return Ok(json!([{ "type": "text", "text": text }]));
            }

            let code_opt = args.get("code").and_then(|v| v.as_str());
            let cp_opt = args.get("checkpoint").and_then(|v| v.as_str());

            if code_opt.is_none() {
                if let Some(cp_name) = cp_opt {
                    let cur = session
                        .history
                        .last()
                        .cloned()
                        .ok_or("checkpoint: no active scene (call eval with code first)")?;
                    session.save_checkpoint(cp_name, cur);
                    return Ok(json!([{
                        "type": "text",
                        "text": format!("CHECKPOINT OK '{}' (rev=r{})", cp_name, session.revision)
                    }]));
                }
                return Err("eval: missing required string 'code' (or pass undo=true / rollback)".to_string());
            }

            let code = code_opt.unwrap();
            let overrides = args.get("params").and_then(|v| v.as_object());
            let strict = args.get("strict").and_then(|v| v.as_bool()).unwrap_or(true);
            let preview = args
                .get("preview")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let do_lint = args.get("lint").and_then(|v| v.as_bool()).unwrap_or(true);
            let view = args.get("view").and_then(|v| v.as_str()).unwrap_or("quad");
            let size = args.get("size").and_then(|v| v.as_u64()).unwrap_or(320) as u32;

            let t0 = Instant::now();
            let scene = eval_script(code, overrides, strict)?;
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let report = scene.eval_report(elapsed_ms);
            let prev_report = session.history.last().map(|(_, r)| r);
            let mut summary = report.delta_summary(prev_report);

            if do_lint && let Some(warn_text) = scene.lint().warn_only_summary() {
                summary.push('\n');
                summary.push_str(&warn_text);
            }

            session.revision += 1;

            if let Some(paths) = args.get("out").and_then(|v| v.as_array()) {
                for pv in paths {
                    if let Some(pstr) = pv.as_str() {
                        let (msg, is_render) = write_scene_export(&scene, pstr, None, view, 24, size)?;
                        if is_render {
                            session.last_rendered_rev = Some(session.revision);
                        } else {
                            session.last_exported_rev = Some(session.revision);
                        }
                        summary.push('\n');
                        summary.push_str(&msg);
                    }
                }
            }

            let mut content = Vec::new();
            if preview {
                let png = render_named_view_png(&scene, view, size)?;
                session.last_rendered_rev = Some(session.revision);
                let b64 = base64_encode(&png);
                content.push(json!({
                    "type": "image",
                    "data": b64,
                    "mimeType": "image/png"
                }));
            }

            if let Some(sync) = session.sync_status_line() {
                summary.push('\n');
                summary.push_str(&sync);
            }
            content.insert(0, json!({ "type": "text", "text": summary }));

            let arc_scene = Arc::new(scene);
            if let Some(cp_name) = cp_opt {
                session.save_checkpoint(cp_name, (Arc::clone(&arc_scene), report.clone()));
            }
            session.history.push((arc_scene, report));
            if session.history.len() > MAX_HISTORY {
                session.history.remove(0);
            }
            Ok(Value::Array(content))
        }
        "inspect" => {
            let (scene, report) = session
                .history
                .last()
                .ok_or("inspect: no active scene (call eval first)")?;
            let part_opt = args.get("part").and_then(|v| v.as_str());
            let section_z = args.get("section_z").and_then(|v| v.as_f64());
            let clearance_with = args.get("clearance_with").and_then(|v| v.as_str());
            let do_lint = args.get("lint").and_then(|v| v.as_bool()).unwrap_or(false);

            let mut out = if let Some(part_name) = part_opt
                && section_z.is_none()
                && clearance_with.is_none()
            {
                let pr = report
                    .parts
                    .iter()
                    .find(|p| p.name == part_name)
                    .ok_or_else(|| format!("part '{}' not found", part_name))?;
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
                if let Some(part_name) = part_opt {
                    let p = scene
                        .parts
                        .iter()
                        .find(|p| p.name == part_name)
                        .ok_or_else(|| format!("part '{}' not found", part_name))?;
                    if let Some(z) = section_z {
                        let sec = p.section(z);
                        s.push_str(&format!(
                            "\n  query section({}, z={:.2}) area={:.2} contours={} bounds=[{:.1}..{:.1}, {:.1}..{:.1}]",
                            part_name,
                            z,
                            sec.area,
                            sec.contours,
                            sec.bounds_min[0],
                            sec.bounds_max[0],
                            sec.bounds_min[1],
                            sec.bounds_max[1]
                        ));
                    }
                    if let Some(other_name) = clearance_with {
                        let q = scene
                            .parts
                            .iter()
                            .find(|p| p.name == other_name)
                            .ok_or_else(|| format!("part '{}' not found", other_name))?;
                        let gap = p.clearance(q, 1000.0);
                        s.push_str(&format!(
                            "\n  query clearance({}, {})={:.3}mm",
                            part_name, other_name, gap
                        ));
                    }
                }
                s
            };

            if do_lint {
                out.push('\n');
                out.push_str(&scene.lint().compact_summary());
            }
            if let Some(sync) = session.sync_status_line() {
                out.push('\n');
                out.push_str(&sync);
            }
            Ok(json!([{ "type": "text", "text": out }]))
        }
        "params" => {
            let (scene, _) = session
                .history
                .last()
                .ok_or("params: no active scene (call eval first)")?;
            let payload = json!({
                "schema": scene.params_json_schema(),
                "values": scene.resolved_params
            });
            Ok(json!([{
                "type": "text",
                "text": serde_json::to_string_pretty(&payload).unwrap_or_default()
            }]))
        }
        "export" => {
            let scene = session
                .history
                .last()
                .map(|(s, _)| Arc::clone(s))
                .ok_or("export: no active scene (call eval first)")?;
            let fmt_opt = args
                .get("format")
                .and_then(|v| v.as_str())
                .map(|s| s.to_ascii_lowercase());
            let view = args.get("view").and_then(|v| v.as_str()).unwrap_or("quad");
            let size = args.get("size").and_then(|v| v.as_u64()).unwrap_or(512) as u32;
            let frames = args.get("frames").and_then(|v| v.as_u64()).unwrap_or(24) as usize;

            let mut targets: Vec<String> = Vec::new();
            if let Some(arr) = args.get("paths").and_then(|v| v.as_array()) {
                for v in arr {
                    if let Some(s) = v.as_str() {
                        targets.push(s.to_string());
                    }
                }
            }
            if let Some(p) = args.get("path").and_then(|v| v.as_str()) {
                targets.push(p.to_string());
            }
            if targets.is_empty() {
                return Err("export: provide 'path' or 'paths'".to_string());
            }

            let mut msgs = Vec::with_capacity(targets.len());
            let mut png_blocks: Vec<Value> = Vec::new();
            for pstr in &targets {
                let fmt = fmt_opt.clone().unwrap_or_else(|| {
                    Path::new(pstr)
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("glb")
                        .to_ascii_lowercase()
                });
                let (msg, is_render) =
                    write_scene_export(&scene, pstr, Some(fmt.as_str()), view, frames, size)?;
                if is_render {
                    session.last_rendered_rev = Some(session.revision);
                    if let Ok(bytes) = std::fs::read(pstr) {
                        png_blocks.push(json!({
                            "type": "image",
                            "data": base64_encode(&bytes),
                            "mimeType": "image/png"
                        }));
                    }
                } else {
                    session.last_exported_rev = Some(session.revision);
                }
                msgs.push(msg);
            }
            let mut content = vec![json!({ "type": "text", "text": msgs.join("\n") })];
            content.extend(png_blocks);
            Ok(Value::Array(content))
        }
        other => Err(format!("unknown tool '{}'", other)),
    }
}

fn write_scene_export(
    scene: &Scene,
    path_str: &str,
    fmt_override: Option<&str>,
    view: &str,
    frames: usize,
    size: u32,
) -> Result<(String, bool), String> {
    let path = Path::new(path_str);
    let fmt = fmt_override
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| {
            path.extension()
                .and_then(|e| e.to_str())
                .unwrap_or("glb")
                .to_ascii_lowercase()
        });

    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
        && fmt != "turntable"
    {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    let (msg, is_render) = match fmt.as_str() {
        "glb" => {
            let bytes = export_glb(scene)?;
            std::fs::write(path, &bytes).map_err(|e| e.to_string())?;
            (format!("Exported GLB ({} bytes) -> {}", bytes.len(), path_str), false)
        }
        "3mf" => {
            let bytes = export_3mf(scene)?;
            std::fs::write(path, &bytes).map_err(|e| e.to_string())?;
            (format!("Exported 3MF ({} bytes) -> {}", bytes.len(), path_str), false)
        }
        "stl" => {
            let bytes = export_stl(scene);
            std::fs::write(path, &bytes).map_err(|e| e.to_string())?;
            (format!("Exported STL ({} bytes) -> {}", bytes.len(), path_str), false)
        }
        "obj" => {
            let obj = export_obj(scene);
            std::fs::write(path, &obj).map_err(|e| e.to_string())?;
            (format!("Exported OBJ ({} bytes) -> {}", obj.len(), path_str), false)
        }
        "svg" => {
            let svg = export_svg_blueprint(scene);
            std::fs::write(path, &svg).map_err(|e| e.to_string())?;
            (format!("Exported SVG blueprint ({} bytes) -> {}", svg.len(), path_str), false)
        }
        "png" => {
            let png = render_named_view_png(scene, view, size)?;
            std::fs::write(path, &png).map_err(|e| e.to_string())?;
            (format!("Rendered {} PNG ({} bytes) -> {}", view, png.len(), path_str), true)
        }
        "turntable" => {
            let files = render_turntable_frames(scene, path, frames, size)?;
            (
                format!(
                    "Rendered {} turntable frames ({}x{}) -> {}",
                    files.len(),
                    size,
                    size,
                    path_str
                ),
                true,
            )
        }
        other => return Err(format!("unsupported export format '{}'", other)),
    };
    Ok((msg, is_render))
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mcp_schema_strictly_under_750_tokens() {
        let tools = tools_list_json();
        let arr = tools.as_array().unwrap();
        assert_eq!(arr.len(), 4);
        let raw = serde_json::to_string(&tools).unwrap();
        let est_tokens = (raw.len() as f64 / 4.0).ceil() as usize;
        eprintln!("Measured MCP schema: {} bytes (~{} tokens)", raw.len(), est_tokens);
        assert!(est_tokens < 750, "MCP schema too large: ~{} tokens", est_tokens);
    }

    #[test]
    fn test_mcp_eval_assert_rollback_checkpoint_and_sync() {
        let mut session = McpSession::default();
        let ok_res = handle_tool_call(
            "eval",
            &json!({
                "code": "param s = 20 [10..50]\npart c = cube(s) | ground()\nassert grounded(c)",
                "params": { "s": 30 },
                "strict": true,
                "preview": true,
                "checkpoint": "base_ok",
                "size": 128
            }),
            &mut session,
        )
        .expect("eval should pass");
        let text0 = ok_res[0]["text"].as_str().unwrap();
        assert_eq!(ok_res.as_array().unwrap().len(), 2);
        assert!(!text0.contains("LINT="), "clean build must emit 0 lint tokens, got: {}", text0);
        assert!(!text0.contains("sync:"), "fresh render should not be stale");

        // Failing assert preserves prior valid scene!
        let err = handle_tool_call(
            "eval",
            &json!({
                "code": "part bad = cube(10) | move(0, 0, 50)\nassert grounded(bad)"
            }),
            &mut session,
        );
        assert!(err.is_err());
        assert_eq!(session.history.last().unwrap().0.parts[0].name, "c");

        // Second valid edit on rendered scene triggers sync: render=r1(stale)
        let res2 = handle_tool_call(
            "eval",
            &json!({ "code": "part d = sphere(12) | ground()" }),
            &mut session,
        )
        .expect("second eval should pass");
        let text2 = res2[0]["text"].as_str().unwrap();
        assert!(text2.contains("sync: rev=r2 render=r1(stale)"), "got: {}", text2);

        // Undo & rollback
        handle_tool_call("eval", &json!({ "undo": true }), &mut session).expect("undo ok");
        assert_eq!(session.history.last().unwrap().0.parts[0].name, "c");
        handle_tool_call("eval", &json!({ "rollback": "base_ok" }), &mut session)
            .expect("rollback ok");
        assert_eq!(session.history.last().unwrap().0.parts[0].name, "c");
    }

    #[test]
    fn test_mcp_delta_folding_and_batch_export() {
        let mut session = McpSession::default();
        handle_tool_call(
            "eval",
            &json!({
                "code": "part a = cube(10) | ground()\npart b = cube(10) | move(20,0,0) | ground()\npart c = cube(10) | move(40,0,0) | ground()"
            }),
            &mut session,
        )
        .unwrap();

        let res = handle_tool_call(
            "eval",
            &json!({
                "code": "part a = cube(10) | ground()\npart b = cube(10) | move(20,0,0) | ground()\npart d = cube(12) | move(60,0,0) | ground()"
            }),
            &mut session,
        )
        .unwrap();
        let text = res[0]["text"].as_str().unwrap();
        assert!(text.contains("unchanged (2): a, b"), "got:\n{}", text);
        assert!(text.contains("part 'd' [NEW]"), "got:\n{}", text);

        // Batch export with PNG inline return
        let tmp = std::env::temp_dir().join("synmesh_mcp_batch_test");
        let stl = tmp.join("model.stl");
        let png = tmp.join("preview.png");
        let exp = handle_tool_call(
            "export",
            &json!({
                "paths": [stl.to_str().unwrap(), png.to_str().unwrap()],
                "size": 128
            }),
            &mut session,
        )
        .expect("batch export should pass");
        let arr = exp.as_array().unwrap();
        assert_eq!(arr.len(), 2);
        assert_eq!(arr[1]["type"], "image");
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
