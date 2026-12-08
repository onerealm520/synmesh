mod mcp;

use synmesh_core::{run_400_hole_plate_bench, run_coplanar_fuzz_800, Scene};
use synmesh_export::{
    export_3mf, export_glb, export_obj, export_stl, export_svg_blueprint, render_named_view_png,
    render_turntable_frames,
};
use synmesh_lang::{eval_script, COMPACT_SPEC, GBNF_GRAMMAR};
use serde_json::{Map as JsonMap, Value as JsonValue};
use std::io::Read;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        print_help();
        return ExitCode::SUCCESS;
    }

    let res = match args[1].as_str() {
        "eval" => cmd_eval(&args[2..]),
        "render" => cmd_render(&args[2..]),
        "turntable" => cmd_turntable(&args[2..]),
        "draw" => cmd_draw(&args[2..]),
        "lint" => cmd_lint(&args[2..]),
        "params" => cmd_params(&args[2..]),
        "spec" => cmd_spec(&args[2..]),
        "bench" => cmd_bench(),
        "mcp" => cmd_mcp(&args[2..]),
        "-h" | "--help" | "help" => {
            print_help();
            Ok(())
        }
        "-V" | "--version" => {
            println!("synmesh {} (Apache-2.0, pure-Rust manifold-rust)", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        other => Err(format!("unknown subcommand '{}'. Run `synmesh --help`.", other)),
    };

    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {}", e);
            ExitCode::FAILURE
        }
    }
}

fn print_help() {
    println!(
        r#"SynMesh {} — AI-Agent-Native Headless 3D Engine (Apache-2.0, Pure Rust)

USAGE:
  synmesh eval [OPTIONS] <file|->        Evaluate script, check DFM, optionally export/render/draw
  synmesh render --out <png> <file|->    Zero-GPU 4-view studio PNG preview
  synmesh turntable --out-dir <dir> <f>  Render 360-deg video frame sequence (FFmpeg-ready)
  synmesh draw --out <svg> <file|->      Silhouette-complete 3-view orthographic SVG blueprint
  synmesh lint [--json] <file|->         Deterministic craftsmanship lint + pairwise contact graph
  synmesh params <file|->                Export JSON Schema for all declared `param` sliders/enums
  synmesh spec [--gbnf]                  Print compact LLM DSL spec (or GBNF constrained grammar)
  synmesh bench                          Run live 800-box coplanar fuzz + 400-hole CSG benchmark
  synmesh mcp [--log <file.jsonl>]       Start <750-token 4-tool MCP server over stdio JSON-RPC 2.0

COMMON OPTIONS:
  --strict                             Fail on non-watertight solids or out-of-range params
  --params '<json>'                    Override declared params with JSON object
  --params-file <path.json>            Load param overrides from JSON file
  --out <file.glb|.3mf|.stl>           Export 3D geometry (GLB PBR/Glass/LED, 3MF, or STL)
  --render <preview.png>               Also render 4-view PNG preview
  --draw <blueprint.svg>               Also export orthographic SVG blueprint
  --size <px>                          Panel/frame resolution (default: 400 / 512)
  --frames <n>                         Turntable frame count (default: 24)
  --json                               Print machine-readable JSON report"#,
        env!("CARGO_PKG_VERSION")
    );
}

fn load_source(path_arg: &str) -> Result<String, String> {
    if path_arg == "-" {
        let mut buf = String::new();
        std::io::stdin()
            .read_to_string(&mut buf)
            .map_err(|e| e.to_string())?;
        Ok(buf)
    } else {
        std::fs::read_to_string(path_arg)
            .map_err(|e| format!("failed to read '{}': {}", path_arg, e))
    }
}

fn parse_params_json(raw: &str) -> Result<JsonMap<String, JsonValue>, String> {
    let v: JsonValue =
        serde_json::from_str(raw).map_err(|e| format!("invalid --params JSON: {}", e))?;
    v.as_object()
        .cloned()
        .ok_or_else(|| "--params must be a JSON object".to_string())
}

