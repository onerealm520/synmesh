use synmesh_core::Scene;
use std::fmt::Write as FmtWrite;

/// Export a Scene into a multi-object Wavefront `.obj` file (millimeters, Z-up).
pub fn export_obj(scene: &Scene) -> String {
    let mut out = String::with_capacity(4096);
    out.push_str("# SynMesh 0.1.0 (Apache-2.0, pure-Rust manifold-rust)\n");
    let mut vert_offset: u32 = 1; // OBJ indices are 1-based

    for part in &scene.parts {
        let mesh = part.mesh_gl();
        let num_prop = mesh.num_prop as usize;
        if num_prop < 3 || mesh.tri_verts.is_empty() {
            continue;
        }
        let _ = writeln!(out, "o {}", part.name);
        let num_verts = mesh.vert_properties.len() / num_prop;
        for v in 0..num_verts {
            let b = v * num_prop;
            let _ = writeln!(
                out,
                "v {:.5} {:.5} {:.5}",
                mesh.vert_properties[b],
                mesh.vert_properties[b + 1],
                mesh.vert_properties[b + 2]
            );
        }
        let n_tri = mesh.tri_verts.len() / 3;
        for t in 0..n_tri {
            let a = mesh.tri_verts[t * 3] + vert_offset;
            let b = mesh.tri_verts[t * 3 + 1] + vert_offset;
            let c = mesh.tri_verts[t * 3 + 2] + vert_offset;
            let _ = writeln!(out, "f {} {} {}", a, b, c);
        }
        vert_offset += num_verts as u32;
    }

    out
}
