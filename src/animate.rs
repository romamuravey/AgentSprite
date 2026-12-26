use std::f32::consts::PI;

use serde::Serialize;

use crate::png::RgbaImage;
use crate::render::render_sprite;
use crate::schema::{
    AnimProperty, AnimTrack, AnimationLayout, EasingKind, ShapeSpec, SpriteSpec,
};

#[derive(Clone, Debug, Serialize)]
pub struct FrameRect {
    pub frame: u32,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub duration_ms: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct AnimationMetadata {
    pub name: String,
    pub image: String,
    pub sheet_width: u32,
    pub sheet_height: u32,
    pub frame_width: u32,
    pub frame_height: u32,
    pub frames: u32,
    pub fps: u32,
    #[serde(rename = "loop")]
    pub is_loop: bool,
    pub layout: AnimationLayout,
    pub rects: Vec<FrameRect>,
}

fn apply_easing(u: f32, easing: EasingKind) -> f32 {
    let t = u.clamp(0.0, 1.0);
    match easing {
        EasingKind::Linear => t,
        EasingKind::EaseInOut => {
            if t < 0.5 {
                2.0 * t * t
            } else {
                1.0 - (-2.0 * t + 2.0).powi(2) * 0.5
            }
        }
        EasingKind::Sin => 0.5 - 0.5 * (PI * t).cos(),
        EasingKind::Bounce => {
            // Classic easeOutBounce
            let n1 = 7.5625;
            let d1 = 2.75;
            if t < 1.0 / d1 {
                n1 * t * t
            } else if t < 2.0 / d1 {
                let x = t - 1.5 / d1;
                n1 * x * x + 0.75
            } else if t < 2.5 / d1 {
                let x = t - 2.25 / d1;
                n1 * x * x + 0.9375
            } else {
                let x = t - 2.625 / d1;
                n1 * x * x + 0.984375
            }
        }
    }
}

pub fn eval_track(track: &AnimTrack, t_raw: f32) -> f32 {
    let t = (t_raw + track.phase).rem_euclid(1.0);
    if !track.keyframes.is_empty() {
        let mut kfs = track.keyframes.clone();
        kfs.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
        if t_raw <= kfs[0].t {
            return kfs[0].value;
        }
        let last = kfs.len() - 1;
        if t_raw >= kfs[last].t {
            return kfs[last].value;
        }
        for i in 0..last {
            let a = &kfs[i];
            let b = &kfs[i + 1];
            if t_raw >= a.t && t_raw <= b.t {
                let span = (b.t - a.t).max(1e-6);
                let local_u = (t_raw - a.t) / span;
                let ease = b.easing.unwrap_or(track.easing);
                let e = apply_easing(local_u, ease);
                return a.value + (b.value - a.value) * e;
            }
        }
        return kfs[last].value;
    }

    // Phase-based from/to curve
    let from = track.from.unwrap_or(0.0);
    let to = track.to.unwrap_or(1.0);
    let factor = match track.easing {
        EasingKind::Sin => 0.5 - 0.5 * (2.0 * PI * t).cos(),
        EasingKind::Bounce => (PI * t).sin().abs(),
        EasingKind::EaseInOut => apply_easing(t, EasingKind::EaseInOut),
        EasingKind::Linear => t,
    };
    from + (to - from) * factor
}

fn shape_matches(shape: &ShapeSpec, layer_name: Option<&str>, target: &str) -> bool {
    if target == "*" {
        return true;
    }
    if shape.id.as_deref() == Some(target) {
        return true;
    }
    if shape.group.as_deref() == Some(target) {
        return true;
    }
    if layer_name == Some(target) {
        return true;
    }
    false
}

fn apply_track_to_shape(shape: &mut ShapeSpec, track: &AnimTrack, val: f32) {
    match track.property {
        AnimProperty::OffsetX => shape.pos[0] += val,
        AnimProperty::OffsetY => shape.pos[1] += val,
        AnimProperty::RotationDeg => {
            if let Some(pivot) = track.pivot {
                let rad = val.to_radians();
                let c = rad.cos();
                let s = rad.sin();
                let dx = shape.pos[0] - pivot[0];
                let dy = shape.pos[1] - pivot[1];
                shape.pos[0] = pivot[0] + dx * c - dy * s;
                shape.pos[1] = pivot[1] + dx * s + dy * c;
            }
            shape.rotate_deg += val;
        }
        AnimProperty::ScaleX => {
            if let Some(pivot) = track.pivot {
                shape.pos[0] = pivot[0] + (shape.pos[0] - pivot[0]) * val;
            }
            shape.scale[0] *= val;
        }
        AnimProperty::ScaleY => {
            if let Some(pivot) = track.pivot {
                shape.pos[1] = pivot[1] + (shape.pos[1] - pivot[1]) * val;
            }
            shape.scale[1] *= val;
        }
        AnimProperty::Scale => {
            if let Some(pivot) = track.pivot {
                shape.pos[0] = pivot[0] + (shape.pos[0] - pivot[0]) * val;
                shape.pos[1] = pivot[1] + (shape.pos[1] - pivot[1]) * val;
            }
            shape.scale[0] *= val;
            shape.scale[1] *= val;
        }
        AnimProperty::Opacity => {
            shape.opacity = (shape.opacity * val).clamp(0.0, 1.0);
        }
        AnimProperty::Emissive => {
            shape.emissive = Some(val.max(0.0));
        }
    }
}

pub fn render_animation_sheet(
    spec: &SpriteSpec,
    layer_filter: Option<&str>,
    variant_name: Option<&str>,
    image_filename: &str,
) -> Result<(RgbaImage, AnimationMetadata), String> {
    let base_spec = if let Some(v) = variant_name {
        spec.with_variant(v)?
    } else {
        spec.clone()
    };

    let anim = base_spec
        .animation
        .as_ref()
        .ok_or("Sprite JSON does not contain an 'animation' section")?;

    let frames = anim.frames.max(1);
    let fps = anim.fps.max(1);
    let duration_ms = (1000.0 / (fps as f32)).round() as u32;

    let mut rendered_frames = Vec::with_capacity(frames as usize);
    for f in 0..frames {
        let t = if anim.is_loop {
            (f as f32) / (frames as f32)
        } else if frames <= 1 {
            0.0
        } else {
            (f as f32) / ((frames - 1) as f32)
        };

        let mut frame_spec = base_spec.clone();
        for track in &anim.tracks {
            let val = eval_track(track, t);
            for s in &mut frame_spec.shapes {
                if shape_matches(s, Some("main"), &track.target) {
                    apply_track_to_shape(s, track, val);
                }
            }
            for layer in &mut frame_spec.layers {
                let lname = layer.name.clone();
                for s in &mut layer.shapes {
                    if shape_matches(s, Some(lname.as_str()), &track.target) {
                        apply_track_to_shape(s, track, val);
                    }
                }
            }
        }

        let img = render_sprite(&frame_spec, layer_filter, None)?;
        rendered_frames.push(img);
    }

    let fw = rendered_frames[0].width;
    let fh = rendered_frames[0].height;
    let cols = match anim.layout {
        AnimationLayout::Strip => frames,
        AnimationLayout::Grid => anim
            .columns
            .unwrap_or_else(|| (frames as f32).sqrt().ceil() as u32)
            .max(1),
    };
    let rows = frames.div_ceil(cols);
    let sheet_w = fw * cols;
    let sheet_h = fh * rows;

    let mut sheet = RgbaImage::new(sheet_w, sheet_h);
    let mut rects = Vec::with_capacity(frames as usize);

    for (idx, frame_img) in rendered_frames.iter().enumerate() {
        let i = idx as u32;
        let col = i % cols;
        let row = i / cols;
        let ox = col * fw;
        let oy = row * fh;
        for y in 0..fh {
            for x in 0..fw {
                sheet.set_pixel(ox + x, oy + y, frame_img.get_pixel(x, y));
            }
        }
        rects.push(FrameRect {
            frame: i,
            x: ox,
            y: oy,
            w: fw,
            h: fh,
            duration_ms,
        });
    }

    let meta = AnimationMetadata {
        name: base_spec
            .name
            .clone()
            .unwrap_or_else(|| "animation".to_string()),
        image: image_filename.to_string(),
        sheet_width: sheet_w,
        sheet_height: sheet_h,
        frame_width: fw,
        frame_height: fh,
        frames,
        fps,
        is_loop: anim.is_loop,
        layout: anim.layout,
        rects,
    };

    Ok((sheet, meta))
}
