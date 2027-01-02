# 0002 takod and its socket protocol

**Status:** Accepted · 2026-12-19

## Context

`takod` is tako's background daemon. The app and the `tako` CLI are its clients, and talk to it over a Unix socket ([ADR 0002](../adrs/0002-process-model.md)). This TDD plans the daemon's start and stop, and the protocol: messages, method names, errors, the version check, and the binary channel for terminal output.

It covers what these issues build or call:

| Issue | What it needs from this TDD                                                                    |
| ----- | ---------------------------------------------------------------------------------------------- |
| #4    | `takod`, the socket, the M1 methods, and the client in the protocol crate                      |
| #5    | The app's connect, `session.list`, `app.show`, and `takod.stop_all`                            |
| #6    | The CLI's connect, `launchctl kickstart`, `session.open`, `tako --version`, and `tako restart` |
| #11   | How `--measure-start` and the CLI timing connect to `takod`                                    |

It follows these ADRs:

| ADR                                    | What it decides for this build                                                         |
| -------------------------------------- | -------------------------------------------------------------------------------------- |
| [0002](../adrs/0002-process-model.md)  | JSON-RPC 2.0, one message per line, socket modes, peer check, version check, kickstart |
| [0005](../adrs/0005-storage-search.md) | `~/.tako` holds your files. Indexes are a cache                                        |
| [0006](../adrs/0006-system.md)         | Only `takod` reads and writes the Keychain. The app asks over the socket               |
| [0008](../adrs/0008-release.md)        | The bundle layout and the LaunchAgent label `io.github.andresousadotpt.tako.takod`     |
| [0014](../adrs/0014-trust-sandbox.md)  | Bots run in tako's sandbox, and can't read the rest of `~/.tako`                       |

## Goals

