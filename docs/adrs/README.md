# Architecture decisions

Each ADR (architecture decision record) holds one decision: what we chose, what else we looked at, and why.

## Goals

Every decision serves three goals, in this order:

1. **Fast.** Fast start, no input lag, smooth scrolling, low memory.
2. **macOS first.** It must feel at home on a Mac.
3. **Linux later.** Nothing we pick may block a Linux port.

## Records

| ADR                                | Decision                                                                                                                                     | Status   |
| ---------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- | -------- |
| [0001](0001-app-shell.md)          | Build the app in Rust with GPUI, a UI framework that draws on the GPU                                                                        | Accepted |
| [0002](0002-process-model.md)      | A background daemon, `takod`, runs the work and keeps running after you quit. The app and the `tako` CLI talk to it                          | Accepted |
| [0003](0003-agents.md)             | Talk to every agent through ACP. An agent profile holds what differs per agent. No agent gets special treatment                              | Accepted |
| [0004](0004-code-views.md)         | Terminal: libghostty-vt. Editor: gpui-component. Git: the `git` CLI, so any git repo works                                                   | Accepted |
| [0005](0005-storage-search.md)     | Files in `~/.tako` stay the source of truth. SQLite and tantivy are indexes. Embeddings are optional                                         | Accepted |
| [0006](0006-system.md)             | Secrets in the Keychain, held by `takod`. Notifications from a helper app that `takod` opens. Local crash reports. The right ⌘ dictation key | Accepted |
| [0007](0007-dictation.md)          | Dictation with Parakeet, an open model that runs on your computer                                                                            | Accepted |
| [0008](0008-release.md)            | Ship a notarized `.dmg` on GitHub releases, and a cask in our Homebrew tap. Sparkle updates                                                  | Accepted |
| [0009](0009-git-hosts.md)          | Pull requests and issues on GitHub and GitLab, through `gh` and `glab`                                                                       | Accepted |
| [0010](0010-agent-context.md)      | Tell agents about tako's data through MCP server instructions and an ACP system prompt, never through repo files                             | Accepted |
| [0011](0011-ci-security.md)        | CI never runs untrusted code near secrets. Actions are locked. Release secrets wait for the owner's approval                                 | Accepted |
| [0012](0012-mcp-servers.md)        | Your MCP servers live in one tako list, global or repo, and reach every agent over ACP. Agent configs only when you ask                      | Accepted |
| [0013](0013-permission-modes.md)   | Sessions and bots use five permission modes and one list of allow, ask, and deny rules, answered by tako                                     | Accepted |
| [0014](0014-trust-sandbox.md)      | A repo's config runs only after you trust the repo. Bots run in an OS sandbox. Only `takod` pushes                                           | Accepted |
| [0015](0015-license.md)            | tako's code is under the MIT License                                                                                                         | Accepted |
| [0016](0016-model-settings.md)     | A model setting is an agent, a model, and an effort. One default, and an arm, loop, or session can set its own. The first one set wins       | Accepted |
| [0017](0017-handoffs.md)           | An arm hands the next arm a short summary, its decisions, and file paths, never its transcript                                               | Accepted |
| [0018](0018-bot-files.md)          | A bot is a Markdown file: its goal in the body, the rest in frontmatter. A schedule is a YAML file that runs a script, not a bot             | Accepted |
| [0019](0019-shipped-agents.md)     | tako ships profiles for eight agents: Claude Code, Codex, Gemini CLI, Antigravity CLI, Kiro CLI, OpenCode, GitHub Copilot CLI, Grok Build    | Accepted |
| [0020](0020-profile-delivery.md)   | An agent profile passes deny rules and isolation through `_meta`, start flags, env, or a file tako writes                                    | Accepted |
| [0021](0021-fuzzy-search.md)       | Fuzzy search with `frizbee`, inside the `tako-search` crate only                                                                             | Accepted |
| [0022](0022-model-engine.md)       | Run models with ONNX Runtime from Microsoft's own release, through `ort`, in a process of their own                                          | Accepted |
| [0023](0023-docs-site.md)          | Publish every doc in the repo as one site, built with Starlight, on GitHub Pages                                                             | Accepted |
| [0024](0024-arm-and-loop-files.md) | Arm files with one job and five tool words, and loop files with one list of stages and gates                                                 | Accepted |
| [0025](0025-getting-agents.md)     | tako runs the agent you have, fetches only its small adapter, and installs other agents from a list                                          | Accepted |

## Speed budget

Targets from the first build. A change that misses one is a bug.

