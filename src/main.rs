mod analyze;
mod animate;
mod materials;
mod mcp;
mod png;
mod render;
mod schema;
mod textures;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;
use std::time::Instant;

use crate::analyze::analyze_image;
use crate::animate::render_animation_sheet;
use crate::materials::materials_catalog_json;
use crate::mcp::run_mcp_server;
use crate::png::{read_png_file, write_png_file, RgbaImage};
use crate::render::{compose_contact_sheet, render_sprite, tile_image_2x2, upscale_nearest};
use crate::schema::{parse_hex_color, schema_json, validate_sprite, SheetConfig, SpriteSpec};

pub mod sheet_runner {
    use super::*;

    fn load_sprite_file(path: &Path) -> Result<SpriteSpec, String> {
        let text = fs::read_to_string(path)
            .map_err(|e| format!("Failed to read '{}': {}", path.display(), e))?;
        serde_json::from_str(&text)
            .map_err(|e| format!("Failed to parse sprite JSON '{}': {}", path.display(), e))
    }

    pub fn render_sheet_from_path_or_config(
        input_path: Option<&Path>,
        inline_cfg: Option<(SheetConfig, PathBuf)>,
    ) -> Result<(RgbaImage, usize), String> {
        if let Some((cfg, base_dir)) = inline_cfg {
            return render_sheet_config(&cfg, &base_dir);
        }
        let path = input_path.ok_or("Missing sheet input path")?;
        if path.is_dir() {
            let mut entries: Vec<PathBuf> = fs::read_dir(path)
                .map_err(|e| format!("Failed to read directory '{}': {}", path.display(), e))?
                .filter_map(|e| e.ok().map(|de| de.path()))
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .map(|e| e.eq_ignore_ascii_case("json"))
                            .unwrap_or(false)
                })
                .collect();
            entries.sort();

            let mut tiles: Vec<(String, RgbaImage)> = Vec::new();
            for file in entries {
                let text = match fs::read_to_string(&file) {
                    Ok(t) => t,
                    Err(_) => continue,
                };
                if serde_json::from_str::<SheetConfig>(&text).is_ok() {
                    continue;
                }
                let spec: SpriteSpec = serde_json::from_str(&text)
                    .map_err(|e| format!("Failed to parse '{}': {}", file.display(), e))?;
                let stem = file
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("sprite")
                    .to_string();
                let label = spec.name.clone().unwrap_or(stem);
                let img = render_sprite(&spec, None, None)?;
                tiles.push((label, img));
            }
            let bg = parse_hex_color("#0E1218")?;
            let count = tiles.len();
            let sheet =
                compose_contact_sheet(&tiles, None, 20, bg, Some("AGENTSPRITE CONTACT SHEET"))?;
            return Ok((sheet, count));
        }

        let text = fs::read_to_string(path)
            .map_err(|e| format!("Failed to read '{}': {}", path.display(), e))?;
        let parent = path.parent().unwrap_or_else(|| Path::new("."));

        if let Ok(cfg) = serde_json::from_str::<SheetConfig>(&text) {
            return render_sheet_config(&cfg, parent);
        }

        let spec: SpriteSpec = serde_json::from_str(&text).map_err(|e| {
            format!(
                "Failed to parse '{}' as sheet config or sprite: {}",
                path.display(),
                e
            )
        })?;
        let base_name = spec
            .name
            .clone()
            .or_else(|| path.file_stem().and_then(|s| s.to_str()).map(String::from))
            .unwrap_or_else(|| "sprite".to_string());

        let mut tiles = Vec::new();
        tiles.push((base_name.clone(), render_sprite(&spec, None, None)?));
        if !spec.variants.is_empty() {
            for vname in spec.variants.keys() {
                let img = render_sprite(&spec, None, Some(vname))?;
                tiles.push((format!("{}:{}", base_name, vname), img));
            }
        } else if spec.layers.len() > 1 {
            for layer in &spec.layers {
                let img = render_sprite(&spec, Some(&layer.name), None)?;
                tiles.push((format!("{}:{}", base_name, layer.name), img));
            }
        }

        let bg = parse_hex_color("#0E1218")?;
        let count = tiles.len();
        let sheet = compose_contact_sheet(&tiles, None, 20, bg, Some(&base_name))?;
        Ok((sheet, count))
    }

    fn render_sheet_config(
        cfg: &SheetConfig,
        base_dir: &Path,
    ) -> Result<(RgbaImage, usize), String> {
        let mut tiles = Vec::with_capacity(cfg.items.len());
        for item in &cfg.items {
            let p = Path::new(&item.sprite);
            let resolved = if p.is_absolute() {
                p.to_path_buf()
            } else {
                base_dir.join(p)
            };
            let spec = load_sprite_file(&resolved)?;
            let mut img = if item.animate {
                let (strip, _) = render_animation_sheet(
                    &spec,
                    item.layer.as_deref(),
                    item.variant.as_deref(),
                    "strip.png",
                )?;
                strip
            } else {
                render_sprite(&spec, item.layer.as_deref(), item.variant.as_deref())?
            };
            if item.tile_2x2 {
                img = tile_image_2x2(&img);
            }
            if let Some(scale) = item.pixel_upscale {
                if scale > 1 {
                    img = upscale_nearest(&img, scale);
                }
            }
            let label = item.label.clone().unwrap_or_else(|| {
                let mut l = spec
                    .name
                    .clone()
                    .or_else(|| resolved.file_stem().and_then(|s| s.to_str()).map(String::from))
                    .unwrap_or_else(|| "sprite".to_string());
                if let Some(v) = &item.variant {
                    l.push(':');
                    l.push_str(v);
                }
                if let Some(ly) = &item.layer {
                    l.push('(');
                    l.push_str(ly);
                    l.push(')');
                }
                l
            });
            tiles.push((label, img));
        }
        let bg = cfg.background.to_rgb()?;
        let count = tiles.len();
        let sheet =
            compose_contact_sheet(&tiles, cfg.columns, cfg.padding, bg, cfg.title.as_deref())?;
        Ok((sheet, count))
    }
}

