use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::materials::{find_material, ResolvedMaterial};

fn default_width() -> u32 {
    128
}
fn default_height() -> u32 {
    128
}
fn default_ssaa() -> u32 {
    4
}
fn default_outline_px() -> f32 {
    1.5
}
fn default_outline_color() -> ColorSpec {
    ColorSpec::Hex("#0A0D12".to_string())
}
fn default_light_dir() -> [f32; 3] {
    [-0.55, -0.65, 0.75]
}
fn default_ambient() -> f32 {
    0.26
}
fn default_ao_strength() -> f32 {
    0.55
}
fn default_bloom_strength() -> f32 {
    0.72
}
fn default_bloom_radius() -> f32 {
    5.0
}
fn default_shadow_strength() -> f32 {
    0.55
}
fn default_true() -> bool {
    true
}
fn default_one_u32() -> u32 {
    1
}
fn default_shape_height() -> f32 {
    0.25
}
fn default_bevel() -> f32 {
    0.04
}
fn default_round_radius() -> f32 {
    0.04
}
fn default_thickness() -> f32 {
    0.04
}
fn default_teeth() -> u32 {
    12
}
fn default_tooth_depth() -> f32 {
    0.06
}
fn default_tooth_width() -> f32 {
    0.5
}
fn default_slats() -> u32 {
    5
}
fn default_slat_ratio() -> f32 {
    0.45
}
fn default_vent_radius() -> f32 {
    0.012
}
fn default_rivet_radius() -> f32 {
    0.026
}
fn default_rivet_count() -> u32 {
    8
}
fn default_coil_turns() -> u32 {
    5
}
fn default_rib_ratio() -> f32 {
    0.58
}
fn default_coil_rounding() -> f32 {
    0.02
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ColorSpec {
    Hex(String),
    Rgb([f32; 3]),
}

impl ColorSpec {
    pub fn to_rgb(&self) -> Result<[f32; 3], String> {
        match self {
            ColorSpec::Rgb(c) => Ok([
                c[0].clamp(0.0, 1.0),
                c[1].clamp(0.0, 1.0),
                c[2].clamp(0.0, 1.0),
            ]),
            ColorSpec::Hex(s) => parse_hex_color(s),
        }
    }
}

pub fn parse_hex_color(s: &str) -> Result<[f32; 3], String> {
    let hex = s.trim().strip_prefix('#').unwrap_or(s.trim());
    if hex.len() != 6 {
        return Err(format!("Invalid hex color '{}': expected #RRGGBB", s));
    }
    let r = u8::from_str_radix(&hex[0..2], 16)
        .map_err(|_| format!("Invalid hex color '{}'", s))?;
    let g = u8::from_str_radix(&hex[2..4], 16)
        .map_err(|_| format!("Invalid hex color '{}'", s))?;
    let b = u8::from_str_radix(&hex[4..6], 16)
        .map_err(|_| format!("Invalid hex color '{}'", s))?;
    Ok([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0])
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MaterialSpec {
    Preset(String),
    Custom(CustomMaterial),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CustomMaterial {
    pub base: Option<String>,
    pub color: Option<ColorSpec>,
    pub metallic: Option<f32>,
    pub roughness: Option<f32>,
    pub edge_wear: Option<f32>,
    pub grain: Option<f32>,
    pub emissive_color: Option<ColorSpec>,
}

impl MaterialSpec {
    pub fn resolve(&self) -> Result<ResolvedMaterial, String> {
        match self {
            MaterialSpec::Preset(name) => find_material(name)
                .map(ResolvedMaterial::from)
                .ok_or_else(|| format!("Unknown material preset '{}'", name)),
            MaterialSpec::Custom(c) => {
                let mut mat = if let Some(base) = &c.base {
                    find_material(base)
                        .map(ResolvedMaterial::from)
                        .ok_or_else(|| format!("Unknown base material preset '{}'", base))?
                } else {
                    ResolvedMaterial::from(find_material("armor_plate").unwrap())
                };
                if let Some(col) = &c.color {
                    mat.albedo = col.to_rgb()?;
                }
                if let Some(m) = c.metallic {
                    mat.metallic = m.clamp(0.0, 1.0);
                }
                if let Some(r) = c.roughness {
                    mat.roughness = r.clamp(0.04, 1.0);
                }
                if let Some(ew) = c.edge_wear {
                    mat.edge_wear = ew.clamp(0.0, 1.0);
                }
                if let Some(g) = c.grain {
                    mat.grain = g.clamp(0.0, 1.0);
                }
                if let Some(ec) = &c.emissive_color {
                    mat.emissive_color = ec.to_rgb()?;
                    if mat.default_emissive == 0.0 {
                        mat.default_emissive = 1.0;
                    }
                }
                Ok(mat)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ShapeOp {
    #[default]
    Add,
    Subtract,
    MaxHeight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BevelProfile {
    #[default]
    Chamfer,
    Round,
    Dome,
    Flat,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ShapeGeometry {
    Rect {
        size: [f32; 2],
    },
    RoundedRect {
        size: [f32; 2],
        #[serde(default = "default_round_radius")]
        radius: f32,
    },
    Circle {
        radius: f32,
    },
    Ring {
        radius: f32,
        #[serde(default = "default_thickness")]
        thickness: f32,
        #[serde(default)]
        inner_radius: Option<f32>,
    },
    Capsule {
        a: [f32; 2],
        b: [f32; 2],
        radius: f32,
    },
    Polygon {
        points: Vec<[f32; 2]>,
        #[serde(default)]
        corner_radius: f32,
    },
    RegularPolygon {
        sides: u32,
        radius: f32,
        #[serde(default)]
        corner_radius: f32,
    },
    Gear {
        outer_radius: f32,
        #[serde(default)]
        inner_radius: Option<f32>,
        #[serde(default = "default_teeth")]
        teeth: u32,
        #[serde(default = "default_tooth_depth")]
        tooth_depth: f32,
        #[serde(default = "default_tooth_width")]
        tooth_width: f32,
    },
    VentGrill {
        size: [f32; 2],
        #[serde(default = "default_slats")]
        slats: u32,
        #[serde(default = "default_slat_ratio")]
        slat_ratio: f32,
        #[serde(default)]
        vertical: bool,
        #[serde(default = "default_vent_radius")]
        radius: f32,
    },
    Rivets {
        #[serde(default = "default_rivet_radius")]
        radius: f32,
        #[serde(default)]
        ring_radius: Option<f32>,
        #[serde(default = "default_rivet_count")]
        count: u32,
        #[serde(default)]
        start_angle_deg: f32,
        #[serde(default)]
        from: Option<[f32; 2]>,
        #[serde(default)]
        to: Option<[f32; 2]>,
        #[serde(default)]
        points: Vec<[f32; 2]>,
    },
    Coil {
        size: [f32; 2],
        #[serde(default = "default_coil_turns")]
        turns: u32,
        #[serde(default = "default_rib_ratio")]
        rib_ratio: f32,
        #[serde(default = "default_true")]
        vertical: bool,
        #[serde(default = "default_coil_rounding")]
        rounding: f32,
    },
    Line {
        a: [f32; 2],
        b: [f32; 2],
        #[serde(default = "default_thickness")]
        thickness: f32,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShapeSpec {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(flatten)]
    pub geometry: ShapeGeometry,
    #[serde(default)]
    pub op: ShapeOp,
    #[serde(default)]
    pub pos: [f32; 2],
    #[serde(default)]
    pub rotate_deg: f32,
    #[serde(default)]
    pub mirror_x: bool,
    #[serde(default)]
    pub mirror_y: bool,
    #[serde(default = "default_one_u32")]
    pub radial_array: u32,
    #[serde(default)]
    pub radial_center: [f32; 2],
    #[serde(default)]
    pub z_base: f32,
    #[serde(default = "default_shape_height")]
    pub height: f32,
    #[serde(default = "default_bevel")]
    pub bevel: f32,
    #[serde(default)]
    pub profile: BevelProfile,
    #[serde(default)]
    pub material: Option<MaterialSpec>,
    #[serde(default)]
    pub emissive: Option<f32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LayerSpec {
    pub name: String,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default)]
    pub z_offset: f32,
    #[serde(default)]
    pub shapes: Vec<ShapeSpec>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct VariantSpec {
    #[serde(default)]
    pub outline_px: Option<f32>,
    #[serde(default)]
    pub outline_color: Option<ColorSpec>,
    #[serde(default)]
    pub light_dir: Option<[f32; 3]>,
    #[serde(default)]
    pub ambient: Option<f32>,
    #[serde(default)]
    pub ao_strength: Option<f32>,
    #[serde(default)]
    pub bloom_strength: Option<f32>,
    #[serde(default)]
    pub remove_ids: Vec<String>,
    #[serde(default)]
    pub override_shapes: Vec<ShapeSpec>,
    #[serde(default)]
    pub add_shapes: Vec<ShapeSpec>,
    #[serde(default)]
    pub layer_additions: BTreeMap<String, Vec<ShapeSpec>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpriteSpec {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default = "default_width")]
    pub width: u32,
    #[serde(default = "default_height")]
    pub height: u32,
    #[serde(default = "default_ssaa")]
    pub ssaa: u32,
    #[serde(default)]
    pub pixel_size: Option<u32>,
    #[serde(default = "default_outline_px")]
    pub outline_px: f32,
    #[serde(default = "default_outline_color")]
    pub outline_color: ColorSpec,
    #[serde(default = "default_light_dir")]
    pub light_dir: [f32; 3],
    #[serde(default = "default_ambient")]
    pub ambient: f32,
    #[serde(default = "default_ao_strength")]
    pub ao_strength: f32,
    #[serde(default = "default_bloom_strength")]
    pub bloom_strength: f32,
    #[serde(default = "default_bloom_radius")]
    pub bloom_radius: f32,
    #[serde(default = "default_shadow_strength")]
    pub shadow_strength: f32,
    #[serde(default)]
    pub shapes: Vec<ShapeSpec>,
    #[serde(default)]
    pub layers: Vec<LayerSpec>,
    #[serde(default)]
    pub variants: BTreeMap<String, VariantSpec>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SheetItemSpec {
    pub sprite: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub layer: Option<String>,
    #[serde(default)]
    pub variant: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SheetConfig {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub columns: Option<u32>,
    #[serde(default = "default_sheet_padding")]
    pub padding: u32,
    #[serde(default = "default_sheet_bg")]
    pub background: ColorSpec,
    pub items: Vec<SheetItemSpec>,
}

fn default_sheet_padding() -> u32 {
    20
}
fn default_sheet_bg() -> ColorSpec {
    ColorSpec::Hex("#0E1218".to_string())
}

impl SpriteSpec {
    /// Apply a named variant, returning a resolved copy of the sprite.
    pub fn with_variant(&self, variant_name: &str) -> Result<SpriteSpec, String> {
        let variant = self.variants.get(variant_name).ok_or_else(|| {
            let avail: Vec<&String> = self.variants.keys().collect();
            format!(
                "Unknown variant '{}'. Available: {:?}",
                variant_name, avail
            )
        })?;

        let mut out = self.clone();
        if let Some(v) = variant.outline_px {
            out.outline_px = v;
        }
        if let Some(c) = &variant.outline_color {
            out.outline_color = c.clone();
        }
        if let Some(l) = variant.light_dir {
            out.light_dir = l;
        }
        if let Some(a) = variant.ambient {
            out.ambient = a;
        }
        if let Some(ao) = variant.ao_strength {
            out.ao_strength = ao;
        }
        if let Some(bs) = variant.bloom_strength {
            out.bloom_strength = bs;
        }

        let apply_edits = |list: &mut Vec<ShapeSpec>| {
            if !variant.remove_ids.is_empty() {
                list.retain(|s| {
                    s.id.as_ref()
                        .map(|id| !variant.remove_ids.contains(id))
                        .unwrap_or(true)
                });
            }
            for ov in &variant.override_shapes {
                if let Some(ov_id) = &ov.id {
                    for s in list.iter_mut() {
                        if s.id.as_deref() == Some(ov_id.as_str()) {
                            *s = ov.clone();
                        }
                    }
                }
            }
        };

        apply_edits(&mut out.shapes);
        for layer in &mut out.layers {
            apply_edits(&mut layer.shapes);
            if let Some(extra) = variant.layer_additions.get(&layer.name) {
                layer.shapes.extend(extra.iter().cloned());
            }
        }

        if !variant.add_shapes.is_empty() {
            if let Some(last_layer) = out.layers.last_mut() {
                last_layer.shapes.extend(variant.add_shapes.iter().cloned());
            } else {
                out.shapes.extend(variant.add_shapes.iter().cloned());
            }
        }

        Ok(out)
    }

    /// Collect shapes to render, optionally filtered to a single layer name.
    pub fn collect_shapes(&self, layer_filter: Option<&str>) -> Result<Vec<(f32, ShapeSpec)>, String> {
        let mut result = Vec::new();
        if self.layers.is_empty() {
            if let Some(name) = layer_filter {
                if name != "main" {
                    return Err(format!(
                        "Sprite defines no named layers (only implicit 'main'); requested '{}'",
                        name
                    ));
                }
            }
            for s in &self.shapes {
                result.push((0.0, s.clone()));
            }
            return Ok(result);
        }

        if let Some(target) = layer_filter {
            let layer = self
                .layers
                .iter()
                .find(|l| l.name == target)
                .ok_or_else(|| {
                    let names: Vec<&str> = self.layers.iter().map(|l| l.name.as_str()).collect();
                    format!("Unknown layer '{}'. Available layers: {:?}", target, names)
                })?;
            for s in &layer.shapes {
                result.push((layer.z_offset, s.clone()));
            }
        } else {
            for s in &self.shapes {
                result.push((0.0, s.clone()));
            }
            for layer in &self.layers {
                if !layer.visible {
                    continue;
                }
                for s in &layer.shapes {
                    result.push((layer.z_offset, s.clone()));
                }
            }
        }

        Ok(result)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ValidationReport {
    pub valid: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub width: u32,
    pub height: u32,
    pub layers: Vec<String>,
    pub variants: Vec<String>,
    pub total_shapes: usize,
}

pub fn validate_sprite(spec: &SpriteSpec) -> ValidationReport {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    if spec.width == 0 || spec.width > 2048 || spec.height == 0 || spec.height > 2048 {
        errors.push(format!(
            "Dimensions {}x{} out of range (1..=2048)",
            spec.width, spec.height
        ));
    }
    if spec.ssaa == 0 || spec.ssaa > 8 {
        errors.push(format!("ssaa {} out of range (1..=8)", spec.ssaa));
    }
    if let Some(ps) = spec.pixel_size {
        if ps == 0 || ps > 32 {
            errors.push(format!("pixel_size {} out of range (1..=32)", ps));
        }
    }
    if let Err(e) = spec.outline_color.to_rgb() {
        errors.push(format!("outline_color: {}", e));
    }
    let l_len = (spec.light_dir[0].powi(2) + spec.light_dir[1].powi(2) + spec.light_dir[2].powi(2))
        .sqrt();
    if l_len < 1e-4 {
        errors.push("light_dir cannot be zero vector".to_string());
    }

    let mut total_shapes = 0usize;
    let mut check_shape = |ctx: &str, idx: usize, s: &ShapeSpec| {
        total_shapes += 1;
        if s.radial_array == 0 || s.radial_array > 64 {
            errors.push(format!(
                "{}[{}]: radial_array {} out of range (1..=64)",
                ctx, idx, s.radial_array
            ));
        }
        if s.height < 0.0 {
            errors.push(format!("{}[{}]: height must be >= 0", ctx, idx));
        }
        if s.bevel < 0.0 {
            errors.push(format!("{}[{}]: bevel must be >= 0", ctx, idx));
        }
        if let Some(m) = &s.material {
            if let Err(e) = m.resolve() {
                errors.push(format!("{}[{}]: {}", ctx, idx, e));
            }
        }
        match &s.geometry {
            ShapeGeometry::Rect { size } | ShapeGeometry::RoundedRect { size, .. } => {
                if size[0] <= 0.0 || size[1] <= 0.0 {
                    errors.push(format!("{}[{}]: size must be positive", ctx, idx));
                }
            }
            ShapeGeometry::Circle { radius } => {
                if *radius <= 0.0 {
                    errors.push(format!("{}[{}]: circle radius must be positive", ctx, idx));
                }
            }
            ShapeGeometry::Ring {
                radius, thickness, ..
            } => {
                if *radius <= 0.0 || *thickness <= 0.0 {
                    errors.push(format!(
                        "{}[{}]: ring radius and thickness must be positive",
                        ctx, idx
                    ));
                }
            }
            ShapeGeometry::Capsule { radius, .. } => {
                if *radius <= 0.0 {
                    errors.push(format!("{}[{}]: capsule radius must be positive", ctx, idx));
                }
            }
            ShapeGeometry::Polygon { points, .. } => {
                if points.len() < 3 {
                    errors.push(format!(
                        "{}[{}]: polygon requires at least 3 points",
                        ctx, idx
                    ));
                }
            }
            ShapeGeometry::RegularPolygon { sides, radius, .. } => {
                if *sides < 3 || *radius <= 0.0 {
                    errors.push(format!(
                        "{}[{}]: regular_polygon requires sides >= 3 and radius > 0",
                        ctx, idx
                    ));
                }
            }
            ShapeGeometry::Gear {
                outer_radius,
                teeth,
                ..
            } => {
                if *outer_radius <= 0.0 || *teeth < 3 {
                    errors.push(format!(
                        "{}[{}]: gear requires outer_radius > 0 and teeth >= 3",
                        ctx, idx
                    ));
                }
            }
            ShapeGeometry::VentGrill { size, slats, .. } => {
                if size[0] <= 0.0 || size[1] <= 0.0 || *slats == 0 {
                    errors.push(format!(
                        "{}[{}]: vent_grill requires positive size and slats >= 1",
                        ctx, idx
                    ));
                }
            }
            ShapeGeometry::Rivets {
                radius,
                ring_radius,
                from,
                to,
                points,
                ..
            } => {
                if *radius <= 0.0 {
                    errors.push(format!("{}[{}]: rivet radius must be positive", ctx, idx));
                }
                if ring_radius.is_none() && (from.is_none() || to.is_none()) && points.is_empty() {
                    errors.push(format!(
                        "{}[{}]: rivets requires ring_radius, from+to, or points",
                        ctx, idx
                    ));
                }
            }
            ShapeGeometry::Coil { size, turns, .. } => {
                if size[0] <= 0.0 || size[1] <= 0.0 || *turns == 0 {
                    errors.push(format!(
                        "{}[{}]: coil requires positive size and turns >= 1",
                        ctx, idx
                    ));
                }
            }
            ShapeGeometry::Line { thickness, .. } => {
                if *thickness <= 0.0 {
                    errors.push(format!("{}[{}]: line thickness must be positive", ctx, idx));
                }
            }
        }
    };

    for (i, s) in spec.shapes.iter().enumerate() {
        check_shape("shapes", i, s);
    }
    for layer in &spec.layers {
        for (i, s) in layer.shapes.iter().enumerate() {
            check_shape(&format!("layers.{}", layer.name), i, s);
        }
    }

    if total_shapes == 0 {
        warnings.push("Sprite contains no shapes and will render fully transparent".to_string());
    }

    ValidationReport {
        valid: errors.is_empty(),
        errors,
        warnings,
        width: spec.width,
        height: spec.height,
        layers: spec.layers.iter().map(|l| l.name.clone()).collect(),
        variants: spec.variants.keys().cloned().collect(),
        total_shapes,
    }
}

pub fn schema_json() -> Value {
    json!({
        "format": "AgentSprite 2.5D SDF Sprite JSON v1",
        "coordinate_system": {
            "range": "[-1.0, 1.0] on both X and Y axes, centered at [0.0, 0.0]",
            "axes": "X: -1 left -> +1 right; Y: -1 top -> +1 bottom (standard top-down canvas)",
            "safe_framing": "Keep geometry inside [-0.84, +0.84] so outline and bloom stay clear of frame borders (edge_touch_pixels == 0)"
        },
        "top_level_fields": {
            "name": "optional string",
            "width": "u32 (default 128)",
            "height": "u32 (default 128)",
            "ssaa": "u32 1..=8 (default 4 -> 512x512 internal render for 128x128)",
            "pixel_size": "optional u32 (e.g. 2 or 4 for pixel-art snapping)",
            "outline_px": "f32 output-pixel silhouette outline width (default 1.5)",
            "outline_color": "#RRGGBB or [r,g,b] (default '#0A0D12')",
            "light_dir": "[x,y,z] (default [-0.55, -0.65, 0.75])",
            "ambient": "f32 (default 0.26)",
            "ao_strength": "f32 (default 0.55)",
            "bloom_strength": "f32 (default 0.72)",
            "bloom_radius": "f32 output pixels (default 5.0)",
            "shadow_strength": "f32 (default 0.55)",
            "shapes": "array of ShapeSpec (for single-layer sprites)",
            "layers": "array of { name, visible?, z_offset?, shapes: ShapeSpec[] } (e.g. base + turret)",
            "variants": "map of variant_name -> { remove_ids?, override_shapes?, add_shapes?, layer_additions?, outline_color?, ... }"
        },
        "primitives": {
            "rect": "{ type:'rect', size:[w,h] }",
            "rounded_rect": "{ type:'rounded_rect', size:[w,h], radius?:0.04 }",
            "circle": "{ type:'circle', radius:r }",
            "ring": "{ type:'ring', radius:outer_r, thickness?:0.04, inner_radius?:r }",
            "capsule": "{ type:'capsule', a:[x1,y1], b:[x2,y2], radius:r }",
            "polygon": "{ type:'polygon', points:[[x,y],...], corner_radius?:0.0 }",
            "regular_polygon": "{ type:'regular_polygon', sides:8, radius:r, corner_radius?:0.0 }",
            "gear": "{ type:'gear', outer_radius:r, inner_radius?:r, teeth?:12, tooth_depth?:0.06, tooth_width?:0.5 }",
            "vent_grill": "{ type:'vent_grill', size:[w,h], slats?:5, slat_ratio?:0.45, vertical?:false, radius?:0.012 }",
            "rivets": "{ type:'rivets', radius?:0.026, ring_radius?:r, count?:8, start_angle_deg?:0, from?:[x,y], to?:[x,y], points?:[[x,y],...] }",
            "coil": "{ type:'coil', size:[w,h], turns?:5, rib_ratio?:0.58, vertical?:true, rounding?:0.02 }",
            "line": "{ type:'line', a:[x1,y1], b:[x2,y2], thickness?:0.04 }"
        },
        "shape_modifiers": {
            "id": "optional string for variant override/removal",
            "op": "'add' (default) | 'subtract' (carves groove or punches through-hole) | 'max_height'",
            "pos": "[x, y] (default [0, 0])",
            "rotate_deg": "f32 degrees clockwise (default 0)",
            "mirror_x": "bool (mirrors across X=0)",
            "mirror_y": "bool (mirrors across Y=0)",
            "radial_array": "u32 N>=1 repeats around radial_center",
            "radial_center": "[x, y] (default [0, 0])",
            "z_base": "f32 starting elevation (default 0.0)",
            "height": "f32 vertical thickness (default 0.25)",
            "bevel": "f32 chamfer/fillet width in normalized coords (default 0.04)",
            "profile": "'chamfer' (default) | 'round' (cylindrical barrels) | 'dome' (orbs/rivets) | 'flat'",
            "material": "preset name (see `agentsprite materials`) or { base?, color?, metallic?, roughness?, edge_wear?, grain?, emissive_color? }",
            "emissive": "optional f32 glow intensity (emissive_* presets glow automatically at 1.0)"
        },
        "example": {
            "name": "mini_turret",
            "width": 128,
            "height": 128,
            "ssaa": 4,
            "layers": [
                {
                    "name": "base",
                    "shapes": [
                        { "type": "regular_polygon", "sides": 8, "radius": 0.66, "corner_radius": 0.04, "z_base": 0.0, "height": 0.22, "bevel": 0.06, "material": "armor_plate" },
                        { "type": "rivets", "ring_radius": 0.54, "count": 8, "radius": 0.032, "z_base": 0.20, "height": 0.06, "bevel": 0.03, "profile": "dome", "material": "brass" }
                    ]
                },
                {
                    "name": "turret",
                    "shapes": [
                        { "type": "capsule", "a": [0.0, -0.15], "b": [0.0, -0.74], "radius": 0.085, "z_base": 0.26, "height": 0.17, "bevel": 0.085, "profile": "round", "material": "gunmetal" },
                        { "type": "rounded_rect", "size": [0.46, 0.50], "radius": 0.09, "pos": [0.0, 0.04], "z_base": 0.22, "height": 0.28, "bevel": 0.06, "material": "olive_paint" },
                        { "type": "circle", "radius": 0.065, "pos": [0.0, 0.06], "z_base": 0.50, "height": 0.06, "bevel": 0.05, "profile": "dome", "material": "emissive_amber", "emissive": 1.2 }
                    ]
                }
            ]
        }
    })
}
