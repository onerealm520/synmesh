use crate::geom::Solid;
use manifold_rust::cross_section::CrossSection;
use manifold_rust::linalg::{Vec2, Vec3};
use manifold_rust::manifold::Manifold;
use manifold_rust::types::{Error as MError, MeshGL};
use serde_json::Value as JsonValue;
use std::collections::HashMap;
use std::f64::consts::PI;

/// Textbook involute spur gear (tooth 0 aligned to +X; centered in Z).
pub fn make_gear(
    teeth: usize,
    module: f64,
    height: f64,
    pressure_angle_deg: f64,
    bore_radius: f64,
) -> Result<Solid, String> {
    let z = teeth.max(5);
    if module <= 1e-6 || height <= 1e-6 {
        return Err("gear module and height must be > 0".to_string());
    }
    let alpha = pressure_angle_deg.clamp(10.0, 35.0).to_radians();
    let r_pitch = 0.5 * module * (z as f64);
    let r_base = r_pitch * alpha.cos();
    let r_add = r_pitch + module;
    let r_ded = (r_pitch - 1.25 * module).max(module * 0.5);

    // Involute angle at pitch circle: inv(alpha) = tan(alpha) - alpha
    let inv_alpha = alpha.tan() - alpha;
    let half_tooth_pitch = PI / (2.0 * z as f64);
    let half_tooth_base = half_tooth_pitch + inv_alpha;

    let t_max = ((r_add / r_base).powi(2) - 1.0).max(0.0).sqrt();
    let t_min = if r_ded > r_base {
        ((r_ded / r_base).powi(2) - 1.0).max(0.0).sqrt()
    } else {
        0.0
    };

    let inv_steps = 5usize;
    let pitch_angle = 2.0 * PI / (z as f64);
    let mut pts: Vec<Vec2> = Vec::with_capacity(z * (2 * inv_steps + 6));

    for k in 0..z {
        let center_a = (k as f64) * pitch_angle;

        // Root valley before tooth
        let root_a0 = center_a - half_tooth_base - 0.15 * pitch_angle;
        pts.push(Vec2::new(r_ded * root_a0.cos(), r_ded * root_a0.sin()));

        if r_ded < r_base {
            let a_b = center_a - half_tooth_base;
            pts.push(Vec2::new(r_ded * a_b.cos(), r_ded * a_b.sin()));
        }

        // Right/leading involute flank (root -> tip)
        for s in 0..=inv_steps {
            let t = t_min + (t_max - t_min) * (s as f64 / inv_steps as f64);
            let r = r_base * (1.0 + t * t).sqrt();
            let phi = t - t.atan();
            let a = center_a - half_tooth_base + phi;
            pts.push(Vec2::new(r * a.cos(), r * a.sin()));
        }

        // Left/trailing involute flank (tip -> root)
        for s in (0..=inv_steps).rev() {
            let t = t_min + (t_max - t_min) * (s as f64 / inv_steps as f64);
            let r = r_base * (1.0 + t * t).sqrt();
            let phi = t - t.atan();
            let a = center_a + half_tooth_base - phi;
            pts.push(Vec2::new(r * a.cos(), r * a.sin()));
        }

        if r_ded < r_base {
            let a_b = center_a + half_tooth_base;
            pts.push(Vec2::new(r_ded * a_b.cos(), r_ded * a_b.sin()));
        }
    }

    let cs = CrossSection::new(vec![pts]);
    let mut m = Manifold::extrude(&cs.to_polygons(), height, 1, 0.0, Vec2::new(1.0, 1.0))
        .translate(Vec3::new(0.0, 0.0, -height * 0.5));

    if bore_radius > 1e-4 && bore_radius < r_ded * 0.92 {
        let bore = Manifold::cylinder_centered(height + 2.0, bore_radius, bore_radius, 32, true);
        m = m.difference(&bore);
    }
    Ok(Solid::new("gear", m))
}

