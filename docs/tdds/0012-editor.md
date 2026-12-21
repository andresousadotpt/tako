# 0012 The editor

**Status:** Review · 2026-12-21

## Context

tako has a small editor for when you want to write code yourself ([Workspace](../product/workspace.md#editor)). This TDD plans it: the app holds the text and draws it, and `takod` runs the language servers and asks for the ghost prediction.

It covers three builds:

| Issue | What it builds                                                                  |
| ----- | ------------------------------------------------------------------------------- |
| #33   | The editor: open, edit, save, highlighting, Markdown mode, and Open in terminal |
| #34   | Language servers that start only when needed, and go to definition              |
| #35   | Ghost prediction                                                                |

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

Three TDDs in review touch it:

- **[TDD 0011](0011-git.md#watching)** (git) builds the right pane and the worktree watcher.
- **[TDD 0013](0013-command-palette.md#takod)** (command palette) finds files by name with `file.find`. The editor only opens them.
- **[TDD 0014](0014-plan-compare.md#the-compare-view)** (plan and compare) builds the compare view.

### Mockup screens

| Screen                                                          | What it shows for this build                                                                                                                                                                                                                                                                                                                |
| --------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [12 Editor](../../design/previews/ship-a-feature/12-editor.png) | The editor in the right pane. A head with the repo badge, the path, a blue dot for unsaved text, and **Expand**. Line numbers, and the line with your caret on `ice`. Under it the ghost prediction in gray, with the chip "Writer · Tab to take". A hover card with a type. A status line: "Ln 9, Col 34", "No problems", "Ghost lines on" |
| [19 Notes](../../design/previews/notes/19-notes.png)            | Markdown mode, inside the Notes page                                                                                                                                                                                                                                                                                                        |

Screen 12 also shows parts that other work builds: the card "Your line and the Writer's" (the learning loop), dictation (#17), and the terminal popover (#32).

These have no mockup yet: syntax colors, the expanded editor, a file that changed on disk, a read-only file, and a language server that's off, missing, or stopped. Step 1 of the [Plan](#plan) draws them.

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

Each language's grammar is a cargo feature. tako turns none on today.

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

- **rust-analyzer runs the repo's code.** Its docs say it "assumes that all code is trusted". Build scripts and proc macros run by default. `.cargo/config` and `rust-toolchain.toml` can also swap `rustc` for any program ([security][ra-security]).
- **rust-analyzer watches files itself** when the client doesn't offer to ([config.rs][ra-config]).
- **TypeScript 7 has its own language server:** `tsc --lsp --stdio`. Run with 7.1.2: ready in 81 ms, and a definition in 36 ms. Its npm README doesn't mention the flag.
- **It doesn't notice a change on disk.** A test changed a file and waited 3 seconds: `tsc` still gave the old line. After `workspace/didChangeWatchedFiles`, it gave the new one.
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
- A language server starts only when you open a file it can read, in a repo you allowed.
- The ghost prediction asks once per finished line, and never while its setting is off.

## Non-goals

- **Finding files by name.** TDD 0013 does it.
- **Completion, rename, format, and Find uses.** Your own editor has them. See [Open](#open).
- **Merging your text with an arm's.** You pick one side per file, and copy what you need from the other.
- **Installing language servers.** tako shows you the command.
- **The card "Your line and the Writer's" and the blank you fill.** They belong to the learning loop. The card can use the ghost prediction's data.
- **The Notes page.** This build gives it the Markdown mode.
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

| Part           | File               | Job                                                                                    |
| -------------- | ------------------ | -------------------------------------------------------------------------------------- |
| Editor view    | `view.rs`          | The head, the text, the banner, and the status line. In the right pane, or expanded    |
| Open files     | `open_files.rs`    | One entry per open file: its text, its state on disk, and where you were               |
| File store     | `file_store.rs`    | Read, check, and save a file. No UI                                                    |
| Disk edits     | `disk_edits.rs`    | Turn "the text I have" and "the text on disk" into line edits, with `imara-diff`. Pure |
| Languages      | `languages.rs`     | Path to language, highlighting on or off, soft wrap on or off. Pure                    |
| Language link  | `language_link.rs` | Send edits to `takod`. Fill the library's hover and definition hooks and its problems  |
| Finished lines | `finished_line.rs` | Decide when you finished a line. Pure                                                  |
| Ghost row      | `ghost_row.rs`     | The spacer, the gray line, and its chip                                                |

**In `takod`:**

| Part             | Where                                                       | Job                                                                                           |
| ---------------- | ----------------------------------------------------------- | --------------------------------------------------------------------------------------------- |
| Server list      | `language_servers/list.rs`                                  | Which program serves which language, its arguments, and its install command                   |
| Pool             | `language_servers/pool.rs`                                  | Start, stop, count, and restart servers. Its rules are pure, and take the time as an argument |
| Client           | `language_servers/client.rs`                                | One server over `async-lsp`: start, text sync, requests                                       |
| Documents        | `language_servers/documents.rs`                             | A copy of each open text, and the change from byte to UTF-16 columns                          |
| Ghost prediction | `ghost_prediction/`                                         | The agent session, the prompt, and the check of its answer                                    |
| Methods          | `language_server_methods.rs`, `ghost_prediction_methods.rs` | Read the params, call the parts                                                               |

### Open a file

A file opens from a path in the thread's tool calls, from Cmd+click, from a file in the Story tab, and from the command palette.

1. The app reads it on a background thread, with its hash, size, times, and mode.
2. The editor takes the right pane in place of its tabs. **Expand** gives it the whole area next to the sidebar. **Collapse** puts it back.
3. The head shows the repo badge and the path. A file in an arm's worktree also shows the arm's name, since the same path can exist in two worktrees.
4. The language server hears about it, if there is one for this language.

One file shows at a time. ⌃- goes back to the one before. tako keeps every file with unsaved text, and the last 10 without.

| The file                                               | What happens                                                                                                            |
| ------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------- |
| Up to 1 MB                                             | Everything on                                                                                                           |
| Over 1 MB, or with a line over 10,000 bytes            | **Plain mode:** no highlighting, no language server, no ghost prediction. The status line says "Plain mode, large file" |
| Over 20 MB, not UTF-8, or binary                       | Doesn't open. "tako can't edit this file", with **Open in another app**                                                 |
| Outside the session's folders, like a library's source | Opens read-only                                                                                                         |

**Highlighting** covers Rust, TypeScript, JavaScript, JSON, YAML, TOML, Markdown, Python, Go, Bash, HTML, and CSS. Other files open as plain text with everything else on. The grammars go in the app only, so `make check-linux` doesn't have to compile their C code (#105).

#33 asks for highlighting on a background thread. The library first tries for up to 2 ms on the main thread, so most edits get their colors in the same frame. tako keeps that: it fits in the 16 ms.

**Markdown mode** is the same editor with soft wrap on, no line numbers, and the interface font. #33 builds it for `.md` files, with a button for the source view. The Notes page uses it later.

### Save

⌘S saves. A blue dot shows unsaved text.

1. Follow links to the real file. If it's outside the session's folders, the file is read-only. So a link an arm made can't send your save to another place.
2. Read the disk again. If it isn't what you opened, stop and show the banner from [A file that changes on disk](#a-file-that-changes-on-disk).
3. Write a temp file in the same folder, with the same mode, and flush it.
4. Rename it over the old one. Keep the new hash, so tako knows this change was yours.

- **A file with hard links** gets written in place, since a rename would cut the link.
- **`\r\n` files stay that way.** The text uses `\n` while you edit, and gets `\r\n` back on save. A mixed file isn't changed. A byte order mark and a missing last line break stay too.
- **A small gap remains:** an arm that writes between steps 2 and 4 loses its write. macOS has no rename that checks the old content `[AI INFERRED]`. The arm's version stays in its tool call in the thread.
- **Closing or quitting with unsaved text** asks: **Save**, **Don't save**, or **Cancel**. ⌘W closes the editor first, and the window only when no editor is open.

### A file that changes on disk

The app looks at the open file with one `stat`: every second while it's on screen, when the window comes to the front, and before a save. If the file's ID, size, or times changed, it reads the file and compares the hash.

| Your text | The disk          | What happens                                                                                                      |
| --------- | ----------------- | ----------------------------------------------------------------------------------------------------------------- |
| Saved     | Changed           | The editor takes the new text at once. Your caret, scroll, and undo stay. The changed lines light up for a second |
| Unsaved   | Changed           | Your text stays. A banner shows, and ⌘S waits for your answer                                                     |
| Unsaved   | Same as your text | Counts as saved                                                                                                   |
| Any       | Deleted           | "This file was deleted on disk", with **Save it again** and **Close**                                             |

The banner says "**Writer changed this file.** You have unsaved text." It names the arm when a tool call in this worktree lists the file. If not, it says "This file changed on disk."

- **Compare** shows both sides in gpui-component's `Diff` view, read-only.
- **Keep mine** saves your text over the new file.
- **Take theirs** replaces your text. Undo brings it back.

**How new text goes in:** `disk_edits` finds the changed lines, and the app applies them as edits, last one first. The library's own ways to replace the text lose undo or your place.

**While an arm works in this worktree,** the head says "Writer is on it", as in TDD 0011. You can still type and save.

### Language servers

| Language               | Program                                         | Install command tako shows           |
| ---------------------- | ----------------------------------------------- | ------------------------------------ |
| Rust                   | `rust-analyzer`                                 | `rustup component add rust-analyzer` |
| TypeScript, JavaScript | `tsc --lsp --stdio`, from TypeScript 7 or later | `npm install -g typescript`          |

`takod` looks for the program on your login shell's `PATH`, and runs it with `--version` for at most 2 seconds. A failure, or a TypeScript older than 7, counts as not installed. It never uses a program from the repo, like the one in `node_modules`.

**When a server may run.** All of these must hold:

1. The folder belongs to a repo, so it has a repo ID.
2. Its trust state isn't `untrusted` or `changed`.
3. You turned language servers on for this repo. tako asks in the status line, never in a dialog: "rust-analyzer is off. It can run this repo's code." with **Turn on**.
4. In an arm's worktree, the arm didn't change a file that picks the program: `.cargo/config.toml`, `.cargo/config`, `rust-toolchain.toml`, or `rust-toolchain`.

Rule 3 is new. Repo trust covers config files, and tako doesn't ask about a repo that has none. But any Rust repo can have a `build.rs`. See [Open](#open), question 1.

**In an arm's worktree, rust-analyzer runs no build scripts and no proc macros.** An arm in Accept edits can write a `build.rs` without asking you. The server would then run it, past the permission gate. So `takod` sends `cargo.buildScripts.enable`, `procMacro.enable`, and `checkOnSave` as `false`. Code that a macro makes has no definition there. In your session folder they follow rust-analyzer's defaults, except `checkOnSave`, which stays off to save CPU.

If an arm changes one of the files of rule 4 while the server runs, `takod` stops it.

**The pool** follows [ADR 0004](../adrs/0004-code-views.md#language-servers):

```text
 off ──you turn it on──► starting ──ready──► running ──10 min unused──► stopped
                            ▲                  │  │                       │
                            │              crash  └──a fifth starts──────►│
                            └── first crash ───┘                          │
                            ▲                  └── second crash ► failed  │
                            └──────────── the next use ───────────────────┘
```

- **One server per worktree and language.** At most 4. A fifth stops the one unused for longest.
- **Unused** means no message from the editor, edits included. So a server doesn't stop while you type.
- **Only a crash counts as a crash.** A stop by tako doesn't use up the one restart. Ten minutes without a crash clears the count.
- **`failed`** shows the server's last error line and **Try again**.
- **Quitting the app stops them all** after 30 seconds, since they do no work without an editor. The wait covers an app that reconnects.
- **Stopping:** LSP `shutdown` and `exit`, then the signals from [TDD 0005](0005-agents.md).

**Text sync.** `takod` keeps a copy of each open text. The app sends each edit with a version number, at most every 50 ms. After a restart, `takod` opens the files again from its copies. Every answer carries the version it was made for, and the app drops an old one.

**Changes on disk.** `takod` sends `workspace/didChangeWatchedFiles` from TDD 0011's watcher, which then also covers each worktree with a running server. tako doesn't offer rust-analyzer to do the same, so it watches for itself.

**What you see:**

- **Cmd+hover** underlines a name that has a definition. **Cmd+click** or F12 opens it. With several, tako takes the first.
- **Hover** shows a card with the type, its docs, and the file.
- **Problems** get a line under the text and a count in the status line: "No problems", "2 problems".
- **While it reads the repo:** "rust-analyzer is reading the repo…". A request in that time waits up to 10 seconds.

### Ghost prediction

**When it asks.** You finished a line when your caret leaves it, the line changed, and it isn't blank. Enter, an arrow key, and a click all count. tako asks once for that line, and again only if you change it and leave it again. Pasted text over one line doesn't count.

**It doesn't ask** when the setting is off, in plain mode, in a file a `read()` deny rule covers, or in Markdown. Then no agent starts.

**Who answers.** The agent and model of the arm whose worktree the file is in. In your session folder, the session's model setting. `takod` starts a second agent session for it, in its own process, apart from the arm's:

- It runs in Read only mode, with the lowest effort the model lists and no MCP servers. `takod` refuses every permission request.
- It starts at the first finished line and stops after 10 minutes. After 20 lines, a new one starts, so its context stays small.
- The arm's conversation doesn't change, and the arm can be in a turn.

**What it gets:** the path, 60 lines above, 20 lines below, and "write the one line that goes here". Your line isn't in the prompt, so the answer is the agent's own. The text goes through `tako-redact` first. When the arm wrote a handoff, its summary goes in too, since it says what the code is for.

**What it gives back:** one line, at most 400 characters. `takod` drops anything else. It writes the tokens to the usage log like an arm's turn, with `ghost_prediction` as the arm.

**On screen:**

1. The app drops the answer if you changed or deleted the line since.
2. It waits for a pause of 500 ms in your typing, then adds a spacer row under your line. If that row is above your caret, the scroll moves by one row, so the text under your eyes stays where it is.
3. The row shows the line in `muted` `mono`, with the chip "Writer · Tab to take".
4. **Tab** takes it when your caret is on your line: it replaces your text, as one undo step. Everywhere else, Tab indents. A click on the chip always takes it.
5. **Esc**, a change to your line, or the next ghost prediction removes it. One shows at a time.

If the agent's line equals yours, apart from spaces, the chip says "Same as the Writer's" and there's nothing to take.

The library's own inline completion can't do this: it shows text at the caret, and drops it when you press Enter.

### Open in terminal

The editor's menu has **Open in terminal**. It opens the terminal pane of #32 in the file's worktree. Until #32 ships, the item isn't there.

### Data

| What                             | Where                                                                                                                                        |
| -------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| Language servers on for a repo   | `language_servers: true` in `~/.tako/repos/<repo ID>/settings.yaml`. Only you turn it on. The same key in a repo's own `.tako/` does nothing |
| Ghost prediction on or off       | The setting that exists, in `~/.tako/settings.yaml`                                                                                          |
| Unsaved text, open files, carets | The app's memory                                                                                                                             |

### Interfaces

`PROTOCOL` goes up in each plan step that adds a message. A place in the text is a line and a byte column, both from 0. `takod` changes them to UTF-16 for the server.

| Method                       | Params                                                                 | Result                                          |
| ---------------------------- | ---------------------------------------------------------------------- | ----------------------------------------------- |
| `language_server.open`       | `session`, `path`, `version`, `text`                                   | A `LanguageServer`                              |
| `language_server.edit`       | `path`, `version`, `edits`: `start` and `old_end` in bytes, and `text` | Nothing                                         |
| `language_server.save`       | `path`                                                                 | Nothing                                         |
| `language_server.close`      | `path`                                                                 | Nothing                                         |
| `language_server.definition` | `path`, `version`, `at`                                                | `places`: each a `path` and an `at`             |
| `language_server.hover`      | `path`, `version`, `at`                                                | `text` in Markdown, or `null`                   |
| `language_server.turn_on`    | `repo`                                                                 | Nothing                                         |
| `language_server.start`      | `worktree`, `language`: for **Try again**                              | A `LanguageServer`                              |
| `ghost_prediction.ask`       | `session`, `path`, `line`, `before`, `after`                           | `text` and `from` (the arm or agent), or `null` |

| Notification               | What it carries                                                                            |
| -------------------------- | ------------------------------------------------------------------------------------------ |
| `language_server.changed`  | A `LanguageServer`: `worktree`, `language`, `program`, `state`, `reason`, and `install`    |
| `language_server.problems` | `path`, `version`, and at most 1,000 `problems`: `start`, `end`, `severity`, and `message` |

`state` is `off`, `not_installed`, `starting`, `running`, `stopped`, or `failed`.

**File content goes over the socket here.** TDD 0002 says methods pass paths. But a language server must see text you haven't saved, and so must the ghost prediction. The 1 MB limit keeps every message under the 8 MiB line, even when JSON turns each byte into six. This is an exception to write into TDD 0002.

**One new error:** `-32028`, language server not ready. `data` holds the `LanguageServer`. TDDs 0010, 0011, and 0014 plan to use `-32022` to `-32027`. If another TDD takes this one first, this one takes the next free code. A path outside the session gives `-32004`.

### Errors

| What fails                                           | What you see                                                                                                                              |
| ---------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| Read or save fails                                   | "tako can't save lib/net.ts: permission denied." Your text stays, and stays unsaved                                                       |
| macOS blocks the folder                              | The same, with a link to System Settings › Files and Folders                                                                              |
| The server isn't installed                           | "rust-analyzer isn't installed", with the command and **Copy**                                                                            |
| The server crashed twice                             | "rust-analyzer stopped: " and its last line, with **Try again**. The editor works without it                                              |
| The repo isn't trusted                               | "rust-analyzer is off until you trust this repo", with **Review**                                                                         |
| The arm changed a toolchain file                     | "rust-analyzer is off. Writer changed rust-toolchain.toml."                                                                               |
| No definition found                                  | "No definition found" in the status line, for 3 seconds                                                                                   |
| The ghost prediction fails, or takes over 30 seconds | Nothing in the text. The status line says "No ghost prediction" and why. After 3 in a row, tako stops asking until you open the next file |
| `takod` is down                                      | You can edit and save. The status line says "Waiting for takod…". Then the app opens the files again                                      |

## Options

| Option                                                  | Verdict                                                                                           |
| ------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| **The app holds the text and saves it**                 | **Chosen.** No socket in the path of a key                                                        |
| `takod` holds the text                                  | No: each save and open sends the file over the socket, and a restart of `takod` stops your work   |
| **Language servers in `takod`**                         | **Chosen.** Trust, `PATH`, and stopping a process are already there                               |
| Language servers in the app                             | No: a second copy of that code. The app has no tokio, and the two `lsp-types` versions would meet |
| **A `stat` every second**                               | **Chosen.** One file, any folder, one mechanism                                                   |
| `notify` in the app, or `worktree.changed` from `takod` | No: both miss some files, so the `stat` before a save stays anyway                                |
| **Ask when both sides changed**                         | **Chosen.** VS Code does the same                                                                 |
| Merge with `git merge-file`                             | Not now: a clean merge of two half-finished edits can still be wrong code                         |
| **⌘S to save**                                          | **Chosen.** An arm, a test, and a watcher see your code only when it's ready                      |
| Save on its own after a second                          | No: arms and tests would read half a line                                                         |
| **`tsc --lsp`**                                         | **Chosen.** One program from the TypeScript team, fast to start                                   |
| `typescript-language-server` for TypeScript 6 and older | Not now: it runs the repo's own `tsserver` by default `[AI INFERRED]`. Add it if people ask       |
| **A separate agent session for the ghost prediction**   | **Chosen.** The arm can be busy, and its context stays clean                                      |
| Ask in the arm's own conversation                       | No: it waits for the turn to end, and fills the arm's context with single lines                   |
| **A spacer row for the ghost prediction**               | **Chosen.** It matches screen 12                                                                  |
| The library's inline completion                         | No: it shows before you finish, at the caret                                                      |

## Checks

### Speed

The target is under 16 ms from a key press to the screen. Two measures cover it:

1. **In CI, on every PR.** `make check-speed` runs `tako-app --measure-typing`. It opens a real window like `--measure-start-window` does, opens a sample file, and types 500 keys through GPUI's own key path, 30 ms apart. GPUI counts the time from each key to the end of its frame (`Window::input_latency_snapshot`). The step fails when the 99th percentile is 16 ms or more.
2. **On your Mac, before each release.** The same command, for [release check](../adrs/0008-release.md#release-checks) 3. Also by hand: type and scroll in a real session with an arm at work.

- **Sample files:** Rust with 1,000 and 34,000 lines, Markdown with 2,000 lines and soft wrap, and one line of 976 KB. The 1,000-line file runs again with a fake language server that sends problems on every edit, and a ghost prediction on every line, once steps 7 and 9 are in.
- **The counter is behind GPUI's `profiler` feature.** A `measure` feature of `tako-app` turns it on for this build only. The app you install doesn't have it.
- **What it can't see:** GPUI's count ends when the frame goes to macOS. The display adds up to one refresh.
- **If a CI Mac is too slow or uneven,** CI uses the median, and the 99th percentile stays a release check.

Also measured, with no target yet: open to first frame, and the size the grammars add to the app.

### Security and privacy

- **No repo code runs before you say so.** See [Language servers](#language-servers).
- **What stays open:** a server you turned on runs outside any sandbox, with your rights, like in every other editor.
- **The ghost prediction sends code to the agent's provider,** the one the arm already uses. It goes through redaction and respects `read()` deny rules.
- **Answers are data.** The agent's line and a server's text are drawn, never run. Links in a hover card open only `https`.
- **Logs** hold paths, states, and times. Never your text.

### Tests

- **Unit:**
    - `file_store`: `\r\n`, a byte order mark, no last line break, a link, a link that leaves the session's folders, a hard link, a mode, a read-only folder, and a change between open and save.
    - `disk_edits`: random texts. The edits turn one into the other, and a caret in an unchanged line stays in it.
    - `finished_line`: Enter, arrow, click, undo, paste, and a blank line.
    - Byte to UTF-16 columns, with an emoji and an accent.
    - Pool rules, with a fake clock: 10 minutes, the fifth server, one restart, and a stop by tako that isn't a crash.
- **Socket,** with a fake language server that follows a script: start on open, never in an untrusted repo, never before **Turn on**, not installed, crash, crash again, and quit. An arm's `rust-toolchain.toml` keeps it off.
- **Two worktrees:** the same path has its definition on a different line in each. Open both, stop the first by opening a fifth, and Cmd+click again. The path and the line must be right.
- **Ghost prediction,** with the fake agent: one request per finished line, none with the setting off, none for a `.env` file with a deny rule, an answer of two lines, a late answer, and tokens in the usage log.
- **UI,** with the fake `takod`: open, type, save. A change on disk with and without unsaved text. Tab on your line and on another. Quit with unsaved text.
- **On a real Mac,** in `make test-mac`: Cmd+click in a small Rust and a small TypeScript project, with the real servers.

## Plan

Each step ships on its own and leaves tako working.

| Step | What ships                                                                                                                                                                                                                                                                                                                                                                                                               | Issue         |
| ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------- |
| 1    | **Mockups.** The missing states from [Mockup screens](#mockup-screens). Screen 12's "Ghost lines on" becomes "Ghost prediction on". Syntax colors as new color roles in TDD 0009. The user approves the drawings before a step builds them                                                                                                                                                                               | #33           |
| 2    | **Open, edit, save.** The editor in the right pane, the file store, highlighting, plain mode, and the question on close and quit. A click on a path in the thread opens it. Needs the right pane of TDD 0011. If that isn't there, this step builds the empty pane                                                                                                                                                       | #33           |
| 3    | **`--measure-typing`** in `make check-speed`. #33's speed target holds from here                                                                                                                                                                                                                                                                                                                                         | #33           |
| 4    | **Changes on disk.** The check, the banner, and Compare                                                                                                                                                                                                                                                                                                                                                                  | #33           |
| 5    | **Markdown mode,** and **Open in terminal** when #32 is there                                                                                                                                                                                                                                                                                                                                                            | #33           |
| 6    | **Servers in `takod`.** The list, the pool, text sync, the trust rules, and the methods, tested with the fake server. Waits for question 1                                                                                                                                                                                                                                                                               | #34           |
| 7    | **Servers on screen.** Cmd+click, hover, problems, and the status line                                                                                                                                                                                                                                                                                                                                                   | #34           |
| 8    | **Ghost prediction in `takod`.** The agent session, the prompt, the checks, and the usage log. Its tokens need the usage meter (#50)                                                                                                                                                                                                                                                                                     | #35           |
| 9    | **Ghost prediction on screen.** Finished lines, the row, the chip, and Tab                                                                                                                                                                                                                                                                                                                                               | #35           |
| 10   | **Side-by-side check.** `make previews` gets the editor in the right pane, expanded, in Markdown mode, and with each banner. Compare them with [screen 12](../../design/previews/ship-a-feature/12-editor.png), [screen 19](../../design/previews/notes/19-notes.png), and the new mockups, in light and dark, with the [visual check](0009-theme.md#visual-check). List each difference, and fix it or say why it stays | #33, #34, #35 |

**New shared parts:** the hover card, the banner with buttons, and the status line. They go on the parts sheet and in TDD 0009's table.

**Docs that change with the build:** ADR 0014 and TDD 0006 (question 1), TDD 0002 (methods, the error code, the exception for file content), TDD 0003 (`language_servers`), TDD 0008 ("the app writes no file"), TDD 0009 (parts and syntax colors), TDD 0011 (what the watcher covers), and `crates/README.md`.

## Open

Each has a recommended answer. Question 1 changes an ADR.

1. **Does repo trust cover language servers?** [ADR 0014](../adrs/0014-trust-sandbox.md#repo-trust) covers config files, and never asks about a repo without them. A language server runs the repo's code either way. _Recommended:_ add a rule to ADR 0014: language servers start off, and you turn them on once per repo. In arms' worktrees, build scripts and proc macros stay off.
2. **Should language servers run in tako's sandbox?** Then an arm's code couldn't read `~/.ssh` through one. But ADR 0014 keeps that sandbox for bots, and nobody has run rust-analyzer or `tsc` in it. This research couldn't: macOS doesn't start a sandbox inside another. _Recommended:_ not in this build. Try both servers in it as a spike after step 7, then decide.
3. **What does Tab do on the ghost prediction?** The [Workspace](../product/workspace.md#editor) doc says you compare instead of accepting. Screen 12 says "Tab to take". _Recommended:_ keep Tab, but only while your caret is on your own line. You already wrote yours, so you compare first.
4. **Are hover and problems part of #34?** The issue names only go to definition. Screen 12 shows both. _Recommended:_ yes. They use the same server and the same hooks.
5. **And Find uses, with "used in 4 places"?** Screen 12 shows them. The list of uses has no mockup. _Recommended:_ yes, as screen 12 shows. Step 1 draws the list, and you approve it. This TDD then gets a method that asks the server for the uses.
6. **Which syntax colors?** The mockups draw code in one color. _Recommended:_ a quiet set of six roles: keyword, string, number, comment, function, and type. Step 1 draws them in light and dark for you to pick.

## Sources

Read or run on 2026-12-21.

- The tako code at commit `5fcce1d`: [`crates/app/src`](../../crates/app/src), [`crates/takod/src`](../../crates/takod/src), [`crates/protocol/src`](../../crates/protocol/src), and [`crates/platform/src`](../../crates/platform/src)
- Issues #33, #34, #35, #70, and #105. The test with two worktrees comes from a comment on #34
- gpui-component 1.0.0, `src/input/editor.rs` and `src/highlighter/`: https://crates.io/crates/gpui-component/1.0.0
- gpui-base 1.0.0, `src/input/`: https://crates.io/crates/gpui-base/1.0.0
- GPUI 0.3.0, `src/window.rs` (`input_latency_snapshot`, `dispatch_keystroke`) and `src/profiler.rs`: https://crates.io/crates/gpui/0.3.0
- async-lsp 0.2.4: https://crates.io/crates/async-lsp/0.2.4
- TypeScript 7.1.2, run with `--lsp --stdio`: https://www.npmjs.com/package/typescript/v/7.1.2
- typescript-language-server, README: https://github.com/typescript-language-server/typescript-language-server
- rust-analyzer, security: https://rust-analyzer.github.io/book/security.html
- rust-analyzer, configuration: https://rust-analyzer.github.io/book/configuration.html
- rust-analyzer, `config.rs` on `master`: https://github.com/rust-lang/rust-analyzer/blob/master/crates/rust-analyzer/src/config.rs
- VS Code, Workspace Trust: https://code.visualstudio.com/docs/editing/workspaces/workspace-trust
- VS Code, `files.saveConflictResolution` on `main`: https://github.com/microsoft/vscode/blob/main/src/vs/workbench/contrib/files/browser/files.contribution.ts
- Zed, Worktree Trust: https://zed.dev/docs/worktree-trust
- LSP 3.18, positions and watched files: https://microsoft.github.io/language-server-protocol/specifications/lsp/3.18/specification/

[ra-security]: https://rust-analyzer.github.io/book/security.html
[ra-config]: https://github.com/rust-lang/rust-analyzer/blob/master/crates/rust-analyzer/src/config.rs
[vscode-trust]: https://code.visualstudio.com/docs/editing/workspaces/workspace-trust
[vscode-conflict]: https://github.com/microsoft/vscode/blob/main/src/vs/workbench/contrib/files/browser/files.contribution.ts
[zed-trust]: https://zed.dev/docs/worktree-trust
