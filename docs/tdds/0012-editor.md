# 0012 The editor

**Status:** Accepted · 2026-12-21

## Context

tako has a small editor for when you want to write code yourself ([Workspace](../product/workspace.md#editor)). This TDD plans it: the app holds the text and draws it, and `takod` runs the language servers and asks for the ghost prediction.

It covers three builds:

| Issue | What it builds                                                                               |
| ----- | -------------------------------------------------------------------------------------------- |
| #33   | The editor: open, edit, save, highlighting, colors for Markdown files, and New terminal here |
| #34   | Language servers that start only when needed: go to definition, hover cards, and problems    |
| #35   | Ghost prediction                                                                             |

It follows these docs:

| Doc                                                         | What it decides for this build                                                                              |
| ----------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| [ADR 0002](../adrs/0002-process-model.md)                   | `takod` owns work that outlives the app. The app is the UI                                                  |
| [ADR 0004](../adrs/0004-code-views.md)                      | gpui-component's editor, `async-lsp`, the language server limits, and where the ghost prediction comes from |
| [ADR 0014](../adrs/0014-trust-sandbox.md#repo-trust)        | Nothing from a repo runs before you trust it                                                                |
| [Speed budget](../adrs/README.md#speed-budget)              | Key press to screen in under 16 ms                                                                          |
| [Settings](../product/settings.md#one-file)                 | The Ghost prediction switch and the Code font                                                               |
| [TDD 0001](0001-token-use.md)                               | The usage log                                                                                               |
| [TDD 0002](0002-takod.md#names)                             | Method names, error codes, `PROTOCOL`, and the 8 MiB line limit                                             |
| [TDD 0003](0003-storage.md#tako)                            | Repo IDs and the files in `~/.tako/repos/`                                                                  |
| [TDD 0005](0005-agents.md#worktrees)                        | An arm's worktree, how `takod` finds programs on your `PATH`, and how it stops them                         |
| [TDD 0006](0006-gates.md#repo-trust)                        | The trust states                                                                                            |
| [TDD 0008](0008-session-view.md), [TDD 0009](0009-theme.md) | The session view, the shared parts, and the rule for UI TDDs                                                |

Four other TDDs touch it:

- **[TDD 0011](0011-git.md#watching)** (git) builds the right pane and the worktree watcher.
- **[TDD 0013](0013-command-palette.md#takod)** (command palette) finds files by name with `file.find`. The editor only opens them.
- **[TDD 0014](0014-plan-compare.md#the-compare-view)** (plan and compare) builds the compare view.
- **[TDD 0015](0015-code-intelligence.md)** (code intelligence) adds the rest of what an IDE gives, like Find uses, completion, and rename. It builds on the language servers here.

### Mockup screens

| Screen                                                          | What it shows for this build                                                                                                                                                                                                                                                                                                                     |
| --------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| [12 Editor](../../design/previews/ship-a-feature/12-editor.png) | The editor in the right pane. A head with the repo badge, the path, a blue dot for unsaved text, and **Expand**. Line numbers, and the line with your caret on `ice`. Under it the ghost prediction in gray, with the chip "Writer · Tab to take". A hover card with a type. A status line: "Ln 9, Col 34", "No problems", "Ghost prediction on" |
| [19 Notes](../../design/previews/notes/19-notes.png)            | A note. The Notes page decides its own Markdown view when it's built                                                                                                                                                                                                                                                                             |

Screen 12 also shows parts that other work builds: the card "Your line and the Writer's" (the learning loop), dictation (#17), and the terminal popover (#32).

The [Editor](../../design/previews/editor/README.md) screens show more states:

| Screen                                                                                                                | What it shows                                                                                                 |
| --------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| [75 Editor, expanded](../../design/previews/editor/75-expanded.png)                                                   | **Collapse** in place of **Expand**. The session's top bar stays                                              |
| [76 Files with limits, and a failed save](../../design/previews/editor/76-limits-and-failed-save.png)                 | A read-only file, plain mode, a file tako can't edit, a save that fails, and a folder that macOS blocks       |
| [77 When a file changes on disk](../../design/previews/editor/77-changed-on-disk.png)                                 | The banner, **Compare**, a deleted file, and the question about unsaved text                                  |
| [78 tako's syntax theme](../../design/previews/editor/78-tako-syntax-theme.png)                                       | tako's own colors in light and dark, in the editor, a diff, and a tool call                                   |
| [79 Built-in syntax themes](../../design/previews/editor/79-built-in-syntax-themes.png)                               | The other built-in themes on the same code, and the three colors tako changes                                 |
| [89 Choose when a language server runs](../../design/previews/editor/89-language-server-choice.png)                   | The two questions, what each answer lets the repo do, and the [program files](#program-files)                 |
| [90 A changed program file](../../design/previews/editor/90-changed-program-file.png)                                 | The change, **Accept and start**, and **Not now**                                                             |
| [91 The language server's states](../../design/previews/editor/91-language-server-states.png)                         | The status line for a server that's off, missing, starting, running, or stopped                               |
| [183 A program from the repo](../../design/previews/editor/183-language-server-repo-program.png)                      | The status line, and the choice with the program that a program file names                                    |
| [92 Repos: language servers](../../design/previews/repos-and-settings/92-repos-language-servers.png)                  | The same choices on [screen 9, Repos](../../design/previews/repos-and-settings/9-repos.png)                   |
| [112 Close the editor](../../design/previews/editor/112-close-the-editor.png)                                         | The × at the end of the head                                                                                  |
| [113 When tako can't read a file](../../design/previews/editor/113-cant-read-a-file.png)                              | A file that isn't there, permission denied, a folder that macOS blocks, and a path to a folder                |
| [114 Narrow window: the editor](../../design/previews/editor/114-narrow-editor.png)                                   | The editor in the thread's place, under the tabs **Thread** and **Editor**                                    |
| [115 Narrow window: back in the thread](../../design/previews/editor/115-narrow-thread.png)                           | The thread, with the **Editor** tab still there                                                               |
| [116 A path in the thread](../../design/previews/editor/116-path-in-the-thread.png)                                   | A path in a tool call: normal, with the mouse on it, in an open tool call, and outside the session's folders  |
| [117 Search in a file](../../design/previews/editor/117-search-in-a-file.png)                                         | The search panel with matches, with no match, with replace, and in a read-only file                           |
| [118 Editor, expanded, in dark](../../design/previews/editor/118-expanded-dark.png)                                   | Screen 75 in dark                                                                                             |
| [119 Files with limits, and a failed save, in dark](../../design/previews/editor/119-limits-and-failed-save-dark.png) | Screen 76 in dark                                                                                             |
| [120 When a file changes on disk, in dark](../../design/previews/editor/120-changed-on-disk-dark.png)                 | Screen 77 in dark                                                                                             |
| [124 A Markdown file](../../design/previews/editor/124-markdown-file.png)                                             | A `.md` file in the right pane and expanded, in light and dark                                                |
| [218 Ghost prediction, every state](../../design/previews/editor/218-ghost-prediction.png)                            | The chip when Tab takes the line and when you click, the same line, a cut line, failures, and the status line |

The **Syntax theme** row is on [screen 222, Settings](../../design/previews/repos-and-settings/222-general-pictures.png).

### What the editor library gives

Read in the source of gpui-component 1.0.0 and gpui-base 1.0.0, the versions tako pins. gpui-component draws the editor. Its engine is in gpui-base, in `src/input/`.

| Topic              | What the source does                                                                                                                                                                                                     | File                                                                 |
| ------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------- |
| Editing            | Rope buffer, undo, many carets, folding, indent, search and replace, soft wrap                                                                                                                                           | `base/state.rs`, `editor/`                                           |
| Edits as events    | `InputEditsEvent` holds each edit and the text after it, in order                                                                                                                                                        | `base/state.rs` 160                                                  |
| Highlighting       | tree-sitter. Each edit parses for up to 2 ms on the main thread, then goes on in the background. Text over 256 KB always parses in the background. Only visible lines get colors, and a line over 10,000 bytes gets none | gpui-component `highlighter/input_adapter.rs`, `base/element.rs` 120 |
| Language servers   | Hooks for completion, hover, definition, and more, each with a function you write. **No client, no process, no text sync, no crash rules**                                                                               | `editor/lsp/mod.rs`                                                  |
| Go to definition   | Cmd+hover asks, and Cmd+click opens the first answer. It passes the target to a `show_document` function. Without that function, it jumps to that line of the file you're in, which is wrong for another file            | `editor/lsp/definitions.rs`                                          |
| Columns            | Its `Position` counts characters. LSP counts UTF-16 units by default, so an emoji earlier in the line gives a different column                                                                                           | `base/rope_ext.rs` 198, 331                                          |
| Inline completion  | Text at the caret, dropped when the caret moves or you press Enter                                                                                                                                                       | `editor/lsp/completions.rs`                                          |
| Rows between lines | A `Spacer` adds blank rows under a line. They have no line number, and the caret, selection, and search skip them. `row_bounds` gives a row's place on screen                                                            | `editor/spacers.rs`, `base/state.rs` 5142                            |
| Replace the text   | `set_value` clears undo. `replace_all` keeps undo, but loses your caret and scroll                                                                                                                                       | `base/state.rs` 1413                                                 |
| Line ends          | `\r\n` stays as it is, but Enter adds `\n`. So a file with `\r\n` ends up mixed                                                                                                                                          | `base/state.rs`                                                      |

**What it lacks:** reading and saving files, noticing a change on disk, a large-file mode, a language server client, and a ghost prediction. tako builds these.

Each language's grammar is a cargo feature. The app turns on the 12 it needs. The JSON grammar is always in.

**Syntax colors come from a highlight theme.** Its source says the format is "compatible with the Zed theme format". It has 41 color names, like `keyword`, `string`, and `comment.doc`, each with a color, a style, and a weight. `string.escape` falls back to `string`. The same theme colors the editor, the `Diff` view, and code in Markdown (`src/highlighter/registry.rs`).

### How fast it is

Measured on 2026-12-21 on an M4 Pro, in a throwaway program outside the repo. It types into gpui-base's editor and draws the frame, with real macOS text and no window. So it leaves out the GPU and the screen. Each row is the slowest of six sets: two runs of letters, line breaks, and braces. Other builds kept the Mac busy (load 17 to 22 on 12 cores).

| File                         | Highlighting | Open  | Key, 99th percentile | Slowest key |
| ---------------------------- | ------------ | ----- | -------------------- | ----------- |
| Rust, 10,000 lines, 295 KB   | On           | 29 ms | 7.3 ms               | 14.9 ms     |
| Rust, 34,000 lines, 1,011 KB | On           | 18 ms | 2.8 ms               | 5.1 ms      |
| Rust, 50,000 lines, 1,488 KB | On           | 23 ms | 3.2 ms               | 4.0 ms      |
| 200,000 lines, 6,000 KB      | Off          | 25 ms | 0.5 ms               | 0.8 ms      |
| One line of 976 KB           | On           | 24 ms | **237 ms**           | **281 ms**  |
| One line of 976 KB           | Off          | 3 ms  | 2.0 ms               | 4.8 ms      |

- **One long line with highlighting misses the target.** With highlighting off, it's fast. That row "On" comes from one earlier run.
- **A busy Mac can miss it too.** In that same earlier run, the 10,000-line file had a 99th percentile of 32 ms.
- **Not measured:** the time to the screen in a real window, scrolling, and highlighting with soft wrap on.

### Language servers today

Tested with rust-analyzer 0.3.3154 and `tsc` 7.1.2, in small sample repos:

- **rust-analyzer runs the repo's code.** Its docs say it "assumes that all code is trusted". Build scripts and proc macros run by default. `.cargo/config` and `rust-toolchain.toml` can also swap `rustc` for any program ([security][ra-security]).
- **Its settings can turn that off.** With build scripts, proc macros, and `checkOnSave` off, a `build.rs` didn't run. With them on, it ran.
- **But a repo's `rust-analyzer.toml` beats the settings tako sends.** With `checkOnSave = true` in that file, a save ran `cargo check`, and so `build.rs`. With `rustfmt.overrideCommand`, a format ran the repo's script.
- **`tsc` runs the repo's code only when the client says so.** A `tsconfig.json` can name a **content mapper**: an npm package that turns a file like `.vue` into TypeScript. `tsc` starts its program only with `runExternalCode: true` in the start options. By default and with `false`, it didn't run. Old-style `plugins` in `tsconfig.json` didn't run either.
- **`tsc` can also fetch types from npm** for plain JavaScript. The setting `tsserver.automaticTypeAcquisition.enabled` turns that off.
- **rust-analyzer needs a lot of memory.** On tako's own repo, one server peaked at 5.1 GB. With `cachePriming.enable: false`, it peaked at 2.6 GB, but the first hover took 6.4 seconds. Four at once wouldn't fit on many Macs.
- **rust-analyzer watches files itself** when the client doesn't offer to ([config.rs][ra-config]).
- **TypeScript 7 has its own language server:** `tsc --lsp --stdio`. Run with 7.1.2: ready in 81 ms, and a definition in 36 ms. Its npm README doesn't mention the flag.
- **`tsc` watches files itself** when the client doesn't offer to. Our test ran in a sandbox that blocks macOS file events, so `tsc` kept the old text. After `workspace/didChangeWatchedFiles`, it had the new one. Outside that sandbox, its own watcher saw a change in 0.2 seconds, in [tako's sandbox](../adrs/0014-trust-sandbox.md#language-servers-in-the-sandbox) too.
- **On your `PATH` doesn't mean installed.** `rustup` puts a `rust-analyzer` there that fails with exit code 1 when the component is missing.
- **`async-lsp` 0.2.4 uses `lsp-types` 0.95,** and gpui-component uses 0.97. Rust treats them as different types.

What others do:

| Editor  | Trust                                                                                | A file that changed on disk                                           |
| ------- | ------------------------------------------------------------------------------------ | --------------------------------------------------------------------- |
| VS Code | [Restricted Mode][vscode-trust] for a new folder. Extensions decide what still works | Refuses to save, and asks you to compare ([setting][vscode-conflict]) |
| Zed     | [Restricted Mode][zed-trust] for a new worktree. Language servers don't start        | Not checked                                                           |

## Goals

- **A key press reaches the screen in under 16 ms,** with a language server and the ghost prediction on.
- Open, edit, and save a file in a session's worktree.
- **Your text is never lost without a question,** even when an arm writes the same file.
- Cmd+click goes to a definition in a Rust and a TypeScript file.
- Hovering a name shows its type, and problems show under the text.
- A language server starts only when you open a file it can read, and only where you chose for that repo.
- You pick the syntax colors: a built-in theme, or your own file.
- The ghost prediction asks once per finished line, and never while its setting is off.

## Non-goals

- **Finding files by name.** TDD 0013 does it.
- **Find uses, completion, rename, format, and the rest of what an IDE gives.** [TDD 0015](0015-code-intelligence.md) plans them.
- **Themes for the rest of the app.** A syntax theme colors only code. The app keeps tako's own light and dark theme.
- **Merging your text with an arm's.** You pick one side per file, and copy what you need from the other.
- **Installing language servers.** tako shows you the command.
- **The card "Your line and the Writer's" and the blank you fill.** They belong to the learning loop. The card can use the ghost prediction's data.
- **The Notes page.** It decides its own Markdown view when it's built.
- **Getting unsaved text back after a crash of the app.** Quitting and closing do ask.

## Design

```text
 app                                           takod
 ┌──────────────────────────────┐              ┌──────────────────────────────┐
 │ keys ─► text ─► highlight    │  edits       │ language servers             │
 │          │       ─► screen   │ ───────────► │   rust-analyzer, tsc         │
 │          │                   │ ◄─────────── │                              │
 │          │      problems,    │  answers     │ ghost prediction             │
 │          │      definitions  │              │   a small agent session      │
 │          ▼                   │              └──────────────┬───────────────┘
 │   read and save the file     │                             │ reads
 └──────────┬───────────────────┘                             │
            └──────────────────► the worktree ◄───────────────┘
                                      ▲
                                      └── arms write here too
```

**A key press never waits for `takod`.** The text, the highlighting, and the drawing are all in the app. Everything from `takod` arrives later and changes only what's around your text.

Limits with no source, like sizes and times, are first guesses `[AI INFERRED]`. The build measures them.

### What runs where

| Job                               | Where   | Why                                                                                                                                     |
| --------------------------------- | ------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| Text, undo, highlighting, drawing | App     | A key press has 16 ms. A trip over the socket isn't needed                                                                              |
| Read and save the file            | App     | [TDD 0002](0002-takod.md): methods pass paths, not file content. A save works while `takod` restarts                                    |
| Notice a change on disk           | App     | It's one `stat` of one file. `takod`'s watcher skips ignored files, and folders no arm works in                                         |
| Language servers                  | `takod` | It has the trust state, your login shell's `PATH`, and the code that stops a process and its children. One pool can hold the limit of 4 |
| Ghost prediction                  | `takod` | Only `takod` talks to agents                                                                                                            |

### Parts

**In the app,** in `crates/app/src/editor/`:

| Part             | File                                                                      | Job                                                                                                           |
| ---------------- | ------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| Editor view      | `view.rs`                                                                 | The head, the text, the banner, and the status line. In the right pane, or expanded                           |
| Open files       | `open_files.rs`                                                           | One entry per open file: its text, its state on disk, and where you were                                      |
| File store       | `file_store.rs`                                                           | Read, check, and save a file. No UI                                                                           |
| Folders          | `folders.rs`                                                              | The session's folders and worktrees, and which of them holds a path                                           |
| Text             | `text.rs`                                                                 | Bytes to text and back: UTF-8, line ends, and the byte order mark. Pure                                       |
| Menu             | `menu.rs`                                                                 | The rows of the right-click menu, and which ones are gray                                                     |
| Can't open       | `cant_open.rs`                                                            | Why a file can't open, and its buttons                                                                        |
| Question         | `question.rs`                                                             | The question about unsaved text                                                                               |
| Disk edits       | `disk_edits.rs`                                                           | Turn "the text I have" and "the text on disk" into line edits, with `imara-diff`. Pure                        |
| Disk look        | `disk_look.rs`                                                            | One look at the open file on disk: nothing new, new text, deleted, or a file you can't edit. No UI            |
| On disk          | `on_disk.rs`                                                              | Look every second, take new text, and show the banner and its buttons                                         |
| Who changed it   | `who.rs`                                                                  | The arm whose tool call changed the file. No UI                                                               |
| Compare          | `compare.rs`                                                              | The disk on the left and your text on the right                                                               |
| Languages        | `languages.rs`                                                            | Path to language, highlighting on or off, soft wrap on or off. Pure                                           |
| Text sync        | `language_server/sync.rs`                                                 | What to send to `takod` next for one text: open, edits, a save, or a close. Pure                              |
| Places           | `language_server/places.rs`                                               | Byte columns to the library's positions and back. Pure                                                        |
| Language link    | `language_server/link.rs`                                                 | One task per open text that sends its calls in order. Shows the problems                                      |
| Go to            | `language_server/go_to.rs`, `lookup.rs`, `place_list.rs`, `place_rows.rs` | Cmd+click, F12, and the list of places ([TDD 0015](0015-code-intelligence.md#parts))                          |
| Same symbol      | `language_server/same_symbol.rs`                                          | Light the other uses of a name ([TDD 0015](0015-code-intelligence.md#parts))                                  |
| Symbols          | `symbols/`                                                                | The names in the file ([TDD 0015](0015-code-intelligence.md#symbols-in-the-file))                             |
| Folding          | `folding.rs`                                                              | Fold, unfold, and the count of hidden lines                                                                   |
| Problems list    | `language_server/problems/`                                               | The list, F8, and the card ([TDD 0015](0015-code-intelligence.md#problems-list))                              |
| Completion       | `language_server/completion/`                                             | When the list of names opens, its rows, and its keys ([TDD 0015](0015-code-intelligence.md#completion))       |
| Signature help   | `language_server/signature/`                                              | The card with the parameters ([TDD 0015](0015-code-intelligence.md#signature-help))                           |
| Hover card       | `language_server/hover.rs`                                                | Ask about the name under the mouse, and show the card                                                         |
| Server's state   | `language_server/status.rs`, `labels.rs`                                  | The words and the button of the status line for each state. Pure                                              |
| Choice           | `language_server/choice.rs`                                               | Your picks, and what they mean for this file. Pure                                                            |
| Cards            | `language_server/card.rs`, `choice_card.rs`, `review_card.rs`             | Load, draw, and send the choice and the review                                                                |
| Finished lines   | `finished_line.rs`                                                        | Decide when you finished a line. Pure                                                                         |
| Ghost prediction | `ghost_prediction/`                                                       | Which line you finished, the setting, the spacer, the gray line and its chip, and the note in the status line |
| Syntax themes    | `../theme/syntax/`                                                        | Read the built-in themes and yours, check them, and give the library the one you picked                       |

**In `takod`:**

| Part             | Where                                                                        | Job                                                                                                            |
| ---------------- | ---------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------- |
| Server list      | `language_servers/list.rs`                                                   | Which program serves which language, its arguments, and its install command                                    |
| Registry         | `language_servers.rs`                                                        | Every server and open text. The methods talk to it                                                             |
| Pool             | `language_servers/pool.rs`                                                   | Which server must stop to make room, and what a crash means. Pure: it takes the time as an argument            |
| Server           | `language_servers/server.rs`, `running.rs`                                   | One task per worktree and language: check, start, answer, stop, and start again                                |
| Check            | `language_servers/check.rs`, `installed.rs`                                  | Ask the rules, then find the program and its version                                                           |
| Sandbox          | `language_servers/sandbox.rs`, `cargo_folder.rs`, `cargo_fetch.rs`           | What a server may write and read, and the libraries of a Rust repo                                             |
| Client           | `language_servers/client.rs`, `start_options.rs`                             | One program over `async-lsp`: what tako sends at the start, the texts, and the requests                        |
| Problem requests | `language_servers/problem_requests.rs`                                       | Ask `tsc` for the problems of each open text                                                                   |
| Closed files     | `language_servers/closed_files.rs`                                           | Read the problems of files you didn't open, and cap them                                                       |
| Completion       | `language_servers/completion/`                                               | Filter, rank, and cap a server's names, and read their docs                                                    |
| Signature        | `language_servers/signature.rs`                                              | Turn a server's signature into tako's                                                                          |
| Answers          | `language_servers/answers.rs`                                                | Turn places, hovers, and problems into tako's messages                                                         |
| Symbols          | `language_servers/symbols.rs`, `same_symbol.rs`                              | Check and cap the names in a file, and the uses of one ([TDD 0015](0015-code-intelligence.md#parts))           |
| Repo symbols     | `language_servers/symbol_search.rs`, `session_servers.rs`, `repo_symbols.rs` | Ask the servers of a session for names in the repo ([TDD 0015](0015-code-intelligence.md#symbols-in-the-repo)) |
| Watch            | `language_servers/watch.rs`, `watched_files.rs`                              | Watch the folder of a running server: program files, and the files `tsc` asks for                              |
| Choices          | `language_servers/choices.rs`                                                | Your choice per repo and language, and whether a server may run in a worktree. Pure                            |
| Program files    | `language_servers/program_files.rs`                                          | Find them, keep the versions you accepted, and make the diff                                                   |
| Documents        | `language_servers/documents.rs`, `texts.rs`                                  | A copy of each open text, and the change from byte to UTF-16 columns                                           |
| Ghost prediction | `ghost_prediction.rs`, `ghost_prediction/`, `arms/side_agent.rs`             | The agent session, the prompt, and the check of its answer                                                     |
| Methods          | `language_server_methods.rs`, `ghost_prediction_methods.rs`                  | Read the params, call the parts                                                                                |

### Open a file

A file opens from a path in the thread's tool calls, from Cmd+click, from a file in the Diff tab, and from the command palette.

**A path in the thread** ([screen 116](../../design/previews/editor/116-path-in-the-thread.png)) opens at its line. It gets a line under it only while the mouse is on it. A path outside the session's folders is plain text, not a link.

**An arm writes the paths in the thread, so tako doesn't trust them.** Only a path inside the session's folders is a link. A path with `..` never is. If the path is a link on disk that leads outside, the file opens read-only.

1. The app reads it on a background thread, with its hash, size, times, and mode.
2. The editor takes the right pane in place of its tabs. **Expand** gives it the whole area next to the sidebar, under the session's top bar ([screen 75](../../design/previews/editor/75-expanded.png)). **Collapse** puts it back. The × closes the file and brings the tabs back ([screen 112](../../design/previews/editor/112-close-the-editor.png)). Compare has no ×.
3. The head shows the repo badge and the path. A file in an arm's worktree also shows the arm's name, since the same path can exist in two worktrees.
4. The language server hears about it, if there is one for this language.

One file shows at a time. ⌃- goes back to the one before. tako keeps every file with unsaved text, and the last 10 without. Each session keeps its own open file.

**In a window under 1,180 px,** the editor takes the thread's place, and has no **Expand**. While a file is open, the tabs are only **Thread** and **Editor** ([screen 114](../../design/previews/editor/114-narrow-editor.png) and [screen 115](../../design/previews/editor/115-narrow-thread.png)). A terminal you had open is hidden, and keeps running. You see it again when you close the file.

- The blue dot on **Editor** means unsaved text.
- A path you click opens in **Editor**. A session you come back to starts with **Thread**.
- ⌘W closes the file from both tabs. Then the tabs of the right pane come back, with the one you used last.

| The file                                                  | What happens                                                                                                            |
| --------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- |
| Up to 1 MB                                                | Everything on                                                                                                           |
| Over 1 MB, or with a line over 10,000 bytes               | **Plain mode:** no highlighting, no language server, no ghost prediction. The status line says "Plain mode, large file" |
| Over 20 MB, not UTF-8, or binary                          | Doesn't open. "tako can't edit this file", with the reason, like "It isn't text", and **Open in another app**           |
| Outside the session's folders, like a library's source    | Opens read-only. The status line says "Read-only: outside this session's folders"                                       |
| A folder                                                  | Doesn't open. "tako can't open a folder", with **Show in Finder**                                                       |
| Not there anymore, permission denied, or blocked by macOS | Doesn't open. "tako can't open this file", with the reason. See [Errors](#errors)                                       |

No error has **Try again**: click the path again to open the file again.

**Highlighting** covers Rust, TypeScript, JavaScript, JSON, YAML, TOML, Markdown, Python, Go, Bash, HTML, and CSS. Other files open as plain text with everything else on. The grammars build only on macOS, in the app and in [`takod`](0011-git.md#no-story-file), so `make check-linux` doesn't have to compile their C code (#105).

#33 asks for highlighting on a background thread. The library first tries for up to 2 ms on the main thread, so most edits get their colors in the same frame. tako keeps that: it fits in the 16 ms.

**A Markdown file** opens in the same editor as code, with line numbers and the code font. Only soft wrap is added. The text gets its own colors, like [screen 124](../../design/previews/editor/124-markdown-file.png): see [Colors for Markdown](#colors-for-markdown). Links, images, and HTML stay text: a click only moves the caret, and nothing loads.

**No Markdown mode for now.** It would hide the line numbers and use the interface font. The library can't change the size of a heading or hide the marks, so the mode would hardly differ from this. @andresousadotpt decided that on 2026-12-22. It can come back with the Notes page.

### Save

⌘S saves. A blue dot shows unsaved text.

1. Follow links to the real file. If it's outside the session's folders, the file is read-only. So a link an arm made can't send your save to another place.
2. Read the disk again. If it isn't what you opened, stop and show the banner from [A file that changes on disk](#a-file-that-changes-on-disk).
3. Write a temp file in the same folder, with the same mode, and flush it.
4. Rename it over the old one. Keep the new hash, so tako knows this change was yours.

- **A file with hard links** gets written in place, since a rename would cut the link. So does a file whose owner tako can't keep. A stop halfway could break such a file, so a copy of the old text stays next to it until the write is done.
- **A failed save** leaves the old file whole. The error band on [screen 76](../../design/previews/editor/76-limits-and-failed-save.png) says why, and your text stays.
- **`\r\n` files stay that way.** The text uses `\n` while you edit, and gets `\r\n` back on save. A mixed file isn't changed. A byte order mark and a missing last line break stay too.
- **A small gap remains:** tako checks the file once more right before step 4. An arm that writes between that check and the rename loses its write. macOS has no rename that checks the old content `[AI INFERRED]`. The arm's version stays in its tool call in the thread.
- **Closing or quitting with unsaved text** asks: **Save**, **Don't save**, or **Cancel**. When you quit, one question covers every unsaved file and lists them ([screen 77](../../design/previews/editor/77-changed-on-disk.png)). ⌘W closes the editor first, and the window only when no editor is open. The × does the same as ⌘W. **Stop all and quit**, a quit from the Dock, a logout, and deleting a session ask too.
- **Open in another app** opens only images, sounds, videos, and PDFs. An arm could write a file that runs when you open it, so tako shows every other file in Finder.

### A file that changes on disk

The app looks at the open file with one `stat`: every second while it's on screen, when the window comes to the front, and before a save. If the file's ID, size, or times changed, it reads the file and compares the hash.

| Your text | The disk                             | What happens                                                                                                      |
| --------- | ------------------------------------ | ----------------------------------------------------------------------------------------------------------------- |
| Saved     | Changed                              | The editor takes the new text at once. Your caret, scroll, and undo stay. The changed lines light up for a second |
| Unsaved   | Changed                              | Your text stays. A banner shows, and ⌘S waits for your answer                                                     |
| Unsaved   | Not text anymore, or too big to open | Your text stays, and tako writes nothing. The red band says that the file changed on disk                         |
| Unsaved   | Same as your text                    | Counts as saved                                                                                                   |
| Any       | Deleted                              | "This file was deleted on disk. The text here is the only copy.", with **Save it again** and **Close**            |
| Unsaved   | Back to the text you opened          | The banner goes away. Your text stays unsaved                                                                     |

The banner says "**Writer changed this file.** You have unsaved text." It names the arm when an edit, delete, or move in this worktree lists the file, and it came after your text last matched the disk. If not, it says "This file changed on disk." [Screen 77](../../design/previews/editor/77-changed-on-disk.png) shows it.

- **Compare** is the main button. It shows the disk on the left and your text on the right, in gpui-component's `Diff` view, with 4 lines around each change. Both are read-only. **Back** goes back to your text.
- **Keep mine** saves your text over the version the banner told you about. If the file changed again, nothing is written, and the banner stays for the newer version.
- **Take theirs** replaces your text. Undo brings it back.

**A save never answers for you.** While the banner about a change shows, ⌘S and **Save** in the question about unsaved text write nothing.

**While tako waits for your answer, the text counts as unsaved,** even if you typed nothing or took it back. So closing or quitting asks first.

**When the file was deleted:**

- **Save it again** makes the file, and its folder if that's gone too. Once this banner shows, ⌘S does the same.
- **Close** asks about unsaved text first, if you typed any.
- **A new file with the same name** shows the banner about a change. Neither text replaces the other until you choose.
- **A read-only file** has only **Close**.

**How new text goes in:** `disk_edits` finds the changed lines. The app replaces the text from the first changed line to the last in one edit, so one undo takes it back, and then puts your carets and scroll where they were. A Markdown file wraps its lines, so one line can fill many rows: the scroll counts rows, not lines. The library has no public call for several edits in one undo step, and its own ways to replace the whole text lose undo or your place.

**While an arm works in this worktree,** the head says "Writer is on it", as in TDD 0011. You can still type and save.

### Search in a file

⌘F opens gpui-component's search panel over the text, with the text you selected ([screen 117](../../design/previews/editor/117-search-in-a-file.png)). tako changes nothing in it.

- **Enter** goes to the next match, and **⇧Enter** to the one before. **Esc** closes the panel, and you type in the file again.
- **Buttons** match the case, match whole words, and open **Replace** and **Replace All**.
- **A replace is an edit like any other.** The text is unsaved until you save it.
- **A read-only file** has no replace.
- **⇧⌘F opens [text search](0015-code-intelligence.md#text-search)** in the command palette. The library uses it to open replace, so tako turns that off.

### Language servers

| Language               | Program                                         | Install command tako shows           |
| ---------------------- | ----------------------------------------------- | ------------------------------------ |
| Rust                   | `rust-analyzer`                                 | `rustup component add rust-analyzer` |
| TypeScript, JavaScript | `tsc --lsp --stdio`, from TypeScript 7 or later | `npm install -g typescript`          |

`takod` looks for the program on your login shell's `PATH`, and runs it with `--version` for at most 10 seconds. Only the requests for that server wait for it. A failure, or a TypeScript older than 7, counts as not installed. It never uses a program from the session's folders or from an arm's worktree, like the one in `node_modules`. A link into one of them counts too.

- **After 1 second,** the status line says "Looking for rust-analyzer…" ([screen 217](../../design/previews/editor/217-language-server-last-texts.png)). On the wire, that's `starting` with the reason `looking_for_the_program`.
- **When the program is missing,** `takod` reads your shell's `PATH` again and looks once more ([TDD 0005](0005-agents.md#agent-env)). If your shell gives none, the status line says "tako can't find rust-analyzer: it couldn't read your shell's PATH", with **Try again**, and no install command.
- **The rules come first.** `takod` asks for the version only after every rule below holds. It asks in the folder where the server runs, since `rustup` picks the version by folder.
- **The `PATH` the server gets** leaves out relative entries, and folders in the session or in an arm's worktree.

**You choose when a server runs, per repo and per language.** The first time you open a Rust file in a repo, nothing starts. The status line asks, never a dialog: **Choose** opens a card above it ([screen 89](../../design/previews/editor/89-language-server-choice.png)). You can change your choice later from the status line or on the Repos page, between "Rules and skills" and "Business knowledge" ([screen 92](../../design/previews/repos-and-settings/92-repos-language-servers.png)). There are two questions:

| Where it runs                       | What it lets the repo do                                                                                                                  |
| ----------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| **Off**                             | Nothing. You still get highlighting, folding, and search                                                                                  |
| **In your folder**                  | The server reads the repo's code and config. For Rust, the repo's [program files](#program-files) also pick which `rustc` and `cargo` run |
| **In your folder and in worktrees** | The same, also on code an arm just wrote                                                                                                  |

| Run the repo's own code             | What it lets the repo do                                                                                                                                                                                                  |
| ----------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Never**                           | No build scripts, proc macros, `cargo check`, content mappers, or [programs from the repo](#programs-from-the-repo). Names that a macro makes have no definition or type                                                  |
| **In your folder**                  | Rust: `build.rs`, proc macros, programs from the repo, and `cargo check` on save. TypeScript: content mappers. They run in [tako's sandbox](#in-takos-sandbox), but can still read most of your files and use the network |
| **In your folder and in worktrees** | The same, on code an arm just wrote. An arm in Accept edits can write a `build.rs`, and it then runs **without a permission prompt**. The choice says so in these words                                                   |

**An answer you can't pick:** the repo's own code can't run where the server doesn't run. Such an answer is gray and says why: "rust-analyzer doesn't run in worktrees." A click on it does nothing.

**When tako can't save your choice,** the card stays open with your answers, says why in red, and offers **Ask an agent**, **Cancel**, and **Try again**. @andresousadotpt approved both looks on 2026-12-23 ([screen 190](../../design/previews/editor/190-language-server-choice-states.png)).

**Ask an agent keeps your answers.** It opens the agent's session, so the card closes. When you open the card again, your answers are still there. @andresousadotpt decided this on 2026-12-23.

- **They're for the same repo and language,** also from another file, and only until you quit tako.
- **The card opens without the red line.** In amber, it says "These answers aren't saved yet." and what counts until you save them. With no saved choice: "rust-analyzer is still off here." With one: "Your saved ones still count." @andresousadotpt approved this look on 2026-12-23 ([screen 198](../../design/previews/editor/198-answers-not-saved-yet.png)). When the answers are the same as the saved ones, there's no amber line.
- **Cancel, Esc, and the next save that works** drop them, and the amber line with them.
- **They never accept a program file by themselves.** The card reads the program files again and shows them. Nothing runs until you confirm.
- **Accept and start** on a changed program file sends your saved choice, not these answers, since that card doesn't show them.

- **A repo starts with no choice,** so nothing runs. When tako asks, **In your folder and in worktrees** and **Never** are picked, and you confirm or change them.
- **tako never picks arms' worktrees for the repo's own code.** It offers the choice, and says the risk next to it.
- **The second answer can't be wider than the first.**
- **There's no choice for all repos.** Each repo's code is a different risk.

#### With no repo

A folder with no repo, or a repo with no commit, gets the same choice ([RFC 0002](../rfcs/0002-no-repo.md), [screen 209](../../design/previews/editor/209-language-server-no-repo.png)). It has no worktrees, so each question has two answers: **Off** or **In this folder**, and **Never** or **In this folder**.

- **A folder ID** takes the place of the repo ID ([TDD 0003](0003-storage.md#folder-id)). Your trust, your choice, the program files you accepted, and the Cargo folder are kept under it.
- **After the first commit,** all of them move to the new `local/` repo ID, and the server goes on with no restart of `takod`. An answer for a folder inside a repo doesn't move, since the repo is more than that folder.
- **With a remote, tako asks again.** The code in the folder can then be someone else's.
- **`takod` refuses** an answer that covers worktrees.
- **The words change too.** Where a text says "repo", it says "folder", like "This file is outside the folder." The digest of the program files doesn't depend on the word, so tako never asks again because of it.
- **The top folder** is the folder itself. Of the folders above it, only [the files Cargo reads there](#program-files) count.
- **In your home folder, Documents, Desktop, and Downloads,** only the files you open go to the server: it would read everything in them. `takod` checks and watches only the folders on the way to those files. The server starts in its own temp folder. TypeScript can't read a `tsconfig.json` or `jsconfig.json` there, since one could name every file.
- **A single file works too.** With no `Cargo.toml` above it, `takod` names the file in rust-analyzer's `linkedProjects`, next to the projects it found. When you open such a file later, `takod` sends the new list, and rust-analyzer reads it with no new start. With no `tsconfig.json`, TypeScript makes its own project. TypeScript downloads no types.
- **Scratch folders** share one choice per language, asked once, with the code's own build scripts off. `takod` keeps it in `~/.tako/repos/scratch/settings.yaml`.
    - **A smaller card** asks "Start rust-analyzer in scratch folders?" ([screen 209](../../design/previews/editor/209-language-server-no-repo.png)). **Start rust-analyzer** and **Keep it off** both save your answer. Esc saves nothing.
    - **Program files** show in it too, since your answer accepts them. When one can run the folder's own code, the card says that the server stays off here, and the button says **Save**.

@andresousadotpt approved the look on 2026-12-25, and the texts that the screen doesn't show.

**When a server may start.** All of these must hold:

1. The folder has a repo ID or a [folder ID](#with-no-repo). When git fails there, it has none, and tako has no place to keep your choice. The status line then says that the server stopped, and why.
2. Its trust state isn't `untrusted` or `changed`. An arm's worktree has the state of your folder.
3. Your choice covers this language and this folder.
4. You accepted every program file in this folder.
5. When the repo's own code is off, the folder has no `rust-analyzer.toml`, and no program file names [a program from the repo](#programs-from-the-repo).

`takod` checks rules 2 to 5 before each start, and again when a file changes. If one stops holding, it stops the server.

#### Program files

Some files decide which program a language server starts. For Rust: `.cargo/config.toml`, `.cargo/config`, `rust-toolchain.toml`, `rust-toolchain`, `rust-project.json`, `.rust-project.json`, and `rust-analyzer.toml`, in any folder of the repo. A file that a Cargo config includes is a program file too, and so is one that it includes in turn. TypeScript has none.

- **Folders above the repo count too,** up to your home folder. Cargo and `rustup` read `.cargo/config.toml`, `.cargo/config`, `rust-toolchain.toml`, and `rust-toolchain` there, and one of them can name a program in the repo. @andresousadotpt decided on 2026-12-25 that tako checks them and asks you first. The files in your home folder itself are yours, so they don't count.
- **A file that isn't above the repo when the server starts stays hidden from it.** tako checks it at the next start.
- **The choice lists them,** and shows each one's text. Your answer accepts them as they are.
- **A version you haven't accepted stops the server,** in your folder or in a worktree. The status line says "rust-analyzer is off. Writer changed rust-toolchain.toml", with **Review**. You see the diff, with **Accept and start** and **Not now**, the dark button ([screen 90](../../design/previews/editor/90-changed-program-file.png)).
- **When tako can't save your answer,** the card stays open, says why in red, and offers **Ask an agent**, **Try again**, and **Not now**, still the dark button. @andresousadotpt approved this look on 2026-12-23 ([screen 196](../../design/previews/editor/196-changed-program-file-not-saved.png)).
- **An answer that isn't saved accepts nothing,** so the server stays off. `takod` saves your choice first, and only then counts the new version as accepted.
- **`takod` keeps every version you accepted,** so an arm's worktree and your folder can differ. It always reads them in the folder where the server runs.
- **Git-ignored files count too,** and so does the file that a link points to.
- **A program file that tako can't show you keeps the server off.** You can't accept it, and the choice says why: it's outside the repo, a broken link, over 64 KiB, not text, or not in the format its name stands for, like a Cargo config that isn't TOML. The same goes for a repo with more than 200 program files, or with too much text in them.
    - **Over 64 KiB stays off too.** You must be able to review the file in the card. @andresousadotpt decided this on 2026-12-26.

#### Programs from the repo

**A program from the repo is the repo's own code.** It's a program or script in the repo that a program file names. The server stays off in a folder where you didn't allow the repo's own code. Where you did, nothing changes. A program outside the repo is yours, so it doesn't count.

| File                           | Settings `takod` reads                                                                                                                                                       |
| ------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A Cargo config                 | `rustc`, `rustc-wrapper`, `rustc-workspace-wrapper`, `rustdoc`, `linker`, `runner`, `browser`, credential providers and their aliases, and a build target that's a JSON file |
| Compiler flags in it           | `linker`, `link-arg`, `codegen-backend`, `--sysroot`, and other flags with a path                                                                                            |
| `[env]` in it                  | Each variable that picks a program, a folder of programs, or compiler flags, like `RUSTC_WRAPPER`, `PATH`, and `RUSTFLAGS`                                                   |
| Any other setting in it        | A path to a file that can run                                                                                                                                                |
| The two `rust-toolchain` files | `path`                                                                                                                                                                       |
| The two `rust-project` files   | `sysroot`, `sysroot_src`, `proc_macro_dylib_path`, `env`, and `runnables`                                                                                                    |

- **Paths work like in Cargo** ([config-relative paths][cargo-paths]). A path with a slash starts at the folder above the one that holds the config, for an included config too. In a `rust-project` file, it starts at the file's folder. A name without a slash comes from the `PATH` the server gets.
- **"From the repo" means** a file in the repo's folder, the session's other folders, and the arms' worktrees. A path that goes through one of them counts, before and after `takod` follows its links. The file doesn't have to be there yet.
- **The choice names them** under each program file, at most 20: "Runs tools/rustc.sh, a program from this repo". It also says what your answer does: with **Never**, the server stays off here. With **In your folder**, it starts there and stays off in worktrees ([screen 183](../../design/previews/editor/183-language-server-repo-program.png)).
- **When `takod` can't tell where a value points, it counts.** Examples: a program after `sh`, or a relative path in a compiler flag or a variable. The choice says so under the file: "tako can't tell what PATH=tools runs, so it counts as this repo's code". With **Never**, it adds: "With Never, it stays off here, because .cargo/config.toml can run this repo's own code." A `rust-analyzer.toml` gets this second sentence too. @andresousadotpt approved these texts on 2026-12-26 ([screen 217](../../design/previews/editor/217-language-server-last-texts.png)).

#### In tako's sandbox

Both servers always run in [tako's sandbox](../adrs/0014-trust-sandbox.md#language-servers). `takod` wraps the program with the same `Sandbox` interface as a bot ([TDD 0006](0006-gates.md#seatbelt-backend)), each time it starts one.

| A server may write                                          | Which |
| ----------------------------------------------------------- | ----- |
| Its own temp folder, gone when the server ends              | Both  |
| `target/rust-analyzer`, only when the repo's own code is on | Rust  |
| The repo's `Cargo.lock`, but never as a link                | Rust  |

- **Its Cargo folder** is `~/.tako/cargo/<repo ID>/`, or `~/.tako/cargo/<folder ID>/` [with no repo](#with-no-repo). The server gets it as `CARGO_HOME`, can only read it, and never downloads: `takod` sets `CARGO_NET_OFFLINE`. See [Rust libraries](#rust-libraries).
- **Your Cargo settings still count.** Cargo also reads `~/.cargo/config.toml` for every repo inside your home folder. A repo on another disk doesn't get them.
- **No compiler wrapper.** `takod` sets `RUSTC_WRAPPER` to nothing. A wrapper like `sccache` can hand the work to its own server, outside the sandbox.
- **Which projects:** the folder's own `Cargo.toml` and each one above it in the repo. With none, the ones in the folders right inside. That's where rust-analyzer looks too.
- **A project deeper in the folder** counts when you open one of its files. `takod` names it in rust-analyzer's `linkedProjects`, next to the projects found. Of the folders above the file, the top one with a `Cargo.toml` is the project, so a crate goes with its workspace. A running server starts again, since its sandbox can't change. The next file in that project needs no new start.
- **A `target` that's a link** gets no writes, so `cargo check` fails there.
- **It goes with the last session.** When you delete a session, `takod` stops the servers of each repo and folder that no other session has, and deletes every Cargo folder that none of them uses.
- **No sandbox, no server.** When `sandbox-exec` is missing, the server doesn't start.

#### Rust libraries

`takod` runs `cargo fetch` for each project, outside the sandbox. It does so before it starts rust-analyzer, and again when the text of a `Cargo.toml` or `Cargo.lock` changes. Then it asks the server to read the repo again.

- **Only after the checks.** No fetch runs while a [program file](#program-files) or your choice keeps the server off.
- **Not from the repo.** The fetch starts in the server's Cargo folder, so Cargo doesn't read the repo's config. `takod` passes on only the addresses of registries and mirrors, from the configs at or above the server's folder. The nearest one wins. A config that one of them includes doesn't count.
- **Your settings win.** `takod` passes your `~/.cargo/config.toml` last. A repo can't send your login for a registry to another address than the one you set there.
- **Your logins** are links in the Cargo folder to `~/.cargo/credentials.toml`. The sandbox hides that file from the server.
- **Your default Rust toolchain** does the fetch, not the one in the repo's `rust-toolchain.toml`.
- **Libraries in the repo** need no fetch, like the ones from `cargo vendor`.
- **No fetch through a link.** When `Cargo.lock` is a link, `takod` skips that project.
- **A fetch that fails** doesn't keep the server off. Names from the missing libraries stay unknown. A fetch may take 5 minutes per project.

#### What tako sends

| Server          | Setting                                                                                           | When the repo's own code is off | When it's on  |
| --------------- | ------------------------------------------------------------------------------------------------- | ------------------------------- | ------------- |
| `rust-analyzer` | `cargo.buildScripts.enable`, `procMacro.enable`                                                   | `false`                         | `true`        |
| `rust-analyzer` | `checkOnSave`, `cargo.targetDir`                                                                  | `false`                         | `true`        |
| `rust-analyzer` | The message that a file was saved                                                                 | Not sent                        | Sent          |
| `rust-analyzer` | `linkedProjects`, only with a [single file](#with-no-repo) or a [deep project](#in-takos-sandbox) | The files and the projects      | The same      |
| `rust-analyzer` | `cachePriming.enable`                                                                             | `false`                         | `false`       |
| `rust-analyzer` | `workspace.symbol.search.kind`                                                                    | `all_symbols`                   | `all_symbols` |
| `rust-analyzer` | `workspace.symbol.search.limit`                                                                   | 10,000                          | 10,000        |
| `tsc`           | `runExternalCode`                                                                                 | `false`                         | `true`        |
| `tsc`           | `tsserver.automaticTypeAcquisition.enabled`                                                       | `false`                         | `false`       |

**Most Rust problems come from `cargo check`,** not from rust-analyzer itself ([diagnostics][ra-diagnostics]). `cargo check` runs the repo's code, so it runs only where you allowed that. There it runs on each save.

- **Without it,** the editor shows syntax errors, but misses most other Rust errors, like borrow errors `[AI INFERRED]`. So the status line never says "No problems" for Rust. It says "No problems · cargo check is off".
- **What it costs:** CPU on each save, and disk space. With `cargo.targetDir`, the check gets its own build folder in each worktree, so it doesn't make an arm's build wait.

**`tsc` sends problems only when asked,** with `textDocument/diagnostic`. `takod` asks for each open text 150 ms after you open one, type, or a file in the repo changes. rust-analyzer sends its problems by itself, but only to an editor that doesn't say it asks. So `takod` tells only `tsc` that it asks. Where `cargo check` runs, `takod` also passes on the problems of files you didn't open.

**A small gap remains.** rust-analyzer watches files itself. So it can read a program file an arm just wrote before `takod` stops it. The [sandbox](#in-takos-sandbox) limits what such a program can do.

**The pool** follows [ADR 0004](../adrs/0004-code-views.md#language-servers):

```text
 ask ──you choose────────► starting ──ready──► running ──10 min unused──► stopped
                            ▲                  │  │                       │
 off, changed ◄── a rule    │              crash  └──a server too many───►│
 stops holding, in any      │                  │                          │
 state                      └── first crash ───┤                          │
                            ▲                  └── second crash ► failed  │
                            └──────────── the next use ───────────────────┘
```

- **One server per worktree and language.** At most 4, and at most 2 of them rust-analyzer, because of its memory. One too many stops the one of its kind unused for longest. When none of its kind runs, it stops the one unused for longest of all. Cache priming is off, so the first hover is slower. Later ones aren't.
- **Unused** means no message from the editor, edits included. So a server doesn't stop while you type.
- **Only a crash counts as a crash.** A stop by tako doesn't use up the one restart. Ten minutes without a crash clears the count.
- **`failed`** shows the server's last error line and **Try again**.
- **Quitting the app stops them all** after 30 seconds, since they do no work without an editor. The wait covers an app that reconnects.
- **Stopping:** LSP `shutdown` and `exit`, then the signals from [TDD 0005](0005-agents.md). A server that takes another's place starts only once that one is gone.
- **Deleting a session** stops the servers in its worktrees after your last answer, right before `takod` removes them. A delete that asks or refuses leaves them running.

**Text sync.** `takod` keeps a copy of each open text. The app sends each edit with a version number, at most every 50 ms. After a restart, `takod` opens the files again from its copies. Every answer carries the version it was made for, and the app drops an old one.

**Changes on disk.** `takod` offers `tsc` to watch the files, and sends `workspace/didChangeWatchedFiles`. Each server's folder has its own watch, apart from the one in [TDD 0011](0011-git.md#watching). That one leaves out git-ignored files, and a program file can be one. tako doesn't offer it to rust-analyzer, so that one watches for itself.

**What you see:**

- **Cmd+hover** underlines a name that has a definition. **Cmd+click** or F12 opens it. With several, you pick one in the [list of places](0015-code-intelligence.md#read-code). On the definition itself, [they find its uses](0015-code-intelligence.md#go-to-definition-or-find-uses).
- **Hover** shows a card with the type, its docs, the file, and how many places use the name. **Go to definition** and **Find uses** are on it. It closes when the mouse leaves the name and the card, or when you type, scroll, or press Esc.
- **Problems** get a line under the text and a count in the status line: "No problems", "2 problems". It counts the whole [problems list](0015-code-intelligence.md#problems-list), and a click on it opens the list. The count is red when one of them is an error, and amber when none is. @andresousadotpt decided on the amber on 2026-12-23. For Rust, `cargo check` finds most of them, and [only where you allowed it](#what-tako-sends).
- **While you haven't chosen:** "rust-analyzer is off until you choose", with **Choose**.
- **Where you chose Off:** "rust-analyzer is off", or "rust-analyzer is off in worktrees", with **Change**.
- **While it reads the repo:** "rust-analyzer is reading the repo…". A request in that time waits up to 10 seconds.
- **After you save a choice, or accept a file:** the card closes, and the status line shows what `takod` answers. If a program file changed while you looked, the card stays open with the new files and your picks.
- **After 10 minutes without use:** "rust-analyzer stopped to save memory. It starts again when you use it".

### Ghost prediction

**When it asks.** You finished a line when your caret leaves it, the line changed, and it isn't blank. Enter, an arrow key, and a click all count. tako asks once for that line, and again only if you change it and leave it again. Pasted text over one line doesn't count.

**It doesn't ask** in these cases, and no agent starts:

- The setting is off, or the file is in plain mode, read-only, or Markdown.
- The line has no letter and no digit, like `});`.
- You just took a prediction there.
- A `read()` rule denies the file, or asks you first.
- The file often holds secrets, like `.env` or a `.pem` file. [TDD 0017](0017-no-repo.md#the-copies) has the list of names. tako has no `read()` rule for `.env`, so a rule alone doesn't protect it.

The app knows the last two only after its first question. Until then the status line says "Ghost prediction on".

**Who answers.** The agent and model of the arm that works in the file's folder. With no arm there, the session's model setting. `takod` starts a second agent session for it, in its own process, apart from the arm's:

- It runs in Read only mode, with the lowest effort the model lists and no MCP servers. `takod` refuses every permission request.
- It starts at the first finished line and stops after 10 minutes without use. After 20 lines, a new one starts, so its context stays small.
- All of tako has one at most. A line in another folder, or for another agent or model, starts a new one.
- It also stops 30 seconds after the last app leaves, before tako deletes or moves its folder, and when `takod` quits.
- While it answers, only your newest line waits. An older one gets no prediction.
- The arm's conversation doesn't change, and the arm can be in a turn.

**What it gets:** the path, 60 lines above, 20 lines below, and "write the one line that goes here". Your line isn't in the prompt, so the answer is the agent's own. The text goes through `tako-redact` first. When the arm wrote a [handoff](../adrs/0017-handoffs.md), its summary goes in too, since it says what the code is for. That part comes with the loops (#43).

**What it gives back:** one line, at most 400 characters. `takod` drops anything else, and a line with a hidden character or a removed secret. The app gives it the indentation of your line.

**Its tokens** go to the usage log like an arm's turn, with `ghost_prediction` as the arm. The usage log comes with the usage meter (#50), so until then nothing counts them. @andresousadotpt decided on 2026-12-26 to build the ghost prediction first.

**On screen** ([screen 218](../../design/previews/editor/218-ghost-prediction.png)):

1. The app drops the answer if you changed or deleted the line since.
2. It waits for a pause of 500 ms in your typing, then adds a spacer row under your line. If that row is above your caret, the scroll moves by one row, so the text under your eyes stays where it is.
3. The row shows the line in `muted` `mono`, with the chip "Writer · Tab to take". When your caret isn't on your line, the chip says "Writer · Click to take". With no arm in the folder, it names the agent, like "Claude Code". A long line is cut with "…", and taking it takes all of it.
4. **Tab** takes it only while your caret is on your own line: it replaces your text, as one undo step. Everywhere else, Tab indents. You already wrote your line, so you compare first. A click on the chip always takes it.
5. **Esc**, a change to your line, or the next ghost prediction removes it. One shows at a time.
6. The status line says "Ghost prediction on", "Ghost prediction off", "No ghost prediction in this file", or [why it failed](#errors). In Markdown, plain mode, and a read-only file, it says nothing.

If the agent's line equals yours, apart from spaces, the chip says "Same as the Writer's" and there's nothing to take.

The library's own inline completion can't do this: it shows text at the caret, and drops it when you press Enter.

### Syntax themes

A **syntax theme** sets the colors of code: keywords, strings, comments, and so on. It never changes the background or the rest of the app. It colors code in the editor, in diffs, and in the thread. In a diff, red and green only color the background and the + and − signs.

**You pick two** in Settings › General: one for light and one for dark.

```yaml
syntax_theme:
    light: tako
    dark: Catppuccin Mocha
```

**Built in:**

| Theme            | Modes          | License                       | Contrast on tako's backgrounds                                                                                             |
| ---------------- | -------------- | ----------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| tako (default)   | Light and dark | tako's own                    | All six colors pass. The lowest is 5.76 in light and 5.81 in dark                                                          |
| GitHub           | Light and dark | MIT, Primer                   | All pass. The lowest is 4.87                                                                                               |
| Light+ and Dark+ | Light and dark | MIT, Microsoft (from VS Code) | Number and type in light (4.17), and comment in dark (4.47), miss AA, so tako changes these three. Then the lowest is 4.67 |
| Catppuccin Mocha | Dark           | MIT, Catppuccin               | All pass. The lowest is 5.28. Its light theme, Latte, misses on 11 of 13 colors, so it stays out                           |

**tako's own theme** has six colors. The rest of the code is `text`, and comments aren't italic ([screen 78](../../design/previews/editor/78-tako-syntax-theme.png)). In light, comments and types are slightly darker than in the drawings. That gives them enough contrast on the red behind a removed word:

| Name      | Light     | Dark      |
| --------- | --------- | --------- |
| Keyword   | `#7E22CE` | `#C4B5FD` |
| String    | `#166534` | `#86EFAC` |
| Number    | `#9A3412` | `#FBBF24` |
| Comment   | `#5F5F67` | `#A1A1AA` |
| Function  | `#1C4D8D` | `#8DB8EE` |
| Type, tag | `#0D6B64` | `#5EEAD4` |

**A component tag, like `<Banner>`, is `text` for now.** [Screen 104](../../design/previews/ship-a-feature/104-worktree-gone-and-too-many-files.png) draws it in the type color, as `<div>` is. gpui-component marks it first as a variable, then as a type, and keeps the first mark. @andresousadotpt agreed to that on 2026-12-22. We asked gpui-component's authors for the type color in [gpui-kit #5010](https://github.com/longbridge/gpui-kit/issues/5010), and they [fixed it](https://github.com/longbridge/gpui-kit/pull/5011) the same day. 1.1.0 is older than the fix, so tako gets it with the release after that (#172).

**A changed word is harder to read in the other themes.** On `added_word` and `removed_word`, tako's own colors stay at 4.63 or more. The other themes keep their published colors, and go down to 3.92 in GitHub, 3.76 in Light+, 3.97 in Dark+, and 4.37 in Catppuccin Mocha. @andresousadotpt agreed to that on 2026-12-22.

**A lit use of a name is a bit harder to read in the other themes too.** On `nav_highlight`, tako's own colors stay at 5.22 or more, and Catppuccin Mocha's at 4.92. In GitHub and Dark+, only colors that no name has miss 4.5:1, like keywords and comments. In Light+, types go down to 4.33. @andresousadotpt agreed to that on 2026-12-23.

**What the built-in files leave out.** A name whose published color misses 4.5:1 on the other backgrounds gets `text`: attributes and escapes in Light+, regular expressions in Dark+, headings in GitHub, and `hint` and `predictive` in Catppuccin Mocha. VS Code uses two colors for keywords, and gpui-component has one name for them. Light+ and Dark+ use the color of `import` and `return` for all of them, so `const` and `function` aren't blue as screen 79 draws them. @andresousadotpt agreed to that on 2026-12-22.

**The library decides what a word is.** Screen 79 draws `MAX_DELAY` as a constant, `Math` and `Error` as types, and the parameter `fn` as a function. gpui-component marks the first three as variables and the parameter as nothing, so they get those colors. @andresousadotpt agreed to that on 2026-12-22. Comments in Catppuccin Mocha are italic once tako ships JetBrains Mono Italic ([TDD 0016](0016-terminal.md)).

**The three colors tako changes** ([screen 79](../../design/previews/editor/79-built-in-syntax-themes.png)):

| Color          | Published | In tako   | Lowest contrast |
| -------------- | --------- | --------- | --------------- |
| Light+, number | `#098658` | `#087B50` | 4.19 → 4.83     |
| Light+, type   | `#267F99` | `#23758D` | 4.17 → 4.78     |
| Dark+, comment | `#6A9955` | `#6E9F58` | 4.47 → 4.80     |

tako writes [these files](../../crates/app/src/theme/syntax/README.md) itself from the published colors, and credits each one in the About window ([ADR 0015](../adrs/0015-license.md)). One Light, Ayu Light, and Gruvbox Light fail on 5 to 12 colors of 13, so they aren't built in.

**Your own** go in `~/.tako/syntax-themes/`, as `.json` files in [Zed's theme format][zed-themes]. A theme file you have for Zed works as it is:

```json
{
    "name": "My colors",
    "author": "You",
    "themes": [
        {
            "name": "My colors dark",
            "appearance": "dark",
            "style": {
                "syntax": {
                    "keyword": { "color": "#C586C0" },
                    "comment": { "color": "#8A8A8A", "font_style": "italic" }
                }
            }
        }
    ]
}
```

- **tako reads only `style.syntax`.** A name the file leaves out gets `text`. A name tako doesn't know is skipped. The file must be plain JSON: Zed also takes comments and trailing commas, and tako reports them as errors.
- **One file can hold several themes.** Each shows in the list for its `appearance`. Yours wins over a built-in one with the same name.
- **A change shows at once.** `takod` watches the folder, and sends `settings.changed` with `syntax_theme`. The app then reads the files again.
- **A file tako can't read** keeps the last good colors. Settings shows the error with its line, and **Ask an agent**. `tako check` reports it too.
- **Low contrast is allowed in your own file.** Settings warns: "3 colors are hard to read on tako's background".

**How it fits [TDD 0009](0009-theme.md#color-roles).** Syntax colors aren't color roles. They live in theme files, so no view holds a hex value. A unit test checks each built-in color at 4.5:1 on the backgrounds that code sits on: `background`, `raised`, `subtle`, `fill`, `ice`, `success_box`, and `error_box`. It checks tako's own colors on `added_word`, `removed_word`, and `nav_highlight` too. `appearance` picks the light or the dark one, in the same frame as the rest of the app.

**VS Code themes don't load, for now.** They name colors by TextMate scope, like `entity.name.function`, and the library has no such names. tako would have to map them, and the result is never exact. Zed's converter is GPL, so tako can't copy it. Zed's format covers the popular themes, and an agent can convert a file for you.

#### Colors for Rust and TypeScript

The library calls a Rust number `constant.builtin` and `self` `variable.builtin`. No theme has a color for these names, so both looked like plain text. tako adds [its own rules](../../crates/app/src/theme/syntax/README.md) before the library's, because the first rule that fits wins: a number is a `number`, `self` is a `keyword`, and a type in a `use` line is a `type`, in every theme. In both languages, the name of a function is a `function` also when the code stops before its body, like in a hover card or a text search result.

#### Colors for Markdown

In tako's own theme, like [screen 124](../../design/previews/editor/124-markdown-file.png):

| Part                                                         | Name                      | Look                  |
| ------------------------------------------------------------ | ------------------------- | --------------------- |
| Heading                                                      | `title`                   | Bold                  |
| `**bold**`                                                   | `emphasis.strong`         | Bold                  |
| `*italic*`                                                   | `emphasis`                | Italic                |
| Code in a line, a block with four spaces, and a link's title | `text.literal`            | The color of a string |
| The text of a link                                           | `link_text`               | Blue, like a function |
| The address of a link                                        | `link_uri`                | Gray, like a comment  |
| `#`, `-`, `1.`, `>`, `**`, `*`, backticks, `---`, and `ts`   | `punctuation.list_marker` | Gray, and never bold  |

- **The gray is the comment color.** It's slightly darker than in the drawing, for the contrast on a removed word.
- **Only Markdown changes.** The library gives its marks the same names as the marks in other languages. So tako registers [its own queries](../../crates/app/src/theme/syntax/README.md) for Markdown, with names that no other language uses.
- **Each paragraph is read on its own.** The library reads them all as one text, so it takes a code block between two of them for code in a line, and a `*` in it for italic.
- **The other themes** keep their own colors. The marks have the color of a list marker. Headings and bold text are bold, and italic text is italic, in all of them.
- **Tables** have no colors yet.

### New terminal here

The editor's menu has **Cut**, **Copy**, **Paste**, **New terminal here**, and the rows of [TDD 0015](0015-code-intelligence.md#keys), which come step by step ([screen 142](../../design/previews/code-intelligence/142-menu-with-every-action.png)). Cut and Copy are gray while nothing is selected. **Open in terminal** means something else: it opens an arm in its agent's own CLI.

**New terminal here** starts a shell in the session's **Terminal** tab ([TDD 0016](0016-terminal.md#where-terminals-live)):

- **The folder** is the root of the worktree or the session folder that holds the file, not the file's own folder.
- **The file closes first,** as with ⌘W. With unsaved text, tako asks the same question. If you cancel, or the save fails, the file stays with its text, and no terminal opens.
- **Then you see the terminal,** and your keys go to it. If it can't open, you see why. In a narrow window, it's the same.
- **For a file outside the session's folders,** the row is gray.

@andresousadotpt agreed to closing the file and to the gray row on 2026-12-22. The other choices were to keep the file in front of the terminal, or to keep it open behind the terminal.

### Data

| What                             | Where                                                                                                                                                                          |
| -------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Your language server choices     | `language_servers` in `~/.tako/repos/<repo ID>/settings.yaml`, or under the [folder ID](#with-no-repo). Only you change it. The same key in a repo's own `.tako/` does nothing |
| The program files you accepted   | A copy of each version, in `~/.tako/repos/<repo ID>/program_files/`. `takod` writes it                                                                                         |
| Your syntax themes               | `~/.tako/syntax-themes/*.json`                                                                                                                                                 |
| The syntax themes you picked     | `syntax_theme` in `~/.tako/settings.yaml`                                                                                                                                      |
| Ghost prediction on or off       | The setting that exists, in `~/.tako/settings.yaml`                                                                                                                            |
| Unsaved text, open files, carets | The app's memory                                                                                                                                                               |

```yaml
language_servers:
    rust:
        run_in: everywhere
        repo_code: your_folder
    typescript:
        run_in: off
```

`run_in` and `repo_code` take `off`, `your_folder`, or `everywhere`. A language that isn't there has no choice yet. A missing `repo_code` means `off`.

### Interfaces

`PROTOCOL` goes up in each plan step that adds a message. A place in the text is a line and a byte column, both from 0. `takod` changes them to UTF-16 for the server.

| Method                         | Params                                                                             | Result                                                                                                                            |
| ------------------------------ | ---------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------- |
| `language_server.open`         | `session`, `path`, `version`, `text`                                               | A `LanguageServer`                                                                                                                |
| `language_server.edit`         | `path`, `version`, `edits`: `start` and `old_end` in bytes, and `text`             | Nothing                                                                                                                           |
| `language_server.save`         | `path`                                                                             | Nothing                                                                                                                           |
| `language_server.close`        | `path`                                                                             | Nothing                                                                                                                           |
| `language_server.places`       | `path`, `version`, `at`, `kind` ([TDD 0015](0015-code-intelligence.md#interfaces)) | `version`, `total`, and `places`: each a `path`, an `at`, the line's `text`, and the `name` in it                                 |
| `language_server.same_symbol`  | `path`, `version`, `at`                                                            | `version`, and at most 1,000 `spans`                                                                                              |
| `language_server.symbols`      | `path`, `version`                                                                  | `version`, and `symbols`, a tree of at most 2,000 ([TDD 0015](0015-code-intelligence.md#interfaces))                              |
| `language_server.find_symbols` | `session`, `query`                                                                 | At most 50 `symbols`, and `servers` ([TDD 0015](0015-code-intelligence.md#interfaces))                                            |
| `language_server.hover`        | `path`, `version`, `at`                                                            | `version`, and `text` in Markdown, or `null`                                                                                      |
| `language_server.choices`      | `session`, `path`                                                                  | `language`, `run_in`, `repo_code`, `digest`, and `program_files`: each a `path`, its `diff`, a `problem`, and its `repo_programs` |
| `language_server.choose`       | `session`, `path`, `run_in`, `repo_code`, `digest`                                 | A `LanguageServer`                                                                                                                |
| `language_server.start`        | `worktree`, `language`: for **Try again**                                          | A `LanguageServer`                                                                                                                |
| `ghost_prediction.ask`         | `session`, `path`, `line`, `before`, `after`                                       | `state`: `line` with `text` and `from` (the `arm` or the `agent`), `nothing`, or `not_in_this_file`                               |

| Notification               | What it carries                                                                                                                            |
| -------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| `language_server.changed`  | A `LanguageServer`: `worktree`, `language`, `program`, `state`, `reason`, `file`, `install`, and `repo_code`                               |
| `language_server.problems` | `path`, `version`, and at most 1,000 `problems`: `start`, `end`, `severity`, `message`, and `code`. With no `version`, the file isn't open |

`state` is one of these:

| `state`                                    | Meaning                                                                                                                                                                           |
| ------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `ask`                                      | You haven't chosen for this repo and language                                                                                                                                     |
| `off`                                      | A rule keeps it off. `reason`: `your_choice`, `arms_worktree`, `untrusted`, `rust_analyzer_toml`, `repo_program`, or `no_repo`. For the two about a program file, `file` names it |
| `changed`                                  | A program file has a version you didn't accept. `file` names it                                                                                                                   |
| `not_installed`                            | The program isn't there, or it's too old. `reason` is `lacks_your_shells_path` when your shell gave no `PATH`                                                                     |
| `starting`, `running`, `stopped`, `failed` | See the diagram above. `starting` with the reason `looking_for_the_program`: `takod` still looks for the program                                                                  |

- **`repo_code`** in a `LanguageServer` says whether this server may run the repo's own code here. The status line needs it for "cargo check is off".
- **`diff`** compares a program file with the version you accepted last. It's all new lines when you accepted none, and the whole text with no change when you accepted this one. `problem` says why tako can't read the file.
- **`repo_programs`** lists the programs from the repo that the file names, each with a `name` and `is_known`. When `is_known` is `false`, `takod` can't tell where the value points, and `name` is that value, like `PATH=tools`.
- **The app needs no other request** to say what an answer does. The first program file that is a `rust-analyzer.toml` or has `repo_programs` keeps the server off where the repo's own code is off. An arm's worktree can have other files, and `takod` checks them there.
- **`edits`** apply in order, each to the text the one before left. An edit that doesn't fit, or a `version` that isn't newer, gives `-32602`. Then the app opens the file again.
- **`choose` answers** once `takod` knows the new state, often `starting`. `language_server.changed` brings the next ones.
- **When `takod` can't write your choice,** the error's message is only the reason, like "No space left on device". The card shows it after its own words.
- **A `version` in a request** must be the last one the app sent. If not, it gives `-32602`.

`digest` covers the program files that `choices` returned. If one changed since, `choose` gives `-32014`, like `repo_trust.set` ([TDD 0006](0006-gates.md#interfaces)). An arm can't call `choose`: it isn't in tako's MCP server.

**File content goes over the socket here.** TDD 0002 says methods pass paths. But a language server must see text you haven't saved, and so must the ghost prediction. The limit of 1 MiB keeps every message under the 8 MiB line, even when JSON turns each byte into six.

**One new error:** `-32028`, language server not ready. `data` holds the `LanguageServer`. A path outside the session gives `-32004`.

### Errors

| What fails                                           | What you see                                                                                                                                                                                 |
| ---------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The file isn't there                                 | "tako can't open this file. It isn't there anymore. It was moved or deleted." with **Ask an agent** ([screen 113](../../design/previews/editor/113-cant-read-a-file.png))                    |
| You can't read the file                              | The same title. "Permission denied. Your Mac account can't read this file." with **Ask an agent**                                                                                            |
| macOS blocks the folder of a file you open           | The same title. "macOS blocks this folder. Turn on tako in System Settings › Files and Folders." with **Open System Settings** and **Ask an agent**                                          |
| It's a pipe or a device                              | The same title. "It's a pipe or a device. The editor opens only files." with **Show in Finder**                                                                                              |
| Another read error                                   | The same title. "macOS says: " and the error, with **Ask an agent**                                                                                                                          |
| **Ask an agent** fails                               | Why, in red under the buttons                                                                                                                                                                |
| A save fails                                         | "tako can't save lib/net.ts: permission denied." Your text stays, and stays unsaved. **Ask an agent**                                                                                        |
| macOS blocks the folder of a file you save           | "tako can't save lib/net.ts: macOS blocks this folder. Turn on tako in System Settings › Files and Folders." with **Open System Settings** and **Ask an agent**                              |
| The server isn't installed                           | "rust-analyzer isn't installed", with the command and **Copy**. For TypeScript: "TypeScript 7 isn't installed"                                                                               |
| The server crashed twice                             | "rust-analyzer stopped: " and its last line, with **Try again**. The editor works without it                                                                                                 |
| tako can't save your choice of a language server     | "tako couldn't save your choice: " and why. Your answers stay in the card. **Ask an agent**, **Cancel**, and **Try again**                                                                   |
| tako can't save your answer about a program file     | "tako couldn't save your answer: " and why. The server stays off. **Ask an agent**, **Try again**, and **Not now**                                                                           |
| tako's sandbox is missing                            | "rust-analyzer stopped: tako's sandbox isn't available.", with **Try again**. @andresousadotpt approved this text on 2026-12-24                                                              |
| The repo isn't trusted                               | "rust-analyzer is off until you trust this repo", with **Review**                                                                                                                            |
| A program file changed                               | "rust-analyzer is off. Writer changed rust-toolchain.toml", with **Review**                                                                                                                  |
| The repo has a `rust-analyzer.toml`                  | "rust-analyzer is off. This repo's rust-analyzer.toml can run its code", with **Change**                                                                                                     |
| A program file names a program from the repo         | "rust-analyzer is off. This repo's .cargo/config.toml can run its code", with **Change**                                                                                                     |
| A syntax theme file doesn't parse                    | The last good colors. Settings shows the file, the line, and **Ask an agent**                                                                                                                |
| No definition found                                  | "No definition found" in the status line, for 3 seconds                                                                                                                                      |
| The ghost prediction fails, or takes over 30 seconds | Nothing in the text. The status line says "No ghost prediction:" and why. After 3 in a row, it says "Ghost prediction stopped until you open another file", and tako stops asking until then |
| `takod` is down                                      | You can edit and save. The status line says "Waiting for takod…". Then the app opens the files again                                                                                         |

## Options

| Option                                                  | Verdict                                                                                                  |
| ------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| **The app holds the text and saves it**                 | **Chosen.** No socket in the path of a key                                                               |
| `takod` holds the text                                  | No: each save and open sends the file over the socket, and a restart of `takod` stops your work          |
| **Language servers in `takod`**                         | **Chosen.** Trust, `PATH`, and stopping a process are already there                                      |
| Language servers in the app                             | No: a second copy of that code. The app has no tokio, and the two `lsp-types` versions would meet        |
| **A choice per repo and language**                      | **Chosen.** You decide how much each repo may do                                                         |
| One switch per repo                                     | No: @andresousadotpt said it depends on the repo. A TypeScript part can be fine where a `build.rs` isn't |
| A default for every repo                                | No: a repo you cloned a minute ago would start its code                                                  |
| Let repo trust cover it                                 | No: tako doesn't ask about a repo with no config, and that repo can still have a `build.rs`              |
| **Program files need your yes**                         | **Chosen.** One of them can replace `rustc` with any program                                             |
| **Syntax themes in Zed's format**                       | **Chosen.** The library reads it, and many themes exist                                                  |
| tako's own theme format                                 | No: one more format to learn, for the same list of names                                                 |
| **A `stat` every second**                               | **Chosen.** One file, any folder, one mechanism                                                          |
| `notify` in the app, or `worktree.changed` from `takod` | No: both miss some files, so the `stat` before a save stays anyway                                       |
| **Ask when both sides changed**                         | **Chosen.** VS Code does the same                                                                        |
| Merge with `git merge-file`                             | Not now: a clean merge of two half-finished edits can still be wrong code                                |
| **⌘S to save**                                          | **Chosen.** An arm, a test, and a watcher see your code only when it's ready                             |
| Save on its own after a second                          | No: arms and tests would read half a line                                                                |
| **`tsc --lsp`**                                         | **Chosen.** One program from the TypeScript team, fast to start                                          |
| `typescript-language-server` for TypeScript 6 and older | Not now: it runs the repo's own `tsserver` by default `[AI INFERRED]`. Add it if people ask              |
| **A separate agent session for the ghost prediction**   | **Chosen.** The arm can be busy, and its context stays clean                                             |
| Ask in the arm's own conversation                       | No: it waits for the turn to end, and fills the arm's context with single lines                          |
| **A spacer row for the ghost prediction**               | **Chosen.** It matches screen 12                                                                         |
| The library's inline completion                         | No: it shows before you finish, at the caret                                                             |

## Checks

### Speed

The target is under 16 ms from a key press to the screen. Two measures cover it:

1. **In CI, on every PR.** `make check-speed` runs `tako-app --measure-typing <file>` once for each sample file. It opens a real window with only the editor in it, and types 500 keys in the middle of the file through GPUI's own key path, 30 ms apart. It starts one second after the file opens, when the file has its colors. For each key, tako takes the time until macOS has the first frame drawn after it. It reads the frames from GPUI's journal (`App::foreground_journal`). The step fails when the median is 30 ms or more. It prints the 99th percentile too. @andresousadotpt decided on the median and on 30 ms on 2026-12-22. A CI Mac is a VM, slower and less even than your Mac: it took 17.4 to 19.5 ms.
2. **On your Mac, before each release.** The same command, for [release check](../adrs/0008-release.md#release-checks) 3. Here the median and the 99th percentile must both be under 16 ms. Also by hand: type and scroll in a real session with an arm at work.

**In a real window,** on an M4 Pro on 2026-12-25. No single run measured all four files: in one, another window covered tako's, and macOS drew too few frames.

| File                         | Key, median | Key, 99th percentile |
| ---------------------------- | ----------- | -------------------- |
| Rust, 1,000 lines            | 7.5 ms      | 12.0 ms              |
| Rust, 34,000 lines, 999 KB   | 4.4 ms      | 6.2 ms               |
| Markdown, 2,000 lines, wraps | 5.6 ms      | 9.7 ms               |
| One line of 976 KB           | 4.8 ms      | 9.8 ms               |

**Right after a big Markdown file opens,** a key takes about 17 ms, until you pause for a moment. The library reads the whole file first, for its colors. Each key starts that again, and blocks for up to 16 ms. With keys 30 ms apart, it never got to the end.

**`make check-typing`** measures the same keys and files with no window, in tako's whole window: the sidebar, the thread, and the editor. It leaves out the GPU and the screen. It isn't in CI. On an M4 Pro, right after a build (load 27 on 12 cores):

| File                         | Key, median | Key, 99th percentile | Slowest key |
| ---------------------------- | ----------- | -------------------- | ----------- |
| Rust, 1,000 lines            | 1.1 ms      | 3.3 ms               | 3.5 ms      |
| Rust, 34,000 lines, 999 KB   | 0.9 ms      | 6.5 ms               | 6.8 ms      |
| Markdown, 2,000 lines, wraps | 2.7 ms      | 8.2 ms               | 8.5 ms      |
| One line of 976 KB           | 0.8 ms      | 1.1 ms               | 1.4 ms      |

**A ghost prediction adds no time to a key.** `make check-typing` finishes 100 lines without one and 100 with one:

| File                      | Letter, median | Enter, median | Slowest key |
| ------------------------- | -------------- | ------------- | ----------- |
| Rust, 1,000 lines, none   | 1.2 ms         | 3.4 ms        | 4.3 ms      |
| Rust, 1,000 lines, shown  | 1.3 ms         | 3.5 ms        | 3.7 ms      |
| Rust, 34,000 lines, none  | 2.2 ms         | 7.4 ms        | 8.2 ms      |
| Rust, 34,000 lines, shown | 2.1 ms         | 7.3 ms        | 8.0 ms      |

- **Sample files:** `scripts/typing-samples.sh` writes them to a temp folder, and tako never saves them. Rust with 1,000 and 34,000 lines, Markdown with 2,000 lines and soft wrap, and one line of 976 KB. The 1,000-line file runs again with a fake language server that sends problems on every edit.
- **The journal is behind GPUI's `profiler` feature.** A `measure` feature of `tako-app` turns it on for this build only. The app you install doesn't have it.
- **Why not GPUI's own key counter:** `Window::input_latency_snapshot` counts only the keys that run an action, like Enter. A letter goes into the text after GPUI's count of the key ends.
- **Leave the Mac alone while it runs.** macOS draws no frames for a window that's covered, so the measure stops with an error that says how many keys got one.
- **What it can't see:** the count ends when the frame goes to macOS. The display adds up to one refresh.

Also measured, with no target yet: open to first frame, and the size the grammars add to the app. In a debug build, the libraries of the grammars and tree-sitter take 9.3 MB, 3.1 MB of it for TypeScript. The release size isn't measured yet.

### Security and privacy

- **No repo code runs before you say so,** and you say how much. See [Language servers](#language-servers).
- **A server runs in [tako's sandbox](#in-takos-sandbox),** always. It writes only to the places in that table, and can't read your keys.
- **What stays open:** the network, and every file that isn't hidden. So the repo's own code, once you allowed it, can send your files out. The [small gap](#what-tako-sends) stays too.
- **Only `takod` writes your choices.** They sit in `~/.tako`, outside every worktree, so an arm needs your approval to change them ([ADR 0013](../adrs/0013-permission-modes.md)).
- **The ghost prediction sends code to the agent's provider,** the one the arm already uses. It goes through redaction and respects `read()` rules. A file that often holds secrets never goes out.
- **Answers are data.** The agent's line and a server's text are drawn, never run. Links in a hover card open only `https`.
- **Logs** hold paths, states, and times. Never your text.

### Tests

- **Unit:**
    - `file_store`: `\r\n`, a byte order mark, no last line break, a link, a link that leaves the session's folders, a hard link, a mode, a read-only folder, a change between open and save, and a change right before the rename.
    - `disk_edits`: random texts. The edits turn one into the other, and a caret in an unchanged line stays in it.
    - `your_line`: Enter, arrow, click, undo, paste, and a blank line.
    - Byte to UTF-16 columns, with an emoji and an accent.
    - Pool rules, with a fake clock: 10 minutes, the fifth server, the third rust-analyzer, one restart, and a stop by tako that isn't a crash.
    - Choices: every mix of `run_in`, `repo_code`, your folder, a worktree, and each program file.
    - With no repo: a new folder at the same path, the first commit, a remote, a folder inside a repo, your home folder, and a file with no project.
    - Programs from the repo: each setting that names one, a path outside the repo, a name from your `PATH`, a link in both directions, an included config, and a value that `takod` can't follow.
    - Syntax themes: the contrast of each built-in color, a file with two themes, an unknown name, a missing name, and a broken file. Markdown's bold, italic, blue, and gray text, and that no other language uses its names.
- **Socket,** with a fake language server that follows a script: start on open, never in an untrusted repo, never before you choose, not installed, crash, crash again, and quit. A deleted session, and a delete that asks first. A changed `rust-toolchain.toml` stops a running server, and so does a Cargo config that now names a program from the repo. `choose` with an old `digest` fails.
- **Two worktrees:** the same path has its definition on a different line in each. Open both, stop the first by opening a fifth, and Cmd+click again. The path and the line must be right.
- **Ghost prediction,** with the fake agent: one request per finished line, none with the setting off, none for a `.env` file with a deny rule, an answer of two lines, and a late answer. Tokens in the usage log come with #50.
- **UI,** with the fake `takod`: open, type, save. A change on disk with and without unsaved text, while a save runs, and while the question about unsaved text shows. A delete, then a new file with the same name. An arm that writes many times in a row. Tab on your line and on another. Quit with unsaved text. Wrapped lines in a Markdown file stay on the screen when the file changes. A click on a link in it opens nothing. Each state of a language server, your choice, the review, Cmd+click in Rust and TypeScript, the hover card, problems of an old text, and a `takod` that comes back.
- **On a real Mac,** in `make test-mac`, with the real servers: Cmd+click in a small Rust and a small TypeScript project. With the repo's own code off, a `build.rs` and a content mapper that each write a file must not run. With it on, they must. In a folder with no git, in a repo with no commit, in a scratch folder, and for a single file, problems and definitions must work in both languages. Each new server version runs this again.

## Plan

Each step ships on its own and leaves tako working.

| Step | What ships                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | Issue         |
| ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------- |
| 1    | **Mockups.** The screens from [Mockup screens](#mockup-screens), and tako's own syntax theme in light and dark. The user approves each drawing before a step builds it                                                                                                                                                                                                                                                                                                                                  | #33, #34      |
| 2    | **Open, edit, save.** The editor in the right pane, the file store, highlighting in tako's theme, plain mode, the menu with Cut, Copy, and Paste, and the question on close and quit. A click on a path in the thread opens it. Needs the right pane of TDD 0011. If that isn't there, this step builds the empty pane                                                                                                                                                                                  | #33           |
| 3    | **`--measure-typing`** in `make check-speed`. #33's speed target holds from here                                                                                                                                                                                                                                                                                                                                                                                                                        | #33           |
| 4    | **Syntax themes.** The other built-in ones, your own files, and the setting. The row is in Settings › General                                                                                                                                                                                                                                                                                                                                                                                           | #33           |
| 5    | **Changes on disk.** The check, the banner, and Compare                                                                                                                                                                                                                                                                                                                                                                                                                                                 | #33           |
| 6    | **Colors for Markdown files,** and **New terminal here** when #32 is there                                                                                                                                                                                                                                                                                                                                                                                                                              | #33           |
| 7    | **Servers in `takod`.** The list, the choices, program files, the pool, text sync, and the methods, tested with the fake server                                                                                                                                                                                                                                                                                                                                                                         | #34           |
| 8    | **Servers on screen.** The choice, the review of a program file, Cmd+click, hover, problems, and the status line. The choices on the Repos page come with that page                                                                                                                                                                                                                                                                                                                                     | #34           |
| 9    | **Sandbox spike.** Run both servers in tako's sandbox, and write down what breaks. Then the user decides                                                                                                                                                                                                                                                                                                                                                                                                | A new issue   |
| 10   | **Ghost prediction in `takod`.** The agent session, the prompt, and the checks. The usage log comes with the usage meter (#50)                                                                                                                                                                                                                                                                                                                                                                          | #35           |
| 11   | **Ghost prediction on screen.** Finished lines, the row, the chip, and Tab                                                                                                                                                                                                                                                                                                                                                                                                                              | #35           |
| 12   | **Side-by-side check.** `make previews` gets the editor in the right pane, expanded, with a Markdown file, with each banner, with each language server state, and in each built-in syntax theme. Compare them with [screen 12](../../design/previews/ship-a-feature/12-editor.png), [screen 124](../../design/previews/editor/124-markdown-file.png), and the new mockups, in light and dark, with the [visual check](0009-theme.md#visual-check). List each difference, and fix it or say why it stays | #33, #34, #35 |

**New shared parts:** the hover card, the radio list, the diff line, the banner with buttons, and the status line. They go on the parts sheet and in TDD 0009's table.

**Docs that change with the build:** TDD 0002 (methods, the error code, the exception for file content), TDD 0003 (`language_servers`, `program_files/`, `syntax-themes/`, `syntax_theme`), TDD 0008 ("the app writes no file"), TDD 0009 (parts), TDD 0011 (what its watcher doesn't cover), and `crates/README.md`.

## Sources

Read or run on 2026-12-21.

- The tako code at commit `5fcce1d`: [`crates/app/src`](../../crates/app/src), [`crates/takod/src`](../../crates/takod/src), [`crates/protocol/src`](../../crates/protocol/src), and [`crates/platform/src`](../../crates/platform/src)
- Issues #33, #34, #35, #70, and #105. The test with two worktrees comes from a comment on #34
- gpui-component 1.0.0, `src/input/editor.rs` and `src/highlighter/`: https://crates.io/crates/gpui-component/1.0.0
- gpui-base 1.0.0, `src/input/`: https://crates.io/crates/gpui-base/1.0.0
- GPUI 0.3.0, `src/window.rs` (`input_latency_snapshot`, `dispatch_keystroke`) and `src/profiler.rs`: https://crates.io/crates/gpui/0.3.0
- async-lsp 0.2.4: https://crates.io/crates/async-lsp/0.2.4
- rust-analyzer 0.3.3154, run on tako's repo and on sample repos: https://github.com/rust-lang/rust-analyzer
- TypeScript 7.1.2, run with `--lsp --stdio`: https://www.npmjs.com/package/typescript/v/7.1.2
- TypeScript 7, content mappers and `runExternalCode` on `main`: https://github.com/microsoft/typescript-go/tree/main/internal/contentmapper and https://github.com/microsoft/typescript-go/blob/main/internal/lsp/server.go
- typescript-language-server, README: https://github.com/typescript-language-server/typescript-language-server
- rust-analyzer, security: https://rust-analyzer.github.io/book/security.html
- rust-analyzer, diagnostics: https://rust-analyzer.github.io/book/diagnostics.html
- rust-analyzer, configuration: https://rust-analyzer.github.io/book/configuration.html
- rust-analyzer, `config.rs` on `master`: https://github.com/rust-lang/rust-analyzer/blob/master/crates/rust-analyzer/src/config.rs
- VS Code, Workspace Trust: https://code.visualstudio.com/docs/editing/workspaces/workspace-trust
- VS Code, `files.saveConflictResolution` on `main`: https://github.com/microsoft/vscode/blob/main/src/vs/workbench/contrib/files/browser/files.contribution.ts
- Zed, Worktree Trust: https://zed.dev/docs/worktree-trust
- Zed, themes: https://zed.dev/docs/themes and its theme files, https://github.com/zed-industries/zed/tree/main/assets/themes
- Zed's theme importer, `Cargo.toml`: https://github.com/zed-industries/zed/blob/main/crates/theme_importer/Cargo.toml
- GitHub's syntax colors, `@primer/primitives` 11.10.1 (MIT): https://www.npmjs.com/package/@primer/primitives/v/11.10.1
- VS Code's Light+ and Dark+ themes (MIT): https://github.com/microsoft/vscode/tree/main/extensions/theme-defaults/themes
- Catppuccin for Zed (MIT): https://github.com/catppuccin/zed
- LSP 3.18, positions and watched files: https://microsoft.github.io/language-server-protocol/specifications/lsp/3.18/specification/

[ra-security]: https://rust-analyzer.github.io/book/security.html
[cargo-paths]: https://doc.rust-lang.org/cargo/reference/config.html#config-relative-paths
[ra-config]: https://github.com/rust-lang/rust-analyzer/blob/master/crates/rust-analyzer/src/config.rs
[ra-diagnostics]: https://rust-analyzer.github.io/book/diagnostics.html
[vscode-trust]: https://code.visualstudio.com/docs/editing/workspaces/workspace-trust
[vscode-conflict]: https://github.com/microsoft/vscode/blob/main/src/vs/workbench/contrib/files/browser/files.contribution.ts
[zed-trust]: https://zed.dev/docs/worktree-trust
[zed-themes]: https://zed.dev/schema/themes/v0.2.0.json
