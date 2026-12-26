use std::f32::consts::PI;

use crate::materials::{find_material, ResolvedMaterial};
use crate::png::RgbaImage;
use crate::schema::{BevelProfile, RenderStyle, ShapeGeometry, ShapeOp, ShapeSpec, SpriteSpec};
use crate::textures::{sample_procedural_texture, TextureSample};

#[inline]
fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = clamp01((x - edge0) / (edge1 - edge0));
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn dot2(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

#[inline]
fn len2(v: [f32; 2]) -> f32 {
    (v[0] * v[0] + v[1] * v[1]).sqrt()
}

#[inline]
fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn norm3(v: [f32; 3]) -> [f32; 3] {
    let l = dot3(v, v).sqrt().max(1e-6);
    [v[0] / l, v[1] / l, v[2] / l]
}

#[inline]
fn srgb_to_linear(c: f32) -> f32 {
    let c = clamp01(c);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn linear_to_srgb(c: f32) -> f32 {
    let c = clamp01(c);
    if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

#[inline]
fn hash21(x: f32, y: f32) -> f32 {
    let px = (x * 127.1 + y * 311.7).sin() * 43758.5453;
    px - px.floor()
}

fn value_noise(x: f32, y: f32) -> f32 {
    let ix = x.floor();
    let iy = y.floor();
    let fx = x - ix;
    let fy = y - iy;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash21(ix, iy);
    let b = hash21(ix + 1.0, iy);
    let c = hash21(ix, iy + 1.0);
    let d = hash21(ix + 1.0, iy + 1.0);
    (a * (1.0 - ux) + b * ux) * (1.0 - uy) + (c * (1.0 - ux) + d * ux) * uy
}

#[inline]
fn sdf_box(p: [f32; 2], half: [f32; 2]) -> f32 {
    let qx = p[0].abs() - half[0];
    let qy = p[1].abs() - half[1];
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0)
}

#[inline]
fn sdf_rounded_box(p: [f32; 2], half: [f32; 2], radius: f32) -> f32 {
    let r = radius.clamp(0.0, half[0].min(half[1]));
    sdf_box(p, [half[0] - r, half[1] - r]) - r
}

#[inline]
fn sdf_capsule(p: [f32; 2], a: [f32; 2], b: [f32; 2], r: f32) -> f32 {
    let pa = [p[0] - a[0], p[1] - a[1]];
    let ba = [b[0] - a[0], b[1] - a[1]];
    let denom = dot2(ba, ba);
    let h = if denom > 1e-8 {
        clamp01(dot2(pa, ba) / denom)
    } else {
        0.0
    };
    len2([pa[0] - ba[0] * h, pa[1] - ba[1] * h]) - r
}

#[inline]
fn sdf_tapered_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2], ra: f32, rb: f32) -> f32 {
    let pa = [p[0] - a[0], p[1] - a[1]];
    let ba = [b[0] - a[0], b[1] - a[1]];
    let denom = dot2(ba, ba);
    let h = if denom > 1e-8 {
        clamp01(dot2(pa, ba) / denom)
    } else {
        0.0
    };
    let r = ra + (rb - ra) * h;
    len2([pa[0] - ba[0] * h, pa[1] - ba[1] * h]) - r
}

fn sdf_polygon(p: [f32; 2], pts: &[[f32; 2]], corner_radius: f32) -> f32 {
    let n = pts.len();
    if n < 3 {
        return 1e6;
    }
    let mut d = dot2(
        [p[0] - pts[0][0], p[1] - pts[0][1]],
        [p[0] - pts[0][0], p[1] - pts[0][1]],
    );
    let mut s = 1.0f32;
    let mut j = n - 1;
    for i in 0..n {
        let vi = pts[i];
        let vj = pts[j];
        let e = [vj[0] - vi[0], vj[1] - vi[1]];
        let w = [p[0] - vi[0], p[1] - vi[1]];
        let denom = dot2(e, e);
        let t = if denom > 1e-8 {
            clamp01(dot2(w, e) / denom)
        } else {
            0.0
        };
        let b = [w[0] - e[0] * t, w[1] - e[1] * t];
        d = d.min(dot2(b, b));

        let c1 = p[1] >= vi[1];
        let c2 = p[1] < vj[1];
        let c3 = e[0] * w[1] > e[1] * w[0];
        if (c1 && c2 && c3) || (!c1 && !c2 && !c3) {
            s = -s;
        }
        j = i;
    }
    s * d.sqrt() - corner_radius.max(0.0)
}

fn eval_bezier_point(pts: &[[f32; 2]], t: f32) -> [f32; 2] {
    let u = 1.0 - t;
    match pts.len() {
        0 => [0.0, 0.0],
        1 => pts[0],
        2 => [
            u * pts[0][0] + t * pts[1][0],
            u * pts[0][1] + t * pts[1][1],
        ],
        3 => {
            let w0 = u * u;
            let w1 = 2.0 * u * t;
            let w2 = t * t;
            [
                w0 * pts[0][0] + w1 * pts[1][0] + w2 * pts[2][0],
                w0 * pts[0][1] + w1 * pts[1][1] + w2 * pts[2][1],
            ]
        }
        _ => {
            let w0 = u * u * u;
            let w1 = 3.0 * u * u * t;
            let w2 = 3.0 * u * t * t;
            let w3 = t * t * t;
            [
                w0 * pts[0][0] + w1 * pts[1][0] + w2 * pts[2][0] + w3 * pts[3][0],
                w0 * pts[0][1] + w1 * pts[1][1] + w2 * pts[2][1] + w3 * pts[3][1],
            ]
        }
    }
}

fn sample_closed_catmull_rom(pts: &[[f32; 2]], tension: f32, subdivisions: u32) -> Vec<[f32; 2]> {
    let n = pts.len();
    if n < 3 {
        return pts.to_vec();
    }
    let sub = subdivisions.clamp(2, 32) as usize;
    let tau = tension.clamp(0.0, 1.0);
    let mut out = Vec::with_capacity(n * sub);
    for i in 0..n {
        let p0 = pts[(i + n - 1) % n];
        let p1 = pts[i];
        let p2 = pts[(i + 1) % n];
        let p3 = pts[(i + 2) % n];
        for s in 0..sub {
            let t = (s as f32) / (sub as f32);
            let t2 = t * t;
            let t3 = t2 * t;
            // Cardinal / Catmull-Rom basis with tension tau
            let m1x = tau * (p2[0] - p0[0]);
            let m1y = tau * (p2[1] - p0[1]);
            let m2x = tau * (p3[0] - p1[0]);
            let m2y = tau * (p3[1] - p1[1]);

            let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
            let h10 = t3 - 2.0 * t2 + t;
            let h01 = -2.0 * t3 + 3.0 * t2;
            let h11 = t3 - t2;

            out.push([
                h00 * p1[0] + h10 * m1x + h01 * p2[0] + h11 * m2x,
                h00 * p1[1] + h10 * m1y + h01 * p2[1] + h11 * m2y,
            ]);
        }
    }
    out
}

#[derive(Clone)]
enum PreparedGeometry {
    Rect { half: [f32; 2] },
    RoundedRect { half: [f32; 2], radius: f32 },
    Circle { radius: f32 },
    Ring { mid: f32, half_w: f32 },
    Capsule { a: [f32; 2], b: [f32; 2], radius: f32 },
    Polygon { pts: Vec<[f32; 2]>, corner_radius: f32 },
    BezierStroke { samples: Vec<([f32; 2], f32)> },
    Gear {
        outer_r: f32,
        root_r: f32,
        inner_r: Option<f32>,
        teeth: u32,
        tooth_half_w: f32,
        tooth_round: f32,
    },
    VentGrill {
        size: [f32; 2],
        slats: u32,
        slat_ratio: f32,
        vertical: bool,
        radius: f32,
    },
    Rivets {
        centers: Vec<[f32; 2]>,
        radius: f32,
    },
    Coil {
        size: [f32; 2],
        turns: u32,
        rib_ratio: f32,
        vertical: bool,
        rounding: f32,
    },
}