fn export_by_ext(scene: &Scene, out_path: &str) -> Result<usize, String> {
    let path = Path::new(out_path);
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let bytes = match ext.as_str() {
        "glb" => export_glb(scene)?,
        "3mf" => export_3mf(scene)?,
        "stl" => export_stl(scene),
        "obj" => export_obj(scene).into_bytes(),
        "svg" => export_svg_blueprint(scene).into_bytes(),
        "png" => render_named_view_png(scene, "quad", 400)?,
        other => {
            return Err(format!(
                "unsupported output extension '.{}' (use .glb, .3mf, .stl, .obj, .svg, .png)",
                other
            ))
        }
    };
    let len = bytes.len();
    std::fs::write(path, bytes).map_err(|e| format!("failed to write '{}': {}", out_path, e))?;
    Ok(len)
}

fn cmd_eval(args: &[String]) -> Result<(), String> {
    let mut strict = false;
    let mut as_json = false;
    let mut out_paths: Vec<String> = Vec::new();
    let mut render_path: Option<String> = None;
    let mut view = String::from("quad");
    let mut draw_path: Option<String> = None;
    let mut size = 400u32;
    let mut overrides: Option<JsonMap<String, JsonValue>> = None;
    let mut input: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--strict" => strict = true,
            "--json" => as_json = true,
            "--out" | "-o" => {
                i += 1;
                out_paths.push(args.get(i).ok_or("--out requires a path")?.clone());
            }
            "--render" => {
                i += 1;
                render_path = Some(args.get(i).ok_or("--render requires a path")?.clone());
            }
            "--view" => {
                i += 1;
                view = args.get(i).ok_or("--view requires quad|front|back|right|left|top|iso")?.clone();
            }
            "--draw" => {
                i += 1;
                draw_path = Some(args.get(i).ok_or("--draw requires a path")?.clone());
            }
            "--size" => {
                i += 1;
                size = args
                    .get(i)
                    .ok_or("--size requires integer")?
                    .parse()
                    .map_err(|_| "invalid --size")?;
            }
            "--params" => {
                i += 1;
                let raw = args.get(i).ok_or("--params requires JSON")?;
                overrides = Some(parse_params_json(raw)?);
            }
            "--params-file" => {
                i += 1;
                let p = args.get(i).ok_or("--params-file requires a path")?;
                let raw = std::fs::read_to_string(p).map_err(|e| e.to_string())?;
                overrides = Some(parse_params_json(&raw)?);
            }
            arg if !arg.starts_with('-') || arg == "-" => {
                input = Some(arg.to_string());
            }
            other => return Err(format!("unknown option '{}'", other)),
        }
        i += 1;
    }

    let src = load_source(input.as_deref().ok_or("eval requires <file|->")?)?;
    let t0 = Instant::now();
    let scene = eval_script(&src, overrides.as_ref(), strict)?;
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;

    for out in &out_paths {
        let bytes = export_by_ext(&scene, out)?;
        if !as_json {
            eprintln!("wrote {} ({} bytes)", out, bytes);
        }
    }
    if let Some(ref rpath) = render_path {
        let png = render_named_view_png(&scene, &view, size)?;
        if let Some(parent) = Path::new(rpath).parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(rpath, &png).map_err(|e| e.to_string())?;
        if !as_json {
            eprintln!("rendered 4-view {} ({} bytes)", rpath, png.len());
        }
    }
    if let Some(ref dpath) = draw_path {
        let svg = export_svg_blueprint(&scene);
        if let Some(parent) = Path::new(dpath).parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(dpath, &svg).map_err(|e| e.to_string())?;
        if !as_json {
            eprintln!("wrote blueprint {} ({} bytes)", dpath, svg.len());
        }
    }

    let report = scene.eval_report(elapsed_ms);
    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
        );
    } else {
        println!("{}", report.compact_summary());
    }
    Ok(())
}

