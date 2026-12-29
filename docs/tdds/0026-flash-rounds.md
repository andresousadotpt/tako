# 0026 Flash rounds

**Status:** Draft · 2026-12-29

## Context

A [flash round](../learning/practice.md#flash-rounds) is 3 quick practice items while arms work, in about 60 seconds. The [Practice page](0023-practice.md) and its days work already, but nothing asks you an item while you wait. This TDD plans when a round is offered, which items it asks, and how it ends ([#57](https://github.com/andresousadotpt/tako/issues/57)).

**What the docs decide already:**

- One tap each, and only items you've seen before. About 85% right, easier after two misses, harder after many right. A wrong answer is a short reveal. **Too hard** has no penalty ([Practice](../learning/practice.md#flash-rounds)).
- The items come from the same list as the Practice page, at most 20 a day ([Practice](../learning/practice.md#the-practice-page)).
- Learning prompts never show while you type fast ([Respect flow](../product/workspace.md#respect-flow)), and tako never nags ([Risks](../planning/risks.md#people-skip-everything)).
- The setting **Flash rounds** is on by default ([Settings](../product/settings.md#loops-and-learning)).
- tako measures the time and the skips of a flash round, and asks less when you skip a lot ([Friction](../learning/model.md#friction)).
- The review log is a file, and FSRS counts from it ([ADR 0005](../adrs/0005-storage-search.md)).

Everything else here is a proposal.

**No screen shows a flash round yet.** Step 1 draws it. It matches these:

- [Screen 1](../../design/previews/ship-a-feature/1-workspace.png) and [238](../../design/previews/ship-a-feature/238-guess.png): the guess card, in the same place on top of the composer.
- [Screen 17](../../design/previews/practice-and-learning/17-practice.png), [245](../../design/previews/practice-and-learning/245-after-you-answer.png), and [246](../../design/previews/practice-and-learning/246-the-rest.png): the rows of an item, the right answer, and **Too hard** and **Flag** with **Undo**.
- [Screen 30](../../design/previews/repos-and-settings/30-loops-and-learning.png) and [223](../../design/previews/repos-and-settings/223-pictures-states.png): the setting, and its pictures.

## Goals

- A round never takes the focus, covers a question, or makes an arm wait.
- At most one offer an hour, also after `takod` restarts.
- Choosing an item takes under 50 ms with 1,000 items, and no model.
- No timer, no message, and no drawing while no arm works.

## Non-goals

- **The menu bar's item** (#69). A click on it opens a round ([ADR 0006](../adrs/0006-system.md)). That issue plans it.
- **The learning session** (#58). It has its own items, and decides if arms at work there offer a round.
- **Items you've never answered, or that aren't ready.** They stay on the Practice page.
- **A score or a streak.** You see each answer, and no total.

## Design

```text
arms start ─▶ 10 quiet seconds ─▶ practice.offer ─▶ "3 quick items" ─▶ Start
                                                                        │
    the round ends ◀── after 3, or the arms finish ◀── practice.quick_item, practice.answer
```

The app knows what you do and see, so it finds the quiet moment. `takod` has the logs, so it decides if a round is due and which item comes next.

### When a round is offered

The offer is one line on top of the composer, with **Start** and **Not now**. **Start** opens the first item and moves the focus to it. **Not now** closes the offer. The offer itself never takes the focus. Tab from the empty composer reaches it.

The app asks `takod` for an offer when all of this is true for 10 seconds `[AI INFERRED]`:

- The session you look at has [arms at work](#which-arms-count).
- tako's window is in front, and the composer is on the screen and empty.
- You pressed no key in tako, and the focus isn't in the editor, a terminal, or a field with text.
- [No question is open](#never-over-a-question) in this session. When a question closes, the 10 seconds start again.

It asks once each time a session's arms start to work, not again until they finish and start again. The offer goes away when the arms finish.

`takod` answers with how many items the round has, 3 at most. It says 0, and the app shows nothing, when one of these is true:

| Rule                                                      | Where it comes from                                                      |
| --------------------------------------------------------- | ------------------------------------------------------------------------ |
| `flash_rounds` is off                                     | [The setting](#the-setting)                                              |
| The task's dial is Ship, or its loop has `learning: none` | [TDD 0022](0022-learning-gates.md#which-gates-run)                       |
| The last offer was under an hour ago, in any session      | [The saved time](#data)                                                  |
| No item [fits](#which-items-fit), or you did 20 today     | The practice items and the review log                                    |
| You skip a lot, and it isn't the third time               | [Friction](#friction). `takod` checks it last, and the hour starts again |

- **The dose doesn't count.** A task that you know, with low stakes, has no guess. A round isn't about the task, so it can still come.
- **1 or 2 items make a shorter round.** The offer says how many.

### Which arms count

An arm works when it's in a turn, isn't paused for a limit, and doesn't wait for another arm.

| The session has    | It's at work while                                                                                        |
| ------------------ | --------------------------------------------------------------------------------------------------------- |
| A loop             | The loop's state is `running` and an arm of its stages works, or the loop goes from one stage to the next |
| A loop that's over | An arm of its stages works, since you sent it a prompt                                                    |
| No loop            | Any of its arms works                                                                                     |

- **The Coach and the Scribe don't count.** They're in no stage, and you don't wait for them.
- **Not counted either:** an arm in its own CLI, since `takod` can't see its turns, and every bot.
- **Every arm is paused for a limit:** nobody works. That can take hours, so it's no reason for a round.

**More than one session.** A round belongs to the session where you started it, and only the arms of that session end it. When you go to another session, the card stays behind. While a round is open, no other session offers one.

### Never over a question

The offer and the card hide while the session asks you something. They come back after it, if the arms still work:

- a permission prompt, a plan or a gate that waits, or a failed arm
- a guess, also one that's still coming, an explain back, a blank, or the retro
- the trust question, **Keep this rule?**, the card of a pull request, or a first message you haven't sent

**An open compare** stops an offer too. It doesn't hide an item you're answering: it shows in the thread, and takes the focus only when you're done.

**The key you were about to press can't answer the question.** When the card hides, the focus goes to the composer, and the new question doesn't take it. So a **1** for an item is a character in the composer. The composer keeps the focus until you move it yourself or send a message, also while it's empty and when the guess comes later.

### Which items fit

`takod` looks at every ready item, not only at the list of the Practice page. That list has the hardest items first and stops at what's left of today's 20, so after a break it could hold nothing that fits. A round uses the 20 only as a count: it never asks more items than you have left today. An item fits when all of these are true:

- **You've answered it before:** its [log](0023-practice.md#the-review-log) has a line since it was made.
- **It isn't hard:** FSRS gives you a chance of 60% or more to know it. The others stay on the Practice page.
- **Its code didn't change.** Those items ask for your own words.
- **Its format takes a tap:**

    | Format                               | In a round | Why                                                       |
    | ------------------------------------ | ---------- | --------------------------------------------------------- |
    | Multiple choice, trace, break it     | Yes        | One tap                                                   |
    | Flashcard                            | Yes        | Space to flip, then one tap to rate it. See [Open](#open) |
    | Lines in order                       | No         | Several moves                                             |
    | Explain back, coding exercise, drill | No         | You write                                                 |

- **You can read it in about 15 of its 20 seconds:** at most 60 words in the question with its choices or its back, and at most 8 lines of code or error. Both are starting points `[AI INFERRED]`.
- **You didn't see it in this round,** and didn't skip it in a round today.

### About 85% right

FSRS already gives the chance that you know an item now (`chance_to_know_it` in `practice/days.rs`). So the next item is the one whose chance is closest to an aim. When two are equally close, the one you may forget first wins.

One pure function gives the aim. It reads the ratings from flash rounds in the review log, newest first, over all repos and days:

```rust
fn aim(newest_first: impl Iterator<Item = Rating>) -> f32
```

| Your last answers in flash rounds | Aim  |
| --------------------------------- | ---- |
| 2 or more wrong in a row          | 0.95 |
| 6 or more right in a row          | 0.75 |
| Anything else, or none yet        | 0.85 |

- **Wrong** is `again` in the log. Every other rating is right.
- **It goes back on its own:** one right answer ends the easier items, and one wrong answer ends the harder ones.
- **The aim is limited by what's ready.** With FSRS's default numbers, an item you got right is usually at about 90% on its day, and at 86 to 89% a week later. One you knew before and then got wrong is at 76 to 84% the next day. An item you only ever got wrong is at 53%, so it doesn't fit.
- **0.75, 0.95, 60%, and 6 in a row** are starting points `[AI INFERRED]`. [The log](#data) shows if you're near 85%.

### A round

1. The card shows the item and its place, like "1 of 3". There's no countdown: 60 seconds is the size of a round, not a limit.
2. **You answer** with **1** to **4** or a click. A flashcard flips with Space, then **1**, **2**, or **3** rates it.
3. **Right:** the row turns green, and the next item comes after 1 second. To stay longer, press Space or put the mouse on the card: then it waits for **Next**. A flashcard you rated goes on at once.
4. **Wrong:** the right answer and its source show in one line. The card waits for **Next** or Space, since reading the answer is what teaches you. The explanation stays on the Practice page.
5. After the last item, the card closes, and the focus goes to the composer.

**With VoiceOver on,** the card always waits for **Next**, also when you're right. VoiceOver reads "Right" or "Wrong", then the right answer, and then **Next** has the focus.

| You press    | What happens                                                                                                  |
| ------------ | ------------------------------------------------------------------------------------------------------------- |
| **Skip**     | The item stays ready, and the next one comes                                                                  |
| **Too hard** | It waits for a [learning session](../loops/learning.md). One line takes its place, with **Undo** and **Next** |
| **Flag**     | The same line, for a wrong item. It leaves your list                                                          |
| The source   | What **Read this** opens on the Practice page. Only after you answer                                          |
| Esc          | The round ends. The open item stays ready                                                                     |

**Skip**, **Too hard**, and **Flag** use up one of the 3 places, so a round stays short. None of them counts as a wrong answer.

**The next day.** An answer goes through `practice.answer`, like on the Practice page. So FSRS gives the same [day](0023-practice.md#when-an-item-comes-back): right is Good, wrong is Again and comes back tomorrow, and a flashcard has its three ratings. It counts for the 20 a day.

**The arms finish while you answer.** The round is over: no other item comes, and a line on the card says so. The item in front of you stays until you answer it, press Esc, or leave the session. A guess works [the same way](0022-learning-gates.md#compare). For a round, this is new: see question 4 under [Open](#open). A [question](#never-over-a-question) that hides the card now ends it. When you're in another session, the round just ends, and the open item stays ready.

### Friction

A flash round counts like the other questions in [TDD 0022](0022-learning-gates.md#friction), with `flash_round` as its type:

- **An answer** is an answer. **Skip**, Esc on an open item, and **Not now** are skips. So is an offer that you saw for 30 seconds or more `[AI INFERRED]` and didn't touch. An offer that went away sooner, **Too hard**, and **Flag** are nothing.
- **There's no easier form:** it's one tap already. So 6 skips in the last 10 make `takod` offer every third time. Three answers in a row bring it back. Each offer it leaves out is a `not_asked` line, and starts the hour like a real one. So then you get at most one offer every 3 hours.
- **No debt.** `debt` becomes optional in a `skipped` line, and a line without it never reaches the ledger.
- **The cost.** The seconds of a round count in "Learning took 40 seconds of this 12-minute task."

### The setting

`flash_rounds` in `settings.yaml`: `on` or `off`, on by default. `takod` reads it for each offer. A value it can't read counts as off, like in ghost prediction. A round that's open goes on when you turn it off.

The row goes in Settings, under Loops and learning › Learning, above Ghost prediction. It has two pictures, off and on, like the [other rows](0018-settings.md#pictures).

### Data

One field more in the [review log](0023-practice.md#the-review-log), only for an answer in a flash round:

```json
{
    "at": "2026-12-29T10:04:00Z",
    "item": "why-a-key",
    "rating": "good",
    "seconds": 9,
    "asked_in": "flash_round"
}
```

- **`seconds`** counts from when the item shows. It stops while the card is hidden, another session is open, or tako isn't in front.
- **The learner log** gets the same event as today, with `question: flash_round`. It names no task: a task moves an area [one step at most](0021-learner-model.md#levels), and a round isn't about the task.
- **The time of the last offer,** also of one left out, is in `practice/flash-round.json`. So the hour holds when `takod` starts again. When the Mac's clock goes back, a time that's in the future counts as now: you wait one hour at most. When the clock goes ahead, one offer can come early.
- **In memory only:** the open round and today's skips, in the app. After a restart, the open item is ready again.

### Messages

| Message               | Fields                                       | What it does                                                                                                      |
| --------------------- | -------------------------------------------- | ----------------------------------------------------------------------------------------------------------------- |
| `practice.offer`      | `session`, `seen`                            | Gives `items`: 0 to 3. An offer, and one left out for [friction](#friction), start the hour                       |
| `practice.quick_item` | `seen`                                       | Gives the next `item`, or none. The same fields as in `practice.list`: no right answer, except a flashcard's back |
| `practice.answer`     | New and optional: `flash_round`, the session | As today. With it, the log line gets `asked_in`, and the seconds go to that session's task                        |
| `practice.skip`       | `session`                                    | Writes one `skipped` line, for **Skip**, Esc, **Not now**, and an offer you ignored                               |

`seen` lists the items this round showed, and the ones you skipped today. **Too hard**, **Flag**, and **Undo** use `practice.set_aside`, and the source uses `practice.source`. Nothing new comes from `takod` on its own.

### Parts

| Part                  | Where                        | Its one job                                                              |
| --------------------- | ---------------------------- | ------------------------------------------------------------------------ |
| `practice/aim`        | `crates/takod/src/practice/` | The aim, from your last answers in flash rounds                          |
| `practice/quick`      | `crates/takod/src/practice/` | Does an item fit, and which one is closest to the aim                    |
| `practice/offer`      | `crates/takod/src/practice/` | Is a round due: the setting, the dial, the hour, friction, and the items |
| `flash_round`         | `crates/app/src/`            | The open round: its items, its answers, and its end                      |
| `flash_round/at_work` | `crates/app/src/`            | Does this session work, and does it ask you something. Both pure         |
| `flash_round/quiet`   | `crates/app/src/`            | The one timer that waits for 10 quiet seconds                            |
| `flash_round/view`    | `crates/app/src/`            | The offer and the card. The rows come from `practice_page/rows`          |

- **The timer** runs once, and only while the list under [When a round is offered](#when-a-round-is-offered) is true. A key only notes its time, with gpui's `intercept_keystrokes`. When the timer fires too early, it waits for the rest.
- **The focus:** `SessionView::is_typing` also says yes while the focus is on an open item. So no other card takes it.

### Errors

| What fails                            | What you see                                                                         |
| ------------------------------------- | ------------------------------------------------------------------------------------ |
| `practice.offer`                      | Nothing. `takod`'s log says why                                                      |
| `practice.quick_item`                 | The round ends. The log says why                                                     |
| Your answer can't be saved            | "tako can't save your answer." with the reason, on the card. Your pick is open again |
| The item is gone, or its code changed | The next item                                                                        |
| `takod` stops, or the app loses it    | The round ends, since nobody knows if the arms work. The item stays ready            |

## Options

How a round starts:

| Option                               | Verdict                                                                                                          |
| ------------------------------------ | ---------------------------------------------------------------------------------------------------------------- |
| **An offer in one line, then Start** | **Chosen.** One more tap, but a question never shows unasked                                                     |
| The first item shows at once         | No: it's the second question of a task, after the guess, and it isn't about your work                            |
| Right after you send the prompt      | No: people are most open to it then ([Sources](#sources)), but the guess comes first. Hence 10 seconds, not more |

How often an offer comes:

| Option                       | Verdict                                                                                                                    |
| ---------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| **One an hour**              | **Chosen.** At most 8 times in a working day of 8 hours, and at most once every 3 hours when you skip a lot                |
| One every 2 hours            | No: 4 times a day at most. Arms often don't work at that moment, so many days would have one round or none `[AI INFERRED]` |
| 3 a day                      | No: all 3 can come in the first hour                                                                                       |
| Each time arms start to work | No: with short tasks, that's many times an hour                                                                            |

How to reach 85%:

| Option                                   | Verdict                                                                    |
| ---------------------------------------- | -------------------------------------------------------------------------- |
| **The chance from FSRS, and an aim**     | **Chosen.** It's there for each item, and one small function moves the aim |
| A difficulty for each format             | No: a guess. A trace you know is easier than a flashcard you forgot        |
| Raise the aim until your last 20 are 85% | No: with 3 items at a time and few that are ready, it reacts after days    |

Fewer than 3 items:

| Option                           | Verdict                                                                             |
| -------------------------------- | ----------------------------------------------------------------------------------- |
| **A shorter round**              | **Chosen.** On most days few items are ready, and one answer on its day is worth it |
| No round                         | No: you'd seldom see one                                                            |
| Fill it with items of later days | No: the wait is what makes you remember, and the docs take only ready ones          |

When the arms finish while you answer:

| Option                               | Verdict                                                       |
| ------------------------------------ | ------------------------------------------------------------- |
| **Keep the open item, and no other** | **Chosen.** You've read it already, and nothing waits for you |
| Close the card at once               | No: your click could land on what takes its place             |

## Checks

- **Speed:** the test with 1,000 items and 10,000 reviews in `queue.rs` also measures `practice.quick_item`.
- **CPU while idle:**
    - **A UI test** moves the fake clock by an hour with no arm, with arms and no item, with the offer open, and with the setting off. No timer is left, the card isn't drawn again, and the fake `takod` got one `practice.offer` at most.
    - **On a real Mac,** in a release build, with the window in front and no arm: compare `main` and the branch for 10 minutes each. `ps -o cputime= -p <pid>` before and after gives the CPU time of the app and of `takod`. Activity Monitor's **Idle Wake Ups** must not go up, and `sudo timerfires -p <pid> -s` must show no timer of `flash_round`. The numbers go in the pull request.
- **Is it 85%?** Count the lines with `asked_in` in `reviews.jsonl`, and the share that isn't `again`. After 100 of them, a share outside 80 to 90% means the numbers above need a change.
- **Security and privacy:** nothing goes to an agent, and no command runs. An item's text is untrusted, so it shows as plain text, like on the Practice page.
- **Tests,** at the [levels](0004-tests.md#levels) of TDD 0004:
    - **Unit:** `aim` for each row of its table, and for a miss after a streak. Each rule of an item that fits. The closest item, with a tie. 500 rounds of a made-up person who knows each item as often as FSRS says, with items at 60 to 95%: 80 to 90% right. `at_work` for each row, with a paused arm, a queued one, the Scribe, and the time between two stages. Each question that hides the card. An old log line reads as before.
    - **Socket:** each reason for 0 items. No second offer within the hour, also from another session, after a restart, and after an offer that was left out. The hour when the clock goes back and ahead. With 30 ready items and the hardest ones first, a round still finds the ones that fit. With 2 left of today's 20, it has 2. A new, hard, long, or changed item never comes. A skip is no debt, and six of them make offers rare.
    - **End to end:** the fake agent works, a round asks 3 items, one is wrong, and the log has three lines with `asked_in`. The wrong one comes back tomorrow. The Practice page has none of them left.
    - **UI:** no offer while you type, with text in the composer, or with an open guess. The keys, **Next**, **Undo**, and Esc. Space and the mouse hold a right answer, and VoiceOver's order. An offer you ignore for 30 seconds is a skip, and a shorter one isn't. A permission prompt that comes in while you press **1** gets no answer, and neither does a guess that comes after the card hid. The arms finish with an item open, with a compare next to it, and between two items. Two sessions at work. An answer that can't be saved.

## Plan

Each step is one pull request. Steps 2 to 6 add their parts and messages to [crates/README.md](../../crates/README.md).

1. **The mockups,** in light and dark, for the card, the offer, and the setting's pictures. The setting's text says "No new item comes when the arms finish", not "They stop when the arms finish" as on screen 30. @andresousadotpt approves them.
2. **The items in `takod`:** `aim`, `quick`, `practice.quick_item`, and `flash_round` on `practice.answer`, with both log lines. Nothing shows yet.
3. **The offer in `takod`:** `offer`, `practice.offer`, `flash_rounds`, the dial, and the hour.
4. **The round in the app:** the quiet moment, the offer, the card, and its end. Also the end-to-end test, the numbers of the idle check, and [Practice](../learning/practice.md#flash-rounds): the offer, the hour, the flashcard, and the item that stays when the arms finish. [Risks](../planning/risks.md#friction) gets that item as a second exception.
5. **The setting's row,** and `flash_rounds` in [Settings](../product/settings.md#loops-and-learning).
6. **Friction and the cost:** `practice.skip`, `flash_round` in the friction function of TDD 0022, and the seconds in the task's line. It waits for the friction step of #53.
7. **Side-by-side check** of the new screens, and of 238 and 245 next to them, in light and dark, with `make previews`.

## Open

For @andresousadotpt:

1. **Does a round wait for Start?** The docs say it starts while arms run, not how. Recommended: yes, an offer in one line. The other way: the first item shows on its own.
2. **Are flashcards in?** The docs say one tap each, and a flashcard needs Space first. Recommended: yes, since they're the quickest to read. A no means fewer rounds, since fewer ready items fit.
3. **Is one offer an hour right?** The hour limits how often tako interrupts you. The 20 answers a day, which the Practice page shares, and the few items that are ready limit how much you answer. Recommended: yes, at most one an hour, and at most one every 3 hours when you skip a lot. The other ways are in [Options](#options): one every 2 hours, or 3 a day.
4. **Does the open item stay when the arms finish?** [Practice](../learning/practice.md#flash-rounds) says a round stops then, and [Risks](../planning/risks.md#friction) says learning ends then, except for the explain back. Recommended: yes, only the item you're reading, and no new one. The other way: the card closes at once.

## Sources

Read on 2026-12-29.

- fsrs 7.0.0, `src/model_v7.rs` and `src/inference_v7.rs`: the formula and the default numbers behind the chances above. They were computed for this TDD, with the days of `practice/days.rs`. https://docs.rs/crate/fsrs/7.0.0/source/src/model_v7.rs
- Cai et al., 2015, "Wait-Learning", the abstract: people who learned words while they waited for a chat reply were most open to it right after they sent a message. https://dspace.mit.edu/handle/1721.1/112662
- Apple, Energy Efficiency Guide for Mac Apps, "Minimize Timer Use": a timer wakes an idle Mac, and how to count that with **Idle Wake Ups** and `timerfires`. https://developer.apple.com/library/archive/documentation/Performance/Conceptual/power_efficiency_guidelines_osx/Timers.html
- gpui 0.3.0, `src/app.rs`: `intercept_keystrokes` sees each key before anything else does. https://docs.rs/crate/gpui/0.3.0/source/src/app.rs
- Why 85%, and what it was tested on: [Practice](../learning/practice.md#flash-rounds)
