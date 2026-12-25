# Sessions

tako has no projects. You open sessions. A session works in one or more folders, or in none.

## Start a session

```sh
cd ~/repos/api
tako        # opens a new session in this folder
```

If tako is already open, `tako` adds a new session to the open window. It doesn't start a second app.

To work in more folders, add them to the session:

```sh
tako ~/repos/api ~/repos/web   # one session, two folders
```

You can also start one in the app. Press ⌘N, pick a folder, type what you want to do, and press Enter. The session opens when you send.

To ask or learn something with [no folder](#with-no-repo), pick **No folder** in the app, or run:

```sh
tako --no-folder
```

You can add a folder from the UI while the session runs.

A session's title is the first line of your first prompt. To change it, right-click the session in the sidebar and pick **Rename**. Empty the title to get your prompt back.

When you start a session, you can pick a model for it. Arms that don't set their own use it. You can change it later: arms that start after the change use the new model, and running arms keep theirs. See [ADR 0016](../adrs/0016-model-settings.md).

## Open in a terminal

Every arm can move to its agent's own CLI in a terminal, with the same history and worktree. No lock-in.

```sh
tako attach add-retry          # lists the arms in the session "add-retry", and opens the one you pick
tako attach add-retry writer   # opens the arm "writer"
```

In the app, press ⌘T for **Open in terminal**, or **Attach** on an arm's card. Pick an arm. Then open its CLI in the session's **Terminal** tab, or copy the command for your own terminal app.

A session can have arms on different agents, so you pick the arm. While it's attached, tako locks that arm, so two programs never write the same history. Come back to tako any time.

In a [plain folder](#with-no-repo), the arm holds the folder while its CLI is open: other arms that write there wait. If one writes there now, the CLI doesn't open. What the arm changed in the CLI shows in the Diff tab, and **Undo** works on it after you exit the CLI.

Trust the arm's repo in tako first, and the config in its worktree if it changed. If you haven't, `tako attach` says so and leaves the arm in tako.

The agent's own CLI doesn't get tako's MCP server, and tako's permission rules don't apply in it. Some agents, like Claude Code and Codex, keep tako's system prompt. The agent's [profile](workspace.md#agent-profiles) says how to open it in its CLI. If the agent can't do that, tako tells you.

## A task across repos

When a session has several repos:

- **Worktrees.** Each arm gets its own worktree and branch in the repo it edits. Arms never touch your working tree.
- **Rules.** An arm follows the `AGENTS.md` and skills of the repo it's editing.
- **Splitter.** Splits the work by repo, in order: "API change first, then the client".
- **Reader.** Looks across every repo in the session.
- **Tests.** The Tester can build and run several repos together.
- **Diffs as a story.** One story for the whole task: why → API change → client update.
- **Pull requests.** One PR per repo, linked to each other, with a merge order. Your summary covers the whole task. Each PR gets its own part.

## With no repo

You don't need a git repo, or even a folder. See [RFC 0002](../rfcs/0002-no-repo.md) for why it works like this.

| The session has                               | Where an arm works                                          | Starts in    |
| --------------------------------------------- | ----------------------------------------------------------- | ------------ |
| A repo with a commit                          | Its own worktree                                            | Accept edits |
| A **plain folder:** no repo, or no commit yet | Right in the folder, one arm that writes at a time          | Ask          |
| No folder                                     | A **scratch folder** that tako makes, in `~/.tako/scratch/` | Accept edits |

- **Diff and undo work there too.** tako keeps its own copies in `~/.tako`, and adds nothing to your folder. It doesn't copy big files, or files that often hold secrets, like `.env`. The Diff tab says which.
- **Undo** puts one file back as it was before the first arm started there, and **Undo all** every file. It asks first when you changed a file after the arm. **Redo** takes the undo back.
- **Make it a repo** in the Diff tab runs `git init`, after it shows you the files of the first commit. Then arms get worktrees.
- **You can add a folder of yours later.** New arms work there, and the scratch folder stays.
- **Save as a folder** moves the files of a scratch folder to a place you pick. **Delete session** deletes the scratch folder, and asks first if it has files.
- **Language servers work in all three.**
- **There are no pull requests** without a repo.
- **Arms that write take turns in a plain folder,** also from two sessions. That includes an arm in a worktree, when the session has a plain folder too. The waiting arm says "Waits for writer-1".
- **Your home folder, Documents, Desktop, and Downloads** are Read only for arms. Their subfolders aren't. A folder that holds more than 50,000 files or 1 GB is Read only too, and so is `~/.tako`. The session's own scratch folder isn't.

**Save as a folder** isn't built yet: #206.

## Where files live

`~/.tako` is the one source of truth. tako knows a repo by its git remote, so the same repo in two folders is one repo.

| Thing                                                                    | Where                                  |
| ------------------------------------------------------------------------ | -------------------------------------- |
| [Learner model](../learning/model.md), practice items, notes, bot memory | `~/.tako`                              |
| Brain map, business knowledge, learning debt                             | `~/.tako`, per repo                    |
| Repo settings: learning dial, default loop, language servers             | `~/.tako`, per repo                    |
| Skills, arms, loops, bots, schedules                                     | `~/.tako` (yours) or the repo (team's) |
| Agent profiles                                                           | `~/.tako/agents/`                      |
| Your syntax themes                                                       | `~/.tako/syntax-themes/`               |
| Usage log                                                                | `~/.tako/usage/`                       |

See [TDD 0003](../tdds/0003-storage.md#tako) for every file and folder.

tako writes to a repo only when you ask it to.

### Global or repo

When you create a skill, arm, loop, bot, or schedule, tako asks where it goes:

- **Global**: only yours, in `~/.tako`. Works in every repo.
- **Repo**: shared with the team, committed with the repo.

| Thing            | Global                  | Repo                     |
| ---------------- | ----------------------- | ------------------------ |
| Skills           | `~/.tako/skills/`       | `.agents/skills/`        |
| MCP servers      | `~/.tako/mcp.json`      | `.agents/mcp.json`       |
| Arms             | `~/.tako/arms/`         | `.tako/arms/`            |
| Loops            | `~/.tako/loops/`        | `.tako/loops/`           |
| Bots             | `~/.tako/bots/`         | `.tako/bots/`            |
| Schedules        | `~/.tako/schedules/`    | `.tako/schedules/`       |
| Permission rules | `~/.tako/settings.yaml` | `.tako/permissions.yaml` |

`.agents/` holds open formats that other agents read too. `.tako/` holds files only tako reads.

A repo's MCP servers, arms, loops, bots, and rules run only after you trust the repo. The same goes for each agent's own config in the repo, like `.claude/settings.json`: until you trust the repo, tako tells the agent not to load it. An agent that can't skip it doesn't start until you do. tako also asks when an arm's worktree holds other agent config than you trusted. A repo with no config at all needs no trust. Repo bots and schedules start off. See [ADR 0014](../adrs/0014-trust-sandbox.md).

In a repo, tako uses both: yours and the repo's. The UI marks global ones with "(global)", so you can tell them apart when two have the same name.

## No arm limits

Run as many arms as you want, in as many sessions as you want. tako shows what runs, and you can stop any arm.

When an agent hits its rate limit, tako pauses that agent's arms and shows when they start again. See [ADR 0003](../adrs/0003-agents.md).
