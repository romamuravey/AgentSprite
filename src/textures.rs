use std::f32::consts::TAU;

use crate::materials::ProceduralTexture;

#[derive(Clone, Copy, Debug)]
pub struct TextureSample {
    pub color_mul: [f32; 3],
    pub color_add: [f32; 3],
    pub bump: f32,
    pub roughness_delta: f32,
}

impl Default for TextureSample {
    fn default() -> Self {
        Self {
            color_mul: [1.0, 1.0, 1.0],
            color_add: [0.0, 0.0, 0.0],
            bump: 0.0,
            roughness_delta: 0.0,
        }
    }
}

#[inline]
fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    x
}

#[inline]
fn hash_2d(ix: i32, iy: i32, period_x: i32, period_y: i32, seamless: bool, seed: u64) -> f32 {
    let wx = if seamless && period_x > 0 {
        ix.rem_euclid(period_x)
    } else {
        ix
    };
    let wy = if seamless && period_y > 0 {
        iy.rem_euclid(period_y)
    } else {
        iy
    };
    let s = (seed as u32) ^ ((seed >> 32) as u32).wrapping_mul(0x9E37_79B9);
    let h = hash_u32(
        (wx as u32).wrapping_mul(374_761_393)
            ^ (wy as u32).wrapping_mul(668_265_263)
            ^ s.wrapping_mul(2_246_822_519),
    );
    (h & 0x00FF_FFFF) as f32 / 16_777_216.0
}

#[inline]
fn hash_2d_vec(ix: i32, iy: i32, period_x: i32, period_y: i32, seamless: bool, seed: u64) -> [f32; 2] {
    [
        hash_2d(ix, iy, period_x, period_y, seamless, seed),
        hash_2d(ix, iy, period_x, period_y, seamless, seed.wrapping_add(0x517C_C1B7)),
    ]
}

fn value_noise_periodic(u: f32, v: f32, px: i32, py: i32, seamless: bool, seed: u64) -> f32 {
    let x = u * (px as f32);
    let y = v * (py as f32);
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - (ix as f32);
    let fy = y - (iy as f32);
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);

    let a = hash_2d(ix, iy, px, py, seamless, seed);
    let b = hash_2d(ix + 1, iy, px, py, seamless, seed);
    let c = hash_2d(ix, iy + 1, px, py, seamless, seed);
    let d = hash_2d(ix + 1, iy + 1, px, py, seamless, seed);
    (a * (1.0 - ux) + b * ux) * (1.0 - uy) + (c * (1.0 - ux) + d * ux) * uy
}

fn fbm_periodic(u: f32, v: f32, base_p: i32, octaves: u32, seamless: bool, seed: u64) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut norm = 0.0f32;
    let mut p = base_p.max(1);
    for oct in 0..octaves {
        sum += amp * value_noise_periodic(u, v, p, p, seamless, seed.wrapping_add(oct as u64 * 101));
        norm += amp;
        amp *= 0.5;
        p = p.saturating_mul(2);
    }
    sum / norm.max(1e-5)
}

/// Returns (f1_dist, f2_dist, cell_id_01) for 2D Voronoi with exact toroidal wrapping when `seamless`.
fn voronoi_periodic(u: f32, v: f32, px: i32, py: i32, seamless: bool, seed: u64) -> (f32, f32, f32) {
    let x = u * (px as f32);
    let y = v * (py as f32);
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - (ix as f32);
    let fy = y - (iy as f32);

    let mut f1 = 1e6f32;
    let mut f2 = 1e6f32;
    let mut best_id = 0.0f32;

    for dy in -1..=1 {
        for dx in -1..=1 {
            let cx = ix + dx;
            let cy = iy + dy;
            let jitter = hash_2d_vec(cx, cy, px, py, seamless, seed);
            let rx = (dx as f32) + jitter[0] * 0.82 + 0.09 - fx;
            let ry = (dy as f32) + jitter[1] * 0.82 + 0.09 - fy;
            let dist = (rx * rx + ry * ry).sqrt();
            if dist < f1 {
                f2 = f1;
                f1 = dist;
                best_id = hash_2d(cx, cy, px, py, seamless, seed.wrapping_add(997));
            } else if dist < f2 {
                f2 = dist;
            }
        }
    }
    (f1, f2, best_id)
}

