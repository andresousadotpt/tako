# 0003 Talk to agents through ACP

**Status:** Accepted · 2026-12-18

## Context

tako is agent-agnostic. It runs the agents you already use as [arms](../product/arms.md), and none of them gets special treatment. For any agent, tako must:

- stream its output and tool calls,
- show its permission prompts in tako's UI,
- sign in the way each vendor's terms allow, without reading the agent's tokens,
- let you open an arm's agent session in that agent's own CLI (`tako attach`),
- give it tako's own MCP server, with data like [bot memory](../product/bots/memory.md).

## Decision

Use **ACP** ([Agent Client Protocol](https://agentclientprotocol.com)) as tako's one way to talk to agents, with the Rust crate `agent-client-protocol`.

- ACP covers what tako needs: streamed updates, tool calls, `session/request_permission`, and load, resume, and list agent sessions.
- **Agent session** means ACP's session: one agent's conversation. A tako [session](../product/sessions.md) holds many arms, each with its own agent session.
- About 58 agents speak ACP, natively or through an adapter.
- `session/new` takes a list of MCP servers, so tako hands its server to every arm the same way.
- tako's code never names an agent. Everything that differs between agents lives in an agent profile.

### Agent profiles

An agent profile is a small file that tells tako how to run one agent. This ADR holds its one schema; other docs link here. tako ships profiles for common agents ([0019](0019-shipped-agents.md)). You add your own in `~/.tako/agents/`.

```yaml
name: claude-code
shown_name: Claude Code
start:
    adapter: "@agentclientprotocol/claude-agent-acp"
    version: 0.118.1
    sha256: a10882f537929c6dd27214d4a6791ef3c5a7b663c3f4e1ac8c072780c44332f9
    agent_version:
        package: "@anthropic-ai/claude-agent-sdk"
        pointer: /claudeCodeVersion
attach: claude --resume {session}
attach_note: Claude Code may ask once per repo whether you trust it. Pick Yes.
mcp_add: claude mcp add --scope user {name} -- {command}
mcp_add_http: claude mcp add --transport http --scope user {name} {url}
mcp_config:
    - { path: ~/.claude.json, format: json, pointer: /mcpServers }
models: [opus, fable, sonnet, haiku]
modes:
    option: mode
    read_only: { value: plan }
    ask: { value: default }
    accept_edits: { value: acceptEdits }
    auto_review: { value: auto }
    full_access: { value: bypassPermissions }
isolate:
    meta:
        claudeCode.options.strictMcpConfig: true
        claudeCode.options.settingSources: []
search_tools_meta:
    anthropic/alwaysLoad: true
requests:
    command: [/rawInput/command]
    url: [/rawInput/url]
    host: [/rawInput/host]
    mcp:
        server: /_meta/claudeCode/mcpServer/name
        name: /_meta/claudeCode/toolName
        pattern: "mcp__{srv}__{tool}"
deny:
    pass:
        meta: claudeCode.options.disallowedTools
    run: "Bash({cmd})"
    run_any: "*"
    edit: "Edit(/{path})"
    read: "Read(/{path})"
    fetch: "WebFetch(domain:{host})"
    mcp: "mcp__{srv}__{tool}"
sandbox:
    on:
        meta:
            claudeCode.options.sandbox:
                enabled: true
                allowUnsandboxedCommands: false
    off:
        meta:
            claudeCode.options.sandbox:
                enabled: false
    bot:
        writes:
            - ~/.claude
            - ~/.claude.json*
            - ~/Library/Caches/claude-cli-nodejs
            - ~/Library/Keychains/login.keychain-db*
        network: [api.anthropic.com, platform.claude.com]
        env:
            CLAUDE_CODE_SUBPROCESS_ENV_SCRUB: "1"
            CLAUDE_CODE_TMPDIR: "{tmp}"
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
untrusted:
    meta:
        claudeCode.options.settingSources: [user]
repo_config:
    - .claude/settings.json
    - .claude/settings.local.json
    - .claude/hooks
    - .mcp.json
    - .claude/agents
    - .claude/commands
    - .claude/skills
    - .claude/workflows
```

The values above are Claude Code's, checked by running `claude-agent-acp` 0.118.1 on 2026-12-19 ([spike results](#spike-results)). The `sandbox.bot` values come from the [sandbox spike](0014-trust-sandbox.md#spike-results), and `protect` from [TDD 0006](../tdds/0006-gates.md#agent-config). The `requests` values come from the adapter's source ([TDD 0006](../tdds/0006-gates.md#requests)). `sha256` is the npm tarball's. `mcp_add_http` comes from `claude mcp add --help` in Claude Code 2.1.353. `models` are the short names the `model` config option listed for the account in the spike. Another plan can list others. [0019](0019-shipped-agents.md) holds the values for every shipped profile.

| Field               | What it holds                                                                                                                                                                                |
| ------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `name`              | The agent's ID. Arms use it to pick this agent                                                                                                                                               |
| `shown_name`        | The agent's name on screen and in messages. See [Shown name](#shown-name). Optional                                                                                                          |
| `about`             | What the [list of agents](0025-getting-agents.md) shows: `maker`, `license`, and `page`. `registry` names the same agent in the ACP registry, so the list shows it once. Optional            |
| `start`             | How tako starts the agent in ACP mode: an npm adapter, or a command. See [Start](#start)                                                                                                     |
| `lock`              | For an npm adapter: a `package-lock.json` that pins every dependency. Shipped profiles ship one. Optional for yours                                                                          |
| `version_args`      | For a command: the arguments that print its version. The default is `["--version"]`                                                                                                          |
| `attach`            | The command that opens an agent session in the agent's own CLI. Optional                                                                                                                     |
| `sign_in`           | The args that make the start program run the agent's own sign-in, like `[cli, login]`. tako runs it in a terminal. Without it, the agent has no **Sign in** button. Optional                 |
| `attach_trusted`    | Args tako adds to `attach`, like one that says you trust the worktree. `{quoted_worktree}` is the worktree's real path, in quotes. Optional                                                  |
| `attach_note`       | A line `tako attach` prints before it opens the agent's CLI. Optional                                                                                                                        |
| `mcp_add`           | The command that adds an MCP server to the agent's own config. Optional. See [0012](0012-mcp-servers.md)                                                                                     |
| `mcp_add_http`      | The same for an http server, with `{url}`. Optional. See [TDD 0007](../tdds/0007-mcp.md#agents-own-configs)                                                                                  |
| `mcp_reconnect`     | The command that makes the agent sign in to its MCP servers again. Optional                                                                                                                  |
| `mcp_config`        | Where the agent keeps its own MCP servers: each file's `path`, `format` (`json` or `toml`), and a JSON Pointer to the list. Optional. See [TDD 0007](../tdds/0007-mcp.md#agents-own-configs) |
| `models`            | The models you can pick for this agent. Without it, all the models the agent lists. See [RFC 0001](../rfcs/0001-token-use.md)                                                                |
| `efforts`           | The efforts each model in `models` takes, like `sonnet: [low, medium, high]`. See [Efforts](#efforts). Optional                                                                              |
| `modes`             | How tako's five permission modes map to the agent's own. See [Modes](#modes)                                                                                                                 |
| `isolate`           | What makes the agent ignore its own MCP config and settings: `meta`, `args`, or `env`. Bots always use it. Optional                                                                          |
| `search_tools_meta` | Extra `_meta` keys tako puts on its `search` and `read` tools for this agent. See [0010](0010-agent-context.md). Optional                                                                    |
| `requests`          | Where a permission request holds a command, a host, or an MCP tool. See [Requests](#requests). Optional                                                                                      |
| `deny`              | How tako's deny rules reach the agent at the start. See [Deny](#deny). Optional                                                                                                              |
| `sandbox`           | How to turn the agent's own sandbox on and off, and what the agent needs in a bot. See [Sandbox](#sandbox). Optional                                                                         |
| `untrusted`         | What tells the agent not to trust a repo you haven't trusted in tako. See [Untrusted](#untrusted). Optional                                                                                  |
| `without_mcp`       | What makes the agent load only the MCP servers tako sends: `meta`, `args`, or `env`. For an arm whose `tools` leave out `mcp`. Optional                                                      |
| `repo_config`       | The repo files and folders the agent loads as its own config. Repo trust covers them. See [Repo config](#repo-config). Optional                                                              |

- **Your own agent first.** With `start.own_program`, tako runs the agent on your `PATH`, and fetches only the adapter ([0025](0025-getting-agents.md)).
- **Pinned adapters.** A profile names an exact adapter version, its checksum, and a lockfile. tako checks the checksum, then installs the adapter's dependencies from the lockfile, into `~/.tako/adapters/`. It records a hash of every installed file, and checks them all before each start. The checksum alone pins only the adapter's own files: its dependencies would float. tako updates its shipped profiles in its releases. You can edit your own profile to try a newer adapter. See [TDD 0005](../tdds/0005-agents.md#adapters).
- **Isolate.** `isolate` takes `meta`, `args`, or `env`, like [`sandbox.on`](#sandbox). `{servers}` stands for the names of the MCP servers tako sends. For Claude Code, `strictMcpConfig: true` loads only the servers tako sends, and `settingSources: []` loads no settings files. A bot on an agent with no `isolate` field shows a warning: it also gets the agent's own servers and settings.

#### Shown name

`shown_name` is what tako calls the agent when it talks to you, like "Claude Code". A profile without one shows its ID, the `name`. An empty one is an error.

Files and requests keep the ID, like an arm's `agent`, a model setting's `agent`, and arm IDs like `claude-code-1`. So do errors about the `name` field, like two profiles with the same name.

#### Start

`start` takes one of two forms. The npm form names an adapter that tako fetches, checks, and installs. The command form runs a program: an agent with ACP built in, your own build, or the fake agent.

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
```

| Field           | Form    | What it holds                                                                                                                                                                      |
| --------------- | ------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `adapter`       | npm     | The npm package                                                                                                                                                                    |
| `version`       | both    | npm: the exact version to install. Command: the version tako tested. tako warns when the installed one differs                                                                     |
| `sha256`        | both    | npm: the tarball's checksum, required. Command: the program file's checksum, optional. With it, tako checks the file at each start                                                 |
| `agent_version` | npm     | Where the installed files hold the agent's own version: an npm `package`, and a JSON `pointer` into its `package.json`. Optional                                                   |
| `own_program`   | npm     | Your own agent, which the adapter can run: the `command` to look for, the `env` variable that hands it over, and the `oldest_version` that works. Optional                         |
| `megabytes`     | npm     | How much a fetch puts on the disk, for the progress: the adapter `alone`, and `with_agent`. Optional                                                                               |
| `command`       | command | A program name, found on `PATH`, or an absolute path                                                                                                                               |
| `args`          | command | Its arguments                                                                                                                                                                      |
| `takos_copy`    | command | What **Install** fetches when you don't have the agent: `url`, `sha256`, the `program` inside, and `megabytes`. `runs_with_node: true` when the program is a Node script. Optional |
| `pty`           | command | `true` for an agent with no ACP. tako runs its terminal UI in a PTY. See [TDD 0005](../tdds/0005-agents.md#pty-arms)                                                               |

**Two versions.** An npm adapter has its own version, like `claude-agent-acp` 0.118.1. The agent it runs has another, like Claude Code 2.1.347. ACP's `initialize` answer names only the adapter's. So `agent_version` points at the package that holds the agent's: `claudeCodeVersion` in `@anthropic-ai/claude-agent-sdk`, and `version` in `@openai/codex`. When tako runs your own agent, it shows your agent's version, and warns when it isn't the one tako tested.

#### Efforts

`efforts` lists the efforts each model in `models` takes. The agent lists a model's efforts only after tako sets that model ([0016](0016-model-settings.md#how-tako-applies-it)). So with `efforts`, the model picker offers them on a fresh `takod`, before any arm starts.

```yaml
models: [big, small]
efforts:
    big: [low, medium, high]
    small: []
```

- Each key must be in `models`. An empty list means the model has no efforts.
- What the agent lists wins. Once tako runs on a model, it uses the agent's efforts for that model, not the profile's.
- Write only efforts the agent really takes, in its own words.
- The shipped profiles have no `efforts`. Their agents report each model's efforts only at runtime ([0019](0019-shipped-agents.md#models)).

#### Modes

`modes` maps tako's five [permission modes](0013-permission-modes.md#modes) to the agent's own. tako's code never names an agent, so the values live in the profile. Codex's, for example:

```yaml
modes:
    option: mode
    read_only: { value: read-only, refuse_all: true }
    ask: { value: read-only }
    accept_edits: { value: workspace-write }
    auto_review: { value: agent }
    full_access: { value: agent-full-access }
```

- `option` is the ID of the agent's config option for the mode.
- A mode with no row is grayed out.
- `refuse_all` makes tako refuse every permission request in that mode.
- `allow_edits` makes tako allow an edit in the arm's folder that no rule covers. It's for Accept edits, on an agent that stays in its Ask mode there. tako still asks about `.git`, and about every agent's [repo config](#repo-config). A mode has `refuse_all` or `allow_edits`, never both.
- `env` sends config that the modes need, at every start: variables, each with text or a map that tako writes as JSON. It's for an agent that has no modes of its own that fit, but takes new ones as config. OpenCode's `build` edits and runs commands without asking, so its profile sends `tako-read-only`, `tako-ask`, and `tako-accept-edits` ([0019](0019-shipped-agents.md#opencodes-modes)). `{tmp}` in a text is a temp folder of the arm's own. Optional.

#### Requests

ACP has no field for a command, a host, or an MCP tool. Each agent puts them in the request's `rawInput` or `_meta`, in its own shape. `requests` says where, as JSON Pointers into the request's `toolCall`, so tako's [permission rules](0013-permission-modes.md#rules) can match them. Codex's:

```yaml
requests:
    command: [/rawInput/command]
    url: [/rawInput/url]
    mcp:
        server: /rawInput/server
        tool: /rawInput/tool
```

| Field              | What it holds                                                                                                     |
| ------------------ | ----------------------------------------------------------------------------------------------------------------- |
| `command`          | Pointers to the shell command. The first one that holds a string wins                                             |
| `title_is_command` | `true` when a request to run a command holds it only in its `title`. Optional                                     |
| `url`, `host`      | Pointers to a URL or a host, for `fetch` rules                                                                    |
| `mcp.server`       | A pointer to the MCP server's name                                                                                |
| `mcp.tool`         | A pointer to the tool's name                                                                                      |
| `mcp.name`         | Instead of `tool`: a pointer to one name that holds both. `mcp.pattern` takes it apart, with `{srv}` and `{tool}` |

With no `requests`, `edit` and `read` rules still match, from ACP's own fields. `run`, `fetch`, and `mcp` rules never match, so those requests ask. See [TDD 0006](../tdds/0006-gates.md#requests).

#### Deny

tako passes its deny rules to the agent at the start, in every mode ([0013](0013-permission-modes.md#how-tako-applies-rules)). In Auto review and Full access, the agent doesn't ask. In the other modes, it still skips some requests, like Claude Code's reads in its working folders.

- `run`, `edit`, `read`, `fetch`, and `mcp` turn each [rule](0013-permission-modes.md#rules) into the agent's own syntax. `{cmd}`, `{path}`, `{host}`, `{srv}`, and `{tool}` come from the rule. `{path}` is absolute. `{prefix}` is `{cmd}` without a `*` at the end, for an agent that matches every command that starts with it. `{path_regex}` is `{path}` as a regular expression.
- `mcp_server` is the template for a rule on a whole server, like `mcp(slack/*)`, when the agent writes that in another way than `{tool}` as `*`. Optional.
- `run_any` is the text that matches anything inside the agent's `run` rules, like `*`. With it, tako adds rules that also match git's own options before a command, like `git -C . push` ([TDD 0006](../tdds/0006-gates.md#deny-hand-off)). Optional.
- `relative_paths` is `true` for an agent that names a file in the arm's folder by its path from there, like `src/a.rs`, and whose `*` also matches `/`. tako then sends each path in every form that the agent could use: from the root of the disk, from the arm's folder, and without `**/`, for a file right in the folder. Optional.
- `no_globs` is `true` for an agent whose path rules take only a file or a folder. tako then sends `keys/**` as the folder, and `.env` as the file right in the arm's folder. It leaves out a path that still holds a `*`. Optional.
- `pass` says how the rules reach the agent:

    | `pass` | What tako does                                                                                                                                                                                       |
    | ------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
    | `meta` | Puts the list of rules at this `_meta` path on `session/new`                                                                                                                                         |
    | `arg`  | Adds this start flag once per rule. `{rule}` is the rule                                                                                                                                             |
    | `env`  | Sets these variables. `{rules}` is every rule, joined with `join`                                                                                                                                    |
    | `file` | Writes `text` to a file tako owns, then adds `arg`. `{file}` is its path, and `{folder}` is the arm's temp folder. `name` is the file's name. With `always: true`, tako writes it even with no rules |

- `join` goes between rules in `{rules}`. The default is a new line.
- When `modes.env` and `pass` set the same variable, and both are JSON objects, tako joins them into one. Lists go one after the other.
- `escape` is `json` or `toml`. tako escapes each value from a rule before it fills the template. With no `escape`, tako refuses a value with a new line.
- `tools` lists the agent's whole tools behind each word of an arm file's [`tools`](0024-arm-and-loop-files.md#arm-file): `run`, `edit`, `read`, and `fetch`. When an arm's list leaves a word out, tako sends these names as they are, next to the rules. Optional. Claude Code's:

    ```yaml
    tools:
        run: [Bash, PowerShell, Monitor]
        edit: [Edit, Write, NotebookEdit]
        read: [Read, Grep, Glob, LSP]
        fetch: [WebFetch, WebSearch]
    ```

- A rule type with no template doesn't reach the agent. A profile with no `deny` gets none. tako warns on the mode picker in both cases.

See [0020](0020-profile-delivery.md) for why, and for examples of each form.

#### Sandbox

| Field                 | What it holds                                                                                                                                                                                                                               |
| --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `on`                  | What turns the agent's own sandbox on: `args` for the start command, `env`, or `meta` for `session/new`. Sessions and bots use it                                                                                                           |
| `off`                 | The same, to turn it off inside tako's sandbox. See [0014](0014-trust-sandbox.md#sandbox)                                                                                                                                                   |
| `bot.writes`          | Paths the agent writes, on top of the bot's worktree and temp. Its own login file goes here too. A path that ends in `*` covers every path that starts with it                                                                              |
| `bot.network`         | Hosts the agent needs for its API and login. A bot's `fetch()` deny rules never block them                                                                                                                                                  |
| `bot.env`             | Environment variables tako sets for the agent in a bot. `{tmp}` is the bot's temp folder                                                                                                                                                    |
| `bot.use_own`         | `true` when the agent can't turn its sandbox off and still ask. Its bots then run in the agent's own sandbox, not in tako's. Optional                                                                                                       |
| `bot.protect.paths`   | Agent files a bot can't write, after `bot.writes`, like settings, hooks, and instructions. A bot can't move the folders above them either. Optional                                                                                         |
| `bot.protect.except`  | Paths under `bot.protect.paths` a bot may still write. `{worktree_dashed}` is the worktree's real path with every character that isn't a letter or digit turned into `-`. Optional                                                          |
| `bot.protect.watch`   | Files, each with JSON Pointers that `takod` compares before and after each bot run. A change pauses the bot. Optional                                                                                                                       |
| `bot.protect.scripts` | Files, each with JSON Pointers to commands the agent runs, like a status line or a hook. `*` matches every item. A command that starts with a full path or a `~/` path protects that program, like `paths`. tako lists the others. Optional |

With no `sandbox` field, tako sends nothing to turn the agent's sandbox on or off. Its bots run in tako's sandbox, with no extra paths, hosts, or variables. A profile with no `sandbox.on` has no agent sandbox to fall back to. So when tako's sandbox is missing, its bots don't start, unless they use `use_own` ([TDD 0006](../tdds/0006-gates.md#fallback)).

#### Untrusted

`untrusted` takes `meta`, `args`, or `env`, like [`sandbox.on`](#sandbox). tako sends it only when a session folder is a repo you haven't trusted, or when the arm's worktree holds config you haven't trusted ([0014](0014-trust-sandbox.md#repo-trust)). Kiro's, for example:

```yaml
untrusted:
    args: ["--workspace-trust=untrusted"]
```

Two more forms fit an agent that takes trust per folder:

- **A map as an `env` value.** tako writes it as JSON. This works in `isolate`, `sandbox.on`, and `sandbox.off` too.
- **`{folder}` in a map key.** Only in `untrusted`: tako writes the key once for each session folder you haven't trusted, and for the arm's worktree. It writes the path you opened, and the real path too when a symlink makes them differ.

| Agent       | `untrusted`                                                                     | What the agent skips                                                                                                                                                                                                                            |
| ----------- | ------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Claude Code | `meta`: `claudeCode.options.settingSources: [user]`                             | The `project` and `local` setting sources: `.claude/settings.json` and `settings.local.json` with their hooks, permissions, and env, `.mcp.json` servers, `CLAUDE.md`, `CLAUDE.local.md`, rules, and the repo's skills, commands, and subagents |
| Codex       | `env`: `CODEX_CONFIG: { projects: { "{folder}": { trust_level: untrusted } } }` | The repo's `.codex/` layer: config, hooks, and rules                                                                                                                                                                                            |
| OpenCode    | `env`: `OPENCODE_DISABLE_PROJECT_CONFIG: "1"`                                   | `opencode.json`, `.opencode/` with its plugins, `AGENTS.md`, and the repo's skills                                                                                                                                                              |
| Gemini CLI  | `env`: `GEMINI_CLI_TRUST_WORKSPACE: "false"`                                    | The repo's `.gemini/` settings, hooks, extensions, and agents, and all but the sign-in values in its `.env`                                                                                                                                     |

The first two values come from the pinned adapters' source, read on 2026-12-19:

- **Claude Code.** `claude-agent-acp` 0.118.1 sets `settingSources: ["user", "project", "local"]`, then spreads `_meta.claudeCode.options` over it, so tako's value wins (npm tarball, `dist/v1/acp-agent.js` and `dist/v2/agent.js`). The Agent SDK 0.3.347 it pins documents each source. Claude Code's MCP docs list "exclude project settings with `settingSources`" as one way to keep `.mcp.json` servers out. tako doesn't use `strictMcpConfig` here: it also drops your own servers.
- **Codex.** `codex-acp` 2.16.1 reads the `CODEX_CONFIG` env as JSON and passes its `projects` table to the Codex app-server as `-c projects=…` (`src/CodexConfigOverride.ts`). Codex 0.178.0 merges that flag over `~/.codex/config.toml`, looks up the trust of the folder, its project root, and its git root, and disables the project layer of a folder marked `untrusted` (`codex-rs/config/src/loader/mod.rs` at `rust-v0.178.0`). The adapter marks a folder trusted only when no trust record names the folder or its git root. tako's record names it, so the adapter leaves it untrusted.
- **OpenCode.** Checked by running OpenCode 2.5.1 on 2026-12-30, in a repo with a server, a plugin, a skill, and an `AGENTS.md`. With the variable, it used none of them. Without it, it ran the server and the plugin at the start.

What still loads in a repo you haven't trusted:

- **Claude Code's adapter** reads `.claude/settings.json` and `settings.local.json` itself, with no regard for `settingSources`. It uses them for the start mode, whether bypass and auto mode are off, the model list, effort, and compaction. It drops a start mode from these files that gives more access. None of these runs code, and tako sets the mode after the start anyway.
- **Claude Code:** your local-scope MCP servers for the repo, from `~/.claude.json`, wait for trust too, since they need the `local` source. The docs don't say whether `settingSources` covers `.claude/workflows/` and `.claude/output-styles/`. tako still lists workflows in `repo_config`, so a change asks again.
- **Codex:** `AGENTS.md` and `.agents/skills/`. Codex's docs list only the `.codex/` layer, hooks, and rules as gated by trust.

An agent whose profile has no `untrusted` doesn't start on config you haven't trusted, in a session folder or in the arm's worktree. See [TDD 0006](../tdds/0006-gates.md#repo-trust).

#### Repo config

`repo_config` lists the paths, relative to the repo, of the files and folders the agent loads as its own config. [Repo trust](0014-trust-sandbox.md#repo-trust) hashes them with tako's own files, shows them in the prompt under the agent's name, and asks again when one changes. A folder covers every file in it, and a link to a folder in the repo covers the files behind it. A link out of the repo covers only [where it leads](../tdds/0006-gates.md#links-out-of-the-repo). A path that leaves the repo, like `../x` or `/etc/hosts`, breaks the profile.

List only files that run or allow something: settings, hooks, hook scripts, MCP lists, rules, skills, commands, and subagents. Leave out instruction files, like `CLAUDE.md` and `AGENTS.md`: the agent reads them as guidance, and they don't run code. A repo with none of these files and no tako files needs no trust, so the agent loads them without `untrusted`.

| Agent       | `repo_config`                                                                                                                                                     | Source                                                                                                                                                                                                                                                                                                                                    |
| ----------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Claude Code | `.claude/settings.json`, `.claude/settings.local.json`, `.claude/hooks`, `.mcp.json`, `.claude/agents`, `.claude/commands`, `.claude/skills`, `.claude/workflows` | Settings hold permissions, hooks, and env. A hook can run a script, and the docs put a project's scripts in `.claude/hooks`. `.mcp.json` lists servers. Subagent and skill frontmatter can set `hooks`, `mcpServers`, and `allowed-tools`. Workflows are scripts the runtime runs. Claude Code's `.claude` directory and hooks references |
| Codex       | `.codex/config.toml`, `.codex/hooks.json`, `.codex/rules`                                                                                                         | The project `.codex/` layer Codex loads only in a trusted project: config, hooks, and rules. Codex's advanced config and rules docs                                                                                                                                                                                                       |

Left out, with the reason:

- **Claude Code:** `CLAUDE.md`, `CLAUDE.local.md`, `.claude/CLAUDE.md`, and `.claude/rules/`: the docs call them guidance that Claude Code doesn't enforce. `.claude/output-styles/`: instructions only. `.worktreeinclude`: only for Claude Code's own `--worktree`, which tako doesn't use. `.claude/agent-memory/`: the agent writes it.
- **Codex:** `AGENTS.md`: guidance in the first turn. `.agents/skills/`: the docs don't say whether Codex loads them in a project it doesn't trust, and their `agents/openai.yaml` can list MCP servers. tako leaves them out, like [TDD 0006](../tdds/0006-gates.md#non-goals) does for skills.

Some agents speak ACP themselves, like `gemini --acp`. Others need an adapter, like `codex-acp` or `claude-agent-acp`. The profile hides the difference.

- **`tako attach`** picks one arm and runs its profile's `attach` command in a terminal. If a profile has none, tako says so and keeps the arm in tako. You have to trust the arm's repo in tako first. Then tako adds the profile's `attach_trusted` args, so the CLI doesn't ask whether you trust the worktree. tako never writes the agent's config for it. While an arm is attached, tako locks it, so two programs never write one agent session. The agent's own CLI doesn't get tako's MCP server ([0010](0010-agent-context.md)), and tako's permission rules don't apply in it. `tako attach` says both. Claude Code and Codex keep the system prompt the session got over ACP ([spike results](#spike-results)).
- **No ACP at all:** tako runs the agent's terminal UI in a PTY (a pseudo-terminal). You get raw output, with no structure and no permission prompts in tako's UI.
- **tako's MCP server:** one server, built with `rmcp`, the official Rust SDK ([0010](0010-agent-context.md)). `takod` serves it over streamable HTTP on localhost. A stdio launcher, the [MCP relay](../tdds/0007-mcp.md#mcp-relay), covers agents without HTTP support.
- **Telling agents about tako's data:** see [ADR 0010](0010-agent-context.md).
- **Bots** run while you're away, so each bot needs its own permission mode, set in advance ([0013](0013-permission-modes.md)). Bots always run with the profile's `isolate` settings.
- **Rate limits.** When an agent returns a rate-limit error (HTTP 429) or a plan limit, `takod` pauses that agent's arms and queues them. The UI shows when they go on, like "Paused: Claude Code limit. Resumes at 14:00". tako sets no limit on how many arms run.
- **Notices.** tako offers ACP's `session.notices` in `initialize`. So an agent sends a notice for you, like Claude Code's "Remote Control connected", as a `notice` update, apart from the arm's text. Arms follow your own agent settings, like Claude Code's Remote Control. tako doesn't turn them off.

## Options

| Option                                        | Verdict                                                                       |
| --------------------------------------------- | ----------------------------------------------------------------------------- |
| **ACP for every agent, with agent profiles**  | **Chosen.** One protocol for all agents. A new agent is a profile, not code   |
| A driver per agent (each agent's JSON output) | No: new code for every agent, and tako would favor the ones it supports first |
| A vendor SDK (Claude Agent SDK, Codex SDK)    | No: ties tako to one vendor                                                   |
| PTY only                                      | Only for agents without ACP. No structured output                             |

## Consequences

- **Login rule.** tako has no login of its own for an agent and never reads its tokens. Each agent signs in on its own, with its own CLI. **Sign in** only runs the agent's own command in a terminal ([0025](0025-getting-agents.md)). Claude Code is no exception: it runs over ACP like every other agent.
- **Risk: Anthropic's terms.** The Agent SDK overview says: "Unless previously approved, Anthropic does not allow third party developers to offer claude.ai login or rate limits for their products, including agents built on the Claude Agent SDK. Use the API key authentication methods described in the Quickstart instead." `claude-agent-acp` is built on the Agent SDK. tako still treats Claude Code like any other agent: ACP, with Claude Code's own login. If Anthropic enforces the rule, you set an API key in Claude Code itself, not in tako.
- **Usage.** Arms and bots draw from each agent's own plan or API key. tako shows tokens per arm, per session, per agent, and per bot. It adds them up from the per-turn `usage` on the `session/prompt` result. An agent that sends no per-turn `usage` shows its context only ([TDD 0001](../tdds/0001-token-use.md#usage-meter)). tako shows no "% of plan". Both shipped adapters do report plan use, through ACP's unstable `quota/status` ([spike results](#spike-results)). tako doesn't use it: see Stable features only.
- **Fast changes.** ACP has a new release every few days, and v2 is in beta. Pin the schema. Check what each agent supports in `initialize`.
- **Stable features only, with one exception.** tako turns on one `unstable_*` feature of `agent-client-protocol`: `unstable_end_turn_token_usage`, for the per-turn `usage` that the token totals need. It uses no other unstable method, field, or notification. It reads the `-32003` rate-limit error's `code` and `data` as raw JSON, which needs no unstable feature. So tako doesn't use `session/options`, `configOptions` on `session/new`, or `quota/status`. [TDD 0005](../tdds/0005-agents.md#acp-client) says what it does instead.
- **Adapters fall behind.** An adapter can miss features from a new agent release. You can point your own profile at a newer adapter. tako's shipped profiles move in tako releases.
- **Session IDs.** `tako attach` needs the agent session ID to match the one the agent's CLI knows. It does for Claude Code and Codex ([spike results](#spike-results)). Test it for each other shipped profile. The ID also has to fit [tako's rule](../tdds/0005-agents.md#sessions). Claude Code's and Codex's do: both are UUIDs.

### Spike results

A throwaway spike on 2026-12-19 ran both shipped adapters over ACP ([#72](https://github.com/andresousadotpt/tako/issues/72)). Its code isn't in the repo.

- **Client:** `agent-client-protocol` 5.9.0, with schema crate 1.25.0 and the `unstable` feature. ACP protocol version 1. Some rows below use unstable ACP: `session/options`, `configOptions` on `session/new`, the `usage` on the result, plan use, and the `-32003` type. tako itself turns on only `unstable_end_turn_token_usage`, for the `usage` on the result (see [Consequences](#consequences)).
- **Adapters, from npm:** `@agentclientprotocol/claude-agent-acp` 0.118.1. It runs the Claude Code that comes with it, 2.1.347. `@agentclientprotocol/codex-acp` 2.16.1. It runs the Codex that comes with it, 0.178.0.
- **Prompts:** one short prompt per check, on the cheapest model each agent listed: Claude Code on `haiku` at `low` effort, Codex on `gpt-5.6-luna` at `low`.
- **How:** "Ran" means the spike saw it over ACP. File paths point to the adapter's source at its release tag.

| Check                              | `claude-agent-acp` 0.118.1                                                                                                                             | `codex-acp` 2.16.1                                                                                               |
| ---------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------- |
| `mcpCapabilities`                  | `http`, `sse`, and `acp`. Ran                                                                                                                          | `http` and `acp`. No `sse`. Ran                                                                                  |
| `systemPrompt`                     | `append` and `override`. An `append` reached the model. Ran                                                                                            | `append` only. An `append` reached the model. Ran                                                                |
| `additionalDirectories`            | Listed in `sessionCapabilities` in `initialize`. `src/v1/acp-agent.ts:1956`                                                                            | The same. `src/CodexAcpServer.ts:998`                                                                            |
| Config options                     | `session/options`, and `configOptions` on `session/new`, both worked. Ran                                                                              | The same. Ran                                                                                                    |
| `model`                            | `default`, `opus`, `fable`, `sonnet`, `haiku`, and full model IDs. Ran                                                                                 | `gpt-6-luna` and `gpt-5.6-luna`, for the account in the spike. Ran                                               |
| Effort, category `thought_level`   | ID `effort`: `default`, `low`, `medium`, `high`, `xhigh`, `max`. Ran                                                                                   | ID `reasoning_effort`: `low`, `medium`, `high`, `xhigh`, `max`. Ran                                              |
| `mode`                             | `default`, `acceptEdits`, `plan`, `auto`, `bypassPermissions`. Ran                                                                                     | `read-only`, `workspace-write`, `agent`, `agent-full-access`. Ran                                                |
| Other options                      | `fast` (category `speed`) and `ultracode`. Ran                                                                                                         | `collaboration_mode`: `default` or `plan`. Ran                                                                   |
| `_meta` deny rules                 | `claudeCode.options.disallowedTools: ["Bash(echo *)"]` refused `echo tako-spike` in `default` mode, with no permission request. Ran                    | None. It ignored `claudeCode` keys, with no error. Ran                                                           |
| `_meta` sandbox                    | With `sandbox.enabled: true`, `curl` sent a second permission request, `SandboxNetworkAccess` for `example.com`. With `enabled: false`, it didn't. Ran | Not used: its sandbox follows its mode ([0019](0019-shipped-agents.md#sandbox))                                  |
| `attach` with the agent session ID | `claude --resume {session} -p` found it, in Claude Code 2.1.353. Ran                                                                                   | `codex exec resume {session}` found it, in Codex 0.162.1. Ran. `codex resume` takes the same ID, by its `--help` |
| Usage                              | `usage_update` with `used`, `size`, and `cost`. The `session/prompt` result adds `usage` with `totalTokens` for the turn. Ran                          | `usage_update` with `used` and `size`. The same `usage` on the result. Ran                                       |
| Plan use                           | `quota/status` and `quota/status_update`: pools with `usedPercent` and `resetsAt`. Ran                                                                 | The same. Ran                                                                                                    |

What else the spike found:

- **The system prompt stays on attach.** After `claude --resume` and `codex exec resume`, both CLIs still followed the `systemPrompt` text sent over ACP. Claude's adapter says why, in `src/client-system-prompt.ts`: Claude Code records the system prompt on the first request and reuses it on resume.
- **Start mode.** Claude Code started in `auto`, with its own settings loaded, and Codex in `agent`. So tako must set the mode, as [0013](0013-permission-modes.md#modes) says.

Rate limits weren't reached: a cheap prompt can't reach one. The shapes come from the source:

| What                      | `claude-agent-acp` 0.118.1                                                                                                     | `codex-acp` 2.16.1                                                                           |
| ------------------------- | ------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------- |
| Plan limit reached        | The turn fails with error `-32003`, ACP's unstable Quota exceeded. `data` holds `poolId`, `meterId`, and `resetsAt` (RFC 3339) | The same `-32003` and `data`                                                                 |
| When                      | Claude Code reports `rate_limit` and its `rate_limit_event` says `rejected`. `src/quota-status.ts:206`, `:296`                 | Codex reports `usageLimitExceeded` or a spend limit. `src/AccountQuota.ts:138`, `:250`       |
| Extra keys in `data`      | `errorKind: "rate_limit"`, and Claude Code's `rateLimit` event                                                                 | None                                                                                         |
| Too many requests at once | Error `-32603`, with `errorKind: "rate_limit"` in `data`. `src/v1/acp-agent.ts:4168`                                           | Error `-32603` for `rateLimitExceeded`, with Codex's message. `src/CodexEventHandler.ts:302` |
| Before the error          | `quota/status_update` with the pool's new state and `resetsAt`                                                                 | The same                                                                                     |

## Changes

- **2026-12-30:** New optional fields for Gemini CLI, Antigravity CLI, and GitHub Copilot CLI: [`allow_edits` and `{tmp}`](#modes), [`title_is_command`](#requests), [`takos_copy.runs_with_node`](#start), and in [`deny`](#deny): `mcp_server`, `no_globs`, the slots `{prefix}` and `{path_regex}`, and `name` and `always` for `file` ([#297](https://github.com/andresousadotpt/tako/issues/297)).
- **2026-12-30:** Three new optional fields for the list of agents: [`about`, `sign_in`](#agent-profiles), and [`takos_copy`](#start). See [0025](0025-getting-agents.md).
- **2026-12-30:** Two new optional fields for OpenCode: [`modes.env`](#modes) and [`deny.relative_paths`](#deny). `mcp_config` also reads a server with its whole `command` in one list, with the types `local` and `remote` ([#297](https://github.com/andresousadotpt/tako/issues/297)).
- **2026-12-30:** @andresousadotpt decided that tako runs the agent you have, and pins only its adapter. A profile gets [`own_program` and `megabytes`](#start). See [0025](0025-getting-agents.md).
- **2026-12-27:** @andresousadotpt decided that an agent profile lists the whole tools behind each word of an arm's `tools`, in [`deny.tools`](#deny). A rule like `run(*)` covers one tool, and an agent can have several that do the same job. `without_mcp` came with it, so an arm without `mcp` doesn't load the agent's own servers ([TDD 0019](../tdds/0019-arms-and-loops.md#tools)).
- **2026-12-23:** @andresousadotpt decided how repo trust covers a link in `repo_config` that points outside the repo: tako hashes where the link leads, shows it in the prompt, and asks again when it changes. It doesn't read what's behind it. A repo with such a link asks once more. See [TDD 0006](../tdds/0006-gates.md#links-out-of-the-repo).
- **2026-12-22:** @andresousadotpt decided that an agent with no [`untrusted`](#untrusted) doesn't start in a repo you haven't trusted either. So the session folder and the arm's worktree follow the same rule.
- **2026-12-22:** @andresousadotpt decided that tako also checks an agent's `repo_config` in the arm's worktree when the agent starts or its CLI opens, and asks you first if it isn't what you trusted. Until you answer, the arm starts with [`untrusted`](#untrusted). An agent with no `untrusted` doesn't start. See [TDD 0006](../tdds/0006-gates.md#the-arms-worktree).
- **2026-12-22:** @andresousadotpt decided that repo trust also covers Claude Code's hook scripts, the files in `.claude/hooks/`. A repo that has them asks once more. See [Repo config](#repo-config).
- **2026-12-22:** @andresousadotpt decided that an arm opens in its CLI only after you trust its repo in tako ([#32](https://github.com/andresousadotpt/tako/issues/32)).
- **2026-12-21:** @andresousadotpt decided that a profile can have a name to show, in the new optional [`shown_name`](#shown-name) field. tako says "Claude Code", not `claude-code` ([#145](https://github.com/andresousadotpt/tako/issues/145)).
- **2026-12-20:** @andresousadotpt decided that a profile can list each model's efforts, in the new `efforts` field, so the model picker offers them on a fresh `takod` ([#121](https://github.com/andresousadotpt/tako/issues/121)).
- **2026-12-20:** @andresousadotpt decided how an attached arm skips the agent's folder trust question. Codex: when you trust the arm's repo, `tako attach` passes `-c projects={"<worktree>"={trust_level="trusted"}}`, through the new `attach_trusted` field. It holds for that one CLI session, and Codex writes no file. Claude Code has no flag or env var for it, and keeps its trust in `~/.claude.json`, which tako never writes. So the new `attach_note` field prints a note: Claude Code may ask once per repo, since a git worktree shares the trust of its main checkout ([#116](https://github.com/andresousadotpt/tako/issues/116)).
- **2026-12-20:** @andresousadotpt decided that arms follow your Claude Code Remote Control setting, and that tako only keeps its notice out of the arm's text. A real run showed "Remote Control connected: Continue this session from claude.ai/code…" in an arm's answer. Both shipped adapters send a notice as an `agent_message_chunk` unless the client offers `session.notices`, then as a `notice` update. Now tako offers it, so no profile field is needed ([#114](https://github.com/andresousadotpt/tako/issues/114)).
- **2026-12-19:** Shipped `untrusted` values for Claude Code and Codex. Claude Code had none, so in a repo you hadn't trusted it still loaded the repo's hooks, settings, and `.mcp.json` servers. Codex had none either, and its adapter trusted any folder with no trust record. The `env` of `isolate`, `sandbox.on`, `sandbox.off`, and `untrusted` now takes a map, written as JSON, and `untrusted` takes `{folder}` in a map key, for Codex's per-folder trust ([#110](https://github.com/andresousadotpt/tako/issues/110)).
- **2026-12-19:** @andresousadotpt decided that bots can't change the agent's own program or the scripts its config runs. Claude Code's profile adds `~/.claude/local` to `bot.protect.paths`, and the new `bot.protect.scripts` names the commands in its settings files ([TDD 0006](../tdds/0006-gates.md#agent-config)).
- **2026-12-19:** Added the [`repo_config`](#repo-config) profile field. Repo trust only covered tako's own files, so a repo with only `.claude/settings.json` was never asked about, yet always got `untrusted`. Now trust covers each profile's own repo config too, and a repo with no config at all needs no trust ([#28](https://github.com/andresousadotpt/tako/issues/28)).

## Build first

Prove tako is agent-agnostic from the first build: do every step with two agents from different vendors.

1. An ACP client in `takod` that runs one arm in a worktree, streams it, and shows its permission prompts.
2. Agent profiles, with the first two shipped profiles.
3. `tako attach` with both agents.
4. Many arms in parallel, on both agents at once, with stop.
5. tako's MCP server with bot memory, passed in through `session/new`.

## Sources

- ACP protocol: https://agentclientprotocol.com/protocol/overview
- ACP agents and registry: https://agentclientprotocol.com/overview/agents
- ACP Rust library: https://agentclientprotocol.com/libraries/rust
- claude-agent-acp v0.118.1, run and read 2026-12-19: https://github.com/agentclientprotocol/claude-agent-acp/tree/v0.118.1
- codex-acp v2.16.1, run and read 2026-12-19: https://github.com/agentclientprotocol/codex-acp/tree/v2.16.1
- `agent-client-protocol` 5.9.0 and schema crate 1.25.0, quota types and error `-32003`: https://crates.io/crates/agent-client-protocol/5.9.0
- Claude Code login rules, read 2026-12-18: https://code.claude.com/docs/en/legal-and-compliance
- Agent SDK overview, login rule, read 2026-12-18: https://code.claude.com/docs/en/agent-sdk/overview.md
- Agent SDK options `strictMcpConfig` and `settingSources`, read 2026-12-18: https://code.claude.com/docs/en/agent-sdk/typescript.md
- Claude Code `.claude` directory reference, every repo file it reads and the frontmatter fields, read 2026-12-19: https://code.claude.com/docs/en/claude-directory
- Claude Code hooks reference, project scripts in `.claude/hooks/`, read 2026-12-22: https://code.claude.com/docs/en/hooks
- Claude Code settings files, read 2026-12-19: https://code.claude.com/docs/en/settings
- Agent SDK, what each `settingSources` value loads, read 2026-12-19: https://code.claude.com/docs/en/agent-sdk/claude-code-features
- Codex project config and trust, read 2026-12-19: https://learn.chatgpt.com/docs/config-file/config-advanced
- Codex rules, `<repo>/.codex/rules/`, read 2026-12-19: https://learn.chatgpt.com/docs/agent-configuration/rules
- Codex skills, `.agents/skills` and `agents/openai.yaml`, read 2026-12-19: https://learn.chatgpt.com/codex/build-skills
- claude-agent-acp v0.118.1, `settingSources` and `_meta.claudeCode.options`, read 2026-12-19: https://github.com/agentclientprotocol/claude-agent-acp/blob/v0.118.1/src/v1/acp-agent.ts
- Agent SDK 0.3.347 `settingSources` and `resolveSettings`, npm tarball `sdk.d.ts`, read 2026-12-19: https://www.npmjs.com/package/@anthropic-ai/claude-agent-sdk/v/0.3.347
- Claude Code MCP, project-scope servers and `settingSources`, read 2026-12-19: https://code.claude.com/docs/en/mcp
- codex-acp v2.16.1, `CODEX_CONFIG` and the trust of folders with no record, read 2026-12-19: https://github.com/agentclientprotocol/codex-acp/blob/v2.16.1/src/CodexConfigOverride.ts
- Codex rust-v0.178.0, project trust lookup and the disabled project layer, read 2026-12-19: https://github.com/openai/codex/blob/rust-v0.178.0/codex-rs/config/src/loader/mod.rs
- Codex app-server: https://learn.chatgpt.com/docs/app-server
- MCP versions (current: 2026-07-28): https://modelcontextprotocol.io/specification/versioning
- rmcp: https://github.com/modelcontextprotocol/rust-sdk/releases
- Zed runs agents over ACP: https://zed.dev/docs/ai/external-agents
- claude-agent-acp v0.118.1, Remote Control at the start and its notice, read 2026-12-20: npm tarball, `dist/remote-control.js` (`startRemoteControl`), `dist/v1/remote-control.js`, and `dist/session-notices.js` (`noticeOrTranscriptUpdate`): https://github.com/agentclientprotocol/claude-agent-acp/tree/v0.118.1
- codex-acp v2.16.1, `clientSupportsNotices` and `createSessionNotice`, read 2026-12-20: npm tarball, `dist/index.js`, from `src/SessionNotice.ts`: https://github.com/agentclientprotocol/codex-acp/tree/v2.16.1
- Codex rust-v0.178.0, folder trust on attach, read 2026-12-20. The TUI reads trust through `config/read` (`codex-rs/tui/src/config_update.rs`, `read_remote_project_trust`). The app server includes `-c` values in it (`codex-rs/app-server/src/config_manager.rs`, `load_config_layers`). Trust keys are the path and its real path (`codex-rs/config/src/loader/mod.rs`, `normalized_project_trust_keys`). `-c` splits a key on every `.`, and allows only `trust_level` under `projects.*` (`codex-rs/utils/cli/src/config_override.rs`, `codex-rs/utils/cli/src/legacy_fields.rs`), so the path goes in an inline table: https://github.com/openai/codex/tree/rust-v0.178.0/codex-rs
- Claude Code workspace trust, read 2026-12-20: "In a worktree, it uses the main checkout's root": https://code.claude.com/docs/en/permissions
- Claude Code 2.1.347, in `@anthropic-ai/claude-agent-sdk-darwin-arm64` 0.3.347, read 2026-12-20: its `--trust-workspace` flag is only for the self-hosted runner and ultrareview, and no env var trusts a folder: https://www.npmjs.com/package/@anthropic-ai/claude-agent-sdk/v/0.3.347
- `agent-client-protocol-schema` 1.25.0, `SessionUpdate::Notice` and `ClientSessionCapabilities.notices`, both stable, read 2026-12-20: https://docs.rs/agent-client-protocol-schema/1.25.0
- ACP RFD, Session Notices: https://agentclientprotocol.com/rfds/session-notices
