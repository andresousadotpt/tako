# 0001 App shell: Rust and GPUI

**Status:** Accepted · 2026-12-18

## Context

tako's UI does a lot at once:

- many sessions streaming output,
- long diffs, the editor, and a terminal,
- the [brain map](../learning/model.md#brain-map), with thousands of nodes,
- the loop canvas, which edits [loops](../loops/README.md#custom-loops),
- thousands of [notes](../learning/notes.md).

It must stay fast with all of that open. macOS comes first, Linux later.

## Decision

Build the app in **Rust with [GPUI](https://gpui.rs)** and **[gpui-component](https://github.com/longbridge/gpui-kit)**.

- GPUI is the UI framework Zed is built on. It draws every frame on the GPU (Metal on macOS).
- gpui-component adds 75+ widgets: an editor with LSP, Markdown, docks, and long lists that draw only the visible rows.
- The UI and the core use one language. No bridge between Rust and a web view.
- GPUI runs on macOS and Linux today, so the Linux port needs no new UI. It runs on Windows too, but Windows isn't a goal.
- macOS-only features, like starting at login or telling right ⌘ from left, sit behind a small platform layer. See [0006](0006-system.md).
- tako runs on macOS 15 and later, on Apple Silicon only. See [0008](0008-release.md).

### What we build ourselves

GPUI has no ready-made widget for these:

| View           | How                                                                                                                                                                     |
| -------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Graph          | Layout in Rust (`petgraph`, and `fjadra` for the force layout) on a background thread. Drawn on a GPUI canvas. Shows repo clusters first; you open one to see its nodes |
| Repo map       | Treemap layout in Rust, drawn on a canvas                                                                                                                               |
| Loop canvas    | Nodes and edges on a GPUI canvas, saved as the loop's YAML                                                                                                              |
| Practice items | Plain GPUI views                                                                                                                                                        |

## Options

| Option                                | Speed                            | macOS feel         | Linux                                | Ready-made views                      | Verdict                            |
| ------------------------------------- | -------------------------------- | ------------------ | ------------------------------------ | ------------------------------------- | ---------------------------------- |
| **GPUI + gpui-component**             | Best: GPU, like Zed              | Good, custom-drawn | Yes, same code                       | Editor, Markdown, lists. No graph     | **Chosen**                         |
| Tauri 2 + SolidJS                     | Good, within web view limits     | Good               | WebKitGTK has bugs, mainly on NVIDIA | Most: CodeMirror, xterm.js, cosmos.gl | Second choice                      |
| SwiftUI + AppKit                      | Best on macOS                    | Best               | Needs a new UI                       | Few: no code editor, no graph library | No: blocks Linux                   |
| Electron                              | Slowest, about 2x Tauri's memory | Fine               | Easy                                 | Most                                  | No: too slow                       |
| Dioxus, Slint, Iced, Makepad, Flutter | Mixed                            | Not native         | Yes                                  | Few                                   | No: few widgets, or not stable yet |

What other apps use:

- Zed: GPUI.
- Warp: its own Rust GPU UI.
- Ghostty: a Zig core, with Swift UI on macOS and GTK on Linux.
- Conductor: Tauri.
- Codex desktop, Claude desktop, and Superset: Electron.

## Consequences

- **Risk: GPUI isn't 1.0 yet.** It moved to its own repo on 2026-12-09. Pin exact versions.
- **Risk: more to build.** The graph, the repo map, the loop canvas, and the terminal grid ([0004](0004-code-views.md)) are our own code. One maintainer builds and keeps all of them.
- **Risk: few people know GPUI,** and its docs are short. Read Zed's source when you need an example.
- **Fallback:** if GPUI blocks us, move to Tauri 2. The UI talks to `takod` over a socket ([0002](0002-process-model.md)), so the core stays. But the whole UI is redone: the custom views above, the editor, ghost prediction, and the terminal grid. Expect months of work, not weeks `[AI INFERRED]`. The [spike](#spike-results) found no blocker, so Tauri stays only a fallback.

### Spike results

A throwaway spike on 2026-12-19 checked the pinned versions ([#70](https://github.com/andresousadotpt/tako/issues/70)). Its code isn't in the repo.

- **Versions:** gpui 0.3.0, gpui-component 1.0.0, gpui_platform 0.3.0 with `runtime_shaders`, Rust 1.100.1. Release build on an Apple Silicon Mac.
- **The window:** a sidebar, a `uniform_list` of 10,000 rows, a canvas with 5 nodes and 5 edges, and the gpui-component editor on a generated Rust file with tree-sitter highlighting.
- **Start** is from process start to the first frame. **Memory** is after 5 s idle with one window: macOS footprint (what Activity Monitor shows), then RSS.

| Editor file   | Start  | Memory          | Open one more window, median of 9 |
| ------------- | ------ | --------------- | --------------------------------- |
| None          | 121 ms | 42 MB / 80 MB   | 40 ms                             |
| 50,000 lines  | 130 ms | 82 MB / 155 MB  | 79 ms                             |
| 200,000 lines | 171 ms | 118 MB / 335 MB | 56 ms                             |

Against the [speed budget](README.md#speed-budget):

- **Start: meets < 300 ms, but not every time.** The table shows one clean run each. Five more runs at 50,000 lines took 161 to 507 ms from `main` to the first frame, and two went over 300 ms. CI's `--measure-start` must catch this.
- **First run of a new binary:** macOS adds about 600 ms before `main` once, while it checks the file.
- **Memory: meets < 200 MB** by footprint and by RSS at 50,000 lines. At 200,000 lines, RSS goes over it.
- **Not measured:** key press to screen, scrolling at 120 fps, and the `tako` CLI. No one looked at the window: the spike checked numbers, not pixels.

Gaps, and where Zed's source shows how to fill them:

| Gap                                                                                                                                                                                                                              | Zed example                                                          |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- |
| No node and edge view. Drawing fixed nodes and curved edges took about 60 lines with `canvas`, `PathBuilder`, `paint_quad`, and `shape_line`. Drag, pan, zoom, and clicks need a custom element with hitboxes and mouse handlers | `crates/editor/src/element.rs`, `crates/workspace/src/pane_group.rs` |
| Text on a canvas is shaped again on every frame. The brain map needs shaped labels cached                                                                                                                                        | `crates/editor/src/element.rs`                                       |
| No terminal grid. Draw it with batched text runs and cell rectangles                                                                                                                                                             | `crates/terminal_view/src/terminal_element.rs`                       |
| The editor's docs say it handles about 50,000 lines. 200,000 lines opened fast but used 44% more memory. Typing and scrolling at that size weren't tested                                                                        | None. Zed uses its own editor                                        |
| Each tree-sitter language is a cargo feature of gpui-component, and adds crates to `Cargo.lock`                                                                                                                                  | None                                                                 |
| The API changes between versions. In 0.3.0, `open_window` returns a task, so older examples may not compile `[AI INFERRED]`                                                                                                      | Read the pinned crate's source first, then Zed's                     |

All Zed paths are at https://github.com/zed-industries/zed, read on 2026-12-19.

## Sources

- GPUI gets its own repo (2026-12-09): https://zed.dev/blog/gpui-own-repository
- gpui-component: https://github.com/longbridge/gpui-kit
- Tauri releases: https://github.com/tauri-apps/tauri/releases
- Tauri Linux graphics bugs: https://v2.tauri.app/develop/debug/linux-graphics/
- Ghostty's stack: https://ghostty.org/docs/about
- Warp's UI: https://warp.dev/blog/how-warp-works
- Conductor uses Tauri: https://www.ycombinator.com/companies/conductor/jobs/MYjJzBV-product-engineer
- Codex app is Electron: https://simonwillison.net/2026/Feb/2/introducing-the-codex-app/
