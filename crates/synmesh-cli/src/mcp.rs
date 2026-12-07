use synmesh_core::Scene;
use synmesh_export::{
    export_3mf, export_glb, export_obj, export_stl, export_svg_blueprint, render_named_view_png,
    render_turntable_frames,
};
use synmesh_lang::eval_script;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::time::Instant;

/// Compact 4-tool MCP schema engineered to stay under 400 tokens total (~391 measured).
pub fn tools_list_json() -> Value {
    json!([
        {
            "name": "eval",
            "description": "Evaluate SynMesh-Pipe 3D script (or undo=true to revert). Keeps previous valid scene on error. Supports 1-turn out[], lint=true, preview=true.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "code": { "type": "string", "description": "SynMesh-Pipe DSL source" },
                    "params": { "type": "object" },
                    "strict": { "type": "boolean", "default": true },
                    "lint": { "type": "boolean", "default": false },
                    "preview": { "type": "boolean", "default": false },
                    "undo": { "type": "boolean", "default": false },
                    "view": { "type": "string", "default": "quad" },
                    "out": { "type": "array", "items": { "type": "string" } },
                    "size": { "type": "integer", "default": 320 }
                }
            }
        },
        {
            "name": "inspect",
            "description": "Inspect active scene DFM, bbox, metrics, contact-graph lint=true, optional z-section or part clearance.",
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
            "description": "Get JSON Schema and resolved values for all declared script params.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "export",
            "description": "Export active scene to .glb, .3mf, .stl, .obj, .svg, .png, or turntable frames dir.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Output file path (or dir for turntable)" },
                    "format": { "type": "string", "enum": ["glb", "3mf", "stl", "obj", "svg", "png", "turntable"] },
                    "frames": { "type": "integer", "default": 24 },
                    "size": { "type": "integer", "default": 512 }
                },
                "required": ["path"]
            }
        }
    ])
}

pub fn run_mcp_stdio() -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();

    let mut history: Vec<Scene> = Vec::new();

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
                writeln!(out, "{}", err_resp).map_err(|e| e.to_string())?;
                out.flush().map_err(|e| e.to_string())?;
                continue;
            }
        };

        let id = req.get("id").cloned();
        let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");

        // JSON-RPC notifications have no id and require no response
        if id.is_none() {
            continue;
        }
        let id = id.unwrap();

        let resp = match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "synmesh", "version": "0.1.0" }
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
                match handle_tool_call(tool_name, &args, &mut history) {
                    Ok(content) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": { "content": content, "isError": false }
                    }),
                    Err(msg) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": format!("ERROR: {}", msg) }],
                            "isError": true
                        }
                    }),
                }
            }
            other => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("Method not found: {}", other) }
            }),
        };

        writeln!(out, "{}", resp).map_err(|e| e.to_string())?;
        out.flush().map_err(|e| e.to_string())?;
    }

    Ok(())
}

