# SynMesh Roadmap

SynMesh is built on a clear philosophy: **100% Apache-2.0 clean-room pure Rust, mathematically exact manifold CSG (`manifold-rust`), zero C++ bloat, and native + browser WASM parity.**

## Shipped (`v0.1.0`)
- [x] **Guaranteed-Manifold CSG Kernel** (`manifold-rust` + `clipper2-rust`): `800/800` coplanar box fuzz pass (`0` drift, max rel err `9.13e-16`), `400`-hole perforated plate in `~108 ms` (`genus=400`)
- [x] **Compact `SynMesh-Pipe` DSL + GBNF Grammar**: `param` JSON Schema, `def` macros, `[expr for i in range(n)]` list comprehensions, `and/or/not`, `metric`, `section`, `clearance`
- [x] **Modeling Primitives & Deformations**: `box`, `rounded_box`, `cyl`, `cone`, `sphere`, `torus`, `gear`, `thread`, `arc_tube`, `pipe`, `loft`, `extrude2d(holes=)`, `revolve`, `hull`, `text3d`, contour `shell`, `deform("bend"|"twist"|"taper")`, `bisect`, `bezier`
- [x] **Universal Import & Export**: Import `.stl / .obj / .glb`; Export indexed smooth/hard `.glb` (PBR + `KHR_materials_transmission` + `KHR_materials_ior` + `KHR_materials_emissive_strength` + `baseColorTexture`), multi-color Bambu `.3mf`, `.stl`, `.obj`, silhouette-complete `.svg`
- [x] **Zero-GPU Pure-Rust Renderer**: SSAO-lite 4-view (`quad`) & single-view (`front|back|right|left|top|iso`) studio `.png` + 360° turntable video sequences (`synmesh turntable`)
- [x] **AI Agent Native**: `<420`-token 4-tool MCP server with 1-turn fused `eval(out=[])`, inline preview PNG, transactional rollback + `undo` stack, pairwise contact-graph `lint`, `SKILL.md`, `llms.txt`, `AGENTS.md`
- [x] **Zero-Install Distribution**: `2.7 MB` native binary + `660 KB` gzipped zero-import WASM (`packages/synmesh` npm CLI/MCP/ESM + live GitHub Pages browser playground)

## Next Up (`v0.2.0`) — Contributions Welcome!
- [ ] **3D Topological Edge Bevel / Chamfer**: semantic edge selectors (`vertical`, `top_rim`, `bottom_rim`, `sharp`) on arbitrary manifold solids
- [ ] **Catmull-Clark Subdivision (`subsurf`) & Arbitrary-Profile `sweep(profile2d, path3d)`**
- [ ] **LSCM UV Unwrapping (`unwrap()`)** for game-ready textured assets
- [ ] **Delta-First MCP Scene Diffs** for large 20+ part assemblies
- [ ] **Opt-in 3D Print Addon (`synmesh-print`)**: overhang angle heatmaps, thin-wall detection, and automatic print-bed orientation

## Future (`v0.3.0+`)
- [ ] **Web Configurator SDK (`@synmesh/react` / Shopify App starter)**: drop-in parametric 3D configurator with live pricing & instant `.3mf`/`.glb` export
- [ ] **Video Pipeline Integration**: direct WebM/GIF/MP4 encoding & animated camera keyframe tracks
- [ ] **STEP Export Addon (`synmesh-cad`)**: optional separate crate for CNC / SolidWorks / Fusion 360 interoperability
