use serde::{Deserialize, Serialize};

/// Full glTF 2.0 PBR material with glass transmission, LED emission, and optional texture URI.
/// Solves key game/video/e-commerce limitations of flat-color engines.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Material {
    pub name: String,
    /// Linear RGBA base color [0..1]
    pub color: [f32; 4],
    /// Metallic factor [0..1]
    pub metallic: f32,
    /// Roughness factor [0..1]
    pub roughness: f32,
    /// KHR_materials_transmission factor [0..1] (e.g. 0.92 for clear acrylic/glass)
    pub transmission: f32,
    /// Index of refraction (1.49 for acrylic/PMMA, 1.50 for glass)
    pub ior: f32,
    /// Emissive RGB factor [0..1] (for LED/neon/screens)
    pub emission: [f32; 3],
    /// KHR_materials_emissive_strength multiplier (>= 1.0 for HDR glow)
    pub emissive_strength: f32,
    /// Optional external/data URI texture reference for UV-mapped game/product assets
    pub texture_uri: Option<String>,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            name: "default_pla".to_string(),
            color: [0.78, 0.80, 0.84, 1.0],
            metallic: 0.05,
            roughness: 0.45,
            transmission: 0.0,
            ior: 1.5,
            emission: [0.0, 0.0, 0.0],
            emissive_strength: 1.0,
            texture_uri: None,
        }
    }
}

impl Material {
    pub fn preset(name: &str) -> Self {
        match name.to_ascii_lowercase().as_str() {
            "clear_acrylic" | "acrylic" | "glass" => Self {
                name: name.to_string(),
                color: [0.92, 0.97, 1.0, 0.28],
                metallic: 0.0,
                roughness: 0.06,
                transmission: 0.92,
                ior: 1.49,
                emission: [0.0, 0.0, 0.0],
                emissive_strength: 1.0,
                texture_uri: None,
            },
            "frosted_acrylic" | "frosted_glass" => Self {
                name: name.to_string(),
                color: [0.90, 0.94, 0.98, 0.55],
                metallic: 0.0,
                roughness: 0.35,
                transmission: 0.65,
                ior: 1.49,
                emission: [0.0, 0.0, 0.0],
                emissive_strength: 1.0,
                texture_uri: None,
            },
            "neon_cyan" | "led_cyan" => Self {
                name: name.to_string(),
                color: [0.10, 0.95, 1.0, 1.0],
                metallic: 0.0,
                roughness: 0.2,
                transmission: 0.0,
                ior: 1.5,
                emission: [0.10, 0.95, 1.0],
                emissive_strength: 4.0,
                texture_uri: None,
            },
            "neon_pink" | "led_pink" | "cyber_pink" => Self {
                name: name.to_string(),
                color: [1.0, 0.12, 0.58, 1.0],
                metallic: 0.0,
                roughness: 0.2,
                transmission: 0.0,
                ior: 1.5,
                emission: [1.0, 0.12, 0.58],
                emissive_strength: 4.5,
                texture_uri: None,
            },
            "neon_amber" | "led_warm" => Self {
                name: name.to_string(),
                color: [1.0, 0.72, 0.18, 1.0],
                metallic: 0.0,
                roughness: 0.25,
                transmission: 0.0,
                ior: 1.5,
                emission: [1.0, 0.68, 0.15],
                emissive_strength: 3.5,
                texture_uri: None,
            },
            "brushed_steel" | "steel" | "aluminum" => Self {
                name: name.to_string(),
                color: [0.72, 0.76, 0.82, 1.0],
                metallic: 0.92,
                roughness: 0.26,
                transmission: 0.0,
                ior: 1.5,
                emission: [0.0, 0.0, 0.0],
                emissive_strength: 1.0,
                texture_uri: None,
            },
            "anodized_black" | "matte_black" | "carbon" => Self {
                name: name.to_string(),
                color: [0.11, 0.12, 0.14, 1.0],
                metallic: 0.18,
                roughness: 0.52,
                transmission: 0.0,
                ior: 1.5,
                emission: [0.0, 0.0, 0.0],
                emissive_strength: 1.0,
                texture_uri: None,
            },
            "bambu_orange" | "orange" => Self {
                name: name.to_string(),
                color: [0.95, 0.36, 0.08, 1.0],
                metallic: 0.02,
                roughness: 0.42,
                transmission: 0.0,
                ior: 1.5,
                emission: [0.0, 0.0, 0.0],
                emissive_strength: 1.0,
                texture_uri: None,
            },
            "oak_wood" | "wood" => Self {
                name: name.to_string(),
                color: [0.64, 0.46, 0.28, 1.0],
                metallic: 0.0,
                roughness: 0.72,
                transmission: 0.0,
                ior: 1.5,
                emission: [0.0, 0.0, 0.0],
                emissive_strength: 1.0,
                texture_uri: None,
            },
            "gold" | "brass" => Self {
                name: name.to_string(),
                color: [0.92, 0.74, 0.28, 1.0],
                metallic: 0.95,
                roughness: 0.22,
                transmission: 0.0,
                ior: 1.5,
                emission: [0.0, 0.0, 0.0],
                emissive_strength: 1.0,
                texture_uri: None,
            },
            "matte_white" | "white" => Self {
                name: name.to_string(),
                color: [0.94, 0.95, 0.96, 1.0],
                metallic: 0.0,
                roughness: 0.55,
                transmission: 0.0,
                ior: 1.5,
                emission: [0.0, 0.0, 0.0],
                emissive_strength: 1.0,
                texture_uri: None,
            },
            _ => Self {
                name: name.to_string(),
                ..Self::default()
            },
        }
    }

    pub fn hex_rgb(&self) -> String {
        let r = (self.color[0].clamp(0.0, 1.0) * 255.0).round() as u8;
        let g = (self.color[1].clamp(0.0, 1.0) * 255.0).round() as u8;
        let b = (self.color[2].clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02X}{:02X}{:02X}", r, g, b)
    }

    pub fn is_emissive(&self) -> bool {
        self.emission[0] > 0.001 || self.emission[1] > 0.001 || self.emission[2] > 0.001
    }
}