- Two clients connect at once, call methods, and get notifications.
- A connection from another user is refused before `takod` reads a byte from it.
- A client with a different protocol version gets a clear message, and the app restarts `takod` once no arm or bot runs.
- `tako <folder>` works when `takod` isn't running: the CLI starts it, then connects.
- `tako` CLI to a session in the open app takes under 100 ms ([speed budget](../adrs/README.md#speed-budget)).
- Every later method follows one naming rule, so nobody has to pick a name again.

## Non-goals

- **Old clients on a new `takod`.** The app, the CLI, and `takod` ship in one bundle. Versions must match exactly. No feature negotiation.
- **Batches.** JSON-RPC lets a client send an array of requests. tako clients never do, and `takod` refuses one.
- **Cancel a request.** No `$/cancelRequest` like LSP. Long work, like a rebuild, returns at once and reports progress in notifications.
- **Topic subscriptions.** The app gets every notification, and the CLI gets none in M1. A client can't pick topics yet.
- **Arms that survive a `takod` crash.** If `takod` dies, its arms stop. Reattach is later work.
- **Linux.** The socket and the protocol are the same. Start and stop with a systemd user unit come later.

## Design

```
  tako-app ─┐                      ┌─ takod ─────────────────────────┐
            │  ~/.tako/takod.sock  │ listener: lock, socket, peer    │
  tako CLI ─┼──── JSON lines ────► │ check, hello                    │
            │                      │ router ──► sessions, arms, bots │
  terminal ─┘  binary channel      │ shells ◄── PTY bytes            │
  pane         (raw bytes)         └─────────────────────────────────┘
       ▲
       └── tako-protocol crate: types, codes, framing, client
```

### Parts

| Part              | Where                 | Job                                                                          |
| ----------------- | --------------------- | ---------------------------------------------------------------------------- |
| Protocol types    | `tako-protocol`       | Messages, method names, params and results, error codes, `PROTOCOL`          |
| Framing           | `tako-protocol`       | Read and write one JSON message per line, with a size limit                  |
| Client            | `tako-protocol`       | Connect, start `takod` if needed, say hello, call methods, get notifications |
| Listener          | `takod`               | Take the lock, bind the socket, check each peer, run the hello               |
| Router            | `takod`               | Send each request to its handler, and each notification to the right clients |
| Drain and stop    | `takod`               | Stop all, and quit when idle for a restart                                   |
| LaunchAgent plist | `tako.app`, in bundle | Starts `takod` at login and after a crash                                    |

`tako-protocol` has no async runtime. `takod` uses tokio. The app keeps GPUI's executor ([ADR 0002](../adrs/0002-process-model.md#sleep-schedules-and-webhooks)), and the CLI is plain blocking code. So the client uses `std::os::unix::net::UnixStream` and one reader thread per connection. It hands replies, notifications, and requests from `takod` to channels the caller reads. `Client::listen` hands notifications and requests to a callback instead, then reports the close last. The app uses it, so its own executor gets them. `Client` and the test fake both implement the `Takod` trait, which the app calls.

### Files

| What      | Where                | Mode   | Notes                                                       |
| --------- | -------------------- | ------ | ----------------------------------------------------------- |
| tako home | `~/.tako/`           | `0700` | `TAKO_HOME` sets another folder, for tests and CI only      |
| Socket    | `~/.tako/takod.sock` | `0600` | Removed when `takod` quits. Stale ones are removed at start |
| Lock      | `~/.tako/takod.lock` | `0600` | Held with `flock` while `takod` runs. One `takod` per user  |

`takod` releases the lock itself when it quits. Closing the file isn't enough: a program that `takod` starts holds a copy of every open file for a moment, and the lock stays until the last copy closes. A new `takod` that starts in that moment would find the lock held and quit, and launchd wouldn't start it again.

A socket path can hold at most 103 bytes on macOS (`sun_path[104]` in `sys/un.h`, with the closing zero). `takod` checks the length at start and quits with a clear log line if it's too long.

### Message format

- **JSON-RPC 2.0.** Requests, results, errors, and notifications as the spec defines them.
- **One message per line.** UTF-8 JSON, then `\n`. Compact JSON never holds a raw newline, because a newline in a string is written as `\n`.
- **Size limit.** 8 MiB per line `[AI INFERRED]`. A longer line gets error `-32600` and the connection closes. File content doesn't go over the socket: methods pass paths. Two exceptions: `diff.get` sends one file's patch, at most 4 MiB ([TDD 0011](0011-git.md#what-takod-exposes)), and `language_server.open` and `language_server.edit` send the text you type, at most 1 MiB a file ([TDD 0012](0012-editor.md#interfaces)).
- **IDs.** Integers, picked by the sender, unique per connection. Never `null`, never a fraction.
- **Both ways.** A client sends requests to `takod`. `takod` sends notifications to clients, and requests to the app, like `app.show`. A client that gets a request it doesn't know answers `-32601`.
- **Fields.** `snake_case`, the same as the Rust field names, with no rename. One exception: each ACP update in `arm.update` and `arm.history` is ACP's own JSON, with ACP's `camelCase` fields, passed on as is ([TDD 0005](0005-agents.md#interfaces)).

```json
{"jsonrpc":"2.0","id":1,"method":"takod.hello","params":{"protocol":1,"client":"cli","version":"0.1.0"}}
{"jsonrpc":"2.0","id":1,"result":{"protocol":1,"version":"0.1.0","pid":4120}}
{"jsonrpc":"2.0","id":2,"method":"session.open","params":{"folders":["/Users/example/repos/api"]}}
{"jsonrpc":"2.0","method":"takod.status_changed","params":{"sessions":1,"arms":0,"bots":0,"shells":0,"draining":false}}
```

### Names

Every method and notification follows one rule:

| Kind                        | Pattern           | Examples                       |
| --------------------------- | ----------------- | ------------------------------ |
| Request to `takod`          | `noun.verb`       | `session.open`, `secret.set`   |
| Notification of an event    | `noun.past_tense` | `session.opened`, `arm.paused` |
| Notification of a new value | `noun.value`      | `arm.usage`, `index.progress`  |
| Request from `takod` to app | `app.verb`        | `app.show`                     |

- The noun is one tako thing, singular, from the [glossary](../../GLOSSARY.md). `takod` is the noun for the daemon itself.
- Lowercase. Join words with `_`: `takod.stop_all`.
- A name never changes meaning. To change one, add a new name and bump `PROTOCOL`.

### Methods in M1

M1 is the first milestone, M1 Foundation.

**Stable core.** These never change, in any protocol version. A client with the wrong version can still call them, so the app can restart an old `takod`.

| Name                   | Kind         | Params                          | Result or payload                                             |
| ---------------------- | ------------ | ------------------------------- | ------------------------------------------------------------- |
| `takod.hello`          | Request      | `protocol`, `client`, `version` | `protocol`, `version`, `pid`                                  |
| `takod.ping`           | Request      | none                            | `{}`                                                          |
| `takod.status`         | Request      | none                            | `sessions`, `arms`, `bots`, `shells`, `terminals`, `draining` |
| `takod.quit_when_idle` | Request      | none                            | `{}` at once. `takod` quits when no arm or bot runs           |
| `takod.status_changed` | Notification |                                 | Same as `takod.status`. Sent when a count changes             |
| `takod.stopping`       | Notification |                                 | `reason`: `stop_all` or `idle`. Sent just before quit         |

**M1 methods.**

| Name             | Kind                   | Params                                                                                                                  | Result                                                                                                                                                                     |
| ---------------- | ---------------------- | ----------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `takod.stop_all` | Request                | none                                                                                                                    | `arms`, `bots`, `shells` stopped. Then `takod` quits                                                                                                                       |
| `session.open`   | Request                | `folders`: absolute paths, or none                                                                                      | `session`: its ID, `shown`: whether the app showed it, `scratch`: its [scratch folder](0017-no-repo.md#a-session-with-no-folder), or `null`                                |
| `session.list`   | Request                | none                                                                                                                    | `sessions`: open sessions, newest first, each with `session`, `title`, `folders`, [`scratch`](0017-no-repo.md#interfaces), `state`, `waits_for`, and `pull_requests_ended` |
| `app.show`       | Request, `takod` → app | `about`: a session, a bot, a schedule, or Practice. `button`, if you pressed one ([TDD 0033](0033-notifier.md#a-click)) | `{}` once the window shows it                                                                                                                                              |
| `secret.set`     | Request                | `name`, `value`                                                                                                         | `{}`. Saves the value in the Keychain under `name`                                                                                                                         |
| `secret.check`   | Request                | `name`                                                                                                                  | `exists`: whether the Keychain holds a secret with that name                                                                                                               |
| `secret.delete`  | Request                | `name`                                                                                                                  | `{}`, or `-32004` if no secret has that name                                                                                                                               |

`session.open` also takes an optional `model`: the [model setting](../adrs/0016-model-settings.md) you pick for the session ([TDD 0005](0005-agents.md#models)). With `new` set to `true`, it always makes a new session. Without it, it reuses the newest one with the same folders ([TDD 0013](0013-command-palette.md#takod)). With no folders, it always makes a new one.

`title` in `session.list` is the [session title](0005-agents.md#session-title).

`state` in `session.list` is the [session state](0005-agents.md#session-state): `needs_you`, `running`, or `done`. `waits_for` says why a session needs you: `permission`, `plan`, `compare`, `failed`, or `null`. `pull_requests_ended` says how and when its pull requests ended, or `null`.

`shells` is a count. `terminals` lists each running shell, with its `terminal` ID, `session`, `session_title`, `folder`, `repo`, and `title`, so a client can show what a restart ends. An arm's CLI also has `cli`, with its `arm`, `agent_name`, and `repo` ([TDD 0016](0016-terminal.md#the-shell)).

No method returns a secret's value ([ADR 0006](../adrs/0006-system.md)). A `name` is 1 to 64 letters, digits, `-`, `_`, or `.`, like `linear-token` in `${keychain:linear-token}`. A `value` can't be empty. On Linux, `takod` has no secret store yet, so the `secret.*` methods get `-32006`.

`client` in `takod.hello` is `app`, `cli`, `notifier`, or `test`. Only an `app` client gets notifications and `app.*` requests. `takod.hello` also answers the "version" method from #4: its result holds the `takod` version and the protocol version.

**Later methods follow the rule.** Examples, so the issues that add them don't pick new names:

| Issue or doc                          | Names                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| ------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| #7, `~/.tako`                         | `settings.get`, `settings.set`, `settings.changed`, `file.failed`, `file.check`, `repo.identify`, `filevault.check`. See [TDD 0003](0003-storage.md#interfaces)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| #8, indexes                           | `docs.search`, `code.search`, `index.status`, `index.rebuild`, `index.progress`. `index.rebuild` returns at once. See [TDD 0003](0003-storage.md#interfaces)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| [TDD 0023](0023-practice.md)          | `practice.*`. See [TDD 0023](0023-practice.md#messages), and [TDD 0026](0026-flash-rounds.md#messages) for a flash round                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| [TDD 0025](0025-notes.md)             | `note.*`. See [TDD 0025](0025-notes.md#messages)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| [TDD 0016](0016-terminal.md)          | `terminal.*` and `app_check.*`, with errors `-32030` to `-32033`. See [TDD 0016](0016-terminal.md#interfaces)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| [TDD 0017](0017-no-repo.md)           | `folder.undo`, `folder.redo`, `repo.first_commit`, `repo.make`, and `scratch.save_as`, with errors `-32035`, `-32036`, and `-32037`. See [TDD 0017](0017-no-repo.md#interfaces)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| [TDD 0001](0001-token-use.md)         | `task.plan`, `arm.usage`, `arm.paused`, `usage_log.sum`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| [TDD 0005](0005-agents.md)            | `agent.*`, `session.get`, `session.add_folder`, `session.rename`, `session.changed`, `session.state`, `session.stop`, `session.set_mode`, `arm.*`, and `permission.*`, with errors `-32009` to `-32012`, `-32019`, and `-32034`. See [TDD 0005](0005-agents.md#interfaces)                                                                                                                                                                                                                                                                                                                                                                                             |
| [TDD 0006](0006-gates.md)             | `permission_rule.*`, `repo_trust.*`, and `sandbox.check`, with errors `-32013` to `-32015`. See [TDD 0006](0006-gates.md#interfaces)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| [TDD 0007](0007-mcp.md)               | `mcp_server.*`, with errors `-32016` to `-32018` and `-32021`. See [TDD 0007](0007-mcp.md#interfaces)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| [TDD 0008](0008-session-view.md)      | `session.set_model` and `repo.branch`. See [TDD 0008](0008-session-view.md#what-takod-adds)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| [TDD 0010](0010-ask-an-agent.md)      | `error.ask`. See [TDD 0010](0010-ask-an-agent.md#interfaces)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| [TDD 0011](0011-git.md)               | `worktree.watch`, `worktree.changed`, `diff.get`, `story.get`, `story.changed`, `session.delete`, `git_host.*`, and `pull_request.*`, with errors `-32024` to `-32027`. See [TDD 0011](0011-git.md#what-takod-exposes)                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| [TDD 0012](0012-editor.md)            | `language_server.*`, with error `-32028`, and `ghost_prediction.ask`. See [TDD 0012](0012-editor.md#interfaces). [TDD 0015](0015-code-intelligence.md#interfaces) adds the kinds of places, `language_server.same_symbol`, `language_server.symbols`, `language_server.find_symbols`, `language_server.complete`, `language_server.completion_docs`, `language_server.signature`, `language_server.calls`, `language_server.hints`, `language_server.colors`, `language_server.fixes`, `language_server.can_rename`, and `language_server.make_edits`, with error `-32029`, and the notifications `language_server.hints_changed` and `language_server.colors_changed` |
| [TDD 0013](0013-command-palette.md)   | `repo.list` and `file.find`. See [TDD 0013](0013-command-palette.md#takod)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| [TDD 0014](0014-plan-compare.md)      | `task.changed`, `task.change_plan`, `task.start`, and `task.close_compare`, with error `-32023`. See [TDD 0014](0014-plan-compare.md#interfaces)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| [TDD 0015](0015-code-intelligence.md) | `file.search_text` and `file.text_found`. See [TDD 0015](0015-code-intelligence.md#interfaces)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| [TDD 0020](0020-activity.md)          | `activity.list` and `activity.changed`. See [TDD 0020](0020-activity.md#interfaces)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| [TDD 0021](0021-learner-model.md)     | `learner.*`. See [TDD 0021](0021-learner-model.md#interfaces)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| [TDD 0024](0024-repos-page.md)        | `repo_settings.list` and `repo_settings.set`. See [TDD 0024](0024-repos-page.md#messages)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| [TDD 0033](0033-notifier.md)          | `notification.*` and `app.in_front`. See [TDD 0033](0033-notifier.md#messages)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| [TDD 0028](0028-learning-session.md)  | `learning.suggest` and `learning.dismiss`. See [TDD 0028](0028-learning-session.md#messages)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |

### Errors

JSON-RPC reserves `-32768` to `-32000`. Codes `-32000` to `-32099` are for the server's own errors. tako uses these:

| Code     | Name              | When                                                      | `data`                                                      |
| -------- | ----------------- | --------------------------------------------------------- | ----------------------------------------------------------- |
| `-32700` | Parse error       | A line isn't JSON                                         |                                                             |
| `-32600` | Invalid request   | Not a JSON-RPC request, a batch, or a line over the limit |                                                             |
| `-32601` | Method not found  | No such method                                            |                                                             |
| `-32602` | Invalid params    | Params are missing or the wrong type                      | `field`                                                     |
| `-32603` | Internal error    | A bug in `takod`                                          |                                                             |
| `-32001` | Hello first       | Any method but `takod.hello` before a hello succeeds      |                                                             |
| `-32002` | Protocol mismatch | `takod.hello` with another `protocol`                     | `takod_protocol`, `takod_version`, `arms`, `bots`, `shells` |
| `-32003` | Draining          | New work while `takod` waits to quit                      | `reason`                                                    |
| `-32004` | Not found         | A session, terminal, or secret that doesn't exist         | `kind`, `id`                                                |
| `-32005` | Bad folder        | A folder is missing, or not the session's                 | `path`                                                      |
| `-32006` | Secret store      | The Keychain refused a `secret.*` call, or there is none  |                                                             |
| `-32007` | Settings conflict | `settings.set` on a key you changed in the file           | `key`, `file_value`                                         |
| `-32008` | Settings broken   | `settings.set` while `settings.yaml` doesn't parse        | `path`, `line`, `column`, `message`                         |

`message` is plain text a person can read. The CLI prints it, and the app shows it. Code reads `code` and `data`, never `message`.

After a protocol mismatch, the connection stays open, but only the stable core works. Any other method gets `-32001`.

### Protocol version

`tako-protocol` holds `pub const PROTOCOL: u32`. It starts at `1`.

- **Any change bumps it.** A new method, a new field, a changed type. All three programs ship together, so the rule stays simple.
- **A test enforces it.** A snapshot test lists every method, its params, and its result. If the snapshot changes and `PROTOCOL` doesn't, the test fails.
- **Exact match.** `takod` compares the client's `protocol` with its own. Any difference is a mismatch.

A mismatch happens when the app updated while bots ran, so the old `takod` still runs ([ADR 0002 › Updates](../adrs/0002-process-model.md#updates)).

| Client | On a mismatch                                                                                                                               |
| ------ | ------------------------------------------------------------------------------------------------------------------------------------------- |
| CLI    | Prints "takod runs protocol 3, but this tako needs 4. Run `tako restart`, or open tako." Exits with code 2                                  |
| App    | Asks about running terminals, then calls `takod.quit_when_idle`. Shows "Restarting takod when 3 arms finish", with **Stop all and restart** |

**Terminals.** A restart ends every terminal: your shells, like a dev server, and the CLIs of arms. So before the app calls `takod.quit_when_idle`, it checks `terminals` in `takod.status`:

- **No terminals run:** the app restarts `takod` with no prompt.
- **Only shells run:** the app asks "Restart takod? These shells will end. Arms that work now finish first." It lists each shell with its repo, title, and session, in tako's own dialog ([screen 73](../../design/previews/terminal/73-questions.png)).
- **An arm's CLI runs too:** it says "These terminals will end. Arms that work in tako finish first." With only one CLI, it says "writer's CLI will end." The CLI's row has the arm and its agent ([screen 132](../../design/previews/terminal/132-cli-ends.png)).

After a mismatch, `takod` doesn't list its sessions, so an app that just started shows the `session_title` and `repo` of each terminal. A `takod` that doesn't send them yet gives a session's ID. **Restart** goes on. **Not now** keeps the old `takod` and shows "Restart takod to finish the update", with **Restart now**. If the app is asking about [unsaved text](0012-editor.md#save), this question waits for your answer there.

When `takod.quit_when_idle` arrives:

1. `takod` stops starting new work. New sessions, arms, and terminals get `-32003`. Bot triggers and schedules that come due wait until the restart is done.
2. When no arm or bot runs, it ends every terminal, sends `takod.stopping` with `reason: idle`, closes the socket, and quits with code 0.
3. The app sees the socket close. It runs `launchctl kickstart gui/<uid>/io.github.andresousadotpt.tako.takod`, then connects again.
4. The new `takod` starts. Bot triggers that waited and schedules it missed run, as after sleep ([ADR 0002](../adrs/0002-process-model.md#sleep-schedules-and-webhooks)).

**Stop all and restart** calls `takod.stop_all`, then kickstarts `takod`, and the app stays open.

### Binary channel

Terminal output is raw bytes, not JSON ([ADR 0002 › Terminal shells](../adrs/0002-process-model.md#terminal-shells)). The terminal on screen gets its own connection to the same socket:

1. The app connects, and `takod` checks the peer, as for any connection.
2. The app sends `takod.hello`, passes the [app check](0016-terminal.md#the-app-check), then sends `terminal.attach` with the terminal's ID.
3. `takod` sends the result line. From the next byte on, the connection carries only raw bytes: keys from the app, PTY output from `takod`.
4. `takod` first sends a [snapshot](0016-terminal.md#attach-and-replay) of the terminal, then live output.
5. Resize and close go over the app's main connection, as `terminal.resize` and `terminal.close`.
6. When the shell exits, `takod` closes the binary channel and sends `terminal.exited` on the main connection.

The client must hand any bytes it read past the result's `\n` to the terminal. [TDD 0016](0016-terminal.md) plans the rest: scrollback size, a slow reader, and many terminals.

### Peer check

For each new connection, before it reads a byte:

1. `takod` gets the peer's user ID with tokio's `UnixStream::peer_cred()`. On macOS the kernel fills these credentials (`LOCAL_PEERCRED`), so the peer can't fake them.
2. If the user ID isn't `takod`'s own, it closes the connection with no reply, and logs the peer's process ID.
3. `takod` must be the only holder of its end of the connection ([TDD 0016](0016-terminal.md#the-only-holder)). If macOS doesn't confirm that within 1 second, it closes the connection with no reply.
4. A client must send `takod.hello` within 5 seconds `[AI INFERRED]`, or `takod` closes the connection.

The socket mode and the `0700` folder stop other users from reaching the socket at all. The peer check is the second wall.

- **tako's MCP server** follows step 3 too, for each connection to its [listener](0007-mcp.md#takos-mcp-server).
- **On Linux,** a new connection closes in every program that `takod` starts, from its first moment. So `takod` skips step 3.

### Start

**At login.** The app registers `takod` once with `SMAppService.agent(plistName:)` (#5). The plist sits in `tako.app/Contents/Library/LaunchAgents/`, and in the repo in `crates/app/bundle/LaunchAgents/`:

```xml
<key>Label</key>
<string>io.github.andresousadotpt.tako.takod</string>
<key>BundleProgram</key>
<string>Contents/MacOS/takod</string>
<key>ProcessType</key>
<string>Interactive</string>
<key>KeepAlive</key>
<dict>
    <key>SuccessfulExit</key>
    <false/>
</dict>
```

- `KeepAlive` with `SuccessfulExit` set to false: launchd starts `takod` at load, and again after a crash. When `takod` quits with code 0, after **Stop all and quit** or for a restart, launchd leaves it stopped.
- `KeepAlive` implies `RunAtLoad`, so `takod` starts at login.

**`takod` at start:**

1. Find the home folder: `TAKO_HOME`, or `~/.tako`. Create it, or set its mode to `0700`.
2. Take the lock on `takod.lock`. If another `takod` holds it, log that and quit with code 0.
3. Create the missing folders and files of `~/.tako` ([TDD 0003](0003-storage.md#first-run)), so a client that connects finds them.
4. Bind a new socket as `takod.new`, set it to `0600`, and rename it to `takod.sock`. Then listen. So `takod.sock` always has its final mode, and nobody can connect before that. The rename also replaces a stale `takod.sock`. A umask would change the mode of files every thread makes, tests included.

**From the CLI** (#6). The client's `connect_or_start()` does this:

1. Connect. If it works, return the connection. The caller says hello, because each command handles a mismatch its own way.
2. If the socket is missing or refuses the connection, run `launchctl kickstart gui/<uid>/io.github.andresousadotpt.tako.takod`.
3. If launchctl says it can't find the service (exit code 113), the app never registered `takod`, as after `brew install` before the first open. Open the app with `open -b io.github.andresousadotpt.tako`. The app registers `takod`.
4. Try to connect every 50 ms, for at most 3 seconds `[AI INFERRED]`.

The CLI never runs `takod` itself. Then launchd wouldn't own it, and two could race for the lock.

- **The `Launcher` trait.** `connect_or_start()` calls launchctl and `open` through `Launcher` in `tako-protocol`, so tests pass a fake that starts `takod` in the test process. The real one is `tako_platform::launch_agent::Launchd`.
- **`TAKO_HOME` and Linux.** With `TAKO_HOME` set, or off macOS, the CLI has no launcher. It never touches launchd, like the app. If `takod` doesn't run, the CLI says so and stops.

**From the app** (#5). The app follows the same steps on GPUI's executor, with GPUI timers, so UI tests can move the clock:

1. Connect. If it works, say hello.
2. On the first failure, check `SMAppService`. If `takod` isn't registered, register it. If it waits for your approval in Login Items, stop and show "tako can't run in the background". Then kickstart.
3. Try to connect every 50 ms, for at most 3 seconds.

The app registers and kickstarts only when it runs from `tako.app` and `TAKO_HOME` isn't set. A dev build, a test, or `--measure-start` never touches launchd.

### Flows

**`tako ~/repos/api`, app open:**

1. The CLI connects, says hello, and sends `session.open` with the absolute path.
2. `takod` opens the session and sends `app.show` to the app.
3. The app shows the session, comes to the front, and replies.
4. `takod` replies to the CLI with `shown: true`. The CLI quits.

**App closed:** `takod` replies `shown: false` at once and keeps the session to show. The CLI opens the app with `open -b`. When the app says hello, `takod` sends it `app.show`. With no launcher, the CLI prints "No tako app is open. The session shows when you open tako."

**`tako --no-folder`:** calls `session.open` with no folders, so the session gets a [scratch folder](0017-no-repo.md#a-session-with-no-folder). It takes no other argument.

**`tako restart`** (#6): restarts `takod`, for a mismatch when the app is closed.

1. The CLI connects and says hello. A mismatch doesn't block it: `takod.status` and `takod.quit_when_idle` are in the stable core.
2. If terminals run, shells or an arm's CLI, it lists them under "These terminals will end:" and asks "End these terminals? [y/N]". If you answer no, it quits and stops nothing.
3. It calls `takod.quit_when_idle` and prints "Restarting takod when 3 arms finish".
4. When the socket closes, it waits until the old `takod` lets go of `takod.lock`, for at most 5 seconds. `takod` closes connections before it quits, and a kickstart of a service that still runs does nothing.
5. It calls `connect_or_start()`, which kickstarts `takod`, and says hello again.

If `takod` doesn't run, `tako restart` only starts it.

**`tako --version`:** prints the CLI's version and `PROTOCOL`. If `takod` runs, it adds `takod`'s versions from the hello result, or from the mismatch error's `data`. It never starts `takod`.

```text
tako 0.1.0 (protocol 3)
takod 0.1.0 (protocol 3)
```

**CLI exit codes:** `0` when it worked, `2` on a protocol mismatch, and `1` for every other error.

**Stop all and quit** (#5):

1. The app calls `takod.stop_all`.
2. `takod` stops starting work, and stops every arm, bot, and shell. Each arm gets the steps from [ADR 0002](../adrs/0002-process-model.md#start-quit-and-stop): ask the agent, SIGINT, SIGTERM, SIGKILL, 2 seconds apart `[AI INFERRED]`.
3. It replies with the counts, sends `takod.stopping` with `reason: stop_all`, removes the socket, and quits with code 0.
4. The app quits.

**`takod` crashes:** launchd starts it again. Clients see the socket close and connect again, 50 ms first, then up to 1 second apart. After 1 second, the app shows "Reconnecting to takod". launchd waits at least 10 seconds between quick restarts (`ThrottleInterval`).

**`--measure-start`** (#11): `make check-speed` starts `takod` itself with `TAKO_HOME` set to a temp folder, and waits for its socket. The timed app run connects with no kickstart, says hello, calls `session.list`, and lays out the last session. If `takod` isn't there, the run fails within 3 seconds, when the first connect gives up. To time `tako <folder>`, the check opens the real app, which answers `app.show`. The macOS runner has a display ([TDD 0004 › CI](0004-tests.md#ci)).

### What the user sees

| What fails                                | What you see                                                                       |
| ----------------------------------------- | ---------------------------------------------------------------------------------- |
| `takod` doesn't start in 3 seconds        | CLI: "takod didn't start", and where its log is. App: the same, with **Try again** |
| `takod` isn't registered, and no app      | CLI: "takod isn't set up, and tako can't open the app to set it up"                |
| You turned tako off in Login Items        | App: "tako can't run in the background", with **Open Login Items**                 |
| Protocol mismatch                         | See [Protocol version](#protocol-version)                                          |
| A folder in `tako <folder>` doesn't exist | CLI: "No folder at ~/repos/apii"                                                   |
| `takod` stops while the app is open       | App: "Reconnecting to takod" after 1 second                                        |
| Another client calls `takod.stop_all`     | App: "takod stopped", with **Try again**. The app doesn't start `takod` on its own |
| The socket path is too long               | `takod` logs it and quits. The CLI says where to read the log                      |

`takod` writes its log to `~/Library/Logs/tako/` ([TDD 0003](0003-storage.md#logs)).

## Options

| Option                                                | Verdict                                                                                             |
| ----------------------------------------------------- | --------------------------------------------------------------------------------------------------- |
| **One JSON message per line**                         | **Chosen** in [ADR 0002](../adrs/0002-process-model.md). You can debug it with `nc -U`              |
| LSP framing, a `Content-Length` header                | No: a header parser buys nothing when compact JSON has no raw newline                               |
| **Binary channel: a second connection, after attach** | **Chosen.** Same socket, same peer check. JSON never waits behind a large burst of output           |
| Binary channel: a second socket file                  | No: a second path, with its own modes and checks                                                    |
| Terminal bytes in base64 in notifications             | No: a third larger, a JSON parse per chunk, and big output delays every other message               |
| Pass the PTY's file to the app (`SCM_RIGHTS`)         | No: the app would read the PTY, so `takod` couldn't keep the scrollback for when you reopen the app |
| **Own small JSON-RPC types**                          | **Chosen.** About 200 lines, no runtime, works in the app, the CLI, and `takod` `[AI INFERRED]`     |
| `jsonrpsee` 0.26.2                                    | No: built on tokio, which the app doesn't run, and its docs list no Unix socket transport           |
| **Exact version match**                               | **Chosen.** All three programs ship in one bundle                                                   |
| Version ranges or feature flags                       | No: code and tests for mixes of versions that never ship                                            |
| **Restart: quit when idle, then the app kickstarts**  | **Chosen.** No arm or bot stops, and launchd stays the only one that starts `takod`                 |
| `takod` quits with an error so launchd restarts it    | No: it looks like a crash, and launchd throttles quick restarts                                     |
| `launchctl kickstart -k` at once                      | No: `-k` kills the running `takod`, and every arm with it                                           |

## Checks

- **Speed:** `tako <folder>` with the app open is a connect, two small JSON round trips, and the app's reply. Each hop is well under 1 ms `[AI INFERRED]`, so the 100 ms budget goes to the app showing the session. `--measure-start` includes the connect and the hello, so the start target covers them. The cold start through kickstart isn't in the budget.
- **Security and privacy:**
    - Folder `0700`, socket `0600`, and the peer check on every connection.
    - **Same-user clients are accepted.** Any program that runs as you can connect, including an arm's shell command, and it can call `takod.stop_all` or `secret.set`. `takod` doesn't check the client's code signature (`LOCAL_PEERTOKEN`). An arm can already write `~/.tako`, and an arm that runs the signed `tako` CLI would pass the check anyway. `terminal.*` is an exception: only the app may call it, because a shell there runs outside every sandbox ([TDD 0016](0016-terminal.md#the-app-check)). `pull_request.edit` and `pull_request.open` are exceptions too, because only you approve a push ([TDD 0011](0011-git.md#push-and-pull-requests)).
    - **Bots can't reach the socket.** [ADR 0014](../adrs/0014-trust-sandbox.md#sandbox) blocks reads of `~/.tako` in a bot's sandbox. But connecting to a Unix socket is a network rule in a sandbox profile, not a file read. So the profile also denies a bot's connection to `takod.sock` ([TDD 0006](0006-gates.md#sandbox)).
    - No method returns a secret's value ([ADR 0006](../adrs/0006-system.md), #9). Nothing in this TDD leaves your Mac.
- **Tests:**
    - Framing: a split line, two messages in one read, a line at and over the limit, a batch, bad JSON.
    - Peer check: a connection from another user ID is closed with no reply. Run it as a second user in CI, or fake the peer check behind one function `[AI INFERRED]`.
    - Only holder: `takod` closes a connection with no reply when it isn't the only holder of its end.
    - Two clients at once: both call `takod.ping`, and both get `takod.status_changed`.
    - Hello: a method before hello gets `-32001`. A mismatch gets `-32002`, and the stable core still works.
    - Drain: with a fake arm running, `takod.quit_when_idle` refuses new sessions, holds a bot trigger, and `takod` quits when the arm ends.
    - Start: a stale socket file, a held lock, a released lock while a copy of its file is still open, a socket path over 103 bytes.
    - Snapshot: changing a method without bumping `PROTOCOL` fails.
    - Binary channel: bytes after the attach result reach the terminal, including bytes read with the result.

## Plan

Each step ships on its own and leaves tako working.

1. **Protocol crate.** `tako-protocol` with the message types, `PROTOCOL`, error codes, framing, and the snapshot test. Nothing uses it yet.
2. **`takod` listens.** Lock, socket, modes, peer check, `takod.hello`, `takod.ping`, `takod.status`, and `takod.status_changed`. Test with two clients.
3. **Client and CLI.** The client with `connect_or_start()`, and `tako --version`.
4. **Sessions.** `session.open`, `session.list`, and `app.show`. The app connects and shows sessions (#5). `tako <folder>` works (#6).
5. **Stop all.** `takod.stop_all`, `takod.stopping`, and the LaunchAgent plist with `KeepAlive`.
6. **Restart on mismatch.** `takod.quit_when_idle`, the drain, the app's restart flow with the shell prompt, and `tako restart`.
7. **Binary channel.** `terminal.attach` and the raw byte connection, with the terminal work (#32).

## Sources

Read on 2026-12-19.

- JSON-RPC 2.0 specification, error codes, notifications, batches, IDs: https://www.jsonrpc.org/specification
- LSP 3.17 base protocol, `Content-Length`, `$/cancelRequest`, `ServerNotInitialized`: https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/
- tokio 1.54.2, `UnixStream::peer_cred()`: https://docs.rs/tokio/latest/tokio/net/struct.UnixStream.html
- tokio `UCred`, `pid()` on macOS: https://docs.rs/tokio/latest/tokio/net/unix/struct.UCred.html
- tokio-util 0.7.20, `LinesCodec::new_with_max_length`: https://docs.rs/tokio-util/latest/tokio_util/codec/struct.LinesCodec.html
- jsonrpsee 0.26.2: https://docs.rs/jsonrpsee/latest/jsonrpsee/
- `SMAppService.agent(plistName:)`, the plist in `Contents/Library/LaunchAgents`: https://developer.apple.com/documentation/servicemanagement/smappservice/agent(plistname:)
- `SMAppService.register()`, a LaunchAgent starts at once and at each login: https://developer.apple.com/documentation/servicemanagement/smappservice/register()
- `SMAppService.Status`, `requiresApproval`: https://developer.apple.com/documentation/servicemanagement/smappservice/status-swift.enum
- `BundleProgram`: https://developer.apple.com/documentation/servicemanagement/updating-helper-executables-from-earlier-versions-of-macos
- `man launchctl`, `kickstart -k`, on macOS 26.5.1. A missing service gives exit code 113, tested on the same Mac
- `man launchd.plist`, `KeepAlive`, `SuccessfulExit`, `ProcessType`, `ThrottleInterval`, on macOS 26.5.1
- `man 4 unix` and `sys/un.h`, `LOCAL_PEERCRED`, `LOCAL_PEERTOKEN`, `sun_path[104]`, on macOS 26.5.1
