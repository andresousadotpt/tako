# 0028 Learning session

**Status:** Accepted · 2026-12-29

## Context

A [learning session](../loops/learning.md) is a session only for learning, with no delivery pressure. Its Learning loop has six steps, and had no file when this TDD was written. So a prompt like "teach me" ran the research loop. This TDD plans the loop, the pick at the start, the time limit, and what counts in the [learner model](0021-learner-model.md) (#58).

It builds on the runner ([TDD 0019](0019-arms-and-loops.md)), the gates ([TDD 0022](0022-learning-gates.md)), the practice items ([TDD 0023](0023-practice.md)), and sessions with no folder ([TDD 0017](0017-no-repo.md)). Two open pull requests change parts it needs:

- [#281](https://github.com/andresousadotpt/tako/pull/281): questions with three reasons, where `takod` knows the right one.
- [#282](https://github.com/andresousadotpt/tako/pull/282): the repo's test for a coding exercise.

**The screen:** [screen 16](../../design/previews/practice-and-learning/16-learning.png) shows a session in the [Explore loop](../loops/explore.md), at step 3 of 6. You trace a write through the code, on a map. It doesn't show the Learning loop. [Drawings](#drawings) lists the screens that do.

The Progress page ([TDD 0027](0027-progress.md)) shows your learning debt. Its **Start** is the short way to clear one skip. A learning session is the long way, with the same [rule](#what-clears-learning-debt).

## Goals

- All six steps run, in a repo and in a session with no folder, and the learner model gets your answers.
- The pick shows in under 100 ms, with no model.
- Your line at the end is the first thing the next session offers.
- The time limit never interrupts an answer.
- A skip in a learning session never makes learning debt.

## Non-goals

- **The trace** on screen 16. [TDD 0029](0029-trace.md) plans it, for the Explore loop.
- **The no-AI drill and "break it"** as forms of step 3. The drill needs its editor first ([TDD 0023](0023-practice.md#plan)).
- **Flash rounds** (#57) in a learning session.
- **Reminders to start one.**

## Design

You pick a topic and a time. Then one loop runs, with the arms tako has. `takod` decides everything that needs no model: the pick, the form, the time, and what counts.

### The loop file

`crates/takod/loops/learning.yaml`, with its prompts left out here:

```yaml
name: learning
shown_name: Learning
intent: learning
learning: full
stages:
    - stage: read
      arms: [researcher]
    - stage: pretest
    - gate: plan
    - stage: write
      arms: [writer]
    - stage: explain
    - stage: due
    - stage: close
    - stage: keep
```

| Step             | What covers it                                                             | What's missing                              |
| ---------------- | -------------------------------------------------------------------------- | ------------------------------------------- |
| 1 Pick           | Nothing. It comes before the loop                                          | The [pick](#the-pick)                       |
| 2 Pretest        | `read`: the Researcher finds one idea and its sources. Then the Coach asks | A stage that waits, and 2–3 questions       |
| 3 Learn by doing | The Writer and a [blank](0022-learning-gates.md#blanks)                    | A blank at every level                      |
| 4 Explain back   | The Coach and the [explain back](0022-learning-gates.md#explain-back) card | Another question, and no diff needed        |
| 5 Due items      | The cards and checks of the Practice page                                  | The cards inside a session                  |
| 6 Close          | The [retro](0022-learning-gates.md#the-retro), then the Scribe in `keep`   | The other question, and where its line goes |

The Researcher reads code and web pages, so one arm covers a repo and a topic with no repo. It reads before the pretest because each question needs a source. Until you answer, its thread is hidden like other arms' results are today.

**The Writer waits for Go,** like every arm that writes ([Loops](../loops/README.md#pick-a-loop)). Only the urgent loop goes without it. The gate comes after the pretest, so the plan can say which form you get, and where the code goes.

**What the loop format and `takod` can't do yet:**

- **A stage with no arms couldn't wait for you.** The runner passed straight through it, and the stage strip left it out. In a learning session, the four new stages wait since steps 3 and 5 of the [plan](#plan).
- **Only `predict`, `compare`, and `keep` may have no arms.** That's what the code does. [ADR 0024](../adrs/0024-arm-and-loop-files.md#loop-file) adds four more: `pretest`, `explain`, `due`, and `close`.
    - **They run only in a learning session.** In any other task, the runner passes through them.
    - **Your files keep working:** a stage with such a name and arms of its own works as before, also for an arm that joins it.
- **A loop can't have a branch,** so it can't pick a form by your level. It doesn't need one: `takod` adds the form to the Writer's prompt, as it does with the size of a blank.
- **Outside a learning session, the learning intent never leaves a blank.** `takod` counts it as work that changes no files, even with `learning: full`.
- **The explain back needed a high-stakes diff,** and the retro needed a closed compare. In a learning session, neither does since step 5 of the plan.
- **No skip in a learning session makes learning debt,** since steps 3 to 5 of the plan: not the pretest, a blank you hand back, or the explain back.
- **`/learning` with no words was an error.** The app opens the pick instead, and sends nothing until you press **Start**. That's only for the name `learning`: another loop with the learning intent needs a topic.

The new stages wait in the state the runner has for blanks, `waits_for_your_part`. So a restart works as it does for a blank today. The sidebar says what each one waits for: "Guess first", "1 part is yours", "Explain it back", "Due items", "What's unclear?", or "Go on".

**`learning: full` wins over the dial.** That's why blanks show with any setting, also Ship. @andresousadotpt decided on 2026-12-28 that blanks show in a learning session with any setting ([Loops](../loops/README.md#how-much-learning-the-dose-grid)).

### The pick

`takod` makes the list by rule, from files it already reads. Each source gives one row at most, in this order, and the list has five rows at most `[AI INFERRED]`:

| Source                | Which one                                                                         | The topic                 |
| --------------------- | --------------------------------------------------------------------------------- | ------------------------- |
| Your last line        | What was [still unclear](#the-close)                                              | The topic of that session |
| What you just shipped | The newest task with a `shipped` event, from the last 7 days `[AI INFERRED]`      | Its files                 |
| Learning debt         | The oldest skip, as on the Progress page                                          | Its files, or its repo    |
| Black box ledger      | The file that arms changed most often                                             | That file                 |
| Items for a session   | The file or concept with the most **Too hard** items. With none, items gone stale | That file or concept      |
| Your weakest ability  | The file below level 4 with the lowest share right, from 3 answers or more        | That file                 |

Below the list, you can always **name a topic**. The list comes from the learner model, so a new user sees only that field.

- **One topic, one row.** Two sources with the same files show once, at the higher place.
- **With a repo:** only the repos of the session. A file must be in your folder's `HEAD`, because the loop's worktree starts there. So a file that's new in an unmerged pull request comes later.
- **With something inside a repo:** the field also takes a file or a folder. The rows then come only from there.
- **Each source gives its first topic that's still there.** When a file is gone, the next one of the same source takes its place.
- **Your weakest ability** is per file, and never one you always got right. With no folder, it's per concept.
- **The name of a row** is your note's title for your last line, and the session's title for what you just shipped. Every other row has its file, its concept, or its repo.
- **With no folder:** only concepts, debt, and items that belong to no repo.
- **What a row starts** is always the same loop. The source sets the topic, and which skip you [picked](#what-clears-learning-debt). The weakest ability also sets what the pretest trains.
- **A prompt skips the pick.** `/learning how retries work`, or a prompt that Auto reads as learning, is a topic you named, with 25 minutes.
- **A topic you typed in the pick** gets the files that its name holds, like a prompt does. So "why lib/net.ts retries" has a file.
- **Pick another** is on the plan that waits for **Go**, and after no source was found. The new session takes the place of the old one. In any other state, `takod` refuses a second one.

The topic is saved in the run: a repo or none, up to 10 files, and up to 3 concepts `[AI INFERRED]`. Each step below uses it. A file you name in the prompt is a file of the topic.

### The time limit

25 or 50 minutes. 25 is picked at first `[AI INFERRED]`. The Researcher and the Writer get the number, so the part for you fits in it.

- **What counts:** the time the session is in view, in the window in front. In another app, or another session, the time stands still.
- **When it ends, nothing closes.** The open question, the blank, or the arm's turn finishes first, however long it takes.
- **Then only the end is left:** the explain back if you did the part, and the close. The due items stay in Practice. With no part done yet, the loop goes to the close.
- **Keep going** turns the limit off for this session.
- **After a restart or a break,** it goes on with the time that's left. The app sends the seconds with each answer, and once a minute. So a crash loses one minute at most.

`takod` looks at the time each time the loop goes on. So the change comes with your next answer, or when the arm's turn ends.

### The pretest

After `read`, the Coach asks 2 or 3 questions in one call, before any teaching. Each has three choices and **Don't know**, and you say how sure you are. Guessing first helps you remember, also when you're wrong ([Learning science](../learning/science.md#how-people-learn)).

- **`takod` checks the answers.** The Coach says which choice is right, and where a source shows it: a line of code, or a page that an arm opened. `takod` keeps that in the run's file and sends the app only the open question and its choices. So no second turn is needed.
- **`takod` sorts the choices** by a hash of their text, as it does for the reasons of an explain back. So the place of a choice gives nothing away.
- **At least one question** trains your weakest ability in the topic. `takod` refuses the questions when none does. With under 3 answers in each ability, any question will do.
- **Until your last answer,** the threads of the arms are hidden, as with an open guess.
- **After the last answer,** you see what was right, and where. A line says what to look for in the next step.
- **Skip** leaves the questions that are left, and the loop goes on.
- **The Coach has 60 seconds** `[AI INFERRED]`. After that, when it fails, or when `takod` restarts before the questions came, there's no pretest.
- **A topic you named** has no files and no concepts yet. It gets the files that the questions' sources are in, and the concepts that the Coach names.

**How it counts:** each answer is an `answered` or `gap` event with `question: pretest`. It counts for your abilities, your calibration, and your level. A task moves a level by one step at most, and its last answer wins ([TDD 0021](0021-learner-model.md#levels)). So what you show later in the session wins over a wrong pretest. If you stop after the pretest, it decides.

### Learn by doing

Your level in the topic before the pretest picks the form. For several files, it's their average, as in the dose grid. Files with no event don't count, and a topic with no events is level 0.

| Level | Form           | The Writer                                                           | You                                      |
| ----- | -------------- | -------------------------------------------------------------------- | ---------------------------------------- |
| 0–1   | Worked example | Writes one example and explains each step, then leaves a similar one | Fill a small blank                       |
| 2–3   | Try first      | Leaves a blank. It hands its own version only to tako                | Write it, then see both versions         |
| 4–5   | You write it   | Leaves a stub of the whole part, and says nothing on how             | Write it all. The Coach reviews the code |

- **The pretest can move the form by one,** for this session only. All right and none guessed: the next form. None right: the form before. This doesn't change your level.
- **A skipped pretest** doesn't move the form, and neither does one that wasn't ready.
- **The size** of the blank is small in the first form, your [skill dial](0021-learner-model.md#the-skill-dial) in the second (small at least), and large in the third. For several files, the smallest dial counts.
- **The Writer's own version** goes in the field `own` of `blank_leave`. Only the second form has it, and there it's required. `takod` keeps it in the run's file. Until you press **Done** or hand the blank back, the app doesn't get it, and the Writer's thread is hidden.
- **The Coach refuses the blank?** The Writer writes that code and leaves another part, once. Refused again, the blank opens as it is.
- **The Coach only reads your code,** as in any task. In the second form, it also gets the Writer's version. You can run the code yourself.

**After Done, the loop waits for you.** In any other task, it goes on at once. Here you first see what the Coach says, and in the second form both versions side by side. `takod` cuts yours out of the file: from the line with its name, to where the indentation ends. Then you pick:

| What you see                                 | What you can do                                                                  |
| -------------------------------------------- | -------------------------------------------------------------------------------- |
| The Coach's answer                           | **Change it**, or **Go on**                                                      |
| Not checked. It counts for nothing           | **Try again**, or **Go on**                                                      |
| The Writer's version of what you handed back | **Go on**. With no version, the Writer writes it, and the loop goes on by itself |
| The Writer left no part for you              | **Go on**                                                                        |

**It counts once:** right on the first check, close when it's right after a change, and wrong when you go on with a gap. A blank you hand back makes your next one smaller, and no debt.

**Where the code goes:**

| Session        | Where                   | What the Writer may do                                              |
| -------------- | ----------------------- | ------------------------------------------------------------------- |
| A repo         | The loop's own worktree | Use your real code, and take a part out. Your branch stays as it is |
| A plain folder | Your folder             | Make new files only                                                 |
| No folder      | The scratch folder      | Make new files                                                      |

A learning session never writes a `shipped` event, and offers no **Open PR**. Otherwise, an exercise would enter your black box ledger. Only opening a pull request writes that event, so `takod` keeps the worktrees of a learning session out of the session's pull request draft. Their paths are in `exercises`, in `pull-requests.yaml`.

### Explain it back

The Coach asks for one or two sentences on the idea, in the same turn that checks your part. The card, the check, and the second try are the ones that exist. The question "Why is this safe?" doesn't come in this loop. A right answer also [clears learning debt](#what-clears-learning-debt).

- **The question waits until the step starts,** so it never covers your part.
- **When the Coach hasn't asked by then,** like after a session with no part for you, `takod` tells it to ask. After 20 seconds, or when it fails, the question is "Explain the idea in one or two sentences."
- **The Coach checks the idea,** not a diff.
- **Right** goes on to the due items. So does **Skip**, and **Go on** after a gap or after **Not checked**.
- **Not checked** has **Try again**, which sends the same kind of answer as your first try.
- **A question that waits for a pull request** in the same session stays. It's back when the learning session is done.

### Due items

First up to 2 **Too hard** items on the topic, then up to 3 due items from other areas `[AI INFERRED]`. Mixing topics helps you remember ([Learning science](../learning/science.md#how-people-learn)). They use the cards, the checks, and the 20 answers a day of the Practice page. With no items, the loop goes on. Only after a right explain back does it wait, so you can read why it's right.

**Items marked Too hard** have `state: later`, which **Undo** takes away. This is the other way back:

1. They come in as a row of the pick, or because your topic has the same file or concept.
2. You learn first. Then the item asks its question.
3. **Right or close:** `takod` takes the state away. FSRS sets the next day, as for any answer.
4. **Wrong, or skipped:** it stays `later`, for another session. A wrong answer counts like any other.

### The close

"What's still unclear?" is the retro with another question. Your line is saved as a [note](../learning/notes.md) by you, as the retro's is today. The Scribe can make an item of it. The question comes in each learning session, also when the retro already asked in the same tako session.

**What the Scribe gets** is another list than after a delivery:

- **Your pretest answers** may become items, by the same rules as a guess: wrong, a gap, or right while guessing ([TDD 0022](0022-learning-gates.md#keep)).
- **Your explain back and your line** may too.
- **No diff,** because the exercise goes away. `takod` refuses an item whose source is a file that changed in the session, and a concept tag on a file outside your topic.

**Who sees the note:** arms in a session with the same repo can find it. A note with no repo is shown to every arm ([TDD 0025](0025-notes.md#what-an-arm-gets)). With no folder, the note gets no `repo`.

`takod` also writes a pointer to the note in `~/.tako/learner/unclear.json`. It holds no text of yours:

```json
[
    {
        "note": "2026-12-29-why-the-version-goes-up",
        "repo": "github.com/example/sync-service",
        "files": ["routes/sync.ts"],
        "concepts": ["versioning"],
        "at": "2026-12-29T10:04:00Z"
    }
]
```

- **`note`** is the note's [ID](0025-notes.md#the-file): its path under `notes/`, without `.md`.
- **One line per repo,** and one for no repo. A new line takes the place of the old one.
- **The next session with that repo** shows the note's title at the top of the pick. A session with no folder shows the one with no repo.
- **It goes away** when a session on it reaches the close, when you dismiss it, or when `takod` can't find the note. That's when you deleted it, or renamed its file: a renamed file is a new note. A reset of the learner model deletes it too.
- **Esc** saves nothing. With **Retro** off in Settings, the step is left out. The pointer you picked then goes away when the session is done.

### What counts

| What happened                    | In the learner model                                                                  |
| -------------------------------- | ------------------------------------------------------------------------------------- |
| A pretest answer                 | `answered` or `gap`, with `question: pretest`                                         |
| Your part                        | `answered` with `question: blank`, once the Coach checked it. It moves the skill dial |
| Explain back                     | `answered` with `question: explain_back`: right, close on the second try, or wrong    |
| The explain back is right        | Also one `cleared` event for each skip it [clears](#what-clears-learning-debt)        |
| A due item                       | What Practice writes                                                                  |
| A skip, or a blank you hand back | `skipped` with no `debt`                                                              |

**The black box ledger** needs no new event. A file leaves it with your first answer about it, or when you read it or write in it ([TDD 0021](0021-learner-model.md#ledgers)).

**With no folder,** events and items go to `learner/events.jsonl` and `~/.tako/practice/`, with the concepts of the topic. The scratch folder goes away with the session, so nothing names a file in it. The Coach names 1 to 3 concepts with the pretest. `takod` first matches them to the ones you have.

**Practice items** from this session need a source that stays: code in `HEAD`, or a page. Never the exercise.

### What clears learning debt

A skip clears when you explain its code back, and it's right on the first or on the second try. It's the same here and on the [Progress page](0027-progress.md#what-clears-an-item), for each type of question you skipped.

- **Reading isn't enough.** TDD 0021 clears a skip when "[you did it later](0021-learner-model.md#data)". What you skipped is a question, so you answer one. Reading clears only a black box.
- **It must be right,** as [before a pull request](0022-learning-gates.md#explain-back). There too, a gap that you leave goes to learning debt.
- **Not checked** clears nothing, and makes no new debt.

What one right answer clears:

- the skip you picked,
- each other skip that has files, when all of them are in your topic,
- each skip with no files but with concepts, when all of those are in your topic.

A skip with no files and no concepts, like a question in the Explore loop, clears only when you picked it.

`learner::clear` writes the `cleared` events, for the Progress page and for this session. It writes to the log of each repo that the skip is in.

### What it costs

| Uses a model                                                    | Uses none                    |
| --------------------------------------------------------------- | ---------------------------- |
| Researcher, Writer, Scribe: one turn each                       | The pick, the time, the form |
| Coach: the pretest, reading the blank, your part, your sentence | Checking the pretest         |
| The helper agent, for a due item that you answer in words       | Checking the other due items |

- **One Coach** for all its questions, in one agent session, as today.
- **One idea per session.** The Researcher hands over that idea and its sources, not a summary of the repo.
- **No Reviewer, Tester, or Splitter.**
- **No number here.** `make test-loops` with real agents and the [usage log](0001-token-use.md) will give it.

### Parts

| Part                                     | Where                                | Job                                                                           |
| ---------------------------------------- | ------------------------------------ | ----------------------------------------------------------------------------- |
| `learning.yaml`                          | `crates/takod/loops/`                | The loop                                                                      |
| `pick`, `learning_run`                   | `crates/takod/src/learning_session/` | The rows, and what the session is about                                       |
| `to_learn`, `unclear`                    | `crates/takod/src/learner/`          | What the log says you could learn, and the pointer                            |
| `form`, `pretest`, `your_part`, `prompt` | `crates/takod/src/learning_session/` | Level to form, the questions, what you do with your part, and the arms' words |
| `explains`, `due`, `close`, `time`       | `crates/takod/src/learning_session/` | The last three steps, and the time used                                       |
| `run`, `runner`, `shown`                 | `crates/takod/src/loops/`            | Stages that wait for you                                                      |
| `learner/clear`                          | `crates/takod/src/`                  | Write `cleared`, shared with the Progress page                                |
| `blank`, `explain`, `retro`, `coach`     | `crates/takod/src/learning/`         | What this session changes in each gate                                        |
| `learning_session`                       | `crates/protocol/src/`               | The messages                                                                  |
| `learning_session`                       | `crates/app/src/`                    | The pick, the time, the pretest, and both versions                            |

The app uses the parts it has for the rest: `stage_strip`, `blank_card`, `explain_card`, `retro_card`, and the cards of `practice_page`.

### Messages

| Message            | What it does                                                                                                                                          |
| ------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| `learning.suggest` | Takes a session and maybe a path. Gives the rows of the pick                                                                                          |
| `learning.dismiss` | Takes a `note`. Your last line goes away from the pick, and the note stays                                                                            |
| `arm.start`        | Gets one optional field, `learn`: the row or the topic, and the minutes                                                                               |
| `task.pretest`     | One answer: a choice and how sure you are, or a gap                                                                                                   |
| `task.time`        | The seconds used, or **Keep going**                                                                                                                   |
| `task.due`         | The due items are done, or you skip the rest                                                                                                          |
| `task.changed`     | Carries the topic, the pretest, the form, the time, the due items, what the explain back cleared, both versions of a blank, and how the session ended |

`task.blank` takes three more answers, and only in a learning session: **Change it**, **Try again**, and **Go on**. `task.explain`, `task.retro`, and `practice.answer` stay as they are. The Coach gets one new tool, `pretest_ask`: `concepts`, `look_for`, and 2 or 3 questions. Each has its `text`, its `ability`, 3 `choices`, the number of the `right` one, the `answer` in one sentence, and its source: `path` and `line`, or `url`. It sees the tool only in the pretest.

### Errors

| What happens                                        | What you get                                                                              |
| --------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| No row in the pick                                  | Only the field to name a topic                                                            |
| The Researcher finds no source                      | It says so with `result_set`. The loop stops, and you name another                        |
| The Coach is late, off, or fails before the pretest | No pretest. Your level picks the form                                                     |
| The Writer leaves no blank                          | A line says so. You go on to explain back                                                 |
| The Coach can't check your part or your sentence    | "Not checked", also after a restart. It counts for nothing, clears nothing, makes no debt |
| A due item's file is gone or changed                | It's left out                                                                             |
| The note can't be saved                             | Your line stays in the field, with **Try again**                                          |
| `unclear.json` can't be read                        | No row for it. The next close writes a new file                                           |
| No agent is ready                                   | The session can't start, as with any loop                                                 |

### Drawings

Screen 16 shows step 3 of a session in the Explore loop. Two more screens show the rest, in light and dark:

- **[Screen 269](../../design/previews/practice-and-learning/269-learning-session.png):** the pick, the pretest, the time in each state, the row in the sidebar, and a narrow window.
- **[Screen 270](../../design/previews/practice-and-learning/270-do-it-and-close.png):** the plan with **Go**, the three forms, explain back, due items, and the close.

## Options

| Option                                       | Verdict                                                                  |
| -------------------------------------------- | ------------------------------------------------------------------------ |
| **A loop file, with four stages tako runs**  | **Chosen.** The runner, restarts, and the stage strip already work       |
| The steps inside `predict` and `keep`        | No: the stage strip couldn't show where you are                          |
| Six steps in code of their own               | No: a second runner, and you couldn't change the loop                    |
| Check gates and the Reviewer, as in research | No: your answers there don't count in the learner model                  |
| One loop file per level                      | No: three files that differ in one prompt                                |
| Conditions in the loop format                | No: [TDD 0019](0019-arms-and-loops.md#non-goals) left them out           |
| **The pretest after an arm reads**           | **Chosen.** Each question has a source                                   |
| The pretest first, from what the model knows | No: it could ask about code that isn't there                             |
| **A model-free pick**                        | **Chosen.** It's fast, costs nothing, and you can see why a row is there |
| A model picks the topic                      | No: tokens before you chose anything                                     |
| **A time limit that waits for your answer**  | **Chosen.** You asked for time to learn                                  |
| A hard stop                                  | No: it cuts you off in the middle of an answer                           |
| A clock that runs while you're away          | No: a call would use up the session                                      |
| **A right explain back clears a skip**       | **Chosen.** You did it later, and the Progress page has the same rule    |
| Finishing the session clears it              | No: you could skip each question, and the debt would still go            |
| **A pointer to your note**                   | **Chosen.** Your text is in one place, and you can edit or delete it     |
| Your line in the session's file              | No: it would go away with the session                                    |

## Checks

- **Speed:** measure `learning.suggest` with the 1,000 items and 10,000 reviews of TDD 0023, and 10,000 learner events. The app counts the time, so `takod` needs no timer for it.
- **Privacy:** the pick, the time, and the checks of the pretest stay on your Mac.
    - **An agent gets** the topic, the code it may read, the file of your part, your sentence, and your last line when you pick it. Other arms can also find that line as a [note](#the-close). tako removes secrets from what you wrote, and the rules for files that agents can't read stay.
    - **With a topic from the web,** its words also go to the sites the Researcher opens.
    - **The learner log** gets no text of yours.
- **Security:** a learning session gives no arm more rights.
    - **`takod` runs a repo's code** only for a coding exercise, with the rules of [TDD 0023](0023-practice.md#the-coding-exercise). #282 still asks the owner to confirm them. An arm's command follows your [permission mode](../adrs/0013-permission-modes.md).
    - **The Researcher and the Coach only read.** Web pages can hold tricks, and the Writer gets the Researcher's handoff. So the Writer's commands ask as in any loop.
    - **Text from an arm** has a length limit, has its secrets removed, and shows as plain text.
- **Tests,** at the levels of [TDD 0004](0004-tests.md#levels):
    - **Unit:** each row of the pick, their order, and no doubles. Level and pretest to form. The time with a fake clock. Which skips a topic clears: all of its files, some of them, only concepts, and nothing at all. The time left after a restart. A pointer to a deleted note, and to a renamed one.
    - **Socket:** the right choice isn't sent before your answer. The Writer's version isn't sent before **Done**. The time ends while a question is open. A restart in each stage.
    - **End to end,** with the fake agent: all six steps in a repo, in a plain folder, and with no folder. The dial on Ship still leaves a blank. A right explain back clears debt, a gap and **Not checked** don't. No skip in the session makes debt. The Writer waits for **Go**. With no folder, the note has no repo. A **Too hard** item goes back. The closing line is the first row of the next session.
    - **UI:** each step, **Keep going**, the pick with no rows, and the keys.
    - **Real agents:** if the questions and the exercises are good. `make test-loops` runs them by command, after the owner's OK. The loop ran to its end on Claude Code on 2027-01-01.

## Plan

Steps 1 to 5 change no screen.

1. **No folder:** events and items with no repo go to their own files. `debt` is optional in `skipped`, as in [TDD 0026](0026-flash-rounds.md#friction). A note gets no scratch folder as its repo. Done.
2. **The pick:** `learning.suggest` and `learning.dismiss`. Done.
3. **The topic in `arm.start`, a stage that waits,** and the pretest. The loop files take the four names of ADR 0024. Done.
4. **The three forms:** a size per form, the Writer's version, and no `shipped` event. Done.
5. **The end:** explain back, **Too hard** items back to normal, `learner::clear`, `unclear.json`, and the time. Done.
6. **The drawings:** screens 269 and 270. Done.
7. **The app:** the pick, then each step. `learning.yaml` ships, and Auto takes it for the learning intent. Done.
8. **The docs:** the learning loop, practice, TDDs 0003, 0019, 0021, 0022, and 0023, and the glossary. Done, each with the step that made the change.
9. **The Explore loop** in a learning session, with screen 16. Done, in [TDD 0029](0029-trace.md).
10. **Side-by-side check** of screens 16, 269, and 270, in light and dark, with `make previews`. Done. [TDD 0029](0029-trace.md#what-the-screens-dont-show) says where the trace differs from screen 16.

## Open

Nothing.

What @andresousadotpt decided on 2026-12-31:

- **Screens [269](../../design/previews/practice-and-learning/269-learning-session.png) and [270](../../design/previews/practice-and-learning/270-do-it-and-close.png)** show a learning session from the pick to the close.

What @andresousadotpt decided on 2026-12-29:

- **A right explain back clears a skipped review,** here and on the Progress page. Reading clears only a black box.
- **tako runs four more stages itself:** `pretest`, `explain`, `due`, and `close`, in [ADR 0024](../adrs/0024-arm-and-loop-files.md#loop-file).
- **A skip in a learning session makes no learning debt,** also a blank you hand back. Nothing ships from it.
- **When the time is over,** the explain back and the close are left, without the due items.
- **Levels 0–1, 2–3, and 4–5 get the three forms,** and the pretest may move the form by one.
- **The Learning loop ships before the Explore loop's trace,** which waits for the brain map (#60).

## Sources

Read on 2026-12-29.

- Issue #58: the scope, and what done means. https://github.com/andresousadotpt/tako/issues/58
- The code on `main`: `crates/takod/src/loops/`, `learning/`, `learner/`, `practice/`, and `mcp/`
- Pretests, worked examples, trying first, and mixed practice: [Learning science](../learning/science.md)
