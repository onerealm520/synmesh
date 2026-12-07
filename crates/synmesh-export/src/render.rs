use crate::png::encode_rgba_png;
use synmesh_core::{Material, Scene};
use std::path::Path;

#[derive(Clone, Copy)]
struct Tri {
    v: [[f64; 3]; 3],
    n: [f64; 3],
    color: [f32; 4],
    metallic: f32,
    roughness: f32,
    transmission: f32,
    emission: [f32; 3],
    emissive_strength: f32,
}

impl Tri {
    fn is_translucent(&self) -> bool {
        self.transmission > 0.05 || self.color[3] < 0.98
    }
    fn is_emissive(&self) -> bool {
        self.emission[0] > 0.001 || self.emission[1] > 0.001 || self.emission[2] > 0.001
    }
}

struct Camera {
    eye: [f64; 3],
    right: [f64; 3],
    up: [f64; 3],
    forward: [f64; 3],
    target: [f64; 3],
    half_extent: f64,
}

impl Camera {
    fn look_at(eye: [f64; 3], target: [f64; 3], world_up: [f64; 3], half_extent: f64) -> Self {
        let forward = norm3(sub3(target, eye));
        let mut right = cross3(forward, world_up);
        if len3(right) < 1e-6 {
            right = cross3(forward, [0.0, 1.0, 0.0]);
        }
        right = norm3(right);
        let up = norm3(cross3(right, forward));
        Self {
            eye,
            right,
            up,
            forward,
            target,
            half_extent: half_extent.max(1e-3),
        }
    }

    /// Orthographic projection into pixel space [0..w, 0..h] + depth along forward.
    fn project(&self, p: [f64; 3], w: usize, h: usize) -> [f64; 3] {
        let d = sub3(p, self.target);
        let x = dot3(d, self.right);
        let y = dot3(d, self.up);
        let z = dot3(sub3(p, self.eye), self.forward);
        let min_dim = (w.min(h) as f64) * 0.5;
        let scale = min_dim / self.half_extent;
        let sx = (w as f64) * 0.5 + x * scale;
        let sy = (h as f64) * 0.5 - y * scale;
        [sx, sy, z]
    }
}

/// Extract world-space triangles from a Scene once so multiple views/turntable frames render in milliseconds.
fn extract_tris(scene: &Scene) -> Vec<Tri> {
    let mut tris = Vec::new();
    for part in &scene.parts {
        let mesh = part.mesh_gl();
        let num_prop = mesh.num_prop as usize;
        if num_prop < 3 || mesh.tri_verts.is_empty() {
            continue;
        }
        let m: &Material = &part.material;
        let n_tri = mesh.tri_verts.len() / 3;
        tris.reserve(n_tri);
        for t in 0..n_tri {
            let get = |idx: u32| -> [f64; 3] {
                let b = (idx as usize) * num_prop;
                [
                    mesh.vert_properties[b] as f64,
                    mesh.vert_properties[b + 1] as f64,
                    mesh.vert_properties[b + 2] as f64,
                ]
            };
            let v0 = get(mesh.tri_verts[t * 3]);
            let v1 = get(mesh.tri_verts[t * 3 + 1]);
            let v2 = get(mesh.tri_verts[t * 3 + 2]);
            let n = norm3(cross3(sub3(v1, v0), sub3(v2, v0)));
            if len3(n) < 1e-9 {
                continue;
            }
            tris.push(Tri {
                v: [v0, v1, v2],
                n,
                color: m.color,
                metallic: m.metallic,
                roughness: m.roughness,
                transmission: m.transmission,
                emission: m.emission,
                emissive_strength: m.emissive_strength,
            });
        }
    }
    tris
}

