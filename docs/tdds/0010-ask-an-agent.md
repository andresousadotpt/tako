# 0010 Ask an agent: open a session with the error written

**Status:** Accepted · 2026-12-21

## Context

Every error in tako has an **Ask an agent** button. It opens a new session whose first message holds everything an agent needs to debug the error. You read it, add what you know, and send it ([Workspace](../product/workspace.md#ask-an-agent)). This TDD plans that flow for issue #135.

[TDD 0009](0009-theme.md#shared-parts) built the button: `parts/error_line.rs` draws the error and calls an `on_ask` callback. Today only the parts sheet uses it, and the callback does nothing.

It follows these docs:

| Doc                                               | What it decides for this build                                                                                   |
| ------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------- |
| [Workspace](../product/workspace.md#ask-an-agent) | What the first message holds. The session opens in the error's folder, with the debug loop. tako removes secrets |
| [ADR 0006](../adrs/0006-system.md)                | One redaction function, `tako-redact`. Only `takod` reads the Keychain                                           |
| [TDD 0002](0002-takod.md#protocol-version)        | Method names, error codes, and `PROTOCOL`, which bumps when a method or its params change                        |
| [TDD 0005](0005-agents.md#sessions)               | `session.open`, session files, session IDs. An arm edits a folder's repo                                         |
| [TDD 0008](0008-session-view.md)                  | The session view, its empty state, and the composer. Errors show under the composer                              |
| [TDD 0009](0009-theme.md#rule-for-ui-tdds)        | The shared parts, the color roles, and the rule for UI TDDs                                                      |
| [Debug loop](../loops/debug.md)                   | The loop the session should run                                                                                  |

### Mockup screens

| Screen                                                                        | What it shows                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| ----------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [22 Schedule fails](../../design/previews/fix-an-error/22-schedule-fails.png) | The Schedules page. "Weekly stale branches" has a failed run with its log in a dark code box. Under it, the error line: "Failed on Mon 14 Dec at 09:00: infra: remote rejected (auth), exit 1" and a black **Ask an agent** button                                                                                                                                                                                                                                                                                                                                                             |
| [23 Ask an agent](../../design/previews/fix-an-error/23-ask-an-agent.png)     | The new session. Header: "Ask an agent: Weekly stale branches failed", the `infra` folder badge on `main`, **+ Folder**. The logo, the title "Ask an agent", and "tako wrote the first message from the error. Read it, add what you know, then send. Nothing is sent yet." A green note: "✓ 1 secret removed before you see it". The composer holds the message: a bold first line, one line per fact, and a dark "Log (last 5 lines):" box with `GIT_TOKEN=[REDACTED]`. Under it, the placeholder "Add what you know here…", then the model button, **Loop: Debug**, **in: infra**, and send |
| [Shared parts](../../design/previews/shared/parts.png)                        | "Error with Ask an agent (every error)": the message in red on `error_box`, and a Primary **Ask an agent** button on the right                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |

### What exists today

Read in the code at commit `9e1ee88`:

- **`session.open` needs at least one folder,** each an absolute folder that exists ([`sessions.rs`](../../crates/takod/src/sessions.rs) `check_folders`). `takod` sends `app.show_session` and waits for the app to show the session before it replies.
- **An arm needs a repo.** `arm.start` with no `repo` takes the first folder's repo. A session whose folders have no repo gets `-32602` on `arm.start` ([`arm_methods.rs`](../../crates/takod/src/arm_methods.rs) `chosen_repo`).
- **Sessions had no title.** The app showed a session's folder names. #169 added the [session title](0005-agents.md#session-title).
- **The composer is one `TextareaState`** for every session ([`session_view.rs`](../../crates/app/src/session_view.rs)). The view keeps each session's unsent text in memory and puts it back when you return ([TDD 0008](0008-session-view.md#the-screen)). It grows from 1 to 8 lines.
- **`set_value` sends no event.** gpui-base 1.0.0's `InputState::set_value` turns events off while it replaces the text, and resets the selection to `0..0` for a multi-line input. Only the Enter key sends `PressEnter`, which the composer treats as send.
- **`tako_redact::redact(text, known_values)`** returns the text with each secret as `[REDACTED]`. It doesn't say how many it found. `takod` calls it for `arm.update`, `arm.failed`, and permission prompts, and `tako-crash` for crash reports. `crates/README.md` already lists Ask an agent as a user.
- **`arm.failed` is redacted.** `takod` redacts the agent's `message` and the last stderr lines before it sends them ([`failure.rs`](../../crates/takod/src/arms/failure.rs)). `arm.turn_failed` gets the same.
- **`takod` knows the versions:** its own (`tako_protocol::VERSION`), each agent's own, which `agent.list`'s status check finds, and macOS's from `tako_platform::system::os_version`.
- **Loops don't exist in code.** #43 runs loops from YAML, and #45 ships the debug loop. `ModelSource::Loop` exists, but nothing sets a loop.

### Errors in the app today

| Error                                                                     | Where it shows                                              | Button in this build  |
| ------------------------------------------------------------------------- | ----------------------------------------------------------- | --------------------- |
| `arm.failed`: an arm that failed to start, crashed, or couldn't come back | The end of the arm's transcript (`transcript_view::failed`) | **Yes**               |
| `arm.turn_failed`: a turn that failed                                     | The same                                                    | **Yes**               |
| A call that failed, like `arm.start`'s `-32009` Agent not ready           | One line under the composer or the header                   | No. See [Open](#open) |
| The link to `takod`: "takod stopped", "tako can't run in the background"  | The banner                                                  | No: it needs `takod`  |
| `file.failed`: a file in `~/.tako` that doesn't parse                     | Nowhere: the app doesn't handle it yet                      | No: no screen yet     |

The [right pane](0011-git.md#errors) has the button on two more errors: a diff that didn't load, and a worktree that is gone. The [Terminal tab](0016-terminal.md#errors) has it on a shell that can't start, and after a `takod` crash that ended your shells. So does the error of [a delete that failed](0011-git.md#removing-worktrees).

Errors that get the button later, each with the screen that shows it:

| Error                          | Issue                                                          |
| ------------------------------ | -------------------------------------------------------------- |
| A failed schedule, screen 22   | #67                                                            |
| A bot that crashed or stuck    | #62, #66                                                       |
| A failed push                  | #39                                                            |
| A file that fails `tako check` | #12, Settings, for `file.failed`                               |
| An index that stopped          | None yet. `index.status` has `stopped`, but no screen shows it |

## Goals

- **Ask an agent** on a failed arm opens a new session in the arm's repo folder. Its composer holds the first message. Nothing is sent until you press send.
- The message holds what the [Workspace](../product/workspace.md#ask-an-agent) doc lists, from what tako knows about the error. A fact tako doesn't have is left out, not left blank.
- No secret reaches the message: `takod` redacts it with the gitleaks rules and every Keychain value. The session shows how many it removed.
- One app action and one `takod` method serve every error. A new kind of error adds a source, not a new flow.
- The first message stays until the session's first arm starts, also after you quit the app or restart `takod`.

## Non-goals

- **The debug loop.** Loops don't exist yet. The session opens with no loop. When #45 ships the debug loop, `error.ask` sets it.
- **Edit tako's message.** The message card is read only. You add what you know in the composer under it.
- **Keep your notes after you quit.** Like all [unsent text](0008-session-view.md#the-screen), they stay when you pick another session, but only in memory.
- **The button on errors with no screen yet.** Each later screen adds its source.
- **Ask an agent from the CLI.** `tako check` prints its errors. A CLI command can call `error.ask` later.

## Design

```
 error line ──on_ask──► Workspace::ask_an_agent(source, shown error)
                                 │
                         error.ask ▼
 takod: ask module ── fill the report from the source ── redact ── render
                                 │
          open the session, keep the first message in it, app.show_session
                                 │
 app: select the session ── session.get ── message card over the composer
```

`takod` builds the first message, because it has the facts and the Keychain. The app sends only what it showed and where the error came from.

### Parts

| Part            | Where                               | Job                                                                                                                                |
| --------------- | ----------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| Protocol types  | `crates/protocol/src/ask.rs`        | `ErrorAskParams`, `ErrorSource`, `ShownError`, `ErrorAskResult`, `FirstMessage`. `Client::ask_about_error`                         |
| Redaction count | `crates/redact/src/lib.rs`          | `redact_counted` returns the text and how many secrets it removed. `redact` calls it and keeps its signature                       |
| Error report    | `crates/takod/src/ask/report.rs`    | The `ErrorReport`: each fact as an optional field. Filled per source from what `takod` holds                                       |
| Template        | `crates/takod/src/ask/template.rs`  | Render an `ErrorReport` to text. Pure: no I/O, no clock                                                                            |
| Last steps      | `crates/takod/src/ask/steps.rs`     | The titles of the last 3 tool calls in an arm's history                                                                            |
| Last work       | `crates/takod/src/arms.rs`          | Keep each ended arm's session, repo, agent, and last steps, since its history goes when it fails                                   |
| Method          | `crates/takod/src/ask_methods.rs`   | `error.ask`: find the folder, fill, render, redact, open the session, keep the first message                                       |
| Session file    | `crates/takod/src/sessions/file.rs` | A `first_message` field. `session.get` returns it. The first `arm.start` in the session clears it                                  |
| App action      | `crates/app/src/workspace.rs`       | `ask_an_agent(source, shown)`: call `error.ask`, ask for a folder on `-32022`, show an error if it fails                           |
| Failure row     | `crates/app/src/transcript_view.rs` | The arm's failure uses the `error_line` part, with **Ask an agent**                                                                |
| Session view    | `crates/app/src/session_view.rs`    | Show the message card and the "Ask an agent" empty state while the session has a `first_message`. Send the message with your notes |
| Message card    | `crates/app/src/message_card.rs`    | Draw the first message and the removed note. Join the message and your notes into one prompt                                       |
| Trait and fake  | `tako-protocol`, `tako-testkit`     | `Takod::ask_about_error`, and `FakeTakod` with it                                                                                  |

### Data

The session file gets two fields. `first_message` goes away when the first arm starts. `error_title` stays: it's the [session title](0005-agents.md#session-title), until you rename the session.

```yaml
session: sync-service
mode: accept_edits
folders: [~/code/sync-service]
error_title: "Ask an agent: The arm “claude-code-1” failed"
first_message:
    text: "**The arm “claude-code-1” failed.** Please find the cause and fix it.\n\n…"
    removed: 1
arms: []
```

`takod` keeps both texts already redacted, so the file holds no secret.

Without `new`, `session.open` with the same folders reuses the newest session, but never one that still has a `first_message`. So `tako <folder>` doesn't open an error you haven't sent yet.

### Interfaces

**`error.ask`,** a new request from the app to `takod`:

| Field    | Type          | What                                                                 |
| -------- | ------------- | -------------------------------------------------------------------- |
| `source` | `ErrorSource` | Where the error came from. Tagged by `kind`                          |
| `shown`  | `ShownError`  | What the app showed: `message`, `output`, and `at`                   |
| `folder` | path or none  | A folder you picked, when the source has none. See [Folder](#folder) |

`ErrorSource` in this build:

| `kind`         | Fields                        | What `takod` adds                                                                                                                                       |
| -------------- | ----------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `arm`          | `arm`                         | The session, the arm's repo, folder, and branch, its agent and version, the last 3 tool calls it made                                                   |
| `file`         | `path`                        | The file, its folder, and the line and column from `file.failed`                                                                                        |
| `worktree`     | `session`, `worktree`, `path` | The session, the first arm in that worktree, the arm's repo, folder, and branch, its agent and version. A [plain folder](0017-no-repo.md) has no branch |
| `changes`      | `session`, `repo`             | The session, and the repo and folder where git failed. `repo` can be `null`                                                                             |
| `terminal`     | `session`, `folder`           | The session, the terminal's folder and its repo, and the branch when the folder is an arm's worktree                                                    |
| `delete`       | `session`, `repo`             | The session, and the repo and folder where the delete failed                                                                                            |
| `push`         | `session`, `worktree`         | The session, the repo, its folder and branch, and the command and exit code of the step that failed                                                     |
| `pull_request` | `session`                     | The session, the link of someone else's pull request, and its repo and folder when tako knows them                                                      |

Later builds add `schedule`, `bot`, and `index`.

- **The arm** can be running, stopped, or gone from memory. An arm that failed before it got a worktree isn't in the session file, so its message has no branch. After `takod` restarts, the last tool calls are gone, and their line is left out.
- **The agent's version** is its own, not its adapter's: "Claude Code 2.1.347", not "Claude Code 0.118.1". For an npm adapter, it comes from the profile's [`agent_version`](../adrs/0003-agents.md#start). When `takod` can't find it, the line says that the version is the adapter's: "Claude Code adapter 0.118.1". It's the last one the status check of `agent.list` found. The app calls `agent.list` each time it shows a session. `error.ask` never starts the agent to ask.
- **The file's line and column** come from the same checks as `tako check`, run again on that file.
- **A worktree with a `path`** is a diff that didn't load, and `path` is the file. With no `path`, the worktree's folder is gone. The worktree must be one a session's arm has, or you get `-32004`. A `path` that is absolute or has `..` gets `-32602`. `takod` never reads the file: it can be deleted, and the error is git's.
- **A terminal** is a shell that didn't start, or shells a `takod` crash ended. The folder must be one of the session's, or the worktree of one of its arms, or you get `-32004`. The message never holds the text of a terminal.
- **A push** is any step of [Push and open](0011-git.md#push-and-pull-requests) that failed: commit, push, open, or link. The worktree must be one a session's arm has, or you get `-32004`.
- **A delete** that failed names the repo it stopped in. With no `repo`, the session opens in the first of its folders that is on your disk.

`ShownError`:

- `message`: the error line's text, like "The agent quit."
- `output`: the output under it, like the arm's last stderr lines. Can be empty.
- `at`: when the error happened, as RFC 3339 with your UTC offset, from `jiff`. For an arm, it's the `at` of `arm.failed` or `arm.turn_failed`, which `takod` sends in UTC. `takod` prints it in that offset, so it needs no time zone of its own. Any other format gets `-32602`.

**The result:** `session`, `shown` (as in `session.open`), and `removed`: how many `[REDACTED]` the message holds. That counts the secrets `takod` removed before too, in the arm's history or its stderr.

**Errors:**

| Code     | Name       | When                                                                                                                             | `data`       |
| -------- | ---------- | -------------------------------------------------------------------------------------------------------------------------------- | ------------ |
| `-32004` | Not found  | The source's arm, session, worktree, folder, or file doesn't exist anymore. A missing file is fine when the app sends a `folder` | `kind`, `id` |
| `-32005` | Bad folder | The `folder` you picked is missing                                                                                               | `path`       |
| `-32022` | No folder  | New. The source has no folder with a repo, and no `folder` was sent                                                              | `kind`       |

**`session.get`** gets `first_message`: `{ text, removed }` or `null`.

**`PROTOCOL` bumps once,** for the new method, the new field, and the new code. The snapshot test from [TDD 0002](0002-takod.md#protocol-version) enforces it. The CLI and app already handle a mismatch with the restart flow.

**The app action:** `Workspace::ask_an_agent(source: ErrorSource, shown: ShownError, cx)`. Every error line calls it from its `on_ask`. It's the one way into the flow.

### Folder

The session opens where the error happened. `error.ask` needs a folder with a repo, since an arm can't start without one.

| Source               | Folder                                                                                                                                                     |
| -------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `arm`                | The session folder of the arm's repo. Not the worktree: it belongs to the failed arm, and tako removes it when its branch merges or you delete the session |
| `file` in a repo     | The repo's root: the folder that holds `.tako/` or `.agents/`                                                                                              |
| `worktree`           | The session folder of the worktree's repo, like `arm`. A plain folder itself, or none when it's gone: `-32022`                                             |
| `changes`            | The session folder of the repo where git failed. With no repo, the session's first folder that's on your disk                                              |
| `terminal`           | The terminal's folder. For an arm's worktree, the session folder of its repo                                                                               |
| `delete`             | The session folder of the repo where the delete failed                                                                                                     |
| `push`               | The session folder of the worktree's repo                                                                                                                  |
| `pull_request`       | The folder of its repo, or none: `-32022`                                                                                                                  |
| `file` in `~/.tako`  | None: `-32022`                                                                                                                                             |
| Later: schedule, bot | The repo folder of a repo schedule or bot. None for a global one                                                                                           |

A folder that isn't on your disk anymore counts as none.

**With no folder,** the app opens the folder picker, like **+ Folder** does, and calls `error.ask` again with `folder`. A canceled pick opens nothing. Once a session can have [no folder](0017-no-repo.md#a-session-with-no-folder), global errors open in one.

### The first message

`takod` renders the report, then redacts the whole text. A line with no value is left out. The output keeps its last 40 lines and at most 8 KB, so the message fits the agent's first turn. `takod` redacts the output before it cuts it: half a token or half a private key wouldn't match a rule. An output with a code block in it gets a longer fence.

```
**{headline}** Please find the cause and fix it.

What failed: {what}, on {at}
Command: {command}, exit code {exit} after {duration}
Error: {message}
Folder: {folder} · repo {repo} · branch {branch}
Files: {files}
Steps before: {steps}
Versions: tako {tako} · {agent} {agent version} · macOS {macos}

Log (last {n} lines):
```

The output follows in a `text` code block. Paths start with `~` in place of your home folder, with the same rule as crash reports (`tako-crash`'s `scrub`). `{repo}` is the short name, the last part of the repo ID. A repo with no remote has a commit hash there, so its name is left out. Names in the headline get curly quotes. Times print as "Mon 14 Dec 2026 at 09:00", in the offset `at` carries.

**Example: a failed schedule** (a later source), with sample data. `SYNC_API_TOKEN` held a value from the Keychain:

````text
**The schedule “Nightly sync tests” failed.** Please find the cause and fix it.

What failed: the schedule “Nightly sync tests”, on Mon 14 Dec 2026 at 09:00
Command: pnpm test sync, exit code 1 after 38s
Error: FAIL src/retry.test.ts > retries after a timeout
Folder: ~/code/sync-service · repo sync-service · branch main
Files: src/retry.ts, src/retry.test.ts
Steps before: the runs on Sun 13 Dec and Sat 12 Dec passed. src/retry.ts changed since.
Versions: tako 0.4.0 · Claude Code 2.1.0 · macOS 26.1

Log (last 8 lines):
```text
$ pnpm test sync
> sync-service@1.4.0 test
SYNC_API_TOKEN=[REDACTED]
 ✓ src/queue.test.ts (12 tests)
 ✗ src/retry.test.ts > retries after a timeout
   AssertionError: expected 3 calls, got 1
 Tests  1 failed | 41 passed
exit 1
```
````

**Example: a failed arm** (this build). There's no command or exit code for an arm, so those lines are left out:

````text
**The arm “claude-code-1” failed.** Please find the cause and fix it.

What failed: the arm claude-code-1 in the session sync-service, on Mon 21 Dec 2026 at 10:42
Error: The agent quit.
Folder: ~/code/sync-service · repo sync-service · branch tako/sync-service/claude-code-1
Steps before: Read src/retry.ts · Edit src/retry.ts · Run pnpm test sync
Versions: tako 0.4.0 · Claude Code 2.1.0 · macOS 26.1

Log (last 2 lines):
```text
node: --experimental-vm-modules is not allowed in NODE_OPTIONS
exit 9
```
````

`{agent}` is the agent's [shown name](../adrs/0003-agents.md#shown-name), like "Claude Code".

### The composer

Like screen 23, the message shows as a card on top of the composer, and you add your notes in the composer under it.

1. `error.ask` opens the session and keeps the first message in it. `takod` sends `app.show_session`, as for `tako <folder>`.
2. The app selects the session. The view calls `session.get`, as for any session.
3. When `first_message` is there and the session has no arms, the view shows the **message card** on top of the composer, joined to it like the permission prompt ([TDD 0008](0008-session-view.md#permission-prompts)). The composer's placeholder says "Add what you know here…", and it gets the focus. The [right pane](0011-git.md#the-diff-tab) shows once you send.
4. Enter sends the message and your notes as one prompt: tako's text, a blank line, then your notes. With no notes, it sends tako's text alone. `arm.start` gets that prompt.
5. `takod` clears `first_message` when the session's first `arm.start` succeeds, and writes the session file. The card goes away.

**The message card** renders `first_message.text` with `markdown`, like agent text in the transcript, so it shows [no images](0008-session-view.md#images-in-messages):

- The first line, the headline, in `heading`.
- Each fact on its own line in `body`, in `text_soft`, 22 px per line.
- The output in a dark box in `mono`, `log_text` on `log_box`. "Log (last n lines):" is the first line in the box. A line that is too wide wraps. The app counts the rows of each line, so it knows which lines you see. You can select the lines and copy them, but not the title ([TDD 0008](0008-session-view.md#copy-text)).
- A log of more than 6 lines starts folded, like [screen 39](../../design/previews/fix-an-error/39-long-log-folded.png): its last 6 lines, a line like "⋯ 34 earlier lines", and **Show all 40 lines**. The agent always gets the whole message.
- Opened, the log grows until your notes reach the bottom of the window, like [screen 40](../../design/previews/fix-an-error/40-long-log-opened.png). If it still doesn't fit, only the log scrolls, by whole lines. It opens at the end, always shows its scroll bar, and its title says which lines you see. **Show the last 6 lines** folds it again.
- When every line fits, the open log has no scroll bar, and its title stays "Log (last n lines):".
- The card itself never scrolls. In a window too short for the folded log, the log shows fewer lines, at least one. If that still isn't enough, like with a very long error, the facts scroll too, so your notes and the send button stay in view.
- The card isn't a shared part: only this view uses it.
- A `*` or `_` in a fact shows as written: the app escapes it for the card. The agent gets the text as `takod` wrote it.

So the template writes Markdown: the headline as `**bold**`, one fact per line, and the output in a fenced `text` block.

The empty state and the composer change while the session has a first message, like screen 23:

- The composer is 820 px wide, with a `tako_blue` border and your notes in `body`. The line that names the agent of a new arm is hidden.
- The title says "Ask an agent", and the line under it: "tako wrote the first message from the error. Read it, add what you know, then send. Nothing is sent yet."
- When `removed` is 1 or more, a note in `success` on `success_box`: "✓ 1 secret removed before you see it", or "✓ 3 secrets removed …".

### Flow: ask about a failed arm

1. `claude-code-1` in `sync-service` crashes. `arm.failed` arrives. The transcript ends with the error line: "The agent quit." and the stderr lines, with **Ask an agent**.
2. You click it. The app calls `error.ask` with `{kind: arm, arm: claude-code-1}`, the message and stderr it showed, and the time it got them.
3. `takod` finds the arm's session and repo folder, `~/code/sync-service`. It reads the arm's last 3 tool calls, and the versions.
4. It renders the message, redacts it, and opens a session in `~/code/sync-service`. The new session ID is `sync-service-2`. Its file holds `first_message`.
5. `app.show_session` selects it. The view loads it and shows the message card.
6. You add "It started after I upgraded Node" and press Enter. `arm.start` starts the arm, and `takod` clears `first_message`.

### Errors

| What fails                                 | What you see                                                                                 |
| ------------------------------------------ | -------------------------------------------------------------------------------------------- |
| `error.ask` gets `-32004`                  | Under the error line: "This error is gone. tako can't write the message for it."             |
| `error.ask` gets `-32022`                  | The folder picker opens. Cancel, and nothing happens                                         |
| `error.ask` gets `-32005` or another error | Under the error line, with the message                                                       |
| The link to `takod` is down                | The banner. The button does nothing until it's back                                          |
| The secret store fails                     | The gitleaks rules still run. Keychain values can pass. `takod` logs it, as for `arm.update` |

## Options

| Option                                                         | Verdict                                                                                                                                  |
| -------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| **`takod` builds and redacts the message**                     | **Chosen.** It holds the Keychain values, the arm history, the session, and the versions. Schedules, bots, and pushes run in `takod` too |
| The app builds it, `takod` redacts it                          | No: the app lacks the history and the versions. Two places would know the template's facts                                               |
| The app builds and redacts it with the gitleaks rules only     | No: Keychain values would pass. [ADR 0006](../adrs/0006-system.md) says redaction uses them                                              |
| The app gets the Keychain values from `takod`                  | No: secrets would leave `takod`, the one Keychain owner                                                                                  |
| **A new method, `error.ask`**                                  | **Chosen.** Its own params and errors. The folder comes from the source, and `takod` checks it                                           |
| A `draft` field on `session.open`                              | No: the app would build the text. `session.open` would carry two jobs, and the CLI would get a field it never uses                       |
| An `ask` field on `session.open` that makes `folders` optional | No: one method with two shapes of params, and two sets of checks                                                                         |
| **`takod` keeps the first message in the session file**        | **Chosen.** No race with `app.show_session`, which arrives before the reply. It survives a quit. A later notification can open it too    |
| The app keeps it in memory, by session ID                      | No: `app.show_session` selects the session before the reply brings the text. A quit loses it                                             |
| **The source's repo folder, then the folder picker**           | **Chosen.** An arm needs a repo, and you choose when tako can't                                                                          |
| `~/.tako` for an error with no folder                          | No: an arm there could change tako's own rules and trust, so arms only read it ([TDD 0017](0017-no-repo.md#where-an-arm-works))          |
| Your last session's folder                                     | No: a guess. The agent would debug in the wrong repo                                                                                     |
| **A read-only card on top of the composer, like screen 23**    | **Chosen** by @andresousadotpt. The message reads like the mockup, and your notes stay apart from tako's text                            |
| The message as plain text in the composer, with `set_value`    | No: no bold headline, no log box. Simpler, and you could edit tako's text                                                                |
| **`[REDACTED]`, as everywhere else**                           | **Chosen.** One redaction function, one marker. The agent sees the same text as in `arm.update`                                          |
| "[removed by tako]"                                            | No: a second marker for the same thing                                                                                                   |
| **No loop until #45**                                          | **Chosen.** Nothing sets a loop yet                                                                                                      |
| Start the message with `/debug`                                | No: Claude Code and Codex read a leading `/` as their own command `[AI INFERRED]`                                                        |

## Checks

- **Speed:**
    - `error.ask` reads what `takod` holds in memory: the session, the arm's last tool calls, the agent's last known version. macOS's version is one small file read. Redaction of 8 KB takes well under the 0.24 ms the [speed budget](../adrs/README.md#speed-budget) measured for 16 KB. So the button to the open session stays inside the 100 ms of `tako <folder>` `[AI INFERRED]`.
    - `error.ask` runs no git and starts no agent, like `session.open`.
- **Security and privacy:**
    - `takod` redacts the whole message after it renders it. So every part is covered: the app's text, the history, the output, and the paths. It redacts the full output once more before that, so the cut can't split a secret.
    - Paths use `~`, so your user name doesn't show when you paste the message somewhere.
    - The session file keeps only redacted text.
    - Nothing leaves your Mac until you send the message to the agent, which you start.
    - The app already gets `arm.failed` redacted ([TDD 0008](0008-session-view.md#redaction)).
- **Tests:**
    - **Unit, redact:** `redact_counted` counts each secret once, two secrets next to each other as two, a Keychain value and a gitleaks match in one place as one, and a text with none as 0. `redact` returns the same text as before.
    - **Unit, template:** each source renders the examples above, from a fixed report. A missing fact leaves its line out. The output keeps its last 40 lines and 8 KB. A secret the cut would split is gone. A `[REDACTED]` that was there before counts in `removed`. A path in your home starts with `~`. `at` prints in its own offset.
    - **Unit, report:** an arm source fills its folder, branch, agent, and the last 3 tool calls. A file in a repo gives the repo root. A file in the tako home gives no folder. An arm that failed before its worktree gives no branch. The versions hold the agent's own version. Without one, they hold the adapter's, and say so. A worktree source works for a deleted file and a gone worktree. It refuses a worktree no session has, and a path that leaves the worktree. A delete source gives the folder of the repo that failed. A terminal source gives its folder, or the repo's folder for a worktree. It refuses a folder outside the session.
    - **Socket:** with the fake agent and `MemorySecretStore`. An arm fails with a sample token and a store value in its stderr. `error.ask` with that arm returns a session and `removed: 2`. `session.get` holds `first_message` with both as `[REDACTED]`, and the session has no arms. The session file holds no secret. `arm.start` clears `first_message`. A gone arm gives `-32004`. A file source in the tako home gives `-32022`, and again with `folder` opens the session. A diff, a list of changes, or a delete that failed gives a message with no secret. A restart of `takod` keeps `first_message`.
    - **UI, with `FakeTakod`:** push `arm.failed`, and the transcript shows the error line. Click **Ask an agent**: the app sends `error.ask` with the arm and the shown text. Answer with a session, send `app.show_session`, and reply to `session.get` with a `first_message`. The message card shows the text, the empty state says "Ask an agent" and "✓ 1 secret removed before you see it", and no `arm.start` was sent. Type a note and press Enter: `arm.start` gets the message, a blank line, and the note. With no note, it gets the message alone. Answer `-32022`: the folder picker opens, and the second `error.ask` has `folder`. A canceled pick sends nothing. A long log starts folded and opens at its end. It scrolls by whole lines, and the agent gets all of it, folded or not. The notes and the send button stay in view in short windows.
    - **Visual:** see the last plan step.
    - **Real Mac:** make an arm fail with a token in its stderr. **Ask an agent** opens a session with the token removed. Edit and send it.

## Plan

Each step ships on its own and leaves tako working.

| Step | What ships                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | Issue |
| ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----- |
| 1    | **Redaction count.** `redact_counted` in `tako-redact`, with unit tests. Callers don't change                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | #135  |
| 2    | **`takod`.** The `ask` module, `error.ask` for `arm` and `file`, `first_message` in the session file and `session.get`, cleared by `arm.start`. `-32022`. `PROTOCOL` bumps. Unit and socket tests. Nothing calls it yet                                                                                                                                                                                                                                                                                                                                                                                                   | #135  |
| 3    | **Trait and fake.** `Takod::ask_about_error` on `Client` and `FakeTakod`. Nothing calls it yet                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            | #135  |
| 4    | **The button and the composer.** `Workspace::ask_an_agent`, with the folder picker on `-32022`. The arm's failure row uses `error_line`. The view shows the message card on top of the composer from `first_message`, with the "Ask an agent" empty state and the removed note. UI tests. #135's "done when" holds now                                                                                                                                                                                                                                                                                                    | #135  |
| 5    | **Side-by-side check.** `make previews` gets a `23-ask-an-agent` screen with sample data from screen 23, the folded and the open log of screens 39 and 40, and the failed arm of screen 42. The parts sheet already has the error line. Compare them with [their mockups](../../design/previews/fix-an-error/README.md) and [parts.png](../../design/previews/shared/parts.png), in light and dark, with the [visual check](0009-theme.md#visual-check). The agent lists the differences, and the user signs off. Expected: no title, and no **Loop: Debug** or **in:** chip. Screen 42 has no **Start again** yet (#144) | #135  |

## Open

- **A long message.** The card scrolls past 16 lines, but nothing shows that it does. A mockup with a scroll hint comes first, and the user approves it before the card changes.

What @andresousadotpt decided on 2026-12-21:

- **Call errors** don't get the button. It goes on failures of work that ran: an arm, a file, a schedule, a bot, a push, an index. A call error already says what to do.
- **Session titles** come in their own issue (#169), for every session. `error.ask` sets one, like "Ask an agent: Weekly stale branches failed".
- **The message shows as a card,** as in screen 23, with your notes in the composer under it.
- **The marker stays `[REDACTED]`.** Screen 23 shows it too.
- **Global errors** open in a session with [no folder](0017-no-repo.md#a-session-with-no-folder), once tako has one. Until then, the folder picker.
- **Output length:** the last 40 lines, at most 8 KB.
- **A long log** folds to its last 6 lines. Opened, only the log scrolls.
- **The wording follows screen 23:** "Please find the cause and fix it.", curly quotes around the name in the headline, and the repo's short name.
- **Three texts stay as they are here,** not as in screen 23: "from the error", "1 secret removed before you see it", and "Log (last 5 lines):".
- **The agent shows by its [shown name](../adrs/0003-agents.md#shown-name),** like "Claude Code 2.1.0".
- **The composer hides** "Starts a new Claude Code arm" while it shows the message card.
- **A failed arm** uses the shared error line, with the output under the message. When **Ask an agent** itself fails, its error is red text under that line.

What @andresousadotpt decided on 2026-12-23:

- **When `takod` can't find the agent's own version,** the line says "Claude Code adapter 0.118.1".

What @andresousadotpt decided on 2026-12-24:

- **A session's title is the first line of your first prompt,** and you can rename it. See [Session title](0005-agents.md#session-title).

## Sources

Read on 2026-12-21.

- The tako code at commit `9e1ee88`: [`crates/app/src`](../../crates/app/src), [`crates/takod/src`](../../crates/takod/src), [`crates/protocol/src`](../../crates/protocol/src), [`crates/redact/src`](../../crates/redact/src), and [`crates/README.md`](../../crates/README.md)
- The mockups: [screen 22](../../design/previews/fix-an-error/22-schedule-fails.png), [screen 23](../../design/previews/fix-an-error/23-ask-an-agent.png), and [parts.png](../../design/previews/shared/parts.png)
- gpui-base 1.0.0, `src/input/base/state.rs` (`set_value`, `PressEnter`): https://crates.io/crates/gpui-base/1.0.0
- gpui-component 1.0.0, `src/input/textarea.rs`: https://crates.io/crates/gpui-component/1.0.0
- Issues #12, #39, #43, #45, #62, #66, #67, #135, #138, #139, and #144