`make check-speed` checks redaction, search, the diff engine, the notes, start time, typing, the terminal, the CLI, and memory every night on `main` ([TDD 0004 › CI](../tdds/0004-tests.md#ci)). It builds release and fails when a measure misses its target:

- **Redaction:** the median of 10 runs of `tako_redact::redact` on one 16 KB tool call output, with 20 values in the secret store. `takod` runs it on each `arm.update` ([TDD 0008](../tdds/0008-session-view.md#redaction)). It took 0.2 ms on an Apple M4 Pro. A second measure redacts a 160 KB Markdown file, because a search redacts whole files. It took 1 ms.
- **Search:** the median of 10 runs of `tako_search::rank` on two lists, for the [command palette](../tdds/0013-command-palette.md#checks). Each run ranks five queries, and the slowest one counts. On an Apple M4 Pro, 1,000 rows took 0.03 ms and 256,000 file paths took 4.7 ms. CI checks the file paths against < 30 ms, because its runner took 12.5 to 18.4 ms.
- **Diff engine:** the median of 10 runs on one 10,000-line file, with a change every 20 lines: its lines, its words, and the patch ([TDD 0011](../tdds/0011-git.md#diff-engine)). It took 2.5 ms on an Apple M4 Pro.
- **Notes:** the median of 10 runs on 10,000 notes of 2 KB ([TDD 0025](../tdds/0025-notes.md#checks)). Each run asks for the list five times, with and without words and filters, and the slowest one counts. It took 20 ms on an Apple M4 Pro.
- **Start:** the app starts, connects to `takod`, loads the last session, and lays out its first frame. Then it prints the time since the process started, and quits. The check runs it once first, because macOS checks a new binary on its first launch ([0001](0001-app-shell.md)). Then it takes the median of 10 runs.
    - `tako-app --measure-start` lays out the frame in a hidden window without drawing it. `make check-speed` uses it, so the 11 starts open no window on your Mac.
    - `tako-app --measure-start-window` draws the frame in a real window. CI uses it: the macOS runner logs in to a desktop, so it has a display.
    - CI checks start against < 600 ms, not < 300 ms. Its runner is a 3-CPU VM: there, a real window took 426 ms, and 227 to 278 ms on an Apple Silicon Mac. The CI limit still catches a big slowdown. The release check holds start to < 300 ms.
- **Typing:** the median of 500 keys in the editor, in each of four sample files ([TDD 0012](../tdds/0012-editor.md#speed)). It prints the 99th percentile too, which counts in the release check. CI checks the median against < 30 ms, because its runner took 17.4 to 19.5 ms. `tako-app --measure-typing` opens a real window for each file, for about 20 seconds.
- **Terminal:** the median of 500 keys in a real shell, alone and next to a terminal that prints a log ([TDD 0016](../tdds/0016-terminal.md#speed)). It prints the 99th percentile too, which counts in the release check. `tako-app --measure-terminal` opens a real window for about 40 seconds. It's skipped on a Mac with System Integrity Protection off, like CI's.
- **CLI:** the time `tako <folder>` takes until the open app shows the session. The median of 10 runs. The app runs as usual here, so this step opens one window.
- **Memory:** the app and `takod` together, after 5 seconds idle with one session. It's `phys_footprint` from `footprint`, the number Activity Monitor shows.

The owner checks start, key to screen, and scrolling on a real Mac before each release ([release checks](0008-release.md#release-checks)).

| What                                                                                                         | Target   |
| ------------------------------------------------------------------------------------------------------------ | -------- |
| Start to a usable window                                                                                     | < 300 ms |
| Key press to screen                                                                                          | < 16 ms  |
| `tako` CLI to a session in the open app                                                                      | < 100 ms |
| Scroll a 10,000-line diff                                                                                    | 120 fps  |
| Memory of the app and `takod` together, with one idle session, without a loaded dictation or embedding model | < 200 MB |
| Redact one 16 KB tool call output, with 20 values in the secret store                                        | < 2 ms   |
| Redact a 160 KB Markdown file                                                                                | < 20 ms  |
| Rank 1,000 command palette rows                                                                              | < 2 ms   |
| Search 256,000 file paths                                                                                    | < 16 ms  |
| Compare a 10,000-line file in `takod`, lines and words                                                       | < 20 ms  |
| List or search 10,000 notes in `takod`                                                                       | < 50 ms  |

**Key press to screen** starts at the key event in GPUI and ends when the frame that shows it goes to macOS. The display adds up to one refresh: 17 ms at 60 Hz, 8 ms at 120 Hz.

## Write a new ADR

Use the [`adr` skill](../../.agents/skills/adr/SKILL.md).