/// Render a single studio view at `width x height` into an RGBA buffer.
fn render_view(
    tris: &[Tri],
    cam: &Camera,
    w: usize,
    h: usize,
    label: &str,
    sublabel: Option<&str>,
) -> Vec<u8> {
    let n_px = w * h;
    let mut color = vec![[0.0f32; 3]; n_px];
    let mut depth = vec![f64::INFINITY; n_px];
    let mut norm_buf = vec![[0.0f32; 3]; n_px];
    let mut hit_buf = vec![false; n_px];
    let mut emissive_buf = vec![[0.0f32; 3]; n_px];

    // Dark studio gradient background
    for y in 0..h {
        let t = (y as f32) / (h.max(1) as f32);
        let bg = [0.075 + 0.045 * t, 0.098 + 0.055 * t, 0.145 + 0.075 * t];
        for x in 0..w {
            color[y * w + x] = bg;
        }
    }

    // Three-point studio lights in camera-aligned world space
    let key_dir = norm3(add3(
        add3(scale3(cam.right, 0.55), scale3(cam.up, 0.72)),
        scale3(cam.forward, -0.65),
    ));
    let fill_dir = norm3(add3(
        add3(scale3(cam.right, -0.75), scale3(cam.up, 0.25)),
        scale3(cam.forward, -0.45),
    ));
    let rim_dir = norm3(add3(scale3(cam.up, 0.55), scale3(cam.forward, 0.80)));
    let view_dir = scale3(cam.forward, -1.0);

    // Split opaque vs translucent triangles
    let mut opaque_indices = Vec::with_capacity(tris.len());
    let mut trans_indices: Vec<(usize, f64)> = Vec::new();
    for (i, tri) in tris.iter().enumerate() {
        if tri.is_translucent() {
            let c = scale3(add3(add3(tri.v[0], tri.v[1]), tri.v[2]), 1.0 / 3.0);
            let z = dot3(sub3(c, cam.eye), cam.forward);
            trans_indices.push((i, z));
        } else {
            opaque_indices.push(i);
        }
    }
    // Sort translucent back-to-front (largest depth first)
    trans_indices.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    // Helper to shade a triangle
    let shade = |tri: &Tri| -> ([f32; 3], [f32; 3]) {
        let mut n = tri.n;
        // Double-sided lighting for translucent glass sheets
        let ndotv_raw = dot3(n, view_dir);
        if ndotv_raw < 0.0 {
            n = scale3(n, -1.0);
        }
        let ndotv = dot3(n, view_dir).clamp(0.0, 1.0) as f32;
        let ndotl_key = dot3(n, key_dir).max(0.0) as f32;
        let ndotl_fill = dot3(n, fill_dir).max(0.0) as f32;
        let ndotl_rim = dot3(n, rim_dir).max(0.0) as f32;

        // Specular half-vector
        let h_vec = norm3(add3(key_dir, view_dir));
        let ndoth = dot3(n, h_vec).max(0.0) as f32;
        let shininess = (2.0 + (1.0 - tri.roughness).powi(2) * 96.0).clamp(4.0, 128.0);
        let spec = ndoth.powf(shininess) * (0.25 + 0.75 * tri.metallic + 0.5 * tri.transmission);

        let base = [tri.color[0], tri.color[1], tri.color[2]];
        let diff_scale = (1.0 - 0.65 * tri.metallic).max(0.18);
        let ambient = 0.24;
        let light = [
            ambient + ndotl_key * 0.78 + ndotl_fill * 0.24 + ndotl_rim * 0.16,
            ambient + ndotl_key * 0.76 + ndotl_fill * 0.28 + ndotl_rim * 0.20,
            ambient + ndotl_key * 0.72 + ndotl_fill * 0.34 + ndotl_rim * 0.26,
        ];

        // Fresnel edge highlight (critical for clear acrylic/glass readability!)
        let fresnel = (1.0 - ndotv).powi(3);
        let spec_tint = [
            base[0] * tri.metallic + (1.0 - tri.metallic),
            base[1] * tri.metallic + (1.0 - tri.metallic),
            base[2] * tri.metallic + (1.0 - tri.metallic),
        ];

        let mut rgb = [
            base[0] * diff_scale * light[0] + spec_tint[0] * spec + fresnel * 0.22 * (0.3 + tri.transmission),
            base[1] * diff_scale * light[1] + spec_tint[1] * spec + fresnel * 0.25 * (0.3 + tri.transmission),
            base[2] * diff_scale * light[2] + spec_tint[2] * spec + fresnel * 0.30 * (0.3 + tri.transmission),
        ];

        let mut em = [0.0f32; 3];
        if tri.is_emissive() {
            let s = tri.emissive_strength.clamp(1.0, 6.0);
            em = [
                tri.emission[0] * s * 0.65,
                tri.emission[1] * s * 0.65,
                tri.emission[2] * s * 0.65,
            ];
            rgb[0] += em[0];
            rgb[1] += em[1];
            rgb[2] += em[2];
        }
        (rgb, em)
    };

    // Pass 1: Opaque triangles
    for idx in opaque_indices {
        let tri = &tris[idx];
        let p0 = cam.project(tri.v[0], w, h);
        let p1 = cam.project(tri.v[1], w, h);
        let p2 = cam.project(tri.v[2], w, h);
        let (rgb, em) = shade(tri);
        let nf = [tri.n[0] as f32, tri.n[1] as f32, tri.n[2] as f32];
        rasterize_tri(
            p0,
            p1,
            p2,
            w,
            h,
            |px, py, z| {
                let i = py * w + px;
                if z < depth[i] {
                    depth[i] = z;
                    color[i] = rgb;
                    norm_buf[i] = nf;
                    hit_buf[i] = true;
                    if em[0] > 0.0 || em[1] > 0.0 || em[2] > 0.0 {
                        emissive_buf[i] = em;
                    }
                }
            },
        );
    }

    // Crisp CAD crease / silhouette accent + SSAO-lite depth cavity occlusion on opaque geometry
    let depth_span = cam.half_extent * 0.05;
    let ao_range = cam.half_extent * 0.14;
    let color_snap = color.clone();
    let ao_offsets: [(isize, isize); 8] = [
        (-2, 0), (2, 0), (0, -2), (0, 2),
        (-4, -4), (4, -4), (-4, 4), (4, 4),
    ];
    for y in 4..h.saturating_sub(4) {
        for x in 4..w.saturating_sub(4) {
            let i = y * w + x;
            if !hit_buf[i] {
                continue;
            }
            if emissive_buf[i][0] > 0.0 || emissive_buf[i][1] > 0.0 || emissive_buf[i][2] > 0.0 {
                continue;
            }
            let n0 = norm_buf[i];
            let z0 = depth[i];

            // Fast 8-tap SSAO-lite: darken crevices where neighbors are closer to camera
            let mut occ = 0.0f32;
            for &(ox, oy) in &ao_offsets {
                let ni = ((y as isize + oy) as usize) * w + ((x as isize + ox) as usize);
                if hit_buf[ni] {
                    let dz = z0 - depth[ni];
                    if dz > 1e-4 && dz < ao_range {
                        occ += (dz / ao_range) as f32;
                    }
                }
            }
            let ao = (1.0 - (occ / 8.0) * 0.65).clamp(0.58, 1.0);

            let neighbors = [i - 1, i + 1, i - w, i + w];
            let mut edge = false;
            for ni in neighbors {
                if !hit_buf[ni] || (depth[ni] - z0).abs() > depth_span {
                    edge = true;
                    break;
                }
                let n1 = norm_buf[ni];
                let ndot = n0[0] * n1[0] + n0[1] * n1[1] + n0[2] * n1[2];
                if ndot < 0.72 {
                    edge = true;
                    break;
                }
            }
            let edge_mul = if edge { 0.76 } else { 1.0 };
            let mul = ao * edge_mul;
            let c = color_snap[i];
            color[i] = [c[0] * mul, c[1] * mul, c[2] * mul];
        }
    }

    // Pass 2: Translucent glass/acrylic triangles (alpha-blended over opaque depth)
    for (idx, _) in trans_indices {
        let tri = &tris[idx];
        let p0 = cam.project(tri.v[0], w, h);
        let p1 = cam.project(tri.v[1], w, h);
        let p2 = cam.project(tri.v[2], w, h);
        let (rgb, em) = shade(tri);
        let ndotv = dot3(tri.n, view_dir).abs().clamp(0.0, 1.0) as f32;
        let fresnel_alpha = (1.0 - ndotv).powi(2) * 0.45;
        let base_alpha = if tri.transmission > 0.05 {
            ((1.0 - tri.transmission) * 0.45 + 0.14 + fresnel_alpha).clamp(0.12, 0.78)
        } else {
            tri.color[3].clamp(0.05, 0.98)
        };
        rasterize_tri(p0, p1, p2, w, h, |px, py, z| {
            let i = py * w + px;
            if z < depth[i] {
                let dst = color[i];
                color[i] = [
                    dst[0] * (1.0 - base_alpha) + rgb[0] * base_alpha,
                    dst[1] * (1.0 - base_alpha) + rgb[1] * base_alpha,
                    dst[2] * (1.0 - base_alpha) + rgb[2] * base_alpha,
                ];
                if em[0] > 0.0 || em[1] > 0.0 || em[2] > 0.0 {
                    emissive_buf[i][0] += em[0] * base_alpha;
                    emissive_buf[i][1] += em[1] * base_alpha;
                    emissive_buf[i][2] += em[2] * base_alpha;
                }
            }
        });
    }

    // Pass 3: Fast separable box-blur bloom for emissive neon/LED parts!
    let has_emissive = emissive_buf
        .iter()
        .any(|e| e[0] > 0.01 || e[1] > 0.01 || e[2] > 0.01);
    if has_emissive {
        let radius = ((w.min(h) / 48) as isize).clamp(3, 10);
        let mut tmp = vec![[0.0f32; 3]; n_px];
        let denom = (2 * radius + 1) as f32;
        // Horizontal blur
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0.0f32; 3];
                for dx in -radius..=radius {
                    let sx = (x as isize + dx).clamp(0, (w - 1) as isize) as usize;
                    let e = emissive_buf[y * w + sx];
                    acc[0] += e[0];
                    acc[1] += e[1];
                    acc[2] += e[2];
                }
                tmp[y * w + x] = [acc[0] / denom, acc[1] / denom, acc[2] / denom];
            }
        }
        // Vertical blur + additive composite
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0.0f32; 3];
                for dy in -radius..=radius {
                    let sy = (y as isize + dy).clamp(0, (h - 1) as isize) as usize;
                    let e = tmp[sy * w + x];
                    acc[0] += e[0];
                    acc[1] += e[1];
                    acc[2] += e[2];
                }
                let i = y * w + x;
                color[i][0] += (acc[0] / denom) * 0.75;
                color[i][1] += (acc[1] / denom) * 0.75;
                color[i][2] += (acc[2] / denom) * 0.75;
            }
        }
    }

    // Tone-map (ACES-like soft shoulder) & convert to sRGB RGBA8
    let mut rgba = vec![255u8; n_px * 4];
    for i in 0..n_px {
        let c = color[i];
        for ch in 0..3 {
            let v = c[ch].max(0.0);
            let mapped = v / (1.0 + v * 0.45);
            let srgb = mapped.clamp(0.0, 1.0).powf(1.0 / 2.2);
            rgba[i * 4 + ch] = (srgb * 255.0).round() as u8;
        }
        rgba[i * 4 + 3] = 255;
    }

    // Crisp viewport border + label
    draw_rect_border(&mut rgba, w, h, [51, 65, 85, 255]);
    draw_text(&mut rgba, w, h, 10, 10, label, 2, [56, 189, 248, 255]);
    if let Some(sub) = sublabel {
        draw_text(
            &mut rgba,
            w,
            h,
            10,
            h.saturating_sub(18),
            sub,
            1,
            [203, 213, 225, 255],
        );
    }

    rgba
}