fn handle_tool_call(
    tool_name: &str,
    args: &Value,
    history: &mut Vec<Scene>,
) -> Result<Value, String> {
    match tool_name {
        "eval" => {
            if args.get("undo").and_then(|v| v.as_bool()).unwrap_or(false) {
                if history.len() <= 1 {
                    return Err("undo: no previous scene in history".to_string());
                }
                history.pop();
                let cur = history.last().unwrap();
                return Ok(json!([{
                    "type": "text",
                    "text": format!("UNDO OK (depth={})\n{}", history.len(), cur.eval_report(0.0).compact_summary())
                }]));
            }
            let code = args
                .get("code")
                .and_then(|v| v.as_str())
                .ok_or("eval: missing required string 'code' (or pass undo=true)")?;
            let overrides = args.get("params").and_then(|v| v.as_object());
            let strict = args.get("strict").and_then(|v| v.as_bool()).unwrap_or(true);
            let preview = args
                .get("preview")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let do_lint = args.get("lint").and_then(|v| v.as_bool()).unwrap_or(false);
            let view = args.get("view").and_then(|v| v.as_str()).unwrap_or("quad");
            let size = args.get("size").and_then(|v| v.as_u64()).unwrap_or(320) as u32;

            let t0 = Instant::now();
            // Transactional: only pushes onto history if eval succeeds!
            let scene = eval_script(code, overrides, strict)?;
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let report = scene.eval_report(elapsed_ms);
            let mut summary = report.compact_summary();

            if do_lint {
                summary.push('\n');
                summary.push_str(&scene.lint().compact_summary());
            }

            // 1-turn fused export paths (eval + render + export in one MCP call!)
            if let Some(paths) = args.get("out").and_then(|v| v.as_array()) {
                for pv in paths {
                    if let Some(pstr) = pv.as_str() {
                        let msg = write_scene_export(&scene, pstr, None, view, 24, size)?;
                        summary.push('\n');
                        summary.push_str(&msg);
                    }
                }
            }

            let mut content = vec![json!({ "type": "text", "text": summary })];
            if preview {
                let png = render_named_view_png(&scene, view, size)?;
                let b64 = base64_encode(&png);
                content.push(json!({
                    "type": "image",
                    "data": b64,
                    "mimeType": "image/png"
                }));
            }
            history.push(scene);
            if history.len() > 20 {
                history.remove(0);
            }
            Ok(Value::Array(content))
        }
        "inspect" => {
            let scene = history
                .last()
                .ok_or("inspect: no active scene (call eval first)")?;
            let mut out = scene.eval_report(0.0).compact_summary();
            if args.get("lint").and_then(|v| v.as_bool()).unwrap_or(false) {
                out.push('\n');
                out.push_str(&scene.lint().compact_summary());
            }
            if let Some(part_name) = args.get("part").and_then(|v| v.as_str()) {
                let p = scene
                    .parts
                    .iter()
                    .find(|p| p.name == part_name)
                    .ok_or_else(|| format!("part '{}' not found", part_name))?;
                if let Some(z) = args.get("section_z").and_then(|v| v.as_f64()) {
                    let sec = p.section(z);
                    out.push_str(&format!(
                        "\n  query section({}, z={:.2}) area={:.2} contours={} bounds=[{:.1}..{:.1}, {:.1}..{:.1}]",
                        part_name, z, sec.area, sec.contours, sec.bounds_min[0], sec.bounds_max[0], sec.bounds_min[1], sec.bounds_max[1]
                    ));
                }
                if let Some(other_name) = args.get("clearance_with").and_then(|v| v.as_str()) {
                    let q = scene
                        .parts
                        .iter()
                        .find(|p| p.name == other_name)
                        .ok_or_else(|| format!("part '{}' not found", other_name))?;
                    let gap = p.clearance(q, 1000.0);
                    out.push_str(&format!(
                        "\n  query clearance({}, {})={:.3}mm",
                        part_name, other_name, gap
                    ));
                }
            }
            Ok(json!([{ "type": "text", "text": out }]))
        }
        "params" => {
            let scene = history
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
            let scene = history
                .last()
                .ok_or("export: no active scene (call eval first)")?;
            let path_str = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or("export: missing required 'path'")?;
            let fmt_opt = args
                .get("format")
                .and_then(|v| v.as_str())
                .map(|s| s.to_ascii_lowercase());
            let view = args.get("view").and_then(|v| v.as_str()).unwrap_or("quad");
            let size = args.get("size").and_then(|v| v.as_u64()).unwrap_or(512) as u32;
            let frames = args.get("frames").and_then(|v| v.as_u64()).unwrap_or(24) as usize;
            let msg = write_scene_export(scene, path_str, fmt_opt.as_deref(), view, frames, size)?;
            Ok(json!([{ "type": "text", "text": msg }]))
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
) -> Result<String, String> {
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

    let msg = match fmt.as_str() {
        "glb" => {
            let bytes = export_glb(scene)?;
            std::fs::write(path, &bytes).map_err(|e| e.to_string())?;
            format!("Exported GLB ({} bytes) -> {}", bytes.len(), path_str)
        }
        "3mf" => {
            let bytes = export_3mf(scene)?;
            std::fs::write(path, &bytes).map_err(|e| e.to_string())?;
            format!("Exported 3MF ({} bytes) -> {}", bytes.len(), path_str)
        }
        "stl" => {
            let bytes = export_stl(scene);
            std::fs::write(path, &bytes).map_err(|e| e.to_string())?;
            format!("Exported STL ({} bytes) -> {}", bytes.len(), path_str)
        }
        "obj" => {
            let obj = export_obj(scene);
            std::fs::write(path, &obj).map_err(|e| e.to_string())?;
            format!("Exported OBJ ({} bytes) -> {}", obj.len(), path_str)
        }
        "svg" => {
            let svg = export_svg_blueprint(scene);
            std::fs::write(path, &svg).map_err(|e| e.to_string())?;
            format!("Exported SVG blueprint ({} bytes) -> {}", svg.len(), path_str)
        }
        "png" => {
            let png = render_named_view_png(scene, view, size)?;
            std::fs::write(path, &png).map_err(|e| e.to_string())?;
            format!("Rendered {} PNG ({} bytes) -> {}", view, png.len(), path_str)
        }
        "turntable" => {
            let files = render_turntable_frames(scene, path, frames, size)?;
            format!(
                "Rendered {} turntable frames ({}x{}) -> {}",
                files.len(),
                size,
                size,
                path_str
            )
        }
        other => return Err(format!("unsupported export format '{}'", other)),
    };
    Ok(msg)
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
    fn test_mcp_schema_strictly_under_400_tokens() {
        let tools = tools_list_json();
        let arr = tools.as_array().unwrap();
        assert_eq!(arr.len(), 4);
        let raw = serde_json::to_string(&tools).unwrap();
        let est_tokens = (raw.len() as f64 / 4.0).ceil() as usize;
        assert!(est_tokens < 400, "MCP schema too large: ~{} tokens", est_tokens);
    }

    #[test]
    fn test_mcp_eval_transactional_rollback_and_preview() {
        let mut history: Vec<Scene> = Vec::new();
        let ok_res = handle_tool_call(
            "eval",
            &json!({
                "code": "param s = 20 [10..50]\npart c = cube(s) | ground()",
                "params": { "s": 30 },
                "strict": true,
                "preview": true,
                "size": 128
            }),
            &mut history,
        )
        .expect("eval should pass");
        assert_eq!(ok_res.as_array().unwrap().len(), 2);
        assert_eq!(history.len(), 1);

        // Broken edit must preserve previous valid scene!
        let err = handle_tool_call("eval", &json!({ "code": "part bad = unknown_fn(1)" }), &mut history);
        assert!(err.is_err());
        assert_eq!(history.last().unwrap().parts[0].name, "c");

        // Second valid edit + undo restores first scene cleanly
        handle_tool_call("eval", &json!({ "code": "part d = sphere(12) | ground()" }), &mut history)
            .expect("second eval should pass");
        assert_eq!(history.last().unwrap().parts[0].name, "d");
        handle_tool_call("eval", &json!({ "undo": true }), &mut history)
            .expect("undo should succeed");
        assert_eq!(history.last().unwrap().parts[0].name, "c");
    }
}
