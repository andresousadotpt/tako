# 0002 Work with no repo

**Status:** Accepted · 2026-12-25

## Summary

tako works in any folder, and with no folder at all. In a folder with no git commit, an arm works right in that folder, and tako keeps its own copies so you still get a Diff and an undo. With no folder, tako makes one for the session. Language servers work in all of them.

## Problem

People use tako to learn something, to deliver something, or both. @andresousadotpt set this on 2026-12-25. What they learn about can be a repo they have, a topic inside that repo, or a topic with no repo at all.

Today, only the first two work:

| You have                             | Session                                          | Arm                                  | Language server                          |
| ------------------------------------ | ------------------------------------------------ | ------------------------------------ | ---------------------------------------- |
| A repo with a commit                 | Opens                                            | Works, in its own worktree           | Works                                    |
| A repo with no commit, and no remote | Opens                                            | Refused: "The repo param is missing" | Off: "It needs a git repo with a commit" |
| A repo with no commit, and a remote  | Opens                                            | Fails: "Can't create the worktree"   | Works `[AI INFERRED]`                    |
| A folder that isn't a repo           | Opens. Shells, the editor, and text search work  | Refused, the same way                | Off, the same way                        |
| No folder                            | Can't start: **Send** is gray until you pick one | No                                   | No                                       |

Examples of what this blocks:

- You want to understand how B-trees work. You have no code, and you don't want a repo for it.
- You follow a course, and its exercises are in `~/courses/rust`, with no git.
- You start a new project, and ask an arm for the first files. There's no commit yet.

The docs promise more than the app does. The [learning loop](../loops/learning.md) lets you pick "a topic you name", but every session needs a folder, and every arm needs a repo.

**Why it's like this.** Two things need git:

1. **An arm needs a worktree.** It's a copy of the repo at its last commit, so arms never touch your files or each other's.
2. **A choice needs a repo ID.** tako keeps your trust and your language server choice per repo. The ID comes from the remote or the first commit. The language servers themselves don't need git.

## Proposal

### One rule for where an arm works

| The session's folder          | Where an arm works                        | Diff and undo          |
| ----------------------------- | ----------------------------------------- | ---------------------- |
| A repo with a commit          | Its own worktree, as today                | From git, as today     |
| Anything else: a plain folder | Right in the folder                       | From tako's own copies |
| No folder                     | Right in a scratch folder that tako makes | From tako's own copies |

- **A plain folder** is a folder with no repo, or a repo with no commit.
- **A scratch folder** is `~/.tako/scratch/<session>/`. It starts empty. An arm can write notes and examples there, and run them. **Save as a folder** copies it to a place you pick. **Delete session** deletes it, and asks first if it has files.

### An arm in a plain folder

- **One arm writes at a time.** Two arms in one folder would overwrite each other. Arms with **Read only** can run next to it. A second arm that writes waits its turn, and its chip says so.
- **tako says it before the first change:** "writer-1 changes your files in `course` directly. There's no git here, so tako keeps copies for undo."
- **tako's own copies.** Before each turn, `takod` saves the state of the folder in a hidden git store in `~/.tako`. Nothing is added to your folder. The Diff tab compares with it, and **Undo** puts files back.
- **What it doesn't copy:** big files, repos inside the folder, and files that often hold secrets, like `.env`. The Diff tab names them. An arm's change to one of them can't be undone.
- **Make it a repo** is a button in the Diff tab. It shows the files of the first commit, and runs `git init` only after your yes. From then on, arms get worktrees. tako never does this by itself.
- **Your home folder is too big for this.** In `~` itself, and in `~/Documents`, `~/Desktop`, and `~/Downloads` themselves, arms are Read only. Their subfolders work.
- **No pull requests.** The Pull requests tab and the push are not there.

### A session with no folder

