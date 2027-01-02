# 0002 Process model: the `takod` daemon

**Status:** Accepted · 2026-12-18

## Context

- [Bots](../product/bots/README.md) and [schedules](../product/workspace.md#schedules) must run when the window is closed.
- `tako` in a terminal opens a session in the running app. It never starts a second app. See [Sessions](../product/sessions.md).
- Many arms run at once. A UI crash must not kill them.
- Quitting the app must never stop work.

## Decision

Split tako into three programs:

| Program  | Job                                                                                                                            |
| -------- | ------------------------------------------------------------------------------------------------------------------------------ |
| `takod`  | A background daemon. Owns arms, bots, schedules, webhooks, terminal shells, indexing, the Keychain, and the files in `~/.tako` |
| tako app | The UI ([0001](0001-app-shell.md)) and [dictation](0007-dictation.md). A client of `takod`                                     |
| `tako`   | The CLI. A client of `takod`                                                                                                   |

### How they talk

- **IPC:** JSON-RPC 2.0 over a Unix socket at `~/.tako/takod.sock`, one message per line. Notifications carry streamed output. Raw terminal bytes go in a separate binary channel.
- **Access:** the socket file is `0600` and its folder `0700`. `takod` checks the peer's user ID on every connection and refuses any other user.
- **Protocol version:** the app and the CLI send a protocol version when they connect. On a mismatch, the CLI says so, and the app restarts `takod` once no arm or bot runs.
- **`takod` not running:** the `tako` CLI starts it with `launchctl kickstart`, then connects.

### Start, quit, and stop

- **Start at login:** `takod` is a daemon inside `tako.app` ([0008](0008-release.md)). tako registers it with `SMAppService` as a LaunchAgent, with `ProcessType` set to `Interactive`. With no value, launchd throttles CPU and I/O. Arms are work you asked for, so they get full speed. On Linux, a systemd user unit.
- **Quit:** Cmd+Q closes only the app, the client. Arms, bots, and schedules keep running in `takod`. It asks only when the editor has unsaved text, because the app holds that text ([TDD 0012](../tdds/0012-editor.md)). Cmd+W closes the open file in the editor first, and the window only when no file is open.
- **Menu bar item:** the app owns it, so it goes away when you quit. Its menu has **Stop all and quit**: it stops every arm and bot, then `takod`, then the app.
- **Stop a session:** this stops all its arms. Each arm runs in its own process group. tako asks the agent to stop, then sends SIGINT, then SIGTERM, then SIGKILL.
- **Notifications:** `tako Notifier.app`, a small helper app inside `tako.app`, posts them all, except while tako is in front ([TDD 0033](../tdds/0033-notifier.md)). `takod` opens it through LaunchServices, the macOS service that opens apps, and sends it each notification over the socket. Click one to open the app.
- **Notifier release check.** Only a signed build shows whether the notifier works, so it's a [release check](0008-release.md#release-checks), not a CI test.

### Terminal shells

The shell in tako's terminal runs in `takod`, not in the app.

- **Why:** quitting the app must never stop work. A dev server or a long build in the terminal keeps running after Cmd+Q, like an arm.
- **How:** `takod` owns each PTY (pseudo-terminal) and its shell. Keys go from the app to `takod`, and output comes back as raw bytes on the binary channel. The app parses the bytes with libghostty-vt and draws them ([0004](0004-code-views.md)).
- **Reopen the app:** `takod` keeps the state of each terminal: its screen, its modes, and its scrollback. When the app connects, `takod` sends it as a snapshot. You see the screen you left, also in a full-screen program ([TDD 0016](../tdds/0016-terminal.md#attach-and-replay)).
- **Only the app** may open, read, or type in a terminal. `takod` checks which program calls.
- **Speed:** a key takes one extra hop on a local Unix socket, well under 1 ms `[AI INFERRED]`. The key-to-screen target of 16 ms ([speed budget](README.md#speed-budget)) still applies, and the release check measures it.
- **Stop:** closing a terminal pane ends its shell. **Stop all and quit** ends every shell too.
- **Restart `takod`:** a restart, as after an update, ends every shell. Quitting the app doesn't. If shells run, the app asks you first and lists them ([TDD 0002](../tdds/0002-takod.md#protocol-version)).

### Updates

Sparkle lives in the app ([0008](0008-release.md)). It never stops running work:

- **Nothing runs:** the update installs, and the app restarts `takod` after.
- **Arms or bots run:** the app shows "Update ready. Installs when 3 arms finish", with **Stop and update now**.
- **The app is closed:** `takod` checks the appcast once a day and posts "Update ready". The update installs the next time you open the app.

### Sleep, schedules, and webhooks

- **Sleep:** while arms or bots run, `takod` holds a power assertion, so the Mac doesn't go to sleep on its own. A closed lid still sleeps.
- **Schedules:** parse cron with `croner`. `takod` runs its own timer loop. After the Mac wakes, it runs what it missed.
- **Webhooks:** a `hyper` server on `127.0.0.1` only. Each bot has its own secret. `takod` checks GitHub's `X-Hub-Signature-256` header and refuses a delivery ID it has seen before. To reach it from the internet, run your own tunnel, like Tailscale Funnel or Cloudflare Tunnel. tako doesn't include one. Git host triggers poll by default. See [0009](0009-git-hosts.md).
- **Async runtime:** tokio in `takod`. The app keeps GPUI's own executor and only runs a small socket client.

```sh
tako ~/repos/api   # CLI sends session.open to takod; takod tells the app to show it
```

## Options

| Option                                  | Verdict                                                                         |
| --------------------------------------- | ------------------------------------------------------------------------------- |
| **Daemon + clients over a Unix socket** | **Chosen.** Bots outlive the window. Same on macOS and Linux                    |
| Everything in the app process           | No: bots stop when you quit, and a UI crash kills arms                          |
| XPC                                     | No: macOS only                                                                  |
| URL scheme or single-instance plugin    | No: one way only, no reply                                                      |
| gRPC or Cap'n Proto                     | No: too much for one machine                                                    |
| `takod` posts notifications itself      | No: Apple says the notification framework doesn't work from a launch agent      |
| A helper app that `takod` opens         | **Chosen** for notifications. One app posts, so you see one permission prompt   |
| `CFUserNotification` from `takod`       | No: it shows a dialog box, not a notification                                   |
| **Terminal shells in `takod`**          | **Chosen.** A shell keeps running after you quit, like every other kind of work |
| Terminal shells in the app              | No: Cmd+Q would kill your dev server or build, and a UI crash would too         |

## Consequences

- **Good:** bots and schedules keep going without the UI. You can restart or replace the UI ([0001](0001-app-shell.md) fallback) without touching the core.
- **Cost:** after Cmd+Q, work runs with nothing on screen. A notification tells you when something needs you. To stop everything, open the app and use **Stop all and quit**.
- **Cost:** one more app in the bundle to build, sign, and notarize. System Settings › Notifications lists it as "tako".
- **Cost:** a protocol to version, and two programs to ship and update together.
- **Cost:** an update can wait for hours while bots run.
- **Cost:** `takod` runs libghostty-vt too, and holds each terminal's state in memory, even with the app closed: about 11 MB per busy terminal, and 1.4 MB per idle one.
- **Limit:** launchd can't wake a sleeping Mac. A schedule due during sleep runs on wake.
- **Limit:** macOS asks for access to Documents, Desktop, and external drives per program. When an arm touches them, the prompt names `takod`, not tako. [Onboarding](../product/onboarding.md) explains why.

## Changes

- **2026-12-21:** @andresousadotpt decided that `takod` keeps each terminal's state and sends it as a snapshot, not as raw output: raw output shows the wrong screen in a full-screen program and after a resize. Only the app may use a terminal. See [Terminal shells](#terminal-shells) and [TDD 0016](../tdds/0016-terminal.md#two-ways-to-replay).
- **2027-01-01:** @andresousadotpt decided that `hyper` serves the webhooks, not `axum`. `takod` has `hyper` already, and it's one route. See [TDD 0030](../tdds/0030-bots.md#triggers).
- **2027-01-02:** @andresousadotpt decided that a notification stays in tako while tako is in front. See [TDD 0033](../tdds/0033-notifier.md).

## Sources

Read on 2026-12-18.

- SMAppService: https://developer.apple.com/documentation/servicemanagement/smappservice/register()
- `ProcessType` and its default: `man launchd.plist`, macOS 26.5.1
- Power assertions: https://developer.apple.com/documentation/iokit/1557092-iopmassertioncreatewithname
- launchd and sleep: https://developer.apple.com/forums/thread/815034
- GitHub webhook signatures: https://docs.github.com/en/webhooks/using-webhooks/validating-webhook-deliveries
- systemd timers: https://man7.org/linux/man-pages/man5/systemd.timer.5.html
- croner: https://docs.rs/crate/croner/latest
- GPUI's executor: https://zed.dev/blog/zed-decoded-async-rust
- Notifications from a launch agent: https://developer.apple.com/forums/thread/804854
- Notifications from a daemon, and why a child process fails: https://developer.apple.com/forums/thread/728836
- Helper executables in the app bundle: https://developer.apple.com/documentation/servicemanagement/updating-helper-executables-from-earlier-versions-of-macos
