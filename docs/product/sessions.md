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

## A task across repos

When a session has several repos:

- **Worktrees.** Each repo gets its own worktree and branch. Arms never touch your working tree.
- **Rules.** An arm follows the `AGENTS.md` and skills of the repo it's editing.
- **Splitter.** Splits the work by repo, in order: "API change first, then the client".
- **Reader.** Looks across every repo in the session.
- **Tests.** The Tester can build and run several repos together.
- **Diffs as a story.** One story for the whole task: why → API change → client update.
- **Pull requests.** One PR per repo, linked to each other, with a merge order. Your summary covers the whole task. Each PR gets its own part.

## What's global, what's per repo

Without projects, everything is either global or belongs to a repo. tako knows a repo by its git remote, so the same repo in two folders is one repo.

| Thing                                 | Scope                                       |
| ------------------------------------- | ------------------------------------------- |
| [Learner model](../learning/model.md) | Global. What you know goes with you.        |
| Knowledge map                         | Per repo. Each repo has its own fog of war. |
| Skills and rules                      | Per repo, plus your user-level ones         |
| [Bots](bots/README.md)                | Global or per repo                          |

## No arm limits

Run as many arms as you want, in as many sessions as you want. tako shows what runs, and you can stop any arm.
