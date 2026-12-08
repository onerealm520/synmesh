use crate::geom::{BoundingBox, DfmReport, SectionInfo, Solid};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as JsonValue};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ParamKind {
    Number,
    Int,
    String,
    Bool,
    Enum,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ParamSpec {
    pub name: String,
    pub kind: ParamKind,
    pub default: JsonValue,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    pub choices: Option<Vec<String>>,
    pub label: Option<String>,
    pub unit: Option<String>,
}

/// Complete evaluated 3D scene with named parts, typed params, computed metrics, and diagnostics.
#[derive(Clone)]
pub struct Scene {
    pub unit_name: String,
    pub parts: Vec<Solid>,
    pub params: Vec<ParamSpec>,
    pub resolved_params: BTreeMap<String, JsonValue>,
    pub metrics: BTreeMap<String, f64>,
    pub sections: Vec<(String, SectionInfo)>,
    pub clearances: Vec<(String, String, f64)>,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            unit_name: "mm".to_string(),
            parts: Vec::new(),
            params: Vec::new(),
            resolved_params: BTreeMap::new(),
            metrics: BTreeMap::new(),
            sections: Vec::new(),
            clearances: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ContactState {
    Intersecting,
    Contact,
    NearGap,
    Disjoint,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ContactEdge {
    pub a: String,
    pub b: String,
    pub state: ContactState,
    pub gap_mm: f64,
    pub overlap_mm3: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LintReport {
    pub clean: bool,
    pub issues: Vec<String>,
    pub contacts: Vec<ContactEdge>,
}

impl LintReport {
    pub fn warn_only_summary(&self) -> Option<String> {
        if self.clean {
            None
        } else {
            Some(self.compact_summary())
        }
    }

    pub fn compact_summary(&self) -> String {
        if self.clean && self.contacts.is_empty() {
            return "LINT=CLEAN".to_string();
        }
        let mut out = format!(
            "LINT={} issues={} contacts={}",
            if self.clean { "CLEAN" } else { "WARN" },
            self.issues.len(),
            self.contacts.len()
        );
        for iss in &self.issues {
            out.push_str(&format!("\n  ISSUE: {}", iss));
        }
        for c in &self.contacts {
            out.push_str(&format!(
                "\n  contact({}, {})={:?} gap={:.3}mm overlap={:.2}mm3",
                c.a, c.b, c.state, c.gap_mm, c.overlap_mm3
            ));
        }
        out
    }
}

impl Scene {
    pub fn total_bbox(&self) -> BoundingBox {
        if self.parts.is_empty() {
            return BoundingBox {
                min: [0.0; 3],
                max: [0.0; 3],
            };
        }
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for p in &self.parts {
            let b = p.bbox();
            for i in 0..3 {
                if b.min[i].is_finite() {
                    min[i] = min[i].min(b.min[i]);
                }
                if b.max[i].is_finite() {
                    max[i] = max[i].max(b.max[i]);
                }
            }
        }
        if !min[0].is_finite() {
            return BoundingBox {
                min: [0.0; 3],
                max: [0.0; 3],
            };
        }
        BoundingBox { min, max }
    }

    /// Generate a standard JSON Schema (draft-2020-12) from declared `param` statements.
    /// Drives web configurator sliders, Shopify apps, and AI MCP tool inputs automatically!
    pub fn params_json_schema(&self) -> JsonValue {
        let mut props = serde_json::Map::new();
        for p in &self.params {
            let mut obj = serde_json::Map::new();
            let ty = match p.kind {
                ParamKind::Number => "number",
                ParamKind::Int => "integer",
                ParamKind::String | ParamKind::Enum => "string",
                ParamKind::Bool => "boolean",
            };
            obj.insert("type".into(), json!(ty));
            obj.insert("default".into(), p.default.clone());
            if let Some(min) = p.min {
                obj.insert("minimum".into(), json!(min));
            }
            if let Some(max) = p.max {
                obj.insert("maximum".into(), json!(max));
            }
            if let Some(step) = p.step {
                obj.insert("multipleOf".into(), json!(step));
            }
            if let Some(ref choices) = p.choices {
                obj.insert("enum".into(), json!(choices));
            }
            if let Some(ref label) = p.label {
                obj.insert("title".into(), json!(label));
            }
            if let Some(ref unit) = p.unit {
                obj.insert("x-unit".into(), json!(unit));
            }
            props.insert(p.name.clone(), JsonValue::Object(obj));
        }
        json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "type": "object",
            "properties": props
        })
    }

    pub fn eval_report(&self, elapsed_ms: f64) -> EvalReport {
        let mut part_reports = Vec::with_capacity(self.parts.len());
        let mut total_tris = 0usize;
        let mut total_vol = 0.0f64;
        let mut all_wt = true;
        for p in &self.parts {
            let dfm = p.dfm_check();
            total_tris += dfm.triangles;
            total_vol += dfm.volume_mm3;
            all_wt &= dfm.watertight;
            part_reports.push(PartReport {
                name: p.name.clone(),
                material: p.material.name.clone(),
                bbox: p.bbox(),
                dfm,
            });
        }
        EvalReport {
            ok: all_wt,
            elapsed_ms,
            part_count: self.parts.len(),
            total_triangles: total_tris,
            total_volume_mm3: total_vol,
            total_volume_cm3: total_vol / 1000.0,
            scene_bbox: self.total_bbox(),
            parts: part_reports,
            metrics: self.metrics.clone(),
            sections: self.sections.clone(),
            clearances: self.clearances.clone(),
        }
    }

    /// Deterministic craftsmanship lint + pairwise assembly contact graph.
    /// Classifies part pairs as INTERSECTING, CONTACT, NEAR_GAP, or DISJOINT and flags floating/invalid parts.
    pub fn lint(&self) -> LintReport {
        let mut issues = Vec::new();
        let mut contacts = Vec::new();
        let mut supported = vec![false; self.parts.len()];

        for (i, p) in self.parts.iter().enumerate() {
            if !p.is_watertight() {
                issues.push(format!("part '{}' is not watertight ({:?})", p.name, p.manifold.status()));
            }
            let bb = p.bbox();
            if bb.min[2] <= 0.15 {
                supported[i] = true;
            }
        }

        for i in 0..self.parts.len() {
            let bi = self.parts[i].bbox();
            for j in (i + 1)..self.parts.len() {
                let bj = self.parts[j].bbox();
                // Quick AABB separation check
                let sep_x = (bi.min[0] - bj.max[0]).max(bj.min[0] - bi.max[0]).max(0.0);
                let sep_y = (bi.min[1] - bj.max[1]).max(bj.min[1] - bi.max[1]).max(0.0);
                let sep_z = (bi.min[2] - bj.max[2]).max(bj.min[2] - bi.max[2]).max(0.0);
                let aabb_dist = (sep_x * sep_x + sep_y * sep_y + sep_z * sep_z).sqrt();

                let (state, gap, overlap) = if aabb_dist > 1.0 {
                    (ContactState::Disjoint, aabb_dist, 0.0)
                } else {
                    let inter_vol = self.parts[i].intersect(&self.parts[j]).volume();
                    if inter_vol > 1e-2 {
                        supported[i] = true;
                        supported[j] = true;
                        (ContactState::Intersecting, 0.0, inter_vol)
                    } else {
                        let gap = self.parts[i].clearance(&self.parts[j], 50.0);
                        if gap <= 0.08 {
                            supported[i] = true;
                            supported[j] = true;
                            (ContactState::Contact, gap, 0.0)
                        } else if gap <= 1.0 {
                            (ContactState::NearGap, gap, 0.0)
                        } else {
                            (ContactState::Disjoint, gap, 0.0)
                        }
                    }
                };

                if state == ContactState::Intersecting {
                    issues.push(format!(
                        "parts '{}' and '{}' intersect (overlap {:.2} mm^3)",
                        self.parts[i].name, self.parts[j].name, overlap
                    ));
                }
                contacts.push(ContactEdge {
                    a: self.parts[i].name.clone(),
                    b: self.parts[j].name.clone(),
                    state,
                    gap_mm: gap,
                    overlap_mm3: overlap,
                });
            }
        }

        for (i, p) in self.parts.iter().enumerate() {
            if !supported[i] {
                issues.push(format!(
                    "part '{}' appears floating (min_z={:.2}mm with no contact)",
                    p.name,
                    p.bbox().min[2]
                ));
            }
        }

        LintReport {
            clean: issues.is_empty(),
            issues,
            contacts,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PartReport {
    pub name: String,
    pub material: String,
    pub bbox: BoundingBox,
    pub dfm: DfmReport,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EvalReport {
    pub ok: bool,
    pub elapsed_ms: f64,
    pub part_count: usize,
    pub total_triangles: usize,
    pub total_volume_mm3: f64,
    pub total_volume_cm3: f64,
    pub scene_bbox: BoundingBox,
    pub parts: Vec<PartReport>,
    pub metrics: BTreeMap<String, f64>,
    pub sections: Vec<(String, SectionInfo)>,
    pub clearances: Vec<(String, String, f64)>,
}

impl EvalReport {
    /// Ultra-compact ~80-120 token spatial summary specifically engineered for LLM agent loops!
    pub fn compact_summary(&self) -> String {
        let sz = self.scene_bbox.size();
        let mut out = format!(
            "OK={} time={:.1}ms parts={} tris={} vol={:.2}cm3 bbox={:.1}x{:.1}x{:.1}mm",
            self.ok,
            self.elapsed_ms,
            self.part_count,
            self.total_triangles,
            self.total_volume_cm3,
            sz[0],
            sz[1],
            sz[2]
        );
        for p in &self.parts {
            out.push_str(&format!(
                "\n  part '{}' [{}] WT={} tris={} g={} vol={:.2}cm3 pla~{:.1}g",
                p.name,
                p.material,
                p.dfm.watertight,
                p.dfm.triangles,
                p.dfm.genus,
                p.dfm.volume_cm3,
                p.dfm.est_pla_grams
            ));
            for w in &p.dfm.warnings {
                out.push_str(&format!(" WARN({})", w));
            }
        }
        for (k, v) in &self.metrics {
            out.push_str(&format!("\n  metric {}={:.4}", k, v));
        }
        for (name, sec) in &self.sections {
            out.push_str(&format!(
                "\n  section({}, z={:.2}) area={:.2} contours={}",
                name, sec.z, sec.area, sec.contours
            ));
        }
        for (a, b, gap) in &self.clearances {
            out.push_str(&format!("\n  clearance({}, {})={:.3}", a, b, gap));
        }
        out
    }

    /// Delta-first summary: when > 2 parts exist and `prev` is supplied, folds unchanged healthy
    /// parts into one compact line so multi-part incremental edits consume minimal tokens.
    pub fn delta_summary(&self, prev: Option<&EvalReport>) -> String {
        let Some(prev) = prev else {
            return self.compact_summary();
        };
        if self.parts.len() <= 2 {
            return self.compact_summary();
        }

        let prev_map: std::collections::HashMap<&str, &PartReport> =
            prev.parts.iter().map(|p| (p.name.as_str(), p)).collect();
        let cur_names: std::collections::HashSet<&str> =
            self.parts.iter().map(|p| p.name.as_str()).collect();

        let sz = self.scene_bbox.size();
        let mut out = format!(
            "OK={} time={:.1}ms parts={} tris={} vol={:.2}cm3 bbox={:.1}x{:.1}x{:.1}mm",
            self.ok,
            self.elapsed_ms,
            self.part_count,
            self.total_triangles,
            self.total_volume_cm3,
            sz[0],
            sz[1],
            sz[2]
        );

        let mut unchanged: Vec<&str> = Vec::new();
        for p in &self.parts {
            let is_unchanged_clean = prev_map.get(p.name.as_str()).is_some_and(|pp| {
                p.dfm.watertight
                    && p.dfm.warnings.is_empty()
                    && p.material == pp.material
                    && p.dfm.triangles == pp.dfm.triangles
                    && p.dfm.genus == pp.dfm.genus
                    && (p.dfm.volume_mm3 - pp.dfm.volume_mm3).abs() < 1e-2
                    && (0..3).all(|i| {
                        (p.bbox.min[i] - pp.bbox.min[i]).abs() < 1e-2
                            && (p.bbox.max[i] - pp.bbox.max[i]).abs() < 1e-2
                    })
            });

            if is_unchanged_clean {
                unchanged.push(p.name.as_str());
            } else {
                let tag = if !prev_map.contains_key(p.name.as_str()) {
                    " [NEW]"
                } else {
                    ""
                };
                out.push_str(&format!(
                    "\n  part '{}'{} [{}] WT={} tris={} g={} vol={:.2}cm3 pla~{:.1}g",
                    p.name,
                    tag,
                    p.material,
                    p.dfm.watertight,
                    p.dfm.triangles,
                    p.dfm.genus,
                    p.dfm.volume_cm3,
                    p.dfm.est_pla_grams
                ));
                for w in &p.dfm.warnings {
                    out.push_str(&format!(" WARN({})", w));
                }
            }
        }

        if !unchanged.is_empty() {
            let total = unchanged.len();
            let shown: Vec<&str> = unchanged.into_iter().take(12).collect();
            let suffix = if total > 12 {
                format!(", +{} more", total - 12)
            } else {
                String::new()
            };
            out.push_str(&format!("\n  unchanged ({}): {}{}", total, shown.join(", "), suffix));
        }

        let removed: Vec<&str> = prev
            .parts
            .iter()
            .map(|p| p.name.as_str())
            .filter(|name| !cur_names.contains(name))
            .collect();
        if !removed.is_empty() {
            out.push_str(&format!("\n  removed: {}", removed.join(", ")));
        }

        for (k, v) in &self.metrics {
            out.push_str(&format!("\n  metric {}={:.4}", k, v));
        }
        for (name, sec) in &self.sections {
            out.push_str(&format!(
                "\n  section({}, z={:.2}) area={:.2} contours={}",
                name, sec.z, sec.area, sec.contours
            ));
        }
        for (a, b, gap) in &self.clearances {
            out.push_str(&format!("\n  clearance({}, {})={:.3}", a, b, gap));
        }
        out
    }
}