/// Watertight helical screw thread solid (ISO metric 60-deg style trapezoidal/triangular ridge).
/// Constructed directly as a closed manifold triangle mesh via `Manifold::from_mesh_gl_robust`.
pub fn make_thread(
    r_minor: f64,
    r_major: f64,
    pitch: f64,
    turns: f64,
    segs_per_turn: usize,
) -> Result<Solid, String> {
    if r_minor <= 1e-4 || r_major <= r_minor || pitch <= 1e-4 || turns <= 0.1 {
        return Err("thread requires 0 < r_minor < r_major, pitch > 0, turns > 0.1".to_string());
    }
    let segs = segs_per_turn.clamp(16, 72);
    let total_h = pitch * turns;
    // Build a dense cylindrical grid warped radially by the helical ridge function!
    // Guaranteed 100% watertight manifold with smooth lead-in/lead-out tapers at ends!
    let z_layers = ((turns * 8.0).ceil() as usize).clamp(16, 400);
    let n_rings = z_layers + 1;

    let mut verts: Vec<f32> = Vec::with_capacity((n_rings * segs + 2) * 3);
    let mut tris: Vec<u32> = Vec::with_capacity(n_rings * segs * 6);

    let depth = r_major - r_minor;
    for iz in 0..n_rings {
        let v = iz as f64 / z_layers as f64;
        let z = v * total_h;
        // Smooth chamfer fade at very bottom and top 3% so thread leads in cleanly
        let end_fade = (v / 0.04).min(1.0).min(((1.0 - v) / 0.04).min(1.0));
        for is in 0..segs {
            let u = is as f64 / segs as f64;
            let theta = 2.0 * PI * u;
            // Helical phase in [0, 1)
            let phase = (z / pitch - u).rem_euclid(1.0);
            // Symmetric truncated-crest V-thread profile in [0, 1]
            let ridge = if phase < 0.15 {
                0.0
            } else if phase < 0.45 {
                (phase - 0.15) / 0.30
            } else if phase < 0.55 {
                1.0
            } else if phase < 0.85 {
                (0.85 - phase) / 0.30
            } else {
                0.0
            };
            let r = r_minor + depth * ridge * end_fade;
            verts.push((r * theta.cos()) as f32);
            verts.push((r * theta.sin()) as f32);
            verts.push(z as f32);
        }
    }

    let bot_c = (n_rings * segs) as u32;
    verts.extend_from_slice(&[0.0, 0.0, 0.0]);
    let top_c = bot_c + 1;
    verts.extend_from_slice(&[0.0, 0.0, total_h as f32]);

    for iz in 0..z_layers {
        let b0 = (iz * segs) as u32;
        let b1 = ((iz + 1) * segs) as u32;
        for is in 0..segs {
            let j = (is + 1) % segs;
            let a = b0 + is as u32;
            let b = b0 + j as u32;
            let c = b1 + j as u32;
            let d = b1 + is as u32;
            tris.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }
    for is in 0..segs {
        let j = (is + 1) % segs;
        tris.extend_from_slice(&[bot_c, j as u32, is as u32]);
    }
    let top_b = (z_layers * segs) as u32;
    for is in 0..segs {
        let j = (is + 1) % segs;
        tris.extend_from_slice(&[top_c, top_b + is as u32, top_b + j as u32]);
    }

    let mesh = MeshGL {
        num_prop: 3,
        vert_properties: verts,
        tri_verts: tris,
        ..MeshGL::default()
    };
    let m = Manifold::from_mesh_gl_robust(&mesh);
    if m.status() != MError::NoError || m.is_empty() {
        return Err(format!("thread failed to form manifold: {:?}", m.status()));
    }
    Ok(Solid::new("thread", m))
}

/// Elliptical XZ arc tube (ideal for mug handles, arches, U-brackets).
pub fn make_arc_tube(
    center: [f64; 3],
    rx: f64,
    rz: f64,
    start_deg: f64,
    end_deg: f64,
    radius: f64,
    segs: usize,
) -> Result<Solid, String> {
    let steps = segs.clamp(6, 64);
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let a = (start_deg + (end_deg - start_deg) * t).to_radians();
        pts.push([
            center[0] + rx * a.cos(),
            center[1],
            center[2] + rz * a.sin(),
        ]);
    }
    Solid::pipe(&pts, radius, 16)
}

/// Sample a smooth 3D Bézier curve using De Casteljau's algorithm.
pub fn sample_bezier_3d(ctrl: &[[f64; 3]], segs: usize) -> Result<Vec<[f64; 3]>, String> {
    if ctrl.len() < 2 {
        return Err("bezier requires at least 2 control points".to_string());
    }
    let n = segs.clamp(4, 128);
    let mut out = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = i as f64 / n as f64;
        let mut pts = ctrl.to_vec();
        while pts.len() > 1 {
            let mut next = Vec::with_capacity(pts.len() - 1);
            for w in pts.windows(2) {
                next.push([
                    w[0][0] + (w[1][0] - w[0][0]) * t,
                    w[0][1] + (w[1][1] - w[0][1]) * t,
                    w[0][2] + (w[1][2] - w[0][2]) * t,
                ]);
            }
            pts = next;
        }
        out.push(pts[0]);
    }
    Ok(out)
}

