use synmesh_core::Scene;
use std::fmt::Write as FmtWrite;

/// Export a silhouette-complete 3-view orthographic engineering blueprint (.svg).
/// Uses `Manifold::project()` after exact view rotations so spheres, cylinders, and curved
/// surfaces always produce closed outer silhouette outlines (solving curved-silhouette omissions).
pub fn export_svg_blueprint(scene: &Scene) -> String {
    let bb = scene.total_bbox();
    let sz = bb.size();
    let max_dim = sz[0].max(sz[1]).max(sz[2]).max(1.0);

    let width = 1200.0f64;
    let height = 820.0f64;
    let cell_w = 520.0f64;
    let cell_h = 330.0f64;
    let scale = (cell_w * 0.72 / max_dim).min(cell_h * 0.72 / max_dim);

    let mut svg = String::with_capacity(8192);
    let _ = writeln!(
        svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">"#,
        w = width,
        h = height
    );
    svg.push_str(
        r##"  <rect width="100%" height="100%" fill="#0f172a"/>
  <rect x="16" y="16" width="1168" height="788" fill="none" stroke="#334155" stroke-width="1.5"/>
  <g font-family="ui-monospace, SFMono-Regular, Menlo, monospace" fill="#cbd5e1">
    <text x="34" y="44" font-size="16" font-weight="bold" fill="#38bdf8">SYNMESH ORTHOGRAPHIC BLUEPRINT (SILHOUETTE-COMPLETE)</text>
"##,
    );
    let _ = writeln!(
        svg,
        r##"    <text x="34" y="64" font-size="12" fill="#94a3b8">Overall: {:.2} mm (X) x {:.2} mm (Y) x {:.2} mm (Z) | Parts: {}</text>"##,
        sz[0],
        sz[1],
        sz[2],
        scene.parts.len()
    );
    svg.push_str("  </g>\n");

    // 3 orthographic views: (label, rot_x, rot_y, rot_z, cx, cy, dim_h, dim_v)
    let views = [
        ("TOP VIEW (XY)", 0.0, 0.0, 0.0, 310.0, 260.0, sz[0], sz[1]),
        (
            "FRONT VIEW (XZ)",
            -90.0,
            0.0,
            0.0,
            880.0,
            260.0,
            sz[0],
            sz[2],
        ),
        (
            "RIGHT VIEW (YZ)",
            -90.0,
            0.0,
            -90.0,
            310.0,
            615.0,
            sz[1],
            sz[2],
        ),
    ];

    for (title, rx, ry, rz, cx, cy, dim_h, dim_v) in views {
        let bx = cx - cell_w * 0.5;
        let by = cy - cell_h * 0.5;
        let _ = writeln!(
            svg,
            r##"  <rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" fill="#111827" stroke="#1e293b" stroke-width="1"/>"##,
            bx, by, cell_w, cell_h
        );
        let _ = writeln!(
            svg,
            r##"  <text x="{:.1}" y="{:.1}" font-family="ui-monospace, Menlo, monospace" font-size="12" fill="#38bdf8">{}</text>"##,
            bx + 12.0,
            by + 20.0,
            title
        );

        // Compute combined projected bounds for centering this view cleanly
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        let mut projected_parts = Vec::with_capacity(scene.parts.len());

        for part in &scene.parts {
            let rotated = if rx != 0.0 || ry != 0.0 || rz != 0.0 {
                part.rotate(rx, ry, rz)
            } else {
                part.clone()
            };
            let cs = rotated.project_2d();
            let polys = cs.to_polygons();
            for poly in &polys {
                for pt in poly {
                    min_x = min_x.min(pt.x);
                    max_x = max_x.max(pt.x);
                    min_y = min_y.min(pt.y);
                    max_y = max_y.max(pt.y);
                }
            }
            projected_parts.push((part.material.hex_rgb(), part.material.transmission, polys));
        }

        if min_x.is_finite() {
            let pcx = 0.5 * (min_x + max_x);
            let pcy = 0.5 * (min_y + max_y);

            for (hex, trans, polys) in &projected_parts {
                let mut d = String::new();
                for poly in polys {
                    if poly.len() < 3 {
                        continue;
                    }
                    for (i, pt) in poly.iter().enumerate() {
                        let sx = cx + (pt.x - pcx) * scale;
                        let sy = cy - (pt.y - pcy) * scale;
                        if i == 0 {
                            let _ = write!(d, "M{:.2},{:.2} ", sx, sy);
                        } else {
                            let _ = write!(d, "L{:.2},{:.2} ", sx, sy);
                        }
                    }
                    d.push_str("Z ");
                }
                if !d.is_empty() {
                    let fill_op = if *trans > 0.1 { 0.14 } else { 0.22 };
                    let _ = writeln!(
                        svg,
                        r#"  <path d="{}" fill="{}" fill-opacity="{:.2}" fill-rule="evenodd" stroke="{}" stroke-width="1.5"/>"#,
                        d, hex, fill_op, hex
                    );
                }
            }

            // Overall dimension callouts (horizontal + vertical)
            let half_w = 0.5 * (max_x - min_x) * scale;
            let half_h = 0.5 * (max_y - min_y) * scale;
            let dy_line = cy + half_h + 18.0;
            let _ = writeln!(
                svg,
                r##"  <line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke="#64748b" stroke-width="1" stroke-dasharray="3,2"/>
  <text x="{:.1}" y="{:.1}" text-anchor="middle" font-family="ui-monospace, Menlo, monospace" font-size="11" fill="#e2e8f0">{:.1} mm</text>"##,
                cx - half_w,
                dy_line,
                cx + half_w,
                dy_line,
                cx,
                dy_line + 14.0,
                dim_h
            );
            let dx_line = cx + half_w + 18.0;
            let _ = writeln!(
                svg,
                r##"  <line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke="#64748b" stroke-width="1" stroke-dasharray="3,2"/>
  <text x="{:.1}" y="{:.1}" font-family="ui-monospace, Menlo, monospace" font-size="11" fill="#e2e8f0">{:.1} mm</text>"##,
                dx_line,
                cy - half_h,
                dx_line,
                cy + half_h,
                dx_line + 6.0,
                cy + 4.0,
                dim_v
            );
        }
    }

    // Bottom-right spec & BOM card
    svg.push_str(
        r##"  <rect x="620" y="450" width="520" height="330" fill="#111827" stroke="#1e293b" stroke-width="1"/>
  <text x="636" y="476" font-family="ui-monospace, Menlo, monospace" font-size="13" font-weight="bold" fill="#38bdf8">PART LIST &amp; DFM SUMMARY</text>
"##,
    );
    let mut y = 502.0;
    for part in scene.parts.iter().take(10) {
        let dfm = part.dfm_check();
        let _ = writeln!(
            svg,
            r##"  <rect x="636" y="{:.1}" width="10" height="10" fill="{}"/>
  <text x="654" y="{:.1}" font-family="ui-monospace, Menlo, monospace" font-size="11" fill="#e2e8f0">{} [{}] — {:.1}cm³ | {} tris | WT:{}</text>"##,
            y - 9.0,
            part.material.hex_rgb(),
            y,
            part.name,
            part.material.name,
            dfm.volume_cm3,
            dfm.triangles,
            dfm.watertight
        );
        y += 22.0;
    }
    if !scene.metrics.is_empty() {
        y += 8.0;
        for (k, v) in scene.metrics.iter().take(4) {
            let _ = writeln!(
                svg,
                r##"  <text x="636" y="{:.1}" font-family="ui-monospace, Menlo, monospace" font-size="11" fill="#fbbf24">metric {} = {:.3}</text>"##,
                y, k, v
            );
            y += 18.0;
        }
    }

    svg.push_str("</svg>\n");
    svg
}
