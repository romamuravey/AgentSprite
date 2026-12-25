use std::f32::consts::PI;

use crate::materials::{find_material, ResolvedMaterial};
use crate::png::RgbaImage;
use crate::schema::{BevelProfile, ShapeGeometry, ShapeOp, ShapeSpec, SpriteSpec};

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

fn sdf_polygon(p: [f32; 2], pts: &[[f32; 2]], corner_radius: f32) -> f32 {
    let n = pts.len();
    if n < 3 {
        return 1e6;
    }
    let mut d = dot2([p[0] - pts[0][0], p[1] - pts[0][1]], [p[0] - pts[0][0], p[1] - pts[0][1]]);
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

#[derive(Clone)]
enum PreparedGeometry {
    Rect { half: [f32; 2] },
    RoundedRect { half: [f32; 2], radius: f32 },
    Circle { radius: f32 },
    Ring { mid: f32, half_w: f32 },
    Capsule { a: [f32; 2], b: [f32; 2], radius: f32 },
    Polygon { pts: Vec<[f32; 2]>, corner_radius: f32 },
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
            ShapeGeometry::Circle { radius } => (PreparedGeometry::Circle { radius: *radius }, *radius),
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
                // Rotate p into tooth frame where tooth points along +X
                let lx = p[0] * ca + p[1] * sa;
                let ly = -p[0] * sa + p[1] * ca;
                let mid_x = 0.5 * (*root_r * 0.88 + *outer_r);
                let half_len = 0.5 * (*outer_r - *root_r * 0.88);
                let tooth_d = sdf_rounded_box([lx - mid_x, ly], [half_len, *tooth_half_w], *tooth_round);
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
    pos: [f32; 2],
    cos_r: f32,
    sin_r: f32,
    bound_r: f32,
    z_base: f32,
    height: f32,
    bevel: f32,
    profile: BevelProfile,
    mat_idx: Option<u16>,
    emissive: f32,
    shape_tag: u16,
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
        let (geom, bound_r) = PreparedGeometry::from_spec(&spec.geometry, mx, my);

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
                pos,
                cos_r: total_rad.cos(),
                sin_r: total_rad.sin(),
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

/// Procedural studio HDRI environment lookup so metallic materials (brass, copper, brushed steel)
/// look crisp and realistic even away from the main key specular lobe.
fn sample_studio_env(refl: [f32; 3], roughness: f32) -> [f32; 3] {
    // Upper-left warm softbox
    let box1 = norm3([-0.45, -0.55, 0.70]);
    let b1 = dot3(refl, box1).max(0.0);
    let exp1 = 2.0 + (1.0 - roughness) * 14.0;
    let s1 = b1.powf(exp1) * (0.85 + 0.55 * (1.0 - roughness));

    // Lower-right cool rim strip
    let box2 = norm3([0.65, 0.65, 0.38]);
    let b2 = dot3(refl, box2).max(0.0);
    let exp2 = 2.5 + (1.0 - roughness) * 10.0;
    let s2 = b2.powf(exp2) * 0.55;

    // Overhead cool-neutral studio gradient
    let up = clamp01(refl[2] * 0.5 + 0.5);
    let sky = [
        0.16 + 0.24 * up,
        0.19 + 0.26 * up,
        0.24 + 0.30 * up,
    ];

    [
        sky[0] + s1 * 1.12 + s2 * 0.45,
        sky[1] + s1 * 1.06 + s2 * 0.62,
        sky[2] + s1 * 0.96 + s2 * 0.90,
    ]
}

fn gaussian_blur_separable(src: &[[f32; 3]], w: usize, h: usize, radius: usize) -> Vec<[f32; 3]> {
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
                let sx = (x as isize + k).clamp(0, w as isize - 1) as usize;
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
                let sy = (y as isize + k).clamp(0, h as isize - 1) as usize;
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
    let out_w = resolved_spec.width.max(1) as usize;
    let out_h = resolved_spec.height.max(1) as usize;
    let ssaa = resolved_spec.ssaa.clamp(1, 8) as usize;
    let w = out_w * ssaa;
    let h = out_h * ssaa;
    let npix = w * h;

    // Resolve material table
    let default_mat = ResolvedMaterial::from(find_material("armor_plate").unwrap());
    let mut materials: Vec<ResolvedMaterial> = vec![default_mat];

    let mut instances: Vec<ShapeInstance> = Vec::new();
    for (idx, (z_off, s)) in shapes_with_z.iter().enumerate() {
        let (mat_idx, mat_default_em) = match &s.material {
            Some(ms) => {
                let rm = ms.resolve()?;
                let de = rm.default_emissive;
                let id = materials.len() as u16;
                materials.push(rm);
                (Some(id), de)
            }
            None => {
                if s.op == ShapeOp::Subtract {
                    (None, 0.0)
                } else {
                    (Some(0), 0.0)
                }
            }
        };
        let emissive = s.emissive.unwrap_or(mat_default_em).max(0.0);
        expand_shape(s, *z_off, mat_idx, emissive, (idx + 1) as u16, &mut instances);
    }

    let mut height_buf = vec![0.0f32; npix];
    let mut alpha_buf = vec![0.0f32; npix];
    let mut mat_buf = vec![0u16; npix];
    let mut emissive_buf = vec![0.0f32; npix];
    let mut tag_buf = vec![0u16; npix];

    let inv_w = 2.0 / (w as f32);
    let inv_h = 2.0 / (h as f32);
    let pixel_norm = inv_w.max(inv_h);
    let aa_width = pixel_norm * 1.15;

    // 1. Rasterize SDF geometry into high-res heightmap + material + emissive buffers
    for inst in &instances {
        let pad = inst.bound_r + aa_width * 2.0;
        let min_wx = inst.pos[0] - pad;
        let max_wx = inst.pos[0] + pad;
        let min_wy = inst.pos[1] - pad;
        let max_wy = inst.pos[1] + pad;

        let x0 = (((min_wx + 1.0) * 0.5) * (w as f32)).floor().max(0.0) as usize;
        let x1 = (((max_wx + 1.0) * 0.5) * (w as f32)).ceil().min(w as f32) as usize;
        let y0 = (((min_wy + 1.0) * 0.5) * (h as f32)).floor().max(0.0) as usize;
        let y1 = (((max_wy + 1.0) * 0.5) * (h as f32)).ceil().min(h as f32) as usize;
        if x0 >= x1 || y0 >= y1 {
            continue;
        }

        for py in y0..y1 {
            let wy = ((py as f32 + 0.5) * inv_h) - 1.0;
            let dy = wy - inst.pos[1];
            let row = py * w;
            for px in x0..x1 {
                let wx = ((px as f32 + 0.5) * inv_w) - 1.0;
                let dx = wx - inst.pos[0];
                // Inverse rotate by inst angle
                let lx = dx * inst.cos_r + dy * inst.sin_r;
                let ly = -dx * inst.sin_r + dy * inst.cos_r;

                let d = inst.geom.eval([lx, ly]);
                if d > aa_width {
                    continue;
                }
                let cov = smoothstep(aa_width, -aa_width, d);
                if cov <= 0.001 {
                    continue;
                }

                let inset = (-d).max(0.0);
                let prof = eval_profile(inset, inst.bevel, inst.profile);
                let i = row + px;

                match inst.op {
                    ShapeOp::Add => {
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
                            // Blend smoothly along anti-aliased edge of upper plate
                            if cov > 0.5 {
                                height_buf[i] = cur_h + (sh - cur_h) * cov;
                                mat_buf[i] = inst.mat_idx.unwrap_or(0);
                                emissive_buf[i] = inst.emissive;
                                tag_buf[i] = inst.shape_tag;
                            } else {
                                height_buf[i] = cur_h.max(cur_h + (sh - cur_h) * cov);
                            }
                            alpha_buf[i] = cur_a.max(cov);
                        } else {
                            // Shape is below existing surface: only contribute outer silhouette alpha
                            if cov > cur_a {
                                alpha_buf[i] = cov;
                                if cur_a < 0.5 {
                                    height_buf[i] = sh;
                                    mat_buf[i] = inst.mat_idx.unwrap_or(0);
                                    emissive_buf[i] = inst.emissive;
                                    tag_buf[i] = inst.shape_tag;
                                }
                            }
                        }
                    }
                    ShapeOp::MaxHeight => {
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
                        let cut = inst.height * prof * cov;
                        let new_h = height_buf[i] - cut;
                        if new_h <= 0.003 {
                            height_buf[i] = 0.0;
                            alpha_buf[i] = (cur_a * (1.0 - cov)).max(0.0);
                            emissive_buf[i] = 0.0;
                            if alpha_buf[i] < 0.5 {
                                tag_buf[i] = 0;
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
                }
            }
        }
    }

    // 2. Compute Normal Map (Sobel) + Edge Curvature + AO + Directional Shadows + PBR Shading
    let light_dir = norm3(resolved_spec.light_dir);
    let rim_dir = norm3([0.65, 0.70, 0.42]);
    let view_dir = [0.0f32, 0.0, 1.0];
    let normal_z_scale = 0.48;
    let ambient_str = resolved_spec.ambient.clamp(0.0, 1.5);
    let ao_str = resolved_spec.ao_strength.clamp(0.0, 1.5);
    let shadow_str = resolved_spec.shadow_strength.clamp(0.0, 1.0);

    let mut hdr_rgba = vec![[0.0f32; 4]; npix];
    let mut hdr_emissive = vec![[0.0f32; 3]; npix];

    let sample_h = |x: isize, y: isize| -> f32 {
        let cx = x.clamp(0, w as isize - 1) as usize;
        let cy = y.clamp(0, h as isize - 1) as usize;
        height_buf[cy * w + cx]
    };

    // 8 radial directions for AO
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
    let shadow_steps = 16usize;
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

            // Sobel height gradient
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

            // Edge curvature (convexity highlights + crevice darkening)
            let avg_nb = (tl + tc + tr + ml + mr + bl + bc + br) * 0.125;
            let curvature = (hc - avg_nb) / (pixel_norm * 2.5);
            let convexity = clamp01(curvature * 1.15);
            let concavity = clamp01(-curvature * 1.4);

            // Panel seam detection between distinct shapes at similar heights
            let my_tag = tag_buf[i];
            let mut seam = 0.0f32;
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

            // Multi-radius Ambient Occlusion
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

            // Soft directional heightfield shadow marching toward light_dir
            let mut shadow = 1.0f32;
            if shadow_str > 0.01 {
                let lxy_len = (light_dir[0] * light_dir[0] + light_dir[1] * light_dir[1]).sqrt();
                if lxy_len > 1e-4 {
                    let step_dx = (light_dir[0] / lxy_len) * shadow_step_px;
                    let step_dy = (light_dir[1] / lxy_len) * shadow_step_px;
                    let z_slope = (light_dir[2] / lxy_len) * (shadow_step_px * pixel_norm) * 1.15;
                    let mut max_occl = 0.0f32;
                    for s in 1..=shadow_steps {
                        let sx = (px as f32 + step_dx * s as f32).round() as isize;
                        let sy = (py as f32 + step_dy * s as f32).round() as isize;
                        if sx < 0 || sx >= w as isize || sy < 0 || sy >= h as isize {
                            break;
                        }
                        let sh = height_buf[(sy as usize) * w + (sx as usize)];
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

            // Material properties + micro-grain + edge wear
            let mat = &materials[mat_buf[i] as usize];
            let grain_n = (value_noise(wx * 58.0, wy * 58.0) * 0.65
                + value_noise(wx * 135.0, wy * 45.0) * 0.35
                - 0.5)
                * mat.grain;

            let mut albedo = [
                srgb_to_linear(clamp01(mat.albedo[0] + grain_n * 0.16)),
                srgb_to_linear(clamp01(mat.albedo[1] + grain_n * 0.16)),
                srgb_to_linear(clamp01(mat.albedo[2] + grain_n * 0.16)),
            ];

            // Edge wear subtly reveals bright machined metal along convex bevel ridges
            let wear = convexity * mat.edge_wear * 0.55;
            let wear_tint = [0.62f32, 0.65, 0.70];
            for c in 0..3 {
                albedo[c] = albedo[c] * (1.0 - wear * 0.55) + wear_tint[c] * wear * 0.65;
            }
            let metallic = clamp01(mat.metallic + wear * 0.25);
            let roughness = clamp01(mat.roughness - wear * 0.14 + grain_n * 0.18).max(0.06);

            let f0 = [
                0.04 * (1.0 - metallic) + albedo[0] * metallic,
                0.04 * (1.0 - metallic) + albedo[1] * metallic,
                0.04 * (1.0 - metallic) + albedo[2] * metallic,
            ];

            // Key light (warm studio softbox)
            let ndotl = dot3(n, light_dir).max(0.0);
            let key_col = [1.45f32, 1.38, 1.28];
            let diff_k = (1.0 - metallic * 0.78) * ndotl * shadow;
            let spec_key = ggx_specular(n, view_dir, light_dir, roughness, f0);

            // Cool steel rim light (separates dark armor from dark #0E1218 background)
            let ndotr = dot3(n, rim_dir).max(0.0);
            let rim_col = [0.46f32, 0.64, 0.88];
            let spec_rim = ggx_specular(n, view_dir, rim_dir, (roughness + 0.12).min(1.0), f0);

            // Studio environment reflection for metallic depth + hemisphere ambient
            let ndotv = dot3(n, view_dir).max(0.0);
            let refl = norm3([
                2.0 * ndotv * n[0] - view_dir[0],
                2.0 * ndotv * n[1] - view_dir[1],
                2.0 * ndotv * n[2] - view_dir[2],
            ]);
            let env_col = sample_studio_env(refl, roughness);
            let fresnel = (1.0 - ndotv).powi(4);
            let env_strength = (0.28 + 0.72 * metallic) * (1.0 - roughness * 0.55) * (0.45 + 0.55 * ao);

            // Subtle height elevation lift (top surfaces catch slightly more studio overhead light)
            let elev_lift = 0.90 + 0.22 * clamp01(hc * 1.4);

            let mut col = [0.0f32; 3];
            for c in 0..3 {
                let key_diffuse = albedo[c] * diff_k * key_col[c];
                let key_spec = spec_key[c] * key_col[c] * shadow;
                let rim_diffuse = albedo[c] * (1.0 - metallic * 0.7) * ndotr * rim_col[c] * 0.45;
                let rim_spec = spec_rim[c] * rim_col[c] * 0.85;
                let env_refl = env_col[c] * (f0[c] + (1.0 - f0[c]) * fresnel * 0.45) * env_strength;
                let amb = albedo[c] * ambient_str * ao * [0.85, 0.92, 1.05][c];
                col[c] = (key_diffuse + key_spec + rim_diffuse + rim_spec + env_refl + amb) * elev_lift;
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

            // Store premultiplied linear HDR RGBA
            hdr_rgba[i] = [col[0] * a, col[1] * a, col[2] * a, a];
        }
    }

    // 3. Anti-aliased dark silhouette outline at SSAA resolution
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

        // Composite sprite OVER outline (premultiplied)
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

    // 4. High-quality box downsample (premultiplied linear HDR) to output resolution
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

    // 5. Two-tier 2D Gaussian Bloom from emissive pixels
    let bloom_str = resolved_spec.bloom_strength.max(0.0);
    let has_emissive = out_em.iter().any(|e| e[0] + e[1] + e[2] > 0.01);
    if bloom_str > 0.01 && has_emissive {
        let r_wide = resolved_spec.bloom_radius.clamp(1.0, 24.0).round() as usize;
        let r_tight = (r_wide / 2).max(1);
        let blur_tight = gaussian_blur_separable(&out_em, out_w, out_h, r_tight);
        let blur_wide = gaussian_blur_separable(&out_em, out_w, out_h, r_wide);

        for i in 0..out_npix {
            let bx = (blur_tight[i][0] * 0.65 + blur_wide[i][0] * 0.55) * bloom_str;
            let by = (blur_tight[i][1] * 0.65 + blur_wide[i][1] * 0.55) * bloom_str;
            let bz = (blur_tight[i][2] * 0.65 + blur_wide[i][2] * 0.55) * bloom_str;
            let b_energy = bx.max(by).max(bz);
            if b_energy < 0.012 {
                continue;
            }
            // Add bloom to RGB; outside the opaque silhouette raise alpha smoothly so glow halo is visible
            out_hdr[i][0] += bx;
            out_hdr[i][1] += by;
            out_hdr[i][2] += bz;
            let glow_alpha = clamp01((b_energy - 0.012) * 1.35);
            out_hdr[i][3] = out_hdr[i][3].max(glow_alpha).min(1.0);
        }
    }

    // 6. Un-premultiply, ACES tone-map, linear -> sRGB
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

    // Optional pixel-art quantization mode
    if let Some(ps) = resolved_spec.pixel_size {
        if ps > 1 {
            img = pixelate_image(&img, ps);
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
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        _ => [0x00; 7],
    }
}

fn draw_text(img: &mut RgbaImage, text: &str, x0: u32, y0: u32, color: [u8; 4]) {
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
    let cell_w = tiles.iter().map(|(_, i)| i.width).max().unwrap_or(128);
    let cell_h = tiles.iter().map(|(_, i)| i.height).max().unwrap_or(128);
    let count = tiles.len() as u32;
    let cols = columns.unwrap_or_else(|| {
        if count <= 4 {
            count
        } else {
            (count as f32).sqrt().ceil() as u32
        }
    }).max(1);
    let rows = count.div_ceil(cols);

    let pad = padding.max(8);
    let card_pad = 10u32;
    let label_h = 18u32;
    let header_h = if title.is_some() { 24u32 } else { 0u32 };

    let card_w = cell_w + card_pad * 2;
    let card_h = cell_h + card_pad * 2 + label_h;
    let sheet_w = pad + cols * (card_w + pad);
    let sheet_h = pad + header_h + rows * (card_h + pad);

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

    let mut sheet = RgbaImage::filled(sheet_w, sheet_h, bg);

    if let Some(t) = title {
        draw_text(&mut sheet, t, pad, pad, title_col);
    }

    for (idx, (label, img)) in tiles.iter().enumerate() {
        let col = (idx as u32) % cols;
        let row = (idx as u32) / cols;
        let cx = pad + col * (card_w + pad);
        let cy = pad + header_h + row * (card_h + pad);

        // Card fill & crisp 1px border
        for y in cy..(cy + card_h) {
            for x in cx..(cx + card_w) {
                let is_border = x == cx || x == cx + card_w - 1 || y == cy || y == cy + card_h - 1;
                sheet.set_pixel(x, y, if is_border { border } else { card_bg });
            }
        }

        // Subtle crosshair guide lines inside tile behind sprite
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

        // Center sprite inside tile
        let ox = cx + card_pad + (cell_w - img.width) / 2;
        let oy = cy + card_pad + (cell_h - img.height) / 2;
        for sy in 0..img.height {
            for sx in 0..img.width {
                let px = img.get_pixel(sx, sy);
                if px[3] > 0 {
                    sheet.blend_pixel(ox + sx, oy + sy, px);
                }
            }
        }

        // Center label below sprite
        let max_chars = ((card_w.saturating_sub(12)) / 6) as usize;
        let trimmed: String = label.chars().take(max_chars).collect();
        let text_w = (trimmed.len() as u32) * 6;
        let tx = cx + (card_w.saturating_sub(text_w)) / 2;
        let ty = cy + card_pad + cell_h + 6;
        draw_text(&mut sheet, &trimmed, tx, ty, label_col);
    }

    Ok(sheet)
}
