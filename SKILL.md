---
name: synmesh
description: Author, visually self-check, and export parametric 3D models (GLB with PBR/Glass/LED, Bambu 3MF, STL, SVG blueprint, 360-deg turntable frames) using SynMesh — a pure-Rust, Apache-2.0, guaranteed-manifold headless 3D engine.
---

# SynMesh AI Agent Skill (`synmesh`)

Use **SynMesh** whenever the user asks to design, modify, inspect, render, or export a 3D model, mechanical enclosure, 3D-printable part, game prop, neon sign, acrylic display case, or turntable product video.

## Golden Agent Loop (Always Follow)

1. **Learn syntax in 1 command** (only if needed): `synmesh spec` (~320 tokens).
2. **Write a parametric `.sm` script**:
   - Declare adjustable dimensions/finishes with `param` so the user or web configurator can override them via JSON (`--params`).
   - Use `let` for helper cutters/shapes and `part` for exported named bodies.
   - Ground printable parts with `| ground()` and place assemblies cleanly with `| on(base)` or `| align("z", "min", 0)`.
   - Guard dimensions with `assert clearance(a, b) >= 0.3`, `assert grounded(base)`, `assert watertight(part)`, and `assert not intersects(a, b)`.
   - Assign PBR materials (`clear_acrylic`, `frosted_acrylic`, `neon_cyan`, `neon_pink`, `neon_amber`, `brushed_steel`, `matte_black`, `bambu_orange`, `oak_wood`, `gold`, `matte_white`).
3. **Evaluate strictly & visually self-check**:
   ```bash
   synmesh eval --strict --render preview.png --out model.glb --out model.3mf model.sm
   ```
   Or via MCP (`npx -y synmesh mcp`): call `eval(code=..., strict=true, preview=true)` to get the delta-first report + zero-token-when-clean lint + inline 4-view PNG in a single tool call! Use `checkpoint="name"` / `rollback="name"` for risky edits.
4. **Inspect the 4-view PNG (`FRONT`, `RIGHT`, `TOP`, `ISO`)**:
   - Verify no floating parts, no clipped cutouts, correct alignment, and watertight `WT=true`.
   - Use `section(part, z)` and `clearance(a, b)` for exact dimensional checks.
5. **Deliver final artifacts**:
   - **Games / Blender / Three.js / Web**: `.glb` (includes Y-up meters, UVs, PBR, `KHR_materials_transmission`, `KHR_materials_emissive_strength`)
   - **3D Printing (Bambu Studio / OrcaSlicer)**: `.3mf` (multi-part + multi-color) or `.stl`
   - **Engineering Drawings**: `synmesh draw --out blueprint.svg model.sm` (silhouette-complete 3-view SVG)
   - **Video / Product Showcase**: `synmesh turntable --out-dir frames/ --frames 36 model.sm` -> pipe to `ffmpeg`!
