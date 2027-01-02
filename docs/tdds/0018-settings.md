# 0018 Settings

**Status:** Accepted · 2026-12-26

## Context

Settings holds your own defaults for every repo ([Settings](../product/settings.md)). `takod` already reads, writes, and watches `~/.tako/settings.yaml` ([TDD 0003](0003-storage.md)). Before the page, only the file and a few menus changed a setting. This TDD plans the page.

| Issue | What it builds                                                                                      |
| ----- | --------------------------------------------------------------------------------------------------- |
| #12   | The page, General, Privacy and data, and the question before a crash report goes out                |
| #51   | The Knowledge library section: link, unlink, progress, and search. Then search by meaning, with #98 |

@andresousadotpt decided on 2026-12-26 to build both in M3, and accepted this TDD the same day.

**What's there already:**

- `settings.get`, `settings.set`, and `settings.changed`. `settings.set` fails when the file has another value than the app showed.
- `index.status`, `index.rebuild`, `index.progress`, `code.search`, and `filevault.check`.
- `takod` indexes the folders of `knowledge_library`, and arms search them ([TDD 0007](0007-mcp.md)).
- `tako-crash` builds a report's GitHub draft.

### Mockup screens

| Screen                                                                                                                                                | What it shows for this build                                                     |
| ----------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------- |
| [28 General](../../design/previews/repos-and-settings/28-general.png)                                                                                 | The page: its title, the search field, the sections, the rows, and **Open file** |
| [161](../../design/previews/code-intelligence/161-settings-editor.png), [162](../../design/previews/code-intelligence/162-settings-editor-states.png) | The Editor group, and a menu of choices                                          |
| [30 Loops and learning](../../design/previews/repos-and-settings/30-loops-and-learning.png)                                                           | The Ghost prediction row                                                         |
| [24 Knowledge library](../../design/previews/repos-and-settings/24-knowledge-library.png)                                                             | Search, the linked folders, and an index that stopped                            |
| [33 Privacy and data](../../design/previews/repos-and-settings/33-privacy-and-data.png)                                                               | The size, **Rebuild**, crash reports, and secrets                                |

Screens 219 to 221 draw the states that these leave out. @andresousadotpt approved them on 2026-12-26.

**Pictures.** The same day, @andresousadotpt asked for pictures and examples in place of text, and approved three more screens. They replace the look of the rows on the screens above:

- [222 General](../../design/previews/repos-and-settings/222-general-pictures.png)
- [223 More states](../../design/previews/repos-and-settings/223-pictures-states.png)
- [224 Privacy and data](../../design/previews/repos-and-settings/224-privacy-and-data-pictures.png)

**Practice in the menu bar.** [Screen 279](../../design/previews/repos-and-settings/279-menu-bar-practice.png) adds its row to General. @andresousadotpt approved it on 2027-01-02. [TDD 0034](0034-menu-bar.md) says what it does.

## Goals

- Every setting that tako follows today has a row, and a change works at once.
- A change in the page shows in the file, and a change in the file shows in the page, in under 1 second.
- You link a folder in two clicks, and see how far its index is.
- The page opens in under 100 ms.

## Non-goals

