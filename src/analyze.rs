use serde::Serialize;

use crate::png::RgbaImage;

#[derive(Clone, Debug, Serialize)]
pub struct SpriteAnalysis {
    pub width: u32,
    pub height: u32,
    pub opaque_coverage: f32,
    pub bbox: [u32; 4],
    pub center_offset_px: [f32; 2],
    pub edge_touch_pixels: u32,
    pub contrast_on_dark: f32,
    pub avg_luminance: f32,
    pub emissive_glow_pixels: u32,
    pub warnings: Vec<String>,
}

#[inline]
fn srgb_to_lin(u: u8) -> f32 {
    let c = u as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn rel_luminance(rgb: [u8; 3]) -> f32 {
    0.2126 * srgb_to_lin(rgb[0]) + 0.7152 * srgb_to_lin(rgb[1]) + 0.0722 * srgb_to_lin(rgb[2])
}

#[inline]
fn round3(v: f32) -> f32 {
    (v * 1000.0).round() / 1000.0
}

pub fn analyze_image(img: &RgbaImage) -> SpriteAnalysis {
    let w = img.width;
    let h = img.height;
    let total = (w as usize * h as usize).max(1);

    // Dark reference background #0E1218
    let bg_luma = rel_luminance([0x0E, 0x12, 0x18]);

    let mut opaque_count = 0u32;
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut edge_touch_pixels = 0u32;
    let mut luma_sum = 0.0f64;
    let mut luma_weight = 0.0f64;
    let mut emissive_glow_pixels = 0u32;

    for y in 0..h {
        for x in 0..w {
            let p = img.get_pixel(x, y);
            let a = p[3];
            if a >= 16 {
                opaque_count += 1;
                if x < min_x {
                    min_x = x;
                }
                if y < min_y {
                    min_y = y;
                }
                if x > max_x {
                    max_x = x;
                }
                if y > max_y {
                    max_y = y;
                }
                if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                    edge_touch_pixels += 1;
                }
                let af = a as f64 / 255.0;
                // Composite over #0E1218 for realistic perceived luminance
                let comp = [
                    (p[0] as f64 * af + 14.0 * (1.0 - af)) as u8,
                    (p[1] as f64 * af + 18.0 * (1.0 - af)) as u8,
                    (p[2] as f64 * af + 24.0 * (1.0 - af)) as u8,
                ];
                let lum = rel_luminance(comp) as f64;
                luma_sum += lum * af;
                luma_weight += af;

                // Detect glowing/emissive pixels (high intensity + strong chroma or hot core)
                let rf = p[0] as f32 / 255.0;
                let gf = p[1] as f32 / 255.0;
                let bf = p[2] as f32 / 255.0;
                let max_c = rf.max(gf).max(bf);
                let min_c = rf.min(gf).min(bf);
                let chroma = max_c - min_c;
                if (max_c >= 0.78 && chroma >= 0.28) || (max_c >= 0.92 && lum >= 0.65) {
                    emissive_glow_pixels += 1;
                }
            }
        }
    }

    let opaque_coverage = opaque_count as f32 / total as f32;
    let (bbox, center_offset_px) = if opaque_count == 0 {
        ([0, 0, 0, 0], [0.0, 0.0])
    } else {
        let bx = (min_x as f32 + max_x as f32) * 0.5;
        let by = (min_y as f32 + max_y as f32) * 0.5;
        let cx = (w as f32 - 1.0) * 0.5;
        let cy = (h as f32 - 1.0) * 0.5;
        ([min_x, min_y, max_x, max_y], [round3(bx - cx), round3(by - cy)])
    };

    let avg_luminance = if luma_weight > 0.0 {
        (luma_sum / luma_weight) as f32
    } else {
        0.0
    };

    // WCAG contrast ratio of sprite average luminance vs #0E1218
    let l_hi = avg_luminance.max(bg_luma);
    let l_lo = avg_luminance.min(bg_luma);
    let contrast_on_dark = (l_hi + 0.05) / (l_lo + 0.05);

    let mut warnings = Vec::new();
    if opaque_count == 0 {
        warnings.push("Image is completely transparent (0 opaque pixels)".to_string());
    } else {
        if edge_touch_pixels > 0 {
            warnings.push(format!(
                "Sprite touches frame border ({} px); keep shapes within [-0.84, 0.84]",
                edge_touch_pixels
            ));
        }
        if opaque_coverage < 0.22 {
            warnings.push(format!(
                "Low opaque_coverage ({:.3}); sprite may read too small in-game",
                opaque_coverage
            ));
        } else if opaque_coverage > 0.80 {
            warnings.push(format!(
                "High opaque_coverage ({:.3}); sprite may feel cramped or close to edges",
                opaque_coverage
            ));
        }
        if contrast_on_dark < 2.2 {
            warnings.push(format!(
                "Low contrast_on_dark ({:.2}); brighten materials, edge_wear, or rim highlights",
                contrast_on_dark
            ));
        }
        let max_off = (w.min(h) as f32) * 0.14;
        if center_offset_px[0].abs() > max_off || center_offset_px[1].abs() > max_off {
            warnings.push(format!(
                "Sprite bbox is noticeably off-center ({:.1}, {:.1} px)",
                center_offset_px[0], center_offset_px[1]
            ));
        }
    }

    SpriteAnalysis {
        width: w,
        height: h,
        opaque_coverage: round3(opaque_coverage),
        bbox,
        center_offset_px,
        edge_touch_pixels,
        contrast_on_dark: round3(contrast_on_dark),
        avg_luminance: round3(avg_luminance),
        emissive_glow_pixels,
        warnings,
    }
}
