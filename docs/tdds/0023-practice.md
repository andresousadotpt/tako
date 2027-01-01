# 0023 Practice

**Status:** Accepted · 2026-12-28

## Context

The Scribe makes [practice items](0022-learning-gates.md#practice-items), but you can't answer one yet. This TDD plans the [Practice page](../learning/practice.md#the-practice-page), how each format is checked, and the day an item comes back.

| Issue | What it asks for                                         |
| ----- | -------------------------------------------------------- |
| #55   | The page, the eight formats, **Read this**, and **Flag** |
| #56   | The days between reviews, with FSRS, and the review log  |

[ADR 0005](../adrs/0005-storage-search.md) picked the `fsrs` crate, version 7, and one append-only log per repo.

The screens:

- [Screen 17](../../design/previews/practice-and-learning/17-practice.png): one card per format. The [fixes](../../design/fixes.md#practice-and-learning-sessions) change its header to "3 ready", and "Coding gap" to "Coding exercise".
- [Screen 2](../../design/previews/ship-a-feature/2-compare.png): "✦ Saved for practice in 2 days" on the compare.
- [Screen 245](../../design/previews/practice-and-learning/245-after-you-answer.png): each card after you answer, and the coding exercise while its test runs.
- [Screen 246](../../design/previews/practice-and-learning/246-the-rest.png): an arm's error, an item whose code changed, **Read this**, **Too hard**, **Flag**, the filter, and the empty page.
- [Screen 259](../../design/previews/practice-and-learning/259-no-ai-drill.png): the no-AI drill in its editor.
- [Screen 260](../../design/previews/practice-and-learning/260-no-ai-drill-states.png): the drill's card, and what happens after its test, when the time is up, and when nothing can check it.

### What exists today

- **The items:** Markdown files, with their format, their source, and a `state` ([TDD 0022](0022-learning-gates.md#practice-items)).
- **A helper agent.** Ghost predictions use one: it has no tools, answers one prompt, and stops when nobody uses it. It takes its folder and its model from a session. Practice has no session, so it takes the agent and the model from your default, or else from your newest arm.
- **The learner log** takes an answer with no task. It counts once per day ([TDD 0021](0021-learner-model.md#levels)).
- **Practice** in the sidebar opens an empty page.

## Goals

- A flashcard, a choice, or an order is checked in under 100 ms, with no model.
- The page opens in under 100 ms with 1,000 items.
- No review is ever lost. Deleting the cache changes nothing.
- Every format works with no agent ready. You then rate yourself.

## Non-goals

- **Flash rounds** (#57) and **the menu bar's item.** They take items from the same list, but have screens of their own.
- **The learning session** (#58). **Too hard** only marks the item for it, and [TDD 0028](0028-learning-session.md#due-items) says how the item comes back.
- **Tuning FSRS to you.** The crate can learn its numbers from your reviews. The default ones come first.
- **Writing or editing an item in the app.** The files are yours to edit.

## Design

### Which items are ready

An item is ready when its day has come. Its day comes from its reviews. A new item has none, so its first day comes from why it was made:

| `from`                                           | First day    | Why                                    |
| ------------------------------------------------ | ------------ | -------------------------------------- |
| `new`, `fixed_error`                             | The same day | You haven't seen the answer            |
| `surprise`, `lucky_guess`, `missed`, `your_note` | In 2 days    | You just saw the answer, so wait a bit |

- **An item whose code changed** is ready at once.
- **Not in the list:** a flagged item, one that was too hard, and a drill while **No-AI drills** is off.
- **At most 20 answers a day,** in all repos together. The ones you're most likely to forget come first, then the new ones, oldest first.
- **A day** is a day on your calendar, in your time zone.
- **The compare** gets the item's first day in `practice_due`.

### When an item comes back

FSRS keeps how well you know an item, and picks the day when you have a 90% chance to still know it.

| What you did                                | Rating in FSRS |
| ------------------------------------------- | -------------- |
| **Forgot**, or a wrong answer               | Again          |
| Your explanation left a gap                 | Hard           |
| **Recalled with effort**, or a right answer | Good           |
| **Recalled easily**                         | Easy           |

The middle and the last button match Anki's own words for Good and Easy.

- **Never before tomorrow.** FSRS 7 can say "in 4 seconds" after a wrong answer. tako rounds to whole days.
- **The first time, 14 days at most.** With the default numbers, Easy on a new item gives 54 days. Your items come from your own mistakes, so that's too long `[AI INFERRED]`.
- **Two answers on the same day:** both are in the log. The last one sets the next day.

### The review log

`takod` adds one line per answer to `repos/<repo ID>/reviews.jsonl`, or to `practice/reviews.jsonl` for an item with no repo:

```json
{
    "at": "2026-12-28T10:04:00Z",
    "item": "why-does-the-retry-send-a",
    "rating": "good",
    "seconds": 12,
    "arms_worked": true
}
```

- **`item`** is the name of its file, without `.md`. A line from before the item was made belongs to an older file with the same name, and doesn't count.
- **`arms_worked`** says if an arm worked when you answered. The [Progress page](0027-progress.md#the-numbers) needs it. An old line doesn't have it.
- **What FSRS knows isn't saved.** `takod` counts it from the log when it starts, and keeps it in memory. So a new version of FSRS needs no migration.
- **No copy in SQLite.** 20 answers a day are 7,300 lines a year, and memory holds them all.
- **You change the file by hand?** `takod` reads it again. It skips a line it can't read, and says so in its own log.

An answer also goes to the [learner log](0021-learner-model.md#data), with the item's file, its concepts, and its ability. **Recalled easily** counts as certain. Every other right answer counts as fairly sure.

### How each format is checked

| Format             | You                                         | Checked by                                   |
| ------------------ | ------------------------------------------- | -------------------------------------------- |
| Flashcard          | Flip it with Space, and rate yourself       | You                                          |
| Explain back       | Write one or two sentences                  | The helper agent, or you                     |
| Trace              | Pick what the code prints                   | The stored answer, from a command an arm ran |
| Put lines in order | Drag the lines, or move them with ⌥↑ and ⌥↓ | The order in the source                      |
| Multiple choice    | Pick one. tako shows why                    | The stored answer                            |
| Coding exercise    | Fill the blank                              | The source, then the repo's own test         |
| Break it           | Guess which test catches the change         | The stored answer, from a command an arm ran |
| No-AI drill        | Write it yourself in 5 minutes              | The repo's own test, or you                  |

After an answer, the card stays. It shows the right answer and its source in one line, and the day it comes back. It leaves when you leave the page.

**Your words.** The helper agent gets the question, the stored answer, the source lines, and your sentence, with secrets removed. It says right, close, or wrong, and names one gap. When no agent is ready, or after 20 seconds, the card shows the stored answer next to yours, and you rate yourself with the flashcard's three buttons.

- **Close** comes back like "Hard" in FSRS: 2 days after your first answer.
- **It works in an empty folder,** with no tools and with the lowest effort. So it starts fast, and your repo's own config can't change it.
- **It never gets a file that agents can't read:** one with a deny rule, or one that often holds secrets, like `.env`. Then you rate yourself.
- **It stays for 2 minutes** after an answer, so the next one is faster.

**The same lines twice.** In "put the lines in order", two equal lines can swap places.

### The coding exercise

You fill the blank and press ↵:

1. **The same as the source,** apart from spaces: right. Nothing runs.
2. **Else `takod` runs the test** in a copy of the item's `commit`, with your line in it.
3. **It passes:** right. Your way works too.
4. **It fails:** `takod` runs the same test on a second copy, with the source's own line. When that passes, your answer is wrong, and the card shows the last lines of your test's output.
5. **It can't run:** the card shows the source's line, and you rate yourself. The same goes when the source's own line fails too, when it takes longer than 60 seconds, and when you press Stop.

**Which command runs.** An item is a file that you or anyone else can edit, so the item alone never decides what runs. When the Scribe makes a coding exercise, `takod` looks for the command in the calls of the task's arms. It must be the whole command of a call. The newest run of all the arms that worked in the repo must have finished and passed. When `takod` can't tell which run is the newest, like after a restart, the last run of each arm must have passed. When it can't read what one of these arms ran, it keeps no command. Else `takod` adds one line to `repos/<repo ID>/proven-tests.jsonl`:

```json
{
    "item": "how-long-does-try-3-wait",
    "made_at": "2026-12-28T10:04:00Z",
    "format": "coding",
    "command": "npm test net.test.ts",
    "repo": "github.com/acme/sync-service",
    "folder": "",
    "code": "return 200 * ____",
    "source": {
        "code": "src/net.ts",
        "lines": "10-10",
        "hash": "0e1df0c9211b3b58",
        "commit": "3f2c1ab93f2c1ab93f2c1ab93f2c1ab93f2c1ab9"
    }
}
```

- **`folder`** is where the command ran, inside the repo. `takod` checks it again before each run. A path that leads out of the copy, like `../..` or `/etc`, runs nothing.
- **Any difference means nothing runs.** The item's format, command, code, file, lines, hash, and commit must all be the same as in the newest line. An item with no line, like one from before this step, lets you rate yourself.
- **The record follows the code.** When `takod` finds an item's lines [in a new place](0022-learning-gates.md#practice-items), it adds a line with the new source. It does that only for an item that was the same as its record.
- **The card shows the whole command** before you press ↵. `takod` never keeps one with hidden or control characters. The app sends back the command and the code it showed. When the item changed since, nothing runs, and the card shows the item again.
- **The code around the blank** must be the same as the source's lines at the commit, and fit in one place. Your text goes only into the file, never into the command.
- **You trust the repo as it is now.** The rule is the one of [language servers](../adrs/0014-trust-sandbox.md#language-servers).

**The copy.** `takod` reads the files out of git's objects and writes them to `~/.tako/tries/<random name>/copy/`:

- **Only what the commit has:** no `.git`, no submodules, no ignored files, and no changes you didn't commit. So a test that needs installed packages can't run.
- **No code of the repo runs** while the copy is made: no hooks, no filters, and nothing is fetched.
- **Git's own checks hold here too.** When an arm could have changed [the repo's git settings](0011-git.md#a-repo-in-a-folder-where-an-arm-worked), `takod` makes no copy, and nothing runs.
- **The file with the blank** is a normal file in the commit. `takod` never writes through a link.
- **Afterwards nothing in it runs.** `takod` deletes the folder once every process it knows has ended, without following a link. When `takod` starts, it clears what a crash left.

**The sandbox.** The test runs in tako's own sandbox ([ADR 0014](../adrs/0014-trust-sandbox.md#closed-for-the-coding-exercise)), closed to the outside. With no sandbox, nothing runs, and you rate yourself.

| What        | Rule                                                                                                                                                 |
| ----------- | ---------------------------------------------------------------------------------------------------------------------------------------------------- |
| Writes      | Its copy, its temp folder, and the `/dev` files of every sandbox                                                                                     |
| No reads    | What bots can't read, the keychain, [other logins](#other-logins), the rest of `~/.tako`, and your own folders of the repo                           |
| Network     | None, in or out: no localhost, no DNS, and no Unix sockets                                                                                           |
| Other apps  | No macOS service outside a short list. So no download by macOS itself, no job that starts later, no keychain, and no clipboard                       |
| Signals     | Only to its own processes                                                                                                                            |
| Environment | Your `PATH`, a language, its temp folder, an empty home folder, and where Cargo and Rust are. The shell is a plain `/bin/bash` with no startup files |

**How it ends.** After a pass, a fail, 60 seconds, **Stop**, and when `takod` quits, every process in its group gets SIGTERM, then SIGKILL. `takod` checks that the group is empty. Then it looks for [processes that left the group](#processes-that-left-the-group), and ends them too. One test runs at a time.

**The output** is plain text: the last 10 lines, with no colors, control characters, links, or [secrets](../adrs/0014-trust-sandbox.md). `takod` keeps only the last 64 KB while it reads. The output stays on the card: it's in no log, not in the learner log, and no agent gets it.

#### Processes that left the group

A program can start a child that leaves the group, and then end at once, like a daemon does. Nothing links that child to its test anymore. But it stays in the test's sandbox, and each test has a folder of its own.

So `takod` asks macOS about each of your processes, with `sandbox_check`. A process belongs to the test when all three are true:

- It's in a sandbox.
- It may write in the test's copy.
- It may not write in the folder around the copy.

`takod` sends it SIGKILL, and looks again until it finds none twice in a row. It gives up after 2 seconds, and then keeps the copy. After a crash, `takod` does the same for each copy it finds when it starts.

Apple doesn't document `sandbox_check`, so an update of macOS can change it. `takod` first asks about itself, because it may write in both folders. If macOS says anything else, or the call is gone, no test runs and no process ends. You rate yourself.

#### Other logins

A test can't read these in your home folder:

- **Folders:** `.azure`, `.config/gcloud`, `.config/git`, `.docker`, `.kube`, `.password-store`, and `.terraform.d`
- **Files:** `.gem/credentials`, `.git-credentials`, `.netrc`, `.npmrc`, `.pypirc`, and `.vault-token`

### The no-AI drill

You write the body of a small function again, in 5 minutes, with no arms, no hints, and no autocomplete. **Open the editor** on the card opens it in place of the page.

**The item.** `code` holds the whole function with `____` on a line of its own, in place of its body. `command` is the test, when an arm ran one that passed. The Scribe gives the function's lines as the source, 15 lines of body at most. It hears of drills only when **No-AI drills** is on. The question names the function in its first sentence, and says what it does after that: the card shows only the first one.

**The editor** shows the file as it was in the item's `commit`, and only the body is yours to write. The rest is gray. When `takod` can't read that file, you see only the function. `practice.open_drill` gives up to 400 lines above and 400 below, never the body.

**The clock** runs only while the editor is open and no test runs. It starts again when you type after a failed test. When you go back to the page, your text and your time stay until tako quits.

| What you do                            | What counts                                    |
| -------------------------------------- | ---------------------------------------------- |
| Your body passes in the 5 minutes      | Right, so Good in FSRS                         |
| It passes after the time is up         | Close, so Hard: the first time, in 2 days      |
| It fails                               | Nothing yet. Change it, and run the test again |
| **Show the code**                      | Wrong, so Again: it comes back tomorrow        |
| No test can run, or you press **Stop** | You compare it yourself, and rate it           |

- **The test** runs by the rules of [the coding exercise](#the-coding-exercise): the same record of the command, the same copy, and the same sandbox. The same body as in the source is right without a test. Blank lines, spaces at the end of a line, and how far the whole body is indented don't count.
- **A failed test never shows the source's body.** You can still try again.
- **After the drill,** the editor shows the source's body under yours, and the card on the page says how it went.

### When its code changed

The card asks "This changed. What do you think changed, and why?" You answer in words, and the helper agent compares them with the diff from the item's `commit`. Then the card shows the diff.

The item is over after that: it gets `state: over`, and its file stays.

### The rest of the card

| Part          | What it does                                                                                                                                  |
| ------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| The source    | A click shows the lines, as they were in the item's `commit`. For an arm's error, the card shows the error, and the fix only after you answer |
| **Read this** | The pages, each with what to look for and how long it takes. With no page, it shows the source                                                |
| **Too hard**  | The item gets `state: later`, for a learning session                                                                                          |
| **Flag**      | The item gets `state: flagged`. It leaves the page, and nothing goes to a log                                                                 |

**Too hard** and **Flag** leave one line in the card's place, with **Undo**.

### Parts

| Part                    | Where                        | Its one job                                                        |
| ----------------------- | ---------------------------- | ------------------------------------------------------------------ |
| `practice/reviews`      | `crates/takod/src/practice/` | The review log: add a review, and read them all                    |
| `practice/days`         | `crates/takod/src/practice/` | Turn an item's reviews into its next day, with `fsrs`              |
| `practice/ready`        | `crates/takod/src/practice/` | Is an item ready, and which one comes first                        |
| `practice/queue`        | `crates/takod/src/practice/` | The items of every repo that are ready, and the next day           |
| `practice/answer`       | `crates/takod/src/practice/` | Check an answer for each format                                    |
| `practice/shown`        | `crates/takod/src/practice/` | Make the card the app gets, without the right answer               |
| `practice/source_text`  | `crates/takod/src/practice/` | Read an item's lines at their commit                               |
| `practice/what_changed` | `crates/takod/src/practice/` | Show how those lines changed since                                 |
| `practice/words`        | `crates/takod/src/practice/` | The prompt for your sentence, and the verdict in the answer        |
| `practice/helper`       | `crates/takod/src/practice/` | Ask the helper agent, or nobody when the file isn't for agents     |
| `practice/proven`       | `crates/takod/src/practice/` | Keep which command passed for an item, and say if it still can run |
| `practice/gap`          | `crates/takod/src/practice/` | Find the blank in the source, and put your line there              |
| `practice/body`         | `crates/takod/src/practice/` | Find the body of a drill in the source, and put yours there        |
| `practice/try_it`       | `crates/takod/src/practice/` | Run the test with your code, in a copy and in the sandbox          |
| `practice_methods`      | `crates/takod/src/`          | Answer the app's `practice.*` messages                             |
| `practice_page`         | `crates/app/src/`            | The page, its filter, and one card per format                      |
| `practice_page/drill`   | `crates/app/src/`            | The editor of a drill, its clock, and what its test says           |

### Messages

| Message               | What it does                                                                                           |
| --------------------- | ------------------------------------------------------------------------------------------------------ |
| `practice.list`       | The items that are ready, the next day, and the files that can't be read                               |
| `practice.answer`     | Check an answer, or take your own rating. Gives the outcome, the right answer, and the next day        |
| `practice.open_drill` | The lines of the file above and below the body of a drill, and the day a late pass comes back          |
| `practice.stop_test`  | Stop the test that runs for an item. Its answer then lets you rate yourself                            |
| `practice.set_aside`  | **Flag** or **Too hard**, and their **Undo**                                                           |
| `practice.source`     | The lines of an item's source                                                                          |
| `practice.changed`    | From `takod`: how many are ready. For the sidebar, and for the "Practice items are ready" notification |

A coding exercise's card has a `command` only when that command can run. The answer sends back what the card `shown`: the code and the command. When a test ran, the result has `tried`: passed or failed, what the source says, and the output.

`practice.list` leaves out the right answer, except the back of a flashcard. So a mistake in the app can't show it too early.

### Errors

| What fails                   | What you see                                                          |
| ---------------------------- | --------------------------------------------------------------------- |
| An item's file can't be read | A line on the page with its name and the reason. The other items show |
| The log can't be written     | "tako can't save your answer." with the reason. The item stays ready  |
| The source is gone           | "The code is gone", in place of the lines. You can still answer       |
| The item changed before ↵    | "the item changed, so look at it again", and the card shows it again  |
| Another test still runs      | "another test still runs". Answer again when it ended                 |

## Options

| Option                                 | Verdict                                                                                 |
| -------------------------------------- | --------------------------------------------------------------------------------------- |
| **Count FSRS from the log at start**   | **Chosen.** One source, no migration                                                    |
| Copy the log into SQLite               | No: a second copy to keep the same, for 7,300 lines a year                              |
| Save the next day in the item's file   | No: your answers would change the file you edit, and a lost log would stay hidden       |
| **The helper agent checks your words** | **Chosen.** It works with no session open                                               |
| The Coach checks them                  | No: an arm needs a session                                                              |
| You always rate your own words         | Only when no agent is ready. You can't see your own gap                                 |
| **Run the test in a plain copy**       | **Chosen.** Your folder never changes, and none of the repo's code runs while it's made |
| Run it in a worktree of its own        | No: git runs the repo's hooks and filters, and the test could reach your `.git`         |
| Run it in your folder                  | No: it would write over your work                                                       |

## Checks

- **Speed:** measure `practice.list` with 1,000 items and 10,000 reviews. The goal is under 50 ms.
- **CPU:** no timer. `takod` counts the ready items when an item or a review log changes, with the watcher it already has. The app asks again when its window becomes active on a new day.
- **Size:** `fsrs` 7 has no machine-learning framework any more. It adds `ndarray`, `rayon`, and `wide`, and the first two are already in tako.
- **Privacy:** only your sentence, the item, and its source lines go to an agent. Never to anyone else.
- **Security:** a command runs only after you press ↵, only in the sandbox, and only when `takod` kept that it passed. Step 5 gets a security review of its own.
- **Tests:** the first days, the limit of 20, a log with a broken line, each format right and wrong, no agent ready, and a test that passes, fails, hangs, or prints without end. For each rule of the [coding exercise](#the-coding-exercise), an item that breaks it runs nothing. `make test-coding-exercise` checks the sandbox on a real Mac. CI runs it [every night](0004-tests.md#ci), not before a merge.

## Plan

1. **The log and the days** (#56): `reviews`, `days`, `ready`, `queue`, and `practice_due` on the compare. Done.
2. **The mockups:** screens 245 and 246, in the design file and the previews. Done.
3. **The page** (#55, #54): every format but the drill, **Read this**, **Too hard**, **Flag**, and the count in the sidebar. You rate your own words, and a blank that differs from the source. Done.
4. **Your words:** the helper agent checks them, for explain back and items whose code changed. Done.
5. **The coding exercise,** with the sandbox. Done.
6. **The no-AI drill,** with screens 259, 260, and 262. Done.
7. **Side-by-side check** of screen 17 and the new ones, in light and dark, with `make previews`. Done.

## Open

- **Other files in your home folder.** A test can still read what isn't a known login file, like the `.env` of another repo. It has no network, but the card shows the last lines of its output.
- **What FSRS learns from you.** The default numbers come from many people. Your own need a few hundred reviews first.

What @andresousadotpt decided on 2027-01-01, for parts of the page that no screen shows:

- **The filter** has a "No repo" row.
- **Check** is under the lines to put in order.
- **A flashcard's question** is above the blue box, as in screens 245 and 246, not inside it.
- **A wrong answer in your own words** says "Not yet." in red, with what's missing.
- **Read this** shows the address of a page, because an item has no title for its links.
- **A long file name** is cut in the footer.

What @andresousadotpt decided on 2026-12-31:

- **Screens [259](../../design/previews/practice-and-learning/259-no-ai-drill.png) and [260](../../design/previews/practice-and-learning/260-no-ai-drill-states.png)** show the no-AI drill.
- **Screen [262](../../design/previews/repos-and-settings/262-no-ai-drills.png)** shows the **No-AI drills** row in Settings. It starts off.
- **The clock of a drill stops** while a test runs, and when you leave the editor.
- **You can finish after the 5 minutes.** A pass then counts as Hard.
- **Show the code ends the drill,** and it comes back tomorrow.

What @andresousadotpt decided on 2026-12-30:

- **`takod` may run a test command that an agent put in a practice item.** It runs on its own when you answer, inside the Mac sandbox with no network, with the rules of [the coding exercise](#the-coding-exercise).
- **`takod` uses `sandbox_check`,** which Apple doesn't document, to find processes that left a test's group.
- **A test can't read other logins** in your home folder, like `~/.npmrc` and `~/.kube`.

What @andresousadotpt decided on 2026-12-28:

- **A surprise comes back in 2 days,** not on the same day.
- **14 days at most** after the first answer.
- **No copy of the review log in SQLite.**
- **Screens [245](../../design/previews/practice-and-learning/245-after-you-answer.png) and [246](../../design/previews/practice-and-learning/246-the-rest.png)** show what screen 17 leaves out.

## Sources

Read on 2026-12-28.

- fsrs 7.0.0, `src/inference.rs`: the ratings, the days, and the defaults (Easy on a new item: 53.9 days). https://docs.rs/crate/fsrs/7.0.0/source/src/inference.rs
- fsrs 7.0.0, `Cargo.toml.orig`: what it depends on. https://docs.rs/crate/fsrs/7.0.0/source/Cargo.toml.orig
- Anki's manual, Answer Buttons: what Again, Hard, Good, and Easy mean. https://docs.ankiweb.net/studying.html
- Why time between reviews helps: [Learning science](../learning/science.md)
