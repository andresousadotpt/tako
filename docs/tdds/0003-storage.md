# 0003 Files in ~/.tako and the indexes

**Status:** Accepted · 2026-12-19

## Context

`~/.tako` is the one source of truth: plain files you own. On top of them, `takod` keeps search indexes in a cache it can always rebuild. This TDD plans both. It's the plan for [#7](https://github.com/andresousadotpt/tako/issues/7) (the layout and `settings.yaml`) and [#8](https://github.com/andresousadotpt/tako/issues/8) (the indexes).

It follows these docs:

| Doc                                                         | What it decides for this build                                                                                       |
| ----------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| [ADR 0002](../adrs/0002-process-model.md)                   | `takod` owns the files in `~/.tako` and indexing. The socket is `~/.tako/takod.sock`, in a `0700` folder             |
| [ADR 0005](../adrs/0005-storage-search.md)                  | Files first, indexes are a cache. SQLite, FTS5, tantivy, `ignore`, `notify`, `blake3`, `serde-saphyr`                |
| [ADR 0006](../adrs/0006-system.md)                          | Crash reports in `~/.tako/crashes`. No encryption: tako relies on FileVault and warns on first run if it's off       |
| [ADR 0008](../adrs/0008-release.md#the-cask)                | The cask's `zap` removes `~/Library/Caches/tako` and `~/Library/Logs/tako`, and never `~/.tako`                      |
| [ADR 0012](../adrs/0012-mcp-servers.md)                     | `~/.tako/mcp.json` holds your MCP servers                                                                            |
| [ADR 0014](../adrs/0014-trust-sandbox.md)                   | Repo trust asks again when a repo's config changes. A bot reads none of `~/.tako`, and its memory only through tools |
| [ADR 0018](../adrs/0018-bot-files.md)                       | Bot and schedule files, and bot memory in `~/.tako/memory/`                                                          |
| [Where files live](../product/sessions.md#where-files-live) | What goes in `~/.tako`, global or repo. tako knows a repo by its git remote                                          |
| [Settings](../product/settings.md#one-file)                 | Every setting is in `~/.tako/settings.yaml`. Change it in the UI or the file, and the other one updates              |
| [TDD 0001](0001-token-use.md#data)                          | The usage log in `~/.tako/usage/`                                                                                    |

[TDD 0002](0002-takod.md) plans `takod` and the socket protocol. It owns `takod.sock`, `takod.lock`, the `TAKO_HOME` override, and the `0700` mode on `~/.tako`. This TDD follows it, and names its socket methods in 0002's `noun.verb` style.

## Goals

- A fresh Mac gets the full `~/.tako` layout on the first `takod` start. An existing `~/.tako` keeps every file.
- One rule turns any git remote into one **repo ID**, so the same repo in two folders is one repo.
- A hand edit to `settings.yaml` reaches a running `takod` and the app within 1 second, without a restart.
- A change in the app writes only the line it changed. Your comments, order, and other lines stay.
- Delete `~/Library/Caches/tako`, and `takod` rebuilds every index from the files, with nothing lost.
- A changed file re-indexes only its changed chunks, with no full rebuild.
- Search keeps working while a full rebuild runs.

## Non-goals

- **Vectors and embeddings.** Search by meaning is off by default ([ADR 0005](../adrs/0005-storage-search.md#grep-first-embeddings-second)). Its index gets its own TDD. This one keeps chunk IDs stable, so vectors can key on them later.
- **The learning data formats.** The learner model, practice items, and review logs get their file names here. [TDD 0021](0021-learner-model.md) and [TDD 0022](0022-learning-gates.md) set the fields.
- **Repo files.** `.tako/` and `.agents/` in a repo belong to the repo and the team. This TDD only says how `takod` watches them.
- **Worktrees, session files, and adapters.** [TDD 0005](0005-agents.md) plans them. This TDD only lists their folders.
- **Sync.** tako doesn't sync `~/.tako` between Macs. You can put it in git or a sync tool yourself.
- **Encryption.** FileVault covers it ([ADR 0006](../adrs/0006-system.md)).

## Design

```
  you, your editor, agents            the app, the tako CLI
          │ edit files                         │ socket (TDD 0002)
          ▼                                    ▼
  ~/.tako ──────────────► ┌──────────────── takod ─────────────────┐
  library repos           │ watcher ──► router ──► settings store  │
                          │                 │                      │
                          │                 ├──► definitions       │
                          │                 │   (arms, bots, ...)  │
                          │                 ▼                      │
                          │             indexer ──► SQLite writer  │
                          │                 │                      │
                          │                 └─────► tantivy writer │
                          │ search ◄── SQLite readers, tantivy     │
                          └─────────────────────────────────────────┘
                                            │
                                            ▼
                               ~/Library/Caches/tako
```

### Parts

| Part           | Job                                                                                                   |
| -------------- | ----------------------------------------------------------------------------------------------------- |
| Layout         | Creates the folders and files under `~/.tako` that are missing, on start                              |
| Repo ID        | Turns a folder into its repo ID from the git remote                                                   |
| YAML loader    | Splits frontmatter on `---`, parses YAML with `serde-saphyr`, and reports errors with line and column |
| Settings store | Holds `settings.yaml` in memory. Writes one key at a time. Tells clients when it changes              |
| Watcher        | One `notify` watcher for `~/.tako` and the library roots. Debounces and passes paths to the router    |
| Router         | Sends each changed path to the part that owns it: settings, definitions, or the indexer               |
| Indexer        | Hashes files and chunks with `blake3`, and updates SQLite and tantivy                                 |
| SQLite writer  | The one connection that writes. Runs jobs from a queue, in batches                                    |
| Search         | Read-only SQLite connections and one tantivy reader. Serves the search requests                       |

### ~/.tako

```text
~/.tako/                         0700
├── settings.yaml                your settings
├── mcp.json                     your MCP servers
├── takod.sock                   the socket, 0600 (TDD 0002)
├── takod.lock                   one takod per user, 0600 (TDD 0002)
├── arm-folders.yaml             folders with no repo where an arm worked (TDD 0011)
├── agents/<name>.yaml           agent profiles
├── skills/<name>/SKILL.md       skills
├── arms/<name>.yaml|.md         arms
├── loops/<name>.yaml            loops
├── bots/<name>.md               bots
├── bots/faces/<name>.png        uploaded bot faces
├── schedules/<name>.yaml        schedules
├── schedule-runs/<name>/        a global schedule's runs and logs (TDD 0031)
├── schedule-runs/<repo ID>/<name>/  a repo schedule's runs and logs
├── triggers.json                when each bot and schedule was last due
├── syntax-themes/<name>.json    your syntax themes (TDD 0012)
├── memory/<name>/               a global bot's memory
├── memory/<repo ID>/<name>/     a repo bot's memory
├── notes/<slug>.md              notes
├── practice/                    practice items, not tied to one repo
├── practice/reviews.jsonl       the review log for practice items with no repo
├── practice/flash-round.json    when tako last offered a flash round
├── learner/                     the learner model, not tied to one repo
├── repos/<repo ID>/             everything tako keeps about one repo, or a folder with a folder ID
├── repos/scratch/settings.yaml  your language server choices for all scratch folders
├── usage/YYYY-MM.jsonl          the usage log
├── sessions/<session>.yaml      session files
├── sessions/<session>/task-<n>.yaml  a session's tasks: the plan and its compares
├── sessions/<session>/task-<n>-run.yaml  a task's loop: where it is, and each arm's handoff
├── sessions/<session>/activity.jsonl  what each arm did, turn by turn (TDD 0020)
├── sessions/<session>/trust/<repo ID>/<arm>.yaml  what you trusted in each worktree
├── sessions/<session>/git-folders/<repo ID>/<arm>  where the git folder of each worktree is
├── sessions/<session>/pull-requests.yaml  its PR draft and pull requests
├── sessions/<session>/merged/<arm>.yaml  what the diff story of a merged change needs
├── sessions/<session>/copies/<folder hash>/  tako's copies of a folder with no repo (TDD 0017)
├── adapters/                    npm adapters, in <package>@<version>/, or with -alone
├── installed-agents/            agents you installed from the list, in <name>@<version>/
├── node/                        tako's own Node, when you have none
├── worktrees/                   one per arm, in <repo ID>/<session>/<arm>/, and heartbeats/
├── tries/<random name>/         the copy that a coding exercise's test runs in (TDD 0023)
├── scratch/<session>/           the scratch folder of a session with no folder (TDD 0017)
├── cargo/<repo ID>/             the Rust libraries of a repo, for its language server (TDD 0012)
└── crashes/                     crash reports
```

Each file, its format, and who writes it:

| Path                                | Format                                                                                                                                                                                                                                                                                                                                                                                                                                                              | Writes                                   | Read by              |
| ----------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------- | -------------------- |
| `settings.yaml`                     | YAML                                                                                                                                                                                                                                                                                                                                                                                                                                                                | You, and `takod` for a change in the app | Settings store       |
| `mcp.json`                          | JSON, `mcpServers` ([ADR 0012](../adrs/0012-mcp-servers.md))                                                                                                                                                                                                                                                                                                                                                                                                        | You, an agent you approve, `takod`       | MCP list             |
| `takod.sock`                        | Unix socket                                                                                                                                                                                                                                                                                                                                                                                                                                                         | `takod`                                  | App, CLI, notifier   |
| `takod.lock`                        | Empty file, held with `flock` ([TDD 0002](0002-takod.md#files))                                                                                                                                                                                                                                                                                                                                                                                                     | `takod`                                  | `takod`              |
| `arm-folders.yaml`                  | YAML: `folders`, the real path of each folder with no repo where an agent started ([TDD 0011](0011-git.md#a-repo-in-a-folder-where-an-arm-worked)). A path stays after its session ends. Also `settings`, a hash of each [setting a repo there started with](0011-git.md#settings-a-repo-started-with), and their `key`                                                                                                                                             | `takod`                                  | Git                  |
| `agents/`                           | YAML ([ADR 0003](../adrs/0003-agents.md#agent-profiles))                                                                                                                                                                                                                                                                                                                                                                                                            | You                                      | Definitions          |
| `skills/`                           | A folder with a `SKILL.md`                                                                                                                                                                                                                                                                                                                                                                                                                                          | You, an agent you approve                | Agents               |
| `arms/`, `loops/`                   | YAML, or Markdown with frontmatter for arms                                                                                                                                                                                                                                                                                                                                                                                                                         | You, the loop canvas through `takod`     | Definitions          |
| `bots/`, `schedules/`               | [ADR 0018](../adrs/0018-bot-files.md)                                                                                                                                                                                                                                                                                                                                                                                                                               | You                                      | Definitions          |
| `schedule-runs/`                    | `runs.jsonl`: a line when a run starts, and one when it ends or you saw it. `<run ID>.log`: its output, with secrets removed. The last 50 runs of each schedule ([TDD 0031](0031-schedules.md#data))                                                                                                                                                                                                                                                                | `takod`                                  | The Schedules page   |
| `triggers.json`                     | JSON: per bot and schedule, when it was last due, and if you turned a global one off ([TDD 0031](0031-schedules.md#data)). Per bot, also what waits in line, what its heartbeat saw, and why it paused ([TDD 0030](0030-bots.md#data))                                                                                                                                                                                                                              | `takod`                                  | The timer            |
| `memory/`                           | [Bot memory](../product/bots/memory.md): `MEMORY.md`, `facts/`, `waiting/`, `episodes/`, and a git repo                                                                                                                                                                                                                                                                                                                                                             | The bot, through `takod`'s MCP tools     | Indexer (FTS5)       |
| `notes/`                            | Markdown with frontmatter                                                                                                                                                                                                                                                                                                                                                                                                                                           | You, sessions and bots through `takod`   | Indexer (FTS5)       |
| `practice/`, `learner/`             | Markdown, JSON, and JSONL ([TDD 0021](0021-learner-model.md#data), [TDD 0022](0022-learning-gates.md#practice-items))                                                                                                                                                                                                                                                                                                                                               | `takod`                                  | Learning             |
| `practice/reviews.jsonl`            | JSONL, append only: the FSRS review log for practice items with no repo, like one about OAuth ([ADR 0005](../adrs/0005-storage-search.md))                                                                                                                                                                                                                                                                                                                          | `takod`                                  | Learning             |
| `practice/flash-round.json`         | JSON: the time of the last offer of a flash round, so at most one comes an hour, also after a restart ([TDD 0026](0026-flash-rounds.md#data))                                                                                                                                                                                                                                                                                                                       | `takod`                                  | Learning             |
| `repos/<repo ID>/`                  | See below                                                                                                                                                                                                                                                                                                                                                                                                                                                           | You and `takod`                          | See below            |
| `usage/`                            | JSONL, append only ([TDD 0001](0001-token-use.md#data))                                                                                                                                                                                                                                                                                                                                                                                                             | `takod`                                  | Usage totals         |
| `sessions/`                         | YAML: a session's title, folders, repos, mode, and arms ([TDD 0005](0005-agents.md#sessions)). `debt_reminded` says you saw its [learning-debt reminder](0027-progress.md#the-reminder). During a [save of its scratch folder](0017-no-repo.md#save-a-scratch-folder), also `saving` or `saved`: where the files go. An arm keeps the end of its `old_thread` there until its next prompt. `session.delete` removes it ([TDD 0011](0011-git.md#removing-worktrees)) | `takod`                                  | Sessions             |
| `sessions/<session>/activity.jsonl` | JSONL, append only: a line when a turn starts and one when it ends ([TDD 0020](0020-activity.md#data)). Goes with its session                                                                                                                                                                                                                                                                                                                                       | `takod`                                  |
| `sessions/<session>/trust/`         | YAML, one file per worktree, in `<repo ID>/<arm>.yaml`: the hash of each config file that passed the trust check there ([TDD 0006](0006-gates.md#the-arms-worktree)). Goes with its session                                                                                                                                                                                                                                                                         | `takod`                                  | Repo trust           |
| `sessions/<session>/git-folders/`   | Plain text, one file per worktree, in `<repo ID>/<arm>`: the path of its git folder, like `<repo>/.git/worktrees/<arm>` ([TDD 0011](0011-git.md#git-module)). Goes with its session                                                                                                                                                                                                                                                                                 | `takod`                                  | Git                  |
| `sessions/<session>/`               | YAML: one file per task, with your prompt, its plan, and its compares ([TDD 0014](0014-plan-compare.md#data)), one per task with a loop, for the run ([TDD 0019](0019-arms-and-loops.md#data)), `pull-requests.yaml` ([TDD 0011](0011-git.md#push-and-pull-requests)), and one file per merged arm in `merged/` ([TDD 0011](0011-git.md#after-a-pull-request-merges)). Goes with its session                                                                        | `takod`                                  | Tasks, pull requests |
| `sessions/<session>/copies/`        | One bare git repo per plain folder, with no remote and mode `0700` ([TDD 0017](0017-no-repo.md#the-copies)). Goes with its session                                                                                                                                                                                                                                                                                                                                  | `takod`                                  | Diff tab, undo       |
| `adapters/`                         | An npm install, with a `blake3` hash of every file ([TDD 0005](0005-agents.md#adapters))                                                                                                                                                                                                                                                                                                                                                                            | `takod`                                  | Adapters             |
| `installed-agents/`                 | One folder per agent and version, with a `blake3` hash of every file, and `<name>.json`: what the registry said about it ([TDD 0005](0005-agents.md#agents-you-install))                                                                                                                                                                                                                                                                                            | `takod`                                  | Agents you install   |
| `node/`                             | The pinned Node, with a `blake3` hash of every file ([TDD 0005](0005-agents.md#node))                                                                                                                                                                                                                                                                                                                                                                               | `takod`                                  | Node                 |
| `worktrees/`                        | Git worktrees, one per arm ([TDD 0005](0005-agents.md#worktrees)). Each goes with its session. `heartbeats/` has one per bot whose heartbeat runs a command ([TDD 0030](0030-bots.md#triggers))                                                                                                                                                                                                                                                                     | `git`, and the arms                      | Arms, code views     |
| `tries/`                            | The files of one commit, a temp folder, and the sandbox profile, mode `0700` ([TDD 0023](0023-practice.md#the-coding-exercise)). Goes after the answer, and when `takod` starts                                                                                                                                                                                                                                                                                     | `takod`                                  | Practice page        |
| `scratch/<session>/`                | Any files, mode `0700` ([TDD 0017](0017-no-repo.md#a-session-with-no-folder)). Goes with its session, after `takod` shows you the files, or when you save it as a folder                                                                                                                                                                                                                                                                                            | The arms, you                            | Arms, code views     |
| `cargo/<repo ID>/`                  | Cargo's own folder format: `registry/` and `git/` ([TDD 0012](0012-editor.md#in-takos-sandbox)). Goes with the repo's last session                                                                                                                                                                                                                                                                                                                                  | rust-analyzer                            | rust-analyzer        |
| `crashes/<time>-<program>.txt`      | Plain text: a stack trace with secrets removed ([ADR 0006](../adrs/0006-system.md)). See [crates/](../../crates/README.md#crash-reports)                                                                                                                                                                                                                                                                                                                            | The crash handler                        | Settings › Privacy   |

A repo's folder, `~/.tako/repos/github.com/acme/api/`:

| File                  | Format                                                                                                                                                                                                                                                                                     | Writes                               |
| --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------ |
| `settings.yaml`       | YAML: the [repo settings](../product/sessions.md#where-files-live), like `learning_dial` and `default_loop`. `on` lists the repo bots and schedules you turned on, each with the folder it runs in. `language_servers` holds your choices for the editor ([TDD 0012](0012-editor.md#data)) | You, and `takod` from the Repos page |
| `knowledge.md`        | Markdown: the repo's [business knowledge](../learning/model.md#business-knowledge)                                                                                                                                                                                                         | You, and `takod` when you pin a rule |
| `trust.yaml`          | YAML: when you trusted the repo, and a `blake3` hash of each config file you trusted ([TDD 0006](0006-gates.md#repo-trust))                                                                                                                                                                | `takod`, when you pick **Trust**     |
| `trusted/`            | A copy of each config file you trusted, for the diff when one changes                                                                                                                                                                                                                      | `takod`, when you pick **Trust**     |
| `trusted-before.yaml` | YAML: per config file, the last 20 hashes you trusted ([TDD 0006](0006-gates.md#the-arms-worktree))                                                                                                                                                                                        | `takod`, when you pick **Trust**     |
| `trusted-before/`     | A copy of each file those hashes stand for, for the diff                                                                                                                                                                                                                                   | `takod`, when you pick **Trust**     |
| `program_files/`      | A copy of each version of a program file you accepted for a language server, in one folder per path ([TDD 0012](0012-editor.md#program-files))                                                                                                                                             | `takod`, when you choose             |
| `reviews.jsonl`       | JSONL, append only: the FSRS review log ([ADR 0005](../adrs/0005-storage-search.md))                                                                                                                                                                                                       | `takod`                              |
| `merged.jsonl`        | JSONL, append only: when each pull request that tako opened was merged, and its link ([TDD 0027](0027-progress.md#what-tako-starts-to-save))                                                                                                                                               | `takod`                              |
| `events.jsonl`        | JSONL, append only: what you answered, read, and wrote in this repo ([TDD 0021](0021-learner-model.md#data))                                                                                                                                                                               | `takod`                              |
| `areas.json`          | JSON: the concepts of each file, and its numbers for you to read ([TDD 0021](0021-learner-model.md#data))                                                                                                                                                                                  | `takod`                              |
| `proven-tests.jsonl`  | JSONL, append only: the command that passed for each coding exercise ([TDD 0023](0023-practice.md#the-coding-exercise))                                                                                                                                                                    | `takod`                              |
| `practice/`           | Markdown: the repo's practice items ([TDD 0022](0022-learning-gates.md#practice-items))                                                                                                                                                                                                    | `takod`, and you                     |

- **Shipped files.** Default arms, loops, and agent profiles ship inside `tako.app`, read only. A file in `~/.tako` with the same name wins. A repo file wins over both, after you trust the repo.
- **Outside `~/.tako`.** An arm's temp files, like a `deny` file or a bot's `sandbox.sb` ([TDD 0006](0006-gates.md#seatbelt-backend)), go in `$TMPDIR/tako/arms/<arm>/`, mode `0700`. `takod` deletes the folder when the arm stops ([TDD 0005](0005-agents.md#start-plan)).
- **Writes are atomic.** `takod` writes to a temp file in the same folder, syncs it, and renames it over the old one. A crash leaves the old file or the new one, never half of each.
- **JSONL appends** add one whole line per write. A reader skips a last line with no newline: it's a write still in progress.
- **Only `takod` writes** for the app and the CLI. They ask over the socket. You, your editor, and agents you approve write files directly. `takod` treats that as a hand edit. The one exception is the text of a [note](0025-notes.md#write): the app saves it itself, and `takod` treats that as a hand edit too.

#### First run

`~/.tako` is the tako home. `TAKO_HOME` sets another folder, for tests and CI only ([TDD 0002](0002-takod.md#files)). Every `~/.tako` path in this TDD means that folder.

On every start, `takod`:

1. Runs TDD 0002's first start steps: creates the home or sets it to `0700`, and takes `takod.lock`.
2. Creates each folder in the tree above that's missing, as `0700`.
3. Creates `mcp.json` as `{"mcpServers": {}}` and `settings.yaml` with only a link to the docs, if they're missing, as `0600`. It never overwrites a file: it writes a temp file and hard-links it to the name, which fails if the name exists. A setting that isn't in the file uses tako's default, so new defaults reach you. [Settings](../product/settings.md#one-file) shows a full file only as an example.
4. Binds `takod.sock`. Steps 2 and 3 come first, so a client that connects finds the full layout.
5. Checks FileVault with `fdesetup status`, on a blocking thread. When `~/.tako` didn't exist before step 1, and FileVault is off, the app shows a banner once: "FileVault is off. Your notes and bot memory are stored unencrypted." **Privacy and data** always shows the state.

The app reads the state with `filevault.check`. It returns `state` (`on`, `off`, or `unknown`) and `warn`. `warn` is true for the first call only, so the banner shows once. If `takod` restarts before the app asks, the banner doesn't show.

`fdesetup status` runs without admin rights: it printed "FileVault is On." for a normal user on macOS 26.5.1. If it fails, as on Linux or in a sandbox, the state is `unknown`, and there's no banner. A `DiskEncryption` trait wraps the call, so tests pass a fixed state.

### Repo ID

tako knows a repo by its remote, not its folder. The repo ID is the remote URL, cut down to `host/path`:

| Remote                                  | Repo ID                    |
| --------------------------------------- | -------------------------- |
| `git@github.com:acme/api.git`           | `github.com/acme/api`      |
| `https://github.com/Acme/API`           | `github.com/acme/api`      |
| `ssh://git@github.com:22/acme/api.git/` | `github.com/acme/api`      |
| `https://user@gitlab.com/group/sub/api` | `gitlab.com/group/sub/api` |
| No remote, first commit `9f2c…`         | `local/9f2c…`              |

1. **Pick the remote.** `origin`. With no `origin`, the first remote by name, other than `upstream`: see Forks below.
2. **Read its URL** with `git remote get-url`, so `url.<base>.insteadOf` rewrites apply. `takod` runs `/usr/bin/git`, with `core.fsmonitor` off, on a blocking thread.
3. **Parse it** with `gix-url`. It reads URLs, SCP-like SSH (`git@host:path`), and local paths.
4. **Cut it down.** Drop the scheme, user, password, and port (see Ports below). Lowercase the host and the path. Drop a trailing `/` and `.git`.
5. **No remote, or a local-path remote:** `local/` plus the hash of the repo's first commit. With several root commits, the smallest hash. With no commit yet, the folder isn't a repo for tako until the first commit. It has a [folder ID](#folder-id).
6. **Check it's a safe path.** Each `/` part uses only letters, digits, `.`, `-`, `_`, and `~`. Any other byte becomes `%XX`. Empty parts are dropped, and a `.` or `..` part becomes `%2E` or `%2E%2E`.

`repo.identify` returns the ID for a folder, or `null` when it isn't a repo yet.

- **Folders.** SQLite keeps a table of folder → repo ID. `takod` works out the ID again on each `repo.identify`, and for each folder of a session when you open it, add a folder, start an arm, or attach. You can change a remote at any time. It saves each ID in the `folders` table.
- **The ID changes** when you add a remote to a `local/` repo, or change `origin`. `takod` finds the old ID in the `folders` table. If `repos/<new ID>/` doesn't exist, `takod` moves `repos/<old ID>/` and `memory/<old ID>/` there. If it does, `takod` moves nothing and logs it. The app asks which one to keep when the Repos page comes.
- **The `folders` table is a cache too.** A full rebuild copies it into the new cache. A lost cache loses it, so the next ID change of a folder moves nothing.
- **Forks.** tako uses `origin` even when an `upstream` remote exists. A fork is your own repo, and one rule with no special cases is easy to predict. The cost: a fork and its source are two repos, with two brain maps.
- **Ports.** Dropping the port merges a self-hosted server's SSH and HTTPS remotes, which is the aim. It also merges two servers on one host that differ only by port. That's rare, so tako accepts it.
- **A bot can't be named `local` or `folder`.** A global bot's memory is in `memory/<name>/`, and a repo bot's in `memory/<repo ID>/<name>/` ([ADR 0018](../adrs/0018-bot-files.md#where-they-live)). A global bot named `local` would clash with `memory/local/…`, so `tako check` refuses that name. It refuses `folder` too, for a [folder ID](#folder-id). A bot name can't hold a `.`, so hosts like `github.com` can't clash.
- **Case.** GitHub and GitLab paths aren't case-sensitive, so lowercase is safe there `[AI INFERRED]`. A host with case-sensitive paths could merge two repos whose names differ only in case.

### Folder ID

A folder with no repo ID gets a folder ID: a folder with no git, or a repo with no commit and no remote. It's `folder/` and a `blake3` hash of three things:

- **The folder's real path.**
- **Its inode.**
- **The time it was made.** On a disk that doesn't keep it, only the path and the inode count.

So another folder at the same path is a new folder, and tako asks for your trust and your choice again.

- **What it's for:** the folder's trust, the [language server choice](0012-editor.md#with-no-repo), the program files you accepted, and the Cargo folder. They're in the same places as for a repo, like `repos/folder/<hash>/settings.yaml`.
- **What it isn't for:** `repo.identify` still returns `null`, and git, pull requests, and arms still see no repo.
- **The first commit** gives the folder a `local/` ID. `takod` then moves the data there, with the same rules as a repo ID that changes. It does so only when the repo's top folder is this folder.
- **A repo with a remote gets nothing.** tako asks again, since its code can be someone else's.

### YAML and frontmatter

One loader reads every YAML file and every Markdown file with frontmatter.

- **Frontmatter.** The file starts with a line that is exactly `---`. The YAML runs to the next line that is exactly `---`. The rest is the body. A file with no first `---` has no frontmatter. A first `---` with no second one is an error. The loader takes `\n` and `\r\n`, and drops a BOM.
- **Parse.** `serde-saphyr` into the file's Rust type. Fields have defaults, so a missing key means the default. Unknown keys are a warning, not an error, so a newer file still loads. `settings.yaml` has no Rust type yet: the store keeps it as a tree of values, and each feature that adds a setting adds its key and default.
- **Budgets.** `serde-saphyr`'s `Budget` limits nesting to 64 levels, and the loader refuses a file over 1 MiB, so a broken file can't use all the memory.
- **Errors** carry the path, line, and column, with `serde-saphyr`'s snippet. [`tako check`](#tako-check) prints the same text.

### tako check

`tako check [folder]...` checks your tako files, and those of each folder, without running anything. With no folder, it checks the current folder.

1. The CLI makes each folder absolute, connects to `takod`, and starts it if needed, like `tako <folder>`.
2. It calls `file.check` with the folders. `takod` reads the files with the same parsers it loads them with, so the errors match what the app shows.
3. The CLI prints one line per problem, errors first, then a count. Paths are absolute: this example writes your home as `~`.

```text
~/.tako/settings.yaml:3:11: error: exec(ls): "exec" isn't a rule type. Use run, edit, read, fetch, or mcp.
~/repos/api/.agents/mcp.json:4:9: warning: linear: a Keychain value in args shows to other programs on your Mac. Put it in env.
Checked 4 files: 1 error, 1 warning.
```

| File                                                  | What it checks                                                                                                                                         |
| ----------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `~/.tako/agents/*.yaml`                               | Each [agent profile](0005-agents.md#agent-profiles): it parses, its `lock` file exists, and no two share a `name`                                      |
| `arms/` in `~/.tako` and in each folder's `.tako/`    | Each arm file ([ADR 0024](../adrs/0024-arm-and-loop-files.md)). Two arms that replace the same one are an error. One that replaces nobody is a warning |
| `loops/` in `~/.tako` and in each folder's `.tako/`   | Each loop file ([ADR 0024](../adrs/0024-arm-and-loop-files.md#loop-file)). An arm that nobody has is an error                                          |
| `~/.tako/settings.yaml`                               | It parses, and each rule under `permissions` ([TDD 0006](0006-gates.md#rules))                                                                         |
| `.tako/permissions.yaml` in each folder               | It parses, and each rule. `drop` is an error here                                                                                                      |
| `~/.tako/mcp.json`, `.agents/mcp.json` in each folder | Each server ([TDD 0007](0007-mcp.md)). A `${keychain:…}` in a repo file or with a bad name is an error. One in `args` is a warning                     |
| `~/.tako/syntax-themes/*.json`                        | It parses as a theme file ([TDD 0012](0012-editor.md#syntax-themes))                                                                                   |

- **Exit code.** `0` with no errors, even with warnings. `1` with any error.
- **Repo files before trust.** `file.check` reads a folder's files even when you haven't trusted the repo. It only reads them, so nothing runs.
- **Place.** A parse error has the line and column from the parser. A bad rule or server has the line and column where its text first shows in the file.
- **Arms, loops, bots, and schedules** join the list when their files come.

### settings.yaml

The settings store keeps the parsed settings and the file's bytes in memory.

**Read.** On start, and when the watcher reports a change:

1. Read the bytes. If they match the last ones, stop. This drops the echo of `takod`'s own writes. A file this small needs no hash.
2. Parse. If it fails, keep the last good settings, and send `file.failed` with the path, line, and column. The app shows a banner with the line, the column, and **Ask an agent**. Nothing overwrites your file.
3. If it parses, swap in the new settings, and send `settings.changed` with the keys that changed. A key is a path, like `["notify", "bot_stuck"]`. A list changes as one key. When a broken file parses again, `settings.changed` goes out even with no changed keys.

**Write.** The app calls `settings.set` with the key path, the new value, and the value it showed you. `shown` is the value from `settings.get`, or `null` when the key isn't in the file:

1. Read the file again, and parse it.
2. If the key's value on disk isn't the value the app showed, refuse with a conflict. The app shows the value from the file, with "Changed in the file".
3. Edit the key with `yaml-edit`: it replaces the value, adds a missing key at the end of its parent block, or adds the parent block at the end of the file. A `null` value removes the key, so tako's default applies again.
4. Parse the result, and check that the key holds the new value.
5. Write the file atomically, keep its mode, and send `settings.changed`. A symlinked `settings.yaml` is written through the link.

This keeps your comments, your order, and every other line. A new list or block uses 2-space indents. While the file doesn't parse, writes are refused with "Fix settings.yaml first".

**Watch.** The watcher covers `~/.tako`. Most editors save by writing a new file and renaming it, so the router matches on the path, not the inode.

**A repo's settings** are in `repos/<repo ID>/settings.yaml`. They hold `git.host` and `git.base_remote` ([TDD 0011](0011-git.md#git-host-layer)), and `git.hooks`, which turns git hooks on when `takod` makes a worktree, commits, and pushes ([TDD 0011](0011-git.md#push-and-pull-requests)). `git_host.set` edits a key the same way. `takod` reads the file each time it needs it. When the file changes, `takod` tells the app and checks the language servers again. The [Repos page](0024-repos-page.md) saves `learning_dial` and `default_loop` there.

### Watcher

- **One watcher.** `notify` with the FSEvents backend. `takod` gathers every path it hears for 250 ms, drops repeats, and handles them together. It has its own debounce, because `notify-debouncer-full` loses the old name of a file that moves right after a change.
- **Roots.** `~/.tako`, each [knowledge library](../product/workspace.md#knowledge-library) root, and the `.tako/` and `.agents/` folders of each repo in an open session, for repo trust.
- **Root limit.** `notify` allows at most a twelfth of the soft open-file limit in FSEvents roots per process: 21 at the macOS default of 256. `takod` raises its soft limit to the hard limit on start. When roots share a parent, it watches the parent once.
- **Missed events.** On a `Rescan` flag, or an error from the watcher, `takod` walks that root again. It also walks every root on start, since nothing watched while it was off.
- **What #7 and #8 built.** One watcher on `~/.tako`, recursive. It drops paths in `sessions/`, `schedule-runs/`, `adapters/`, `installed-agents/`, `node/`, `worktrees/` (#23), `scratch/`, `tries/`, and `cargo/`. It sends `settings.yaml` to the settings store, and every other path to the indexer, which keeps only `notes/`, `memory/`, `repos/`, and library roots. Each library root gets its own recursive watch on the same watcher. An error or a `Rescan` flag reads `settings.yaml` again and walks every root. Definitions and the review logs come with their features.
- **What #28 built.** Repo trust has its own watcher on each session folder. It keeps only `.tako/` and `.agents/mcp.json`, and sends them to repo trust ([TDD 0006](0006-gates.md#repo-trust)).
- **Router.**

    | Path                                                                                                         | Goes to                                                                            |
    | ------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------- |
    | `settings.yaml`, `repos/*/settings.yaml`                                                                     | Settings store                                                                     |
    | `mcp.json`, `agents/`, `arms/`, `loops/`, `bots/`, `schedules/`                                              | Definitions: reload, then `tako check`                                             |
    | `notes/`, `memory/`, `repos/*/knowledge.md`                                                                  | Indexer, FTS5                                                                      |
    | `repos/*/reviews.jsonl`, `practice/reviews.jsonl`                                                            | Practice, which keeps them in memory ([TDD 0023](0023-practice.md#the-review-log)) |
    | `usage/`                                                                                                     | Its owner, which copies new lines into SQLite                                      |
    | `syntax-themes/`                                                                                             | The app, as a `settings.changed` with `syntax_theme`                               |
    | A library root                                                                                               | Indexer, tantivy                                                                   |
    | A repo's `.tako/` or `.agents/`                                                                              | Repo trust                                                                         |
    | `sessions/`, `schedule-runs/`, `adapters/`, `installed-agents/`, `node/`, `worktrees/`, `scratch/`, `tries/` | Nothing: the router drops them, and a walk skips them                              |

### The cache

```text
~/Library/Caches/tako/
├── version          one line: the index format number
├── tako.db          SQLite, with tako.db-wal and tako.db-shm
├── code/            the tantivy index
├── meaning.db       the vectors for search by meaning
├── usage.db         the tokens used, added up from the usage log
├── acp-registry.json  the last list of agents tako read (TDD 0005)
└── models/          the model files for search by meaning
```

On Linux the folder is `$XDG_CACHE_HOME/tako`, or `~/.cache/tako` ([ADR 0005](../adrs/0005-storage-search.md)). With `TAKO_HOME` set, the cache goes in `$TAKO_HOME/cache/`, so a CI run or a test home never touches your real cache. `takod`'s config holds the cache folder, so tests pass a temp folder.

- **`version`.** `takod` has one index format number, now `1`. It goes up when the tokenizer, the chunker, or the tantivy schema changes. If the file is missing or holds another number, `takod` deletes the cache and starts a new one. It keeps `meaning.db` and `models/`, because they take long to get back, and `usage.db`, which has its own source.
- **A new cache starts empty.** The walk on start fills it, the same walk that catches changes made while `takod` was off. Search finds each file as soon as it's indexed.
- **Nothing in the cache is source.** Every row comes from a file, or from the ACP registry. Lose it, and you lose only time.

### Logs

`takod` writes its `tracing` logs to `~/Library/Logs/tako/`, the macOS folder for logs. Like the cache, they aren't source, and the cask's `zap` removes them ([ADR 0008](../adrs/0008-release.md#the-cask)). With `TAKO_HOME` set, the logs go in `$TAKO_HOME/logs/`, so a test never touches your real logs.

### SQLite

`rusqlite` with the `bundled` feature. Its build turns on FTS5 (`SQLITE_ENABLE_FTS5`), and ships SQLite 3.54.1 in rusqlite 0.43.0.

**Pin `rusqlite` 0.43.** `rusqlite_migration` 2.9.0 needs it. `rusqlite` 0.44.0 came out on 2026-12-10. Move to it when `rusqlite_migration` supports it.

**Linux check.** The bundled build compiles SQLite's C code, which needs a C compiler for the target. `make check-linux` only type-checks, so it sets `LIBSQLITE3_SYS_USE_PKG_CONFIG=1`, and the build script skips the C code.

**One writer, many readers.** All in `takod`. The app and the CLI never open the database.

- **Writer.** One thread, `takod-index`, owns the only read-write connection and the tantivy writer. The indexer runs on it too. Other parts send it jobs on a channel: changed paths, a rescan, the library list, a folder's repo ID, and a rebuild. It joins the jobs waiting in the queue into one batch. A walk commits every 200 files, so a big re-index doesn't hold the lock for long.
- **Readers.** A pool of read-only connections, one per search at a time, on tokio's blocking threads. It keeps up to 4 idle ones.
- **Pragmas** on every connection, outside migrations:

    | Pragma               | Why                                                                                       |
    | -------------------- | ----------------------------------------------------------------------------------------- |
    | `journal_mode=WAL`   | Readers don't block the writer, and the writer doesn't block readers                      |
    | `synchronous=NORMAL` | In WAL mode it can't corrupt the file. A power cut can lose the last commit: it's a cache |
    | `busy_timeout=5000`  | A reader waits for a checkpoint instead of failing                                        |
    | `foreign_keys=ON`    | The bundled build already turns it on. Set it anyway, so the code says it                 |

**Migrations.** `rusqlite_migration`, with every migration in `takod` as SQL text, in `crates/takod/src/index/migrations/`. It keeps its place in `user_version`, not in a table.

- A migration runs in one transaction on start, before the writer takes jobs.
- **Down** means a newer tako made the file. `takod` deletes the cache and rebuilds. It never runs a down migration.
- **A failed migration** also deletes the cache and rebuilds. The files are the source, so this is always safe.
- A test checks `Migrations::validate()` on every build.

**Tables.** Other features add their own tables with their own migrations, like usage totals.

```sql
CREATE TABLE repos (
    id        TEXT PRIMARY KEY,
    remote    TEXT
);

CREATE TABLE folders (
    path      TEXT PRIMARY KEY,
    repo_id   TEXT NOT NULL REFERENCES repos(id) ON DELETE CASCADE,
    seen_at   INTEGER NOT NULL
);

CREATE TABLE roots (
    id        INTEGER PRIMARY KEY,
    path      TEXT NOT NULL UNIQUE,
    kind      TEXT NOT NULL,
    repo_id   TEXT REFERENCES repos(id),
    state     TEXT NOT NULL,
    error     TEXT
);

CREATE TABLE files (
    id        INTEGER PRIMARY KEY,
    root_id   INTEGER NOT NULL REFERENCES roots(id) ON DELETE CASCADE,
    path      TEXT NOT NULL,
    size      INTEGER NOT NULL,
    mtime_ns  INTEGER NOT NULL,
    hash      BLOB NOT NULL,
    UNIQUE (root_id, path)
);

CREATE TABLE docs (
    id        INTEGER PRIMARY KEY,
    file_id   INTEGER NOT NULL UNIQUE REFERENCES files(id) ON DELETE CASCADE,
    kind      TEXT NOT NULL,
    bot       TEXT,
    repo_id   TEXT,
    author    TEXT,
    created   TEXT,
    title     TEXT NOT NULL,
    body      TEXT NOT NULL
);

CREATE VIRTUAL TABLE docs_fts USING fts5(
    title, body,
    content = 'docs', content_rowid = 'id',
    tokenize = 'unicode61 remove_diacritics 2',
    prefix = '2 3'
);

CREATE TABLE chunks (
    id         BLOB PRIMARY KEY,
    file_id    INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    start_line INTEGER NOT NULL,
    end_line   INTEGER NOT NULL,
    symbol     TEXT,
    lang       TEXT
);

CREATE TABLE notes (
    doc_id       INTEGER PRIMARY KEY REFERENCES docs(id) ON DELETE CASCADE,
    name         TEXT,
    session      TEXT,
    first_words  TEXT NOT NULL,
    error        TEXT,
    error_line   INTEGER,
    error_column INTEGER
);

CREATE TABLE note_areas (
    id      INTEGER PRIMARY KEY,
    doc_id  INTEGER NOT NULL REFERENCES notes(doc_id) ON DELETE CASCADE,
    kind    TEXT NOT NULL,
    name    TEXT NOT NULL,
    key     TEXT NOT NULL
);
```

| Table        | Holds                                                                                                                                         |
| ------------ | --------------------------------------------------------------------------------------------------------------------------------------------- |
| `repos`      | Each repo ID, and the remote it came from                                                                                                     |
| `folders`    | Each folder tako has seen, and its repo ID                                                                                                    |
| `roots`      | What tako indexes: `tako` for `~/.tako`, `library` for a library repo or folder. Its state: `ready`, `indexing`, or `stopped`, with the error |
| `files`      | Every indexed file, with its size, modified time, and `blake3` hash                                                                           |
| `docs`       | One row per note, fact, episode, `MEMORY.md`, or `knowledge.md`. `kind` says which. `bot` and `repo_id` scope bot memory                      |
| `docs_fts`   | FTS5 over `docs`, as an external content table                                                                                                |
| `chunks`     | One row per code chunk: where it is now. tantivy holds the text                                                                               |
| `notes`      | What only a note has: `name`, `session`, its first words, and why tako can't read it                                                          |
| `note_areas` | One row per link from a note to a code area or a concept                                                                                      |

- **Notes** have two more tables ([TDD 0025](0025-notes.md#find)). In `docs`, a note's `author` is its field `by`, `created` is `at`, and `repo_id` is `repo`.
- **Why `docs` holds the body.** An external content table reads its text from `docs`, so `snippet()` and `highlight()` work for search results. Notes and memory are small, so the copy costs little.
- **Keep FTS5 in step** with triggers on `docs`, as the FTS5 docs show: insert after insert, `'delete'` then insert after update, `'delete'` after delete.
- **Ranking.** `ORDER BY bm25(docs_fts, 5.0, 1.0)`, so a hit in the title counts 5 times a hit in the body `[AI INFERRED]` weights.
- **Tokenizer.** `unicode61` with `remove_diacritics 2`, so "café" finds "cafe" in any Latin script. `prefix = '2 3'` makes search as you type fast.
- **No stemmer.** Notes aren't all in English, and FTS5's `porter` stems English only. Without one, "retries" doesn't find "retry". The trial in plan step 6 found no clear gain, so tako keeps `unicode61`.
- **Query.** `docs.search` keeps only the words of your query, quotes each one, and matches the last one as a prefix: `oauth refr` becomes `"oauth" "refr"*`. So FTS5 syntax in a query can't fail, and search as you type works.
- **Snippets** mark each hit with `**`, as Markdown bold.
- **Bot memory `recall`** is a `docs_fts` query with `bot` and `repo_id` set, and `kind` in `fact` or `episode`. A global bot finds only rows with no `repo_id`. "By date" filters on `created`. A fact's `title` is its `description`.

### tantivy

One index for all code, in `code/`. tantivy 0.27.

| Field      | Type                                        | Why                                                     |
| ---------- | ------------------------------------------- | ------------------------------------------------------- |
| `chunk_id` | `STRING`, indexed and stored                | Links a hit to its row in `chunks`. Deletes by term     |
| `repo`     | `STRING`, indexed                           | Filters by repo. Deletes a whole repo by term           |
| `path`     | `TEXT`, with the code tokenizer             | Finds `retry` in `src/net/retry.rs`                     |
| `symbol`   | `TEXT`, with the code tokenizer             | A hit on a function name ranks high                     |
| `lang`     | `STRING`, indexed                           | Filters by language                                     |
| `body`     | `TEXT`, with the code tokenizer, not stored | The chunk's code. Results read the file for the snippet |

- **Code tokenizer.** tantivy's simple tokenizer, then a filter that also splits `camelCase` and `snake_case`, then lowercase. So `getUserName` matches "user name".
- **Features.** No default features: only `mmap` and `lz4-compression`. That leaves out zstd, which is C code, and the stemmer and stop words, which code search doesn't use.
- **One writer.** tantivy allows one `IndexWriter` per index, with a lock file. The indexer opens it when it has work, with 1 thread and a 20 MB budget, and drops it when the queue is empty. That frees its memory, which matters for the 200 MB [speed budget](../adrs/README.md#speed-budget). Commit after each batch.
- **A stale lock** after a crash: only one `takod` runs, since it holds `takod.lock`. So at start, `takod` deletes the lock file, as tantivy's docs say is safe.
- **Reader.** One `IndexReader`, with `ReloadPolicy::Manual`. The writer thread reloads it after each commit, so search sees the commit at once, with no file watch and no delay.
- **Search** runs BM25 in tantivy, gets chunk IDs, and reads the path and lines from `chunks`.

### Chunks

1. Walk the root with `ignore`. It skips what `.gitignore`, `.ignore`, and `.git/info/exclude` skip, and hidden files. Skip binary files (a NUL byte in the first 8 KB), and files over 1 MB `[AI INFERRED]` limit.
2. Parse the file with tree-sitter, and cut it at functions and classes ([ADR 0005](../adrs/0005-storage-search.md)). Each chunk keeps its symbol name. A language with no grammar is cut into 60-line windows `[AI INFERRED]` size.
3. A chunk's ID is `blake3(repo ID, path, chunk text)`, with each part's length before it, so parts can't run into each other. The path is relative to the root. A library folder that isn't a repo uses its own path in place of the repo ID.

The path is in the ID, so the same code in two files is two chunks. The line numbers aren't, so a chunk that only moved keeps its ID.

- **What #8 built.** No grammars yet: every file is cut into 60-line windows, and `symbol` stays empty. Grammars are C code, and they'd need a C compiler for Linux in `make check-linux`. So tree-sitter comes in its own issue. With windows, an edit that keeps the line count changes one chunk. Code that moves by a whole window keeps its IDs, but most moves change every window after them.
- **The same repo linked twice** gives the same chunk IDs. The second copy's chunks are skipped, so its hits point to the first copy.

### Re-index a changed file

```
file event
   │
   ▼
size and mtime same as files? ── yes ──► stop
   │ no
   ▼
blake3 of the file same as files.hash? ── yes ──► update size and mtime, stop
   │ no
   ▼
cut into chunks, hash each one
   │
   ├── ID in both old and new:  update start_line and end_line in chunks
   ├── ID only in the new set:  add to tantivy, insert into chunks
   └── ID only in the old set:  delete_term(chunk_id) in tantivy, delete from chunks
   │
   ▼
update files, commit SQLite, commit tantivy
```

- **Commit order.** tantivy first, then SQLite. A crash between the two leaves the old hash in `files`, so the next start indexes the file again. Each add deletes its `chunk_id` first, so adding a chunk twice is safe.
- A deleted file deletes its `files` row. The cascade removes its `docs` and `chunks` rows. The indexer deletes its chunks from tantivy. A deleted folder deletes every row under it.
- Notes and memory files skip the chunk step: one file is one `docs` row.
- A changed path that goes through a link inside `notes/`, `memory/`, or `repos/` leaves the index, as the walk skips it too.
- **Order.** `~/.tako` first, since it's small and you search it most. Library roots after, at utility priority `[AI INFERRED]`, so indexing doesn't slow your work.

### Full rebuild

**Rebuild** in Settings › Privacy and data calls `index.rebuild`. When the cache is missing, its `version` doesn't match, or a migration fails, `takod` deletes the cache and starts a new one, which the walk on start fills (see [The cache](#the-cache)).

1. Create `~/Library/Caches/tako/rebuild/`, with a new `tako.db` and `code/`. Copy the `repos` and `folders` rows into it.
2. Walk every root, and index every file into the new folder. Send `index.progress`: files done, and the total.
3. Search keeps using the old cache. File changes during the rebuild wait in the writer's queue.
4. When the walk ends, close the new writer. Take the readers' lock, so searches wait. Close the old readers and writer. Move the old `version`, `tako.db`, and `code/` into `old/`, then the new ones up from `rebuild/`, with `version` last. Delete `old/` and `rebuild/`.
5. Open the new readers, and release the lock. Re-index the queued paths.

A crash in step 4 leaves no `version` file, so the next start makes a new cache. A rebuild that `takod` stops before step 4 deletes `rebuild/`.

### Interfaces

`takod` adds these methods and notifications. They follow [TDD 0002](0002-takod.md)'s `noun.verb` rules, and TDD 0002 lists them. #7 built the first six.

| Name               | Kind         | Holds                                                                                                            |
| ------------------ | ------------ | ---------------------------------------------------------------------------------------------------------------- |
| `settings.get`     | Request      | The settings, and the parse error if the file is broken                                                          |
| `settings.set`     | Request      | Key path, new value, the value the app showed. Returns ok or a conflict                                          |
| `settings.changed` | Notification | The keys that changed                                                                                            |
| `file.failed`      | Notification | A file in `~/.tako` that doesn't parse: path, line, column, message                                              |
| `file.check`       | Request      | `folders`. Returns `checked`, the files read, and `errors` and `warnings`, each with path, line, column, message |
| `repo.identify`    | Request      | A path. Returns the repo ID, or `null` when it isn't a repo                                                      |
| `filevault.check`  | Request      | The FileVault state, and whether to show the first-run banner                                                    |
| `docs.search`      | Request      | Query, and filters: kind, bot, repo, author, dates. Returns hits with snippets                                   |
| `code.search`      | Request      | Query, and filters: repo, language. Returns path, lines, symbol                                                  |
| `index.status`     | Request      | Each root: state, files indexed, total, error. Whether a rebuild runs                                            |
| `index.rebuild`    | Request      | Starts a full rebuild. Returns at once                                                                           |
| `index.read_again` | Request      | Read a folder by meaning again after it stopped                                                                  |
| `index.progress`   | Notification | Root, files done, total, state                                                                                   |

The fields, as #8 built them:

| Name               | Params                                                                                                                                           | Result or payload                                                                                                 |
| ------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------- |
| `docs.search`      | `query`, and optional `kinds` (`note`, `memory`, `fact`, `episode`, `knowledge`), `bot`, `repo`, `author`, `created_from`, `created_to`, `limit` | `hits`: `path`, `note` (the ID of a note), `kind`, `title`, `snippet`, `bot`, `repo`, `author`, `created`         |
| `code.search`      | `query`, and optional `repo`, `lang`, `limit`, `by_meaning`                                                                                      | `hits`: `path`, `start_line`, `end_line`, `symbol`, `lang`, `repo`, `line`, `text`, `by_meaning`                  |
| `index.status`     | none                                                                                                                                             | `rebuilding`, and `roots`: `root`, `kind` (`tako` or `library`), `state`, `files`, `total`, `error`, `meaning`    |
| `index.rebuild`    | none                                                                                                                                             | `{}`                                                                                                              |
| `index.read_again` | `root`                                                                                                                                           | `{}`. Reads the folder by meaning again after it stopped                                                          |
| `index.progress`   |                                                                                                                                                  | `root`, `files`, `total`, `state` (`ready`, `indexing`, or `stopped`), `meaning`. Every 100 files, and at the end |

- `limit` is 20 by default, and at most 200. Paths are absolute.
- `by_meaning` and `meaning` are for [search by meaning](0018-settings.md#search-by-meaning).
- `line` and `text` are the best line of a `code.search` hit: the one with the most words of your query. `text` is redacted, and at most 300 characters. Both are `null` when `takod` can't read the file.
- The library's index leaves out hidden files, and files whose names often hold secrets ([TDD 0018](0018-settings.md#knowledge-library)).
- **Knowledge library roots** come from `knowledge_library` in `settings.yaml`: a list of absolute folder paths. Change the list, and `takod` indexes the new folders and drops the ones you removed. A path that isn't absolute or can't be read shows as `stopped`, with the error.
- **A library folder that disappears,** like one on a disk you eject, shows as `stopped` too. Its index stays, so search still finds its files. When the folder is back, `takod` reads it again. `takod` checks the folders when a file changes, and on each `index.status`.
- **The `root` of a library folder** is its real path, with every link followed. It stays the same when the folder is gone. `takod` and the app both get it from `root_of` in `tako-protocol`.

`takod`'s MCP server uses the same two searches for arms, and the memory search for `recall` ([Bot memory](../product/bots/memory.md#what-a-bot-can-do)).

### Errors

| What fails                                 | What you see                                                                               |
| ------------------------------------------ | ------------------------------------------------------------------------------------------ |
| `settings.yaml` doesn't parse              | A banner with the line and column, and **Ask an agent**. tako keeps the last good settings |
| You and the app change the same setting    | Error `-32007`. The app shows the file's value, with "Changed in the file"                 |
| The app changes a setting in a broken file | Error `-32008`, "Fix settings.yaml first"                                                  |
| A definition file doesn't parse            | Its row shows the error, as `tako check` prints it. The other files still load             |
| `~/.tako` can't be created or written      | `takod` doesn't start. The app shows the path and the OS error                             |
| A repo's ID changes and both folders exist | The app asks which repo's data to keep                                                     |
| The cache is missing or old                | "Indexing…" with progress. Nothing else changes                                            |
| A library root can't be read               | Its row in Settings › Knowledge library shows "stopped", the error, and **Ask an agent**   |
| The disk is full during indexing           | Its row shows "stopped" and "No space left on the disk." Search keeps the last commit      |
| FileVault is off                           | One banner on first run. Privacy and data shows it always                                  |

## Options

| Option                                                   | Verdict                                                                                                                           |
| -------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------- |
| Settings write: replace the value's bytes from `Spanned` | No: the spike in plan step 3 found byte ranges for scalars only, not for lists and blocks                                         |
| Settings write: serialize the whole file again           | No: drops every comment and reorders keys. `serde-saphyr` keeps comments only in `Commented<T>` fields                            |
| **Settings write: `yaml-edit` 0.3.6, a lossless editor** | **Chosen.** Keeps comments, order, and other lines, for scalars, lists, and new keys. A second YAML crate, 0.x, so pinned exactly |
| **Conflict: refuse when the key changed on disk**        | **Chosen.** Hand edits to other keys stay. You never lose an edit you made in the file                                            |
| Conflict: last write wins                                | No: the app could undo a hand edit it never showed you                                                                            |
| **Repo ID from the `origin` URL, cut to `host/path`**    | **Chosen.** The same repo in two folders, or cloned by SSH and HTTPS, is one repo                                                 |
| Repo ID from the folder path                             | No: two clones are two repos. Claude Code keys its project folders by path, and loses history when you move one                   |
| Repo ID from `upstream` when it exists                   | No: harder to predict. A fork is your own repo                                                                                    |
| Repo ID from the first commit only                       | No: forks share it, and a repo ID like `github.com/acme/api` is readable                                                          |
| **One `docs` table and one FTS5 table, with a `kind`**   | **Chosen.** One search for notes, facts, episodes, and business knowledge. Filters cover the rest                                 |
| One FTS5 table per kind                                  | No: the same schema and triggers, several times                                                                                   |
| Contentless FTS5 (`content=''`)                          | No: no `snippet()` or `highlight()`, and results need them                                                                        |
| **One tantivy index, with a `repo` field**               | **Chosen.** One writer, one reader. Removing a repo is one delete by term                                                         |
| One tantivy index per repo                               | No: hundreds of readers, and a search across repos runs hundreds of searches                                                      |
| **Code text in tantivy only, lines in SQLite**           | **Chosen.** A chunk that moved updates one row, with no tantivy delete and add                                                    |
| **Rebuild into a side folder, then swap**                | **Chosen.** Search works during a rebuild                                                                                         |
| Rebuild in place                                         | No: search is empty or half full until it ends                                                                                    |

## Checks

- **Speed:** search never waits on the writer, thanks to WAL and read-only connections. The tantivy writer only exists while there's work, so an idle `takod` stays inside the 200 MB [speed budget](../adrs/README.md#speed-budget). A settings change reaches the app within the 250 ms debounce plus one parse. Start time: the walk on start runs after the socket is up, so it never delays the window.
- **Security and privacy:**
    - `~/.tako` is `0700` and the socket `0600` ([ADR 0002](../adrs/0002-process-model.md)).
    - No secrets in any file here. `${keychain:…}` values stay in the Keychain ([ADR 0012](../adrs/0012-mcp-servers.md)). Crash reports and episodes pass through the redaction rules before tako writes them ([ADR 0006](../adrs/0006-system.md)).
    - A bot's sandbox can't read `~/.tako`, its own memory included ([ADR 0014](../adrs/0014-trust-sandbox.md)). It searches through `takod`'s MCP tools, which scope `recall` to its own memory.
    - `trust.yaml`, `trusted/`, `trusted-before.yaml`, a session's `trust/`, `program_files/`, and the `permissions` and `language_servers` in `settings.yaml` are outside every worktree, so an arm needs your approval to write them ([ADR 0013](../adrs/0013-permission-modes.md)).
    - Nothing here leaves your Mac.
- **Tests:**
    - Repo ID: a table of remotes (SSH, SCP-like, HTTPS with user and port, `insteadOf`, trailing `/` and `.git`, case, GitLab subgroups, no remote) and the ID each one gets.
    - Frontmatter: no `---`, one `---`, `\r\n`, a BOM, `---` inside the body.
    - Settings: a hand edit reaches a fake client. A set keeps comments and every other byte. A set on a key you also changed by hand returns a conflict. A broken file keeps the last good settings and refuses writes.
    - Layout: start on an empty home, then on a full one. Every file stays byte for byte.
    - Migrations: `validate()`, and an old cache file from each past release upgrades or rebuilds.
    - Index: change one function in a file, and only its chunk changes in tantivy. Move a function down, and only `chunks` lines change.
    - Rebuild: delete the cache folder, start `takod`, and search finds every note, fact, and chunk again. Search answers during a rebuild.
    - Watcher: a save by rename, a delete, a `Rescan` flag.

## Plan

Each step ships on its own and leaves tako working.

1. **Layout** (#7). After TDD 0002's start steps, create the folders, `mcp.json`, and `settings.yaml`. The FileVault check and banner.
2. **YAML loader** (#7). Frontmatter split and `serde-saphyr` parse with budgets and errors. Use it for every file type.
3. **Settings** (#7). Start with a short spike: confirm `Spanned` gives byte ranges for nested keys and list items. If it doesn't, writes use `yaml-edit`. Then read, watch, and notify, and write one key at a time with conflict checks.
    - **Spike result.** `serde-saphyr` 3.1.0's `Spanned` gives exact byte ranges for every scalar: nested keys, list items, and quoted values. For a list or a block it gives only the start, with a length of 0 or 1. For a block scalar (`|`), the range skips the `|` line. So writes use `yaml-edit`.
4. **Repo ID** (#7). The rule and `repo.identify`.
5. **SQLite** (#8). The cache folder, `version`, the writer thread, the reader pool, pragmas, migrations, and `repos`, `folders`, `roots`, and `files`. The `folders` table, and the move when a repo ID changes.
6. **Notes and memory search** (#8). `docs`, `docs_fts`, the triggers, the watcher route, and the search request. Try FTS5's `porter` on real notes, and switch to it only if it helps.
    - **Stemming trial.** 10 sample notes, in English and Portuguese, and 14 one-word queries, with `porter unicode61` against `unicode61`. Whole words: `porter` found more in 7 queries, like "retries" → "Retrying uploads". One was an accident: "test" found the Portuguese "Testes". It stemmed no Portuguese word. With the prefix match `docs.search` puts on the last word, `porter` found more in only 2 queries ("retries", "migrate"). No clear gain, so tako keeps `unicode61`. Try again on real notes when tako has users.
7. **Code search** (#8). Chunks, the tantivy index, the code tokenizer, and incremental re-index for library roots. #8 cuts every file into windows: see [Chunks](#chunks).
8. **Rebuild** (#8). The side folder and swap, and progress notifications. The **Rebuild** button comes with the Settings page.

## Sources

Read on 2026-12-18 and 2026-12-19.

- rusqlite 0.43.0 and 0.44.0, the bundled build flags (`SQLITE_ENABLE_FTS5`) and SQLite 3.54.1: https://github.com/rusqlite/rusqlite/blob/v0.43.0/libsqlite3-sys/build.rs
- rusqlite_migration 2.9.0, `user_version` and `validate()`, depends on rusqlite ^0.43.0: https://crates.io/crates/rusqlite_migration/2.9.0
- SQLite WAL, readers and writers, no network filesystems, large transactions: https://sqlite.org/wal.html
- SQLite `synchronous=NORMAL` in WAL mode: https://sqlite.org/pragma.html#pragma_synchronous
- SQLite FTS5, external content tables, triggers, tokenizers, `bm25()`, `prefix`: https://sqlite.org/fts5.html
- tantivy 0.27.0, `IndexWriter`, `delete_term`, `commit`: https://docs.rs/tantivy/0.27.0/tantivy/indexer/struct.IndexWriter.html
- tantivy 0.27.0, `Index::writer` and the lock file: https://docs.rs/tantivy/0.27.0/tantivy/index/struct.Index.html
- tantivy 0.27.0, `ReloadPolicy`: https://docs.rs/tantivy/0.27.0/tantivy/enum.ReloadPolicy.html
- notify 9.0.0, FSEvents, the root limit, editors, `Rescan`: https://docs.rs/notify/9.0.0/notify/
- notify-debouncer-full 0.8.0: https://docs.rs/notify-debouncer-full/0.8.0/notify_debouncer_full/
- serde-saphyr 3.1.0, README, `Spanned`, `Span`, `Commented`, `Budget`: https://docs.rs/serde-saphyr/3.1.0/serde_saphyr/
- yaml-edit 0.3.6, `YamlFile`, `Mapping::set`, `Mapping::remove`, `YamlValue`: https://docs.rs/yaml-edit/0.3.6/yaml_edit/
- serde-saphyr 3.1.0 source, `Span::byte_offset` and `byte_len`, read in the spike: https://github.com/bourumir-wyngs/serde-saphyr
- gix-url 0.41.0, `parse` for URLs, SCP-like SSH, and local paths: https://docs.rs/gix-url/0.41.0/gix_url/fn.parse.html
- ignore 0.4.35, `WalkBuilder` and its ignore rules: https://docs.rs/ignore/0.4.35/ignore/struct.WalkBuilder.html
- tantivy 0.27.0 source, its features, `INDEX_WRITER_LOCK`, and the `TokenFilter` trait, read in the build: https://github.com/quickwit-oss/tantivy/tree/0.27.0
- libsqlite3-sys 0.40.0 `build.rs`, `LIBSQLITE3_SYS_USE_PKG_CONFIG`, read in the build: https://github.com/rusqlite/rusqlite/blob/v0.43.0/libsqlite3-sys/build.rs
- blake3 1.8.9: https://crates.io/crates/blake3
- `fdesetup` man page, macOS 26: `man fdesetup`. `fdesetup status` run as a normal user on macOS 26.5.1
