# 0033 The notifier

**Status:** Accepted · 2027-01-02

## Context

A bot that gets stuck at night waits until you open tako. This TDD plans the **notifier**: a small helper app that posts macOS notifications for `takod`, with tako's window open or closed ([#68](https://github.com/andresousadotpt/tako/issues/68)).

It follows [ADR 0002](../adrs/0002-process-model.md#start-quit-and-stop) (a helper app posts them all), [ADR 0006](../adrs/0006-system.md) (`UNUserNotificationCenter`), and [ADR 0008](../adrs/0008-release.md) (the app bundle and its IDs). [Settings › Notifications](../product/settings.md#notifications) lists the events.

It builds no screen. The Notifications section of Settings, [screen 31](../../design/previews/repos-and-settings/31-notifications.png), is [#14](https://github.com/andresousadotpt/tako/issues/14). Until then, you change `notify` in `settings.yaml`.

## Goals

- "A bot is stuck" shows as a notification while tako is closed.
- A click opens tako on the thing it's about, also when tako was closed.
- Each event goes where `notify` says: a notification, only in tako, or nowhere.
- One thing has at most one notification on your screen. It goes away when it no longer needs you.
- macOS asks for permission once, for "tako".

## Non-goals

- **Answer from the notification.** A bot's question can need its whole report. A click opens it.
- **Linux.** `notify-rust` comes with the Linux app.
- **"Update ready".** It comes with updates (#20), and uses the same messages.
- **A list of old notifications in tako.** The sidebar and each page show what needs you.

## Design

```text
bots, schedules, sessions, practice
        │ an event
        ▼
takod: route by notify ──► outbox ── notification.post ──► tako Notifier.app ──► macOS
        ▲                                                         │
        └───────────────── notification.clicked ──────────────────┘
        │
        └── app.show ──► tako app
```

### Events

`takod` makes a **notification** when one of these happens. The key is what makes two of them the same thing.

| Event                                | `notify` key     | Title and text                                                                   | Key              |
| ------------------------------------ | ---------------- | -------------------------------------------------------------------------------- | ---------------- |
| A bot is stuck                       | `bot_stuck`      | "fix-ci is stuck", and its question or why it stopped                            | The bot          |
| A bot fails, or tako pauses it       | `bot_stuck`      | "fix-ci failed" or "fix-ci is paused", and why                                   | The bot          |
| A bot is done                        | `bot_done`       | "fix-ci is done", and the first line of its report                               | The bot          |
| A schedule fails                     | `schedule_fails` | "stale-branches failed", and its exit code or why                                | The schedule     |
| Arms finish and your guess waits     | `guess_waits`    | The session's title, and "Your guess waits"                                      | The session      |
| Practice items are ready             | `practice_ready` | "3 practice items are ready". Only when it goes up from 0                        | Practice         |
| An agent asks for permission         | None             | "Claude Code asks to run a command", and the command. Only with no app connected | The session      |
| An MCP server needs a sign-in (#127) | None             | "Codex needs you to sign in to linear". Only with no app                         | Agent and server |

- **A bot's `reports`** wins over `bot_done`. What needs you always follows `bot_stuck`, as [ADR 0018](../adrs/0018-bot-files.md#bot-file) says.
- **The last two** have no setting: an agent waits, and nothing else can tell you.
- **Practice items** get ready by day. So `takod` counts them when one changes, and again on each new day.
- **What you did yourself** makes no notification: a bot or a schedule that you stopped.
- **While tako is in front,** a notification stays in tako. The app tells `takod` when its window becomes active or stops being it.
- **Text** has no secrets, no control codes, and at most 200 characters. It's plain text, so nothing in it can be a link or a button.

### Who posts

**`tako Notifier.app`** is an agent app (`LSUIElement`): it has no Dock icon, no menu, and no window. Its bundle name is "tako" and its icon is tako's, so macOS shows it as tako. Its program is a new crate, `tako-notifier`, with `objc2-user-notifications`.

1. `takod` has a notification to post and no notifier connected. It runs `/usr/bin/open -n -g -j` on the notifier's bundle, with the path of its socket, which starts it in the background. macOS must start it, because a program that `takod` starts itself isn't an app to the notification center. Without `-n`, macOS drops the path when a click has just started the notifier.
2. The notifier sets its delegate, connects to `takod.sock`, says hello as the client `notifier`, and sends `notification.listen`.
3. `takod` sends each notification from its outbox. The notifier posts it, and answers with what macOS said.
4. With nothing to do for 30 seconds, it quits. So it uses no memory while nothing happens.

**Permission.** The notifier asks macOS the first time it posts, with the notification waiting. When you said no, `takod` keeps the answer, stops opening the notifier until tako starts again, and the notification stays in tako.

**A development build.** `make notifier` builds the bundle into [the private copy](0016-terminal.md#the-private-copy), next to `takod`. Its bundle ID ends in `.development` and its name is "tako (development)", so macOS keeps its permission apart from the real one. Without `make notifier`, `make run-takod` has no notifier, and notifications stay in tako.

**Only the real notifier.** `takod` checks its signature, its team, and its bundle ID with the check it has for the app ([TDD 0016](0016-terminal.md#the-app-check)). Another program can't take your notifications or say that you clicked one.

### The same thing twice

A notification's key is its request identifier, so a newer one takes the old one's place. Notifications of one kind share a `threadIdentifier`, so macOS can group them.

When a thing no longer needs you, like a question you answered in tako, `takod` sends `notification.clear`. That happens when a bot or a schedule starts again, when you look at a failed run, when you turn a bot on or off, and when you answer a guess. It doesn't open the notifier for that. It waits for the next time the notifier runs.

### A click

1. macOS starts the notifier when it isn't running, and hands it the click. The notification carries its key and the path of the socket.
2. The notifier sends `notification.clicked` to `takod`, and opens tako. Then it listens to that `takod` for 30 seconds, like after each notification.
3. `takod` sends `app.show` to the app with the place to open. With no app connected yet, it keeps the newest place and sends it when the app says hello. That's how `tako ~/repos/api` works today.
4. When the thing is gone, tako opens its page. When `takod` doesn't run, the click only opens tako.

`app.show` takes what the notification is about: a session, a bot, a schedule, or Practice. A bot opens on its chat and a schedule on its newest run, so a click shows what you were told. `tako ~/repos/api` uses the same message.

**A failed schedule** also has the button **Ask an agent** under its notification. It opens tako on that run with the question ready ([Ask an agent](../product/workspace.md#ask-an-agent)). Nothing is sent until you press **Send**.

### Focus and sound

- **Follow macOS Focus** (`focus: true`): notifications use the normal level, `active`. While a Focus is on, macOS shows no banner and keeps them in Notification Center. You can let tako through for one Focus in System Settings.
- **With `focus: false`,** notifications that need you use the level `timeSensitive`, which gets through a Focus. "Done" and "ready" never do.
- **`timeSensitive` is a capability of the signed build.** Apple offers it for Developer ID, and the notifier needs a provisioning profile for it `[AI INFERRED]`. A development build has none and uses `active`.
- **`sound: true`** plays macOS's default sound.

### Data

| Where           | What                                                                                                                                                       |
| --------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `settings.yaml` | `notify`: `bot_stuck`, `bot_done`, `schedule_fails`, `guess_waits`, and `practice_ready`, each `notification`, `in-tako`, or `off`. `focus` and `sound`    |
| Memory          | The outbox: at most 50 notifications and 50 keys to clear. Nothing is on disk. After a restart, a stuck bot's notification is still in Notification Center |

### Messages

| Message                 | Who sends it | What it does                                                                      |
| ----------------------- | ------------ | --------------------------------------------------------------------------------- |
| `notification.listen`   | The notifier | It's ready for notifications. Needs the app check                                 |
| `notification.post`     | `takod`      | Key, kind, title, text, level, sound, and the button. Asks for an answer          |
| `notification.clear`    | `takod`      | Keys to take off the screen                                                       |
| `notification.clicked`  | The notifier | Key, and if it was the button                                                     |
| `app.in_front`          | The app      | If its window is active                                                           |
| `app.show`              | `takod`      | The place to open, and if you pressed the button                                  |
| `notification.can_post` | The app      | If macOS lets tako post: `yes`, `no`, `not_asked`, or `no_notifier`. #14 shows it |

### Errors

| What fails                                | What happens                                                                                                            |
| ----------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- |
| There is no notifier, like in `cargo run` | One line in the log. Everything stays in tako                                                                           |
| The notifier doesn't connect in 10 s      | `takod` tries again with the next notification. The notification stays in the outbox                                    |
| System Integrity Protection is off        | The app check refuses the notifier, like the app. Everything stays in tako                                              |
| macOS says no                             | The notification stays in tako. `notification.can_post` says so                                                         |
| The notifier ends before it answers       | `takod` opens it again at once. The second time in a row, the notification waits for the next one, for a minute or more |

## Options

| Option                                               | Verdict                                                                      |
| ---------------------------------------------------- | ---------------------------------------------------------------------------- |
| **Open the notifier when there's something to post** | **Chosen.** Nothing extra runs, and macOS starts it again for a click anyway |
| Keep the notifier running                            | No: one more program in memory for a few notifications a day                 |
| The app posts while it's open, the notifier when not | No: two apps in System Settings, and two permission prompts                  |
| **Skip it while tako is in front**                   | **Chosen.** The sidebar shows it where you look                              |
| A URL like `tako://bot/fix-ci` for the click         | No: any web page could open it. The socket checks who calls                  |
| Read if a Focus is on, and hold notifications back   | No: it needs one more permission, and macOS does this already                |

## Checks

- **Speed:** a notification shows in under 2 seconds with the notifier closed. The notifier is 0 MB while nothing happens.
- **Security and privacy:** `takod` takes secrets out of each text. macOS's own setting hides the text on a locked screen. Nothing leaves your Mac.
- **Tests:**
    - **Unit:** the route of each event, a bot's `reports`, what makes no notification, one notification per key, the text's limits, and the outbox's limit.
    - **The bundle:** its IDs, name, version, program, and icon. And what the program hands to macOS for each notification, and reads back from a click.
    - **End to end:** a fake notifier connects to `takod`, and the real notifier's own code with a fake notification center. A stuck bot posts with no app connected, its answer clears it, and a click opens the bot in the app. A failed schedule, and a permission with no app.
    - **UI:** `app.show` opens each place, also one that's gone.
    - **Release check:** the real notifier, a click with tako closed, and a Focus. Only a signed build can show these, as [ADR 0008](../adrs/0008-release.md#release-checks) says.

## Plan

1. **Notifications in `takod`:** the events, the route, the outbox, and the fake notifier in the tests. Done.
2. **`app.show` and `app.in_front`,** with a page for each place. Done.
3. **The notifier:** the crate, its bundle, the permission, and `make notifier` for a development build. Done. Trying it on a Mac posts a real notification, so it needs @andresousadotpt's yes.
4. **The click,** the button, and clearing. Done.
5. **Permissions** with no app connected. Done.
6. **Sign-ins** with no app connected ([#127](https://github.com/andresousadotpt/tako/issues/127)). A click must open the **Sign in** button on the server's row, and that row comes with Settings › MCP servers ([#13](https://github.com/andresousadotpt/tako/issues/13)). So this step waits for it.

## Open

Nothing.

What @andresousadotpt decided on 2027-01-02:

- **A notification stays in tako while tako is in front.** The sidebar shows it where you look.
- **A failed or paused bot notifies you like a stuck one,** since all three wait for you.
- **With `focus: false`, only what needs you gets through a Focus.**

## Sources

Read on 2027-01-02.

- The levels, and what each does in a Focus: https://developer.apple.com/documentation/usernotifications/unnotificationinterruptionlevel
- Time Sensitive Notifications is offered for Developer ID: https://developer.apple.com/help/account/reference/supported-capabilities-macos
- A click starts the app, and when to set the delegate: https://developer.apple.com/documentation/usernotifications/handling-notifications-and-notification-related-actions and https://developer.apple.com/documentation/usernotifications/unusernotificationcenterdelegate
- One identifier, one notification: https://developer.apple.com/documentation/usernotifications/unnotificationrequest/identifier
- macOS asks once: https://developer.apple.com/documentation/usernotifications/asking-permission-to-use-notifications
- Reading the Focus needs its own permission: https://developer.apple.com/documentation/intents/infocusstatuscenter
- `LSUIElement`: https://developer.apple.com/documentation/bundleresources/information-property-list/lsuielement
- Launch agents can't post, from other developers: https://developer.apple.com/forums/thread/679326
- `objc2-user-notifications` 0.3.2: https://docs.rs/objc2-user-notifications/0.3.2/objc2_user_notifications/
- `-g` and `-j`: `man open`, macOS 26.5.1