fn print_usage() {
    eprintln!(
        "AgentSprite v{} - Universal Headless 2D/2.5D SDF Sprite, Tile & Animation Generator + MCP Server\n\n\
USAGE:\n\
  agentsprite render <sprite.json> -o <out.png> [--layer <name>] [--variant <name>] [--tile-2x2]\n\
  agentsprite animate <sprite.json> -o <sheet.png> [--meta <meta.json>] [--layer <name>] [--variant <name>]\n\
  agentsprite sheet <config_or_dir> -o <sheet.png>\n\
  agentsprite analyze <file.png>\n\
  agentsprite materials\n\
  agentsprite schema\n\
  agentsprite mcp\n",
        env!("CARGO_PKG_VERSION")
    );
}

fn run_cli() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        print_usage();
        return Ok(());
    }

    match args[0].as_str() {
        "render" => {
            if args.len() < 2 {
                return Err("Usage: agentsprite render <sprite.json> -o <out.png> [--layer <name>] [--variant <name>] [--tile-2x2]".to_string());
            }
            let input = &args[1];
            let mut output: Option<String> = None;
            let mut layer: Option<String> = None;
            let mut variant: Option<String> = None;
            let mut do_tile_2x2 = false;

            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "-o" | "--output" => {
                        i += 1;
                        output = Some(args.get(i).ok_or("Missing value for -o")?.clone());
                    }
                    "--layer" => {
                        i += 1;
                        layer = Some(args.get(i).ok_or("Missing value for --layer")?.clone());
                    }
                    "--variant" => {
                        i += 1;
                        variant = Some(args.get(i).ok_or("Missing value for --variant")?.clone());
                    }
                    "--tile-2x2" => {
                        do_tile_2x2 = true;
                    }
                    other => return Err(format!("Unknown argument: {}", other)),
                }
                i += 1;
            }
            let out_path = output.ok_or("Missing required -o <out.png>")?;
            let text = fs::read_to_string(input)
                .map_err(|e| format!("Failed to read '{}': {}", input, e))?;
            let spec: SpriteSpec = serde_json::from_str(&text)
                .map_err(|e| format!("Failed to parse '{}': {}", input, e))?;
            let report = validate_sprite(&spec);
            if !report.valid {
                return Err(format!("Sprite validation errors: {:?}", report.errors));
            }

            let t0 = Instant::now();
            let rendered = render_sprite(&spec, layer.as_deref(), variant.as_deref())?;
            let img = if do_tile_2x2 {
                tile_image_2x2(&rendered)
            } else {
                rendered
            };
            write_png_file(Path::new(&out_path), &img)?;
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            println!(
                "{}",
                serde_json::json!({
                    "output": out_path,
                    "width": img.width,
                    "height": img.height,
                    "render_style": spec.render_style,
                    "layer": layer,
                    "variant": variant,
                    "tile_2x2": do_tile_2x2,
                    "render_ms": (ms * 100.0).round() / 100.0
                })
            );
            Ok(())
        }
        "animate" => {
            if args.len() < 2 {
                return Err("Usage: agentsprite animate <sprite.json> -o <sheet.png> [--meta <meta.json>] [--layer <name>] [--variant <name>]".to_string());
            }
            let input = &args[1];
            let mut output: Option<String> = None;
            let mut meta_out: Option<String> = None;
            let mut layer: Option<String> = None;
            let mut variant: Option<String> = None;

            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "-o" | "--output" => {
                        i += 1;
                        output = Some(args.get(i).ok_or("Missing value for -o")?.clone());
                    }
                    "--meta" => {
                        i += 1;
                        meta_out = Some(args.get(i).ok_or("Missing value for --meta")?.clone());
                    }
                    "--layer" => {
                        i += 1;
                        layer = Some(args.get(i).ok_or("Missing value for --layer")?.clone());
                    }
                    "--variant" => {
                        i += 1;
                        variant = Some(args.get(i).ok_or("Missing value for --variant")?.clone());
                    }
                    other => return Err(format!("Unknown argument: {}", other)),
                }
                i += 1;
            }
            let out_path_str = output.ok_or("Missing required -o <sheet.png>")?;
            let out_path = Path::new(&out_path_str);
            let meta_path = meta_out.map(PathBuf::from).unwrap_or_else(|| {
                let mut p = out_path.to_path_buf();
                p.set_extension("json");
                p
            });
            let image_name = out_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&out_path_str);

            let text = fs::read_to_string(input)
                .map_err(|e| format!("Failed to read '{}': {}", input, e))?;
            let spec: SpriteSpec = serde_json::from_str(&text)
                .map_err(|e| format!("Failed to parse '{}': {}", input, e))?;
            let report = validate_sprite(&spec);
            if !report.valid {
                return Err(format!("Sprite validation errors: {:?}", report.errors));
            }

            let t0 = Instant::now();
            let (sheet, meta) =
                render_animation_sheet(&spec, layer.as_deref(), variant.as_deref(), image_name)?;
            write_png_file(out_path, &sheet)?;
            if let Some(parent) = meta_path.parent() {
                if !parent.as_os_str().is_empty() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
            }
            let meta_str = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
            fs::write(&meta_path, meta_str)
                .map_err(|e| format!("Failed to write '{}': {}", meta_path.display(), e))?;
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            println!(
                "{}",
                serde_json::json!({
                    "output": out_path_str,
                    "meta": meta_path.to_string_lossy(),
                    "sheet_width": sheet.width,
                    "sheet_height": sheet.height,
                    "frames": meta.frames,
                    "fps": meta.fps,
                    "render_ms": (ms * 100.0).round() / 100.0
                })
            );
            Ok(())
        }
        "sheet" => {
            if args.len() < 2 {
                return Err("Usage: agentsprite sheet <config_or_dir> -o <sheet.png>".to_string());
            }
            let input = &args[1];
            let mut output: Option<String> = None;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "-o" | "--output" => {
                        i += 1;
                        output = Some(args.get(i).ok_or("Missing value for -o")?.clone());
                    }
                    other => return Err(format!("Unknown argument: {}", other)),
                }
                i += 1;
            }
            let out_path = output.ok_or("Missing required -o <sheet.png>")?;
            let t0 = Instant::now();
            let (sheet, count) =
                sheet_runner::render_sheet_from_path_or_config(Some(Path::new(input)), None)?;
            write_png_file(Path::new(&out_path), &sheet)?;
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            println!(
                "{}",
                serde_json::json!({
                    "output": out_path,
                    "width": sheet.width,
                    "height": sheet.height,
                    "tile_count": count,
                    "render_ms": (ms * 100.0).round() / 100.0
                })
            );
            Ok(())
        }
        "analyze" => {
            if args.len() < 2 {
                return Err("Usage: agentsprite analyze <file.png>".to_string());
            }
            let img = read_png_file(Path::new(&args[1]))?;
            let analysis = analyze_image(&img);
            let s = serde_json::to_string_pretty(&analysis).map_err(|e| e.to_string())?;
            println!("{}", s);
            Ok(())
        }
        "materials" => {
            let s = serde_json::to_string_pretty(&materials_catalog_json())
                .map_err(|e| e.to_string())?;
            println!("{}", s);
            Ok(())
        }
        "schema" => {
            let s = serde_json::to_string_pretty(&schema_json()).map_err(|e| e.to_string())?;
            println!("{}", s);
            Ok(())
        }
        "mcp" => run_mcp_server(),
        other => Err(format!(
            "Unknown command '{}'. Run `agentsprite --help`.",
            other
        )),
    }
}

