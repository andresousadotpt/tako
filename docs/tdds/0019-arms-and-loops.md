# 0019 Arms and loops from files

**Status:** Accepted · 2026-12-27

## Context

tako loads arms and loops from files, and runs a loop's stages in order. This TDD plans the loader, the runner, and how you pick a loop. It's for issues #42 to #46.

[ADR 0024](../adrs/0024-arm-and-loop-files.md) holds the fields of both files. These docs decide the rest:

| Doc                                                | What it decides for this build                           |
| -------------------------------------------------- | -------------------------------------------------------- |
| [Arms](../product/arms.md)                         | The nine default arms, the writing rule, and `replaces`  |
| [Loops](../loops/README.md)                        | The base loop, Auto, and which loop wins                 |
| [ADR 0013](../adrs/0013-permission-modes.md#rules) | The rule types, and rules for one arm                    |
| [ADR 0016](../adrs/0016-model-settings.md)         | Which model an arm runs on                               |
| [ADR 0017](../adrs/0017-handoffs.md)               | What one arm passes to the next                          |
| [TDD 0001](0001-token-use.md)                      | Prompts, handoffs, cache warm, and which arms Auto picks |
| [TDD 0006](0006-gates.md#repo-trust)               | A repo's files run only after you trust the repo         |
| [TDD 0014](0014-plan-compare.md#for-the-loops)     | The plan, its steps, and the functions the runner calls  |

**Mockup screens:** [13 Arms](../../design/previews/build-your-own/13-arms.png), [14 Loop canvas](../../design/previews/build-your-own/14-loop-canvas.png), [10 Plan](../../design/previews/ship-a-feature/10-plan.png), [186 Loop tab](../../design/previews/ship-a-feature/186-loop-tab.png), [226 A loop while it runs](../../design/previews/build-your-own/226-loop-running.png), [227 Arms and loops, more states](../../design/previews/build-your-own/227-arms-and-loops-states.png), [228 Arms of a repo you don't trust](../../design/previews/build-your-own/228-arms-not-trusted.png), and [232 Edit a loop on the canvas](../../design/previews/build-your-own/232-edit-on-the-canvas.png).

## Goals

- You add an arm or a loop by saving a file. It shows in tako in under 1 second, with no restart.
- An arm with `replaces: reviewer` runs in every loop where the Reviewer ran.
- `/debug` at the start of a prompt runs the debug loop.
- Arms in one stage run at the same time, when they only read.
- An arm never does more than its `tools` allow, on every shipped agent.
- When `takod` restarts for an update, the loop goes on where it was.
- A change on the canvas leaves every other line and comment of the file as it was.

## Non-goals

- **The learning stages.** `predict`, `compare`, and `keep` are in [TDD 0022](0022-learning-gates.md).
- **Which arms Auto needs.** The rules are in [TDD 0001](0001-token-use.md#planner).
- **Conditions and branches in a loop.** One way forward, and one way back with `on_fail`.
- **A loop inside a loop.** The explore loop's last step starts a new task with the feature loop.
- **Sharing by link** and **building an arm by chat** (screen 13). They come after M4.

## Design

```
 ~/.tako/arms, loops ──┐
 .tako/arms, loops ────┼─► definitions ──► pick a loop ──► plan (TDD 0014)
 shipped files ────────┘   (parse, check)                    │
                                                             ▼
           steps, results ◄── tako's MCP tools ◄── arms ◄── runner
                                                             │
                                          task-<n>-run.yaml ◄┘
```

### Parts

| Part          | Where in `takod`                   | Job                                                                 |
| ------------- | ---------------------------------- | ------------------------------------------------------------------- |
| Definitions   | `definitions/`                     | Reads arm and loop files, checks them, and finds one by name        |
| Shipped files | `crates/takod/arms/`, `loops/`     | The nine default arms and the default loops, built into `takod`     |
| Arm rules     | `rules/`                           | Turns an arm's `tools` and `permissions` into rules                 |
| Loop choice   | `loops/choice.rs`                  | Finds the loop for a prompt. Pure                                   |
| Runner state  | `loops/run.rs`                     | Decides what runs next, from what just ended. Pure                  |
| Runner        | `loops/runner.rs`                  | Starts arms, passes handoffs, and saves the run                     |
| Before Go     | `loops/before_go.rs`               | Changes the loop while the plan waits, and shows which arms are off |
| Cache warm    | `loops/cache_warm.rs`              | Lets the first of the same arms fill the cache                      |
| Loop tools    | `mcp/loop_tools.rs`                | `step_add` and `result_set`                                         |
| History       | `mcp/history.rs`, `git/history.rs` | Who changed a path most, and its newest commits                     |

### Definitions

`takod` reads the shipped files, `~/.tako`, and each folder's `.tako/`. It reads the files again each time it needs them, so an answer is never out of date.

- **A repo's files count only after you trust the repo.** `takod` reads them from your folder, never from an arm's worktree. So an arm can't change its own limits.
- **The trust question** shows an arm's `model`, `tools`, `permissions`, `replaces`, and `stage`, and a loop's `stages`.
- **A broken file** is left out. Its row on the Arms and loops page shows the error, and `tako check` prints it. The next nearest file with that name takes its place.
- **A name nobody has:** a loop with `arms: [reveiwer]` doesn't start. A repo's loop can name the shipped arms, yours, and the repo's own. A red box over the composer says why, and at which line.

### The default arms

| Arm        | `tools`                               | Runs in             |
| ---------- | ------------------------------------- | ------------------- |
| Splitter   | `read`, with `output: plan`           | Plan                |
| Reader     | `read`                                | Read                |
| Researcher | `read`, `fetch`                       | Read                |
| Writer     | `read`, `edit`, `run`, `fetch`, `mcp` | Write               |
| Tester     | `read`, `edit`, `run`                 | Test                |
| Reviewer   | `read`                                | Review              |
| Skeptic    | `read`, `run`                         | Review              |
| Coach      | `read`                                | The learning stages |
| Scribe     | `read`                                | The learning stages |

You edit a default arm by saving your own file with its name. **Edit** on screen 13 makes that copy in `~/.tako/arms/`.

### Tools

An arm can use only what its `tools` list names. tako holds that in three places:

1. **The agent's tools.** tako can't remove a tool over ACP. So for each word the list leaves out, it sends the names in the profile's [`deny.tools`](../adrs/0003-agents.md#deny) with the deny rules ([deny hand-off](0006-gates.md#deny-hand-off)).
2. **The permission gate.** It refuses every request of a type the list leaves out, before it looks at any rule. An `allow` rule can't lift that.
3. **The mode.** An arm without `edit`, on an agent whose profile has no `deny.tools.edit`, always runs in Read only. A switch of the session's mode doesn't change it.

| Agent       | An arm without `edit`                                                  |
| ----------- | ---------------------------------------------------------------------- |
| Claude Code | Has no `Edit`, `Write`, or `NotebookEdit` tool                         |
| Codex       | Runs in Read only mode. The agent's own sandbox then stops every write |

- **Codex in Read only** also can't use the network. A Researcher on Codex has only the agent's own web search. Its chip says "Read only".
- **An arm with `run` but no `edit`,** like the Reviewer, can still change a file with a command on Claude Code. Its commands go through the gate, like any other arm's.
- **An arm with `edit` but no `run`** can still run a command in Codex's sandbox without asking ([ADR 0013](../adrs/0013-permission-modes.md#commands-in-the-agents-sandbox)). The Arms and loops page warns about it, next to the arm's tools.
- **Without `mcp`,** the arm gets none of your MCP servers, only tako's. The profile's `without_mcp` keeps the agent from loading its own servers, and the gate refuses calls to them. Codex has no `without_mcp`, so there only the gate holds.
- **`permissions`** in an arm file count only for that arm. A deny rule from any file still wins.
- **In the agent's own CLI** (`tako attach`), the agent's own permissions count, not the arm's limits. You're the one who types there.
- **Saved with the arm.** The session file keeps the arm's limits. A restart keeps them, and an edit to the arm file changes only the next arm.
- **Which file.** The repo's comes first, if you trust the repo, then yours, then the shipped one. A file with an error is skipped. Then `replaces` counts once: the repo's wins over yours, and two in one place replace nobody.
- **Not tried yet:** if a subagent of Claude Code keeps the arm's deny list. Its docs don't say.

### Pick a loop

[Task, session, repo, then you](../loops/README.md#pick-a-loop). The first one that's set wins.

- **Task:** the prompt's first word is `/` and a loop's name. tako takes the word out of the prompt. When no loop has that name, the agent gets the text as it is. `/auto` goes past the other levels for one task.
- **Session:** `loop` in the session file.
- **Repo:** `default_loop` in the repo's settings. With several repos, the first one that sets it.
- **You:** `default_loop` in `settings.yaml`. It's `auto` until you change it.

**Auto** takes the loop whose `intent` is the one tako read. The nearest file wins: the repo's, yours, then the shipped one. [The rules](../loops/README.md#read-the-prompt) read the prompt in `crates/takod/src/loops/read_prompt.rs`. The learning intent takes the `learning` loop. When no loop fits, one arm starts with no loop.

### Start a loop

`arm.start` stays the one entry point ([TDD 0005](0005-agents.md#interfaces)). The app calls it for each new prompt, and `takod` picks the loop.

1. **No loop runs in the session.** `takod` picks one for the prompt. With a loop, it makes the task and the run, and starts the first stage. The reply names the first arm of that stage.
2. **A loop runs already.** The prompt starts one arm with no loop, next to the run. A prompt that names a loop is refused, because one session runs one loop at a time.
3. **`arm_file` or `worktree_of` is set.** You asked for one arm, so no loop starts.
4. **The loop can't start.** `takod` answers with `-32038` and makes nothing: no task, no worktree. See [A loop that can't start](#a-loop-that-cant-start).
5. **A loop that starts with a gate** can't start either, because nobody would have worked yet.

**What the thread shows.** An arm's prompt also holds tako's rules, its role, and the handoffs. The thread shows only your words. An agent that loads an old session sends the whole prompt back, so `takod` finds your words in it then too.

### Change the loop

**Change** in the loop line and **Pick another loop** open the same menu: the loops from `loop.list` that can run, with the repo's name after a repo's own. The menu marks the one that runs.

- **Before Go,** the app sends `task.change_plan` with `{kind: loop, name}`. `takod` first checks that the new loop can start. If it can't, the old loop and its plan stay.
- **Then** it saves a new plan and a new run, stops the old loop's arms, and starts the first stage. The new arms work in the same worktrees. The old steps go.
- **After Go,** it's refused with `-32023`.

### A loop that can't start

`-32038` holds `loop`, the loop choice, and `why`: `every_arm_is_off`, `broken_file` with the file's error, or `other`.

- **Your prompt stays in the composer.** Over it, the app shows which loop it was, why, **Pick another loop**, and **Open file**.
- **Pick another loop** there sends the same prompt with the new loop's name in front.
- **Every arm is off while the plan waits:** a card takes the plan card's place, and **Go** is off. `takod` refuses `task.start` too. Turn an arm on, and the plan is back.

### The runner

`takod` copies the loop into the run when it starts. An edit to the file changes the next run, not this one.

1. Take the next entry of the list.
2. **A stage:** leave out the arms that are off, that Auto doesn't need, or whose `when` doesn't match. With none left, skip the stage.
3. Start the rest at the same time, each with its [prompt](0001-token-use.md#prompt-builder).
4. Wait until every arm's turn has ended, with nothing left in its queue. So you can still talk to an arm before the loop goes on.
5. **A gate:** wait for you.
6. After the last entry, the run is done. You review the diff.

**Worktrees.** A loop uses one worktree per repo. The first arm that starts there makes it, and every later arm works in the same one. It's named after the loop's first arm with `edit`, like `tako/retry/writer-1`.

- **Only one arm writes at a time** ([TDD 0005](0005-agents.md#worktrees)). An arm with `edit` or `run` waits for its turn. Arms that have neither take no write lock, so they run at the same time.
- **`per: step`** gives each arm its own worktree, so arms can test several ideas at once.
- **At most 4 arms of such a stage work at once.** The others wait, and their steps show as waiting. One starts each time an arm ends, also when it fails or you stop it. When you stop the session, the waiting ones don't start. Work that comes back to the stage waits for room in the same way.
- **With no repo,** arms work in the folder or the scratch folder, and take turns there ([TDD 0017](0017-no-repo.md#where-an-arm-works)). With `per: step`, they take turns too.
- **Once you add a folder of yours,** a loop works there, not in the scratch folder.

**Steps.** An arm with `edit` takes the next waiting step, does it in one turn, and takes the next. With `per: repo`, it takes the steps of its repo. A step for every repo is done when each repo's arm has done it. With no step waiting, the arm gets the whole task in one turn. With `per: step`, each arm keeps its own step.

**Handoffs.** An arm gets the full handoffs of the stage before it. From earlier stages, it gets only Decisions and Files. So the choices stay, and the prompt stays short. After a stage that writes, tako also saves the diff to `.tako/handoffs/changes.diff` and names it, because a Reviewer with only `read` can't run `git diff`.

**What each step changed.** After a stage with `per: step`, tako saves the diff of each arm's own worktree in the loop's worktree, like `.tako/handoffs/tester-2.diff`. The arms of the next stage get each file's name with its step. So the Writer can take over the test that shows the bug. Nothing merges by itself. Like in every diff that tako hands over, secrets and files that a rule hides are left out.

**No decisions.** `takod` marks an arm in `task.changed` when it's done, a later stage comes after it, and its Decisions are empty or say "None". Its chip then says "No decisions", and its card says "It handed over no decisions.", like [screen 233](../../design/previews/build-your-own/233-no-decisions.png).

**The diff story.** An arm with `edit` also writes `.tako/handoffs/story.yaml`, which says which files to read first ([TDD 0011](0011-git.md#the-diff-story)). tako doesn't ask for it in a [plain folder](0017-no-repo.md), in a stage with `on_fail`, or when each step has its own worktree.

### Your words at a gate

At a **check** gate, the card has a field when an arm works after it, like in [screen 231](../../design/previews/build-your-own/231-gate-your-words.png). What you write goes along with **Continue**.

- **Who reads it:** the arms of the next stage. `write_to` names them, from the plan. With no arm before the next gate or the end, there's no field.
- **In the prompt,** your words come right after the handoffs. An arm that runs again gets only what's new.
- **It's saved** in the run as `words`, so an arm still gets it after a crash.
- **In the thread,** your words stay under the strip, with the names of the arms that got them.
- **When the loop can't go on,** your text stays in the field. `takod` refuses words that nobody would read.

### What arms tell tako

tako's MCP server gets two tools. An arm's token decides which ones it sees ([TDD 0007](0007-mcp.md)).

| Tool         | Parameters             | Who gets it                             | What it does                              |
| ------------ | ---------------------- | --------------------------------------- | ----------------------------------------- |
| `step_add`   | `text`, `repo`, `size` | An arm with `output: plan`              | Adds a step. You see it at once           |
| `result_set` | `passed`, `why`        | Every arm in a stage that has `on_fail` | Says if the work passed, and what's wrong |

Both tools never ask for permission, in every mode, because they change only the loop. A deny or an ask rule of yours still wins, like `mcp(tako/step_add)`.

- **A wrong call** gets an error that says what to fix, so the arm can call again.
- **No step:** the plan is [stopped](0014-plan-compare.md#a-stopped-plan), and you add steps or try again.
- **No result** counts as passed. The arm's chip says "No result", and you still review the diff.

### Read the git history

An arm without `run`, like the Reader, can't run `git log`. So it gets one more tool, `history`.

- **Parameters:** `path`, from the arm's folder or absolute, and `limit`, the most commits to list. The default is 20.
- **It answers** with the 5 people who changed the path most, and its newest commits: the ID, the date, the author's name, and the title. It counts the last 1,000 commits of the path. It never gives an email address.
- **It stays in the session's folders,** and follows your read rules, like `read`.
- **It never asks for permission,** like tako's `search` and `read` ([TDD 0007](0007-mcp.md#takos-mcp-server)).

### Back to an earlier stage

When any arm of a stage says it didn't pass, the run goes back to `back_to`.

1. The arms of that stage get `why` as a new prompt, in the same agent session. So the Writer still knows what it did.
2. Every stage from there runs again.
3. After `max` times, the loop stops and shows you the last `why`.

### When a loop stops

| Why                                                  | What you do                                                                           |
| ---------------------------------------------------- | ------------------------------------------------------------------------------------- |
| An arm failed                                        | **Start again** on the arm ([TDD 0005](0005-agents.md#start-again)). The loop goes on |
| You stopped an arm                                   | **Go on** without it, or send it a prompt                                             |
| No source shows what you want to learn               | Pick another topic ([TDD 0028](0028-learning-session.md#errors))                      |
| It went back `max` times                             | **Go on** to the next stage, or tell the Writer what to change                        |
| `takod` restarted for an update                      | Nothing. The loop goes on when the session opens                                      |
| `takod` crashed during a turn, or between two stages | **Go on** runs the stage's unfinished arms again                                      |

The other arms of the stage finish first. A stopped loop puts the session under Needs you. **Stop all** in the top bar stops the arms, and the loop waits for **Go on**.

### Turn an arm off

`arms_off` is a list of names, in three places. Off in one of them is off.

| Where                   | From screen 13       |
| ----------------------- | -------------------- |
| The session file        | **For this session** |
| The repo's settings     | **In sync-service**  |
| `~/.tako/settings.yaml` | **Everywhere**       |

The plan lists an arm that's off, with where: `off` is `session`, `repos`, or `you`. In the loop panel, **Undo** turns one on again for the session, and **Turn on** does it for a repo or everywhere ([screen 236](../../design/previews/build-your-own/236-turn-on.png)). The switch on the page works for all three.

An arm that replaces another has its own switch. When it's off, the arm it replaced runs again.

### The Arms and loops page

`arms_page` in the app draws both tabs from `arm_file.list` and `loop.list`. It asks again when a file, a switch, or a repo's trust changes.

- **Show** starts on the repo of the session you came from. With no session, it's the repo you used last.
- **One row per name.** The nearest file hides the others with its name, as in a loop. A file with an error always has its own row.
- **Stage** comes from the arm's `stage`. Without one, it's each stage that names the arm, or the arm it replaces.
- **Agent and model** are the arm's or the loop's own. Without one, they're yours, with "from you".
- **New arm** writes a short example that only reads. **New loop** copies the stages of a loop you pick. The file goes in `~/.tako` or in the repo. An arm opens in your editor, and a loop on the canvas.
- **Copy** opens the same form. A copy with a new name leaves out `shown_name`, `replaces`, and `intent`, so it never takes the place of the first one.
- **Edit** on an arm opens your file or the repo's. For a default, it first makes your own copy with the same name, in `~/.tako`. **Edit** on a loop opens the [canvas](#the-canvas-page).
- **In a repo you trust, a new file needs no trust question.** `takod` wrote it, so it's in the trust record. Behind a link that leads out of the repo, `takod` refuses.
- **A repo you don't trust** has a yellow bar on both tabs, like [screen 228](../../design/previews/build-your-own/228-arms-not-trusted.png). **Review** goes to a session with that folder and opens the trust question there. **+ New arm** and **+ New loop** offer only Global, and `takod` refuses too.
- **What the agent can't limit** is under the arm: from `hides_tools` and `has_sandbox` in `agent.list`.
- **Your default loop** sets `default_loop` in `settings.yaml`. Its menu has Auto, the shipped loops, and yours. A repo's loop isn't there, because other repos don't have it.
- **For this session** is in the menu when you came from a session. **In sync-service** is there when the page shows that repo.

### The default loops

Each ran on a real agent on 2026-12-27, with `make test-loops` ([TDD 0004](0004-tests.md#the-real-mac)). The `predict` questions and `evidence_add` came on 2026-12-28, and ran only on fake agents so far. The [Learning loop](0028-learning-session.md) and the [Explore loop](0029-trace.md) ran on Claude Code on 2027-01-01.

| Loop       | Stages, with gates in bold                                                                                              |
| ---------- | ----------------------------------------------------------------------------------------------------------------------- |
| `feature`  | read, predict, plan, **plan**, write (per repo), test, review (back to write, 2 times), compare, keep                   |
| `debug`    | predict, plan, try (per step), compare, **check** ("Read what the arms found, then press Continue."), write, test, keep |
| `socratic` | predict, try, **check** ("Answer the Coach until you find the cause. Fix it, then press Continue."), test, keep         |
| `refactor` | read, **check** ("Write the change, then press Continue."), review, compare, keep                                       |
| `urgent`   | write (per repo), test                                                                                                  |
| `research` | predict, read, **check** ("Write a short summary, then press Continue."), review, compare, keep                         |
| `explore`  | predict, read, pretest, trace, compare, explain, due, close, plan, keep                                                 |
| `learning` | read, pretest, **plan**, write, explain, due, close, keep                                                               |

- **The debug loop's steps are ideas.** The Splitter writes them as steps, and `per: step` tries each one. Your guess becomes the first step when you answer in time ([TDD 0022](0022-learning-gates.md#evidence)). The Writer then fixes only the cause that the evidence proves.
- **The explore loop is a learning session,** except with the learning dial on Ship. You [trace one path](0029-trace.md) yourself, and the plan comes at the end. Its steps are a learning path: you do them, not an arm.
- **The research loop gives a reading path,** never the answer.
- **These differences are in each stage's `prompt`,** so the arms stay the same in every loop.
- **Socratic mode** is the `socratic` loop, with the Coach in place of the arms that investigate. You answer the Coach in its thread while the gate waits, and you write the fix. It has no `intent`, so only you pick it.
- **The explore loop's Reader names who knows the area best,** and why strange code is the way it is, from [`history`](#read-the-git-history).
- **The learning loop** starts with a topic, not a task ([TDD 0028](0028-learning-session.md)). It came on 2027-01-01, and ran only on fake agents so far.

### Data

| What               | Where                                          | Format                                                                                    |
| ------------------ | ---------------------------------------------- | ----------------------------------------------------------------------------------------- |
| Arm and loop files | `arms/` and `loops/`, in `~/.tako` and `.tako` | [ADR 0024](../adrs/0024-arm-and-loop-files.md)                                            |
| The run            | `~/.tako/sessions/<session>/task-<n>-run.yaml` | The copied loop, the entry it's at, how often it went back, and each arm with its handoff |
| Arms that are off  | `arms_off` in the three files above            | A list of names                                                                           |

The run is a file of its own, so handoffs don't go to the app with each `task.changed`. `takod` redacts it like the task, and deletes it with the session.

### Interfaces

| Name                               | Kind         | What                                                                                                                                                                                                                                        |
| ---------------------------------- | ------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `arm_file.list`, `loop.list`       | Request      | `folders`. Every shipped file, yours, and those of each folder you trust, with its place, its fields, or its error. `loop.list` also has `runs_by_default`: the repo's default loop, or yours. With Auto, it isn't there                    |
| `off` in `arm_file.list`           | Result       | Each arm that's off, with its place. `session` in the request adds the ones that are off there                                                                                                                                              |
| `not_trusted` in `arm_file.list`   | Result       | The folders whose config is off until you trust it                                                                                                                                                                                          |
| `arm_file.changed`, `loop.changed` | Notification | Empty. A file in `~/.tako` changed. For a repo's files, the app gets `repo_trust.changed`                                                                                                                                                   |
| `arm.start`                        | Request      | Takes `arm_file`, the name of an arm file, or `null`. A name nobody has gets `-32004`. `open_file` is the file open in the editor, as its path in the repo. `learn` is the topic of a [learning session](0028-learning-session.md#messages) |
| `arm_file.set_off`                 | Request      | `name`, `is_off`, and `place`: `in` is `session`, `repo`, or `you`. `arm_file.changed` follows                                                                                                                                              |
| `definition.create`                | Request      | `kind` (`arm` or `loop`), `name`, `place`, and `copy_of`: the name and place of the original. The result is the new file's path. A name that's taken gets `-32016`                                                                          |
| `task.go_on`                       | Request      | `session`, `task`, and `words`: what you wrote at the gate, for the arms of the next stage. **Continue** at a gate, or **Go on** after a stop                                                                                               |
| `loop.read`                        | Request      | `name` and `place`. The file's `text`, `hash`, and `path`, its fields or its error, and the first and last line of each entry                                                                                                               |
| `loop.change`                      | Request      | `name`, `place`, `hash`, and `edit`: one `change`, several `changes` in order, or the whole `text`. The result is the new `loop.read`. A file that changed gets `-32039`                                                                    |
| `file.check`                       | Request      | Now checks arm and loop files too                                                                                                                                                                                                           |

- **`Task` gets `run`** ([The run in the app](#the-run-in-the-app)). `PROTOCOL` goes up to 106.
- **`task.change_plan`** gets the kind `loop`, for **Change** in the loop line. See [Change the loop](#change-the-loop).
- **`ArmOff`** gets `you`, for an arm that's off everywhere. `PlanArm` gets `arm_file`, the name **Undo** sends.
- **`waits_for`** in `session.list` gets `loop`: a gate, or a loop that stopped.

### The run in the app

`run` is what the strip on [screen 226](../../design/previews/build-your-own/226-loop-running.png) draws. `null` for a task with no loop.

| Field        | What                                                                                                                                         |
| ------------ | -------------------------------------------------------------------------------------------------------------------------------------------- |
| `state`      | `is`: `running`, `waits_for_go`, `waits_for_you` with `text` and `write_to` (the arms that read your words), `stopped` with `why`, or `done` |
| `your_words` | What you wrote at each gate: `to`, the names of the arms, and `text`                                                                         |
| `stages`     | In order: `kind` (`arms` or `you`), `name`, `state` (`done`, `now`, or `next`), and `arms`                                                   |
| `arms`       | In a stage: the arm's ID, name, `repo`, `step`, and `state`, like `working`, `said_no`, or `gave_no_result`                                  |
| `sent_back`  | While work is sent back: `from` and `to` as places in `stages`, `round`, `most_rounds`, `name`, and `why`                                    |

- **Left out of `stages`:** a stage with no arm to run, and the learning stages.
- **`why`** is `arm_failed`, `by_you`, `said_no_too_often`, or `takod_crashed`, each with the names the text needs.
- **The strip** is a row under your prompt, in place of the loop line after **Go**. In a narrow window, the stages that are done fold into one.
- **The strip stays in view.** When you scroll past the row, a bar at the top of the thread shows the same strip, like [screen 229](../../design/previews/build-your-own/229-loop-strip-in-view.png). At a gate, **Continue** is at its right. When the work goes back, the round is there. When the loop stops, **Show** scrolls back up to why. The strip of a loop that's done scrolls away.
- **⌘↵** in an empty composer is **Continue** at a gate. It never goes past a loop that stopped.

### The canvas and the file

`takod` writes one change at a time, and leaves every other line as it is. The canvas and the file panel both work from `loop.read`: the file's text, its hash, and the lines of each entry.

| Change on the canvas       | What changes in the file                                       |
| -------------------------- | -------------------------------------------------------------- |
| Add or remove an arm       | The name in `arms`, or its line when the list has one per line |
| Move an arm                | Both `arms` lists, in one save. A stage with no arm left goes  |
| Change a field             | Only that field. A comment after it stays                      |
| Add a field                | New lines at the end of the entry                              |
| Move or remove a stage     | Its whole lines, with the comments right above it              |
| A stage written on 1 line  | `takod` writes that entry again, with one line per field       |
| `stages` in brackets       | `takod` writes the whole list again, with one line per field   |
| What you type in the panel | The whole text, also with a mistake in it                      |

- **`takod` works on lines.** A trial on 2026-12-27 ran `yaml-edit` 0.3.6, which tako uses for `settings.yaml`. It moved a stage with the wrong indent and left its comment behind. So loop files have their own small editor, `definitions/loop_file/edit/`.
- **A list in brackets keeps its comments.** A comment about a stage goes right above it, and one after the list goes on the `stages:` line, or under the list when that line has one. The list can't change on the canvas when it has `&`, `*`, or `!` before a value.
- **`takod` reads the result before it saves.** When it isn't the loop you meant, nothing changes and you see why. An example is removing the stage that the Reviewer sends work back to.
- **A change needs the hash of the text you saw.** When the file has another one, `takod` answers with `-32039` and changes nothing.
- **In a repo you trust,** a change from the canvas asks for no trust again. `takod` writes it in the trust record first.
- **A loop that tako ships** can be read, not changed.

### The canvas page

`loop_canvas` in the app draws the loop and its file, like screens 14 and 232.

- **Changes wait in a line.** The canvas shows each one at once, and sends the next when `takod` has answered the last. So every change has the hash of the text before it.
- **When `takod` refuses,** the canvas shows the file again, and a notice says why.
- **Moving an arm is one change,** like on [screen 247](../../design/previews/build-your-own/247-move-an-arm.png). You drag it, or pick the stage in its panel. The last arm of a stage takes the stage with it, unless another stage sends work back there.
- **Undo** puts the file's whole text from before the move back, with its comments. It's there until you pick, drag, or change something else. When the file changed since, `takod` refuses, so nothing of yours gets lost.
- **What you type in the file** is saved half a second after you stop, and when you leave the page.
- **When the file changed somewhere else,** the canvas shows that version. **Do it again** is there when the part you changed is still the same.
- **An arm with no file** is a mistake too. The app finds it, because `takod` reads one loop at a time. It says nothing for a repo you don't trust, because it can't see that repo's arms.
- **A new stage is only on the canvas** until you give it an arm. The canvas hides stages with no arm, like Predict, and new parts go before the ones at the end.
- **Fit** makes the loop smaller until it fits, never bigger than 100%.

### Errors

| What fails                                       | What you see                                                                                        |
| ------------------------------------------------ | --------------------------------------------------------------------------------------------------- |
| A file doesn't parse, or has an unknown field    | Its row has the line and the reason, with **Ask an agent**                                          |
| The name of a new file is taken, or isn't a name | The form stays open, with the reason under the name                                                 |
| A loop names an arm that doesn't exist           | The loop doesn't start. A red box says "No arm is named reveiwer. Look at line 14 of careful.yaml." |
| Two arms in one place replace the same arm       | Both rows say so. The arm they replace runs                                                         |
| Every arm of the loop is off                     | **Go** is off, with "Every arm in this loop is off"                                                 |
| The canvas saves over a change you made by hand  | The canvas shows your change, and asks you to do yours again                                        |

## Options

| Option                                                  | Verdict                                                                                            |
| ------------------------------------------------------- | -------------------------------------------------------------------------------------------------- |
| **The runner is fixed code in `takod`**                 | **Chosen.** No tokens, and the same order every time. You can stop it and go on                    |
| An agent leads the other arms                           | No: it costs tokens for each choice, and only works with agents that can start others              |
| **One worktree per repo for the loop**                  | **Chosen.** The Tester and the Reviewer see the Writer's files. No merge between arms              |
| A worktree per arm                                      | No: each stage would start with a merge. Good only for ideas you throw away, so `per: step` has it |
| **Steps and results through tako's MCP tools**          | **Chosen.** Exact, shown at once, and a wrong call gets an error the arm can fix                   |
| Read them from the arm's last message                   | No: each model writes lists its own way, and you'd see the plan only at the end                    |
| **Full handoffs from the last stage, Decisions before** | **Chosen.** The next arm keeps every choice for few tokens                                         |
| Every handoff in full                                   | No: six arms would add up to 48,000 characters                                                     |

## Checks

- **Speed:** arm and loop files are small, so reading them again is quick. The runner starts the next stage in under 50 ms after the last turn ends, without the agent's own start. `make check-speed` stays green.
- **Security and privacy:** a repo's files wait for trust, and come from your folder only. `tools` only takes away. Nothing new leaves your Mac.
- **Tests:**
    - Files: each field, each error with its line, and which file wins, for every mix of repo, you, and shipped.
    - Tools: for each shipped profile and each word left out, the rules and the mode the arm starts with.
    - Runner state: table tests for order, skipped stages, gates, `per`, going back, and each stop.
    - Runner: with fake agents, two arms of one stage run at once, and two that write take turns. A restart in the middle goes on.
    - Canvas: every kind of change on files with comments. The rest of the file stays the same, byte for byte.
    - Real agents: #75 runs each default loop on Claude Code and Codex.

## Plan

Each step ships on its own and leaves tako working. Steps 2, 3, 5, and 6 also update [Arms](../product/arms.md), [Loops](../loops/README.md), the glossary, and TDDs 0003, 0006, and 0007.

1. **Mockups.** Done: screens 226 to 232.
2. **Arm files** (#42): the parser, the shipped arms, `tako check`, the trust question, and `arm_file.list`.
3. **Arm rules** (#42): `tools` and `permissions` for one arm, `replaces`, and `arms_off`.
4. **The Arms and loops page** (#42), like screens 13 and 227. Built. Importing, sharing, and building an arm by chat come after M4.
5. **Loop files** (#43): the parser, the check, `/name` in a prompt, and the four levels. Built.
6. **The runner** (#43): stages, worktrees, handoffs, gates, and steps. Then going back, stops, and restarts. Built, with **Change** and **Your default loop**.
7. **The default loops** (#45, #46), tried on real agents (#75).
8. **The canvas** (#44), like screens 14 and 232. First `loop.read` and `loop.change`, then the page. Built, and so is moving an arm, like screen 247 (#234).
9. **Side-by-side check** of screens 10, 13, 14, 186, and the new ones, in light and dark, with `make previews`. Done.

## Open

Nothing.

What @andresousadotpt decided on 2026-12-31:

- **At most 4 arms at once** in a stage with `per: step`. The rest wait and start as one ends (#235).
- **The next stage gets each arm's diff.** The Writer takes over the test that it needs, and nothing merges by itself (#235).

What @andresousadotpt decided on 2026-12-29:

- **[Screen 247](../../design/previews/build-your-own/247-move-an-arm.png)** is approved: an arm moves to another stage by dragging or in its panel.

What @andresousadotpt decided on 2026-12-28:

- **[Screen 236](../../design/previews/build-your-own/236-turn-on.png):** the Loop tab has **Turn on** for an arm that's off in a repo or everywhere.

What @andresousadotpt decided on 2026-12-27:

- **The YAML of [ADR 0024](../adrs/0024-arm-and-loop-files.md#what-changes-on-the-screens)** replaces the one on screens 13 and 14.
- **The urgent loop has no Go.** It starts to write at once, in its own worktree. It's the one exception to "Go holds the arms that write" ([TDD 0014](0014-plan-compare.md#open)).
- **A loop with no arm that writes** shows no plan card and no **Go**.
- **The Reviewer sends work back at most 2 times** in the feature loop. Then the loop stops and asks you.
- **Screens 226, 227, and 228** are approved, and so are the new texts on screens 13 and 14.
- **Both rows of arm chips stay** while a loop runs: the strip's row says who works, and the thread's row switches between arms.
- **Your default loop** is the dropdown of screen 227, on both tabs.
- **The strip stays in view** in a long thread, like screen 229.
- **Screens 229, 230, and 231** are approved, and so are the texts of the command palette that screen 230 doesn't show, like "Reading your loops…".
- **Screen 232** is approved. Screen 14 loses **Dry run**, and its link to set a model for one arm. **Open the arm's file** takes the link's place, because a loop never sets a model for one arm ([ADR 0016](../adrs/0016-model-settings.md)).
- **What you write at a gate goes along with Continue,** so the Reviewer can check your summary in the research loop.
- **tako's `search`, `read`, and `history` never ask for permission.** They only read, and your rules still win.
- **An agent profile lists the whole tools behind each word,** in `deny.tools` ([Tools](#tools)).

## Sources

- GitHub issues #42 to #47 and #83, read on 2026-12-27
- `yaml-edit` 0.3.6, run on 2026-12-27: https://docs.rs/yaml-edit/0.3.6
- How other tools write these files: [ADR 0024's sources](../adrs/0024-arm-and-loop-files.md#sources)
