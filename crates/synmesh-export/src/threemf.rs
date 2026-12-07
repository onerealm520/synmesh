use flate2::write::DeflateEncoder;
use flate2::Compression;
use synmesh_core::Scene;
use std::fmt::Write as FmtWrite;
use std::io::Write;

/// Export a multi-part, multi-color Scene to a valid `.3mf` archive (Bambu Studio / OrcaSlicer / PrusaSlicer compatible).
/// Implemented in 100% pure Rust (ZIP + Deflate + CRC32) with zero C dependencies.
pub fn export_3mf(scene: &Scene) -> Result<Vec<u8>, String> {
    let content_types = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>
</Types>
"#;

    let rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>
</Relationships>
"#;

    let mut model = String::with_capacity(4096);
    model.push_str(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xml:lang="en-US" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
  <metadata name="Application">SynMesh 0.1.0 (Apache-2.0)</metadata>
  <resources>
    <basematerials id="1">
"#,
    );

    for (idx, part) in scene.parts.iter().enumerate() {
        let hex = part.material.hex_rgb();
        let mat_name = xml_escape(&format!("{}_{}", part.material.name, idx));
        let _ = writeln!(
            model,
            r#"      <base name="{}" displaycolor="{}"/>"#,
            mat_name, hex
        );
    }
    model.push_str("    </basematerials>\n");

    let mut object_ids: Vec<usize> = Vec::new();
    for (idx, part) in scene.parts.iter().enumerate() {
        let mesh_gl = part.mesh_gl();
        let num_prop = mesh_gl.num_prop as usize;
        if mesh_gl.tri_verts.is_empty() || num_prop < 3 {
            continue;
        }
        let obj_id = idx + 2;
        object_ids.push(obj_id);
        let part_name = xml_escape(&part.name);
        let _ = writeln!(
            model,
            r#"    <object id="{}" name="{}" type="model" pid="1" pindex="{}">"#,
            obj_id, part_name, idx
        );
        model.push_str("      <mesh>\n        <vertices>\n");
        let num_verts = mesh_gl.vert_properties.len() / num_prop;
        for v in 0..num_verts {
            let base = v * num_prop;
            let x = mesh_gl.vert_properties[base];
            let y = mesh_gl.vert_properties[base + 1];
            let z = mesh_gl.vert_properties[base + 2];
            let _ = writeln!(
                model,
                r#"          <vertex x="{:.5}" y="{:.5}" z="{:.5}"/>"#,
                x, y, z
            );
        }
        model.push_str("        </vertices>\n        <triangles>\n");
        let tri_count = mesh_gl.tri_verts.len() / 3;
        for t in 0..tri_count {
            let v1 = mesh_gl.tri_verts[t * 3];
            let v2 = mesh_gl.tri_verts[t * 3 + 1];
            let v3 = mesh_gl.tri_verts[t * 3 + 2];
            let _ = writeln!(
                model,
                r#"          <triangle v1="{}" v2="{}" v3="{}"/>"#,
                v1, v2, v3
            );
        }
        model.push_str("        </triangles>\n      </mesh>\n    </object>\n");
    }

    model.push_str("  </resources>\n  <build>\n");
    for obj_id in object_ids {
        let _ = writeln!(model, r#"    <item objectid="{}"/>"#, obj_id);
    }
    model.push_str("  </build>\n</model>\n");

    build_zip(&[
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", rels.as_bytes()),
        ("3D/3dmodel.model", model.as_bytes()),
    ])
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Minimal standards-compliant ZIP archive writer using Deflate compression.
fn build_zip(files: &[(&str, &[u8])]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut central_dir = Vec::new();

    for &(name, data) in files {
        let local_offset = out.len() as u32;
        let crc = crc32fast::hash(data);
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(data).map_err(|e| e.to_string())?;
        let compressed = encoder.finish().map_err(|e| e.to_string())?;

        let name_bytes = name.as_bytes();
        // Local File Header
        out.extend_from_slice(&0x04034b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&8u16.to_le_bytes()); // Deflate
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0u16.to_le_bytes()); // mod date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&compressed);

        // Central Directory Header
        central_dir.extend_from_slice(&0x02014b50u32.to_le_bytes());
        central_dir.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central_dir.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // flags
        central_dir.extend_from_slice(&8u16.to_le_bytes()); // Deflate
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // mod time
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // mod date
        central_dir.extend_from_slice(&crc.to_le_bytes());
        central_dir.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
        central_dir.extend_from_slice(&(data.len() as u32).to_le_bytes());
        central_dir.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // extra len
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // comment len
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // disk start
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central_dir.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central_dir.extend_from_slice(&local_offset.to_le_bytes());
        central_dir.extend_from_slice(name_bytes);
    }

    let cd_offset = out.len() as u32;
    let cd_size = central_dir.len() as u32;
    out.extend_from_slice(&central_dir);

    // End of Central Directory Record
    out.extend_from_slice(&0x06054b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());

    Ok(out)
}
