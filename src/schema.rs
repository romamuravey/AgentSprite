use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::materials::{find_material, ProceduralTexture, ResolvedMaterial};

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
fn default_cel_bands() -> u32 {
    3
}
fn default_dither_strength() -> f32 {
    0.35
}
fn default_iso_y_offset() -> f32 {
    0.22
}
fn default_true() -> bool {
    true
}
fn default_one_u32() -> u32 {
    1
}
fn default_one_f32() -> f32 {
    1.0
}
fn default_scale_one() -> [f32; 2] {
    [1.0, 1.0]
}
fn default_shape_height() -> f32 {
    0.25
}
fn default_bevel() -> f32 {
    0.04
}
fn default_smoothness() -> f32 {
    0.08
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
fn default_start_width() -> f32 {
    0.08
}
fn default_end_width() -> f32 {
    0.025
}
fn default_bezier_segments() -> u32 {
    24
}
fn default_spline_tension() -> f32 {
    0.5
}
fn default_spline_subdivisions() -> u32 {
    8
}
fn default_anim_frames() -> u32 {
    4
}
fn default_anim_fps() -> u32 {
    8
}
fn default_texture_scale() -> f32 {
    4.0
}
fn default_texture_strength() -> f32 {
    0.45
}
fn default_texture_bump() -> f32 {
    0.035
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
    #[serde(default)]
    pub texture: Option<ProceduralTexture>,
    #[serde(default)]
    pub texture_scale: Option<f32>,
    #[serde(default)]
    pub texture_strength: Option<f32>,
    #[serde(default)]
    pub texture_bump: Option<f32>,
    #[serde(default)]
    pub seed: Option<u64>,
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
                if let Some(t) = c.texture {
                    mat.texture = Some(t);
                }
                if let Some(sc) = c.texture_scale {
                    mat.texture_scale = sc.max(0.25);
                }
                if let Some(st) = c.texture_strength {
                    mat.texture_strength = st.clamp(0.0, 2.0);
                }
                if let Some(tb) = c.texture_bump {
                    mat.texture_bump = tb.clamp(0.0, 0.5);
                }
                if let Some(sd) = c.seed {
                    mat.seed = sd;
                }
                Ok(mat)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RenderStyle {
    #[default]
    #[serde(rename = "pbr_25d")]
    Pbr25d,
    PixelArt,
    CelShaded,
    Isometric,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ShapeOp {
    #[default]
    Add,
    Subtract,
    MaxHeight,
    SmoothUnion,
    SmoothSubtract,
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
    /// v1.0.0: Quadratic (3 points) or cubic (4 points) Bézier stroke with variable start/end width
    BezierStroke {
        points: Vec<[f32; 2]>,
        #[serde(default = "default_start_width")]
        start_width: f32,
        #[serde(default = "default_end_width")]
        end_width: f32,
        #[serde(default = "default_bezier_segments")]
        segments: u32,
    },
    /// v1.0.0: Smooth closed Catmull-Rom organic contour through control points
    SplinePolygon {
        points: Vec<[f32; 2]>,
        #[serde(default = "default_spline_tension")]
        tension: f32,
        #[serde(default = "default_spline_subdivisions")]
        subdivisions: u32,
        #[serde(default)]
        corner_radius: f32,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShapeSpec {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(flatten)]
    pub geometry: ShapeGeometry,
    #[serde(default)]
    pub op: ShapeOp,
    #[serde(default = "default_smoothness")]
    pub smoothness: f32,
    #[serde(default)]
    pub pos: [f32; 2],
    #[serde(default)]
    pub rotate_deg: f32,
    #[serde(default = "default_scale_one")]
    pub scale: [f32; 2],
    #[serde(default = "default_one_f32")]
    pub opacity: f32,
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
    #[serde(default)]
    pub texture: Option<ProceduralTexture>,
    #[serde(default = "default_texture_scale")]
    pub texture_scale: f32,
    #[serde(default = "default_texture_strength")]
    pub texture_strength: f32,
    #[serde(default = "default_texture_bump")]
    pub texture_bump: f32,
    #[serde(default)]
    pub seed: Option<u64>,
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
    pub render_style: Option<RenderStyle>,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AnimationLayout {
    #[default]
    Strip,
    Grid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EasingKind {
    #[default]
    Linear,
    EaseInOut,
    Sin,
    Bounce,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimProperty {
    OffsetX,
    OffsetY,
    RotationDeg,
    ScaleX,
    ScaleY,
    Scale,
    Opacity,
    Emissive,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnimKeyframe {
    pub t: f32,
    pub value: f32,
    #[serde(default)]
    pub easing: Option<EasingKind>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnimTrack {
    /// Target shape `id`, shape `group`, layer `name`, or `"*"` for all shapes
    pub target: String,
    pub property: AnimProperty,
    #[serde(default)]
    pub easing: EasingKind,
    #[serde(default)]
    pub keyframes: Vec<AnimKeyframe>,
    #[serde(default)]
    pub from: Option<f32>,
    #[serde(default)]
    pub to: Option<f32>,
    #[serde(default)]
    pub phase: f32,
    #[serde(default)]
    pub pivot: Option<[f32; 2]>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnimationSpecJson {
    #[serde(default = "default_anim_frames")]
    pub frames: u32,
    #[serde(default = "default_anim_fps")]
    pub fps: u32,
    #[serde(rename = "loop", default = "default_true")]
    pub is_loop: bool,
    #[serde(default)]
    pub layout: AnimationLayout,
    #[serde(default)]
    pub columns: Option<u32>,
    #[serde(default)]
    pub tracks: Vec<AnimTrack>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpriteSpec {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default = "default_width")]
    pub width: u32,
    #[serde(default = "default_height")]
    pub height: u32,
    #[serde(default)]
    pub render_style: RenderStyle,
    #[serde(default = "default_ssaa")]
    pub ssaa: u32,
    #[serde(default)]
    pub pixel_size: Option<u32>,
    #[serde(default)]
    pub palette: Option<Vec<ColorSpec>>,
    #[serde(default = "default_dither_strength")]
    pub dither_strength: f32,
    #[serde(default = "default_cel_bands")]
    pub cel_bands: u32,
    #[serde(default = "default_iso_y_offset")]
    pub iso_y_offset: f32,
    #[serde(default)]
    pub seamless: bool,
    #[serde(default)]
    pub seed: u64,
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
    #[serde(default)]
    pub animation: Option<AnimationSpecJson>,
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
    /// Optional: render as 2x2 seamless tile verification preview
    #[serde(default)]
    pub tile_2x2: bool,
    /// Optional: render animation strip instead of static frame
    #[serde(default)]
    pub animate: bool,
    /// Optional: nearest-neighbor integer upscale for crisp pixel-art display in showcase sheets
    #[serde(default)]
    pub pixel_upscale: Option<u32>,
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
        if let Some(rs) = variant.render_style {
            out.render_style = rs;
        }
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
    pub render_style: RenderStyle,
    pub seamless: bool,
    pub has_animation: bool,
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
    if let Some(pal) = &spec.palette {
        if pal.is_empty() {
            errors.push("palette cannot be empty when specified".to_string());
        }
        for (i, c) in pal.iter().enumerate() {
            if let Err(e) = c.to_rgb() {
                errors.push(format!("palette[{}]: {}", i, e));
            }
        }
    }
    if spec.cel_bands == 0 || spec.cel_bands > 8 {
        errors.push(format!("cel_bands {} out of range (1..=8)", spec.cel_bands));
    }
    let l_len = (spec.light_dir[0].powi(2) + spec.light_dir[1].powi(2) + spec.light_dir[2].powi(2))
        .sqrt();
    if l_len < 1e-4 {
        errors.push("light_dir cannot be zero vector".to_string());
    }

    if let Some(anim) = &spec.animation {
        if anim.frames == 0 || anim.frames > 256 {
            errors.push(format!("animation.frames {} out of range (1..=256)", anim.frames));
        }
        if anim.fps == 0 || anim.fps > 120 {
            errors.push(format!("animation.fps {} out of range (1..=120)", anim.fps));
        }
        for (i, tr) in anim.tracks.iter().enumerate() {
            if tr.target.trim().is_empty() {
                errors.push(format!("animation.tracks[{}]: target cannot be empty", i));
            }
            if tr.keyframes.is_empty() && tr.from.is_none() && tr.to.is_none() {
                errors.push(format!(
                    "animation.tracks[{}]: specify keyframes or from/to values",
                    i
                ));
            }
        }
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
        if s.smoothness < 0.0 {
            errors.push(format!("{}[{}]: smoothness must be >= 0", ctx, idx));
        }
        if s.scale[0].abs() < 1e-4 || s.scale[1].abs() < 1e-4 {
            errors.push(format!("{}[{}]: scale components must be non-zero", ctx, idx));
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
            ShapeGeometry::BezierStroke {
                points,
                start_width,
                end_width,
                ..
            } => {
                if points.len() < 2 || points.len() > 4 {
                    errors.push(format!(
                        "{}[{}]: bezier_stroke requires 2..=4 control points (3=quadratic, 4=cubic)",
                        ctx, idx
                    ));
                }
                if *start_width <= 0.0 || *end_width <= 0.0 {
                    errors.push(format!(
                        "{}[{}]: bezier_stroke start_width and end_width must be positive",
                        ctx, idx
                    ));
                }
            }
            ShapeGeometry::SplinePolygon { points, .. } => {
                if points.len() < 3 {
                    errors.push(format!(
                        "{}[{}]: spline_polygon requires at least 3 control points",
                        ctx, idx
                    ));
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
        render_style: spec.render_style,
        seamless: spec.seamless,
        has_animation: spec.animation.is_some(),
        layers: spec.layers.iter().map(|l| l.name.clone()).collect(),
        variants: spec.variants.keys().cloned().collect(),
        total_shapes,
    }
}

pub fn schema_json() -> Value {
    json!({
        "format": "AgentSprite Universal 2D/2.5D SDF Sprite JSON v1.0.0",
        "coordinate_system": {
            "range": "[-1.0, 1.0] on both X and Y axes, centered at [0.0, 0.0]",
            "axes": "X: -1 left -> +1 right; Y: -1 top -> +1 bottom (in isometric mode: u,v ground plane projected 2:1 with vertical extrusion z)",
            "safe_framing": "Keep non-tile sprites inside [-0.84, +0.84] so outline and bloom stay clear of frame borders (edge_touch_pixels == 0)"
        },
        "render_styles": {
            "pbr_25d": "Default 4x SSAA 2.5D heightmap + Sobel normals + GGX PBR + studio HDRI + AO + shadows + bloom + outline",
            "pixel_art": "Crisp 1x non-AA sampling, optional palette quantization, Bayer 4x4 dithering, and clean 1px outline (16x16/32x32/64x64)",
            "cel_shaded": "4x SSAA stylized 2-3 band toon shading, clean glossy highlight, rim accent, and crisp ink outline",
            "isometric": "True 2:1 isometric projection with 3D vertical prism extrusion of any SDF shape (top/left/right face lighting + procedural textures)"
        },
        "top_level_fields": {
            "name": "optional string",
            "width": "u32 (default 128)",
            "height": "u32 (default 128)",
            "render_style": "'pbr_25d' (default) | 'pixel_art' | 'cel_shaded' | 'isometric'",
            "ssaa": "u32 1..=8 (default 4; ignored/forced 1 in pixel_art)",
            "pixel_size": "optional u32 post-pixelate block size",
            "palette": "optional array of #RRGGBB colors for pixel_art palette quantization",
            "dither_strength": "f32 0..1 Bayer 4x4 dithering strength in pixel_art (default 0.35)",
            "cel_bands": "u32 1..=8 shading bands in cel_shaded (default 3)",
            "iso_y_offset": "f32 vertical screen center offset in isometric mode (default 0.22)",
            "seamless": "bool (default false) - periodic toroidal X/Y wrapping for shapes, procedural textures, normals, AO, and bloom",
            "seed": "u64 deterministic seed for procedural textures (default 0)",
            "outline_px": "f32 output-pixel silhouette outline width (default 1.5; 1px crisp in pixel_art)",
            "outline_color": "#RRGGBB or [r,g,b] (default '#0A0D12')",
            "light_dir": "[x,y,z] (default [-0.55, -0.65, 0.75])",
            "ambient": "f32 (default 0.26)",
            "ao_strength": "f32 (default 0.55)",
            "bloom_strength": "f32 (default 0.72)",
            "bloom_radius": "f32 output pixels (default 5.0)",
            "shadow_strength": "f32 (default 0.55)",
            "shapes": "array of ShapeSpec",
            "layers": "array of { name, visible?, z_offset?, shapes: ShapeSpec[] }",
            "variants": "map of variant_name -> overrides/additions",
            "animation": "{ frames:4, fps:8, loop:true, layout:'strip'|'grid', columns?, tracks:[{ target, property, easing?, keyframes? | from/to, phase?, pivot? }] }"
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
            "line": "{ type:'line', a:[x1,y1], b:[x2,y2], thickness?:0.04 }",
            "bezier_stroke": "{ type:'bezier_stroke', points:[[x0,y0],[x1,y1],[x2,y2](,[x3,y3])], start_width?:0.08, end_width?:0.025, segments?:24 }",
            "spline_polygon": "{ type:'spline_polygon', points:[[x,y],...], tension?:0.5, subdivisions?:8, corner_radius?:0.0 }"
        },
        "shape_modifiers": {
            "id": "optional string (for variants & animation target)",
            "group": "optional string (for animation group target)",
            "op": "'add' | 'subtract' | 'max_height' | 'smooth_union' | 'smooth_subtract'",
            "smoothness": "f32 polynomial smin k for smooth_union/smooth_subtract (default 0.08)",
            "pos": "[x, y] (default [0, 0])",
            "rotate_deg": "f32 degrees clockwise (default 0)",
            "scale": "[sx, sy] (default [1, 1])",
            "opacity": "f32 0..1 (default 1.0)",
            "mirror_x": "bool",
            "mirror_y": "bool",
            "radial_array": "u32 N>=1",
            "z_base": "f32 (default 0.0)",
            "height": "f32 (default 0.25)",
            "bevel": "f32 (default 0.04)",
            "profile": "'chamfer' | 'round' | 'dome' | 'flat'",
            "material": "preset name or { base?, color?, metallic?, roughness?, edge_wear?, grain?, emissive_color?, texture?, texture_scale?, texture_strength?, texture_bump?, seed? }",
            "texture": "'stone' | 'grass' | 'wood_grain' | 'fabric' | 'water' | 'brushed_metal'",
            "texture_scale": "f32 tiling frequency (default 4.0; integer-rounded when seamless=true)",
            "texture_strength": "f32 albedo modulation strength (default 0.45)",
            "texture_bump": "f32 heightmap bump amplitude (default 0.035)",
            "emissive": "optional f32 glow intensity"
        },
        "animation_properties": ["offset_x", "offset_y", "rotation_deg", "scale_x", "scale_y", "scale", "opacity", "emissive"],
        "animation_easings": ["linear", "ease_in_out", "sin", "bounce"]
    })
}
