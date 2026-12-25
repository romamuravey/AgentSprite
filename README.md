# 🎨 AgentSprite

![Rust](https://img.shields.io/badge/Rust-2021-orange?style=for-the-badge&logo=rust&logoColor=white)
![Binary Size](https://img.shields.io/badge/Binary-~497.5%20KB-8b5cf6?style=for-the-badge)
![Zero GUI](https://img.shields.io/badge/Interface-Zero%20GUI%20%2F%20Headless-1f2937?style=for-the-badge)
![PBR 2.5D](https://img.shields.io/badge/Renderer-2.5D%20PBR%20%2B%204x%20SSAA-ec4899?style=for-the-badge)
![MCP Server](https://img.shields.io/badge/MCP%20Server-Built--in%20stdio-009688?style=for-the-badge)
![License](https://img.shields.io/badge/License-MIT-3b82f6?style=for-the-badge)

**AgentSprite** (`agentsprite`) is an ultra-lightweight (~497.5 KB), zero-GUI headless **2.5D SDF PBR sprite renderer**, quality analyzer, and **MCP server** written in Rust specifically for **AI game-dev agents**.

<div align="center">

![AgentSprite Demo Sheet — 128x128 Dieselpunk Turrets](examples/out/demo_sheet.png)

*100% procedurally rendered from declarative JSON — `turret_basic` (composite + split `base`/`turret` layers), `sniper_turret`, `tesla_coil`, and `cryo_cannon`.*

</div>

---

## 🤔 Why AgentSprite?

AI agents struggle with Blender, Photoshop, or Aseprite GUIs, and diffusion models frequently produce inconsistent top-down proportions, blurry alpha edges, misaligned turret pivots, or clashing lighting across asset packs.

**AgentSprite turns sprite authoring into deterministic code + closed-loop QA:**
- **Tiny Standalone Binary** — Compiles to **~497.5 KB** (`509,440 bytes` on Windows x64) with only `serde`, `serde_json`, and `flate2` — zero GPU or runtime dependencies.
- **2.5D Heightmap + Normal + GGX PBR + Bloom**:
  - **4× SSAA** (`512×512` internal supersampling for crisp `128×128` output) with premultiplied box downsampling and clean alpha edges.
  - Automatic **Sobel Normal Maps** from SDF heightfields with `chamfer`, `round`, `dome`, and `flat` bevel profiles.
  - **Cook-Torrance / GGX PBR lighting** with studio HDRI reflections, rim light, automatic metallic **edge wear**, multi-radius **ambient occlusion (AO)**, soft directional cast shadows, and deterministic micro-noise.
  - Two-stage **2D Gaussian Bloom** for emissive cores + anti-aliased silhouette outlines.
- **20 Built-in Industrial / Dieselpunk PBR Materials** + custom material overrides (`armor_plate`, `brushed_steel`, `brass`, `copper`, `olive_paint`, `emissive_cyan`, `emissive_amber`, etc.).
- **Split Layers & Upgrade Variants** — Keep `base` and `turret` layers (plus `lv1`/`lv2`/`lv3`/`evo_a`/`evo_b` upgrades) inside one JSON file and export perfectly centered, pivot-aligned PNGs.
- **Contact Sheets & Closed-Loop Analysis** — Pack full sprite series onto a dark `#0E1218` contact sheet (`sheet`) and verify framing, coverage, dark-background contrast, and zero edge clipping via JSON (`analyze`).
- **Built-in MCP Server** — Native JSON-RPC 2.0 over `stdio` (`agentsprite mcp`) for direct agent tool use.

---

## ⚡ Quick Start

Download the prebuilt `agentsprite.exe` from **[GitHub Releases](../../releases)** (or [build from source](#-building-from-source)), then run:

```bash
# Render a full composite sprite to PNG
agentsprite render examples/turret_basic.json -o examples/out/turret_basic.png

# Export split layers or upgrade variants from the same JSON
agentsprite render examples/turret_basic.json -o examples/out/turret_basic_base.png --layer base
agentsprite render examples/turret_basic.json -o examples/out/turret_basic_turret.png --layer turret
agentsprite render examples/turret_basic.json -o examples/out/turret_basic_lv2.png --variant lv2

# Build a contact sheet from a sheet config or a folder of JSON sprites
agentsprite sheet examples/demo_sheet.json -o examples/out/demo_sheet.png
agentsprite sheet examples/ -o examples/out/all_sprites.png

# Run automated visual quality telemetry on a rendered PNG
agentsprite analyze examples/out/turret_basic.png

# Inspect the 20 built-in PBR materials & compact JSON schema
agentsprite materials
agentsprite schema

# Launch the built-in MCP server over stdio
agentsprite mcp
```

---

## 🔌 MCP Server Integration (`mcp_config.json`)

Add `agentsprite.exe` to Antigravity, Claude Desktop, Cursor, or any MCP-compatible host:

```json
{
  "mcpServers": {
    "agentsprite": {
      "command": "/path/to/agentsprite.exe",
      "args": ["mcp"]
    }
  }
}
```

**Exposed MCP tools (6):**
- `get_schema` — compact JSON sprite schema and minimal example
- `list_materials` — catalog of all 20 built-in PBR materials
- `validate_sprite` — validate sprite JSON before rendering
- `render_sprite` — render inline JSON or a file to PNG with optional quality analysis
- `render_sheet` — batch render and stitch a `#0E1218` contact sheet
- `analyze_png` — inspect framing, coverage, contrast, and emissive telemetry of a PNG

> For a detailed design & framing handbook written for AI agents (safe bounds, 2.5D bevel tips, symmetry/radial arrays, 60/30/10 palettes, QA thresholds), see **[AGENT_GUIDE.md](AGENT_GUIDE.md)**.

---

## 📊 Sample `agentsprite analyze` Output

```bash
$ agentsprite analyze examples/out/turret_basic.png
```

```json
{
  "width": 128,
  "height": 128,
  "opaque_coverage": 0.43,
  "bbox": [17, 11, 110, 110],
  "center_offset_px": [0.0, -3.0],
  "edge_touch_pixels": 0,
  "contrast_on_dark": 3.92,
  "avg_luminance": 0.169,
  "emissive_glow_pixels": 403,
  "warnings": []
}
```

---

## 🛠️ Building from Source

Requires the [Rust toolchain](https://rustup.rs/) (edition 2021).

```bash
# Run all unit & integration tests (schema, SDF, PNG roundtrip, layers/variants, analyze, MCP)
cargo test

# Build size-optimized standalone release binary (~497.5 KB)
cargo build --release
```

Release binary output:
- Windows: `target/release/agentsprite.exe`
- Linux / macOS: `target/release/agentsprite`

---

## 📄 License

Licensed under the [MIT License](LICENSE).

> Check out the companion headless Rust audio/SFX engine: **[AgentDAW](https://github.com/romamuravey/AgentDAW)** 🎛️
