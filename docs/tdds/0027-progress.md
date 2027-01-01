# 0027 Progress

**Status:** Accepted · 2026-12-29

## Context

The Progress page shows [delivery and learning side by side](../learning/motivation.md#show-progress-with-real-numbers), with real numbers. This TDD plans the page, the ledger with **Start**, the pet, and the one learning-debt reminder per session. It covers #61.

The screen is [screen 20](../../design/previews/progress/20-progress.png), in light only. It shows:

- **The place:** "You" is selected in the sidebar's footer. The nav above has no row for the page.
- **The head:** "Progress", and "December so far · all repos".
- **Four numbers:** "14 PRs", "62%" of predictions right, "9" areas proven, and "41 items" of practice. Only the 62% is blue.
- **The ledger:** a blue box, "Clear one in 5 minutes? merge.ts is the oldest.", with **Start**. Under it, four rows: two black boxes and two skipped reviews, the oldest first. Then "tako reminds you of this at most once per session."
- **The pet:** "Your tako has 5 of 8 tentacles", "It grows one for each area you master.", five names, and "sync conflicts: 2 items to go" with a dashed edge.
- **Team sharing,** marked "Soon".

### What the code has today

Read on `main` at `14d69857`.

| On screen 20                         | The data today                                                        | What's missing                                                                                                 |
| ------------------------------------ | --------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------- |
| 14 PRs, merged in 4 repos            | `ended` in a session's `pull-requests.yaml`: how a PR ended, and when | It goes with the session. A new PR in the same worktree replaces it. Nothing records when a PR was opened      |
| 62%, up from 48% in November         | `answered` events, with their time and outcome                        | Nothing. A guess about two repos is one line in each log, so it must count once                                |
| 9 areas proven, 3 new                | The level of a file or a concept, counted from the log                | Nothing counts it for a past day. A guess names files and no concept, so only practice moves a concept's level |
| 41 items                             | `reviews.jsonl`: one line per answer                                  | Nothing                                                                                                        |
| Most while arms worked               | None                                                                  | A review doesn't say if an arm worked                                                                          |
| "Arms changed it 3 times", 18 days   | `learner.debt`: `times` and `since`                                   | The list isn't sorted by age, and has no session to open                                                       |
| "Shipped with Ship mode on"          | None                                                                  | A `shipped` event doesn't say which setting the learning dial had                                              |
| "You pressed Esc", "You peeked"      | A `skipped` event, with its question                                  | It doesn't say how you skipped                                                                                 |
| "Guess on the cache fix"             | The question and the files of the `skipped` event                     | An event holds no words about the task, and the session's title goes with the session                          |
| **Start**, and a skip that goes away | The log can hold a `cleared` event                                    | Nothing writes one. So a skip stays in learning debt forever                                                   |
| 5 of 8 tentacles, 2 items to go      | The levels                                                            | Nothing says what "master" means                                                                               |

**Esc isn't a skip today,** though screen 20 says "You pressed Esc on both." On a guess, Esc means "I don't know", which is a gap. An explain back has only a **Skip** button.

**The time learning took** is in the issue, but not on screen 20. A task's `took_seconds` isn't that time: it's how long the whole task took. The learning time is the `seconds` of each `answered` and `gap` event. A blank always saves 0, and a skip saves none. The length of a task goes with its session.

**A session's name can come back.** Delete the session `api`, and open a new one on the same folder. It's `api` again, and its first task is `task-1` again. An event names only these two, so two different tasks look like one:

- One of two guesses counts, and the newer answer takes the place of the older one. So a level can drop.
- What you read in the old session counts as read before the new one's pull request.

## Goals

- Every number comes from a file in `~/.tako` that you can open.
- Deleting a session changes no number.
- Clearing an item takes it out of the count at once. Its row says "Cleared" until you leave the page.
- The page opens in under 100 ms with a year of events.
- A month with no work costs you nothing.

## Non-goals

- **Team sharing** and the public profile. They need a server.
- **The learning session** (#58). It clears a skip by the same [rule](#what-clears-an-item).
- **What screen 20 doesn't show,** though [Motivation](../learning/motivation.md) names it: calibration, how much debt you cleared, and how long a delivery took.
- **Older months.** The page shows this month, and the change from the last one.

## Design

```text
 repos/<repo ID>/merged.jsonl ───┐
 repos/<repo ID>/events.jsonl ───┼─▶ progress.month ─▶ the numbers, the pet
 repos/<repo ID>/reviews.jsonl ──┘
 repos/<repo ID>/events.jsonl ─────▶ learner.debt ───▶ the ledger, the reminder
                    ▲
                    └── cleared ◀── learner.clear ◀── you explain the code back
```

The files with no repo, `learner/events.jsonl` and `practice/reviews.jsonl`, count too. `takod` counts each time the page asks. It saves no totals, so no number can differ from its log.

### This month

- **A month** is a month on your calendar, in your Mac's time zone, as a day is in [Practice](0023-practice.md#which-items-are-ready). The files hold UTC. When you travel, an answer near midnight can move to the other month.
- **This month** goes from its first day until now. **Last month** is the whole month before it.
- **The change** shows only for predictions and concepts, as on screen 20. No arrows, and no color for up or down.
- **The first month,** or a last month with too few answers: no "up from".
- **A new month:** the page asks again when its window becomes active on a new day.

### The numbers

| Number                | How `takod` counts it                                                                                                                                      |
| --------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Shipped**           | Pull requests that tako opened and that merged this month, by the host's time. The repos are the ones they're in                                           |
| **Predictions right** | Each guess with an outcome, once per task. Close counts as half, as for the [abilities](0021-learner-model.md#three-abilities). Gaps and skips don't count |
| **Concepts proven**   | Concepts at level 4 or 5 now. "New" are those that were lower when the month began                                                                         |
| **Practice**          | Different items you answered this month. The same item twice is one                                                                                        |
| **Learning took**     | The `seconds` of the questions in your tasks this month. Next to it, those of practice, flash rounds, and skips you cleared                                |

- **Fewer than 5 guesses** give no percentage. [Calibration](0021-learner-model.md#calibration) uses the same limit.
- **A push isn't a shipped PR.** Each push writes a `shipped` event, so those would count one PR several times.
- **A branch you merge with no PR** doesn't count: the number says "PRs".
- **"Most while arms worked"** shows when it's true for more than half of this month's answers that know it, and "most with no arm working" when it's false for more than half.

**The page says "concept", not "area".** In the [glossary](../../GLOSSARY.md), an area is a concept or a code area, and only concepts count here.

- **Files would count too much.** One guess can name 10 files, so one good guess could prove 10 areas at once.
- **One guess can still move several concepts:** those of its first file.
- **Most people start near 0.** Your old guesses name no concept, so only practice has counted for concepts so far.
- **The level at the start of the month** needs no new data: `takod` counts the same log, and stops at that day.

### What tako starts to save

| Where                                 | What                                                                                                                     |
| ------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| `repos/<repo ID>/merged.jsonl`, new   | One line per merged PR: `at` and `url`                                                                                   |
| `reviews.jsonl`                       | `arms_worked`: if an arm worked when you answered                                                                        |
| `skipped` events                      | `how`: `skipped`, `peeked`, `handed_back`, `learning_off`, or `not_checked`, and `seconds` when no answer of it has them |
| `shipped` events                      | `learning_off`: the change shipped with no learning, by the settings of the task that the event names                    |
| `answered`, `gap`, `skipped` in tasks | The concepts of the first file, which is the one with the most changed lines in a guess                                  |
| Every event with a session            | `session_made_at`: when that session was made. `sessions/<session>.yaml` gets it too                                     |
| `sessions/<session>.yaml`             | `debt_reminded`: the reminder was shown                                                                                  |

- **`merged.jsonl`** gets its line where tako notes that a PR ended. When `takod` starts, it also adds the merged PRs that your sessions still have. It never adds the same `url` twice.
- **What's lost stays lost:** PRs of sessions you deleted before this ships, PRs that merge after you delete their session, and old merges that tako saved without a time.
- **`learning_off`** means that the dial was on Ship, or the loop has `learning: none`. A black box takes it from its newest `shipped` event, never from a skip. Ship mode doesn't always leave a skip: in an area you know, Balanced wouldn't ask for a guess either.
- **`session_made_at`** tells two sessions with the same name apart. A task is the session's name, this time, and the task's number, everywhere `takod` counts per task or per session, and where **Start** looks for the session. The ID of a new skip holds the time too, so clearing one skip never clears another.
- **A question that tako leaves out** after many skips is no skip and no debt. Easier questions (#53) log it as a `not_asked` event of its own, and this page doesn't count it.
- **Old lines** have none of these fields. The page leaves out what it doesn't know. Two old sessions with the same name still count as one.
- **Concepts come from the Scribe,** after your first guess about a file. So the next guess there is the first one that counts for them.

### The ledger

- **The rows** are the black boxes and the skipped reviews, the oldest first.
- **A skip's name** is its question and its first file, like "Skipped: guess on cache.ts". With no file, it's the repo: "Skipped: guess in web". Both come from the event, so the name stays when the session is gone. "The cache fix" on screen 20 can't be built: the log keeps [no text of yours](0021-learner-model.md#data).
- **Skips of the same question in the same repo share a row,** like "Skipped: 2 explain-backs in web", with the age of the oldest. The line under it says how you skipped, when that's the same for all of them.
- **The amber age** is on the oldest row, as on screen 20 `[AI INFERRED]`. The drawing doesn't say why it's amber.
- **The box** names the oldest item that **Start** can open. With no such item, there's no box.
- **A skip about two repos** is in both logs. It shows once, and clearing it writes to both.

#### What clears an item

| Item      | It goes away when                                                                                   |
| --------- | --------------------------------------------------------------------------------------------------- |
| Black box | You read the file, answer about it, or write in it ([TDD 0021](0021-learner-model.md#ledgers))      |
| Skip      | You explain the code back in one or two sentences, and it's right on the first or on the second try |

The rule for a black box works today. The rule for a skip is new. It's the same on this page and in a learning session ([TDD 0028](0028-learning-session.md#what-clears-learning-debt)):

- **Reading isn't enough.** TDD 0021 clears a skip when "you did it later". What you skipped is a question, so you answer one.
- **It must be right,** as [before a pull request](0022-learning-gates.md#explain-back). There too, a gap that you leave goes to learning debt.
- **Not checked** clears nothing, and makes no new debt.
- **What one answer clears:** the skip you picked, and each other skip that has files, when you explained all of them. With **Start**, you explained the file it opened.

#### Start

**Start** opens one file. For a black box, it's that file. For a row of skips, it's the first file of the oldest one. One **Start** clears one skip, not the row: the row then counts one less.

1. **The session it came from still has the file in its Diff tab:** the session opens there. That also works after a merge, because [the Diff tab keeps the merged change](0011-git.md#after-a-pull-request-merges).
2. **Else** the file opens in the editor, in that session or in the newest one with a folder of the same repo on disk.
3. **No such session:** a new session, with the repo's folder picked. The rest is up to you.

A black box is done once you've read the file. For a skip, a card also asks "What does this code do, and why?" You've seen the result of the old question by now, so tako can't ask it again.

1. **You write** one or two sentences, with the code in view.
2. **The [helper agent](0023-practice.md#how-each-format-is-checked) of the Practice page checks them.** It needs no session and has no tools. It gets the question, your words, and the code: the change when the session still has it, else the file.
3. **Right:** `takod` writes an `answered` event with `question: explain_back`, and a `cleared` one. The card says in one sentence what the code does.
4. **A gap:** the card shows it, and you can try once more. After a second gap, the answer counts as wrong, and the skip stays.
5. **Nobody can check it:** no agent is ready, it takes over 20 seconds, or it's a file that agents can't read. Nothing counts, and the skip stays.

The answer's event names no session and no task, like an answer on the Practice page. So it never counts as taking part in the old task.

- **Esc** closes the card, and makes no new debt.
- **In a narrow window** the card is under the code, because the thread isn't next to it.
- **The keyboard goes to the card,** also after the editor has opened the file.
- **One file stands for the whole skip,** also when the guess was about 10. The explain back before a pull request is about one file too.
- **A skip with no file,** like a question in the Explore loop, waits for the [learning session](0028-learning-session.md#what-clears-learning-debt).

### The reminder

At most one per session, at the end of the task in the thread. It's under the line that says how long learning took. That line is missing when no question took time, and then the reminder takes its place.

> You have 3 items of learning debt. Clear one in 5 minutes?

The words are from the [urgent loop](../loops/urgent.md). It has **Start**, for the oldest skip with a file. When no skip has one, there's no reminder. Black boxes don't count, because they aren't [learning debt](../../GLOSSARY.md).

- **Who decides:** `takod` knows the ledger, the dial, and the session. The app knows which cards are open. So the app asks `learner.reminder` when the task is over and no card is open. `takod` counts at that moment, so the number is never old.
- **When:** the task's loop is done, no arm of the session works, and no question, blank, or pull request card is open.
- **Never** with the dial on Ship or a loop with `learning: none`, and never about a skip from the same session.
- **What counts as shown:** the line was on your screen, in the window in front. A line you didn't scroll to, or one behind another window, doesn't count.
- **After that,** the app calls `learner.reminded`, and `takod` saves it in the session's file. The line goes away with your next prompt, after **Start**, or when you leave the session. It never comes back there, also after a restart.

### The pet

| What you see                | When                                                                                                       |
| --------------------------- | ---------------------------------------------------------------------------------------------------------- |
| A tentacle, and a name      | A concept at level 5: "You do it alone"                                                                    |
| The same, but paler         | Its [check](0021-learner-model.md#knowledge-fades) is due: after a long break, or right after a gap        |
| It's gone                   | A wrong answer took the concept below level 5                                                              |
| The name with a dashed edge | The concept nearest to level 5, at level 3 or 4, with a practice item. "2 levels to go" is the levels left |

- **8 tentacles at most.** With more concepts at level 5, the pet stays at 8. It names the 8 you proved last, and how many more there are.
- **Time alone takes nothing away.** The levels don't drop with time today: only a check comes due.
- **A skip changes nothing.** A gap, like "I don't know", makes the check due now. So the tentacle gets paler at once, but it stays.
- **Proven and mastered differ.** Level 4 is proven, and level 5 is mastered. So the page can show 9 proven concepts and 5 tentacles, the numbers of screen 20.
- **"Tentacle", never "arm",** in the app: an arm is an agent. A tentacle grows for each concept you master, as in [Motivation](../learning/motivation.md#your-tako-is-your-knowledge).

### No streaks, and no reward for volume

- **Nothing counts days in a row,** and nothing says how long you were away.
- **No goal, no target, and no record.** The page never asks for more PRs or more items.
- **Shipped and Practice are plain facts:** no blue, and no change from last month.
- **The pet grows from right answers on different days or tasks,** never from the number of items. [One step per task](0021-learner-model.md#levels), or per day in practice, is the limit already.

### Parts

| Part                        | Where                  | Its one job                                                                               |
| --------------------------- | ---------------------- | ----------------------------------------------------------------------------------------- |
| `pull_requests/merged_log`  | `crates/takod/src/`    | Add a merged PR, and read them all                                                        |
| `progress/month`            | `crates/takod/src/`    | The start of this month and of the last one, in a time zone                               |
| `progress/numbers`          | `crates/takod/src/`    | Count the numbers from the three logs                                                     |
| `progress/pet`              | `crates/takod/src/`    | The mastered concepts, and the next one                                                   |
| `progress_methods`          | `crates/takod/src/`    | Answer `progress.month`                                                                   |
| `learner/ledgers`, `events` | `crates/takod/src/`    | Exist. They get the order, the session, `how`, and `cleared`                              |
| `learner/clear`             | `crates/takod/src/`    | Check your words, and write `cleared`. The learning session writes it here too            |
| `learner/reminder`          | `crates/takod/src/`    | If it's time for a reminder in a session, and what it says                                |
| `practice/helper`           | `crates/takod/src/`    | Exists. It also checks words that belong to no practice item                              |
| `progress`                  | `crates/protocol/src/` | The types of `progress.month`                                                             |
| `progress_page`             | `crates/app/src/`      | `mod` asks and keeps the state. `numbers`, `ledger`, and `pet` draw one part each         |
| `clear_card`                | `crates/app/src/`      | The question after **Start**, your words, and what the check says. `place` finds the code |
| `debt_reminder`             | `crates/app/src/`      | The line in the thread, and when it was shown                                             |

A click on "You" in the sidebar's footer opens the page, and so does its row in the command palette. `Page::ALL` fills the palette, and `Page::IN_THE_NAV` the nav, without this page.

### Messages

| Message            | What it does                                                                                                                            |
| ------------------ | --------------------------------------------------------------------------------------------------------------------------------------- |
| `progress.month`   | New. The numbers of this month, what they were in the last one, the learning time, and the pet                                          |
| `learner.debt`     | Exists. A black box gets its newest `session`, and `learning_off` when it shipped that way. A skip gets `how`                           |
| `learner.clear`    | New. The skip's `debt`, your words, and the try. Gives the verdict, or `why` nobody checked it. Only a right one writes `cleared`, once |
| `learner.reminder` | New. `session`. Gives the count and the oldest skip with a file, or nothing when it's not time for a reminder                           |
| `learner.reminded` | New. `session`: the reminder was shown                                                                                                  |

The open page asks again on `learner.changed`, `practice.changed`, and `pull_request.changed`.

### Errors

| What fails                               | What you see                                                                        |
| ---------------------------------------- | ----------------------------------------------------------------------------------- |
| `takod` can't read a line of a log       | Nothing. It skips the line and says so in its own log, as today                     |
| `progress.month` or `learner.debt` fails | The reason in that part of the page, with **Try again**. The other part still works |
| `learner.clear` can't write              | The card keeps your words, with the reason and **Try again**. The skip stays        |
| Nobody can check your words              | "Not checked" on the card, with **Try again**. The skip stays                       |
| `merged.jsonl` can't be written          | Nothing. `takod` logs it, and adds the PR at its next start if the session is there |
| **Start** finds no file                  | "The code is gone" on the Progress page, as in [Practice](0023-practice.md#errors)  |
| `learner.reminded` can't be saved        | Nothing. The app remembers it until it quits                                        |

### Drawings

Screen 20 shows one full month in light. Two more screens show the rest, in light and dark, and win where they differ:

- **[Screen 263](../../design/previews/progress/263-progress-states.png):** the page in a full month, in the first month, in a narrow window, and with errors. **Learning took** is the fifth number. There's no team card, because sharing isn't built.
- **[Screen 264](../../design/previews/progress/264-ledger-and-pet.png):** the pet from 0 to 8 tentacles, and with pale ones. The other texts of a number. A long ledger shows the 4 oldest rows and **Show all**. **Clear one**, the card after **Start**, and the reminder.

"2 black boxes · 3 skipped" over the ledger is a label, not a filter.

## Options

| Option                                    | Verdict                                                                  |
| ----------------------------------------- | ------------------------------------------------------------------------ |
| **Count from the logs each time**         | **Chosen.** One source, and a better rule counts old months again        |
| Save each month's totals                  | No: a second copy that can differ                                        |
| **A log of merged PRs per repo**          | **Chosen.** It stays when a session goes                                 |
| Read the PRs from the sessions            | No: a deleted session would lower your number                            |
| Ask the git host each time                | No: it's slow, fails offline, and counts PRs that tako didn't open       |
| **A right explain back clears a skip**    | **Chosen.** You did it later, and the learning session has one too       |
| Reading the file clears it                | No: it tests nothing, and the learning session would need the same rule  |
| Only the learning session clears it       | No: it takes 25 minutes, and the reminder says 5                         |
| **Start opens the code first**            | **Chosen.** It works with what's there, and costs nothing until you send |
| **Start** sends a prompt to an arm        | No: it costs tokens before you asked for anything                        |
| **The reminder in the thread**            | **Chosen.** You see it when a task is over, and it can't cover your work |
| A notification, or a badge in the sidebar | No: tako [never nags](../planning/risks.md#people-skip-everything)       |

## Checks

- **Speed:** a year is about 11,000 events ([TDD 0021](0021-learner-model.md#data)) and 7,300 reviews ([TDD 0023](0023-practice.md#the-review-log)). The goal for `progress.month` is under 50 ms with both. It reads the events once, and sorts them by concept on the way. It runs on a thread for slow work, and only while the page is open.
- **Privacy:** the numbers stay on your Mac, and no agent gets a tool for them. When you clear a skip, your words and the code go to the helper agent, with secrets removed. It never gets a file that agents can't read. That's one short turn per try. `merged.jsonl` holds only a time and a link. **Reset** deletes your answers, so predictions, concepts, the ledger, and the pet start again. Merged PRs and reviews stay.
- **Security:** concept names and paths come from repos and from the Scribe, so the page shows them as plain text.
- **Tests,** at the [levels of TDD 0004](0004-tests.md#levels):
    - **Unit:** the edges of a month in three time zones and over New Year. A guess about two repos counts once. Fewer than 5 guesses. A concept that's new, and one that was there. A PR that's added twice. The pet at a due check, after a gap, and after a wrong answer. Two sessions with the same name: two guesses count twice, no level drops, and clearing one skip leaves the other. The name of a skip with and without a file.
    - **Socket:** a right `learner.clear` takes a skip out of `learner.debt` in every repo's log, and sends `learner.changed`. A gap, and an answer that nobody checked, leave it there. A second right one changes nothing. `learner.reminded` stays after a restart.
    - **End to end:** a PR merges on the fake host, the session gets deleted, and the PR still counts. An urgent task leaves a skip that says `learning_off`. In an area you know, it leaves no skip, but its black box still says so.
    - **UI:** each state of the page. **Start** in its three cases. Reading a file clears its black box, and no skip. The card with a right answer, a gap, and no check. The reminder shows once, with and without the "Learning took" line, and not while the window is behind another one.
    - **Speed:** an ignored test with a year of data, run in a release build, as for Practice.

## Plan

Steps 1 to 4 need no drawing. Step 1 comes first, because each deleted session loses its PRs.

1. **Save what gets lost:** `merged.jsonl` with its first fill, and `arms_worked`.
2. **Say more in the log:** `session_made_at`, `learning_off`, `how` and `seconds` of a skip, and the concepts of a guess, an explain back, and a blank.
3. **Clear a skip:** `learner.clear` with its check, and the order and sessions of `learner.debt`.
4. **Count the month:** `progress.month`, with the pet.
5. **The drawings:** screens 263 and 264. Done.
6. **The page:** the numbers, the ledger, **Start**, and the card. Done.
7. **The pet.** Done.
8. **The reminder.** Done.
9. **Side-by-side check** of screens 20, 263, and 264, in light and dark, with `make previews`. Done.

Each step updates the docs it touches, like the file list in [TDD 0003](0003-storage.md#tako) and the events in [TDD 0021](0021-learner-model.md#data).

## Open

Nothing.

What @andresousadotpt decided on 2026-12-31:

- **Screens [263](../../design/previews/progress/263-progress-states.png) and [264](../../design/previews/progress/264-ledger-and-pet.png)** show the page, the ledger, the pet, **Clear one**, and the reminder.

What @andresousadotpt decided on 2026-12-29:

- **Only concepts count** as proven and mastered. Proven is level 4 or 5, and mastered is level 5. So the page says "concept", not "area", and the pet gets other names than on screen 20.
- **Only a wrong answer takes a tentacle away.** A due check makes it paler, and "I don't know" does that at once.
- **A right explain back clears a skipped review,** here and in the learning session. Reading clears only a black box.
- **Shipped and Practice show no change from last month,** because tako doesn't reward volume.

## Sources

Read on 2026-12-29.

- The code on `main` at `14d69857`: https://github.com/andresousadotpt/tako/tree/14d69857
- What the page must do: https://github.com/andresousadotpt/tako/issues/61
- The learning session: https://github.com/andresousadotpt/tako/issues/58
