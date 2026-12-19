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

An agent profile is a small file that tells tako how to run one agent. This ADR holds its one schema; other docs link here. tako ships profiles for eight agents ([0019](0019-shipped-agents.md)). You add your own in `~/.tako/agents/`.

```yaml
name: claude-code
start:
    adapter: "@agentclientprotocol/claude-agent-acp"
    version: 0.118.1
    sha256: "..."
attach: claude --resume {session}
mcp_add: claude mcp add --scope user {name} -- {command}
models: [opus, sonnet, haiku]
isolate:
    meta:
        claudeCode.options.strictMcpConfig: true
        claudeCode.options.settingSources: []
search_tool_meta:
    anthropic/alwaysLoad: true
deny:
    pass:
        meta: claudeCode.options.disallowedTools
    run: "Bash({cmd})"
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
        writes: [~/.claude, ~/.claude.json, /private/tmp/claude-{uid}]
        network: [api.anthropic.com, platform.claude.com]
        env:
            CLAUDE_CODE_SUBPROCESS_ENV_SCRUB: "1"
```

The values above are Claude Code's, checked against `claude-agent-acp` v0.118.1. [0019](0019-shipped-agents.md) holds the values for every shipped profile.

| Field              | What it holds                                                                                                        |
| ------------------ | -------------------------------------------------------------------------------------------------------------------- |
| `name`             | The name arms use to pick this agent                                                                                 |
| `start`            | The command or adapter that starts the agent in ACP mode, with an exact version and its SHA-256 checksum             |
| `attach`           | The command that opens an agent session in the agent's own CLI. Optional                                             |
| `mcp_add`          | The command that adds an MCP server to the agent's own config. Optional. See [0012](0012-mcp-servers.md)             |
| `mcp_reconnect`    | The command that makes the agent sign in to its MCP servers again. Optional                                          |
| `models`           | The models you can pick for this agent. See [RFC 0001](../rfcs/0001-token-use.md)                                    |
| `isolate`          | What makes the agent ignore its own MCP config and settings: `meta`, `args`, or `env`. Bots always use it. Optional  |
| `search_tool_meta` | Extra `_meta` keys tako puts on its search tool for this agent. See [0010](0010-agent-context.md). Optional          |
| `deny`             | How tako's deny rules reach the agent in Auto review and Full access. See [Deny](#deny). Optional                    |
| `sandbox`          | How to turn the agent's own sandbox on and off, and what the agent needs in a bot. See [Sandbox](#sandbox). Optional |

