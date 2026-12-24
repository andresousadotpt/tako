# Crates

tako's Rust code. One cargo workspace, three programs ([ADR 0002](../docs/adrs/0002-process-model.md)), seven libraries, two test crates ([TDD 0004](../docs/tdds/0004-tests.md#parts)), and one check.

| Folder                          | Crate                | What it is                                                                                                                                                                                                                                                                               |
| ------------------------------- | -------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [takod/](takod)                 | `takod`              | The background daemon. A library with a thin `main`, on tokio ([TDD 0002](../docs/tdds/0002-takod.md))                                                                                                                                                                                   |
| [app/](app)                     | `tako-app`           | The app: the UI, built with GPUI ([ADR 0001](../docs/adrs/0001-app-shell.md))                                                                                                                                                                                                            |
| [cli/](cli)                     | `tako`               | The `tako` CLI                                                                                                                                                                                                                                                                           |
| [protocol/](protocol)           | `tako-protocol`      | What `takod`, the app, and the CLI send each other: messages, method names, error codes, and a small client                                                                                                                                                                              |
| [platform/](platform)           | `tako-platform`      | The platform layer: macOS-only parts, like starting at login, a quit from the Dock, and safe file writes ([ADR 0006](../docs/adrs/0006-system.md)) and the bot sandbox                                                                                                                   |
| [redact/](redact)               | `tako-redact`        | Redaction: one `redact` function that removes secrets from text                                                                                                                                                                                                                          |
| [search/](search)               | `tako-search`        | Search for the command palette: `rank` finds and orders names and file paths, on `frizbee` ([ADR 0021](../docs/adrs/0021-fuzzy-search.md)). `text` finds an exact text or a pattern in a file, on `ripgrep`'s library ([TDD 0015](../docs/tdds/0015-code-intelligence.md#text-search))   |
| [crash/](crash)                 | `tako-crash`         | Crash reports: the panic hook, the report file, **Send**, and the `crash_reports` setting                                                                                                                                                                                                |
| [trace/](trace)                 | `tako-trace`         | `tracing` for the three programs: the filter, the log files, and Tracy in dev builds                                                                                                                                                                                                     |
| [terminal/](terminal)           | `tako-terminal`      | The terminal core: turn a terminal's output into a screen with libghostty-vt, and encode keys ([TDD 0016](../docs/tdds/0016-terminal.md#the-core-interface))                                                                                                                             |
| [testkit/](testkit)             | `tako-testkit`       | Test helpers: `TempHome`, `MemorySecretStore`, `FakeTakod`, the fake agent's script runner, `FakeCli` for `gh` and `glab`, sample tokens, [sample tasks](testkit/fixtures/tasks/README.md), a program run with a time limit, a `git` that ignores your settings, and a small HTTP `post` |
| [integration/](integration)     | `tako-integration`   | The socket tests, the end-to-end test, and the `fake-agent`, `fake-cli`, `fake-language-server`, and `tako-cli` programs. Socket tests run `takod` in the test process on a temp home. The end-to-end test runs the `takod` program                                                      |
| [code-comments/](code-comments) | `tako-code-comments` | The check that fails on code comments. Never shipped                                                                                                                                                                                                                                     |

## takod

`takod::run(config)` runs the daemon until a client calls `takod.stop_all` or `takod.quit_when_idle`. The `main` reads the tako home from `TAKO_HOME`, or uses `~/.tako`. The index cache is `~/Library/Caches/tako`, or `$TAKO_HOME/cache/` when `TAKO_HOME` is set.