/// Render either a 2x2 4-view quad (`quad`) or a single studio view (`front|back|right|left|top|iso`).
pub fn render_named_view_png(scene: &Scene, view: &str, size: u32) -> Result<Vec<u8>, String> {
    let v = view.to_ascii_lowercase();
    if v == "quad" || v == "4view" || v.is_empty() {
        return render_4view_png(scene, size);
    }
    let s = size.clamp(128, 1280) as usize;
    let tris = extract_tris(scene);
    let bb = scene.total_bbox();
    let center = bb.center();
    let sz = bb.size();
    let diag = (sz[0] * sz[0] + sz[1] * sz[1] + sz[2] * sz[2]).sqrt().max(10.0);
    let half_ext = diag * 0.62;
    let dist = diag * 3.0;
    let dim_tag = format!("{:.0}X{:.0}X{:.0}MM", sz[0], sz[1], sz[2]);

    let (eye, up, label) = match v.as_str() {
        "front" => ([center[0], center[1] - dist, center[2]], [0.0, 0.0, 1.0], "FRONT"),
        "back" => ([center[0], center[1] + dist, center[2]], [0.0, 0.0, 1.0], "BACK"),
        "right" => ([center[0] + dist, center[1], center[2]], [0.0, 0.0, 1.0], "RIGHT"),
        "left" => ([center[0] - dist, center[1], center[2]], [0.0, 0.0, 1.0], "LEFT"),
        "top" => ([center[0], center[1], center[2] + dist], [0.0, 1.0, 0.0], "TOP"),
        "iso" => (
            [center[0] + dist * 0.65, center[1] - dist * 0.72, center[2] + dist * 0.55],
            [0.0, 0.0, 1.0],
            "ISO",
        ),
        other => {
            return Err(format!(
                "unknown view '{}', expected quad|front|back|right|left|top|iso",
                other
            ))
        }
    };

    let cam = Camera::look_at(eye, center, up, half_ext);
    let rgba = render_view(&tris, &cam, s, s, label, Some(&dim_tag));
    encode_rgba_png(s as u32, s as u32, &rgba)
}