- **Rows for parts that don't exist yet.** A switch that does nothing misleads you. Each row comes with its part: updates (#20) and the learner model (#52).
- **MCP servers, Notifications, Dictation, the tour, and most of Agents and models.** #13, #14, #16, and #18 build them. Agents and models has the agents on this Mac ([TDD 0005](0005-agents.md#agents-you-install)) and the tokens this week ([TDD 0001](0001-token-use.md#ui)).
- **Repo settings.** They live on the Repos page (#182).

## Design

### The page

It takes the place of the session, like the pages in the sidebar. Four things open it: the ⚙ in the sidebar's footer, ⌘, (the macOS standard), **Settings…** in the app menu, and each section's row in the command palette ([TDD 0013](0013-command-palette.md#what-the-palette-lists)).

- **A section that isn't built yet is gray, with "Soon",** like Integrations and Sharing on screen 28. You can't open it.
- **Search** looks at each row's name, its text, and a few more words, like "dark" for Appearance. The page then shows the matching rows of every section, under the section's name. A theme's row says "Syntax theme: Light" there.
- **Open file** opens `settings.yaml` in your default app.

### Rows

One table, `settings_page/rows.rs`, lists every row: its section, group, name, text, search words, and control. The page, the search, and the palette all read it.

| Section            | Group                | Rows                                                         |
| ------------------ | -------------------- | ------------------------------------------------------------ |
| General            | App                  | Appearance, UI font, Code font, Open tako from any app       |
| General            | Syntax theme         | Light, Dark                                                  |
| General            | Editor               | Completion, Inlay hints, Semantic colors                     |
| General            | Command line         | tako command                                                 |
| Agents and models  | -                    | Its own view: the agents on this Mac, the tokens this week   |
| Loops and learning | Learning             | Ghost prediction                                             |
| Knowledge library  | -                    | Its own view                                                 |
| Privacy and data   | Your files           | `~/.tako`, Indexes, Disk encryption                          |
| Privacy and data   | What leaves your Mac | Your agents, Crash reports, Remove secrets from Ask an agent |

- **Open tako at login has no row.** launchd starts `takod` at login, and tako doesn't work with that off ([TDD 0002](0002-takod.md)). macOS has the switch, in Login Items.
- **A font** comes from a list you can search, since a Mac has hundreds.
- **The shortcut** is ⌥ Space, one you record, or off. While you record, the next key press with ⌘, ⌃, or ⌥ is the shortcut, and Esc cancels. tako lets go of the old shortcut until you finish. It takes it back when you cancel, click outside the box, or leave the page or the window. If another app holds it, the row says so.

### Pictures

A choice with a few values shows each one as a picture card, and a click picks it. A sample sits under each font's name.

- **Drawn live.** The cards are gpui elements, not image files. A code card uses the theme's own colors and your code font, so your own themes get one too.
- **The pick** has a blue outline and a bold label. With a value tako can't read, no card has it.
- **The keyboard:** Tab goes to a row's cards, ← and → move, and Space picks.
- **A narrow window** puts the cards under the row's name. More cards than fit go on a new line.
- **On and off** are cards too, so these rows have no switch.
- **The font menu** shows each name in its own font. It draws only the rows you see, since a Mac has hundreds of fonts. A symbol font, like Wingdings, can't write its name, so its name is in the UI font.

### Change a setting

1. The row shows the new value at once, and the app uses it.
2. The app calls `settings.set` with the value it showed before.
3. If the file changed in between, the row shows the file's value.
4. If the save fails, the old value comes back, and the row says why.

**A file that doesn't parse** turns every control off. A red box says the line, with **Open file** and **Ask an agent**. tako keeps the last good values.

**A value tako can't read,** like `completion: sometimes`, shows "tako can't read `sometimes`" in the row. tako uses what it uses today, and a pick in the page fixes the file. A font that isn't on your Mac, and a syntax theme tako doesn't have, get a line in the same place.

### Knowledge library

- **Link** opens the macOS folder picker, for one or more folders. A folder that's already linked, or that's inside a linked one, isn't added again. Your home folder, a folder that holds it, and a whole disk are refused: "Pick a smaller folder".
- **Unlink** shows when the mouse is on a row, or when you reach it with Tab. It asks nothing: tako only drops its index, never your files.
- **Progress** comes from `index.status` when the page opens, then from `index.progress`.
- **Stopped** folders show in red, with **Ask an agent**. A folder that disappears stops too, and says "The folder isn't there anymore." ([TDD 0003](0003-storage.md#interfaces)).
- **Secrets.** The library's index leaves out hidden files, and files whose names often hold secrets, like `*.pem`. The names are the same as in [TDD 0017](0017-no-repo.md#the-copies). Files you add or change later follow the same rule.
- **Search** runs 150 ms after your last key. It shows at most 20 files, each one once: the path, the best line, and the linked folder. A click shows the file in Finder. It doesn't open the file, because opening a script can run it.

`code.search` gets two fields per hit: `line`, the best line's number, and `text`, that line, redacted and at most 300 characters. The arms' search tool doesn't change.

### Privacy and data

- **The size** of `~/.tako` is counted in the background. A bar shows what fills it: worktrees, sessions, agents, notes, and everything else.
- **Rebuild** calls `index.rebuild`, and says "Rebuilding…" until `index.status` says it's done. Search still works, on the old index.
- **Disk encryption** shows FileVault's state. When it's off, the row links to System Settings, and tako checks again when you come back to its window.
- **Your agents** is a drawing: your prompts and code go from your Mac to the provider of each agent tako found.
- **Crash reports** has three cards: ask each time, always, and never.
- **Remove secrets** shows an error before and after. A test runs tako's real redaction on it, so the picture stays true.

**After a crash,** the app looks for reports newer than the last one it asked about, at its start. With `ask`, a box shows the report's text, exactly as the draft gets it, with **Open GitHub draft** and **Don't send**. With `always`, the draft opens. With `never`, nothing happens. It asks only about the newest report, and waits while another question shows.

### Search by meaning

@andresousadotpt accepted this part on 2026-12-26, and approved [screen 225](../../design/previews/repos-and-settings/225-search-by-meaning.png), which draws it. The model and the engine are in [ADR 0005](../adrs/0005-storage-search.md#embeddings) and [ADR 0022](../adrs/0022-model-engine.md).

**What you do:**

1. You click **Turn on** next to a linked folder. The row says how long it takes.
2. The first time, tako downloads the model from its own GitHub release: 625 MB, once. It checks the hash before it uses a file.
3. tako reads the folder's files in the background, one folder at a time. **Stop** ends it.
4. Search shows keyword hits first, then up to 5 more files under "By meaning".
5. When the download or the model fails, you see why, with **Try again** and **Ask an agent**.

@andresousadotpt approved two looks on 2026-12-27 that screen 225 doesn't draw:

- **When the download fails,** the red box shows above the panel. The folder's row stays, with "waits for the model" and **Stop**.
- **In a narrow window,** the text under "Search by meaning" takes two lines.

**How it works:**

| Part           | Choice                                                                                                                                                                                                      |
| -------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Setting        | `search_by_meaning` in `settings.yaml`: a list of folder paths, like `knowledge_library`. Unlink a folder, and it leaves both lists                                                                         |
| Model files    | `~/Library/Caches/tako/models/`. A download that broke off goes on where it was. When no folder has it on, tako deletes the files. Vectors stay while the folder is linked, so turning it on again is quick |
| What it reads  | The same chunks as `code.search`, so files that often hold secrets stay out                                                                                                                                 |
| Vectors        | `meaning.db`, a SQLite file next to the index: one row per chunk ID and model, 1 KB each. A rebuild of the index keeps it, because chunk IDs stay the same                                                  |
| Find           | Compare the query with every vector in `meaning.db`, on one thread. No vector index                                                                                                                         |
| A changed file | tako reads only its new chunks, 10 seconds after the last change                                                                                                                                            |
| CPU            | Two threads at low priority, and never two folders at once. tako waits while Low Power Mode is on                                                                                                           |
| Privacy        | Your files stay on your Mac. The only request is the download                                                                                                                                               |

- **No vector index.** ADR 0005 names `usearch`. A plain comparison with vectors read from `meaning.db` took 13 ms for 20,000 vectors and 105 ms for 100,000 (Apple M4 Pro, release build, one thread, random vectors). 20,000 is about ten repos of tako's size, and the keyword hits show first. So tako needs no second index file and no more C++ code. If you link much more, keep the vectors in memory first: the comparison alone took 7.4 ms for 400,000.
- **Arms** get the hits by meaning too, after the keyword hits, and marked as such. The tool's name and parameters stay the same.
- **A hit that's too far off doesn't show.** Two texts score from -1 to 1, and tako shows a hit from 0.35. In a trial with the real model on 29 chunks of tako's docs, right answers scored 0.36 to 0.55. Six searches with no answer there scored 0.31 at most. One of 10 right answers scored 0.25, so tako misses it.
- **The first 5 files of the keyword hits don't repeat** under "By meaning". A file further down can. Keyword search finds each file with any word of your question, so "to" alone finds most files.
- **Downloads run `/usr/bin/curl`,** which macOS has. So `takod` needs no HTTP library.
- **Your own provider's API** isn't in this step. It sends your files away, so it needs its own warning and design.

**Interface:**

| Name               | Change                                                                                                                                                                    |
| ------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `index.status`     | Each library root gets `meaning`: `off`, `waiting`, `download`, `no_model`, `reading`, `paused`, `ready`, or `stopped`, with `done`, `total`, `seconds_left`, and `error` |
| `index.read_again` | New: try again after `no_model` or `stopped`. It takes the folder's `root`                                                                                                |
| `index.progress`   | The same `meaning` field                                                                                                                                                  |
| `code.search`      | A new parameter, `by_meaning`. Each hit says if it was found by meaning                                                                                                   |

### Errors

| What fails                       | What you see                                                                                                |
| -------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| `settings.yaml` doesn't parse    | A red box with the line. The controls are off                                                               |
| A save fails                     | The old value, and "tako couldn't save this: No space left on device"                                       |
| A linked folder is gone          | "Stopped", the reason, and **Ask an agent**. **Unlink** still works                                         |
| The model can't be downloaded    | "tako couldn't get the model", the reason, **Try again**, and **Ask an agent**. Search by words still works |
| The model stops at a file        | "Stopped", the file, **Try again**, and **Ask an agent**                                                    |
| The search fails                 | "The search failed", the reason, and **Ask an agent**                                                       |
| The `tako` command can't install | The reason under the row. If you cancel macOS's question, nothing                                           |
| `takod` is down                  | The usual banner. The controls are off                                                                      |

## Options

| Option                                            | Verdict                                                            |
| ------------------------------------------------- | ------------------------------------------------------------------ |
| **A page in the main window**                     | **Chosen.** Screens 24 to 35 draw it                               |
| A window of its own                               | No: the mockups don't have it, and you lose the sidebar            |
| **"Soon" for sections, no row for missing parts** | **Chosen.** You see what's coming, and every switch works          |
| Every row of screen 28 now                        | No: four of them would do nothing                                  |
| **Pictures of each choice**                       | **Chosen.** You see the result before you pick it                  |
| Dropdowns and switches for every row              | No: you must read, and try each one                                |
| gpui-component's settings page                    | No: it has its own look, and tako's rows follow the mockups        |
| **Library search through `code.search`**          | **Chosen.** It has the index. It only needs the line's text        |
| A click opens the file in tako's editor           | Not now: the editor belongs to a session, and the library has none |

## Checks

- **Speed:** the page reads values the app already has. The size and the search run in `takod` or in the background.
- **Security and privacy:** nothing leaves your Mac from this page, except the crash report draft that you see first. Library text is redacted before it goes to the app.
- **Tests:**
    - **Unit:** the rows' search, reading and writing each value, a recorded shortcut, and which folders you may link.
    - **Socket:** link, unlink, progress, a folder that's gone, a hit's line, and a secret in it. For search by meaning, a fake model and a local file server: a hit, a download that breaks off, a file with another hash, a model that stops, Low Power Mode, turning it off, and a rebuild.
    - **UI,** with the fake `takod`: each control writes its key. A change in the file shows. A failed save. A broken file. The crash question for all three settings.

## Plan

1. **The page:** the sections, General, Ghost prediction, search, ⌘, and the palette rows (#12).
2. **Pictures** in General and in Loops and learning (#12).
3. **Privacy and data,** and the crash question (#12).
4. **Knowledge library:** link, unlink, progress, and search (#51).
5. **Search by meaning:** its design here first, then the build (#51, after #98).
6. **Side-by-side check** after each step: compare with screens 24, 28, 30, 33, 161, and 219 to 225, in light and dark.

## Sources

- tako's own docs and code, linked above
- Apple, Human Interface Guidelines, Settings: https://developer.apple.com/design/human-interface-guidelines/settings
