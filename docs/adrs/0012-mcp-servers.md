# 0012 Your MCP servers: one list in tako, sent to every agent over ACP

**Status:** Accepted · 2026-12-18

## Context

Arms and bots reach your apps through MCP servers ([Bots](../product/bots/README.md#how-a-bot-works), [Integrations](../product/integrations.md)). You add a server once. Every agent that runs an arm or a bot must get it.

What limits the choice:

- **No shared file.** No standard says where an MCP server list lives. `AGENTS.md` and the Agent Skills spec don't cover MCP. The MCP Registry's `server.json` describes published servers, and isn't meant for clients to read as an install list.
- **Every agent has its own file.** Most use a JSON `mcpServers` object, but field names differ. Codex uses TOML.

    | Agent           | User file                          | Repo file                 | Add command      |
    | --------------- | ---------------------------------- | ------------------------- | ---------------- |
    | Claude Code     | `~/.claude.json`                   | `.mcp.json`               | `claude mcp add` |
    | Codex           | `~/.codex/config.toml`             | `.codex/config.toml`      | `codex mcp add`  |
    | Antigravity CLI | `~/.gemini/config/mcp_config.json` | `.agents/mcp_config.json` | `agy mcp add`    |
    | Grok Build      | `~/.grok/config.toml`              | `.grok/config.toml`       | `grok mcp add`   |

    [0019](0019-shipped-agents.md#start-attach-and-add-a-server) lists the add command for every shipped agent.

- **ACP already carries MCP servers.** The client sends a list in `session/new`, and must send it again in `session/load` and `session/resume`. Every agent must support stdio. An agent says in `initialize` whether it also takes http or sse (`mcpCapabilities`).
- **Both adapters use the list.** `claude-agent-acp` v0.118.1 takes stdio, http, sse, and acp servers, and still loads Claude Code's own config. `codex-acp` v2.16.1 takes stdio and http. It rejects the whole session if it gets an sse server, and needs an absolute path for a stdio command.
- **Others do the same.** Zed forwards its MCP servers to external agents over ACP. Goose passes its extensions to ACP agents as MCP servers.
- **tako's rules.** tako's code never names an agent ([0003](0003-agents.md)). It never writes into your repos or agent folders on its own ([0010](0010-agent-context.md), [Workspace](../product/workspace.md#bring-your-own-agents)). It never handles an agent's login. Secrets go in the Keychain ([0006](0006-system.md)).

## Decision

tako keeps one list of MCP servers and sends it to every agent over ACP. Writing to an agent's own config is an extra step, only when you ask.

### Where the list lives

Global or repo, like skills, arms, loops, and bots ([Global or repo](../product/sessions.md#global-or-repo)):

| Scope  | File               | For                                      |
| ------ | ------------------ | ---------------------------------------- |
| Global | `~/.tako/mcp.json` | Your servers, in every repo              |
| Repo   | `.agents/mcp.json` | The repo's servers, shared with the team |

- **Format:** the common `mcpServers` JSON object: `command`, `args`, and `env` for stdio, or `url` and `headers` for http.
- **Secrets:** a value can point at the Keychain, like `"${keychain:linear-token}"`. tako fills it in only when it starts the agent session. The file never holds the secret.
- **Trust.** A repo's file runs only after you trust the repo, and `${keychain:…}` works only in global files. See [0014](0014-trust-sandbox.md).
- **Read, don't move.** tako also reads the files in the table above, from each profile's `mcp_config`, and shows what it found. It can offer to copy a server into its own list.

### How the list reaches an agent

1. **Over ACP (always).** On `session/new`, `session/load`, and `session/resume`, `takod` sends the global list, plus the repo's list for each repo in the session.
2. **Only what the agent takes.** tako checks `mcpCapabilities` from `initialize`. It turns a stdio command into an absolute path.
    - **sse servers:** when the agent doesn't take sse, tako sends the server as stdio instead: `tako mcp relay {url}`. The MCP relay is part of tako, and passes messages between stdio and sse. `mcp-remote` does the same as a separate npm package.
    - **http servers:** every adapter tako ships takes http. When an agent doesn't, tako sends the server through the MCP relay in http mode: `tako mcp relay --http {url}` ([TDD 0007](../tdds/0007-mcp.md#mcp-relay)).
    - Every agent gets every server. The agent sees a relayed server as stdio, so it can't sign in to it. tako doesn't sign in either: the server's row says it needs sign-in.
3. **To the agent's own config (when you ask).** A server row has **Add to Claude Code**, **Add to Codex**, and so on. tako runs the command from the [agent profile](0003-agents.md#agent-profiles): `mcp_add` for a stdio server, `mcp_add_http` for an http server. It refuses a server with a `${keychain:…}` value, because the agent would write the secret into its file in plain text. It never edits the agent's file itself. Use this when you also run the agent outside tako, or for an agent without ACP.

Profile fields it adds. The full schema is in [0003](0003-agents.md#agent-profiles):

```yaml
name: codex
start:
    adapter: "@agentclientprotocol/codex-acp"
    version: 2.16.1
    sha256: 47decb2b1871bac53a3605c386e38a056850c010656f56a19e7668ee87f0eb81
attach: codex resume {session}
mcp_add: codex mcp add {name} -- {command}
mcp_add_http: codex mcp add {name} --url {url}
mcp_reconnect: /mcp reconnect
mcp_config:
    - { path: ~/.codex/config.toml, format: toml, pointer: /mcp_servers }
```

### Sign in to a server

The agent signs in, through ACP URL elicitation. tako only opens the link. The token never passes through tako.

1. tako says in `initialize` that it takes URL elicitation (`elicitation: {url: {}}`).
2. When an agent session starts, the agent finds a server that needs OAuth. It sends `elicitation/create` with `mode: "url"` and the server's sign-in link.
3. The server's row shows **Sign in**, with the link's host. You click it, and tako opens the link in your browser.
4. The agent gets the callback and keeps the token in its own store. It sends `elicitation/complete`, and the row shows the server as ready.

To sign in again later, **Sign in** sends the profile's `mcp_reconnect` command into an agent session. An agent that doesn't use URL elicitation gets **Open terminal** instead, with a hint to sign in from the agent's own `/mcp` panel.

| Agent       | Sign-in through ACP              | Where the agent keeps the token               |
| ----------- | -------------------------------- | --------------------------------------------- |
| Claude Code | Yes, `claude-agent-acp` v0.118.1 | macOS Keychain                                |
| Codex       | Yes, `codex-acp` v2.16.1         | macOS Keychain, "Codex MCP Credentials"       |
| Antigravity | Not documented                   | `~/.gemini/antigravity/mcp_oauth_tokens.json` |
| Grok Build  | Not documented                   | `~/.grok/mcp_credentials.json`                |

### Add with an agent

**Add with an agent** opens a session with the first message written: "Add the MCP server for {app} to tako." The agent finds the server's official docs and writes the entry into `~/.tako/mcp.json` or `.agents/mcp.json`. `tako check` checks the file. You approve the change, like a new arm. A token you paste goes to the Keychain, not the file.

### Bots

A bot gets only the servers its file names. Bots run while you're away, so they don't get every server by default. The profile's `isolate` settings keep the agent's own servers out ([0003](0003-agents.md#agent-profiles)).

## Options

| Option                                                       | Verdict                                                                                                     |
| ------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------- |
| **One list in tako, sent over ACP. Agent config on request** | **Chosen.** One place to add a server. Works for every ACP agent with no agent-specific code                |
| Write every server into each agent's own config              | No: a file format per agent, and tako would write into agent folders on its own                             |
| Only read each agent's own config                            | No: you'd add the same server once per agent. Bots and arms on different agents would see different tools   |
| Use `.mcp.json` as the repo file                             | No: it's Claude Code's file. Another agent's team would have no reason to look there                        |
| Use `.agents/mcp_config.json` as the repo file               | No: one product's file, with its own field names, like `serverUrl`                                          |
| tako signs in once, and sends the token in `headers`         | No: tako would hold and refresh every token. The token would sit in each agent process                      |
| Leave sse servers out for agents that don't take sse         | No: the same server works on one agent and not on another. sse is deprecated, but some servers still use it |
| Leave http servers out for agents that don't take http       | No: the same server works on one agent and not on another                                                   |

## Consequences

- **Good:** you add a server once, and every arm and bot can use it, on any ACP agent.
- **Good:** the repo file sits next to `.agents/skills/`, so the team shares servers the same way as skills.
- **Cost:** tako must read several agent formats to find servers you already have.
- **Risk:** an agent loads its own config too, so a server can show up twice. Codex may drop a client server with the same name as its own. `[AI INFERRED]` from `codex-acp` source. tako shows each server once, and warns when names clash.
- **Risk:** sign-in. ACP passes no tokens for MCP servers, so each agent signs in on its own, once per server. An agent without URL elicitation needs you to sign in from its terminal.
- **Risk:** `.agents/mcp.json` is tako's name, not a standard. If a shared file appears, tako moves to it and keeps reading the old one.

## Sources

Read on 2026-12-18. The doc pages show no version, so the date is the only marker.

- ACP session setup, MCP servers: https://agentclientprotocol.com/protocol/session-setup
- ACP initialization, `mcpCapabilities`: https://agentclientprotocol.com/protocol/initialization
- claude-agent-acp v0.118.1, `src/mcp-servers.ts`: https://github.com/agentclientprotocol/claude-agent-acp
- codex-acp v2.16.1, `src/McpServerConfig.ts` and README: https://github.com/agentclientprotocol/codex-acp
- Claude Code MCP: https://code.claude.com/docs/en/mcp
- Codex MCP: https://learn.chatgpt.com/docs/extend/mcp?surface=cli
- Antigravity MCP: https://antigravity.google/docs/mcp?tab=cli
- Zed external agents: https://zed.dev/docs/ai/external-agents
- Goose ACP providers: https://goose-docs.ai/docs/guides/acp-providers
- ACP elicitation RFD and schema changelog, URL mode stable in v1.21.0: https://github.com/agentclientprotocol/agent-client-protocol
- claude-agent-acp v0.118.1, `src/mcp-oauth.ts`: https://github.com/agentclientprotocol/claude-agent-acp
- codex-acp v2.16.1, `src/mcp/McpServerSignIn.ts`: https://github.com/agentclientprotocol/codex-acp
- MCP authorization, 2025-11-25: https://modelcontextprotocol.io/specification/2025-11-25/basic/authorization
- Antigravity CLI MCP: https://antigravity.google/docs/cli/mcp
- Grok Build MCP servers, Cursor's docs: https://docs.grok.com/build/features/mcp-servers.md
- MCP transports, sse replaced by Streamable HTTP in 2025-03-26: https://modelcontextprotocol.io/specification/2025-03-26/basic/transports
- mcp-remote, a stdio relay to remote servers: https://github.com/geelen/mcp-remote
- MCP Registry: https://modelcontextprotocol.io/registry/about
- AGENTS.md: https://agents.md/
- Agent Skills spec: https://agentskills.io/specification
