# 0032 Bots page

**Status:** Done · 2027-01-02

## Context

The Bots page lists your bots. You chat with them there, read what they did, review what they learned, and set them up. [Issue #66](https://github.com/andresousadotpt/tako/issues/66) asks for it. [TDD 0030](0030-bots.md) built everything behind it in `takod`.

The screens:

- [Screen 7](../../design/previews/delegate-to-a-bot/7-bots.png): the list, a stuck bot, and its faces. Its [fix](../../design/fixes.md#delegate-to-a-bot) asks for the mode, the sandbox, and what tako blocked.
- [Screen 274](../../design/previews/delegate-to-a-bot/274-bots-list-and-chat.png): the list and the chat in every state.
- [Screen 275](../../design/previews/delegate-to-a-bot/275-bots-runs-and-memory.png): the Runs and Memory tabs.
- [Screen 276](../../design/previews/delegate-to-a-bot/276-bots-new-and-settings.png): **+ New bot**, the webhook's steps, and the Settings tab.
- [Screen 277](../../design/previews/delegate-to-a-bot/277-bots-edit-and-changes.png): what **Edit**, **Change**, and **+ Rule** open, and a run's changes.
- [Screen 15](../../design/previews/delegate-to-a-bot/15-bot-memory.png): the facts of all bots that wait for you.
- [Screen 26](../../design/previews/onboarding/26-bots-empty.png): no bots yet, with three ideas.

### What exists today

- **In `takod`:** bot files, runs, triggers, and memory. `bot.list`, `bot.runs`, `bot.run`, `bot.answer`, `bot.stop`, `bot.set_on`, and the four `bot_memory.*` messages.
- **In the app:** the chat of a session. Its rows draw an agent's messages and tool calls, but they're tied to the session view. A new arm or loop file has a form, and so does a schedule.
- **Bots** in the sidebar opens an empty page.

## Goals

- You create, start, chat with, answer, and stop a bot with no file and no terminal.
- Every bot says in one line what it does, or what it waits for.
- A bot that reads text from strangers can't pick Auto review or Full access. The app grays them out, and `takod` refuses them.
- You turn on a repo's bot only after you could read its goal and settings.
- A comment in a bot's file stays when you change a setting.
- Under 100 ms to open with 50 bots.

## Non-goals

- **Notifications.** They come with the notifier, [#68](https://github.com/andresousadotpt/tako/issues/68).
- **Several repos for one bot.** `takod` runs a bot in one repo for now, so **+ Repo** goes once you picked one.
- **The tour card** of screen 26. It comes with onboarding.
- **A tunnel that tako runs.** You bring your own.

## Design

### The list

Groups are the repos first, then your global bots, as in screen 7. The line under a name is the first of these that's true:

| Line                                     | When                                            |
| ---------------------------------------- | ----------------------------------------------- |
| "Needs you: …"                           | The newest run is stuck. It shows the question  |
| "Working · 4 min"                        | A run works                                     |
| "In line: 3 bots work already"           | It waits for its turn                           |
| "tako can't read its file"               | The file has an error                           |
| "Off · came with the repo"               | You didn't turn it on                           |
| "Paused: …"                              | `bot.list` has the reason                       |
| "Can't check: …"                         | The last look of its heartbeat failed           |
| "Needs the linear server"                | Its file names a server that isn't in your list |
| The first line of the last report        | The newest run is done                          |
| "Chat to start", or its trigger in words | It never ran                                    |

The sidebar says "1 stuck" in amber while a bot waits for you. Nothing else is counted there.

### The chat

- **The goal card** comes first, with what starts the bot, its mode, and its sandbox. It has **Start now**, **Stop**, **Turn on**, or **Start again**.
- **Then the newest run.** Each run starts with one line: when, and what started it. Below it are the bot's messages and tool calls, with the same rows as a session's chat.
- **The run ends with a card:** its report, its question, or why it stopped. A bot that reached a limit has **Go on**. A bot that changed your agent's settings shows what it changed, with **Open file** and **Start again**.
- **Your message** goes to the newest run. While the bot works, it reads it after its turn. When it's stuck, your message is the answer. When the run is over, the bot goes on in the same thread. With no run yet, your message starts one. A bot that's off takes one only when it works or is stuck. Each bot keeps what you typed for it until you send it.
- **No agent picker.** A bot uses your default agent ([ADR 0016](../adrs/0016-model-settings.md)).
- **An older run** opens in the same tab, with **Back to now** above it. You can't write to it.

**Allow and run again.** The card lists what tako blocked, each with the rule that allows it. You check the ones you want. `takod` adds them to the bot's file and starts a new run. It takes only rules from that run's list, so the app can't add another one this way. A deny rule still wins.

### Runs and memory

- **Runs** has the last 7, and **Show all** lists the rest. The newest one is open. It shows its report, how many commits and files it left, and its PR. Another one opens with a click. **Open the chat** shows it in the Chat tab.
- **Memory** has what waits for you first, then what the bot knows, then the history. An orange dot on the tab says that something waits.
- **Edit** on a waiting fact keeps it with your words. You can also change or forget a fact that the bot knows. It's then from you, so it waits for nobody.
- **Memory to review** is screen 15: what waits, for all bots. The line "3 facts wait for you" above the list opens it. Every fact there has the same card, with its whole text, also when it's the last one. **‹ Bots** goes back.
- **A bot that wants to forget a fact** asks with **Forget it** and **Keep it**, so "Keep" never removes something.
- **Ask an agent** is next to each bot whose newest run failed, on that page and in its chat. It sends what the chat shows, and the bot's file when tako no longer has the arm.

### What a run changed

**Show the changes** is under a report when the run left changed files, in the chat and in **Runs**. The diff takes the place of the tab's content. The tabs stay above it, and the message box is hidden.

- **It's the diff of a session:** the same story, folds, and **Ask an agent** when it can't load.
- **A file opens in the editor** over the whole area. When you close it, you're back in the diff.
- **‹ Back to the report**, a tab, or another bot closes it.
- **When you deleted the run's worktree,** it says "These changes are gone".
- **Only one view reads changes at a time.** `takod` watches the worktrees of one session for each app, so the page stops its watch before a session opens.

### New bot

You write a goal, and check its name and what starts it. The rest gets the defaults of [ADR 0018](../adrs/0018-bot-files.md#bot-file), like Ask and no MCP servers.

- **The name** comes from the goal's first words, until you type your own. It leaves out small words, like "the".
- **You made it, so it's on,** also in a repo. That's the same as for [schedules](0031-schedules.md#on-and-off).
- **From GitHub** opens the three steps after **Create**. The app makes the secret, saves it with `secret.set`, and shows it once. It waits there for GitHub's test.
- **The ideas** of screen 26 fill in the form. "Morning inbox" says that it needs an MCP server for your email. "Watch my PRs" looks once a day, because a trigger on changes can't see that nothing happened.

### Settings

Each row changes one field of the bot's file. `takod` makes the change, not the app:

1. The app sends the field, its new value, and the hash of the file it read.
2. `takod` refuses when the file changed since, and the app shows the new one.
3. `takod` changes only that field, so your comments and the order stay. The goal is the text under the fields.
4. It reads the result with the checks of `tako check`. A file that fails isn't written, and the app shows why.
5. In a repo, your trust stays for the rest of its config, as when you save an arm.

**The goal** opens in its row with **Edit**. The editor keeps the hash of the file you started from, so a change on disk meanwhile isn't lost: the save fails once, and your words stay.

**+ Rule** adds one line at the end of the list: **Allow** or **Deny**, and the rule. The app checks that it starts with a known type and has something in its brackets. `takod` checks the rest when you save. A rule that asks can only come from the file.

**What starts it** opens in a dialog with **Change**, with the same choices as for a new bot. After a change to GitHub, the webhook's steps open.

**Who can pick what.** `bot.list` says why a bot reads text from strangers: its trigger, or its MCP servers. With a reason, Auto review and Full access are gray. When you add a server to a bot in one of these modes, the app asks you to change the mode first. The same goes for a trigger that reads such text.

**A face.** The app cuts the middle square out of your image, scales it to 256 × 256, and sends it as PNG. macOS reads the image, so it can be any format that Preview opens, like HEIC. `takod` checks its type and that it has at most 1 MB, and writes it to `faces/<name>.png` next to the bot's file. An animated GIF becomes a still picture.

**Delete** removes the bot's file, its runs, its worktrees, and its memory. Its branches and pull requests stay. A working bot stops first.

### Messages

| Message                                  | What it does                                                                                                                                     |
| ---------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ |
| `bot.list`                               | New: the newest run, every field, the file's hash, why it reads text from strangers, and the first MCP server its file names that you don't have |
| `bot.send`                               | Your message. It starts, answers, or goes on, as [above](#the-chat)                                                                              |
| `bot.allow_and_run`                      | The run, and which of its blocked things to allow                                                                                                |
| `bot.add`                                | Write a new file. Refused when the name is taken                                                                                                 |
| `bot.save`                               | One field and its new value                                                                                                                      |
| `bot.set_face`                           | A PNG for the face                                                                                                                               |
| `bot.delete`                             | Remove a bot                                                                                                                                     |
| `mcp_server.list`                        | New: `bot`. The MCP servers this bot can use: yours, and those of the repo it works in                                                           |
| `bot_memory.change`, `bot_memory.forget` | You change or forget a fact that the bot knows                                                                                                   |

Only the app can send the ones from `bot.send` to `bot_memory.forget`. So no arm or bot can give a bot more rights.

### Parts in the app

| Part                      | Its job                                                                                        |
| ------------------------- | ---------------------------------------------------------------------------------------------- |
| `bots_page/`              | The list, the header, and the tabs. One file per tab. `line` picks what a bot says in the list |
| `bots_page/changes.rs`    | The diff of a run, in place of the chat or the runs                                            |
| `bots_page/runs/`         | The runs, and the bar above an older one                                                       |
| `bots_page/chat/`         | The rows, the cards at the end of a run, what tako blocked, and the message box                |
| `bots_page/new/`          | The form of a new bot, with its name and where it lives                                        |
| `bots_page/trigger/`      | What starts a bot: you, set times, a change, or GitHub                                         |
| `bots_page/connect/`      | The webhook's steps, with its address and its secret                                           |
| `bots_page/empty.rs`      | The page with no bots, and its ideas                                                           |
| `bots_page/memory/`       | Waiting facts, what it knows, and the history. Screen 15 uses the same cards                   |
| `bots_page/settings/`     | One file per setting, and the save of one field at a time                                      |
| `bots_page/faces/`        | The faces, and your own image                                                                  |
| `bots_page/delete.rs`     | What you lose, before you delete a bot                                                         |
| `platform/src/picture.rs` | A square PNG from any image, through macOS                                                     |
| `entry_rows.rs`           | The rows of what an agent did, for a session's chat and a bot's chat                           |
| `parts/segments.rs`       | The tabs of a bot, and when a new schedule starts                                              |
| `set_times.rs`            | **Every hour**, **Every day**, **Every week**, and **Cron**, for a schedule and a bot          |
| `repo_place.rs`           | The repos you can pick, the last used one first                                                |

### Errors

| What fails                               | What you see                                                 |
| ---------------------------------------- | ------------------------------------------------------------ |
| The file has an error                    | A red box with the line, **Ask an agent**, and **Open file** |
| The file changed while you edited it     | "pr-watcher.md changed on disk", and the new values          |
| You start or answer a bot while 3 work   | "3 bots work already. Stop one, or try again later."         |
| The name is taken, or has a wrong letter | A line under the field. **Create** is off                    |
| tako can't read a new rule               | An orange line under the field. **Add** is off               |
| The image isn't a picture, or is too big | A line in the face picker. The face stays                    |
| `takod` can't list the bots              | The same box as on the Schedules page, with **Try again**    |

## Options

| Option                                          | Verdict                                                                                    |
| ----------------------------------------------- | ------------------------------------------------------------------------------------------ |
| **The chat draws the rows of a session's chat** | **Chosen.** A tool call looks the same everywhere, and there's one place to fix            |
| Open a bot's run in the session view            | No: that view has a plan, guesses, and an arm picker. A bot has none of them               |
| **`takod` changes one field at a time**         | **Chosen.** Comments stay, and each change is checked on its own                           |
| The app sends the whole file                    | No: two open windows would overwrite each other, and the app would have to know the format |
| A form with every field for a new bot           | No: nine fields before you get anything. Only the goal has no default                      |

## Checks

- **Speed:** `bot.list` has only the newest run of each bot. A chat loads when you open it, and its rows are drawn only while you see them.
- **Security and privacy:** `takod` checks each mode, rule, and server again, whatever the app grays out. The webhook's secret goes to the Keychain and is never in a file or a log. Text from strangers, like a PR's title, is drawn as plain text with no links. A link in a bot's message shows its whole address before you click, as in a session's chat.
- **Tests:**
    - **Unit:** which line a bot shows, and each field that `bot.save` changes, with a comment next to it. A mode that a bot can't have. A rule that isn't in the run's list. The name from a goal.
    - **End to end:** a new bot runs to its report. Your message while it works, when it's stuck, and when it's done. Allow and run again. Delete.
    - **UI:** each state of screens 7, 15, 26, 274, 275, 276, and 277.
    - **Only the app:** the end-to-end tests let the test's own program be the app, so they also send the messages that only the signed app can send.

## Plan

1. **Messages for the chat.** `bot.list` with the newest run, `bot.send`, and `bot.allow_and_run`. Done, since [TDD 0030](0030-bots.md#your-messages) has them too.
2. **Messages to set up.** `bot.list` with every field, the file's hash, and why a bot reads text from strangers. `bot.add`, `bot.save`, `bot.set_face`, `bot.delete`, and the two for memory. Done.
3. **The list and the goal card,** with **Start now**, **Stop**, **Turn on** (#128), and what goes wrong. Done.
4. **The chat.** The rows, the cards at the end of a run, and your messages. Done.
5. **Runs.** Done.
6. **Memory,** and **Memory to review** (#65). Done.
7. **New bot,** the webhook's steps, and the page with no bots. Done.
8. **Settings,** faces, and delete. Done.
9. **The side-by-side check** against the seven screens, in light and dark, with `make previews`. Done.

## Open

Nothing.

What @andresousadotpt decided on 2027-01-02:

- **Screens [274](../../design/previews/delegate-to-a-bot/274-bots-list-and-chat.png), [275](../../design/previews/delegate-to-a-bot/275-bots-runs-and-memory.png), [276](../../design/previews/delegate-to-a-bot/276-bots-new-and-settings.png), and [277](../../design/previews/delegate-to-a-bot/277-bots-edit-and-changes.png)** show how the page looks.
- **Delete also removes the bot's memory.** The card says so before you click.
- **A bot that you make in a repo is on from the start,** like a schedule.

## Sources

Read on 2027-01-01.

- Mobbin, a page per agent with triggers and memory: [Relevance AI](https://mobbin.com/screens/fcf62178-e6c2-485e-9b8d-86aa26ec70a1)
- Mobbin, a new automation with a trigger and a prompt: [Cursor](https://mobbin.com/screens/621ac785-d9d4-4603-82d6-47fc1e4732d3)
- Mobbin, runs of agents with what started each: [ClickUp](https://mobbin.com/screens/e57dad77-db0c-4c80-9cc1-d38ae9dfe044)
- Mobbin, a list of what an assistant remembers: [Pi](https://mobbin.com/screens/c4d1d2c6-88a8-4051-89a7-fb893f4710f8)
- `yaml-edit`, which changes a YAML file and keeps its comments: https://docs.rs/yaml-edit