/// Sample one of the 6 deterministic procedural textures at world coords `(wx, wy)` in `[-1, 1]`.
pub fn sample_procedural_texture(
    kind: ProceduralTexture,
    wx: f32,
    wy: f32,
    scale: f32,
    strength: f32,
    seamless: bool,
    seed: u64,
) -> TextureSample {
    // Normalize [-1, 1] -> [0, 1]
    let u = (wx + 1.0) * 0.5;
    let v = (wy + 1.0) * 0.5;
    let u = if seamless { u.rem_euclid(1.0) } else { u };
    let v = if seamless { v.rem_euclid(1.0) } else { v };
    let base_p = scale.round().max(1.0) as i32;
    let st = strength.clamp(0.0, 2.0);

    match kind {
        ProceduralTexture::Stone => {
            let (f1, f2, cid) = voronoi_periodic(u, v, base_p, base_p, seamless, seed);
            let edge = f2 - f1;
            let mortar = (1.0 - (edge / 0.11).clamp(0.0, 1.0)).powf(1.4);
            let speck = fbm_periodic(u, v, base_p * 3, 3, seamless, seed.wrapping_add(17)) - 0.5;
            let stone_tint = (cid - 0.5) * 0.34;
            let warm = ((cid * 3.7).fract() - 0.5) * 0.09;
            let shade = (1.0 + (stone_tint + speck * 0.32) * st) * (1.0 - mortar * 0.62 * st);
            let cobble_dome = (1.0 - (f1 * 1.15).clamp(0.0, 1.0)).powf(0.6);
            let bump = (cobble_dome * 0.85 - mortar * 1.15 + speck * 0.25) * st;
            TextureSample {
                color_mul: [
                    (shade + warm * st).clamp(0.25, 1.6),
                    shade.clamp(0.25, 1.6),
                    (shade - warm * 0.7 * st).clamp(0.25, 1.6),
                ],
                color_add: [0.0, 0.0, 0.0],
                bump,
                roughness_delta: mortar * 0.18 + speck * 0.08,
            }
        }
        ProceduralTexture::Grass => {
            let macro_patch = fbm_periodic(u, v, base_p.max(2), 3, seamless, seed);
            let blades_a = value_noise_periodic(u, v, base_p * 5, base_p * 2, seamless, seed + 31);
            let blades_b = value_noise_periodic(u, v, base_p * 2, base_p * 6, seamless, seed + 73);
            let fine = value_noise_periodic(u, v, base_p * 8, base_p * 8, seamless, seed + 131);
            let blade = (blades_a * 0.55 + blades_b * 0.45) - 0.5;
            let patch = macro_patch - 0.5;

            // Warm sunlit tips vs cooler emerald shaded turf
            let r_mul = 1.0 + (patch * 0.45 + blade * 0.35 + (fine - 0.5) * 0.15) * st;
            let g_mul = 1.0 + (patch * 0.34 + blade * 0.42 + (fine - 0.5) * 0.12) * st;
            let b_mul = 1.0 + (-patch * 0.22 + blade * 0.18) * st;
            let bump = (blade * 0.85 + patch * 0.45 + (fine - 0.5) * 0.3) * st;
            TextureSample {
                color_mul: [
                    r_mul.clamp(0.45, 1.55),
                    g_mul.clamp(0.45, 1.55),
                    b_mul.clamp(0.45, 1.45),
                ],
                color_add: [0.0, 0.0, 0.0],
                bump,
                roughness_delta: -blade * 0.08,
            }
        }
        ProceduralTexture::WoodGrain => {
            let warp = fbm_periodic(u, v, base_p.max(2), 3, seamless, seed) - 0.5;
            let ring_coord = u * (base_p as f32) * 2.0 + warp * 1.45;
            let rings = (ring_coord * TAU).sin() * 0.5 + 0.5;
            let fibers = value_noise_periodic(u, v, base_p * 8, base_p.max(2), seamless, seed + 53) - 0.5;
            // Periodic plank seam every 2/base_p along u
            let plank_f = (u * (base_p.max(2) as f32)).fract();
            let seam = if plank_f < 0.035 || plank_f > 0.965 { 0.45 } else { 0.0 };
            let grain_val = (rings - 0.5) * 0.42 + fibers * 0.30;
            let mul = (1.0 + grain_val * st) * (1.0 - seam * st);
            let bump = ((rings - 0.5) * 0.45 + fibers * 0.35 - seam * 0.9) * st;
            TextureSample {
                color_mul: [
                    (mul * (1.0 + 0.05 * rings * st)).clamp(0.35, 1.5),
                    mul.clamp(0.35, 1.5),
                    (mul * (1.0 - 0.06 * rings * st)).clamp(0.35, 1.5),
                ],
                color_add: [0.0, 0.0, 0.0],
                bump,
                roughness_delta: (0.5 - rings) * 0.14 + seam * 0.2,
            }
        }
        ProceduralTexture::Fabric => {
            let p = (base_p * 6).max(6);
            let wx_t = (u * (p as f32) * TAU).sin();
            let wy_t = (v * (p as f32) * TAU).sin();
            // Checkerboard over-under woven threads
            let weave = wx_t * wy_t * 0.5 + (wx_t.abs() + wy_t.abs()) * 0.22 - 0.22;
            let fold = fbm_periodic(u, v, base_p.max(2), 2, seamless, seed + 19) - 0.5;
            let mul = 1.0 + (weave * 0.26 + fold * 0.24) * st;
            let bump = (weave * 0.65 + fold * 0.55) * st;
            TextureSample {
                color_mul: [mul.clamp(0.5, 1.45), mul.clamp(0.5, 1.45), mul.clamp(0.5, 1.45)],
                color_add: [0.0, 0.0, 0.0],
                bump,
                roughness_delta: 0.08 * st,
            }
        }
        ProceduralTexture::Water => {
            let (f1a, f2a, _) = voronoi_periodic(u, v, base_p.max(2), base_p.max(2), seamless, seed);
            let (f1b, f2b, _) = voronoi_periodic(
                (u + 0.37).rem_euclid(1.0),
                (v + 0.61).rem_euclid(1.0),
                base_p.max(2),
                base_p.max(2),
                seamless,
                seed + 41,
            );
            let caust_a = (1.0 - ((f2a - f1a) / 0.16).clamp(0.0, 1.0)).powf(2.0);
            let caust_b = (1.0 - ((f2b - f1b) / 0.16).clamp(0.0, 1.0)).powf(2.0);
            let caust = (caust_a * 0.65 + caust_b * 0.55).clamp(0.0, 1.0);
            let wave = fbm_periodic(u, v, base_p.max(2), 3, seamless, seed + 89) - 0.5;
            let bump = (wave * 0.75 + caust * 0.45) * st;
            TextureSample {
                color_mul: [
                    (1.0 + wave * 0.22 * st).clamp(0.6, 1.4),
                    (1.0 + wave * 0.26 * st).clamp(0.6, 1.4),
                    (1.0 + wave * 0.18 * st).clamp(0.6, 1.4),
                ],
                color_add: [caust * 0.14 * st, caust * 0.28 * st, caust * 0.34 * st],
                bump,
                roughness_delta: -caust * 0.08,
            }
        }
        ProceduralTexture::BrushedMetal => {
            let streaks = value_noise_periodic(u, v, base_p.max(2), (base_p * 12).max(12), seamless, seed) - 0.5;
            let fine = value_noise_periodic(u, v, (base_p * 2).max(4), (base_p * 24).max(24), seamless, seed + 61) - 0.5;
            let v_tot = streaks * 0.65 + fine * 0.35;
            let mul = 1.0 + v_tot * 0.30 * st;
            TextureSample {
                color_mul: [mul.clamp(0.65, 1.35), mul.clamp(0.65, 1.35), mul.clamp(0.65, 1.35)],
                color_add: [0.0, 0.0, 0.0],
                bump: v_tot * 0.32 * st,
                roughness_delta: v_tot * 0.18 * st,
            }
        }
    }
}