impl PreparedGeometry {
    fn from_spec(g: &ShapeGeometry, mirror_x_local: bool, mirror_y_local: bool) -> (Self, f32) {
        let sx = if mirror_x_local { -1.0 } else { 1.0 };
        let sy = if mirror_y_local { -1.0 } else { 1.0 };
        match g {
            ShapeGeometry::Rect { size } => {
                let half = [size[0] * 0.5, size[1] * 0.5];
                let br = len2(half);
                (PreparedGeometry::Rect { half }, br)
            }
            ShapeGeometry::RoundedRect { size, radius } => {
                let half = [size[0] * 0.5, size[1] * 0.5];
                let br = len2(half);
                (
                    PreparedGeometry::RoundedRect {
                        half,
                        radius: *radius,
                    },
                    br,
                )
            }
            ShapeGeometry::Circle { radius } => {
                (PreparedGeometry::Circle { radius: *radius }, *radius)
            }
            ShapeGeometry::Ring {
                radius,
                thickness,
                inner_radius,
            } => {
                let ir = inner_radius.unwrap_or((*radius - *thickness).max(0.0));
                let mid = 0.5 * (*radius + ir);
                let half_w = 0.5 * (*radius - ir).max(0.001);
                (PreparedGeometry::Ring { mid, half_w }, *radius)
            }
            ShapeGeometry::Capsule { a, b, radius } => {
                let ma = [a[0] * sx, a[1] * sy];
                let mb = [b[0] * sx, b[1] * sy];
                let br = len2(ma).max(len2(mb)) + *radius;
                (
                    PreparedGeometry::Capsule {
                        a: ma,
                        b: mb,
                        radius: *radius,
                    },
                    br,
                )
            }
            ShapeGeometry::Line { a, b, thickness } => {
                let ma = [a[0] * sx, a[1] * sy];
                let mb = [b[0] * sx, b[1] * sy];
                let r = *thickness * 0.5;
                let br = len2(ma).max(len2(mb)) + r;
                (
                    PreparedGeometry::Capsule {
                        a: ma,
                        b: mb,
                        radius: r,
                    },
                    br,
                )
            }
            ShapeGeometry::Polygon {
                points,
                corner_radius,
            } => {
                let mut pts: Vec<[f32; 2]> = points.iter().map(|p| [p[0] * sx, p[1] * sy]).collect();
                if (sx * sy) < 0.0 {
                    pts.reverse();
                }
                let br = pts.iter().map(|&p| len2(p)).fold(0.0f32, f32::max) + *corner_radius;
                (
                    PreparedGeometry::Polygon {
                        pts,
                        corner_radius: *corner_radius,
                    },
                    br,
                )
            }
            ShapeGeometry::RegularPolygon {
                sides,
                radius,
                corner_radius,
            } => {
                let n = (*sides).max(3) as usize;
                let eff_r = (*radius - *corner_radius).max(0.005);
                let mut pts = Vec::with_capacity(n);
                let start = PI / (n as f32);
                for i in 0..n {
                    let ang = start + 2.0 * PI * (i as f32) / (n as f32);
                    pts.push([eff_r * ang.cos(), eff_r * ang.sin()]);
                }
                (
                    PreparedGeometry::Polygon {
                        pts,
                        corner_radius: *corner_radius,
                    },
                    *radius + 0.01,
                )
            }
            ShapeGeometry::BezierStroke {
                points,
                start_width,
                end_width,
                segments,
            } => {
                let mpts: Vec<[f32; 2]> = points.iter().map(|p| [p[0] * sx, p[1] * sy]).collect();
                let segs = (*segments).clamp(4, 96) as usize;
                let mut samples = Vec::with_capacity(segs + 1);
                let mut br = 0.0f32;
                let r0 = *start_width * 0.5;
                let r1 = *end_width * 0.5;
                for i in 0..=segs {
                    let t = (i as f32) / (segs as f32);
                    let pt = eval_bezier_point(&mpts, t);
                    let r = r0 + (r1 - r0) * t;
                    br = br.max(len2(pt) + r);
                    samples.push((pt, r));
                }
                (PreparedGeometry::BezierStroke { samples }, br + 0.01)
            }
            ShapeGeometry::SplinePolygon {
                points,
                tension,
                subdivisions,
                corner_radius,
            } => {
                let mut ctrl: Vec<[f32; 2]> = points.iter().map(|p| [p[0] * sx, p[1] * sy]).collect();
                if (sx * sy) < 0.0 {
                    ctrl.reverse();
                }
                let pts = sample_closed_catmull_rom(&ctrl, *tension, *subdivisions);
                let br = pts.iter().map(|&p| len2(p)).fold(0.0f32, f32::max) + *corner_radius + 0.01;
                (
                    PreparedGeometry::Polygon {
                        pts,
                        corner_radius: *corner_radius,
                    },
                    br,
                )
            }
            ShapeGeometry::Gear {
                outer_radius,
                inner_radius,
                teeth,
                tooth_depth,
                tooth_width,
            } => {
                let t = (*teeth).max(3);
                let root_r = (*outer_radius - *tooth_depth).max(0.01);
                let sector = 2.0 * PI / (t as f32);
                let arc_w = outer_radius * sector * tooth_width.clamp(0.15, 0.85);
                let tooth_half_w = arc_w * 0.48;
                let tooth_round = (tooth_half_w * 0.35).min(*tooth_depth * 0.35);
                (
                    PreparedGeometry::Gear {
                        outer_r: *outer_radius,
                        root_r,
                        inner_r: *inner_radius,
                        teeth: t,
                        tooth_half_w,
                        tooth_round,
                    },
                    *outer_radius + 0.01,
                )
            }
            ShapeGeometry::VentGrill {
                size,
                slats,
                slat_ratio,
                vertical,
                radius,
            } => {
                let br = len2([size[0] * 0.5, size[1] * 0.5]);
                (
                    PreparedGeometry::VentGrill {
                        size: *size,
                        slats: (*slats).max(1),
                        slat_ratio: slat_ratio.clamp(0.1, 0.92),
                        vertical: *vertical,
                        radius: *radius,
                    },
                    br,
                )
            }
            ShapeGeometry::Rivets {
                radius,
                ring_radius,
                count,
                start_angle_deg,
                from,
                to,
                points,
            } => {
                let mut centers = Vec::new();
                if let Some(rr) = ring_radius {
                    let c = (*count).max(1);
                    let start = start_angle_deg.to_radians();
                    for k in 0..c {
                        let ang = start + 2.0 * PI * (k as f32) / (c as f32);
                        centers.push([rr * ang.cos() * sx, rr * ang.sin() * sy]);
                    }
                }
                if let (Some(a), Some(b)) = (from, to) {
                    let c = (*count).max(1);
                    for k in 0..c {
                        let t = if c == 1 {
                            0.5
                        } else {
                            (k as f32) / ((c - 1) as f32)
                        };
                        let x = (a[0] + (b[0] - a[0]) * t) * sx;
                        let y = (a[1] + (b[1] - a[1]) * t) * sy;
                        centers.push([x, y]);
                    }
                }
                for p in points {
                    centers.push([p[0] * sx, p[1] * sy]);
                }
                let br = centers.iter().map(|&c| len2(c)).fold(0.0f32, f32::max) + *radius;
                (
                    PreparedGeometry::Rivets {
                        centers,
                        radius: *radius,
                    },
                    br,
                )
            }
            ShapeGeometry::Coil {
                size,
                turns,
                rib_ratio,
                vertical,
                rounding,
            } => {
                let br = len2([size[0] * 0.5, size[1] * 0.5]);
                (
                    PreparedGeometry::Coil {
                        size: *size,
                        turns: (*turns).max(1),
                        rib_ratio: rib_ratio.clamp(0.15, 0.95),
                        vertical: *vertical,
                        rounding: *rounding,
                    },
                    br,
                )
            }
        }
    }

    fn eval(&self, p: [f32; 2]) -> f32 {
        match self {
            PreparedGeometry::Rect { half } => sdf_box(p, *half),
            PreparedGeometry::RoundedRect { half, radius } => sdf_rounded_box(p, *half, *radius),
            PreparedGeometry::Circle { radius } => len2(p) - *radius,
            PreparedGeometry::Ring { mid, half_w } => (len2(p) - *mid).abs() - *half_w,
            PreparedGeometry::Capsule { a, b, radius } => sdf_capsule(p, *a, *b, *radius),
            PreparedGeometry::Polygon { pts, corner_radius } => {
                sdf_polygon(p, pts, *corner_radius)
            }
            PreparedGeometry::BezierStroke { samples } => {
                if samples.len() < 2 {
                    return 1e6;
                }
                let mut best = 1e6f32;
                for i in 0..(samples.len() - 1) {
                    let (a, ra) = samples[i];
                    let (b, rb) = samples[i + 1];
                    let d = sdf_tapered_segment(p, a, b, ra, rb);
                    if d < best {
                        best = d;
                    }
                }
                best
            }
            PreparedGeometry::Gear {
                outer_r,
                root_r,
                inner_r,
                teeth,
                tooth_half_w,
                tooth_round,
            } => {
                let r = len2(p);
                let core_d = r - *root_r;
                let sector = 2.0 * PI / (*teeth as f32);
                let ang = p[1].atan2(p[0]);
                let k = (ang / sector).round();
                let tooth_ang = k * sector;
                let ca = tooth_ang.cos();
                let sa = tooth_ang.sin();
                let lx = p[0] * ca + p[1] * sa;
                let ly = -p[0] * sa + p[1] * ca;
                let mid_x = 0.5 * (*root_r * 0.88 + *outer_r);
                let half_len = 0.5 * (*outer_r - *root_r * 0.88);
                let tooth_d =
                    sdf_rounded_box([lx - mid_x, ly], [half_len, *tooth_half_w], *tooth_round);
                let mut d = core_d.min(tooth_d);
                if let Some(ir) = inner_r {
                    d = d.max(*ir - r);
                }
                d
            }
            PreparedGeometry::VentGrill {
                size,
                slats,
                slat_ratio,
                vertical,
                radius,
            } => {
                let (u, v, span_u, span_v) = if *vertical {
                    (p[1], p[0], size[1], size[0])
                } else {
                    (p[0], p[1], size[0], size[1])
                };
                let n = *slats as i32;
                let pitch = span_v / (n as f32);
                let slot_half_v = 0.5 * pitch * *slat_ratio;
                let slot_half_u = 0.5 * span_u;
                let idx = ((v + 0.5 * span_v) / pitch).floor() as i32;
                let mut best = 1e6f32;
                for i in (idx - 1).max(0)..=(idx + 1).min(n - 1) {
                    let cy = -0.5 * span_v + (i as f32 + 0.5) * pitch;
                    let d = sdf_rounded_box([u, v - cy], [slot_half_u, slot_half_v], *radius);
                    if d < best {
                        best = d;
                    }
                }
                best
            }
            PreparedGeometry::Rivets { centers, radius } => {
                let mut best = 1e6f32;
                for c in centers {
                    let d = len2([p[0] - c[0], p[1] - c[1]]) - *radius;
                    if d < best {
                        best = d;
                    }
                }
                best
            }
            PreparedGeometry::Coil {
                size,
                turns,
                rib_ratio,
                vertical,
                rounding,
            } => {
                let (u, v, span_u, span_v) = if *vertical {
                    (p[0], p[1], size[0], size[1])
                } else {
                    (p[1], p[0], size[1], size[0])
                };
                let n = *turns as i32;
                let pitch = span_v / (n as f32);
                let rib_half_v = 0.5 * pitch * *rib_ratio;
                let rib_half_u = 0.5 * span_u;
                let r = rounding.min(rib_half_v).min(rib_half_u);
                let idx = ((v + 0.5 * span_v) / pitch).floor() as i32;
                let mut best = 1e6f32;
                for i in (idx - 1).max(0)..=(idx + 1).min(n - 1) {
                    let cy = -0.5 * span_v + (i as f32 + 0.5) * pitch;
                    let d = sdf_rounded_box([u, v - cy], [rib_half_u, rib_half_v], r);
                    if d < best {
                        best = d;
                    }
                }
                best
            }
        }
    }
}

struct ShapeInstance {
    geom: PreparedGeometry,
    op: ShapeOp,
    smoothness: f32,
    pos: [f32; 2],
    cos_r: f32,
    sin_r: f32,
    inv_scale: [f32; 2],
    min_scale: f32,
    opacity: f32,
    bound_r: f32,
    z_base: f32,
    height: f32,
    bevel: f32,
    profile: BevelProfile,
    mat_idx: Option<u16>,
    emissive: f32,
    shape_tag: u16,
}

impl ShapeInstance {
    #[inline]
    fn eval_world(&self, wx: f32, wy: f32) -> f32 {
        let dx = wx - self.pos[0];
        let dy = wy - self.pos[1];
        let lx = (dx * self.cos_r + dy * self.sin_r) * self.inv_scale[0];
        let ly = (-dx * self.sin_r + dy * self.cos_r) * self.inv_scale[1];
        self.geom.eval([lx, ly]) * self.min_scale
    }
}

fn expand_shape(
    spec: &ShapeSpec,
    z_offset: f32,
    mat_idx: Option<u16>,
    emissive: f32,
    shape_tag: u16,
    out: &mut Vec<ShapeInstance>,
) {
    let mut mirror_variants: Vec<(bool, bool)> = vec![(false, false)];
    if spec.mirror_x {
        let len = mirror_variants.len();
        for i in 0..len {
            let (mx, my) = mirror_variants[i];
            mirror_variants.push((!mx, my));
        }
    }
    if spec.mirror_y {
        let len = mirror_variants.len();
        for i in 0..len {
            let (mx, my) = mirror_variants[i];
            mirror_variants.push((mx, !my));
        }
    }

    let radial_n = spec.radial_array.max(1);
    let rcx = spec.radial_center[0];
    let rcy = spec.radial_center[1];
    let sx_sc = if spec.scale[0].abs() < 1e-4 { 1.0 } else { spec.scale[0] };
    let sy_sc = if spec.scale[1].abs() < 1e-4 { 1.0 } else { spec.scale[1] };
    let max_scale = sx_sc.abs().max(sy_sc.abs());
    let min_scale = sx_sc.abs().min(sy_sc.abs());

    for &(mx, my) in &mirror_variants {
        let sx = if mx { -1.0 } else { 1.0 };
        let sy = if my { -1.0 } else { 1.0 };
        let base_pos = [spec.pos[0] * sx, spec.pos[1] * sy];
        let mut base_rot = spec.rotate_deg;
        if mx {
            base_rot = -base_rot;
        }
        if my {
            base_rot = -base_rot;
        }
        let (geom, raw_br) = PreparedGeometry::from_spec(&spec.geometry, mx, my);
        let bound_r = raw_br * max_scale;

        for k in 0..radial_n {
            let step_deg = 360.0 * (k as f32) / (radial_n as f32);
            let step_rad = step_deg.to_radians();
            let cs = step_rad.cos();
            let sn = step_rad.sin();
            let dx = base_pos[0] - rcx;
            let dy = base_pos[1] - rcy;
            let pos = [rcx + dx * cs - dy * sn, rcy + dx * sn + dy * cs];
            let total_rad = (base_rot + step_deg).to_radians();
            out.push(ShapeInstance {
                geom: geom.clone(),
                op: spec.op,
                smoothness: spec.smoothness.max(1e-4),
                pos,
                cos_r: total_rad.cos(),
                sin_r: total_rad.sin(),
                inv_scale: [1.0 / sx_sc, 1.0 / sy_sc],
                min_scale,
                opacity: spec.opacity.clamp(0.0, 1.0),
                bound_r,
                z_base: spec.z_base + z_offset,
                height: spec.height,
                bevel: spec.bevel,
                profile: spec.profile,
                mat_idx,
                emissive,
                shape_tag,
            });
        }
    }
}

