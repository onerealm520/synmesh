use synmesh_core::Scene;
use serde_json::{json, Value};
use std::collections::HashMap;

const CREASE_COS: f32 = 0.819152; // cos(35 deg): sharp CAD edges stay crisp, curved surfaces smooth!

/// Export a Scene to a valid glTF 2.0 binary (.glb) buffer.
/// - Converts SynMesh Z-up millimeters to glTF 2.0 Y-up meters: (x, y, z) -> (x*0.001, z*0.001, -y*0.001).
/// - Uses crease-angle smooth/hard normal splitting (35 deg) + indexed vertex sharing for smaller files
///   and buttery-smooth curved game assets alongside razor-sharp mechanical edges.
/// - Emits full PBR materials: KHR_materials_transmission, KHR_materials_ior,
///   emissiveFactor, KHR_materials_emissive_strength, and baseColorTexture when texture_uri is set.
pub fn export_glb(scene: &Scene) -> Result<Vec<u8>, String> {
    let mut bin: Vec<u8> = Vec::new();
    let mut buffer_views: Vec<Value> = Vec::new();
    let mut accessors: Vec<Value> = Vec::new();
    let mut materials: Vec<Value> = Vec::new();
    let mut images: Vec<Value> = Vec::new();
    let mut textures: Vec<Value> = Vec::new();
    let mut meshes: Vec<Value> = Vec::new();
    let mut nodes: Vec<Value> = Vec::new();

    let mut used_transmission = false;
    let mut used_ior = false;
    let mut used_emissive_strength = false;

    for (part_idx, part) in scene.parts.iter().enumerate() {
        let mesh_gl = part.mesh_gl();
        let num_prop = mesh_gl.num_prop as usize;
        if mesh_gl.tri_verts.is_empty() || num_prop < 3 {
            continue;
        }

        let num_src_verts = mesh_gl.vert_properties.len() / num_prop;
        let tri_count = mesh_gl.tri_verts.len() / 3;

        // Pre-transform source vertices to glTF Y-up meters (right-handed det = +1)
        let mut src_pos: Vec<[f32; 3]> = Vec::with_capacity(num_src_verts);
        for v in 0..num_src_verts {
            let base = v * num_prop;
            let x = mesh_gl.vert_properties[base] * 0.001;
            let y = mesh_gl.vert_properties[base + 1] * 0.001;
            let z = mesh_gl.vert_properties[base + 2] * 0.001;
            src_pos.push([x, z, -y]);
        }

        // Compute per-triangle normals + adjacency list per source vertex
        let mut tri_normals: Vec<[f32; 3]> = Vec::with_capacity(tri_count);
        let mut tri_areas: Vec<f32> = Vec::with_capacity(tri_count);
        let mut vert_tris: Vec<Vec<usize>> = vec![Vec::new(); num_src_verts];

        for t in 0..tri_count {
            let i0 = mesh_gl.tri_verts[t * 3] as usize;
            let i1 = mesh_gl.tri_verts[t * 3 + 1] as usize;
            let i2 = mesh_gl.tri_verts[t * 3 + 2] as usize;
            let v0 = src_pos[i0];
            let v1 = src_pos[i1];
            let v2 = src_pos[i2];
            let e1 = [v1[0] - v0[0], v1[1] - v0[1], v1[2] - v0[2]];
            let e2 = [v2[0] - v0[0], v2[1] - v0[1], v2[2] - v0[2]];
            let cx = e1[1] * e2[2] - e1[2] * e2[1];
            let cy = e1[2] * e2[0] - e1[0] * e2[2];
            let cz = e1[0] * e2[1] - e1[1] * e2[0];
            let len = (cx * cx + cy * cy + cz * cz).sqrt();
            let n = if len > 1e-12 {
                [cx / len, cy / len, cz / len]
            } else {
                [0.0, 1.0, 0.0]
            };
            tri_normals.push(n);
            tri_areas.push(len.max(1e-9));
            vert_tris[i0].push(t);
            vert_tris[i1].push(t);
            vert_tris[i2].push(t);
        }

        // Build indexed vertex buffer with crease-angle normal smoothing
        let mut positions: Vec<f32> = Vec::new();
        let mut normals: Vec<f32> = Vec::new();
        let mut uvs: Vec<f32> = Vec::new();
        let mut indices: Vec<u32> = Vec::with_capacity(tri_count * 3);
        let mut dedup: HashMap<(usize, i32, i32, i32, i32, i32), u32> = HashMap::new();

        let mut min_p = [f32::INFINITY; 3];
        let mut max_p = [f32::NEG_INFINITY; 3];

        for t in 0..tri_count {
            let fn0 = tri_normals[t];
            for corner in 0..3 {
                let vi = mesh_gl.tri_verts[t * 3 + corner] as usize;
                let mut acc = [0.0f32; 3];
                for &nt in &vert_tris[vi] {
                    let nn = tri_normals[nt];
                    let dot = fn0[0] * nn[0] + fn0[1] * nn[1] + fn0[2] * nn[2];
                    if dot >= CREASE_COS {
                        let w = tri_areas[nt];
                        acc[0] += nn[0] * w;
                        acc[1] += nn[1] * w;
                        acc[2] += nn[2] * w;
                    }
                }
                let alen = (acc[0] * acc[0] + acc[1] * acc[1] + acc[2] * acc[2]).sqrt();
                let n = if alen > 1e-12 {
                    [acc[0] / alen, acc[1] / alen, acc[2] / alen]
                } else {
                    fn0
                };

                let p = src_pos[vi];
                // Box-projected planar UV coordinates (consistent per dominant face axis)
                let (u, w) = if fn0[1].abs() >= fn0[0].abs() && fn0[1].abs() >= fn0[2].abs() {
                    (p[0] * 10.0, p[2] * 10.0)
                } else if fn0[0].abs() >= fn0[1].abs() && fn0[0].abs() >= fn0[2].abs() {
                    (p[2] * 10.0, p[1] * 10.0)
                } else {
                    (p[0] * 10.0, p[1] * 10.0)
                };

                let key = (
                    vi,
                    (n[0] * 1000.0).round() as i32,
                    (n[1] * 1000.0).round() as i32,
                    (n[2] * 1000.0).round() as i32,
                    (u * 1000.0).round() as i32,
                    (w * 1000.0).round() as i32,
                );
                let out_idx = if let Some(&existing) = dedup.get(&key) {
                    existing
                } else {
                    let idx = (positions.len() / 3) as u32;
                    for i in 0..3 {
                        min_p[i] = min_p[i].min(p[i]);
                        max_p[i] = max_p[i].max(p[i]);
                    }
                    positions.extend_from_slice(&p);
                    normals.extend_from_slice(&n);
                    uvs.push(u);
                    uvs.push(w);
                    dedup.insert(key, idx);
                    idx
                };
                indices.push(out_idx);
            }
        }

        let vert_count = positions.len() / 3;

        // Write INDICES buffer view (ELEMENT_ARRAY_BUFFER = 34963)
        pad4(&mut bin, 0);
        let idx_offset = bin.len();
        for &ix in &indices {
            bin.extend_from_slice(&ix.to_le_bytes());
        }
        let idx_len = bin.len() - idx_offset;
        let idx_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": idx_offset,
            "byteLength": idx_len,
            "target": 34963
        }));
        let idx_acc = accessors.len();
        accessors.push(json!({
            "bufferView": idx_bv,
            "componentType": 5125, // UNSIGNED_INT
            "count": indices.len(),
            "type": "SCALAR",
            "min": [0],
            "max": [vert_count.saturating_sub(1)]
        }));

        // Write POSITIONS buffer view
        pad4(&mut bin, 0);
        let pos_offset = bin.len();
        for f in &positions {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        let pos_len = bin.len() - pos_offset;
        let pos_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": pos_offset,
            "byteLength": pos_len,
            "target": 34962
        }));
        let pos_acc = accessors.len();
        accessors.push(json!({
            "bufferView": pos_bv,
            "componentType": 5126,
            "count": vert_count,
            "type": "VEC3",
            "min": [min_p[0], min_p[1], min_p[2]],
            "max": [max_p[0], max_p[1], max_p[2]]
        }));

        // Write NORMALS buffer view
        pad4(&mut bin, 0);
        let norm_offset = bin.len();
        for f in &normals {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        let norm_len = bin.len() - norm_offset;
        let norm_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": norm_offset,
            "byteLength": norm_len,
            "target": 34962
        }));
        let norm_acc = accessors.len();
        accessors.push(json!({
            "bufferView": norm_bv,
            "componentType": 5126,
            "count": vert_count,
            "type": "VEC3"
        }));

        // Write UV0 buffer view
        pad4(&mut bin, 0);
        let uv_offset = bin.len();
        for f in &uvs {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        let uv_len = bin.len() - uv_offset;
        let uv_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": uv_offset,
            "byteLength": uv_len,
            "target": 34962
        }));
        let uv_acc = accessors.len();
        accessors.push(json!({
            "bufferView": uv_bv,
            "componentType": 5126,
            "count": vert_count,
            "type": "VEC2"
        }));

        // Build full glTF 2.0 PBR Material (with optional baseColorTexture from texture_uri!)
        let m = &part.material;
        let mut pbr = serde_json::Map::new();
        pbr.insert(
            "baseColorFactor".into(),
            json!([m.color[0], m.color[1], m.color[2], m.color[3]]),
        );
        pbr.insert("metallicFactor".into(), json!(m.metallic));
        pbr.insert("roughnessFactor".into(), json!(m.roughness));

        if let Some(ref uri) = m.texture_uri {
            let img_idx = images.len();
            images.push(json!({ "uri": uri }));
            let tex_idx = textures.len();
            textures.push(json!({ "sampler": 0, "source": img_idx }));
            pbr.insert("baseColorTexture".into(), json!({ "index": tex_idx }));
        }

        let mut mat_obj = serde_json::Map::new();
        mat_obj.insert("name".into(), json!(format!("{}_{}", m.name, part_idx)));
        mat_obj.insert("pbrMetallicRoughness".into(), Value::Object(pbr));

        let mut extensions = serde_json::Map::new();
        if m.transmission > 0.005 {
            used_transmission = true;
            used_ior = true;
            extensions.insert(
                "KHR_materials_transmission".into(),
                json!({ "transmissionFactor": m.transmission.clamp(0.0, 1.0) }),
            );
            extensions.insert("KHR_materials_ior".into(), json!({ "ior": m.ior }));
            mat_obj.insert("doubleSided".into(), json!(true));
        }
        if m.color[3] < 0.995 && m.transmission <= 0.005 {
            mat_obj.insert("alphaMode".into(), json!("BLEND"));
        }
        if m.is_emissive() {
            mat_obj.insert(
                "emissiveFactor".into(),
                json!([m.emission[0], m.emission[1], m.emission[2]]),
            );
            if m.emissive_strength > 1.001 {
                used_emissive_strength = true;
                extensions.insert(
                    "KHR_materials_emissive_strength".into(),
                    json!({ "emissiveStrength": m.emissive_strength }),
                );
            }
        }
        if !extensions.is_empty() {
            mat_obj.insert("extensions".into(), Value::Object(extensions));
        }

        let mat_idx = materials.len();
        materials.push(Value::Object(mat_obj));

        let mesh_idx = meshes.len();
        meshes.push(json!({
            "name": part.name,
            "primitives": [{
                "attributes": {
                    "POSITION": pos_acc,
                    "NORMAL": norm_acc,
                    "TEXCOORD_0": uv_acc
                },
                "indices": idx_acc,
                "material": mat_idx,
                "mode": 4
            }]
        }));

        nodes.push(json!({
            "name": part.name,
            "mesh": mesh_idx
        }));
    }

    pad4(&mut bin, 0);

    let mut extensions_used: Vec<&str> = Vec::new();
    if used_transmission {
        extensions_used.push("KHR_materials_transmission");
    }
    if used_ior {
        extensions_used.push("KHR_materials_ior");
    }
    if used_emissive_strength {
        extensions_used.push("KHR_materials_emissive_strength");
    }

    let node_indices: Vec<usize> = (0..nodes.len()).collect();
    let mut root = json!({
        "asset": {
            "version": "2.0",
            "generator": "SynMesh 0.1.0 (Apache-2.0, pure-Rust manifold-rust)"
        },
        "scene": 0,
        "scenes": [{
            "name": "SynMeshScene",
            "nodes": node_indices,
            "extras": {
                "params": scene.resolved_params,
                "metrics": scene.metrics
            }
        }],
        "nodes": nodes,
        "meshes": meshes,
        "materials": materials,
        "accessors": accessors,
        "bufferViews": buffer_views,
        "buffers": [{
            "byteLength": bin.len()
        }]
    });

    if !textures.is_empty() {
        let obj = root.as_object_mut().unwrap();
        obj.insert(
            "samplers".into(),
            json!([{ "magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497 }]),
        );
        obj.insert("images".into(), Value::Array(images));
        obj.insert("textures".into(), Value::Array(textures));
    }

    if !extensions_used.is_empty() {
        root.as_object_mut()
            .unwrap()
            .insert("extensionsUsed".into(), json!(extensions_used));
    }

    let mut json_bytes = serde_json::to_vec(&root).map_err(|e| e.to_string())?;
    pad4(&mut json_bytes, b' ');

    let total_length = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total_length);
    // GLB Header
    glb.extend_from_slice(&0x46546C67u32.to_le_bytes()); // "glTF"
    glb.extend_from_slice(&2u32.to_le_bytes()); // version 2
    glb.extend_from_slice(&(total_length as u32).to_le_bytes());
    // JSON Chunk
    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x4E4F534Au32.to_le_bytes()); // "JSON"
    glb.extend_from_slice(&json_bytes);
    // BIN Chunk
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x004E4942u32.to_le_bytes()); // "BIN\0"
    glb.extend_from_slice(&bin);

    Ok(glb)
}

fn pad4(buf: &mut Vec<u8>, byte: u8) {
    while !buf.len().is_multiple_of(4) {
        buf.push(byte);
    }
}