/// Render a zero-GPU 2x2 studio 4-view PNG (`FRONT`, `RIGHT`, `TOP`, `ISO`) for instant visual self-check!
pub fn render_4view_png(scene: &Scene, panel_size: u32) -> Result<Vec<u8>, String> {
    let s = panel_size.clamp(128, 1024) as usize;
    let tris = extract_tris(scene);
    let bb = scene.total_bbox();
    let center = bb.center();
    let sz = bb.size();
    let diag = (sz[0] * sz[0] + sz[1] * sz[1] + sz[2] * sz[2]).sqrt().max(10.0);
    let half_ext = diag * 0.62;
    let dist = diag * 3.0;

    let cam_front = Camera::look_at(
        [center[0], center[1] - dist, center[2]],
        center,
        [0.0, 0.0, 1.0],
        half_ext,
    );
    let cam_right = Camera::look_at(
        [center[0] + dist, center[1], center[2]],
        center,
        [0.0, 0.0, 1.0],
        half_ext,
    );
    let cam_top = Camera::look_at(
        [center[0], center[1], center[2] + dist],
        center,
        [0.0, 1.0, 0.0],
        half_ext,
    );
    let cam_iso = Camera::look_at(
        [
            center[0] + dist * 0.65,
            center[1] - dist * 0.72,
            center[2] + dist * 0.55,
        ],
        center,
        [0.0, 0.0, 1.0],
        half_ext,
    );

    let dim_tag = format!("{:.0}X{:.0}X{:.0}MM", sz[0], sz[1], sz[2]);
    let p_front = render_view(&tris, &cam_front, s, s, "FRONT", None);
    let p_right = render_view(&tris, &cam_right, s, s, "RIGHT", None);
    let p_top = render_view(&tris, &cam_top, s, s, "TOP", None);
    let p_iso = render_view(&tris, &cam_iso, s, s, "ISO", Some(&dim_tag));

    let full_w = s * 2;
    let full_h = s * 2;
    let mut full = vec![0u8; full_w * full_h * 4];
    blit(&mut full, full_w, &p_front, s, s, 0, 0);
    blit(&mut full, full_w, &p_right, s, s, s, 0);
    blit(&mut full, full_w, &p_top, s, s, 0, s);
    blit(&mut full, full_w, &p_iso, s, s, s, s);

    encode_rgba_png(full_w as u32, full_h as u32, &full)
}

