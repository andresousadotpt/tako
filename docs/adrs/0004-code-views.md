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
| Diffs         | **`imara-diff`** (Histogram) by line, then by word on changed lines. Optional structural mode with `difftastic`                                                |
| Structural    | **`difftastic`** as a separate program, at a pinned version. If it fails, tako shows the plain line diff                                                       |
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

- tako starts a server when you open a file of that language in that worktree. Not before.
- It stops a server after 10 minutes with no requests.
- At most 4 servers run at once. When a fifth starts, the one used longest ago stops.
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
- **No story.** A change you made yourself, or one from a pull request, has no story file. tako's code orders it: files whose definitions other changed files use come first, as the main change, found with tree-sitter. Tests, lockfiles, and generated files go last. The why comes from the task's prompt or the pull request's title.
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

tako removes an arm's worktree when its branch merges, or when you delete the session. If the worktree has changes that aren't committed, tako asks first.

### File watching on Linux

Linux limits how many folders one user can watch (inotify). When `notify` hits the limit, tako polls those folders instead, and says so in the repo's settings.

## Options

| Area     | Options looked at                                     | Why not                                                                                                    |
| -------- | ----------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- |
| Terminal | alacritty_terminal, wezterm-term, SwiftTerm, xterm.js | libghostty-vt 1.0 has a stable C API and real users (JetBrains, OrbStack). wezterm-term isn't on crates.io |
| Editor   | Zed's editor crate, CodeMirror 6, Monaco, STTextView  | Zed's editor is GPL and tied to Zed. The others don't fit GPUI                                             |
| Diffs    | `similar`, difftastic only                            | `similar` is slower. difftastic uses a lot of memory on big files                                          |
| Ghost    | LSP `inlineCompletion` (LSP 3.18)                     | A completion engine, not the agent. Ghost prediction compares your line with the agent's                   |
| Story    | tako's code only, a new arm only                      | Code alone can't say why. A new arm costs a full run of tokens. The Writer already knows the why           |
| Git      | `gix` for everything, `git2` (libgit2)                | `gix` can't remove worktrees or push yet. libgit2 is missing newer git features                            |

## Consequences

- **Good:** every part is a library we can drive from Rust, and every git write goes through the real `git` CLI.
- **Cost:** libghostty-vt only keeps the terminal state. We draw the text grid ourselves.
- **Cost:** gpui-component has no ghost prediction. We build it.
- **Cost:** a ghost prediction costs tokens on every line you finish. You can turn it off in Settings.
- **Limit:** a diff without a story file gets an order from code, which can't know the why. It's still better than files in alphabetical order.
- **Risk:** gpui-component and GPUI are not 1.0 yet `[AI INFERRED]`. Their API can change. See [0001](0001-app-shell.md).
- **Risk:** difftastic's JSON output isn't stable. Pinning its version keeps it working, and the plain diff is the fallback.
- **Limit:** FSEvents can miss events in huge trees. The `git status` check covers this.

## Changes

- **2026-12-21:** A side effect in `story.yaml` can have a line of text for its files, as screen 11 shows. Files with only paths stay valid ([TDD 0011](../tdds/0011-git.md#the-diff-story)).

## Sources

- libghostty 1.0: https://mitchellh.com/writing/libghostty-1-0
- gpui-component: https://github.com/longbridge/gpui-component
- Zed license: https://github.com/zed-industries/zed
- LSP 3.18: https://microsoft.github.io/language-server-protocol/specifications/lsp/3.18/specification/
- async-lsp: https://docs.rs/async-lsp
- imara-diff: https://docs.rs/imara-diff
- difftastic: https://github.com/Wilfred/difftastic
- gitoxide status: https://raw.githubusercontent.com/GitoxideLabs/gitoxide/main/crate-status.md
- git worktree: https://git-scm.com/docs/git-worktree
- notify: https://docs.rs/notify
