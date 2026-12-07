# AGENTS.md — Working in the SynMesh Repository

## Architecture (4 Pure-Rust Crates, 100% Apache-2.0)
- `crates/synmesh-core`: `Solid` (wrapping `manifold-rust`), full PBR `Material`, `Scene`, JSON Schema `ParamSpec`, DFM checks, and built-in 800-box fuzz + 400-hole benchmarks.
- `crates/synmesh-lang`: SynMesh-Pipe lexer, recursive-descent parser, evaluator with JSON `--params` overrides, compact LLM spec, and GBNF grammar.
- `crates/synmesh-export`: Zero-C-dependency exporters — glTF 2.0 `.glb` (PBR/transmission/emissive), multi-color `.3mf` ZIP, binary `.stl`, silhouette-complete `.svg` blueprint, pure-Rust `.png` encoder, 4-view studio software rasterizer, and 360-deg turntable renderer.
- `crates/synmesh-cli`: Single-binary CLI (`eval`, `render`, `turntable`, `draw`, `params`, `spec`, `bench`, `mcp`) and `~391`-token (`<400`) 4-tool stdio MCP server.

## Verification Commands
```bash
cargo test --workspace
cargo build --release
./target/release/synmesh bench
./target/release/synmesh eval --strict --render /tmp/check.png examples/02_acrylic_display_case.sm
```

## License Rule
All code in this repository MUST remain 100% clean-room Apache-2.0. Never copy GPL-licensed code or add copyleft dependencies.
