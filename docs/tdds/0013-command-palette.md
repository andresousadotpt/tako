# 0013 Command palette: every tako action in one search box

**Status:** Accepted · 2026-12-21

## Context

The [command palette](../../GLOSSARY.md) is one search box for everything in tako. ⌘K opens it in the app. ⌥ Space opens it on top of any app. This TDD plans it for [#40](https://github.com/andresousadotpt/tako/issues/40).

It follows these docs:

| Doc                                                              | What it decides for this build                                                                    |
| ---------------------------------------------------------------- | ------------------------------------------------------------------------------------------------- |
| [Settings › General](../product/settings.md#general)             | **Open from any app** is ⌥ Space by default, and you can change it                                |
| [Onboarding › Permissions](../product/onboarding.md#permissions) | The shortcut is a normal one, so it needs no macOS permission                                     |
| [Pick a loop](../loops/README.md#pick-a-loop)                    | You can name a loop in the palette, like `/debug`                                                 |
| [ADR 0002](../adrs/0002-process-model.md)                        | Cmd+W closes the window and the app keeps running. Cmd+Q quits the app, and `takod` keeps running |
| [ADR 0006](../adrs/0006-system.md)                               | `global-hotkey` registers the shortcut, in the app                                                |
| [Speed budget](../adrs/README.md#speed-budget)                   | Key press to screen takes < 16 ms                                                                 |
| [TDD 0002](0002-takod.md#protocol-version)                       | Method names, error codes, and `PROTOCOL`                                                         |
| [TDD 0003](0003-storage.md)                                      | Repo IDs, `settings.yaml`, and what the cache holds                                               |
| [TDD 0008](0008-session-view.md)                                 | The session view and its composer                                                                 |
| [TDD 0009](0009-theme.md#rule-for-ui-tdds)                       | The shared parts, the color roles, and the rule for UI TDDs                                       |

### Mockup screens

| Screen                                                                | What it shows                                                                                                                                                                                                                                                                                          |
| --------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| [6 Command palette](../../design/previews/scale/6-palette.png)        | A card over the dimmed workspace. You typed "login sometimes fails on the first try". The first row starts a new session with that text, with chips for the folder, the loop, and the learning. Under it: the same task as urgent, and related sessions, tours, and questions. A footer lists the keys |
| [28 General](../../design/previews/repos-and-settings/28-general.png) | The setting "Open tako from any app", with a `⌥ Space` dropdown                                                                                                                                                                                                                                        |

Screen 6 shows one state. Screens 43 to 49 in [Scale](../../design/previews/scale/README.md) show the others: an empty search, actions and files, errors, `takod` down, the panel over another app, and a taken shortcut. Screens 93 and 94 show the folder of a new session. Screen 191 shows more states of the Files group. [Screen 147](../../design/previews/code-intelligence/147-palette-symbols.png) shows the Symbols group.

### What exists today

- **Actions.** `crates/app/src/actions.rs` has 8 GPUI actions and three shortcuts: ⌘Q, ⌘W, and ⌘N. ⌘K is free. Other actions, like setting a session's mode, are plain click handlers.
- **Sessions.** The app holds every session in memory, newest first, from `session.list`.
- **Repos.** No method lists them. The cache's `folders` table isn't a full list: a lost cache empties it. Session files do hold each session's folders and repo IDs.
- **Files.** `takod` lists only the files of the knowledge library. Nothing lists a session's files, and there's no editor to open one yet ([#33](https://github.com/andresousadotpt/tako/issues/33)).
- **The list.** gpui-component 1.0.0 has a `Command` view: a search field, groups, a virtual list, ↑↓, Enter, and Esc. Its own filter finds only exact parts of a word and doesn't rank. You can turn that filter off and pass your own rows.
- **The window.** GPUI's `WindowKind::PopUp` is a macOS panel that floats over every space and full-screen app. It takes keys without bringing tako to the front.

## Goals

- ⌘K and ⌥ Space open the palette, and Enter runs the selected row.
- ⌥ Space works with tako's window closed, and asks for no permission.
- A feature adds an action to the palette with one entry next to its code.
- The app ranks 1,000 rows, 128 repos included, in < 2 ms.
- `takod` searches 256,000 file paths, 128 repos of 2,000 files, in < 16 ms.
- Typing never waits for `takod`.

## Non-goals

- **Search inside notes, or for code by its words.** The palette finds a note by its title. The [Notes page](0025-notes.md#find) and `code.search` find the rest. [Text search](0015-code-intelligence.md#text-search) finds an exact text in a session's files.
- **Files of every repo at once.** It searches the folders of one session. See [Open](#open).
- **Learn from what you pick.** Ranking uses the text, the session state, and how recent a row is. tako stores no history of your searches.
- **Your own shortcut per action.** Only **Open from any app** can change.
- **Linux.** `global-hotkey` 0.11.0 works on X11 but not on Wayland. That needs its own design.

## Design

```
 ⌘K ──────────────► overlay in the main window ─┐
                                                ├─► Palette view ──► Enter ──► main window runs it
 ⌥ Space ─► macOS ─► panel over the other app ──┘       │
                                                        │ each key press
                          ┌─────────────────────────────┴──────────────┐
                          ▼ in the app, same frame                     ▼ in takod, arrives later
             actions, pages, sessions, repos                    file.find: file paths
             text you haven't saved                             file.search_text: lines in files
                          └──────────────── tako-search ───────────────┘
```

One view, two places to show it. The app ranks what it holds in memory. `takod` ranks file paths. Both use the same matcher. Text search finds exact text, so it uses `ripgrep`'s library ([TDD 0015](0015-code-intelligence.md#text-search)).

### Parts

| Part            | Where                                | Job                                                                                                 |
| --------------- | ------------------------------------ | --------------------------------------------------------------------------------------------------- |
| Search          | `crates/search` (`tako-search`), new | `rank(query, items, limit)`: match, score, and break ties. Wraps the fuzzy library. No GPUI, no I/O |
| Palette view    | `crates/app/src/palette/view.rs`     | The search field, groups, rows, and footer, on gpui-component's `Input` and `Scrollbar`             |
| Rows            | `palette/rows.rs`                    | Turns the query and the lists into ordered groups. Pure, so unit tests cover it                     |
| File search     | `palette/files.rs`                   | Which text to ask `file.find` for next, and what the Files group shows                              |
| Text search     | `palette/text_search.rs`             | Which text to search for next, and your unsaved text. `palette/text_rows.rs` makes the rows         |
| Palette actions | `palette/registry.rs`                | Joins each feature's palette actions into one list                                                  |
| List            | `palette/list.rs`, `palette/row.rs`  | Scrolls by whole rows, and draws one row                                                            |
| Overlay         | `palette/overlay.rs`                 | Dims the window and shows the view for ⌘K. `Workspace` holds it                                     |
| Panel           | `palette/panel.rs`                   | Opens the view in a `PopUp` window for ⌥ Space                                                      |
| Shortcut        | `shortcut.rs`                        | Registers the global shortcut, and again when the setting changes                                   |
| Repo list       | `crates/takod/src/repo_methods.rs`   | `repo.list`, from the session files                                                                 |
| File finder     | `crates/takod/src/files/`            | `file.find`, and the file lists in memory                                                           |
| Trait and fake  | `tako-protocol`, `tako-testkit`      | `Takod::open_session`, `list_repos`, and `find_files`, and `FakeTakod` with them                    |

### The global shortcut

**How it registers.** `shortcut.rs` makes one `GlobalHotKeyManager` on the main thread when the app starts. It registers ⌥ Space when your settings arrive, so `off` or your own shortcut never takes ⌥ Space first. With `takod` down, it registers the default. The crate calls macOS's `RegisterEventHotKey`. Its event handler sends to a channel, and a GPUI task reads it, like `tray.rs` does for menu clicks. Only key down counts.

**Permission.** None. The crate reads the keyboard through an event tap for media keys alone, and only that would need one `[AI INFERRED]`. With `RegisterEventHotKey`, macOS tells tako about this one shortcut and no other key.

**The setting.** `open_from_any_app` in `settings.yaml`:

```yaml
open_from_any_app: alt-space
```

It takes a GPUI key name with ⌘, ⌃, or ⌥, or `off`. YAML reads a bare `off` as `false`, and both turn it off. A media key and `fn` don't work: a media key would need a permission. A letter is the key at that place on a US keyboard, so another layout can have another letter there `[AI INFERRED]`. On `settings.changed`, tako drops the old shortcut and registers the new one. A value tako can't read counts as the default, and goes to the log. Settings › General gets the row in [#12](https://github.com/andresousadotpt/tako/issues/12).

**What ⌥ Space does:**

| Where you are                    | What happens                                                                                                         |
| -------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| In another app                   | The panel opens on the screen you're typing in. The other app stays in front                                         |
| In tako                          | The overlay opens, like ⌘K                                                                                           |
| tako runs with its window closed | The panel opens. The main window opens only when the row you pick needs it                                           |
| tako's palette is open           | It closes                                                                                                            |
| tako isn't running, after Cmd+Q  | Nothing in tako. macOS drops the shortcut when the app quits, so the key goes to the app in front. See [Open](#open) |

**Which screen you're typing in.** tako asks macOS for the app in front, then for that app's frontmost window. The panel opens on the screen that holds the center of that window. macOS gives a window's app, layer, and place without a permission `[AI INFERRED]`. When the app in front has no window, tako takes `NSScreen.mainScreen`. It can't be the first choice: with an app in full screen on a second screen, it named the main screen, in 3 of 3 presses on 2026-12-30 ([#264](https://github.com/andresousadotpt/tako/issues/264)).

**When another app holds ⌥ Space.** This is common: it's the default in Raycast, and in ChatGPT's Mac app.

- `global-hotkey` asks for the shortcut as **exclusive**: no other app gets the key while tako holds it.
- If the other app's shortcut is exclusive too, macOS refuses tako's, and tako gets `AlreadyRegistered`. ⌘K still works. The palette's footer says "Another app uses ⌥ Space. **Change shortcut**". The link opens Settings › General. tako tries again on each start and each change of the setting.
- If the other app's shortcut is a normal one, macOS accepts both, and tako can't tell. Apple's header says that an exclusive shortcut keeps the key from normal ones, so tako should get the key `[AI INFERRED]`.

A small program that held ⌥ Space showed this on macOS 26.5.1, on 2026-12-23:

| Registered first | Registered second | macOS's answer to the second         |
| ---------------- | ----------------- | ------------------------------------ |
| Normal           | Normal            | Accepted                             |
| Normal           | Exclusive         | Accepted                             |
| Exclusive        | Normal            | Accepted                             |
| Exclusive        | Exclusive         | Refused, -9878 (`AlreadyRegistered`) |

When the first program ended, macOS accepted the shortcut again. tako itself gave the same answers with that program started first. The test didn't press the key, and it didn't use Raycast or ChatGPT.

**Shortcuts with only ⌥.** macOS 15.0 refused them with error -9868. An Apple engineer said macOS 15.2 allows them again, and a report to Apple says only sandboxed apps were hit. tako isn't an App Sandbox app ([ADR 0008](../adrs/0008-release.md)), so ⌥ Space should work on every macOS tako supports `[AI INFERRED]`. On macOS 26.5.1 it registers, and the same call from a program in a sandbox got -9868. Any other error shows "macOS refused ⌥ Space. **Change shortcut**".

**What you lose.** ⌥ Space types a non-breaking space in most apps. While tako holds it, it doesn't `[AI INFERRED]`.

**The first time.** The first palette you open after tako gets the shortcut says "⌥ Space now opens tako. **Change shortcut**" in its footer, once. The app keeps that in macOS's user defaults, because only `takod` writes in `~/.tako`.

**One tako at a time.** Measure runs, `--background`, and tests never register it, and `make check-speed` turns it off in its own home. With two copies of tako running, the second gets `AlreadyRegistered`.

### Overlay and panel

- **Overlay.** `Workspace` draws the view over itself: 600 px wide, 150 px from the top, on the `dim` color of [TDD 0009](0009-theme.md#color-roles). It doesn't use gpui-component's `Dialog`, which needs its `Root` view. Closing it gives the focus back to what had it, so a half-written prompt stays.
- **Panel.** A `PopUp` window, clear around the card, with the same card and no dimming. The card is centered, 150 px from the top of the screen. tako turns off the shadow macOS adds, because it draws a box around the clear part. It's a new view each time, so it always opens empty. tako shows the window only once it's in its place: GPUI moves a new window to its screen after it shows it.
- **What closes the panel:** Esc, ⌥ Space, ⌘K, Cmd+W, a click outside the card, and losing the focus. If you leave while a task starts, the panel stays until the task has started, so an error isn't lost.
- **Enter in the panel** closes it. If the row needs the main window, tako opens or shows that window, brings tako to the front, and runs the row there. Quit, Stop all and quit, and the appearance actions need no window.
- **Close window in the panel** closes the main window and leaves the other app in front. With no window open, the palette doesn't list it, not even when you type its name.
- **Pick a folder in the panel:** macOS's folder picker opens from the main window, with your text in its palette.
- **A question in the main window,** like the one about unsaved files, comes first. An action you pick in the panel then only shows that window.
- **Cmd+Q in the panel** quits tako. With unsaved files, tako comes to the front and asks first.
- **A click outside the card** closes the overlay too. It doesn't reach what's below.
- **⌘K works everywhere in the app,** also in the composer. A second ⌘K closes the palette. View › **Command palette** and the magnifier next to "tako" in the sidebar open it too.

### What the palette lists

| Group                         | Rows                                                                                         | Where it comes from                                      | Enter                                                                 | Needs                             |
| ----------------------------- | -------------------------------------------------------------------------------------------- | -------------------------------------------------------- | --------------------------------------------------------------------- | --------------------------------- |
| New session                   | Your text as a new task                                                                      | What you typed                                           | Opens a session in the chip's folder and starts an arm with your text | -                                 |
| Actions                       | Each [palette action](#add-an-action)                                                        | The app's code                                           | Runs it                                                               | -                                 |
| Pages                         | The sidebar's pages, like "Go to Notes"                                                      | `Page::ALL`                                              | Opens the page                                                        | -                                 |
| Sessions                      | Title, folder names, state, and repo badges                                                  | `session.list`, in the app's memory                      | Opens the session                                                     | -                                 |
| Repos                         | One row per folder, like `api` with `~/code/api`                                             | `repo.list`, in the app's memory                         | Opens the session with only that folder, or a new one                 | -                                 |
| Pull request, with no heading | "Read pull request #88", and nothing else                                                    | The link you pasted                                      | Opens its [diff story](0011-git.md#a-pull-request) in a new session   | -                                 |
| Files                         | Path, repo badge, and folder                                                                 | `file.find` in `takod`                                   | Opens the file in the editor                                          | #33                               |
| Symbols                       | Name, kind, repo badge, and path                                                             | `language_server.find_symbols` in `takod`                | Opens the file at the name                                            | [0015](0015-code-intelligence.md) |
| Text                          | Lines with your text, by file                                                                | `file.search_text` in `takod`                            | Opens the file at the match                                           | [0015](0015-code-intelligence.md) |
| Loops                         | `/debug`, with when to use it. Your own and a repo's show their stages                       | `loop.list` in `takod`                                   | Puts the loop in the field                                            | -                                 |
| Same task, urgent             | Your text, with the urgent loop                                                              | What you typed                                           | Starts it in the urgent loop                                          | -                                 |
| Notes                         | Notes with every word you typed in the title                                                 | `docs.search` in `takod`                                 | Opens the note                                                        | -                                 |
| Code areas                    | "Take a 5-minute tour of api/auth"                                                           | `learner.graph` in `takod`, with your text as its search | Starts the tour in a new session                                      | -                                 |
| Ask the Researcher            | Your text as a question                                                                      | What you typed                                           | Starts the research loop                                              | #46                               |
| Settings                      | "Settings: General", one row per section you can open. It also has the names of its settings | `settings_page/rows.rs`, in the app                      | Opens the section                                                     | -                                 |
| tako's tour                   | "Start the tour again"                                                                       | The onboarding tour                                      | Starts it                                                             | #16                               |

"-" ships with #40. A row that needs a later issue ships with that issue, and never shows before it works.

The first **palette actions**: New session, Add a folder, Set mode (one row per mode), Stop all arms in this session, Close window, Install the `tako` command, the three Appearance choices, Quit tako, and Stop all and quit. The Notes page adds New note. The editor adds Go to definition, Go to declaration, Go to type definition, Go to implementations, Find uses, Symbols in the file, Problems list, Next problem, Previous problem, Completion, Signature help, Fold, and Unfold. **Symbols in the repo** and **Text search** switch the palette to only that group. In a session with only plain folders, the first is **Symbols in the folder** ([TDD 0015](0015-code-intelligence.md#symbols-in-the-repo)). The mockups don't show an icon for each one, so Stop all has a square, Close window an X, Install a terminal, both Quit rows an arrow out of a door, Delete session a trash can, Find uses and Text search a magnifier, each Go to row an arrow, Symbols in the file a tree, Symbols in the repo braces, Problems list a warning sign, Next and Previous problem an arrow down and up, Completion a text field with a caret, Signature help two parentheses, and Fold and Unfold their own arrows.

**Delete session** deletes the session on screen, and asks first when you would lose changes ([TDD 0011](0011-git.md#removing-worktrees)). While an arm is in a turn or attached, it can't run.

**An action that can't run now** shows in gray, with the reason at the right, as in [screen 111](../../design/previews/scale/111-palette-gray-actions.png). It shows only when it has every word you typed. The first reason in this table that fits is the one you see:

| Reason                                         | When                                                                                                                                            |
| ---------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| Waiting for takod…                             | The link to `takod` is down, and the action needs a session                                                                                     |
| Open a session first                           | No session is on screen. **Add a folder** also works on the New session page. **Text search** works with any session                            |
| No arm is running                              | Stop all arms in this session, with no running arm                                                                                              |
| Stop its arms first                            | Delete session, while an arm is in a turn or attached                                                                                           |
| Claude Code doesn't offer it                   | Set mode, before the first arm: the next arm's agent doesn't have that mode                                                                     |
| No arm offers it                               | Set mode, with arms: none of them can take that mode                                                                                            |
| Open a file first                              | An action on code, like Find uses, with no file open in the editor                                                                              |
| Only in a Rust file                            | Go to declaration, in a file of another language                                                                                                |
| Only in a Rust, TypeScript, or JavaScript file | Symbols in the file, in a file of another language, or with highlighting off                                                                    |
| Nothing to fold here                           | Fold, with your caret in no block that can fold                                                                                                 |
| Nothing to unfold here                         | Unfold, with your caret in no folded block                                                                                                      |
| No language server is running                  | An action on code, in a file with no language server that runs                                                                                  |
| This repo uses Prettier                        | Format, in a TypeScript file of a repo with Prettier. With Biome, it says "Biome" ([TDD 0015](0015-code-intelligence.md#edits-from-the-server)) |

### Add an action

A **palette action** is one entry a feature adds:

```rust
pub struct PaletteAction {
    pub name: &'static str,
    pub keywords: &'static [&'static str],
    pub icon: IconName,
    pub when: When,
    pub action: fn() -> Box<dyn Action>,
}
```

- **`name`** is what the row says, with the same words as the button or menu item. **`keywords`** are other words that find it, like "theme" for Appearance.
- **`when`** says when the action can run: `Always`, `HasFilesToSearch` (tako has a session with a folder), `TakesAFolder` (a session or the New session page is on screen), `ArmRunning`, `NoArmWorks`, `ModeOffered`, `OnCode` (a file is open in the editor, and its language server runs), or `OnRustCode`. When it can't, `when` gives the [reason](#what-the-palette-lists). It reads the app's state, not a window, so it works with the window closed.
- **`action`** makes a GPUI action, the kind menus and shortcuts already use. The palette sends it to the main window, or to the editor for an action on code. A row shows the action's shortcut, read from its key binding.

To add one, a feature:

1. Adds the action to `actions!` and handles it with `on_action`.
2. Adds a `PaletteAction` to the `PALETTE_ACTIONS` list in its own file.
3. Adds that list to `palette/registry.rs`, if the file is new.

**A test keeps it complete.** It reads every action in the `tako` namespace from `cx.all_action_names()`. Each one must be in the registry or on a short list of actions left out, like "open the palette", and the editor's Save and Go back, which work only in its text. So a new action fails the test until someone decides.

### Start a session from the palette

1. You type "login sometimes fails on the first try". The New session row shows your text and a folder chip, like `AP in api`.
2. The folder is the one of the session on screen. With none, it's the newest session's. With no session at all, or when that session has no folder of yours, the chip says "No folder". Enter then starts a session with [no folder](0017-no-repo.md#a-session-with-no-folder) ([screen 211](../../design/previews/ship-a-feature/211-no-folder.png)).
3. **Tab** changes the chips. It picks the [loop](#loops-in-the-palette) first, and then the folder. The folder list has **No folder** and your repo folders ([screen 93](../../design/previews/scale/93-palette-pick-folder.png)), and the field filters them ([screen 94](../../design/previews/scale/94-palette-folder-states.png)). Enter picks one, and Esc goes back with your text kept. For now, the list leaves out folders tako doesn't know yet.
    - The chip's folder is selected first. The field finds a folder by its name or its repo ID. Your text stays in the heading.
    - With no known folder, Tab opens macOS's folder picker. The folder you pick only fills the chip.
4. **Enter** calls `session.open`, then `arm.start` with your text, the agent, and the model the composer would use. Repo trust still asks first. A task always gets a new session. So the palette sends [`new`](#takod) with `session.open`.
5. If the arm can't start, the session opens with your text in the composer and the error under it. Text you typed there while the arm was starting stays, above the task.

#53 adds the learning chip, "which you never read", and "Learn: Balanced" to the row. Tab then goes from the loop to the folder to the learning.

### Loops in the palette

Like [screen 230](../../design/previews/build-your-own/230-palette-loops.png). The loop is part of the text you type, so what you see is what starts.

- **`/` at the start** lists only loops: tako's own with when to use them, then yours and the repo's with their stages. The rest of the name filters them. Enter puts the loop in the field, like `/debug `, and you type what to do after it.
- **A loop and a task** show the New session row with a loop chip. The chip also shows when your default loop, or the repo's, isn't Auto. With Auto, there's no loop chip.
- **Tab** on that row lists Auto and the loops, with a check on the one that runs. The one you pick goes in front of your text. The default needs no name. Tab again lists the folders.
- **⌘↵** starts the same task in the urgent loop, like the row under New session. That row shows when New session comes first, and not when the task is urgent already.
- **A name no loop has** says so. With more text after it, the New session row takes the whole text, since it can also be a path.
- **While the loops aren't there,** a line says what tako waits for, or what failed. Tab then goes to the folders.

The app asks `loop.list` for the chip's folder when the palette opens, when the folder changes, and when a loop file changes. The answer also names [the loop that runs by default](0019-arms-and-loops.md#interfaces) there.

### Search and rank

**Where each search runs:**

| Runs in                   | Searches                        | Why                                                                                             |
| ------------------------- | ------------------------------- | ----------------------------------------------------------------------------------------------- |
| The app, on the UI thread | Actions, pages, sessions, repos | They're in memory. Ranking takes far less than one frame, so the rows change with the key press |
| `takod`                   | File paths                      | It owns the disk. The list can be large, and a walk can take a second                           |
| `takod`                   | Notes                           | It has the index. The app asks on each key, and drops an old answer                             |
| `takod`                   | Symbols                         | It runs the language servers. The app asks after a pause of 150 ms, not on each key             |
| `takod`                   | Text in files                   | The same. The app searches only the text you haven't saved                                      |

**Matching.** Fuzzy: the letters must appear in order, so "sycl" finds "sync client". Every word in the query must match. Case doesn't count. An action also matches on its keywords, like "dark theme", and a repo on its repo ID.

**The order in a group:**

1. The fuzzy score, with a bonus for an exact name, then for a match at the start of the name.
2. Sessions: needs you, then running, then done.
3. The newest first. Actions keep the registry's order.

Actions that can't run go under the ones that can. They must have every word you typed, letter for letter.

**The order of the groups:**

- The group with the best row comes first. Notes, Files, Symbols, and then Text stay last, since they arrive later and mustn't push rows down. They don't change where New session goes, for the same reason.
- **New session goes last** when the query is one word, or when some row has every word you typed, letter for letter. So "bots" goes to Bots, and "flaky login" opens "Fix flaky login test".
- **New session goes first** for any other text, like in screen 6. Under it, **Related** shows up to 5 sessions that share a word of 4 letters or more. It also goes first when nothing else matches.
- A group with only gray rows goes under the ones that can run. ↑↓ skip gray rows.
- Each group shows at most 5 rows, and Files 10. With only the Symbols group, it shows 50. With only the Text group, it shows 1,000. A `/` at the start lists only loops.

**With nothing typed:** the sessions that need you, the 5 newest other sessions, then the actions that can run now. With no sessions, the pages come after the actions.

**The selection.** Each key press selects the first row that can run. When a gray action has every word you typed, and no row that can run does, nothing is selected. So "delete session" and Enter do nothing while an arm works, and ↑↓ still move. When file rows arrive, the selected row stays selected, with one exception: when you typed the exact name or path of a file, tako selects that file. Case doesn't count. It doesn't when you picked a row yourself, or when the selected row has that exact name too. If nothing but New session matches and the file answer is still on its way, Enter waits for it, at most 100 ms. So a fast "client.ts" and Enter doesn't start a session. It opens the best file when you typed one word, or when a file has every word you typed, letter for letter. Else it starts the session.

### Keys

| Key         | What it does                                                          |
| ----------- | --------------------------------------------------------------------- |
| ↑ ↓         | Move. It goes around at the ends                                      |
| Enter       | Run the row                                                           |
| ⌘↵          | Start the text as an urgent task                                      |
| Tab         | Change the New session row's chips                                    |
| Esc         | Go back from the loop or folder list. Else clear the text. Else close |
| ⌘K, ⌥ Space | Close                                                                 |
| ⌘T          | Show only the Symbols group. Esc then closes                          |
| ⇧⌘F         | Show only the Text group. Esc then closes                             |
| ⌥⌘C ⌥⌘W ⌥⌘R | In text search: turn Match case, Whole word, or Pattern on or off     |

These keys mean other things in a text field, so the palette binds its own for the field inside its `CommandPalette` key context.

### `takod`

**`repo.list`,** a new request with no params:

| Field             | Type           | What                                                   |
| ----------------- | -------------- | ------------------------------------------------------ |
| `repos`           | list           | Newest first, by the newest session that uses the repo |
| `repos[].repo`    | repo ID        | Like `github.com/acme/api`                             |
| `repos[].folders` | paths          | Each folder a session opened for it, newest first      |
| `last_used`       | folder to time | When you last used each folder, in Unix seconds        |

It reads the session files `takod` already holds, not the `folders` table. So it lists what the Repos page promises: a repo shows up when a session opens it. The Repos page can use it too. The app calls it on connect, and when a session opens or its folders change (`session.changed`). If a folder's remote changed, the folder shows only under its newest repo ID.

**A [plain folder](0017-no-repo.md)** is in the list with its folder ID, so an arm there gets its name and color. The app leaves it out of the palette and the folder menu.

**`last_used`** is when the newest session file with that folder last changed. It has every folder of every session, also one outside a repo. `takod` stores nothing new for it. A session file changes when you open a new session, start an arm, or change the session's folders, mode, or model. A prompt to a running arm doesn't change it, so the date can be a little old. The [New session page](0008-session-view.md#the-new-session-page) shows it.

**`file.find`,** a new request:

| Field     | Type       | What                    |
| --------- | ---------- | ----------------------- |
| `session` | session ID | Whose folders to search |
| `query`   | text       | What you typed          |
| `limit`   | number     | Default 10, at most 50  |

It returns `files`, a list of `folder`, `path` in that folder, and `repo` or `null`, best first. It also returns `failed`, the folders it couldn't read, and `cut_short`, the folders with more files than it lists. An unknown session gives `-32004`.

- **The list.** `takod` walks each folder with the `ignore` crate, like the knowledge library, and keeps the paths in memory. So `.gitignore` counts, and hidden files like `.env` stay out. It doesn't follow symlinks in the folder. It leaves out a path that isn't UTF-8, since the socket can't carry it.
- **At most 500,000 files of a folder.** The walk stops there, so a session on your home folder doesn't fill the memory. The palette says that it searches only some of the files. It keeps the first files the walk finds, in the order macOS lists them. That order stays the same until a file is added or deleted `[AI INFERRED]`.
- **The first call** waits for the walk. A call more than 10 seconds after the last walk answers from the old list and starts a new walk. No file watcher.
- **Files that match equally well:** the session's first folder first, then the shorter path, then A to Z. So `client.ts` comes before `client.test.ts`.
- **A folder inside another folder of the session:** its files show once, under the inner folder.
- **Memory.** 256,000 paths took 10.8 MB in the benchmark. `takod` drops a list 5 minutes after its last use, so it's gone when tako is idle.
- **One call at a time.** The app sends the newest query when the last answer arrives, and drops an answer to an old query. The rows of the last answer stay until the new one arrives.

**`session.open`** gets an optional `new`. With `true`, `takod` makes a new session, even when one has the same folders. Without it, `takod` reuses the newest one, as `tako <folder>` and the palette's repo rows do.

**`PROTOCOL` bumps once** for each step that adds a method or a field. The snapshot test enforces it.

### Look

It uses the [shared parts](0009-theme.md#shared-parts) and the [color roles](0009-theme.md#color-roles):

- **Card:** `raised`, `border`, radius 12, and its own [shadow](0009-theme.md#color-roles). The selected row is `fill`, with its detail in `label`.
- **Text:** rows in `body`, group headings in `section` `muted`, details in `detail` `muted`, and the footer in `small` `muted`. The mockup's lighter gray fails contrast ([TDD 0009](0009-theme.md#contrast)).
- **New session first:** a taller row with your text, and a folder chip under it: `raised`, `border`, and fully round. Next to it, "Tab to change" while the row is selected. "No folder" has the same outline and no badge. In any other place it's a normal row, with the folder at the right.
- **Chips:** the folder chip. The learning chip later is `tako_blue_text` on `ice_strong`.
- **New in TDD 0009:** a `dim` color role for the overlay's background, a `search` text role for the 16 px field, and a `key_cap.rs` part for the `esc` box.

### Empty and error states

| When                                 | What you see                                                                                                                                                    |
| ------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Nothing matches                      | Only the New session row, with your text                                                                                                                        |
| No folder matches                    | "No folder matches “mobile”" under the heading. The footer says only "Esc back"                                                                                 |
| No sessions and no repos yet         | The actions and pages. New session says "No folder"                                                                                                             |
| The first file walk still runs       | "Finding files…" in the Files group. The other groups work                                                                                                      |
| `file.find` fails                    | "tako can't search files: " and the error, in the Files group                                                                                                   |
| `docs.search` fails                  | "tako can't search your notes: " and the error, in the Notes group                                                                                              |
| A folder can't be read               | "tako can't read ~/code/web", under the files of the other folders                                                                                              |
| A folder has more than 500,000 files | "web has more than 500,000 files, so tako searches only some of them", under the files ([screen 193](../../design/previews/scale/193-palette-large-folder.png)) |
| Several folders have a problem       | One line per folder. First the folders tako can't read, then the ones with too many files                                                                       |
| A file you pick is gone              | The palette stays open and says "This file is gone"                                                                                                             |
| The link to `takod` is down          | The rows tako has in memory. New session, repos, and files say "Waiting for takod…" and can't run                                                               |
| `session.open` fails                 | The palette stays open, with your text and the error under the field, like "tako can't open ~/code/api: the folder is gone."                                    |
| The shortcut isn't registered        | One line in the footer, with **Change shortcut**                                                                                                                |

Symbols and text search have their own states: [Symbols in the repo](0015-code-intelligence.md#symbols-in-the-repo), [Text search](0015-code-intelligence.md#text-search), and [Errors](0015-code-intelligence.md#errors).

An error in the palette is a line in `error` text. **Ask an agent** isn't on it, since these are call errors ([TDD 0010](0010-ask-an-agent.md#open)).

## Options

| Option                                                          | Verdict                                                                                                                     |
| --------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| **`RegisterEventHotKey`, with `global-hotkey`**                 | **Chosen** by [ADR 0006](../adrs/0006-system.md). No permission                                                             |
| A `CGEventTap`                                                  | No: it needs a permission, and it can see every key                                                                         |
| `takod` holds the shortcut                                      | No: `takod` has no UI, and ADR 0002 gives system UI to the app                                                              |
| **A panel for ⌥ Space**                                         | **Chosen.** It opens on top of the app you're in, as the setting says                                                       |
| Bring tako's main window to the front                           | No: you lose your place in the other app                                                                                    |
| **Our own list, with gpui-component's `Input` and `Scrollbar`** | **Chosen.** It can draw the mockups: the `esc` key cap in the field, their row sizes, and a list that scrolls by whole rows |
| gpui-component's `Command`, with our own rows                   | No: its row and heading sizes are fixed, and its field has no place for the key cap                                         |
| **Rank in the app, and files in `takod`**                       | **Chosen.** Rows change in the same frame, and the disk stays with `takod`                                                  |
| Rank everything in `takod`                                      | No: every key press would wait for the socket                                                                               |
| Send all file paths to the app                                  | No: 10 MB over the socket, and a second copy in memory                                                                      |
| **A registry of GPUI actions**                                  | **Chosen.** Menus, shortcuts, and the palette run the same action                                                           |
| List every GPUI action on its own                               | No: it finds gpui-component's too, and an action has no user name or keywords                                               |
| **`repo.list` from the session files**                          | **Chosen.** Complete, and it survives a lost cache                                                                          |
| `repo.list` from the `folders` table                            | No: a lost cache empties it                                                                                                 |

**The fuzzy library** is `frizbee` ([ADR 0021](../adrs/0021-fuzzy-search.md)). I timed five queries on each list, 11 runs each, in a release build on an Apple M4 Pro with other work running. The table shows the fastest and slowest query's median:

| Rows             | `frizbee` 0.13.0, 1 thread | `frizbee`, 4 threads | `nucleo-matcher` 0.3.1 |
| ---------------- | -------------------------- | -------------------- | ---------------------- |
| 1,000 in the app | 0.005 to 0.013 ms          | -                    | 0.016 to 0.021 ms      |
| 20,000 paths     | 0.20 to 0.99 ms            | 0.22 to 0.57 ms      | 0.35 to 1.31 ms        |
| 256,000 paths    | 4.2 to 11.5 ms             | 1.8 to 4.4 ms        | 6.5 to 29.3 ms         |

| Option                 | Verdict                                                                                                                 |
| ---------------------- | ----------------------------------------------------------------------------------------------------------------------- |
| **`frizbee` 0.13.0**   | **Chosen.** MIT, released 2026-08-13, and the fastest. Its only dependency is `serde`. It uses `unsafe` code for SIMD   |
| `nucleo-matcher` 0.3.1 | No: MPL-2.0, which needs a new exception in [ADR 0015](../adrs/0015-license.md). Last release 2024-02-20. Helix uses it |
| `fuzzy-matcher` 0.3.7  | No: MIT, but no release since 2020-10-04                                                                                |
| Our own matcher        | No for now: enough for 1,000 rows, but a fast one for 256,000 paths is real work                                        |

## Checks

- **Speed:** the [speed budget](../adrs/README.md#speed-budget) gives 16 ms from key press to screen. The palette may use 2 ms of it, so the rest is left for layout and drawing.

    | Measure                                                                    | Target   | How                          |
    | -------------------------------------------------------------------------- | -------- | ---------------------------- |
    | Rank 1,000 rows in the app: 128 repos, 700 sessions, 172 actions and pages | < 2 ms   | `make check-speed`           |
    | Search 256,000 file paths in `takod`                                       | < 16 ms  | `make check-speed`           |
    | Key press to new rows on screen                                            | < 16 ms  | By hand, before each release |
    | ⌥ Space to a panel you can type in                                         | < 100 ms | By hand, before each release |
    - `crates/search/examples/palette-speed.rs` makes the two sample lists and prints 10 times for each. One time is the slowest of five queries. `scripts/check-speed.sh` checks the medians, like it does for redaction. It opens no window.
    - `rank` uses one thread for the app's rows, and up to 4 for a list of over 2,000. On an Apple M4 Pro, 256,000 paths took 4.7 ms with 4 threads, and 14 ms with one.
    - It measures ranking, not the socket or the walk. A walk of 68,000 files took 0.5 to 1.1 seconds on a busy M4 Pro, so the first file search in a large folder shows "Finding files…".
    - CI's runner is slower, so it checks the file paths against < 30 ms ([TDD 0004](0004-tests.md)). `make check-speed` on your Mac uses 16 ms.

- **Security and privacy:**
    - tako gets one shortcut from macOS, and no other key you press.
    - Only [text search](0015-code-intelligence.md#security-and-privacy) reads what's in your files. [Symbols](0015-code-intelligence.md#symbols-in-the-repo) come from the language servers that already run. Everything else in the palette reads names and paths. tako doesn't log or store what you type.
    - Your text goes to an agent only when you press Enter on a row that starts one.
    - `file.find` takes a session, not a path, so it only reads folders you opened. A symlink can't lead it out of them.
    - A file name is text tako doesn't trust. The palette shows a control character, like a line break, as �.
- **Tests:**
    - **Unit, search:** the order for exact, start, and fuzzy matches. Ties. Several words. No match. Text that isn't ASCII.
    - **Unit, rows:** each rule in [Search and rank](#search-and-rank), and the empty search. New session is last for "bots" and first for screen 6's text.
    - **Unit, screen:** an app in full screen on the second screen, two windows of one app, a window over two screens, an app with only a menu, and an app with no window.
    - **Unit, shortcut:** `alt-space`, `off`, YAML's `false`, a key alone, a media key, and a bad value.
    - **Socket:** `repo.list` with two folders of one repo, with the cache deleted, and with `last_used` for a folder outside a repo. `session.open` with `new`, for a folder that has a session. `file.find` with `.gitignore`, a hidden file, a missing folder, and an unknown session.
    - **Unit, file lists:** the limit, with a small one that the test sets. A folder with exactly that many files isn't cut short.
    - **UI, with `FakeTakod`:** ⌘K opens the palette and Esc gives the focus back to the composer. Enter runs an action, opens a session, and starts an arm with the text. Late file rows keep the selection. An old answer is dropped. Enter opens a file, also in a session that isn't on screen. A fast Enter waits for the files. Tab lists the folders, and Enter and Esc go back with the text. With no session, Enter starts one with no folder. With no known folder, Tab opens the folder picker, which only fills the chip. Enter does nothing when only a gray action has your words. A gray action says why, and **Add a folder** works on the New session page. Every `tako` action is in the registry or left out by name.
    - **UI, with a fake shortcut:** in another app the panel opens, and in tako the overlay does. Each way to close the panel. Rows that need the main window, and rows that don't. The two refusals, the first-time text, and a changed setting.
    - **Real Mac:** ⌥ Space from another app, from a full-screen app, on a second screen, with the window closed, and after Cmd+Q. With another app that holds ⌥ Space, started before and after tako. After Esc, typing goes back to the other app. macOS asks for no permission. The first signed build repeats this as a [release check](../adrs/0008-release.md#release-checks).

**What ran on a real Mac on 2026-12-23,** with a debug build that opened the panel by itself:

- The panel opened over another app, with the main window closed and with it open. The other app stayed in front, and the panel had the keyboard 36 to 82 ms after the call, in four runs.
- A row that needs the main window brought tako to the front.
- macOS's own shadow drew a box around the card. It's gone since tako turns it off.

**What ran on a real Mac on 2026-12-30,** with two screens, a real press of ⌃⌥⌘K as the shortcut, and TextEdit in front:

- With TextEdit in full screen on the second screen, the panel opened there, in 3 of 3 presses.
- With a normal TextEdit window on the second screen, the panel opened there too.
- After Esc, typing went back to TextEdit without a click. A click outside the panel closed it.

**Not run yet:** a real press of ⌥ Space itself, Cmd+Q, and Raycast or ChatGPT next to tako.

## Plan

Each step ships on its own and leaves tako working. All are #40.

| Step | What ships                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ---- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1    | **Mockups.** Draw the missing states next to screen 6: an empty search, actions and files, an error, and the panel over another app. The user approves the drawings before a step builds them                                                                                                                                                                                                                                                                                    |
| 2    | **Search.** The `tako-search` crate, `palette-speed`, and its two rows in `make check-speed`. No other crate uses it yet                                                                                                                                                                                                                                                                                                                                                         |
| 3    | **⌘K.** The registry, the overlay, and the palette view, with actions, pages, and sessions. The test for left-out actions. The new role and parts in TDD 0009                                                                                                                                                                                                                                                                                                                    |
| 4    | **Repos.** `repo.list`, and its call on the `Takod` trait and `FakeTakod`. Nothing calls it yet. Then the Repos group                                                                                                                                                                                                                                                                                                                                                            |
| 5    | **New session.** The New session row, its folder chip, and Related                                                                                                                                                                                                                                                                                                                                                                                                               |
| 6    | **⌥ Space.** First, the test with another app that holds the shortcut. Then `shortcut.rs`, the setting, and the panel. `settings.md` gets the key's name                                                                                                                                                                                                                                                                                                                         |
| 7    | **Files.** `file.find` and the Files group. It waits for the editor (#33). Step 8 doesn't wait for it                                                                                                                                                                                                                                                                                                                                                                            |
| 8    | **Side-by-side check.** `make previews` gets a `palette` screen with screen 6's text and sample data, and one per state from step 1. Compare them with [screen 6](../../design/previews/scale/6-palette.png) and the new mockups, in light and dark, with the [visual check](0009-theme.md#visual-check). The agent lists the differences, and the user signs off. Expected in M3: no loop or learning chip, no urgent row, no tour, no Researcher row, and no "Learn: Balanced" |

## Open

No open questions.

What @andresousadotpt decided on 2026-12-27, with screen 230:

- **`/` lists the loops.** Enter puts one in the field.
- **Tab picks the loop,** then the folder.
- **⌘↵ starts the urgent loop.**

What @andresousadotpt decided on 2026-12-23, with the build of ⌥ Space:

- **Close window is hidden** when no window is open ([Overlay and panel](#overlay-and-panel)).
- **The first-time text is enough** when another app has a normal ⌥ Space, because macOS doesn't tell tako ([The global shortcut](#the-global-shortcut)).
- **tako uses `raw-window-handle` directly,** to turn off the panel's macOS shadow. It needs no ADR: GPUI already brings it.
- **"macOS refused ⌥ Space."** looks like [screen 49](../../design/previews/scale/49-palette-shortcut-taken.png), with other words.

What @andresousadotpt decided on 2026-12-23, with screens 191 and 193:

- **A result opens the file in your folder,** also while an arm works in its own worktree. The diff shows the arm's changes ([`takod`](#takod)).
- **tako selects a file when you type its exact name** ([Search and rank](#search-and-rank)).
- **tako lists at most 500,000 files of a folder,** and says so under the files ([`takod`](#takod)). Several such folders get one line each, with the folders tako can't read first, in red.
- **The three gray reasons for actions on code** are approved: "Open a file first", "Only in a Rust file", and "No language server is running" ([What the palette lists](#what-the-palette-lists)).
- **Find uses and the other actions of the editor are in the palette** ([What the palette lists](#what-the-palette-lists)).

What @andresousadotpt decided on 2026-12-22, with screens 93 and 94:

- **With no session yet, picking a folder only fills the chip.** Enter then starts the session ([Start a session from the palette](#start-a-session-from-the-palette)).
- **The folder list leaves out folders tako doesn't know yet,** for now ([Start a session from the palette](#start-a-session-from-the-palette)).
- **A task from the palette always opens a new session** ([Start a session from the palette](#start-a-session-from-the-palette)).
- **Enter does nothing when your text matches only a gray action** ([Search and rank](#search-and-rank)).
- **With no known folder, Tab opens macOS's folder picker** ([Start a session from the palette](#start-a-session-from-the-palette)).
- **An action that can't run now shows in gray with the reason,** as [screen 111](../../design/previews/scale/111-palette-gray-actions.png) draws it, when it has every word you typed. It goes under the actions that can run ([What the palette lists](#what-the-palette-lists)). **Add a folder** also works on the New session page.
- **The overlay's color stays as built** ([Overlay and panel](#overlay-and-panel)). So do the icons for Stop all, Close window, Install, and Quit ([What the palette lists](#what-the-palette-lists)).

What @andresousadotpt decided on 2026-12-21:

- **The fuzzy library is `frizbee` 0.13.0,** pinned, inside `tako-search` only ([ADR 0021](../adrs/0021-fuzzy-search.md)).
- **Both `make check-speed` measures join the [speed budget](../adrs/README.md#speed-budget)** in step 2.
- **⌥ Space stays the default,** also when tako takes it from another app. The first time tako registers it, the palette's footer says "⌥ Space now opens tako. **Change shortcut**".
- **⌥ Space stops after Cmd+Q.** Cmd+W keeps it.
- **Enter on New session starts the arm at once.** Once loops run (#43), it opens the plan first.
- **It searches the files of one session:** the folders of the session on screen, or the newest session's.
- **⌘K always opens the palette,** also in a terminal. There, ⇧⌘K clears ([TDD 0016](0016-terminal.md#drawing)).

## Sources

Read on 2026-12-21.

- `global-hotkey` 0.11.0, `src/platform_impl/macos/mod.rs`, `src/hotkey.rs`, and the README: https://crates.io/crates/global-hotkey/0.11.0
- Apple's `CarbonEvents.h` in the macOS SDK that ships with Xcode: `RegisterEventHotKey` and `kEventHotKeyExclusive`
- Apple Developer Forums, ⌥-only shortcuts in macOS 15, with Apple's answers: https://developer.apple.com/forums/thread/763878
- FB15168205, ⌥-only shortcuts fail in sandboxed apps, fixed in 15.2: https://github.com/feedback-assistant/reports/issues/552
- Apple's `NSWindow.h` and `NSScreen.h` in the same SDK: `NSWindowStyleMaskNonactivatingPanel` and `mainScreen`
- Apple's `CGWindow.h` in the same SDK: `CGWindowListCopyWindowInfo`, and the keys for a window's app, layer, and bounds
- Raycast's manual, ⌥ Space as the default on macOS: https://manual.raycast.com/settings
- OpenAI on ⌥ Space in ChatGPT's Mac app: https://x.com/OpenAI/status/1820914089612439622
- GPUI 0.3.0, `src/window.rs` and `src/app.rs`: https://crates.io/crates/gpui/0.3.0
- gpui_platform_macos 0.3.0, `src/window.rs` (`WindowKind::PopUp`): https://crates.io/crates/gpui_platform_macos/0.3.0
- gpui-component 1.0.0, `src/command/`: https://crates.io/crates/gpui-component/1.0.0
- gpui-base 1.0.0, `src/input/base/state.rs` (the text field's keys): https://crates.io/crates/gpui-base/1.0.0
- `frizbee` 0.13.0: https://crates.io/crates/frizbee/0.13.0
- `nucleo-matcher` 0.3.1: https://crates.io/crates/nucleo-matcher/0.3.1
- `fuzzy-matcher` 0.3.7: https://crates.io/crates/fuzzy-matcher/0.3.7
- `ignore` 0.4.35: https://crates.io/crates/ignore/0.4.35
- The tako code at commit `5fcce1d`: [`crates/app/src`](../../crates/app/src), [`crates/takod/src`](../../crates/takod/src), [`crates/protocol/src`](../../crates/protocol/src), and [`scripts/check-speed.sh`](../../scripts/check-speed.sh)
- The mockups: [screen 6](../../design/previews/scale/6-palette.png), [screen 9](../../design/previews/scale/9-repos.png), and [screen 28](../../design/previews/repos-and-settings/28-general.png)
- Issues #12, #15, #16, #32, #33, #40, #43, #45, #46, #53, #59, and #60
