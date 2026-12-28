# 0020 What the arms did

**Status:** Accepted · 2026-12-28

## Context

You start arms and look away. When you come back, you want to know what each one did, without reading its thread. [Screen 1](../../design/previews/ship-a-feature/1-workspace.png), [screen 2](../../design/previews/ship-a-feature/2-compare.png), and [screen 11](../../design/previews/ship-a-feature/11-diff-story.png) draw this as an **Activity** list under the diff. No doc said how it works ([#213](https://github.com/andresousadotpt/tako/issues/213)).

[Screen 237](../../design/previews/ship-a-feature/237-activity.png) draws the states those screens leave out.

What's there already:

- `takod` sees every tool call of an arm, but keeps them in memory only. After a restart, they come back only when the agent loads its old session ([TDD 0005](0005-agents.md#acp-client)).
- An arm in a loop ends with a [handoff](../adrs/0017-handoffs.md). Its Summary says what the arm did, in the arm's words.
- The [usage log](0001-token-use.md#data) already gets one line per turn. It never holds text from an arm, so Activity can't go there.

## Goals

- You see what every arm of a session did, and when, in one list.
- The list is the same after `takod` restarts.
- tako never says something it doesn't know, like "tests pass".
- No model call and no tokens.

## Non-goals

- **One row per tool call.** The thread has them. A turn can have hundreds.
- **Activity across sessions.** The sidebar shows each session's state.
- **Search or filters.** A session has tens of rows, not thousands.

## Design

### A row

One row is one turn of one arm. The row changes while the arm works, and stays when the turn ends.

| Part | What                                                                           |
| ---- | ------------------------------------------------------------------------------ |
| Time | When the turn started. When it ends, the time it ended                         |
| Name | The arm's name in the loop, like "Writer". Outside a loop, its ID              |
| Repo | The badge of the arm's repo. None when the turn touched several repos, or none |
| Text | What the arm does or did                                                       |

The text comes from the first line that fits:

| The turn                    | Text                                                                 | Color |
| --------------------------- | -------------------------------------------------------------------- | ----- |
| Asks you something          | "asks to run: pnpm test sync"                                        | Amber |
| Is paused                   | "paused: Claude Code limit, until 14:00"                             | Amber |
| Runs                        | The title of its newest tool call, like "editing src/sync/client.ts" | Text  |
| Failed                      | "failed: The agent quit."                                            | Red   |
| You stopped it              | "stopped by you, +3 −0 in client.ts"                                 | Muted |
| Ended, and it changed files | "done, +9 −2 in client.ts", or "in 2 files"                          | Muted |
| Ended, with a handoff       | "done: " and the first sentence of its Summary                       | Muted |
| Ended, and it only read     | "read 19 files in 2 repos"                                           | Muted |
| Ended, and none of these    | "done"                                                               | Muted |

An arm of the current stage that waits for another one has a gray row at the end, with no time. It isn't a turn, so tako doesn't save it.

### Actions

An action is one tool call. The count on the list and next to the arm chips is the session's total. It doesn't count your prompts or an arm's text.

### Above the PR summary

"All 5 steps done." comes from the plan. Under it is the first sentence of the Tester's Summary, with its name in front: "Tester: All 14 tests pass." So you see that the arm says it, not tako. The Tester is any arm of the loop's test stage. When none said anything, it says "No arm ran the tests."

### Parts

- **`activity` in `takod`** builds each row from what the arm's runner already sees: the turn's start and end, tool calls, and failures.
- **`activity::turn_lines`** counts the lines a turn changed. It writes the worktree as a git tree when the turn starts and when it ends, and compares the two. The objects go in a temp folder, so the repo gets none. The first tree is written while the prompt goes out, so the agent never waits for it. It takes about 70 ms in tako's own repo, and about 220 ms in one with 80,000 files. An agent needs longer than that to make its first edit.
- **`activity` in the app** draws the list, folded and open, the count next to the chips, and the line above the PR summary. What an arm asks, why it's paused, and what it waits for come from the state the app has already. So those texts are never out of date, and `takod` doesn't save them.

### Data

`~/.tako/sessions/<session>/activity.jsonl`, append only. A turn adds a line when it starts and one when it ends, both with the same `turn` number. The last one counts:

```json
{
    "turn": 3,
    "at": "2026-12-28T12:08:11Z",
    "arm": "writer-1",
    "arm_file": "writer",
    "name": "Writer",
    "repos": ["github.com/acme/sync-service"],
    "actions": 6,
    "state": {
        "is": "ended",
        "how": "done",
        "files_read": 4,
        "changed": {
            "files": 1,
            "only_file": "src/sync/client.ts",
            "added": 9,
            "removed": 2
        },
        "says": null
    }
}
```

- **`state`** is `works`, with what the arm `does`, or `ended`. `how` is `done`, `failed`, or `stopped`.
- **`only_file`** is the path when the turn changed one file.
- **`says`** is the first sentence of the Summary, or the reason of a failure. `takod` removes secrets, then cuts it at 200 characters.
- **It goes with the session.** Deleting the session deletes the file.
- **A turn that runs when `takod` stops or crashes** has a first line and no last one. It shows as "failed: takod stopped."

### Interfaces

| Name               | Kind         | What                                                                             |
| ------------------ | ------------ | -------------------------------------------------------------------------------- |
| `activity.list`    | Request      | `session`. Returns `rows`. The app adds up their `actions` for the total         |
| `activity.changed` | Notification | `session`, and the `row` that's new or changed. At most 4 times a second per arm |

### UI

- **Under the diff,** the list shows 5 rows, then it scrolls. Rows go by the time they show, so the newest is last. The list follows it while you're at the end.
- **A click on the title** folds the list to one line: the row that needs you, or else the newest one. It stays that way in every session until you quit the app. In a window under 1,180 px, the list starts folded.
- **A click on a row** shows that arm's thread, at the start of that turn.
- **"14 actions" next to the chips** shows the Diff tab with the list open. It hides when the chips need the room.
- **Before the first turn,** there's no list and no count.

### Errors

| What fails                           | What you see                                           |
| ------------------------------------ | ------------------------------------------------------ |
| `takod` can't write `activity.jsonl` | The rows show until `takod` restarts. The log says why |
| A line of the file is broken         | The other rows show                                    |
| The turn is no longer in the thread  | A click shows the arm's thread, at the end             |

## Options

| Option                                     | Verdict                                                                            |
| ------------------------------------------ | ---------------------------------------------------------------------------------- |
| **One row per turn**                       | **Chosen.** Few rows, and each one says how the turn ended                         |
| One row per event, as screens 1 and 2 show | No: the Tester has two rows there, "waits" and "asks". Only the newest one is true |
| One row per tool call                      | No: hundreds of rows, and the thread has them                                      |
| **The first sentence of the Summary**      | **Chosen.** The arm wrote it already, so it costs nothing                          |
| Ask a model for one line per turn          | No: it costs tokens, and you wait                                                  |
| **A file per session**                     | **Chosen.** The list is whole after a restart, and goes away with the session      |
| Build it from the threads                  | No: `takod` has no threads after a restart until each agent starts again           |

## Checks

- **Speed:** a session's list draws in one frame with 1,000 rows. `takod` reads the worktree only when a turn starts and ends, not on each edit.
- **Security and privacy:** `says`, tool call titles, and paths go through `tako-redact`. Hidden characters show as marks, as in the thread. The file stays in `~/.tako`.
- **Tests:** with the fake agent, one test per row of the text table, the list after a restart, a crash during a turn, two arms at the same time, and a broken line. In the app: 5 rows then scroll, fold and open, a click on a row, and the count when there's no room.

## Plan

1. **Rows in `takod`.** `activity.jsonl`, `activity.list`, and `activity.changed`.
2. **The list in the app,** folded and open, and the count next to the chips.
3. **The line above the PR summary.**
4. **Side-by-side check** against screens 1, 2, 11, and 237, in light and dark.

## Open

Nothing.

What @andresousadotpt decided on 2026-12-28:

- **This TDD and [screen 237](../../design/previews/ship-a-feature/237-activity.png):** one row per turn, kept after a restart. A click on a row opens that arm's thread.
- **The Tester's words carry its name** above the PR summary. tako never says itself that the tests pass.

## Sources

- [Figma Make](https://mobbin.com/screens/5cb94511-5290-4d22-bb48-0ce98cd5dcdc), read on 2026-12-28: one line per thing the agent did, like "Explored 2 files" and "Editing index.css".
- [Databricks](https://mobbin.com/screens/3b1e2801-5c47-4730-a7f6-f7875ce7aeb1), read on 2026-12-28: a run's event log, with the time, the task, and the message on each row.
