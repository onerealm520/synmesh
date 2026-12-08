pub mod geom;
pub mod material;
pub mod modeling;
pub mod scene;

pub use geom::{BoundingBox, DfmReport, SectionInfo, Solid};
pub use material::Material;
pub use modeling::{
    bisect_solid, deform_solid, import_glb_bytes, import_obj_bytes, make_arc_tube,
    make_extrude_2d_holes, make_gear, make_thread, sample_bezier_3d,
};
pub use scene::{
    ContactEdge, ContactState, EvalReport, LintReport, ParamKind, ParamSpec, PartReport, Scene,
};

use manifold_rust::linalg::Vec3;
use manifold_rust::manifold::Manifold;
use manifold_rust::types::Error as MError;
use serde::{Deserialize, Serialize};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CoplanarFuzzResult {
    pub total_cases: usize,
    pub passed: usize,
    pub non_manifold_failures: usize,
    pub volume_drift_failures: usize,
    pub max_rel_vol_error: f64,
    pub elapsed_ms: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HolePlateBenchResult {
    pub holes: usize,
    pub elapsed_ms: f64,
    pub triangles: usize,
    pub genus: i32,
    pub volume: f64,
    pub watertight: bool,
}

/// Reproduces the exact 800-case coplanar/touching axis-aligned box fuzz test from forma Issue #190
/// (where forma failed 64/800 cases: 21 non-manifold + 42 volume drift + 1 empty-solid mismatch).
/// Uses an exact 3D cell-decomposition referee to verify ground-truth volume!
pub fn run_coplanar_fuzz_800() -> CoplanarFuzzResult {
    #[cfg(not(target_arch = "wasm32"))]
    let t0 = Instant::now();
    let mut rng: u64 = 0x5EED_C0DE_2026_1207;
    let mut next_u64 = || -> u64 {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };

    let total_cases = 800usize;
    let mut passed = 0usize;
    let mut non_manifold_failures = 0usize;
    let mut volume_drift_failures = 0usize;
    let mut max_rel_vol_error = 0.0f64;

    for case_idx in 0..total_cases {
        let step = if case_idx < 600 { 0.5 } else { 0.37 };
        let n_ops = 2 + (next_u64() as usize % 5); // 2..=6 boxes
        let mut boxes: Vec<([f64; 3], [f64; 3], u8)> = Vec::with_capacity(n_ops);

        let mut cur: Option<Manifold> = None;
        for i in 0..n_ops {
            let gx = (next_u64() % 5) as f64 * step;
            let gy = (next_u64() % 5) as f64 * step;
            let gz = (next_u64() % 5) as f64 * step;
            let sx = (1 + (next_u64() % 3)) as f64 * step;
            let sy = (1 + (next_u64() % 3)) as f64 * step;
            let sz = (1 + (next_u64() % 3)) as f64 * step;
            let op = if i == 0 { 0 } else { (next_u64() % 3) as u8 }; // 0=add, 1=cut, 2=intersect
            let b = Manifold::cube(Vec3::new(sx, sy, sz), false).translate(Vec3::new(gx, gy, gz));
            boxes.push(([gx, gy, gz], [gx + sx, gy + sy, gz + sz], op));
            cur = Some(match cur {
                None => b,
                Some(acc) => match op {
                    0 => acc.union(&b),
                    1 => acc.difference(&b),
                    _ => acc.intersection(&b),
                },
            });
        }
        let m = cur.unwrap();
        let exact_vol = exact_box_csg_volume(&boxes);

        if m.status() != MError::NoError {
            non_manifold_failures += 1;
            continue;
        }
        let got_vol = m.volume();
        let rel_err = if exact_vol > 1e-9 {
            (got_vol - exact_vol).abs() / exact_vol
        } else {
            got_vol.abs()
        };
        if rel_err > max_rel_vol_error {
            max_rel_vol_error = rel_err;
        }
        if rel_err > 1e-5 {
            volume_drift_failures += 1;
        } else {
            passed += 1;
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    #[cfg(target_arch = "wasm32")]
    let elapsed_ms = 0.0;

    CoplanarFuzzResult {
        total_cases,
        passed,
        non_manifold_failures,
        volume_drift_failures,
        max_rel_vol_error,
        elapsed_ms,
    }
}

fn exact_box_csg_volume(ops: &[([f64; 3], [f64; 3], u8)]) -> f64 {
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    let mut zs = Vec::new();
    for (mn, mx, _) in ops {
        xs.push(mn[0]);
        xs.push(mx[0]);
        ys.push(mn[1]);
        ys.push(mx[1]);
        zs.push(mn[2]);
        zs.push(mx[2]);
    }
    let dedup = |v: &mut Vec<f64>| {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
    };
    dedup(&mut xs);
    dedup(&mut ys);
    dedup(&mut zs);

    let mut vol = 0.0;
    for ix in 0..xs.len().saturating_sub(1) {
        let cx = 0.5 * (xs[ix] + xs[ix + 1]);
        let dx = xs[ix + 1] - xs[ix];
        for iy in 0..ys.len().saturating_sub(1) {
            let cy = 0.5 * (ys[iy] + ys[iy + 1]);
            let dy = ys[iy + 1] - ys[iy];
            for iz in 0..zs.len().saturating_sub(1) {
                let cz = 0.5 * (zs[iz] + zs[iz + 1]);
                let dz = zs[iz + 1] - zs[iz];
                let mut inside = false;
                for (mn, mx, op) in ops {
                    let hit = cx > mn[0] && cx < mx[0] && cy > mn[1] && cy < mx[1] && cz > mn[2] && cz < mx[2];
                    inside = match op {
                        0 => inside || hit,
                        1 => inside && !hit,
                        _ => inside && hit,
                    };
                }
                if inside {
                    vol += dx * dy * dz;
                }
            }
        }
    }
    vol
}

/// Reproduces the exact 20x20 (400-hole) plate benchmark from forma Issue #193.
pub fn run_400_hole_plate_bench() -> HolePlateBenchResult {
    #[cfg(not(target_arch = "wasm32"))]
    let t0 = Instant::now();
    let plate = Solid::cube(2.0, 2.0, 0.05);
    let hole = Solid::cylinder(0.03, 0.2, 16);
    let cutter = hole.pattern_grid(20, 20, 0.1, 0.1, true);
    let result = plate.cut(&cutter);
    #[cfg(not(target_arch = "wasm32"))]
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    #[cfg(target_arch = "wasm32")]
    let elapsed_ms = 0.0;
    HolePlateBenchResult {
        holes: 400,
        elapsed_ms,
        triangles: result.num_tri(),
        genus: result.genus(),
        volume: result.volume(),
        watertight: result.is_watertight(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_coplanar_fuzz_800_zero_failures() {
        let res = run_coplanar_fuzz_800();
        assert_eq!(res.passed, 800);
        assert_eq!(res.non_manifold_failures, 0);
        assert_eq!(res.volume_drift_failures, 0);
        assert!(res.max_rel_vol_error < 1e-10);
    }

    #[test]
    fn test_400_hole_plate_exact_genus() {
        let res = run_400_hole_plate_bench();
        assert!(res.watertight);
        assert_eq!(res.genus, 400);
        assert!(res.triangles > 20_000);
    }

    #[test]
    fn test_contour_shell_on_cylinder() {
        let cup = Solid::cylinder(20.0, 40.0, 48).ground().shell_open_top(2.0, 3.0);
        assert!(cup.is_watertight());
        let sec = cup.section(20.0);
        // Hollow circular ring must have 2 contours (outer + inner circle) and exact annular area!
        assert_eq!(sec.contours, 2);
        let expected_area = std::f64::consts::PI * (20.0_f64.powi(2) - 18.0_f64.powi(2));
        let rel_err = (sec.area - expected_area).abs() / expected_area;
        assert!(rel_err < 0.02, "expected annular area ~{}, got {}", expected_area, sec.area);
    }

    #[test]
    fn test_pipe_and_loft_watertight() {
        let p = Solid::pipe(&[[0.0, 0.0, 0.0], [0.0, 0.0, 30.0], [25.0, 0.0, 30.0]], 4.0, 16)
            .expect("pipe failed");
        assert!(p.is_watertight());
        assert!(p.volume() > 1000.0);

        let vase = Solid::loft_rings(&[(0.0, 18.0, 18.0), (25.0, 10.0, 10.0), (50.0, 22.0, 22.0)], 32)
            .expect("loft failed");
        assert!(vase.is_watertight());
        assert!(vase.volume() > 10_000.0);
    }

    #[test]
    fn test_gear_thread_arc_deform_bisect_and_lint() {
        let g = make_gear(16, 2.0, 8.0, 20.0, 4.0).expect("gear failed");
        assert!(g.is_watertight());

        let t = make_thread(5.0, 6.2, 2.0, 5.0, 28).expect("thread failed");
        assert!(t.is_watertight());

        let arc = make_arc_tube([20.0, 0.0, 20.0], 12.0, 14.0, -80.0, 80.0, 3.0, 16)
            .expect("arc_tube failed");
        assert!(arc.is_watertight());

        let twisted = deform_solid(&Solid::cube(10.0, 10.0, 40.0), "twist", "z", 90.0)
            .expect("deform twist failed");
        assert!(twisted.is_watertight());

        let half = bisect_solid(&Solid::sphere(15.0, 24), [0.0, 0.0, 1.0], 0.0, true)
            .expect("bisect failed");
        assert!(half.is_watertight());
        assert!(half.bbox().min[2] >= -0.05);

        // Contact-graph lint: base + part resting on base = CONTACT + CLEAN
        let base = Solid::cube(40.0, 40.0, 10.0).ground();
        let top = Solid::cube(20.0, 20.0, 10.0).on(&base);
        let scene = Scene {
            parts: vec![base, top],
            ..Default::default()
        };
        let lint = scene.lint();
        assert!(lint.clean, "expected clean contact, got {:?}", lint.issues);
        assert!(lint.warn_only_summary().is_none());
        assert_eq!(lint.contacts.len(), 1);
        assert_eq!(lint.contacts[0].state, ContactState::Contact);
    }

    #[test]
    fn test_delta_summary_folds_unchanged_parts() {
        let p1 = Solid::new("p1", Solid::cube(20.0, 20.0, 5.0).ground().manifold);
        let p2 = Solid::new("p2", Solid::cube(10.0, 10.0, 5.0).ground().translate(30.0, 0.0, 0.0).manifold);
        let p3 = Solid::new("p3", Solid::cube(10.0, 10.0, 5.0).ground().translate(60.0, 0.0, 0.0).manifold);
        let p4 = Solid::new("p4", Solid::cube(12.0, 12.0, 8.0).ground().translate(90.0, 0.0, 0.0).manifold);

        let scene1 = Scene {
            parts: vec![p1.clone(), p2.clone(), p3.clone()],
            ..Default::default()
        };
        let rep1 = scene1.eval_report(1.0);

        let scene2 = Scene {
            parts: vec![p1, p2, p4],
            ..Default::default()
        };
        let rep2 = scene2.eval_report(1.0);
        let delta = rep2.delta_summary(Some(&rep1));
        assert!(delta.contains("unchanged (2): p1, p2"), "got:\n{}", delta);
        assert!(delta.contains("part 'p4' [NEW]"), "got:\n{}", delta);
        assert!(delta.contains("removed: p3"), "got:\n{}", delta);
    }
}