/// Render a 360-degree orbiting turntable sequence of PNG frames (ready for FFmpeg -> MP4/GIF/WebM).
pub fn render_turntable_frames(
    scene: &Scene,
    out_dir: &Path,
    frames: usize,
    size: u32,
) -> Result<Vec<String>, String> {
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let s = size.clamp(128, 1024) as usize;
    let n_frames = frames.clamp(4, 180);
    let tris = extract_tris(scene);
    let bb = scene.total_bbox();
    let center = bb.center();
    let sz = bb.size();
    let diag = (sz[0] * sz[0] + sz[1] * sz[1] + sz[2] * sz[2]).sqrt().max(10.0);
    let half_ext = diag * 0.62;
    let dist = diag * 3.0;
    let elev = 28.0f64.to_radians();

    let mut written = Vec::with_capacity(n_frames);
    for i in 0..n_frames {
        let az = 2.0 * std::f64::consts::PI * (i as f64 / n_frames as f64) - 0.78;
        let eye = [
            center[0] + dist * elev.cos() * az.cos(),
            center[1] + dist * elev.cos() * az.sin(),
            center[2] + dist * elev.sin(),
        ];
        let cam = Camera::look_at(eye, center, [0.0, 0.0, 1.0], half_ext);
        let label = format!("SYNMESH {:02}/{:02}", i + 1, n_frames);
        let rgba = render_view(&tris, &cam, s, s, &label, None);
        let png = encode_rgba_png(s as u32, s as u32, &rgba)?;
        let fname = format!("frame_{:04}.png", i);
        let path = out_dir.join(&fname);
        std::fs::write(&path, png).map_err(|e| e.to_string())?;
        written.push(path.to_string_lossy().to_string());
    }
    Ok(written)
}

