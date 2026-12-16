# Workspace

tako must be a good place to work with agents, even with learning turned off. If it's only a learning tool, people leave when they're busy.

## Start a session

```sh
tako        # opens a new session in the current folder
```

tako keeps its own files in `~/.tako`: the learner model, loops, and arms.

tako has no projects. A session can work in several folders. See [Sessions](sessions.md).

## Bring your own agents

tako works with the coding agents you already use (Claude Code, Codex, …). It doesn't replace them.

tako is **agent-agnostic**. It reads skills and rules from open standards, not from one agent's folders:

| Level   | Where                                                                              |
| ------- | ---------------------------------------------------------------------------------- |
| User    | `~/.tako/skills/`                                                                  |
| Repo    | `AGENTS.md` and `.agents/skills/`, committed with the repo so the team shares them |

- Skills follow the [Agent Skills standard](https://agentskills.io): a folder with a `SKILL.md`.
- When you create a skill, tako asks: global or repo? See [Sessions](sessions.md#global-or-repo).
- tako shows the user's and the repo's skills in the UI. Every arm can use them, whatever agent runs it.
- tako also reads `~/.agents/skills/` and agent-specific folders (`~/.claude/skills`, `.claude/`, `.codex/`, …) so nothing is lost. It never writes there. It can offer to move them to the standard place.

## Editor

An editor inside tako, with LSP support, for when you want to write code yourself. It opens as a small window for quick edits. You can expand it to a full editor when the task needs it.

- **Go to definition** (Cmd+click), like VS Code.
- **Ghost prediction**: the agent shows its version of the next line as ghost text, but only **after** you type yours. You compare instead of just accepting.

## Dictation

Talk instead of typing. It's faster, and explaining out loud works like rubber duck debugging. Dictation is also the fastest way to answer a prediction (see [Loops](../loops/README.md#the-base-loop)).

## Gates

Keep two kinds of gates apart:

- **Safety gates** (tool permissions, sandbox): the agent you use already handles these. tako doesn't rebuild them. It shows their prompts in its UI.
- **Learning gates** (predict, explain back): these are tako's job. See [Loops](../loops/README.md).

## Skills: you earn automation

When you repeat a kind of task, tako checks how well you know it:

- **3+ times and your predictions are good:** "You know this pattern. Turn it into a skill so arms do it alone?"
- **3+ times but you still miss a step:** "You still miss step X. One more time with a gap for you?"

Automation is a reward for learning.

## Pull requests

When you open a PR through tako, you first write a short summary of what was done. The agent checks it against the diff and fixes mistakes. Then the summary becomes the PR description. You learn, and you get a good PR description.

## Diffs as a story

tako shows a change in the order it makes sense: why → main change → side effects. Not file by file in alphabetical order.

## Respect flow

tako never interrupts you while you're typing fast or in a hurry. Learning prompts only show up in natural gaps: while arms run, or after a merge.

## Git

tako uses existing git tools where they exist. It doesn't build its own git client.

## Plans you can follow

When you don't know how to build something, tako splits the work into small tasks, easiest first. It's the same way you learn by building smaller tasks: each step builds on the one before.

## Knowledge library

Link repos to tako. It indexes and embeds them, so you and your arms can search them fast (like RAG: search first, then answer with what was found).

## Schedules

Run scripts and jobs on a schedule, like cron jobs. For work with a goal, use a [bot](bots/README.md).

## Bots

Teammates you delegate work to. Give a bot a goal, and it works until it's done. See [Bots](bots/README.md).
