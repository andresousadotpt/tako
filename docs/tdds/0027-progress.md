# 0027 Progress

**Status:** Draft · 2026-12-29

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
| **Start**, and a skip that goes away | The log can hold a `cleared` event                                    | Nothing writes one. So a skip stays in learning debt forever                                                   |
| 5 of 8 tentacles, 2 items to go      | The levels                                                            | Nothing says what "master" means                                                                               |

**Esc isn't a skip today,** though screen 20 says "You pressed Esc on both." On a guess, Esc means "I don't know", which is a gap. An explain back has only a **Skip** button.

**The time learning took** is in the issue, but not on screen 20. A task's `took_seconds` isn't that time: it's how long the whole task took. The learning time is the `seconds` of each `answered` and `gap` event. A blank always saves 0, and a skip saves none. The length of a task goes with its session.

## Goals

- Every number comes from a file in `~/.tako` that you can open.
- Deleting a session changes no number.
- Clearing an item takes it off the ledger at once.
- The page opens in under 100 ms with a year of events.
- A month with no work costs you nothing.

## Non-goals

- **Team sharing** and the public profile. They need a server.
- **The learning session** (#58). It takes over **Start** when it's built.
- **What screen 20 doesn't show,** though [Motivation](../learning/motivation.md) names it: calibration, how much debt you cleared, and how long a delivery took.
- **Older months.** The page shows this month, and the change from the last one.

## Design

```text
 repos/<repo ID>/merged.jsonl ───┐
 repos/<repo ID>/events.jsonl ───┼─▶ progress.month ─▶ the numbers, the pet
 repos/<repo ID>/reviews.jsonl ──┘
 repos/<repo ID>/events.jsonl ─────▶ learner.debt ───▶ the ledger, the reminder
                    ▲
                    └── cleared ◀── learner.clear ◀── you read what Start opened
```

The files with no repo, `learner/events.jsonl` and `practice/reviews.jsonl`, count too. `takod` counts each time the page asks. It saves no totals, so no number can differ from its log.

### This month

- **A month** is a month on your calendar, in your Mac's time zone, as a day is in [Practice](0023-practice.md#which-items-are-ready). The files hold UTC. When you travel, an answer near midnight can move to the other month.
- **This month** goes from its first day until now. **Last month** is the whole month before it.
- **The change** shows only for predictions and areas, as on screen 20. No arrows, and no color for up or down.
- **The first month,** or a last month with too few answers: no "up from".
- **A new month:** the page asks again when its window becomes active on a new day.

### The numbers

| Number                | How `takod` counts it                                                                                                                                      |
| --------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Shipped**           | Pull requests that tako opened and that merged this month, by the host's time. The repos are the ones they're in                                           |
| **Predictions right** | Each guess with an outcome, once per task. Close counts as half, as for the [abilities](0021-learner-model.md#three-abilities). Gaps and skips don't count |
| **Areas proven**      | Concepts at level 4 or 5 now. "New" are those that were lower when the month began                                                                         |
| **Practice**          | Different items you answered this month. The same item twice is one                                                                                        |
| **Learning took**     | The `seconds` of the questions in your tasks this month, and next to it, those of practice                                                                 |

- **Fewer than 5 guesses** give no percentage. [Calibration](0021-learner-model.md#calibration) uses the same limit.
- **A push isn't a shipped PR.** Each push writes a `shipped` event, so those would count one PR several times.
- **A branch you merge with no PR** doesn't count: the number says "PRs".
- **"Most while arms worked"** shows when it's true for more than half of this month's answers that know it.

**An area is a concept here,** not a file ([Open](#open), 1). One guess can name 10 files, so files would count one good guess as 10 areas. The level at the start of the month needs no new data: `takod` counts the same log, and stops at that day.

### What tako starts to save

| Where                                 | What                                                                                                                     |
| ------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| `repos/<repo ID>/merged.jsonl`, new   | One line per merged PR: `at` and `url`                                                                                   |
| `reviews.jsonl`                       | `arms_worked`: if an arm worked when you answered                                                                        |
| `skipped` events                      | `how`: `skipped`, `peeked`, `handed_back`, `learning_off`, or `not_checked`, and `seconds` when no answer of it has them |
| `answered`, `gap`, `skipped` in tasks | The concepts of the first file, which is the one with the most changed lines in a guess                                  |
| `sessions/<session>.yaml`             | `debt_reminded`: the reminder was shown                                                                                  |

- **`merged.jsonl`** gets its line where tako notes that a PR ended. When `takod` starts, it also adds the merged PRs that your sessions still have. It never adds the same `url` twice.
- **What's lost stays lost:** PRs of sessions you deleted before this ships, and PRs that merge after you delete their session.
- **`learning_off`** means that the dial was on Ship, or the loop has `learning: none`. A black box from the same task then says that it shipped that way.
- **A question that tako leaves out** after many skips is no skip and no debt. Easier questions (#53) log it as a `not_asked` event of its own, and this page doesn't count it.
- **Old lines** have none of these fields. The page leaves out what it doesn't know.
- **Concepts come from the Scribe,** after your first guess about a file. So the next guess there is the first one that counts for them.

### The ledger

- **The rows** are the black boxes and the skipped reviews, the oldest first. Skips of the same question in the same repo share a row, with the age of the oldest.
- **The amber age** is on the oldest row, as on screen 20 `[AI INFERRED]`. The drawing doesn't say why it's amber.
- **The box** names the oldest item that **Start** can open. With an empty ledger, there's no box.
- **A skip about two repos** is in both logs. It shows once, and clearing it writes to both.

#### Start, until the learning session is there

**Start** opens one file for you to read. In a black box, it's that file. In a skip, it's the first file of the oldest event in the row.

1. **The session it came from still has the file in its Diff tab:** the session opens there. That also works after a merge, because [the Diff tab keeps the merged change](0011-git.md#after-a-pull-request-merges).
2. **Else** the file opens in the editor, in that session or in the newest one with a folder of the same repo on disk.
3. **No such session:** a new session, with the repo's folder picked. The rest is up to you.

What clears it:

- **A black box** goes away when you [read the file](0021-learner-model.md#ledgers). That works today.
- **A skip** goes away when you read the file after you pressed **Start**. The app counts from zero, also when you read the file before. Then it calls `learner.clear`. Without **Start**, reading clears no skip. Otherwise a peek would clear itself.
- **A skip with no file,** like a question in the Explore loop, goes away when **Start** opens its session. If that session is gone, the row waits for the learning session.

**You can't answer the old question again.** `takod` keeps only a session's newest task open, and you've seen the result by now. The learning session asks a new one, and clears the skip with the same `learner.clear`.

**A deleted session's name can come back.** A skip's ID has the session's name in it. So a `cleared` event counts only for skips before it in the log.

### The reminder

At most one per session, in the thread, under the line that says how long learning took:

> You have 3 items of learning debt. Clear one in 5 minutes?

The words are from the [urgent loop](../loops/urgent.md). It has **Start**, which opens the oldest skip. Black boxes don't count, because they aren't [learning debt](../../GLOSSARY.md).

- **Who decides:** `takod` knows the ledger, the dial, and the session, so it sends the reminder with the task. The app shows it once no card is open.
- **When:** the task's loop is done, no arm of the session works, and no question, blank, or pull request card is open.
- **Never** with the dial on Ship or a loop with `learning: none`, and never about a skip from the same session.
- **What counts as shown:** the line was on your screen, in the window in front. A line you didn't scroll to, or one behind another window, doesn't count.
- **After that,** the app calls `learner.reminded`, and `takod` saves it in the session's file. The line goes away with your next prompt, or when you leave the session. It never comes back there, also after a restart.

### The pet

| What you see                | When                                                                                                      |
| --------------------------- | --------------------------------------------------------------------------------------------------------- |
| A tentacle, and a name      | A concept at level 5: "You do it alone"                                                                   |
| The same, but paler         | Its [check](0021-learner-model.md#knowledge-fades) is due                                                 |
| It's gone                   | A wrong answer took the concept below level 5                                                             |
| The name with a dashed edge | The concept nearest to level 5, at level 3 or 4, with a practice item. "2 items to go" is the levels left |

- **8 tentacles at most.** With more concepts at level 5, the pet stays at 8.
- **Time alone takes nothing away.** The levels don't drop with time today: only a check comes due. A skip and a gap change nothing either.
- **Proven and mastered differ.** Level 4 is proven, and level 5 is mastered. So screen 20 can show 9 proven areas and 5 tentacles.
- **"Tentacle", never "arm",** in the app: an arm is an agent. The glossary and Motivation say "arm" for the pet, and change with the build.

### No streaks, and no reward for volume

- **Nothing counts days in a row,** and nothing says how long you were away.
- **No goal, no target, and no record.** The page never asks for more PRs or more items.
- **Shipped and Practice are plain facts:** no blue, and no change from last month.
- **The pet grows from right answers on different days or tasks,** never from the number of items. [One step per task](0021-learner-model.md#levels), or per day in practice, is the limit already.

### Parts

| Part                        | Where                  | Its one job                                                                       |
| --------------------------- | ---------------------- | --------------------------------------------------------------------------------- |
| `pull_requests/merged_log`  | `crates/takod/src/`    | Add a merged PR, and read them all                                                |
| `progress/month`            | `crates/takod/src/`    | The start of this month and of the last one, in a time zone                       |
| `progress/numbers`          | `crates/takod/src/`    | Count the numbers from the three logs                                             |
| `progress/pet`              | `crates/takod/src/`    | The mastered concepts, and the next one                                           |
| `progress_methods`          | `crates/takod/src/`    | Answer `progress.month`                                                           |
| `learner/ledgers`, `events` | `crates/takod/src/`    | Exist. They get the order, the session, `how`, and `cleared`                      |
| `progress`                  | `crates/protocol/src/` | The types of `progress.month`                                                     |
| `progress_page`             | `crates/app/src/`      | `mod` asks and keeps the state. `numbers`, `ledger`, and `pet` draw one part each |
| `reading_time`              | `crates/app/src/`      | Exists. It counts a file again after **Start**                                    |
| `debt_reminder`             | `crates/app/src/`      | The line in the thread, and when it was shown                                     |

A click on "You" in the sidebar's footer opens the page, and so does its row in the command palette. `Page::ALL` fills both the nav and the palette today, so the nav gets its own list without this page.

### Messages

| Message            | What it does                                                                                                  |
| ------------------ | ------------------------------------------------------------------------------------------------------------- |
| `progress.month`   | New. The numbers of this month, what they were in the last one, the learning time, and the pet                |
| `learner.debt`     | Exists. A black box gets its newest `session`, and `learning_off` when it shipped that way. A skip gets `how` |
| `learner.clear`    | New. `debt`: writes `cleared`. A second call changes nothing                                                  |
| `task.changed`     | Exists. It gets `debt_reminder`, with the count and the oldest skip, when it's time                           |
| `learner.reminded` | New. `session`: the reminder was shown                                                                        |

The open page asks again on `learner.changed`, `practice.changed`, and `pull_request.changed`. The app doesn't listen to `learner.changed` yet.

### Errors

| What fails                               | What you see                                                                        |
| ---------------------------------------- | ----------------------------------------------------------------------------------- |
| `takod` can't read a line of a log       | Nothing. It skips the line and says so in its own log, as today                     |
| `progress.month` or `learner.debt` fails | The reason in that part of the page, with **Try again**. The other part still works |
| `learner.clear` can't write              | The row stays, with the reason                                                      |
| `merged.jsonl` can't be written          | Nothing. `takod` logs it, and adds the PR at its next start if the session is there |
| **Start** finds no file                  | "The code is gone", as in [Practice](0023-practice.md#errors). The row stays        |
| `learner.reminded` can't be saved        | Nothing. The app remembers it until it quits                                        |

### Still to draw

Screen 20 shows one full month in light. No drawing shows these:

1. **The first month, empty,** and one with fewer than 5 guesses.
2. **Dark mode.**
3. **A narrow window.**
4. **The errors** above.
5. **A long ledger,** and an empty one. Also whether "Black boxes · Skipped" is a label or a filter. In the file, it's one gray text.
6. **The time learning took.** The issue asks for it, and screen 20 has no place for it.
7. **"Down from",** no change, and a last month with no number. Also Practice when most answers came with no arm working.
8. **The pet** with 0 to 8 tentacles, with a pale one, with more than 8 names, and with no next concept.
9. **The page without the team card,** since sharing isn't built.
10. **The reminder** in the thread.
11. **After Start:** how you see that an item is cleared, and the row that **Start** can't open.
12. **A row for each way to skip,** and an old row that doesn't know how. The words about Esc on screen 20 need new ones.

## Options

| Option                                    | Verdict                                                                  |
| ----------------------------------------- | ------------------------------------------------------------------------ |
| **Count from the logs each time**         | **Chosen.** One source, and a better rule counts old months again        |
| Save each month's totals                  | No: a second copy that can differ                                        |
| **A log of merged PRs per repo**          | **Chosen.** It stays when a session goes                                 |
| Read the PRs from the sessions            | No: a deleted session would lower your number                            |
| Ask the git host each time                | No: it's slow, fails offline, and counts PRs that tako didn't open       |
| **Start opens the code to read**          | **Chosen,** until #58. It's a review, and works with what's there        |
| No **Start** until #58                    | No: a skip could never leave the ledger                                  |
| **Start** sends a prompt to an arm        | No: it costs tokens before you asked for anything                        |
| **The reminder in the thread**            | **Chosen.** You see it when a task is over, and it can't cover your work |
| A notification, or a badge in the sidebar | No: tako [never nags](../planning/risks.md#people-skip-everything)       |

## Checks

- **Speed:** a year is about 11,000 events ([TDD 0021](0021-learner-model.md#data)) and 7,300 reviews ([TDD 0023](0023-practice.md#the-review-log)). The goal for `progress.month` is under 50 ms with both. It reads the events once, and sorts them by concept on the way. It runs on a thread for slow work, and only while the page is open.
- **Privacy:** nothing leaves your Mac, and no agent gets a tool for these numbers. `merged.jsonl` holds only a time and a link. **Reset** deletes your answers, so predictions, areas, the ledger, and the pet start again. Merged PRs and reviews stay.
- **Security:** concept names and paths come from repos and from the Scribe, so the page shows them as plain text.
- **Tests,** at the [levels of TDD 0004](0004-tests.md#levels):
    - **Unit:** the edges of a month in three time zones and over New Year. A guess about two repos counts once. Fewer than 5 guesses. An area that's new, and one that was there. A PR that's added twice. A `cleared` event before a skip with the same ID. The pet at a due check, and after a wrong answer.
    - **Socket:** `learner.clear` takes a skip out of `learner.debt` in every repo's log, and sends `learner.changed`. A second one changes nothing. `learner.reminded` stays after a restart.
    - **End to end:** a PR merges on the fake host, the session gets deleted, and the PR still counts. An urgent task leaves a skip that says `learning_off`.
    - **UI:** each state of the page. **Start** in its three cases. A read file clears a skip only after **Start**. The reminder shows once, and not while the window is behind another one.
    - **Speed:** an ignored test with a year of data, run in a release build, as for Practice.

## Plan

Steps 1 to 4 need no drawing. Step 1 comes first, because each deleted session loses its PRs.

1. **Save what gets lost:** `merged.jsonl` with its first fill, and `arms_worked`.
2. **Say more in the log:** `how` and `seconds` of a skip, and the concepts of a guess, an explain back, and a blank.
3. **Clear a skip:** `learner.clear`, the order of `cleared`, and the order and sessions of `learner.debt`.
4. **Count the month:** `progress.month`, with the pet.
5. **Draw** what's under [Still to draw](#still-to-draw). @andresousadotpt approves it.
6. **The page:** the numbers, the ledger, and **Start**.
7. **The pet.**
8. **The reminder.**
9. **Side-by-side check** of screen 20 and the new screens, in light and dark, with `make previews`.

Each step updates the docs it touches, like the file list in [TDD 0003](0003-storage.md#tako) and the events in [TDD 0021](0021-learner-model.md#data).

## Open

1. **What are "proven" and "mastered"?** Recommended: only concepts count, proven is level 4 or 5, and mastered is level 5. It fits the 9 and the 5 on screen 20. The other way is to count files or folders too. Then one guess can add several areas.
2. **Can the pet lose a tentacle?** Recommended: a due check only makes it paler, and only a wrong answer takes it away. The other way is that it goes when the check is due. Then a long break costs you.
3. **Does reading clear a skip until #58?** Recommended: yes, but only after **Start**. The other way is to wait for the learning session. Then no skip leaves the ledger until it ships.

## Sources

Read on 2026-12-29.

- The code on `main` at `14d69857`: https://github.com/andresousadotpt/tako/tree/14d69857
- What the page must do: https://github.com/andresousadotpt/tako/issues/61
- The learning session: https://github.com/andresousadotpt/tako/issues/58