/// Extrude a 2D outer polygon with optional inner hole polygons cleanly using Clipper2 difference.
pub fn make_extrude_2d_holes(
    outer: Vec<[f64; 2]>,
    holes: Vec<Vec<[f64; 2]>>,
    height: f64,
    twist_deg: f64,
    scale_top: f64,
) -> Solid {
    let outer_pts: Vec<Vec2> = outer.into_iter().map(|[x, y]| Vec2::new(x, y)).collect();
    let mut cs = CrossSection::new(vec![outer_pts]);
    for hole in holes {
        let h_pts: Vec<Vec2> = hole.into_iter().map(|[x, y]| Vec2::new(x, y)).collect();
        let h_cs = CrossSection::new(vec![h_pts]);
        cs = cs.difference(&h_cs);
    }
    let m = Manifold::extrude(
        &cs.to_polygons(),
        height,
        if twist_deg.abs() > 1e-6 { 16 } else { 1 },
        twist_deg,
        Vec2::new(scale_top, scale_top),
    )
    .translate(Vec3::new(0.0, 0.0, -height * 0.5));
    Solid::new("extrude2d", m)
}

/// Nonlinear manifold-preserving deformation (`bend`, `twist`, `taper`) powered by `Manifold::warp`.
pub fn deform_solid(solid: &Solid, mode: &str, axis: &str, amount: f64) -> Result<Solid, String> {
    let bb = solid.bbox();
    let sz = bb.size();
    let min_z = bb.min[2];
    let h_z = sz[2].max(1e-6);
    let min_x = bb.min[0];
    let h_x = sz[0].max(1e-6);
    let ax = axis.to_ascii_lowercase();

    let warped = match mode.to_ascii_lowercase().as_str() {
        "twist" => {
            let rad_total = amount.to_radians();
            solid.manifold.warp(|v| {
                if ax == "x" {
                    let t = (v.x - min_x) / h_x;
                    let a = rad_total * t;
                    let (s, c) = a.sin_cos();
                    let (y, z) = (v.y, v.z);
                    v.y = y * c - z * s;
                    v.z = y * s + z * c;
                } else {
                    let t = (v.z - min_z) / h_z;
                    let a = rad_total * t;
                    let (s, c) = a.sin_cos();
                    let (x, y) = (v.x, v.y);
                    v.x = x * c - y * s;
                    v.y = x * s + y * c;
                }
            })
        }
        "taper" => {
            // `amount` is top scale factor (e.g. 0.5 tapers top to 50%)
            let factor = amount.max(0.05);
            solid.manifold.warp(|v| {
                let t = ((v.z - min_z) / h_z).clamp(0.0, 1.0);
                let s = 1.0 + (factor - 1.0) * t;
                v.x *= s;
                v.y *= s;
            })
        }
        "bend" => {
            // Bend along Z by `amount` degrees toward +X
            let rad = amount.to_radians();
            if rad.abs() < 1e-4 {
                solid.manifold.clone()
            } else {
                let bend_r = h_z / rad;
                solid.manifold.warp(|v| {
                    let t = (v.z - min_z) / h_z;
                    let a = rad * t;
                    let r = bend_r - v.x;
                    v.x = bend_r - r * a.cos();
                    v.z = min_z + r * a.sin();
                })
            }
        }
        other => {
            return Err(format!(
                "unknown deform mode '{}', expected bend|twist|taper",
                other
            ))
        }
    };

    Ok(Solid {
        name: solid.name.clone(),
        manifold: warped,
        material: solid.material.clone(),
    })
}

