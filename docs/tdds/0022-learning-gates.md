# 0022 Learning gates and practice items

**Status:** Accepted · 2026-12-28

## Context

You guess while arms work, then see your guess next to the result. What surprised you becomes a practice item. That's the center of tako: the [base loop](../loops/README.md#the-base-loop), with its Predict, Compare, and Keep stages.

Today the loop runner passes straight through those three stages ([TDD 0019](0019-arms-and-loops.md)). This TDD plans what they do, how the questions stay short, and the [practice item](../learning/practice.md) format. The numbers it writes go to the [learner model](0021-learner-model.md).

The screens:

- [Screen 1](../../design/previews/ship-a-feature/1-workspace.png): the guess card and the hidden diff.
- [Screen 2](../../design/previews/ship-a-feature/2-compare.png) and [176](../../design/previews/ship-a-feature/176-compare-states.png): the compare card, already built ([TDD 0014](0014-plan-compare.md)).
- [Screen 18](../../design/previews/fix-an-error/18-debug.png): the hypothesis and the retro.
- [Screen 243](../../design/previews/fix-an-error/243-evidence.png): the evidence, in every state. It replaces the Evidence pane of screen 18.
- [Screen 17](../../design/previews/practice-and-learning/17-practice.png): what a practice item must hold.
- [Screen 238](../../design/previews/ship-a-feature/238-guess.png): every state of the guess card, and the cover.
- [Screen 239](../../design/previews/ship-a-feature/239-explain-back.png): explain back, blanks, and the end of a task.
- [Screen 244](../../design/previews/ship-a-feature/244-easier-question.png): the easier form of the explain back and of the guess.
- [Screen 271](../../design/previews/ship-a-feature/271-smaller-part.png): one line to write, after many skips.

## Goals

- Predicting never makes an arm wait.
- One guess and one compare per task. One tap is enough for the guess.
- The result never shows before your guess is in, or before you skip it.
- With the learning dial on Ship, no question shows and no tokens go to learning.
- Every practice item has a source that `takod` checked.

## Non-goals