#[inline]
fn eval_profile(inset: f32, bevel: f32, profile: BevelProfile) -> f32 {
    if bevel <= 1e-5 || matches!(profile, BevelProfile::Flat) {
        return 1.0;
    }
    let u = clamp01(inset / bevel);
    match profile {
        BevelProfile::Flat => 1.0,
        BevelProfile::Chamfer => u * (1.22 - 0.22 * u),
        BevelProfile::Round | BevelProfile::Dome => (u * (2.0 - u)).max(0.0).sqrt(),
    }
}

fn ggx_specular(n: [f32; 3], v: [f32; 3], l: [f32; 3], roughness: f32, f0: [f32; 3]) -> [f32; 3] {
    let ndotl = dot3(n, l).max(0.0);
    let ndotv = dot3(n, v).max(1e-4);
    if ndotl <= 0.0 {
        return [0.0, 0.0, 0.0];
    }
    let h = norm3([v[0] + l[0], v[1] + l[1], v[2] + l[2]]);
    let ndoth = dot3(n, h).max(0.0);
    let vdoth = dot3(v, h).max(0.0);

    let a = (roughness * roughness).max(0.02);
    let a2 = a * a;
    let denom = ndoth * ndoth * (a2 - 1.0) + 1.0;
    let d = a2 / (PI * denom * denom + 1e-6);

    let k = (roughness + 1.0) * (roughness + 1.0) / 8.0;
    let gv = ndotv / (ndotv * (1.0 - k) + k);
    let gl = ndotl / (ndotl * (1.0 - k) + k);
    let g = gv * gl;

    let pow5 = (1.0 - vdoth).powi(5);
    let scale = (d * g) / (4.0 * ndotv * ndotl + 1e-4) * ndotl;
    [
        (f0[0] + (1.0 - f0[0]) * pow5) * scale,
        (f0[1] + (1.0 - f0[1]) * pow5) * scale,
        (f0[2] + (1.0 - f0[2]) * pow5) * scale,
    ]
}

fn sample_studio_env(refl: [f32; 3], roughness: f32) -> [f32; 3] {
    let box1 = norm3([-0.45, -0.55, 0.70]);
    let b1 = dot3(refl, box1).max(0.0);
    let exp1 = 2.0 + (1.0 - roughness) * 14.0;
    let s1 = b1.powf(exp1) * (0.85 + 0.55 * (1.0 - roughness));

    let box2 = norm3([0.65, 0.65, 0.38]);
    let b2 = dot3(refl, box2).max(0.0);
    let exp2 = 2.5 + (1.0 - roughness) * 10.0;
    let s2 = b2.powf(exp2) * 0.55;

    let up = clamp01(refl[2] * 0.5 + 0.5);
    let sky = [0.16 + 0.24 * up, 0.19 + 0.26 * up, 0.24 + 0.30 * up];

    [
        sky[0] + s1 * 1.12 + s2 * 0.45,
        sky[1] + s1 * 1.06 + s2 * 0.62,
        sky[2] + s1 * 0.96 + s2 * 0.90,
    ]
}

fn gaussian_blur_separable(
    src: &[[f32; 3]],
    w: usize,
    h: usize,
    radius: usize,
    seamless: bool,
) -> Vec<[f32; 3]> {
    if radius == 0 {
        return src.to_vec();
    }
    let sigma = (radius as f32) * 0.42;
    let inv_2s2 = 1.0 / (2.0 * sigma * sigma).max(1e-4);
    let mut kernel = Vec::with_capacity(radius * 2 + 1);
    let mut sum = 0.0f32;
    for i in -(radius as isize)..=(radius as isize) {
        let wt = (-(i * i) as f32 * inv_2s2).exp();
        kernel.push(wt);
        sum += wt;
    }
    for wt in &mut kernel {
        *wt /= sum;
    }

    let mut temp = vec![[0.0f32; 3]; w * h];
    let r = radius as isize;
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let mut acc = [0.0f32; 3];
            for k in -r..=r {
                let sx = if seamless {
                    (x as isize + k).rem_euclid(w as isize) as usize
                } else {
                    (x as isize + k).clamp(0, w as isize - 1) as usize
                };
                let wt = kernel[(k + r) as usize];
                let c = src[row + sx];
                acc[0] += c[0] * wt;
                acc[1] += c[1] * wt;
                acc[2] += c[2] * wt;
            }
            temp[row + x] = acc;
        }
    }

    let mut dst = vec![[0.0f32; 3]; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0.0f32; 3];
            for k in -r..=r {
                let sy = if seamless {
                    (y as isize + k).rem_euclid(h as isize) as usize
                } else {
                    (y as isize + k).clamp(0, h as isize - 1) as usize
                };
                let wt = kernel[(k + r) as usize];
                let c = temp[sy * w + x];
                acc[0] += c[0] * wt;
                acc[1] += c[1] * wt;
                acc[2] += c[2] * wt;
            }
            dst[y * w + x] = acc;
        }
    }
    dst
}

#[inline]
fn aces_tonemap(x: f32) -> f32 {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    clamp01((x * (a * x + b)) / (x * (c * x + d) + e))
}

const BAYER_4X4: [[f32; 4]; 4] = [
    [0.0 / 16.0, 8.0 / 16.0, 2.0 / 16.0, 10.0 / 16.0],
    [12.0 / 16.0, 4.0 / 16.0, 14.0 / 16.0, 6.0 / 16.0],
    [3.0 / 16.0, 11.0 / 16.0, 1.0 / 16.0, 9.0 / 16.0],
    [15.0 / 16.0, 7.0 / 16.0, 13.0 / 16.0, 5.0 / 16.0],
];

fn quantize_to_palette(rgb: [f32; 3], palette: &[[f32; 3]]) -> [f32; 3] {
    let mut best = palette[0];
    let mut best_d = f32::MAX;
    for &p in palette {
        let dr = rgb[0] - p[0];
        let dg = rgb[1] - p[1];
        let db = rgb[2] - p[2];
        // Perceptually weighted RGB distance
        let d = 0.299 * dr * dr + 0.587 * dg * dg + 0.114 * db * db;
        if d < best_d {
            best_d = d;
            best = p;
        }
    }
    best
}

fn build_instances_and_materials(
    resolved_spec: &SpriteSpec,
    shapes_with_z: &[(f32, ShapeSpec)],
) -> Result<(Vec<ResolvedMaterial>, Vec<ShapeInstance>), String> {
    let default_mat = ResolvedMaterial::from(find_material("armor_plate").unwrap());
    let mut materials: Vec<ResolvedMaterial> = vec![default_mat];
    let mut instances: Vec<ShapeInstance> = Vec::new();

    for (idx, (z_off, s)) in shapes_with_z.iter().enumerate() {
        let (mat_idx, mat_default_em) = match &s.material {
            Some(ms) => {
                let mut rm = ms.resolve()?;
                if let Some(tex) = s.texture {
                    rm.texture = Some(tex);
                    rm.texture_scale = s.texture_scale.max(0.25);
                    rm.texture_strength = s.texture_strength.clamp(0.0, 2.0);
                    rm.texture_bump = s.texture_bump.clamp(0.0, 0.5);
                }
                if let Some(sd) = s.seed {
                    rm.seed = sd;
                } else if rm.seed == 0 {
                    rm.seed = resolved_spec.seed;
                }
                let de = rm.default_emissive;
                let id = materials.len() as u16;
                materials.push(rm);
                (Some(id), de)
            }
            None => {
                if matches!(s.op, ShapeOp::Subtract | ShapeOp::SmoothSubtract) {
                    (None, 0.0)
                } else if s.texture.is_some() {
                    let mut rm = ResolvedMaterial::from(find_material("armor_plate").unwrap());
                    rm.texture = s.texture;
                    rm.texture_scale = s.texture_scale.max(0.25);
                    rm.texture_strength = s.texture_strength.clamp(0.0, 2.0);
                    rm.texture_bump = s.texture_bump.clamp(0.0, 0.5);
                    rm.seed = s.seed.unwrap_or(resolved_spec.seed);
                    let id = materials.len() as u16;
                    materials.push(rm);
                    (Some(id), 0.0)
                } else {
                    (Some(0), 0.0)
                }
            }
        };
        let emissive = s.emissive.unwrap_or(mat_default_em).max(0.0);
        expand_shape(s, *z_off, mat_idx, emissive, (idx + 1) as u16, &mut instances);
    }

    Ok((materials, instances))
}