- **Pinned adapters.** A profile names an exact adapter version and its checksum. tako checks the checksum before it runs the adapter. tako updates its shipped profiles in its releases. You can edit your own profile to try a newer adapter.
- **Isolate.** `isolate` takes `meta`, `args`, or `env`, like [`sandbox.on`](#sandbox). `{servers}` stands for the names of the MCP servers tako sends. For Claude Code, `strictMcpConfig: true` loads only the servers tako sends, and `settingSources: []` loads no settings files. A bot on an agent with no `isolate` field shows a warning: it also gets the agent's own servers and settings.

#### Deny

In Auto review and Full access, the agent doesn't ask, so tako passes its deny rules to the agent at the start ([0013](0013-permission-modes.md#how-tako-applies-rules)).

- `run`, `edit`, `read`, `fetch`, and `mcp` turn each [rule](0013-permission-modes.md#rules) into the agent's own syntax. `{cmd}`, `{path}`, `{host}`, `{srv}`, and `{tool}` come from the rule. `{path}` is absolute.
- `pass` says how the rules reach the agent:

    | `pass` | What tako does                                                           |
    | ------ | ------------------------------------------------------------------------ |
    | `meta` | Puts the list of rules at this `_meta` path on `session/new`             |
    | `arg`  | Adds this start flag once per rule. `{rule}` is the rule                 |
    | `env`  | Sets these variables. `{rules}` is every rule, joined with `join`        |
    | `file` | Writes `text` to a file tako owns, then adds `arg`. `{file}` is its path |

- `join` goes between rules in `{rules}`. The default is a new line.
- `escape` is `json` or `toml`. tako escapes each value from a rule before it fills the template. With no `escape`, tako refuses a value with a new line.
- A rule type with no template doesn't reach the agent. A profile with no `deny` gets none. tako warns on the mode picker in both cases.

See [0020](0020-profile-delivery.md) for why, and for examples of each form.

#### Sandbox

| Field         | What it holds                                                                                                                         |
| ------------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| `on`          | What turns the agent's own sandbox on: `args` for the start command, `env`, or `meta` for `session/new`. Sessions and bots use it     |
| `off`         | The same, to turn it off inside tako's sandbox. See [0014](0014-trust-sandbox.md#sandbox)                                             |
| `bot.writes`  | Paths the agent writes, on top of the bot's worktree, memory folder, and temp. Its own login file goes here too                       |
| `bot.network` | Hosts the agent needs for its API and login. A bot's `fetch()` deny rules never block them                                            |
| `bot.env`     | Environment variables tako sets for the agent in a bot                                                                                |
| `bot.use_own` | `true` when the agent can't turn its sandbox off and still ask. Its bots then run in the agent's own sandbox, not in tako's. Optional |

With no `sandbox` field, tako sends nothing to turn the agent's sandbox on or off. Its bots run in tako's sandbox, with no extra paths, hosts, or variables.

Some agents speak ACP themselves, like `gemini --acp`. Others need an adapter, like `codex-acp` or `claude-agent-acp`. The profile hides the difference.

- **`tako attach`** picks one arm and runs its profile's `attach` command in a terminal. If a profile has none, tako says so and keeps the arm in tako. While an arm is attached, tako locks it, so two programs never write one agent session. The agent's own CLI doesn't get tako's MCP server or system prompt ([0010](0010-agent-context.md)).
- **No ACP at all:** tako runs the agent's terminal UI in a PTY (a pseudo-terminal). You get raw output, with no structure and no permission prompts in tako's UI.
- **tako's MCP server:** one server, built with `rmcp`, the official Rust SDK ([0010](0010-agent-context.md)). `takod` serves it over streamable HTTP on localhost. A stdio launcher covers agents without HTTP support.
- **Telling agents about tako's data:** see [ADR 0010](0010-agent-context.md).
- **Bots** run while you're away, so each bot needs its own permission mode, set in advance ([0013](0013-permission-modes.md)). Bots always run with the profile's `isolate` settings.
- **Rate limits.** When an agent returns a rate-limit error (HTTP 429) or a plan limit, `takod` pauses that agent's arms and queues them. The UI shows when they go on, like "Paused: Claude limit. Resumes at 14:00". tako sets no limit on how many arms run.

## Options

| Option                                        | Verdict                                                                       |
| --------------------------------------------- | ----------------------------------------------------------------------------- |
| **ACP for every agent, with agent profiles**  | **Chosen.** One protocol for all agents. A new agent is a profile, not code   |
| A driver per agent (each agent's JSON output) | No: new code for every agent, and tako would favor the ones it supports first |
| A vendor SDK (Claude Agent SDK, Codex SDK)    | No: ties tako to one vendor                                                   |
| PTY only                                      | Only for agents without ACP. No structured output                             |

## Consequences

- **Login rule.** tako never offers a login for an agent and never reads its tokens. Each agent signs in on its own, with its own CLI. Claude Code is no exception: it runs over ACP like every other agent.
- **Risk: Anthropic's terms.** The Agent SDK overview says: "Unless previously approved, Anthropic does not allow third party developers to offer claude.ai login or rate limits for their products, including agents built on the Claude Agent SDK. Use the API key authentication methods described in the Quickstart instead." `claude-agent-acp` is built on the Agent SDK. tako still treats Claude Code like any other agent: ACP, with Claude Code's own login. If Anthropic enforces the rule, you set an API key in Claude Code itself, not in tako.
- **Usage.** Arms and bots draw from each agent's own plan or API key. tako shows tokens per agent, per bot, and per session. It shows no "% of plan": no agent reports plan limits over ACP.
- **Fast changes.** ACP has a new release every few days, and v2 is in beta. Pin the schema. Use only stable features. Check what each agent supports in `initialize`.
- **Adapters fall behind.** An adapter can miss features from a new agent release. You can point your own profile at a newer adapter. tako's shipped profiles move in tako releases.
- **Session IDs.** `tako attach` needs the agent session ID to match the one the agent's CLI knows. Test this for each shipped profile. `[AI INFERRED]`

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
- claude-agent-acp: https://github.com/agentclientprotocol/claude-agent-acp
- codex-acp: https://github.com/agentclientprotocol/codex-acp
- Claude Code login rules, read 2026-12-18: https://code.claude.com/docs/en/legal-and-compliance
- Agent SDK overview, login rule, read 2026-12-18: https://code.claude.com/docs/en/agent-sdk/overview.md
- Agent SDK options `strictMcpConfig` and `settingSources`, read 2026-12-18: https://code.claude.com/docs/en/agent-sdk/typescript.md
- Codex app-server: https://learn.chatgpt.com/docs/app-server
- MCP versions (current: 2026-07-28): https://modelcontextprotocol.io/specification/versioning
- rmcp: https://github.com/modelcontextprotocol/rust-sdk/releases
- Zed runs agents over ACP: https://zed.dev/docs/ai/external-agents
