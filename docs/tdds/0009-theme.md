# 0009 Theme: tako's light and dark look, from the mockups

**Status:** Accepted · 2026-12-21

## Context

The app draws with gpui-component's default theme. It follows the mockups' layout, but not their colors, type, or sizes. This TDD plans tako's own theme, in light and dark, and the shared parts every screen uses. It covers issue #130, and plans how #131 restyles the app shell and the session view with it.

What @andresousadotpt decided on 2026-12-20:

- tako ships **light and dark**. The mockups are light only, so this TDD makes the dark values from the same [color roles](#color-roles).
- You pick the appearance in the first-run notice (#15), and in Settings › General: `appearance` in `settings.yaml` is `light`, `dark`, or `system` (same as macOS). See [Onboarding](../product/onboarding.md#first-run) and [Settings](../product/settings.md#general).
- The app must look like the mockups, not only follow their layout.

What @andresousadotpt decided on 2026-12-21, in #132:

- **Faint text uses `muted`.** It passes AA, so it looks a little darker than the mockups. See [Contrast](#contrast).
- **Fonts:** tako bundles Inter and JetBrains Mono as the defaults, and you can pick any font on your Mac instead. [ADR 0015](../adrs/0015-license.md) gets a line for OFL-1.1. See [Fonts](#fonts).
- **The dark palette** is approved from the `make previews` renders. No dark mockup first.
- **Repo badge colors** stay a hash for now. #136 lets you pick one on the Repos page later.
- **The permission prompt** gets a mockup first (#137). Then #131 builds it. Screens 37 and 38 draw it.
- **Session groups** come from each session's state in `session.list` (#134).
- **Ask an agent:** #135 builds what the button opens.

It follows these docs:

| Doc                                                    | What it decides for this build                                                                      |
| ------------------------------------------------------ | --------------------------------------------------------------------------------------------------- |
| [ADR 0001](../adrs/0001-app-shell.md)                  | GPUI 0.3.0 and gpui-component 1.2.0, pinned                                                         |
| [ADR 0015](../adrs/0015-license.md)                    | Third-party parts keep their own license. tako credits them in the About window                     |
| [TDD 0004](0004-tests.md)                              | UI tests on GPUI's test platform. Screenshot tests are a non-goal                                   |
| [TDD 0008](0008-session-view.md)                       | The session view's parts: header, arm chips, transcript, permission prompt, composer                |
| [TDD 0001](0001-token-use.md#ui)                       | The context ring: amber at 80%, the numbers on hover                                                |
| [Design](../../design/README.md)                       | Familiar shell, neutral greys, one tako blue. Inter for UI, JetBrains Mono for code                 |
| [Shared parts](../../design/previews/shared/parts.png) | Colors, type, buttons, toggle, dropdown, model cell, context ring and card, error with Ask an agent |

Facts this design starts from, read on 2026-12-21:

- **The mockup values come from the file, not the PNGs.** `design/mockups.figcraft` is a zip that holds `document.json`. A script read every fill, stroke, font, radius, gap, padding, and shadow from it. No FigCraft tool was needed.
- **The mockups use more colors than the 14 swatches** on the Shared page. Text alone uses 6 greys (`#18181B`, `#27272A`, `#3F3F46`, `#52525B`, `#71717A`, `#A1A1AA`). Repo badges use 4 color pairs. Most come from Tailwind's zinc, violet, teal, and orange scales.
- **Buttons use 12 px text,** not the 13 px the type sample says: Primary is Inter SemiBold 12, Secondary is Inter Regular 12.
- **Most single-line text uses Figma's "auto" line height,** about 1.21 × the size (13 px → 16 px). Paragraphs set their own: 14 px text on 21 or 22 px. GPUI's default line height is 1.618 × the size, so tako must set it, or every row grows.
- **gpui-component's theme** holds 136 colors in `ThemeColor`, plus `font_family`, `mono_font_family`, `font_size`, `radius`, `radius_lg`, and `shadow`. `Theme::change(mode)` loads the `ThemeConfig` held in `light_theme` or `dark_theme` and refreshes every window. A `ThemeConfig` field it doesn't set falls back to gpui-component's default for that mode.
- **gpui-component's widgets read the theme,** not tako's roles. `Button::primary()` paints `button_primary`. `Switch` paints `primary` when on, unless you pass `.color(…)`. Button heights are fixed per size (24, 32 px), and `Button` takes `Styled` overrides.
- **GPUI loads bundled fonts** with `cx.text_system().add_fonts(Vec<Cow<'static, [u8]>>)`. GPUI's own examples pass `include_bytes!` of static TTF files, one file per weight.
- **GPUI can force the app's appearance:** `cx.set_window_appearance(Some(Dark))` sets `NSApp.appearance`, so the window frame, menus, and scrollbars match the theme. `None` follows macOS again.
- **GPUI can render a view to an image with no window on screen.** `HeadlessAppContext` with `gpui_platform::current_headless_renderer()` (Metal on macOS) and a real text system returns an `RgbaImage` from `capture_screenshot`. `window.painted_quads()` lists every painted box and its color. Both are behind GPUI's `test-support` feature.
- **The app doesn't use gpui-component's `Root`.** `Root` sets the window's rem size to `theme.font_size`. Today the rem stays at GPUI's 16 px.

## Goals

- The app draws with tako's palette, Inter, and JetBrains Mono, in light and dark (#130).
- You can pick your own UI font and code font in Settings › General, and the app switches with no restart.
- Switching `appearance` in `settings.yaml`, View › Appearance, or macOS changes every window in the next frame, with no restart.
- Every text color passes WCAG AA (4.5:1) on every background it sits on, in both modes, and a unit test proves it. Disabled text is the only exception.
- The shared parts match [parts.png](../../design/previews/shared/parts.png) side by side (#130).
- The app shell and the session view match screens [1](../../design/previews/ship-a-feature/1-workspace.png) and [8](../../design/previews/ship-a-feature/8-new-session.png) side by side, in light and dark (#131).
- Start stays inside the [speed budget](../adrs/README.md#speed-budget).

## Non-goals

- **Themes for the app you can add or edit.** tako ships its two themes, light and dark. Only the colors of code have a picker and your own files: the syntax themes in [TDD 0012](0012-editor.md#syntax-themes).
- **Your own accent color.** tako blue only.
- **Pixel tests in CI.** The [visual check](#visual-check) writes PNGs for a person to compare. Nothing fails on a pixel difference. TDD 0004's non-goal stands.
- **High-contrast and larger text modes.** Later, from macOS's settings.
- **Screens other than 1 and 8.** Each later UI issue restyles its own screen with these parts.
- **The parts that later issues own:** the confidence picker (#53), and the tour card and the checklist (#16).

## Design

```
 settings.yaml ─────┐
 View › Appearance ─┼─► appearance.rs ─► theme::apply ─┬─► Theme::change ─► every window
 macOS ─────────────┘                                  ├─► cx.set_window_appearance (frame, menus)
                                                       └─► cx.palette(): LIGHT or DARK ─► tako's parts
```

One palette in Rust code holds every color role, with a light and a dark value. tako builds gpui-component's two `ThemeConfig`s from it, so gpui-component's widgets and tako's own parts read the same values.

### Parts

| Part         | File in `crates/app/src`   | Job                                                                                                                                                    |
| ------------ | -------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Palette      | `theme/palette.rs`         | The color roles, as `const LIGHT` and `const DARK`. No GPUI                                                                                            |
| Contrast     | `theme/contrast.rs`        | WCAG contrast ratio of two colors, and the list of text pairs the parts use. No GPUI                                                                   |
| Type scale   | `theme/type_scale.rs`      | The text roles: font, weight, size, line height                                                                                                        |
| Fonts        | `theme/fonts.rs`           | The bundled font files, loaded once at start                                                                                                           |
| Components   | `theme/components.rs`      | Build gpui-component's light and dark `ThemeConfig` from the palette                                                                                   |
| Off field    | `theme/off_field.rs`       | How a text field or a dropdown looks while you can't change it                                                                                         |
| Syntax theme | `theme/syntax/`            | tako's colors for code and the other built-in ones, in Zed's format, for gpui-component's `highlight_theme` ([TDD 0012](0012-editor.md#syntax-themes)) |
| Theme        | `theme/mod.rs`             | `init`, `apply`, and `cx.palette()`                                                                                                                    |
| Appearance   | `appearance.rs` (exists)   | Reads the setting and macOS, keeps the last appearance, and calls `theme::apply`                                                                       |
| Shared parts | `parts/*.rs`               | The reusable views in [Shared parts](#shared-parts)                                                                                                    |
| Parts sheet  | `parts/sheet.rs`           | A dev-only view that draws every shared part, for the visual check. `tako-app --parts-sheet` opens it                                                  |
| Previews     | `previews.rs` (tests only) | Renders the parts sheet and screens 1 and 8 to PNGs, with no window. See [Visual check](#visual-check)                                                 |

### Color roles

A **color role** names one use of a color, like `muted` or `error_box`. Parts ask for a role, never for a hex value. Light values come from the mockups. Dark values are new: tako's, made from the same roles.

**Surfaces**

| Role            | Used for                                                                                 | Light     | Dark      |
| --------------- | ---------------------------------------------------------------------------------------- | --------- | --------- |
| `background`    | Window, thread, inputs, secondary buttons                                                | `#FFFFFF` | `#18181B` |
| `sidebar`       | Sidebar                                                                                  | `#F7F7F8` | `#111113` |
| `subtle`        | Panel heads, the arms row, the terminal peek                                             | `#FAFAFA` | `#1E1E22` |
| `raised`        | Cards, menus, popovers                                                                   | `#FFFFFF` | `#1F1F23` |
| `fill`          | Your message, composer chips, folder chips, a menu row you hover                         | `#F4F4F5` | `#27272A` |
| `nav_highlight` | The selected sidebar row, and the other uses of a name in the editor                     | `#E9E9EC` | `#2C2C31` |
| `border`        | Lines between panes, cards, chips, key caps, and the quiet tag                           | `#E4E4E7` | `#2E2E33` |
| `border_strong` | Input and dropdown borders, the toggle when off                                          | `#D4D4D8` | `#3F3F46` |
| `dim`           | Over the workspace, behind the command palette and a question: 25% in light, 50% in dark | `#18181B` | `#000000` |

**Text**

| Role        | Used for                                                                       | Light     | Dark      |
| ----------- | ------------------------------------------------------------------------------ | --------- | --------- |
| `text`      | Titles, body, values                                                           | `#18181B` | `#F4F4F5` |
| `text_soft` | Nav labels, the model cell, secondary button labels                            | `#3F3F46` | `#D4D4D8` |
| `label`     | Form labels, folder names in chips, `muted` text on `fill` and `nav_highlight` | `#52525B` | `#B4B4BB` |
| `muted`     | Detail, hints, counts, placeholders, section headings                          | `#71717A` | `#A1A1AA` |
| `faint`     | Disabled text, and the circle of a radio you didn't pick                       | `#A1A1AA` | `#71717A` |

**tako blue and primary**

| Role             | Used for                                                                                                    | Light                                      | Dark                                       |
| ---------------- | ----------------------------------------------------------------------------------------------------------- | ------------------------------------------ | ------------------------------------------ |
| `primary`        | The primary button and the send button: black in light, near-white in dark                                  | `#18181B`                                  | `#F4F4F5`                                  |
| `primary_text`   | Text on `primary`, and on an `error` button                                                                 | `#FFFFFF`                                  | `#18181B`                                  |
| `tako_blue`      | Fills: toggle on, the picked segment, the context ring, a key cap you picked                                | `#1C4D8D`                                  | `#2F64B0`                                  |
| `on_tako_blue`   | Text on `tako_blue`                                                                                         | `#FFFFFF`                                  | `#FFFFFF`                                  |
| `tako_blue_text` | Blue text and links: "1 guess for you", the guess card's head                                               | `#1C4D8D`                                  | `#8DB8EE`                                  |
| `active`         | The selected arm chip's border and dot, the focus ring, your row in the folder menu                         | `#4988C4`                                  | `#6A9FDA`                                  |
| `ice`            | The guess card, the tour's "Try it" box, the text you compose in a terminal, the picked row of a radio list | `#F3F9FC`                                  | `#15202B`                                  |
| `known`          | The brain map, from level 2 to level 5. An area you don't know is `subtle`                                  | `#BDE8F5`, `#4988C4`, `#1C4D8D`, `#0F2854` | `#1F3D57`, `#2F64B0`, `#4988C4`, `#8DB8EE` |
| `on_known`       | Text on `known`, from level 2 to level 5                                                                    | `#1C4D8D`, then `#FFFFFF`                  | `#BFD8F5` twice, then `#0C1624` twice      |
| `ice_strong`     | The guess card's border, the "Reader suggests it" tag, and the highlight behind text you select             | `#BDE8F5`                                  | `#1F3D57`                                  |

**Status**

| Role                 | Used for                                          | Light     | Dark      |
| -------------------- | ------------------------------------------------- | --------- | --------- |
| `error`              | Error text, "1 failed", the red button            | `#B91C1C` | `#F87171` |
| `error_box`          | The error box                                     | `#FEF2F2` | `#2A1416` |
| `removed_word`       | Behind a changed word on a removed line           | `#FBD3D3` | `#472123` |
| `error_border`       | The error box's border                            | `#FECACA` | `#5F2124` |
| `soon`               | "Soon", "1 stuck", the ring near the limit        | `#B45309` | `#FBBF24` |
| `soon_badge`         | The "Soon" badge, the ring's track near the limit | `#FEF3C7` | `#3A2A0C` |
| `soon_box`           | Behind a stage that needs you                     | `#FFFBEB` | `#2A2010` |
| `soon_border`        | The border of that stage                          | `#F59E0B` | `#B7791F` |
| `success`            | "PR ready", a step that's done                    | `#15803D` | `#4ADE80` |
| `success_box`        | The success box                                   | `#F0FDF4` | `#0F2A1A` |
| `success_border`     | The border of a stage that's done                 | `#BBF7D0` | `#22543A` |
| `added_word`         | Behind a changed word on an added line            | `#CFF3DA` | `#153C24` |
| `log_box`            | The box behind a log                              | `#18181B` | `#111113` |
| `log_text`           | Text on `log_box`                                 | `#E4E4E7` | `#E4E4E7` |
| `log_selection`      | Behind selected text on `log_box`                 | `#1F3D57` | `#1F3D57` |
| `log_muted`          | "34 earlier lines", the log's scroll bar          | `#A1A1AA` | `#A1A1AA` |
| `log_control`        | A button on `log_box`                             | `#27272A` | `#27272A` |
| `log_control_border` | The border of that button                         | `#52525B` | `#52525B` |
| `log_control_text`   | Text on that button                               | `#F4F4F5` | `#F4F4F5` |
| `log_track`          | The scroll bar's track, and that button on hover  | `#3F3F46` | `#3F3F46` |
| `band`               | Behind the no-AI drill's card and its clock       | `#18181B` | `#09090B` |
| `band_text`          | Text on `band`                                    | `#FFFFFF` | `#F4F4F5` |
| `band_control`       | A button on `band`                                | `#2E2E33` | `#2E2E33` |
| `band_blue`          | "NO-AI DRILL", and the line of the time left      | `#8DB8EE` | `#8DB8EE` |
| `band_soon`          | The clock when the time is up                     | `#FBBF24` | `#FBBF24` |
| `band_success`       | The check of a test that passed                   | `#4ADE80` | `#4ADE80` |

**Terminal.** The 16 colors a program can pick, from [screen 69](../../design/previews/terminal/69-colors.png). Each is a role, like `terminal_red` and `terminal_bright_red`:

| Color   | Light     | Light, bright | Dark      | Dark, bright |
| ------- | --------- | ------------- | --------- | ------------ |
| Black   | `#18181B` | `#71717A`     | `#52525B` | `#A1A1AA`    |
| Red     | `#B91C1C` | `#DC2626`     | `#F87171` | `#FCA5A5`    |
| Green   | `#15803D` | `#047857`     | `#4ADE80` | `#86EFAC`    |
| Yellow  | `#A16207` | `#B45309`     | `#FBBF24` | `#FCD34D`    |
| Blue    | `#1C4D8D` | `#2563EB`     | `#8DB8EE` | `#BFDBFE`    |
| Magenta | `#A21CAF` | `#C026D3`     | `#F0ABFC` | `#F5D0FE`    |
| Cyan    | `#0E7490` | `#0F766E`     | `#67E8F9` | `#A5F3FC`    |
| White   | `#52525B` | `#3F3F46`     | `#D4D4D8` | `#F4F4F5`    |

The rest of the terminal uses roles from above: `background` behind it, `text` for its text and its cursor, and `ice_strong` behind selected text, which is `text` too. A link you point at with ⌘ is in `terminal_bright_blue`, underlined.

**Repo badges.** Each pair is a fill and its text. The first four are in the mockups. The last four are new. All come from Tailwind's color scales. In light, the fill is step 100 and the text step 700. In dark, they're 950 and 300. Gray follows the mockups instead: 200 and 600 in light, 700 and 200 in dark.

In the graph, a repo's area is its badge's fill mixed with `background`: half of it in light, a quarter in dark.

| Hue     | Light fill | Light text | Dark fill | Dark text | In the mockups    |
| ------- | ---------- | ---------- | --------- | --------- | ----------------- |
| violet  | `#EDE9FE`  | `#6D28D9`  | `#2E1065` | `#C4B5FD` | `SY` sync-service |
| teal    | `#CCFBF1`  | `#0F766E`  | `#042F2E` | `#5EEAD4` | `WE` web          |
| orange  | `#FFEDD5`  | `#C2410C`  | `#431407` | `#FDBA74` | `AP` api          |
| gray    | `#E4E4E7`  | `#52525B`  | `#3F3F46` | `#E4E4E7` | `IN` infra        |
| sky     | `#E0F2FE`  | `#0369A1`  | `#082F49` | `#7DD3FC` | New               |
| rose    | `#FFE4E6`  | `#BE123C`  | `#4C0519` | `#FDA4AF` | New               |
| lime    | `#ECFCCB`  | `#4D7C0F`  | `#1A2E05` | `#BEF264` | New               |
| fuchsia | `#FAE8FF`  | `#A21CAF`  | `#4A044E` | `#F0ABFC` | New               |

**Mockup colors merged into a role.** Each is close to a role, and an extra role would add little:

| Mockup color         | Uses | Becomes                                       |
| -------------------- | ---- | --------------------------------------------- |
| `#27272A`            | 31   | `text`                                        |
| `#A1A1AA`            | 685  | `muted`, or `faint` when disabled             |
| `#DC2626`            | 43   | `error`                                       |
| `#16A34A`            | 68   | `success`. `#16A34A` fails AA on white (3.30) |
| `#EEEEF0`            | 28   | `border`                                      |
| `#F0F0F2`, `#EBEBEE` | 38   | `nav_highlight`                               |

**Shadows.** Cards and menus: 0 8 24, black at 12%. The composer: 0 2 6, black at 5%. The window's shadow is macOS's own. In dark, the same offsets at 40% `[AI INFERRED]`: a 12% shadow doesn't show on `#18181B`. The command palette: 0 24 60, black at 25% in light and 50% in dark.

### Contrast

WCAG 2.2 AA asks for 4.5:1 for normal text, and 3:1 for the parts of a control you need to see. Disabled controls are exempt. These are the text pairs the parts use. A unit test checks each one (see [Tests](#checks)).

| Text               | On              | Light         | Dark          |
| ------------------ | --------------- | ------------- | ------------- |
| `text`             | `background`    | 17.72 Pass    | 16.12 Pass    |
| `text`             | `sidebar`       | 16.55 Pass    | 17.16 Pass    |
| `text`             | `nav_highlight` | 14.62 Pass    | 12.64 Pass    |
| `text`             | `fill`          | 16.12 Pass    | 13.55 Pass    |
| `text`             | `raised`        | 17.72 Pass    | 14.94 Pass    |
| `text`             | `subtle`        | 16.97 Pass    | 15.11 Pass    |
| `text`             | `ice`           | 16.68 Pass    | 15.00 Pass    |
| `text`             | `ice_strong`    | 13.52 Pass    | 10.25 Pass    |
| `text_soft`        | `background`    | 10.44 Pass    | 11.99 Pass    |
| `text_soft`        | `sidebar`       | 9.75 Pass     | 12.76 Pass    |
| `text_soft`        | `fill`          | 9.50 Pass     | 10.08 Pass    |
| `text_soft`        | `border`        | 8.23 Pass     | 9.14 Pass     |
| `text_soft`        | `subtle`        | 10.01 Pass    | 11.24 Pass    |
| `text_soft`        | `ice_strong`    | 7.97 Pass     | 7.63 Pass     |
| `label`            | `background`    | 7.73 Pass     | 8.59 Pass     |
| `label`            | `fill`          | 7.03 Pass     | 7.23 Pass     |
| `label`            | `nav_highlight` | 6.38 Pass     | 6.74 Pass     |
| `muted`            | `background`    | 4.83 Pass     | 6.91 Pass     |
| `muted`            | `sidebar`       | 4.51 Pass     | 7.36 Pass     |
| `muted`            | `subtle`        | 4.63 Pass     | 6.48 Pass     |
| `muted`            | `ice`           | 4.55 Pass     | 6.43 Pass     |
| `muted`            | `success_box`   | 4.62 Pass     | 6.00 Pass     |
| `muted`            | `error_box`     | **4.42 Fail** | 6.77 Pass     |
| `muted`            | `fill`          | **4.40 Fail** | 5.81 Pass     |
| `muted`            | `nav_highlight` | **3.99 Fail** | 5.42 Pass     |
| `faint`            | `background`    | **2.56 Fail** | **3.67 Fail** |
| `faint`            | `sidebar`       | **2.39 Fail** | **3.90 Fail** |
| `faint`            | `raised`        | **2.56 Fail** | **3.40 Fail** |
| `faint`            | `subtle`        | **2.46 Fail** | **3.44 Fail** |
| `primary_text`     | `primary`       | 17.72 Pass    | 16.12 Pass    |
| `primary_text`     | `error`         | 6.47 Pass     | 6.40 Pass     |
| `on_tako_blue`     | `tako_blue`     | 8.42 Pass     | 5.88 Pass     |
| `tako_blue_text`   | `background`    | 8.42 Pass     | 8.62 Pass     |
| `tako_blue_text`   | `sidebar`       | 7.86 Pass     | 9.18 Pass     |
| `tako_blue_text`   | `nav_highlight` | 6.94 Pass     | 6.76 Pass     |
| `tako_blue_text`   | `raised`        | 8.42 Pass     | 8.00 Pass     |
| `tako_blue_text`   | `subtle`        | 8.06 Pass     | 8.09 Pass     |
| `tako_blue_text`   | `fill`          | 7.66 Pass     | 7.25 Pass     |
| `tako_blue_text`   | `ice`           | 7.92 Pass     | 8.03 Pass     |
| `tako_blue_text`   | `ice_strong`    | 6.42 Pass     | 5.49 Pass     |
| `error`            | `background`    | 6.47 Pass     | 6.40 Pass     |
| `error`            | `sidebar`       | 6.04 Pass     | 6.82 Pass     |
| `error`            | `raised`        | 6.47 Pass     | 5.94 Pass     |
| `error`            | `subtle`        | 6.20 Pass     | 6.01 Pass     |
| `error`            | `fill`          | 5.89 Pass     | 5.38 Pass     |
| `error`            | `error_box`     | 5.91 Pass     | 6.27 Pass     |
| `soon`             | `background`    | 5.02 Pass     | 10.61 Pass    |
| `soon`             | `sidebar`       | 4.69 Pass     | 11.30 Pass    |
| `soon`             | `subtle`        | 4.81 Pass     | 9.95 Pass     |
| `soon`             | `success_box`   | 4.80 Pass     | 9.21 Pass     |
| `soon`             | `error_box`     | 4.59 Pass     | 10.40 Pass    |
| `soon`             | `soon_badge`    | 4.51 Pass     | 8.30 Pass     |
| `text`             | `soon_box`      | 17.08 Pass    | 14.56 Pass    |
| `success`          | `background`    | 5.02 Pass     | 10.17 Pass    |
| `success`          | `sidebar`       | 4.68 Pass     | 10.82 Pass    |
| `success`          | `raised`        | 5.02 Pass     | 9.43 Pass     |
| `success`          | `subtle`        | 4.81 Pass     | 9.53 Pass     |
| `success`          | `fill`          | 4.56 Pass     | 8.55 Pass     |
| `success`          | `success_box`   | 4.79 Pass     | 8.82 Pass     |
| `log_text`         | `log_box`       | 13.96 Pass    | 14.86 Pass    |
| `log_text`         | `log_selection` | 8.88 Pass     | 8.88 Pass     |
| `log_muted`        | `log_box`       | 6.91 Pass     | 7.36 Pass     |
| `log_control_text` | `log_control`   | 13.55 Pass    | 13.55 Pass    |
| `log_control_text` | `log_track`     | 9.50 Pass     | 9.50 Pass     |
| `band_text`        | `band`          | 17.72 Pass    | 18.10 Pass    |
| `band_text`        | `band_control`  | 13.51 Pass    | 12.29 Pass    |
| `log_muted`        | `band`          | 6.91 Pass     | 7.76 Pass     |
| `band_blue`        | `band`          | 8.62 Pass     | 9.69 Pass     |
| `band_soon`        | `band`          | 10.61 Pass    | 11.92 Pass    |
| `band_success`     | `band_control`  | 7.75 Pass     | 7.75 Pass     |
| Badge violet       | its fill        | 5.98 Pass     | 8.25 Pass     |
| Badge teal         | its fill        | 4.86 Pass     | 9.78 Pass     |
| Badge orange       | its fill        | 4.52 Pass     | 9.28 Pass     |
| Badge gray         | its fill        | 6.09 Pass     | 8.23 Pass     |
| Badge sky          | its fill        | 5.17 Pass     | 8.32 Pass     |
| Badge rose         | its fill        | 5.24 Pass     | 8.27 Pass     |
| Badge lime         | its fill        | 4.60 Pass     | 11.19 Pass    |
| Badge fuchsia      | its fill        | 5.43 Pass     | 8.41 Pass     |

What the fails mean, and the rules that fix them:

- **`faint` is for disabled text only.** The mockups draw placeholders, hints like ⌘N, section headings, and counts in `#A1A1AA`. That fails in both modes, and no grey that passes looks different from `muted`. So those use `muted`. @andresousadotpt agreed on 2026-12-21.
- **On `fill` and `nav_highlight`, use `label`, not `muted`.** In light, `muted` there fails (4.40 and 3.99).
- **Line numbers on a removed line miss AA in light.** The mockups draw them in `label`, which gives 7.07. The `Diff` view always uses `muted`, which gives 4.42, and has no option for it. @andresousadotpt agreed to that for now, on 2026-12-22 ([TDD 0011](0011-git.md#the-diff-tab)).
- **The code in a marked row on a removed line** is `muted` too, as [screen 204](../../design/previews/ship-a-feature/204-characters-in-a-diff.png) draws it, so it misses AA in light by the same 4.42. The marks pass.
- **Code** has its own colors and its own test: [Syntax themes](0012-editor.md#syntax-themes). They pass on every background code sits on. Behind a changed word, on `added_word` and `removed_word`, only tako's own syntax theme passes. Behind the same symbol, on `nav_highlight`, Light+ misses on types.
- **`soon` on `soon_badge` and the orange badge just pass** (4.51 and 4.52). Don't make either fill darker.
- **The terminal colors pass on `background`,** except black in dark (2.29). The lowest others are 4.71 in light and 6.40 in dark. Programs use black mostly as a background, so it stays dark `[AI INFERRED]`.
- **Shapes (3:1).** The ring's used part, the toggle when on, and `active` pass on `background` in both modes (lowest: `tako_blue` in dark, 3.01). The toggle when off and input borders don't (`border_strong`: 1.48 light, 1.70 dark). Like macOS's own controls, they rely on the knob, the label, and the placeholder `[AI INFERRED]`.

### Type scale

Inter for UI, JetBrains Mono for code, unless you [pick your own](#your-own-fonts). A **text role** sets the font, weight, size, and line height together.

| Role         | Font                   | Size | Line height | Used for                                                        |
| ------------ | ---------------------- | ---- | ----------- | --------------------------------------------------------------- |
| `title`      | Inter Bold             | 20   | 24          | Page titles                                                     |
| `hero`       | Inter SemiBold         | 24   | 29          | "What are we working on?" on a new session                      |
| `heading`    | Inter SemiBold         | 14   | 17          | The top bar's session title. The sidebar's "tako" is Bold 14    |
| `label`      | Inter SemiBold         | 13   | 16          | Labels, card titles, the selected session's title               |
| `body`       | Inter Regular          | 13   | 16          | Nav rows, session titles, menus. 20 when it wraps               |
| `message`    | Inter Regular          | 14   | 21          | Transcript text, your message, the composer                     |
| `button`     | Inter SemiBold         | 12   | 15          | Primary buttons                                                 |
| `detail`     | Inter Regular          | 12   | 15          | Muted detail, secondary buttons, chips. 18 when it wraps        |
| `small`      | Inter Regular          | 11   | 13          | Counts, hints, the model cell's source. 15 when it wraps        |
| `section`    | Inter SemiBold         | 11   | 13          | Sidebar section headings                                        |
| `mono`       | JetBrains Mono Regular | 12   | 16          | Code, logs                                                      |
| `mono_small` | JetBrains Mono Regular | 11   | 13          | Paths and branches in chips                                     |
| `badge_code` | Inter Bold             | 7    | 8           | The two letters in a 14 px repo badge. 8 in a 16 or 18 px badge |
| `search`     | Inter Regular          | 16   | 19          | The command palette's field                                     |

- **Weights shipped:** Inter Regular, SemiBold, and Bold, and JetBrains Mono Regular, Bold, Italic, and Bold Italic. A program in the [terminal](0016-terminal.md#drawing) can ask for each of the four. The mockups use Inter Medium once. It falls back to the nearest weight.
- **Line heights are set in pixels** on every role, so GPUI's 1.618 default never applies.

### Spacing, radii, and sizes

**Spacing.** The mockups' gaps and paddings are 2, 4, 6, 8, 10, 12, 14, 16, 20, 24, and 32 px. That's GPUI's spacing scale when 1 rem is 16 px: `gap_0p5` is 2 px, `p_2` is 8, `p_3p5` is 14, `p_8` is 32. So tako keeps the rem at 16 px and uses GPUI's scale as is. `theme.font_size` stays 16, since `Root` would set the rem from it. Text sizes come from the text roles, in pixels.

**Radii.**

| Radius | Used for                                                 |
| ------ | -------------------------------------------------------- |
| 3      | 14 px repo badge                                         |
| 4      | 16 and 18 px repo badges, tags                           |
| 6      | Buttons, inputs, dropdowns, rows, chips. `theme.radius`  |
| 8      | The arms row, swatches                                   |
| 10     | Cards and menus. `theme.radius_lg`                       |
| 12     | The window, the guess card, large cards                  |
| 14     | Your message, the composer                               |
| Full   | Arm chips, the toggle, the send button, the context ring |

The mockups also use 5 (the sidebar's folder chips, key caps) and 7 (guess options). They become 4 and 8.

**Sizes,** in px, from screens 1 and 8:

| Part                 | Size                                                                |
| -------------------- | ------------------------------------------------------------------- |
| Sidebar              | 260 wide, 12 padding. Traffic lights at 16, 16                      |
| Sidebar rows         | Brand 30, **New session** 32, nav row 30, search 28, session row 52 |
| Top bar              | 48 high, padding 0 16 0 20                                          |
| Buttons              | Secondary 29 (border included), Primary 27. Padding 6 12            |
| Dropdown             | 28 high, padding 5 10                                               |
| Folder chip, top bar | 22 high, padding 3 8 3 4, with a 16 px repo badge                   |
| Arm chip             | 23 high, padding 3 8, 7 px dot, 14 px ring                          |
| Composer             | Padding 14 14 10 14. Chips 23 high. Send button 28                  |
| Thread               | Padding 28 top, 32 sides. 18 between messages                       |
| Context card         | 264 wide, padding 14, gap 10. Bar 4 high                            |
| Toggle               | 30 × 18, knob 14                                                    |

### Plug into gpui-component

tako builds both `ThemeConfig`s in code, from the palette, once at start:

```rust
pub fn init(cx: &mut App);                       // load fonts, install tako's two configs
pub fn apply(appearance: Appearance, cx: &mut App);
pub trait TakoTheme { fn palette(&self) -> &'static Palette; }   // impl for App
pub enum TextRole { Title, Hero, Heading, Label, Body, Message, Button, Detail, Small, Section, Mono, MonoSmall, BadgeCode, Search }
pub trait TextRoleExt: Styled { fn text_role(self, role: TextRole, cx: &App) -> Self; }
```

1. `theme::init` loads the fonts, then builds `light_config()` and `dark_config()`: name "tako light" or "tako dark", `font.family` from `ui_font`, `mono_font.family` from `mono_font`, `font.size` 16, `radius` 6, `radius.lg` 10, and the colors below.
2. It puts them in `Theme::light_theme` and `Theme::dark_theme` with `Theme::update`.
3. `appearance::apply` calls `Theme::change(mode)`. gpui-component loads tako's config for that mode and refreshes every window.
4. `cx.palette()` returns `&LIGHT` or `&DARK` from `cx.theme().is_dark()`. So tako's parts and gpui-component's widgets always switch together, with no second global to keep in step.

The main `ThemeColor` fields and their roles. `components.rs` sets the rest the same way, and a test checks that no field keeps gpui-component's default:

| `ThemeColor` field                                                  | Role                                                        |
| ------------------------------------------------------------------- | ----------------------------------------------------------- |
| `background`, `popover`                                             | `background`, `raised`                                      |
| `foreground`, `popover_foreground`                                  | `text`                                                      |
| `muted`, `muted_foreground`                                         | `fill`, `muted`                                             |
| `border`, `input`                                                   | `border`, `border_strong`                                   |
| `primary`, `button_primary`, `primary_foreground`                   | `primary`, `primary_text`                                   |
| `secondary`, `button`, `button_foreground`                          | `fill`, `background`, `text_soft`                           |
| `accent`, `list_hover`, `list_active`                               | `fill`                                                      |
| `ring`, `selection`                                                 | `active`, `ice_strong`                                      |
| `link`, `info`, `progress_bar`                                      | `tako_blue_text`, `tako_blue_text`, `tako_blue`             |
| `switch`, `switch_thumb`                                            | `border_strong`, `#FFFFFF`                                  |
| `sidebar`, `sidebar_accent`, `sidebar_border`, `sidebar_foreground` | `sidebar`, `nav_highlight`, `border`, `text_soft`           |
| `danger`, `warning`, `success`                                      | `error`, `soon`, `success`                                  |
| `scrollbar`, `scrollbar_thumb`                                      | Transparent, so it floats over the content, `border_strong` |

**The library's own scroll bars,** like the editor's, show while you scroll or when you point at them. With "Show scroll bars: Always" in macOS, gpui-component 1.2.0 would keep them on screen. No mockup shows that, so `apply` changes that mode to `Hover`.

**Colors that aren't in `ThemeColor`** (repo badges, `ice`, `soon_badge`, `error_box`, `tako_blue` as a fill) come from `cx.palette()`. A widget that would pick the wrong field gets a thin wrapper in `parts/`: the toggle wraps `Switch` with `.color(tako_blue)`, because `Switch` paints `primary`, and tako's `primary` is black.

### Fonts

| File                           | Version | Size   | License |
| ------------------------------ | ------- | ------ | ------- |
| `Inter-Regular.ttf`            | 4.1     | 411 KB | OFL-1.1 |
| `Inter-SemiBold.ttf`           | 4.1     | 420 KB | OFL-1.1 |
| `Inter-Bold.ttf`               | 4.1     | 420 KB | OFL-1.1 |
| `JetBrainsMono-Regular.ttf`    | 2.304   | 274 KB | OFL-1.1 |
| `JetBrainsMono-Bold.ttf`       | 2.304   | 278 KB | OFL-1.1 |
| `JetBrainsMono-Italic.ttf`     | 2.304   | 277 KB | OFL-1.1 |
| `JetBrainsMono-BoldItalic.ttf` | 2.304   | 280 KB | OFL-1.1 |

- **Where:** `assets/fonts/inter/` and `assets/fonts/jetbrains-mono/`, each with its license file. `assets/fonts/README.md` lists each file, its version, and its source.
- **How:** `theme/fonts.rs` holds them as `include_bytes!` and passes them to `cx.text_system().add_fonts` once, before the first window. No file is read at run time.
- **Size:** the app binary grows by about 2.3 MB.
- **License:** the SIL Open Font License 1.1 lets you bundle the fonts with any software, as long as each copy holds the copyright notice and the license. tako ships both license files and credits both fonts in the About window. It doesn't rename or change the fonts, so the reserved font name rule doesn't apply. [ADR 0015](../adrs/0015-license.md) lists OFL-1.1 for fonts.

#### Your own fonts

Inter and JetBrains Mono are the defaults. You can pick any font installed on your Mac instead, like Zed and Ghostty let you.

| Setting in `settings.yaml` | Default          | Used by                                        |
| -------------------------- | ---------------- | ---------------------------------------------- |
| `ui_font`                  | `Inter`          | Every text role but `mono` and `mono_small`    |
| `mono_font`                | `JetBrains Mono` | `mono`, `mono_small`, the editor, the terminal |

- **Where you pick:** Settings › General, from a list of the fonts on your Mac (`cx.text_system().all_font_names()`), or in the file.
- **How it applies:** `theme::apply` builds both `ThemeConfig`s with your fonts as `font.family` and `mono_font.family`. Text roles read the family from `cx.theme()`, not from a constant. So a change redraws every window in the next frame, like a mode switch.
- **Sizes stay.** Only the family changes. Text roles keep their sizes, weights, and line heights.
- **A font that isn't there,** like one you removed, falls back to the bundled default. Settings shows a warning next to it.
- **Bundled fonts stay in the binary** even when you pick another, so the fallback always works.

What others do, read on 2026-12-21:

- **Zed** bundles IBM Plex Sans for the UI and Lilex for code, each with its OFL license file in `assets/fonts/`. `ui_font_family` and `buffer_font_family` default to `.ZedSans` and `.ZedMono`, names for the bundled fonts. You can set any installed font.
- **Ghostty** bundles JetBrains Mono as its default. `font-family` takes any installed font, and you can repeat it for fallbacks. `src/font/res/README.md` lists each bundled font with its license and copyright.

### Switch live

`appearance.rs` keeps today's flow. Only `apply` changes:

1. You pick **Light**: `cx.set_window_appearance(Some(Light))`, then `Theme::change(Light)`. The same for **Dark**.
2. You pick **Same as macOS**: `cx.set_window_appearance(None)` first, so macOS's own appearance comes back. Then `Theme::change` with `cx.window_appearance()`.
3. macOS changes while you follow it: `observe_window_appearance` calls `follow_macos`, as today.
4. The setting changes in `settings.yaml`: `Connection` reads it and calls `appearance::choose`, as today.
5. tako starts: it uses the last appearance until `takod` sends the settings. After an update, an old `takod` can't send them, and tako keeps your mode. The app keeps the last appearance in macOS's user defaults, because only `takod` writes in `~/.tako`.

`Theme::change` refreshes every window, so the next frame draws in the new mode.

### Shared parts

Each part is a function or a small view in `crates/app/src/parts/`. It reads only `cx.palette()` and the text roles. Each has a debug selector, so UI tests can find it. Each part you can click has a role and a name for VoiceOver, from `button_named`.

| Part                            | File                   | What it draws                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | Built in  |
| ------------------------------- | ---------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------- |
| Buttons                         | `button.rs`            | **Primary** (`primary`, `button` text), **Secondary** (`background`, `border`, `detail` text in `text_soft`), **Waiting** (like Secondary, with `faint` text and no click), **Danger** (`error`, `button` text in `primary_text`), **Disabled** (`border` fill, `faint` text), **Ghost** (no fill). A shortcut hint, like ⌘T, in `small`. With the focus from the keyboard, the border is `active`, and Primary, Danger, Ghost, and blue text buttons get a ring in `active` ([screen 212](../../design/previews/ship-a-feature/212-buttons-and-tab.png), approved by @andresousadotpt on 2026-12-25) | #130      |
| Toggle                          | `toggle.rs`            | `Switch` with `tako_blue` when on, `border_strong` when off. When you can't use it, in dark, the knob is gray (`#8C8C8D`), not white ([screen 142](../../design/previews/code-intelligence/142-menu-with-every-action-dark.png)). gpui-component 1.2.0 brings this, and @andresousadotpt accepted it on 2026-12-29                                                                                                                                                                                                                                                                                    | #130      |
| Check box                       | `check_box.rs`         | 14 px, radius 4. On: `tako_blue` with a ✓ in `on_tako_blue`. Off: a `border_strong` line. When you can't change it: `border` with a ✓ in `muted`                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Dropdown                        | `dropdown.rs`          | `Select` with tako's border, radius, and text roles. "Auto ⌄". `dropdown_button` looks the same and opens a popover, like the model of a loop                                                                                                                                                                                                                                                                                                                                                                                                                                                         | #130      |
| Repo badge                      | `repo_badge.rs`        | The two-letter code in a colored square: 14, 16, or 18 px. On the Repos page, 28 px in a row and 36 px in the panel. See [the rule](#repo-badge-rule)                                                                                                                                                                                                                                                                                                                                                                                                                                                 | #130      |
| Face of a bot                   | `face.rs`              | One of the four [faces](../../assets/faces/README.md), your own image cut to a circle, or the bot's initials on `nav_highlight`. 32 px in the list, and 28 px next to a bot's name                                                                                                                                                                                                                                                                                                                                                                                                                    | #66       |
| All badge                       | `repo_badge.rs`        | "All" in bold 9 px `muted`, with no box, in the place of a repo badge. A plan step for every repo has it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | #41       |
| Tag                             | `tag.rs`               | A short word in a pill, in `button` `tako_blue_text`. **Filled:** on `ice_strong`. **Outline:** on `background`, with a `tako_blue` border. **Quiet:** `text_soft` on `border`                                                                                                                                                                                                                                                                                                                                                                                                                        | #41       |
| Step mark                       | `step_mark.rs`         | Where a plan step is, 10 px. Done: a bold ✓ in `success`, or a `success` dot while its compare is open. Running: a ring in `tako_blue`. Waiting: a thin ring in `border_strong`. Skipped: a dash in `muted`                                                                                                                                                                                                                                                                                                                                                                                           | #41       |
| Pin                             | `pin.rs`               | A mark in the diff for the compare view, 21 px, in `section` `tako_blue_text`. **Your guess:** on `ice_strong`, with a `tako_blue` dot. **Surprise:** a ✦, on `background`, with a dashed `tako_blue` border. On a file's header it adds "· line gone" in `small`                                                                                                                                                                                                                                                                                                                                     | #41       |
| Marked row                      | `marked_row.rs`        | A row under a changed line in the diff: the same line in `mono` `muted`, with its hidden characters like `<U+200B>` in bold `soon`. It starts where the code does                                                                                                                                                                                                                                                                                                                                                                                                                                     | -         |
| Drag handle                     | `grip.rs`              | Two columns of three dots, to drag a row. 24 px wide in a plan that waits, 10 px in one that runs                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     | #41       |
| Working mark                    | `working.rs`           | A 14 px open ring in `tako_blue` that turns while an arm works on what you see. A plan an arm writes has it                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | #41       |
| Folder chip                     | `repo_badge.rs`        | A repo badge, the folder name, and, in the top bar, its branch in `mono_small`. With less room, the branch goes first, then the name, and the last folders fold into a count like "+2" ([TDD 0008](0008-session-view.md#when-the-top-bar-runs-out-of-room)). In a window under 1,180 px, the top bar shows only the badge                                                                                                                                                                                                                                                                             | #130      |
| Pull request chip               | `pull_request_chip.rs` | 30 px, radius 6, on `background`: a repo badge and the repo's name in `detail`, then its number once the PR is open. "api #212". In the merge order you can move it ([screen 215](../../design/previews/ship-a-feature/215-move-merge-order.png)): the border is `active` when Tab picks it. While you drag it, it's `lifted`, a dashed box shows its old place, and a 2 px `active` line shows where it lands                                                                                                                                                                                        |
| Model cell                      | `model_cell.rs`        | Two lines: "Sonnet 5.5 · low" in `detail` `text_soft`, "from the arm" in `small` `muted`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | #130      |
| Notice                          | `notice.rs`            | Something that waits for you, in a box on `raised`: a dot, a title in `label`, lines in `body` `muted`, and buttons at the right. Amber when it needs you, `faint` when something is off. It can hold a text field below                                                                                                                                                                                                                                                                                                                                                                              |
| Stage strip                     | `stage_strip.rs`       | A loop's stages in a row, with a line between them. Done: a ✓ on `success_box`. Now: a `tako_blue` dot on `ice`. Needs you: an amber dot on `soon_box`. Failed: a red dot on `error_box`. Next: `muted` on `background`. A dashed amber arrow shows the way back, with its round                                                                                                                                                                                                                                                                                                                      |
| Covered result                  | `covered.rs`           | Gray bars in place of code, steps, cards, or text, while your guess is open. 8 px high, always the same drawing. `border`, and `added_word` on `success_box` or `removed_word` on `error_box` in code. See [screen 238](../../design/previews/ship-a-feature/238-guess.png)                                                                                                                                                                                                                                                                                                                           |
| Question card                   | `question_card.rs`     | A learning question on top of the composer: `ice` with an `ice_strong` line under it, a `tako_blue_text` title, a field, and an error in `error`. The guess and the explain back use it. `ended` draws how a question or a blank ended, in the thread: one line in `label`, a `success` check when you were right, and a `muted` line under it. See [screen 239](../../design/previews/ship-a-feature/239-explain-back.png)                                                                                                                                                                           |
| Context ring                    | `context_ring.rs`      | A 14 px ring, 55% inner radius, filling clockwise from the top. `tako_blue` on `border`; at 80% and up, `soon` on `soon_badge`. Drawn with `PathBuilder`                                                                                                                                                                                                                                                                                                                                                                                                                                              | #130, #50 |
| Context card                    | `context_card.rs`      | The arm, its model cell on one line, "Context 84k / 200k", a 4 px bar, "Used in this task", and a note. Near the limit, the numbers and note turn `soon`                                                                                                                                                                                                                                                                                                                                                                                                                                              | #130, #50 |
| Arm chip                        | `arm_chip.rs` (exists) | A pill: state dot or ✓, name, repo badge, file in `mono_small`, context ring. Selected: `active` border and dot                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | #130      |
| Error with **Ask an agent**     | `error_line.rs`        | `error_box` with `error_border`, the message in `detail` `error`, and a Primary **Ask an agent** button that calls a callback                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | #130      |
| Error band                      | `error_band.rs`        | An error in the place of a diff: the full width on `error_box`, at least 58 px high, in line with the path above it. Over older changes, it's 17 px from the left. A title in `button`, the reason under it, sometimes one line of output in `mono_small`, and buttons like **Try again** and **Ask an agent** at the right                                                                                                                                                                                                                                                                           | #37       |
| Banner                          | `banner.rs`            | One message across the editor: a title, a line under it, and buttons at the right. An error is on `error_box`, with its title in `error`. A question is on `soon_badge`, with its title in `text`                                                                                                                                                                                                                                                                                                                                                                                                     | #33       |
| Status line                     | `status_line.rs`       | A 24 px line on `subtle`, in `small` `muted`: "Ln 9, Col 34", then a note in `label`. The note can be blue while something works, green, amber, or red, and it can end with a command in `mono_small` and a button in `tako_blue_text`. A click on the note can open something. A text can stay at the right end                                                                                                                                                                                                                                                                                      | #33       |
| Radio list                      | `radio_list.rs`        | Choices under each other in one box: a 14 px circle, a name, and a line in `detail` `muted`. The picked one has a `tako_blue` circle, a `label` name, and an `ice` row. A choice with a risk has its line in `soon`                                                                                                                                                                                                                                                                                                                                                                                   | #34       |
| Diff line                       | `diff_line.rs`         | One line of a small diff in `mono_small`, with its mark. Added is `success` on `success_box`, removed is `error` on `error_box`. The trust question and the choice of a language server use it                                                                                                                                                                                                                                                                                                                                                                                                        | #34       |
| Hover card                      | `hover_card.rs`        | What the editor knows about a name, in a raised box of 330 px: its type and docs, its file and the count of its uses in `small` `muted`, and keys with what they do. The first one is in `section` `tako_blue_text`, the others in `small` `label`                                                                                                                                                                                                                                                                                                                                                    |
| List of places                  | `place_list.rs`        | At the bottom of the editor, up to 240 px high. A 36 px head on `subtle`: what it lists, the name in `mono`, and the count in `detail` `muted`. Then 32 px rows for the files and 24 px rows for the places: the line number in `mono` `muted`, and the code with the name on `ice_strong`. The picked row is on `fill`. With no places, it has a title in `label`, a line in `detail` `muted`, and Secondary buttons                                                                                                                                                                                 |
| Row of a call                   | `call_row.rs`          | A 28 px row in Calls: an arrow when it can have a level, the name in `mono`, 20 px further in per level, and at the right the repo's badge and the place in `detail` `muted`. The picked row is on `fill`, with its place in `label`. A line of text in a level is in `detail` `muted`. The head of the list gets a switch between callers and callees: two tabs, with the picked one on `nav_highlight`                                                                                                                                                                                              |           |
| Problem row                     | `problem_row.rs`       | A 24 px row in the list of places: the line number, a mark, the message in `detail`, and the code in `mono_small` `muted` at the right. An error has a cross on `error`, a warning a triangle in `soon`, and the rest a dot in `muted`                                                                                                                                                                                                                                                                                                                                                                |           |
| Problem card                    | `problem_card.rs`      | One problem, in a raised box of 340 or 400 px: the message in `detail`, ⌘. and F8 with what they do, and the code. An error is in `error` on `error_box`. The rest is in `text` on `raised`                                                                                                                                                                                                                                                                                                                                                                                                           |           |
| Signature card                  | `signature_card.rs`    | What a function needs, in a raised box: the signature in `mono` with syntax colors, on one line or with one parameter per line, and the docs in `detail` `muted`. The parameter you type is on `ice_strong`                                                                                                                                                                                                                                                                                                                                                                                           |           |
| Completion list                 | `completion_list.rs`   | Names to pick from, in a raised box of 320 px with 26 px rows, in the code font at 14 px: the name in `text`, with the letters you typed in `tako_blue_text`, and its type in italic `muted`. The picked row is on `fill`, with radius 4. A second raised box has the docs: the code in `text` and the docs in `muted`, or one line in `text`. The docs are Markdown: headings are 14 px too, and code has syntax colors                                                                                                                                                                              |           |
| Reason card                     | `reason_card.rs`       | Why there's nothing to show, in a raised box: one line in `detail`, and what to do in `small` `muted`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |           |
| Menu of quick fixes             | `fix_menu.rs`          | Changes to pick from, in a raised box of 300 px. One or two groups, **Quick fixes** and **Refactorings**, with a line between them. Each has a 24 px heading in `section` `muted`, then 28 px rows in `body`. The picked row is on `fill`, with ↵ in `small` `muted`. A long title is cut. More than 9 rows scroll                                                                                                                                                                                                                                                                                    |           |
| Tree                            | `tree.rs`              | Names in levels, in a raised box of 358 px. A 28 px filter field, then 26 px rows: an arrow when the row has levels, the name in `mono`, 16 px further in per level, and a word in `small` `muted` at the right. What the filter finds is on `ice_strong`, and the picked row is on `fill`. More than 12 rows scroll. With no rows, it has a title in `body` and a line in `detail` `muted`. It can end with a line on `subtle`                                                                                                                                                                       |
| Scroll bar                      | `scroll_bar.rs`        | A round thumb in `border_strong` with no track, 4 px from the edges of its box. It shows when the content is taller than the box, and you pick its width                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| Raised box                      | `raised.rs`            | What shows on top of other content: `raised`, a 1 px `border`, and a shadow. The menu, **Go to the end**, a link's address, and the clipboard notice use it. `lifted` is the look of what you drag: an `active` border and a smaller shadow                                                                                                                                                                                                                                                                                                                                                           | #32       |
| Link box                        | `link_box.rs`          | Where a link goes, in a raised box: the address in `mono` `text`, over as many lines as it needs, then what a click does in `small` `muted`. The terminal and the messages use it                                                                                                                                                                                                                                                                                                                                                                                                                     | #33       |
| Composed text                   | `composed_text.rs`     | Text you compose with an input method: `mono` in `text` on `ice`, in the terminal's cells, with a 1.5 px line under it and a 2 px cursor after it                                                                                                                                                                                                                                                                                                                                                                                                                                                     | #32       |
| Unsaved dot                     | `unsaved_dot.rs`       | A 6 px dot in `tako_blue_text`, in the editor's head and on its tab                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | #33       |
| Hover text                      | `hover_text.rs`        | What you read when you point at a part that shows less than it holds: one line in `small` on `raised`, radius 6, 27 px high                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | #41       |
| Menu                            | `menu.rs`              | A box on `raised` with 28 px rows: a name, and its key in `small` `muted`. A row can have a small Switch in place of the key. A row that can't run now is `faint`                                                                                                                                                                                                                                                                                                                                                                                                                                     | #33       |
| Dialog                          | `dialog.rs`            | A question over the dimmed window: a title, its content, and buttons at the right. A list in it has 34 px rows on `background`                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | #33       |
| Key cap                         | `key_cap.rs`           | The name of a key in a box, like `esc`: `small` `muted`, `border`, radius 4                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           | #40       |
| Tabs                            | `tabs.rs`              | A 40 px bar with a `border` line under it. The picked tab has a `fill` box and `button` text. The others are `detail` in `muted`. A count next to the name is in `mono_small` `label`                                                                                                                                                                                                                                                                                                                                                                                                                 | #37       |
| Segments                        | `segments.rs`          | A few choices side by side on `border`, 26 px high with a radius of 6. The picked one is a `background` box with a small shadow and `button` text. The others are `detail` in `muted`                                                                                                                                                                                                                                                                                                                                                                                                                 | #66       |
| Field                           | `field.rs`             | A box to type in, on `background` with a `border_strong` edge, `active` while you type. One line is 32 px high. Several lines grow with the text. Its label is `button` text in `muted` above it                                                                                                                                                                                                                                                                                                                                                                                                      | #66       |
| Empty tab                       | `empty_tab.rs`         | A tab with nothing to show yet, 24 px from the left and 56 px under the tabs. A title of 16 px, one line in `body` `muted`, and buttons under it. An error that takes the whole tab looks the same, with the output in `mono_small` `muted` over the buttons. A long output scrolls in a box of 130 px, with `subtle`, `border`, and a scroll bar in `border_strong`                                                                                                                                                                                                                                  | #32       |
| Hidden characters               | `hidden_characters.rs` | Under a field, when its text has characters you can't see: "This rule has hidden characters:" and the text with each one shown, like `<U+200B>`, in `detail` `muted`. A rule, a step of the plan, the PR summary, a PR title, and a commit message use it                                                                                                                                                                                                                                                                                                                                             |
| File header                     | `file_header.rs`       | A 36 px row on `subtle`: a repo badge, the path in `mono`, then the counts in `success` and `error`, or "Writer is on it" in `tako_blue_text`. Pins whose line is gone sit before them. With a note in `detail` in place of the path, it says something about a repo                                                                                                                                                                                                                                                                                                                                  | #37       |
| File header in the edit preview | `edit_header.rs`       | The same 36 px row, with the counts on the right. After the path: "Renamed" or "New file" in `small` `muted`, or a blue dot and "Stays unsaved". A renamed file shows "old → new"                                                                                                                                                                                                                                                                                                                                                                                                                     |
| Edit preview's head and foot    | `edit_preview.rs`      | A 40 px head: the title in `label` with the names in `mono`, the counts in `muted`, and the buttons on the right. A 24 px foot on `subtle`, in `small` `muted`: what **Apply** does, and the keys                                                                                                                                                                                                                                                                                                                                                                                                     |
| Rename field                    | `rename_field.rs`      | A 28 px field over the name, in a raised box. Its text starts where the name starts, in `mono`. The border is `active`, or `error_border` with an error. Under it, in `detail`: the keys, "Finding every use…", or the error in `error`                                                                                                                                                                                                                                                                                                                                                               |
| File row                        | `file_header.rs`       | The same content in a 32 px row on `background`. On hover, a `fill` box with radius 6, and the path in `text`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | #37       |
| Rows of a diff story            | `story_row.rs`         | 36 px rows on `background`. A heading: "2 MAIN CHANGE" in `section` `muted`. A side effect: a repo badge, the `what` in `detail` or the path with its counts, and an arrow in `muted`                                                                                                                                                                                                                                                                                                                                                                                                                 |
| The why of a diff story         | `story_why.rs`         | Its heading, then a line for each why: a badge for each of its repos when the whys differ, and the text in `body` with 20 px lines. "From your prompt" in `small` `muted`, at the heading or on the line. More than 3 badges get their own line                                                                                                                                                                                                                                                                                                                                                       |
| Question                        | `question.rs`          | A 460 px dialog that asks something: a title, one line of text, an optional list, and the buttons. Esc answers no                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     | #32       |
| Terminal                        | `terminal.rs`          | The rows of a screen, 18 px high in `mono`, with a fixed cell width, and the cursor: the shape the program asks for, or an outline without focus. Selected text and links too                                                                                                                                                                                                                                                                                                                                                                                                                         | #32       |
| Confidence picker               | Later                  | Guessing, Fairly sure, Certain: a segmented control, the pick in `tako_blue`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          | #53       |
| Tour card, checklist            | Later                  | From parts.png                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | #16       |

The parts take plain values, like a fraction for the ring or a callback for **Ask an agent**. They don't call `takod`. #50 feeds the ring and the card. The flow behind **Ask an agent** (a new session with its first message, see [Workspace](../product/workspace.md#ask-an-agent)) is #135, planned in [TDD 0010](0010-ask-an-agent.md).

#### Repo badge rule

- **Code:** the first two letters of the repo's name, upper case. The name is the last part of the repo ID, or the folder name for a folder that isn't a repo: `sync-service` gives `SY`, `api` gives `AP`.
- **A repo with no remote** has no name in its ID, which is `local/<commit>`. It uses its folder's name: a repo in `~/code/api` gives `AP`. With several folders, it uses the one you used last, the first in `repo.list`.
- **Color:** one of the 8 hues, picked by a stable hash (FNV-1a) of the repo ID. The same repo has the same color on every screen and every Mac. #136 lets you pick a repo's color later.
- **A folder's color:** its repo's color. The app finds the repo ID in `repo.list`. A [plain folder](0017-no-repo.md) uses the hash of its folder ID, and the letters of its name.
- Two repos can share a code or a color. The name next to the badge tells them apart.

### The plan for #131

#131 restyles screens 1 and 8 with the parts above. It leaves out what later issues build: the plan, the guess, and the diff pane. Each step ships on its own, in light and dark.

| Step | What changes                                                                                                                                                                                                                                                                |
| ---- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1    | **Window.** A transparent title bar, so the traffic lights sit in the sidebar (`TitlebarOptions { appears_transparent: true, traffic_light_position }`). The window keeps its title for the Window menu                                                                     |
| 2    | **Sidebar.** 260 px. The brand row, **New session** with ⌘N, the nav with counts, search and **All repos**, sessions grouped as Needs you, Running, and Done, with repo badges and a meta line, and the footer: "You", "5 arms working", ⚙                                  |
| 3    | **Top bar.** The session title, folder chips with their branch, **+ Folder** with a dashed border, then on the right the mode dropdown and **Stop all** as a Secondary button. "412k tokens used" comes with #50                                                            |
| 4    | **Thread.** Your message as a `fill` bubble, agent text in `message`, tool calls in `detail`, and the arms row on `subtle` with the arm chips                                                                                                                               |
| 5    | **Composer.** The input card, its chips (the model picker as "Sonnet 5.5 · medium ⌄", and "in: sync-service, web ⌄"), and the round send button. The new session's empty state from screen 8                                                                                |
| 6    | **Permission prompt.** A card on top of the composer, like screens 37 and 38: the question in `label`, the command in `mono`, **Allow once** as Primary, **Always allow** and **Deny** as Secondary. The sidebar row gets the `soon` dot and "tester asks to run a command" |
| 7    | **Side-by-side check** against screens 1 and 8, in light and dark. Then [TDD 0008's screen](0008-session-view.md#the-screen) gets the new layout                                                                                                                            |

- **Session groups.** Each session in `session.list` carries its [session state](0005-agents.md#session-state), and `session.state` sends each change. The sidebar groups by it and hides an empty group (#134).
- **All repos** waits for a later step. Step 2 ships the search alone, which finds a session by its title, and its title holds the folder names.
- **Nav counts** show only for pages that exist. "1 stuck" and "3 ready" come with their pages.

### Rule for UI TDDs

From now on, every TDD that builds or changes a screen:

1. **Names its mockup screens** in its Context, like "screens 1 and 8", with links to their PNGs in `design/previews/`.
2. **Uses the shared parts and the color roles.** No hex value in a view. A new part goes in `parts/`, on the parts sheet, and in this TDD's [Shared parts](#shared-parts) table.
3. **Follows the mockup.** When no mockup shows a screen, a state, or a part, the Plan draws it first, and the user approves the drawing before any step builds it.
4. **Ends its Plan with a side-by-side check** against those PNGs, in light and dark, with the [visual check](#visual-check).

The [`tdd` skill](../../.agents/skills/tdd/SKILL.md) holds this rule too (#133).

### Visual check

GPUI renders offscreen, so tako can check a screen with no window on screen.

- **`make previews`** runs the ignored tests in `previews.rs`. Each test opens a view in a `HeadlessAppContext` with macOS's text system, tako's fonts, and the Metal headless renderer, at the mockup's size (1440 × 900 for screens). It renders the view in light and dark, and writes `target/previews/<name>-light.png` and `<name>-dark.png`.
- **macOS's text system** comes from `gpui_platform_apple::AppleTextSystem`, a dev-dependency. `gpui_platform::current_platform` won't start off the main thread, and test threads aren't the main thread.
- **Metal needs the GPU.** A sandbox that hides the GPU gives "accessing a compatible Metal device". Run `make previews` outside it.
- **Side by side:** for light, the test also writes `<name>-side-by-side.png`, with the mockup PNG on the left and the render on the right. Dark has no mockup. You compare it with the light render.
- **The views get sample data:** the same sessions, repos, and arms as the mockups ("Add retry to sync client", `sync-service`, `web`), from the fake `takod`.
- **In CI:** the `previews` job runs `make previews` and keeps the pictures with the run for 14 days ([TDD 0004](0004-tests.md#ci)). You can look at them without a Mac.
- **Optimized picture code.** A debug build spends most of its time here on the pixels, not on tako's views. So `[profile.dev.package]` in the root `Cargo.toml` optimizes the `png` crate, the crates it compresses with, and `gpui_platform_apple`, which reads the pixels back from Metal. The pictures stay the same.
- **Who checks:** the agent that builds the step lists the differences it sees. The user signs off.
- **Not a test gate.** Fonts and antialiasing differ from FigCraft's renderer, so nothing compares pixels.
- **If the headless renderer fails** on some Mac (no Metal device), the fallback is by hand on a real Mac: the user opens the app and captures only its window by its window ID (`screencapture -l <id>`). Never a full-screen capture.

## Options

| Option                                                | Verdict                                                                                                                               |
| ----------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| **Palette in Rust, `ThemeConfig` built in code**      | **Chosen.** One source for gpui-component and tako's parts. The compiler checks each role. The contrast test reads the same constants |
| A theme JSON in gpui-component's format               | No: it can't hold tako's own roles, so the colors would live in two places. A typo shows only at run time                             |
| Set `ThemeColor` fields after each `Theme::change`    | No: `change` reloads the config and drops the edits, so each switch needs a second update                                             |
| **Bundle Inter and JetBrains Mono, static weights**   | **Chosen.** The mockups use them. Static files are how GPUI's own examples load fonts                                                 |
| Inter's variable font (880 KB)                        | No: about 400 KB smaller, but GPUI's weight matching with a variable font isn't proven `[AI INFERRED]`. Try it later                  |
| The macOS system font                                 | No: it has other widths, so no screen would match the mockups                                                                         |
| **Bundled defaults, any installed font as an option** | **Chosen.** @andresousadotpt asked for it. Zed and Ghostty do the same                                                                |
| Bundled fonts only                                    | No: you can't use the font you like                                                                                                   |
| **Dark from the same roles, values chosen by tako**   | **Chosen.** @andresousadotpt asked for it. Each value passes AA                                                                       |
| gpui-component's default dark theme                   | No: it doesn't know tako's roles, and light and dark would look like two apps                                                         |
| **Render offscreen to PNGs, a person compares**       | **Chosen.** No window, no screen capture, both modes in one run                                                                       |
| Pixel diff in CI                                      | No: fonts render differently from FigCraft, so it would fail on every run                                                             |
| Open the app and capture the screen                   | No: windows flash on your screen. Only the fallback, by window ID                                                                     |

## Checks

- **Speed:** the fonts are in the binary, so loading them reads no file. `add_fonts` parses 2.3 MB once before the first window. `make check-speed` measures start, and must stay under 300 ms on a real Mac. A mode switch re-renders every window once, like a resize.
- **Security and privacy:** nothing leaves your Mac. The fonts come from the official releases on GitHub. `assets/fonts/README.md` records each file's SHA-256, so a changed file shows in review.
- **Tests:**
    - **Unit, palette:** every pair in the [Contrast](#contrast) table passes 4.5:1, in both modes. The test reads `contrast::TEXT_PAIRS`, the list of pairs the parts use. A new pair must go on the list, and must pass. `faint` pairs are checked only against a lower bound of 2:1, as disabled text.
    - **Unit, contrast:** the ratio function gives 21 for black on white, 1 for a color on itself, and the WCAG example values.
    - **Unit, repo badge:** `sync-service` gives `SY`. The same repo ID gives the same hue every run. Names shorter than two letters. A repo with no remote gets the letters of its folder.
    - **Unit, components:** every `ThemeColor` field in tako's light and dark configs differs from gpui-component's default, or is on a short list of fields tako leaves alone.
    - **UI, GPUI test context:** pick Light, Dark, and Same as macOS, and check `cx.theme().background` and `cx.palette()` for each. Change macOS's appearance and check the switch. For each button kind, the toggle, the ring below and above 80%, and the error line, render it and read `window.painted_quads()`: each paints its role's color in both modes. Click **Ask an agent** and check the callback ran.
    - **UI, fonts:** set `ui_font` and `mono_font`, and check `cx.theme().font_family` and `mono_font_family`, in both modes and after a mode switch. A font that isn't installed falls back to the default.
    - **Fonts:** an ignored test with macOS's text system checks that "Inter" and "JetBrains Mono" are in `all_font_names()` after `theme::init`. GPUI's test platform ignores `add_fonts`, so a plain UI test can't.
    - **Visual:** `make previews` for the parts sheet and screens 1 and 8, compared side by side.

## Plan

Each step ships on its own and leaves tako working.

| Step | What ships                                                                                                                                                                                                                | Issue |
| ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----- |
| 1    | **Palette and contrast.** `palette.rs` and `contrast.rs`, with their unit tests. Nothing on screen changes                                                                                                                | #130  |
| 2    | **Fonts.** `assets/fonts/` with the files, licenses, and README. `fonts.rs` loads them. The About credits list gets them. ADR 0015 gets its OFL-1.1 line                                                                  | #130  |
| 3    | **Theme.** `components.rs` and `theme::apply`. `appearance.rs` calls it, with `set_window_appearance`. The whole app now draws in tako's colors and Inter, in both modes. `ui_font` and `mono_font` in Settings › General | #130  |
| 4    | **Text roles.** `type_scale.rs` and `text_role`. Today's views move from `text_sm` and `text_xs` to roles                                                                                                                 | #130  |
| 5    | **Shared parts.** `parts/` with the parts built in #130. Today's arm chip, header buttons, and folder badges use them                                                                                                     | #130  |
| 6    | **Parts sheet and previews.** `sheet.rs`, `previews.rs`, and `make previews`. TDD 0004's line on `HeadlessAppContext` points here                                                                                         | #130  |
| 7    | **Side-by-side check** of the parts sheet against parts.png, in light and dark. #130 closes                                                                                                                               | #130  |
| 8    | **Restyle,** steps 1 to 7 of [the plan for #131](#the-plan-for-131)                                                                                                                                                       | #131  |

## Open

None. @andresousadotpt answered each question on 2026-12-21. See [Context](#context).

## Sources

Read on 2026-12-21.

- The mockups: `design/mockups.figcraft` (`document.json`: the "0 Shared" page, frames "1 Workspace" and "8 New session"), and the PNGs in [`design/previews/`](../../design/previews/README.md)
- gpui-component 1.0.0, `src/theme/mod.rs` (`Theme`, `Theme::change`, `Theme::update`), `src/theme/schema.rs` (`ThemeConfig`, `apply_config`), `src/theme/registry.rs`, `src/theme/theme_color.rs`, `src/button/button.rs`, `src/switch.rs`, `src/root.rs`: https://crates.io/crates/gpui-component/1.0.0
- GPUI 0.3.0, `src/text_system.rs` (`add_fonts`), `src/style.rs` (default `line_height: phi()`), `src/app.rs` (`set_window_appearance`), `src/window.rs` (`render_to_image`, `painted_quads`), `src/app/headless_app_context.rs`, `src/path_builder.rs`, `examples/example_support/fonts.rs`: https://crates.io/crates/gpui/0.3.0
- gpui_platform 0.3.0, `current_headless_renderer` and `current_platform`: https://crates.io/crates/gpui_platform/0.3.0
- gpui_platform_macos 0.3.0, `set_window_appearance` in `src/platform.rs`: https://crates.io/crates/gpui_platform_macos/0.3.0
- Inter 4.1 release, `LICENSE.txt` (OFL-1.1) and file sizes: https://github.com/rsms/inter/releases/tag/v4.1
- JetBrains Mono 2.304 release, `OFL.txt` and file sizes: https://github.com/JetBrains/JetBrainsMono/releases/tag/v2.304
- Zed v1.33.0, `assets/fonts/` (IBM Plex Sans, Lilex, and their license files) and `assets/settings/default.json` (`ui_font_family`, `buffer_font_family`): https://github.com/zed-industries/zed/tree/v1.33.0/assets
- Ghostty, `src/font/res/README.md` (bundled fonts and their licenses) and `src/config/Config.zig` (`font-family`), main branch: https://github.com/ghostty-org/ghostty/tree/main/src/font/res
- SIL Open Font License 1.1: https://openfontlicense.org/open-font-license-official-text/
- WCAG 2.2, 1.4.3 Contrast (Minimum) and 1.4.11 Non-text Contrast, and the relative luminance formula: https://www.w3.org/TR/WCAG22/#contrast-minimum
- Tailwind CSS colors (zinc, violet, teal, orange, sky, rose, lime, fuchsia): https://tailwindcss.com/docs/colors
- The app code at commit `29fc76b`: [`crates/app/src`](../../crates/app/src)
- Issues #130, #131, #132, #134, #135, #136, #137, #15, #50, #53, #16, #67