- **Send works with no folder.** The composer says **in: No folder**. You can still pick one, before or later with **+ Folder**.
- `tako` in a terminal still opens the folder you're in. `tako --no-folder` opens a session with none.
- **Global errors** can then open in `~/.tako`, as [TDD 0010](../tdds/0010-ask-an-agent.md#open) already plans. The TDD must say what an arm may change there, because it holds tako's own data.

### Language servers

- **A folder ID.** With no repo ID, tako uses an ID from the folder's path. Your trust and your choice are kept under it. When the folder gets a repo ID, they move there. [TDD 0012](../tdds/0012-editor.md#with-no-repo) limits this to a repo with no remote.
- **Everything else stays:** you choose once per folder and language, the server runs in tako's sandbox, and the folder's own code stays off until you allow it ([ADR 0014](../adrs/0014-trust-sandbox.md#language-servers)).
- **One choice for all scratch folders,** per language. All their code comes from you and your arms, and asking in each new session would be noise. The code's build scripts stay off.
- **A single file works too.** With no `Cargo.toml` or `tsconfig.json`, the server reads the file on its own.
- **The line "It needs a git repo with a commit" goes away.**

### Learning a topic

- **Auto finds it.** "teach me", "learn", and "how does … work" start the learning loop, also with no folder. Today, a prompt that matches nothing starts the feature loop.
- **With no code of yours,** the worked example goes in the scratch folder.
- **What you learn is kept** as a concept with no repo. The storage already allows that ([ADR 0005](../adrs/0005-storage-search.md)). The brain map gets a place for it.

## Options

**Where an arm works with no commit:**

| Option                                | Gives                                         | Costs                                                                                   | Verdict                                            |
| ------------------------------------- | --------------------------------------------- | --------------------------------------------------------------------------------------- | -------------------------------------------------- |
| **In the folder, with tako's copies** | Works at once. Nothing is added to the folder | One writing arm at a time. The copies need limits                                       | **Proposed**                                       |
| A copy of the folder per arm          | Parallel arms, and your files stay untouched  | tako must merge the copies back and solve conflicts. Slow for big folders and in iCloud | No: too much for a course folder                   |
| Always run `git init`                 | Today's design works unchanged                | Changes your folder without asking. The first commit can hold secrets                   | No, only as a button                               |
| Read only until there's a commit      | The simplest and safest                       | You can ask, but not build or try anything                                              | No: a new project couldn't start                   |
| Do nothing                            | No work                                       | tako needs a repo, even to learn a topic                                                | No: @andresousadotpt wants it to work with no repo |

**With no folder:** a scratch folder is what others do too. OpenCode has one behind a flag. An agent always needs a folder to start in: ACP's `session/new` requires an absolute `cwd`.

**What others do in a folder with no git:** VS Code edits it in place. Claude Code runs there too, with undo for its own edits but not for files that only a shell command changed.

## Drawbacks

- **Your files change directly.** A worktree protects them today. Here, only the copies do, and they have limits.
- **Two ways to work** mean two paths to build and test: worktrees, and in the folder.
- **The copies take space** in `~/.tako`, and can hold private data. They're deleted with the session.

## Plan

Each step needs its drawings approved first.

1. **Language servers with a folder ID.** The smallest step. It needs no change to arms.
2. **Arms in a plain folder:** the rule, one writer at a time, then the copies with Diff and undo, then **Make it a repo**.
3. **No folder:** the scratch folder, **in: No folder**, and **Save as a folder**.
4. **Learning a topic:** the learning words in Auto come with #47, and the learning session with #58.

A TDD plans steps 2 and 3. Step 1 goes into [TDD 0012](../tdds/0012-editor.md).

**Docs that change:** [Sessions](../product/sessions.md), [Workspace](../product/workspace.md), ADR 0013, ADR 0014, TDDs 0003, 0005, 0006, 0008, 0011, and 0012, the learning loop, and the glossary (plain folder, scratch folder, folder ID).

## Questions

@andresousadotpt answered them on 2026-12-25. See [Outcome](#outcome).

1. **Does an arm work right in a plain folder,** one writer at a time, with tako's copies for undo? Suggestion: yes.
2. **Which permission mode does a plain folder start in?** Sessions start in **Accept edits**, because an arm edits only its own worktree ([ADR 0013](../adrs/0013-permission-modes.md)). That's not true here. Suggestion: **Ask** in a plain folder, and **Accept edits** in a scratch folder.
3. **Is a scratch folder right for a session with no folder?** Suggestion: yes, in `~/.tako/scratch/`.
4. **One language server choice for all scratch folders?** ADR 0014 says there's no choice for all repos. Suggestion: yes, only for scratch folders, with the code's build scripts off.
5. **Read only in `~`, `~/Documents`, `~/Desktop`, and `~/Downloads` themselves?** Suggestion: yes.

## Outcome

Accepted by @andresousadotpt on 2026-12-25, with the suggestion of each open question:

1. An arm works right in a plain folder, one writer at a time, with tako's copies for undo.
2. A session starts in **Ask** in a plain folder, and in **Accept edits** in a scratch folder: [ADR 0013](../adrs/0013-permission-modes.md#modes).
3. A session with no folder gets a scratch folder in `~/.tako/scratch/`: [Sessions](../product/sessions.md#with-no-repo).
4. One language server choice covers all scratch folders, with the code's build scripts off: [ADR 0014](../adrs/0014-trust-sandbox.md#language-servers).
5. Arms are Read only in `~`, `~/Documents`, `~/Desktop`, and `~/Downloads` themselves.

The work is in #204 (language servers), #205 (arms, with a TDD), and #206 (no folder).

## Sources

Read on 2026-12-25.

- ACP schema v1.26.1, `session/new` needs an absolute `cwd`: https://github.com/agentclientprotocol/agent-client-protocol/blob/v1.26.1/schema/v1/schema.json
- OpenCode 2.6.7, scratch folders: https://github.com/sst/opencode/blob/v2.6.7/packages/core/src/project.ts
- OpenCode 2.6.7, its hidden store for undo, with a 2 MiB limit and off in the home folder: https://github.com/sst/opencode/blob/v2.6.7/packages/core/src/snapshot.ts
- VS Code, "non-Git folders are edited in place": https://code.visualstudio.com/docs/agents/run/worktrees
- Claude Code, what its undo misses: https://code.claude.com/docs/en/checkpointing
- `git worktree` in a repo with no commit: https://git-scm.com/docs/git-worktree
- rust-analyzer, `linkedProjects` and standalone files: https://rust-analyzer.github.io/book/configuration.html
- TypeScript 7.0.2, inferred projects for loose files: https://github.com/microsoft/typescript-go/blob/typescript/v7.0.2/internal/project/project.go
- tako's code at `15674b9`: `repo_id.rs`, `arm_methods.rs`, `arms/workplace.rs`, and `language_servers/choices.rs` in `takod`
