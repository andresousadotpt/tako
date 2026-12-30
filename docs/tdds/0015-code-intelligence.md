# 0015 Code intelligence

**Status:** Accepted · 2026-12-21

## Context

@andresousadotpt asked for everything an IDE gives to read and change code: find uses, declarations, and the rest. This TDD plans it on top of the editor and the language servers of [TDD 0012](0012-editor.md). **Code intelligence** is the name for these features together.

None of it uses AI or costs tokens. The answers come from a language server, or from tako's own code.

It follows these docs:

| Doc                                                        | What it decides for this build                                  |
| ---------------------------------------------------------- | --------------------------------------------------------------- |
| [Workspace › Editor](../product/workspace.md#editor)       | A small editor you can expand, for when you write code yourself |
| [TDD 0012](0012-editor.md#language-servers)                | When a server runs, text sync, saves, and changes on disk       |
| [ADR 0004](../adrs/0004-code-views.md)                     | `async-lsp`, gpui-component's editor, and the diff view         |
| [ADR 0014](../adrs/0014-trust-sandbox.md)                  | Nothing from a repo runs before you say so                      |
| [TDD 0005](0005-agents.md#worktrees)                       | Only one turn writes a worktree at a time                       |
| [TDD 0013](0013-command-palette.md#what-the-palette-lists) | The palette's groups, and `file.find`                           |
| [Learner model](../learning/model.md#the-skill-dial)       | The blank: code the Writer leaves for you to write              |
| [Learning science](../learning/science.md)                 | The generation effect: you remember what you make yourself      |
| [Speed budget](../adrs/README.md#speed-budget)             | Key press to screen in under 16 ms                              |

### Mockup screens

One mockup shows some of this: [screen 12, Editor](../../design/previews/ship-a-feature/12-editor.png). Its hover card says "used in 4 places", "F12 Go to definition", and "⇧F12 Find uses". Its status line says "No problems". [Screen 6, Palette](../../design/previews/scale/6-palette.png) shows the palette, but no symbols or text matches.

@andresousadotpt approved these on 2026-12-23. Each one is in light and dark.

| Screen                                                                                                                             | What it decides                                                                                               |
| ---------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| [140 Find uses](../../design/previews/code-intelligence/140-find-uses.png)                                                         | The list of places at the bottom of the editor                                                                |
| [141 The list of places: more states](../../design/previews/code-intelligence/141-places-states.png)                               | Definitions, implementations, too many, none, loading, a server that fails, and the hover card with its count |
| [142 The editor's menu, with every action](../../design/previews/code-intelligence/142-menu-with-every-action.png)                 | Every row, and which ones are gray when no language server runs                                               |
| [143 Symbols in the file](../../design/previews/code-intelligence/143-symbols-in-the-file.png)                                     | The names around your caret, the tree, and its filter                                                         |
| [144 Same symbol and folding](../../design/previews/code-intelligence/144-same-symbol-and-folding.png)                             | The other uses, lit in the text. The fold arrows, and a folded block                                          |
| [145 Problems list](../../design/previews/code-intelligence/145-problems-list.png)                                                 | The list, and the card that F8 opens                                                                          |
| [146 Find uses, narrow window](../../design/previews/code-intelligence/146-find-uses-narrow.png)                                   | The list at 900 px                                                                                            |
| [147 Symbols in the palette](../../design/previews/code-intelligence/147-palette-symbols.png)                                      | Symbols with ⌘T, and as a group in ⌘K                                                                         |
| [148 Text search in the palette](../../design/previews/code-intelligence/148-palette-text-search.png)                              | Results by file, the switches, the limit, a folder tako can't read, no match, and a wrong pattern             |
| [149 Completion](../../design/previews/code-intelligence/149-completion.png)                                                       | The list, the picked row, its docs, and a blank                                                               |
| [150 Signature help](../../design/previews/code-intelligence/150-signature-help.png)                                               | The card, with the parameter you type lit up                                                                  |
| [151 Quick fixes and format](../../design/previews/code-intelligence/151-quick-fixes-and-format.png)                               | The menu, and what the status line says after a change                                                        |
| [152 Rename](../../design/previews/code-intelligence/152-rename.png)                                                               | The field, and why a rename can't run                                                                         |
| [153 Edit preview](../../design/previews/code-intelligence/153-edit-preview.png)                                                   | The full window: every file with its diff, **Apply**, and **Cancel**                                          |
| [154 The edit preview: more states](../../design/previews/code-intelligence/154-edit-preview-states.png)                           | An arm at work, a changed file, a failed save, unsaved text, a renamed file, a new file, and undo             |
| [155 Narrow window: edit preview](../../design/previews/code-intelligence/155-edit-preview-narrow.png)                             | The preview at 900 px                                                                                         |
| [156 Refactorings](../../design/previews/code-intelligence/156-refactorings.png)                                                   | The menu of quick fixes, with a second heading                                                                |
| [157 Calls](../../design/previews/code-intelligence/157-calls.png)                                                                 | The tree of callers and callees                                                                               |
| [158 Inlay hints](../../design/previews/code-intelligence/158-inlay-hints.png)                                                     | Types and parameter names between your code                                                                   |
| [159 Semantic colors](../../design/previews/code-intelligence/159-semantic-colors.png)                                             | Off and on, and colors that are wrong for a moment                                                            |
| [160 The editor's menu, without Format](../../design/previews/code-intelligence/160-menu-without-format.png)                       | A repo with Prettier or Biome: the menu, ⇧⌥F, and the palette                                                 |
| [161 Settings for the editor](../../design/previews/code-intelligence/161-settings-editor.png)                                     | The group "Editor" in General                                                                                 |
| [162 Settings for the editor: more states](../../design/previews/code-intelligence/162-settings-editor-states.png)                 | The choices for completion                                                                                    |
| [201 Symbols: a server that stopped to save memory](../../design/previews/code-intelligence/201-server-stopped-to-save-memory.png) | What ⌘T says, with symbols of other servers and without                                                       |

140, 141, and 146 show the editor of step 2. From step 3 on, those screens also have the row with the names around your caret, and the column for the fold arrows. That column moves the code 18 px to the right.

**Screens 143 and 144, as built.** @andresousadotpt approved the renders on 2026-12-23. What differs, and why:

- **A folded block's arrow is on a gray box.** Screen 144 draws only the arrow. The library draws the box, and gives no way to change it.
- **The row shows `SyncQueue > add` with your caret before the last `}` of `add`.** Screen 144 draws only `SyncQueue` there, but shows the function's name after a last `}`. tako shows the name in both places.
- **More than 12 rows scroll.** The mockups draw no tree that long.

**Screen 147, as built.** What differs, and why:

- **⌘K shows up to 5 symbols.** The mockup draws 3. Every group in the palette shows up to 5 ([TDD 0013](0013-command-palette.md#search-and-rank)).
- **Symbols go by best match.** The mockup draws them by folder.
- **The Text group in ⌘K shows lines under their file,** like screen 148.

**Screens 152 to 156, as built.** @andresousadotpt decided these on 2026-12-24:

- **The second line of a red banner is gray,** like in [screen 76](../../design/previews/editor/76-limits-and-failed-save.png). Screen 154 draws it red.
- **A file with unsaved text says "Stays unsaved",** like in screens 153 and 155. Screen 154 adds "with your text".
- **After a refactoring in many files,** the status line says "Changed 2 files", with **Undo**. No screen draws it.
- **⇧⌘Z never brings back a rename in many files** that you undid. **Undo rename** is gray after a rename in one file, because ⌘Z takes that back.
- **tako refuses a rename that moves a folder,** and a change to another file if that file is a program.
- **Cancel and Apply are gray while tako writes.**
- **"TypeScript has no refactorings"** shows only when code is selected.
- **Texts that no screen draws** are approved: why a name can't be used, what tako says when a change or an undo fails, and "No rename to undo".

**Screen 157, as built.** @andresousadotpt approved this on 2026-12-25. What differs, and why:

- **A function shows its arrow until you open it.** Screen 157 draws `push` with no arrow, but tako asks for a level only when you open it. An empty level loses its arrow then. A function outside the session's folders has no arrow from the start.
- **Texts that no screen draws:** "No callees found" with "flush calls no other function.", "No function here" when there's no name at your caret, and the lines for a level that fails or is cut. See [Calls](#calls).

**Screen 158, as built.** @andresousadotpt approved this on 2026-12-25. What differs, and why:

- **rust-analyzer leaves out names that say little.** Screen 158 draws `other:` in `wait.min(other: MAX_DELAY)`. rust-analyzer sends no hint there.

**Colors and small parts, as built.** The renders of screens 140 to 160 and 201 were compared with the mockups on 2026-12-25, in light and dark. What differs, and why:

- **A note in the status line is a bit darker** than in screens 151, 152, 154, and 156. [TDD 0009](0009-theme.md) has one gray for every note there, `label`.
- **The row "10 unchanged lines" has three arrows.** Screens 153 to 155 draw two. The library draws this row, and the box behind a changed word too.
- **After a failed save, the foot still says "⌘↵ apply",** because the keys do the same as **Try again**. Screen 154 draws no foot there.

### What the language servers can do

Asked from the servers themselves on 2026-12-21: rust-analyzer 0.3.3154, and `tsc --lsp` from TypeScript 7.1.2.

| Feature                                               | rust-analyzer                   | `tsc`                                |
| ----------------------------------------------------- | ------------------------------- | ------------------------------------ |
| Definition, type definition, implementations, uses    | Yes                             | Yes                                  |
| Declaration                                           | Yes                             | **No**                               |
| Same symbol, symbols in a file, symbols in the repo   | Yes                             | Yes                                  |
| Hover, signature help, completion                     | Yes                             | Yes                                  |
| Problems, asked per file                              | Yes, for open files only        | Yes, for open files only             |
| Quick fixes                                           | Yes                             | Yes, like "Add import from './time'" |
| Refactorings, like extract and inline                 | Yes                             | **No**                               |
| Organize imports, remove unused imports               | No                              | Yes                                  |
| Rename                                                | Yes                             | Yes                                  |
| Format a file                                         | Yes, through `rustfmt`          | Yes                                  |
| Format a selection                                    | No, only with a nightly setting | Yes                                  |
| Call hierarchy, folding, inlay hints, semantic colors | Yes                             | Yes                                  |
| Type hierarchy                                        | **No**                          | **No**                               |

What we learned by running them:

- **Edits to other files have no version.** rust-analyzer sends a version for the open file only, and `tsc` for none. So a server can't tell tako that a file changed since. tako must check.
- **A rename in `tsc` depends on where you start.** On the function itself, it renames every file. On a use in another file, it only adds an alias there: `import { sleep as pause }`.
- **Completion answers are big.** With nothing typed, `tsc` sent 177 KB. rust-analyzer sent 159 KB for 315 items. Neither can go to the screen as it is.
- **rust-analyzer finds only types in a repo search,** at most 128, unless a setting asks for all names ([configuration][ra-config]). It cuts them from A to Z, not by the best match. On tako's repo, a search for "open" left out the name `open` itself.
- **`tsc` finds at most 256 names in a repo search.** Names inside functions are in it too.

### How fast they are

rust-analyzer on tako's own repo (329 files), on an M4 Pro with other builds running. `tsc` answered everything in a small sample in under 10 ms.

| Request                   | First answer | Fastest later answer | Size   |
| ------------------------- | ------------ | -------------------- | ------ |
| Ready after start         | 8 to 11 s    |                      |        |
| Uses                      | 267 ms       | 0.1 ms               |        |
| Symbols in a file         | 4 ms         | 1.3 ms               | 51 KB  |
| Symbols in the repo       | 263 ms       | 2.9 ms               |        |
| Completion                | 524 ms       | 15 ms                | 159 KB |
| Quick fixes               | 9 ms         | 1.4 ms               |        |
| Format                    | 37 ms        |                      |        |
| Inlay hints, one file     | 9 ms         | 5 ms                 | 62 KB  |
| Semantic colors, one file | 60 ms        | 8 ms                 | 62 KB  |

### What the editor library gives

Read in the source of gpui-base 1.0.0 (`src/input/editor/`) and gpui-component 1.0.0. tako now pins 1.2.0 of both (#172), and the table says what that adds. tako still uses its own parts.

| Feature                              | The library has                                                                                                                                                                                   | tako builds                                                      |
| ------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------- |
| Folding                              | All of it, from tree-sitter                                                                                                                                                                       | Shortcuts                                                        |
| Search in the file, bracket pairs    | All of it                                                                                                                                                                                         | Nothing                                                          |
| Completion                           | A list with docs. It asks on each key. No filter and no ranking of its own. Enter takes a row, and so does Tab since 1.2.0. Since 1.1.0, it also makes the extra edits of an item, like an import | The list, its keys, and, in `takod`, filter, ranking, and limits |
| Quick fixes                          | A menu, and a hook that applies the picked one                                                                                                                                                    | The edit itself                                                  |
| Hover, definition, inlay hints       | A hook for each                                                                                                                                                                                   | The data                                                         |
| Semantic colors                      | A hook. It asks for the whole file 100 ms after an edit. Until then, colors sit at the old place                                                                                                  | The map from a server's names to the theme's                     |
| Problems                             | Lines under the text                                                                                                                                                                              | The list, and stepping through it                                |
| Same symbol                          | Range decorations, to light up a span. 1.2.0 adds a hook for the uses of a name                                                                                                                   | When to ask, and the spans                                       |
| Uses, symbols, calls, search in repo | A tree, a list, and a breadcrumb part                                                                                                                                                             | The views and the data                                           |
| Signature help, rename, format       | Nothing in 1.0.0. 1.2.0 adds a hook for signature help and one for rename, and still nothing for format                                                                                           | All of it                                                        |
| An edit with many parts              | `apply_lsp_edits` makes one undo step per part, and is wrong when the parts aren't in order. 1.2.0 adds `replace_ranges`, which takes them in any order and makes one undo step                   | One replace that covers them all, so it's one undo step          |

### What other editors do

| Topic                  | VS Code                                                                        | Zed                             | JetBrains                                                         |
| ---------------------- | ------------------------------------------------------------------------------ | ------------------------------- | ----------------------------------------------------------------- |
| Preview a change       | On request, and you can leave parts out ([refactoring][vscode-refactor])       | Not checked                     | On request, with a list of conflicts ([refactoring][jb-refactor]) |
| Save the changed files | Yes, by default (`files.refactoring.autoSave`)                                 | Not checked                     | Not checked                                                       |
| Undo over many files   | One undo for all. It refuses when a file changed since ([source][vscode-undo]) | Not checked                     | One undo ([refactoring][jb-refactor])                             |
| Format on save         | Off `[AI INFERRED]`                                                            | On for Rust, off for TypeScript | Not checked                                                       |
| Inlay hints            | On                                                                             | Off                             | Not checked                                                       |
| Semantic colors        | On when the theme allows it `[AI INFERRED]`                                    | Off                             | Not checked                                                       |

## Goals

- You reach any use, definition, or symbol without leaving the editor.
- **A change to many files is safe.** You see it first, no unsaved text is lost, no arm's work is overwritten, and one undo takes it all back.
- **A key press still reaches the screen in under 16 ms** with every feature on.
- Completion helps you type names. It never writes code for you.
- Each feature is hidden when the server doesn't have it. No button does nothing.

## Non-goals

- **Being your main IDE.** No debugger, no run configurations, and no plugins. You keep your own editor for those.
- **More languages.** Rust, TypeScript, and JavaScript, as in TDD 0012. A new language is a new entry in the server list.
- **AI in completion.** The ghost prediction is the only place where an agent writes in the editor, and only after you.

## Design

```text
 app                                        takod
 ┌───────────────────────────────┐          ┌─────────────────────────────────┐
 │ caret, keys ─► requests       │ ───────► │ one request per kind and file   │
 │                               │          │   newer cancels older           │
 │ lists, cards, decorations     │ ◄─────── │ sort, filter, cap               │──► language server
 │                               │          │                                 │
 │ edit set ─► checks ─► preview │ ◄─────── │ server's edit ─► edit set       │
 │        └──► editor, file store│          │                                 │
 └──────────────┬────────────────┘          │ text search (no server)         │
                ▼                           └───────────────┬─────────────────┘
          the worktree ◄────────────────────────────────────┘ reads
```

Limits with no source, like counts and times, are first guesses `[AI INFERRED]`. The build measures them.

### The features, in order

The most useful ones that can't break anything come first. "Work" compares the features with each other: small is one view or less, medium is a new view with its data, and large also changes files or needs its own rules.

| #   | Feature                                                   | Needs a server       | Work   | What it costs you                                                      |
| --- | --------------------------------------------------------- | -------------------- | ------ | ---------------------------------------------------------------------- |
| 1   | **Places:** uses, definitions, type, implementations      | Yes                  | Medium | Nothing until you ask                                                  |
| 2   | **Symbols in the file,** same symbol, folding             | Yes, not for folding | Medium | One small request when your caret rests                                |
| 3   | **Problems list**                                         | Yes                  | Small  | Nothing more than TDD 0012                                             |
| 4   | **Symbols in the repo**                                   | Yes                  | Small  | One request per pause in the palette                                   |
| 5   | **Text search in the repo**                               | No                   | Medium | One pass over the files per search                                     |
| 6   | **Completion**                                            | Yes                  | Large  | The most requests of all: one per word, and in Rust one per letter     |
| 7   | **Signature help**                                        | Yes                  | Small  | One request per `(` and `,`                                            |
| 8   | **Edits in one file:** format, quick fixes, imports       | Yes                  | Large  | Builds the edit set, which 9 and 10 need                               |
| 9   | **Edits in many files:** rename, and fixes that reach out | Yes                  | Large  | A preview each time                                                    |
| 10  | **Refactorings,** in Rust                                 | Yes                  | Small  | Nothing until you ask                                                  |
| 11  | **Calls**                                                 | Yes                  | Medium | Nothing until you ask                                                  |
| 12  | **Inlay hints**                                           | Yes                  | Small  | Off at first. Moves your code to the side while it's on                |
| 13  | **Semantic colors**                                       | Yes                  | Small  | Off at first. About 60 KB per edit, and colors that shift for a moment |

### What stays out

These stay out for now. tako adds one when you miss it:

| Feature                                            | Why it's out                                                                  |
| -------------------------------------------------- | ----------------------------------------------------------------------------- |
| Type hierarchy                                     | Neither server has it. Implementations covers most of it                      |
| Refactorings in TypeScript                         | `tsc` has none. An arm can do them                                            |
| Snippets                                           | The library doesn't support them, and they write code for you                 |
| Peek (code of another file inside this one)        | The list of places shows the line. ⌃- brings you back                         |
| Counts above each function (code lens)             | One request per function, and it moves the code. The hover card has the count |
| Replace in the whole repo                          | The edit set can do it later. It needs its own design                         |
| Fix imports when you move a file                   | tako has no file tree to move files in                                        |
| Format while you type, and edit tag pairs together | Small help, and one more request per key                                      |
| Expand the selection by syntax                     | Both servers have it, but few people use it `[AI INFERRED]`                   |

### Keys

These are VS Code's keys on a Mac ([shortcuts][vscode-keys]), as on screen 12. Every action is also in the palette. It runs on the name at your caret.

| Key  | Action              | Key     | Action                       |
| ---- | ------------------- | ------- | ---------------------------- |
| F12  | Go to definition    | ⌃Space  | Completion                   |
| ⇧F12 | Find uses           | ⇧⌘Space | Signature help               |
| ⇧⌘O  | Symbols in the file | ⌘.      | Quick fixes and refactorings |
| ⌘T   | Symbols in the repo | F2      | Rename                       |
| ⇧⌘F  | Text search         | ⇧⌥F     | Format                       |
| ⇧⌘M  | Problems list       | F8, ⇧F8 | Next and previous problem    |
| ⌥⌘[  | Fold                | ⌥⌘]     | Unfold                       |

**The editor's menu** has every action except fold and unfold, in one list ([screen 142](../../design/previews/code-intelligence/142-menu-with-every-action.png)). A row comes with the step that builds its action. **Go to declaration** shows only in a Rust file, under **Go to definition**. A row that needs a language server is gray when none runs. In a TypeScript file, a repo with Prettier or Biome has no **Format** row ([screen 160](../../design/previews/code-intelligence/160-menu-without-format.png)). Calls, **Go to type definition**, **Go to implementations**, and **Go to declaration** have no key: they're in the menu and the palette.

**Fold and unfold move on some keyboards,** because `[` and `]` can't be typed there with ⌥⌘. tako follows macOS, as Zed does: ⌥⌘Ç and ⌥⌘~ on a Portuguese keyboard, ⌥⌘Ö and ⌥⌘Ä on a German one, and ⌥⌘^ and ⌥⌘$ on a French one. The palette shows the keys of your keyboard. When you switch to another one, the keys follow. @andresousadotpt decided this on 2026-12-30.

⌘T finds symbols while the editor or an open palette has the focus. Elsewhere in a session, it's [Open in terminal](0016-terminal.md#where-terminals-live).

macOS uses ⌃Space to switch the keyboard language when you have several ([Zed's docs][zed-completions]). The menu and the palette still work then.

### Read code

- **List of places.** One list serves uses, definitions, type definitions, implementations, and, for Rust, declarations. Rows go by file, each with its line of code. One answer opens at once. At most 500 show, with the full count. "Used in 4 places" on the hover card comes from the same request, sent after the card shows.
- **While the list waits.** It shows after 200 ms, so a fast answer never makes it flash. If you type, tako drops the request. If you move the caret or open another file, the answer fills the list, but tako opens nothing on its own.
- **After ↵,** the text gets the focus, and the name you opened is lit until you type, open another place, or close the list.
- **Where lists show.** The list of places, the problems list, and Calls share one place at the bottom of the editor, one at a time. ↵ opens a row, and the list stays open. × or Esc closes it.
- **Symbols in the file** is the tree of names, with a word for each kind, like "method". The names around your caret show in a row under the file's path. A click on that row opens the tree there. See [Symbols in the file](#symbols-in-the-file).
- **Same symbol.** When your caret rests for 150 ms, the other uses in the file get a `nav_highlight` background. Ice blue stays for the selection and for matches. The contrast check of the syntax themes ([TDD 0012](0012-editor.md#syntax-themes)) has `nav_highlight` too. tako asks only when your caret is on a name: `tsc` also answers on a keyword. One use alone lights nothing.
- **Folding** is the library's, from tree-sitter, in every language with highlighting. In a file with highlighting off, the arrows and their column are gone. A folded block shows how many lines it hides, like "4 lines". Folding moves your caret to the end of the block's first line when it would be hidden. A place that opens in a folded block unfolds it.
- **Problems list.** All problems of the files you have open in this session. Where `cargo check` runs ([TDD 0012](0012-editor.md#what-tako-sends)), the list has the whole repo's Rust problems. F8 goes to the next one, also in another file. See [Problems list](#problems-list).
- **Symbols in the repo** is a group in the palette, from the servers that run now. ⌘T opens the palette with only this group. See [Symbols in the repo](#symbols-in-the-repo).
- **Calls** shows who calls a function, or what it calls, with a switch between callers and callees. Each level loads when you open it. See [Calls](#calls).
- **Inlay hints** show types and parameter names, in gray text. A switch in the editor's menu turns them on. See [Inlay hints](#inlay-hints).
- **Semantic colors** let the server say that a name is a type, a constant, or a function. They use the same six colors as the syntax theme. tree-sitter's colors come first, so code never waits for them. @andresousadotpt decided on 2026-12-25 that they ship, off at first. See [Semantic colors](#semantic-colors).

### Symbols in the file

The row and the tree show in Rust, TypeScript, and JavaScript files with highlighting on. Other files don't have them.

**When tako asks.** Once when the server is ready, and then each time your caret rests for 150 ms after an edit. Until the new names come, the row keeps the old ones. A request never starts a server that is off. It does start one that stopped to save memory, like every use of it ([TDD 0012](0012-editor.md#language-servers)). @andresousadotpt agreed to that on 2026-12-23.

**What the tree leaves out.** `tsc` sends more than you need. `takod` drops local variables, parameters, and callbacks with no name, unless a named symbol is inside. It also uses the words of the language: an interface in Rust is a "trait". Nobody has tested rust-analyzer's symbols yet.

**The limits, in `takod`:** 2,000 symbols, 16 levels, and 200 characters in a name. Over 2,000, the innermost level goes first. For the same symbol, it sends the 1,000 uses nearest to your caret. A place that isn't in the file is dropped. So is a use with another text than the name at your caret.

**Without a server,** tako lists the names itself, with tree-sitter:

- **The list is flat,** and the row shows only the innermost name. The tree replaces it when the server answers.
- **tako has its own queries,** in `symbols/tags/`. The `tags.scm` files of the grammars don't fit: Rust's calls a struct a "class" and leaves out constants, and TypeScript's leaves out classes and functions.
- **Fields and properties stay out.** In a flat list, you can't tell whose they are.
- **"The tree shows when rust-analyzer has read the repo."** shows under the list only while the server starts.

**With no names in the file,** the tree says "No symbols in this file". "It only passes on names from other files." shows only when every line passes on names, like `export * from './sync'`.

### Problems list

**Which files.** Both servers give problems for open files only, so the head says "3 in open files". Where `cargo check` runs, it says "4 in the repo", and the list has files you didn't open. When you close a file, its problems leave the list, except where `cargo check` runs.

**The order** is by path, then by place in the file. Each problem shows the first line of its message, and its code: `ts(2339)` in TypeScript, `E0382` in Rust.

**F8** goes to the first problem at or after your caret, then to the one after it. After the last one, it starts again at the first. ⇧F8 goes the other way. ↵ or a click on a row goes to that problem.

- **The card** under the text has the whole message and the code. It goes above the line in the lower half of the window. It closes when you type, move your caret, or press Esc. **Quick fixes** (⌘.) and **Next problem** (F8) are on it.
- **The status line** says "Problem 2 of 3" until your caret moves. Else it counts every problem in the list. A click on it opens the list.

**With no problems,** the list says why:

| When                      | What it says                                                                                                    |
| ------------------------- | --------------------------------------------------------------------------------------------------------------- |
| TypeScript                | "No problems in open files. TypeScript checks only the files you have open."                                    |
| Rust, no `cargo check`    | "No problems in open files. cargo check is off for this repo, so most Rust errors don't show.", with **Change** |
| Rust, with `cargo check`  | "No problems in the repo. cargo check runs on each save."                                                       |
| The server reads the repo | "rust-analyzer is reading the repo… Problems show here when it's done."                                         |
| The server is off         | The words and the button of the status line, like "rust-analyzer is off until you choose" and **Choose**        |
| No server for this file   | "No language server is running"                                                                                 |

**The limits, in `takod`:** 1,000 problems per file, errors first. For the files you didn't open, 5,000 in all per server.

Nobody has tested the whole repo's problems with the real rust-analyzer yet.

### Calls

**Calls** opens on the callers of the function at your caret. It's in the editor's menu and in the palette.

- **A row** has the function's name, its repo, its path, and its line. It's the line of the function, not of the call. The functions in the session's folders come first. A function outside the session's folders shows only the name of its file.
- **The keys:** ↑ and ↓ move. → opens a level, then goes into it. ← closes a level, then goes to the function above. ↵ or a click opens the function. A click on the arrow opens or closes its level.
- **One request per level,** when you open it. A level you close keeps its rows, and asks nothing when you open it again. The switch asks again for the first level.
- **You can type while the list is open.** The switch and the levels still work, as long as each function's name is at the same place in its file. If not, the level says "The code changed. Open Calls again."
- **The top level of a file** isn't a function. `tsc` shows such a call as the file, and ↵ opens the call itself. rust-analyzer leaves it out.
- **`tsc` finds only functions.** On a parameter, a variable, or a property, the card says "tries isn't a function".

**The limits, in `takod`:** 500 functions in a level, with the full count, and 200 characters in a name. It keeps the last 5,000 functions it sent, so a list can go deeper. For a name with several definitions, it asks about the first 10. It leaves out a function that isn't in a file.

### Inlay hints

**Inlay hints** are gray text between your code: the type of a name, and the name of a parameter. They're off until you turn on the switch in the editor's menu, **Inlay hints** in the palette, or the [setting](#data). The menu stays open after a click on the switch.

- **Hints aren't text.** They're never in what you copy or save, or in what tako sends to a server. A place in the file never counts them.
- **Only the lines on your screen** get hints. tako asks when you open a file or come back to it. It also asks 100 ms after you stop typing or scrolling. While the setting is off, it asks nothing.
- **A server can say that its hints changed.** `takod` tells the app only after the app asked for some, and tako asks again. rust-analyzer says it after every edit. So tako ignores it while your last edit waits for its own hints.
- **Old hints stay** until new ones come: when the server doesn't answer, answers for an older text, or starts again. Hints never start a server that stopped.
- **`tsc` needs a setting** to send hints, and `takod` sends it. rust-analyzer needs none.
- **Only types and names of parameters.** `takod` leaves out other kinds, like the name of a function after its last `}`. @andresousadotpt decided this on 2026-12-25.

**The limits, in `takod`:** 1,000 lines in a request, 2,000 hints in an answer, and 100 characters in a hint. A line break in a hint becomes a space.

### Semantic colors

**Semantic colors** come from the language server. It knows which names are types, constants, and functions, also where tree-sitter can't tell. They're off until you set `semantic_colors: on` in `settings.yaml` ([screen 159](../../design/previews/code-intelligence/159-semantic-colors.png)).

- **They go on top of tree-sitter's colors,** and use the same six. Types, constants, and functions get the theme's `type`, `number`, and `function`.
- **For about 0.1 seconds after you type,** the colors on that line can be a few letters off. Then the new ones come.
- **When to ask** is the same as for [inlay hints](#inlay-hints), for the lines on your screen and one screen above and below. A server can also say that its colors changed.
- **A constant** is what the server calls one, like a `const` in Rust or a value of an `enum`. `tsc` says that every `const` is read-only, so in TypeScript only a name in capitals counts, like `MAX_DELAY`.
- **`Math` and `JSON`** are variables for `tsc`. tako shows them as types, because they come with the language and start with a capital.

**The limits, in `takod`:** 1,000 lines in a request, and 10,000 names in an answer.

### Go to definition, or find uses

**Cmd+click and F12 do what fits the place you're at.** @andresousadotpt decided this on 2026-12-23.

| You're on             | What happens                   |
| --------------------- | ------------------------------ |
| A use of a name       | tako goes to its definition    |
| The definition itself | tako finds its uses, like ⇧F12 |

On the definition, one use opens at once. Several show in the [list of places](../../design/previews/code-intelligence/140-find-uses.png), without the definition. With none, the list says "No uses found".

**The hover card on the definition** shows only **Find uses**, since F12 finds the uses there. @andresousadotpt decided this on 2026-12-23.

VS Code and Zed do the same by default. VS Code finds the uses when the definition is the place you're at ([source][vscode-alternative]). Zed finds them when there is no definition to go to ([settings][zed-settings]).

**How tako knows.** tako asks for the definition, and compares each answer with the name you asked from. If one contains that name, you're on the definition.

**When a server gives no answer there,** tako finds the uses too, and Cmd+hover underlines a name that has some. With no definition and no uses, the status line says "No definition found".

**What the servers answer on a definition.** Asked from `tsc` 7.1.2 on 2026-12-23:

| You ask on                          | `tsc` answers            |
| ----------------------------------- | ------------------------ |
| A definition                        | Its own place            |
| A name with two definitions, on one | Both places, its own too |
| A blank space                       | Nothing                  |

With rust-analyzer 1.96.0, `make test-mac` passed on 2026-12-24: it finds a definition from a use, and the uses from a definition. What it answers on a definition isn't written down yet. tako handles both answers: the definition's own place, and nothing.

**Uses without the definition.** When `tsc` leaves out the definition, it also leaves out the imports. So `takod` asks for the definition first, then for the uses with the definition in them, and takes it out itself. With no definition, it asks the server to leave it out.

### Symbols in the repo

`takod` asks the language servers of the session for names, and ranks them like file names. It asks only the servers that run now, and never starts one.

- **⌘T** opens the palette with only this group, and so does the action **Symbols in the repo**. In an open palette, ⌘T keeps your text.
- **In a [plain folder](0017-no-repo.md),** the name is **Symbols in the folder.** The editor's menu goes by the file it shows. The palette goes by the session on screen, and says "folder" only when none of its folders has a repo.
- **Where it looks:** in the session on screen, or in the newest one. It asks one server for each repo and language: the one of your folder, or of the newest arm's worktree when only that one runs.
- **A row** has the name, a word for its kind, the repo, and the path in the repo. Enter opens the file at the name.
- **It asks when you stop typing** for 150 ms. The last symbols stay until the new ones come. When a server is ready or stops, tako asks again.
- **Enter waits** for the symbols of what you typed last, like [Text search](#text-search).
- **At most 50 names,** best first, with no total. Names outside the repo are left out.
- **rust-analyzer** gets a setting to send all names, not only types, and up to 10,000 of them. It leaves out fields and names inside functions. It calls a method "function".

**⌘K** shows the first 5 symbols in the **Symbols** group, after the files and before the text. With more, "⌘T shows more" is next to the heading. An error shows only with ⌘T.

A search doesn't count as a use of the server. So a server you don't use still stops after a while ([TDD 0012](0012-editor.md#language-servers)).

### Text search

`takod` searches the session's folders for a text or a pattern, with the search library of `ripgrep` (`grep-searcher` and `grep-regex`) and the `ignore` crate that `file.find` also uses. It reads the files on disk. The app searches the texts with unsaved changes itself, and `takod` skips those files.

- **⇧⌘F** opens it from anywhere in tako, and so does the action **Text search** in the palette. In an open palette, ⇧⌘F keeps your text.
- **Where it looks:** in the folders of the session on screen, or of the newest session. An arm's own worktree isn't searched, as with `file.find`.
- **Results go by file,** like the list of places: the session's first folder first, then A to Z. One row is one line, with every match in it lit. Enter opens the file at the first match.
- **Match case**, **Whole word**, and **Pattern** are switches under the search field, with VS Code's keys: ⌥⌘C, ⌥⌘W, and ⌥⌘R. They start off each time. A wrong pattern says what's wrong and where, and no search starts.
- **Results come while it searches,** and new ones never move the rows above them. A new search cancels the old one, and so does closing the palette. It stops at 1,000 lines.
- **Enter waits** for the first result of what you typed last. So a fast Enter never opens a result of the text before, unless you picked that row yourself.
- **It skips** what git ignores, `.git` itself, binary files, and files over 20 MB. It does look in hidden files, like the ones in `.github/`, which `file.find` leaves out. @andresousadotpt decided this on 2026-12-24. It follows no link, so it stays in the folder. It leaves out a file whose name isn't UTF-8.
- **It works in every repo and language,** trusted or not: it only reads.

**⌘K** shows the first 5 lines in the **Text** group, after the symbols. Case doesn't count there. With more lines, "⇧⌘F shows more" is next to the heading.

**Your unsaved text** shows with "with your unsaved text" next to the file. `takod` still names that file when it reaches it, and the app puts its own lines there. So the file keeps its place, and an ignored file stays out. A file that's deleted on disk isn't found.

**The panel of ⌥ Space** does the same. With tako's window closed, the app has no unsaved texts. Enter opens tako's window at the match.

The index of `code.search` isn't used here. It finds words, and a search in an editor must find every exact match.

### Completion

**Completion gives you names that exist. It never gives you a line.** It comes from the language server, not from an agent. So it saves typing and looking up, while the thinking stays yours.

**It works like in today's IDEs.** @andresousadotpt decided this on 2026-12-23. VS Code and Zed take a row with Tab or Enter, and open the list as you type or with ⌃Space ([VS Code][vscode-intellisense], [Zed][zed-languages]).

1. It opens from the first letter of a word, after `.` or `::`, or when you press ⌃Space. Typing inside a word or in a number opens nothing.
2. `takod` asks the server once per word. While you go on typing that word, `takod` filters the same answer. It asks again when the server says the answer isn't complete. rust-analyzer always says that, so in Rust each key asks.
3. `takod` ranks by how well the letters match, then by the server's own order. It sends at most 50 rows. While the next answer is on its way, the app keeps the rows that still match.
4. Enter or Tab takes a row. Esc closes the list, and typing opens it again only in the next word. With no list open, Tab does what it did before. When the only name is the one you typed, the list closes, so Enter makes a new line.
5. With no names, nothing opens while you type. After ⌃Space, a small card says "No names found". It also says when the server still reads the repo, when none runs, and when it didn't answer.
6. The docs of the rows come in a second request, after the list shows. `tsc` sends the types only then, so in TypeScript they show a moment later.

**tako draws the list itself,** so it looks like [screen 149](../../design/previews/code-intelligence/149-completion.png). @andresousadotpt approved this on 2026-12-24. The library's own list never opens.

How it works where the screen shows nothing. @andresousadotpt saw the renders and approved these states on 2026-12-24: more than 9 rows, the list above your line, the list near the right edge, the darker row under the pointer, and docs with links and code.

- **The list is 320 px wide,** and its names start under the word you type. With no room at the right, it moves to the left. Only a window under 336 px makes it narrower.
- **It goes above your line** when it doesn't fit below, and there's more room above.
- **It shows up to 9 rows.** With more, it scrolls. With less room, it shows fewer.
- **The docs of the picked row** are beside the list when both fit in the window. When they don't, one line of docs is under the list, or over it when the list is above your line.
- **The docs are Markdown,** drawn like the hover card: links, code, and bold text. Only `https` links open. A name in brackets that links nowhere, like ``[`Timer`]`` in Rust docs, loses its brackets. The one line shows the first part of the docs, with no marks. `takod` sends at most 2,000 characters for each row, and cuts longer docs after a whole paragraph.
- **A click** takes a row. A click outside closes the list.
- **When you scroll your line away,** the list hides, and the keys go to the text.
- **VoiceOver** says the picked name when the list opens, and the next one after ↓ or ↑. The focus stays in the text.

**What it leaves out:** whole lines, code snippets, and filled-in arguments.

**Names you must import first** are in the list too. The row says where the name comes from, and taking it adds the import, like in an IDE. The import comes with the docs of the row. When you take a name before they're here, the name goes in at once, and the import follows when it comes. It doesn't follow if you changed the text before the name.

**Next to tako's learning ideas:**

| Where                                                              | Completion                                                                                                                                                                                |
| ------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Code you write yourself                                            | Opens as you type                                                                                                                                                                         |
| A [blank](../learning/model.md#the-skill-dial) the Writer left you | Opens only with ⌃Space. The status line says "Your blank · ⌃Space shows names". You try to recall the name first, which is what makes you remember it ([science](../learning/science.md)) |
| With the ghost prediction                                          | Never both. Completion works on the word you type. The ghost prediction shows after you leave the line                                                                                    |

### Signature help

**It shows the parameters of the function you call,** and the first paragraph of its docs. It stays on in a blank: it tells you what a function needs, not what to write.

- **The docs are plain gray text,** at most 300 characters. The app takes out the marks of links, code, and bold text.
- **It opens** after you type `(` or `,`, or when you press ⇧⌘Space.
- **It asks again** when you type `,`, or when your caret moves to another parameter or call. The app finds the call around your caret in the last 5,000 characters.
- **It closes** with Esc, and when you leave the call.
- **The card is above your line,** so the completion list can be below it. It goes below when there's no room above. If the list is there, the card waits until the list closes.
- **A long signature** has one parameter per line.
- **Outside a call,** only ⇧⌘Space says "No function call here".

### Edits from the server

**What you see:**

- **Quick fixes and refactorings** share one menu at your caret, under two headings.
- **Rename** opens a field over the name. If the name can't change, the reason shows under it.
- **Extract into variable** opens the same field on the new name. ↵ renames it, and Esc keeps it.
- **The status line** says what an action did, like "Formatted 4 lines · ⌘Z undoes it" or "Renamed in 5 places · ⌘Z undoes it". After a rename in many files, it says "Renamed in 3 files", with **Undo rename**. After a refactoring in many files, it says "Changed 2 files", with **Undo**.

Rename, quick fixes, refactorings, organize imports, and format all work the same way. The server sends edits, `takod` turns them into an **edit set**, and the app checks and applies it.

An **edit set** is one change that can touch many files. It holds, per file, the path, the state it was made for, and the edits.

**How it's made for one file,** in `takod`:

1. It asks the server about the open text, and notes its version.
2. It refuses the whole set if a path is outside this worktree, if the set changes another file, or if two edits overlap.
3. If the text changed since point 1, it answers `changed`. For **Format** and **Rename**, the app asks again, once.

**How it's made for many files,** in `takod`:

1. It notes the time, and the version of each open text.
2. It asks the server. For a rename in `tsc`, it goes to the definition first, so every file gets the new name.
3. It reads and hashes each file on disk that the set changes.
4. It checks every path in the set, and refuses the whole set if one check fails. See the table below.
5. For a rename, each text it replaces must be the old name. This catches a server that read an old file.
6. If a file changed since point 1, it waits 300 ms and starts again, once. The server needs that time to read the new file.

`takod` refuses a set with one of these:

| What                                                           | Why                                                                    |
| -------------------------------------------------------------- | ---------------------------------------------------------------------- |
| A path outside this worktree, or a link that leaves it         | The change belongs to this worktree                                    |
| `.git`, a repo inside this one, or the worktree of an arm      | They have their own history, or belong to an arm                       |
| A file that git ignores. Also when git doesn't answer          | You couldn't see the change in **Changes**                             |
| A [program file](0012-editor.md#program-files)                 | It can start a program. You change one by hand                         |
| A file that isn't UTF-8 text, or is over 1 MB                  | The editor can't open it either                                        |
| A delete, a renamed folder, or a new file over an existing one | tako never removes your work. A renamed folder can move too many files |
| Two edits that overlap, or more than 1,000 files               | The change isn't clear, or it's too big to look at                     |

The file you're in can be one that git ignores, or a program file: you opened it yourself.

A set can also create or rename a file, like when you rename a Rust module. tako never runs a command that a server sends, so a fix that needs one isn't in the menu.

**How it's applied, in the app:**

| The set changes         | What happens                                                                                                                                                                                                            |
| ----------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Only the file you're in | It applies at once. One undo step. Your caret stays on its word                                                                                                                                                         |
| Any other file          | You see the [edit preview](../../design/previews/code-intelligence/153-edit-preview.png) first, with **Apply** (⌘↵) and **Cancel**. It takes the editor's place. No part can be left out: half a rename breaks the code |

**The edit preview** belongs to the file you asked from. It stays when you go to another session and come back. It closes when you open another file there. While tako makes a set again, it says "Making the preview…".

**Apply** checks every file again before it writes any, and checks each one once more right before its own write. If one changed, tako makes a new set and a new preview. The preview then says "net.ts changed. Look again."

| The file                | What happens to it                                                                                                               |
| ----------------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| Open, with unsaved text | The edit goes into your text, and the file **stays unsaved**. Nothing you typed reaches the disk without ⌘S. The preview says so |
| Open, saved             | The edit goes into the text, and tako saves it                                                                                   |
| Not open                | tako writes it, with the same checks as ⌘S ([TDD 0012](0012-editor.md#save))                                                     |

A server only knows the unsaved text of files in its own language. If a set touches another file with unsaved text, like `Cargo.toml`, tako asks you to save that file first.

If a write fails in the middle, tako puts the written files back and says which one failed. That file then shows first in the preview, with **Try again** and **Ask an agent**.

**Files an arm is writing.** While an arm is in a turn in this worktree, a set that touches more than the file you're in can't be applied. The preview says "Writer is working here", with **Show it when it's done** and **Cancel**. When the turn ends, tako makes the set again, since the code changed, and shows you the new preview. An arm in another worktree doesn't matter: its files are its own.

**Undo.** ⌘Z right after, or **Undo rename** in the editor's menu, takes back the whole set in every file. It works only while every file still has the text the set left. If one changed, tako undoes nothing and names that file. The old texts stay in memory until you quit. In one file, ⌘Z works like any other undo.

⌘Z takes back the whole set only when your text is the one the set left. If you typed since, ⌘Z first takes back what you typed. After the whole set is back, ⌘Z and ⇧⌘Z step over it: they never leave you with half a rename. So ⇧⌘Z can't bring a rename back. Press F2 again.

**Quick fixes** (⌘.) asks for the fixes at your caret, or in what you selected. tako shows at most 50. With none, a small card says "No quick fixes here". If you selected code in a TypeScript file, it adds "TypeScript has no refactorings. An arm can do them." When a fix can't apply, a card says "tako didn't apply this fix" and why.

**Organize imports** is only for TypeScript: rust-analyzer can't do it. A Rust file has no such row. With nothing to change, the status line says "Already organized" for 3 seconds. When it can't, it says "tako can't organize the imports" and why.

**Format** runs only when you ask, not on save. A save writes what you see, and format is one key when you want it. After 1 second, the status line says "Formatting…" until it's done.

- **Rust** uses `rustfmt`, with the repo's `rustfmt.toml`. Before each format, `takod` checks for a `rust-analyzer.toml`, which can swap `rustfmt` for any program ([TDD 0012](0012-editor.md#language-servers-today)). If you didn't accept it, Format starts no program. rust-analyzer doesn't say why it can't format, so `takod` looks for the first syntax error: "tako can't format retry.rs: expected “;” on line 15".
- **TypeScript** uses the formatter of `tsc`, with the indent of the file. It doesn't read the config of Prettier or Biome `[AI INFERRED]`. So in a repo with such a config, tako hides **Format** in the menu: it would change the code to another style. ⇧⌥F changes nothing there. The status line says "This repo uses Prettier. Format in the terminal.", with **New terminal here**. In the palette, **Format** is gray, with "This repo uses Prettier" ([screen 160](../../design/previews/code-intelligence/160-menu-without-format.png)). A Rust file in that repo keeps **Format**. Prettier and Biome come from the repo, so running one runs the repo's code. You format in the terminal. Later, tako can run the repo's formatter where you allowed the repo's own code.

### Parts

**In the app,** in `crates/app/src/editor/`:

| Part           | File                                                                   | Job                                                                                                                                            |
| -------------- | ---------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| Go to          | `language_server/go_to.rs`                                             | Cmd+click, F12, and the menu: what to ask, and what to do with the answer                                                                      |
| Lookups        | `language_server/lookup.rs`                                            | One request per kind, kept until you type                                                                                                      |
| List of places | `language_server/place_list.rs`, `place_rows.rs`, `place_list_view.rs` | What the list shows and its keys, its rows by file, and how it's drawn                                                                         |
| Symbols        | `symbols/`                                                             | The names in the file: when to ask, the row, the tree with its filter, and the list from tree-sitter                                           |
| Same symbol    | `language_server/same_symbol.rs`                                       | Light the other uses of the name at your caret                                                                                                 |
| Folding        | `folding.rs`                                                           | Fold, unfold, where the arrows go, and the count of hidden lines                                                                               |
| Problems list  | `language_server/problems/`                                            | What tako knows about each file, the rows, the step to the next one, the list, and the card                                                    |
| Calls          | `language_server/calls/`                                               | The tree of callers and callees: what to ask and when, its rows, and how it's drawn                                                            |
| Line details   | `language_server/line_details/`                                        | Inlay hints and semantic colors: when to ask, for which lines, and the settings                                                                |
| What you asked | `language_server/asked.rs`                                             | The name and the text you asked from, and whether that's still where you are. The list of places and Calls use it                              |
| Completion     | `language_server/completion/`                                          | When the list opens, its rows and docs, where it goes, its keys, and the setting                                                               |
| Signature help | `language_server/signature/`                                           | The call around your caret, the lines of the card, and where it goes                                                                           |
| Reasons        | `language_server/reason.rs`                                            | The small card with why there's nothing to show                                                                                                |
| Edits          | `language_server/edits/`                                               | Ask for an edit set and apply it: the field for a new name, the menu of fixes, format, organize imports, undo, and the note in the status line |
| Edit sets      | `edit_sets.rs`, `edit_sets/`                                           | Turn the edits of one file into one change, and say where your caret goes. Read each file of a set, write them all, or put them back           |
| Whole files    | `file_store/whole_files.rs`                                            | Check a file on disk, and make, move, or remove one                                                                                            |
| Keep the place | `keep_place.rs`                                                        | Change the text, and keep your caret and your scroll                                                                                           |
| Formatter      | `formatter.rs`                                                         | Find a Prettier or Biome config in the repo                                                                                                    |
| Edit preview   | `language_server/edits/preview/`                                       | The files and their diffs, on the `Diff` view of [TDD 0011](0011-git.md)                                                                       |

In `crates/app/src/palette/`, for the two groups that have their own key:

| Part         | File                                                    | Job                                                             |
| ------------ | ------------------------------------------------------- | --------------------------------------------------------------- |
| One group    | `view/one_group.rs`                                     | Show only the symbols or only the text, and keep what you typed |
| Repo symbols | `symbol_search.rs`, `symbol_rows.rs`, `view/symbols.rs` | When to ask, the rows, and what shows when there are none       |
| Text search  | `text_search.rs`, `text_rows.rs`, `view/text.rs`        | The same for text, with your unsaved text and the switches      |

**In `takod`:**

| Part            | Where                                 | Job                                                                                        |
| --------------- | ------------------------------------- | ------------------------------------------------------------------------------------------ |
| Found places    | `language_servers/found_places.rs`    | Group, sort, and cap the places, and read the line of each one                             |
| Same symbol     | `language_servers/same_symbol.rs`     | Check the uses, and keep the ones nearest to your caret. Pure                              |
| Symbols         | `language_servers/symbols.rs`         | Turn a server's symbols into tako's tree, and cap it. Pure                                 |
| Session servers | `language_servers/session_servers.rs` | Pick one server for each repo and language of a session. Pure                              |
| Symbol search   | `language_servers/symbol_search.rs`   | Ask those servers at once. One search per connection: a newer one cancels it               |
| Repo symbols    | `language_servers/repo_symbols.rs`    | Rank and cap the names, and read the line of each one                                      |
| Closed files    | `language_servers/closed_files.rs`    | Read the problems of files you didn't open, and cap them                                   |
| Requests        | `language_servers/requests.rs`        | One request per kind and file. Cancel the older one                                        |
| Calls           | `language_servers/calls.rs`           | Ask for one level, cap it, and keep each function for the next level                       |
| Inlay hints     | `language_servers/hints.rs`           | Keep types and names of parameters in the lines you see, and cap them                      |
| Semantic colors | `language_servers/colors.rs`          | Pick the types, constants, and functions from what a server says, and cap them             |
| Features        | `language_servers/features.rs`        | What each server can do, from its answer at start                                          |
| Completion      | `language_servers/completion/`        | Read a server's names, filter, rank, and cap them, keep the last answer, and read the docs |
| Signature       | `language_servers/signature.rs`       | Turn a server's signature into tako's. Pure                                                |
| Edit sets       | `language_servers/edit_sets.rs`       | Turn a server's edit into an edit set, and check it                                        |
| Making edits    | `language_servers/making_edits.rs`    | Ask the server for a fix, a format, or sorted imports                                      |
| Fixes           | `language_servers/fixes.rs`           | Keep the last fixes of each file, without those that need a command or another file        |
| Format          | `language_servers/format.rs`          | What to ask for, and the first syntax error. Pure                                          |
| Text search     | `files/text_search.rs`                | Search the files, next to `file.find`                                                      |
| Its calls       | `text_search_methods.rs`              | One search per connection. Cancel the older one                                            |

### Data

Nothing new on disk, except settings in `~/.tako/settings.yaml`:

```yaml
completion: as_you_type
inlay_hints: off
semantic_colors: off
```

`completion` is `as_you_type`, `on_request` (only ⌃Space), or `off`. With `off`, ⌃Space does nothing, and Completion is gray in the menu and the palette. The setting doesn't change signature help. `inlay_hints` and `semantic_colors` are `on` or `off`. The switch for hints writes `true` or `false`, which mean the same. In [Settings](../product/settings.md#general), the values of `completion` are "As you type", "Only with ⌃Space", and "Off" ([screen 162](../../design/previews/code-intelligence/162-settings-editor-states.png)). All three settings are in General, in the group "Editor". The one for semantic colors ships only if you keep the feature after step 14.

### Interfaces

A place in the text is a line and a byte column, as in TDD 0012. Every request about a file has its `path` and `version`, and an answer for an old version is dropped. `PROTOCOL` goes up in each step that adds a message.

| Method                            | Params besides `path` and `version`                                                                                                       | Result                                                                                                                                                                  |
| --------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `language_server.places`          | `at`, and new values for `kind`: `uses`, `declaration`, `type_definition`, and `implementation`                                           | `places`: each a `path`, an `at`, the line's `text`, and the `name` in it. And `total`                                                                                  |
| `language_server.same_symbol`     | `at`                                                                                                                                      | `spans`                                                                                                                                                                 |
| `language_server.symbols`         |                                                                                                                                           | A tree: `name`, `kind`, `span`, `at`: the place of the name, and `children`                                                                                             |
| `language_server.find_symbols`    | `session` and `query`, with no `path`                                                                                                     | At most 50 `symbols`: `name`, `kind`, `path`, and `at`. And `servers`                                                                                                   |
| `language_server.calls`           | `of`: `at` with a place, or `call` with an ID, and `direction`: `callers` or `callees`                                                    | `function`: the ID of the function you asked about, or `null` when it isn't one. At most 500 `calls`: `id`, `name`, `path`, and `at`, the span of the name. And `total` |
| `language_server.complete`        | `at`, `asked`: `typing` or `key`                                                                                                          | At most 50 `rows`: `label`, `detail`, `span`, `text`, and `needs_import`                                                                                                |
| `language_server.completion_docs` |                                                                                                                                           | `rows`, one for each row of the last list: `detail`, `code`, `docs` in Markdown, and the edits of its `import`                                                          |
| `language_server.signature`       | `at`                                                                                                                                      | `signature`: its `label`, the `parameters`, the `active` one, and `docs`: the first paragraph of the function's docs, in Markdown. Or `null`                            |
| `language_server.hints`           | `lines`: the `first` and the `last`, at most 1,000                                                                                        | At most 2,000 `hints`: `at`, `text`, and `kind`: `type` or `parameter_name`                                                                                             |
| `language_server.colors`          | `lines`: the `first` and the `last`, at most 1,000                                                                                        | At most 10,000 `names`: `span`, and `kind`: `type`, `constant`, or `function`                                                                                           |
| `language_server.fixes`           | `span`                                                                                                                                    | At most 50 `fixes`: `id`, `title`, and `kind`: `quick_fix` or `refactoring`                                                                                             |
| `language_server.can_rename`      | `at`                                                                                                                                      | `name`: the span of the name at `at`. Or an error that says why it can't change                                                                                         |
| `language_server.make_edits`      | `action`: `rename` with `at` and `name`, `fix` with `id`, `format` with `indent`: `tabs`, or `spaces` with a count, or `organize_imports` | An edit set                                                                                                                                                             |
| `file.search_text`                | `session`, `query`, `skip`: paths, `limit`, and true or false for `case`, `word`, and `pattern`. No `path`                                | `search`: an ID                                                                                                                                                         |

| Notification                     | What it carries                                                   |
| -------------------------------- | ----------------------------------------------------------------- |
| `file.text_found`                | `search`, `files`, `searching`, `failed`, `cut_short`, and `done` |
| `language_server.hints_changed`  | `worktree` and `language`                                         |
| `language_server.colors_changed` | `worktree` and `language`                                         |

**`file.search_text`** gives one connection one search. The ID is new for each search, and only that connection gets its `file.text_found`. `limit` is the most lines: 1,000 at most, and by default. An empty `query` only cancels the search that runs. A wrong pattern gives `-32602`, with what's wrong and where. An unknown session gives `-32004`.

**`file.text_found`** comes with the first result, then at most every 50 ms:

- **`files`** has what's new since the last one: `folder`, `path` in that folder, `repo` or `null`, and `matches`. A match is one line: `at`, `text`, and `spans`. `at` is the first match in the file. `spans` are the matches in `text`, as a start and an end in bytes. A file from `skip` has no `matches`.
- **`searching`** lists the folders that aren't done.
- **`failed`** lists new folders `takod` couldn't read, each with a `folder` and a `reason`.
- **`cut_short`** says there are more lines than `limit`. **`done`** says it's the last one.

**`language_server.find_symbols`** asks the servers of a session. `servers` lists the one for each repo and language, also one that doesn't run: `server`, `folder` and `repo` of your folder, and `no_answer`, when it ran but didn't answer in 10 seconds. An empty `query` asks no server, and only gives `servers`. A newer search on the same connection ends the older one with an error. An unknown session gives `-32004`.

**The `id` of a call** works while the name of its function is at the same place in its file. After that, or after the server stops, it gives `-32004`. `at` is empty for a call at the top level of a file, and starts at the call.

**The `id` of a fix** works only for the text it was found in. After an edit, it gives `changed`.

An edit set is `files` and `new_name`:

- **Each file** has a `path`, a `base`, `edits`, and `rename_from`, the old path of a renamed file, or `null`. `base` is what the edits are for: the `version` of an open text, the `hash` of a file on disk, or `create` for a new file.
- **`new_name`** is the place of a name that a refactoring made up, in the text after the change. Or `null`. The app lets you change that name.

`path` in `places` is the path you opened the text with, when that file is open. `name` is where the name is in `text`, as a start and an end in bytes. `text` has no indentation. A long line is cut to about 300 bytes around the name. `total` counts all the places, also the ones past 500.

`language_server.problems` from TDD 0012 gets a `code` on each problem. It has no `version` when the file isn't open.

`LanguageServer` from TDD 0012 gets `features`: the list of what this server can do. It comes with the first step that needs it. Step 2 doesn't: **Go to declaration** follows the language of the file.

**New error:** `-32029`, can't make this edit. `data` has the `reason`: `outside_worktree`, `overlap`, `changed`, or `refused`, and the `path`. If another TDD takes this code first, this one takes the next free code.

### Errors

| What fails                                            | What you see                                                                                                                                                                                        |
| ----------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| No server runs here                                   | The same line as in TDD 0012. The features that need one are gray in the menu                                                                                                                       |
| The server is still reading the repo                  | "rust-analyzer is reading the repo…" in the list, which fills when it's done                                                                                                                        |
| No uses, or no symbols                                | "No uses found", in the same place as the list                                                                                                                                                      |
| No type definition, implementation, or declaration    | "No implementations found" in the status line, for 3 seconds                                                                                                                                        |
| The server stops, or doesn't answer in 10 seconds     | "tako can't find the uses" and why, with **Try again** and **Ask an agent**                                                                                                                         |
| No callers                                            | "No callers found" and "No code in this repo calls flush. Find uses (⇧F12) also shows where it's passed on.", in the same place as the list                                                         |
| Your caret isn't on a function, with Calls            | "tries isn't a function" and "Find uses (⇧F12) shows where it's used.", in a small card under the name                                                                                              |
| A level of Calls has no answer                        | "No answer. Open this level again." under the function. The first level says "tako can't find the callers", like the list of uses                                                                   |
| The code changed since you opened Calls               | "The code changed. Open Calls again." under the function                                                                                                                                            |
| A level of Calls has more than 500 functions          | "Shows 500 of 1,204." after its last one                                                                                                                                                            |
| No answer for inlay hints                             | Nothing new. The old hints stay                                                                                                                                                                     |
| No quick fixes                                        | "No quick fixes here", in a small card at your caret                                                                                                                                                |
| A fix can't apply                                     | "tako didn't apply this fix" and why, in a small card at your caret                                                                                                                                 |
| Format fails                                          | "tako can't format retry.rs: " and why, in red in the status line, until you type or move your caret                                                                                                |
| The name can't be renamed                             | "You can't rename this" and why, in a small card over the line. If only the new name is wrong, the reason shows in the field                                                                        |
| A rename would change a file outside                  | "This rename also changes 2 files outside this worktree. tako can't do that."                                                                                                                       |
| Another file has unsaved text the server doesn't know | "Cargo.toml changes too, and has unsaved text. Save it first, then rename." in the field                                                                                                            |
| A file changed before you picked **Apply**            | "api.ts changed. Look again." with the new preview                                                                                                                                                  |
| A write fails                                         | "tako can't save api.ts: permission denied. Nothing changed." with **Ask an agent** and **Try again**                                                                                               |
| tako can't put a file back                            | "tako can't put these files back: api.ts." under the reason                                                                                                                                         |
| A file changed since a rename                         | "tako can't undo the rename: lib/api.ts changed since. Nothing changed." in red in the status line                                                                                                  |
| No server runs, with ⌘T                               | "No language server runs in this session", and when one starts                                                                                                                                      |
| A server is still reading its repo, with ⌘T           | "rust-analyzer is reading api…" under the symbols of the others                                                                                                                                     |
| A server stopped to save memory, with ⌘T              | "rust-analyzer stopped to save memory, so no symbols from api show." in gray, with **Start it again** ([screen 201](../../design/previews/code-intelligence/201-server-stopped-to-save-memory.png)) |
| A server failed, with ⌘T                              | "rust-analyzer stopped, so no symbols from api show.", with **Try again**, which starts it                                                                                                          |
| A server doesn't answer in 10 seconds, with ⌘T        | "rust-analyzer didn't answer, so no symbols from api show.", with **Try again**                                                                                                                     |
| No symbol matches                                     | "No symbol matches “retyr”". "⇧⌘F looks for it in the text of every file."                                                                                                                          |
| The search for symbols fails                          | "tako can't find symbols: " and the error, with **Try again**                                                                                                                                       |
| ⌘T has no link to `takod`                             | "Waiting for takod…". It searches again when the link is back                                                                                                                                       |
| A search pattern is wrong                             | What's wrong and where, under the search field                                                                                                                                                      |
| Text search can't read a folder                       | "tako can't read ~/code/api: permission denied", with **Try again**                                                                                                                                 |
| Text search fails                                     | "tako can't search text: " and the error, with **Try again**                                                                                                                                        |
| Text search has no link to `takod`                    | "Waiting for takod…". It searches again when the link is back                                                                                                                                       |

## Options

| Option                                          | Verdict                                                                                                               |
| ----------------------------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| **Read features first, then edits**             | **Chosen.** They help most in tako, where you read what arms wrote. And they can't break a file                       |
| Completion first                                | No: it's more work, and an arm writes most of the code. On 2026-12-23, @andresousadotpt moved it before steps 5 and 6 |
| **A preview for each change to many files**     | **Chosen.** Arms work next to you, so a surprise costs more here                                                      |
| Apply at once, preview on request, like VS Code | No: you find a wrong rename later, mixed with an arm's changes                                                        |
| **The app writes the files**                    | **Chosen.** It has the unsaved text and the file store. One set of save rules                                         |
| `takod` writes the files                        | No: it would need the app's unsaved text, and a second copy of the save rules                                         |
| **Files with unsaved text stay unsaved**        | **Chosen.** ⌘S is the only thing that puts your typing on disk                                                        |
| Save them too                                   | No: arms and tests would read a half-written line                                                                     |
| **`takod` filters completion**                  | **Chosen.** A 159 KB answer never crosses the socket, and the app parses little                                       |
| The app filters it                              | No: the parsing takes time from the frame                                                                             |
| **`ripgrep`'s library for text search**         | **Chosen.** Exact, no index, and no program to install                                                                |
| tako's `code.search` index                      | No: it finds words, not every match, and it covers no unsaved text                                                    |
| Run the `rg` program                            | No: tako would have to ship it or ask you to install it                                                               |

## Checks

### Speed

**No key press waits for code intelligence.** These rules keep it so:

- **A request leaves after the key's frame,** never in it.
- **One request per kind and file.** A new one cancels the old one in `takod`. The server isn't told: `async-lsp` 0.2.4 gives tako no ID for a request, and `$/cancelRequest` needs one. The mouse never cancels a request you made.
- **Answers are small.** `takod` sorts, filters, and caps them. The app reads them on a background thread, and only the drawing is on the main thread.
- **Only visible lines** get hints. Semantic colors also cover one screen above and below, so they're there when you scroll.

The gate is the one from [TDD 0012](0012-editor.md#speed): `make check-speed` with `--measure-typing`, median under 30 ms in CI, and 99th percentile under 16 ms on your Mac before each release. Its fake language server also sends the largest allowed answer of each kind on every key: 50 completions, a signature, the symbols, the hints, and the colors. A step that adds a feature adds it to this run.

**So far, the fake server is only in `make check-typing`,** the same keys with no window. Before each key, the largest list of symbols, the most uses of one name, and the most problems arrive: 1,000 in the open file and 5,000 in others, with the problems list open. Each key also gets 50 names, each with its docs and an import of 20 lines, and a signature with 12 parameters stays open. On an M4 Pro on 2026-12-23:

| File                       | Key, median | Key, 99th percentile | Slowest key |
| -------------------------- | ----------- | -------------------- | ----------- |
| Rust, 1,000 lines          | 3.4 ms      | 6.0 ms               | 6.5 ms      |
| Rust, 34,000 lines, 999 KB | 2.6 ms      | 13.8 ms              | 28.4 ms     |

**Fixes and formats** have their own run in `make check-typing`: a key while 50 fixes show, and the keys after a format that changes every line. The key that formats isn't one of them. On an M4 Pro on 2026-12-24:

| File                       | Key with 50 fixes, 99th percentile | Key after a format, 99th percentile | The format in the app, median |
| -------------------------- | ---------------------------------- | ----------------------------------- | ----------------------------- |
| Rust, 1,000 lines          | 2.0 ms                             | 2.8 ms                              | 9.4 ms                        |
| Rust, 34,000 lines, 999 KB | 5.4 ms                             | 8.5 ms                              | 33.9 ms                       |

**Calls and inlay hints** have their own run too: a key while 500 callers show, and 2,000 hints of 100 characters arrive after each key. On an M4 Pro on 2026-12-24:

| File                       | Key, median | Key, 99th percentile | Slowest key |
| -------------------------- | ----------- | -------------------- | ----------- |
| Rust, 1,000 lines          | 1.7 ms      | 3.4 ms               | 4.3 ms      |
| Rust, 34,000 lines, 999 KB | 2.8 ms      | 4.9 ms               | 5.7 ms      |

**Measure on a Mac that does nothing else.** Next to several big builds, the 99th percentile went over 16 ms, with and without problems. The keys waited for a free core.

**From a key to the list of names,** the target is 100 ms at the 99th percentile, and `make check-typing` fails above it. The time includes the longest wait before the app sends your edit, 50 ms, and drawing the list. It doesn't include the server and `takod`. `takod` needs 14 ms to read, filter, and rank 10,000 names.

| File                       | List, median | List, 99th percentile | Slowest list |
| -------------------------- | ------------ | --------------------- | ------------ |
| Rust, 1,000 lines          | 55.8 ms      | 59.0 ms               | 60.0 ms      |
| Rust, 34,000 lines, 999 KB | 55.1 ms      | 67.9 ms               | 73.7 ms      |

Also a target, and not a gate: the list of uses shows within 300 ms, once the server is ready.

**Symbols in the repo,** asked from rust-analyzer 1.96.0 itself, on tako's repo, on an M4 Pro on 2026-12-23. It doesn't include `takod`:

| Request                                 | Names  | Time         |
| --------------------------------------- | ------ | ------------ |
| The first one, right after the start    | 0      | 11.3 s       |
| The first one, 15 s after a file opened | 10,000 | 1.1 s        |
| A later one, "e"                        | 10,000 | 43 to 196 ms |
| A later one, "open"                     | 1,550  | 10 to 35 ms  |

The first one can take longer than the 10 seconds tako waits, and then you see **Try again**. The symbols of all servers come together, so they wait for the slowest one.

**Text search** ran on an M4 Pro on 2026-12-23, next to other builds. The fastest of five runs in `takod`, from the start of the search:

| Folder                                  | Text                   | First result | End   |
| --------------------------------------- | ---------------------- | ------------ | ----- |
| tako's repo, 1,800 files                | "PalettePanel"         | 4 ms         | 41 ms |
| tako's repo, 1,800 files                | No match               | -            | 39 ms |
| The source of many crates, 73,000 files | "fn main", 1,000 lines | 2 ms         | 0.5 s |
| The source of many crates, 73,000 files | No match               | -            | 1.7 s |

- `cargo run --release -p takod --example text-search-speed -- <folder> <text>` prints these times.
- **One thread lists the files,** so the results are always in the same order. That takes most of the time in a very large folder: `rg` lists them in any order, and took 0.5 s for the last row.
- **Typing never waits for the search.** `make check-typing` types in text search while 1,000 new lines arrive after each key. A key took 0.5 ms, and 0.7 ms at the 99th percentile. 1,000 lines took 1.3 ms to show.

**Memory.** rust-analyzer needs 2.6 to 5.1 GB on tako's repo. TDD 0012 limits how many run. These features add no server.

### Security and privacy

- **Nothing here starts a program,** except `rustfmt` through rust-analyzer. The rules for that are in TDD 0012.
- **A server's edit is untrusted data.** The checks in [Edits from the server](#edits-from-the-server) hold for every one.
- **tako never runs a server's command.**
- **Nothing leaves your Mac.** Logs hold kinds, counts, and times, and never code. They never hold what you search for, or what it finds.
- **Text search stays in the session's folders.** It takes a session, not a path. It opens each file without following a link, also when a file becomes one during the search.
- **Your changes need no permission prompt.** You make them, not an arm.

### Tests

- **Unit, edit sets:** random edits in random order give the same text as one by one. Overlaps, an emoji before the edit, `\r\n`, a new file, a renamed file, a path outside, and a link that leaves the worktree. The caret stays on its word. Undo gives back the exact text.
- **Go to definition, or find uses:** a click on a use, on a definition with several uses, with one use, and with none. Each one with Cmd+click and with F12, with a server that answers the definition's own place, and with one that answers nothing.
- **Format with Prettier or Biome:** the menu has no **Format**, ⇧⌥F changes nothing and says why, and a Rust file still formats.
- **Problems list:** F8 and ⇧F8 through several files, past the last one, and with two problems in one place. A closed file, a file you didn't open, an old answer, a new `takod`, and each reason for no problems.
- **Symbols, same symbol, and folding:** the names around your caret, the filter, the flat list, a server that stops, an old answer, the limits, and places outside the file. A caret on a keyword and on a name with one use. A caret in a block you fold.
- **Completion:** filter, ranking, the cap, and what opens the list, also in a blank. Tab, Enter, Esc, and ⌃Space, each value of the setting, a late answer, and a row you take before the next answer. Where the list is: near the right edge, near the bottom, in a narrow editor, and next to the signature card. A click, a click outside, and scrolling. Docs with links and code: a click and a drag on them, long code, and one line with no marks.
- **Signature help:** after `(` and `,`, with ⇧⌘Space, in a call inside a call, outside a call, and a late answer.
- **Socket,** with the fake server: a late answer, a cancel, a feature the server doesn't have, a huge answer, and a command that must not run.
- **Files and arms:** a rename over one open unsaved, one open saved, and one closed file. A file that changes between preview and **Apply**. A write that fails in the middle. An arm in a turn. An undo after an arm changed one of the files.
- **Calls:** callers, callees, three levels, the last level, and the keys. A function called at the top level of a file, one in a library, one with several definitions, and a word that's no function. A level that waits, fails, or is out of date, the limits, typing in between, and one list at a time.
- **Inlay hints:** off at first with no request, the switch, the palette, and the setting. Only the lines you see, one request after fast typing or scrolling, a server that says its hints changed, stops, or starts, an old answer, and a failed one. What you copy, save, and send has no hints in it, and an edit from the server lands in the right place. The limits.
- **Semantic colors:** off at first with no request, the setting, the lines you see and a screen around them, one request after fast typing or scrolling, a server that says its colors changed, and the names each real server gives.
- **Symbols in the repo:** one server for each repo, the worktree of an arm, a server that starts, stops, or never answers, a newer search, an empty query, names outside the repo, and the limit. In the palette: the pause, an old answer, a server that gets ready, Enter, a fast Enter, **Try again**, ⌘K, each message, and the panel.
- **Text search:** the same matches as `rg` in tako's own code, when `rg` is installed. A match in unsaved text, a cancel, the limit, a wrong pattern, several folders, a folder inside another one, a folder `takod` can't read, a file that's deleted during the search, and a link out of the folder. In the palette: typing, moving, Enter, a fast Enter, the switches, no matches, and the panel.
- **On a real Mac,** in `make test-mac`, with both real servers: uses, symbols in a file and in the repo, Cmd+click and F12 on a definition and on a use, callers and callees over several levels, inlay hints, a rename over two files from a use and from the definition, a quick fix, and a format.
- **From a key to a real server,** in `make test-language-servers`: ⇧F12, ⌘+click, ⇧⌘M, F8, ⇧F8, ⇧⌘O, folding, and completion with the keys, the mouse, and scrolling ([TDD 0004](0004-tests.md#ci)).

## Plan

It starts after step 8 of [TDD 0012](0012-editor.md#plan). Each step ships on its own and leaves tako working.

| Step | What ships                                                                                                                                                                                                                                                                                                    |
| ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1    | **Mockups.** Drawn, and approved by @andresousadotpt on 2026-12-23: [Mockup screens](#mockup-screens)                                                                                                                                                                                                         |
| 2    | **Places.** Find uses, type definition, implementations, declaration, the count on the hover card, and the list for several definitions. [Cmd+click and F12 on a definition](#go-to-definition-or-find-uses). The editor's menu gets its first new rows, and the preview of the menu compares with screen 142 |
| 3    | **Symbols in the file,** the names around your caret, same symbol, and folding                                                                                                                                                                                                                                |
| 4    | **Problems list,** F8, and ⇧F8                                                                                                                                                                                                                                                                                |
| 5    | **Symbols in the repo,** in the palette. Needs #40                                                                                                                                                                                                                                                            |
| 6    | **Text search in the repo.** Needs no server, so it can also go first                                                                                                                                                                                                                                         |
| 7    | **Completion.** It comes before steps 5 and 6                                                                                                                                                                                                                                                                 |
| 8    | **Signature help**                                                                                                                                                                                                                                                                                            |
| 9    | **Edits in one file.** The edit set, format, quick fixes, and organize imports. Completion then lists names you must import, and adds the import                                                                                                                                                              |
| 10   | **Edits in many files.** The preview, the rules for arms, undo over files, and rename                                                                                                                                                                                                                         |
| 11   | **Refactorings** in Rust, in the same menu                                                                                                                                                                                                                                                                    |
| 12   | **Calls**                                                                                                                                                                                                                                                                                                     |
| 13   | **Inlay hints,** off at first                                                                                                                                                                                                                                                                                 |
| 14   | **Semantic colors,** off at first                                                                                                                                                                                                                                                                             |
| 15   | **Side-by-side check.** `make previews` gets each new view. Compare them with their mockups in light and dark, with the [visual check](0009-theme.md#visual-check). List each difference, and fix it or say why it stays                                                                                      |

**New shared parts:** the list of places (step 2), the tree (step 3), the row and the card of a problem (step 4), the completion list and the reason card (step 7), the signature card (step 8), and the row of a call (step 12). They go on the parts sheet and in TDD 0009's table.

**Docs that change with the build:** TDD 0002 (methods and the error code), TDD 0009 (parts), TDD 0013 (the Symbols and Text groups), [Settings](../product/settings.md) (completion, inlay hints, semantic colors), [Workspace](../product/workspace.md#editor), and the glossary.

## Sources

Read or run on 2026-12-21.

- rust-analyzer 0.3.3154 and TypeScript 7.1.2 (`tsc --lsp --stdio`), asked for their features and run on sample repos and on tako's repo: https://github.com/rust-lang/rust-analyzer and https://www.npmjs.com/package/typescript/v/7.1.2
- LSP 3.18, language features, `WorkspaceEdit`, and `TextEdit[]`: https://microsoft.github.io/language-server-protocol/specifications/lsp/3.18/specification/
- gpui-base 1.0.0, `src/input/editor/`: https://crates.io/crates/gpui-base/1.0.0
- gpui-component 1.0.0, `src/popovers/completion_menu.rs`, `src/tree.rs`, and `src/breadcrumb.rs`: https://crates.io/crates/gpui-component/1.0.0
- gpui-base 1.2.0, `src/input/editor/`, read on 2026-12-29: https://github.com/longbridge/gpui-kit/tree/v1.2.0/crates/base/src/input/editor
- rust-analyzer, configuration: https://rust-analyzer.github.io/book/configuration.html
- VS Code, code navigation: https://code.visualstudio.com/docs/editing/editingevolved
- VS Code, refactoring: https://code.visualstudio.com/docs/editing/refactoring
- VS Code, default shortcuts: https://code.visualstudio.com/docs/reference/default-keybindings
- VS Code, what **Go to Definition** does on the definition (`editor.gotoLocation.alternativeDefinitionCommand`), read on `main` on 2026-12-23: https://github.com/microsoft/vscode/blob/main/src/vs/editor/common/config/editorOptions.ts and https://github.com/microsoft/vscode/blob/main/src/vs/editor/contrib/gotoSymbol/browser/goToCommands.ts
- VS Code, edits over many files and their undo, on `main`: https://github.com/microsoft/vscode/blob/main/src/vs/workbench/contrib/bulkEdit/browser/bulkEditService.ts and https://github.com/microsoft/vscode/blob/main/src/vs/platform/undoRedo/common/undoRedoService.ts
- Zed, code completions: https://zed.dev/docs/completions
- VS Code, IntelliSense, read on 2026-12-23: https://code.visualstudio.com/docs/editing/intellisense
- Zed, **Tab** and **Enter** in completion, read on 2026-12-23: https://zed.dev/docs/configuring-languages
- Zed, all settings (format on save, inlay hints, semantic tokens): https://zed.dev/docs/reference/all-settings
- Zed, what it does with no definition (`go_to_definition_fallback`), read on `main` on 2026-12-23: https://github.com/zed-industries/zed/blob/main/assets/settings/default.json and https://github.com/zed-industries/zed/blob/main/crates/editor/src/hover_links.rs
- JetBrains, refactoring in RustRover: https://www.jetbrains.com/help/rust/refactoring-source-code.html
- grep-searcher 0.1.18 (Unlicense or MIT): https://crates.io/crates/grep-searcher/0.1.18

[ra-config]: https://rust-analyzer.github.io/book/configuration.html
[vscode-refactor]: https://code.visualstudio.com/docs/editing/refactoring
[vscode-undo]: https://github.com/microsoft/vscode/blob/main/src/vs/platform/undoRedo/common/undoRedoService.ts
[vscode-keys]: https://code.visualstudio.com/docs/reference/default-keybindings
[vscode-alternative]: https://github.com/microsoft/vscode/blob/main/src/vs/editor/common/config/editorOptions.ts
[zed-settings]: https://github.com/zed-industries/zed/blob/main/assets/settings/default.json
[vscode-intellisense]: https://code.visualstudio.com/docs/editing/intellisense
[zed-completions]: https://zed.dev/docs/completions
[zed-languages]: https://zed.dev/docs/configuring-languages
[jb-refactor]: https://www.jetbrains.com/help/rust/refactoring-source-code.html
