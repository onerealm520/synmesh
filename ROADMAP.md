# SynMesh Roadmap

SynMesh is built on a clear philosophy: **100% Apache-2.0 clean-room pure Rust, mathematically exact manifold CSG (`manifold-rust`), zero C++ bloat, and native + browser WASM parity.**

## Core Engineering Guardrails (Zero-Bloat Budgets)

| Constraint | Hard Budget | Why |
|---|---|---|
| **License & Supply Chain** | `100% Apache-2.0` (`0` GPL deps) | Commercial SaaS, web configurators, games, & closed clients |
| **Native CLI + MCP Binary** | `< 3.0 MB` release binary | Instant cold start in CI, containers, & local agent loops |
| **Browser / Edge WASM** | `< 1.0 MB` gzipped (zero imports) | Sub-second browser & Cloudflare Workers startup |
| **Core MCP Schema Tax** | `~530 tokens` w/ embedded DSL ref (`< 750` CI ceiling) | Minimal context overhead across all LLM labs |
| **Vertical Addons** | Pure-memory opt-in crates (`0 bytes` core impact) | One Rust core → Native CLI/`--mcp`, `npx` zero-install WASM CLI/`--mcp`, & Browser WASM |

---

## Shipped (`v0.1.5`) — Agent Ergonomics, Spatial Contracts & Edge WASM
- [x] **Spatial Engineering Contracts (`assert`)**: declarative `assert clearance(a, b) >= 0.3`, `grounded(s)`, `watertight(s)`, `intersects(a, b)` with automatic transactional rollback, exact delta diagnostics, & Levenshtein `did you mean` typo hints
- [x] **MCP Token & Loop Optimization** (`~530` measured tokens, CI-locked `< 750` ceiling): compact DSL cheat-sheet embedded in `eval`, zero-token-when-clean auto-lint, delta-first `observe()` folding for multi-part assemblies, `sync:` staleness tracking, O(1) `Arc` CoW `tx` (`checkpoint`/`rollback`), `export(paths=[])`, `catch_unwind` isolation, and `--log` JSONL session tracing
- [x] **Multi-Session WASM & Edge Parity** (`689 KB` gzipped zero-import WASM): concurrent `session_id` management with `WebAssembly.RuntimeError` trap self-recovery, plus `workerd` / `edge-light` / `browser` / `node` conditional exports in `packages/synmesh`
- [x] **Zero-Friction Sharing & Onboarding**: zero-backend `#code=` shareable Playground URLs + [`docs/agent-setup.md`](docs/agent-setup.md) one-prompt onboarding runbook for Claude Code, Cursor, Codex, and Antigravity

## Shipped (`v0.1.0`)
- [x] **Guaranteed-Manifold CSG Kernel** (`manifold-rust` + `clipper2-rust`): `800/800` coplanar box fuzz pass (`0` drift, max rel err `9.13e-16`), `400`-hole perforated plate in `~108 ms` (`genus=400`)
- [x] **Compact `SynMesh-Pipe` DSL + GBNF Grammar**: first-class `param` JSON Schema, `def` macros, `[expr for i in range(n)]` list comprehensions, `if/then/else`, `and/or/not`, `metric`, `section`, `clearance`
- [x] **Modeling Primitives & Deformations**: `box`, `rounded_box`, `cyl`, `cone`, `sphere`, `torus`, `gear`, `thread`, `arc_tube`, `pipe`, `loft`, `extrude2d(holes=)`, `revolve`, `hull`, `text3d`, contour `shell`, `deform("bend"|"twist"|"taper")`, `bisect`, `bezier`
- [x] **Universal Import & Export**: Import `.stl / .obj / .glb`; Export indexed smooth/hard `.glb` (PBR + `KHR_materials_transmission` + `KHR_materials_ior` + `KHR_materials_emissive_strength` + `baseColorTexture`), multi-color Bambu `.3mf`, `.stl`, `.obj`, silhouette-complete `.svg`
- [x] **Zero-GPU Pure-Rust Renderer**: PBR highlights, glass Fresnel, HDR bloom, 4-view (`quad`) & single-view studio `.png`, plus 360° turntable sequences (`synmesh turntable`)
- [x] **AI Agent Native**: 4-tool stdio/WASM MCP server (`npx -y synmesh mcp`), `SKILL.md`, `llms.txt`, `AGENTS.md`
- [x] **Zero-Install Distribution**: `2.7 MB` native binary + zero-import WASM (`packages/synmesh` npm CLI/MCP/ESM + live GitHub Pages browser playground)