/// Plane bisection (keeps half-space on the side of `normal`, `dot(p, normal) >= offset` if `keep_pos`).
pub fn bisect_solid(solid: &Solid, normal: [f64; 3], offset: f64, keep_pos: bool) -> Result<Solid, String> {
    let len = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
    if len < 1e-9 {
        return Err("bisect normal cannot be zero".to_string());
    }
    let n = [normal[0] / len, normal[1] / len, normal[2] / len];
    let bb = solid.bbox();
    let sz = bb.size();
    let diag = (sz[0] * sz[0] + sz[1] * sz[1] + sz[2] * sz[2]).sqrt().max(100.0) * 4.0;

    // Build half-space box oriented so its +Z aligns with `n`
    let half = if keep_pos {
        Manifold::cube(Vec3::new(diag, diag, diag), true).translate(Vec3::new(0.0, 0.0, diag * 0.5 + offset))
    } else {
        Manifold::cube(Vec3::new(diag, diag, diag), true).translate(Vec3::new(0.0, 0.0, -diag * 0.5 + offset))
    };

    // Compute rotation aligning +Z (0,0,1) -> n
    let oriented = if (n[2] - 1.0).abs() < 1e-6 {
        half
    } else if (n[2] + 1.0).abs() < 1e-6 {
        half.rotate(180.0, 0.0, 0.0)
    } else {
        // Spherical angles: rotate around Y by theta, then Z by phi
        let theta = n[2].clamp(-1.0, 1.0).acos().to_degrees();
        let phi = n[1].atan2(n[0]).to_degrees();
        half.rotate(0.0, theta, phi)
    };

    Ok(Solid {
        name: solid.name.clone(),
        manifold: solid.manifold.intersection(&oriented),
        material: solid.material.clone(),
    })
}

/// Pure-Rust Wavefront `.obj` importer -> guaranteed-manifold Solid.
pub fn import_obj_bytes(bytes: &[u8]) -> Result<Solid, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "invalid UTF-8 in OBJ file".to_string())?;
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut raw_tris: Vec<([f32; 3], [f32; 3], [f32; 3])> = Vec::new();

    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("v ") {
            let coords: Vec<f32> = rest
                .split_whitespace()
                .filter_map(|s| s.parse::<f32>().ok())
                .collect();
            if coords.len() >= 3 {
                positions.push([coords[0], coords[1], coords[2]]);
            }
        } else if let Some(rest) = line.strip_prefix("f ") {
            let idxs: Vec<usize> = rest
                .split_whitespace()
                .filter_map(|tok| {
                    let v_str = tok.split('/').next()?;
                    let raw: isize = v_str.parse().ok()?;
                    let resolved = if raw < 0 {
                        (positions.len() as isize + raw) as usize
                    } else {
                        (raw - 1) as usize
                    };
                    (resolved < positions.len()).then_some(resolved)
                })
                .collect();
            if idxs.len() >= 3 {
                for i in 1..(idxs.len() - 1) {
                    raw_tris.push((positions[idxs[0]], positions[idxs[i]], positions[idxs[i + 1]]));
                }
            }
        }
    }
    build_welded_manifold("imported_obj", &raw_tris)
}

