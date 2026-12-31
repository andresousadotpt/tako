# 0005 Run arms over ACP: agent profiles, the ACP client, and sessions

**Status:** Accepted · 2026-12-19

## Context

`takod` must start any agent from its [agent profile](../adrs/0003-agents.md#agent-profiles), run arms on it over ACP, and run a [session](../product/sessions.md) across several folders, with each arm in a worktree. This TDD plans that build. It's the plan for issue #78.

It covers what these issues build or call:

| Issue | What it needs from this TDD                                                                         |
| ----- | --------------------------------------------------------------------------------------------------- |
| #21   | Profile loading, both `start` forms, the adapter fetch and checksum, and which agents are installed |
| #22   | The ACP client: `initialize`, the agent session calls, streaming to the app, and permission prompts |
| #23   | Sessions in several folders, a worktree per arm, parallel arms, and stop                            |
| #24   | `tako attach`: the lock, the command, and how the arm comes back to tako                            |
| #26   | Setting the permission mode on every agent session, and the header switch                           |
| #50   | Where the rate-limit pause and queue hook in. [TDD 0001](0001-token-use.md) owns the usage meter    |
| #90   | The tests run on the [fake agent](0004-tests.md#fake-agent)                                         |

It follows these docs:

| Doc                                                   | What it decides for this build                                                                                     |
| ----------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| [ADR 0002](../adrs/0002-process-model.md)             | `takod` runs arms. Each arm has its own process group. Stop: ask, SIGINT, SIGTERM, SIGKILL                         |
| [ADR 0003](../adrs/0003-agents.md)                    | ACP with `agent-client-protocol`, the profile schema, pinned adapters, attach, the PTY fallback, rate-limit pauses |
| [ADR 0004](../adrs/0004-code-views.md)                | The `git` CLI for worktrees and branches. When tako removes a worktree                                             |
| [ADR 0010](../adrs/0010-agent-context.md)             | The `systemPrompt` append on `session/new`, `session/load`, and `session/resume`                                   |
| [ADR 0012](../adrs/0012-mcp-servers.md)               | The MCP server list goes in `session/new`, `session/load`, and `session/resume`                                    |
| [ADR 0013](../adrs/0013-permission-modes.md)          | Five modes, always set at the start. A mode the agent doesn't offer is grayed out                                  |
| [ADR 0014](../adrs/0014-trust-sandbox.md)             | Repo trust, and bots in tako's sandbox. Bots get no ACP `fs` or `terminal`                                         |
| [ADR 0019](../adrs/0019-shipped-agents.md)            | The shipped profiles and their `start` and `attach` values                                                         |
| [ADR 0020](../adrs/0020-profile-delivery.md)          | `isolate`, `deny`, and `sandbox` reach the agent through `meta`, `args`, `env`, or a file                          |
| [TDD 0001](0001-token-use.md)                         | The usage meter, the rate-limit error shapes, and `arm.usage` and `arm.paused`                                     |
| [TDD 0002](0002-takod.md)                             | Method names, error codes, the binary channel, the drain before a restart                                          |
| [TDD 0003](0003-storage.md)                           | `~/.tako` layout, repo IDs, the YAML loader, atomic writes                                                         |
| [TDD 0004](0004-tests.md)                             | Test levels and the fake agent                                                                                     |
| [Spike results](../adrs/0003-agents.md#spike-results) | What both shipped adapters really do: config options, modes, `_meta`, attach, usage, and rate-limit errors         |

Facts this design starts from, checked on 2026-12-19:

- **Stable and unstable ACP.** In `agent-client-protocol` 5.9.0, with schema crate 1.25.0:

    | ACP part                                                                                         | Stable | Feature that turns it on        |
    | ------------------------------------------------------------------------------------------------ | ------ | ------------------------------- |
    | `initialize`, `session/new`, `session/prompt`, `session/request_permission`                      | Yes    |                                 |
    | `session/load`, `session/resume`, `session/close`, `session/cancel`                              | Yes    |                                 |
    | `session/set_config_option`, `configOptions` on the `session/new` result, `config_option_update` | Yes    |                                 |
    | `session/set_mode`                                                                               | Yes    |                                 |
    | `usage_update`: `used`, `size`, and `cost`                                                       | Yes    |                                 |
    | `systemPrompt`, `additionalDirectories`                                                          | Yes    |                                 |
    | The `notice` update, and the client's `session.notices` capability                               | Yes    |                                 |
    | `session/options`, and `configOptions` on `session/new`, `session/load`, `session/resume`        | No     | `unstable_session_options`      |
    | `quota/status`, `quota/status_update`, the `-32003` error type and its `data`                    | No     | `unstable_quota`                |
    | `usage` on the `session/prompt` result                                                           | No     | `unstable_end_turn_token_usage` |

- **What `unstable_end_turn_token_usage` adds.** In the schema crate, it adds `usage` to the `session/prompt` result, and to an `idle` state in a `subagent_update`. Its `Usage` type holds `totalTokens`, `inputTokens`, and `outputTokens`, and optional `thoughtTokens`, `cachedReadTokens`, and `cachedWriteTokens`. A `usage` that doesn't parse reads as none, so it can't fail a turn. In `agent-client-protocol`, the feature only turns on the same schema feature. It pulls in no other feature and no other crate.

- **The `-32003` error without `unstable_quota`.** The crate turns the code into `ErrorCode::Other(-32003)` and keeps `data` as raw JSON. So tako reads both with no unstable feature.
- **Config options without the unstable feature.** The `session/new` result carries the agent's `configOptions` and their current values. `session/set_config_option` answers with the full list. The agent sends `config_option_update` when it changes an option itself.
- **`session/set_mode` is on its way out.** The ACP site says the mode methods "will be removed in a future version of the protocol". Config options replace them.
- **The crate turns on one unstable schema feature itself:** `unstable_proxy_chains`. tako doesn't use proxy chains.
- **History.** `session/load` replays the whole history as `session/update` notifications. `session/resume` doesn't. Each needs its own capability. `session/close` cancels the agent session's work and frees it.
- **Cancel.** After `session/cancel`, the client must answer every open permission request with `cancelled`. The agent ends the turn with the stop reason `cancelled`.
- **Adapters aren't pinned by one checksum.** Both shipped adapters have npm dependencies, and neither ships a lockfile. `codex-acp` 2.16.1 asks for ranges, like `@openai/codex` `^0.178.0`. So the tarball's SHA-256 pins the adapter's own files, not what it runs. Neither package has an install script. Each pulls in its agent as a per-platform npm package.
- **Process spawn in the crate.** The crate's `AcpAgent` (`process` feature) spawns an agent and stops it with stdin close, then SIGTERM, then SIGKILL to the process group. It has no SIGINT step and no working folder setting.

## Goals

- One arm runs on each shipped profile, streams in the app, and its permission prompts show and get answered (#22).
- A profile in `~/.tako/agents/` runs with no tako update (#21).
- A changed file in an installed adapter fails the check, and the agent doesn't start. The error names the file (#21).
- One session runs arms on both shipped agents at once, in two repos. Each arm edits only its own worktree (#23).
- Stopping one arm ends its agent session within 6 seconds and leaves the others running (#23).
- Every agent session gets the session's permission mode before its first prompt (#26).
- A rate limit pauses only that agent's arms. They go on by themselves, at the reset time or after a backoff (#22, #50).
- `tako attach` opens the arm in its agent's CLI with the same agent session ID. tako sends no prompt to it until the CLI exits (#24).
- `session.open` stays inside the 100 ms [speed budget](../adrs/README.md#speed-budget): no worktree or agent starts until the first arm does.

## Non-goals

- **Bots.** Bots reuse the arm runner, but tako's sandbox, `sandbox-exec`, and bot modes come with #29 and the sandbox TDD (#79). The runner has one place to wrap the command.
- **Rules.** Answering prompts from allow, ask, and deny rules is #27. This TDD gives it one hook. Until then, every prompt goes to you.
- **MCP servers and tako's system prompt.** [TDD 0007](0007-mcp.md) plans both. #25 sends tako's MCP server and the `systemPrompt`. #30 adds your MCP servers.
- **Loops, the planner, and handoffs.** [TDD 0001](0001-token-use.md) and the loops work (M4) start arms through this TDD's runner.
- **ACP `fs` and `terminal` for sessions.** tako doesn't offer them, for sessions or bots. Agents use their own file and shell tools, so arms and bots act the same way.
- **A login of tako's own.** tako never sees a password or a token ([ADR 0003](../adrs/0003-agents.md#consequences)). **Sign in** runs the agent's own command in a terminal. See [Not signed in](#not-signed-in).
- **Arms that survive a `takod` crash.** As in [TDD 0002](0002-takod.md#non-goals). After a restart, tako loads each arm's agent session again when you use the arm.
- **Node inside tako's app.** tako uses the Node on your Mac, or fetches [its own](#node).

## Design

```
  app, tako CLI
       │ JSON-RPC (TDD 0002)
       ▼
  ┌──────────────────────────── takod ─────────────────────────────┐
  │ profiles ── adapters ── agent env                              │
  │     │                                                          │
  │     ▼                                                          │
  │ sessions ── worktrees ── session files                         │
  │     │                                                          │
  │     ▼                                                          │
  │ arm runner ──► ACP client ──► agent process (one per arm)      │
  │   │   ▲            │                                           │
  │   │   │            ├──► permission gate ──► app, notifier      │
  │   │   │            ├──► usage meter (TDD 0001)                 │
  │   │   └── pause queue ◄── rate-limit errors                    │
  │   └──► attach lock                                             │
  └────────────────────────────────────────────────────────────────┘
```

### Parts

| Part            | Module in `takod`   | Job                                                                                                    |
| --------------- | ------------------- | ------------------------------------------------------------------------------------------------------ |
| Profiles        | `agents::profile`   | Parse profiles, merge shipped ones with yours, report errors with line and column                      |
| Agent env       | `agents::env`       | Read your login shell's `PATH`, so `takod` finds `node`, `npm`, and agent commands                     |
| Your own agent  | `agents::own_agent` | Pick your agent or tako's copy, and what a fetch must bring                                            |
| Adapters        | `agents::adapter`   | Fetch an npm adapter, check its SHA-256, install it from a lockfile, and check its files at each start |
| Start plan      | `agents::start`     | Turn a profile and an arm into a command, args, env, folder, and `_meta`                               |
| ACP client      | `acp::client`       | One ACP connection per agent process: `initialize`, the agent session calls, updates, and requests     |
| Permission gate | `acp::permission`   | Decide each permission request: allow, reject, or ask you. Keep open requests until answered           |
| Modes           | `acp::mode`         | Map tako's five modes to the agent's config option, set it, and watch for changes                      |
| Arm runner      | `arms::runner`      | One arm's life: start, prompt, cancel, stop, pause, attach, and restore                                |
| Pause queue     | `arms::pause`       | Per agent: paused or not, until when, and the prompts that wait                                        |
| Sessions        | `sessions`          | Folders, repos, worktrees, arms, the session mode, and the session file. Extends today's module        |
| Worktrees       | `worktrees`         | Create, list, and remove worktrees and branches with the `git` CLI                                     |
| PTY arms        | `arms::pty`         | Run an agent with no ACP in a PTY, through the terminal code from #81                                  |

### Agent profiles

`takod` loads profiles from two places. A file in `~/.tako/agents/<name>.yaml` wins over a shipped profile with the same `name`. Shipped profiles live in `tako.app`, read only ([TDD 0003](0003-storage.md#tako)). The watcher reloads a changed profile. An arm that already runs keeps the profile it started with.

The schema is [ADR 0003's](../adrs/0003-agents.md#agent-profiles). This TDD added three parts to it, and ADR 0003 now holds them too.

**1. Two `start` forms.** The npm form names an adapter that tako fetches, checks, and installs. The command form runs a program: an agent with ACP built in, your own build, or the fake agent.

```yaml
start:
    adapter: "@agentclientprotocol/claude-agent-acp"
    version: 0.118.1
    sha256: a10882f537929c6dd27214d4a6791ef3c5a7b663c3f4e1ac8c072780c44332f9
    agent_version:
        package: "@anthropic-ai/claude-agent-sdk"
        pointer: /claudeCodeVersion
    own_program:
        {
            command: claude,
            env: CLAUDE_CODE_EXECUTABLE,
            oldest_version: 2.1.327,
        }
    megabytes: { alone: 56, with_agent: 381 }
---
start:
    command: gemini
    args: ["--acp"]
    version: 0.74.1
---
start:
    command: "/path/to/target/debug/fake-agent"
    args: ["/path/to/every-step.yaml"]
    sha256: "..."
```

| Field           | Form    | What it holds                                                                                                                                              |
| --------------- | ------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `adapter`       | npm     | The npm package                                                                                                                                            |
| `version`       | both    | npm: the exact version to install. Command: the version tako tested. tako warns when the installed one differs                                             |
| `sha256`        | both    | npm: the tarball's checksum, required. Command: the program file's checksum, optional. With it, tako checks the file at each start                         |
| `agent_version` | npm     | Where the installed files hold the agent's own version: an npm `package`, and a JSON `pointer` into its `package.json`. Optional                           |
| `own_program`   | npm     | Your own agent, which the adapter can run: the `command` to look for, the `env` variable that hands it over, and the `oldest_version` that works. Optional |
| `megabytes`     | npm     | How much a fetch puts on the disk, for the progress: the adapter `alone`, and `with_agent`. Optional                                                       |
| `lock`          | npm     | A `package-lock.json` that pins every dependency. Shipped profiles ship one next to the profile. Optional for yours                                        |
| `command`       | command | A program name, found on `PATH`, or an absolute path                                                                                                       |
| `args`          | command | Its arguments                                                                                                                                              |
| `pty`           | command | `true` for an agent with no ACP. See [PTY arms](#pty-arms)                                                                                                 |

The fake agent's test profile uses the command form with `sha256`, so the same check runs in tests.

**2. `modes`.** How tako's five modes map to the agent's own. ADR 0013 holds the values per agent, but tako's code never names an agent, so they must live in the profile:

```yaml
modes:
    option: mode
    read_only: { value: plan }
    ask: { value: default }
    accept_edits: { value: acceptEdits }
    auto_review: { value: auto }
    full_access: { value: bypassPermissions }
---
modes:
    option: mode
    read_only: { value: read-only, refuse_all: true }
    ask: { value: read-only }
    accept_edits: { value: workspace-write }
    auto_review: { value: agent }
    full_access: { value: agent-full-access }
```

`option` is the config option's ID. A mode with no row is grayed out. `refuse_all` makes tako refuse every permission request in that mode, and `allow_edits` makes tako allow edits in the arm's folder ([ADR 0013](../adrs/0013-permission-modes.md#modes)).

**3. `version_args`.** For the command form: the arguments that print the version. The default is `["--version"]`.

**Errors.** A profile that doesn't parse is skipped, and Settings shows its error with line and column. [`tako check`](0003-storage.md#tako-check) prints the same text. Two of your files with the same `name`: tako uses neither and says why.

### Agent env

`takod` starts from launchd, with a short `PATH` that holds no Homebrew or npm folder `[AI INFERRED]`. So at start, `takod` asks your login shell for its `PATH`, and uses that for every agent. It runs `$SHELL -l -i -c` with a 10-second limit, so the shell reads the same files as in your terminal. `-i` matters: zsh reads `~/.zshrc` only with it, and asdf and nvm set their folders there. [VS Code](https://github.com/microsoft/vscode/blob/main/src/vs/platform/shell/node/shellEnv.ts) does the same. If that gives no `PATH`, `takod` asks once more without `-i`. If both fail, `takod` uses launchd's `PATH` plus `/opt/homebrew/bin`, `/usr/local/bin`, and `~/.local/bin`. **Refresh** on Settings › Agents runs it again.

- **A slow shell doesn't hold up the rest.** Other work waits at most 3 seconds for it. After that, it uses the `PATH` for a failed read until your shell answers.
- **When a program is missing, `takod` reads the `PATH` again,** and looks once more. That counts for an agent, its `attach` command, and a [language server](0012-editor.md#language-servers). After a read that worked, it waits 10 seconds before the next one, since opening a file can ask for it too. A read that started before the question counts only if it worked. The start of an arm waits at most 5 seconds for the new `PATH`.
- **When your shell gives no `PATH`,** the reason says so: "tako can't find Gemini CLI: it couldn't read your shell's PATH" ([screen 217](../../design/previews/editor/217-language-server-last-texts.png)).
- **When the `PATH` changes,** `agent.changed` brings the new state of each agent.
- **MCP servers and git don't read it again.** They use the `PATH` that `takod` has at that moment.

@andresousadotpt decided on 2026-12-26 on the 10 seconds, the second read, and the text ([#181](https://github.com/andresousadotpt/tako/issues/181)).

`agent.list` returns each profile with its state. The shipped ones come first, in the order of `SHIPPED`, which starts with Claude Code. The rest follow from A to Z.

| State           | When                                                                                  |
| --------------- | ------------------------------------------------------------------------------------- |
| `ready`         | It can start now                                                                      |
| `not_installed` | The command isn't on `PATH`. npm form: you don't have the agent, and tako has no copy |
| `too_old`       | npm form: your agent is older than `oldest_version`. `reason` names both versions     |
| `needs_fetch`   | npm form: the adapter or Node isn't installed yet                                     |
| `fetching`      | The fetch runs. Progress comes in `agent.fetching`                                    |
| `broken`        | A checksum failed, or the profile has an error. `reason` says which                   |

For the command form, `agent.list` also runs the command with `version_args` and returns what it printed, with a 2-second limit. It asks your own agent the same way.

A new arm can start on an agent that is `ready`, `needs_fetch`, or `fetching`.

Each agent also has these fields:

| Field           | What it holds                                                                   |
| --------------- | ------------------------------------------------------------------------------- |
| `copy`          | `yours`, `takos`, or `null` when nothing can run                                |
| `update`        | The newer version in the registry, for an agent from **More agents**, or `null` |
| `is_signed_out` | The agent said that you're signed out. See [Not signed in](#not-signed-in)      |
| `can_sign_in`   | Its profile has `sign_in`                                                       |
| `copy_bytes`    | The size of tako's copy, or `null` when it can't have one                       |

### Your own agent

With `own_program` in its profile, tako looks for your agent on the `PATH` before each start ([ADR 0025](../adrs/0025-getting-agents.md)):

| Your agent                      | What tako runs                                         | What it fetches with your first message |
| ------------------------------- | ------------------------------------------------------ | --------------------------------------- |
| Works                           | Yours. The profile's `env` variable holds its path     | The adapter alone                       |
| Prints no version tako can read | Yours                                                  | The adapter alone                       |
| Too old, or not there           | tako's copy, when it has one. If not, no arm can start | Nothing. **Install** fetches both       |

tako's copy never wins over an agent of yours that works.

### Agents you install

**Add agent** in Settings opens the [list of agents](../../design/previews/repos-and-settings/257-add-agent.png) ([ADR 0025](../adrs/0025-getting-agents.md)). `agent.catalog` returns it.

- **Tested with tako** holds the agents with a shipped profile. **More agents** holds the rest of the ACP registry.
- **`takod` reads the registry when the list opens,** and on the New session page when no agent can start. It keeps the last copy in the cache, for when you're offline.
- **The sizes** come after the list, in `agent.catalog_changed`. `takod` asks each server for the size of a download and keeps the answer for that version. An npm agent shows no size, because npm gives only the size of the top package.

The registry is data from the network, so `takod` checks each entry before it shows it. It leaves out an entry with an unsafe name, a version that isn't exact, a URL that isn't `https`, or a program outside its own folder. It also leaves out an entry that sets a variable such as `PATH`, `NODE_OPTIONS`, `DYLD_*`, `GIT_*`, or `TAKO_*`.

**Install** depends on how the agent comes:

| It comes as                             | What tako checks                                                                                                                                                  |
| --------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A program or an archive, with a SHA-256 | The SHA-256, before it unpacks. Then that no link leads out of the folder, and that the program is there                                                          |
| An npm package                          | npm first makes only a lockfile. Every package in it must come from npm's registry, with a SHA-512. Then `npm ci --ignore-scripts` installs exactly that lockfile |
| Anything else, like `uvx`               | Nothing. tako doesn't install it, and the card links to the agent's page                                                                                          |

- **Where it goes:** `~/.tako/installed-agents/<name>@<version>/`, with a manifest, as for an [adapter](#adapters). `<name>.json` next to it records what the registry said, so a later change there never changes how an installed agent starts.
- **What it runs:** an agent from **More agents** runs only tako's copy, never a program with the same name on your `PATH`. A profile file of yours with that name wins.
- **It's never the first choice.** A new arm picks an agent from **More agents** only when you choose it, or when there's no other.
- **Update** shows only when the registry has a higher version. tako deletes the old version when no arm uses the agent.
- **Remove** asks first and says how many arms stop. It deletes tako's copy, not your sign-in.
- **Cancel** stops the download and deletes what came.

### Node

An npm adapter needs Node 22 or newer. When your `PATH` has none, `takod` fetches Node 26.15.1 from nodejs.org, 31 MB, into `~/.tako/node/`, before the adapter. It checks the SHA-256 that tako pins, and the manifest before each start. Your arms don't get this Node on their `PATH`.

### Adapters

An npm adapter installs once per version, into `~/.tako/adapters/` ([TDD 0003](0003-storage.md#tako)). `<package>@<version>-alone/` holds the adapter alone, and `<package>@<version>/` holds it with the agent. It lives in `~/.tako`, not in the cache, so deleting the cache never breaks an agent while you're offline.

Two things pin it: the profile's lockfile pins every dependency, and a hash of every installed file catches a change after the install. The tarball's SHA-256 alone pins only the adapter's own files.

1. **Fetch** the tarball from the npm registry: `https://registry.npmjs.org/<package>/-/<name>-<version>.tgz`.
2. **Check** its SHA-256 against `start.sha256`. On a mismatch, delete it and stop. `reason` says that the download isn't what its maker published.
3. **Install** in a temp folder next to the target: a `package.json` that names the adapter at its exact version, the profile's `lock` file, then `npm ci --ignore-scripts --omit=dev --no-audit --no-fund`. For the adapter alone, `--omit=optional` leaves the agent's program out. npm checks every package against the lockfile's `integrity` hashes. With no `lock`, tako runs `npm install` once and keeps the lockfile it made, so later installs match it.
4. **Record** a manifest: the `blake3` hash of every file in the folder, in `.tako-manifest.json`.
5. **Rename** the temp folder to the target. A crash leaves a temp folder, which the next start removes.

At each agent start, `takod` hashes the installed files again and compares them with the manifest. Any change, extra file, or missing file stops the start with `broken`, and the reason names the first file that differs. **Try again** in Settings deletes the folder and fetches it again.

The fetch starts with your first message to that agent, or from `agent.fetch`. It never starts on its own at login.

**The arm waits for the fetch.** `arm.start` answers at once. The arm gets its place and saves your message, then waits with `waits_for_fetch`, so the session shows as working. Every 500 ms, `agent.fetching` says how many bytes are on the disk. The app shows the bar of [screen 258](../../design/previews/repos-and-settings/258-getting-an-agent.png).

- **Several arms** on one agent wait for the same fetch.
- **Stop** ends an arm that waits. The fetch goes on, so the next arm finds the adapter.
- **When the fetch fails,** the arm fails with `-32009`, one line that says why, and npm's own output as its details. **Try again** sends the same message.

### Start plan

For each arm, `agents::start` builds one start plan from the profile and the arm:

| What             | From                                                                                                                                                                                                     |
| ---------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Program and args | `start`, plus `args` from `isolate`, `sandbox.on`, and `deny` with `pass: arg` or `file` ([ADR 0020](../adrs/0020-profile-delivery.md))                                                                  |
| Environment      | Your login `PATH`, plus `env` from `isolate`, `sandbox.on`, and `deny`. Without the variables that name a git repo, like `GIT_DIR`. With the push guard ([TDD 0011](0011-git.md#push-and-pull-requests)) |
| Working folder   | The arm's worktree                                                                                                                                                                                       |
| `_meta`          | `meta` from `isolate`, `sandbox.on`, and `deny`, merged into one object for `session/new`                                                                                                                |
| Files            | A `deny` file, written to the arm's temp folder (see below)                                                                                                                                              |

When a session folder or the agent's config in the arm's worktree isn't trusted, the start plan also applies the profile's `untrusted`, in the same forms as `isolate`, plus `{folder}` in a map key. An agent with no `untrusted` doesn't start then ([ADR 0003](../adrs/0003-agents.md#untrusted), [TDD 0006](0006-gates.md#repo-trust)).

Bots wrap the program in `sandbox-exec` at this one point (#29).

**The arm's temp folder** is `$TMPDIR/tako/arms/<arm>/`, mode `0700`. It holds files that last as long as the arm, like a `deny` file ([ADR 0020](../adrs/0020-profile-delivery.md)). `takod` deletes it when the arm stops. macOS empties `$TMPDIR` on its own, so a crash leaves nothing behind for long `[AI INFERRED]`. A bot's sandbox already allows temp.

### ACP client

One agent process per arm ([ADR 0020](../adrs/0020-profile-delivery.md#context)). `takod` spawns it with `tokio::process`, in its own process group, with stdin and stdout as the ACP transport. It keeps the last 64 KiB of stderr for errors and the log. After a crash, it waits up to 1 second for the last lines. The agent gets only stdin, stdout, and stderr. Without this rule, an agent that starts while git runs can keep git's output open, and `takod` then stops git after 10 seconds. The crate's `ByteStreams` transport carries the messages. `takod` doesn't use the crate's `AcpAgent`, because the stop must send SIGINT first ([ADR 0002](../adrs/0002-process-model.md#start-quit-and-stop)).

**Stable features only, with one exception.** `takod` turns on one `unstable_*` feature of `agent-client-protocol`: `unstable_end_turn_token_usage`. It reads the `usage` on the `session/prompt` result, and nothing else that feature adds. It sends and reads no other unstable method, field, or notification. This is a fixed rule, not a default. Each new exception needs the user's decision.

| Unstable                               | What tako does                                                                                      |
| -------------------------------------- | --------------------------------------------------------------------------------------------------- |
| `usage` on the `session/prompt` result | Uses it. The usage meter adds up `totalTokens` per turn ([TDD 0001](0001-token-use.md#usage-meter)) |
| `session/options`                      | Doesn't use it. Reads `configOptions` from the `session/new` result                                 |
| `configOptions` on setup               | Doesn't use it. Sets each option with `session/set_config_option` before the first prompt           |
| `quota/status`, `quota/status_update`  | Doesn't use them. tako shows no plan use, and ignores the notification                              |

The `-32003` rate-limit error isn't on this list: the [pause queue](#pause-queue) reads it with no unstable feature.

**Start an agent session:**

1. `initialize` with protocol version 1. tako offers no `fs` and no `terminal`. It offers `session.notices`, so the agent sends a notice as a `notice` update, not as text (see A turn). It offers URL elicitation, as [ADR 0012](../adrs/0012-mcp-servers.md#sign-in-to-a-server) says, from when `session/new` sends your MCP servers (#30). `takod` keeps the agent's capabilities: `loadSession`, `sessionCapabilities` (`resume`, `close`, `additionalDirectories`, `systemPrompt`), `mcpCapabilities`, and `authMethods`.
2. `session/new` with the worktree as `cwd`, the session's other folders as `additionalDirectories` when the agent takes them and [`takod` can identify them](0017-no-repo.md#one-arm-writes-at-a-time), the MCP servers, the `systemPrompt` append when the agent takes it, and the start plan's `_meta`.
3. Read `configOptions` from the result. Set the mode (see [Modes](#modes)), then the model and effort from [ADR 0016](../adrs/0016-model-settings.md), each with `session/set_config_option`. An agent with no config options but `modes` gets `session/set_mode`.
4. Only then send the first `session/prompt`.

**A turn.** `session/prompt` sends your message. While it runs:

- `session/update` notifications go to the app as `arm.update` (see [Interfaces](#interfaces)), except `usage_update`. `takod` also keeps them in the arm's history in memory, so an app that connects later gets them with `arm.history`.
- `usage_update` goes only to the usage meter, which sends `arm.usage` ([TDD 0001](0001-token-use.md#usage-meter)).
- `config_option_update` goes to Modes, which checks the mode. `takod` doesn't follow a model or effort the agent changes on its own yet.
- `session/request_permission` goes to the permission gate.
- A `notice` update goes to the app as `arm.update`, like any other. It's never joined with the arm's text. Without `session.notices`, both shipped adapters would send it as an `agent_message_chunk`, like Claude Code's "Remote Control connected" notice ([ADR 0003](../adrs/0003-agents.md#changes)).
- A notification tako doesn't know, like `quota/status_update`, goes to the log only.
- The turn ends when the `session/prompt` call returns: a stop reason, or an error. The result's `usage`, when there is one, goes to the usage meter.

**When the agent exits.** A crash or exit fails the arm: `arm.failed` with the last 20 lines of stderr, and the arm is gone. Its `state` is `failed`, and its record in the session file keeps the error, so it still shows after `takod` restarts. An error that ends only a turn is `arm.turn_failed`: the arm still runs.

Before `arm.failed`, `takod` does three things, so the arm can [start again](#start-again):

- **It stops what the agent left running.** A program the agent started can live on and still write in the worktree. `takod` sends SIGTERM to the agent's process group, then SIGKILL after 2 seconds. It keeps the dead agent as a zombie until the group is gone. macOS and Linux don't reuse a process ID that a zombie holds, so a signal never reaches a program that `takod` didn't start. A program that moves to its own process group, like with `setsid`, lives on.
- **It keeps the turn that failed.** It goes to the front of the `queue`, with the [pause queue's](#pause-queue) rule. A turn you canceled isn't sent again.
- **It keeps `agent_session` and the history.** `agent_session` goes only when the agent session is new and no turn in it sent an update.

**Restore after a restart.** The session file keeps each arm's agent session ID. When you open the session again, the app shows its arms from the session file, as `stopped`, and no agent starts. An arm comes back when you use it:

- **Open it:** `arm.history` starts the agent. It replies with the updates so far, and the loaded history follows as `arm.update`.
- **Prompt it:** `arm.prompt` starts the agent, then sends the prompt.
- **Its queue:** an arm with prompts in its `queue` comes back when the session opens, and sends them (see [Pause queue](#pause-queue)).

A failed arm comes back only when you start it again or prompt it. Opening its session or transcript starts nothing.

To come back, `takod` starts the agent and calls `session/load` when the agent has `loadSession`, so the app gets the whole history again. With only `resume`, it calls `session/resume`, and the app shows "History is in the agent's CLI" above the new turns. With neither, the arm can't come back: it shows **Start again**, with the old transcript kept read only. Both calls send the MCP servers, the `systemPrompt`, and the full `additionalDirectories` list again, as ACP requires.

### Permission gate

Every `session/request_permission` goes through one function:

```rust
trait PermissionGate {
    fn decide(&self, arm: &ArmContext, request: &RequestPermissionRequest) -> Decision;
}

enum Decision {
    Answer(PermissionOptionId),
    Ask,
    Cancel,
}
```

- **Rules:** `refuse_all` modes answer `reject_once`. Everything else goes through your rules from [ADR 0013](../adrs/0013-permission-modes.md#how-tako-applies-rules), behind the same trait. [TDD 0006](0006-gates.md#gate) says how.
- **What never reaches the gate:** a shell command in the agent's own sandbox, when your agent settings let it run without asking ([ADR 0013](../adrs/0013-permission-modes.md#commands-in-the-agents-sandbox)).
- **Ask:** `takod` keeps the request open, gives it a `permission` ID, and sends `permission.asked` to the app. When no app is connected, the notifier posts "Claude Code asks to run `npm test`" ([ADR 0002](../adrs/0002-process-model.md#start-quit-and-stop)). An app that connects later calls `permission.list`.
- **Your answer:** `permission.answer` with the `permission` ID and one of the agent's own option IDs. `option` takes an option's `optionId` from `permission.asked`, like Claude Code's `allow-once`, not its `kind`, like `allow_once`. `takod` answers the agent, then sends `permission.closed` to every app.
- **Cancel or stop:** `takod` answers every open request of that arm with `cancelled`, and sends `permission.closed`.
- **No time limit** in a session. A prompt waits for you.
- **An answer must be one of the agent's own option IDs.** Any other gets `-32020`, and its `data` lists the IDs the prompt offers.

### Modes

The session holds one mode. The default comes from `permission_mode` in `settings.yaml`, which is Accept edits ([ADR 0013](../adrs/0013-permission-modes.md#modes)). `session.open` reads it once, when the session starts. The session file keeps the mode, and `session.set_mode` writes it there. A new arm, and an arm that comes back after a restart, starts in the session's mode.

A profile with no `modes` leaves the mode to the agent. [`modes.env`](../adrs/0003-agents.md#modes) goes into the [start plan](#start-plan), so the agent lists the modes it defines.

1. **Before an agent session exists,** the mode picker grays out each mode with no row in the profile's `modes`.
2. **After `session/new`,** `takod` finds the config option named by `modes.option`. It checks that the mapped value is in its list. If it isn't, the mode is grayed out for that arm, with "Claude Code 0.118.1 doesn't list `acceptEdits`", and the arm doesn't start.
3. **Set it** with `session/set_config_option`, before the first prompt. The agent's own start mode is never kept: `codex-acp` starts in `agent` ([spike results](../adrs/0003-agents.md#spike-results)).
4. **Header switch:** `session.set_mode` sets the new mode on every arm of the session, between turns. An arm in a turn gets it when the turn ends. An arm that can't take it keeps its mode, and its chip says why. Each arm's `outcome` is `set`, `after_turn`, `not_offered`, `failed`, or `set_by_agent`.
5. **The agent changes its own mode** with `config_option_update`, or `current_mode_update` on an agent with only `modes`. The five modes go from strictest to most open: Read only, Ask, Accept edits, Auto review, Full access. `takod` maps the new value back to a mode with the profile's `modes`:
    - **The same or stricter:** `takod` follows it, and the arm's chip shows the new mode.
    - **More open, after your answer:** `takod` follows it, like Claude Code leaving `plan` after you approve the plan. Your answer counts when you allowed a request of that arm in the same turn.
    - **More open, and no answer from you caused it:** `takod` sets tako's mode back with `session/set_config_option`, and logs it.
    - **A value two modes share,** like Codex's `read-only`, maps to the more open of them. A value with no row counts as more open.

`arm.mode` tells the app the arm's mode and the modes it grays out, each with its reason. `takod` sends it after `arm.started`, and again when the mode or the agent's list changes. `mode` is `null` when the agent sets its own mode.

An agent with no config options and no `modes` in ACP shows "Mode set by the agent" in the header, like a PTY arm.

### Models

Each arm runs on one [model setting](../adrs/0016-model-settings.md): `agent`, `name`, and `effort`. `takod` takes the first level that sets one, and takes the whole setting from it:

| Level   | Where `takod` reads it                      |
| ------- | ------------------------------------------- |
| Arm     | `model` on `arm.start`                      |
| Session | `model` on `session.open`, kept in its file |
| You     | `model` in `settings.yaml`                  |

Loops and loop stages come between the arm and the session once loop files exist ([TDD 0001](0001-token-use.md#model-resolver)). With an `arm_file`, the arm's level is the `model` on `arm.start`, then the file's.

1. **The agent.** `arm.start` names the arm's agent. A setting that names another `agent` is refused with `-32019`. A setting with no `agent` runs on the arm's agent.
2. **After the mode,** `takod` finds the option with category `model` and the one with category `thought_level`, by category, not by ID. Claude Code names them `model` and `effort`, Codex `model` and `reasoning_effort` ([spike results](../adrs/0003-agents.md#spike-results)).
3. **The model.** A `name` must be in the profile's `models`, when the profile has a list, and in the agent's `model` option. If it isn't, the arm fails with `arm.failed`, code `-32019`, and the model's name. Otherwise `takod` sets it with `session/set_config_option` and reads the value back from the answer. A value that didn't change fails the arm the same way.
4. **The effort** comes next, from the options in the answer to the model, because efforts depend on the model. `takod` doesn't send an effort the agent doesn't list. The arm runs on the agent's default effort, and `reason` says so.
5. **No option.** An agent that lists no `model` or `thought_level` option keeps its own. `model` or `effort` is then the agent's own value, or `null`.
6. **After a restart,** the arm's record in the session file keeps the setting and its level. A restored arm sets them again after `session/load` or `session/resume`.

`arm.model` tells the app what the arm runs on: `model`, `effort`, `from` (`arm`, `loop_stage`, `loop`, `session`, `you`, or `null` when no level set one), `reason`, and `grayed_out`. `takod` sends it after `arm.mode`.

**Grayed-out models.** `takod` keeps the values of each agent's `model` option from its last agent session. `agent.list` puts the profile's `models` that the agent also listed in `models`, and the rest in `grayed_out_models`, each with its reason. A profile with no list offers every model the agent listed. Before an agent's first agent session, `models` is the profile's whole list.

**Model names.** Each value of the `model` option has a `name` for people, like "Sonnet 5.5" for `sonnet`. `takod` keeps the names by model ID, and `agent.list` returns them in `model_names`. A name stays after the agent stops listing its model, so a reason can use it: "Claude Code doesn't list the model Haiku 5.5." A model with no reported name, or a blank one, shows its ID. Files and requests always hold the ID.

**Efforts per model.** The agent's `thought_level` option lists the efforts of its current model only. So `takod` keeps them per model: after `session/new`, and again after it sets the model. `agent.list` returns them in `efforts`, each with `model` and `efforts`, like `{model: sonnet, efforts: [low, medium, high]}`. An empty list means the model has no efforts. A model `takod` hasn't run on yet gets the profile's [`efforts`](../adrs/0003-agents.md#efforts) for it, or no row. What the agent lists replaces the profile's row. `takod` keeps the models, their names, and the efforts in memory. A restart forgets them: the models and the efforts go back to the profile's, and each model shows its ID until the agent's next agent session.

### Pause queue

A rate limit pauses an agent, not an arm. The key is the profile's `name`.

| The turn ends with                               | What `takod` does                                                |
| ------------------------------------------------ | ---------------------------------------------------------------- |
| Error `-32003`, `data.resetsAt` set              | Pause the agent until `resetsAt`                                 |
| Error `-32003`, no `resetsAt`                    | Pause with backoff                                               |
| Error `-32603`, `data.errorKind` is `rate_limit` | Pause with backoff                                               |
| Any other error                                  | The turn fails. The arm shows the error and still runs. No pause |

`-32003` here is ACP's Quota exceeded, not tako's own `-32003` Draining ([TDD 0002](0002-takod.md#errors)). The two codes live in two protocols.

`takod` reads the error's `code` and `data` as raw JSON, as the crate passes them on. It doesn't use the crate's `QuotaExceededErrorData` type, which needs `unstable_quota`. A `resetsAt` that isn't a valid RFC 3339 time counts as no `resetsAt`.

- **Backoff:** 1 minute, then double, up to 30 minutes `[AI INFERRED]`.
- **While paused:** arms in a turn keep running. A prompt to any arm of that agent waits in the queue, in order. Its arm isn't in a turn until `takod` sends the prompt to the agent and sends `arm.turn_started`. A new arm on that agent starts its process and agent session, then waits before its first prompt.
- **The failed turn** goes back to the front of the queue, and ends with `arm.turn_ended` and the stop reason `queued`. So the arm isn't in a turn while it waits. It may or may not be in the agent's history. When the turn sent no update, tako sends the same prompt again. When it sent one, tako sends "Go on". The first real limit checks this.
- **Resume:** at the time, `takod` sends the first prompt in the queue. If its turn starts with no error, it sends the rest, 2 seconds apart `[AI INFERRED]`. A turn starts with no error when it sends its first update, or ends with no rate limit. Another error, or your cancel, also counts: the rest go on. If it fails again with a rate limit, the agent pauses again.
- **An arm that ends** leaves the pause queue: you stop it, it crashes, or it fails to start. A failed arm keeps its prompts in its own `queue`. If its prompt was the first one sent, the rest go on.
- **On screen:** `arm.paused` for each arm, with `until` and the agent's name: "Paused: Claude Code limit. Resumes at 14:00". `arm.resumed` when it goes on.
- **Restart.** A paused arm doesn't count as running for the drain before a restart ([TDD 0002](0002-takod.md#protocol-version)). Its queue is in the session file, so the new `takod` sends it when you open the session again. Your waiting prompts show below the replayed conversation, with secrets removed.
- **Marks in the file.** A new prompt is plain text in the `queue`. The prompt of a failed turn is `resend: <prompt>`: it shows only when it isn't your last message in the replay, so you never see it twice. A "Go on" from tako is `tako: Go on`, and never shows as yours. Its `prompt` keeps your message, for a new agent session. An older file has no marks, so each prompt in it shows as yours.

### Sessions

A session holds folders, a repo for each folder, a mode, and arms. Today's `sessions` module keeps them in memory. This TDD adds:

- **Session ID:** a name made from the first folder, in place of today's counter. It's unique, and it never changes. See below.
- **Session file:** `~/.tako/sessions/<session>.yaml`, written atomically on each change ([TDD 0003](0003-storage.md#tako)). `takod` reads it when it starts, so the app can show the last session.
- **Repo ID per folder,** from [TDD 0003](0003-storage.md#repo-id). Two folders with one repo ID are one repo in the session: the second folder is only a place you work. The session file still holds an entry for each folder, for `repo.list` ([TDD 0013](0013-command-palette.md#takod)). `takod` runs `git` for them after `session.open` replies, and again at each `arm.start`. `session.changed` sends the new list.
- **Add a folder** while the session runs: `session.add_folder`. New arms get it. A running arm gets it in `additionalDirectories` the next time its agent session loads, since ACP only takes the list at the start.
- **Context text:** each arm's `context`, the text sent as tako's server instructions and the `systemPrompt`. `session/load` and `session/resume` send it again ([TDD 0007](0007-mcp.md#context-text)).
- **Rules:** `rules`, tako's rules for an arm in a loop. They follow the context text in the `systemPrompt`, and stay the same for the arm ([TDD 0001](0001-token-use.md#prompt-builder)).
- **First message:** `first_message`, only in a session **Ask an agent** opened. The first `arm.start` clears it ([TDD 0010](0010-ask-an-agent.md#data)).
- **First prompt:** `first_prompt`, the start of the first prompt you sent, redacted. The diff story shows it as the why ([TDD 0011](0011-git.md#no-story-file)).
- **Titles:** `title`, the title you gave the session, and `error_title`, the one from **Ask an agent**. See [Session title](#session-title).
- **Pull request:** `pull_request`, only in a session that reads someone else's: its link, what `takod` read, its folder, and its commits ([TDD 0011](0011-git.md#a-pull-request)).
- **Tasks:** each task has its own file in `~/.tako/sessions/<session>/`, not in the session file ([TDD 0014](0014-plan-compare.md#data)).
- **Each arm's `queue`** holds every prompt the agent hasn't started on, not only those of a paused agent. `takod` takes a prompt out of the file when it sends it. So a start that fails, or a restart, never loses your prompt.
- **Agent session ID:** `agent_session` starts with a letter or digit. It holds only letters, digits, `-`, `_`, `.`, and `:`, and has 200 characters at most. `takod` checks the rule before it saves an ID, and again before it loads the agent session or [attaches](#attach) the arm. An agent that sends any other ID fails to start. An arm whose saved ID breaks the rule keeps its record, worktree, and `queue`. It gets a new agent session when it comes back, and the transcript says so.
- **A stopped arm** keeps its entry, with no `agent_session` and an empty `queue`. Only an arm with an `agent_session` can come back after a restart.
- **Arms that are off:** `arms_off`, the names of the arms you turned off for this session ([TDD 0019](0019-arms-and-loops.md#turn-an-arm-off)).
- **An arm from a file** has `limits`: the file's name, its `tools`, and its `permissions` ([TDD 0019](0019-arms-and-loops.md#tools)).
- **An attached arm** has `attached`: who holds [the lock](#attach), as process IDs with their start times in microseconds. In a plain folder, `before_cli` is the save from before its CLI opened.
- **Arm IDs** go on past the arms in the session files, so a new arm never gets an old arm's branch.

```yaml
session: api-2
title: Retry sync writes
mode: accept_edits
folders: [~/repos/api, ~/repos/web]
repos:
    - repo: github.com/acme/api
      folder: ~/repos/api
arms:
    - arm: writer-1
      agent: claude-code
      agent_session: 0199a2f4-7c1e-7d1a-9a40-3b2f0c8e51d2
      repo: github.com/acme/api
      worktree: ~/.tako/worktrees/github.com/acme/api/api-2/writer-1
      branch: tako/api-2/writer-1
      base: 9f2c1e0
      context: <the context text>
      queue:
          - resend: Fix the bug
          - Add a test
```

**Session IDs.** `session.open` names the session from its first folder:

1. Take the folder's last part, like `api` from `~/repos/api`.
2. Lowercase it. Each run of characters other than `a`–`z`, `0`–`9`, and `-` becomes one `-`. Trim `-` from both ends. An empty result becomes `session`.
3. If a session file or a folder of tasks with that name exists, add `-2`, then `-3`, and so on, until the name is free.

The name never changes, even when you add folders. It's safe as a file name and as a part of a git branch name. You type it in `tako attach api-2`, and the usage log keeps it.

### Session title

A session's title tells two tasks in one folder apart. The app shows the first of these:

1. **Your title,** from **Rename** ([TDD 0008](0008-session-view.md#rename-a-session)).
2. **The title of an error.** A session that **Ask an agent** opened is called "Ask an agent: Weekly stale branches failed" ([TDD 0010](0010-ask-an-agent.md#data)).
3. **The title of someone else's pull request,** in a session that reads one ([TDD 0011](0011-git.md#a-pull-request)).
4. **The first line of your first prompt.** `takod` reads it from `first_prompt`, so an old session has one too.
5. **The folder names,** until you send a prompt.

- **What `takod` sends:** `title` in `session.list`, `session.get`, and `session.changed`. It holds `yours`, or `null`, and `given`, or `null`. `given` has the `text` and `from`: `prompt`, `error`, or `pull_request`. The app needs both titles, since the rename field shows what you get back when you empty it.
- **`session.rename`** saves your title in the session file, then sends `session.changed`. An empty title clears yours. When the file can't be written, the old title stays and you get the reason.
- **Your title is one line,** at most 200 characters. `takod` redacts it before it saves it.
- **The session ID stays the same,** so branches, worktrees, and `tako attach` do too.

What @andresousadotpt decided on 2026-12-24:

- **[Screen 203](../../design/previews/ship-a-feature/203-rename-session.png) is approved.**

### Session state

Each session has a state. The sidebar groups sessions by it, like screen 1.

| State       | When                                                                                                             |
| ----------- | ---------------------------------------------------------------------------------------------------------------- |
| `needs_you` | A permission prompt is open, a plan waits for you, a compare is open, unless you guessed right, or an arm failed |
| `running`   | An arm in the session is in a turn                                                                               |
| `done`      | Neither: no arm is in a turn, and nothing waits for you                                                          |

- **Needs you wins.** A prompt opens during a turn, so a session with an open prompt is `needs_you`, not `running`. The same goes for a plan, a compare, and a failed arm.
- **`waits_for`** says why a session needs you: `permission`, `plan`, `compare`, or `failed`. With several, the first in this order wins. It's `null` in any other state. Only the session's newest task counts ([TDD 0014](0014-plan-compare.md#interfaces)).
- **`takod` derives it** from what it already holds: each arm's `in_turn` and `failure`, the open prompts, and the tasks. No session file keeps it.
- **`pull_requests_ended`** says how a session's pull requests ended, once none is open: `how` (`merged` or `closed`) and `at`, when the last one did. One that's merged makes it `merged`. It's `null` while one is open, and when there's none ([TDD 0011](0011-git.md#push-and-pull-requests)).
- **`session.list`** carries each session's `state`, `waits_for`, and `pull_requests_ended`.
- **`session.state`** sends `session` and these three to every app when one of them changes: at a turn's start and end, when a prompt opens or closes, when a task changes, when an arm fails or its error clears, and when a pull request opens or ends. `takod` keeps the last one it sent per session and sends only a change. So an app also learns the state of sessions it hasn't opened.
- **Not yet:** guesses don't exist yet, so they don't make a session `needs_you`. An arm in the [pause queue](#pause-queue) isn't in a turn, so its session is `done` until the resume.

### Worktrees

Each arm gets its own worktree and branch in the repo it edits, so parallel arms never write the same files (#23). It lives in `~/.tako/worktrees/<repo ID>/<session>/<arm>` ([TDD 0003](0003-storage.md#tako)).

1. **When:** the arm starts. Not when the session opens, so `session.open` stays fast.
2. **Base:** the folder's current `HEAD`. Your changes that aren't committed stay in your folder. An arm that goes on after a merge starts from the newest base branch instead ([TDD 0011](0011-git.md#after-a-pull-request-merges)).
3. **Create:** `git worktree add --lock -b tako/<session>/<arm> <path> <base>`, with the `git` CLI ([ADR 0004](../adrs/0004-code-views.md)). The lock keeps `git worktree prune` from removing it. If this fails, `takod` removes the folder and the branch that the call made, and nothing that was there before.
4. **Share:** an arm can start in another arm's worktree, like a Tester after a Writer. Only one turn writes a worktree at a time: the second arm's prompt waits until the first arm's turn ends.
    - **In a folder with no repo or no commit,** an arm gets no worktree. It works right in your folder. With no folder, it works in the session's scratch folder. See [TDD 0017](0017-no-repo.md#where-an-arm-works).
5. **Remove:** when the branch merges, or you delete the session with `session.delete` ([TDD 0011](0011-git.md#removing-worktrees)). If it has changes that aren't committed, tako asks first ([ADR 0004](../adrs/0004-code-views.md#worktrees)).

The folder holds your work, so it's hard to move later. It sits outside your repo, so your editor, `ripgrep`, and test runners don't pick up the copies, and the repo needs no `.git/info/exclude` entry. The watcher on `~/.tako` skips it. If you keep `~/.tako` in git or a sync tool, leave `worktrees/` and `adapters/` out: they get large.

### Stop

**Stop an arm** (`arm.stop`):

1. `session/cancel`, and answer its open permission requests with `cancelled`.
2. Wait up to 2 seconds for the turn to end.
3. `session/close`, if the agent has it.
4. Close stdin. Then SIGINT, SIGTERM, and SIGKILL to the process group, 2 seconds apart, until it exits ([ADR 0002](../adrs/0002-process-model.md#start-quit-and-stop)). Then stop what the agent left running, as [when the agent exits](#acp-client).
5. Delete the arm's temp folder. Keep the worktree and the session file entry, so you can see the diff.

An arm counts as running for the drain before a restart ([TDD 0002](0002-takod.md#protocol-version)) only while it's in a turn. When `takod` quits, it stops every arm this way, for at most 10 seconds, with two changes: no `session/close`, and the arm keeps its `agent_session` and `queue` in the session file, so it comes back after the restart.

**Cancel a turn** (`arm.cancel`) does only step 1. The arm stays, and you can prompt it again. When the prompt hasn't gone out yet, `takod` drops it, and the agent never sees it. So `session/cancel` always comes after the prompt it cancels.

**Stop a session** (`session.stop`) stops all its arms at once.

### Attach

`tako attach <session> [arm]` moves one arm to its agent's own CLI (#24).

1. The CLI calls `session.get` and finds the arm:
    - **You name it:** by its ID, like `writer-1`, or by the ID without its number, like `writer`. If no arm has that name, or two arms fit it, the CLI says so, lists the arms, and opens none.
    - **You don't:** it lists the arms and you pick one. With one arm, the CLI picks it.
2. The CLI calls `arm.attach`. `takod` refuses with `-32011` when the profile has no `attach`, with `-32010` when a turn runs, a prompt waits, or the arm is already attached, with `-32009` when the command in `attach` isn't on your `PATH`, and with `-32015` when you haven't trusted the arm's repo, or the config in its worktree isn't what you trusted. You can attach a failed arm, and that clears its failure.
3. `takod` locks the arm. In a plain folder, it also takes the folder's write lock and saves a copy, or refuses ([TDD 0017](0017-no-repo.md#an-arm-in-its-own-cli)). Then it closes the arm's agent session: `session/close` and a stop of the agent process. It keeps `agent_session` in the session file. Two programs never hold one agent session.
4. `takod` returns the command from `attach`, split on spaces, with `{session}` filled in, the worktree as the folder, and your login `PATH`. An arm with no agent session yet, or with an ID that breaks [the rule](#sessions), gets `-32004`.
    - **Trust args:** `takod` adds the profile's `attach_trusted` args, split on spaces. `{quoted_worktree}` becomes the worktree's real path as a JSON string, so a `"` or `\` in it is escaped. For Codex, `-c projects={"<worktree>"={trust_level="trusted"}}` trusts the worktree for that one CLI session.
    - **Note:** `takod` also returns the profile's `attach_note`, if it has one.
5. The CLI prints "tako's permission rules don't apply in the CLI. Claude Code uses its own. The CLI doesn't get tako's MCP server. When you exit it, the arm goes back to tako.", then the note. It runs the command in your terminal, sends the CLI's process ID with `arm.cli_started`, and waits. While it waits, `tako` ignores SIGINT and SIGQUIT, so Ctrl+C reaches only the agent's CLI.
6. When the command exits, the CLI calls `arm.detach`. In a plain folder, `takod` saves a copy. Then it unlocks the arm. The next `arm.prompt` starts the agent again, loads the agent session, and sets the session's mode, even one you changed while the arm was attached. The app also shows the turns you had in the CLI. Until then, the arm's chip says "Ready", and you can type to it.

**Trust first.** You have to trust the arm's repo in tako before the arm opens in its CLI ([TDD 0006](0006-gates.md#repo-trust)). A repo with no config needs no trust. tako checks the repo first if it hasn't yet. When it refuses, the arm stays as it is, and `tako attach` prints "<folder> isn't trusted in tako. Its files can run commands in the CLI, so review the repo first. Open the session in tako to do that."

The config in the arm's worktree must be what you trusted too ([TDD 0006](0006-gates.md#the-arms-worktree)). If it isn't, `tako attach` prints "The config in writer's worktree isn't what you trusted. It can run commands in the CLI, so review it first. Open the session in tako to do that." `takod` checks both again after it closes the agent session, just before it returns the command.

**The lock follows the CLI's process,** not a connection. `takod` keeps who holds it in the session file, in the arm's `attached`: the process ID and the start time of `tako`, then of the agent's CLI too.

- **How long:** the arm stays locked while the agent's CLI runs. Until `takod` knows the CLI, it stays locked while `tako` runs. If `tako` ends first, the arm waits for the CLI.
- **The check:** every second, `takod` looks for a process with the saved ID and start time. macOS uses process IDs again, so both must match. If `takod` can't read the process, the arm stays locked, and `takod` checks again.
- **When `takod` crashes or restarts,** the arm is still locked after it, for as long as the CLI runs. `takod` never ends a CLI in your own terminal. So the question before a restart doesn't list it ([TDD 0002](0002-takod.md#protocol-version)).
- **Who sends `arm.cli_started`:** only the connection that attached the arm, only once, and only for a process that its `tako` started. Anything else gets `-32600`.
- **When a CLI hangs,** end its process. The refusal names it: "claude-code-1 is open in its agent's CLI (process 4330). Exit the CLI, or end that process, to use the arm in tako."

While the arm is locked, `arm.prompt` gets `-32010`, and so does `arm.detach` while the CLI runs. `session.get` shows the arm as `attached`, and the app shows "Open in Claude Code's CLI".

**In a tako terminal,** the terminal holds the lock. **Open in terminal** in the app does the same as `tako attach`, but `takod` runs the command in a PTY ([ADR 0002](../adrs/0002-process-model.md#terminal-shells)). [TDD 0016](0016-terminal.md#the-shell) has the order and the rules.

- **In the session file,** `attached` then has `terminal_cli`: the process ID and the start time of the CLI. So `takod` can tell it from a CLI in your own terminal, which has `tako` and `cli`.
- **Who unlocks the arm:** only its terminal, when the CLI has ended. `arm.cli_started` and `arm.detach` get refused.
- **You can't delete the session** while the CLI runs.

### PTY arms

A profile with `pty: true` runs the agent's own terminal UI in a PTY that `takod` owns, like a terminal shell. The arm's pane is a terminal on the binary channel ([TDD 0002](0002-takod.md#binary-channel)). You type into it.

- No `arm.update`, no permission prompts in tako, no usage, no mode, and no handoffs. The chip says "Terminal only", and the arm's card says why ([TDD 0016](0016-terminal.md#where-terminals-live)).
- It still gets its own worktree, and stop sends SIGINT, SIGTERM, and SIGKILL.
- No shipped profile needs it ([ADR 0019](../adrs/0019-shipped-agents.md)). It's for your own profiles. It waits for the terminal work (#32, #81).

### Interfaces

New JSON-RPC methods and notifications, named by [TDD 0002's rule](0002-takod.md#names):

| Name                    | Kind         | Params                                                          | Result or payload                                                                                                                                                         |
| ----------------------- | ------------ | --------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `agent.list`            | Request      | none                                                            | `agents`: each with `name`, `shown_name`, `source`, `state`, `reason`, `version`, `modes`, `attach`                                                                       |
| `agent.fetch`           | Request      | `agent`                                                         | `{}` at once. Progress in `agent.fetching`. Also installs or updates an agent from the list                                                                               |
| `agent.stop_fetch`      | Request      | `agent`                                                         | `{}`. Stops the fetch and deletes what came                                                                                                                               |
| `agent.used_by`         | Request      | `agent`                                                         | `arms`: how many arms use it now                                                                                                                                          |
| `agent.remove`          | Request      | `agent`                                                         | `{}`. Stops its arms, then deletes tako's copy                                                                                                                            |
| `agent.catalog`         | Request      | none                                                            | `agents`, `read_at`, and `is_offline`. See [Agents you install](#agents-you-install)                                                                                      |
| `agent.catalog_changed` | Notification |                                                                 | `agents`: only the ones that changed                                                                                                                                      |
| `agent.list_changed`    | Notification |                                                                 | Empty. An agent was added or removed, so the app reads `agent.list` again                                                                                                 |
| `agent.changed`         | Notification |                                                                 | One agent, in the `agent.list` shape                                                                                                                                      |
| `agent.fetching`        | Notification |                                                                 | `agent`, `bytes` on the disk so far, and `total_bytes`, or `null` when the profile has no `megabytes`                                                                     |
| `session.get`           | Request      | `session`                                                       | Title, folders, repos, mode, model, arms, the first message, and the newest [task](0014-plan-compare.md#data) or `null`. See below                                        |
| `session.add_folder`    | Request      | `session`, `folder`                                             | `repo`: its repo ID, or `null`                                                                                                                                            |
| `session.rename`        | Request      | `session`, `title`: empty clears yours                          | `{}`. `session.changed` follows. See [Session title](#session-title)                                                                                                      |
| `session.set_mode`      | Request      | `session`, `mode`                                               | `arms`: each with `arm`, `outcome`, and `reason`. See [Modes](#modes)                                                                                                     |
| `session.set_model`     | Request      | `session`, `model`: a [model setting](#models) or `null`        | `{}`. Arms that start after it use it. `session.changed` follows                                                                                                          |
| `session.stop`          | Request      | `session`                                                       | `arms` stopped                                                                                                                                                            |
| `session.changed`       | Notification |                                                                 | The `session.get` shape                                                                                                                                                   |
| `session.state`         | Notification |                                                                 | `session`, `state`: `needs_you`, `running`, or `done`, `waits_for`, and `pull_requests_ended`. See [Session state](#session-state)                                        |
| `arm.start`             | Request      | `session`, `repo`, `agent`, `prompt`, `worktree_of`, `arm_file` | `arm`: its ID, like `claude-code-1`                                                                                                                                       |
| `arm.prompt`            | Request      | `arm`, `prompt`                                                 | `{}` once sent or queued. Brings a stopped or failed arm back                                                                                                             |
| `arm.cancel`            | Request      | `arm`                                                           | `{}`                                                                                                                                                                      |
| `arm.stop`              | Request      | `arm`                                                           | `{}` once the process exits. A failed arm becomes `stopped`                                                                                                               |
| `arm.start_again`       | Request      | `arm`                                                           | `{}` once the agent starts, or if the arm already runs. A prompt that waits because tako couldn't save a copy goes on. See [Start again](#start-again)                    |
| `arm.history`           | Request      | `arm`                                                           | `updates`: every `arm.update` so far, your prompts too. `lost`: `takod` restarted after the arm failed, so it holds none. Brings a stopped arm back, but not a failed one |
| `arm.attach`            | Request      | `arm`                                                           | `command`, `args`, `folder`, `env`, and `note` if the profile has one                                                                                                     |
| `arm.cli_started`       | Request      | `arm`, `process`: the process ID of the agent's CLI             | `{}`. Only from the connection that attached the arm, once                                                                                                                |
| `arm.detach`            | Request      | `arm`                                                           | `{}`, or `-32010` while the agent's CLI runs                                                                                                                              |
| `arm.started`           | Notification |                                                                 | `arm`, `session`, `agent`, `folder`: the worktree or the plain folder it works in                                                                                         |
| `arm.update`            | Notification |                                                                 | `arm`, `update`: the ACP `SessionUpdate`, as the agent sent it, with secrets removed                                                                                      |
| `arm.turn_started`      | Notification |                                                                 | `arm`: `takod` sent a prompt to the agent, so the arm is in a turn                                                                                                        |
| `arm.turn_ended`        | Notification |                                                                 | `arm`, `stop_reason`: the ACP stop reason, or `queued` for a turn back in the pause queue                                                                                 |
| `arm.failed`            | Notification |                                                                 | The arm is gone: `arm`, `code`, `message`, `stderr`: its last lines, and `at`: the time                                                                                   |
| `arm.turn_failed`       | Notification |                                                                 | The turn failed and the arm still runs. The `arm.failed` payload                                                                                                          |
| `arm.paused`            | Notification |                                                                 | `arm`, `agent`, `until`, or `null` for backoff ([TDD 0001](0001-token-use.md#interfaces))                                                                                 |
| `arm.resumed`           | Notification |                                                                 | `arm`                                                                                                                                                                     |
| `arm.waits`             | Notification |                                                                 | `arm`, `waits_for`: the arm that writes in the same folder now, or `null` when the wait is over                                                                           |
| `arm.stopped`           | Notification |                                                                 | `arm`                                                                                                                                                                     |
| `arm.mode`              | Notification |                                                                 | `arm`, `mode`, `reason`, `deny_warning`, `grayed_out`: each with `mode` and `reason`                                                                                      |
| `arm.model`             | Notification |                                                                 | `arm`, `agent`, `model`, `effort`, `from`, `reason`, `grayed_out`. See [Models](#models)                                                                                  |
| `permission.asked`      | Notification |                                                                 | `permission`, `session`, `arm`, `tool_call`, `options`, `suggested`, `repo_folder`                                                                                        |
| `permission.answer`     | Request      | `permission`, `option`: an `optionId`                           | `{}`, or `-32004` if it's already closed                                                                                                                                  |
| `permission.list`       | Request      | `session`, or none for every session                            | `permissions`: the open ones                                                                                                                                              |
| `permission.closed`     | Notification |                                                                 | `permission`, `outcome`                                                                                                                                                   |

- **`update` is ACP's own JSON,** with ACP's `camelCase` fields, inside tako's `snake_case` message. It's the one exception to [TDD 0002's field rule](0002-takod.md#message-format). `takod` passes it on as is, so a new ACP update type reaches the app with no `takod` change. The app reads it with the schema types of the pinned crate. The protocol golden files hold one sample.
- **Some updates are tako's own.** `takod` puts them in the arm's history:
    - `{"sessionUpdate": "_tako/new_agent_session"}` when the arm [starts again](#start-again) with a new agent session after earlier work. The prompts it sends next follow it.
    - `{"sessionUpdate": "_tako/new_worktree"}`, with `repo`, `base`, `is_newest`, and `had_a_pull_request`, when you write to an arm [after a merge](0011-git.md#after-a-pull-request-merges). It follows your prompt.
    - `{"sessionUpdate": "_tako/writes_in_your_folder"}`, with `arm` and `folder`, once per [plain folder](0017-no-repo.md#the-copies) in a session. In the arm's own folder, it follows your prompt. In another folder, it follows the first turn that changed something there.
    - `{"sessionUpdate": "_tako/folder_added"}`, with `folder`, when you add your first folder to a session with only a [scratch folder](0017-no-repo.md#a-session-with-no-folder).
    - `{"sessionUpdate": "_tako/saved_as_a_folder"}`, with `folder`, when you [save the scratch folder](0017-no-repo.md#save-a-scratch-folder).
- **Each arm in `session.get`** has `arm`, `agent`, `repo`, `worktree`, `branch`, `state` (`running`, `attached`, `failed`, or `stopped`), `mode` (the last `arm.mode`), `model` (the last `arm.model`), `paused` (`agent` and `until`, or `null`), `in_turn`, `failure` (the last `arm.failed`, or `null`), and `goes_on` (a failed arm has prompts to send). An arm that isn't `running` has `null` and `false`, but a failed one has its `failure` and `goes_on`. So an app that connects late learns each arm's state with one call. `worktree` and `branch` are `null` for an arm that [got no worktree](#no-worktree), and for one in a plain folder. That one has `your_folder`. `waits_for` names the arm it waits for. `waits_for_fetch` says whether it waits for its [adapter](#adapters). `has_agent_session` says whether the arm has an agent session that its CLI can open. `prompt_waits` says whether a prompt waits for the arm.
- **Your prompts** go into the arm's history as `user_message_chunk` updates. `arm.prompt` sends one as `arm.update` at once. The prompt of `arm.start` comes as `arm.update` right after `arm.started`.
- **`suggested` and `repo_folder`** in `permission.asked` serve **Always allow**, and `attach` in `agent.list` is the profile's CLI: its `command`, whether it's `on_path`, and its `note`. It's `null` when the profile has no `attach`. See [TDD 0008](0008-session-view.md#what-takod-adds).
- **Text chunks are batched.** `takod` joins `agent_message_chunk` and `agent_thought_chunk` updates of one arm, and sends them at most every 50 ms `[AI INFERRED]`.
- **The CLI gets no notifications,** as in [TDD 0002](0002-takod.md#methods-in-m1). `tako attach` needs none.
- **`version`** in `agent.list` is the agent's own. It's the adapter's when tako can't tell the agent's. `details` holds npm's output when a fetch failed, redacted.
- **`shown_name`** in `agent.list` is the profile's [`shown_name`](../adrs/0003-agents.md#shown-name), or its ID when it has none. The app and the CLI look up an arm's `agent` there. `takod` puts it in the reasons and errors it writes.
- **`arm.start` and `session.open` take a `model`,** a [model setting](#models) or `null`. `session.set_model` changes the session's model setting any time. Running arms keep theirs. `agent.list` also lists `models`, `model_names`, `grayed_out_models`, and `efforts`.
- **`arm.start` is the one entry point.** `task.start` in [TDD 0001](0001-token-use.md#interfaces) calls the same code later.
- **`session.get` has `only_reads`** where arms only read: the `folder`, and `why`: `big_folder`, `holds_too_much`, or `holds_tako`.
- **`arm.start` picks the repo.** `repo` is optional: with no `repo`, the arm edits the first folder's repo. With `worktree_of`, the arm joins that arm's worktree and repo. A repo that isn't in the session gets `-32602`.

New error codes:

| Code     | Name               | When                                                                                                                                                                                                      | `data`                                                                   |
| -------- | ------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------ |
| `-32009` | Agent not ready    | `arm.start` or `arm.start_again` on an agent that tako can't start or fetch                                                                                                                               | `agent`, `state`, `reason`                                               |
| `-32010` | Arm busy           | `arm.attach` during a turn, while a prompt waits, or while another arm writes in the arm's plain folder, `arm.prompt` or `arm.start_again` to an attached arm, or `arm.detach` while the agent's CLI runs | `arm`, `attached`, and `process` for an attached arm: who holds the lock |
| `-32011` | No attach          | `arm.attach` on a profile with no `attach`                                                                                                                                                                | `agent`                                                                  |
| `-32012` | Mode not offered   | `session.set_mode` that no arm in the session can take, or another mode than Read only where [arms only read](0017-no-repo.md#where-an-arm-works)                                                         | `mode`                                                                   |
| `-32019` | Model not offered  | `arm.start` with a model setting for another agent                                                                                                                                                        | `agent`, `from`                                                          |
| `-32020` | Option not offered | `permission.answer` with an option ID the prompt didn't offer                                                                                                                                             | `permission`, `option`, `offered`                                        |
| `-32034` | Can't save a copy  | `arm.turn_failed` in a plain folder, when tako can't save it before or after the turn, and `arm.attach`, `folder.undo`, and `folder.redo`. See [TDD 0017](0017-no-repo.md#errors)                         |                                                                          |

An arm that can't take the session's mode fails with `arm.failed` and code `-32012`. An arm whose model the agent doesn't offer fails with `arm.failed` and code `-32019`.

### Flow: one arm, start to end

1. You type a task. The app calls `arm.start` with the session, the repo, the agent, and the prompt.
2. `takod` checks the agent is `ready`. If its adapter isn't installed, the arm [waits for the fetch](#adapters) after step 3's worktree.
3. `takod` creates the worktree, builds the start plan, checks the adapter's files, and spawns the agent.
4. `initialize`, `session/new`, set the mode, model, and effort. `arm.started` goes to the app.
5. `session/prompt` and `arm.turn_started`. Updates stream as `arm.update`. A permission request shows as `permission.asked`, and you answer.
6. The turn ends: `arm.turn_ended`. The arm waits for your next prompt. Its agent process keeps running.

### Errors

| What fails                               | What you see                                                                                                                |
| ---------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| A profile doesn't parse                  | Settings › Agents: the file, line, column, and the parser's message                                                         |
| The fetch fails                          | "tako couldn't get Claude Code ready", why, and **Show details**, **Use Codex**, and **Try again**                          |
| The tarball's checksum differs           | The same, with "The download isn't what its maker published. tako deleted it."                                              |
| Your agent is too old                    | "Your Codex is too old", both versions, and **Get tako's copy** and **Try again**                                           |
| An installed file changed                | "claude-agent-acp 0.118.1 changed on disk: `dist/index.js`. tako didn't run it". **Try again** in Settings fetches it again |
| A command form's version differs         | A warning on the chip: "Tested with 0.74.1. You have 0.75.0". The arm still runs                                            |
| The agent isn't signed in                | "Sign in to Claude Code", with **Sign in**. See [Not signed in](#not-signed-in)                                             |
| The agent exits during a turn            | `arm.failed` with its last stderr lines, and **Start again**                                                                |
| The agent answers a prompt with an error | `arm.turn_failed` with its message. The arm still runs. A rate limit [pauses](#pause-queue) instead                         |
| The agent sends an ID tako can't use     | `arm.failed`: "Claude Code sent an agent session ID that tako can't use."                                                   |
| `git worktree add` fails                 | The arm fails, with git's message. See [No worktree](#no-worktree)                                                          |
| The mode isn't offered                   | The mode is grayed out, with the reason. The arm doesn't start in another mode                                              |

#### Not signed in

ACP's code for it is `-32000`, Authentication required. JSON-RPC lets any server use that code for its own errors. So `takod` also checks that the message starts with "Authentication required", as both shipped adapters send it. Any other `-32000` shows the agent's own text.

| Agent       | When it says so                                                                                         |
| ----------- | ------------------------------------------------------------------------------------------------------- |
| Claude Code | At the prompt. At the start only when it refuses your account, like one from the wrong organization     |
| Codex       | At the start, on `session/new`, `session/load`, and `session/resume`. At the prompt on a rejected login |

At the start, the arm fails. At the prompt, only the turn fails, and the arm still runs. The agent's own text goes to the log, with secrets removed.

`takod` sends the failure with the code `-32041`. When the profile has `sign_in`, the arm shows the sign-in card of [screen 258](../../design/previews/repos-and-settings/258-getting-an-agent.png):

1. **Sign in** opens a terminal in `~/.tako` that runs the program tako starts the agent with, plus the profile's `sign_in` args.
2. You sign in there. tako doesn't read the terminal.
3. When the command ends with exit code 0, the app sends your message again. With any other exit code, the card stays.

| Agent       | `sign_in`              | Runs                                          |
| ----------- | ---------------------- | --------------------------------------------- |
| Claude Code | `[--cli, auth, login]` | `claude auth login`, through the adapter      |
| Codex       | `[cli, login]`         | `codex login`, through the adapter            |
| OpenCode    | None                   | It has only `/connect`, inside its own screen |

An agent with no `sign_in` keeps the text "OpenCode isn't signed in. Sign in with its own CLI."

**tako knows only what an agent said.** It remembers "signed out" in memory, and forgets it after a turn that works or a sign-in that ends with 0. So Settings shows **Signed out**, and never "signed in".

## Options

| Option                                                                          | Verdict                                                                                                                  |
| ------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| **Two `start` forms: npm adapter, or command**                                  | **Chosen.** Six shipped agents have ACP built in, two need an npm adapter, and tests need a plain program                |
| Only the npm form                                                               | No: Gemini CLI, Kiro, and the others aren't npm adapters. The fake agent isn't either                                    |
| Only the command form, you install adapters                                     | No: nothing pins or checks what runs. Breaks ADR 0003's pinned adapters                                                  |
| **npm form: tarball SHA-256, a lockfile, and a file manifest**                  | **Chosen.** Pins every dependency, and catches a changed file at each start                                              |
| npm form: tarball SHA-256 only                                                  | No: dependencies float. `codex-acp` takes any `@openai/codex` 0.178.x                                                    |
| `npx <adapter>@<version>` at each start                                         | No: no checksum, and a network call on each start                                                                        |
| **Spawn with `tokio::process`, `ByteStreams` transport**                        | **Chosen.** Own process group, SIGINT first, stderr kept, a working folder                                               |
| The crate's `AcpAgent`                                                          | No: no SIGINT step, no working folder. It also brings `async-process`, a second I/O reactor beside tokio `[AI INFERRED]` |
| **Config options from the `session/new` result, then `set_config_option`**      | **Chosen.** Stable ACP. One round trip per option before the first prompt                                                |
| `configOptions` on `session/new`, `session/options` first                       | No: both are unstable in schema 1.25.0                                                                                   |
| **Stable ACP, plus `unstable_end_turn_token_usage`. Read `-32003` as raw JSON** | **Chosen.** Only one unstable type can change under tako, and it gives the token totals                                  |
| Stable ACP only                                                                 | No: no token totals. tako would show the context only                                                                    |
| Turn on more single unstable features, like `unstable_quota`                    | No: their types can change in any crate release                                                                          |
| Turn on `unstable`, as the spike did                                            | No: the same, for every unstable feature                                                                                 |
| **`arm.update` carries ACP's JSON as is**                                       | **Chosen.** A new ACP update type reaches the app with no `takod` change                                                 |
| Turn every update into tako's own `snake_case` types                            | No: every new ACP update type needs `takod` code first                                                                   |
| **Adapters in `~/.tako/adapters/`**                                             | **Chosen.** Deleting the cache never breaks an agent while you're offline                                                |
| Adapters in `~/Library/Caches/tako/adapters/`                                   | No: a cleared cache means a fetch before the next arm can start                                                          |
| **Worktrees in `~/.tako/worktrees/<repo ID>/<session>/<arm>`**                  | **Chosen.** One tako folder, out of your repo                                                                            |
| Worktrees in the repo, `.tako/worktrees/`, like Claude Code                     | No: needs a `.git/info/exclude` entry. Your editor, `ripgrep`, and test runners pick up the copies                       |
| Worktrees in `~/Library/Application Support/tako/worktrees/`                    | No: the space in the path breaks some build tools `[AI INFERRED]`                                                        |
| **An arm's temp files in `$TMPDIR/tako/arms/<arm>/`**                           | **Chosen.** macOS empties it, and a bot's sandbox already allows temp                                                    |
| An arm's temp files in `~/.tako/run/<arm>/`                                     | No: a crash leaves files that only `takod` cleans up                                                                     |
| **Session ID from the first folder, unique, never changed**                     | **Chosen.** Short to type in `tako attach`, and stable in paths and branch names                                         |
| A name from the first task                                                      | No: it changes after the session opens, but paths and branches already use it                                            |
| A counter, like `1`, as today                                                   | No: says nothing about the session in `tako attach` and the usage log                                                    |
| **One agent process per arm**                                                   | **Chosen** in [ADR 0020](../adrs/0020-profile-delivery.md). Start flags and env apply to one arm                         |
| One agent process per agent, many agent sessions in it                          | No: flags and env would apply to every arm, and one crash ends them all                                                  |
| **A worktree per arm, shared on request**                                       | **Chosen.** Parallel arms never clash. A Tester can join a Writer's worktree                                             |
| One worktree per repo per session                                               | No: two arms on one repo would write the same files at once                                                              |
| **`state` in `session.list`, and a `session.state` notification**               | **Chosen.** Two small fields. An app learns each session's state, even for sessions it hasn't opened                     |
| `state` in `session.get`, sent with `session.changed` at each change            | No: sends every arm of the session at each turn's start and end, and the app doesn't load sessions it hasn't opened      |
| The app derives the state from `arm.turn_started` and `permission.asked`        | No: `arm.turn_started` and `arm.turn_ended` don't name the session, and the app doesn't know the arms it hasn't loaded   |
| The app calls `session.list` again at each `takod.status_changed`               | No: a round trip at each turn, and an open prompt doesn't change the status                                              |
| **Permission requests as notifications, answered by request**                   | **Chosen.** A prompt waits while the app is closed. An app that connects later lists them                                |
| An `app.ask_permission` request from `takod` to the app                         | No: tied to one connection. A closed app would lose it                                                                   |
| **Login shell `PATH`**                                                          | **Chosen.** Finds `node`, `npm`, and agents where you installed them                                                     |
| A fixed list of folders                                                         | Only as the fallback. Misses version managers like `nvm` and `fnm`                                                       |

## Checks

- **Speed:**
    - `session.open` does no git and no agent work, so the CLI to session target holds.
    - The agent's own start doesn't count in the [speed budget](../adrs/README.md#speed-budget). Hashing an installed adapter adds to it: `blake3` on all cores, on a blocking thread. An installed `codex-acp` 2.16.1 is about 380 MB, and a full check took about 210 ms in a release build. So `takod` keeps each file's hash in memory, by size and modified time. The first check after `takod` starts hashes every file.
    - Text chunks go to the app at most every 50 ms per arm, so a fast arm can't flood the socket.
    - Agent processes don't count in the memory target: it's the app and `takod` only.
- **Security and privacy:**
    - **Checksums.** An adapter runs only after its tarball, its lockfile, and its installed files pass. A command with `sha256` runs only when it matches.
    - **No scripts.** `npm ci --ignore-scripts`, so a dependency can't run code at install.
    - **Same-user threat.** A program that runs as you can change an adapter and its manifest together. As in [TDD 0002](0002-takod.md#checks), tako doesn't defend against your own user. The check catches broken installs and tools that change files by mistake.
    - **No tokens.** tako never reads an agent's login, and the start plan holds no secret. `${keychain:…}` values reach only MCP server headers ([ADR 0012](../adrs/0012-mcp-servers.md)).
    - **Repo trust.** A repo's MCP servers and rules reach `session/new` only after you trust it ([ADR 0014](../adrs/0014-trust-sandbox.md)). `codex-acp` still loads a repo's `.codex/config.toml` itself.
    - **Session files** hold paths, IDs, and queued prompts, not transcripts. The agent keeps the transcript.
    - **No secrets in `arm.update`.** `takod` runs `tako-redact` on the text and tool call content of each update before it sends it and keeps it in the history ([TDD 0008](0008-session-view.md#redaction)).
    - **What leaves your Mac:** the fetches, to the npm registry, nodejs.org, the ACP registry, and the servers it names for each agent's download and size. No request says who you are or what you have installed. Agents talk to their own APIs.
- **Tests:** around the [fake agent](0004-tests.md#fake-agent), at the levels in [TDD 0004](0004-tests.md#levels):
    - **Unit, profiles:** both `start` forms, a profile in `~/.tako/agents/` over a shipped one, a broken file, two files with one name, `modes` rows, `refuse_all`.
    - **Unit, adapters:** behind an `Installer` trait, so no test calls npm. A tarball fixture with a good and a bad SHA-256. A manifest with one changed, one extra, and one missing file.
    - **Your own agent:** unit tests cover each row of the [table](#your-own-agent). `tests/getting_an_agent.rs` sends a first message to a real `takod` with a fake npm: the progress, a failed fetch and **Try again**, two arms with one fetch, and a stop.
    - **The list:** unit tests cover the checks on each registry entry, the lockfile, and the archive. `tests/agent_catalog.rs` installs, updates, cancels, and removes through a real `takod`, with a fake registry and fake downloads. `tests/signed_out.rs` runs a sign-in in a terminal. UI tests cover the dialog, the Settings rows, and the cards. Every other test uses an installer that refuses to download.
    - **Unit, ACP client:** `fake_agent::serve` over an in-memory pipe. Every step type reaches `arm.update`. A permission prompt waits for `permission.answer`. Cancel answers open prompts with `cancelled`. A `-32003` with and without `resetsAt`, and a `-32603` with `errorKind`, pause the agent. Any other error fails only the arm.
    - **Unit, session IDs:** `~/repos/api` gives `api`, and a second session on it gives `api-2`. `My App!` gives `my-app`. Adding a folder keeps the name.
    - **Unit, session state:** a turn makes a session `running`, a prompt makes it `needs_you`, even during a turn, and neither makes it `done`. Only a changed state is sent.
    - **Unit, pause queue:** a fake clock. Prompts wait in order. The resume sends one, then the rest. A second rate limit pauses again.
    - **Socket:** the `fake-agent` program through `agents/fake.yaml`, with the command form and its `sha256`. Start, stream, answer, stop. A session moves from `done` to `running`, `needs_you`, `running`, and `done`, in `session.state` and in `session.list`. Two arms on two fake profiles in two temp repos, each editing only its worktree. Stopping one leaves the other running. `arm.attach` locks, and the arm stays locked while the CLI's process runs: after `tako` ends, and after `takod` restarts. A process ID that macOS used again doesn't lock it.
    - **The fake agent needs more steps** for this: a reply with `configOptions` and `modes`, an `end_turn` with `usage`, `expect` for `session/set_config_option`, `session/cancel`, `session/close`, and `session/load`, a turn that waits for cancel, and a crash. [TDD 0004](0004-tests.md#fake-agent) already lists the last two as not built. Add each when its test comes. The tests here name what they check, not the step's YAML.
    - **Real Mac:** both shipped profiles, by command, as ignored tests the owner runs before a release: one arm streams, a prompt shows and gets answered, the mode is set, `tako attach` finds the same agent session. From the sessions work (#23): an arm reads a file in a second folder of its session, through `additionalDirectories`. Both adapters list it in `initialize` ([spike results](../adrs/0003-agents.md#spike-results)). Real rate limits can't be forced, so the fake agent covers them ([TDD 0001](0001-token-use.md#open)).

## Plan

Each step ships on its own and leaves tako working.

1. **Profiles.** Parse both `start` forms, `modes`, and `version_args`. Load shipped profiles and yours. The login `PATH`. `agent.list` and `agent.changed`. `tako check` for profiles.
2. **Sessions and worktrees.** Session IDs from the first folder, the session file, a repo ID per folder, `session.get`, `session.add_folder`, and worktree create and remove. No arms yet.
3. **ACP client.** Spawn a command-form agent, `initialize`, `session/new`, prompts, `arm.update`, `arm.history`, `arm.cancel`, `arm.stop`, and `session.stop`. Tested on the fake agent only.
4. **Permission prompts.** The gate, `permission.*`, the notifier when the app is closed, and `cancelled` on stop.
5. **Modes.** Map, check, and set the mode before the first prompt. The header switch with `session.set_mode`. Model and effort go through the same call ([TDD 0001](0001-token-use.md#plan) step 1, see [Models](#models)).
6. **Adapters and shipped profiles.** The npm fetch, the SHA-256, the lockfile install, the manifest check, and the Claude Code and Codex profiles with their lockfiles. Now real agents run (#21, #22).
7. **Pause queue.** Rate-limit pauses, backoff, the queue, and `arm.paused` and `arm.resumed` (#22, #50).
8. **Restore.** Load or resume an arm's agent session when you open or prompt the arm, and the queue after a restart.
9. **Attach.** `arm.attach`, `arm.detach`, the lock, `tako attach`, and **Open in terminal** (#24).
10. **PTY arms,** after the terminal work (#32, #81).

## Start again

**Status:** Accepted · 2026-12-21

**Start again** brings a failed arm back in its own worktree, with its old agent session, and goes on with the turn that failed. [Screen 42](../../design/previews/fix-an-error/42-failed-arm.png) shows it next to **Ask an agent**. This part plans it for issue #144.

### What the code does today

Read at commit `d4d7f01`:

- **A crash loses the way back.** `Runner::crashed` clears the arm's `agent_session` and `queue` in the session file. Its history leaves memory too, so `arm.history` gets `-32004`.
- **A failed start keeps it.** When an arm can't come back, `fail_start` leaves `agent_session` in the file. An arm whose first start fails never had one.
- **`arm.failed` means two things.** A failed turn sends it, and the arm still runs. A crash or a failed start sends it, and the arm is gone. The payload is the same. `state` doesn't help: after a failed first start, the app still holds `running`.
- **The error stays too long.** The app clears it only on `arm.started`. So after a failed turn, the arm shows "Failed" through its next good turns.

What the agents do:

- **ACP:** `session/load` replays the whole conversation. `session/resume` doesn't. The docs don't say what happens to a turn that a crash cut off.
- **Claude Code and Codex** both offer `session/load`. Both save the conversation from your first prompt on, so a crash before it leaves nothing to load. Then Claude Code's adapter answers `-32002`. Codex's passes on Codex's own error, with no clear code.
- **The other shipped agents:** `initialize` says what each can do, as in [ACP client](#acp-client).

### What it does

1. `takod` checks the arm, its worktree, and its agent. If one isn't ready, the call fails and the arm stays failed.
2. It starts the agent and loads the old agent session, the same way an arm comes back after a restart.
3. It starts a new agent session in the same worktree only when there's no old one, the agent can't load or resume, or the agent answers `-32002`. After any other error, the arm fails again and keeps its old agent session. So one bad start never costs the agent its memory.
4. It sends the arm's queue. The turn that failed is first in it.

**When there's no old one:** on a crash, `takod` keeps `agent_session` only if tako loaded it before, or a turn in it sent an update. Otherwise it holds no work, and Codex might have nothing to load.

**The turn that failed** goes back to the front of the `queue`, with the [pause queue's](#pause-queue) rule. If it sent no update, tako sends the same prompt. If it sent one, tako sends "Go on". A new agent session doesn't know the work, so it gets your last prompt, not "Go on". For that, the session file also keeps the prompt. An arm that failed to start keeps its prompt too. An arm that failed between turns sends nothing and waits for you.

| You keep             | How                                                                                                                                                             |
| -------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The transcript       | The agent replays it. The end of the cut-off answer can be missing `[AI INFERRED]`. With `session/resume` or a new agent session, `takod` sends the one it kept |
| The worktree         | Same folder and branch. `takod` changes nothing in it, so uncommitted changes stay                                                                              |
| The model            | The arm's own, from its record in the session file                                                                                                              |
| The mode             | The session's mode now, even if you changed it after the arm failed                                                                                             |
| Always-allow answers | They're rules in tako's list, so they still hold. An open prompt closes, and the agent asks again if it needs to                                                |
| Queued messages      | They stay in the `queue`, in order, after the turn that failed. If the agent is paused, they wait for it                                                        |
| The arm's ID         | Same arm, same chip. `takod` makes a new [MCP token](0007-mcp.md#takos-mcp-server)                                                                              |

**No second writer.** When an adapter dies, a program it started can live on and still write in the worktree. Today `takod` sends no signal once the adapter is gone. It must stop the whole process group on a crash, before the arm can start again.

### Interfaces

One `PROTOCOL` bump covers these:

| Name                                 | Kind         | What                                                                                                                                                                            |
| ------------------------------------ | ------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `arm.start_again`                    | Request      | `arm`. `{}` once the agent starts. `arm.started` or `arm.failed` follows. An arm that already runs gets `{}`, and tries a turn again that [had no copy](0017-no-repo.md#errors) |
| `arm.turn_failed`                    | Notification | The `arm.failed` payload. The turn failed and the arm still runs                                                                                                                |
| `arm.failed`                         | Notification | Now only: the arm is gone. Adds `at`, the time                                                                                                                                  |
| `state` of an arm in `session.get`   | Field        | Adds `failed`                                                                                                                                                                   |
| `failure` of an arm in `session.get` | Field        | The last `arm.failed`, or `null`                                                                                                                                                |
| `goes_on` of an arm in `session.get` | Field        | The arm failed, and its `queue` holds prompts that **Start again** sends                                                                                                        |
| `failure` of an arm in its file      | Field        | The same, with secrets removed. **Start again**, attach, and stop clear it                                                                                                      |

**The app tells them apart by name.** `arm.failed` sets `state` to `failed`, and the error line gets **Start again**. `arm.turn_failed` leaves the arm running, with the composer free and no **Start again**. The next `arm.turn_started` clears its error.

**Nothing starts a failed arm but you.** Opening the session or its transcript doesn't, even with a `queue`. `arm.history` returns what `takod` still holds. `arm.prompt` starts the arm again, and your prompt goes last in the queue.

### When it can't

| Case                                   | What happens                                                                                                                                           |
| -------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------ |
| It fails again                         | A new `arm.failed` replaces the old one. The queue stays. tako never tries again by itself                                                             |
| The agent isn't ready                  | `-32009` with the agent's reason. The arm stays failed                                                                                                 |
| The agent isn't signed in              | The start fails with `-32041`, and the arm shows [the sign-in card](#not-signed-in). If the agent says so only at the prompt, that's `arm.turn_failed` |
| The arm is attached                    | `-32010`. You can attach a failed arm when no prompt waits. That clears the failure, and the arm comes back after the CLI like any other               |
| The worktree is gone                   | `-32004` with `kind: worktree`: "The worktree is gone." and its path. tako doesn't make a new one, as [TDD 0011](0011-git.md#errors) says              |
| `takod` waits to restart               | `-32003`, like `arm.start`                                                                                                                             |
| `takod` restarted after the arm failed | The error and the button come back from the session file. The transcript is empty until you press **Start again**, since tako saves no transcript      |
| `takod` itself crashed during a turn   | As today: the arm is `stopped`, not `failed`, and comes back when you use it. The turn that ran is lost                                                |

### No worktree

When `takod` can't create an arm's worktree, the arm stays in the session as a failed arm. This is issue #159.

- **What you see:** git's message, **Start again**, and **Ask an agent**, like [screen 42](../../design/previews/fix-an-error/42-failed-arm.png). When `takod` can't make the parent folder, the message names that folder.
- **In the session file:** the arm has an entry with no `worktree`, `branch`, or `base`. So it's still there after `takod` or the app restarts.
- **What leaves it out:** the **Diff** and **Files** tabs, the terminal menu, and the pull requests. Another arm can't join it: `arm.start` with its `worktree_of` gets `-32004`, "reader has no worktree."
- **Start again** tries to create the worktree again, from the folder's `HEAD` now, then sends your prompt. A new prompt does the same, and goes last in the queue.
- **`session.delete`** has nothing to remove for it. It still removes the other arms' worktrees.

### Screens

- **Starting again** ([screen 80](../../design/previews/fix-an-error/80-starting-again.png)): a gray box replaces the red one, its buttons go, and the session moves to Running. The box names the turn that failed only when `goes_on` is true. Else it says only "Same worktree, same model." ([screen 108](../../design/previews/fix-an-error/108-starting-again-between-turns.png)). An arm with [no worktree](#no-worktree) gets "New worktree, same model. Then reader gets your prompt."
- **Refused** ([screen 81](../../design/previews/fix-an-error/81-start-again-refused.png)): the first error stays, with the reason under it. When the worktree is gone, **Start again** goes away and **Ask an agent** stays.
- **A new agent session** ([screen 82](../../design/previews/fix-an-error/82-new-agent-session.png)): your last prompt shows again under the line that says so.
- **After `takod` restarted** ([screen 83](../../design/previews/fix-an-error/83-failed-arm-after-restart.png)): a gray line says why the transcript is empty.
- **A failed turn** ([screen 84](../../design/previews/fix-an-error/84-failed-turn.png)): only **Ask an agent**. The arm's dot is green, since the arm still runs.

### Options

| Option                                         | Verdict                                                                        |
| ---------------------------------------------- | ------------------------------------------------------------------------------ |
| **Load the old agent session, else a new one** | **Chosen.** The agent still knows its work. Restore already does most of it    |
| Always a new agent session                     | No: the agent forgets the conversation and reads the code again                |
| A new arm with `worktree_of`                   | No: a second chip and an empty transcript for the same work                    |
| **`arm.turn_failed`**                          | **Chosen.** One name, one meaning                                              |
| A `running` field on `arm.failed`              | No: one name still means two things, and each reader must check the field      |
| **`arm.start_again`**                          | **Chosen.** Only you start a failed arm                                        |
| `arm.history` brings it back, as after restart | No: looking at a failed arm would start it, and it could crash again each time |

### Steps for #144

1. **Two failures.** `arm.turn_failed`, `state: failed`, and `failure` in `session.get` and the session file. The error of a failed turn clears at the next turn. Socket and UI tests.
2. **Keep the way back.** On a crash, stop the process group, keep `agent_session` and the history, and put the turn that failed in the `queue`. Skip failed arms when a session opens. `arm.prompt` brings a failed arm back. Socket tests with the fake agent's `crash` step.
3. **`arm.start_again`.** The checks, load or a new agent session, and the queue. Socket tests: a crash before and after an update, `-32002` and another error on load, a second crash, each refusal, and a `takod` restart.
4. **Mockups:** the [screens](#screens) above. Done.
5. **The button** on the error line, from screen 42, and the new states. UI tests with `FakeTakod`. Then a side-by-side check against screens 42 and 80 to 84 in light and dark, with `make previews`.

Each step also updates the text it changes: [When the agent exits](#acp-client), the [pause queue](#pause-queue) table, [Interfaces](#interfaces), and [Errors](#errors) here, and [TDD 0008](0008-session-view.md#errors).

### Decided

@andresousadotpt decided on 2026-12-21:

1. **Start again goes on by itself.** It sends the turn that failed again.
2. **When the old agent session is gone, it starts a new one at once,** with a line that says so.
3. **A failed arm puts its session in Needs you,** until you press **Start again** or **Stop**. Screen 42 shows it, with "Reader failed". `waits_for` gets a new value, `failed`, last in the order. `arm.stop` takes a failed arm. Step 1 builds this and updates [Session state](#session-state).
4. **A failed turn gets no Try again button.** The arm still runs, so you can write to it.

@andresousadotpt decided on 2026-12-22:

1. **An arm that failed between turns** gets screen 80's gray box with only "Same worktree, same model.", since it has no turn to go on with.
2. **Screen 83 keeps its text,** also when "Start again loads it from the agent" can't come true. If the agent lost its old agent session, the line of screen 82 says so. If the arm never had one, the agent did no work, so only your prompts show again.

@andresousadotpt decided on 2026-12-24:

1. **An arm whose worktree can't be created shows as a failed arm,** with git's message and **Ask an agent**, as in screen 42. It has no worktree, so the right pane leaves that out.
2. **Start again tries to create the worktree again,** then sends your prompt.
3. **Screen 83 keeps its text for this arm too,** also when the agent never started.

## Sources

Read on 2026-12-19.

- `agent-client-protocol` 5.9.0 and `agent-client-protocol-schema` 1.25.0, the crate source: features, stable and unstable methods, `PromptResponse.usage`, `QuotaExceededErrorData`, `ErrorCode::Other`, `AcpAgent`, `ByteStreams`: https://crates.io/crates/agent-client-protocol/5.9.0
- `agent-client-protocol-schema` 1.25.0 on docs.rs, `unstable_*` items: https://docs.rs/agent-client-protocol-schema/1.25.0
- `agent-client-protocol-schema` 1.25.0 features, and the `Usage` type behind `unstable_end_turn_token_usage`: https://docs.rs/crate/agent-client-protocol-schema/1.25.0/features
- ACP session modes, "will be removed in a future version": https://agentclientprotocol.com/protocol/session-modes
- ACP prompt turn, `session/cancel`: https://agentclientprotocol.com/protocol/prompt-turn
- ACP session setup, `session/load`, `session/resume`, `session/close`, `additionalDirectories`: https://agentclientprotocol.com/protocol/session-setup
- ACP session config options, `set_config_option`, `config_option_update`, categories: https://agentclientprotocol.com/protocol/session-config-options
- ACP Rust library: https://agentclientprotocol.com/libraries/rust
- npm registry, `@agentclientprotocol/claude-agent-acp` 0.118.1 and `@agentclientprotocol/codex-acp` 2.16.1, their dependencies and install scripts: https://registry.npmjs.org/@agentclientprotocol/codex-acp/2.16.1
- npm registry, `@openai/codex` 0.178.0 and `@anthropic-ai/claude-agent-sdk` 0.3.347, per-platform packages: https://registry.npmjs.org/@openai/codex/0.178.0
- `npm ci`, the lockfile and `--ignore-scripts`: https://docs.npmjs.com/cli/commands/npm-ci
- Claude Code worktrees, `.claude/worktrees/` and `git worktree lock`: https://code.claude.com/docs/en/worktrees.md
- git worktree: https://git-scm.com/docs/git-worktree
- Both shipped adapters run over ACP: [ADR 0003 spike results](../adrs/0003-agents.md#spike-results)
- The fake agent: [TDD 0004 › Fake agent](0004-tests.md#fake-agent), and `crates/testkit/src/fake_agent/`

Read on 2026-12-30, for [Agents you install](#agents-you-install) and the sign-in commands:

- The ACP registry's list: https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json
- `claude-agent-acp` 0.118.1, `--cli`: https://github.com/agentclientprotocol/claude-agent-acp/blob/v0.118.1/src/index.ts
- `codex-acp` 2.16.1, `cli`: https://github.com/agentclientprotocol/codex-acp/blob/v2.16.1/src/index.ts
- OpenCode, `/connect`: https://opencode.ai/docs/providers.md
- Node 26.15.1 and its checksums: https://nodejs.org/dist/v26.15.1/

Read on 2026-12-21, for [Not signed in](#not-signed-in) and the replay in [Pause queue](#pause-queue):

- `@agentclientprotocol/sdk` 2.15.0, `RequestError.authRequired`: "Authentication required", then `: ` and the details, if any: https://registry.npmjs.org/@agentclientprotocol/sdk/-/sdk-2.15.0.tgz
- `claude-agent-acp` 0.118.1, a failed login at the prompt, and `loadAndReplay`, which sends the whole replay before it answers: https://github.com/agentclientprotocol/claude-agent-acp/blob/v0.118.1/src/v1/acp-agent.ts
- `claude-agent-acp` 0.118.1, the accounts it refuses at the start: https://github.com/agentclientprotocol/claude-agent-acp/blob/v0.118.1/src/startup-failure.ts
- `codex-acp` 2.16.1, `checkAuthorization` at the start, and `loadSessionAndReplayHistoryOnce`, which sends the whole replay before it answers: https://github.com/agentclientprotocol/codex-acp/blob/v2.16.1/src/CodexAcpServer.ts
- `codex-acp` 2.16.1, a rejected login at the prompt: https://github.com/agentclientprotocol/codex-acp/blob/v2.16.1/src/CodexEventHandler.ts

Read on 2026-12-21, for [Start again](#start-again):

- ACP session setup, what `session/load` replays and `session/resume` doesn't: https://agentclientprotocol.com/protocol/session-setup
- ACP schema v1, `-32000` Authentication required and `-32002` Resource not found: https://github.com/agentclientprotocol/agent-client-protocol/blob/main/schema/v1/schema.json
- `claude-agent-acp` 0.118.1, `src/v1/acp-agent.ts`: `loadSession` in `initialize`, `recreateLiveSession` ("Claude Code writes the conversation at the first prompt"), and `sessionNotFound` when there's none: https://github.com/agentclientprotocol/claude-agent-acp/blob/v0.118.1/src/v1/acp-agent.ts
- `codex-acp` 2.16.1, `src/CodexAcpServer.ts` for `loadSession`, `src/CodexAcpClient.ts` ("Codex writes a thread's rollout file on its first user message"), and `src/CodexThreadErrors.ts` ("no rollout found", which `session/load` passes on as is): https://github.com/agentclientprotocol/codex-acp/tree/v2.16.1/src
- The tako code at commit `d4d7f01`: `crates/takod/src/arms/runner.rs`, `arm_methods.rs`, `attach_methods.rs`, `acp/process.rs`, and `crates/app/src/live_sessions.rs`
