use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::{json, Value};

use crate::analyze::analyze_image;
use crate::animate::render_animation_sheet;
use crate::materials::materials_catalog_json;
use crate::png::{read_png_file, write_png_file};
use crate::render::{render_sprite, tile_image_2x2};
use crate::schema::{schema_json, validate_sprite, SheetConfig, SpriteSpec};
use crate::sheet_runner::render_sheet_from_path_or_config;

pub fn run_mcp_server() -> Result<(), String> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();

    for line_res in stdin.lock().lines() {
        let line = match line_res {
            Ok(l) => l,
            Err(e) => return Err(format!("MCP stdin read error: {}", e)),
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {}", e) }
                });
                writeln!(out, "{}", err_resp).map_err(|e| e.to_string())?;
                out.flush().map_err(|e| e.to_string())?;
                continue;
            }
        };

        if let Some(resp) = handle_jsonrpc_request(&req) {
            writeln!(out, "{}", resp).map_err(|e| e.to_string())?;
            out.flush().map_err(|e| e.to_string())?;
        }
    }

    Ok(())
}

pub fn handle_jsonrpc_request(req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or(Value::Null);

    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let id = id.unwrap_or(Value::Null);

    match method {
        "initialize" => {
            let client_ver = params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("2024-11-05");
            Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": client_ver,
                    "capabilities": {
                        "tools": {}
                    },
                    "serverInfo": {
                        "name": "agentsprite",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }
            }))
        }
        "ping" => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {}
        })),
        "tools/list" => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "tools": tool_definitions()
            }
        })),
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));

            let (is_error, payload) = match dispatch_tool(name, &args) {
                Ok(val) => (false, serde_json::to_string_pretty(&val).unwrap_or_default()),
                Err(msg) => (true, json!({ "error": msg }).to_string()),
            };

            Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "content": [
                        { "type": "text", "text": payload }
                    ],
                    "isError": is_error
                }
            }))
        }
        _ => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {
                "code": -32601,
                "message": format!("Method not found: {}", method)
            }
        })),
    }
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "get_schema",
            "description": "Return the AgentSprite v1.0.0 universal 2D/2.5D SDF sprite JSON schema: all 14 primitives (including bezier_stroke, spline_polygon), smooth CSG (smooth_union/smooth_subtract), render_style (pbr_25d, pixel_art, cel_shaded, isometric), procedural textures, seamless tiling, and parametric animation.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        },
        {
            "name": "list_materials",
            "description": "List all built-in PBR and stylized materials (industrial metals, paints, emissives, and organic/fantasy presets) plus the 6 deterministic procedural surface textures (stone, grass, wood_grain, fabric, water, brushed_metal).",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        },
        {
            "name": "validate_sprite",
            "description": "Validate an AgentSprite v1.0.0 JSON specification (inline object or file path), checking primitives, smooth CSG, palette, render_style, seamless config, and animation tracks.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sprite": { "type": "object", "description": "Inline SpriteSpec JSON object" },
                    "path": { "type": "string", "description": "Path to a sprite .json file on disk" }
                }
            }
        },
        {
            "name": "render_sprite",
            "description": "Render an AgentSprite JSON spec (inline or file) into an RGBA PNG in any render_style (pbr_25d, pixel_art, cel_shaded, isometric), with optional layer, variant, 2x2 seamless tile preview, and quality analysis metrics.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sprite": { "type": "object", "description": "Inline SpriteSpec JSON object" },
                    "input_path": { "type": "string", "description": "Path to input sprite .json file" },
                    "output_path": { "type": "string", "description": "Destination .png file path" },
                    "layer": { "type": "string", "description": "Optional single layer name to render (e.g. 'base' or 'turret')" },
                    "variant": { "type": "string", "description": "Optional variant name to apply (e.g. 'lv2', 'evo_a')" },
                    "tile_2x2": { "type": "boolean", "description": "If true, outputs a 2x2 tiled seamless verification PNG (default false)" },
                    "analyze": { "type": "boolean", "description": "Include analyze_png metrics in response (default true)" }
                },
                "required": ["output_path"]
            }
        },
        {
            "name": "render_animation",
            "description": "Render a parametric frame-by-frame animation from a sprite JSON 'animation' section into a PNG spritesheet (strip or grid) plus companion Unity/Godot/Aseprite-ready frame metadata .json.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sprite": { "type": "object", "description": "Inline SpriteSpec JSON object containing an 'animation' section" },
                    "input_path": { "type": "string", "description": "Path to input sprite .json file containing an 'animation' section" },
                    "output_path": { "type": "string", "description": "Destination spritesheet .png file path" },
                    "meta_path": { "type": "string", "description": "Optional companion metadata .json path (defaults to output_path with .json extension)" },
                    "layer": { "type": "string", "description": "Optional single layer name to animate" },
                    "variant": { "type": "string", "description": "Optional variant name to apply" }
                },
                "required": ["output_path"]
            }
        },
        {
            "name": "render_sheet",
            "description": "Render a batch of multi-style sprites, variants, 2x2 seamless tile checks, upscaled pixel art, or animation strips onto a labeled dark (#0E1218) contact-sheet PNG.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input_path": { "type": "string", "description": "Directory of sprite .json files, a sheet config .json, or a single sprite .json with variants/layers" },
                    "sheet": { "type": "object", "description": "Inline SheetConfig JSON object (alternative to input_path)" },
                    "base_dir": { "type": "string", "description": "Optional base directory for resolving relative sprite paths in inline sheet config" },
                    "output_path": { "type": "string", "description": "Destination contact-sheet .png file path" }
                },
                "required": ["output_path"]
            }
        },
        {
            "name": "analyze_png",
            "description": "Analyze a rendered PNG sprite and return framing, coverage, edge touch, contrast on dark (#0E1218), luminance, emissive glow pixel count, and quality warnings.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Path to PNG file to analyze" }
                },
                "required": ["path"]
            }
        }
    ])
}

