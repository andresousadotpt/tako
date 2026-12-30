# 0019 Shipped agent profiles: eight agents

**Status:** Accepted · 2026-12-19

## Context

tako runs every agent over ACP, with the agent's own login ([0003](0003-agents.md)). tako ships [agent profiles](0003-agents.md#agent-profiles) for common agents, but no doc says which ones. The agent tables in [0012](0012-mcp-servers.md), [0013](0013-permission-modes.md), and [0014](0014-trust-sandbox.md) each list a different set.

What we found, read 2026-12-18 and 2026-12-19:

- **Every agent we want speaks ACP.** Claude Code and Codex need an adapter. The others have ACP built in. Antigravity isn't on the ACP agents page, but it's in the ACP registry, and `agy acp` is in its docs.
- **Cursor's CLI became Grok Build.** Cursor's docs now redirect to `docs.grok.com`. The old `cursor-agent` CLI still ships, and its vendor calls it legacy. The "Cursor" rows in 0012, 0013, and 0014 mix facts from both CLIs.
- **Every agent keeps its own login.** None needs tako to hold a token. Some offer ACP's terminal login: the agent runs its own sign-in in a terminal, and the client never sees the token.
- **Deny rules and isolation differ the most.** Only Claude Code takes deny rules in `_meta`. Gemini CLI takes a policy file, OpenCode an environment variable, and Copilot a start flag. [0020](0020-profile-delivery.md) covers how a profile passes them.

## Decision

tako ships a profile for eight agents: Claude Code, Codex, Gemini CLI, Antigravity CLI, Kiro CLI, OpenCode, GitHub Copilot CLI, and Grok Build. Grok Build takes Cursor's place. You can add any other ACP agent with your own profile.

Each profile's [`shown_name`](0003-agents.md#shown-name) is the name in the tables below.

### Start, attach, and add a server