fn cmd_render(args: &[String]) -> Result<(), String> {
    let mut out = String::from("preview.png");
    let mut view = String::from("quad");
    let mut size = 400u32;
    let mut overrides = None;
    let mut input = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" | "-o" => {
                i += 1;
                out = args.get(i).ok_or("--out requires path")?.clone();
            }
            "--view" => {
                i += 1;
                view = args.get(i).ok_or("--view requires quad|front|back|right|left|top|iso")?.clone();
            }
            "--size" => {
                i += 1;
                size = args
                    .get(i)
                    .ok_or("--size requires int")?
                    .parse()
                    .map_err(|_| "invalid --size")?;
            }
            "--params" => {
                i += 1;
                overrides = Some(parse_params_json(
                    args.get(i).ok_or("--params requires JSON")?,
                )?);
            }
            arg if !arg.starts_with('-') || arg == "-" => input = Some(arg.to_string()),
            other => return Err(format!("unknown option '{}'", other)),
        }
        i += 1;
    }
    let src = load_source(input.as_deref().ok_or("render requires <file|->")?)?;
    let t0 = Instant::now();
    let scene = eval_script(&src, overrides.as_ref(), false)?;
    let png = render_named_view_png(&scene, &view, size)?;
    if let Some(parent) = Path::new(&out).parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&out, &png).map_err(|e| e.to_string())?;
    println!(
        "Rendered 4-view {} ({}x{}, {} bytes) in {:.1}ms",
        out,
        size * 2,
        size * 2,
        png.len(),
        t0.elapsed().as_secs_f64() * 1000.0
    );
    Ok(())
}

fn cmd_turntable(args: &[String]) -> Result<(), String> {
    let mut out_dir = String::from("frames");
    let mut frames = 24usize;
    let mut size = 480u32;
    let mut overrides = None;
    let mut input = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out-dir" | "-o" => {
                i += 1;
                out_dir = args.get(i).ok_or("--out-dir requires path")?.clone();
            }
            "--frames" => {
                i += 1;
                frames = args
                    .get(i)
                    .ok_or("--frames requires int")?
                    .parse()
                    .map_err(|_| "invalid --frames")?;
            }
            "--size" => {
                i += 1;
                size = args
                    .get(i)
                    .ok_or("--size requires int")?
                    .parse()
                    .map_err(|_| "invalid --size")?;
            }
            "--params" => {
                i += 1;
                overrides = Some(parse_params_json(
                    args.get(i).ok_or("--params requires JSON")?,
                )?);
            }
            arg if !arg.starts_with('-') || arg == "-" => input = Some(arg.to_string()),
            other => return Err(format!("unknown option '{}'", other)),
        }
        i += 1;
    }
    let src = load_source(input.as_deref().ok_or("turntable requires <file|->")?)?;
    let t0 = Instant::now();
    let scene = eval_script(&src, overrides.as_ref(), false)?;
    let files = render_turntable_frames(&scene, Path::new(&out_dir), frames, size)?;
    println!(
        "Rendered {} turntable frames ({}x{}) -> {}/ in {:.1}ms\nFFmpeg command: ffmpeg -y -framerate 24 -i {}/frame_%04d.png -pix_fmt yuv420p turntable.mp4",
        files.len(),
        size,
        size,
        out_dir,
        t0.elapsed().as_secs_f64() * 1000.0,
        out_dir
    );
    Ok(())
}

fn cmd_draw(args: &[String]) -> Result<(), String> {
    let mut out = String::from("blueprint.svg");
    let mut overrides = None;
    let mut input = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" | "-o" => {
                i += 1;
                out = args.get(i).ok_or("--out requires path")?.clone();
            }
            "--params" => {
                i += 1;
                overrides = Some(parse_params_json(
                    args.get(i).ok_or("--params requires JSON")?,
                )?);
            }
            arg if !arg.starts_with('-') || arg == "-" => input = Some(arg.to_string()),
            other => return Err(format!("unknown option '{}'", other)),
        }
        i += 1;
    }
    let src = load_source(input.as_deref().ok_or("draw requires <file|->")?)?;
    let scene = eval_script(&src, overrides.as_ref(), false)?;
    let svg = export_svg_blueprint(&scene);
    if let Some(parent) = Path::new(&out).parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&out, &svg).map_err(|e| e.to_string())?;
    println!("Wrote silhouette-complete SVG blueprint {} ({} bytes)", out, svg.len());
    Ok(())
}

