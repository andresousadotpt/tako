# 0004 Terminal, editor, diffs, and git

**Status:** Accepted · 2026-12-18

## Context

tako shows a lot of code:

- an embedded terminal,
- the [editor](../product/workspace.md#editor), with LSP and [ghost prediction](../product/workspace.md#editor),
- [diffs as a story](../product/workspace.md#diffs-as-a-story),
- a [worktree](../product/sessions.md#a-task-across-repos) for every task.

The [git rule](../product/workspace.md#git): use existing git tools, don't build a git client.

## Decision

| Part          | Choice                                                                                                                                                         |
| ------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Terminal      | **libghostty-vt** for terminal state, drawn by GPUI. The shell runs in `takod` ([0002](0002-process-model.md#terminal-shells)). Fallback: `alacritty_terminal` |
| Editor        | **gpui-component editor**, plus our own ghost prediction layer. It also edits notes, in Markdown                                                               |
| LSP           | **`async-lsp`** with `lsp-types`. One server per language per worktree, started only when needed. See below                                                    |
| Syntax        | **tree-sitter** in Rust, for highlighting, code areas, and chunks                                                                                              |
| Lines of code | **`tokei`** as a library, for the repo map                                                                                                                     |
| Diffs         | **`imara-diff`** (Histogram) by line, then by word on changed lines                                                                                            |
| Git           | The **`git` CLI** for every write: worktrees, branches, commits, push                                                                                          |
| Pull requests | Through the git host layer: `gh` for GitHub, `glab` for GitLab. See [0009](0009-git-hosts.md)                                                                  |
| Fast reads    | Optional **`gix`** for status and diff in big repos. Never for writes                                                                                          |
| File watching | **`notify`** with its full debouncer, one watch per worktree, filtered by `.gitignore`. Polling as the fallback                                                |

### Keep it fast

- Draw only the rows on screen. Highlight only the visible parts of the diff.
- Compute diffs and highlighting on a background thread.
- Treat file events as hints. Confirm with `git status`, so a missed event is never a stale view.

### Language servers

A language server can use a lot of memory, and a session can have many worktrees. So:

- tako starts a server when you open a file of that language in that worktree, and only where you [chose to run one](0014-trust-sandbox.md#language-servers).
- It stops a server after 10 minutes with no requests and no edits.
- At most 4 servers run at once, and at most 2 of them are rust-analyzer: one used 5.1 GB on tako's own repo, or 2.6 GB with cache priming off. When one too many starts, the one of its kind used longest ago stops.
- A server that crashes restarts once. If it crashes again, the editor works without it and shows why.

### Ghost prediction

The [ghost prediction](../product/workspace.md#editor) comes from the session's agent, over ACP ([0003](0003-agents.md)). It's the agent's version of the line, not a completion engine's.

- tako asks once per line you finish, never per key.
- It uses a low-effort model, so the answer is quick and cheap.
- Its tokens count like any arm's ([RFC 0001](../rfcs/0001-token-use.md)).

### Diffs as a story

The [story](../product/workspace.md#diffs-as-a-story) orders a diff: why → main change → side effects. The arm that wrote the change orders it, and tako's code checks the order and fills the gaps.

- **The Writer writes the story.** It knows why it made each change, and it already writes a [handoff](0017-handoffs.md). Next to it, it writes `.tako/handoffs/story.yaml`. This costs a few lines of output, not a new arm run. tako never calls a model API itself ([0003](0003-agents.md)).
- **tako's code checks it.** Every changed file appears once. A changed file the story leaves out goes to side effects. A file in the story with no change drops out. Inside a file, hunks stay in file order.
- **No story.** A change you made yourself, or one from a pull request, has no story file. tako's code orders it: files whose definitions other files use in their changed lines come first, as the main change, found with tree-sitter. Tests, lockfiles, and generated files go last. The why comes from the session's first prompt or the pull request's title.
- **A task across repos** gets one story. tako joins each repo's story in the order of the Splitter's plan.

```yaml
why: Retry failed requests, so one slow API call doesn't fail the sync.
main: [src/http/client.rs, src/http/backoff.rs]
side_effects:
    - src/sync.rs
    - what: 2 new tests
      paths: [tests/retry.rs, tests/backoff.rs]
```

A side effect is a path, or a line of text (`what`) with its `paths`.

### Worktrees

tako removes an arm's worktree when its branch merges, or when you delete the session. If the worktree has changes that aren't committed, tako asks first. Files git ignores, like `.env`, count too: before a delete tako asks, and after a merge it keeps the worktree and tells you. [TDD 0011](../tdds/0011-git.md#removing-worktrees) has the details.

### File watching on Linux

Linux limits how many folders one user can watch (inotify). When `notify` hits the limit, tako polls those folders instead, and says so in the repo's settings.

### Terminal spike results

A spike on 2026-12-21 drew a real shell in GPUI with libghostty-vt, and with the fallback ([#71](https://github.com/andresousadotpt/tako/issues/71)). **libghostty-vt is fast enough, and nothing in the spike speaks against it.** Reading a key's output and preparing the screen takes 0.02 ms. The shell, the GPU, and the display take the rest. The code is in [spikes/terminal/](../../spikes/terminal/README.md).

- **Versions:** libghostty-vt 1.0.1, through the `ghostty-vt` crate 0.9.0. `alacritty_terminal` 0.26.0. gpui 0.3.0, `portable-pty` 0.9.0, Rust 1.100.1. Release build.
- **Mac:** Apple M4 Pro, macOS 26.5.1, 144 Hz display. Other builds ran at the same time (load 6 to 17 on 12 cores), so the high percentiles are worse than on a quiet Mac `[AI INFERRED]`.
- **Setup:** `zsh` in a PTY, with a Unix socket between it and the grid, as `takod` will have. Both ends of the socket were in one process. The grid is 120 × 40, drawn at 2×, with no other UI.
- **It works:** `vim`, `htop`, and logs with colors, Japanese, and emoji draw correctly.

#### Key press to screen

Without a window, from the key event in GPUI until the pixels are back in memory. Three rounds of 500 keys each, so each cell is a range:

| Program         | libghostty-vt, median | libghostty-vt, p99 | `alacritty_terminal`, median | `alacritty_terminal`, p99 |
| --------------- | --------------------- | ------------------ | ---------------------------- | ------------------------- |
| zsh prompt      | 3.2 to 3.4 ms         | 4.8 to 8.0 ms      | 3.3 to 3.6 ms                | 4.9 to 22.3 ms            |
| vim             | 3.9 to 4.4 ms         | 5.5 to 18.8 ms     | 4.0 to 4.2 ms                | 5.9 to 6.4 ms             |
| zsh, 200 × 60 * | 6.8 ms                | 9.2 ms             | 6.8 ms                       | 9.0 ms                    |
| vim, 200 × 60 * | 7.7 ms                | 10.1 ms            | 7.9 ms                       | 10.4 ms                   |

\* One round.

In a real window at 144 Hz, 100 keys at the zsh prompt, spread over the display's refresh cycle:

| From the key event in GPUI to     | libghostty-vt, median | libghostty-vt, p99 | `alacritty_terminal`, median | `alacritty_terminal`, p99 |
| --------------------------------- | --------------------- | ------------------ | ---------------------------- | ------------------------- |
| The frame with the key is painted | 4.1 ms                | 7.0 ms             | 4.1 ms                       | 7.1 ms                    |
| The display's next refresh        | 10.9 ms               | 13.9 ms            | 10.9 ms                      | 13.9 ms                   |

- **Covers:** GPUI's key handling, the socket both ways, the PTY, the shell's or vim's answer, the parser, the layout, and the drawing.
- **Leaves out:** the keyboard, macOS passing the key to the app, a separate `takod` process, the rest of tako's UI, and the display's own delay. The second row estimates when the frame shows. Nothing measured the light on the screen.
- **Against the 16 ms target:** met at 144 Hz, up to the next refresh. Without a window, two of the 12 rounds at 120 × 40 went over it at p99, one per core. The time went to the shell's answer and the GPU, not to the parser.
- **Slower displays:** a frame waits for the display. At 60 Hz, expect about 9 ms to the painted frame, and about 25 ms to the next refresh `[AI INFERRED]`. The 16 ms target doesn't include the refresh ([speed budget](README.md#speed-budget)).

#### Fast logs and memory

| Measure                                                     | libghostty-vt            | `alacritty_terminal` |
| ----------------------------------------------------------- | ------------------------ | -------------------- |
| Parse a plain log from memory, median of 20, three rounds   | 2,070 to 2,210 MB/s      | 200 to 220 MB/s      |
| Parse a log with colors                                     | 400 to 470 MB/s          | 170 to 220 MB/s      |
| Parse a log with Unicode                                    | 420 to 490 MB/s          | 130 to 200 MB/s      |
| Slowest of all those runs                                   | 336 MB/s                 | 69 MB/s              |
| `cat` a 64 MB log in the shell, with frames drawn           | 27 to 61 MB/s            | 23 to 43 MB/s        |
| Update and draw one frame during that log, median           | 7.3 to 8.3 ms            | 7.2 to 8.9 ms        |
| The same, p99                                               | 9.4 to 30 ms             | 9.4 to 48 ms         |
| Ctrl-C in a fast log to a drawn prompt, median of 30        | 14 ms                    | 14 ms                |
| Memory per terminal, 10,000 lines of scrollback at 120 × 40 | 11 MB, 1.4 MB compressed | 34 MB                |
| The same at 200 × 60                                        | 19 MB, 2.4 MB compressed | 54 MB                |

- **The parser isn't the limit.** The PTY and the drawing are. So the faster parser barely shows on a real log.
- **Ctrl-C is fast because the queue is short.** The grid's queue holds 16 chunks of up to 64 KB. When it's full, the shell waits `[AI INFERRED]`.
- **Drawing time is an upper bound.** Without a window, each frame also copies its pixels back, which a window doesn't do. In one sample, the copy took over half of the drawing time.
- **Memory** is the macOS footprint, the average of 10 terminals. It counts the terminal's state, not the app. libghostty-vt cuts scrollback in blocks, so it kept 9,665 lines at 120 × 40, not 10,000.
- **Compression is a call tako makes** when a terminal is idle. The spike didn't time it.

#### What the fallback costs

`alacritty_terminal` works, and a key press takes as long. It fits behind the same interface: feed bytes, read the changed rows, take the replies.

- **Speed:** the parser is 2 to 10 times slower. A real log shows little of it.
- **Memory:** 3 times more per terminal.
- **Code:** 246 lines against 148. The extra lines turn color numbers into colors.
- **Missing, so tako writes it or goes without:**
    - emoji made of several characters: it draws the parts side by side, two cells each,
    - images in the terminal (Kitty graphics),
    - the shell's current folder, prompt marks, notifications, and progress (OSC 7, 133, 9, and 777),
    - turning keys and mouse clicks into the bytes a program expects,
    - scrollback compression.
- **Upkeep:** easier to build. It's all Rust, on crates.io since 2020, and made by the Alacritty project. Its API isn't 1.0.

#### Notes for the terminal TDD

- **Building needs no Zig on macOS.** `ghostty-vt-sys` downloads Ghostty's official prebuilt library from `release.files.ghostty.org` and checks its sha256. CI needs that host, or the file in `GHOSTTY_RELEASE_DIR`. Linux builds from source with Zig 0.17.
- **The crate is the weak part, not the library.** libghostty-vt has a stable C ABI since 1.0. `ghostty-vt` is a third-party wrapper, first released on 2026-10-08 and made for another project. It's still on 1.0.1, and libghostty-vt 1.1.0 came out on 2026-12-10.
- **The older `libghostty-vt` crate doesn't fit.** Version 0.2.2 pins a Ghostty commit from before 1.0, which asks for Zig 0.15.2.
- **One thread per terminal.** The crate's handles can't move between threads.
- **Read only changed rows.** Both cores report them. Draw each run of cells with the same style as one piece of text.
- **Bold needs a bold font.** tako ships only JetBrains Mono Regular.
- **The binding is our own** and small, on the official prebuilt library. It follows each libghostty-vt release without waiting for a wrapper ([TDD 0016](../tdds/0016-terminal.md#the-binding)).
- **`alacritty_terminal` stays the fallback** behind the same interface. tako doesn't ship it until it needs it.

## Options

| Area     | Options looked at                                     | Why not                                                                                                                     |
| -------- | ----------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| Terminal | alacritty_terminal, wezterm-term, SwiftTerm, xterm.js | libghostty-vt 1.0 has a stable C API and real users (JetBrains, OrbStack). wezterm-term isn't on crates.io                  |
| Editor   | Zed's editor crate, CodeMirror 6, Monaco, STTextView  | Zed's editor is GPL and tied to Zed. The others don't fit GPUI                                                              |
| Diffs    | `similar`, difftastic only, difftastic as an option   | `similar` is slower. difftastic uses a lot of memory on big files, and marks nearly the same words. See [Changes](#changes) |
| Ghost    | LSP `inlineCompletion` (LSP 3.18)                     | A completion engine, not the agent. Ghost prediction compares your line with the agent's                                    |
| Story    | tako's code only, a new arm only                      | Code alone can't say why. A new arm costs a full run of tokens. The Writer already knows the why                            |
| Git      | `gix` for everything, `git2` (libgit2)                | `gix` can't remove worktrees or push yet. libgit2 is missing newer git features                                             |

## Consequences

- **Good:** every part is a library we can drive from Rust, and every git write goes through the real `git` CLI.
- **Cost:** libghostty-vt only keeps the terminal state. We draw the text grid ourselves.
- **Cost:** gpui-component has no ghost prediction. We build it.
- **Cost:** a ghost prediction costs tokens on every line you finish. You can turn it off in Settings.
- **Limit:** a diff without a story file gets an order from code, which can't know the why. It's still better than files in alphabetical order.
- **Risk:** gpui-component and GPUI are not 1.0 yet `[AI INFERRED]`. Their API can change. See [0001](0001-app-shell.md).
- **Limit:** FSEvents can miss events in huge trees. The `git status` check covers this.

## Open

From the [terminal spike](#terminal-spike-results):

- **Key to screen in tako.** Measure it with a real keyboard, a separate `takod`, and the full UI, on 60 Hz and 120 Hz displays.

## Changes

- **2026-12-26:** @andresousadotpt decided to drop the structural mode with `difftastic`. This ADR first had it as an option, as a separate program at a pinned version. On 248 changed Rust files of tako, `difftastic` 0.72.0 also marked 92% of what tako's word diff marks. In 121 files, the two were the same. It would be 10 MB to download and 86 MB on disk, and its JSON format isn't stable. Only Rust was measured.
- **2026-12-21:** A side effect in `story.yaml` can have a line of text for its files, as screen 11 shows. Files with only paths stay valid ([TDD 0011](../tdds/0011-git.md#the-diff-story)).
- **2026-12-21:** @andresousadotpt decided that at most 2 of the 4 language servers are rust-analyzer, and that a server starts only where you chose to run one. See [Language servers](#language-servers) and [TDD 0012](../tdds/0012-editor.md#language-servers).
- **2026-12-21:** @andresousadotpt decided that tako uses its own binding to libghostty-vt, and doesn't build the `alacritty_terminal` fallback until it needs it. See [Notes for the terminal TDD](#notes-for-the-terminal-tdd) and [TDD 0016](../tdds/0016-terminal.md#the-binding).

## Sources

- libghostty 1.0: https://mitchellh.com/writing/libghostty-1-0
- gpui-component: https://github.com/longbridge/gpui-component
- Zed license: https://github.com/zed-industries/zed
- LSP 3.18: https://microsoft.github.io/language-server-protocol/specifications/lsp/3.18/specification/
- async-lsp: https://docs.rs/async-lsp
- imara-diff: https://docs.rs/imara-diff
- difftastic: https://github.com/Wilfred/difftastic, and its 0.72.0 release, run on 2026-12-26: https://github.com/Wilfred/difftastic/releases/tag/0.72.0
- gitoxide status: https://raw.githubusercontent.com/GitoxideLabs/gitoxide/main/crate-status.md
- git worktree: https://git-scm.com/docs/git-worktree
- notify: https://docs.rs/notify

Read or run on 2026-12-21, for the [terminal spike](#terminal-spike-results):

- libghostty-vt 1.0.1, its versioning, and its release files: https://github.com/ghostty-org/ghostty/blob/vt-1.0.1/PACKAGING-LIBGHOSTTY.md
- `ghostty-vt` 0.9.0 and `ghostty-vt-sys` 0.9.0, source and build script: https://crates.io/crates/ghostty-vt
- `libghostty-vt-sys` 0.2.2, its pinned commit: https://crates.io/crates/libghostty-vt-sys
- `alacritty_terminal` 0.26.0, and `vte` 0.15.0 for the OSC codes it reads: https://crates.io/crates/alacritty_terminal