fn blit(dst: &mut [u8], dst_w: usize, src: &[u8], src_w: usize, src_h: usize, ox: usize, oy: usize) {
    for y in 0..src_h {
        let s_off = y * src_w * 4;
        let d_off = ((oy + y) * dst_w + ox) * 4;
        dst[d_off..d_off + src_w * 4].copy_from_slice(&src[s_off..s_off + src_w * 4]);
    }
}

fn rasterize_tri<F: FnMut(usize, usize, f64)>(
    p0: [f64; 3],
    p1: [f64; 3],
    p2: [f64; 3],
    w: usize,
    h: usize,
    mut plot: F,
) {
    let min_x = p0[0].min(p1[0]).min(p2[0]).floor().max(0.0) as usize;
    let max_x = p0[0].max(p1[0]).max(p2[0]).ceil().min((w - 1) as f64) as usize;
    let min_y = p0[1].min(p1[1]).min(p2[1]).floor().max(0.0) as usize;
    let max_y = p0[1].max(p1[1]).max(p2[1]).ceil().min((h - 1) as f64) as usize;
    if min_x > max_x || min_y > max_y {
        return;
    }

    let area = edge_fn(p0, p1, p2);
    if area.abs() < 1e-6 {
        return;
    }
    let inv_area = 1.0 / area;

    for y in min_y..=max_y {
        let py = y as f64 + 0.5;
        for x in min_x..=max_x {
            let px = x as f64 + 0.5;
            let p = [px, py, 0.0];
            let w0 = edge_fn(p1, p2, p) * inv_area;
            let w1 = edge_fn(p2, p0, p) * inv_area;
            let w2 = 1.0 - w0 - w1;
            if w0 >= -1e-6 && w1 >= -1e-6 && w2 >= -1e-6 {
                let z = w0 * p0[2] + w1 * p1[2] + w2 * p2[2];
                plot(x, y, z);
            }
        }
    }
}

#[inline]
fn edge_fn(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    (c[0] - a[0]) * (b[1] - a[1]) - (c[1] - a[1]) * (b[0] - a[0])
}

fn draw_rect_border(rgba: &mut [u8], w: usize, h: usize, c: [u8; 4]) {
    for x in 0..w {
        put_px(rgba, w, h, x, 0, c);
        put_px(rgba, w, h, x, h - 1, c);
    }
    for y in 0..h {
        put_px(rgba, w, h, 0, y, c);
        put_px(rgba, w, h, w - 1, y, c);
    }
}

fn put_px(rgba: &mut [u8], w: usize, h: usize, x: usize, y: usize, c: [u8; 4]) {
    if x < w && y < h {
        let i = (y * w + x) * 4;
        rgba[i..i + 4].copy_from_slice(&c);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text(
    rgba: &mut [u8],
    w: usize,
    h: usize,
    x0: usize,
    y0: usize,
    text: &str,
    scale: usize,
    c: [u8; 4],
) {
    let mut cx = x0;
    for ch in text.chars() {
        let g = bitmap_5x7(ch);
        for (row, &bits) in g.iter().enumerate() {
            for col in 0..5 {
                if (bits >> (4 - col)) & 1 == 1 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            put_px(rgba, w, h, cx + col * scale + sx, y0 + row * scale + sy, c);
                        }
                    }
                }
            }
        }
        cx += 6 * scale;
    }
}

fn bitmap_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        '/' => [0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b00000, 0b00000],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        _ => [0; 7],
    }
}

#[inline]
fn add3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
#[inline]
fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline]
fn scale3(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}
#[inline]
fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline]
fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
#[inline]
fn len3(a: [f64; 3]) -> f64 {
    dot3(a, a).sqrt()
}
#[inline]
fn norm3(a: [f64; 3]) -> [f64; 3] {
    let l = len3(a);
    if l > 1e-12 {
        scale3(a, 1.0 / l)
    } else {
        [0.0, 0.0, 0.0]
    }
}