---

## Next Up (`v0.2.0`) — Core Geometry & Analytic STEP (Contributions Welcome!)
- [ ] **Pure-Rust Analytic B-Rep STEP Export (ISO 10303-21 AP214)**: zero-C++ `AnalyticRegistry` sidecar leveraging `manifold-rust` native `MeshGL64` provenance (`original_id`, exact 3×4 `run_transform`, `face_id`) to lift `Plane`, `Cylinder`, `Cone`, `Sphere`, and `Torus` into watertight `MANIFOLD_SOLID_BREP` & `BREP_WITH_VOIDS` solids (parametric-domain outer/inner loop classification, exact `LINE`/`CIRCLE`/`ELLIPSE` + damped Gauss-Newton `B_SPLINE_CURVE`, pure-Rust `BRepCheck` suite) — identical across native CLI and browser WASM
- [ ] **Next-Gen Semantic Selectors & Per-Face Materials**: scale-adaptive tolerances, signed dihedral predicates (`convex`, `concave`), 2D signed-area loop separation (`outer_rim`, `hole_rim`), G1 tangent edge chains (`chain`), and `face_id`-backed multi-material solids
- [ ] **High-Precision Modeling Ops**:
  - `clipper2`-backed outer + hole-rim multi-segment `bevel` / `chamfer` & locally-clamped 3D `bevel`
  - Holonomy-compensated, arc-length parameterized `sweep(profile2d, path3d, miter="sharp"|"bevel"|"round")`
  - Continuous semi-sharp crease OpenSubdiv `subsurf` & helical-shear `thread` (unlimited turns, ISO `6g`/`6H`)
  - Crease-preserving QEM `decimate` & direct half-space `bisect`
- [ ] **Renderer, Blueprint & GLB Turbo**:
  - `< 3 ms` Pineda incremental rasterizer + thread-local buffer pooling + smooth normal shading + streaming L1 PNG (preserving full PBR/Glass/Bloom fidelity)
  - Hybrid SVG blueprints combining `Manifold::project()` exact silhouettes with Z-buffered Hidden-Line Removal (HLR) internal feature lines & ISO view
  - `u16` adaptive index compression, sRGB→Linear compliance, material/mesh deduplication, & `EXT_mesh_gpu_instancing` in `.glb`, plus Simplicial-LDLT LSCM/ARAP `unwrap()`

---

## 3D Printing Addon (`v0.2.5`) — Opt-In (`0 bytes` core impact)
- [ ] **`synmesh-print` (Pure-Memory Core → Native CLI/`--mcp` + `npx -y synmesh-print` Zero-Install CLI/`--mcp` + Browser WASM)**:
  - Shared `TriBvh` spatial accelerator powering 9 pure-Rust DFM checks (overhangs, dual-prong floating islands, bridge span vs cantilever, multi-ray thin-wall thickness, bed adhesion & CoM stability, build volume + exclusion zones, multi-part clearance, AMS/MMU swap & purge estimation)
  - 18+ mainstream printer profiles, 9 material profiles, & CNC Kitchen/Voron heat-set insert boss validation (extensible via JSON)
  - MBR rotating-calipers auto-orientation + Bambu/Orca/Prusa multi-color `.3mf` metadata packaging
  - **Live Browser Playground Integration**: interactive 360° WebGL DFM heatmap + 4-view diagnostic PNG + `param`-aware fix suggestions

---

## Mechanical CAD Addon & Commerce SDK (`v0.3.0+`)
- [ ] **Opt-In `synmesh-cad` (Pure-Memory Core → Native CLI/`--mcp` + `npx -y synmesh-cad` Zero-Install CLI/`--mcp` + Browser WASM)**:
  - Pure-Rust STEP importer with `ITEM_DEFINED_TRANSFORMATION` assembly transforms, rational NURBS weights, true Cox-de Boor curve evaluation, & `clipper2`-based `(u, v)` trimmed surface tessellation
  - Exact lookup-table ISO 286-2 hole/shaft fits (`H7/g6`, bearing seats), metric fastener library, BVH-accelerated surface probes & named anchors, and undercut/pocket CNC machinability DFM
- [ ] **Web Configurator SDK (`@synmesh/react` / `<synmesh-viewer>`)**: drop-in Apache-2.0 parametric 3D configurator with live volume/area pricing & instant client-side `.3mf` / `.glb` / `.step` export
- [ ] **Video Pipeline Integration**: direct WebM/GIF/MP4 encoding & animated camera keyframe tracks
