# 0014 The plan view and the compare view

**Status:** Accepted · 2026-12-21

## Context

tako shows a task's plan as small steps you approve, reorder, or skip. After the arms finish, it shows your guess next to what they did. This TDD plans both views, and the data they read from `takod`, for issue #41.

The loops that fill them come later: #43 runs loops, #47 plans the arms, and #53 builds Predict and Compare. This TDD fixes the shape they fill. It doesn't design them.

| Doc                                                                  | What it decides for this build                                                                              |
| -------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| [Plans you can follow](../product/workspace.md#plans-you-can-follow) | Small steps, easiest first. Each step builds on the one before                                              |
| [Base loop](../loops/README.md#the-base-loop)                        | Compare shows your guess next to the result                                                                 |
| [Read the prompt](../loops/README.md#read-the-prompt)                | The plan shows the intent, the area, and the stakes tako found. You change them, then go                    |
| [Pick a loop](../loops/README.md#pick-a-loop)                        | The first loop set wins: task, session, repo, you                                                           |
| [Feature loop](../loops/feature.md)                                  | A guess can be a list: "Which files will this touch?"                                                       |
| [Confidence](../learning/model.md#confidence)                        | Guessing, fairly sure, or certain                                                                           |
| [ADR 0004](../adrs/0004-code-views.md#diffs-as-a-story)              | A task across repos gets one diff story, in the order of the plan                                           |
| [ADR 0005](../adrs/0005-storage-search.md)                           | Files in `~/.tako` are the source                                                                           |
| [ADR 0006](../adrs/0006-system.md)                                   | tako removes secrets from text before it saves or shows it                                                  |
| [ADR 0016](../adrs/0016-model-settings.md)                           | Each arm shows its model and where it came from. You can change it before arms start                        |
| [TDD 0001](0001-token-use.md#interfaces)                             | `task.plan`, `task.start`, and the plan view: the arms and their models before Go                           |
| [TDD 0002](0002-takod.md#names)                                      | Method names, error codes, and `PROTOCOL`                                                                   |
| [TDD 0003](0003-storage.md#tako)                                     | What goes where in `~/.tako`                                                                                |
| [TDD 0005](0005-agents.md#session-state)                             | Session files, and the session state the sidebar groups by                                                  |
| [TDD 0008](0008-session-view.md)                                     | The session view, its thread, and the composer                                                              |
| [TDD 0009](0009-theme.md#rule-for-ui-tdds)                           | The shared parts, the color roles, and the rule for UI TDDs                                                 |
| [TDD 0011](0011-git.md#what-takod-exposes)                           | Git, the diff engine, and diff stories. See [What this needs from TDD 0011](#what-this-needs-from-tdd-0011) |

### Mockup screens

| Screen                                                              | What it shows                                                                                                                                                                                                                                                                    |
| ------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [10 Plan](../../design/previews/ship-a-feature/10-plan.png)         | A plan that waits. Your prompt, "Feature loop from sync-service's settings", and the plan card: numbered steps with a drag handle, a repo badge, and a size. One step says "moved up by you", and one is being added. **+ Step** and **Go**. On the right, the loop and its arms |
| [1 Workspace](../../design/previews/ship-a-feature/1-workspace.png) | The plan while arms work: "4 steps · sync-service first, then web", "2 of 4", and a mark per step. The guess card and the blurred diff belong to #53                                                                                                                             |
| [2 Compare](../../design/previews/ship-a-feature/2-compare.png)     | The compare card: "Close · 1 surprise", "You were fairly sure", why it matters, your guess, what the Writer did, **Got it**, and "Why a key?". In the diff, two pins: "Your guess ✓" and "✦ Surprise"                                                                            |

[Screen 18](../../design/previews/fix-an-error/18-debug.png) uses the compare card for a hypothesis. [TDD 0022](0022-learning-gates.md#evidence) builds its evidence. The shape here fits it.

[Ship a feature across repos](../../design/previews/ship-a-feature/README.md) has the rest:

- **56 to 60:** a skipped step, a step you edit, what tako found, a folded compare, and a gap.
- **169 to 172:** a plan an arm writes, a plan that stopped, a step you drag, errors, the plan after **Go**, and a composer that's off.
- **173 to 175:** the plan and the loop panel in a narrow window.
- **176:** more states of the compare card.
- **179 and 180:** a plan with no steps, and a pin whose line is gone.
- **184 to 186:** the **Loop** tab, when the session has a terminal, and what a repo changes in the loop panel.
- **187:** a top bar with no room.

### What exists today

Read in the code at commit `5fcce1d`:

- **No task, plan, or loop exists.** `task.plan` and `task.start` are only names in TDD 0001. You start each arm by hand.
- **The thread shows one arm's transcript** ([`transcript_view.rs`](../../crates/app/src/transcript_view.rs)). Its rows are the arm's entries, then a pause, a failure, and the arm chips.
- **The app ignores ACP's `plan` update,** the agent's own to-do list. A test holds that ([`transcript.rs`](../../crates/app/src/transcript.rs)).
- **The main area has no right pane.** Screens 1, 2, and 10 all have one, 580 px wide.
- **`session.get` and `session.changed` give the app everything about a session** ([`session.rs`](../../crates/protocol/src/session.rs)).
- **A session's state** comes from turns and open prompts only ([`state.rs`](../../crates/takod/src/sessions/state.rs)).
- **GPUI 0.3.0 has drag and drop:** `on_drag`, `drag_over`, and `on_drop` on any element. Its test context can send mouse moves, so a UI test can drag.
- **⌘↵ in the composer sends the text today:** gpui-base 1.0.0 emits `PressEnter { secondary: true }`, and the view sends on any Enter without Shift.

### What others do

| Tool                            | How it shows a plan                                                                                           | What we take                                                               |
| ------------------------------- | ------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| [ACP][acp-plan]                 | The agent sends the whole list on each change, and the client must replace its own. Only the agent changes it | Send the whole plan on each change. But you own tako's plan, not the agent |
| [Cursor plan mode][cursor-plan] | A Markdown plan you edit in chat or in the file. You click to build it                                        | You change it in place, or tell tako in the composer                       |
| [Kiro specs][kiro]              | A task list with live status. It runs tasks that don't depend on each other at the same time                  | A state per step. No dependencies yet: see [Options](#options)             |

## Goals

- Both views match screens 10 and 2 with sample data that came from `takod`, in light and dark (#41).
- You can add, edit, reorder, skip, and restore any step that hasn't started, with the mouse or the keyboard.
- **Go** approves the plan you saw. If it changed since, `takod` refuses.
- A plan and its compares survive a restart of the app and of `takod`.
- #43, #47, and #53 fill the views through [four functions](#for-the-loops) in `takod`, with no new screen.
- With no loop, the app looks the same as today.

## Non-goals

- **The loops:** how the Splitter writes steps, when a plan waits, which arms run, how a guess is judged, and what goes to the learner model. #43, #47, and #53 plan that.
- **The guess card and the hidden diff** in screen 1 (#53).
- **Changes to the loop, the arms, their models, or what tako found.** The loop panel shows them. #43 and #47 connect its controls.
- **The agent's own to-do list.** The app still ignores ACP's `plan` update.
- **The plans of older tasks.** `takod` keeps them on disk. The view shows the session's newest task.
- **The rest of screens 2 and 10:** the session title, the "You added api" card, **Open in terminal**, **Create PR**, the other tabs, and Activity.

## Design

```
 #43, #47, #53 (later)          the app
        │ fill                     ▲ session.get, task.changed
        ▼                          │
 ┌────────────── takod ────────────┴──────┐    task.change_plan
 │ tasks: change rules ── redact ── store │◄── task.start
 └───────────────────┬────────────────────┘    task.close_compare
                     ▼
   ~/.tako/sessions/<session>/task-1.yaml
```

A **task** is one piece of work in a session: your prompt, its **plan**, and its compares. The plan is everything you approve with **Go**: the loop, its arms, and the **plan steps**. This page says "step" for a plan step, and "stage" for a step of a loop.

### Parts

| Part                                                 | Where                                                              | Job                                                                                                    |
| ---------------------------------------------------- | ------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------ |
| Task types                                           | `crates/protocol/src/task.rs`                                      | `Task`, `Plan`, `Step`, `Compare`, the params, and `Compare::outcome`                                  |
| Change rules                                         | `crates/takod/src/tasks/change.rs`                                 | Apply one change to a plan, or refuse it. Pure                                                         |
| Task store                                           | `crates/takod/src/tasks.rs`, `tasks/file.rs`, `tasks/redaction.rs` | Keep each session's newest task. Redact it, write its file, and tell the app                           |
| Methods                                              | `crates/takod/src/task_methods.rs`                                 | `task.change_plan`, `task.start`, `task.close_compare`                                                 |
| Live task                                            | `crates/app/src/live_sessions.rs`                                  | The task of each session the app opened                                                                |
| Task rows                                            | `crates/app/src/task_rows.rs`, `thread_rows.rs`                    | Which rows of a task the thread shows, and in what order. `thread_rows` puts the arm's rows after them |
| Loop line                                            | `crates/app/src/loop_line.rs`                                      | Which loop runs, why, and what tako found                                                              |
| Plan card                                            | `crates/app/src/plan_card.rs`, `plan_card/`                        | The plan in each state, and every change to it. `order.rs` and `trouble.rs` are pure                   |
| Task controls                                        | `crates/app/src/task_controls.rs`                                  | The callbacks of [controls that wait for later issues](#until-the-loops-come)                          |
| Loop panel                                           | `crates/app/src/loop_panel.rs`                                     | Which loop runs, and its arms with their models. In the right pane while the plan waits                |
| Compare card                                         | `crates/app/src/compare_card.rs`                                   | The outcome, the reason, the two columns, and the buttons                                              |
| Pins                                                 | `crates/app/src/pins.rs`                                           | Find the diff line each pin sits on. Pure                                                              |
| Labels                                               | `crates/app/src/labels/task.rs`                                    | Every text built from the data, like "sync-service first, then web". Pure                              |
| Tag, step mark, All badge, drag handle, working mark | `crates/app/src/parts/`                                            | New [shared parts](0009-theme.md#shared-parts)                                                         |

The cards aren't shared parts: only the session view uses them.

### Data

One file per task: `~/.tako/sessions/<session>/task-<n>.yaml`. It holds the same shape the app gets. The file with the highest number is the newest task. Its `session` and `task` must match its path.

```yaml
task: task-1
session: retry
prompt: Add retry with backoff to the sync client. Don't send a write twice.
plan:
    state: approved
    revision: 4
    by: { name: Splitter, arm: splitter-1 }
    found: { intent: feature, area: src/sync/, known: false, stakes: low }
    loop:
        runs: feature
        levels:
            - { from: task, name: null }
            - { from: session, name: null }
            - {
                  from: repo,
                  name: feature,
                  repo: github.com/example/sync-service,
              }
            - { from: you, name: auto }
    arms:
        - stage: Write
          name: Writer
          repos: [github.com/example/sync-service, github.com/example/web]
          swaps: []
          model: { agent: codex, effort: high }
          model_from: arm
          off: null
    steps:
        - step: s3
          text: Add retry where it is safe
          repo: github.com/example/sync-service
          size: medium
          state: done
          changed: null
        - step: s4
          text: Show “Retrying…” in the web app
          repo: github.com/example/web
          size: small
          state: running
          changed: moved_up
compares:
    - compare: c1
      state: open
      step: s3
      by: { name: Writer, arm: writer-1 }
      question: Where will the retry go?
      confidence: fairly_sure
      guess:
          - { text: Only in push(), right: true }
      result:
          - { text: push(), surprise: false }
          - { text: a key per batch, surprise: true }
      why: "A retry can send the same write twice. The Writer added key: batch.id, so the server saves it once."
      follow_up: Why a key?
      practice_due: 2026-12-23
      pins:
          - {
                kind: guess,
                repo: github.com/example/sync-service,
                path: src/sync/client.ts,
                side: new,
                line: 41,
                text: "  const res = await withRetry(() => push(batch), {",
            }
          - {
                kind: surprise,
                repo: github.com/example/sync-service,
                path: src/sync/client.ts,
                side: new,
                line: 43,
                text: "    key: batch.id,",
            }
```

**Plan.** `null` until `set_plan` brings the first one.

| Field            | What                                                                                                                                                                                                                                                                                                                                                                                                |
| ---------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `state`          | `writing`: an arm still writes it. `stopped`: that arm ended before the plan was done. `waiting`: it waits for you. `approved`: you pressed **Go**                                                                                                                                                                                                                                                  |
| `revision`       | Goes up by 1 when you or an arm change the plan. **Go** sends the one you saw. A step that starts or ends doesn't raise it, and neither does **Go**                                                                                                                                                                                                                                                 |
| `by`             | The arm that wrote the steps: the name to show, and its arm ID. `null` when no arm did                                                                                                                                                                                                                                                                                                              |
| `found`          | What tako read from the prompt. `area` is `null` for the whole repo. `known` says if you know the area                                                                                                                                                                                                                                                                                              |
| `loop`           | `runs`: the loop that runs. `levels`: what each level sets, in order. The first one with a `name` is used                                                                                                                                                                                                                                                                                           |
| `arms`           | One row per arm: its stage, name, repos, model, and the level the model came from. `swaps` lists each `repo` that runs its own arm, with the arm's `name`. `arm_file` is the name of its file. `off` is `null`, `session`, `you` for everywhere, `not_needed` when Auto left it out, or `repos`, with the IDs of the repos whose settings turned it off. See [An arm that's off](#an-arm-thats-off) |
| `stakes_went_up` | `null`, or the `name` of the arm and the `path` of the file that turned the task high stakes                                                                                                                                                                                                                                                                                                        |
| `steps`          | In order. Empty when the loop has no Splitter: the plan is then only the loop and its arms                                                                                                                                                                                                                                                                                                          |

**Step**

| Field     | What                                                                           |
| --------- | ------------------------------------------------------------------------------ |
| `step`    | An ID that stays the same when you reorder                                     |
| `text`    | One line, like "Wrap push() in withRetry()"                                    |
| `repo`    | One repo ID, or `null` for every repo: the badge says "All"                    |
| `size`    | `small`, `medium`, `large`, or `null`. The Splitter guesses it                 |
| `state`   | `waiting`, `running`, `done`, or `skipped`                                     |
| `changed` | Your last change to it: `added`, `edited`, `moved_up`, `moved_down`, or `null` |

**Compare**

- **`guess` and `result` are lists,** so one shape holds a pick ("Only in push()"), a list of files, and a hypothesis that's half right.
- **A gap** has an empty `guess`, and `confidence` is `null`.
- **`state`** is `open` until **Got it** or the session's next task, then `closed`.
- **`step`** is `null` for a compare on the whole plan.
- **The outcome isn't stored.** `Compare::outcome` works it out, so the app and #53 always agree:

| Outcome       | When                                               | Tag                  | The card starts |
| ------------- | -------------------------------------------------- | -------------------- | --------------- |
| `right`       | Every part of the guess is right, and no surprise  | "Right"              | Folded          |
| `close`       | Some of the guess is right, or it missed something | "Close · 1 surprise" | Open            |
| `surprise`    | No part of the guess is right                      | "1 surprise"         | Open            |
| `gap`         | No guess                                           | "Gap"                | Open            |
| `not_checked` | The Coach gave no verdict, so `not_checked` is set | "Not checked"        | Open            |

- **The number** in the tag counts the surprises in `result`, and is at least 1 when no part of the guess is right.
- **`was_found`** is set when no arm changed a file, or in the debug loop. Then the card says "What the Tester found", not "What the Tester did".
- **`pins`** mark lines in the diff. `text` is the line itself, so the app can find it again after an edit.
- **`practice_due`** is the day the practice item comes back, or `null`.
- **One compare per task** is the default ([Risks](../planning/risks.md#friction)). The list allows more, like one on the plan and one on the diff.

### Interfaces

Changes to what exists:

| Change                                        | What it adds                                                                                                                                                   |
| --------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `session.get` and `session.changed`           | `task`: the session's newest task, or `null`                                                                                                                   |
| `session.list` and `session.state`            | `waits_for`: `permission`, `plan`, `loop`, `compare`, or `null`, so the sidebar can say why a session needs you. With several, the first in this order wins    |
| [Session state](0005-agents.md#session-state) | A plan that waits or stopped, a loop that waits for you or stopped, or an open compare, makes a session `needs_you`. A compare where you guessed right doesn't |

New messages:

| Name                 | Kind         | Params                        | Result or payload                                                                                   | Built in |
| -------------------- | ------------ | ----------------------------- | --------------------------------------------------------------------------------------------------- | -------- |
| `task.changed`       | Notification |                               | `session`, `task`: the whole task                                                                   | #41      |
| `task.change_plan`   | Request      | `session`, `task`, `change`   | `{}`. `task.changed` follows                                                                        | #41      |
| `task.start`         | Request      | `session`, `task`, `revision` | `{}`. Approves the plan. The loop goes on from here ([TDD 0019](0019-arms-and-loops.md#the-runner)) | #41      |
| `task.go_on`         | Request      | `session`, `task`, `words`    | `{}`. **Continue** at a gate, or **Go on** after a stop                                             | #43      |
| `task.close_compare` | Request      | `session`, `task`, `compare`  | `{}`. **Got it**                                                                                    | #41      |
| `task.plan`          | Request      | #47 decides                   | The task, with its plan                                                                             | #47      |

`change` has a `kind`:

| `kind`          | Fields                       | What it does                                                                                |
| --------------- | ---------------------------- | ------------------------------------------------------------------------------------------- |
| `add`           | `text`, `repo`, `after`      | Adds a step after the step `after`, or first when it's `null`                               |
| `edit`          | `step`, `text`, `repo`       | Changes its text and its repo                                                               |
| `move`          | `step`, `after`              | Moves it                                                                                    |
| `skip`          | `step`                       | Leaves it in the plan, marked. No arm runs it                                               |
| `restore`       | `step`                       | Brings back a step you skipped                                                              |
| `use_steps`     |                              | Makes a [stopped plan](#a-stopped-plan) wait for you with the steps it has                  |
| `loop`          | `name`                       | Runs another loop in place of this one ([TDD 0019](0019-arms-and-loops.md#change-the-loop)) |
| `try_again`     |                              | Starts a new arm that writes the plan, for a [stopped plan](#a-stopped-plan)                |
| `intent`        | `intent`                     | Changes the intent. In Auto, it picks the loop again                                        |
| `known`         | `known`                      | Says if you know the area                                                                   |
| `stakes`        | `stakes`                     | Sets the stakes                                                                             |
| `add_arm`       | `stage`, `arm_file`          | Starts an arm Auto left out                                                                 |
| `leave_out_arm` | `stage`, `arm_file`          | Leaves an arm out                                                                           |
| `arm_model`     | `stage`, `arm_file`, `model` | Sets the arm's model. `null` takes yours away                                               |

- **You can change a step until it starts,** before **Go** and after. While an arm still writes the plan, you can't: the arm's next steps would replace your change. A [stopped plan](#a-stopped-plan) takes only `add`, `use_steps`, and `try_again`, and the kinds for the loop and its arms.
- **No step moves above one that has started,** and none is added there. A skipped step that comes back keeps its place, even above one that has started. It runs next.
- **`changed` stays** when you skip or restore a step, or drop it where it was.
- **The kinds from `loop` on, except `try_again`,** work until **Go**. They hold for this task, and never change a file. An arm that has started can't change: `-32023` with `arm_started`.
- **Every change to a plan goes one way,** so `task.start` carries none.

| Code     | Name             | When                                                                                                                                                                                                                                            | `data`                                                                    |
| -------- | ---------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------- |
| `-32004` | Not found        | The session, task, step, or compare doesn't exist                                                                                                                                                                                               | `kind`, `id`                                                              |
| `-32602` | Invalid params   | An empty `text`, a `repo` that isn't in the session, an `after` that is the step itself, or no step to run                                                                                                                                      | `field`: `text`, `repo`, `after`, or `steps`                              |
| `-32023` | Plan changed     | New. The step has started, `revision` is old, or the plan's state doesn't allow it: **Go** needs `waiting`, `use_steps` and `try_again` need `stopped`, `add` needs any state but `writing`, and the other changes need `waiting` or `approved` | `reason`: `step_started`, `revision`, or `state`                          |
| `-32038` | Loop can't start | `arm.start` or a change to `loop` names a loop that can't start                                                                                                                                                                                 | `loop`, `why` ([TDD 0019](0019-arms-and-loops.md#a-loop-that-cant-start)) |
| `-32039` | Loop changed     | `loop.change` has the hash of an older text                                                                                                                                                                                                     |

`-32022` isn't used anymore. If another TDD takes `-32023` first, this one takes the next free code.

`PROTOCOL` goes up once. All three programs ship together, so #43, #47, and #53 can still change these fields. Only the file on disk lasts: `takod` skips a task file it can't read and logs it, like a session file.

#### For the loops

`takod`'s task store has four functions for later issues. Each one redacts, saves, and sends `task.changed`. The store sets the IDs of tasks and compares, and raises the plan's `revision`. The last three get `-32004` for a task that isn't the newest one.

| Function                               | Who calls it                                                                        |
| -------------------------------------- | ----------------------------------------------------------------------------------- |
| `add_task(session, prompt)`            | #47, for a new prompt. It closes the last task's open compares, and returns the ID  |
| `set_plan(session, task, plan)`        | #47 for the loop and arms, #43 for the Splitter's steps. Returns the new `revision` |
| `set_step(session, task, step, state)` | #43, as arms start and finish a step                                                |
| `add_compare(session, task, compare)`  | #53, only after your guess is in, so the result never leaks. Returns the ID         |

`set_plan` takes the `revision` the caller last saw, or 0 for the first plan. If the plan changed since, it gets `-32023` with `revision`, and nothing changes. So an arm can't write over a change of yours.

The runner takes the next `waiting` step from the store each time. So a step you skip or move mid-run counts at once.

#### A stopped plan

A plan is `stopped` when the arm in `by` ended before the plan was done. `takod` sets it when that arm stops, fails, or restarts. It also does when it loads a plan that was `writing`, because nothing writes it after a restart. The plan keeps the steps it has, and its `revision` goes up. The session moves to Needs you, as "Plan waiting for you".

There are three ways out:

| You press           | What happens                                                                                                                                           |
| ------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **Use these steps** | `task.change_plan` with `use_steps`. The plan waits for you with the steps it has                                                                      |
| **+ Step**          | `task.change_plan` with `add`. The plan waits for you, with your step in it. If the arm wrote no step, `by` becomes `null`: the steps are yours        |
| **Try again**       | `task.change_plan` with `try_again`. A new Splitter starts. The old steps stay until its first step replaces them. If it can't start, you lose nothing |

- **While an arm still writes,** `takod` refuses all of them.
- **Go then starts the loop** at the stage after the plan, even when the Splitter failed.
- **A late step** from the arm that ended never lands: it comes with an old `revision`, so `set_plan` refuses it.

The diff story needs the order of the repos ([TDD 0011](0011-git.md#across-repos)). `Plan::repo_order` returns it: each repo once, in the order of the steps that aren't skipped. A step for every repo names none, so it adds none.

### The plan view

The task's rows come first in the thread: your prompt, the loop line, and the plan card. Then come the selected arm's transcript, the arm chips, and the compare card. With no arm yet, the thread shows only the task's rows, in place of "What are we working on?".

**The loop line,** like screen 10: "**Feature loop** from sync-service's settings. /debug changes it for this task." It names the level that chose the loop:

| Level   | Text                               |
| ------- | ---------------------------------- |
| Task    | "picked for this task."            |
| Session | "picked for this session."         |
| Repo    | "from sync-service's settings."    |
| You     | "from your settings."              |
| Auto    | "picked by Auto from your prompt." |

Under it, "tako found" and three chips, like [screen 58](../../design/previews/ship-a-feature/58-plan-found.png): the intent, the area with "new area" or "you know it", and the stakes. Each chip is a menu until **Go**, like [screen 234](../../design/previews/build-your-own/234-change-what-tako-found.png). The loop line shows only while the plan waits for you.

**The card while the plan waits:**

- **Head:** "Plan", "by the Splitter · easiest step first", and "Waiting for you" in `soon`. With no arm in `by`, it says "by you".
- **A step:** the drag handle, its number, the repo badge, the text, and its size. After a change of yours, it says what you did in place of the size: "moved up by you", "moved down by you", "edited by you", or "added by you".
- **Reorder:** drag a step by its handle. A line shows where it lands. The card keeps the dropped order until `task.changed`.
- **Edit:** click a step. Its text becomes a field, and its badge a dropdown of the session's repos and "All repos". Enter saves, Esc cancels.
- **Hidden characters** show in a step, an arm's name, and a repo's name, like `<U+200B>`, before **Go** and after, the same way as in [a permission prompt](0008-session-view.md#permission-prompts). A field keeps the exact text, with a line under it: "This step has hidden characters: Send a<U+200B> key". The loop line and the loop panel show them too: in a loop's name, an arm's name, its stage and model, and the area tako found.
- **Add:** **+ Step** opens an empty field after the step with the focus, or at the end. It has the repo of the step before it: "New step for api. Enter saves. Esc cancels.", or "New step for every repo."
- **Skip:** hover or focus a step, and **Skip** shows on the right. A skipped step stays in its place, crossed out, with "skipped by you · **Undo**".
- **Go** sits in the card's foot and in the top bar, where it always has room ([TDD 0008](0008-session-view.md#when-the-top-bar-runs-out-of-room)). With every step skipped, it's off, with "Every step is skipped. Undo one, or add a step."
- **Keyboard:** Tab and ⇧Tab go through the steps and the [buttons](0008-session-view.md#tab-and-the-buttons). ⇧Tab in the composer goes back to the buttons under the steps, then to the last step. ⌥↑ and ⌥↓ move a step, Enter edits it, ⌫ skips or restores it. ⌘↵ is **Go** when the composer is empty. With text in it, ⌘↵ sends the text, as today.
- **The composer** says "Tell tako what to change in the plan…". It sends to the arm in `by`, with `arm.prompt`. When that arm has stopped, the composer is off: "The Splitter has stopped. Change the plan above, then press Go." ([screen 172](../../design/previews/ship-a-feature/172-plan-composer-off.png)). With no such arm: "Press Go to start, or add a step above."

**A change that fails** shows one line under the card, until your next change ([screen 170](../../design/previews/ship-a-feature/170-plan-waiting-states.png)). It's `soon` when you only need to look again, and `error` when tako couldn't do it. See [Errors](#errors).

**A plan with no steps,** like [screen 179](../../design/previews/ship-a-feature/179-plan-no-steps.png). It waits for you with no arm in `by`, because the loop runs without the Splitter:

- **The head** says "no steps", and the card says "This task runs without the Splitter, so the plan has no steps. The Writer starts when you press Go." It names the first arm of the Write stage that isn't off.
- **The foot** says "Want steps anyway? Add your own." **Go** works.
- **Your first step** makes it a normal plan, "by you".
- **After Go,** the thread shows no plan card.

It isn't a [stopped plan](#a-stopped-plan) with no steps. There, an arm should have written them, so **Go** is off.

**The card after Go,** like screens 1 and 2:

- **Head:** "Plan", "4 steps · sync-service first, then web" from `Plan::repo_order`, and "2 of 4": done steps, out of the steps that aren't skipped. With skipped steps: "5 steps, 1 skipped · sync-service first, then web".
- **A step:** its mark, a small repo badge, and the text. The running step is in `label`, the others in `body` and `muted`.
- **A step that hasn't started** changes on hover or focus, like [screen 171](../../design/previews/ship-a-feature/171-plan-after-go.png). The handle takes the place of its mark, and **Skip** shows on the right. Nothing else moves. You drag, edit, and skip it as before **Go**.

**While an arm writes it,** the card shows the steps so far, with no handles ([screen 169](../../design/previews/ship-a-feature/169-plan-being-written.png)). The head says "3 steps so far", and the foot "The Splitter is writing the plan. You can change it when it's done." **Go** in the top bar is off.

**When that arm stops,** the head says "Stopped", and the foot "The Splitter stopped before the plan was done." with **Use these steps** and **Try again**. With no step yet, it says "The Splitter stopped before it wrote a step.", with **+ Step** in place of **Use these steps**.

**The loop panel** fills the right pane while the plan waits, like screen 10. It has two tables:

- **Which loop runs:** the four levels, each with its loop and who set it. The used one is marked "← used".
- **The arms this loop runs:** each with its stage, its name, and its model label from [TDD 0008](0008-session-view.md#model-label-and-picker). A model with no name says "Codex default".

**Each arm's row has its controls,** like [screen 234](../../design/previews/build-your-own/234-change-what-tako-found.png):

- **The model** opens the model picker, for this task only. Then the row says "for this task", and **Undo** takes it away.
- **Remove** leaves the arm out. **Add** starts one that says "not needed". The Writer has no **Remove**, and an arm that has started has no controls.

**When the stakes go up** while arms work, a card under the strip says "High stakes now", and which arm changed which file.

**When a repo swaps an arm,** the row names both, and says "api swaps in its own reviewer." When two do, it says "Reviewer · 2 repos use their own", and below it "rust-reviewer in api, ui-reviewer in web". From three on, that line is "rust-reviewer in api, and 2 more" ([screen 186](../../design/previews/ship-a-feature/186-loop-tab.png)).

**In a pane under 460 px,** each model goes under its arm's name ([screen 175](../../design/previews/ship-a-feature/175-plan-smallest-two-panes.png)).

**In a narrow window,** the tabs are **Thread** and **Loop** while the plan waits ([screens 173](../../design/previews/ship-a-feature/173-plan-narrow.png) and [174](../../design/previews/ship-a-feature/174-loop-panel-narrow.png)). The usual tabs come back after **Go**.

**With a terminal in the session,** the pane keeps its tabs, and the panel is the first one: **Loop**, **Diff**, **Terminal**, and **Files** ([screen 184](../../design/previews/ship-a-feature/184-plan-terminal-open.png)). In a narrow window, **Thread** comes before them ([screen 185](../../design/previews/ship-a-feature/185-plan-terminal-open-narrow.png)).

- **When a plan starts to wait,** or you open its session, **Loop** is selected.
- **A terminal you open** shows in its tab, with the others next to it.
- **Close the last terminal,** and only the loop panel is left.
- **After Go,** only **Loop** leaves. The tab you see stays open. If that was **Loop**, you see **Diff**, and in a narrow window **Thread**.

#### An arm that's off

Its name is gray, and it doesn't run in this plan.

- **Off for this session:** the row says "off for this session", with **Undo**.
- **Off in a repo or everywhere:** the row says "off in sync-service's settings" or "off everywhere", with **Turn on** ([screen 236](../../design/previews/build-your-own/236-turn-on.png)). A small menu asks where: in one repo, in all of them, or everywhere. When it fails, a red line under the arms says why, until you try again or the arm is on.
- **When one of several repos turns an arm off,** the arm doesn't run for that repo, and still runs for the others. So `repos` leaves that repo out, and `off` stays `null`. `off` names repos only when no repo is left. It then names all of them, and `repos` keeps them too.
- **Off in several repos:** the row names each one under the arm's name: "off in the settings of sync-service and web" ([screen 216](../../design/previews/ship-a-feature/216-compare-loop-last-texts.png)).

### The compare view

- **Head,** on `ice`: the outcome's tag, "You were fairly sure", and "Space side by side". A gap says "No guess" in place of the confidence.
- **Reason first:** "Why it matters", in `message`.
- **Two columns:** "Your guess", with a ✓ when it was right, and "What the Writer did". With one part, a surprise gets a ✦. Several parts that aren't files read as one line, like "push() + a key per batch".
- **Several files** show as a list, one per line, like [screen 176](../../design/previews/ship-a-feature/176-compare-states.png). The files you got right come first in both columns, so they sit side by side. A ✓ marks each right guess, a ✦ each surprise, and a wrong guess is `muted`. After 5 files comes **Show 3 more**. A long path is cut at its start.
- **It's a list** when your guess has several parts, or when every part of the result is a path.
- **Not checked,** like [screen 242](../../design/previews/ship-a-feature/242-not-checked.png): the head is on `subtle` with a gray tag. One line says that the Coach couldn't check your guess, and no part has a mark.
- **Folded,** it's one row: the head. Space folds and opens the card that has the focus, and so does a click on the head. An open compare gets the focus when it arrives, unless you're typing. An empty composer isn't typing.
- **Never red.** A miss is a surprise, in tako blue ([Design research](../../design/research.md#what-to-avoid)).
- **Got it** calls `task.close_compare`. The card folds, and the session stops needing you. A closed compare opens again, with no **Got it**.
- **The follow-up,** like "Why a key?", sends that text to the arm in `by` with `arm.prompt`, and selects the arm. It's off when the arm works, stopped, or is attached.
- **"✦ Saved for practice in 2 days"** comes from `practice_due`. It counts days on your calendar: "today", "tomorrow", then "in 2 days".
- **"Close" has no count** when the arm did less than you guessed ([screen 216](../../design/previews/ship-a-feature/216-compare-loop-last-texts.png)).
- **An error** shows under the card, in red: "tako couldn't close the compare: …", or "tako couldn't ask the Writer: …". It goes away with the next thing you do on the card.
- **Click a column,** and the diff scrolls to the place of its first pin. In a narrow window, the **Diff** tab opens.

**Pins** sit on the right edge of a diff line, as in screen 2: "Your guess ✓" filled, "✦ Surprise" with an outline. gpui-component's `Diff` view has no slot there, only a row under a line. So a pin sits in a row of its own under its line, in the line's color. The row moves the lines below it down by 26 px, and the library draws a thin line above and below it. Two pins on one line share the row.

A folded or closed compare keeps its pins, as in [screen 59](../../design/previews/ship-a-feature/59-compare-folded.png). The next task's pins replace them. A pin in a folded part of the diff shows once you open that part. "Your guess" has its ✓ only when some of the guess was right.

To place a pin, `pins.rs` looks at the file in the diff now:

1. The line at `line` still has the same `text`: put it there.
2. If not, use the nearest line on that side with the same `text`.
3. No such line: put it on the file's header, as below.
4. The file isn't in the diff, or tako has no lines for it, like a file that's too big: leave the pin out. The card still says it all.

A pin on the file's header ([screen 180](../../design/previews/ship-a-feature/180-pin-line-gone.png)):

- **Its place** is left of the counts, or of "Writer is on it". Your guess comes first.
- **It says "· line gone"** after its name. With little room, both pins drop that part, and pointing at one shows "This line isn't in the diff anymore." Only after that, the path is cut at its start.

### The sidebar

`waits_for` picks the session's [status line](0008-session-view.md#permission-prompts), in blue: "Plan waiting for you", or "Compare ready · Writer on web". The second part names the arm of the open compare and the repo of the step that runs now. The app knows it once you open the session.

### What this needs from TDD 0011

[TDD 0011](0011-git.md#what-takod-exposes) covers all of these. The plan view needs only the first one. Without the rest, the compare card still works, with no pins.

1. **A right pane** in the session view, 580 px wide in a 1440 px window, with tabs. It can show one other view in place of its tabs.
2. **One diff per repo for the task,** in the pane's Diff tab. It names a file by worktree and path. A task has one worktree per repo, so a pin's repo ID and path name one file.
3. **Lines by side and number:** old or new, counted from 1, with the line's text in the app's memory.
4. **A row under a line, and a slot on a file's header,** for the pins.
5. **A way to scroll** to a file and a line.
6. **A signal when the diff changes,** so the pins move with it.
7. **Deleting a session** also deletes `~/.tako/sessions/<session>/`.

If the pane isn't there when step 6 of the [Plan](#plan) starts, that step builds it empty, at the right of the thread.

### Until the loops come

A loop creates the task (#43). A prompt with no loop has none, and its session looks as before: no plan card, no compare, no new page.

The build also works on sample data that goes the real way, through `takod`:

- **Three sample task files** in `crates/testkit/fixtures/tasks/`: `plan-waiting.yaml` (screen 10), `plan-running.yaml` (screen 1), and `compare-open.yaml` (screen 2). `tako_testkit::sample_task(name)` reads one.
- **Socket tests** put one in a temp home and start `takod` on it. `takod` has no test-only method.
- **UI tests and `make previews`** give the same samples to `FakeTakod`.
- **By hand:** put a session file and a sample in a `TAKO_HOME` folder, and run `takod` and the app on it. **Go** approves the plan, and nothing starts.

#43 connected **Change**, **Pick another loop**, and **Undo**. #47 connected the menus of what tako found, the controls of each arm, and **Try again**.

### Look

From `design/mockups.figcraft`, frames 10, 1, and 2. Sizes in px.

| Part                 | Size and roles                                                                                                                                                       |
| -------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Plan card            | Radius 10, `raised`, `border`. Head and foot on `subtle`, padding 10 14                                                                                              |
| Step that waits      | 36 high, padding 10 14 10 10, gap 10. Handle and number in `muted`, text in `body`, size in `small` `muted`. On `subtle` when you point at it                        |
| Step you drag        | `active` border, radius 6, the card shadow. Handle and number in `tako_blue_text`. Its old place fades. The line where it lands: 2 high in `active`, with a 7 px dot |
| Step you edit        | On `ice`, padding 10 14 12 50. The field has an `active` border                                                                                                      |
| Step after **Go**    | 24 high, no gap. Mark 10, repo badge 14. On `fill` with radius 5 when you point at it                                                                                |
| Loop panel           | Padding 28, 14 between. Tables like the plan card, rows 29 and 36. The used level on `ice` in `tako_blue_text`                                                       |
| Compare card         | Radius 12, `raised`, `border`. Head on `ice`, padding 12 16. Columns on `subtle` with a `border`, padding 10 12, 8 between. Foot on `subtle`                         |
| Tag (new part)       | Padding 3 8, full radius. Filled: `tako_blue_text` on `ice_strong`. Outline: `tako_blue_text` on `background`, with a `tako_blue` border                             |
| Step mark (new part) | Done: ✓ in `success`, or a `success` dot while its compare is open. Running: a `tako_blue` ring. Waiting: a `border_strong` ring. Skipped: a dash in `muted`         |

These text pairs are new on `contrast::TEXT_PAIRS`. All pass AA:

| Text             | On       | Light | Dark  |
| ---------------- | -------- | ----- | ----- |
| `soon`           | `subtle` | 4.81  | 9.95  |
| `tako_blue_text` | `raised` | 8.42  | 8.00  |
| `success`        | `raised` | 5.02  | 9.43  |
| `text`           | `subtle` | 16.97 | 15.11 |
| `text`           | `ice`    | 16.68 | 15.00 |

### Flow: change a plan and go

1. #43 calls `set_plan` with the Splitter's steps and `state: waiting`. `takod` saves the file, and sends `task.changed` and `session.state` with `needs_you` and `waits_for: plan`.
2. The sidebar moves the session to Needs you: "Plan waiting for you". The thread shows the card.
3. You drag step 3 above step 2. The app sends `task.change_plan` with `{kind: move, step: s3, after: s1}`.
4. `takod` checks that the step hasn't started, moves it, sets `changed: moved_up`, and raises `revision` to 2. `task.changed` brings the new plan.
5. You press ⌘↵. The app sends `task.start` with `revision: 2`. `takod` sets `approved`. The card changes to its running look, and the right pane to its tabs.

### Errors

| What fails                             | What you see                                                                                                                                                                        |
| -------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `-32023`, `arm_started`                | "This arm already started." It shows in the composer                                                                                                                                |
| `-32023`, `step_started`               | "That step already started. You can still change the steps after it." The card shows the plan as it is now                                                                          |
| `-32023`, `revision` or `state`        | "The plan changed after you looked at it. Look again, then press Go."                                                                                                               |
| `-32004`, `-32602`, or any other error | "tako couldn't save step 4: api isn't in this session anymore. Pick another repo." Other errors show their own message after the colon. A field you edit stays open, with your text |
| The same errors for the other changes  | "tako couldn't", then what you tried: "add the step", "move step 2", "skip step 2", "bring back step 2", "use these steps", or "start the plan"                                     |
| `takod` can't write the task file      | The change holds until `takod` restarts. `takod` logs it, as for a session file                                                                                                     |
| A task file doesn't parse              | The session shows no task. `takod` logs it, and leaves the file alone                                                                                                               |
| The link to `takod` drops              | The banner. After a reconnect, `session.get` brings the task again                                                                                                                  |

## Options

| Option                                                | Verdict                                                                                                                          |
| ----------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| **One task shape with the plan and the compares**     | **Chosen.** One message and one file. Both views always show the same moment                                                     |
| A plan and a compare apart, each with its own methods | No: two stores and two notifications for one piece of work, that must agree                                                      |
| **One file per task, beside the session file**        | **Chosen.** Each change writes a few KB. Old tasks stay for the thread to show later                                             |
| Tasks inside the session file                         | No: every step change rewrites every old task                                                                                    |
| SQLite                                                | No: SQLite is a cache ([ADR 0005](../adrs/0005-storage-search.md)). Delete it, and your plan is gone                             |
| **One change per call, with step IDs**                | **Chosen.** `takod` applies it to the plan as it is now, so a step that starts meanwhile breaks nothing                          |
| The app sends the whole plan back                     | No: it would overwrite a step's state that changed while you dragged                                                             |
| Changes sent with `task.start`, as TDD 0001 says      | No: they'd live only in the app until **Go**. Quit, and they're lost. The Splitter wouldn't see them either                      |
| **Fill the views from `takod`'s own task**            | **Chosen.** You can change the plan, and it knows repos, arms, and models                                                        |
| Show ACP's `plan` update in the plan card             | No: it's the agent's list. You can't change it, and its entries have no repo. It would show arms' to-dos as if you approved them |
| **No dependencies between steps**                     | **Chosen.** Steps run in order. You know why you moved one                                                                       |
| A dependency graph, like Kiro                         | Not now: the Splitter would need to write it, and the card to draw it                                                            |
| **Sample files that `takod` loads**                   | **Chosen.** The tests cover the file, the socket, and the view. No test code ships                                               |
| A `task.sample` method for development                | No: a method in the shipped protocol that no user needs                                                                          |

## Checks

- **Speed:**
    - `task.changed` redraws two cards, and nothing else in the thread. A plan has a handful of steps, so it needs no virtual list.
    - A change is one small file write in `takod`. The drag itself never waits for `takod`.
    - `takod` reads one small task file per session when it starts, since the session state needs it. It holds them in memory after that. The app's start still makes one `session.list` call, so it stays inside the 300 ms [speed budget](../adrs/README.md#speed-budget) `[AI INFERRED]`.
- **Security and privacy:**
    - Agents write the steps, the reason, and the pins' lines, so they can hold a secret. The store redacts every text field before it saves or sends the task. IDs and the names of arms and loops stay, since `takod` looks things up by them.
    - Agent text shows as plain text, never as Markdown with links.
    - The files stay in `~/.tako`. Nothing leaves your Mac.
- **Tests:**
    - **Unit, change rules:** each kind, on a step in each state. A move above a started step, an empty text, a repo that isn't in the session. The revision goes up once per change.
    - **Unit, types:** `Compare::outcome` for a pick, a list of files, a half-right guess, and no guess. `Plan::repo_order` with a skipped step and an "All" step. Each sample file reads and writes back the same.
    - **Unit, app:** each label, and each of the four pin rules.
    - **Golden files:** the new messages, and `session.get` with a task.
    - **Socket:** `takod` starts on each sample. `session.get` returns the task, and `session.list` says `needs_you` with `waits_for`. Change the plan, restart `takod`, and the change is there. `task.start` with an old revision gets `-32023`. `task.close_compare` makes the session `done`. A sample token in a step comes out as `[REDACTED]`, in the message and in the file.
    - **UI, with `FakeTakod`:** drag a step, and check the `move` call. The same with ⌥↑. Edit, add, skip, and undo. ⌘↵ sends `task.start` with the revision, but sends the text when the composer has some. An error keeps the field open. Space folds the compare card. **Got it** sends `task.close_compare`, and the follow-up sends `arm.prompt`. A session with no task looks as it did.
    - **Visual:** see the last plan step.

## Plan

Each step ships on its own and leaves tako working. All of it is #41.

| Step | What ships                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| ---- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1    | **Mockups and docs.** Draw what screens 10 and 2 don't show: a skipped step, a step you edit, what tako found under the loop line, a folded compare, and a gap. The user approves the drawings before a step builds them. Update TDDs 0001, 0002, 0003, 0005, and 0008 with the new messages, files, and states. TDD 0001's "plan preview" becomes "plan view"                                                                                                                                                                                  |
| 2    | **`takod`.** The task types, the store, the change rules, the methods, `waits_for`, and the sample files. Unit, golden, and socket tests. No screen changes                                                                                                                                                                                                                                                                                                                                                                                     |
| 3    | **Trait, fake, and sidebar.** The new calls on `Takod` and `FakeTakod`, the task in `LiveSession`, and "Plan waiting for you" and "Compare ready" in the sidebar                                                                                                                                                                                                                                                                                                                                                                                |
| 4    | **Shared parts.** The tag, the step mark, and the "All" badge, on the parts sheet and in TDD 0009's table. The new contrast pairs                                                                                                                                                                                                                                                                                                                                                                                                               |
| 5    | **Plan card,** with the loop line. Every state, every change, and **Go**                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| 6    | **Loop panel,** in the right pane                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 7    | **Compare card**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| 8    | **Pins.** Needs the diff view from TDD 0011 (#37). If that's late, this step waits, and the steps around it don't                                                                                                                                                                                                                                                                                                                                                                                                                               |
| 9    | **Side-by-side check.** `make previews` gets `10-plan` and `2-compare`, and `1-workspace` gets its plan. Compare them with [screen 10](../../design/previews/ship-a-feature/10-plan.png), [screen 1](../../design/previews/ship-a-feature/1-workspace.png), [screen 2](../../design/previews/ship-a-feature/2-compare.png), and the drawings from step 1, in light and dark, with the [visual check](0009-theme.md#visual-check). The agent lists the differences, and the user signs off. Expected: what the [Non-goals](#non-goals) leave out |

## Open

Nothing.

What @andresousadotpt decided on 2026-12-28:

- **[Screen 236](../../design/previews/build-your-own/236-turn-on.png):** an arm that's off in a repo or everywhere has **Turn on** in the Loop tab, with a menu that asks where.

What @andresousadotpt decided on 2026-12-27:

- **Screen 234:** the menus of what tako found, and **Add**, **Remove**, and **Undo** on each arm.
- **A loop with no arm that writes,** like research, shows no plan card and no **Go**. Nothing waits for you there.
- **The urgent loop has no Go,** though its Writer writes ([TDD 0019](0019-arms-and-loops.md#the-default-loops)).

What @andresousadotpt decided on 2026-12-26:

- **A folder badge shows the arm's branch,** like `tako/retry`. The branch that's checked out in the folder can be out of date.
- **An arm that several repos turned off** names all of them in its row.
- **[Screen 216](../../design/previews/ship-a-feature/216-compare-loop-last-texts.png) is approved:** **Close** with no count, the error lines of the compare card, and the row of an arm that several repos turned off.
- **"✦ Saved for practice today" and "✦ Saved for practice tomorrow"** are approved ([The compare view](#the-compare-view)).

What @andresousadotpt decided on 2026-12-21:

- **Go holds only the arms that write.** The arms that only read, like the Reader and the Splitter, start at once. #83 writes it into the loop files. The shape works either way: a plan can wait, be approved, and wait again.
- **Changes to arms and models also go through `task.change_plan`,** so there's one way to change a plan.
- **A task is one file,** `~/.tako/sessions/<session>/task-<n>.yaml`, deleted with the session. The learner model keeps its own results, so they outlive it.
- **You can change a step after Go,** until it starts. The [explore loop](../loops/explore.md) needs it: you reorder and skip as you learn.
- **An open compare puts the session under Needs you,** until **Got it** or the session's next task. A compare where you guessed right doesn't: it needs no reading. A compare never sends a notification, as [Settings](../product/settings.md) says for guesses.
- **The green dot on step 3 in screen 2** means done, with an open compare. **Got it** turns it into a ✓.
- **Space folds and opens the compare card.** A right guess starts folded, like [screen 59](../../design/previews/ship-a-feature/59-compare-folded.png).

What @andresousadotpt decided on 2026-12-24:

- **A [stopped plan](#a-stopped-plan) puts the session under Needs you.** It waits for you like any other plan.

What @andresousadotpt decided on 2026-12-23:

- **The Loop tab** shows only when the session has a terminal ([screens 184](../../design/previews/ship-a-feature/184-plan-terminal-open.png) and [185](../../design/previews/ship-a-feature/185-plan-terminal-open-narrow.png)).
- **A repo that changes an arm** is named in its row ([screen 186](../../design/previews/ship-a-feature/186-loop-tab.png)).
- **A pin may move the lines below it down,** in a row of its own.
- **A pin whose line is gone** sits on the file's header ([screen 180](../../design/previews/ship-a-feature/180-pin-line-gone.png)).
- **The words of each error** are the ones in [Errors](#errors).

What @andresousadotpt decided on 2026-12-24:

- **The loop panel shows hidden characters too,** and so does the loop line.

## Sources

Read on 2026-12-21.

- The tako code at commit `5fcce1d`: [`crates/app/src`](../../crates/app/src), [`crates/takod/src`](../../crates/takod/src), [`crates/protocol/src`](../../crates/protocol/src), and [`crates/testkit/src`](../../crates/testkit/src)
- The mockups: `design/mockups.figcraft` (`document.json`: frames "10 Plan", "1 Workspace", and "2 Compare", with their notes), and screens 1, 2, 10, 11, and 18 in [`design/previews/`](../../design/previews/README.md)
- [Design research](../../design/research.md): the compare idea, and no red for a wrong guess
- ACP agent plan: https://agentclientprotocol.com/protocol/v1/agent-plan
- `agent-client-protocol-schema` 1.25.0, `src/v1/plan.rs` (`Plan`, `PlanEntry`): https://docs.rs/agent-client-protocol-schema/1.25.0
- GPUI 0.3.0, `src/elements/div.rs` (`on_drag`, `drag_over`, `on_drop`) and `src/app/test_context.rs` (`simulate_mouse_move`): https://crates.io/crates/gpui/0.3.0
- gpui-base 1.0.0, `src/input/base/state.rs` (`PressEnter`, `submit_on_enter`): https://crates.io/crates/gpui-base/1.0.0
- Cursor plan mode. The Cursor docs URL redirects here: https://docs.grok.com/build/agents-window/agent/plan-mode
- Kiro specs: https://kiro.dev/docs/specs/
- Issues #37, #41, #42, #43, #46, #47, #49, #52, #53, #54, #82, #83, and #85

[acp-plan]: https://agentclientprotocol.com/protocol/v1/agent-plan
[cursor-plan]: https://docs.grok.com/build/agents-window/agent/plan-mode
[kiro]: https://kiro.dev/docs/specs/