fn main() {
    if let Err(e) = run_cli() {
        eprintln!("Error: {}", e);
        process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::handle_jsonrpc_request;
    use crate::png::{decode_png, encode_png};
    use serde_json::json;

    #[test]
    fn test_png_roundtrip() {
        let mut img = RgbaImage::new(17, 13);
        for y in 0..13 {
            for x in 0..17 {
                img.set_pixel(
                    x,
                    y,
                    [
                        ((x * 15) % 256) as u8,
                        ((y * 19) % 256) as u8,
                        (((x + y) * 11) % 256) as u8,
                        if (x + y) % 3 == 0 { 0 } else { 220 },
                    ],
                );
            }
        }
        let encoded = encode_png(&img).expect("encode_png failed");
        let decoded = decode_png(&encoded).expect("decode_png failed");
        assert_eq!(img, decoded);
    }

    #[test]
    fn test_schema_validation_valid_and_invalid() {
        let valid_json = json!({
            "width": 64,
            "height": 64,
            "ssaa": 2,
            "shapes": [
                { "type": "circle", "radius": 0.5, "material": "gunmetal" }
            ]
        });
        let spec: SpriteSpec = serde_json::from_value(valid_json).unwrap();
        let report = validate_sprite(&spec);
        assert!(report.valid, "Expected valid sprite: {:?}", report.errors);

        let invalid_json = json!({
            "width": 64,
            "height": 64,
            "ssaa": 16,
            "shapes": [
                { "type": "circle", "radius": -0.2, "material": "unobtainium" }
            ]
        });
        let bad_spec: SpriteSpec = serde_json::from_value(invalid_json).unwrap();
        let bad_report = validate_sprite(&bad_spec);
        assert!(!bad_report.valid);
        assert!(bad_report.errors.len() >= 3);
    }

    #[test]
    fn test_sdf_geometry_and_subtract() {
        let spec_json = json!({
            "width": 64,
            "height": 64,
            "ssaa": 2,
            "outline_px": 0.0,
            "shapes": [
                {
                    "type": "rounded_rect",
                    "size": [1.2, 1.2],
                    "radius": 0.1,
                    "z_base": 0.0,
                    "height": 0.3,
                    "bevel": 0.05,
                    "material": "armor_plate"
                },
                {
                    "type": "circle",
                    "radius": 0.25,
                    "op": "subtract",
                    "height": 0.6,
                    "bevel": 0.02
                }
            ]
        });
        let spec: SpriteSpec = serde_json::from_value(spec_json).unwrap();
        let img = render_sprite(&spec, None, None).unwrap();
        let center = img.get_pixel(32, 32);
        assert_eq!(center[3], 0, "Center should be cut through by subtract");
        let plate = img.get_pixel(16, 32);
        assert_eq!(plate[3], 255, "Armor plate should remain opaque");
    }

    #[test]
    fn test_analyze_metrics_and_warnings() {
        let spec_json = json!({
            "width": 64,
            "height": 64,
            "ssaa": 2,
            "shapes": [
                {
                    "type": "regular_polygon",
                    "sides": 8,
                    "radius": 0.65,
                    "z_base": 0.0,
                    "height": 0.28,
                    "bevel": 0.06,
                    "material": "brushed_steel"
                },
                {
                    "type": "circle",
                    "radius": 0.16,
                    "z_base": 0.28,
                    "height": 0.10,
                    "bevel": 0.12,
                    "profile": "dome",
                    "material": "emissive_cyan",
                    "emissive": 1.3
                }
            ]
        });
        let spec: SpriteSpec = serde_json::from_value(spec_json).unwrap();
        let img = render_sprite(&spec, None, None).unwrap();
        let a = analyze_image(&img);
        assert_eq!(a.width, 64);
        assert_eq!(a.height, 64);
        assert_eq!(a.edge_touch_pixels, 0);
        assert!(a.opaque_coverage > 0.25 && a.opaque_coverage < 0.70);
        assert!(a.contrast_on_dark > 2.5);
        assert!(a.emissive_glow_pixels > 10);
    }

    #[test]
    fn test_layers_and_variants() {
        let spec_json = json!({
            "width": 64,
            "height": 64,
            "ssaa": 2,
            "layers": [
                {
                    "name": "base",
                    "shapes": [
                        { "id": "b1", "type": "circle", "radius": 0.6, "z_base": 0.0, "height": 0.2, "material": "armor_plate" }
                    ]
                },
                {
                    "name": "turret",
                    "shapes": [
                        { "id": "t1", "type": "rect", "size": [0.3, 0.3], "z_base": 0.25, "height": 0.2, "material": "olive_paint" }
                    ]
                }
            ],
            "variants": {
                "lv2": {
                    "add_shapes": [
                        { "type": "circle", "radius": 0.15, "z_base": 0.5, "height": 0.1, "material": "emissive_amber" }
                    ]
                }
            }
        });
        let spec: SpriteSpec = serde_json::from_value(spec_json).unwrap();
        let base_only = render_sprite(&spec, Some("base"), None).unwrap();
        let turret_only = render_sprite(&spec, Some("turret"), None).unwrap();
        let lv2 = render_sprite(&spec, None, Some("lv2")).unwrap();

        let a_base = analyze_image(&base_only);
        let a_turret = analyze_image(&turret_only);
        let a_lv2 = analyze_image(&lv2);
        assert!(a_base.opaque_coverage > a_turret.opaque_coverage);
        assert!(a_lv2.emissive_glow_pixels > 0);
    }

    #[test]
    fn test_v1_bezier_stroke_spline_and_smooth_union() {
        let spec_json = json!({
            "width": 64,
            "height": 64,
            "ssaa": 2,
            "render_style": "cel_shaded",
            "outline_px": 0.0,
            "shapes": [
                {
                    "type": "spline_polygon",
                    "points": [[-0.55, 0.25], [-0.40, -0.45], [0.40, -0.45], [0.55, 0.25], [0.0, 0.50]],
                    "z_base": 0.0,
                    "height": 0.35,
                    "bevel": 0.15,
                    "profile": "dome",
                    "material": "slime_green"
                },
                {
                    "type": "bezier_stroke",
                    "points": [[0.25, 0.0], [0.55, -0.15], [0.65, -0.45]],
                    "start_width": 0.22,
                    "end_width": 0.07,
                    "op": "smooth_union",
                    "smoothness": 0.18,
                    "z_base": 0.0,
                    "height": 0.28,
                    "bevel": 0.08,
                    "profile": "round",
                    "material": "slime_green"
                }
            ]
        });
        let spec: SpriteSpec = serde_json::from_value(spec_json).unwrap();
        assert!(validate_sprite(&spec).valid);
        let img = render_sprite(&spec, None, None).unwrap();
        let a = analyze_image(&img);
        assert_eq!(a.edge_touch_pixels, 0);
        assert!(a.opaque_coverage > 0.20);
        // Check smooth bridge between body and curved tail is filled
        let bridge = img.get_pixel(44, 28);
        assert!(bridge[3] > 200, "Smooth union bridge should be opaque, got alpha {}", bridge[3]);
    }

    #[test]
    fn test_v1_pixel_art_no_aa_and_palette() {
        let spec_json = json!({
            "width": 32,
            "height": 32,
            "render_style": "pixel_art",
            "outline_px": 1.0,
            "outline_color": "#0A0D12",
            "palette": ["#0A0D12", "#4A1525", "#B5243A", "#F04E5E", "#FFD6DF"],
            "dither_strength": 0.4,
            "shapes": [
                {
                    "type": "circle",
                    "radius": 0.55,
                    "z_base": 0.0,
                    "height": 0.35,
                    "bevel": 0.45,
                    "profile": "dome",
                    "material": "potion_ruby"
                }
            ]
        });
        let spec: SpriteSpec = serde_json::from_value(spec_json).unwrap();
        assert!(validate_sprite(&spec).valid);
        let img = render_sprite(&spec, None, None).unwrap();

        let allowed: [[u8; 3]; 5] = [
            [0x0A, 0x0D, 0x12],
            [0x4A, 0x15, 0x25],
            [0xB5, 0x24, 0x3A],
            [0xF0, 0x4E, 0x5E],
            [0xFF, 0xD6, 0xDF],
        ];
        let mut opaque_px = 0;
        let mut outline_px = 0;
        for y in 0..32 {
            for x in 0..32 {
                let p = img.get_pixel(x, y);
                // Strictly binary alpha (0 or 255) — zero AA blur!
                assert!(
                    p[3] == 0 || p[3] == 255,
                    "pixel_art must have binary alpha, found {} at ({},{})",
                    p[3],
                    x,
                    y
                );
                if p[3] == 255 {
                    opaque_px += 1;
                    let rgb = [p[0], p[1], p[2]];
                    assert!(
                        allowed.contains(&rgb),
                        "pixel_art color {:?} not in specified palette",
                        rgb
                    );
                    if rgb == [0x0A, 0x0D, 0x12] {
                        outline_px += 1;
                    }
                }
            }
        }
        assert!(opaque_px > 150);
        assert!(outline_px > 20, "Expected crisp 1px outline pixels");
    }

    #[test]
    fn test_v1_seamless_tile_boundary_continuity() {
        let spec_json = json!({
            "width": 64,
            "height": 64,
            "ssaa": 2,
            "seamless": true,
            "seed": 42,
            "outline_px": 0.0,
            "shapes": [
                {
                    "type": "rect",
                    "size": [2.2, 2.2],
                    "z_base": 0.0,
                    "height": 0.25,
                    "bevel": 0.0,
                    "material": "grass_lush",
                    "texture": "grass",
                    "texture_scale": 4.0,
                    "texture_strength": 0.7,
                    "texture_bump": 0.04
                },
                {
                    "type": "circle",
                    "radius": 0.22,
                    "pos": [0.95, 0.0],
                    "z_base": 0.22,
                    "height": 0.14,
                    "bevel": 0.08,
                    "profile": "dome",
                    "material": "stone_cobble",
                    "texture": "stone",
                    "texture_scale": 4.0,
                    "texture_strength": 0.6
                }
            ]
        });
        let spec: SpriteSpec = serde_json::from_value(spec_json).unwrap();
        let img = render_sprite(&spec, None, None).unwrap();

        // Check left/right seam continuity and top/bottom seam continuity
        let mut lr_diff_sum = 0.0f32;
        let mut tb_diff_sum = 0.0f32;
        for i in 0..64 {
            let l = img.get_pixel(0, i);
            let r = img.get_pixel(63, i);
            assert_eq!(l[3], 255);
            assert_eq!(r[3], 255);
            for c in 0..3 {
                lr_diff_sum += (l[c] as f32 - r[c] as f32).abs();
            }

            let t = img.get_pixel(i, 0);
            let b = img.get_pixel(i, 63);
            for c in 0..3 {
                tb_diff_sum += (t[c] as f32 - b[c] as f32).abs();
            }
        }
        let lr_avg = lr_diff_sum / (64.0 * 3.0);
        let tb_avg = tb_diff_sum / (64.0 * 3.0);
        assert!(lr_avg < 14.0, "Left-right seam jump too large: {:.2}", lr_avg);
        assert!(tb_avg < 14.0, "Top-bottom seam jump too large: {:.2}", tb_avg);

        // Also check that the stone placed at x=0.95 wrapped smoothly onto the left edge x=0!
        let wrapped_stone_left = img.get_pixel(1, 32);
        let wrapped_stone_right = img.get_pixel(62, 32);
        let diff_stone: f32 = (0..3)
            .map(|c| (wrapped_stone_left[c] as f32 - wrapped_stone_right[c] as f32).abs())
            .sum::<f32>()
            / 3.0;
        assert!(
            diff_stone < 28.0,
            "Wrapped shape across X seam should match smoothly, avg diff {:.2}",
            diff_stone
        );
    }

    #[test]
    fn test_v1_isometric_render() {
        let spec_json = json!({
            "width": 64,
            "height": 64,
            "ssaa": 2,
            "render_style": "isometric",
            "shapes": [
                {
                    "type": "rect",
                    "size": [1.0, 1.0],
                    "z_base": 0.0,
                    "height": 0.72,
                    "bevel": 0.05,
                    "material": "wood_oak",
                    "texture": "wood_grain",
                    "texture_scale": 4.0
                }
            ]
        });
        let spec: SpriteSpec = serde_json::from_value(spec_json).unwrap();
        let img = render_sprite(&spec, None, None).unwrap();
        let a = analyze_image(&img);
        assert_eq!(a.edge_touch_pixels, 0);
        assert!(a.opaque_coverage > 0.25);
        assert!(a.contrast_on_dark > 2.0);
    }

    #[test]
    fn test_v1_animation_spritesheet_and_metadata() {
        let spec_json = json!({
            "name": "slime_bounce",
            "width": 48,
            "height": 48,
            "ssaa": 2,
            "render_style": "cel_shaded",
            "shapes": [
                {
                    "id": "body",
                    "type": "circle",
                    "radius": 0.45,
                    "pos": [0.0, 0.12],
                    "z_base": 0.0,
                    "height": 0.35,
                    "bevel": 0.35,
                    "profile": "dome",
                    "material": "slime_green"
                }
            ],
            "animation": {
                "frames": 4,
                "fps": 8,
                "loop": true,
                "layout": "strip",
                "tracks": [
                    {
                        "target": "body",
                        "property": "offset_y",
                        "easing": "bounce",
                        "from": 0.0,
                        "to": -0.22
                    },
                    {
                        "target": "body",
                        "property": "scale_y",
                        "easing": "sin",
                        "from": 0.85,
                        "to": 1.12
                    }
                ]
            }
        });
        let spec: SpriteSpec = serde_json::from_value(spec_json).unwrap();
        assert!(validate_sprite(&spec).valid);

        let (sheet, meta) = render_animation_sheet(&spec, None, None, "slime_bounce.png").unwrap();
        assert_eq!(sheet.width, 48 * 4);
        assert_eq!(sheet.height, 48);
        assert_eq!(meta.frames, 4);
        assert_eq!(meta.fps, 8);
        assert_eq!(meta.rects.len(), 4);
        assert_eq!(meta.rects[0].x, 0);
        assert_eq!(meta.rects[3].x, 144);
        assert_eq!(meta.rects[0].duration_ms, 125);

        // Verify frame 0 and frame 2 are visibly different (animation actually moved!)
        let mut diffs = 0usize;
        for y in 0..48 {
            for x in 0..48 {
                if sheet.get_pixel(x, y) != sheet.get_pixel(96 + x, y) {
                    diffs += 1;
                }
            }
        }
        assert!(diffs > 40, "Expected animated frames to differ, only {} px differed", diffs);

        // Verify metadata serializes to valid JSON with expected fields
        let meta_val = serde_json::to_value(&meta).unwrap();
        assert_eq!(meta_val["frame_width"], 48);
        assert_eq!(meta_val["frame_height"], 48);
        assert_eq!(meta_val["loop"], true);
    }

    #[test]
    fn test_v010_backward_compat_examples() {
        let p = Path::new("examples/turret_basic.json");
        if p.exists() {
            let txt = fs::read_to_string(p).unwrap();
            let spec: SpriteSpec = serde_json::from_str(&txt).unwrap();
            assert!(validate_sprite(&spec).valid);
            let mut fast = spec.clone();
            fast.ssaa = 2;
            let img = render_sprite(&fast, None, None).unwrap();
            let a = analyze_image(&img);
            assert_eq!(a.edge_touch_pixels, 0);
            assert!(a.opaque_coverage > 0.35);
        }
    }

    #[test]
    fn test_mcp_jsonrpc_lifecycle() {
        let init_req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": "2024-11-05" }
        });
        let init_resp = handle_jsonrpc_request(&init_req).unwrap();
        assert_eq!(init_resp["result"]["protocolVersion"], "2024-11-05");
        assert_eq!(init_resp["result"]["serverInfo"]["name"], "agentsprite");
        assert_eq!(init_resp["result"]["serverInfo"]["version"], "1.0.0");

        let notif = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        assert!(handle_jsonrpc_request(&notif).is_none());

        let list_req = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" });
        let list_resp = handle_jsonrpc_request(&list_req).unwrap();
        let tools = list_resp["result"]["tools"].as_array().unwrap();
        let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        for expected in [
            "get_schema",
            "list_materials",
            "validate_sprite",
            "render_sprite",
            "render_animation",
            "render_sheet",
            "analyze_png",
        ] {
            assert!(names.contains(&expected), "Missing MCP tool {}", expected);
        }

        let mat_req = json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": { "name": "list_materials", "arguments": {} }
        });
        let mat_resp = handle_jsonrpc_request(&mat_req).unwrap();
        assert_eq!(mat_resp["result"]["isError"], false);
        let text = mat_resp["result"]["content"][0]["text"].as_str().unwrap();
        let parsed: serde_json::Value = serde_json::from_str(text).unwrap();
        assert!(parsed["count"].as_u64().unwrap() >= 20);
        assert_eq!(parsed["procedural_textures"].as_array().unwrap().len(), 6);

        let schema_req = json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": { "name": "get_schema", "arguments": {} }
        });
        let schema_resp = handle_jsonrpc_request(&schema_req).unwrap();
        assert_eq!(schema_resp["result"]["isError"], false);

        let val_req = json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "validate_sprite",
                "arguments": {
                    "sprite": {
                        "width": 64,
                        "height": 64,
                        "shapes": [{ "type": "gear", "outer_radius": 0.5, "material": "brass" }]
                    }
                }
            }
        });
        let val_resp = handle_jsonrpc_request(&val_req).unwrap();
        assert_eq!(val_resp["result"]["isError"], false);
        let val_text = val_resp["result"]["content"][0]["text"].as_str().unwrap();
        let val_parsed: serde_json::Value = serde_json::from_str(val_text).unwrap();
        assert_eq!(val_parsed["valid"], true);
    }
}
