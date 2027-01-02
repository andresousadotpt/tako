# Workspace

tako must be a good place to work with agents, even with learning turned off. If it's only a learning tool, people leave when they're busy.

## Start a session

```sh
tako        # opens a new session in the current folder
```

tako keeps its own files in `~/.tako`. It's the one source of truth. See [Where files live](sessions.md#where-files-live).

tako has no projects. A session can work in several folders. See [Sessions](sessions.md).

## Bring your own agents

tako works with the coding agents you already use (Claude Code, Codex, …). It doesn't replace them.

tako is **agent-agnostic**. It reads skills and rules from open standards, not from one agent's folders:

| Scope  | Where                                                                              |
| ------ | ---------------------------------------------------------------------------------- |
| Global | `~/.tako/skills/`                                                                  |
| Repo   | `AGENTS.md` and `.agents/skills/`, committed with the repo so the team shares them |

- Skills follow the [Agent Skills standard](https://agentskills.io): a folder with a `SKILL.md`.
- When you create a skill, tako asks: global or repo? See [Sessions](sessions.md#global-or-repo).
- tako shows your skills and the repo's skills in the UI. Every arm can use them, whatever agent runs it.
- tako also reads `~/.agents/skills/` and agent-specific folders (`~/.claude/skills`, `.claude/`, `.codex/`, …) so nothing is lost. It never writes there. It can offer to move them to the standard place.

### Agent profiles

Each agent gets a small profile: how tako starts it, and how to open a session in its own CLI. tako ships profiles for six agents: Claude Code, Codex, OpenCode, Gemini CLI, Antigravity CLI, and GitHub Copilot CLI ([ADR 0019](../adrs/0019-shipped-agents.md)). To add another agent, add a profile in `~/.tako/agents/`. No tako update needed. See [ADR 0003](../adrs/0003-agents.md) for the format.

tako never handles an agent's login. Each agent signs in with its own CLI.

## Editor

An editor inside tako, with LSP support, for when you want to write code yourself. It opens as a small window for quick edits. You can expand it to a full editor when the task needs it.

- **Go to definition** (Cmd+click, or its uses when you're on the definition), completion, signature help, hover cards with the type, and problems under your text, from a language server. A server can run the repo's own code, so you choose per repo where it runs and how much it may do. Until you choose, none runs. See [TDD 0012](../tdds/0012-editor.md#language-servers).
- **The rest of what an IDE gives:** Find uses, calls, inlay hints, symbols, folding, text search, completion, quick fixes, format, rename, and more. See [TDD 0015](../tdds/0015-code-intelligence.md).
- **Syntax themes:** pick the colors of code, or add your own theme file. See [Settings](settings.md#general).
- **Ghost prediction**: the agent shows its version of the next line as ghost text, but only **after** you type yours. You compare first. Then Tab on your line, or a click, takes the agent's line, if yours was worse. It asks the session's agent once per line you finish, not on every key.

## Terminal

Each session has a **Terminal** tab, for the commands you run yourself. A terminal opens in the session's folder or in an arm's worktree. A dev server in it keeps running after Cmd+Q, and you find the screen you left when you open tako again. Arms can't use your terminal. See [TDD 0016](../tdds/0016-terminal.md).

## Dictation

Hold right ⌘ and talk instead of typing. It runs on your computer with an open model, so your voice never leaves it ([ADR 0007](../adrs/0007-dictation.md)). It's faster, and explaining out loud works like rubber duck debugging. Dictation is also the fastest way to answer a prediction (see [Loops](../loops/README.md#the-base-loop)).

## Gates

tako has two kinds of gates:

- **Safety gates** (tool permissions, sandbox): tako sets each agent's [permission mode](../adrs/0013-permission-modes.md) and answers its prompts from one list of rules. A repo's own config runs only after you trust the repo, bots run in a sandbox, and only tako pushes. See [ADR 0014](../adrs/0014-trust-sandbox.md).
- **Learning gates** (predict, explain back): these are tako's job. See [Loops](../loops/README.md).

## Skills: you earn automation

When you repeat a kind of task, tako checks how well you know it:

- **3+ times and your predictions are good:** "You know this pattern. Turn it into a skill so arms do it alone?"
- **3+ times but you still miss a step:** "You still miss step X. One more time with a blank for you?"

Automation is a reward for learning.

## Pull requests

When you open a PR through tako, you first write a short summary of the change. The agent checks it against the diff and fixes mistakes. Then the summary becomes the PR description. You learn, and you get a good PR description.

tako works with GitHub and GitLab, through their own CLIs (`gh` and `glab`). GitLab calls a pull request a merge request. See [ADR 0009](../adrs/0009-git-hosts.md).

## Diffs as a story

tako shows a change in an order that makes sense: why → main change → side effects. Not file by file in alphabetical order.

Paste the link of someone else's pull request in the command palette, and tako shows it as a story too. It changes nothing in your folder. See [TDD 0011](../tdds/0011-git.md#a-pull-request).

## Respect flow

tako never interrupts you while you're typing fast or in a hurry. Learning prompts only show up in natural gaps: while arms run, or after a merge.

## Git

tako uses the git tools you already have. It doesn't build its own git client.

## Plans you can follow

When you don't know how to build something, tako splits the work into small tasks, easiest first. Each step builds on the one before, so you learn as you build.

## Knowledge library

Link repos and folders to tako. It indexes them, so you and your arms can search them fast. Arms search first, then answer with what they found. Search by meaning is off until you turn it on for a repo. See [Settings](settings.md#knowledge-library).

Every arm and bot knows the library exists, whatever agent runs it. tako tells the agent at the start of each session which sources are linked, and to search them first. It never writes this into your repo. See [ADR 0010](../adrs/0010-agent-context.md).

## Ask an agent

Every error in tako has an **Ask an agent** button: a failed schedule, a bot that crashed, a file that fails `tako check`, a failed push, an index that stopped.

1. You click **Ask an agent**.
2. tako opens a new session in the folder where the error happened, with the [debug loop](../loops/debug.md).
3. The first message is already written. It holds everything an agent needs to debug:
    - what failed, and when
    - the error message and the log or output
    - the command and its exit code
    - the files, repo, and folder involved
    - the steps that ran just before
    - the tako, agent, and OS versions
4. You read it, add what you know, and send it.
5. While arms look for the cause, you write your [hypothesis](../loops/debug.md).

tako removes secrets (tokens, passwords, keys) from the message before you see it.

## Menu bar

tako has a menu bar item. [Its menu](../../design/previews/delegate-to-a-bot/278-menu-bar.png) shows what needs you and what works, also while tako's window is closed.

- **The dots** next to the icon count the sessions and bots that work, up to five. An orange dot says that something needs you.
- **Needs you** lists permissions, sessions that wait for you, bots that are stuck, paused, or failed, and schedules that failed.
- **Working** lists each session and bot that works, and what it does now.
- **Click a line** to open it in tako. You answer a permission in its session, where you see the whole command.
- **Close the window** (Cmd+W): the menu bar item stays.
- **Quit** (Cmd+Q): closes the app and its menu bar item, without asking. Arms, bots, and schedules keep running in the background.
- **Stop all and quit**, in the menu bar menu: stops everything.
- **Practice**: while arms work, the menu shows one practice item. Click it to start a flash round with that item. Turn it off in [Settings](settings.md#general).
- **Updates** install only when nothing runs. Until then the menu says "Update ready".

When something needs you and the app is closed, you get a notification. See [ADR 0002](../adrs/0002-process-model.md).

## Schedules

Run scripts and jobs on a schedule, like cron jobs. A schedule runs no agent and costs no tokens. For work with a goal, use a [bot](bots/README.md), with a cron trigger if it must run at set times.

A schedule is one YAML file. When you create one, tako asks: global (`~/.tako/schedules/`) or repo (`.tako/schedules/`)?

```yaml
name: stale-branches
run: ts-node scripts/stale-branches.ts
cron: "0 9 * * 1"
```

**+ Schedule** on the [Schedules page](../../design/previews/delegate-to-a-bot/22-schedules.png) writes the file for you. Pick every hour, day, or week, or type a cron line. tako says in words when it runs next.

- **It runs with the app closed.** When the Mac slept through a time, the script runs once after it wakes, and the run says so.
- **The last run still works?** tako skips this one, and lists it as skipped.
- **You see the last 50 runs,** each with its output and exit code. tako removes secrets from the output. **Run now** starts a run, and **Stop** ends it.
- **A run failed?** The sidebar says "1 failed". Open the schedule to read why, or click **Ask an agent**.

A schedule runs as you, like cron, outside any sandbox. So a repo schedule runs only after you trust the repo, and starts off. Turn it on with its switch. One that you make in tako is on from the start. See [ADR 0018](../adrs/0018-bot-files.md#schedule-file).

## Bots

Assistants you give work to. Give a bot a goal, and it works until it's done. See [Bots](bots/README.md).
