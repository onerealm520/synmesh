pub mod glb;
pub mod obj;
pub mod png;
pub mod render;
pub mod stl;
pub mod svg;
pub mod threemf;

pub use glb::export_glb;
pub use obj::export_obj;
pub use png::encode_rgba_png;
pub use render::{render_4view_png, render_named_view_png, render_turntable_frames};
pub use stl::export_stl;
pub use svg::export_svg_blueprint;
pub use threemf::export_3mf;

#[cfg(test)]
mod tests {
    use super::*;
    use synmesh_core::{Material, Scene, Solid};
    use serde_json::Value;

    fn sample_scene() -> Scene {
        let mut s = Scene::default();
        let mut textured = Material::preset("oak_wood");
        textured.texture_uri = Some("textures/oak_albedo.png".to_string());
        let base = Solid::rounded_box(80.0, 60.0, 12.0, 4.0, 20)
            .ground()
            .with_material(textured);
        let glass = Solid::cube(60.0, 40.0, 40.0)
            .shell_open_top(3.0, 3.0)
            .on(&base)
            .with_material(Material::preset("clear_acrylic"));
        let led = Solid::sphere(8.0, 24)
            .on(&base)
            .with_material(Material::preset("neon_cyan"));
        s.parts = vec![base, glass, led];
        s
    }

    #[test]
    fn test_glb_indexed_pbr_extensions_and_texture_uri() {
        let scene = sample_scene();
        let bytes = export_glb(&scene).expect("glb export failed");
        assert_eq!(&bytes[0..4], b"glTF");
        let jlen = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
        let json: Value = serde_json::from_slice(&bytes[20..20 + jlen]).expect("invalid gltf json");

        let exts = json["extensionsUsed"].as_array().unwrap();
        assert!(exts.iter().any(|e| e == "KHR_materials_transmission"));
        assert!(exts.iter().any(|e| e == "KHR_materials_ior"));
        assert!(exts.iter().any(|e| e == "KHR_materials_emissive_strength"));
        assert_eq!(json["images"][0]["uri"], "textures/oak_albedo.png");
        assert_eq!(
            json["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["index"],
            0
        );
        // Indexed primitive check
        assert!(json["meshes"][0]["primitives"][0]["indices"].is_number());
    }

    #[test]
    fn test_stl_roundtrip_into_manifold() {
        let scene = sample_scene();
        let stl = export_stl(&scene);
        assert!(stl.len() > 84);
        let reimported = Solid::from_stl_bytes(&stl).expect("stl reimport failed");
        assert!(reimported.is_watertight());
    }

    #[test]
    fn test_obj_and_glb_roundtrip_into_manifold() {
        let mut s = Scene::default();
        s.parts.push(Solid::cube(30.0, 20.0, 15.0).ground());
        let obj = export_obj(&s);
        assert!(obj.contains("o box"));
        let from_obj = synmesh_core::import_obj_bytes(obj.as_bytes()).expect("obj reimport failed");
        assert!(from_obj.is_watertight());

        let glb = export_glb(&s).expect("glb export failed");
        let from_glb = synmesh_core::import_glb_bytes(&glb).expect("glb reimport failed");
        assert!(from_glb.is_watertight());
        assert!((from_glb.volume() - 9000.0).abs() < 10.0);
    }

    #[test]
    fn test_3mf_zip_archive_valid() {
        let scene = sample_scene();
        let z = export_3mf(&scene).expect("3mf export failed");
        assert_eq!(&z[0..4], b"PK\x03\x04");
        let text = String::from_utf8_lossy(&z);
        assert!(text.contains("[Content_Types].xml"));
        assert!(text.contains("3D/3dmodel.model"));
    }

    #[test]
    fn test_svg_curved_silhouette_sphere() {
        let mut s = Scene::default();
        s.parts.push(Solid::sphere(25.0, 24).ground());
        let svg = export_svg_blueprint(&s);
        // Must have projected paths in all 3 views (Top, Front, Right)
        assert_eq!(svg.matches("<path d=\"M").count(), 3);
    }

    #[test]
    fn test_render_4view_png_valid() {
        let scene = sample_scene();
        let png = render_4view_png(&scene, 160).expect("png render failed");
        assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        let w = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
        let h = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
        assert_eq!((w, h), (320, 320));
    }
}