/// Pure-Rust glTF 2.0 binary (`.glb`) importer (converts Y-up meters -> Z-up mm).
pub fn import_glb_bytes(bytes: &[u8]) -> Result<Solid, String> {
    if bytes.len() < 20 || &bytes[0..4] != b"glTF" {
        return Err("invalid GLB magic header".to_string());
    }
    let json_len = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
    let json_start = 20;
    let json_end = json_start + json_len;
    if json_end > bytes.len() {
        return Err("truncated GLB JSON chunk".to_string());
    }
    let gltf: JsonValue =
        serde_json::from_slice(&bytes[json_start..json_end]).map_err(|e| e.to_string())?;

    let bin_hdr = json_end;
    if bin_hdr + 8 > bytes.len() {
        return Err("missing GLB BIN chunk".to_string());
    }
    let bin_len =
        u32::from_le_bytes([bytes[bin_hdr], bytes[bin_hdr + 1], bytes[bin_hdr + 2], bytes[bin_hdr + 3]])
            as usize;
    let bin_start = bin_hdr + 8;
    let bin = &bytes[bin_start..(bin_start + bin_len).min(bytes.len())];

    let accessors = gltf["accessors"].as_array().ok_or("GLB missing accessors")?;
    let bvs = gltf["bufferViews"]
        .as_array()
        .ok_or("GLB missing bufferViews")?;
    let meshes = gltf["meshes"].as_array().ok_or("GLB missing meshes")?;

    let mut raw_tris: Vec<([f32; 3], [f32; 3], [f32; 3])> = Vec::new();
    for mesh in meshes {
        let Some(prims) = mesh["primitives"].as_array() else {
            continue;
        };
        for prim in prims {
            let Some(pos_acc_i) = prim["attributes"]["POSITION"].as_u64() else {
                continue;
            };
            let pos_acc = &accessors[pos_acc_i as usize];
            let pos_bv = &bvs[pos_acc["bufferView"].as_u64().unwrap_or(0) as usize];
            let pos_off = pos_bv["byteOffset"].as_u64().unwrap_or(0) as usize
                + pos_acc["byteOffset"].as_u64().unwrap_or(0) as usize;
            let pos_stride = pos_bv["byteStride"].as_u64().unwrap_or(12) as usize;
            let pos_count = pos_acc["count"].as_u64().unwrap_or(0) as usize;

            let mut verts = Vec::with_capacity(pos_count);
            for i in 0..pos_count {
                let o = pos_off + i * pos_stride;
                if o + 12 > bin.len() {
                    break;
                }
                let gx = f32::from_le_bytes([bin[o], bin[o + 1], bin[o + 2], bin[o + 3]]);
                let gy = f32::from_le_bytes([bin[o + 4], bin[o + 5], bin[o + 6], bin[o + 7]]);
                let gz = f32::from_le_bytes([bin[o + 8], bin[o + 9], bin[o + 10], bin[o + 11]]);
                // Inverse of (x, z, -y)*0.001 => (gx, -gz, gy) * 1000.0 (Z-up mm)
                verts.push([gx * 1000.0, -gz * 1000.0, gy * 1000.0]);
            }

            if let Some(idx_acc_i) = prim["indices"].as_u64() {
                let idx_acc = &accessors[idx_acc_i as usize];
                let idx_bv = &bvs[idx_acc["bufferView"].as_u64().unwrap_or(0) as usize];
                let idx_off = idx_bv["byteOffset"].as_u64().unwrap_or(0) as usize
                    + idx_acc["byteOffset"].as_u64().unwrap_or(0) as usize;
                let idx_count = idx_acc["count"].as_u64().unwrap_or(0) as usize;
                let comp = idx_acc["componentType"].as_u64().unwrap_or(5125);
                let mut idxs = Vec::with_capacity(idx_count);
                for i in 0..idx_count {
                    let v = match comp {
                        5123 => {
                            let o = idx_off + i * 2;
                            if o + 2 > bin.len() { break; }
                            u16::from_le_bytes([bin[o], bin[o + 1]]) as usize
                        }
                        5125 => {
                            let o = idx_off + i * 4;
                            if o + 4 > bin.len() { break; }
                            u32::from_le_bytes([bin[o], bin[o + 1], bin[o + 2], bin[o + 3]]) as usize
                        }
                        _ => {
                            let o = idx_off + i;
                            if o >= bin.len() { break; }
                            bin[o] as usize
                        }
                    };
                    idxs.push(v);
                }
                for tri in idxs.as_chunks::<3>().0 {
                    if tri[0] < verts.len() && tri[1] < verts.len() && tri[2] < verts.len() {
                        raw_tris.push((verts[tri[0]], verts[tri[1]], verts[tri[2]]));
                    }
                }
            } else {
                for tri in verts.as_chunks::<3>().0 {
                    raw_tris.push((tri[0], tri[1], tri[2]));
                }
            }
        }
    }
    build_welded_manifold("imported_glb", &raw_tris)
}

fn build_welded_manifold(
    name: &str,
    raw_tris: &[([f32; 3], [f32; 3], [f32; 3])],
) -> Result<Solid, String> {
    if raw_tris.is_empty() {
        return Err("imported mesh contains no triangles".to_string());
    }
    let mut vert_map: HashMap<(i64, i64, i64), u32> = HashMap::new();
    let mut vert_props: Vec<f32> = Vec::new();
    let mut tri_verts: Vec<u32> = Vec::with_capacity(raw_tris.len() * 3);

    let mut intern = |p: [f32; 3]| -> u32 {
        let key = (
            (p[0] as f64 * 10000.0).round() as i64,
            (p[1] as f64 * 10000.0).round() as i64,
            (p[2] as f64 * 10000.0).round() as i64,
        );
        if let Some(&idx) = vert_map.get(&key) {
            idx
        } else {
            let idx = (vert_props.len() / 3) as u32;
            vert_props.extend_from_slice(&p);
            vert_map.insert(key, idx);
            idx
        }
    };

    for &(v0, v1, v2) in raw_tris {
        let i0 = intern(v0);
        let i1 = intern(v1);
        let i2 = intern(v2);
        if i0 != i1 && i1 != i2 && i2 != i0 {
            tri_verts.extend_from_slice(&[i0, i1, i2]);
        }
    }

    let mesh = MeshGL {
        num_prop: 3,
        vert_properties: vert_props,
        tri_verts,
        ..MeshGL::default()
    };
    let m = Manifold::from_mesh_gl_robust(&mesh);
    if m.status() != MError::NoError || m.is_empty() {
        return Err(format!("imported mesh is not watertight manifold: {:?}", m.status()));
    }
    Ok(Solid::new(name, m))
}
