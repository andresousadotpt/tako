# Sessions

tako has no projects. It's a harness: you open sessions, and each session works in one or more folders.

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

You can also add a folder from the UI while the session runs.

## Open in a terminal

Every session can move to plain Claude Code in a terminal, with the same history and worktrees. No lock-in.

```sh
tako attach add-retry   # opens the session "add-retry" in your terminal
```

Come back to tako any time. The session stays the same in both places.

## A task across repos

When a session has several repos:

- **Worktrees.** Each repo gets its own worktree and branch. Arms never touch your working tree.
- **Rules.** An arm follows the `AGENTS.md` and skills of the repo it's editing.
- **Splitter.** Splits the work by repo, in order: "API change first, then the client".
- **Reader.** Looks across every repo in the session.
- **Tests.** The Tester can build and run several repos together.
- **Diffs as a story.** One story for the whole task: why → API change → client update.
- **Pull requests.** One PR per repo, linked to each other, with a merge order. Your summary covers the whole task. Each PR gets its own part.

## Where files live

`~/.tako` is the one source of truth. tako knows a repo by its git remote, so the same repo in two folders is one repo.

| Thing                                                     | Where                                         |
| --------------------------------------------------------- | --------------------------------------------- |
| [Learner model](../learning/model.md), notes, bot memory | `~/.tako`                                     |
| Brain map, business knowledge, learning debt              | `~/.tako`, per repo                           |
| Repo settings: learning dial, default loop                | `~/.tako`, per repo                           |
| Skills, arms, loops, bots                                 | `~/.tako` (yours) or the repo (team's)        |

tako writes to a repo only when you ask it to.

### Global or repo

When you create a skill, arm, loop, or bot, tako asks where it goes:

- **Global**: only yours, in `~/.tako`. Works in every repo.
- **Repo**: shared with the team, committed with the repo.

| Thing  | Global            | Repo              |
| ------ | ----------------- | ----------------- |
| Skills | `~/.tako/skills/` | `.agents/skills/` |
| Arms   | `~/.tako/arms/`   | `.tako/arms/`     |
| Loops  | `~/.tako/loops/`  | `.tako/loops/`    |
| Bots   | `~/.tako/bots/`   | `.tako/bots/`     |

In a repo, tako uses both: yours and the repo's. The UI marks global ones with "(global)", so you can tell them apart when two have the same name.

## No arm limits

Run as many arms as you want, in as many sessions as you want. tako shows what runs, and you can stop any arm.