- **The Practice page and its eight cards** (#55), **when items come back** (#56), and **flash rounds** (#57). This TDD gives them the item format.
- **The learning session** (#58). It uses the same questions, but has a loop of its own.
- **"Turn this into a skill"** on screen 18. It gets an issue of its own.
- **Grading your words without a model.** An arm reads your sentence. Fixed rules check the rest.

## Design

### Which gates run

The [dose grid](../loops/README.md#how-much-learning-the-dose-grid) picks a dose for the task. The learning dial and the loop's `learning` field can change it.

| Dose         | When, on Balanced        | Guess        | Explain back | Practice items at most |
| ------------ | ------------------------ | ------------ | ------------ | ---------------------- |
| Just ship    | You know it, low stakes  | No           | No           | 0                      |
| Explain only | You know it, high stakes | No           | Yes          | 1                      |
| Light        | New, low stakes          | Yes, one tap | No           | 1                      |
| Full         | New, high stakes         | Yes          | Yes          | 3                      |

- **Dial on Learn,** or a loop with `learning: full`: always Full, and the Writer may leave a [blank](#blanks).
- **Dial on Ship,** or a loop with `learning: none`: always Just ship. What you skipped goes to the ledgers.
- **Stakes that go up** while arms work can add the explain back. They never add a guess, since the arms are too far by then.
- **When both are set:** the loop's `learning` field wins over the dial, and the dial wins over the grid.
- **Which dial:** the repo's `learning_dial`, else yours. A session with no repo uses yours. With two repos, the one that teaches more wins.
- **The Coach and the Scribe** start only when the dose isn't Just ship.

### The guess

| Loop              | The question                                                  | How you answer                   |
| ----------------- | ------------------------------------------------------------- | -------------------------------- |
| Feature, refactor | The Coach's, about this task, like "Where will the retry go?" | Pick one of 3, or your own words |
| Debug, socratic   | "What do you think the cause is?"                             | Your own words                   |
| Explore           | "Where does a request come in?"                               | Your own words                   |
| Research          | "What do you think the answer is?"                            | Your own words                   |

**The Coach's question.** When Predict starts, the Coach gets the prompt and the Reader's handoff. It calls `question_ask` once. It's the only wait, and it's yours, not the arms': the next stage starts at the same time as the Coach. The result is hidden from the start, before the question is there.

**When the Coach is late.** No question 20 seconds after Predict started, or the loop stops first, like when the plan is ready: tako asks "Which files will this touch?" You pick them from a list you can search. It asks the same when the Coach is off, fails, or ends with no question, and after `takod` restarts. This question needs no model, and tako checks it with `git`.

**The Coach works beside the loop.** It's in no stage, so it isn't on the loop strip, hands nothing over, and can't stop the loop. It joins the first repo's worktree, and reads only. The run file keeps it in `learning.coach`. tako asks neither the Coach nor the Scribe for a handoff.

**The loop's own question.** The last three rows come from `question` on the loop's `predict` stage, so a loop you wrote can ask its own too. No Coach is needed to ask it, so it's there at once, and you answer in your own words. The Coach starts only to check your answer. It gets the handoffs, the evidence, and the diff if there is one. After many skips it also writes causes to pick from: [Friction](#friction).

#### The timer

The app runs it, since only the app knows what you see. `takod` waits as long as it takes, and arms never wait for it.

1. It runs only while the card is on your screen, in the window in front. A question you never saw is not a gap.
2. It has 30 seconds. A key, a pick, or dictation sets it back to 30 when it has less.
3. At zero, or on **I don't know** (Esc), it's a gap. The result shows.
4. You left the session? The timer waits, and what you picked stays. The sidebar says "1 guess for you".

#### Hidden until you guess

While the question is open, the app hides what could answer it:

- the Diff and Files tabs, with **Peek anyway**. Peeking is a skip.
- the plan's steps, and what arms wrote since Predict started
- file names in Activity and on arm chips

A permission prompt always shows in full, because you can't approve what you can't see. If it names a file of the answer, that's fine.

`takod` sends everything as usual. The guess lists the arms of the stages before Predict, in `arms_before`. While it's open, the app covers the diff, the plan, and what every other arm says and does. It's a cover for you, not a security border. So a crash or a slow `takod` never keeps your own work from you.

**gpui can't blur a view.** Its version 0.3.0 has a blur only for shadows. So gray bars take the place of the code lines, as screen 238 shows. The bars are always the same drawing: they tell nothing about the change.

**The plan gate waits for you anyway.** So the plan shows after your guess, **Go** waits for it too, and no arm loses time. In a loop without that gate, the arms go on.

### Compare

Compare starts when both are there: your answer, and the end of the stages before it. A task that ends while you still think keeps the question. You answer, and Compare comes right after.

1. **Who judges:** for a list of files, `takod` compares it with the files that changed. For everything else, the same Coach gets the question, your answer, how sure you were, and the diff, and calls `guess_judge`. It has read the handoffs already.
2. `takod` checks the call, makes the compare with `add_compare`, and writes one [event](0021-learner-model.md#data). The card from TDD 0014 shows it.
3. **The Coach fails, or takes over 60 seconds:** the card shows your guess next to the files that changed, with `not_checked` and no verdict. It counts for nothing. A restart while the Coach checks does the same. See [screen 242](../../design/previews/ship-a-feature/242-not-checked.png).

#### Evidence

The debug loop has an **Evidence** tab next to the diff. It opens by itself when the loop starts, unless you picked another tab.

1. **Your guess is an idea too.** When you answer before the ideas are tested, tako puts your words first in the plan, and an arm tests them. After that, the Coach still checks your guess.
2. Each arm that works before Compare can call `evidence_add`, up to 6 times. The card shows the arm, the idea it tests, what it found, the line of code, and the source. A click on `file:line` opens the file.
3. The evidence is hidden until you guess, like the diff.
4. **The cause comes first.** It's the result that your guess is compared with, and its files are what you learned about.
5. **No cause:** the Coach doesn't check your guess. The card shows your guess with `not_checked`, and it counts for nothing. The tab says that no idea is proven yet.

### Explain back

Only for high stakes, and only before the change leaves: when you press **Open PR** or **Push changes**. On Learn too, a change with low stakes asks for no sentence.

1. **The question is ready before you press the button.** When the loop is done, `takod` saves "Why is this safe?" as the question. The Coach reads the diff and writes a better one, right after its verdict when it has one to give. So you never wait for it.
2. **You write one sentence** on top of the composer, where the PR's card opens next. **Enter** or **Check** sends it.
3. **The Coach checks it** with `answer_check`. It says that it's right, or shows one gap with the line that proves it. You can try once more.
4. **The button goes on by itself** when the question is over. The result stays in the thread.

- **After many skips** you pick the right reason out of 3, in place of writing. See [Friction](#friction).
- **It never blocks you.** **Skip** sends it to learning debt. So does **Go on** after a gap, and a check that takes over 20 seconds, with your sentence kept. When `takod` can't open the question, the PR's card opens at once.
- **What counts:** right the first time is right, and right the second time is close. **Go on** after a gap is wrong. It's about the high-stakes file only.
- **With no PR,** like in [a folder with no repo](0017-no-repo.md), there's no button to press. The question opens by itself when the arms are done.
- **A new task** keeps a question that you didn't answer, because the PR holds both changes. A gap with no try left stays a gap.
- Your sentence stays in the task's file. It never goes into the pull request.

In a [learning session](0028-learning-session.md#explain-it-back), the explain back is a step of the loop. It asks about the idea, needs no high stakes, and a skip makes no debt.

### Blanks

The Writer leaves code for you, as big as your [skill dial](0021-learner-model.md#the-skill-dial) says. Only with the dial on Learn, or in a learning session. On Balanced, a blank would hold up a delivery, and learning during delivery ends when the arms finish ([Risks](../planning/risks.md#friction)).

1. The Writer writes everything else, and a stub that builds. Then it calls `blank_leave` with the file, the line, the function's name, and what you decide there. Each task has one blank at most.
2. The Coach reads it first. It refuses a blank with no decision in it, and the Writer writes that code itself. With no answer in 20 seconds, the blank opens.
3. The loop waits after the Writer's stage. The diff shows a card under the function: "Yours to write". When the diff doesn't show that function, the card is under the file's name. When the diff doesn't list the file, like in a folder with no repo, the card is in the thread.
4. **Write it** opens the file at that line. Then the card has **Done**. In the blank, completion opens only with ⌃Space ([TDD 0015](0015-code-intelligence.md#completion)).
5. **Done:** the loop goes on at once. The Coach checks your decision on the way, and the thread shows what it says. If the file didn't change, the card asks you to write it and save.
6. **Hand it back:** the Writer writes it, and it goes to learning debt.

In a [learning session](0028-learning-session.md#learn-by-doing), your level sets the size, the loop waits until you go on, and a blank you hand back makes no debt.

**Open PR** waits while a blank is open. A line in the thread says so, and a click on it shows the card. The blank is still yours after a restart.

**One line.** After many [skips](#friction), the Writer writes the function too, except one line. It names that line in `only_line`. `takod` refuses one that isn't inside the function. The card says "line 48 in giveUp(error, tries)", the diff marks the line, and **Write it** opens the file there. The line moves with its function.

**Where it ends.** The card, and the rule for ⌃Space, find the function by its name, near the line the Writer gave. It ends where the indentation does. A language server isn't needed.

### Keep

Once the loop is done and your guess is checked, the Scribe starts next to the loop, like the Coach. It gets the diff, the handoffs, and a numbered list of what may become an item. It tags files with `concept_tag`, then makes items with `item_add`: as many as the dose allows, or none.

`takod` writes that list, so the rule doesn't depend on the model:

| What happened                                       | Item                                | `from`        |
| --------------------------------------------------- | ----------------------------------- | ------------- |
| Wrong, and certain or fairly sure                   | Yes, always                         | `surprise`    |
| Right, but guessing                                 | A light one, back soon              | `lucky_guess` |
| Close                                               | One, about the part you missed      | `missed`      |
| Wrong and guessing, or a gap                        | One that teaches first              | `new`         |
| Right, and certain or fairly sure                   | None                                |               |
| A gap in your explain back that you left            | One, about the gap                  | `missed`      |
| An explain back that you skipped                    | One that teaches first              | `new`         |
| Your line in the retro                              | One, when nothing asks about it yet | `your_note`   |
| An [error that an arm fixed](#errors-that-arms-fix) | One, when the dose has room         | `fixed_error` |

- **Each line makes one item at most.** `item_add` names the line's number, and `takod` crosses it off.
- **What happens later,** like a skipped explain back or your retro line, goes to the same Scribe as a new line.
- **Your weakest ability** in the area is in its prompt. When two formats fit, it picks the one that trains it.
- **No list and no changed file:** the Scribe doesn't start.
- **A loop with no `keep` stage** has no Scribe.
- **A Scribe that fails** and made no item leaves one line in the thread ([Errors](#errors)). @andresousadotpt approved its look, with no mockup, on 2026-12-29. One that you turned off, or that found nothing to keep, leaves none.

### Practice items

One Markdown file per item. You own it, and can change it.

- **With a repo:** `~/.tako/repos/<repo ID>/practice/<slug>.md`
- **With no repo:** `~/.tako/practice/<slug>.md`
- **With no folder:** the same place. The source is a page, never code in the [scratch folder](0017-no-repo.md#a-session-with-no-folder), which goes away with the session.

```markdown
---
format: multiple_choice
ability: understanding
concepts:
    - idempotency
choices:
    - It's faster
    - The server saves a write once
    - The API needs it
right: 2
source:
    code: src/sync/client.ts
    lines: 41-45
    hash: 9f2b61c07d3e4a18
    commit: 3f2c1ab
read_this:
    - url: https://example.com/spec#idempotency
      look_for: What the server does with a key it knows
      minutes: 3
made:
    at: 2026-12-28T10:04:00Z
    by: scribe
    from: surprise
    session: add-retry
    task: task-2
    arm: scribe-4
---

Why does the retry send a key with each batch?

## Answer

A retry can send the same write twice. With the key, the server saves it once.
```

- **`format`:** one of the eight on screen 17. Some have more fields:

    | Format                    | Fields                                                                      |
    | ------------------------- | --------------------------------------------------------------------------- |
    | `flashcard` and `explain` | None                                                                        |
    | `multiple_choice`         | `choices` (2 to 4) and `right`, which counts from 1                         |
    | `trace`                   | `choices`, `right`, `code`, and `command`                                   |
    | `order_lines`             | `in_order`: 3 to 8 lines of the source                                      |
    | `coding`                  | `code` with `____` once, where you write, and `command`: the test that runs |
    | `drill`                   | `code` with `____` in place of the body, and `command`, if a test passed    |
    | `break_it`                | `choices`, `right`, `code` (the change), and `command`                      |

- **`source`:** `code` with its `lines`, a `test` with its lines and the command it `passed_with`, a `doc` with its `tier` and `version`, or an [`error`](#errors-that-arms-fix) with its `fix`.
- **`hash`** is a hash of those lines, without their indentation.
- **`commit`** is the commit that has them. A new item has none, because an arm's change isn't committed yet. `takod` fills it in later.
- **`before_the_fix`** is true when the item is about a bug that the task fixed (#239). Its `lines` are the old ones, and its `commit` is the one before the task, so the card shows the code that had the bug. The item never follows the code and never counts as changed. `takod` refuses it when the task didn't change the file, when the lines are still there, and for a format that runs a command.
- **`state`:** `changed` when its code changed, `flagged` when you flagged it, and `later` when it was too hard. Without it, the item is active.
- **`read_this`** holds up to 3 pages that an arm opened in this task. With none, **Read this** opens the source itself.

**`takod` checks each item** before it saves it:

| Check                                                                                                            | When it fails                                 |
| ---------------------------------------------------------------------------------------------------------------- | --------------------------------------------- |
| The file is in the repo, has these lines, and no rule hides it                                                   | The Scribe gets the error, and can call again |
| An arm ran the `command` in this task, and it didn't fail. For `trace` and `break_it`, its output has the answer | The same                                      |
| The `code` of a `trace`, and the lines of `order_lines`, are lines of the source in the same order               | The same                                      |
| A link is `https`, and an arm opened it in this task                                                             | The same                                      |
| The source shows the answer. The Scribe says so in `is_shown_in_the_source`                                      | No item                                       |
| No [secret](../adrs/0014-trust-sandbox.md) in any field                                                          | Removed. When it's in the answer, no item     |
| No active item asks the same, or is about the same lines                                                         | No item                                       |

`takod` runs no command to make an item. It reads what the arms ran, from their tool calls. After a restart of `takod`, those calls are gone, so an item that needs one gets an error.

**When the code changes.** Each time you start a task, `takod` looks for the lines of every item in the `HEAD` of your folder. It needs no watcher.

- **Your folder has the lines for the first time:** the item gets its `commit`.
- **They moved,** in the file or with a renamed file: the item gets the new place and the new `commit`.
- **They're gone or different:** the item gets `state: changed`. Its question is then "This changed. What do you think changed, and why?", and the answer is the diff from its `commit`. It needs no model until you answer.
- **They're back:** the item is active again, with its own question.
- **`HEAD` is a branch that never had them,** or the folder has no commit: nothing changes.

### Errors that arms fix

`takod` sees each command an arm runs and how it ended. It looks for this order in one task, in a loop that can still make an item. That loop has a `keep` stage, a dose with room for an item, and a Scribe that hasn't started yet:

1. A command fails.
2. The same arm changes a file.
3. The same command passes.

Then the rules leave out what teaches nothing: a missing import, a name that doesn't exist, a syntax error, formatting, a missing program, or the network. The words are in one list in `takod`.

The rest goes on the Scribe's list: the error's last 40 lines, and the change between the two runs, with secrets removed. `takod` keeps the newest one in the task's file. The Scribe can say no. It gets the newest one only, only in an area below level 4, and only when nothing else took the dose's last place.

The item's `source` holds the `error`, the `fix`, and the command it `passed_with`. The Scribe can't change them.

**How a command ended.** A command passed only when the agent says it completed, with no exit code or 0. A command that was stopped proves nothing: it's no pass and no failure. `takod` knows that in three ways:

| Sign                                                              | When                                                     |
| ----------------------------------------------------------------- | -------------------------------------------------------- |
| `_meta.claudeCode.nonExecutionKind`                               | Claude Code didn't run the command, or cut it off        |
| The output has the line `[Command was aborted before completion]` | Claude Code cut the command off and calls it `completed` |
| You stopped the turn                                              | Any agent                                                |

claude-agent-acp 0.118.1 adds that line in `dist/tool-calls/reporters/bash.js`, and picks the status in `dist/tool-calls/renderer.js`. codex-acp 2.16.1 calls an interrupted command `failed`. Codex also sends an `exit_code`, and any code but 0 counts as failed.

**What counts as a change.** What the arm's folder holds, never what a command or a tool says. `takod` reads the folder as a git tree when a command fails, and again when the same command starts. It writes nothing to your repo. So a fix made with `sed` counts like one made with the edit tool.

- **The test run's own files** don't count. They're the same when it fails and when it starts again.
- **When another call ends before the test run does,** `takod` reads the folder again only if the run still waits for that call. A call that only reads or searches changes nothing. Once the run is `in_progress`, `takod` keeps what it read before. When `takod` can't tell if the run has started, it keeps no fix.
- **A very fast fix** can be missed. The agent doesn't wait while `takod` reads the folder, so the fix can land before the read ends. In the same way, a file that the test run writes in its first moments can count as the fix.
- **A big folder:** `takod` stops reading after 3 seconds and keeps no fix. Stop waits for a read that runs, so it can wait that long too.
- **An ignored file, or a file outside the folder,** doesn't count. A file that can hold secrets, or that a rule hides, never shows in the fix.
- **A change to many files:** `takod` reads the first 100 only.
- **The change must be the arm's.** A fix in a later turn counts only when the folder is still as the arm left it. A turn that can't write counts for nothing. A change that you make by hand while the arm's turn runs counts too.
- **The same command** has the same line, and the same folder when the agent sends one. Codex does, Claude Code doesn't.
- **After `takod` starts again,** it has forgotten the failures from before. A fix it already found is in the task's file.

### The retro

"What surprised you?" shows once per session, under the first compare you close with **Got it**. A new task takes away a question you didn't answer, and it never comes back in that session. The **End session** button of screen 18 isn't built yet, so the end of a session doesn't ask.

- **Enter** saves the line as a [note](../learning/notes.md), and the thread says "Saved as a note." **Esc** skips it, and it's no debt.
- **The card takes the focus** only when it opens in front of you, and never while you type.
- **`retro: off`** in `settings.yaml` turns it off.

A [learning session](0028-learning-session.md#the-close) asks "What's still unclear?" as its last step, with no compare before it.

The note is a new file in `~/.tako/notes`, named after its day and its first words, like `2026-12-28-that-a-retry-can-save-a.md`. `takod` hides secrets before it writes:

```markdown
---
by: you
at: 2026-12-28T19:04:05Z
repo: github.com/example/sync-service
session: add-retry
---

That a retry can save a write twice.
```

`repo` is the session's first one. A session with no folder has none.

The line also goes to the [Scribe](#keep). When no item asks about it yet, it makes one. It counts toward the task's limit.

### Friction

Each question's time and skips are in the learner model's log. tako counts per question type, over all your repos: the guess, the hypothesis, the explain back, and the blank. A [flash round](0026-flash-rounds.md#friction) counts the same way, with no easier form. The guess is the question about a feature or a refactor. The hypothesis is a loop's own question, like in the debug loop. It looks at the last 10 tasks since the form last changed:

1. **You skipped 6 or more:** tako asks the easier form, like screens [244](../../design/previews/ship-a-feature/244-easier-question.png) and [271](../../design/previews/ship-a-feature/271-smaller-part.png). A gap counts as a skip here.
2. **You skipped 6 or more of those too, and your share right didn't go up:** tako asks every third time.
3. **You answered three in a row:** back to the form before.

How it counts:

- **One task counts once.** A wrong answer followed by a skipped explain back is an answer, not a skip.
- **Your share right** is the share of what you answered. Close counts as half.
- **Every third time:** tako leaves the question out twice, then asks it once, in the easier form.

| Question       | The easier form                        |
| -------------- | -------------------------------------- |
| Your own words | Pick one of 3 from the Coach           |
| Pick one of 3  | Yes or no: "Will this change the API?" |
| Explain back   | Pick the right reason out of 3         |
| A blank        | One line inside a function             |

The explain back for high stakes never gets rarer, only easier. A blank gets rarer: every third time, the Writer leaves one line. In a learning session, your level sets the size, not your skips.

**The hypothesis.** The Coach writes 3 causes for the loop's own question. **Something else** still takes your words. When the Coach is late, off, or fails, or `takod` restarts, tako asks the question in your own words. In the debug loop, the cause you pick is tested like one you wrote.

**The guess.** The question is always "Will this change the API?", so no Coach has to write it. The Coach checks your answer against the diff. With the Coach off, nobody can check it, so tako asks about files.

**The explain back.** The Coach calls `question_ask` with 3 reasons. Each one says if it's right, why, and where in the code. Exactly one is right.

- You pick once, and a new task gives you no second pick. The right one shows why, and the line that proves it. A wrong one shows what it misses, with **Go on**.
- With no 3 reasons from the Coach, you write one sentence.
- `takod` keeps the reasons in the run's file, and sends the app only their texts, in an order that tells nothing.
- Until you answer, the Coach's thread shows no messages or thoughts, and its tool calls show no input or output.

How it's built:

- **One pure function,** in `learning/friction.rs`. It reads the lines of the log and returns the form. It stores nothing of its own, so the log stays the one source.
- **A question that tako left out** gets its own line in the log, `not_asked`. Without it, tako can't count to three. A question owed because the dial is on Ship gets one too, so it isn't counted as your skip.

At the end of a task, once no question is open, the thread says "Learning took 40 seconds of this 12-minute task." It counts the time a question was open in front of you. The answers of a [flash round](0026-flash-rounds.md#friction) count too. Nothing shows when there was no question.

### Cache warm

While a guess is open, arms that share an agent, a model, an effort, and permission rules start one after the other, as [TDD 0001](0001-token-use.md#launcher-and-cache-warm) says: the rest start after the first one's first update, or after 2 seconds. That's the one time an arm waits, and only when the result is hidden anyway.

### Tools for the arms

All on tako's MCP server. An arm sees only the ones for its part. None asks for permission, and a wrong call gets an error that says what to fix.

| Tool           | Who                                                    | Fields                                                                                                |
| -------------- | ------------------------------------------------------ | ----------------------------------------------------------------------------------------------------- |
| `question_ask` | Coach                                                  | `text`, `choices` (3) or `reasons` (3), both left out for one sentence, `ability`                     |
| `guess_judge`  | Coach                                                  | `guess` and `result` parts, `why`, `follow_up`, `pins`                                                |
| `answer_check` | Coach                                                  | `right`, `why` (what makes it safe, or the gap), and `at`: the file and line that prove it            |
| `evidence_add` | An arm before Compare, in a loop with the debug intent | `verdict` (`supports`, `against`, `cause`), `text`, `code`, `source`                                  |
| `blank_leave`  | Writer                                                 | `file`, `line`, `name`, `decide`, after many skips `only_line`, and in a learning session maybe `own` |
| `pretest_ask`  | Coach, in a learning session                           | See [TDD 0028](0028-learning-session.md#messages)                                                     |
| `map_set`      | The arm before a `trace` stage                         | See [TDD 0029](0029-trace.md#the-map)                                                                 |
| `concept_tag`  | Scribe                                                 | See [TDD 0021](0021-learner-model.md#concepts-and-bridges)                                            |
| `item_add`     | Scribe                                                 | `about` (the number of the line), `is_shown_in_the_source`, and the fields of an item                 |

### Parts

| Part                                                                           | Where                        | Job                                                         |
| ------------------------------------------------------------------------------ | ---------------------------- | ----------------------------------------------------------- |
| `dose`                                                                         | `crates/takod/src/learning/` | The dial, the grid, and the loop's field                    |
| `dial`                                                                         | `crates/takod/src/learning/` | Your learning dial, and the one of each repo                |
| `guess`, `compare`                                                             | `crates/takod/src/learning/` | The question about files, and its compare by rule           |
| `coach`                                                                        | `crates/takod/src/learning/` | Starts the Coach, and takes its question and verdict        |
| `evidence`                                                                     | `crates/takod/src/learning/` | What arms found, your idea as a step, and the cause         |
| `keep`                                                                         | `crates/takod/src/learning/` | Starts the Scribe, and lists what may become an item        |
| `explain`, `blank`, `retro`                                                    | `crates/takod/src/learning/` | One gate each                                               |
| `friction`                                                                     | `crates/takod/src/learning/` | Which form a question gets                                  |
| `reasons`                                                                      | `crates/takod/src/learning/` | The easier explain back, kept from the app until you answer |
| `item`, `check`, `shelf`, `follow`                                             | `crates/takod/src/practice/` | Read, check, and write items, and follow their code         |
| `calls`, `fixed_error`                                                         | `crates/takod/src/practice/` | What an arm ran, and an error that it fixed                 |
| `fix_watch`, `folder_trees`                                                    | `crates/takod/src/practice/` | Compare a folder between a failed and a passed run          |
| `guess_card`, `explain_card`, `blank_card`, `retro_card`, `side_pane/evidence` | `crates/app/src/`            | The views. `guess_card::cover` hides the diff               |

**Data.** The open question, your answer, and the evidence go in the task's file, next to its compares. So they're still there after a restart, and go with the session. The learner model and the items stay.

**New messages:** `task.answer` (a guess, a gap, or a peek), `task.explain`, `task.retro`, and `task.blank` (done or handed back). `task.changed` carries the rest: `explain`, `blank`, and `retro` on the task, the loop's state `waits_for_your_part`, `took_seconds` on its loop, once the loop is done, and `no_practice_item`, when the Scribe failed.

### Errors

| What fails                                      | What you see                                                                   |
| ----------------------------------------------- | ------------------------------------------------------------------------------ |
| The Coach can't start, like a limit             | The question about files. At the end, the compare has no verdict               |
| The Scribe can't start, stops, or ends in error | Nothing stops. With no item made, the thread says "No practice item this time" |
| Your answer can't be saved                      | The reason, in red on the card. Your answer stays, and 30 seconds              |
| A peek fails before the question                | The reason, in red, where the card comes                                       |
| `takod` restarts while you guess                | The question stays, with what you picked                                       |
| `takod` stops while the Coach checks            | After the next start, both sides show, with no verdict                         |
| An item's file is broken                        | The Practice page shows its name, with **Open** and **Ask an agent**           |

@andresousadotpt approved two of these looks with no mockup on 2026-12-29: the card with only the red line when a peek fails, and the red line "tako couldn't send your answer" on the explain back.

## Options

Who writes the question:

| Option                                    | Verdict                                                                         |
| ----------------------------------------- | ------------------------------------------------------------------------------- |
| **The Coach, with a fixed one behind it** | **Chosen.** One tap, about this task, and never a wait for the arms             |
| Only fixed questions                      | No: "Which files?" each time gets boring, and it asks about places, not reasons |
| The Writer                                | No: it would show its answer in the question, and it costs time on the way      |

When blanks show:

| Option                                       | Verdict                                                                                                 |
| -------------------------------------------- | ------------------------------------------------------------------------------------------------------- |
| **Only on Learn, and in a learning session** | **Chosen.** You asked for it, so it never holds up work you must ship                                   |
| On Balanced too, in areas you're learning    | No: the arms finish, and the change still waits for you. People would turn learning off `[AI INFERRED]` |

## Checks

- **Speed:** the arms' start times with and without a guess differ by 2 seconds at most, from the cache warm. The guess card opens in under 100 ms once its question is there.
- **Tokens:** the Coach and the Scribe get the diff and the handoffs, not the threads. The usage log names them, so each task shows what learning cost. `make test-loops` measures it, with your OK for each run.
- **Security and privacy:** what the Coach and the Scribe write is untrusted text from code they read. `takod` redacts it, limits its length, and shows it as plain text. `takod` runs a command that the Scribe names only for a [coding exercise](0023-practice.md#the-coding-exercise): after you press ↵, in the sandbox, and only when an arm ran the same one and it passed.
- **Tests:**
    - **Unit:** the dose for each cell, dial, and loop field. The table of what becomes an item. The timer, with a fake clock. The easier forms. Each check of an item.
    - **Socket:** arms start while a question is open. The hidden parts are marked until the answer. A late Coach gives the question about files. A confident wrong guess reaches the Scribe. A blank you hand back is in learning debt. A restart keeps the question.
    - **UI:** each card in light and dark, with the keys 1 to 4, Esc, and P.
    - **Real agents:** a Coach's question and an item, once per agent, with your OK.

## Plan

1. **Mockups:** screens 238 and 239. Done.
2. **The dose and the dial,** with the question about files, the timer, the cover, and Compare by rule. No model yet (#53). Done.
3. **The Coach's question and verdict,** and cache warm (#53). Done.
4. **The debug loop:** the hypothesis, the evidence tab, and sessions from **Ask an agent** (#53). Also the questions of the explore, research, and socratic loops. Done.
5. **Explain back,** and how long learning took (#53). Done. **The retro** (#53). Done. **Blanks** (#53). Done. **Friction** (#53). Done. **The smaller blank** (#53). Done.
6. **Practice items:** the format, the checks, the Scribe, items whose code changed, and errors that an arm fixed (#54). Done. **Flag** comes with the Practice page (#55), and the pill on the compare with the days (#56).
7. **Side-by-side check** of screens 1, 2, 18, 149, 238, 239, 242, and 243, in light and dark, with `make previews`. Done.

## Open

- **The times** (20 seconds for the Coach, 60 for its verdict) and the friction limits are starting points `[AI INFERRED]`. Real runs with both agents set them.

What @andresousadotpt decided on 2026-12-28:

- **Blanks only on Learn and in learning sessions,** not on Balanced.
- **Explain back never blocks:** **Skip** is always there.
- **The retro shows once per session.**
- **A question nobody saw isn't a gap.**
- **Screens [238](../../design/previews/ship-a-feature/238-guess.png) and [239](../../design/previews/ship-a-feature/239-explain-back.png)** show the states that screens 1 and 18 leave out.
- **Screen [242](../../design/previews/ship-a-feature/242-not-checked.png)** is the compare card when the Coach gave no verdict.
- **Screen [243](../../design/previews/fix-an-error/243-evidence.png)** shows the evidence in the debug loop.
- **Screen [244](../../design/previews/ship-a-feature/244-easier-question.png)** shows the easier form of a question.
- **Screen [271](../../design/previews/ship-a-feature/271-smaller-part.png)** shows the smaller blank: one line, not the whole function. @andresousadotpt approved it on 2027-01-01.

## Sources

Read on 2026-12-28.

- gpui 0.3.0, `style.rs` and `scene.rs`: a blur radius only on shadows. https://docs.rs/crate/gpui/0.3.0/source/src/style.rs
- How a command ended, in the published packages: `dist/tool-calls/renderer.js` of https://www.npmjs.com/package/@agentclientprotocol/claude-agent-acp/v/0.118.1 and `dist/index.js` of https://www.npmjs.com/package/@agentclientprotocol/codex-acp/v/2.16.1
- Why guess first, and why skips get an easier form: [Learning science](../learning/science.md)
