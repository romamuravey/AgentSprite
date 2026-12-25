use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::{json, Value};

use crate::analyze::analyze_image;
use crate::materials::materials_catalog_json;
use crate::png::{read_png_file, write_png_file};
use crate::render::render_sprite;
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

    // Notifications (no id) do not receive a JSON-RPC response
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
            "description": "Return the compact AgentSprite 2.5D SDF sprite JSON schema, coordinate conventions, primitives, modifiers, and a working turret example.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        },
        {
            "name": "list_materials",
            "description": "List all 20 built-in industrial/dieselpunk PBR materials (metals, paints, details, and emissives) with their albedo, metallic, roughness, edge_wear, grain, and emissive parameters.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        },
        {
            "name": "validate_sprite",
            "description": "Validate an AgentSprite JSON specification (either inline object or file path) before rendering.",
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
            "description": "Render an AgentSprite JSON spec (inline or from file) into a studio top-down RGBA PNG with 2.5D normal/bevel shading, AO, shadows, PBR specular, bloom, and silhouette outline, returning quality analysis metrics.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "sprite": { "type": "object", "description": "Inline SpriteSpec JSON object" },
                    "input_path": { "type": "string", "description": "Path to input sprite .json file" },
                    "output_path": { "type": "string", "description": "Destination .png file path" },
                    "layer": { "type": "string", "description": "Optional single layer name to render (e.g. 'base' or 'turret')" },
                    "variant": { "type": "string", "description": "Optional variant name to apply (e.g. 'lv2', 'evo_a')" },
                    "analyze": { "type": "boolean", "description": "Include analyze_png metrics in response (default true)" }
                },
                "required": ["output_path"]
            }
        },
        {
            "name": "render_sheet",
            "description": "Render a batch of sprites/variants/layers and assemble them onto a labeled dark (#0E1218) preview contact-sheet PNG.",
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
            let do_analyze = args
                .get("analyze")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);

            let t0 = Instant::now();
            let img = render_sprite(&spec, layer, variant)?;
            write_png_file(Path::new(out_path_str), &img)?;
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;

            let analysis = if do_analyze {
                Some(analyze_image(&img))
            } else {
                None
            };

            Ok(json!({
                "output_path": out_path_str,
                "width": img.width,
                "height": img.height,
                "layer": layer,
                "variant": variant,
                "render_ms": (elapsed_ms * 100.0).round() / 100.0,
                "analysis": analysis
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
