# 🎨 AgentSprite

![Rust](https://img.shields.io/badge/Rust-2021-orange?style=for-the-badge&logo=rust&logoColor=white)
![Release](https://img.shields.io/badge/Release-v1.0.0-34d399?style=for-the-badge)
![Binary Size](https://img.shields.io/badge/Binary-~608%20KB-8b5cf6?style=for-the-badge)
![MCP Server](https://img.shields.io/badge/MCP%20Server-7%20Tools%20(stdio)-009688?style=for-the-badge)
![License](https://img.shields.io/badge/License-MIT-3b82f6?style=for-the-badge)

**AgentSprite** (`agentsprite`) is an ultra-lightweight (~608 KB), zero-GUI, universal headless **2D/2.5D SDF sprite, tile, and animation renderer** + **MCP server** written in pure Rust for **AI agents**.

<div align="center">

![AgentSprite v1.0.0 Multi-Style Showcase](examples/v1_showcase_sheet.png)

*100% procedurally rendered from declarative JSON — Cel-Shaded character + 4-frame idle animation strip, crisp 32×32 Pixel Art, 2×2 Seamless Cobble/Grass Tile, True 2:1 Isometric Crate, and 2.5D GGX PBR Turret.*

</div>

---

## ✨ v1.0.0 Rendering Styles & Capabilities

| Mode / Feature | Details |
| --- | --- |
| **`pbr_25d`** | 4× SSAA heightmap, automatic Sobel Normal Maps, metallic Edge Wear, multi-radius AO, soft directional shadows, Cook-Torrance/GGX PBR + studio HDRI, 2D Gaussian Bloom, and anti-aliased silhouette outlines. |
| **`pixel_art`** | Crisp 1× zero-AA rendering at `16×16` / `32×32` / `64×64`, curated `palette` quantization, Bayer 4×4 dithering, and clean 1px pixel outlines. |
| **`cel_shaded`** | 2–3 stylized lighting bands (`cel_bands`), crisp specular & rim highlights, ink outlines, organic `spline_polygon` (Catmull-Rom), variable-width `bezier_stroke`, and polynomial `smooth_union` / `smooth_subtract`. |
| **`isometric`** | True 2:1 isometric 3D extrusion of any SDF primitive with 3-face shading and triplanar procedural textures. |
| **Seamless Tiles (`seamless: true`)** | Periodic coordinate wrapping across shapes, normals, AO, bloom, and 6 deterministic procedural textures (`stone`, `grass`, `wood_grain`, `fabric`, `water`, `brushed_metal`) + `--tile-2x2` seam verification. |
| **Animation Sprite Sheets (`animate`)** | Parametric keyframe & phase animation (`offset`, `rotation_deg`, `scale`, `opacity`, `emissive`, pivot squash-and-stretch) exporting `strip` or `grid` PNGs + `.json` frame metadata ready for **Unity, Godot, and Aseprite**. |
| **28 Materials & QA Analyzer** | 20 industrial/dieselpunk + 8 organic/fantasy PBR materials, split `layers` & upgrade `variants`, contact `sheet` builder, and automated `analyze` telemetry (`opaque_coverage`, `edge_touch_pixels`, `contrast_on_dark`, `warnings`). |

---

## ⚡ Quick MCP Setup (10 seconds)

Download `agentsprite.exe` from **[GitHub Releases v1.0.0](https://github.com/romamuravey/AgentSprite/releases/tag/v1.0.0)** (or build with `cargo build --release`) and drop this block into **Claude Desktop**, **Cursor**, **Windsurf**, or **Antigravity**:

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

**Exposed MCP tools (7):** `get_schema`, `list_materials`, `validate_sprite`, `render_sprite`, `render_animation`, `render_sheet`, `analyze_png`.

> See **[AGENT_GUIDE.md](AGENT_GUIDE.md)** for the AI agent handbook (style recipes, organic curves, seamless tiling, animation curves, QA thresholds).

---

## 🖼️ v1.0 Showcase Examples

Explore all declarative JSON examples in [`examples/v1_showcase/`](examples/v1_showcase/):

| Example | Style |
| --- | --- |
| [`cel_slime.json`](examples/v1_showcase/cel_slime.json) | `cel_shaded` organic character (`spline_polygon` + `smooth_union`) with 4-frame squash-and-stretch idle `animation` |
| [`pixel_potion.json`](examples/v1_showcase/pixel_potion.json) & [`pixel_sword.json`](examples/v1_showcase/pixel_sword.json) | `pixel_art` 32×32 zero-AA icons with custom palettes & Bayer dithering |
| [`seamless_cobble_grass.json`](examples/v1_showcase/seamless_cobble_grass.json) | `seamless: true` tileable ground texture (`stone` + `grass`) verified with `--tile-2x2` |
| [`iso_crate.json`](examples/v1_showcase/iso_crate.json) | True 2:1 `isometric` wood-and-iron crate with triplanar `wood_grain` |
| [`turret_basic.json`](examples/turret_basic.json) (+ [`demo_sheet.png`](examples/out/demo_sheet.png)) | `pbr_25d` top-down dieselpunk turrets with split `base`/`turret` layers & upgrade `variants` |

---

## 🖥️ CLI Quick Start

```bash
# Render any style (pbr_25d / cel_shaded / pixel_art / isometric)
agentsprite render examples/v1_showcase/iso_crate.json -o out/iso_crate.png

# Render split layers or upgrade variants
agentsprite render examples/turret_basic.json -o out/base.png --layer base
agentsprite render examples/turret_basic.json -o out/turret_lv2.png --variant lv2

# Render a seamless tile + 2x2 seam verification preview
agentsprite render examples/v1_showcase/seamless_cobble_grass.json -o out/tile.png
agentsprite render examples/v1_showcase/seamless_cobble_grass.json -o out/tile_2x2.png --tile-2x2

# Render parametric animation -> sprite sheet PNG + frame metadata JSON
agentsprite animate examples/v1_showcase/cel_slime.json -o out/cel_slime_anim.png

# Stitch a contact sheet & inspect quality telemetry
agentsprite sheet examples/v1_showcase/showcase_sheet.json -o examples/v1_showcase_sheet.png
agentsprite analyze out/iso_crate.png

# Inspect all 28 materials, schema, or start stdio MCP server
agentsprite materials
agentsprite schema
agentsprite mcp
```

---

## 🛠️ Building from Source

Requires the [Rust toolchain](https://rustup.rs/) (edition 2021):

```bash
cargo test
cargo build --release
```

Release binary: `target/release/agentsprite.exe` (Windows, **~608 KB**) or `target/release/agentsprite` (Linux / macOS).

---

## 🤝 Companion MCP Tool — Full Creative Suite for AI Agents

Pair **AgentSprite** with **[AgentDAW](https://github.com/romamuravey/AgentDAW)** to give your AI agent a complete, zero-GUI, sub-1.2 MB Rust creative suite for **2D/2.5D game art + game audio**:

| Tool | Purpose | Binary |
| --- | --- | --- |
| **🎨 AgentSprite** *(this repo)* | Universal headless 2D/2.5D SDF renderer: PBR, pixel art, cel-shaded, isometric, seamless tiles & sprite-sheet animations | ~608 KB |
| **[🎛️ AgentDAW](https://github.com/romamuravey/AgentDAW)** | Universal headless DAW, `.sf2` sampler, physical modeling, chiptune, MIDI, SFX & mix analyzer | ~574.5 KB |

---

## 📄 License

Licensed under the [MIT License](LICENSE).
