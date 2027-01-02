# 0004 Test strategy

**Status:** Accepted · 2026-12-19

## Context

tako has three programs that talk over a socket, an agent on the other end of every arm, two git host CLIs, and the Keychain ([ADR 0002](../adrs/0002-process-model.md)). A test that needs a real agent, a real `gh` login, or the real Keychain can't run in CI. This TDD decides how tako tests each part without them, and what waits for a real Mac. It covers issue #89.

It follows these ADRs:

| ADR                                   | What it decides for the tests                                                                                                |
| ------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| [0001](../adrs/0001-app-shell.md)     | The app is GPUI. Read Zed's source for examples                                                                              |
| [0002](../adrs/0002-process-model.md) | JSON-RPC over `~/.tako/takod.sock`. Socket `0600`, peer user ID check. The notifier is a release check                       |
| [0003](../adrs/0003-agents.md)        | Every agent runs through ACP and an agent profile. tako's code never names an agent                                          |
| [0006](../adrs/0006-system.md)        | Only `takod` touches the Keychain, through `keyring-core`. One redaction function                                            |
| [0008](../adrs/0008-release.md)       | The [release checks](../adrs/0008-release.md#release-checks) run on a signed build on a real Mac                             |
| [0009](../adrs/0009-git-hosts.md)     | `gh` and `glab` by absolute path, with `--json` and no prompts                                                               |
| [0011](../adrs/0011-ci-security.md)   | Checks on `main` after a push, on PRs with the `run-ci` label, and every night. Read-only, no secrets, GitHub-hosted runners |
| [0014](../adrs/0014-trust-sandbox.md) | The sandbox [release check](../adrs/0014-trust-sandbox.md#release-check) with every shipped profile                          |

The M1 issues it must fit: the workspace (#2), PR checks (#3), `takod` and the socket (#4), the app shell (#5), the CLI (#6), `~/.tako` (#7), secrets (#9), the speed budget in CI (#11), and the Linux build (#97). TDD 0002 (`takod` and the socket protocol) and TDD 0003 (`~/.tako` files) are in progress at the same time.

## Goals

- `cargo test --workspace --locked` runs every CI test on a clean Mac, with no network, no login, no Keychain, and no real `~/.tako`. The four exceptions are the end-to-end test, which `make test-e2e` runs, the language server tests, which `make test-language-servers` runs, the Git LFS test, which `make test-git-lfs` runs, and the sandbox of the coding exercise, which `make test-coding-exercise` tests.
- No test reads or writes your real `~/.tako`, `~/Library/Caches/tako`, Keychain, or `gh` and `glab` logins.
- Every test that waits on a socket or a process fails within 10 seconds instead of hanging.
- The same seed gives the same result. No CI retries: a flaky test is a bug.
- Each M1 issue's "Done when" has a test at the level named in [Levels](#levels), or a release check.
- Tests that need a real Mac, real agents, or real `gh` and `glab` are written down, with the command that runs them.

## Non-goals

- **Screenshot tests.** GPUI can render to an image, but only with the real macOS platform and Metal. Later, if layout bugs reach users.
- **A coverage target.** No percentage gate.
- **Real agents in CI.** They need your login and spend your tokens. ADR 0011 keeps CI free of secrets.
- **Tests on Linux.** The Linux job only runs `cargo check` (#97) until the Linux port starts.
- **Load tests.** The speed budget is the only performance gate.

## Design

Seven levels, from fast and many to slow and few. CI runs four of them on `main` after a push, and on every PR with the `run-ci` label. It runs the language servers and speed every night. The owner runs the last one before a release. The team runs the first four on a Mac before each merge ([AGENTS.md](../../AGENTS.md#before-and-after-a-merge)).

A change to how tako works comes with a test at its level. [AGENTS.md](../../AGENTS.md#tests) has the rule. @andresousadotpt decided on 2026-12-29 that automated UI and end-to-end tests are part of the testing flow.

### Levels

| Level            | What it tests                                                                                                                                 | How                                                                                                                | Runs                  |
| ---------------- | --------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ | --------------------- |
| Unit             | One function or module: parsing, the redaction rules, the model resolver, JSON-RPC messages                                                   | `#[test]` in the crate. Table tests                                                                                | Each merge, CI        |
| Socket           | `takod` as the app and the CLI see it: methods, notifications, errors, versions                                                               | `takod` in the test process on a temp `~/.tako`. The real protocol client connects over the socket                 | Each merge, CI        |
| End to end       | A whole session through the `takod` program: open, an arm, a permission rule, and the stop                                                    | The `takod` program on a temp `~/.tako` and a sample git repo. The fake agent runs the arm                         | Each merge, CI        |
| Language servers | End to end with an outside program: `takod` with the real rust-analyzer and TypeScript 7, in tako's sandbox, and the editor's keys in the app | Ignored tests in `crates/integration/tests/`, and in the app's `real_language_servers`, open small sample projects | CI, every night       |
| UI               | App views: what shows for a state, keys, actions, empty states                                                                                | `#[gpui::test]` with `TestAppContext` and a fake `takod`                                                           | Each merge, CI        |
| Speed            | The [speed budget](../adrs/README.md#speed-budget) targets CI can measure                                                                     | `make check-speed` on a release build                                                                              | CI, every night       |
| Real Mac         | What only a signed build, a real agent, or a real git host shows                                                                              | [Release checks](../adrs/0008-release.md#release-checks), plus ignored tests the owner runs by command             | Owner, before release |

### What each M1 issue gets

| Issue                 | Unit                                           | Socket                                                                                         | UI                                          | Real Mac                                  |
| --------------------- | ---------------------------------------------- | ---------------------------------------------------------------------------------------------- | ------------------------------------------- | ----------------------------------------- |
| #4 `takod` and socket | Message golden files, the peer check           | Two clients, methods, notifications, version mismatch, `0600` and `0700`, another user refused | –                                           | –                                         |
| #5 App shell          | –                                              | –                                                                                              | Window, sidebar, empty states, Cmd+W, Cmd+Q | Start at login, menu bar item             |
| #6 CLI                | Argument parsing                               | `tako <folder>` sends `session.open`, `--version`, clear errors                                | –                                           | `launchctl kickstart` when `takod` is off |
| #7 `~/.tako`          | YAML and frontmatter parsing                   | First start makes the layout. A hand edit of `settings.yaml` reaches `takod`                   | –                                           | FileVault warning                         |
| #9 Secrets            | Redaction table tests, Keychain values removed | Set, check, and delete a secret. No method returns a value                                     | –                                           | Real Keychain, no access prompt           |

#11 is the speed level itself. Key to screen with a real keyboard, and scrolling, stay [release check](../adrs/0008-release.md#release-checks) 3. #2, #3, and #97 set up the workspace and CI that run all of this ([CI](#ci)).

### Parts

| Part               | Where                                   | Job                                                                                                                      |
| ------------------ | --------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| `tako-testkit`     | `crates/testkit/`, a library            | The fakes as code: temp home, secret store, fake `takod` for UI tests, script and fixture formats                        |
| `tako-integration` | `crates/integration/`, never shipped    | The socket tests and the end-to-end test in `tests/`, and the `fake-agent`, `fake-cli`, and `tako-cli` programs they run |
| Fixtures           | `crates/testkit/fixtures/`              | Fake agent scripts in `fake-agent/`, recorded `gh` and `glab` output, sample `~/.tako` files                             |
| Golden files       | `crates/protocol/tests/golden/`         | One JSON file per protocol message, exactly as it goes on the wire                                                       |
| UI tests           | `#[cfg(test)]` modules in `crates/app/` | `#[gpui::test]` tests next to the views they test                                                                        |

Every other crate takes `tako-testkit` as a dev-dependency only. Release builds name the three programs with `-p`, so the fakes never reach `tako.app`.

Why two crates: Cargo gives an integration test the path to a program (`CARGO_BIN_EXE_<name>`) only for programs in its own package. The socket tests run `fake-agent`, `fake-cli`, and `tako-cli`, the `tako` CLI built as a test program for the MCP relay, so they live in the same package. `tako-testkit` stays a plain library that every crate can use without a dependency loop.

### What the code must allow

For the fakes to work, the programs take their outside world as input, not from globals:

- **`takod` is a library with a thin `main`.** Tests call `takod::run_until(config, shutdown)` on a thread, and stop it with the `shutdown` future. Its config holds the home folder, the cache folder, the secret store, and the paths to `gh`, `glab`, and `git`.
- **The home folder comes from config.** The real `main` reads `TAKO_HOME` ([TDD 0003](0003-storage.md#first-run)), else `~/.tako`. No other code reads `$HOME`.
- **Secrets go through a `SecretStore` trait** in `tako-platform`. The Keychain store is the real one. Tests pass the memory store.
- **The app talks to `takod` through a client trait,** `Takod` in `tako-protocol`. The real client uses the socket. UI tests use the fake `takod`.

### Fakes

#### Temp home

`TempHome::new()` makes a fresh folder for `~/.tako` and one for the cache, and deletes both when the test ends.

- It builds a `takod` config that points only inside those folders.
- It checks that the socket path fits in 104 bytes, the size of `sun_path` on macOS, and fails with a clear message if not.
- It can copy in sample files from `fixtures/home/`, like a `settings.yaml` or an agent profile.
- Each test gets its own temp home and socket, so tests run in parallel.

#### Memory secret store

`MemorySecretStore` is a map behind a lock that implements `SecretStore`. Each `takod` in a test gets its own.

- It can fail the next call with a set error, to test what you see when the Keychain refuses.
- It counts reads, so a test can prove that no socket method ever returns a value (#9).

`keyring-core` ships a `mock` store with set errors too. tako doesn't use it for `takod` tests: the default store is one per process, and tests run in parallel in one process.

#### Fake `takod`

UI tests don't start `takod`. `FakeTakod` implements the `Takod` trait in memory:

- The test sets its replies, like "`session.open` returns this session".
- The test pushes notifications, like streamed output, then calls `run_until_parked()`.
- It records each request the app sent, so a test can check that Cmd+Q sent nothing and **Stop all and quit** sent stop all.

The real client and socket get tested at the socket level instead. The app's whole start path, real client included, runs in the speed check (`--measure-start` connects to `takod`).

#### Fake agent

`fake-agent` is a small program that speaks ACP over stdin and stdout, built on the same `agent-client-protocol` crate as `takod` (`=5.9.0`, ACP v1, no `unstable_*` features). Run it as `fake-agent <script.yaml>`. The script file says what it does:

```yaml
steps:
    - expect: initialize
    - expect: session/new
    - expect: session/prompt
    - text: Reading src/lib.rs
    - send:
          sessionUpdate: tool_call
          toolCallId: edit-1
          title: Edit src/lib.rs
          kind: edit
    - ask_permission:
          tool_call: { toolCallId: edit-1, title: Edit src/lib.rs, kind: edit }
          expect: allow_once
    - send: { sessionUpdate: usage_update, used: 84210, size: 200000 }
    - handoff:
          summary: The retry goes in `src/http/client.rs`.
          decisions: [Retry only on 429 and 5xx.]
    - end_turn
```

| Step                   | What the fake agent does                                                                                                                                                                                                                                                                                                |
| ---------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `expect`               | Waits for one request: `initialize`, `session/new`, `session/load`, `session/resume`, `session/set_config_option`, `session/set_mode`, `session/close`, or `session/prompt`. It answers at once. The session ID is `fake-session`. A prompt starts a turn                                                               |
| `text`                 | Sends the text as one `agent_message_chunk`                                                                                                                                                                                                                                                                             |
| `send`                 | Sends any ACP session update, written in ACP's own JSON fields: `tool_call`, `tool_call_update`, `usage_update`, and the rest                                                                                                                                                                                           |
| `ask_permission`       | Sends `session/request_permission` for `tool_call`, with one option of each kind: `allow_once`, `allow_always`, `reject_once`, `reject_always`. Their IDs differ from their kinds, as in Claude Code: `allow-once`, `allow-always`, `reject-once`, `reject-always`. Checks that the answer is the option `expect` names |
| `elicit_url`           | Sends `elicitation/create` in URL mode, with `url` and `message`. Checks that the answer is the action `expect` names: `accept`, `decline`, or `cancel`. After `accept`, it sends `elicitation/complete`                                                                                                                |
| `handoff`              | Sends a [handoff](../adrs/0017-handoffs.md) as one `agent_message_chunk`: `summary`, `decisions`, and `files` in its Markdown shape                                                                                                                                                                                     |
| `write`                | Writes `text` to the file at `path`, relative to the `cwd` of the last `session/new`, `session/load`, or `session/resume`. Tests use it to check which folder an arm edits                                                                                                                                              |
| `call_tool`            | Calls one of tako's own tools through the server it got on `session/new`: `name` and `arguments`. An error fails the step. With `says`, the reply must hold that text, so a script can also check a refusal                                                                                                             |
| `error`                | Ends the turn with a JSON-RPC error: `code`, `message`, and optional `data`. Use it for a rate-limit error, with or without a reset time. `resets_in_seconds` sets `data.resetsAt` that long after the agent answers                                                                                                    |
| `end_turn`             | Ends the turn with the stop reason `end_turn`                                                                                                                                                                                                                                                                           |
| `end_turn_with_tokens` | The same, with a per-turn `usage`: `end_turn_with_tokens: 700` sets `totalTokens`                                                                                                                                                                                                                                       |
| `wait_for_cancel`      | Waits for `session/cancel`, then ends the turn with the stop reason `cancelled`. A cancel that came before the prompt doesn't count                                                                                                                                                                                     |
| `wait_for_file`        | Waits until the file at this path is there. A test uses it to decide when an arm goes on                                                                                                                                                                                                                                |
| `crash`                | Exits at once, with code 1 and the step on stderr, like `fake-agent: Step 4 crashes the fake agent`                                                                                                                                                                                                                     |

- **YAML, like every tako file.** `serde-saphyr` reads it. `send` and `ask_permission.tool_call` take ACP's types as they are, so a script can send any update without new code.
- **`expect` can check and reply.** The long form names the `method`, the `params` the request must hold, the `updates` to send before the answer, and a `reply` that adds fields to the answer, all in ACP's own JSON. `updates` on `session/load` replay a conversation. An `error`, with the fields of the `error` step, refuses the request:

    ```yaml
    - expect:
          method: session/new
          reply:
              configOptions:
                  - id: mode
                    name: Mode
                    type: select
                    currentValue: agent
                    options: [{ value: agent, name: Agent }]
    - expect:
          method: session/set_config_option
          params: { configId: mode, value: agent }
    ```

- **`log` names a file** for the request log. The fake agent adds one JSON line per request it gets: `method` and `params`. A test reads it to see what `takod` sent, like the MCP token on `session/new`. `log_env` names env variables to add to each line, under `env`, so a test sees the env a profile set:

    ```yaml
    log: /tmp/tako-x1/requests.jsonl
    log_env: [CODEX_CONFIG]
    steps:
        - expect: initialize
    ```

- **Each turn ends** with `end_turn`, `error`, `wait_for_cancel`, or `crash`. Steps between `expect: session/prompt` and that end run inside the turn.
- **It fails loudly.** A request that doesn't match the next step, a wrong permission answer, or a script that ends inside a turn gets an error that names the step and what the fake agent got, like `Step 1 is expect session/new, but the fake agent got initialize`. Every later request gets the same error. When the client closes, `fake-agent` prints the error to stderr and exits with code 1.
- **The rate-limit fixtures** use `-32003` with `data.resetsAt`, as both shipped adapters do when a plan runs out ([TDD 0001 › Pause queue](0001-token-use.md#pause-queue)). A script can use any code and data.
- **The script runner is a library function,** `tako_testkit::fake_agent::serve(script, transport)`, so `takod` unit tests can run it over an in-memory pipe (`Channel::duplex()`), with no process. `one_turn(transport, answer)` is the client side for tests: it sends `initialize`, `session/new`, and one prompt, answers every permission prompt with `answer`, and returns the updates, the permission requests, and the turn's result.
- **It runs through an agent profile,** like every agent ([ADR 0003](../adrs/0003-agents.md)). `FakeAgentProfile::write(home, program, script)` writes `agents/fake.yaml` with the path and SHA-256 of the `fake-agent` program. So the profile, checksum, and start path all get tested too. It uses the command form of [`start`](../adrs/0003-agents.md#start):

    ```yaml
    name: fake
    start:
        command: "/path/to/target/debug/fake-agent"
        args: ["/path/to/crates/testkit/fixtures/fake-agent/every-step.yaml"]
        sha256: "..."
    ```

- **Not built yet:** an agent reply sent out of order, and history sent on `session/load`. Add a step for each when a test needs it.

Zed does the same split: `StubAgentConnection` for its tests, and an `e2e` feature for tests with real agents.

#### End-to-end test

[integration/tests/e2e.rs](../../crates/integration/tests/e2e.rs) runs one whole session through the real `takod` program, as you run it (#91). It also checks that only the private copy of a development build gets terminals ([TDD 0016](0016-terminal.md#the-private-copy)). `TakodProgram` starts it with `TAKO_HOME` and `HOME` both set to a temp home, so it reads none of your files.

1. Write `settings.yaml` with an allow rule and a deny rule. Write the fake agent's profile.
2. Make a sample git repo with an allow rule in `.tako/permissions.yaml`.
3. Start `takod`, open a session on the repo, and trust the repo.
4. Start an arm on the fake agent. Its script asks three permission prompts, one for each rule, and checks each answer.
5. Check that the turn ends with `end_turn` and that no prompt reached you.
6. Stop the arm, then the session, then `takod`. Check that `takod` exits with code 0.

A broken rule fails it. A rule that no longer matches sends the prompt to you, so the turn never ends. A wrong answer makes the fake agent fail the turn.

- **Why `#[ignore]`.** Cargo gives a test the path only to programs in its own package. So the test finds `takod` next to `fake-agent` in the target folder. Only `make test-e2e` builds `takod` first. Without it, the test could run an old `takod`.
- **On failure,** the test prints `takod`'s log from the temp home.

#### Recorded `gh` and `glab`

`fake-cli` stands in for both CLIs. The test gives `takod` the path of a fake `gh` or `glab`, so `takod` runs it exactly as it runs the real one.

- **`FakeCli::new(program, "gh", &["read"])`** copies the fixtures you name to a temp folder. It adds a script there that sets `FAKE_CLI_FIXTURES` and starts `fake-cli`. `program()` gives the script's path.
- Each fixture holds the arguments it answers, and the standard output, error output, and exit code to send back. `headers` holds the status line and headers of `api --include`.
- An unknown command exits with code 99 and prints the arguments, so the test fails with a clear reason.
- **`calls()`** gives each call with its arguments, stdin, folder, and environment, so a test can check `--json` and `GH_PROMPT_DISABLED=1` ([ADR 0009](../adrs/0009-git-hosts.md)). The log keeps only the `GH_`, `GLAB_`, and `GIT_` variables, `NO_COLOR`, and `PATH`, and never a token.
- **`add()` and `remove()`** change the fixtures while a test runs, like a host that fails and then works. `with_changes()` also replaces text in them, like a branch name.
- `{{token}}` in a fixture becomes a sample token when the test runs.
- In every other test, `TestTakod` has no `gh` and no `glab`, so no test reaches the real ones.

```text
crates/testkit/fixtures/gh/
    checks.yaml                 args: [pr, checks, 12, --json, ...]
    comments.yaml
crates/testkit/fixtures/glab/
    checks.yaml                 args: [ci, get, --merge-request, 12, ...]
    comments.yaml
```

Both folders use the same names, so one test runs both drivers. `source` in each fixture says where it comes from. The data is sample data: no real user, and no token.

- **[`gh`](../../crates/testkit/fixtures/gh/README.md):** the shapes come from real runs on a public repo, and from its source.
- **[`glab`](../../crates/testkit/fixtures/glab/README.md):** the shapes come from its docs, its source, and the public GitLab API. No one has run `glab` for them yet.

When `make test-hosts` or `make test-hosts-write` shows that `gh` changed, edit the fixtures by hand.

#### Sample secrets

The repo is public. Redaction tests need text that looks like a token, but the repo must never hold one. Tests build sample tokens at run time from parts, like a prefix plus random characters, so no token-shaped string sits in a file `[AI INFERRED: secret scanners match token formats in committed files]`.

### UI tests in GPUI

`#[gpui::test]` gives a test a `TestAppContext` on GPUI's `TestPlatform`. Nothing draws to the screen, and no display is needed (GPUI `edf25d5c`, the pinned 0.3.0):

| Tool                                             | Use                                                                                |
| ------------------------------------------------ | ---------------------------------------------------------------------------------- |
| `add_window_view`, `add_empty_window`            | Open a view in a test window                                                       |
| `simulate_keystrokes("cmd-w")`, `simulate_input` | Keys and typing, through the real key bindings                                     |
| `simulate_click`, `debug_bounds(selector)`       | Click, and check where an element is laid out                                      |
| `dispatch_action`                                | Run an action directly                                                             |
| `run_until_parked()`, `advance_clock`            | Run every waiting task. Move a fake clock, so timers don't make the test slow      |
| `SEED`, `#[gpui::test(iterations = N)]`          | The test scheduler orders tasks from a seed. A failure prints its seed to rerun it |

- UI tests check state and layout, not pixels.
- No real I/O: the test scheduler waits on nothing outside the test. That's why UI tests use the fake `takod`.
- `VisualTestAppContext` and `HeadlessAppContext` can render real frames to an image. tako uses `HeadlessAppContext` for `make previews`, a visual check a person reads, not a test gate. See [TDD 0009](0009-theme.md#visual-check).

### The real Mac

Some things only a signed build, a real agent, or a real login shows. They never run in CI.

| What                                                         | How it runs                                        | Needs                                                                                |
| ------------------------------------------------------------ | -------------------------------------------------- | ------------------------------------------------------------------------------------ |
| The [release checks](../adrs/0008-release.md#release-checks) | By hand, from the signed `.dmg` in `/Applications` | A signed build. Agents signed in                                                     |
| Real Keychain                                                | `make test-mac`                                    | Your Mac. It writes and deletes a test item                                          |
| tako's sandbox                                               | `make test-mac`                                    | Your Mac, from a plain terminal, outside any other sandbox. Fake keys on a temp home |
| Real agents                                                  | `make test-agents`                                 | Two agents from different vendors, signed in. Spends tokens                          |
| The default loops                                            | `make test-loops LOOPS="debug urgent"`             | Claude Code, signed in. Spends tokens                                                |
| A bot on a real agent, in its sandbox                        | `make test-bots BOT_AGENT=codex`                   | That agent, signed in. Spends tokens                                                 |
| OpenCode's modes and deny rules                              | `make test-opencode`                               | `opencode` installed. No sign-in and no tokens                                       |
| Gemini CLI's modes and deny rules                            | `make test-gemini`                                 | `gemini` installed. No sign-in and no tokens                                         |
| Antigravity CLI's modes and deny rules                       | `make test-antigravity`                            | `agy` installed. No sign-in and no tokens                                            |
| GitHub Copilot CLI's modes and deny rules                    | `make test-copilot`                                | `copilot` installed. No sign-in and no tokens                                        |
| The texts tako gives agents                                  | `TEXTS_TURNS=5 make test-texts`                    | That agent, signed in. Spends tokens                                                 |
| Real `gh`, reading                                           | `make test-hosts`                                  | `gh` signed in                                                                       |
| Real `gh`, writing                                           | `make test-hosts-write`                            | `gh` signed in, with write access to tako's repo                                     |
| Real `gh`, `glab`, and `git-lfs`, through `takod`            | `make test-hosts-push`                             | `gh` and `glab` signed in, and `git-lfs`                                             |

- **`make test-mac`, `make test-agents`, `make test-loops`, `make test-bots`, `make test-opencode`, `make test-gemini`, `make test-antigravity`, `make test-copilot`, `make test-texts`, `make test-hosts`, `make test-hosts-write`, and `make test-hosts-push`** run tests marked `#[ignore = "reason"]` in `crates/integration/tests/`. `cargo test` skips them unless asked.
- **`make test-agents`, `make test-hosts`, and `make test-hosts-write` are also release checks** 7 and 8, so the owner runs them before each release.
- **Real agents** run the same scripts as the fake agent where they can: one arm, a permission prompt, stop, `tako attach` and its session ID ([ADR 0003](../adrs/0003-agents.md#consequences)), and the cache check from [TDD 0001](0001-token-use.md#checks). Every step runs on two agents from different vendors ([ADR 0003 › Build first](../adrs/0003-agents.md#build-first)).
- **The default loops** run one after the other on a small sample repo, with a real agent. The test presses Go and Continue for you, and prints each stage, the diff, and every handoff. `LOOP_AGENT`, `LOOP_MODEL`, and `LOOP_EFFORT` pick the agent. It answers the Coach, and writes a summary with mistakes at the research gate. It allows only commands that read files or run the sample's tests, and the pages of Node's docs. It refuses every other prompt, so an arm that edits with a command can't. Read what it prints: the test checks only that each loop ends.
- **A bot** makes one file in a sample repo, and then tries to copy it out of its folder. The test checks that the file is on the bot's branch, that the copy isn't there, and that the agent's own config didn't change. It prints the whole run, also if the agent ran in tako's sandbox or only in its own. `BOT_AGENT` and `BOT_MODEL` pick the agent.
- **OpenCode** runs through `takod` with a fake model on the same Mac, in a temp home. The model asks for the tools that the test names, and the test checks which ones ran, asked, or were refused in each mode.
- **The texts tako gives agents** have two tests. One asks questions that only the knowledge library can answer, with four versions of the [context text](0007-mcp.md)'s first line. It counts how often the agent searches, and how often it's right. The other gives one arm one task, and counts how often the arm hands over no decisions. `TEXTS_TURNS` is the most turns each test may take, 1 unless you set it. The results go to `target/real-texts/`, and a case that's there doesn't run again. `LOOP_AGENT`, `LOOP_MODEL`, and `LOOP_EFFORT` pick the agent.
- **Real `gh`** runs the GitHub driver on tako's own repo. `make test-hosts` only reads: the sign-in, pull requests, checks, comments, and issues. `make test-hosts-write` makes a branch, opens a pull request, changes its text, and adds comments. Then it closes the pull request and deletes the branch, also when the test fails. GitHub keeps the closed pull request. Its commit has `[skip ci]`, so CI doesn't run.
- **`make test-hosts-push`** runs `takod` with a fake agent and the real `gh`, `glab`, and `git-lfs`. On GitHub and on GitLab, it merges a pull request, sends a large file with Git LFS, and opens a pull request from a fork. `TESTS=gitlab` runs only the tests with that word in their name.
    - **Its own private repos.** Each test makes a new one, called `tako-test-<time>`, and prints its address. It never touches another repo.
    - **Cleaning up.** At the end, also when the test fails, it closes what it opened and deletes its repos. GitLab keeps a deleted repo for 30 days. When your `gh` sign-in lacks the `delete_repo` scope, the test archives the repo, and you delete it by hand. If you stop the test with Ctrl-C, nothing cleans up.
    - **The fork on GitHub** needs two owners. Set `TAKO_TEST_ORGANIZATION` to an organization of yours that allows forks of private repos. The test makes the repo there, and the fork in your account. On GitLab, both are in your account.
    - **Your git settings stay as they are.** The test pushes over HTTPS with its own settings file, and git asks `gh` or `glab` for the sign-in. The test never reads a token.
- **With the real hosts, on 2026-12-30:** the merge on GitHub and on GitLab passed, and so did the merge request from a fork on GitLab. Not run yet: Git LFS with a real server, and a pull request from a fork on GitHub. That one needs an organization that allows forks of private repos.

### CI

Six jobs in the workflow from #3, plus zizmor and `gate`. All follow [ADR 0011](../adrs/0011-ci-security.md): `contents: read` and no secrets. Speed, language servers, and previews are in `nightly.yml`: they run on `main` every night, and on any branch with `gh workflow run nightly.yml --ref <branch>`. The others are in `check.yml`: they run on `main` after a push, and on a PR with the `run-ci` label. `gate` also runs without the label, and fails. @andresousadotpt decided this on 2026-12-29 ([ADR 0011](../adrs/0011-ci-security.md#changes)).

| Job              | Runner         | Steps                                                                                                                                                                                                                       |
| ---------------- | -------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| macOS            | `macos-15`     | `make check` ([no code comments](../../crates/README.md#code-comments), format, clippy, `cargo test --workspace --locked --no-fail-fast`, `cargo deny check`, Markdown). Then the end-to-end test. Then the other-user test |
| Speed            | `macos-15`     | `make check-speed` on a release build                                                                                                                                                                                       |
| Language servers | `macos-15`     | Installs rust-analyzer and TypeScript 7, checks their versions, then `make test-language-servers`, `make test-git-lfs`, `make test-coding-exercise`, and `make test-mac-keys`                                               |
| Previews         | `macos-15`     | `make previews`, then uploads the pictures                                                                                                                                                                                  |
| Linux            | `ubuntu-24.04` | `cargo check --locked` on `takod`, the CLI, and the protocol crate (#97)                                                                                                                                                    |
| Site             | `ubuntu-24.04` | `make check-site`: the docs site's tests, then a build that fails on a broken link ([ADR 0023](../adrs/0023-docs-site.md))                                                                                                  |
| Gate             | `ubuntu-24.04` | Fails unless every job passed, or was rightly skipped for the kind of change                                                                                                                                                |

- **On `main`, one run works and one waits.** A newer push takes the place of the one that waits. So `changes` compares with the last commit whose checks passed, not with the push before. Else a push of docs could hide a change to the code that no run tested. `scripts/last-checked-commit.sh` finds that commit.
- **A change to only docs, designs, or the docs site skips the Mac job.** A job on Linux checks the Markdown and the comments instead. `scripts/has-code-changes.sh` decides. [ADR 0006](../adrs/0006-system.md) counts as code, because a test of `tako-redact` reads it. @andresousadotpt decided this on 2026-12-25.
- **`macos-15`, not `macos-latest`.** macOS 15 is the oldest macOS tako runs on ([ADR 0008](../adrs/0008-release.md)). `macos-latest` points at macOS 26 today and moves without a change in the repo. It's an arm64 M1 with 3 CPUs and 7 GB.
- **The end-to-end test** runs as its own step, `make test-e2e`, so its failure shows apart from the other tests. It runs only on macOS: the Linux job only checks the build until the Linux port starts ([Non-goals](#non-goals)). It needs no secret and no network, so it fits [ADR 0011](../adrs/0011-ci-security.md).
- **The sandbox of the coding exercise** ([TDD 0023](0023-practice.md#the-coding-exercise)) runs every night, as its own step in the language server job, `make test-coding-exercise`: `sandbox-exec` with fake keys on a temp home. The step still runs when a step before it fails. Most tests also check that the same thing works with no sandbox. One of them looks up a host on the internet. Another lets macOS start a download with no sandbox, so macOS can write in your own `~/Library/Caches`. Run them on your Mac before you merge a change to this sandbox.
- **The other-user test.** GitHub's macOS runners have passwordless sudo. The step runs the protocol client as `nobody` with `sudo -u nobody` and checks that the connection fails (#4). The `0700` folder refuses it before the peer check can, so a unit test covers the peer check itself. It's an ignored test that only this step runs.
- **The speed job** runs at night, apart from the macOS job, so a slow runner never stops a merge. It runs `make check-speed MEASURE_START=--measure-start-window`: `scripts/check-speed.sh` on a `--release --locked` build. It first checks the median of 10 redactions of a 16 KB tool call output against < 2 ms. Next, it checks the median of 10 [searches](0013-command-palette.md#checks): 1,000 palette rows against < 2 ms, and 256,000 file paths against < 30 ms. It also checks the median of 10 compares of a 10,000-line file against < 20 ms, and of 10 [lists of 10,000 notes](0025-notes.md#checks) against < 50 ms. Then it starts `takod` on a temp home, opens one session, and checks the median of 10 starts against < 600 ms, after one warm-up run. Next, it [types 500 keys](0012-editor.md#speed) in each of four sample files in a real window, and checks the median against < 30 ms. Then it opens the app as usual, and checks memory against < 200 MB and the median of 10 `tako <folder>` runs against < 100 ms. A miss fails the PR, with no retry. Key to screen with a real keyboard, and scrolling, stay release checks.
- **The language server tests** run the real rust-analyzer and TypeScript 7 (#245). `make install-language-servers` installs them:
    - rust-analyzer and Rust's library source, `rust-src`, are `rustup` components of the version in `rust-toolchain.toml`. Without `rust-src`, rust-analyzer doesn't know types like `Duration`, and tests fail.
    - TypeScript has its exact version and checksums in `crates/integration/language-servers/`. Dependabot updates it.
    - `make check-language-servers` runs before the tests. It fails when a server is missing, comes from another folder, or has another version. So the job never passes without them.
    - The job puts the toolchain's own folder on the `PATH`. The `rust-analyzer` that `rustup` puts there works only in a folder whose toolchain has the component, and the sample projects are in a temp folder.
    - On your Mac, `make test-language-servers` uses the two servers on your `PATH`. `make test-mac` runs the same tests after the Keychain and sandbox tests.
- **The editor's keys with a real language server** (#246). `make test-language-servers` also opens the app's window on a real `takod`, with no display. It presses the keys and clicks: uses, a definition, the problems, the symbols, folding, and completion with the keys, the mouse, and scrolling. Each runs in a Rust and a TypeScript project.
- **The Git LFS test** (#246) clicks **Push and open** in the app, and the real `git-lfs` sends a file to a folder. For a `file://` address, `git-lfs` needs no server. It uses the `git-lfs` of the `macos-15` image, so its version isn't pinned. It runs in the same job, with `make test-git-lfs`.
- **The key test** sends real macOS events to a view of GPUI: tako's keys, a click, scrolling, and text from an input method. It needs a window, but never shows it, and ends at once if anything tries to. It runs in the same job, with `make test-mac-keys`. The view isn't tako's own, so a UI test checks that tako runs the right action for each of these keys.
- **The previews job** draws every preview and keeps the pictures with the run for 14 days, as the artifact `previews`. Anyone signed in to GitHub can download them: `gh run download <run ID> --name previews`. A picture that can't be drawn fails the job. One that looks different doesn't: a person looks at them ([TDD 0009](0009-theme.md#visual-check)). A PR's own code draws them, so they don't prove how the app looks. Never upload pictures from your own Mac.
- **A real window in CI.** The `macos-15` image logs its user in to a desktop at boot (`configure-autologin.sh`), so the runner has a display. GPUI also needs Metal in the runner's VM, and the first CI run (#106) drew a real window there. CI times a real window with `--measure-start-window`. On your Mac, `make check-speed` uses `--measure-start`: a hidden window, laid out but not drawn, so 11 windows don't flash on your screen.
- **A margin for the runner.** The runner is a 3-CPU M1 in a VM, slower than most Macs. Its first run took a median of 426 ms to a real window, and an Apple Silicon Mac took 227 to 278 ms (#11). So CI checks start against < 600 ms with `START_LIMIT_MS=600`. That still catches a 500 ms slowdown. A slow runner can still miss it: on 2026-12-23, the same code took 480.5, 498, and 645 ms (#191). So the script measures 10 starts again after a miss, and only a second miss fails. @andresousadotpt decided that on 2026-12-23. The < 300 ms target stays, and the owner checks it on a real Mac before each release. Typing and file search have the same kind of margin. In five runs on 2026-12-22, typing took 17.4 to 19.5 ms and the search of 256,000 file paths took 12.5 to 18.4 ms. So CI checks both against < 30 ms, with `TYPING_LIMIT_MS=30` and `FILE_PATHS_LIMIT_MS=30`. On a real Mac, both stay at < 16 ms.
- **Memory** counts the app and `takod` together, with one idle session and no dictation model loaded. It's the sum of each process's `phys_footprint` from `footprint`, after 5 seconds idle: the number Activity Monitor shows, as in [ADR 0001](../adrs/0001-app-shell.md).
- **No debug info in CI.** The macOS job sets `CARGO_PROFILE_DEV_DEBUG=0`. With debug info, the build fills the runner's disk.
- **Less debug info on your Mac.** `[profile.dev]` in the root `Cargo.toml` keeps only file names and line numbers, so a panic still says where it happened. A debugger shows no variables. For those, build with `CARGO_PROFILE_DEV_DEBUG=2`. It saves about 15%: on 2026-12-31, a new build of every test took 36.5 GB in place of 43 GB. @andresousadotpt decided that on 2026-12-31. Most of the rest is the test programs of `tako-integration`: each holds all of `takod`, about 220 MB.
- **Caches.** The macOS job and the speed job each have their own. They may cache `target/`, without tako's own crates: each run builds them again anyway, and with them the cache no longer fits on the Mac runner. The sign job restores none ([ADR 0011](../adrs/0011-ci-security.md#release-job), rule 16).
- **Two jobs only restore a cache.** The language server and previews jobs restore the macOS job's, so their paths, key, and `CARGO_*` settings must stay the same as its own. `cache-mode: read` stops them from saving one. So a bad program in them can't reach another job through a cache.

### Errors

| What fails                                          | What you see                                                                    |
| --------------------------------------------------- | ------------------------------------------------------------------------------- |
| A socket test waits more than 10 seconds            | It fails with the last message each side sent                                   |
| `takod` stops at start in the end-to-end test       | The test fails with the exit code and `takod`'s log                             |
| The fake agent gets a message its script lacks      | The test fails with the script step and the message                             |
| `fake-cli` gets a command with no fixture           | Exit 99, and the test shows the arguments                                       |
| The temp socket path is longer than 104 bytes       | The test fails before `takod` starts, with the path and its length              |
| A GPUI test fails                                   | GPUI prints the seed. `SEED=N cargo test name` runs it again                    |
| A speed target is missed                            | The step fails with all 10 times, the median, and the target                    |
| A language server is missing or has another version | The step before the tests fails, with the program it found and the one it wants |

## Options

| Option                                          | Verdict                                                                                                        |
| ----------------------------------------------- | -------------------------------------------------------------------------------------------------------------- |
| **`tako-testkit` plus `tako-integration`**      | **Chosen.** No dependency loop, and the socket tests get the fake programs from Cargo                          |
| One test crate that every crate depends on      | No: it needs `takod` for the socket tests and `takod` needs it for unit tests. A loop through dev-dependencies |
| Fakes inside each crate, behind a feature       | No: the fakes spread out, and shipped crates carry test code                                                   |
| **Fake agent as a program with a script**       | **Chosen.** Tests the real start path: profile, checksum, process, stop                                        |
| Fake agent only in memory, like Zed's stub      | Only for unit tests. Misses the process and the profile                                                        |
| Real agents in CI                               | No: needs your login and tokens in CI, which ADR 0011 forbids                                                  |
| **Recorded `gh` and `glab` through `fake-cli`** | **Chosen.** `takod` runs it like the real CLI, so paths, arguments, and environment get tested                 |
| A trait with in-memory replies for the CLIs     | No: skips the part that breaks, the call to the real program                                                   |
| Live `gh` and `glab` in CI                      | No: needs a login and the network, and hits rate limits                                                        |
| **tako's own `MemorySecretStore`**              | **Chosen.** One per `takod`, so tests run in parallel                                                          |
| `keyring-core`'s `mock` store                   | No: it sits behind the default store, one per process                                                          |
| The real Keychain in CI                         | No: a runner's Keychain isn't a user's, and no access prompt can be answered                                   |
| **`TestAppContext` for UI tests**               | **Chosen.** No display, fast, and the same seed gives the same order                                           |
| Screenshot tests with `VisualTestAppContext`    | Later. Needs the real macOS platform and Metal, and images to keep up to date                                  |
| **`macos-15` runner**                           | **Chosen.** tako's oldest macOS. Doesn't move on its own                                                       |
| `macos-latest`                                  | No: moves to a new macOS without a change in the repo                                                          |
| Self-hosted Mac                                 | No: [ADR 0011](../adrs/0011-ci-security.md) allows GitHub-hosted runners only                                  |
| **`cargo test`**                                | **Chosen.** Already in `make check` (#2). Nothing to install                                                   |
| `cargo-nextest`                                 | Later, if tests start to share state in one process. It runs each test in its own process                      |

## Checks

- **Speed:** unit and UI tests need no process and no real clock. Socket tests start `takod` in the test process, not as a program. Only the end-to-end test starts the program. The speed step builds once in release and runs last.
- **Security and privacy:** CI tests need no secret and no login. No test touches your real `~/.tako`, cache, Keychain, or CLI logins. Fixtures hold sample data only, and sample tokens are built at run time. Real-agent tests run only on the owner's Mac.
- **Tests:** the fakes get tests of their own: a fake agent script that doesn't match fails, `fake-cli` with no fixture exits 99, and `TempHome` cleans up after itself.

## Plan

Each step ships on its own and leaves tako working.

1. **Unit tests and golden files.** `tako-testkit` with `TempHome`. Golden files for the M1 messages. `make check` runs `cargo test --workspace --locked` (#2).
2. **Socket tests.** `takod` as a library. `tako-integration` with the #4 tests, and the other-user step in CI (#3, #4).
3. **CLI tests.** `tako <folder>` and `--version` against `takod` on a temp home (#6).
4. **Secrets.** `SecretStore`, `MemorySecretStore`, redaction table tests, and `make test-mac` for the real Keychain (#9).
5. **UI tests.** The app's client trait, `FakeTakod`, and the #5 tests.
6. **Speed step.** The #11 checks as the last step of the macOS job. The macOS runner can open a window, so CI times a real one with `--measure-start-window`.
7. **Fake agent.** `fake-agent`, its scripts, and `make test-agents` (M2).
8. **Recorded git hosts.** `fake-cli`, the fixtures, `make test-hosts`, and `make test-hosts-write` (M3). Fixtures hold no personal data. All built for GitHub (#38), on tako's own repo. `make test-hosts-push` (#39) covers both hosts, with new private repos.
9. **End-to-end test.** `TakodProgram`, one whole session on the fake agent, and `make test-e2e` as its own step in the macOS job (#91).
10. **Language servers and previews in CI.** A job for each (#245).

## Sources

Read on 2026-12-18 and 2026-12-19.

- GPUI at commit `edf25d5c` (0.3.0): `crates/gpui/src/app/test_context.rs`, `visual_test_context.rs`, `headless_app_context.rs`, `executor.rs`, and the `#[gpui::test]` docs in `crates/gpui_macros/src/gpui_macros.rs`: https://github.com/zed-industries/gpui
- Zed's stub agent for tests, `StubAgentConnection`: https://github.com/zed-industries/zed/blob/main/crates/acp_thread/src/connection.rs
- Zed's `e2e` feature for real agents: https://github.com/zed-industries/zed/blob/main/crates/agent_servers/Cargo.toml
- `agent-client-protocol` 5.9.0, agent and client roles: https://docs.rs/agent-client-protocol/latest/agent_client_protocol/
- `keyring-core` 1.1.0, `mock` and `sample` stores: https://docs.rs/keyring-core/latest/keyring_core/
- `CARGO_BIN_EXE_<name>`, set only for integration tests and benchmarks: https://doc.rust-lang.org/cargo/reference/environment-variables.html
- GitHub-hosted runners, labels, sizes, and passwordless sudo: https://docs.github.com/en/actions/reference/runners/github-hosted-runners
- `sun_path` is 104 bytes: `sys/un.h` in the macOS 26.5.1 SDK
- The `macos-15` arm64 image runs `configure-autologin.sh`, which turns on automatic login to the desktop: https://github.com/actions/runner-images/blob/main/images/macos/scripts/build/configure-autologin.sh and `images/macos/templates/macOS-15.arm64.anka.pkr.hcl`
- `footprint` and `phys_footprint`: `footprint --help` on macOS 26.5.1