pub fn render_sprite(
    spec: &SpriteSpec,
    layer_filter: Option<&str>,
    variant_name: Option<&str>,
) -> Result<RgbaImage, String> {
    let resolved_spec = if let Some(v) = variant_name {
        spec.with_variant(v)?
    } else {
        spec.clone()
    };

    let shapes_with_z = resolved_spec.collect_shapes(layer_filter)?;
    let (materials, instances) = build_instances_and_materials(&resolved_spec, &shapes_with_z)?;

    if resolved_spec.render_style == RenderStyle::Isometric {
        return render_isometric(&resolved_spec, &materials, &instances);
    }

    let is_pixel_art = resolved_spec.render_style == RenderStyle::PixelArt;
    let is_cel = resolved_spec.render_style == RenderStyle::CelShaded;
    let seamless = resolved_spec.seamless;

    let out_w = resolved_spec.width.max(1) as usize;
    let out_h = resolved_spec.height.max(1) as usize;
    let ssaa = if is_pixel_art {
        1usize
    } else {
        resolved_spec.ssaa.clamp(1, 8) as usize
    };
    let w = out_w * ssaa;
    let h = out_h * ssaa;
    let npix = w * h;

    let has_smooth_csg = instances
        .iter()
        .any(|inst| matches!(inst.op, ShapeOp::SmoothUnion | ShapeOp::SmoothSubtract));
    let max_smooth_k = instances
        .iter()
        .filter(|inst| matches!(inst.op, ShapeOp::SmoothUnion | ShapeOp::SmoothSubtract))
        .map(|inst| inst.smoothness)
        .fold(0.0f32, f32::max);

    let mut height_buf = vec![0.0f32; npix];
    let mut alpha_buf = vec![0.0f32; npix];
    let mut mat_buf = vec![0u16; npix];
    let mut emissive_buf = vec![0.0f32; npix];
    let mut tag_buf = vec![0u16; npix];
    let mut sdf_buf = if has_smooth_csg {
        vec![1e6f32; npix]
    } else {
        Vec::new()
    };

    let inv_w = 2.0 / (w as f32);
    let inv_h = 2.0 / (h as f32);
    let pixel_norm = inv_w.max(inv_h);
    let aa_width = if is_pixel_art {
        0.0
    } else {
        pixel_norm * 1.15
    };

    // Seamless toroidal offsets (3x3 neighborhood when seamless == true, else [0,0] only)
    let tile_offsets: &[[f32; 2]] = if seamless {
        &[
            [0.0, 0.0],
            [-2.0, 0.0],
            [2.0, 0.0],
            [0.0, -2.0],
            [0.0, 2.0],
            [-2.0, -2.0],
            [2.0, -2.0],
            [-2.0, 2.0],
            [2.0, 2.0],
        ]
    } else {
        &[[0.0, 0.0]]
    };

    // 1. Rasterize SDF geometry into heightmap + material + emissive (+ optional SDF) buffers
    for inst in &instances {
        if inst.opacity <= 0.001 {
            continue;
        }
        let extra_margin = if has_smooth_csg {
            max_smooth_k + inst.smoothness
        } else {
            0.0
        };
        let pad = inst.bound_r + aa_width * 2.0 + extra_margin;

        for &toff in tile_offsets {
            let eff_cx = inst.pos[0] + toff[0];
            let eff_cy = inst.pos[1] + toff[1];
            let min_wx = eff_cx - pad;
            let max_wx = eff_cx + pad;
            let min_wy = eff_cy - pad;
            let max_wy = eff_cy + pad;
            if max_wx < -1.0 || min_wx > 1.0 || max_wy < -1.0 || min_wy > 1.0 {
                continue;
            }

            let x0 = (((min_wx + 1.0) * 0.5) * (w as f32)).floor().max(0.0) as usize;
            let x1 = (((max_wx + 1.0) * 0.5) * (w as f32)).ceil().min(w as f32) as usize;
            let y0 = (((min_wy + 1.0) * 0.5) * (h as f32)).floor().max(0.0) as usize;
            let y1 = (((max_wy + 1.0) * 0.5) * (h as f32)).ceil().min(h as f32) as usize;
            if x0 >= x1 || y0 >= y1 {
                continue;
            }

            for py in y0..y1 {
                let wy = ((py as f32 + 0.5) * inv_h) - 1.0;
                let row = py * w;
                for px in x0..x1 {
                    let wx = ((px as f32 + 0.5) * inv_w) - 1.0;
                    let d = inst.eval_world(wx - toff[0], wy - toff[1]);
                    let i = row + px;

                    match inst.op {
                        ShapeOp::Add => {
                            if has_smooth_csg && d < sdf_buf[i] {
                                sdf_buf[i] = d;
                            }
                            let cov = if is_pixel_art {
                                if d <= 0.0 { inst.opacity } else { 0.0 }
                            } else if d > aa_width {
                                0.0
                            } else {
                                smoothstep(aa_width, -aa_width, d) * inst.opacity
                            };
                            if cov <= 0.001 {
                                continue;
                            }
                            let inset = (-d).max(0.0);
                            let prof = eval_profile(inset, inst.bevel, inst.profile);
                            let sh = (inst.z_base + inst.height * prof).max(0.005);
                            let cur_a = alpha_buf[i];
                            let cur_h = height_buf[i];
                            if cur_a < 0.01 {
                                height_buf[i] = sh;
                                alpha_buf[i] = cov;
                                mat_buf[i] = inst.mat_idx.unwrap_or(0);
                                emissive_buf[i] = inst.emissive;
                                tag_buf[i] = inst.shape_tag;
                            } else if sh >= cur_h - 0.002 {
                                if cov > 0.5 {
                                    height_buf[i] = cur_h + (sh - cur_h) * cov;
                                    mat_buf[i] = inst.mat_idx.unwrap_or(0);
                                    emissive_buf[i] = inst.emissive;
                                    tag_buf[i] = inst.shape_tag;
                                } else {
                                    height_buf[i] = cur_h.max(cur_h + (sh - cur_h) * cov);
                                }
                                alpha_buf[i] = cur_a.max(cov);
                            } else if cov > cur_a {
                                alpha_buf[i] = cov;
                                if cur_a < 0.5 {
                                    height_buf[i] = sh;
                                    mat_buf[i] = inst.mat_idx.unwrap_or(0);
                                    emissive_buf[i] = inst.emissive;
                                    tag_buf[i] = inst.shape_tag;
                                }
                            }
                        }
                        ShapeOp::MaxHeight => {
                            if has_smooth_csg && d < sdf_buf[i] {
                                sdf_buf[i] = d;
                            }
                            let cov = if is_pixel_art {
                                if d <= 0.0 { inst.opacity } else { 0.0 }
                            } else if d > aa_width {
                                0.0
                            } else {
                                smoothstep(aa_width, -aa_width, d) * inst.opacity
                            };
                            if cov <= 0.001 {
                                continue;
                            }
                            let inset = (-d).max(0.0);
                            let prof = eval_profile(inset, inst.bevel, inst.profile);
                            let sh = (inst.z_base + inst.height * prof).max(0.005);
                            let cur_a = alpha_buf[i];
                            let cur_h = height_buf[i];
                            if cur_a < 0.01 {
                                height_buf[i] = sh;
                                alpha_buf[i] = cov;
                                mat_buf[i] = inst.mat_idx.unwrap_or(0);
                                emissive_buf[i] = inst.emissive;
                                tag_buf[i] = inst.shape_tag;
                            } else {
                                alpha_buf[i] = cur_a.max(cov);
                                if sh > cur_h {
                                    height_buf[i] = cur_h + (sh - cur_h) * cov;
                                    if cov > 0.5 {
                                        mat_buf[i] = inst.mat_idx.unwrap_or(0);
                                        emissive_buf[i] = inst.emissive;
                                        tag_buf[i] = inst.shape_tag;
                                    }
                                }
                            }
                        }
                        ShapeOp::Subtract => {
                            let cur_a = alpha_buf[i];
                            if cur_a <= 0.001 {
                                continue;
                            }
                            let cov = if is_pixel_art {
                                if d <= 0.0 { inst.opacity } else { 0.0 }
                            } else if d > aa_width {
                                0.0
                            } else {
                                smoothstep(aa_width, -aa_width, d) * inst.opacity
                            };
                            if cov <= 0.001 {
                                continue;
                            }
                            let inset = (-d).max(0.0);
                            let prof = eval_profile(inset, inst.bevel, inst.profile);
                            let cut = inst.height * prof * cov;
                            let new_h = height_buf[i] - cut;
                            if new_h <= 0.003 {
                                height_buf[i] = 0.0;
                                alpha_buf[i] = (cur_a * (1.0 - cov)).max(0.0);
                                emissive_buf[i] = 0.0;
                                if alpha_buf[i] < 0.5 {
                                    tag_buf[i] = 0;
                                }
                                if has_smooth_csg {
                                    sdf_buf[i] = sdf_buf[i].max(-d);
                                }
                            } else {
                                height_buf[i] = new_h;
                                if cov > 0.5 {
                                    if let Some(mid) = inst.mat_idx {
                                        mat_buf[i] = mid;
                                        emissive_buf[i] = inst.emissive;
                                    }
                                }
                            }
                        }
                        ShapeOp::SmoothUnion => {
                            let k = inst.smoothness;
                            let d1 = sdf_buf[i];
                            let d2 = d;
                            let h_mix = clamp01(0.5 + 0.5 * (d2 - d1) / k);
                            let d_union = d2 * (1.0 - h_mix) + d1 * h_mix - k * h_mix * (1.0 - h_mix);
                            sdf_buf[i] = d_union;

                            let cov = if is_pixel_art {
                                if d_union <= 0.0 { inst.opacity } else { 0.0 }
                            } else if d_union > aa_width {
                                0.0
                            } else {
                                smoothstep(aa_width, -aa_width, d_union) * inst.opacity
                            };
                            if cov <= 0.001 {
                                continue;
                            }
                            let inset = (-d_union).max(0.0);
                            let prof = eval_profile(inset, inst.bevel, inst.profile);
                            let sh = (inst.z_base + inst.height * prof).max(0.005);
                            let cur_h = height_buf[i];
                            if alpha_buf[i] < 0.01 {
                                height_buf[i] = sh;
                                alpha_buf[i] = cov;
                                mat_buf[i] = inst.mat_idx.unwrap_or(0);
                                emissive_buf[i] = inst.emissive;
                                tag_buf[i] = inst.shape_tag;
                            } else {
                                // Smooth height blending across organic joint
                                let blended_h = cur_h * h_mix + sh * (1.0 - h_mix);
                                height_buf[i] = blended_h.max(cur_h.min(sh));
                                alpha_buf[i] = alpha_buf[i].max(cov);
                                if h_mix < 0.5 {
                                    mat_buf[i] = inst.mat_idx.unwrap_or(0);
                                    emissive_buf[i] = inst.emissive;
                                }
                            }
                        }
                        ShapeOp::SmoothSubtract => {
                            let k = inst.smoothness;
                            let d1 = sdf_buf[i];
                            if d1 > aa_width + k && alpha_buf[i] <= 0.001 {
                                continue;
                            }
                            let d2 = d;
                            let h_mix = clamp01(0.5 - 0.5 * (d1 + d2) / k);
                            let d_sub = d1 * (1.0 - h_mix) + (-d2) * h_mix + k * h_mix * (1.0 - h_mix);
                            sdf_buf[i] = d_sub;

                            let keep_cov = if is_pixel_art {
                                if d_sub <= 0.0 { 1.0 } else { 0.0 }
                            } else {
                                smoothstep(aa_width, -aa_width, d_sub)
                            };
                            if keep_cov <= 0.001 {
                                height_buf[i] = 0.0;
                                alpha_buf[i] = 0.0;
                                emissive_buf[i] = 0.0;
                                tag_buf[i] = 0;
                            } else if d_sub > d1 + 1e-4 {
                                let inset = (-d_sub).max(0.0);
                                let prof = eval_profile(inset, inst.bevel.max(k * 0.6), inst.profile);
                                height_buf[i] = (height_buf[i] * prof).max(0.005);
                                alpha_buf[i] = alpha_buf[i].min(keep_cov);
                                if let Some(mid) = inst.mat_idx {
                                    if inset < k * 0.4 {
                                        mat_buf[i] = mid;
                                        emissive_buf[i] = inst.emissive;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 1.5 Apply procedural texture height bumps before normal map computation!
    let has_proc_tex = materials.iter().any(|m| m.texture.is_some());
    let mut tex_samples = if has_proc_tex {
        vec![TextureSample::default(); npix]
    } else {
        Vec::new()
    };
    if has_proc_tex {
        for py in 0..h {
            let wy = ((py as f32 + 0.5) * inv_h) - 1.0;
            let row = py * w;
            for px in 0..w {
                let i = row + px;
                if alpha_buf[i] <= 0.002 {
                    continue;
                }
                let mat = &materials[mat_buf[i] as usize];
                if let Some(tex) = mat.texture {
                    let wx = ((px as f32 + 0.5) * inv_w) - 1.0;
                    let ts = sample_procedural_texture(
                        tex,
                        wx,
                        wy,
                        mat.texture_scale,
                        mat.texture_strength,
                        seamless,
                        mat.seed,
                    );
                    height_buf[i] = (height_buf[i] + ts.bump * mat.texture_bump).max(0.005);
                    tex_samples[i] = ts;
                }
            }
        }
    }

    // 2. Compute Normal Map (Sobel) + Edge Curvature + AO + Directional Shadows + Style Shading
    let light_dir = norm3(resolved_spec.light_dir);
    let rim_dir = norm3([0.65, 0.70, 0.42]);
    let view_dir = [0.0f32, 0.0, 1.0];
    let normal_z_scale = 0.48;
    let ambient_str = resolved_spec.ambient.clamp(0.0, 1.5);
    let ao_str = resolved_spec.ao_strength.clamp(0.0, 1.5);
    let shadow_str = resolved_spec.shadow_strength.clamp(0.0, 1.0);
    let cel_bands = resolved_spec.cel_bands.clamp(1, 8) as f32;

    let mut hdr_rgba = vec![[0.0f32; 4]; npix];
    let mut hdr_emissive = vec![[0.0f32; 3]; npix];

    let sample_h = |x: isize, y: isize| -> f32 {
        let cx = if seamless {
            x.rem_euclid(w as isize) as usize
        } else {
            x.clamp(0, w as isize - 1) as usize
        };
        let cy = if seamless {
            y.rem_euclid(h as isize) as usize
        } else {
            y.clamp(0, h as isize - 1) as usize
        };
        height_buf[cy * w + cx]
    };

    let ao_dirs: [[f32; 2]; 8] = [
        [1.0, 0.0],
        [0.7071, 0.7071],
        [0.0, 1.0],
        [-0.7071, 0.7071],
        [-1.0, 0.0],
        [-0.7071, -0.7071],
        [0.0, -1.0],
        [0.7071, -0.7071],
    ];
    let ao_r1 = (1.6 * ssaa as f32).max(1.0);
    let ao_r2 = (4.2 * ssaa as f32).max(2.0);
    let shadow_steps = if is_pixel_art { 8usize } else { 16usize };
    let shadow_step_px = 1.45 * (ssaa as f32);

    for py in 0..h {
        let row = py * w;
        let wy = ((py as f32 + 0.5) * inv_h) - 1.0;
        for px in 0..w {
            let i = row + px;
            let a = alpha_buf[i];
            if a <= 0.002 {
                continue;
            }
            let wx = ((px as f32 + 0.5) * inv_w) - 1.0;
            let hc = height_buf[i];
            let ix = px as isize;
            let iy = py as isize;

            let tl = sample_h(ix - 1, iy - 1);
            let tc = sample_h(ix, iy - 1);
            let tr = sample_h(ix + 1, iy - 1);
            let ml = sample_h(ix - 1, iy);
            let mr = sample_h(ix + 1, iy);
            let bl = sample_h(ix - 1, iy + 1);
            let bc = sample_h(ix, iy + 1);
            let br = sample_h(ix + 1, iy + 1);

            let sobel_x = (tr + 2.0 * mr + br) - (tl + 2.0 * ml + bl);
            let sobel_y = (bl + 2.0 * bc + br) - (tl + 2.0 * tc + tr);
            let dh_dx = (sobel_x * 0.125) / pixel_norm;
            let dh_dy = (sobel_y * 0.125) / pixel_norm;
            let n = norm3([-dh_dx * normal_z_scale, -dh_dy * normal_z_scale, 1.0]);

            let avg_nb = (tl + tc + tr + ml + mr + bl + bc + br) * 0.125;
            let curvature = (hc - avg_nb) / (pixel_norm * 2.5);
            let convexity = clamp01(curvature * 1.15);
            let concavity = clamp01(-curvature * 1.4);

            let my_tag = tag_buf[i];
            let mut seam = 0.0f32;
            if !is_cel && !is_pixel_art {
                if px > 0 && tag_buf[i - 1] != my_tag && tag_buf[i - 1] != 0 {
                    seam += 0.25;
                }
                if px + 1 < w && tag_buf[i + 1] != my_tag && tag_buf[i + 1] != 0 {
                    seam += 0.25;
                }
                if py > 0 && tag_buf[i - w] != my_tag && tag_buf[i - w] != 0 {
                    seam += 0.25;
                }
                if py + 1 < h && tag_buf[i + w] != my_tag && tag_buf[i + w] != 0 {
                    seam += 0.25;
                }
            }

            // Multi-radius AO
            let mut occ = 0.0f32;
            for dir in &ao_dirs {
                let h1 = sample_h(
                    (px as f32 + dir[0] * ao_r1).round() as isize,
                    (py as f32 + dir[1] * ao_r1).round() as isize,
                );
                let h2 = sample_h(
                    (px as f32 + dir[0] * ao_r2).round() as isize,
                    (py as f32 + dir[1] * ao_r2).round() as isize,
                );
                occ += clamp01((h1 - hc) * 5.2) * 0.65;
                occ += clamp01((h2 - hc) * 2.8) * 0.35;
            }
            occ = (occ / 8.0) + concavity * 0.35 + seam * 0.18;
            let ao = clamp01(1.0 - occ * ao_str);

            // Soft directional heightfield shadow
            let mut shadow = 1.0f32;
            if shadow_str > 0.01 && !is_pixel_art {
                let lxy_len = (light_dir[0] * light_dir[0] + light_dir[1] * light_dir[1]).sqrt();
                if lxy_len > 1e-4 {
                    let step_dx = (light_dir[0] / lxy_len) * shadow_step_px;
                    let step_dy = (light_dir[1] / lxy_len) * shadow_step_px;
                    let z_slope = (light_dir[2] / lxy_len) * (shadow_step_px * pixel_norm) * 1.15;
                    let mut max_occl = 0.0f32;
                    for s in 1..=shadow_steps {
                        let sx_f = (px as f32 + step_dx * s as f32).round() as isize;
                        let sy_f = (py as f32 + step_dy * s as f32).round() as isize;
                        if !seamless && (sx_f < 0 || sx_f >= w as isize || sy_f < 0 || sy_f >= h as isize) {
                            break;
                        }
                        let sh = sample_h(sx_f, sy_f);
                        let ray_h = hc + z_slope * (s as f32);
                        if sh > ray_h {
                            let penumbra = (sh - ray_h) / (0.04 + 0.012 * s as f32);
                            let fade = 1.0 - (s as f32) / ((shadow_steps + 2) as f32);
                            max_occl = max_occl.max(clamp01(penumbra) * fade);
                        }
                    }
                    shadow = 1.0 - max_occl * shadow_str;
                }
            }

            let mat = &materials[mat_buf[i] as usize];
            let grain_n = if is_cel || is_pixel_art || seamless {
                0.0
            } else {
                (value_noise(wx * 58.0, wy * 58.0) * 0.65
                    + value_noise(wx * 135.0, wy * 45.0) * 0.35
                    - 0.5)
                    * mat.grain
            };

            let ts = if has_proc_tex {
                tex_samples[i]
            } else {
                TextureSample::default()
            };

            let base_srgb = [
                clamp01((mat.albedo[0] + grain_n * 0.16) * ts.color_mul[0] + ts.color_add[0]),
                clamp01((mat.albedo[1] + grain_n * 0.16) * ts.color_mul[1] + ts.color_add[1]),
                clamp01((mat.albedo[2] + grain_n * 0.16) * ts.color_mul[2] + ts.color_add[2]),
            ];

            let mut col = [0.0f32; 3];

            if is_cel {
                // Stylized Cel-Shaded lighting (2-3 clean bands + crisp glossy specular + subtle rim)
                let albedo = [
                    srgb_to_linear(base_srgb[0]),
                    srgb_to_linear(base_srgb[1]),
                    srgb_to_linear(base_srgb[2]),
                ];
                let ndotl = dot3(n, light_dir).max(0.0);
                let lit_raw = clamp01(ndotl * shadow * (0.72 + 0.28 * ao));
                // Smooth stepped toon ramp with cel_bands discrete steps
                let scaled = lit_raw * cel_bands;
                let band_idx = scaled.floor();
                let band_frac = smoothstep(0.42, 0.58, scaled - band_idx);
                let stepped = ((band_idx + band_frac) / cel_bands).clamp(0.0, 1.0);

                // Warm lit tint vs slightly cooler saturated shadow tint
                let h_vec = norm3([view_dir[0] + light_dir[0], view_dir[1] + light_dir[1], view_dir[2] + light_dir[2]]);
                let ndoth = dot3(n, h_vec).max(0.0);
                let spec_thresh = 0.88 + mat.roughness * 0.10;
                let cel_spec = smoothstep(spec_thresh - 0.025, spec_thresh + 0.015, ndoth)
                    * (1.0 - mat.roughness * 0.72)
                    * shadow;

                let ndotr = dot3(n, rim_dir).max(0.0);
                let ndotv = dot3(n, view_dir).max(0.0);
                let rim = smoothstep(0.55, 0.78, (1.0 - ndotv) * ndotr) * 0.32;

                let shadow_tint = [0.46f32, 0.50, 0.64];
                let lit_tint = [1.28f32, 1.24, 1.16];
                for c in 0..3 {
                    let band_tint = shadow_tint[c] + (lit_tint[c] - shadow_tint[c]) * stepped;
                    col[c] = albedo[c] * band_tint + cel_spec * 0.75 + rim * [0.75, 0.88, 1.0][c];
                }
            } else if is_pixel_art {
                // Clean directional shading in linear space (quantized & Bayer-dithered in post)
                let albedo = [
                    srgb_to_linear(base_srgb[0]),
                    srgb_to_linear(base_srgb[1]),
                    srgb_to_linear(base_srgb[2]),
                ];
                let ndotl = dot3(n, light_dir).max(0.0);
                let h_vec = norm3([view_dir[0] + light_dir[0], view_dir[1] + light_dir[1], view_dir[2] + light_dir[2]]);
                let spec = dot3(n, h_vec).max(0.0).powf(18.0 * (1.1 - mat.roughness)) * (0.4 + 0.6 * mat.metallic);
                let elev = 0.88 + 0.25 * clamp01(hc * 1.4);
                let lit = (ambient_str * 1.15 + ndotl * 0.95) * (0.65 + 0.35 * ao) * elev;
                for c in 0..3 {
                    col[c] = albedo[c] * lit + spec * 0.65;
                }
            } else {
                // Default pbr_25d studio PBR renderer (100% compatible with v0.1.0)
                let mut albedo = [
                    srgb_to_linear(base_srgb[0]),
                    srgb_to_linear(base_srgb[1]),
                    srgb_to_linear(base_srgb[2]),
                ];
                let wear = convexity * mat.edge_wear * 0.55;
                let wear_tint = [0.62f32, 0.65, 0.70];
                for c in 0..3 {
                    albedo[c] = albedo[c] * (1.0 - wear * 0.55) + wear_tint[c] * wear * 0.65;
                }
                let metallic = clamp01(mat.metallic + wear * 0.25);
                let roughness = clamp01(mat.roughness - wear * 0.14 + grain_n * 0.18 + ts.roughness_delta).max(0.06);

                let f0 = [
                    0.04 * (1.0 - metallic) + albedo[0] * metallic,
                    0.04 * (1.0 - metallic) + albedo[1] * metallic,
                    0.04 * (1.0 - metallic) + albedo[2] * metallic,
                ];

                let ndotl = dot3(n, light_dir).max(0.0);
                let key_col = [1.45f32, 1.38, 1.28];
                let diff_k = (1.0 - metallic * 0.78) * ndotl * shadow;
                let spec_key = ggx_specular(n, view_dir, light_dir, roughness, f0);

                let ndotr = dot3(n, rim_dir).max(0.0);
                let rim_col = [0.46f32, 0.64, 0.88];
                let spec_rim = ggx_specular(n, view_dir, rim_dir, (roughness + 0.12).min(1.0), f0);

                let ndotv = dot3(n, view_dir).max(0.0);
                let refl = norm3([
                    2.0 * ndotv * n[0] - view_dir[0],
                    2.0 * ndotv * n[1] - view_dir[1],
                    2.0 * ndotv * n[2] - view_dir[2],
                ]);
                let env_col = sample_studio_env(refl, roughness);
                let fresnel = (1.0 - ndotv).powi(4);
                let env_strength = (0.28 + 0.72 * metallic) * (1.0 - roughness * 0.55) * (0.45 + 0.55 * ao);

                let elev_lift = 0.90 + 0.22 * clamp01(hc * 1.4);

                for c in 0..3 {
                    let key_diffuse = albedo[c] * diff_k * key_col[c];
                    let key_spec = spec_key[c] * key_col[c] * shadow;
                    let rim_diffuse = albedo[c] * (1.0 - metallic * 0.7) * ndotr * rim_col[c] * 0.45;
                    let rim_spec = spec_rim[c] * rim_col[c] * 0.85;
                    let env_refl = env_col[c] * (f0[c] + (1.0 - f0[c]) * fresnel * 0.45) * env_strength;
                    let amb = albedo[c] * ambient_str * ao * [0.85, 0.92, 1.05][c];
                    col[c] = (key_diffuse + key_spec + rim_diffuse + rim_spec + env_refl + amb) * elev_lift;
                }
            }

            // Emissive contribution
            let em_int = emissive_buf[i];
            if em_int > 0.001 {
                let ec = [
                    srgb_to_linear(mat.emissive_color[0]) * em_int * 1.35,
                    srgb_to_linear(mat.emissive_color[1]) * em_int * 1.35,
                    srgb_to_linear(mat.emissive_color[2]) * em_int * 1.35,
                ];
                col[0] += ec[0];
                col[1] += ec[1];
                col[2] += ec[2];
                hdr_emissive[i] = [ec[0] * a, ec[1] * a, ec[2] * a];
            }

            hdr_rgba[i] = [col[0] * a, col[1] * a, col[2] * a, a];
        }
    }

    // 3. Silhouette outline
    if is_pixel_art {
        // Crisp 1px 4-neighbor pixel-art outline with ZERO semi-transparency
        if resolved_spec.outline_px > 0.0 {
            let oc_srgb = resolved_spec.outline_color.to_rgb()?;
            let oc_lin = [
                srgb_to_linear(oc_srgb[0]),
                srgb_to_linear(oc_srgb[1]),
                srgb_to_linear(oc_srgb[2]),
            ];
            let mut outline_mask = vec![false; npix];
            for py in 0..h {
                for px in 0..w {
                    let i = py * w + px;
                    if alpha_buf[i] >= 0.5 {
                        continue;
                    }
                    let touch = (px > 0 && alpha_buf[i - 1] >= 0.5)
                        || (px + 1 < w && alpha_buf[i + 1] >= 0.5)
                        || (py > 0 && alpha_buf[i - w] >= 0.5)
                        || (py + 1 < h && alpha_buf[i + w] >= 0.5);
                    if touch {
                        outline_mask[i] = true;
                    }
                }
            }
            for i in 0..npix {
                if outline_mask[i] {
                    hdr_rgba[i] = [oc_lin[0], oc_lin[1], oc_lin[2], 1.0];
                }
            }
        }
    } else if !seamless {
        let outline_px_ss = (resolved_spec.outline_px.max(0.0)) * (ssaa as f32);
        if outline_px_ss > 0.25 {
            let oc_srgb = resolved_spec.outline_color.to_rgb()?;
            let oc_lin = [
                srgb_to_linear(oc_srgb[0]),
                srgb_to_linear(oc_srgb[1]),
                srgb_to_linear(oc_srgb[2]),
            ];
            let r_ceil = (outline_px_ss + 1.0).ceil() as isize;
            let mut offsets: Vec<(isize, isize, f32)> = Vec::new();
            for dy in -r_ceil..=r_ceil {
                for dx in -r_ceil..=r_ceil {
                    let dist = ((dx * dx + dy * dy) as f32).sqrt();
                    if dist <= outline_px_ss + 1.0 {
                        offsets.push((dx, dy, dist));
                    }
                }
            }

            let mut outline_alpha = vec![0.0f32; npix];
            for py in 0..h {
                let row = py * w;
                for px in 0..w {
                    let i = row + px;
                    if alpha_buf[i] >= 0.995 {
                        continue;
                    }
                    let mut best_a = 0.0f32;
                    for &(dx, dy, dist) in &offsets {
                        let sx = px as isize + dx;
                        let sy = py as isize + dy;
                        if sx < 0 || sx >= w as isize || sy < 0 || sy >= h as isize {
                            continue;
                        }
                        let nb_a = alpha_buf[(sy as usize) * w + (sx as usize)];
                        if nb_a > 0.01 {
                            let cov = smoothstep(outline_px_ss + 0.8, outline_px_ss - 0.6, dist) * nb_a;
                            if cov > best_a {
                                best_a = cov;
                                if best_a >= 0.999 {
                                    break;
                                }
                            }
                        }
                    }
                    outline_alpha[i] = best_a;
                }
            }

            for i in 0..npix {
                let oa = outline_alpha[i];
                if oa <= 0.001 {
                    continue;
                }
                let fg = hdr_rgba[i];
                let inv_fa = 1.0 - fg[3];
                hdr_rgba[i] = [
                    fg[0] + oc_lin[0] * oa * inv_fa,
                    fg[1] + oc_lin[1] * oa * inv_fa,
                    fg[2] + oc_lin[2] * oa * inv_fa,
                    fg[3] + oa * inv_fa,
                ];
            }
        }
    }

    // 4. Box downsample to output resolution
    let out_npix = out_w * out_h;
    let mut out_hdr = vec![[0.0f32; 4]; out_npix];
    let mut out_em = vec![[0.0f32; 3]; out_npix];
    let inv_area = 1.0 / ((ssaa * ssaa) as f32);

    for oy in 0..out_h {
        for ox in 0..out_w {
            let mut acc = [0.0f32; 4];
            let mut em_acc = [0.0f32; 3];
            for sy in 0..ssaa {
                let row = (oy * ssaa + sy) * w + ox * ssaa;
                for sx in 0..ssaa {
                    let p = hdr_rgba[row + sx];
                    acc[0] += p[0];
                    acc[1] += p[1];
                    acc[2] += p[2];
                    acc[3] += p[3];
                    let e = hdr_emissive[row + sx];
                    em_acc[0] += e[0];
                    em_acc[1] += e[1];
                    em_acc[2] += e[2];
                }
            }
            let oi = oy * out_w + ox;
            out_hdr[oi] = [
                acc[0] * inv_area,
                acc[1] * inv_area,
                acc[2] * inv_area,
                acc[3] * inv_area,
            ];
            out_em[oi] = [
                em_acc[0] * inv_area,
                em_acc[1] * inv_area,
                em_acc[2] * inv_area,
            ];
        }
    }

    // 5. Two-tier 2D Gaussian Bloom (skipped in pixel_art to keep crisp 1-bit alpha)
    let bloom_str = if is_pixel_art {
        0.0
    } else {
        resolved_spec.bloom_strength.max(0.0)
    };
    let has_emissive = out_em.iter().any(|e| e[0] + e[1] + e[2] > 0.01);
    if bloom_str > 0.01 && has_emissive {
        let r_wide = resolved_spec.bloom_radius.clamp(1.0, 24.0).round() as usize;
        let r_tight = (r_wide / 2).max(1);
        let blur_tight = gaussian_blur_separable(&out_em, out_w, out_h, r_tight, seamless);
        let blur_wide = gaussian_blur_separable(&out_em, out_w, out_h, r_wide, seamless);

        for i in 0..out_npix {
            let bx = (blur_tight[i][0] * 0.65 + blur_wide[i][0] * 0.55) * bloom_str;
            let by = (blur_tight[i][1] * 0.65 + blur_wide[i][1] * 0.55) * bloom_str;
            let bz = (blur_tight[i][2] * 0.65 + blur_wide[i][2] * 0.55) * bloom_str;
            let b_energy = bx.max(by).max(bz);
            if b_energy < 0.012 {
                continue;
            }
            out_hdr[i][0] += bx;
            out_hdr[i][1] += by;
            out_hdr[i][2] += bz;
            let glow_alpha = clamp01((b_energy - 0.012) * 1.35);
            out_hdr[i][3] = out_hdr[i][3].max(glow_alpha).min(1.0);
        }
    }

    // Resolve optional palette for pixel_art
    let resolved_palette: Option<Vec<[f32; 3]>> = if let Some(pal) = &resolved_spec.palette {
        let mut v = Vec::with_capacity(pal.len());
        for c in pal {
            v.push(c.to_rgb()?);
        }
        Some(v)
    } else {
        None
    };
    let dither_str = resolved_spec.dither_strength.clamp(0.0, 1.0);
    let outline_rgb_pa = if is_pixel_art {
        Some(resolved_spec.outline_color.to_rgb()?)
    } else {
        None
    };

    // 6. Tone-map, linear -> sRGB, plus pixel_art Bayer 4x4 dithering + palette quantization
    let mut img = RgbaImage::new(out_w as u32, out_h as u32);
    for oy in 0..out_h {
        for ox in 0..out_w {
            let p = out_hdr[oy * out_w + ox];
            let a = clamp01(p[3]);
            if is_pixel_art {
                if a < 0.5 {
                    img.set_pixel(ox as u32, oy as u32, [0, 0, 0, 0]);
                } else {
                    let mut rgb = [
                        linear_to_srgb(aces_tonemap(p[0] / a)),
                        linear_to_srgb(aces_tonemap(p[1] / a)),
                        linear_to_srgb(aces_tonemap(p[2] / a)),
                    ];
                    // Don't dither the crisp outline pixel itself
                    let is_outline_px = alpha_buf[oy * out_w + ox] < 0.5;
                    if is_outline_px {
                        if let Some(oc) = outline_rgb_pa {
                            rgb = oc;
                        }
                    } else {
                        let bayer = BAYER_4X4[oy & 3][ox & 3] - 0.5;
                        let spread = if resolved_palette.is_some() {
                            0.18 * dither_str
                        } else {
                            0.10 * dither_str
                        };
                        rgb = [
                            clamp01(rgb[0] + bayer * spread),
                            clamp01(rgb[1] + bayer * spread),
                            clamp01(rgb[2] + bayer * spread),
                        ];
                        if let Some(pal) = &resolved_palette {
                            rgb = quantize_to_palette(rgb, pal);
                        } else {
                            // Clean 10-step retro channel quantization
                            let steps = 9.0;
                            rgb = [
                                (rgb[0] * steps).round() / steps,
                                (rgb[1] * steps).round() / steps,
                                (rgb[2] * steps).round() / steps,
                            ];
                        }
                    }
                    img.set_pixel(
                        ox as u32,
                        oy as u32,
                        [
                            (rgb[0] * 255.0 + 0.5) as u8,
                            (rgb[1] * 255.0 + 0.5) as u8,
                            (rgb[2] * 255.0 + 0.5) as u8,
                            255,
                        ],
                    );
                }
            } else if a <= 0.004 {
                img.set_pixel(ox as u32, oy as u32, [0, 0, 0, 0]);
            } else {
                let r = linear_to_srgb(aces_tonemap(p[0] / a));
                let g = linear_to_srgb(aces_tonemap(p[1] / a));
                let b = linear_to_srgb(aces_tonemap(p[2] / a));
                img.set_pixel(
                    ox as u32,
                    oy as u32,
                    [
                        (r * 255.0 + 0.5) as u8,
                        (g * 255.0 + 0.5) as u8,
                        (b * 255.0 + 0.5) as u8,
                        (a * 255.0 + 0.5) as u8,
                    ],
                );
            }
        }
    }

    if let Some(ps) = resolved_spec.pixel_size {
        if ps > 1 {
            img = pixelate_image(&img, ps);
        }
    }

    Ok(img)
}

// ============================================================================
// True 2:1 Isometric 3D Prism Ray-Extrusion Renderer
// ============================================================================

fn render_isometric(
    spec: &SpriteSpec,
    materials: &[ResolvedMaterial],
    instances: &[ShapeInstance],
) -> Result<RgbaImage, String> {
    let out_w = spec.width.max(1) as usize;
    let out_h = spec.height.max(1) as usize;
    let ssaa = spec.ssaa.clamp(1, 8) as usize;
    let w = out_w * ssaa;
    let h = out_h * ssaa;
    let npix = w * h;

    // Exact 2:1 isometric projection:
    // sx = (u - v) * iso_x
    // sy = (u + v) * iso_y - z * iso_z + y_off
    // where iso_x = 0.62, iso_y = 0.31 (2:1!), iso_z = 0.62
    // Constant-ray along depth s >= 0: (u(s), v(s), z(s)) = (u0 - s, v0 - s, z0 - s)
    let iso_x = 0.72f32;
    let iso_y = 0.36f32;
    let iso_z = 0.72f32;
    let y_off = spec.iso_y_offset;

    let inv_w = 2.0 / (w as f32);
    let inv_h = 2.0 / (h as f32);

    // Isometric light: bright overhead (+z), sunlit left-front (+v), shaded right-front (+u)
    let light_iso = norm3([-0.32, 0.62, 0.92]);
    let rim_iso = norm3([0.65, -0.45, 0.35]);
    let view_iso = norm3([1.0, 1.0, 1.0]);
    let ambient_str = spec.ambient.clamp(0.0, 1.5);

    let mut hdr_rgba = vec![[0.0f32; 4]; npix];
    let mut hdr_emissive = vec![[0.0f32; 3]; npix];
    let mut alpha_buf = vec![0.0f32; npix];
    // Depth key: larger (u + v + z) is closer to isometric camera at (+inf, +inf, +inf)
    let mut depth_buf = vec![-1e9f32; npix];

    for py in 0..h {
        let sy = ((py as f32 + 0.5) * inv_h) - 1.0 - y_off;
        let row = py * w;
        for px in 0..w {
            let sx = ((px as f32 + 0.5) * inv_w) - 1.0;
            let i = row + px;

            let mut best_depth = depth_buf[i];
            let mut hit_info: Option<([f32; 3], [f32; 3], u16, f32, f32)> = None;

            for inst in instances {
                if inst.opacity <= 0.001 || matches!(inst.op, ShapeOp::Subtract | ShapeOp::SmoothSubtract) {
                    continue;
                }
                let z0 = inst.z_base;
                let z1 = inst.z_base + inst.height.max(0.005);

                // Quick screen-space bounding check
                let u_minus_v = sx / iso_x;
                let u_plus_v_top = (sy + z1 * iso_z) / iso_y;
                let u_top = 0.5 * (u_plus_v_top + u_minus_v);
                let v_top = 0.5 * (u_plus_v_top - u_minus_v);

                let d_top = inst.eval_world(u_top, v_top);
                if d_top <= 0.0 {
                    // Hit top face at (u_top, v_top, z1)
                    let cam_depth = u_top + v_top + z1;
                    if cam_depth > best_depth {
                        best_depth = cam_depth;
                        // Subtle top bevel normal near rim
                        let mut n = [0.0f32, 0.0, 1.0];
                        if inst.bevel > 1e-4 && -d_top < inst.bevel {
                            let eps = 0.004;
                            let gx = inst.eval_world(u_top + eps, v_top) - inst.eval_world(u_top - eps, v_top);
                            let gy = inst.eval_world(u_top, v_top + eps) - inst.eval_world(u_top, v_top - eps);
                            let gl = (gx * gx + gy * gy).sqrt().max(1e-6);
                            let tilt = (1.0 - (-d_top / inst.bevel).clamp(0.0, 1.0)) * 0.55;
                            n = norm3([(gx / gl) * tilt, (gy / gl) * tilt, 1.0]);
                        }
                        hit_info = Some((
                            [u_top, v_top, z1],
                            n,
                            inst.mat_idx.unwrap_or(0),
                            inst.emissive,
                            inst.opacity,
                        ));
                    }
                    continue;
                }

                // Sphere-trace down the isometric ray (u = u_top - s, v = v_top - s, z = z1 - s)
                let max_s = (z1 - z0).max(0.0);
                if max_s <= 1e-4 {
                    continue;
                }
                // Early reject: closest point on ray to shape center
                let rel_u = u_top - inst.pos[0];
                let rel_v = v_top - inst.pos[1];
                let perp = (rel_u - rel_v).abs() * 0.7071;
                if perp > inst.bound_r + 0.04 {
                    continue;
                }

                let mut s = (d_top * 0.68).max(0.002);
                for _ in 0..36 {
                    if s > max_s {
                        break;
                    }
                    let u = u_top - s;
                    let v = v_top - s;
                    let d = inst.eval_world(u, v);
                    if d <= 0.0015 {
                        let z = z1 - s;
                        let cam_depth = u + v + z;
                        if cam_depth > best_depth {
                            best_depth = cam_depth;
                            let eps = 0.004;
                            let gx = inst.eval_world(u + eps, v) - inst.eval_world(u - eps, v);
                            let gy = inst.eval_world(u, v + eps) - inst.eval_world(u, v - eps);
                            let n = norm3([gx, gy, 0.08]);
                            hit_info = Some((
                                [u, v, z],
                                n,
                                inst.mat_idx.unwrap_or(0),
                                inst.emissive,
                                inst.opacity,
                            ));
                        }
                        break;
                    }
                    s += (d * 0.68).max(0.004);
                }
            }

            if let Some((pos3, n, mat_id, em_int, op)) = hit_info {
                depth_buf[i] = best_depth;
                alpha_buf[i] = op;
                let mat = &materials[mat_id as usize];

                // Triplanar-style UV mapping for procedural textures on top and side faces
                let (tu, tv) = if n[2] > 0.65 {
                    (pos3[0], pos3[1])
                } else if n[0].abs() > n[1].abs() {
                    (pos3[1], pos3[2] * 1.4)
                } else {
                    (pos3[0], pos3[2] * 1.4)
                };
                let ts = if let Some(tex) = mat.texture {
                    sample_procedural_texture(
                        tex,
                        tu,
                        tv,
                        mat.texture_scale,
                        mat.texture_strength,
                        false,
                        mat.seed,
                    )
                } else {
                    TextureSample::default()
                };

                let albedo = [
                    srgb_to_linear(clamp01(mat.albedo[0] * ts.color_mul[0] + ts.color_add[0])),
                    srgb_to_linear(clamp01(mat.albedo[1] * ts.color_mul[1] + ts.color_add[1])),
                    srgb_to_linear(clamp01(mat.albedo[2] * ts.color_mul[2] + ts.color_add[2])),
                ];
                let f0 = [
                    0.04 * (1.0 - mat.metallic) + albedo[0] * mat.metallic,
                    0.04 * (1.0 - mat.metallic) + albedo[1] * mat.metallic,
                    0.04 * (1.0 - mat.metallic) + albedo[2] * mat.metallic,
                ];
                let ndotl = dot3(n, light_iso).max(0.0);
                let ndotr = dot3(n, rim_iso).max(0.0);
                let spec = ggx_specular(n, view_iso, light_iso, mat.roughness.max(0.08), f0);

                // Clear 3-plane isometric value separation (top bright, left mid, right cool shadow)
                let face_tint = if n[2] > 0.7 {
                    [1.15, 1.13, 1.08]
                } else if n[1] > n[0] {
                    [0.92, 0.90, 0.92]
                } else {
                    [0.64, 0.68, 0.78]
                };
                // Ground contact AO near z = 0
                let ground_ao = 0.78 + 0.22 * smoothstep(0.0, 0.22, pos3[2]);

                let mut col = [0.0f32; 3];
                for c in 0..3 {
                    let diff = albedo[c] * (ambient_str * 0.95 + ndotl * 1.15) * face_tint[c];
                    let rim_c = albedo[c] * ndotr * [0.22, 0.30, 0.42][c];
                    col[c] = (diff + spec[c] * 1.15 + rim_c) * ground_ao;
                }
                if em_int > 0.001 {
                    let ec = [
                        srgb_to_linear(mat.emissive_color[0]) * em_int * 1.35,
                        srgb_to_linear(mat.emissive_color[1]) * em_int * 1.35,
                        srgb_to_linear(mat.emissive_color[2]) * em_int * 1.35,
                    ];
                    col[0] += ec[0];
                    col[1] += ec[1];
                    col[2] += ec[2];
                    hdr_emissive[i] = [ec[0] * op, ec[1] * op, ec[2] * op];
                }
                hdr_rgba[i] = [col[0] * op, col[1] * op, col[2] * op, op];
            }
        }
    }

    // Silhouette outline at SSAA
    let outline_px_ss = (spec.outline_px.max(0.0)) * (ssaa as f32);
    if outline_px_ss > 0.25 {
        let oc_srgb = spec.outline_color.to_rgb()?;
        let oc_lin = [
            srgb_to_linear(oc_srgb[0]),
            srgb_to_linear(oc_srgb[1]),
            srgb_to_linear(oc_srgb[2]),
        ];
        let r_ceil = (outline_px_ss + 1.0).ceil() as isize;
        let mut offsets: Vec<(isize, isize, f32)> = Vec::new();
        for dy in -r_ceil..=r_ceil {
            for dx in -r_ceil..=r_ceil {
                let dist = ((dx * dx + dy * dy) as f32).sqrt();
                if dist <= outline_px_ss + 1.0 {
                    offsets.push((dx, dy, dist));
                }
            }
        }
        let mut outline_alpha = vec![0.0f32; npix];
        for py in 0..h {
            let row = py * w;
            for px in 0..w {
                let i = row + px;
                if alpha_buf[i] >= 0.995 {
                    continue;
                }
                let mut best_a = 0.0f32;
                for &(dx, dy, dist) in &offsets {
                    let sx = px as isize + dx;
                    let sy = py as isize + dy;
                    if sx < 0 || sx >= w as isize || sy < 0 || sy >= h as isize {
                        continue;
                    }
                    let nb_a = alpha_buf[(sy as usize) * w + (sx as usize)];
                    if nb_a > 0.01 {
                        let cov = smoothstep(outline_px_ss + 0.8, outline_px_ss - 0.6, dist) * nb_a;
                        if cov > best_a {
                            best_a = cov;
                            if best_a >= 0.999 {
                                break;
                            }
                        }
                    }
                }
                outline_alpha[i] = best_a;
            }
        }
        for i in 0..npix {
            let oa = outline_alpha[i];
            if oa <= 0.001 {
                continue;
            }
            let fg = hdr_rgba[i];
            let inv_fa = 1.0 - fg[3];
            hdr_rgba[i] = [
                fg[0] + oc_lin[0] * oa * inv_fa,
                fg[1] + oc_lin[1] * oa * inv_fa,
                fg[2] + oc_lin[2] * oa * inv_fa,
                fg[3] + oa * inv_fa,
            ];
        }
    }

    // Box downsample + optional bloom + ACES sRGB
    let out_npix = out_w * out_h;
    let mut out_hdr = vec![[0.0f32; 4]; out_npix];
    let mut out_em = vec![[0.0f32; 3]; out_npix];
    let inv_area = 1.0 / ((ssaa * ssaa) as f32);
    for oy in 0..out_h {
        for ox in 0..out_w {
            let mut acc = [0.0f32; 4];
            let mut em_acc = [0.0f32; 3];
            for sy in 0..ssaa {
                let row = (oy * ssaa + sy) * w + ox * ssaa;
                for sx in 0..ssaa {
                    let p = hdr_rgba[row + sx];
                    acc[0] += p[0];
                    acc[1] += p[1];
                    acc[2] += p[2];
                    acc[3] += p[3];
                    let e = hdr_emissive[row + sx];
                    em_acc[0] += e[0];
                    em_acc[1] += e[1];
                    em_acc[2] += e[2];
                }
            }
            let oi = oy * out_w + ox;
            out_hdr[oi] = [
                acc[0] * inv_area,
                acc[1] * inv_area,
                acc[2] * inv_area,
                acc[3] * inv_area,
            ];
            out_em[oi] = [
                em_acc[0] * inv_area,
                em_acc[1] * inv_area,
                em_acc[2] * inv_area,
            ];
        }
    }

    if spec.bloom_strength > 0.01 && out_em.iter().any(|e| e[0] + e[1] + e[2] > 0.01) {
        let r_wide = spec.bloom_radius.clamp(1.0, 24.0).round() as usize;
        let r_tight = (r_wide / 2).max(1);
        let blur_tight = gaussian_blur_separable(&out_em, out_w, out_h, r_tight, false);
        let blur_wide = gaussian_blur_separable(&out_em, out_w, out_h, r_wide, false);
        for i in 0..out_npix {
            let bx = (blur_tight[i][0] * 0.65 + blur_wide[i][0] * 0.55) * spec.bloom_strength;
            let by = (blur_tight[i][1] * 0.65 + blur_wide[i][1] * 0.55) * spec.bloom_strength;
            let bz = (blur_tight[i][2] * 0.65 + blur_wide[i][2] * 0.55) * spec.bloom_strength;
            let b_energy = bx.max(by).max(bz);
            if b_energy > 0.012 {
                out_hdr[i][0] += bx;
                out_hdr[i][1] += by;
                out_hdr[i][2] += bz;
                out_hdr[i][3] = out_hdr[i][3].max(clamp01((b_energy - 0.012) * 1.35)).min(1.0);
            }
        }
    }

    let mut img = RgbaImage::new(out_w as u32, out_h as u32);
    for oy in 0..out_h {
        for ox in 0..out_w {
            let p = out_hdr[oy * out_w + ox];
            let a = clamp01(p[3]);
            if a <= 0.004 {
                img.set_pixel(ox as u32, oy as u32, [0, 0, 0, 0]);
            } else {
                let r = linear_to_srgb(aces_tonemap(p[0] / a));
                let g = linear_to_srgb(aces_tonemap(p[1] / a));
                let b = linear_to_srgb(aces_tonemap(p[2] / a));
                img.set_pixel(
                    ox as u32,
                    oy as u32,
                    [
                        (r * 255.0 + 0.5) as u8,
                        (g * 255.0 + 0.5) as u8,
                        (b * 255.0 + 0.5) as u8,
                        (a * 255.0 + 0.5) as u8,
                    ],
                );
            }
        }
    }
    Ok(img)
}

fn pixelate_image(src: &RgbaImage, block: u32) -> RgbaImage {
    let mut dst = RgbaImage::new(src.width, src.height);
    let b = block.max(1);
    let mut y = 0;
    while y < src.height {
        let mut x = 0;
        while x < src.width {
            let mut r = 0u32;
            let mut g = 0u32;
            let mut bl = 0u32;
            let mut a = 0u32;
            let mut cnt = 0u32;
            for by in y..(y + b).min(src.height) {
                for bx in x..(x + b).min(src.width) {
                    let p = src.get_pixel(bx, by);
                    let pa = p[3] as u32;
                    r += p[0] as u32 * pa;
                    g += p[1] as u32 * pa;
                    bl += p[2] as u32 * pa;
                    a += pa;
                    cnt += 1;
                }
            }
            let avg_a = a / cnt.max(1);
            let out_px = if avg_a < 110 {
                [0, 0, 0, 0]
            } else {
                let denom = a.max(1);
                [(r / denom) as u8, (g / denom) as u8, (bl / denom) as u8, 255]
            };
            for by in y..(y + b).min(src.height) {
                for bx in x..(x + b).min(src.width) {
                    dst.set_pixel(bx, by, out_px);
                }
            }
            x += b;
        }
        y += b;
    }
    dst
}

pub fn upscale_nearest(src: &RgbaImage, factor: u32) -> RgbaImage {
    let f = factor.max(1);
    if f == 1 {
        return src.clone();
    }
    let mut dst = RgbaImage::new(src.width * f, src.height * f);
    for y in 0..src.height {
        for x in 0..src.width {
            let px = src.get_pixel(x, y);
            for dy in 0..f {
                for dx in 0..f {
                    dst.set_pixel(x * f + dx, y * f + dy, px);
                }
            }
        }
    }
    dst
}

pub fn tile_image_2x2(src: &RgbaImage) -> RgbaImage {
    let mut dst = RgbaImage::new(src.width * 2, src.height * 2);
    for ty in 0..2 {
        for tx in 0..2 {
            for y in 0..src.height {
                for x in 0..src.width {
                    dst.set_pixel(tx * src.width + x, ty * src.height + y, src.get_pixel(x, y));
                }
            }
        }
    }
    dst
}

// ============================================================================
// Contact Sheet Composer with Tiny Zero-Dep 5x7 Pixel Font
// ============================================================================

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x0E, 0x10, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x01, 0x0E],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1F],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '@' => [0x0E, 0x11, 0x17, 0x15, 0x17, 0x10, 0x0E],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        _ => [0x00; 7],
    }
}

pub fn draw_text(img: &mut RgbaImage, text: &str, x0: u32, y0: u32, color: [u8; 4]) {
    let mut cx = x0;
    for ch in text.chars() {
        let g = glyph_5x7(ch);
        for (ry, &bits) in g.iter().enumerate() {
            for rx in 0..5u32 {
                if (bits >> (4 - rx)) & 1 != 0 {
                    img.set_pixel(cx + rx, y0 + ry as u32, color);
                }
            }
        }
        cx += 6;
    }
}

pub fn compose_contact_sheet(
    tiles: &[(String, RgbaImage)],
    columns: Option<u32>,
    padding: u32,
    bg_rgb: [f32; 3],
    title: Option<&str>,
) -> Result<RgbaImage, String> {
    if tiles.is_empty() {
        return Err("Contact sheet has no sprites to render".to_string());
    }
    let min_w = tiles.iter().map(|(_, i)| i.width).min().unwrap_or(128).max(1);
    let has_wide_strip = tiles.iter().any(|(_, i)| i.width > min_w * 2);

    let pad = padding.max(8);
    let card_pad = 10u32;
    let label_h = 18u32;
    let header_h = if title.is_some() { 24u32 } else { 0u32 };

    let bg = [
        (bg_rgb[0] * 255.0 + 0.5) as u8,
        (bg_rgb[1] * 255.0 + 0.5) as u8,
        (bg_rgb[2] * 255.0 + 0.5) as u8,
        255,
    ];
    let card_bg = [
        bg[0].saturating_add(7),
        bg[1].saturating_add(9),
        bg[2].saturating_add(12),
        255,
    ];
    let border = [38, 49, 66, 255];
    let label_col = [166, 184, 206, 255];
    let title_col = [216, 228, 242, 255];

    if !has_wide_strip {
        let cell_w = tiles.iter().map(|(_, i)| i.width).max().unwrap_or(128);
        let cell_h = tiles.iter().map(|(_, i)| i.height).max().unwrap_or(128);
        let count = tiles.len() as u32;
        let cols = columns
            .unwrap_or_else(|| {
                if count <= 4 {
                    count
                } else {
                    (count as f32).sqrt().ceil() as u32
                }
            })
            .max(1);
        let rows = count.div_ceil(cols);

        let card_w = cell_w + card_pad * 2;
        let card_h = cell_h + card_pad * 2 + label_h;
        let sheet_w = pad + cols * (card_w + pad);
        let sheet_h = pad + header_h + rows * (card_h + pad);
        let mut sheet = RgbaImage::filled(sheet_w, sheet_h, bg);

        if let Some(t) = title {
            draw_text(&mut sheet, t, pad, pad, title_col);
        }

        for (idx, (label, img)) in tiles.iter().enumerate() {
            let col = (idx as u32) % cols;
            let row = (idx as u32) / cols;
            let cx = pad + col * (card_w + pad);
            let cy = pad + header_h + row * (card_h + pad);
            draw_card(
                &mut sheet, cx, cy, card_w, card_h, cell_w, cell_h, card_pad, card_bg, border,
                label_col, label, img,
            );
        }
        return Ok(sheet);
    }

    // Mixed layout: normal square tiles in a grid + wide animation strips as full-width rows
    let normal_w = tiles
        .iter()
        .filter(|(_, i)| i.width <= min_w * 2)
        .map(|(_, i)| i.width)
        .max()
        .unwrap_or(128);
    let normal_h = tiles
        .iter()
        .filter(|(_, i)| i.width <= min_w * 2)
        .map(|(_, i)| i.height)
        .max()
        .unwrap_or(128);
    let cols = columns.unwrap_or(3).max(1);
    let normal_card_w = normal_w + card_pad * 2;
    let normal_card_h = normal_h + card_pad * 2 + label_h;
    let grid_total_w = pad + cols * (normal_card_w + pad);
    let max_strip_w = tiles
        .iter()
        .map(|(_, i)| i.width + card_pad * 2 + pad * 2)
        .max()
        .unwrap_or(grid_total_w);
    let sheet_w = grid_total_w.max(max_strip_w);

    // Pre-compute row layout
    enum RowEntry<'a> {
        Grid(Vec<&'a (String, RgbaImage)>),
        Wide(&'a (String, RgbaImage)),
    }
    let mut rows_layout: Vec<RowEntry> = Vec::new();
    let mut cur_grid: Vec<&(String, RgbaImage)> = Vec::new();
    for tile in tiles {
        if tile.1.width > min_w * 2 {
            if !cur_grid.is_empty() {
                rows_layout.push(RowEntry::Grid(std::mem::take(&mut cur_grid)));
            }
            rows_layout.push(RowEntry::Wide(tile));
        } else {
            cur_grid.push(tile);
            if cur_grid.len() as u32 == cols {
                rows_layout.push(RowEntry::Grid(std::mem::take(&mut cur_grid)));
            }
        }
    }
    if !cur_grid.is_empty() {
        rows_layout.push(RowEntry::Grid(cur_grid));
    }

    let mut sheet_h = pad + header_h;
    for r in &rows_layout {
        match r {
            RowEntry::Grid(_) => sheet_h += normal_card_h + pad,
            RowEntry::Wide((_, img)) => sheet_h += img.height + card_pad * 2 + label_h + pad,
        }
    }

    let mut sheet = RgbaImage::filled(sheet_w, sheet_h, bg);
    if let Some(t) = title {
        draw_text(&mut sheet, t, pad, pad, title_col);
    }

    let mut cur_y = pad + header_h;
    for r in rows_layout {
        match r {
            RowEntry::Grid(items) => {
                let row_w = items.len() as u32 * normal_card_w + (items.len() as u32).saturating_sub(1) * pad;
                let start_x = (sheet_w.saturating_sub(row_w)) / 2;
                for (ci, (label, img)) in items.iter().enumerate() {
                    let cx = start_x + (ci as u32) * (normal_card_w + pad);
                    draw_card(
                        &mut sheet, cx, cur_y, normal_card_w, normal_card_h, normal_w, normal_h,
                        card_pad, card_bg, border, label_col, label, img,
                    );
                }
                cur_y += normal_card_h + pad;
            }
            RowEntry::Wide((label, img)) => {
                let cw = sheet_w - pad * 2;
                let ch = img.height + card_pad * 2 + label_h;
                draw_card(
                    &mut sheet, pad, cur_y, cw, ch, cw - card_pad * 2, img.height,
                    card_pad, card_bg, border, label_col, label, img,
                );
                cur_y += ch + pad;
            }
        }
    }

    Ok(sheet)
}

#[allow(clippy::too_many_arguments)]
fn draw_card(
    sheet: &mut RgbaImage,
    cx: u32,
    cy: u32,
    card_w: u32,
    card_h: u32,
    cell_w: u32,
    cell_h: u32,
    card_pad: u32,
    card_bg: [u8; 4],
    border: [u8; 4],
    label_col: [u8; 4],
    label: &str,
    img: &RgbaImage,
) {
    for y in cy..(cy + card_h) {
        for x in cx..(cx + card_w) {
            let is_border = x == cx || x == cx + card_w - 1 || y == cy || y == cy + card_h - 1;
            sheet.set_pixel(x, y, if is_border { border } else { card_bg });
        }
    }

    let mid_x = cx + card_w / 2;
    let mid_y = cy + card_pad + cell_h / 2;
    let guide = [26, 34, 46, 255];
    for x in (cx + 4)..(cx + card_w - 4) {
        if x % 4 == 0 {
            sheet.set_pixel(x, mid_y, guide);
        }
    }
    for y in (cy + 4)..(cy + card_pad + cell_h - 4) {
        if y % 4 == 0 {
            sheet.set_pixel(mid_x, y, guide);
        }
    }

    let ox = cx + card_pad + (cell_w.saturating_sub(img.width)) / 2;
    let oy = cy + card_pad + (cell_h.saturating_sub(img.height)) / 2;
    for sy in 0..img.height {
        for sx in 0..img.width {
            let px = img.get_pixel(sx, sy);
            if px[3] > 0 {
                sheet.blend_pixel(ox + sx, oy + sy, px);
            }
        }
    }

    let max_chars = ((card_w.saturating_sub(12)) / 6) as usize;
    let trimmed: String = label.chars().take(max_chars).collect();
    let text_w = (trimmed.len() as u32) * 6;
    let tx = cx + (card_w.saturating_sub(text_w)) / 2;
    let ty = cy + card_pad + cell_h + 6;
    draw_text(sheet, &trimmed, tx, ty, label_col);
}