| Agent              | `start`                                                | `attach`                                   | `mcp_add`                                                           |
| ------------------ | ------------------------------------------------------ | ------------------------------------------ | ------------------------------------------------------------------- |
| Claude Code        | `claude-agent-acp` 0.118.1, npm                        | `claude --resume {session}`                | `claude mcp add --scope user {name} -- {command}`                   |
| Codex              | `codex-acp` 2.16.1, npm                                | `codex resume {session}`                   | `codex mcp add {name} -- {command}`                                 |
| Gemini CLI         | `gemini --acp`, 0.74.1                                 | `gemini --resume {session}`                | `gemini mcp add -s user {name} {command}`                           |
| Antigravity CLI    | `agy acp`, 1.5.32                                      | `agy --conversation {session}`             | `agy mcp add {name} -- {command}` `[AI INFERRED]`                   |
| Kiro CLI           | `kiro-cli acp --agent-engine=v3`, 3.12.1               | `kiro-cli chat --v3 --resume-id {session}` | `kiro-cli mcp add --name {name} --scope global --command {command}` |
| OpenCode           | `opencode acp`, 2.5.1                                  | `opencode --session {session}`             | `opencode mcp add --global {name} -- {command}`                     |
| GitHub Copilot CLI | `copilot --acp --stdio`, 1.0.129, preview              | `copilot --resume={session}`               | `copilot mcp add {name} -- {command}`                               |
| Grok Build         | `grok agent stdio --no-auto-update`, see [Open](#open) | `grok --resume {session}`                  | `grok mcp add {name} -- {command}`                                  |

- **Global scope.** Claude Code, Gemini CLI, and OpenCode add a server to the project by default. Their `mcp_add` sets the global scope, like [0012](0012-mcp-servers.md) needs.
- **Gemini attach** must run in the arm's worktree. Gemini keeps sessions per project.
- **Folder trust on attach.** Codex's `attach_trusted` is `-c projects={{quoted_worktree}={trust_level="trusted"}}`, so a repo you trust opens without Codex's trust question. Claude Code has no flag for it, so its `attach_note` says that it may ask once per repo ([0003](0003-agents.md#changes)).
- **Session IDs.** The code shows the ACP session ID is the CLI's ID for Claude Code, Codex, Gemini CLI, and OpenCode. For the others, it's `[AI INFERRED]`. [0003](0003-agents.md) already says to test each profile.

For an http server, the agent's own server list ([TDD 0007](../tdds/0007-mcp.md#agents-own-configs)), and **Sign in again** ([TDD 0007](../tdds/0007-mcp.md#sign-in-through-the-agent)), known so far:

| Agent       | `mcp_add_http`                                              | `mcp_config`                                               | `mcp_reconnect`  |
| ----------- | ----------------------------------------------------------- | ---------------------------------------------------------- | ---------------- |
| Claude Code | `claude mcp add --transport http --scope user {name} {url}` | `~/.claude.json`, `json`, `/mcpServers`                    | `/mcp reconnect` |
| Codex       | `codex mcp add {name} --url {url}`                          | `~/.codex/config.toml`, `toml`, `/mcp_servers`             | `/mcp reconnect` |
| OpenCode    | `opencode mcp add --global {name} --url {url}`              | `~/.config/opencode/opencode.json`, `json`, `/mcp/servers` | None             |

The `mcp_add_http` values come from `--help` in Claude Code 2.1.353, Codex 0.162.1, and OpenCode 2.5.1. tako doesn't read `opencode.jsonc`, the other name OpenCode takes for its config. Both `mcp_reconnect` values come from the adapters' source: `src/mcp-command.ts` in `claude-agent-acp` v0.118.1, and `src/mcp/McpCommand.ts` in `codex-acp` v2.16.1.

### Login

tako never offers a login and never reads a token ([0003](0003-agents.md#consequences)).

| Agent              | Sign in                      | Where the agent keeps it                         | Terminal login over ACP |
| ------------------ | ---------------------------- | ------------------------------------------------ | ----------------------- |
| Claude Code        | `claude`, then `/login`      | Keychain                                         | Yes                     |
| Codex              | `codex login`                | `~/.codex/auth.json`                             | No                      |
| Gemini CLI         | `gemini`, Log in with Google | Keychain                                         | No                      |
| Antigravity CLI    | `agy login`                  | Keychain                                         | Yes                     |
| Kiro CLI           | `kiro-cli login`             | Kiro's own sign-in database, path not documented | Yes                     |
| OpenCode           | `opencode auth login`        | `~/.local/share/opencode/opencode.db`            | Yes                     |
| GitHub Copilot CLI | `copilot login`              | Keychain                                         | Yes                     |
| Grok Build         | `grok login`                 | `~/.grok/auth.json`                              | No                      |

tako never uses an agent's login methods that pass a key or token through the client. Examples: Gemini's `_meta['api-key']`, and Kiro's `--auth-method=client`.

### Deny rules and isolation

| Agent              | Deny rules at the start                       | Isolate                                                                                |
| ------------------ | --------------------------------------------- | -------------------------------------------------------------------------------------- |
| Claude Code        | `_meta`: `claudeCode.options.disallowedTools` | `_meta`: `strictMcpConfig: true`, `settingSources: []`                                 |
| Codex              | None                                          | None                                                                                   |
| Gemini CLI         | A policy file, `--policy {file}`              | `--allowed-mcp-server-names` with tako's servers, `-e none`                            |
| Antigravity CLI    | None                                          | None                                                                                   |
| Kiro CLI           | None                                          | `--workspace-trust=untrusted`                                                          |
| OpenCode           | `OPENCODE_CONFIG_CONTENT`, JSON `policies`    | `OPENCODE_DISABLE_PROJECT_CONFIG=1`, `OPENCODE_DISABLE_CLAUDE_CODE=1`                  |
| GitHub Copilot CLI | `--deny-tool` and `--deny-url`, per process   | `--disable-builtin-mcps`, `--no-custom-instructions`                                   |
| Grok Build         | Not confirmed                                 | `GROK_CLAUDE_MCPS_ENABLED=0`, `GROK_CURSOR_MCPS_ENABLED=0`. Its own config still loads |

Kiro's `--workspace-trust=untrusted` also fits the profile's [`untrusted`](0003-agents.md#untrusted) field. Claude Code, Codex, and OpenCode ship `untrusted` values: [0003](0003-agents.md#untrusted) lists them. A profile with no `untrusted` gets a warning in a repo you haven't trusted.

An agent with "None" gets tako's warning on the mode picker ([0013](0013-permission-modes.md#how-tako-applies-rules)), and on bots ([0003](0003-agents.md#agent-profiles)).

Each agent's rule syntax:

| Agent              | `run`           | `edit`                  | `read`          | `fetch`                   | `mcp`                 |
| ------------------ | --------------- | ----------------------- | --------------- | ------------------------- | --------------------- |
| Claude Code        | `Bash({cmd})`   | `Edit(/{path})`         | `Read(/{path})` | `WebFetch(domain:{host})` | `mcp__{srv}__{tool}`  |
| Gemini CLI         | `commandPrefix` | `write_file`, `replace` | `read_file`     | none: no host match       | `mcpName`, `toolName` |
| OpenCode           | `shell:{cmd}`   | `edit:{path}`           | `read:{path}`   | `webfetch:*://{host}*`    | `{srv}_{tool}:*`      |
| GitHub Copilot CLI | `shell({cmd})`  | `write({path})`         | `read({path})`  | `url({host})`             | `{srv}({tool})`       |

`{path}` is absolute. Claude Code reads a leading `/` as the project folder, so an absolute path needs `//`. That's why the template adds one `/`. Claude Code's and OpenCode's `run_any` is `*` ([0003](0003-agents.md#deny)).

OpenCode names a file in the arm's folder by its path from there, so its profile sets [`relative_paths`](0003-agents.md#deny). `webfetch:*://{host}*` also refuses a longer host that starts the same, like `example.community` for `example.com`. Refusing too much is the safe side.

### OpenCode's modes

OpenCode asks only when its config says so. Its own `build` edits files and runs commands with no question, and tako would never see them. So the profile's [`modes.env`](0003-agents.md#modes) sends three agents, OpenCode's word for its modes, in `OPENCODE_CONFIG_CONTENT`:

| tako's mode  | OpenCode's          | What it does                                                                                                                       |
| ------------ | ------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| Read only    | `tako-read-only`    | Reads and searches. Every other tool is off                                                                                        |
| Ask          | `tako-ask`          | Reads and searches the arm's folder. Asks for the rest                                                                             |
| Accept edits | `tako-accept-edits` | The same, and edits files in the arm's folder. Asks before it edits OpenCode's own config or `.git`                                |
| Auto review  | None                | OpenCode has no AI reviewer, so the mode is grayed out                                                                             |
| Full access  | `build`             | Follows your own OpenCode permissions, which allow almost everything by default. OpenCode still asks before it reads a `.env` file |

- **Nothing is written to disk.** The config holds for one arm. Your OpenCode doesn't change.
- **A helper has the same permissions.** Each of the three can start only itself as a subagent. OpenCode's own `general` allows everything, so it's off in these modes.
- **`.env` files ask** in every mode, as they do in OpenCode.
- **Your own `permissions` in OpenCode's config don't count** in the three modes, since tako's come after them. Your `policies` do.
- **Your `policies` come first.** One that allows a tool beats tako's deny rule for it.
- **A link in the repo can get around a deny rule.** OpenCode checks the link's own path, not where it leads.
- **A server with `_` in its name** can't match an allow rule like `mcp(my_server/*)`: OpenCode writes `my_server_tool`, and tako reads the server as `my`. So it asks again. A deny rule holds.
- **Attach** opens the session in your own OpenCode, which goes back to `build`.

@andresousadotpt asked for the profile on 2026-12-30. Checked that day with OpenCode 2.5.1 and a fake model on the same Mac: each tool in each mode, a helper, an MCP tool, deny rules in a plain folder, a repo, and a worktree, and the session in OpenCode's own CLI. No one has run it with a real model yet.

### Sandbox

| Agent              | Own sandbox                       | `on`                              | `off`                                 | Asks without it |
| ------------------ | --------------------------------- | --------------------------------- | ------------------------------------- | --------------- |
| Claude Code        | Shell commands                    | `_meta` `sandbox.enabled: true`   | `sandbox.enabled: false`              | Yes             |
| Codex              | Every command                     | Its ACP mode                      | `agent-full-access`                   | No: `use_own`   |
| Gemini CLI         | The whole process                 | `GEMINI_SANDBOX=sandbox-exec`     | `GEMINI_SANDBOX=false`                | Yes             |
| Antigravity CLI    | Shell commands                    | `--sandbox`                       | No flag. Pin a mode other than `auto` | Yes             |
| Kiro CLI           | Shell commands                    | `_meta` `kiro.localSandbox: true` | `kiro.localSandbox: false`            | Yes             |
| OpenCode           | None                              | -                                 | -                                     | Yes             |
| GitHub Copilot CLI | Shell, MCP, file and web tools    | `--sandbox`                       | `--no-sandbox`                        | Yes             |
| Grok Build         | The whole process, off by default | `GROK_SANDBOX=workspace`          | `GROK_SANDBOX=off`                    | Yes             |

OpenCode has no sandbox of its own. So when tako's sandbox is missing, its bots don't start ([TDD 0006](../tdds/0006-gates.md#fallback)).

What each agent needs in a bot ([`sandbox.bot`](0003-agents.md#sandbox)):

The [sandbox spike](0014-trust-sandbox.md#spike-results) checked the `writes` for Claude Code and Codex, not the `network` hosts. Claude Code also sets `CLAUDE_CODE_TMPDIR` to the bot's temp folder ([0003](0003-agents.md#agent-profiles)). Codex uses `use_own`, so its row applies only when its bots move into tako's sandbox.

| Agent              | `writes`                                                                                                       | `network`                                                                                                            |
| ------------------ | -------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| Claude Code        | `~/.claude`, `~/.claude.json*`, `~/Library/Caches/claude-cli-nodejs`, `~/Library/Keychains/login.keychain-db*` | `api.anthropic.com`, `platform.claude.com`                                                                           |
| Codex              | `~/.codex`                                                                                                     | `auth.openai.com`, `chatgpt.com`, `api.openai.com`                                                                   |
| Gemini CLI         | `~/.gemini`                                                                                                    | `cloudcode-pa.googleapis.com`, `generativelanguage.googleapis.com`, `oauth2.googleapis.com`                          |
| Antigravity CLI    | `~/.gemini/antigravity-cli`, `~/.gemini/config`, `~/.gemini/antigravity`                                       | `cloudcode-pa.googleapis.com`, `daily-cloudcode-pa.googleapis.com`, `aicode.googleapis.com`, `oauth2.googleapis.com` |
| Kiro CLI           | `~/.kiro`, `$TMPDIR/kiro-log`                                                                                  | `*.kiro.dev`, `q.us-east-1.amazonaws.com`                                                                            |
| OpenCode           | `~/.config/opencode`, `~/.local/share/opencode`, `~/.cache/opencode`, `~/.local/state/opencode`                | `opencode.ai`, `models.dev`, and the API host of each provider you use                                               |
| GitHub Copilot CLI | `~/.copilot`, `~/Library/Caches/copilot`                                                                       | `*.githubcopilot.com`, `api.github.com`                                                                              |
| Grok Build         | `~/.grok`                                                                                                      | `cli-chat-proxy.grok.com`, `auth.x.ai`                                                                               |

### Models

`takod` reads an agent's models from the `model` config option ([0016](0016-model-settings.md)). Gemini CLI doesn't send config options yet. It sends ACP's older `models.availableModels`, so `takod` reads that list when there are no config options.

No shipped profile lists [`efforts`](0003-agents.md#efforts). Each adapter gets a model's efforts from its agent at runtime: `claude-agent-acp` 0.118.1 from Claude Code's `supportedEffortLevels` (`dist/session-effort.js`), and `codex-acp` 2.16.1 from Codex's `supportedReasoningEfforts` (`dist/index.js`). Neither adapter holds a list per model, and the models depend on your account. So tako learns them after its first agent session on each model.

## Options

| Option                                           | Verdict                                                                                     |
| ------------------------------------------------ | ------------------------------------------------------------------------------------------- |
| **Eight profiles, Grok Build in Cursor's place** | **Chosen.** The agents people use most, from seven vendors. Every one speaks ACP            |
| Only Claude Code and Codex                       | No: tako is agent-agnostic. You'd write profiles for the agents most people use             |
| Also ship `cursor-agent`                         | No: its vendor calls it legacy and points users to Grok Build. You can add your own profile |
| Every agent in the ACP registry (58)             | No: each shipped profile needs tests on each release. Most of them have few users           |

## Consequences

- **Good:** most users find their agent in Settings with no setup.
- **Cost:** eight profiles to test on every tako release, and to bump when an agent changes. Agents ship new versions every few days.
- **Risk:** five agents take no deny rules at the start. In Auto review and Full access, tako's deny rules don't hold for them. tako warns, as [0013](0013-permission-modes.md) already says.
- **Risk:** Copilot's ACP mode is a preview, and Grok Build ships two version lines. Fallback: drop a profile from a release until it's stable.
- **Other ADRs.** 0003, 0012, 0013, and 0014 now use these values, and Grok Build in Cursor's place.

## Open

- **Grok Build version.** The ACP registry pins npm `@xai-official/grok` 1.0.117, an alpha. The docs install the 2.x line. Pick one before tako ships the profile.
- **Grok Build deny rules.** Whether `grok agent stdio` takes `--deny`.
- **Antigravity.** Whether `agy acp` takes tako's MCP servers in `session/new`, and whether it takes `--settings`.
- **Copilot.** Whether `--deny-tool` holds in ACP mode. Its terminal login method ID.
- **Kiro.** Which MCP transports it takes. Check `mcpCapabilities` in `initialize`.
- **Session IDs** for Antigravity, Kiro, Copilot, and Grok Build. Test `attach` on each.
- **`mcp_add_http`, `mcp_config`, and `mcp_reconnect`** for the five other agents. [0012](0012-mcp-servers.md#context) lists the user files of Antigravity and Grok Build.

## Sources

- ACP agents: https://agentclientprotocol.com/overview/agents
- ACP registry, read 2026-12-18: https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json
- claude-agent-acp v0.118.1: https://github.com/agentclientprotocol/claude-agent-acp
- Claude Code permissions, path rules: https://code.claude.com/docs/en/permissions
- Claude Code network hosts: https://code.claude.com/docs/en/network-config
- codex-acp v2.16.1: https://github.com/agentclientprotocol/codex-acp
- Codex rust-v0.178.0: https://github.com/openai/codex
- Gemini CLI v0.74.1, `docs/cli/acp-mode.md`, `docs/reference/policy-engine.md`, `docs/cli/sandbox.md`: https://github.com/google-gemini/gemini-cli
- Antigravity ACP: https://antigravity.google/docs/ide/extensions/acp
- Antigravity CLI reference, permissions, sandbox, MCP: https://antigravity.google/docs/cli/reference
- Antigravity network hosts: https://antigravity.google/docs/business/networking
- Kiro CLI ACP: https://kiro.dev/docs/cli/acp/
- Kiro sessions: https://kiro.dev/docs/cli/chat/session-management/
- Kiro permissions: https://kiro.dev/docs/permissions/
- Kiro sandbox: https://kiro.dev/docs/sandbox/
- Kiro network hosts: https://kiro.dev/docs/privacy-and-security/firewalls/
- Kiro login: https://kiro.dev/docs/getting-started/authentication/
- OpenCode v2.5.1, `cli/acp.mdx`, `permissions.mdx`, `policies.mdx`, `packages/core/src/permission.ts`, `managed-policy.ts`, and `util/wildcard.ts`: https://github.com/anomalyco/opencode/tree/v2.5.1
- Copilot CLI command reference: https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference
- Copilot CLI ACP server: https://docs.github.com/en/copilot/reference/copilot-cli-reference/acp-server
- Copilot CLI changelog, 1.0.129: https://github.com/github/copilot-cli/blob/main/changelog.md
- Grok Build docs, sessions, MCP, permissions, sandbox: https://docs.grok.com/build/cli/reference.md
- Grok Build "What's new", Cursor's CLI as legacy: https://docs.grok.com/build/whats-new.md
- Grok Build source, v1.0.45: https://github.com/xai-org/grok-build
