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
- **Fallback:** if GPUI blocks us, move to Tauri 2. The UI talks to `takod` over a socket ([0002](0002-process-model.md)), so the core stays. But the whole UI is redone: the custom views above, the editor, ghost prediction, and the terminal grid. Expect months of work, not weeks `[AI INFERRED]`.

## Sources

- GPUI gets its own repo (2026-12-09): https://zed.dev/blog/gpui-own-repository
- gpui-component: https://github.com/longbridge/gpui-kit
- Tauri releases: https://github.com/tauri-apps/tauri/releases
- Tauri Linux graphics bugs: https://v2.tauri.app/develop/debug/linux-graphics/
- Ghostty's stack: https://ghostty.org/docs/about
- Warp's UI: https://warp.dev/blog/how-warp-works
- Conductor uses Tauri: https://www.ycombinator.com/companies/conductor/jobs/MYjJzBV-product-engineer
- Codex app is Electron: https://simonwillison.net/2026/Feb/2/introducing-the-codex-app/
