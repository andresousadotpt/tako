# 0016 Terminal

**Status:** Accepted · 2026-12-21

## Context

tako has a terminal in each session. Its shell runs in `takod`, so a dev server keeps running after Cmd+Q. This TDD plans it: the PTYs in `takod`, the bytes on the socket, and the view in the app.

| Issue | What it asks for                                                                                                 |
| ----- | ---------------------------------------------------------------------------------------------------------------- |
| #81   | This design                                                                                                      |
| #32   | The terminal: open one in a session, run commands, resize, and find the screen you left when you open tako again |

A PTY (pseudo-terminal) is the pair of files between a terminal and its shell.

| Doc                                                           | What it decides for this build                                                                                                                           |
| ------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [ADR 0002](../adrs/0002-process-model.md#terminal-shells)     | `takod` owns each PTY and shell. Closing a pane ends its shell. **Stop all and quit** ends them all. A `takod` restart ends them, and the app asks first |
| [ADR 0004](../adrs/0004-code-views.md#terminal-spike-results) | libghostty-vt keeps the terminal's state, and GPUI draws it. The spike's numbers. This TDD picks the binding                                             |
| [ADR 0014](../adrs/0014-trust-sandbox.md)                     | Arms run in their agent's sandbox, bots in tako's                                                                                                        |
| [Speed budget](../adrs/README.md#speed-budget)                | Key press to screen in under 16 ms                                                                                                                       |
| [TDD 0002](0002-takod.md#binary-channel)                      | One connection per terminal on the binary channel, the method names, and the restart question                                                            |
| [TDD 0005](0005-agents.md#attach)                             | **Open in terminal** opens an arm in its agent's own CLI                                                                                                 |
| [TDD 0009](0009-theme.md#rule-for-ui-tdds)                    | Color roles, fonts, shared parts, and the rule for UI TDDs                                                                                               |
| [TDD 0011](0011-git.md)                                       | The right pane with its tabs, `session.delete`, and when a worktree goes away                                                                            |

### Mockup screens

| Screen                                                                                                                               | What it shows                                                                                         |
| ------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------- |
| [1 Workspace](../../design/previews/ship-a-feature/1-workspace.png), [2 Compare](../../design/previews/ship-a-feature/2-compare.png) | A **Terminal** tab in the right pane, not selected                                                    |
| [11 Diff story](../../design/previews/ship-a-feature/11-diff-story.png)                                                              | The same pane, with the **Terminal** tab next to **Diff**                                             |
| [12 Editor](../../design/previews/ship-a-feature/12-editor.png)                                                                      | The popover of **Open in terminal ⌘T**: the `tako attach` command, **Copy**, and **Open in terminal** |

**The [Terminal](../../design/previews/terminal/README.md) screens show the rest:**

| Screen                                                                                                  | What it shows                                                                                                                                  |
| ------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| [68 Terminal](../../design/previews/terminal/68-terminal.png)                                           | The tab with a shell, the row of terminals, and the cursor with focus                                                                          |
| [69 Terminal colors](../../design/previews/terminal/69-colors.png)                                      | In light and dark: the 16 colors, bold, selected text, scrolled up, and the cursor with and without focus                                      |
| [70 Open and switch terminals](../../design/previews/terminal/70-open-and-switch.png)                   | No terminal yet, picking the folder or worktree, several terminals with the list and **×**, and the limit of 50                                |
| [71 When a shell ends](../../design/previews/terminal/71-shell-ends.png)                                | An ended shell with its exit code, a shell that can't start, a lost terminal, and a `takod` crash                                              |
| [72 An agent's CLI](../../design/previews/terminal/72-agent-cli.png)                                    | An arm open in its agent's CLI, and an arm whose agent has no ACP ("Terminal only")                                                            |
| [73 Questions](../../design/previews/terminal/73-questions.png)                                         | Closing with a program running, deleting a session with shells running, a paste with line breaks, and restarting `takod`, in tako's own dialog |
| [74 Links and clipboard](../../design/previews/terminal/74-links-and-clipboard.png)                     | A link with its address, a link tako doesn't open, text you compose with an input method, and the notice when a program sets your clipboard    |
| [127 Open in terminal](../../design/previews/terminal/127-open-in-terminal.png)                         | The box with several arms, an arm that works now, an agent with no CLI, and an arm that is already open                                        |
| [128 An arm in its CLI](../../design/previews/terminal/128-arm-in-its-cli.png)                          | The question before you close it, an error, an arm open in another terminal, **Attach** on the card, and the row in the palette                |
| [129 Composed text at the right edge](../../design/previews/terminal/129-composed-text-at-the-edge.png) | Text you compose that fits, moves left, has a part you convert, or is longer than the row                                                      |
| [130 When an arm can't open](../../design/previews/terminal/130-arm-cant-open.png)                      | The box with the reason                                                                                                                        |
| [131 After the click](../../design/previews/terminal/131-after-the-click.png)                           | "Opening…", an error, and the gray button of a session with no arm                                                                             |
| [132 When a CLI ends](../../design/previews/terminal/132-cli-ends.png)                                  | A CLI that ended, and `takod` that crashes or must restart                                                                                     |

### What exists today

Read in the code at commit `fa8fd5a`:

- **No terminal exists.** `takod.status` has `shells` and `terminals`, always 0 and empty. The app and the CLI already ask before a restart that would end shells.
- **A connection can't switch to raw bytes yet.** Each one has an outbox of lines with no size limit ([`connection.rs`](../../crates/takod/src/connection.rs)). Terminal output must not go through it.
- **The app ships only JetBrains Mono Regular.**
- **GPUI 0.3.0 has what the view needs:** `canvas`, an input handler for input methods, and accessibility through AccessKit, which has a terminal role.

### Two ways to replay

ADR 0002 says `takod` sends a terminal's last output when the app connects. That can be the raw bytes, or a **terminal snapshot**: the terminal's full state, which libghostty-vt can write and read. Both ran here with the prebuilt libghostty-vt 1.1.0 on an Apple M4 Pro. The terminal held a log of 10,000 lines. Each time is the median of 30 runs, with no socket:

| Measure                       | 120 × 40, plain | 120 × 40, colored | 200 × 60, colored |
| ----------------------------- | --------------- | ----------------- | ----------------- |
| Raw bytes: size               | 1.1 MB          | 1.7 MB            | 1.7 MB            |
| Raw bytes: parse them all     | 0.9 ms          | 4.2 ms            | 4.8 ms            |
| Snapshot: size                | 1.1 MB          | 3.7 MB            | 3.7 MB            |
| Snapshot: write               | 0.5 ms          | 0.7 ms            | 1.1 ms            |
| Snapshot: the screen is ready | 0.04 ms         | 0.08 ms           | 0.06 ms           |
| Snapshot: all of it is back   | 1.2 ms          | 3.3 ms            | 4.1 ms            |
| Compress the whole scrollback | 2.1 ms          | 1.9 ms            | 2.8 ms            |

Both are fast enough, so what you see decides:

|                                        | Raw bytes                                                                             | Snapshot                                                                              |
| -------------------------------------- | ------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------- |
| A full-screen program, like `vim`      | Wrong if its start fell out of the buffer: the wrong screen, no mouse, no paste marks | Right. The test kept the full-screen mode, the mouse mode, and a sequence cut in half |
| After a resize                         | Lines break at the old width                                                          | Right                                                                                 |
| Old requests, like "set the clipboard" | Run again on each replay                                                              | Not in it                                                                             |
| `takod`                                | A buffer, no terminal library                                                         | Runs libghostty-vt: 11 MB per busy terminal, 1.4 MB per idle one                      |
| The format                             | None                                                                                  | Not stable between library versions                                                   |

**Snapshots win.** The app and `takod` come from the same build, so the format can change with each release. tako never saves a snapshot to disk.

## Goals

- #32's "Done when": open a terminal in a session, run commands, and resize. Start a dev server, press Cmd+Q, open tako again, and see the screen you left, also in `vim`.
- Under 16 ms from a key to the frame that shows it, at the 99th percentile on your Mac, also while another terminal prints a log.
- A fast log never grows `takod`'s or the app's memory past a limit, and never delays another message.
- `takod` answers what a program asks the terminal, so programs work the same with the app closed.
- No arm and no bot can open, read, or type in your terminal through tako.
- Both terminal libraries stay possible behind one interface.

## Non-goals

- **Saving terminals to disk.** A `takod` restart ends the shells, and an old screen with no shell isn't worth saving your secrets for.
- **Search, split panes, and images** (Kitty graphics). Search needs its own mockup.
- **Redrawing box characters.** The font draws them.
- **Notifications, progress, and sound** that a program asks for. tako ignores them.
- **Prompt marks from the shell** (OSC 133), and tako's own files in your shell's setup.
- **An arm that uses your terminal.** Copy the text to the composer yourself.
- **Terminals in the `tako` CLI.** You're in one already.
- **PTY arms.** [TDD 0005](0005-agents.md#pty-arms) builds them on these parts.
- **Linux.** The parts allow it. The Linux port builds it.

## Design

```text
 tako app                               takod
┌──────────────────────┐ main connection ┌───────────────────────────────┐
│ terminal view        │─ open, resize ─►│ terminals                     │
│   ▲ changed rows     │                 │                               │
│ terminal thread ─────│── keys ────────►│ writer ───────────► PTY ► zsh │
│   its own core       │ binary channel  │                      │        │
│                      │◄─ snapshot, ────│ owner thread ◄── reader       │
└──────────────────────┘   then output   │   its own core                │
                                         └───────────────────────────────┘
```

Both sides run a **terminal core**, or core for short: libghostty-vt's parser and state. The core in `takod` remembers. The core in the app draws. They read the same bytes.

### Parts

| Part            | Where                                     | Job                                                                                                                              |
| --------------- | ----------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| Core            | `crates/terminal/` (new, `tako-terminal`) | The `TerminalCore` trait, the libghostty-vt binding, and the types of a screen. All `unsafe` for the library stays in one module |
| PTY             | `crates/platform/src/pty.rs`              | Open, resize, the program in front, and the processes on a PTY. With `portable-pty` 0.9.0                                        |
| Caller          | `crates/platform/src/caller.rs`           | The audit token of the program at the other end of a socket, what macOS knows about that program, and who holds a socket         |
| Only holder     | `tako_platform::only_holder`              | Connect, and connect again until the app is [the only holder](#the-only-holder)                                                  |
| App check       | `takod::app_check`                        | [Only the app](#the-app-check) may call `terminal.*`                                                                             |
| Terminals       | `takod::terminals`                        | Start and end shells and arms' CLIs, own the cores, the limits, and the list per session                                         |
| Channel         | `takod::terminals::channel`               | `terminal.attach`: the snapshot, live output, and the keys                                                                       |
| Client          | `tako_protocol::client`                   | A connection that hands over its socket and the bytes it already read                                                            |
| Terminal thread | `crates/app/src/terminal/`                | Reads the channel, feeds the app's core, encodes keys, and hands changed rows to the view                                        |
| Terminal view   | `crates/app/src/parts/terminal.rs`        | Draws the rows, the cursor, the selection, and the link you point at                                                             |

### The shell

**A terminal belongs to a session.** `takod` starts your shell in one of the session's folders or in an arm's worktree. Any other folder gets `-32005`.

- **Which shell:** the login shell of your macOS account, started as a login shell, like Terminal.app does. So your `PATH` and aliases are there.
- **Who it runs as:** you, outside every sandbox, like in any terminal app. Repo trust and permission rules don't apply to what you type.
- **Its environment** is a short fixed list, not a copy of `takod`'s. So it's the same whether launchd or the CLI started `takod`:

| Variable                                                      | Value                                                                                               |
| ------------------------------------------------------------- | --------------------------------------------------------------------------------------------------- |
| `HOME`, `USER`, `LOGNAME`, `SHELL`, `TMPDIR`, `SSH_AUTH_SOCK` | From your account and macOS                                                                         |
| `PATH`                                                        | `/usr/bin:/bin:/usr/sbin:/sbin`. Your shell adds the rest                                           |
| `LANG`                                                        | Your Mac's language with UTF-8                                                                      |
| `TERM`, `COLORTERM`                                           | `xterm-256color`, `truecolor`. `ssh` to a server without Ghostty's terminal description still works |
| `TERM_PROGRAM`, `TERM_PROGRAM_VERSION`                        | `tako` and its version                                                                              |

No Keychain value, MCP token, or arm variable is ever in it.

**An arm in a terminal.** **Open in terminal** runs the command `arm.attach` gives, in the arm's worktree ([TDD 0005](0005-agents.md#attach)). `terminal.open` with `kind` `arm` starts it in `takod`, which works in this order:

1. Check that the arm has an agent session with a usable ID, that it isn't working, and that you trust its repo and the config in its worktree.
2. Reserve a terminal. The limit of 50 counts here too.
3. Lock the arm. The terminal holds the lock, not a connection. So the arm stays locked after Cmd+Q, until its CLI exits.
4. For an arm in a plain folder, take the folder's write lock and save a copy ([TDD 0017](0017-no-repo.md#an-arm-in-its-own-cli)).
5. Close the arm's agent session in tako, and check again that you trust the config.
6. Start the CLI, with no shell in between, and save its process ID and start time in the session file.

If a step fails, `takod` unlocks the arm and its folder, and starts no CLI. An arm's terminal differs from a shell in four ways:

- **Its environment** is the one the arm gets in tako ([TDD 0005](0005-agents.md#start-plan)), plus `TERM`, `COLORTERM`, `TERM_PROGRAM`, and `TERM_PROGRAM_VERSION`. When that environment has no `LANG`, the CLI gets the one a shell gets.
- **When the CLI exits,** `takod` ends what it left behind: SIGTERM to every process of the CLI's session, and SIGKILL after 2 seconds. Then the app gets `terminal.exited`, and the arm unlocks. In a plain folder, `takod` saves a copy before it unlocks the arm. A program that starts its own macOS session goes on, as with a shell.
- **After a `takod` crash,** `takod` ends a CLI that lost its terminal but still runs, with all of its session. Then it unlocks the arm. It ends only a process with the saved ID and the saved start time. A CLI in your own terminal goes on ([TDD 0005](0005-agents.md#attach)). So do programs a CLI left behind, if the CLI ended while `takod` was down.
- **The command to copy** names the arm, like `tako attach add-retry writer`.

**Arms and bots get nothing:**

- tako offers agents no terminal: not over ACP, not in tako's MCP server.
- An arm's own command could still connect to the socket and call `terminal.open`. That would start a shell outside every sandbox. So `takod` accepts `terminal.*` only from the app, after [the app check](#the-app-check).
- Every other method still takes any program that runs as you ([TDD 0002](0002-takod.md#checks)).
- A bot in tako's sandbox can't connect to the socket at all ([ADR 0014](../adrs/0014-trust-sandbox.md#the-profile)).
- **What stays open:** a program that runs as you, outside a sandbox, can read and write your terminal's file in `/dev`, as with every terminal app.

### The app check

`takod` must know that the app sent a `terminal.*` request, not another program that runs as you. The same check guards most of `pull_request.*` ([TDD 0011](0011-git.md#push-and-pull-requests)), and `folder.undo`, `folder.redo`, `repo.make`, and `scratch.save_as` ([TDD 0017](0017-no-repo.md#interfaces)).

**Why one look at the caller isn't enough.** macOS gives `takod` the caller's audit token (`LOCAL_PEERTOKEN`): its process ID, and a version that changes when the process runs another program. But the token names the process that used the socket last, not the one that connected. A program can connect, send a request, then start the app with the same socket. A simple check then sees the app.

So the app proves itself once per connection, with a code:

1. The app sends `app_check.start`, with the method it wants to call next. `takod` reads the token and checks that the program is the app. It sends back a random code that works once.
2. The app sends the code back in `app_check.finish`. The token must be the same as in step 1.
3. `takod` asks macOS who holds the app's end of the connection. The app must be [its only holder](#the-only-holder).
4. `takod` reads the token again after it reads each `terminal.*` request, and before it acts. The whole token must still be the same.
5. On the binary channel, `takod` does the same each time it reads keys. Another token closes the channel, and those keys never reach the shell.

Everything else gets `-32033`:

| Trick                                                   | Why it fails                                                                                                            |
| ------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- |
| Connect, then become the app                            | The token's version changes, and the new program never saw the code                                                     |
| Start the app with the socket, and answer in its place  | The answer comes with another token                                                                                     |
| Make the app print a request to the socket              | `takod` refuses a socket that is the app's input, output, or errors                                                     |
| Send a request early, so it waits behind the app's code | `takod` refuses every byte that came before the check was done                                                          |
| Use a copy of the app's own connection                  | The app must be the only holder of its connection, and the token names the program that writes                          |
| Start the app with a library of your own inside it      | The app runs with the Hardened Runtime, which keeps it out. `takod` refuses [an app without it](#other-code-in-the-app) |
| Any case where macOS gives no token                     | No token, no terminal                                                                                                   |

**The notifier passes the same check** with its own bundle ID, and then may only call what is for the notifier ([TDD 0033](0033-notifier.md#who-posts)). A program that said hello as `notifier` can never call `terminal.*`.

**Which program is the app** depends on the build:

- **A signed build** has the team ID in it, from `TAKO_TEAM_ID` when it's built. The caller's signature must have tako's bundle ID and that team. The signed `tako` CLI has another ID, so an arm can't use it.
- **A development build** is signed ad hoc, which needs no certificate. `takod` must run from [the private copy](#the-private-copy). The caller's program must be the `tako-app` next to it, and pass the check for [other code](#other-code-in-the-app). Any other app gets `-32033`, with a message that names the commands to use. The rest of that app works.
- **A release build with no team ID** refuses every program, so its terminals stay off. The check for development builds is compiled only with debug assertions, and no feature turns it on. A build that has both a team ID and that check stops with an error.

#### The only holder

The app must be the only holder of its connection, and [`takod` of its own end](0002-takod.md#peer-check). That means two things:

- **It closes in every program that the app starts.** `takod` looks at this first.
- **It's open once, in the app.** Then `takod` looks at this. `proc_pidfdinfo` says when a file is open more than once (`PROC_FP_SHARED`).

How the two sides do it:

- **`takod` looks again for up to 1 second,** every 2 ms, then refuses with `-32033`. On a Mac that starts many programs, it can take a few looks. No answer from macOS means refuse.
- **The app shares one socket between its threads.** It never duplicates it.
- **The app looks too, right after it connects.** If it isn't the only holder within 1 second, it connects again. After 3 connections it goes on with the last one, and `takod` decides.

#### Other code in the app

`DYLD_INSERT_LIBRARIES` puts a library into a program when it starts, and a debugger can change a running one. That code would run as the app, with the app's token. The Hardened Runtime stops both, so `takod` asks macOS about the process of the token, in signed and development builds. It must run with the Hardened Runtime, with no debugger, and without these entitlements. The app may never have one of them:

- `com.apple.security.get-task-allow`: a debugger may attach.
- `com.apple.security.cs.allow-dyld-environment-variables`: `DYLD_INSERT_LIBRARIES` works.
- `com.apple.security.cs.disable-library-validation`: a library from anyone loads.

So you can't attach a debugger to an app from `make run-app`. Use `cargo run`, without terminals.

**System Integrity Protection must be on.** This macOS setting is on by default. With it off, macOS doesn't keep other code out of an app, even with the Hardened Runtime. So `takod` asks macOS with `csr_get_active_config`, and refuses the app when any protection that `csrutil disable` turns off is off: "Terminals need System Integrity Protection, and it's off on this Mac." Pushes get [their own text](0011-git.md#errors). The rest of tako works. A Mac where macOS gives no answer gets no terminals either.

The tests use a fixed answer, because GitHub's Mac runners have this setting off. The tests that put a library into an app use the Mac's real setting, so they check both cases.

#### The private copy

An ad hoc signature doesn't prove who built the app: anyone can make one, also an arm. So the place of the file must be safe. Cargo's build folder isn't: an arm's sandbox lets its commands write to its worktree, and to the session's folders of other repos. One of those can be your own clone of tako.

`make run-takod` and `make run-app` build, then run a copy in `~/Library/Application Support/tako/development/`:

- **No sandbox opens it.** tako's sandbox denies every write, then allows only the bot's worktree and temp, a few devices, and the agent's own folders (`own_writes` in `bots/sandbox.rs`, and `sandbox.bot.writes` in the profile). A test checks this folder against the rules of every shipped agent. tako doesn't control the rules of an agent's own sandbox ([ADR 0014](../adrs/0014-trust-sandbox.md#sandbox)). It opens the session's folders, temp, and the agent's own folders `[AI INFERRED]`.
- **Not a temp or cache folder,** because sandboxes open those. Not `~/.tako` either: a bot can't read it, and a bot's agent starts the `tako` program next to `takod` for an MCP server.
- **Private:** the folder has mode `0700`.
- **One copy per build folder,** so worktrees don't mix. A copy has `takod`, `tako-app`, and `tako`, about 260 MB. Each run removes the copies whose build folder is gone, like after `cargo clean`.
- **Never half written.** `scripts/copy-build.sh` copies to a new file, signs it, then renames it into place.
- **`takod` checks its own place.** From any other folder, or through a link to one, it refuses every app.

#### What a development build doesn't protect

| What an arm's sandboxed command does                                 | Result                                                                        |
| -------------------------------------------------------------------- | ----------------------------------------------------------------------------- |
| Starts your app with its own library                                 | Refused. The library doesn't load                                             |
| Signs its own copy ad hoc, and starts it from another folder         | Refused. It isn't the file next to `takod`                                    |
| Puts its own program in the build folder, in the place of `tako-app` | Refused. `takod` and the app run from the private copy                        |
| **Changes tako's code or build folder, and you build and run it**    | **Gets in.** Its code is then in the app or in `takod`, outside every sandbox |

**No check can stop the last row.** You run the arm's code yourself, with all your rights. It can do much more than open a terminal. The build folder counts as code too: Cargo uses the files it finds there. So read what an arm changed before you build it. If an arm could write to the build folder, run `cargo clean` first.

Two more limits:

- **A session with your home folder in it** opens the private copy too, because the arm's sandbox then covers it.
- **An agent's process or MCP server outside the sandbox** can write to the copy. But it can already start a shell itself.

### Where terminals live

Every session screen has a **Terminal** tab in its right pane, next to **Diff**. The pane shows in every session, so you can always open a terminal. While a plan waits, the tabs show only when the session has a terminal, after a **Loop** tab ([TDD 0014](0014-plan-compare.md#the-plan-view)).

- **A row under the tabs** has the session's terminals, each with its repo badge and its title ([screen 68](../../design/previews/terminal/68-terminal.png)). **×** closes one. It shows on the one you see and under the pointer. When they don't all fit, an item like "2 more ⌄" opens the whole list. The one you see always stays in the row. A title longer than 200 px ends with "…".
- **With no terminal yet,** **New terminal in sync-service** starts a shell in the session's first folder, with one click ([screen 70](../../design/previews/terminal/70-open-and-switch.png)). **Another folder ⌄** has the others. With one folder, the button isn't there.
- **The empty Diff tab** has the same button ([screen 122](../../design/previews/ship-a-feature/122-no-changes-yet.png)). It opens one more terminal in the first folder, also when the session already has some, and shows it in the **Terminal** tab.
- **+ New** lists the session's folders and the worktrees of the arms.
- **New terminal here** in the editor's menu closes the file and shows a new terminal, at the root of the file's worktree or session folder. It asks about unsaved text first ([TDD 0012](0012-editor.md#new-terminal-here)).
- **While that row or the button in the Diff tab opens a terminal,** your keys go nowhere, so they can't reach the terminal you saw before.
- **A long menu scrolls.**
- **Esc or a click outside** closes a menu, and the keys go to the terminal again.
- **An open file covers the pane** ([TDD 0012](0012-editor.md#open-a-file)). The terminal counts as hidden until you close the file.

- **Open in terminal ⌘T** in the session's header opens an arm's CLI in a tako terminal ([Open in terminal](#open-in-terminal)).
- **While an arm is in its CLI,** its chip says "in its CLI". Its card says "Open in Claude Code's CLI. When the CLI exits, the arm comes back to tako." **Show the terminal** on the card goes to its terminal. For a CLI that `tako attach` opened in your own app, the card says "Open in Claude Code's CLI, in another terminal", and has no button. The composer is read-only, with "Exit the CLI to use this arm in tako" ([screen 72](../../design/previews/terminal/72-agent-cli.png)).
- **Text you typed before** stays in the composer, in place of that sentence. You can select and copy it, but not change or send it until the arm is back.
- **A [PTY arm](0005-agents.md#pty-arms)** lives in this tab too. Its chip says "Terminal only". Its card names the command that starts it, and says "This agent has no ACP. It asks for permission in its terminal, and tako can't count its tokens." It has **Show the terminal** too. The composer is off, with "Type in the terminal to use this arm".
- **Focus decides what ⌘T does.** In the editor, it finds [symbols in the repo](0015-code-intelligence.md#keys), so it never opens the box there.
- **Sign in,** in Settings or in an arm, runs the agent's own sign-in command in a terminal of the session ([TDD 0005](0005-agents.md#not-signed-in)). From Settings, that's your last session.

### Open in terminal

The button opens a box under it, with a row for each arm ([screen 127](../../design/previews/terminal/127-open-in-terminal.png)). **Attach** on an arm's card opens the same box.

- **The arm you see in the thread is picked.** ↑ and ↓ pick another one, and Enter presses the first button. Esc, ⌘T, or a click outside closes the box.
- **The box shows the `tako attach` command,** with **Copy**, for your own terminal app. After a click, **Copy** says "Copied" for 2 seconds. tako doesn't start another app, because that needs a macOS permission for each one.
- **It says what changes:** tako's permission rules don't apply in the CLI, and the CLI doesn't get tako's MCP server. The note of the agent's profile comes next.
- **Open in terminal** shows "Opening…" while `takod` closes the agent session. Then the box closes, and the CLI shows in the **Terminal** tab. An open file closes first, and tako asks about unsaved text, as with **New terminal here**. If you closed the box in the meantime, the CLI opens in the tab, and your keys stay where they are.
- **When it fails,** the box says why, with **Try again** and **Ask an agent** ([screen 131](../../design/previews/terminal/131-after-the-click.png)).
- **With no arm in the session,** the button and its row in the palette are gray, with "Start an arm first".

**When an arm can't open,** the reason takes the place of the command ([screen 130](../../design/previews/terminal/130-arm-cant-open.png)). The first that fits shows:

| The arm                                                | What you can do                                                                                                                                            |
| ------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Is open in the **Terminal** tab                        | **Show the terminal**                                                                                                                                      |
| Is open in another terminal                            | Exit the CLI there first                                                                                                                                   |
| Has an agent with no CLI                               | Nothing                                                                                                                                                    |
| Works now                                              | Wait for the turn to end, or cancel it                                                                                                                     |
| Has a CLI that isn't on your `PATH`                    | Install the agent, or change your `PATH`                                                                                                                   |
| Has a prompt that waits                                | Wait until tako sends it                                                                                                                                   |
| Has no agent session yet                               | Prompt it in tako                                                                                                                                          |
| Works in a repo you haven't trusted                    | **Review** opens the [trust prompt](0006-gates.md#repo-trust)                                                                                              |
| Has config in its worktree that isn't what you trusted | **Review** opens the [prompt for the arm](0006-gates.md#the-arms-worktree) ([screen 136](../../design/previews/repo-trust/136-arm-config-not-trusted.png)) |

**The rows** of arms that can't open are gray, with a short reason. An arm in the **Terminal** tab isn't gray, because its row leads there. After 8 rows, the list scrolls.

**When only tako's own terminal can't open,** the command stays and the button is gray: with 50 terminals open, or with System Integrity Protection off.

### Output and flow control

Each terminal has three threads in `takod`:

1. **Reader:** reads the PTY, up to 64 KB at a time, into a queue of 2 chunks.
2. **Owner:** takes a chunk, puts it in the channel's queue, then feeds it to the core. The app gets the bytes first, so the core adds no delay. The owner also resizes, takes the snapshot, and answers.
3. **Writer:** writes your keys and the core's answers to the PTY. When a program doesn't read its input, only this thread waits.

**When the app is slow,** each step waits for the next:

- **The channel's queue holds 16 chunks, 1 MB at most.** When it's full, `takod` stops reading the PTY, and the program waits. The spike used this limit: Ctrl+C stopped a 64 MB log in 14 ms.
- **After 2 seconds full,** `takod` closes the channel and reads on. A stuck app never stops your dev server. The app attaches again and gets a new snapshot.
- **Your keys wait too,** in a queue of 256 KB, when a program doesn't read its input.
- **With no app attached,** `takod` always reads on. The core drops the oldest lines.
- **Other messages never wait.** Output has its own connection and its own threads, never the outbox of the main connection.

**The app attaches only to the terminal you see.** Switching to another one takes a new snapshot, a few milliseconds. So hidden terminals cost the app nothing. You see the end of the output, not the place you had scrolled to.

**Scrollback:** 10,000 lines or 32 MB per terminal, whichever comes first. libghostty-vt drops lines in blocks, so you get a few hundred fewer. After 5 seconds with no output, `takod` compresses it: 11 MB becomes 1.4 MB, in about 3 ms. The 51st terminal gets `-32032`.

**Measured** with a release build on a Mac with an Apple chip, over the socket, while other builds ran:

| Measure                                     | Empty terminal | Log of 10,000 lines |
| ------------------------------------------- | -------------- | ------------------- |
| Memory in `takod`                           | 0.2 MB         | 6.8 MB              |
| Memory after 5 seconds with no output       | 0.2 MB         | 0.7 MB              |
| From `terminal.attach` to a restored screen | 0.2 ms         | 0.5 ms              |
| From `terminal.attach` to all of it         | 0.2 ms         | 1.6 ms              |

With an app that stopped reading a 256 MB log, `takod` used 10 MB more at most. `takod.status` took 0.04 ms, and 11 ms at most.

### Attach and replay

1. The app opens a connection, sends `takod.hello`, and passes [the app check](#the-app-check). Then it sends `terminal.attach` with the terminal and its size.
2. The owner thread resizes the PTY and its core, then writes the snapshot. No output can fall between the snapshot and the live bytes.
3. `takod` sends the result with `snapshot_bytes`, then that many bytes, then live output.
4. The app restores the screen and draws it. Then it restores the scrollback, newest lines first.

- **One channel per terminal.** A new attach closes the old channel.
- **A sequence that's cut in half** is part of the snapshot, up to 64 KB. If it's longer, `takod` waits for its end, for 100 ms at most, then ends it. The rest of that sequence shows as text.
- **An ended shell** still gives its snapshot. Then `takod` closes the channel.
- **A terminal that closes during the attach** gives no result. The connection closes.
- **A new library version raises [`PROTOCOL`](0002-takod.md#protocol-version).** A test holds that. So the app never reads a snapshot from another version.

**Only `takod`'s core answers programs.** A program can ask for the cursor's place, the colors, or the size. `takod` answers in the order of the output, also with the app closed. The app tells `takod` its colors with `terminal.set_colors` when it connects and when the theme changes. The app's core stays silent.

### Resize

The view knows its size in cells. When it changes, at most once per frame:

1. The app resizes its own core and draws.
2. It sends `terminal.resize` on the main connection.
3. `takod` resizes its core and the PTY. The program gets SIGWINCH and draws again.

For a moment, output for the old size can arrive at the new size, as over `ssh`. The program's next drawing fixes it.

### Closing and ending

The questions are on [screen 73](../../design/previews/terminal/73-questions.png), and what an ended shell shows is on [screen 71](../../design/previews/terminal/71-shell-ends.png). Those for an arm's CLI are on screens [128](../../design/previews/terminal/128-arm-in-its-cli.png) and [132](../../design/previews/terminal/132-cli-ends.png).

| What happens               | Your shells                                                                                                                                                                                                                                                                                                                                                                                                                    |
| -------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **The shell exits**        | `takod` closes the channel and sends `terminal.exited`. If the shell ends with code 0 while you look at it, like after `exit`, its terminal closes. Otherwise it stays with its last screen until you close it, so you see why your dev server stopped. A line says "This shell ended with code 1." or "Signal 9 ended this shell.", with **Close**. Its item in the row has a muted "exit 0", or a red "exit 1" or "signal 9" |
| **You close a terminal**   | It ends. If a program runs in front of the shell, like `npm`, the app asks "Close this terminal?" first and names that program, because the title is often only "zsh"                                                                                                                                                                                                                                                          |
| **Cmd+Q**                  | They go on, with no question                                                                                                                                                                                                                                                                                                                                                                                                   |
| **Stop all and quit**      | They all end                                                                                                                                                                                                                                                                                                                                                                                                                   |
| **You delete the session** | They end. `session.delete` first returns `-32031` with the running ones. The app lists them, you confirm, and it sends `end_terminals` with the IDs you saw. If files would be lost too, the app asks about those next, and nothing ends until you confirmed both                                                                                                                                                              |
| **A pull request merges**  | `takod` keeps a worktree while a shell that started there runs. The session's line about it names the terminal                                                                                                                                                                                                                                                                                                                 |
| **The app crashes**        | They go on                                                                                                                                                                                                                                                                                                                                                                                                                     |
| **`takod` restarts**       | They end. The app asks first and lists them, in its own dialog ([TDD 0002](0002-takod.md#protocol-version))                                                                                                                                                                                                                                                                                                                    |
| **`takod` crashes**        | They end, because macOS hangs up their PTYs. The app keeps the last screen while it's open. It says "takod crashed and started again. Your 2 shells in this session ended.", with **Ask an agent** and **Close**                                                                                                                                                                                                               |

**How `takod` ends a shell:** SIGHUP, as when a terminal window closes, because an interactive shell ignores SIGINT and SIGTERM. After 2 seconds, SIGTERM to every process of the shell's session. After 2 more, SIGKILL. The session is macOS's name for the shell and all it started. `takod` looks there and not on the PTY, because macOS takes the PTY away from the other processes when the shell ends first. A program that left the session on purpose, like a Docker container, goes on.

**When a shell exits by itself,** what it left in the background goes on, as in other terminal apps. `takod` quits only after the last shell has ended. An arm's CLI [leaves nothing behind](#the-shell).

**An arm's CLI works like a shell,** with these differences:

- **Its item in the row** has the arm's name, and the agent's name while the CLI runs.
- **Closing it always asks,** like "Close writer's CLI?", because that stops the agent.
- **When it ends,** the line says that too: "Claude Code's CLI ended with code 1. writer is back in tako."
- **After a `takod` crash,** the line says "writer's CLI ended." With shells too, it counts them together: "Your 3 terminals in this session ended."

A running shell doesn't delay a `takod` restart. Only arms and bots do, as in TDD 0002.

### The core interface

```rust
pub trait TerminalCore: Sized {
    fn new(size: GridSize) -> Result<Self, CoreFailed>;
    fn feed(&mut self, output: &[u8]) -> Vec<Request>;
    fn resize(&mut self, size: GridSize) -> Vec<Request>;
    fn set_colors(&mut self, colors: &TerminalColors) -> Vec<Request>;
    fn read_changed_rows(&mut self, screen: &mut Screen);
    fn scroll(&mut self, by: Scroll);
    fn encode(&mut self, input: Input) -> Result<Vec<u8>, UnsafePaste>;
    fn select(&mut self, step: SelectStep) -> Option<String>;
    fn link_at(&self, cell: Cell) -> Option<Link>;
    fn snapshot(&mut self) -> Result<Vec<u8>, SnapshotError>;
    fn restore(
        snapshot: &mut dyn Read,
        screen_ready: &mut dyn FnMut(Screen),
    ) -> Result<Self, BadSnapshot>;
    fn clear(&mut self) -> Option<Vec<u8>>;
    fn compress(&mut self);
}
```

- **`Request`** is what a program asked for: an answer to write, a title, or a clipboard write. A program can also ask to hear about a new size or theme, so `resize` and `set_colors` return requests too.
- **`Input`** is a key, a mouse event, a paste, or a focus change. The bytes depend on the modes the program set, so the core encodes them.
- **`Screen`** holds the rows. Each row has a `revision` that goes up when the row changes, so the view knows which rows to shape again.
- **`select`** starts, extends, copies, or clears a selection. Only a copy returns text.
- **`Link`** holds the real address, if tako opens it, and the cells it covers. A link from OSC 8 wins over an address in the text.
- **`restore`** calls `screen_ready` with the screen before it reads the scrollback.
- **`SnapshotError`** says whether a long sequence isn't finished, or the library failed.
- **`clear`** removes all but the cursor's line, and returns the bytes that do it. It returns nothing in the middle of a sequence, and changes nothing in a full-screen program.
- **No type of the library leaves the crate.** `takod` and the app see only tako's types.

**The fallback.** `alacritty_terminal` 0.26.0 fits: the spike did feed, rows, and answers. It has no snapshot and no key encoder. tako would write both. This build ships one core, and keeps the trait and its contract tests. Two cores mean every feature twice, and libghostty-vt has shown no problem.

### The binding

tako uses **its own small binding** to the official prebuilt library.

|                  | Our own binding                                     | `ghostty-vt` 0.9.0                                           | `libghostty-vt` (Uzaaft)                                                                       |
| ---------------- | --------------------------------------------------- | ------------------------------------------------------------ | ---------------------------------------------------------------------------------------------- |
| Library version  | 1.1.0 today. We pick                                | 1.0.1. Two releases came after                               | crates.io has 0.2.2, from before 1.0. Its main branch has 1.1.0 since 2026-12-11, not released |
| Upkeep           | Us: about 65 of about 200 functions `[AI INFERRED]` | One person, for another project. First release on 2026-10-08 | Several people, 429 stars                                                                      |
| Code             | One module we write and review                      | 9,600 lines, and 5,800 of generated bindings                 | The base that `ghostty-vt` was copied from                                                     |
| Prebuilt library | Our build script downloads it and checks its sha256 | The same, in its build script                                | None. You install the library, or build it with Zig                                            |
| Linux            | From source with Zig 0.17                           | The same                                                     | The same                                                                                       |

- **Why ours:** the C interface is stable since 1.0, and 1.x only adds to it. So the binding is a small, fixed cost. But fixes matter: 1.1.0 fixes crashes on resize, and a read outside a buffer with a crafted snapshot. With a wrapper, we wait for someone else to ship them.
- **How it's downloaded:** the crate's `build.rs` gets `ghostty-vt-1.1.0.xcframework.zip` (16.6 MB) from `release.files.ghostty.org`, and stops the build if the sha256 in the repo differs. `TAKO_GHOSTTY_FOLDER` points it to a local copy, for a build with no network.
- **How it's updated:** by hand. Check the release's minisign signature, write down the new sha256, and run the tests.
- **CI:** needs that one host. The download runs in jobs that hold no secret ([ADR 0011](../adrs/0011-ci-security.md)). If the host is down, a clean build fails. The fix is a copy on tako's own GitHub release, with the same sha256.
- **Notarization:** nothing new. It's a static library inside `takod` and `tako-app`, so there's no extra file to sign.
- **License:** MIT. It goes in the About window ([ADR 0015](../adrs/0015-license.md)).
- **Linux:** `make check-linux` only checks types, so `build.rs` does nothing there and CI needs no Zig. The Linux port adds the build from source.
- **Look again** when `libghostty-vt` 1.x is on crates.io. A swap stays inside `tako-terminal`.

### Drawing

**Threads.** The terminal thread owns the core. It feeds output, and copies changed rows into a `Screen` under a lock. It wakes the view once per frame at most, so a fast log can't fill the UI thread. Keys go from the view to this thread, which encodes and sends them.

- **Rows are 18 px high,** with 12 px text, as in the drawings.
- **Only changed rows.** The core reports them. The view keeps the shaped text of each row, and shapes only the changed ones. Cells with the same style are one run, with a fixed cell width.
- **A program that draws in one go** (mode 2026) shows no half-drawn screen. tako waits up to 1 second for its end.
- **Fonts.** `mono_font` from the settings, at the size of the `mono` text role. tako adds JetBrains Mono Bold, Italic, and Bold Italic, about 0.3 MB each. No ligatures: a cell is a character. A missing character, like an emoji, comes from macOS.
- **Colors.** The 16 terminal colors, text, background, cursor, and selection are color roles in [TDD 0009](0009-theme.md#color-roles), for light and dark. The other 240 colors are the standard ones. When the theme changes, old output changes too.
- **The cursor** has the shape the program asks for. It blinks only if the program asks, and never without focus. Without focus, it's an outline ([screen 69](../../design/previews/terminal/69-colors.png)).
- **When you scroll up,** **Go to the end** takes you back to the newest line.

**Keys and text:**

- **⌘ belongs to tako.** ⌘C copies, ⌘V pastes, ⌘K opens the palette ([TDD 0013](0013-command-palette.md)), and ⇧⌘K clears the terminal. Every other key goes to the program, Ctrl+C too. Ctrl+L also clears in most shells, but keeps the scrollback.
- **⌥ types characters,** like `@` or `[` on many keyboards. ⌥ with an arrow or ⌫ moves or deletes by word.
- **Input methods:** the text you compose shows at the cursor, underlined, in place of the program's cursor. Only the finished text goes to the program. Dead keys work the same way: `´` and then `e` gives `é`.
    - macOS gets each key that types text first, because GPUI doesn't say which keys are dead. The view keeps the key, so a program that asks for key codes still gets them.
    - The text takes the terminal's cells, so a Japanese character is two cells wide. libghostty-vt gives the width of each character.
    - With no room left in the row, the text moves left until its end and the cursor show. If it's longer than the row, only its end shows ([screen 129](../../design/previews/terminal/129-composed-text-at-the-edge.png)).
    - macOS puts its list at the text, also after the text moved left, and also when the program hides its cursor. For a part you can't see, the list is at the start of the row.
    - The part you convert has the same line as the rest, not the thicker one on screen 129. macOS marks that part with its own underline, but GPUI passes on only the text and the selected range.
    - Composing scrolls to the end, like typing. A click or a move to another part of tako drops the text you haven't finished.
    - Finished text with a line break, like dictated text, counts as a paste, so it can ask first.
- **Paste** goes in as one block when the program supports it (bracketed paste). See [Security](#security-and-privacy) for line breaks.

**Mouse:**

- **Select** with a drag, a double-click for a word, a triple-click for a line. A copy joins lines that only wrapped, and leaves out spaces at the end. A drag past the top or the bottom scrolls. Typing or a paste clears the selection.
- **A program that asks for the mouse gets it.** Hold ⇧ to select anyway. With ⌘ held, the program gets nothing.
- **Links:** web and mail addresses in the text, and links a program sets (OSC 8). Hold ⌘ over one to see its address. ⌘+click opens it. If tako doesn't open that kind of address, it says why: "tako only opens web and mail links" ([screen 74](../../design/previews/terminal/74-links-and-clipboard.png)).
    - A mail link says "⌘ click opens it in your mail app".
    - A long address goes over more lines. If it still doesn't fit, the box shows the start, with the whole site name, and then "and 1,200 more characters". If the pane is too small for the site name, no box shows and the link doesn't open.
    - Near an edge, the box moves left, or above the link. It stays inside the pane.
- **When a program sets your clipboard,** a notice shows for 4 seconds: "vim copied 5 lines to your clipboard". For one line, it says "1 line". With no program in front, it says "A program". A new copy replaces the old notice. When you're scrolled up, it sits above **Go to the end**. Your own copies show no notice.

**Accessibility:** the view has the terminal role. VoiceOver reads the rows on screen, and the cursor's line when it changes. It gets the selected text too, but no text that a program hides. With VoiceOver off, tako doesn't prepare any of this. Color is never the only sign in tako's own parts.

### Interfaces

A `Terminal` holds `terminal`, `session`, `folder`, `arm` or `null`, `title`, `program` (the one in front of the shell or the CLI, or `null`), and `exit`: `null`, or a code or a signal.

| Method                | Params                                                                                                                           | Result                                                  |
| --------------------- | -------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------- |
| `app_check.start`     | `method`, only for the text of a refusal                                                                                         | `code`                                                  |
| `app_check.finish`    | `code`                                                                                                                           | none                                                    |
| `terminal.open`       | `session`, `size`, and `start`: `kind` `shell` with a `folder`, `kind` `arm` with an arm ID, or `kind` `sign_in` with an `agent` | A `Terminal`                                            |
| `terminal.list`       | `session`                                                                                                                        | Its `Terminal`s, oldest first                           |
| `terminal.attach`     | `terminal`, `size`                                                                                                               | `snapshot_bytes`. Then the connection carries raw bytes |
| `terminal.resize`     | `terminal`, `size`: `columns`, `rows`, and a cell's width and height in pixels                                                   | none                                                    |
| `terminal.set_colors` | `text`, `background`, `cursor`, 16 colors, and `dark`                                                                            | none                                                    |
| `terminal.clear`      | `terminal`                                                                                                                       | none                                                    |
| `terminal.close`      | `terminal`                                                                                                                       | none                                                    |
| `session.delete`      | New: `end_terminals`, the IDs you saw                                                                                            | As in TDD 0011                                          |

- **A size** is 1 to 2,000 columns and rows. Any other gets `-32602`.
- **`program`** is what runs in front at the moment you ask. No notification says when it changes, so the app asks for the list again before it closes a terminal. It's the name macOS has for the process, so `npm` shows as `node`. A program can pick that name itself, so `takod` cleans it like a title.
- **`terminal.clear`** removes the scrollback and all but the cursor's line, for ⇧⌘K. It clears `takod`'s core, so the old text doesn't come back on the next attach.

**Notifications:** `terminal.changed` carries the session and its whole list. `terminal.exited` carries `terminal` and `exit`. A program that sets its title many times sends at most 10 changes a second. `takod.status` keeps `shells` and `terminals` for running ones only, with `cli` for an arm's CLI. All of this raises `PROTOCOL`.

### Errors

| Code     | Name               | When                                                                                                                                                                                                                                                  | `data`                                                                                 |
| -------- | ------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| `-32030` | Shell can't start  | The shell or the arm's command doesn't start, or macOS has no PTY left                                                                                                                                                                                | `command`, `reason`                                                                    |
| `-32031` | Terminals running  | `session.delete` would end shells                                                                                                                                                                                                                     | `terminals`, and `changes_committed`: whether every change in the session is committed |
| `-32032` | Too many terminals | The 51st terminal                                                                                                                                                                                                                                     | `limit`                                                                                |
| `-32033` | Only the app       | Another program calls a `terminal.*` method, a `pull_request.*` method that [only the app may call](0011-git.md#push-and-pull-requests), or a development app that isn't the private copy does. Also the app, when System Integrity Protection is off |                                                                                        |

Older codes stay: `-32003` while `takod` waits to restart, `-32004` for a terminal that doesn't exist or an arm of another session, `-32005` for a folder outside the session, and the codes of `arm.attach`.

| What fails                              | What you see                                                                            |
| --------------------------------------- | --------------------------------------------------------------------------------------- |
| The shell doesn't start                 | "Can't start /bin/zsh: permission denied." with **Ask an agent**                        |
| The 51st terminal                       | "50 terminals are open, the most tako can run. Close one first."                        |
| Opening one fails for another reason    | The error, in the red band                                                              |
| The channel closes while the shell runs | Nothing. The app attaches again. After 3 tries: "Lost the terminal." with **Try again** |
| The snapshot can't be read              | The same. The log names the terminal, never its content                                 |

## Options

| Option                                                             | Verdict                                                                                   |
| ------------------------------------------------------------------ | ----------------------------------------------------------------------------------------- |
| **A snapshot from `takod`'s own core**                             | **Chosen.** You see the screen you left, in every program, in under 5 ms                  |
| Replay raw bytes                                                   | No: wrong screens for full-screen programs and after a resize, and old requests run again |
| `takod` parses, and the app only draws rows it sends               | No: ADR 0002 has the app parse. Selecting and scrolling would need a trip over the socket |
| tmux or zellij under `takod`                                       | No: a program to ship, and its own keys, colors, and scrollback between you and the shell |
| **Close a slow channel after 2 seconds, then send a new snapshot** | **Chosen.** A stuck app never stops a dev server                                          |
| Drop output for a slow app                                         | No: the app's core would show a broken screen                                             |
| Wait forever for a slow app                                        | No: a frozen app would stop your build                                                    |
| **Attach only to the terminal on screen**                          | **Chosen.** One core in the app, however many terminals run                               |
| Keep every terminal attached                                       | No: each log would be parsed twice, for a screen you don't see                            |
| **`takod` answers programs**                                       | **Chosen.** Works with the app closed, and nothing answers twice                          |
| **Our own binding**                                                | **Chosen.** See [The binding](#the-binding)                                               |
| `TERM=xterm-ghostty`                                               | No: `ssh` to a server that doesn't know it breaks full-screen programs                    |

## Checks

### Speed

**"Key press to screen" starts** when GPUI gets the key event, **and ends** when the frame that shows the character goes to macOS. It covers the socket twice, `takod`, the shell, the parser, and the drawing. [TDD 0012](0012-editor.md#speed) measures the editor the same way.

**The display comes after that,** and tako can't change it. The spike measured, at 144 Hz:

| To                | Median  | 99th percentile |
| ----------------- | ------- | --------------- |
| The painted frame | 4.1 ms  | 7.0 ms          |
| The next refresh  | 10.9 ms | 13.9 ms         |

At 60 Hz, expect about 9 ms to the painted frame and 25 ms to the refresh `[AI INFERRED]`. So the 16 ms target doesn't include the refresh ([speed budget](../adrs/README.md#speed-budget)).

**`make check-speed`** runs `tako-app --measure-terminal` against its own `takod`:

1. It opens a real window with `zsh -f` in a temp folder.
2. It types 500 characters through GPUI's key path, 30 ms apart. For each one, it takes the time until the end of the first frame with that character. GPUI's own counter ends at the first frame after the key, which can be too early, so tako counts itself.
3. It does this again while a second terminal prints a log.

With System Integrity Protection off, `takod` refuses terminals, so the step says so and measures nothing. GitHub's Mac runners have it off, so CI doesn't measure terminals. On your Mac, the step fails when the median is 16 ms or more. Before each release, the 99th percentile counts too. The step also prints the time from `terminal.attach` to the first frame, with no target.

The app and `takod` for this step run from [the private copy](#the-private-copy), and this `takod` is built with debug assertions. Only such a build takes an app with no team ID.

**The measure in a real window hasn't passed yet.** Both tries on 2026-12-22 stopped with an error. The second one said that macOS drew no frames for the window. [TDD 0012](0012-editor.md#speed) has the same problem. The numbers below are all without a window, so they don't prove the target.

**`make check-terminal`** measures with no window. It isn't in CI. It fails when the 99th percentile is 16 ms or more. The time ends when the frame is drawn, before the GPU gets it. Seven runs of a release build on a Mac with an Apple chip, while other builds ran:

| Drawn                                                | Median        | 99th percentile |
| ---------------------------------------------------- | ------------- | --------------- |
| The terminal, with `zsh`                             | 0.1 to 0.9 ms | 0.6 to 26.5 ms  |
| The same, while a second terminal prints a log       | 0.3 to 0.4 ms | 0.4 to 9.5 ms   |
| The whole window, with an echo in place of the shell | 0.6 to 0.9 ms | 1.0 to 25.2 ms  |

- **Three of the seven runs failed:** two with 20.8 and 26.5 ms for `zsh`, and one with 25.2 ms for the echo. The other builds can explain that: on the same Mac, a byte that only went through eight waiting threads took up to 32.6 ms at the 99th percentile. Run it on a quiet Mac before you trust the 99th percentile.
- **From `terminal.attach` to the first frame:** 1.0 to 2.5 ms.

**What you check on a real Mac:**

- `--measure-terminal` on a 60 Hz and a 120 Hz display.
- Type, scroll, and resize in `zsh`, `vim`, and `less`, while an arm works and a log runs in another terminal.
- Leave a dev server and `vim` open, press Cmd+Q, and open tako again.
- Type with an input method, like Japanese, also at the right edge of the row, with dead keys, and with Caps Lock. Hold a key down: it repeats.
- VoiceOver, light and dark, and a contrast check by eye.

### Security and privacy

**What tako does with your terminal's text:**

| Question              | Answer                                                                                                                                                                                          |
| --------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Does tako redact it?  | **No.** It's your own shell, and you see what you'd see in any terminal. If a command prints a token, the token shows                                                                           |
| Does tako save it?    | **No.** It's in the memory of `takod` and the app until you close the terminal. Not on disk, not in a log, a crash report, or an index. Titles and commands aren't logged either                |
| Can an agent read it? | **No.** Only what you copy into the composer. tako redacts that when it shows it in the thread, as with all you type, but the agent gets your text ([TDD 0008](0008-session-view.md#redaction)) |
| Exception             | An arm's CLI in a terminal is that agent. It reads what you type there                                                                                                                          |

**Output is untrusted.** A log line or a file from the internet can hold escape sequences. libghostty-vt does nothing with a side effect unless tako asks for it:

| Sequence                                               | What tako does                                                                                               |
| ------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------ |
| Read the clipboard (OSC 52)                            | Never                                                                                                        |
| Write the clipboard (OSC 52)                           | Only from the terminal on screen with focus, only text, up to 1 MB. A small notice shows each time           |
| Set the title                                          | Shows up to 100 characters. Characters that control the terminal or change the direction of text are removed |
| Report the title back                                  | Off. A log could otherwise type into your shell                                                              |
| Set a link (OSC 8)                                     | Shows the [real address](#the-real-address) before you click. Opens only `https`, `http`, and `mailto`       |
| Read a file or shared memory for an image              | Off                                                                                                          |
| Resize or move the window, notify, checksum the screen | Off                                                                                                          |

- **A replay runs nothing again.** A snapshot holds state, not requests.
- **A paste with line breaks can run a command.** When the program doesn't support bracketed paste, or the text holds the sequence that ends one, tako asks first. libghostty-vt finds both. The question shows hidden characters, like `<U+200B>`, the same way as the trust screen. That means every character that Unicode calls [default ignorable](https://www.unicode.org/reports/tr44/#Default_Ignorable_Code_Point), control characters, and line separators. An emoji made of several characters, like a family or a keycap, stays as it is.
- **A flood of questions** from a program can't block `takod`: when the writer's queue is full, it drops the answers.

#### The real address

A link's text can say anything, so the box shows where it goes. What opens is exactly what the box shows.

- **A site name with letters outside ASCII** shows in its `xn--` form, so a look-alike letter can't pass for another.
- **Any other character outside visible ASCII** shows as a code, like `%E2%80%AE`. So no character can hide, or change the direction of the text.
- **A user name before the site** is left out: `https://example.com@evil.example/` shows and opens `https://evil.example/`.
- **A click checks again.** If the output changed the link since you pressed the button, nothing opens.

[Links in messages](0008-session-view.md#links-in-messages) use the same check, `address_to_open` in `tako-terminal`.

### Tests

- **Contract tests** for `TerminalCore`: recorded output of `zsh`, `vim`, `less`, and a build gives the expected rows, cursor, and modes. Cutting the output at any byte gives the same screen. A restored snapshot gives the same screen as the original, also with later output.
- **Binding:** the size and layout of each C struct against the library's own type list (`ghostty_type_json`). A wrong sha256 stops the build.
- **Random bytes** into the core: half a second in `cargo test`, and 60 seconds per release with `cargo test -p tako-terminal random -- --ignored`. No crash.
- **PTY,** with real processes: the environment and folder, exit codes and signals, a resize, the program in front, and what ends after SIGHUP, SIGTERM, and SIGKILL.
- **Unit:** the environment list, title cleaning, real addresses, which links open, where the link box goes, key encoding with ⌥, and the paste question.
- **Socket,** with a small script as the shell:
    - Open, type, resize, exit with a code, and close.
    - Bytes read with the attach result reach the terminal.
    - Attach again after a clear: the old text stays away.
    - Attach, print, close the connection, print more, attach again: the screen is right.
    - A client that stops reading: memory stays under the limit, and the script goes on after 2 seconds. `takod.status` answers within 1 second, also on a busy Mac. That fails if `takod` waits for the client.
    - A program that ignores SIGHUP and SIGTERM ends on close. One that never reads its input doesn't block `takod`.
    - **Stop all and quit,** `session.delete` with a running shell and with a change that isn't committed too, and 51 terminals.
    - A caller that isn't the app gets `-32033`, for every `terminal.*` method and each trick in [the app check](#the-app-check). Copies of a test program, signed in different ways, stand in for the app of a signed build and of a development build. `make test-e2e` does it with the real `takod` in a private copy. A program with a copy of the channel can't type.
    - The app must be the only holder of its connection. It can use terminals while it and `takod` start programs all the time.
- **UI,** with the fake `takod`: open, switch, close with a program running, a shell that ends with code 0 and one that fails, a paste with line breaks, selecting and copying, the mouse for programs, each rule for links and the clipboard, and composed text, also at the right edge with macOS's list.

## Plan

Each step ships on its own and leaves tako working. Steps 2 to 5 show nothing on screen, so they don't wait for step 1.

| Step | What ships                                                                                                                                                                                                                                                          | Issue |
| ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----- |
| 1    | **Mockups.** Draw the [screens above](#mockup-screens). The user approves them                                                                                                                                                                                      | #32   |
| 2    | **The core.** `tako-terminal`: the library and its sha256, the binding, the trait, snapshots, and the contract tests. Nothing uses it yet                                                                                                                           | #32   |
| 3    | **Only the app.** The caller check for `terminal.*`, with its tests                                                                                                                                                                                                 | #32   |
| 4    | **Shells in `takod`.** Open, list, resize, close, exit, the limits, the counts in `takod.status`, **Stop all and quit**, and `session.delete`                                                                                                                       | #32   |
| 5    | **The binary channel.** Attach, the snapshot, flow control, answers to programs, and the client that hands over its socket                                                                                                                                          | #32   |
| 6    | **The Terminal tab with one shell.** Drawing, colors, fonts, keys, paste with its question, scrolling, resize, and an ended shell. `--measure-terminal` in `make check-speed` holds from here                                                                       | #32   |
| 7    | **Several terminals.** The list, the folder choice, and the questions before closing, deleting a session, and restarting                                                                                                                                            | #32   |
| 8    | **Mouse and clipboard.** Selection, copy, links, the mouse for programs, and clipboard writes                                                                                                                                                                       | #32   |
| 9    | **Input methods and VoiceOver**                                                                                                                                                                                                                                     | #32   |
| 10   | **Open in terminal.** An arm's CLI in the tab, the lock held by the terminal, the same item in the palette, and **New terminal here** in the editor                                                                                                                 | #32   |
| 11   | **Side-by-side check.** `make previews` renders each state with sample data. Compare it with the drawings of step 1 and with screens 1, 2, and 12, in light and dark, with the [visual check](0009-theme.md#visual-check). List the differences. The user signs off | #32   |

After step 10, [TDD 0005](0005-agents.md#pty-arms)'s PTY arms can start.

**Docs that change with the build:** TDD 0002 (methods and codes), TDD 0005 (what holds the lock), TDD 0009 (color roles, fonts, and the new part), TDD 0011 (`session.delete` and merged worktrees), and `crates/README.md`.

## Open

- **The thicker line under the part you convert** ([screen 129](../../design/previews/terminal/129-composed-text-at-the-edge.png)) needs the underlines macOS sends, and GPUI drops them ([Drawing](#drawing)).

@andresousadotpt answered the other questions on 2026-12-22:

- **The right pane shows in every session,** with the empty tabs of [screen 122](../../design/previews/ship-a-feature/122-no-changes-yet.png) ([Where terminals live](#where-terminals-live)).
- **No terminals with System Integrity Protection off.** The other choices were a warning with a way to turn terminals on, or only a line in the docs ([Other code in the app](#other-code-in-the-app)).
- **"Close this terminal?" names the program in front,** not the title ([Closing and ending](#closing-and-ending)).
- **The question before a restart can show a session's ID** after an update from a `takod` that doesn't send the title yet ([TDD 0002](0002-takod.md#protocol-version)).
- **New terminal here closes the file,** then shows the terminal ([Where terminals live](#where-terminals-live)).
- **Some small states have no drawing,** and stay as built: a shell that a signal ended, a muted "exit 0", no **Another folder** with one folder, other errors when a terminal opens, long titles, and long menus.
- **Open in terminal is approved as built,** on 2026-12-23. These states have no drawing: "Copied", a box with one arm that can open, gray rows for arms that can't, more than 8 arms, other errors, and a crash or restart that ends several CLIs ([Open in terminal](#open-in-terminal)).
- **An arm's CLI in a terminal** gets the arm's environment plus the terminal's own variables. What it leaves behind ends when it exits. After a crash, `takod` ends a CLI that lost its terminal. The command to copy names the arm ([The shell](#the-shell)).
- **Six states of links and the clipboard need no new drawing:** a mail link, a long address, a box near an edge, one copied line, no program in front, and how long the notice stays ([Drawing](#drawing)).

## Sources

- The flags that `csrutil disable` sets, `CSR_DISABLE_FLAGS` in xnu: https://github.com/apple-oss-distributions/xnu/blob/main/bsd/sys/csr.h
- `DYLD_INSERT_LIBRARIES` with System Integrity Protection off, from an Apple engineer: https://developer.apple.com/forums/thread/703757
  Read or run on 2026-12-21.

- The tako code at commit `fa8fd5a`: [`crates/takod/src`](../../crates/takod/src), [`crates/app/src`](../../crates/app/src), [`crates/protocol/src`](../../crates/protocol/src), and [`spikes/terminal`](../../spikes/terminal/README.md)
- The mockups: screens 1, 2, 11, 12, and 29 in [`design/previews/`](../../design/previews/README.md), and [Design fixes](../../design/fixes.md)
- Issues #32, #71, #76, and #81
- libghostty-vt 1.1.0: the C headers and the prebuilt library, run in a small C program for [Two ways to replay](#two-ways-to-replay). Its checksum matches `SHA256SUMS`: https://release.files.ghostty.org/libghostty-vt/1.1.0/SHA256SUMS
- libghostty-vt releases, versions, and signatures: https://github.com/ghostty-org/ghostty/blob/vt-1.1.0/PACKAGING-LIBGHOSTTY.md
- libghostty-vt release notes and stability: https://lib.ghostty.org/vt/1.1.0/release-notes.html and https://lib.ghostty.org/vt/1.1.0/stability.html
- libghostty-vt snapshots, effects, input, and rendering: https://lib.ghostty.org/vt/1.1.0/guide-snapshots.html, https://lib.ghostty.org/vt/1.1.0/guide-effects.html, https://lib.ghostty.org/vt/1.1.0/guide-input.html, and https://lib.ghostty.org/vt/1.1.0/guide-rendering.html
- `ghostty-vt` 0.9.0, its source and build script: https://crates.io/crates/ghostty-vt and https://github.com/prabirshrestha/gpui-cn
- `libghostty-vt` 0.2.2 and its main branch: https://crates.io/crates/libghostty-vt and https://github.com/Uzaaft/libghostty-rs
- `alacritty_terminal` 0.26.0: https://crates.io/crates/alacritty_terminal
- `portable-pty` 0.9.0, `src/unix.rs` and `src/cmdbuilder.rs`: https://crates.io/crates/portable-pty
- GPUI 0.3.0, `InputHandler`, `a11y_role`, and `input_latency_snapshot`: https://crates.io/crates/gpui/0.3.0
- Ghostty's defaults for the clipboard, paste, and ⌥, `src/config/Config.zig`: https://github.com/ghostty-org/ghostty/blob/vt-1.1.0/src/config/Config.zig
- kitty's `clipboard_control`: https://sw.kovidgoyal.net/kitty/conf/
- `LOCAL_PEERTOKEN`: `sys/un.h` in the macOS SDK
- `proc_pidfdinfo` and `PROC_FP_SHARED`: `libproc.h` and `sys/proc_info.h` in the macOS SDK
- The status of a running program, `kSecCodeInfoStatus`: `Security/SecCode.h` and `CSCommon.h` in the macOS SDK
- Hardened Runtime and its entitlements: https://developer.apple.com/documentation/security/hardened-runtime
