# SynMesh Roadmap

SynMesh is built on a clear philosophy: **100% Apache-2.0 clean-room pure Rust, mathematically exact manifold CSG (`manifold-rust`), zero C++ bloat, and native + browser WASM parity.**

## Shipped (`v0.1.0`)
- [x] **Guaranteed-Manifold CSG Kernel** (`manifold-rust` + `clipper2-rust`): `800/800` coplanar box fuzz pass (`0` drift, max rel err `9.13e-16`), `400`-hole perforated plate in `~108 ms` (`genus=400`)
- [x] **Compact `SynMesh-Pipe` DSL + GBNF Grammar**: first-class `param` JSON Schema, `def` macros, `[expr for i in range(n)]` list comprehensions, `and/or/not`, `metric`, `section`, `clearance`
- [x] **Modeling Primitives & Deformations**: `box`, `rounded_box`, `cyl`, `cone`, `sphere`, `torus`, `gear`, `thread`, `arc_tube`, `pipe`, `loft`, `extrude2d(holes=)`, `revolve`, `hull`, `text3d`, contour `shell`, `deform("bend"|"twist"|"taper")`, `bisect`, `bezier`
- [x] **Universal Import & Export**: Import `.stl / .obj / .glb`; Export indexed smooth/hard `.glb` (PBR + `KHR_materials_transmission` + `KHR_materials_ior` + `KHR_materials_emissive_strength` + `baseColorTexture`), multi-color Bambu `.3mf`, `.stl`, `.obj`, silhouette-complete `.svg`
- [x] **Zero-GPU Pure-Rust Renderer**: SSAO-lite 4-view (`quad`) & single-view (`front|back|right|left|top|iso`) studio `.png` + 360° turntable video sequences (`synmesh turntable`)
- [x] **AI Agent Native**: `<400`-token 4-tool MCP server (`npx -y synmesh mcp`) with 1-turn fused `eval(out=[])`, inline preview PNG, transactional rollback + `undo` stack, pairwise contact-graph `lint`, `SKILL.md`, `llms.txt`, `AGENTS.md`
- [x] **Zero-Install Distribution**: `2.7 MB` native binary + `666 KB` gzipped zero-import WASM (`packages/synmesh` npm CLI/MCP/ESM + live GitHub Pages browser playground)

## Next Up (`v0.2.0`) — Contributions Welcome!
- [ ] **Analytic B-Rep STEP Export (ISO 10303-21 AP214)**: pure-Rust zero-C++ analytic surface tracking (`Plane`, `Cylinder`, `Cone`, `Sphere`, `Torus`) propagated through `manifold-rust` face IDs and lifted into watertight `MANIFOLD_SOLID_BREP` solids in both native CLI and browser WASM
- [ ] **3D Semantic Edge Bevel / Chamfer & 2D Sketch Booleans**: semantic edge selectors (`vertical`, `top_rim`, `bottom_rim`, `sharp`) with self-intersection-safe multi-segment fillets, plus full 2D sketch `offset / fillet2d / chamfer2d` via `clipper2-rust`
- [ ] **Miter-Compensated `sweep(profile2d, path3d)` & Crease-Aware `subsurf`**: arbitrary 2D profile sweeping without corner shrinkage + Catmull-Clark subdivision surfaces
- [ ] **Opt-In 3D Printing Addon (`synmesh-print`, 0 bytes core impact)**: pure-Rust BVH overhang/thin-wall/bridging DFM audit, 4-view diagnostic heatmap PNGs, automatic print-bed orientation, and standard printer/heat-set insert profiles
- [ ] **Playground & Agent Ergonomics**: zero-backend `#code=` shareable Playground URLs, `docs/agent-setup.md` one-prompt agent onboarding, delta-first MCP scene diffs for 20+ part assemblies, and LSCM UV unwrapping (`unwrap()`)

## Future (`v0.3.0+`)
- [ ] **Opt-In Mechanical CAD Addon (`synmesh-cad`)**: pure-Rust STEP import, CNC machinability DFM, ISO 286 hole/shaft fit tolerances (`H7/g6`), and standard metric fastener library
- [ ] **Web Configurator SDK (`@synmesh/react` / `<synmesh-viewer>`)**: drop-in parametric 3D configurator with live volume/area pricing & instant client-side `.3mf` / `.glb` / `.step` export
- [ ] **Video Pipeline Integration**: direct WebM/GIF/MP4 encoding & animated camera keyframe tracks