fn load_sprite_arg(args: &Value, path_key: &str) -> Result<SpriteSpec, String> {
    if let Some(obj) = args.get("sprite") {
        if !obj.is_null() {
            return serde_json::from_value(obj.clone())
                .map_err(|e| format!("Invalid inline sprite JSON: {}", e));
        }
    }
    if let Some(p) = args.get(path_key).and_then(|v| v.as_str()) {
        let text = std::fs::read_to_string(p)
            .map_err(|e| format!("Failed to read '{}': {}", p, e))?;
        return serde_json::from_str(&text)
            .map_err(|e| format!("Failed to parse '{}': {}", p, e));
    }
    Err(format!("Provide either 'sprite' object or '{}' file path", path_key))
}

fn default_meta_path(png_path: &Path) -> PathBuf {
    let mut p = png_path.to_path_buf();
    p.set_extension("json");
    p
}

fn dispatch_tool(name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "get_schema" => Ok(schema_json()),
        "list_materials" => Ok(materials_catalog_json()),
        "validate_sprite" => {
            let spec = load_sprite_arg(args, "path")?;
            let report = validate_sprite(&spec);
            serde_json::to_value(report).map_err(|e| e.to_string())
        }
        "render_sprite" => {
            let spec = load_sprite_arg(args, "input_path")?;
            let report = validate_sprite(&spec);
            if !report.valid {
                return Err(format!("Validation failed: {:?}", report.errors));
            }
            let out_path_str = args
                .get("output_path")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'output_path'")?;
            let layer = args.get("layer").and_then(|v| v.as_str());
            let variant = args.get("variant").and_then(|v| v.as_str());
            let do_tile = args
                .get("tile_2x2")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let do_analyze = args
                .get("analyze")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);

            let t0 = Instant::now();
            let rendered = render_sprite(&spec, layer, variant)?;
            let out_img = if do_tile {
                tile_image_2x2(&rendered)
            } else {
                rendered
            };
            write_png_file(Path::new(out_path_str), &out_img)?;
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;

            let analysis = if do_analyze {
                Some(analyze_image(&out_img))
            } else {
                None
            };

            Ok(json!({
                "output_path": out_path_str,
                "width": out_img.width,
                "height": out_img.height,
                "render_style": spec.render_style,
                "layer": layer,
                "variant": variant,
                "tile_2x2": do_tile,
                "render_ms": (elapsed_ms * 100.0).round() / 100.0,
                "analysis": analysis
            }))
        }
        "render_animation" => {
            let spec = load_sprite_arg(args, "input_path")?;
            let report = validate_sprite(&spec);
            if !report.valid {
                return Err(format!("Validation failed: {:?}", report.errors));
            }
            let out_path_str = args
                .get("output_path")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'output_path'")?;
            let out_path = Path::new(out_path_str);
            let meta_path = args
                .get("meta_path")
                .and_then(|v| v.as_str())
                .map(PathBuf::from)
                .unwrap_or_else(|| default_meta_path(out_path));
            let layer = args.get("layer").and_then(|v| v.as_str());
            let variant = args.get("variant").and_then(|v| v.as_str());
            let image_name = out_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(out_path_str);

            let t0 = Instant::now();
            let (sheet_img, meta) = render_animation_sheet(&spec, layer, variant, image_name)?;
            write_png_file(out_path, &sheet_img)?;
            if let Some(parent) = meta_path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
            }
            let meta_json = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
            std::fs::write(&meta_path, meta_json)
                .map_err(|e| format!("Failed to write '{}': {}", meta_path.display(), e))?;
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;

            Ok(json!({
                "output_path": out_path_str,
                "meta_path": meta_path.to_string_lossy(),
                "render_ms": (elapsed_ms * 100.0).round() / 100.0,
                "metadata": meta
            }))
        }
        "render_sheet" => {
            let out_path_str = args
                .get("output_path")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'output_path'")?;
            let t0 = Instant::now();
            let (sheet_img, tile_count) = if let Some(sheet_val) = args.get("sheet") {
                if !sheet_val.is_null() {
                    let cfg: SheetConfig = serde_json::from_value(sheet_val.clone())
                        .map_err(|e| format!("Invalid sheet config: {}", e))?;
                    let base_dir = args
                        .get("base_dir")
                        .and_then(|v| v.as_str())
                        .map(PathBuf::from)
                        .unwrap_or_else(|| PathBuf::from("."));
                    render_sheet_from_path_or_config(None, Some((cfg, base_dir)))?
                } else {
                    let in_path = args
                        .get("input_path")
                        .and_then(|v| v.as_str())
                        .ok_or("Provide 'input_path' or 'sheet'")?;
                    render_sheet_from_path_or_config(Some(Path::new(in_path)), None)?
                }
            } else {
                let in_path = args
                    .get("input_path")
                    .and_then(|v| v.as_str())
                    .ok_or("Provide 'input_path' or 'sheet'")?;
                render_sheet_from_path_or_config(Some(Path::new(in_path)), None)?
            };
            write_png_file(Path::new(out_path_str), &sheet_img)?;
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            Ok(json!({
                "output_path": out_path_str,
                "width": sheet_img.width,
                "height": sheet_img.height,
                "tile_count": tile_count,
                "render_ms": (elapsed_ms * 100.0).round() / 100.0
            }))
        }
        "analyze_png" => {
            let p = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or("Missing required 'path'")?;
            let img = read_png_file(Path::new(p))?;
            let analysis = analyze_image(&img);
            serde_json::to_value(analysis).map_err(|e| e.to_string())
        }
        other => Err(format!("Unknown tool: {}", other)),
    }
}