fn cmd_lint(args: &[String]) -> Result<(), String> {
    let mut as_json = false;
    let mut overrides = None;
    let mut input = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => as_json = true,
            "--params" => {
                i += 1;
                overrides = Some(parse_params_json(
                    args.get(i).ok_or("--params requires JSON")?,
                )?);
            }
            arg if !arg.starts_with('-') || arg == "-" => input = Some(arg.to_string()),
            other => return Err(format!("unknown option '{}'", other)),
        }
        i += 1;
    }
    let src = load_source(input.as_deref().ok_or("lint requires <file|->")?)?;
    let scene = eval_script(&src, overrides.as_ref(), false)?;
    let lint = scene.lint();
    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&lint).map_err(|e| e.to_string())?
        );
    } else {
        println!("{}", lint.compact_summary());
    }
    Ok(())
}

fn cmd_params(args: &[String]) -> Result<(), String> {
    let input = args
        .first()
        .ok_or("params requires <file|->")?;
    let src = load_source(input)?;
    let scene = eval_script(&src, None, false)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&scene.params_json_schema()).map_err(|e| e.to_string())?
    );
    Ok(())
}

fn cmd_spec(args: &[String]) -> Result<(), String> {
    if args.iter().any(|a| a == "--gbnf") {
        print!("{}", GBNF_GRAMMAR);
    } else {
        print!("{}", COMPACT_SPEC);
    }
    Ok(())
}

fn cmd_mcp(args: &[String]) -> Result<(), String> {
    let mut log_path: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--log" {
            i += 1;
            log_path = Some(
                args.get(i)
                    .ok_or("--log requires a file path")?
                    .to_string(),
            );
        } else {
            return Err(format!("unknown mcp option '{}'", args[i]));
        }
        i += 1;
    }
    mcp::run_mcp_stdio(log_path.as_deref())
}

fn cmd_bench() -> Result<(), String> {
    println!(
        "=== SynMesh {} Live Benchmark Suite (Pure Rust, manifold-rust 0.19.6) ===\n",
        env!("CARGO_PKG_VERSION")
    );

    let fuzz = run_coplanar_fuzz_800();
    println!(
        "[1] 800-Box Coplanar CSG Fuzz (axis-aligned touching/coplanar solids)\n    Passed:        {}/{}\n    Non-manifold:  {}\n    Volume drift:  {} (max rel err: {:.2e})\n    Elapsed:       {:.1} ms\n",
        fuzz.passed,
        fuzz.total_cases,
        fuzz.non_manifold_failures,
        fuzz.volume_drift_failures,
        fuzz.max_rel_vol_error,
        fuzz.elapsed_ms
    );

    let plate = run_400_hole_plate_bench();
    println!(
        "[2] 400-Hole Perforated Plate (20x20 grid boolean stress test)\n    Watertight:    {}\n    Genus:         {} (expected 400)\n    Triangles:     {}\n    Elapsed:       {:.1} ms\n",
        plate.watertight, plate.genus, plate.triangles, plate.elapsed_ms
    );

    let tools_str = serde_json::to_string(&mcp::tools_list_json()).unwrap_or_default();
    let est_tokens = (tools_str.len() as f64 / 4.0).ceil() as usize;
    println!(
        "[3] MCP Server Schema Overhead\n    Tool count:    4 (eval, inspect, params, export)\n    Schema bytes:  {} bytes\n    Est. tokens:   ~{} tokens (<750 ceiling w/ embedded DSL: {})",
        tools_str.len(),
        est_tokens,
        est_tokens < 750
    );
    Ok(())
}
