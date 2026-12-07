use synmesh_core::Scene;

/// Export all parts in a Scene into a standard binary STL file (millimeters, Z-up).
pub fn export_stl(scene: &Scene) -> Vec<u8> {
    let mut tris: Vec<([f32; 3], [f32; 3], [f32; 3])> = Vec::new();
    for part in &scene.parts {
        let mesh = part.mesh_gl();
        let num_prop = mesh.num_prop as usize;
        if num_prop < 3 || mesh.tri_verts.is_empty() {
            continue;
        }
        let n = mesh.tri_verts.len() / 3;
        for t in 0..n {
            let get = |idx: u32| -> [f32; 3] {
                let b = (idx as usize) * num_prop;
                [
                    mesh.vert_properties[b],
                    mesh.vert_properties[b + 1],
                    mesh.vert_properties[b + 2],
                ]
            };
            tris.push((
                get(mesh.tri_verts[t * 3]),
                get(mesh.tri_verts[t * 3 + 1]),
                get(mesh.tri_verts[t * 3 + 2]),
            ));
        }
    }

    let mut out = Vec::with_capacity(84 + tris.len() * 50);
    let mut header = [0u8; 80];
    let label = b"SynMesh 0.1.0 (Apache-2.0, pure-Rust manifold-rust)";
    header[..label.len()].copy_from_slice(label);
    out.extend_from_slice(&header);
    out.extend_from_slice(&(tris.len() as u32).to_le_bytes());

    for (v0, v1, v2) in tris {
        let e1 = [v1[0] - v0[0], v1[1] - v0[1], v1[2] - v0[2]];
        let e2 = [v2[0] - v0[0], v2[1] - v0[1], v2[2] - v0[2]];
        let mut n = [
            e1[1] * e2[2] - e1[2] * e2[1],
            e1[2] * e2[0] - e1[0] * e2[2],
            e1[0] * e2[1] - e1[1] * e2[0],
        ];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if len > 1e-12 {
            n[0] /= len;
            n[1] /= len;
            n[2] /= len;
        }
        for v in [n, v0, v1, v2] {
            for c in v {
                out.extend_from_slice(&c.to_le_bytes());
            }
        }
        out.extend_from_slice(&0u16.to_le_bytes());
    }

    out
}
