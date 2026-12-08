# SynMesh

<p align="center">
  <a href="https://onerealm520.github.io/synmesh/">
    <img src="assets/demo.gif" alt="SynMesh — Pure-Rust WASM Parametric CAD Playground" width="100%" />
  </a>
</p>

<p align="center">
  <a href="https://onerealm520.github.io/synmesh/"><img src="https://img.shields.io/badge/Live%20Playground-WASM%20689KB-0ea5e9?style=flat-square" alt="Live Browser Playground" /></a>
  <a href="https://www.npmjs.com/package/synmesh"><img src="https://img.shields.io/npm/v/synmesh?style=flat-square&color=cb3837" alt="npm" /></a>
  <a href="https://crates.io/crates/synmesh"><img src="https://img.shields.io/crates/v/synmesh?style=flat-square&color=dea584" alt="crates.io" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-22c55e?style=flat-square" alt="Apache-2.0" /></a>
</p>

**Parametric CAD kernel, pipe DSL, and `<550`-token MCP server in 100% Pure Rust (`Apache-2.0`, zero C++, native + 689 KB browser/edge WASM).**

**[Try the Live Browser Playground (Zero Install + `#code=` URL Sharing) →](https://onerealm520.github.io/synmesh/)**

SynMesh pairs a compact declarative DSL (`param` JSON Schema, `def` macros, list comprehensions, `assert` spatial contracts) with a guaranteed-manifold CSG kernel (`manifold-rust`) and multi-format exporters (`.glb`, `.3mf`, `.stl`, `.obj`, silhouette-complete `.svg`, zero-GPU 4-view `.png`). Ships as a **`2.7 MB`** native binary or a **`689 KB`** gzipped zero-import WASM module.

---

## Why SynMesh?

Building 3D-printable parts, browser configurators, or LLM/agent CAD loops usually forces painful trade-offs:
- **GUI-heavy pipelines (e.g. Blender + MCP)**: ~1 GB install, GPU/GUI dependencies, slow cold starts, and large MCP tool schemas.
- **Copyleft or slow CSG engines**: GPL licensing blocks embedding in commercial web apps and SaaS; iterative boolean kernels stall on high-hole-count plates or produce non-manifold edges on coplanar faces.

**SynMesh** keeps the ergonomics of a concise pipe DSL while delivering watertight manifold CSG, instant browser WASM execution, DFM contact-graph linting, and permissive **Apache-2.0** licensing.

### Verified Benchmarks (`cargo build --release`, Apple Silicon)

| Benchmark / Metric | SynMesh `0.1.5` (Measured) | Notes |
|---|---|---|
| **License & Dependency Tree** | **`Apache-2.0`** (`34/34` permissive deps, `0` GPL) | Safe for commercial SaaS, games, & browser WASM |
| **Footprint (Native / WASM)** | **`2.7 MB`** native · **`689 KB`** gzipped WASM (`2.1 MB` raw) | Instant cold start in CI, Cloudflare Workers (`workerd`), & browsers |
| **800-Box Coplanar CSG Fuzz** | **`800/800` passed** (`0` non-manifold, `0` drift, max rel err `9.13e-16`, **`82.8 ms`**) | Exact watertight booleans on aligned assemblies |
| **400-Hole Perforated Plate** | **`107.9 ms`** (`WT=true`, exact `genus=400`, `27,212` tris) | Single-threaded native (`~240 ms` in browser WASM) |
| **Indexed GLB Compression** | **`1.2 MB`** (down from `2.5 MB` flat, **-52%**) | Crease-angle (35°) smooth/hard normals + index sharing |
| **MCP Server Schema Overhead** | **`~530 tokens`** (`2,118` bytes JSON w/ embedded DSL ref; `<750` CI cap) | 1-turn `eval(out=[])`, `checkpoint`/`rollback`, delta-first `observe()` |
| **Zero-GPU 360° Turntable** | **`108.0 ms`** for 12 frames (`320×320`) | Headless CI / agent visual inspection |
| **Quality Gates** | **`18/18` unit tests PASS · `0` clippy warnings (`-D warnings`)** | CI-verified across all 5 crates |

Reproduce these exact numbers on your machine anytime:

```bash
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release -p synmesh-cli
./target/release/synmesh bench
```

---

## Live Browser WASM Playground (Zero Backend)

👉 **Try it live right now in your browser:** **https://onerealm520.github.io/synmesh/**

Or run the interactive Three.js PBR + Glass Transmission + HDR Bloom playground locally (auto-deployed via [`.github/workflows/pages.yml`](.github/workflows/pages.yml) to GitHub Pages):

```bash
cargo build --release -p synmesh-wasm --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/synmesh_wasm.wasm playground/synmesh.wasm
python3 -m http.server 8765 --directory playground
# Open http://localhost:8765/
```

Features inside [playground/index.html](playground/index.html):
- Live `SynMesh-Pipe` editor + **auto-generated sliders & dropdowns** from `param` JSON Schema
- Interactive **3D PBR + Glass + Half-Res Bloom** viewport with **render-on-demand (0% idle CPU/GPU)**
- One-click switching between **3D PBR**, **Zero-GPU 4-View Studio PNG**, and **Vector SVG Blueprint**
- Instant client-side downloads for `.glb`, `.3mf`, `.stl`, `.svg` + **⚡ Live Browser Bench** (`800`-box fuzz + `400`-hole plate right inside your tab!) + **🔗 Share** (`#code=` zero-backend deflated URLs)

---

## 30-Second Quickstart

### Option 1 — Zero-Install via npm WASM (`synmesh`, ~689 KB gzip, Node / Edge / `workerd`)

```bash
# Run live 800-box fuzz + 400-hole benchmark in WASM
npx -y synmesh bench

# Evaluate, lint, render 4-view PNG, and export GLB / 3MF
npx -y synmesh eval --strict \
  --out out/thruster.glb --out out/thruster.3mf --render out/thruster.png \
  examples/07_scifi_thruster_loft_pipe.sm
```

### Option 2 — Native Single Binary (`2.7 MB`, Pure Rust)

```bash
cargo install synmesh
synmesh bench
synmesh eval --strict \
  --out out/thruster.glb \
  --out out/thruster.3mf \
  --render out/thruster_4view.png \
  --draw out/thruster_blueprint.svg \
  examples/07_scifi_thruster_loft_pipe.sm
```

### 2. Override Parametric Designs via JSON (Web Configurators & AI Loops)

```bash
# Export standard JSON Schema for web sliders / Shopify apps / MCP tools
./target/release/synmesh params examples/02_acrylic_display_case.sm

# Re-evaluate with custom JSON parameters in ~1.5 ms
./target/release/synmesh eval --strict \
  --params '{"width":300,"led_color":"neon_pink","base_finish":"oak_wood"}' \
  --out out/custom_case.glb \
  --render out/custom_case_4view.png \
  examples/02_acrylic_display_case.sm
```

### 3. Render 360° Turntable Video Frames (FFmpeg-Ready)

```bash
./target/release/synmesh turntable --frames 36 --size 512 \
  --out-dir out/turntable \
  examples/03_cyberpunk_neon_sign.sm

ffmpeg -y -framerate 24 -i out/turntable/frame_%04d.png -pix_fmt yuv420p turntable.mp4
```

### 4. Connect to Claude Code / Codex / Cursor / Antigravity via MCP

**One-prompt agent setup** (paste into Claude Code, Cursor, Codex, or Antigravity):
```text
Fetch https://raw.githubusercontent.com/onerealm520/synmesh/main/docs/agent-setup.md, read all of it through the end marker, and set up SynMesh for me.
```

Or add the zero-install WASM MCP directly (`npx -y synmesh mcp`, or point to native `synmesh mcp`):

```json
{
  "mcpServers": {
    "synmesh": {
      "command": "npx",
      "args": ["-y", "synmesh", "mcp"]
    }
  }
}
```

The MCP server exposes just **4 tools (~530 tokens total with embedded DSL cheat-sheet; CI cap `<750`)**:
- `eval` — Evaluate `SynMesh-Pipe` with optional `params`, `strict`, `assert` contracts, zero-token-when-clean auto `lint`, delta-first multi-part summaries, `checkpoint`/`rollback`/`undo`, `sync:` staleness alerts, and inline `preview: true` + `out[]`.
- `inspect` — Query full scene or focused single-part DFM, bbox, metrics, `section_z` cross-sections, or `clearance_with`.
- `params` — Fetch standard JSON Schema + current resolved values.
- `export` — Batch export (`path` or `paths[]`) to `.glb`, `.3mf`, `.stl`, `.svg`, `.png` (returned inline as image), or `turntable` frame sequences.

### 5. Constrained Decoding for Local LLMs (`llama.cpp` / `vLLM`)

```bash
./target/release/synmesh spec --gbnf > synmesh.gbnf
# Or use grammar/synmesh.gbnf directly
```

---

## SynMesh-Pipe DSL Example (`loft` + contour `shell` + 3D `pipe` + HDR emissive)

```text
param nozzle_h = 90 [50..140 step 5] "Nozzle Height" "mm"
param bell_r = 34 [22..48 step 2] "Exit Bell Radius" "mm"
param glow = "neon_cyan" ["neon_cyan", "neon_pink", "neon_amber"] "Plasma Core"

part bell = loft([
  (0, bell_r), (nozzle_h * 0.35, bell_r * 0.72),
  (nozzle_h * 0.68, bell_r * 0.44), (nozzle_h, bell_r * 0.62)
], segs=40) | shell(3.2, floor=5.0) | ground() | mat("brushed_steel")

part plasma_core = sphere(bell_r * 0.34, segs=32) | move(0, 0, nozzle_h * 0.64) | mat(glow)

let p = pipe([
  (bell_r * 0.72, 0, nozzle_h * 0.92), (bell_r * 1.08, 0, nozzle_h * 0.85),
  (bell_r * 1.12, 0, nozzle_h * 0.38), (bell_r * 0.88, 0, nozzle_h * 0.16)
], r=3.2, segs=16)
part coolant_pipes = p | add(p | rotate(0, 0, 120)) | add(p | rotate(0, 0, 240)) | mat("gold")
```

---

## Workspace Architecture (5 Pure-Rust Crates)

| Crate | Purpose |
|---|---|
| `crates/synmesh-core` | `Solid` (`manifold-rust`), contour `shell`, `pipe`, `loft`, STL import, full PBR `Material`, `Scene`, JSON Schema `ParamSpec`, DFM, 800-box fuzz & 400-hole benchmarks |
| `crates/synmesh-lang` | `SynMesh-Pipe` lexer/parser/evaluator (`and/or/not`, JSON `--params` overrides), compact LLM spec, GBNF grammar |
| `crates/synmesh-export` | Pure-Rust indexed `.glb` (35° smooth/hard normals, PBR/transmission/emissive/textures), multi-color `.3mf` ZIP, binary `.stl`, silhouette-complete `.svg`, pure-Rust `.png`, 4-view studio & 360° turntable software rasterizer |
| `crates/synmesh-cli` | Single-binary CLI + `~530`-token (`<750` cap) 4-tool stdio JSON-RPC 2.0 MCP server + `--log` JSONL |
| `crates/synmesh-wasm` | Zero-import `cdylib` (`wasm32-unknown-unknown`, `689 KB` gzip) multi-session WASM + `workerd`/Edge parity |

---

## Roadmap & License

See [ROADMAP.md](ROADMAP.md) for planned v0.2 features (`bevel`, `subsurf`, LSCM `unwrap`, `synmesh-print`).

Licensed under the **Apache License, Version 2.0** ([LICENSE](LICENSE)). Free for personal, academic, indie game, and commercial SaaS/WASM use.