| Module                    | Job                                                                                                                                                                                                                                                                                                               |
| ------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `serve`                   | Set up the home, take the lock, create the layout, bind the socket, and accept connections                                                                                                                                                                                                                        |
| `start`                   | The home folder `0700`, the lock `takod.lock`, the socket `takod.sock` `0600`                                                                                                                                                                                                                                     |
| `peer`                    | The peer check: refuse a connection from another user ID                                                                                                                                                                                                                                                          |
| `only_holder`             | Close a new connection when `takod` isn't the only holder of its end ([TDD 0016](../docs/tdds/0016-terminal.md#the-only-holder))                                                                                                                                                                                  |
| `app_check`               | The app check: only the app may call `terminal.*`, `pull_request.edit`, and `pull_request.open` ([TDD 0016](../docs/tdds/0016-terminal.md#the-app-check))                                                                                                                                                         |
| `connection`              | One connection: read lines, check the hello, answer each method                                                                                                                                                                                                                                                   |
| `daemon`                  | What all connections share: sessions, tasks, clients, the drain, and the stop                                                                                                                                                                                                                                     |
| `clients`                 | Each client that said hello. Notifications and `app.*` requests go to apps                                                                                                                                                                                                                                        |
| `sessions`                | Sessions, newest first: session IDs, the session files in `sessions/`, the folder check for `session.open`, and each session's state                                                                                                                                                                              |
| `session_methods`         | Answer `session.get`, `session.add_folder`, and `session.set_model`, send `session.changed`, and find each folder's repo ID and send it to the index                                                                                                                                                              |
| `session_delete`          | Answer `session.delete`: refuse a busy arm, ask about running terminals, files that aren't in git, submodule commits that aren't pushed, and repos whose folder is gone, then end the terminals and the worktrees' language servers, and remove the worktrees, the branches, the tasks, and the session file      |
| `tasks`                   | Each session's newest task, its file in `sessions/<session>/`, and the rules to change its plan. Its public functions are [for the loops](../docs/tdds/0014-plan-compare.md#for-the-loops)                                                                                                                        |
| `task_methods`            | Answer `task.change_plan`, `task.start`, and `task.close_compare`                                                                                                                                                                                                                                                 |
| `framing`                 | Read one line, with the 8 MiB limit                                                                                                                                                                                                                                                                               |
| `params`                  | Read one param, and name it in the `-32602` error                                                                                                                                                                                                                                                                 |
| `secrets`                 | `secret.set`, `secret.check`, and `secret.delete`, on a blocking thread. `secrets::fill` fills `${keychain:…}` only in files in the tako home. `secrets::cache` keeps the store's values for redaction                                                                                                            |
| `layout`                  | The folders and files of `~/.tako` that are missing. Never overwrites a file                                                                                                                                                                                                                                      |
| `atomic`                  | Write a file atomically: a temp file in the same folder, synced, then renamed or linked                                                                                                                                                                                                                           |
| `yaml`                    | The YAML loader: the frontmatter split, `serde-saphyr` with budgets, and errors with line and column                                                                                                                                                                                                              |
| `settings`                | The settings store: read `settings.yaml`, list the changed keys, and write one key with `yaml-edit`                                                                                                                                                                                                               |
| `watcher`                 | Watch `~/.tako` and the library roots with `notify`, debounced 250 ms. Drop paths in `sessions/`, `adapters/`, and `worktrees/`. Send `settings.yaml` changes to the settings store, say when `syntax-themes/` or `repos/` changed, and send every other path to the indexer                                      |
| `storage`                 | Start the watcher, the indexer, and the FileVault check. Answer `settings.*`, `repo.identify`, and `filevault.check`. Run the gate again on open requests when `permissions` changes, and check the language servers when `repos/` changes                                                                        |
| `index`                   | The index cache, SQLite and FTS5, tantivy, and the `takod-index` thread. See [Indexes](#indexes)                                                                                                                                                                                                                  |
| `index_methods`           | Answer `docs.search`, `code.search`, `index.status`, and `index.rebuild`. Send the knowledge library list to the indexer                                                                                                                                                                                          |
| `repo_methods`            | Answer `repo.list` from the session files: each repo with its folders, newest first, and when you last used each folder. See [TDD 0013](../docs/tdds/0013-command-palette.md#takod). Answer `repo.branch` with the branch checked out in a folder                                                                 |
| `repo_id`                 | Turn a folder into its repo ID from the git remote, with `gix-url`                                                                                                                                                                                                                                                |
| `git`                     | Run every `git` call by the same rules: a time limit, no prompts, no lock on a read, and one write at a time per repo. See [Git](#git)                                                                                                                                                                            |
| `git_hosts`               | The `GitHost` trait, its drivers for `gh` and `glab`, and the choice of host. See [Git hosts](#git-hosts)                                                                                                                                                                                                         |
| `repo_folder`             | A repo's settings, remotes, and git host, with `-32026` when the host isn't ready                                                                                                                                                                                                                                 |
| `pull_requests`           | The draft you approve, then commit, push, open, and link. See [Pull requests](#pull-requests)                                                                                                                                                                                                                     |
| `pull_request_methods`    | Answer `pull_request.get`, `pull_request.edit`, and `pull_request.open`                                                                                                                                                                                                                                           |
| `git_host_methods`        | Answer `git_host.check` and `git_host.set`                                                                                                                                                                                                                                                                        |
| `repo_settings`           | Read and write `git` and `language_servers` in `repos/<repo ID>/settings.yaml`, through the settings store                                                                                                                                                                                                        |
| `worktrees`               | Create an arm's worktree and branch, read what changed in it, and watch it. See [Worktrees](#worktrees)                                                                                                                                                                                                           |
| `worktree_methods`        | Answer `worktree.watch`, and turn git's errors into `-32025`                                                                                                                                                                                                                                                      |
| `diff`                    | The diff engine: two texts in, a patch and the changed words out, with `imara-diff`. See [Worktrees](#worktrees)                                                                                                                                                                                                  |
| `diff_methods`            | Answer `diff.get`, from the last 200 diffs or a new one                                                                                                                                                                                                                                                           |
| `story`                   | The diff story, as pure code: check a story file, order a change with no story file, and join the repos. See [Diff story](#diff-story)                                                                                                                                                                            |
| `story_methods`           | Answer `story.get`                                                                                                                                                                                                                                                                                                |
| `filevault`               | Run `fdesetup status` behind the `DiskEncryption` trait, so tests pass a fixed state                                                                                                                                                                                                                              |
| `agents`                  | Agent profiles, adapters, and each agent's state. See [Agents](#agents)                                                                                                                                                                                                                                           |
| `agent_methods`           | Answer `agent.list` and `agent.fetch`, send `agent.changed`, and reload profiles when `agents/` changes                                                                                                                                                                                                           |
| `acp`                     | The ACP client: the agent process, the connection, modes, models, and the permission gate. See [Arms](#arms)                                                                                                                                                                                                      |
| `arms`                    | Each running arm, its history, mode, model, and turn, open permission requests, and the pause queue. See [Arms](#arms)                                                                                                                                                                                            |
| `arm_methods`             | Answer `arm.*`, `session.stop`, and `permission.*`. Stop every arm when `takod` quits                                                                                                                                                                                                                             |
| `comeback_methods`        | Answer `arm.start_again`. Bring an ended arm back, for a queue when its session opens, `arm.history`, or `arm.prompt`. See [Arms](#arms)                                                                                                                                                                          |
| `ask`                     | The first message for **Ask an agent**: `ask::report` fills the facts of an error, `ask::steps` finds an arm's last tool calls, and `ask::template` renders the text                                                                                                                                              |
| `ask_methods`             | Answer `error.ask`: redact the first message, keep it in a new session, and show the session in the app. See [TDD 0010](../docs/tdds/0010-ask-an-agent.md)                                                                                                                                                        |
| `attach_methods`          | Answer `arm.attach`, `arm.cli_started`, and `arm.detach`. Every second, unlock the arms whose agent's CLI ended. See [Arms](#arms)                                                                                                                                                                                |
| `arm_terminal`            | Open an arm's CLI in a terminal, with the arm's environment. Unlock the arm when the CLI ends. After a crash, end a CLI that lost its terminal. See [Terminals](#terminals)                                                                                                                                       |
| `terminals`               | Your shells and the arms' CLIs: open one, own its core, the limit of 50, and how each one ends. See [Terminals](#terminals)                                                                                                                                                                                       |
| `terminal_methods`        | Answer `terminal.*`. Send `terminal.changed` and `terminal.exited`                                                                                                                                                                                                                                                |
| `mcp`                     | tako's MCP server, MCP tokens, the context text, and your MCP servers. See [tako's MCP server](#takos-mcp-server) and [Your MCP servers](#your-mcp-servers)                                                                                                                                                       |
| `mcp_methods`             | Answer `mcp_server.list`, `add`, `remove`, `copy`, `add_to_agent`, `report_sign_in`, `sign_in`, and `reconnect`. Send `mcp_server.changed` when a server, a secret, `mcp.json`, an agent's capabilities, or a sign-in change                                                                                      |
| `mode_methods`            | Answer `session.set_mode`. Read `permission_mode` from `settings.yaml` for a new session, and keep the mode in its session file                                                                                                                                                                                   |
| `trust`                   | Repo trust: hash a session folder's config, compare it with the trust record, and watch it. Check an agent's config in an arm's worktree. See [Repo trust](#repo-trust)                                                                                                                                           |
| `trust_methods`           | Answer `repo_trust.get`, `repo_trust.get_file`, and `repo_trust.set`, send `repo_trust.asked` and `repo_trust.changed`, and apply the profile's `untrusted`. Run the gate again on open requests when a trust state changes. `arm.rs`: the same methods for an arm's worktree, and the checks at start and attach |
| `rules`                   | Permission rules: parse, merge the scopes, split shell commands, and match an action. See [Permission rules](#permission-rules)                                                                                                                                                                                   |
| `bots`                    | tako's sandbox for bots: the policy, the fallback, the wrap, and the watched agent files. See [Bot sandbox](#bot-sandbox)                                                                                                                                                                                         |
| `language_servers`        | Language servers: your choices, program files, the pool, and the open texts. See [Language servers](#language-servers)                                                                                                                                                                                            |
| `language_server_methods` | Answer `language_server.*`                                                                                                                                                                                                                                                                                        |
| `file_methods`            | Answer `file.check`: run each part's check on your files and each folder's. See [TDD 0003](../docs/tdds/0003-storage.md#tako-check). Answer `file.find` with the best files in a session's folders                                                                                                                |
| `text_search_methods`     | Answer `file.search_text`, and send `file.text_found`. One search per connection: a new one cancels the old one. `files::text_search` reads the files, with up to 4 threads, and gives the lines in order. See [TDD 0015](../docs/tdds/0015-code-intelligence.md#text-search)                                     |
| `files`                   | The file finder: rank the paths of several folders with `tako-search`. `walk` lists up to 500,000 files per folder, not hidden or ignored. `lists` keeps each list in memory, walks again after 10 seconds, and drops it 5 minutes after its last use. See [TDD 0013](../docs/tdds/0013-command-palette.md#takod) |
| `rule_methods`            | Answer `permission_rule.list`, `permission_rule.add`, and `permission_rule.remove`                                                                                                                                                                                                                                |
| `model_settings`          | Find each arm's model setting: the first level that sets `model`, then the agent check. Read `model` from `settings.yaml`. `offer.rs` splits a profile's `models` into offered and grayed out                                                                                                                     |

## Indexes

The `index` module builds the search indexes in the index cache ([TDD 0003](../docs/tdds/0003-storage.md#the-cache)). Every row comes from a file, so `takod` can always build them again.

| File           | Job                                                                                               |
| -------------- | ------------------------------------------------------------------------------------------------- |
| `cache.rs`     | The cache folder, its `version` file, and the swap after a rebuild                                |
| `database.rs`  | Open SQLite with the pragmas, and run the migrations in `migrations/`                             |
| `store.rs`     | The writer side: every SQLite write, and the tantivy writer                                       |
| `live.rs`      | The search side: a pool of read-only connections and the tantivy reader                           |
| `worker.rs`    | The `takod-index` thread: jobs in batches, walks, the library list, folder moves, and the rebuild |
| `indexer.rs`   | Index one path: skip it, update it, or remove it, by size, modified time, and `blake3` hash       |
| `docs.rs`      | Which files under `~/.tako` are docs, and their kind, bot, repo, title, and frontmatter fields    |
| `chunks.rs`    | Cut code into 60-line chunks, with their `blake3` IDs and language                                |
| `code.rs`      | The tantivy schema, writer, reader, and query                                                     |
| `tokenizer.rs` | The code tokenizer: words, then `camelCase` parts, then lowercase                                 |
| `search.rs`    | The `docs.search` and `code.search` queries                                                       |
| `walk.rs`      | List a root's files with `ignore`                                                                 |
| `folders.rs`   | Move `repos/<ID>/` and `memory/<ID>/` when a folder's repo ID changes                             |
| `report.rs`    | Each root's state for `index.status`, and the `index.progress` notifications                      |

Tests point the cache at a temp folder with `config.cache`, or leave it in the temp home.

## Agents

The `agents` module loads [agent profiles](../docs/adrs/0003-agents.md#agent-profiles) and gets each agent ready to start ([TDD 0005](../docs/tdds/0005-agents.md#agent-profiles)). tako's code never names an agent.

| File           | Job                                                                                                                                                          |
| -------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `profile.rs`   | Parse a profile: `shown_name`, `start`, `lock`, `version_args`, `efforts`, `modes`, `isolate`, `requests`, `deny`, `sandbox`, `untrusted`, and `repo_config` |
| `requests.rs`  | The profile's `requests`: JSON Pointers to a command, URL, host, or MCP tool, and their check                                                                |
| `deny.rs`      | Turn deny rules into the profile's `deny` form, past git's own options when the profile has `run_any`, and the warning when some don't reach the agent       |
| `delivery.rs`  | Add a profile's `meta`, `args`, and `env`, like `sandbox.on` or `untrusted`, to a start plan                                                                 |
| `shipped.rs`   | The shipped profiles and their lockfiles, built into `takod` from [takod/agents/](takod/agents)                                                              |
| `load.rs`      | Load the shipped profiles, then yours from `~/.tako/agents/`. Yours win on the same name. Check your files for `tako check`                                  |
| `env.rs`       | Read your login shell's `PATH` once, with a 3-second limit, and find programs on it                                                                          |
| `adapter.rs`   | Fetch an npm adapter into `~/.tako/adapters/<package>@<version>/`, check its SHA-256, and install it                                                         |
| `installer.rs` | The `Installer` trait. `NpmInstaller` runs `curl` for the tarball and `npm ci --ignore-scripts`                                                              |
| `manifest.rs`  | The `blake3` hash of every installed file, in `.tako-manifest.json`, and the check at each start                                                             |
| `start.rs`     | The start plan: the program, its args, `PATH`, and `_meta`. It runs the checks first                                                                         |
| `status.rs`    | Each agent's state for `agent.list`, and the version its command prints, with a 2-second limit                                                               |
| `run.rs`       | Run a program with a time limit, and keep what it printed                                                                                                    |

- **Your files.** A profile that doesn't parse, or two files with one `name`, show as `broken` with the reason. An unknown field is an error, so a typo shows its line. `lock` names a file next to the profile, like `codex.lock.json`.
- **The agent's own sandbox.** Every arm starts with the profile's `sandbox.on`, through `arm_methods`. With no `sandbox` field, tako sends nothing.
- **The check at each start.** `Agents::start_plan` hashes the installed files and compares them with the manifest. A command with `sha256` gets the same check. A failed check marks the agent `broken` until a later check passes, its profile changes, or a new fetch passes.
- **Speed.** `codex-acp` 2.16.1 installs about 380 MB, and a full check takes about 210 ms in a release build. So `takod` keeps each file's hash in memory, by size and modified time. The first check after `takod` starts hashes every file.
- **Tests.** No test calls npm or the network. Unit tests and socket tests pass their own `Installer`, which writes a tarball fixture. `config.agent_env` and `config.shipped_agents` set the `PATH` and the shipped profiles.

## Arms

An arm runs one agent process over ACP ([TDD 0005](../docs/tdds/0005-agents.md#acp-client)). `arm.start` picks the repo and builds the start plan, then a runner task creates the worktree and owns the arm until it stops.

| File                    | Job                                                                                                                                                                  |
| ----------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `acp/process.rs`        | Spawn the agent with `tokio::process` in its own process group. Keep the last 64 KiB of stderr. Stop it                                                              |
| `acp/group.rs`          | An agent's process group: signal it only while `takod` holds its ID, and stop what the agent left running                                                            |
| `acp/inherited.rs`      | Give the agent only its three streams, and no other open file of `takod`                                                                                             |
| `acp/leader.rs`         | Wait for the agent to exit, and keep it as a zombie so its ID isn't used again                                                                                       |
| `acp/pipe.rs`           | Turn tokio's pipes into the `futures` reader and writer that the crate's `ByteStreams` takes                                                                         |
| `acp/client.rs`         | `initialize` with `session.notices`, the agent session calls, cancel, close. Pass updates on as raw JSON                                                             |
| `acp/mode.rs`           | Map a permission mode to the agent's own value, check the agent lists it, and read the agent's changes                                                               |
| `acp/model.rs`          | Find the agent's `model` and `thought_level` options by category, and read their values                                                                              |
| `acp/permission.rs`     | The `PermissionGate` trait. `RuleGate` answers from your rules and asks you about the rest                                                                           |
| `acp/request.rs`        | Read a permission request into actions: ACP's `kind` and `locations`, then the profile's `requests`                                                                  |
| `arms/runner.rs`        | One arm's life: set up, prompts one at a time, updates, permission requests, cancel, stop, and crash                                                                 |
| `arms/push_guard.rs`    | The git setting that makes an arm's push fail                                                                                                                        |
| `arms/gate.rs`          | The arm's rules, cached until a rule file changes, the deny rules it hands the agent at the start, and the rules **Always allow** offers                             |
| `arms/modes.rs`         | The arm's mode: the header switch, a switch that waits for the turn end, and the agent's changes                                                                     |
| `arms/model.rs`         | Set the arm's model, then its effort, read both back, keep the efforts each model lists, and build `arm.model`                                                       |
| `arms/batch.rs`         | Join an arm's text chunks and send them at most every 50 ms                                                                                                          |
| `arms/permissions.rs`   | Open permission requests until you answer, or a cancel or stop answers `cancelled`                                                                                   |
| `arms/redaction.rs`     | Redact each `arm.update` and each permission prompt's tool call and options before the app gets it                                                                   |
| `arms/failure.rs`       | Build `arm.failed` and `arm.turn_failed`: the redacted message, the last stderr lines, and the time                                                                  |
| `arms/pause.rs`         | Read a rate-limit error, and the pause queue per agent: wait, release one, then the rest 2 seconds apart                                                             |
| `arms/queued.rs`        | A prompt in an arm's `queue`: yours, one to send again, or tako's "Go on"                                                                                            |
| `arms/comeback.rs`      | The transcript of an arm that comes back: the agent's replay or the one `takod` kept, then the waiting prompts                                                       |
| `arms/workplace.rs`     | Create or join the arm's worktree, and keep its entry, with or without a worktree, and its agent session ID in the session file                                      |
| `arms/agent_session.rs` | Check an agent session ID: which characters it holds, and how long it is                                                                                             |
| `arms/temp.rs`          | The arm's temp folder, `$TMPDIR/tako/arms/<arm>/`, mode `0700`. Deleted when the arm stops                                                                           |
| `arms/attach.rs`        | The attach lock: who holds each attached arm, and what may unlock it: a connection, a terminal, or the cleanup after a crash. A prompt to a locked arm gets `-32010` |
| `arms/holder.rs`        | Who holds an attach lock: the process ID and the start time of `tako` and of the agent's CLI. A CLI in a tako terminal has its own field. Tell whether they ended    |

- **Stop order.** `session/cancel`, up to 2 seconds for the turn to end, `session/close` when the agent has it, then close stdin, and SIGINT, SIGTERM, and SIGKILL to the process group, 2 seconds apart. Then SIGTERM and SIGKILL to what the agent left running. When `takod` quits, it skips `session/close` and keeps the arm in the session file.
- **Worktrees.** An arm runs in its own worktree, `~/.tako/worktrees/<repo ID>/<session>/<arm>`, on the branch `tako/<session>/<arm>`. Arms that share a worktree take turns: one turn at a time.
- **Attach.** `arm.attach` refuses with `-32015` until you trust the arm's repo. Then it locks the arm, then the runner closes the agent session and stops the agent, but keeps `agent_session`. The profile's `attach` is split on spaces, and `{session}` becomes the agent session ID. The profile's `attach_trusted` args follow, with `{quoted_worktree}` filled in. The CLI prints the profile's `attach_note`, and sends the process ID of the agent's CLI with `arm.cli_started`. The lock is in the session file, and lasts while that process runs. `platform/src/running.rs` looks up a process: its start time and its parent, on macOS only. The next `arm.prompt` starts the agent again with `session/load` or `session/resume`.
- **Restore.** When a session opens, only arms with a `queue` that didn't fail come back. Every other arm with an `agent_session` stays `stopped` until `arm.history` or `arm.prompt` brings it back. A failed arm waits for `arm.start_again` or `arm.prompt`. If it has no worktree, it gets one then.
- **A failed arm.** On a crash, `daemon/arm_records.rs` writes the arm's `queue`, `agent_session`, and failure in one step. It also lets one caller at a time bring an arm back, so two never start the same arm.
- **Running arms.** `takod.status` counts an arm only while it's in a turn, so a restart waits for turns, not for idle arms.
- **Rate limit.** A turn that fails on a rate limit goes back to the pause queue. The arm sends `arm.turn_ended` with the stop reason `queued`, then `arm.paused`, so `in_turn` is false while it waits. `arm.turn_started` comes when `takod` sends the queued prompt to the agent.
- **Tests.** `acp/client.rs` runs `fake_agent::serve` over an in-memory pipe. [integration/tests/arms.rs](integration/tests/arms.rs) runs the `fake-agent` program through a profile, over the socket. [integration/tests/sessions.rs](integration/tests/sessions.rs) runs arms in temp git repos: worktrees, two repos in one session, and the restore after a restart, where only the arm you open or prompt starts its agent. [integration/tests/no_worktree.rs](integration/tests/no_worktree.rs) makes the worktrees folder read-only, and checks the failed arm: after a restart, on **Start again**, and when you delete its session. [integration/tests/models.rs](integration/tests/models.rs) checks which level's model each arm runs on, an unknown model, an effort fallback, the efforts in `agent.list` from the profile and from the agent, and the restore. [integration/tests/attach.rs](integration/tests/attach.rs) runs `tako attach` with a shell script as the agent's CLI, which records its args and folder. [integration/tests/attach_lock.rs](integration/tests/attach_lock.rs) runs `tako attach` as its own process, with the `attach-arm` program. It checks the lock when `tako` ends, when `takod` restarts, and when macOS uses a process ID again. [integration/tests/failed_arm.rs](integration/tests/failed_arm.rs) checks a failed arm: its error in `session.get` and the session file, **Needs you**, a restart, and `arm.stop`. [integration/tests/kept_prompts.rs](integration/tests/kept_prompts.rs) checks that no prompt gets lost, in a crash, a failed start, or a restart, and that no program outlives a failed arm. [integration/tests/start_again.rs](integration/tests/start_again.rs) checks `arm.start_again`: load, a new agent session, a second failure, many presses at once, each refusal, and a restart. All use the harness in `integration/src/arms.rs`, and `integration/src/one_agent.rs` adds one fake agent whose script changes between restarts.

## Git

Every `git` call in `takod` goes through the `git` module ([TDD 0011](../docs/tdds/0011-git.md#git-module)).

| File             | Job                                                                                                                   |
| ---------------- | --------------------------------------------------------------------------------------------------------------------- |
| `git.rs`         | `Git`: `read` and `write`, with your `PATH`, with prompts and `fsmonitor` off, and without an inherited `GIT_DIR`     |
| `process.rs`     | Run a program in its own process group, and stop the whole group at the time limit                                    |
| `writes.rs`      | One write at a time per repo. Worktrees of one repo share the lock                                                    |
| `fields.rs`      | Split and join NUL-separated text                                                                                     |
| `status.rs`      | Parse `git status`: the head, each file that isn't committed, and the ignored files when asked                        |
| `submodules.rs`  | List the submodules checked out in a worktree, and the commits in submodules that aren't pushed                       |
| `changes.rs`     | Parse `git diff`: each file since a commit, with its counts. New files go in a copy of the index                      |
| `unpushed.rs`    | The commits no remote has, and the lines they and the uncommitted files add                                           |
| `patch.rs`       | Read the added lines of a patch, each run with its file, line, and commit. Ask git for the lines added since a commit |
| `commit.rs`      | Commit everything in a worktree, and read its head and branch                                                         |
| `push.rs`        | Push one commit to one branch, never with force, and tell a rejected push from another failure                        |
| `hooks.rs`       | Turn git hooks off, and find whether a repo has one that would run                                                    |
| `lfs.rs`         | Find Git LFS files, and push them                                                                                     |
| `lfs_server.rs`  | Read which server gets the Git LFS files, from the same settings as `git-lfs`                                         |
| `remote_head.rs` | A remote's default branch, and how many commits it lacks                                                              |
| `ignored.rs`     | Ask git whether it ignores every path in a list                                                                       |
| `attributes.rs`  | Ask git which files `.gitattributes` marks as generated, or as not generated                                          |
| `objects.rs`     | Read a file as it was in a commit, and check whether a file has a git filter                                          |

- **A locked index.** When git says `index.lock` exists, a write tries again for 2 seconds.

## Git hosts

`takod` reads and opens pull requests through the `git_hosts` module ([TDD 0011](../docs/tdds/0011-git.md#git-host-layer)).

| File           | Job                                                                                                                                  |
| -------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| `git_hosts.rs` | The `GitHost` trait and its types                                                                                                    |
| `cli.rs`       | `HostCli`: run a CLI with a time limit, outside any repo, with prompts off. Redact its errors                                        |
| `github.rs`    | The `gh` driver                                                                                                                      |
| `gitlab.rs`    | The `glab` driver                                                                                                                    |
| `repo_host.rs` | Find the base remote and the remote to push to, and the host and project in each URL. `ssh -G` turns an SSH alias into the real host |
| `response.rs`  | Split what `api --include` prints into the status, the ETag, and the body                                                            |
| `text.rs`      | `HostText`: a text to show, redacted, and the exact one to send back. A debug print shows only the first                             |

- **No token.** The CLIs keep the logins. `takod` never asks for a token, and never stores one.
- **Tests.** [integration/tests/git_hosts.rs](integration/tests/git_hosts.rs) runs the same tests on both drivers, with [recorded output](../docs/tdds/0004-tests.md#recorded-gh-and-glab). [integration/tests/git_host_check.rs](integration/tests/git_host_check.rs) calls both methods over the socket.

## Pull requests

The `pull_requests` module pushes and opens what you approve ([TDD 0011](../docs/tdds/0011-git.md#push-and-pull-requests)).

| File        | Job                                                                                                        |
| ----------- | ---------------------------------------------------------------------------------------------------------- |
| `store.rs`  | Each session's saved state, the revision of its draft, the secrets you passed, and the lock of a run       |
| `file.rs`   | Read and write `pull-requests.yaml`                                                                        |
| `draft.rs`  | Read every worktree and its remotes, and build the draft                                                   |
| `order.rs`  | The merge order: yours, then the story's repo order                                                        |
| `lfs.rs`    | Which server gets the large files of this push: the branch's place, another one, or one `takod` can't tell |
| `scan.rs`   | Find possible secrets in the added lines. An ID per secret, with a random key, so it says nothing about it |
| `open.rs`   | The checks before the first step: the revision, the summary, the arms, the hosts, and the secrets          |
| `merged.rs` | Ask the host if a pull request is merged                                                                   |
| `send.rs`   | The steps: commit, push, open, and link, each for every repo before the next                               |
| `body.rs`   | A pull request's text: your summary, then the repo's part of the story                                     |
| `links.rs`  | The block that links the pull requests, and how it replaces itself                                         |

- **Tests.** [integration/tests/pull_requests.rs](integration/tests/pull_requests.rs) runs two repos with bare repos on disk as remotes, and the fake `gh` and `glab`: linked pull requests, a rejected push, a second pull request that fails, a possible secret, one that a hook adds to the commit, the progress of each repo, new work after a merge or a close, a repo you take back later, a remote with two push URLs, a Git LFS server of its own, and a CLI that's missing or signed out. Nothing leaves your Mac.

## Worktrees

The `worktrees` module holds each arm's worktree ([TDD 0011](../docs/tdds/0011-git.md#changed-files)).

| File              | Job                                                                                                                                          |
| ----------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| `worktrees.rs`    | Name, create, and lock a worktree, and remove what a failed try made                                                                         |
| `reading.rs`      | Read what changed since the base: committed, not committed, and new files                                                                    |
| `snapshot.rs`     | Compare a reading with the last one, and give each change a higher revision                                                                  |
| `watch.rs`        | Watch a worktree and its git folder, and drop events for files git ignores                                                                   |
| `live.rs`         | Keep each worktree's last good snapshot and whether its reads fail now, and send `worktree.changed` to the connections that show the session |
| `follow.rs`       | Pick which worktrees to follow, and read each one again after a hint, or every 2 seconds while its reads fail                                |
| `file_diff.rs`    | Read both texts of a changed file for the `diff` module, or say why there's no text                                                          |
| `handoffs.rs`     | Make the handoff folder with its `.gitignore`, only inside the worktree. Read its story file                                                 |
| `story_inputs.rs` | Read what the diff story needs: the story file, which changed files are generated, and their names                                           |
| `story_names.rs`  | Read the names in each changed file, within the limits, and keep them until the file changes                                                 |
| `stories.rs`      | Keep each worktree's change and each session's last diff story, and send `story.changed` when the story is new                               |
| `place.rs`        | Check that a worktree is in the session's own folder, with no symlink on the way                                                             |
| `record.rs`       | Find what git keeps about a worktree whose folder is gone                                                                                    |
| `loss.rs`         | List what a removal would lose, or say that the repo's folder is gone                                                                        |
| `remove.rs`       | Remove a worktree and its merged branch, and list the branches it keeps                                                                      |

- **Which ones:** the worktrees of arms in a turn, and of each session that a connection watches with `worktree.watch`.
- **Tests.** Unit tests run real `git` in temp repos. [integration/tests/worktrees.rs](integration/tests/worktrees.rs) checks over the socket that an edit arrives in under a second, that an ignored file sends nothing, the polling, `diff.get`, and `session.delete`. [app/tests/diff_patch.rs](app/tests/diff_patch.rs) checks that the app's diff view reads each patch.
- **Speed.** `make check-speed` runs [takod/examples/diff-speed.rs](takod/examples/diff-speed.rs): the median time to compare a 10,000-line file.

## Diff story

The `story` module orders a change ([TDD 0011](../docs/tdds/0011-git.md#the-diff-story)). It reads no files and runs no `git`. The [`worktrees`](#worktrees) module gives it each change.

| File            | Job                                                                                               |
| --------------- | ------------------------------------------------------------------------------------------------- |
| `story.rs`      | Order each worktree's change, and join them: all the main changes, then all the side effects      |
| `file.rs`       | Parse a story file, up to 64 KB. Redact and cut its texts                                         |
| `check.rs`      | The story check: place each changed file once, where the story file puts it                       |
| `no_file.rs`    | Order a change with no story file                                                                 |
| `names.rs`      | Count the changed files that use a name of each file. `names/grammar.rs` finds the names on macOS |
| `shown_last.rs` | Say which files are tests, lockfiles, or generated                                                |
| `why.rs`        | One why for all repos, or one per repo when they differ                                           |

- **Tests.** Unit tests cover each rule. `random_tests.rs` makes 3,000 random changes and story files, and checks that every changed file shows once. [integration/tests/stories.rs](integration/tests/stories.rs) checks `story.get` and `story.changed` over the socket.

## Permission rules

The `rules` module holds the [permission rules](../docs/adrs/0013-permission-modes.md#rules) and matches an action against them ([TDD 0006](../docs/tdds/0006-gates.md#rules)). Only `load.rs`, `repo.rs`, and `write.rs` read or write files.

| File                 | Job                                                                                                                  |
| -------------------- | -------------------------------------------------------------------------------------------------------------------- |
| `rule.rs`            | Parse one rule into its type: `run`, `edit`, `read`, `fetch`, or `mcp`                                               |
| `shell.rs`           | The shell splitter: split on `&&`, `;`, `\|`, and the rest, drop wrappers like `timeout`, and say when it gives up   |
| `shell/tokenizer.rs` | Read a line into commands and words: quotes, escapes, separators, and redirects. It gives up on a redirect to a file |
| `scope.rs`           | Merge the shipped, global, and repo scopes. `drop` works only in the global file                                     |
| `shipped.rs`         | The shipped deny rules from [ADR 0014](../docs/adrs/0014-trust-sandbox.md#only-takod-pushes)                         |
| `paths.rs`           | Expand a path rule from your home, as written, or from each root. Resolve symlinks in a request's path               |
| `set.rs`             | Compile the merged rules once, then decide: deny, then ask, then allow                                               |
| `action.rs`          | One action from a request: a command, an edit, a read, a fetch, an MCP tool, a mode change, or unknown               |
| `git.rs`             | Drop git's own options before its command, so a deny or ask rule matches `git -C . push`. Allow rules don't use it   |
| `nested.rs`          | Take a line the splitter gave up on apart: a quoted text or a `$(…)` becomes one word and a line of its own          |
| `load.rs`            | Read the global rules from `settings.yaml` and each repo's `.tako/permissions.yaml`, and cache the compiled set      |
| `repo.rs`            | Read the rules file of each `trusted` folder, and update the trust record when tako writes a rule there              |
| `write.rs`           | Add or remove one rule in a rule list, and in a repo's `.tako/permissions.yaml`, with comments kept                  |
| `check.rs`           | Check `settings.yaml` and each folder's `.tako/permissions.yaml` for `tako check`, trusted or not                    |
| `suggest.rs`         | The rules **Always allow** offers: one per action no allow rule covers yet, like `run(npm test *)`                   |

- **Fail closed.** A command the splitter gives up on matches no allow rule. A deny rule that doesn't parse makes every action of its type ask.
- **Tests.** Unit tests cover each rule type, the shell table in TDD 0006, scope merge, and the shipped rules. [integration/tests/rules.rs](integration/tests/rules.rs) runs the fake agent's `ask_permission` through a profile with `requests`, in each mode. [integration/tests/e2e.rs](integration/tests/e2e.rs) answers prompts from a global and a repo rule in a whole session through the `takod` program.

## tako's MCP server

`takod` serves tako's MCP server on `http://127.0.0.1:<port>/mcp`, on a port the OS picks at each start ([TDD 0007](../docs/tdds/0007-mcp.md#takos-mcp-server)). `rmcp`'s `StreamableHttpService` answers MCP, and `hyper` runs it.

| File             | Job                                                                                                                |
| ---------------- | ------------------------------------------------------------------------------------------------------------------ |
| `mcp/server.rs`  | Bind the listener after the socket, run each connection with `hyper`, check each request, then hand it on          |
| `mcp/check.rs`   | The checks, in order: `Host` is `127.0.0.1:<port>` or `localhost:<port>`, no `Origin`, a live `Bearer` token       |
| `mcp/token.rs`   | Make an MCP token: 32 random bytes, base64url. Keep only its SHA-256, compare in constant time, end it             |
| `mcp/handler.rs` | The `rmcp` handler. `initialize` and `server/discover` return the token's context text as instructions             |
| `mcp/tools.rs`   | `search` and `read` for arms. `search` carries the profile's `search_tool_meta` in `_meta`                         |
| `mcp/output.rs`  | Cut each result at 8,000 characters, with a note on how to get the rest                                            |
| `mcp/context.rs` | The context text: the key line, then the names of the linked library sources, under 1,000 characters               |
| `mcp/entry.rs`   | What an agent session call carries: tako's entry with a new token, the `systemPrompt` append, and the text to save |

- **Who gets it.** Every arm. An agent that lists `mcpCapabilities.http` gets the http entry. Any other agent gets `tako mcp relay --http`, with the token in `TAKO_MCP_HEADERS`. The `systemPrompt` goes only to an agent that lists `sessionCapabilities.systemPrompt`.
- **Mode.** No protocol sessions and JSON replies (`legacy_session_mode` off, `json_response` on), so the server keeps no state per agent. It serves MCP 2026-07-28 and older clients that send `initialize`.
- **Arms only.** An arm's `search` covers notes and knowledge files, never bot memory. `read` takes a path in a library root, or a note or knowledge file in `~/.tako`.
- **Same text after a restart.** The runner saves the context text in the arm's `context` field in the session file. A restored arm sends that text again on `session/load` or `session/resume`, with a new MCP token.
- **When a token ends.** When the agent process ends: the arm stops, crashes, or fails to start, or `takod` quits. A later request with it gets 401.
- **Tests.** Unit tests call the checks and the whole pipeline on in-memory requests. [integration/tests/mcp.rs](integration/tests/mcp.rs) reads the token the `fake-agent` got from its request log, calls `search` over HTTP, stops the arm, and gets 401.

## Your MCP servers

`takod` sends your MCP servers to every agent, after tako's own entry, on `session/new`, `session/load`, and `session/resume` ([TDD 0007](../docs/tdds/0007-mcp.md#the-server-list)).

| File                    | Job                                                                                                                    |
| ----------------------- | ---------------------------------------------------------------------------------------------------------------------- |
| `mcp/list.rs`           | Read and check `~/.tako/mcp.json`, then each session folder's `.agents/mcp.json`. Your global server wins a name clash |
| `mcp/problems.rs`       | Check each server and its `${keychain:…}` values for `tako check`                                                      |
| `mcp/deliver.rs`        | Turn the list into one agent's ACP `mcpServers`: transports from `mcpCapabilities`, absolute paths, `secrets::fill`    |
| `mcp/yours.rs`          | Add your servers to an agent session call, and build what `mcp_server.list` returns, without reading a secret          |
| `mcp/seen.rs`           | Each agent's last `mcpCapabilities`, from its last `initialize`, in memory                                             |
| `mcp/relay.rs`          | The stdio entry that runs `tako mcp relay`: its args, and its env with the headers and the sign-in report variables    |
| `mcp/sign_in_needed.rs` | Each server and agent whose relayed server asked for sign-in, in memory, until that agent relays it again              |
| `mcp/edit.rs`           | Add or remove one server in an `mcp.json` file, atomically. Keys keep their order                                      |
| `mcp/found.rs`          | Read servers from agents' own files, from the profile's `mcp_config`, in JSON or TOML                                  |
| `mcp/agent_add.rs`      | **Add to an agent**: run the profile's `mcp_add` or `mcp_add_http` as a program with arguments, not through a shell    |
| `mcp/sign_in.rs`        | Each URL elicitation an agent sent, in memory: its link, its state, and the answer it waits for. Only `https://` opens |
| `mcp/asked.rs`          | Keep an agent's URL elicitation, name its server, and send `mcp_server.sign_in_asked` and `mcp_server.signed_in`       |
| `mcp/reconnect.rs`      | **Sign in again**: a short agent session in the tako home that sends the profile's `mcp_reconnect`                     |

- **Relayed, not left out.** An sse server for an agent without sse, or an http server for an agent without http, goes out as `tako mcp relay`. `Config::tako_cli` is the `tako` program next to `takod`. Tests pass the `tako-cli` test program.
- **Left out, never failed.** A server tako can't send is left out, like a missing command, and its row in `mcp_server.list` says why. The agent session still starts.
- **Repo files.** A repo's servers go out only while you trust the repo. A repo file can't use Keychain values: `secrets::fill` refuses them, and so does `mcp_server.add` for a repo. A repo write records itself in the trust record first, like a permission rule, and gets `-32015` in a repo you don't trust.
- **Before the first start.** Until an agent starts, its column on each row is `unchecked`.
- **Copy to tako.** `mcp_server.copy` moves each `env` or `headers` value that redaction matches into the Keychain, named `{server}-{field}`. The file gets `${keychain:…}`.
- **Add to an agent** refuses a server with a Keychain value, and a server with `env` or `headers`: `mcp_add` can't pass them.
- **Sign in.** `takod` offers URL elicitation in `initialize`. An agent's `elicitation/create` waits until you answer `mcp_server.sign_in`, or the arm stops. A link that isn't `https://` can only be declined.
- **Tests.** Unit tests in each file use temp folders, a fake `PATH`, and the memory secret store. [integration/tests/mcp_sign_in.rs](integration/tests/mcp_sign_in.rs) runs the fake agent's `elicit_url`: accept, decline, a link that isn't `https://`, and `mcp_server.reconnect`. [integration/tests/mcp_servers.rs](integration/tests/mcp_servers.rs) reads the `mcpServers` the `fake-agent` got from its request log: the merge, trust, Keychain values, relayed sse and http servers, the sign-in row, the Add flow and its rollback, **Add to an agent**, and **Copy to tako**. [integration/tests/mcp_relay.rs](integration/tests/mcp_relay.rs) runs `tako mcp relay` against small sse and streamable HTTP servers from `integration/src/remote_mcp.rs`, on 127.0.0.1.

## Repo trust

A repo's config runs only after you trust it ([TDD 0006](../docs/tdds/0006-gates.md#repo-trust)). The config is `.agents/mcp.json`, every file in `.tako/`, and the paths in each profile's `repo_config`, read from the session folder. When an agent starts, tako also checks that agent's `repo_config` in the arm's worktree.

| File                | Job                                                                                                                                                                                                                                                                                              |
| ------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `trust/files.rs`    | Find the config files, tako's and each agent's, and name the agents that load each one. Follow a link to a folder in the repo. List a link out of the repo by where it leads. Skip a link loop. Hash a file over 1 MiB in parts, without its text. Stop at 10,000 files and folders, or at 1 GiB |
| `trust/links.rs`    | A link out of the repo: where it leads, its hash, its text for the prompt, and the links on the way. Whether tako ignores one of its own files                                                                                                                                                   |
| `trust/digest.rs`   | The `blake3` hash of each file, and the digest of the sorted paths and hashes                                                                                                                                                                                                                    |
| `trust/record.rs`   | `repos/<repo ID>/trust.yaml` and the copies in `trusted/`. `record_own_write` for a file tako wrote for you                                                                                                                                                                                      |
| `trust/check.rs`    | The state, `none`, `untrusted`, `trusted`, or `changed`, and what `repo_trust.get` returns                                                                                                                                                                                                       |
| `trust/summary.rs`  | What each tako file would run, for the prompt. An agent's file shows as text                                                                                                                                                                                                                     |
| `trust/diff.rs`     | The line diff against the trusted copy, with 3 lines around each change                                                                                                                                                                                                                          |
| `trust/change.rs`   | One changed file for the prompt: new, changed, or removed, its diff, and its line counts                                                                                                                                                                                                         |
| `trust/shown.rs`    | The text the prompt shows: the first 10 lines, long lines in parts of 500 characters, and control characters as symbols                                                                                                                                                                          |
| `trust/history.rs`  | `trusted-before.yaml`: the last 20 hashes you trusted per file, and a copy of each                                                                                                                                                                                                               |
| `trust/worktree.rs` | The record of one worktree, which files pass there, and what you trusted there                                                                                                                                                                                                                   |
| `trust/watch.rs`    | Watch each session folder, and pass on changes in `.tako/`, `.agents/mcp.json`, each profile's `repo_config`, the folders their links point to, and each link on the way out of the repo                                                                                                         |

- **When.** After `session.open` and `session.add_folder` return, on a blocking thread. An arm that comes back, after a restart or after `arm.detach`, waits for the check.
- **Untrusted.** An arm starts with the profile's `untrusted` when any folder of its session is `untrusted` or `changed`, or not checked yet. `{folder}` stands for each of those folders. A folder with no config at all, `none`, counts as trusted. `agents/delivery.rs` adds it. The arm's worktree counts too, when its config isn't what you trusted or its repo isn't `trusted`. An agent with no `untrusted` doesn't start: the arm fails with `-32015`.
- **Profiles change.** When a profile changes, `trust_methods::check_known` checks every known folder again, since its `repo_config` may have changed.
- **Tests.** Unit tests in each file use temp folders and the memory secret store. [integration/tests/trust.rs](integration/tests/trust.rs) opens a temp repo with a stdio server: the prompt, the `untrusted` `_meta` on `session/new`, trust, a changed file with its diff, and a refused digest. It also opens a repo with only `.claude/settings.json` in the fake profile's `repo_config`, and a repo with no config, which gets no prompt and no `untrusted`. Another links `.claude/skills` to `../.agents/skills` and changes a skill. Another links it out of the repo and changes a link on the way. Another uses Claude Code's shipped `repo_config` and changes a script in `.claude/hooks/`. Two tests copy each shipped profile's `untrusted` into the fake profile: Claude Code's `_meta` and Codex's `CODEX_CONFIG`, read through the fake agent's `log_env`, reach the agent until trust, and not after. [integration/tests/worktree_trust.rs](integration/tests/worktree_trust.rs) puts another hook in the worktree: the arm's `config`, the prompt, trust, **Start again**, a `takod` restart, an agent with no `untrusted`, a second repo you haven't trusted, a link out of the repo, and every line of a long file.

## Bot sandbox

tako's sandbox runs a bot's agent under `sandbox-exec` ([TDD 0006](../docs/tdds/0006-gates.md#sandbox)). The bot runner doesn't exist yet, so nothing calls it so far.

| File                               | Job                                                                                                                |
| ---------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| `platform/src/sandbox.rs`          | The `Sandbox` trait, `SandboxPolicy`, `PathRule`, the `/dev` files every policy writes, and the terminals it hides |
| `platform/src/sandbox/render.rs`   | Render the Seatbelt profile. Each path is a `-D` parameter, never profile text. macOS only                         |
| `platform/src/sandbox/seatbelt.rs` | The `Seatbelt` backend: `check`, `wrap`, and the two signs that `sandbox-exec` failed to start. macOS only         |
| `takod/src/bots/paths.rs`          | Expand a profile path: `~/`, `{tmp}`, `{worktree_dashed}`, and a `*` prefix                                        |
| `takod/src/bots/sandbox.rs`        | Build a bot's policy, and the smaller one for a `use_own` bot's stdio MCP servers. No I/O                          |
| `takod/src/bots/fallback.rs`       | Pick tako's sandbox, the agent's own, or no start, from the profile and the sandbox state                          |
| `takod/src/bots/wrap.rs`           | Wrap a start plan or a stdio MCP server, with the profile's `sandbox.off` or `sandbox.on`                          |
| `takod/src/bots/watch.rs`          | Read the profile's `protect.watch` values before and after a run, and list what changed                            |
| `takod/src/bots/scripts.rs`        | Read the scripts that the agent's settings name, through `protect.scripts`, so the policy protects them            |

- **Scripts.** A command that starts with a full path or a `~/` path, like a status line, is protected at its real path. Other commands are listed by file and pointer.
- **`takod`'s socket.** The policy blocks a connection to it, for a bot and for a `use_own` bot's MCP servers. `Seatbelt::wrap` finds the real path, so a linked `TAKO_HOME` is blocked too.
- **Agent folders stay in place.** The policy denies writes to each folder above a `protect` path, like `~/.claude`. Files in it stay writable, but a bot can't move the folder and put a new one in its place.
- **Tests.** Unit tests render the profile, check the escaping, the policy, the fallback table, and the watch. `takod/src/bots/claude-code-bot.golden` holds the Claude Code bot's profile and parameters. [integration/tests/sandbox.rs](integration/tests/sandbox.rs) checks that an arm gets the profile's `sandbox.on`. [integration/tests/mac.rs](integration/tests/mac.rs) runs `sandbox-exec` on a fake home: see `make test-mac`.

## Secrets

Only `takod` uses the secret store ([ADR 0006](../docs/adrs/0006-system.md)). Its config holds an `Arc<dyn SecretStore>`.

| Store               | Where                       | Used by                                                                  |
| ------------------- | --------------------------- | ------------------------------------------------------------------------ |
| `KeychainStore`     | `tako-platform`, macOS only | The real `takod`. Items use the service `io.github.andresousadotpt.tako` |
| `NoStore`           | `tako-platform`             | The default in `Config::new`, and Linux. Every call gets `-32006`        |
| `MemorySecretStore` | `tako-testkit`              | Tests. It can fail the next call, and counts value reads                 |

No test touches the real Keychain. A signed build checks that no access prompt shows ([release check](../docs/adrs/0008-release.md#release-checks) 6).

## Redaction

`tako_redact::redact(text, known_values)` returns the text with each secret replaced by `[REDACTED]`. It is the one redaction function for crash reports, everything an agent sends to the app, Ask an agent, and bot episodes. `known_values` holds every value in the secret store: `tako_platform::secrets::values(store)`.

`redact_counted` returns the same text and how many secrets it removed: one for each `[REDACTED]` it wrote.

`secret_lines` finds each line where a secret begins: its number, the line redacted, and the exact text, which only makes the secret's ID.

`redact_last_lines` redacts the text, then keeps its last lines. Use it for a program's output: a cut before the redaction can leave half of a secret.

1. **Keywords.** An `aho-corasick` search finds each rule's keywords. Text with none skips the regexes.
2. **Regexes.** A `RegexSet` finds the rules that match.
3. **Entropy.** A match below the rule's entropy, or on an allowlist, stays.
4. **Store values.** Every known value is replaced, rule or not.

The rules come from gitleaks. See [redact/rules/](redact/rules/README.md) for the version and how to update them.

- **`arm.update`.** `takod` redacts each update before the arm's history keeps it and the app gets it, so `arm.history` returns the same text. It redacts every text but the ID and type fields: `sessionUpdate`, `toolCallId`, `kind`, and `status`. See [TDD 0008](../docs/tdds/0008-session-view.md#redaction).
- **Permission prompts.** The tool call, the suggested rules, and the option names in `permission.asked` and `permission.list` get the same redaction. The gate still reads the request as the agent sent it.
- **`arm.failed` and `arm.turn_failed`.** `arms/failure.rs` redacts the `message` and the last stderr lines. The session file keeps the redacted text of a failed arm.
- **Other errors.** Mode changes, **Sign in again**, **Add to an agent**, and adapter installs redact the agent's or program's own text before it goes into the error.
- **Store values in `takod`.** `secrets::cache` reads the values once, and again after `takod` sets or deletes a secret. A store error gives no values, and the next update tries again.
- **Speed.** `make check-speed` runs [redact/examples/speed.rs](redact/examples/speed.rs): the median time to redact one 16 KB tool call output with 20 values in the secret store.

## App

`tako-app` opens one window: the sidebar and the main area. It talks to `takod` only through the `Takod` trait in `tako-protocol`. The real `Client` implements it, and UI tests pass `FakeTakod` from `tako-testkit`. Calls run on GPUI's background executor. Requests and notifications from `takod` reach the app through `Client::listen`.

The app is a program and a library. The library holds the parts with no GPUI in them, so the program's views and the tests both use them.

| Module                 | Job                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| ---------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `shell`                | Start the app: theme, keys, menus, the connection, and the window. Cmd+Q, **Stop all and quit**, Install CLI                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `connection`           | Connect, say hello, list sessions, repos, and every open prompt, answer `app.show_session`, reconnect, and restart `takod` on a mismatch. Pass the session, arm, and worktree notifications to `live_sessions`, and make the calls of the diff, the session view, and the language servers                                                                                                                                                                                                                                     |
| `live_sessions`        | Library. Each session's info, task, and arms, each arm's transcript and how **Start again** goes, the open prompts of every session, and the newest revision of its diff story, from `session.get`, `arm.history`, `permission.list`, and the notifications                                                                                                                                                                                                                                                                    |
| `worktrees`            | Library. Each session's worktrees and their changed files, from `worktree.watch` and `worktree.changed`. The newest revision wins. When `worktree.watch` fails, it keeps why                                                                                                                                                                                                                                                                                                                                                   |
| `transcript`           | Library. Fold an arm's ACP updates into entries: your prompt, text, thought, tool call, notice, turn end, and new agent session. Each entry keeps the revision of its last change                                                                                                                                                                                                                                                                                                                                              |
| `terminal`             | Library. One terminal on screen: a thread owns the app's terminal core, feeds it the binary channel, encodes your keys and the mouse, selects, finds links, and hands the changed rows to the view. `terminal::lists` holds each session's terminals, also the ones a `takod` crash ended. No drawing                                                                                                                                                                                                                          |
| `connector`            | The socket connector. In `tako.app`, it registers `takod` with `SMAppService` and kickstarts it                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `retry`                | When to try again: every 50 ms for 3 s at start, then up to 1 s apart after a close                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `link_state`           | The state of the link to `takod`, and the banner each state shows                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `trust::reports`       | The repos and arms that wait for your answer on trust, and the ones you put off with **Not now**                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `trust::round`         | Which arm asks next when several wait, and the "1 of 3"                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `trust::question`      | The prompt's texts, its files grouped by tako and each agent, and what changed while it was open                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `trust::stage`         | What a session shows: the prompt for a folder, the prompt for an arm, or the thread with a banner                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `trust::prompt`        | The trust prompt: **Trust**, **Trust and start**, and **Not now**                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `trust::file_box`      | One file in the prompt: its text or diff, **Show all**, and **Show less**                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `trust::banner`        | The banner with **Review** or **Start again**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `why_lines`            | The whys of a diff story, one line each. Repos that show your prompt share a line. No drawing                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `workspace`            | The window's root view. Cmd+W closes it. It shows the command palette over itself, and runs the row you pick. `ask_an_agent` calls `error.ask`, and opens the folder picker when the error has no folder                                                                                                                                                                                                                                                                                                                       |
| `sidebar`              | A magnifier that opens the command palette, **New session**, the pages, a search, and the sessions: under "Needs you", "Running", or "Done", each with its status line                                                                                                                                                                                                                                                                                                                                                         |
| `session_status`       | The status line of a session in the sidebar: an open prompt, a plan or a compare that waits, a failed arm, an arm that starts again, or how many arms work                                                                                                                                                                                                                                                                                                                                                                     |
| `palette::registry`    | The [palette actions](../docs/tdds/0013-command-palette.md#add-an-action) of every feature in one list, and when each can run                                                                                                                                                                                                                                                                                                                                                                                                  |
| `palette::rows`        | Turn your text and the lists into ordered groups, ranked by `tako-search`. Decide where New session goes, and which sessions are related. List your folders for a new session                                                                                                                                                                                                                                                                                                                                                  |
| `palette::files`       | Search the files of the session on screen, or of the newest one: one `file.find` at a time, always for your newest text. Keep what the Files group shows                                                                                                                                                                                                                                                                                                                                                                       |
| `palette::symbol_rows` | Turn the symbols of the servers into rows, or say why there are none. `palette::symbol_search` keeps what you want and what shows, and drops old answers                                                                                                                                                                                                                                                                                                                                                                       |
| `palette::text_rows`   | Turn the lines of text search into rows by file, or say why there are none. `palette::text_search` searches the text in the same files, one `file.search_text` at a time, and your unsaved text in the app                                                                                                                                                                                                                                                                                                                     |
| `palette::view`        | The command palette's card: the field, the groups, the keys, and the footer. Tab opens the folder list. `palette::list` scrolls it by whole rows, and `palette::row` draws a row. `view::one_group` shows only one group, for ⌘T and ⇧⌘F. `view::symbols` asks for symbols after a pause. `view::text` is text search and its switches                                                                                                                                                                                         |
| `palette::overlay`     | Dim the window behind the card. A click outside closes it                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `palette::panel`       | The palette in its own window, over the app you're in. Cmd+W, a click next to the card, and leaving it close it. `shell` opens it, and runs the row you pick in the main window                                                                                                                                                                                                                                                                                                                                                |
| `main_area`            | The banner, the session view of the session you picked, the New session page, or the empty state of the page                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `session_view`         | The session view: the header with the mode picker, the arm chips, the selected arm's transcript, and the composer with the model button. Stops arms and adds folders. Starts an arm for a task you typed in the command palette or on the New session page. Shows the message card while the session has a first message. Loads the session again after a reconnect                                                                                                                                                            |
| `open_in_terminal`     | The box of **Open in terminal** and **Attach**: a row for each arm, the `tako attach` command, why an arm can't open, and what failed. `open_in_terminal::standing` decides whether an arm can open. `open_in_terminal::view` draws the header button and the box ([TDD 0016](../docs/tdds/0016-terminal.md#open-in-terminal))                                                                                                                                                                                                 |
| `side_pane`            | The pane next to the thread: the **Diff**, **Terminal**, and **Files** tabs. While a plan waits, the loop panel fills it, or gets the **Loop** tab when the session has a terminal. With no changed files, each tab says what will show there. A click on a file scrolls the diff to it. In a narrow window, the thread is its first tab. An open file takes its place ([TDD 0011](../docs/tdds/0011-git.md#the-diff-tab))                                                                                                     |
| `story_view`           | The diff of every changed file in one `Diff` view, as a diff story when no arm works: read the story, open a side effect, load a file when you reach it, load it again when its revision is new or you press **Try again**, and keep your place                                                                                                                                                                                                                                                                                |
| `story_order`          | The rows of the **Diff** tab, in order: the diff story with its headings and side effects, or the files A to Z. No drawing                                                                                                                                                                                                                                                                                                                                                                                                     |
| `story_list`           | The changed files and the gone worktrees, A to Z per repo, with their counts and the rows of the **Files** tab. No drawing                                                                                                                                                                                                                                                                                                                                                                                                     |
| `story_files`          | What the `Diff` view needs from `takod`'s patch and word spans, or why a file has no lines. No drawing                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `story_body`           | What shows under a file's header when it has no lines: "Loading…", a reason, or an error with **Try again** and **Ask an agent**                                                                                                                                                                                                                                                                                                                                                                                               |
| `unlisted_changes`     | What the **Diff** and **Files** tabs show with no list. When `worktree.watch` fails: the reason, git's output, **Try again**, and **Ask an agent**. On the first load and after **Try again**, "Loading…". When a later load fails, the red bar over the older changes                                                                                                                                                                                                                                                         |
| `terminal_tab`         | The **Terminal** tab: the row of terminals, the one you see, what it shows with no terminal, and its questions. `terminal_tab::attachment` attaches, tries again, and sends the size. `terminal_tab::view` draws the screen, takes the keys and the mouse, and helps VoiceOver. `terminal_tab::cli` opens an arm's CLI and names its arm and agent. `terminal_tab::who_copied` names the program that set your clipboard. `terminal_tab::menu` lists the terminals and the folders ([TDD 0016](../docs/tdds/0016-terminal.md)) |
| `editor::view`         | The editor in the right pane, or expanded: the head, the text, a failed save, and the status line. Opens, saves, and goes back to the file before ([TDD 0012](../docs/tdds/0012-editor.md))                                                                                                                                                                                                                                                                                                                                    |
| `editor::open_files`   | Every open file: its text, what's on disk, and whether you have unsaved text. Keeps every unsaved file and the last 10 others                                                                                                                                                                                                                                                                                                                                                                                                  |
| `editor::file_store`   | Read and save a file, or make a deleted one again. Refuses a save when the file changed on disk or is outside the session's folders. No drawing                                                                                                                                                                                                                                                                                                                                                                                |
| `editor::folders`      | The session's folders and worktrees, and which of them holds a path. No drawing                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `editor::on_disk`      | Look at the open file every second. Take new text when yours is saved, or show the banner with **Compare**, **Keep mine**, and **Take theirs** ([TDD 0012](../docs/tdds/0012-editor.md#a-file-that-changes-on-disk))                                                                                                                                                                                                                                                                                                           |
| `editor::disk_look`    | One look at the open file on disk. Reads it only when its ID, size, or times changed. No drawing                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `editor::disk_edits`   | The changed lines between two texts, and where a caret moves, with `imara-diff`. No drawing                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| `editor::who`          | The arm whose tool call changed the file. No drawing                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `editor::compare`      | The text on disk next to your unsaved text, read-only                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| `editor::text`         | Bytes to text and back: UTF-8, line ends, and the byte order mark. No drawing                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `editor::languages`    | A file's language, plain mode, soft wrap, and indent. No drawing                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `editor::line_colors`  | The syntax colors of one line on its own, for the list of places and text search                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `editor::menu`         | The menu of a right-click in the text: **Cut**, **Copy**, **Paste**, **New terminal here**, and the actions on code                                                                                                                                                                                                                                                                                                                                                                                                            |
| `editor::symbols`      | The names in the file: the row around your caret, the tree with its filter, and the list from tree-sitter when no server answers ([TDD 0015](../docs/tdds/0015-code-intelligence.md#symbols-in-the-file))                                                                                                                                                                                                                                                                                                                      |
| `editor::folding`      | Fold and unfold a block, and show how many lines it hides                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `editor::question`     | The question about unsaved text when you close, quit, or delete a session                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `editor::cant_open`    | Why a file can't open: the reason and its buttons                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `editor::another_app`  | Open an image, a sound, a video, or a PDF in its app. Show every other file in Finder                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| `path_link`            | A path in the thread that opens the editor, when it's in the session's folders                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `message_card`         | The first message tako wrote for an error, on top of the composer, and the note with how many secrets tako removed ([TDD 0010](../docs/tdds/0010-ask-an-agent.md))                                                                                                                                                                                                                                                                                                                                                             |
| `message_log`          | The log in a first message: folded to its last lines, or open and scrolling by whole lines ([TDD 0010](../docs/tdds/0010-ask-an-agent.md#the-composer))                                                                                                                                                                                                                                                                                                                                                                        |
| `session_header`       | The parts of the top bar, and their palette actions: the title, the folder badges, **+ Folder**, **Stop all**, which asks first when an arm is in a turn, and the error line under the bar. `fit.rs` decides which parts get shorter                                                                                                                                                                                                                                                                                           |
| `text_width`           | How wide a text is in a type role, so a header can decide what to shorten. Also how wide one letter of code is                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `new_session`          | The [New session page](../docs/tdds/0008-session-view.md#the-new-session-page): its top bar, the composer, and the folder chip's menu. Opens the session and hands your text to `session_view`                                                                                                                                                                                                                                                                                                                                 |
| `composer`             | The parts both composers draw: the card, the text field, the note, a chip, the send button, and an error line                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `session_menu`         | The menu of a right-click on a session in the sidebar: **Delete session**, gray while an arm works or is attached                                                                                                                                                                                                                                                                                                                                                                                                              |
| `delete_session`       | Delete a session: the questions when shells still run or files would be lost, one `session.delete` with your answers, the gray or red row and the error of a delete that runs or failed, and the notice about branches `takod` kept. Its palette action, for the session on screen                                                                                                                                                                                                                                             |
| `restart_question`     | The question before a `takod` restart ends your shells and the CLIs of arms, with each one's repo, title, and session. It shows while `link_state` waits for your answer, also after you open the window again                                                                                                                                                                                                                                                                                                                 |
| `arm_chip`             | One arm's chip: its state dot, name, repo badge, "in its CLI", and a dot when it has an open prompt. **+ Arm** for a new arm                                                                                                                                                                                                                                                                                                                                                                                                   |
| `arm_card`             | One arm's context card, open on hover or click: its model label, its state, rate-limit pause, "Starting again…", or "Stopping…", its mode note, **Cancel** during a turn, **Stop**, **Attach**, and **Show the terminal**                                                                                                                                                                                                                                                                                                      |
| `mode_picker`          | The mode picker's options: each mode, grayed out with the reason, or with the arms that keep their mode and the deny warning                                                                                                                                                                                                                                                                                                                                                                                                   |
| `model_picker`         | The composer's model button and its popover: the agents, the agent's models, and the efforts, grayed out with the reason. **Clear the session's model**                                                                                                                                                                                                                                                                                                                                                                        |
| `tool_title`           | A tool call's title without the paths its links already show                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `transcript_view`      | Draw one transcript row: your prompt, Markdown text, a folded thought or tool call, a notice, a turn end, "Waits for the limit", or a permission prompt. A path in a tool call opens the editor                                                                                                                                                                                                                                                                                                                                |
| `thread_rows`          | The rows of the thread, in order: the task's rows, the selected arm's transcript, its arm chips, then the compare card. No drawing                                                                                                                                                                                                                                                                                                                                                                                             |
| `task_rows`            | Which rows a session's task adds: your prompt, the loop line, the plan card, and the compare card ([TDD 0014](../docs/tdds/0014-plan-compare.md#the-plan-view))                                                                                                                                                                                                                                                                                                                                                                |
| `loop_line`            | Which loop runs, why, and what tako found: the intent, the area, and the stakes                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `loop_panel`           | Which loop runs and its arms with their models, next to a plan that waits. `side_pane` shows it                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `plan_card`            | The plan of the session's task: its steps, your changes, and **Go**. `plan_card::rows` draws a step before **Go**, `plan_card::after_go` a step after it, and `plan_card::foot` the foot of each state. `plan_card::edit` is the field of a step, and `plan_card::drag` the step you drag. `plan_card::order` moves steps, and `plan_card::trouble` picks the text of an error, both with no drawing                                                                                                                           |
| `pull_requests`        | The PR summary, the review card, and the merge order. `flow` holds what you typed, looked at, and approved, `card` what the card says in each state, and `sidebar_line` the session's line in the sidebar ([TDD 0011](../docs/tdds/0011-git.md#push-and-pull-requests))                                                                                                                                                                                                                                                        |
| `compare_card`         | Your guess next to what an arm did, after the arm chips. `compare_card::columns` picks the lines of both columns, with no drawing, and `compare_card::draw` draws the card                                                                                                                                                                                                                                                                                                                                                     |
| `pins`                 | Which line of the diff each pin sits on, or the file's header when its line is gone. No drawing. `story_view` shows them                                                                                                                                                                                                                                                                                                                                                                                                       |
| `task_controls`        | The callbacks of the controls that #43 and #47 connect. With no callback, a control doesn't show                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `markdown`             | Rendered Markdown, for the transcript, the message card, the hover card, and the docs of a name. Also the first part of a Markdown text with no marks. Only web and mail links open, a box shows where a link goes, and images don't show yet ([TDD 0008](../docs/tdds/0008-session-view.md#links-in-messages))                                                                                                                                                                                                                |
| `arm_ending`           | The end of an arm's transcript: a failure with **Start again** and **Ask an agent**, a failed turn, "Starting again…", and the line for a new agent session                                                                                                                                                                                                                                                                                                                                                                    |
| `permission_prompt`    | A permission prompt: its title, the box with the command or the paths, **Allow once**, **Always allow**, and **Deny**. The rule editor: one field per suggested rule, the rule's hidden characters, the error on a bad rule, and **Global** or **Repo**                                                                                                                                                                                                                                                                        |
| `labels`               | Every text the session view builds from data, like the chip state, the model label, the paused text, and the prompt title. `labels/task` has the texts of the plan and the compare                                                                                                                                                                                                                                                                                                                                             |
| `pages`                | Each page in the sidebar, with its icon and its empty state                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| `appearance`           | Light, dark, or the same as macOS, from `appearance` in `settings.yaml`. It keeps the last one for the next start                                                                                                                                                                                                                                                                                                                                                                                                              |
| `theme`                | tako's palette, fonts, and text roles, and gpui-component's light and dark config built from them. [`syntax/`](app/src/theme/syntax/README.md) holds the built-in syntax themes and reads yours from `~/.tako/syntax-themes/`. `syntax_theme` picks one for each mode ([TDD 0012](../docs/tdds/0012-editor.md#syntax-themes)). `ui_font` and `mono_font` in `settings.yaml` pick the fonts ([TDD 0009](../docs/tdds/0009-theme.md))                                                                                            |
| `parts`                | The shared parts every screen uses: buttons, toggle, dropdown, repo badge, folder chip, key cap, model cell, context ring and card, tabs, the text of an empty tab, the line about hidden characters, file header and row, the rows of a diff story, banner, menu, tree, status line, radio list, hover card, diff line, dialog, question, raised box, link box, the terminal's rows, cursor, and composed text, and the error line and band with **Ask an agent**. The parts sheet draws them all                             |
| `menus`                | The app menu: Install CLI, Quit, New Session, Close Window, View › Command palette, and View › Appearance                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `tray`                 | The menu bar item, with **Open tako** and **Stop all and quit**                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `shortcut`             | The shortcut that [opens tako from any app](../docs/tdds/0013-command-palette.md#the-global-shortcut), from `open_from_any_app` in `settings.yaml`. `shortcut::keys` reads the setting, and `shortcut::host` asks macOS through `global-hotkey`. Tests use a fake host                                                                                                                                                                                                                                                         |
| `install_cli`          | Link `/usr/local/bin/tako` to the CLI in the bundle, after an admin prompt                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `bundle`               | Find `tako.app` from the running program                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `launch`               | The dev-only flags `--quit-after <seconds>`, `--background`, which opens the window without taking focus from the app you use and leaves ⌥ Space alone, and `--parts-sheet`, which opens the parts sheet instead of the app. The flags of `make check-speed`: `--measure-start`, `--measure-start-window`, `--measure-typing`, and `--measure-terminal`                                                                                                                                                                        |
| `measure`              | The measures behind `--measure-start`, `--measure-start-window`, `--measure-typing`, and `--measure-terminal`, and the headless one of `make check-typing` ([TDD 0012](../docs/tdds/0012-editor.md#speed)). The headless one of `make check-terminal` is in `terminal_tab::speed`                                                                                                                                                                                                                                              |

The LaunchAgent plist is in [app/bundle/LaunchAgents/](app/bundle/LaunchAgents). The release build copies it to `tako.app/Contents/Library/LaunchAgents/`. `tako_platform::launch_agent` registers it, runs `launchctl kickstart`, and opens the app with `open -b`.

To run the app without touching launchd, start `takod` yourself on a temp home, then the app with the same `TAKO_HOME`. With `TAKO_HOME` set, or outside `tako.app`, the app never registers or starts `takod`:

```sh
export TAKO_HOME="$(mktemp -d)"
make run-takod &
make run-app ARGS="--quit-after 10 --background"
kill %1
```

## CLI

`tako` is a library with a thin `main`. `tako::run(cli, args)` runs one command and returns the exit code. `Cli` holds the tako home, the current folder, the launcher, and the input and output, so the socket tests in [integration/tests/cli.rs](integration/tests/cli.rs) run it in the test process.

```text
Usage:
  tako [folder]...   Open a session in these folders, or in this folder
  tako attach <session> [arm]
                     Open an arm of this session in its agent's CLI
  tako check [folder]...
                     Check your tako files, and those of these folders
  tako restart       Restart takod
  tako mcp relay [--http] <url>
                     Hand an sse server, or with --http a streamable HTTP
                     server, to an agent as a stdio MCP server
  tako --version     Print the versions of tako, takod, and the protocol
  tako --help        Print this help
```

| Module       | Job                                                                                                                                                                                     |
| ------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `args`       | Read the arguments. A hand parser: six commands don't need `clap` and its dependencies                                                                                                  |
| `connect`    | Connect, or start `takod` with `connect_or_start()`. Say hello, and turn a mismatch into exit 2                                                                                         |
| `open`       | Make each folder absolute, send `session.open`, and open the app when `shown` is false                                                                                                  |
| `attach`     | Pick an arm, with each agent's shown name from `agent.list`, call `arm.attach`, run the agent's CLI in the worktree, send its process ID with `arm.cli_started`, then call `arm.detach` |
| `interrupts` | Ignore SIGINT and SIGQUIT in `tako` while the agent's CLI runs, so Ctrl+C reaches only the agent's CLI                                                                                  |
| `check`      | Make each folder absolute, send `file.check`, print each problem with its path, line, and column, and exit `1` on an error                                                              |
| `restart`    | Ask about terminal shells, call `takod.quit_when_idle`, wait for the quit, and start `takod`                                                                                            |
| `mcp_relay`  | `tako mcp relay`: pass each stdin line to an sse or streamable HTTP server, and each reply to stdout                                                                                    |
| `version`    | Print the versions of the CLI and `takod`. Never start `takod`                                                                                                                          |
| `system`     | Read `TAKO_HOME`, the current folder, and the log folder, and pick the launcher                                                                                                         |
| `failure`    | The error text and the exit code: `0` it worked, `1` an error, `2` a protocol mismatch                                                                                                  |

`tako mcp relay` reads the server's headers from `TAKO_MCP_HEADERS`, never from its arguments. It uses the process's own stdin and stdout, not `Cli`'s, so its tests run the `tako-cli` program. It runs on threads with `reqwest`'s blocking client, so the CLI needs no async runtime. Any error ends it with exit `1` and the reason on stderr. On a 401 it first calls `mcp_server.report_sign_in`, when `TAKO_MCP_SERVER` and `TAKO_MCP_AGENT` are set. See [TDD 0007 › MCP relay](../docs/tdds/0007-mcp.md#mcp-relay).

`connect_or_start()` in `tako_protocol::start` calls launchctl and `open` through the `Launcher` trait. The real one is `tako_platform::launch_agent::Launchd`, on macOS only. With `TAKO_HOME` set, or on Linux, the CLI has no launcher and never touches launchd. The socket tests pass a fake launcher that starts `takod` in the test process on the same temp home. See [TDD 0002 › Start](../docs/tdds/0002-takod.md#start).

To try it on a temp home, start `takod` yourself:

```sh
export TAKO_HOME="$(mktemp -d)"
make run-takod &
cargo run -p tako -- --version
cargo run -p tako -- ~/repos/api
cargo run -p tako -- restart
```

## Crash reports

Each program installs the panic hook first thing in `main` ([ADR 0006](../docs/adrs/0006-system.md)):

```rust
let _trace = tako_trace::init("takod", Output::LogsFolder);
tako_crash::install(Program::Takod);
tako_crash::panic_if_asked();
```

On a panic, the hook writes a stack trace, no memory dump, to `<tako home>/crashes/<time>-<program>.txt`, as `0600`. Then the default hook prints the panic to stderr as before.

```text
Program: takod
tako version: 0.1.0
macOS version: 15.2
Time: 2026-12-19T00:53:53Z

Thread 'main' panicked at crates/takod/src/main.rs:12:5:
the panic message

Stack trace:
   0: ...
```

- **Scrubbed.** `tako_redact::redact` runs on every field. In `takod`, `redact_values_from` adds the values in the secret store. Then your home folder becomes `~`.
- **File name.** The time in UTC with `-` for `:`, then `takod`, `app`, or `cli`: `2026-12-19T00-53-53Z-takod.txt`. A second crash in the same second gets `-2`.
- **Forced panic.** `TAKO_FORCE_PANIC=<message>` makes the program panic right after the hook is in, before `takod` reads the Keychain and before the app opens a window. Tests use it.
- **Send.** `send_url(report)` builds the link to a new issue with the [crash form](../.github/ISSUE_TEMPLATE/crash.yml): `template=crash.yml`, `title`, `program`, `tako-version`, `macos-version`, and `stack-trace`. It runs the redaction rules again. `send(report)` opens the link in the browser. The crash report consent screen will call it, in Settings (#12). Tests check only the link text.
- **Link length.** GitHub answered 500 when signed out from about 6,900 bytes, and 414 from 8,192 bytes (tested on 2026-12-19). So the link stays under 6,000 bytes. A longer stack trace is cut at a line end, with a note that the full report is in `~/.tako/crashes`.
- **The setting.** `CrashReports::from_settings(values)` reads `crash_reports` from `settings.get`: `ask` (the default), `always`, or `never`. A missing or unknown value means `ask`. The app asks before **Send** with `ask`, opens the draft with `always`, and does nothing with `never`. The report stays in `~/.tako/crashes` in all three.

## Tracing

`tako_trace::init(program, output)` sets up `tracing` and returns a guard. Keep the guard until `main` ends, so the last lines reach the file.

| Program | Output       | Where                                                                            |
| ------- | ------------ | -------------------------------------------------------------------------------- |
| `takod` | `LogsFolder` | `~/Library/Logs/tako/takod.YYYY-MM-DD.log`, a new file each day, the last 7 kept |
| App     | `Stderr`     | stderr                                                                           |
| CLI     | `Stderr`     | stderr                                                                           |

- **`TAKO_HOME`.** With it set, logs go to `$TAKO_HOME/logs/`, so a test never touches your real logs.
- **Filter.** `TAKO_LOG` takes an `EnvFilter`, like `TAKO_LOG=takod=debug`. The default is `info`.
- **Tracy.** Build with `--features tracy`, like `cargo run -p takod --features tracy`, and connect the Tracy profiler. The feature is off by default, and a release build with it fails to compile.

## Terminal core

`tako-terminal` holds the `TerminalCore` trait and `GhosttyCore`, which runs libghostty-vt 1.1.0 ([TDD 0016](../docs/tdds/0016-terminal.md#the-binding)).

| File                  | Job                                                                                                                                    |
| --------------------- | -------------------------------------------------------------------------------------------------------------------------------------- |
| `build.rs`            | Download the library, check its sha256, and link it. Does nothing on Linux                                                             |
| `core.rs`             | The `TerminalCore` trait, its requests, and its errors                                                                                 |
| `input.rs`            | Keys, finished text, mouse events, pastes, and focus changes                                                                           |
| `screen.rs`           | The screen: rows of spans with one look each, the cursor, the modes, and the scroll position                                           |
| `address.rs`          | The real address of a link, and which kinds open. The app uses it for links in messages too                                            |
| `text.rs`             | Clean a title or a program's name, and show hidden characters, like `<U+200B>`, for a paste, a permission prompt, and the trust screen |
| `emoji.rs`            | Tell which hidden characters belong to an emoji, like the joiners of a family, so they get no mark                                     |
| `ghostty.rs`          | `GhosttyCore`: set up the library, feed it, collect what programs ask for, and measure text                                            |
| `ghostty/sys.rs`      | The C functions, structs, and numbers of the library that tako uses                                                                    |
| `ghostty/owned.rs`    | Free each library object once                                                                                                          |
| `ghostty/effects.rs`  | The callbacks: answers, titles, sizes, and clipboard writes                                                                            |
| `ghostty/encode.rs`   | Encode keys, the mouse, pastes, and focus                                                                                              |
| `ghostty/links.rs`    | Find the link at a cell                                                                                                                |
| `ghostty/select.rs`   | Select and copy text                                                                                                                   |
| `ghostty/snapshot.rs` | Write and restore a terminal snapshot                                                                                                  |
| `ghostty/view.rs`     | Read the changed rows                                                                                                                  |

- **Unsafe code.** Only the `ghostty` module has any.
- **Build with no network.** Set `TAKO_GHOSTTY_FOLDER` to a folder with `ghostty-vt-1.1.0.xcframework.zip`. The sha256 is checked there too.
- **Tests.** [terminal/tests/contract.rs](terminal/tests/contract.rs) checks the core against the output of `zsh`, `vim`, `less`, and a build, recorded in `terminal/tests/output/`. A unit test compares each C struct with the library's own type list. A new library version fails a test until you change `SNAPSHOT_VERSION` in `protocol/src/terminal.rs`. That makes the golden test ask for a new `PROTOCOL`.
- **Speed.** [terminal/examples/core-speed.rs](terminal/examples/core-speed.rs) prints the times and the snapshot size for a log of 10,000 lines.

## Language servers

`takod` starts and stops the programs that know your code ([TDD 0012](../docs/tdds/0012-editor.md#language-servers)). Each worktree and language has one server at most. All of it is in `takod/src/language_servers/`, except the first file.

| File                           | Job                                                                                                        |
| ------------------------------ | ---------------------------------------------------------------------------------------------------------- |
| `language_servers.rs`          | Every server and open text, behind one lock. The methods and the server tasks use it                       |
| `list.rs`                      | The program of each language, its arguments, and its install command                                       |
| `place.rs`                     | Which folder of the session a file is in: yours or an arm's worktree                                       |
| `choices.rs`                   | Your choice in the repo's `settings.yaml`, and the rules that say whether a server may run                 |
| `program_files.rs`             | Find the program files of a folder, and keep the versions you accepted                                     |
| `program_files/named.rs`       | Read which programs a program file names. `named/` has one file per kind of text                           |
| `program_files/repo_code.rs`   | Whether such a program is from the repo                                                                    |
| `check.rs`                     | Read the facts for the rules, then find the program                                                        |
| `installed.rs`                 | Find the program on your `PATH`, and check its version                                                     |
| `pool.rs`                      | The limits and the crash rule, as pure code                                                                |
| `server.rs`                    | The task of one server: its state, and each step from the check to the stop                                |
| `running.rs`                   | A program that runs: the texts it has, and the requests it answers                                         |
| `client.rs`                    | The connection over `async-lsp`, and its process group                                                     |
| `problem_requests.rs`          | Asks `tsc` for the problems of each open text                                                              |
| `closed_files.rs`              | Reads the problems of files you didn't open, and caps them                                                 |
| `start_options.rs`             | What tako tells each server at the start                                                                   |
| `texts.rs`                     | The open texts, by file                                                                                    |
| `documents.rs`                 | One text: its edits, and byte columns to UTF-16 and back                                                   |
| `answers.rs`                   | Turn a server's hover text and problems into tako's messages                                               |
| `found_places.rs`              | Turn a server's places into tako's: group, sort, and cap them, with the line of each one                   |
| `same_symbol.rs`               | Check the uses of a name in one file, and keep the ones nearest to your caret                              |
| `symbols.rs`                   | Turn a server's symbols into tako's tree, and cap it                                                       |
| `session_servers.rs`           | Pick one server for each repo and language of a session                                                    |
| `symbol_search.rs`             | Ask the servers that run for symbols in the repo. A newer search cancels the older one                     |
| `repo_symbols.rs`              | Rank and cap those symbols, and read the line of each one                                                  |
| `completion.rs`, `completion/` | Reads a server's names, ranks and caps them, keeps the last answer for the next letter, and reads the docs |
| `signature.rs`                 | Turns a server's signature into tako's                                                                     |
| `edit_sets.rs`                 | Turn a server's edit into an edit set, and check its paths, its version, and overlaps                      |
| `making_edits.rs`              | Ask the server for a fix, a format, or sorted imports                                                      |
| `fixes.rs`                     | Keep the last fixes of each file, without those that need a command or another file                        |
| `format.rs`                    | What to ask for a format, and the first syntax error when Rust code can't be formatted                     |
| `requests.rs`                  | One request per kind and file. A newer one cancels the older one                                           |
| `watch.rs`                     | Watch a server's folder for program files and other changes                                                |
| `watched_files.rs`             | Match a changed file with the patterns `tsc` asked for                                                     |

- **One lock, one task each.** A method changes the texts under the lock and sends the server a command, so edits and requests keep their order. The task never waits while it holds the lock.
- **No text in a log.** Log paths, states, and errors.
- **`Config::language_servers`** holds the time limits, so tests can use short ones.
- **In the app,** `editor::language_server` sends each text to `takod`, and draws the answers: problems and their list, the list of places, the other uses of a name, the hover card, completion, signature help, quick fixes, format, organize imports, the words in the status line, and the cards for your choice and a changed program file. `connection::language_servers` makes the calls, and keeps the newest state of each server.
- **Tests.** The `fake-language-server` program plays both servers. It answers from the texts it gets, and writes each message to a log that the test reads. [integration/tests/language_server_choices.rs](integration/tests/language_server_choices.rs) checks when a server may run, and the problems of files you didn't open. [integration/tests/language_servers.rs](integration/tests/language_servers.rs) checks crashes, stops, the limits, and two worktrees with the same path. [integration/tests/language_server_places.rs](integration/tests/language_server_places.rs) checks each kind of place, the most it sends, and a request that a newer one cancels. [integration/tests/language_server_symbols.rs](integration/tests/language_server_symbols.rs) checks the symbols in a file and the same symbol. [integration/tests/language_server_repo_symbols.rs](integration/tests/language_server_repo_symbols.rs) checks the symbols in the repo. [integration/tests/language_server_completion.rs](integration/tests/language_server_completion.rs) checks completion, its docs, and signature help. [integration/tests/language_server_edits.rs](integration/tests/language_server_edits.rs) checks quick fixes, format, organize imports, the import of a name, and that a server's command never runs. The fake server refuses a `null` in the params, as `tsc` does. `Editor` in [integration/src/language_servers.rs](integration/src/language_servers.rs) sets them up.

## Terminals

A terminal is a login shell on a PTY, outside every sandbox ([TDD 0016](../docs/tdds/0016-terminal.md)). It goes on when the app quits.

| File                               | Job                                                                                                                              |
| ---------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| `platform/src/pty.rs`              | The PTY: start a login shell, resize, the program in front, wait for the exit, and send signals                                  |
| `platform/src/account.rs`          | Your macOS account: name, home, shell, temp folder, SSH agent, and locale                                                        |
| `takod/src/terminals.rs`           | Every terminal: the limit, the list per session, the running ones for `takod.status`, and closing                                |
| `takod/src/terminals/shell.rs`     | The shell's environment: a fixed list, never a copy of `takod`'s. Also the variables that every terminal gets                    |
| `takod/src/terminals/start.rs`     | Open one terminal for a shell or an arm's CLI, and start its threads: one reads the PTY, one owns the core, one writes the input |
| `takod/src/terminals/owner.rs`     | The owner thread: feed the core and the channel, attach, resize, clear, and answer programs                                      |
| `takod/src/terminals/channel.rs`   | The binary channel: send output, read keys, and check that they come from the app                                                |
| `takod/src/terminals/queue.rs`     | A queue of bytes with a limit, for output to the app and input to the shell                                                      |
| `takod/src/terminals/inbox.rs`     | What waits for the owner: commands first, then at most 2 chunks of output                                                        |
| `takod/src/terminals/ending.rs`    | End a shell or a CLI: SIGHUP, then SIGTERM, then SIGKILL, 2 seconds apart. End what a CLI left behind                            |
| `takod/src/terminal_methods.rs`    | The `terminal.*` methods and notifications                                                                                       |
| `protocol/src/terminal/channel.rs` | The app's end of the binary channel: the socket, and the bytes already read                                                      |

- **No text in a log.** Never log a title, a command, or output.
- **Tests.** [integration/tests/terminals.rs](integration/tests/terminals.rs) opens terminals over the socket with a small script as the shell and a temp home. `TerminalSetup` in [integration/src/terminals.rs](integration/src/terminals.rs) sets them up. The test program plays the app. [integration/tests/terminal_channel.rs](integration/tests/terminal_channel.rs) attaches to them. [integration/tests/arm_terminal.rs](integration/tests/arm_terminal.rs) opens an arm's CLI, and starts `takod` again after a crash.
- **Memory and speed.** [integration/examples/terminal-cost.rs](integration/examples/terminal-cost.rs) prints the memory of a terminal, the time to attach, and what an app that stops reading costs. A release build has no app check for development, so turn on debug assertions for two crates:

```sh
cargo run --release -p tako-integration --example terminal-cost \
    --config 'profile.release.package.takod.debug-assertions=true' \
    --config 'profile.release.package.tako-integration.debug-assertions=true'
```

## Fake agent

`fake-agent` speaks ACP over stdio and follows a YAML script, so tests run without a real agent ([TDD 0004](../docs/tdds/0004-tests.md#fake-agent)). The scripts are in [testkit/fixtures/fake-agent/](testkit/fixtures/fake-agent/README.md).

| Part                                             | Where                          | Job                                                                          |
| ------------------------------------------------ | ------------------------------ | ---------------------------------------------------------------------------- |
| `fake_agent::serve`                              | `tako-testkit`                 | Run a script as an ACP agent over any transport, like an in-memory pipe      |
| `fake_agent::one_turn`                           | `tako-testkit`                 | The client side for tests: one prompt, permission answers, and what it got   |
| `FakeAgentProfile::write`                        | `tako-testkit`                 | Write `agents/fake.yaml` with the program's path, the script, and SHA-256    |
| `fake-agent <script.yaml>`                       | `tako-integration`, `src/bin/` | The program. Exits with code 1 and the failed step on stderr                 |
| [fake_agent.rs](integration/tests/fake_agent.rs) | `tako-integration`, `tests/`   | Starts the program from `takod`'s start plan and checks each step over stdio |

## Golden files

[protocol/tests/golden/](protocol/tests/golden) holds one JSON file per protocol message, with its keys sorted. `snapshot.txt` records `PROTOCOL` and a hash of every message. When you change a message:

1. Bump `PROTOCOL` in `protocol/src/lib.rs`.
2. Run `UPDATE_GOLDEN=1 cargo test -p tako-protocol --test golden` to rewrite the files.

If a message changes and `PROTOCOL` doesn't, the test fails.

## Code comments

`make check-comments` fails on every comment that isn't approved, and prints its path, line, and text. The rule is in [AGENTS.md](../AGENTS.md#code-comments). It reads every file git tracks, and new files that git doesn't ignore.

| Module       | Job                                                                                                  |
| ------------ | ---------------------------------------------------------------------------------------------------- |
| `repo`       | List the repo's files with `git ls-files`                                                            |
| `kind`       | Pick how to read a file from its name. A kind it doesn't know fails, so a new language can't slip in |
| `grammar`    | Find comments in Rust, shell, TOML, YAML, and Markdown with tree-sitter. A file it can't parse fails |
| `plain`      | Find comments in Makefiles, SQL, JSON, XML, tree-sitter queries, `.gitignore`, and `CODEOWNERS`      |
| `exceptions` | Read `exceptions.toml`                                                                               |
| `check`      | Compare the comments with the exceptions                                                             |

- **Rust:** `#[doc = "…"]` counts as a comment.
- **YAML:** a `run: |` script is read as shell.
- **What it can't see:** a comment inside a string, like a script in a Rust string or an `awk` program in a shell script. Also code blocks in Markdown.

[exceptions.toml](code-comments/exceptions.toml) has two lists. An entry that matches nothing fails, so old entries don't stay.

- **`[[comment]]`:** one approved comment. Two comments with the same text need two entries.
- **`[[not-our-file]]`:** a file that a tool writes or that we copy unchanged.

```toml
[[comment]]
path = "scripts/example.sh"
text = "# shellcheck disable=SC2086"
reason = "What breaks without it."
approved-by = "github-username"
approved-on = "2026-12-23"
```

## Build

You need a Mac with Apple Silicon and the Xcode Command Line Tools. `rustup` installs the pinned Rust from `rust-toolchain.toml`.

```sh
cargo build --locked
make check
```

- **Target:** `aarch64-apple-darwin`, macOS 15 and later. See `.cargo/config.toml`.
- **Pinned versions:** GPUI `=0.3.0`, gpui-component `=1.0.0`, yaml-edit `=0.3.6`, and agent-client-protocol `=5.9.0`, in the root `Cargo.toml`.
- **Shaders:** GPUI compiles its Metal shaders when the app starts (`runtime_shaders`). So the build needs no full Xcode.
- **`make check`** runs the Markdown check, the [comment check](#code-comments), then `cargo fmt --check`, `cargo clippy` with warnings as errors, `cargo test`, and `cargo deny check`. Install cargo-deny with `cargo install --locked cargo-deny`.
- **`make check-linux`** runs `cargo check` on `takod`, the CLI, `tako-protocol`, `tako-platform`, `tako-redact`, `tako-search`, `tako-crash`, `tako-trace`, and `tako-terminal` for `x86_64-unknown-linux-gnu`. It keeps them free of macOS-only calls, so a Linux port stays open ([ADR README › Goals](../docs/adrs/README.md#goals)). `tako-platform` puts its macOS-only parts behind `cfg(target_os = "macos")`. `takod`'s tree-sitter grammars are macOS-only dependencies, because they're C code ([TDD 0011](../docs/tdds/0011-git.md#no-story-file)). The app stays macOS-only. It adds the Linux target with `rustup` the first time. It sets `LIBSQLITE3_SYS_USE_PKG_CONFIG=1`, so the bundled SQLite's C code isn't compiled: a type check doesn't need it, and a Mac has no C compiler for Linux. The CLI's HTTP library, `reqwest`, always compiles C code (`aws-lc-sys`), so a Mac leaves the CLI out. CI checks it on Linux.
- **`make test-mac`** runs the ignored tests in [integration/tests/mac.rs](integration/tests/mac.rs): `sandbox-exec` on a fake home, with fake keys. It also runs [integration/tests/mac_language_servers.rs](integration/tests/mac_language_servers.rs), which needs `rust-analyzer` and TypeScript 7 on your `PATH`: definitions, uses, types, implementations, symbols in the repo, completion, signature help, and whether the project's own code runs. With the same two servers, [integration/tests/mac_language_server_edits.rs](integration/tests/mac_language_server_edits.rs) runs quick fixes, format, organize imports, and the import of a name. Run it from a plain terminal on a real Mac: a sandbox can't start inside another one, so it fails inside an agent's sandbox.
- **Prettier** runs the Markdown check. `make` installs the version in `package-lock.json` with `npm ci`, so you need Node.
- **`make previews`** renders the parts sheet and screens 1, 2, 6, 8, 10 to 12, 23, 37 to 40, 42 to 52, 54, 56 to 62, 68 to 71, 73 to 77, 89 to 91, 101 to 107, 112 to 117, 122 to 126, 133 to 150, 164 to 190, and 192 to 199 offscreen, in light and dark, and next to their mockups, as PNGs in `target/previews/`. A person compares them. It needs Metal, so run it outside a sandbox that hides the GPU ([TDD 0009](../docs/tdds/0009-theme.md#visual-check)).
- **`make run-takod`** and **`make run-app`** build, then start `takod` or the app from a private copy, with the flags in `ARGS`. [scripts/copy-build.sh](../scripts/copy-build.sh) makes and signs the copy. Only the copy has terminals ([TDD 0016](../docs/tdds/0016-terminal.md#the-private-copy)).
- **`make check-speed`** builds release and checks the [speed budget](../docs/adrs/README.md#speed-budget) with `scripts/check-speed.sh`: redaction, start, typing, the terminal, the CLI to a session, and memory. It starts its own `takod` on a temp home. It opens the app's window once for the CLI and memory, once for each of the four files it types in, and once for the terminal. `tako-app --measure-start` and `--measure-start-window` print the start time and quit. `tako-app --measure-typing <file>` types 500 keys in a file of the newest session, prints how long they took, and quits without saving. It needs `--features measure`, which turns on GPUI's frame journal ([TDD 0012](../docs/tdds/0012-editor.md#speed)). `--measure-terminal` types 1,000 characters into a terminal, prints how long they took to show, and quits ([TDD 0016](../docs/tdds/0016-terminal.md#speed)).
- **`make check-scroll`** builds release and draws a 10,000-line diff while it scrolls, with no window. It fails when a frame takes over 8.3 ms ([TDD 0011](../docs/tdds/0011-git.md#checks)). It isn't in CI. Run it when the Mac is quiet.
- **`make check-typing`** builds release and types in the same sample files, with no window. A fake language server sends its largest answers between the keys. It also types in text search, with 1,000 new lines after each key. It fails when the 99th percentile of the keys is 16 ms or more. It isn't in CI. Run it when the Mac is quiet.
- **`make check-terminal`** builds release and types into a terminal with no window. It fails when the 99th percentile from a key to its frame is 16 ms or more ([TDD 0016](../docs/tdds/0016-terminal.md#speed)). It isn't in CI. Run it when the Mac is quiet.
- **CI** runs the same checks on each push to `main`, and on each PR with the `run-ci` label. See [.github/](../.github/about.md#pr-checks).
