# AgentSprite v1.0.0 — Универсальное руководство для ИИ-агентов

Справочник по созданию 2D-ассетов любого жанра через `AgentSprite` (CLI и MCP-сервер `agentsprite mcp`).

---

## 1. Выбор `render_style` под жанр игры

| Стиль | Когда использовать | Ключевые настройки |
| --- | --- | --- |
| `pbr_25d` | Техника, турели, механизмы, sci-fi/дизельпанк, объёмные тайлы | `ssaa: 4`, `bevel`, `metallic`/`roughness`, `emissive`, `bloom_strength` |
| `cel_shaded` | Персонажи, мобы, монстры, RPG-иконки, стилизованный UI | `cel_bands: 2..3`, `outline_px: 2.0`, `spline_polygon`, `smooth_union`, матовый `roughness: 0.55..0.95` на глазах/коже |
| `pixel_art` | Ретро 16×16 / 32×32 / 64×64 (зелья, мечи, герои, иконки) | Авто-1× без AA, `outline_px: 1.0`, кураторская `palette`, `dither_strength: 0.35..0.48` |
| `isometric` | 2:1 изометрические блоки, ящики, плитки, домики, пропсы | `iso_y_offset: 0.22`, 3D-высота `z_base`..`z_base + height`, трипланарные `texture` (`wood_grain`, `stone`) |

---

## 2. Органика и свободные формы

- **`spline_polygon`**: задайте 5–10 контрольных точек по часовой стрелке — движок построит замкнутую кривую Catmull-Rom (тело слизня, камень, лист, колба, облако).
- **`bezier_stroke`**: 3 точки (квадратичная) или 4 точки (кубическая кривая Безье) с переменной шириной `start_width` → `end_width` (конечности, хвосты, плащи, ростки, клинки, молнии, улыбки).
- **`op: "smooth_union"` / `"smooth_subtract"`**: плавно сращивайте уши, конечности, хвосты или горлышко колбы с основным телом через `smoothness: 0.08..0.18`.

---

## 3. Процедурные текстуры и бесшовные тайлы (`seamless: true`)

- Поддерживаемые процедурные текстуры (`texture` на фигуре или внутри кастомного материала): `stone`, `grass`, `wood_grain`, `fabric`, `water`, `brushed_metal`.
- Управляются полями `seed`, `texture_scale` (частота), `texture_strength` (сила цвета) и `texture_bump` (амплитуда рельефа для нормалей).
- Для 100% бесшовных тайлов задайте **`"seamless": true`**, `"outline_px": 0.0` и целое `texture_scale` (например, `4.0`). Любая фигура, выходящая за край `[-1, 1]`, автоматически завернётся на противоположный край. Проверяйте стык через `--tile-2x2` (CLI) или `tile_2x2: true` (MCP `render_sprite`).

---

## 4. Параметрическая анимация (`animation`) → Спрайтшит + JSON

Добавьте в спрайт секцию `animation` и вызовите `render_animation` (MCP) или `agentsprite animate`:
- Таргетинг `target`: имя `id` фигуры, имя `group` группы фигур, имя `layer` слоя или `"*"` (весь спрайт).
- Свойства: `offset_x`, `offset_y`, `rotation_deg`, `scale_x`, `scale_y`, `scale`, `opacity`, `emissive`.
- Кривые: либо `keyframes: [{ t, value, easing? }]`, либо фазовая пара `from` / `to` + `easing` (`linear`, `ease_in_out`, `sin`, `bounce`) и опциональный `pivot: [x, y]` (например, `[0.0, 0.52]` для squash-and-stretch от земли).
- На выходе создаются готовый PNG (`strip` или `grid`) и `.json` с `frame_width`, `frame_height`, `frames`, `fps`, `loop`, `rects`.

---

## 5. Быстрый цикл самопроверки агента (MCP)

1. `get_schema` / `list_materials` → сверка параметров и доступных текстур.
2. `validate_sprite` → валидация до рендера.
3. `render_sprite` (или `render_animation`) → генерация PNG + встроенный `analyze_png` (`edge_touch_pixels == 0` для не-тайлов, `opaque_coverage` 0.30–0.75, `contrast_on_dark >= 2.5`).
4. `render_sheet` → сборка контакт-шита серии ассетов (поддерживает `pixel_upscale`, `tile_2x2` и `animate: true`).
