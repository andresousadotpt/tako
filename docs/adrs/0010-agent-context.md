# 0010 Tell agents about tako's data: MCP instructions and the ACP system prompt

**Status:** Accepted · 2026-12-18

## Context

tako holds data that agents can't see on their own:

- the [knowledge library](../product/workspace.md#knowledge-library): repos and folders tako indexes,
- your [notes](../learning/notes.md),
- [bot memory](../product/bots/memory.md),
- the [learner model](../learning/model.md): what you know, per area,
- your [practice items](../learning/practice.md).

tako serves this data through its own MCP server. It hands it to every arm and bot in ACP `session/new` ([ADR 0003](0003-agents.md)). But a tool the agent doesn't know about is a tool it doesn't use:

- Claude Code hides MCP tool schemas until the model searches for them. At the start of a session, it loads only tool names and each server's instructions.
- So an agent answers from the repo it's in and misses what the library already holds.

tako must tell every agent that this data exists, and when to search it. It must work the same for every agent, and it must not write into your repos or agent folders ([Workspace](../product/workspace.md#bring-your-own-agents)).

## Decision

tako tells agents about its data in two places, with the same short text:

1. **MCP server instructions.** tako's MCP server sends instructions: what it holds and when to search it. The most important line goes first.
2. **ACP system prompt.** When an agent supports `systemPrompt`, tako adds the text in `append` mode on `session/new`, `session/load`, and `session/resume`. It never uses `override`, so the agent keeps its own prompt.

Details:

- **One server.** One tako MCP server, named `tako`, serves all of this data. Why: one token, one entry in `session/new`, and one set of instructions for the agent to read. Several servers would each spend tokens on their own instructions, and Codex may show only the first line of each.
- **Tools per agent session.** The token decides which tools the server lists. Only bots see bot memory tools.
- **Built once per agent session.** `takod` writes the text when the agent session starts: which library sources are linked. A source you didn't link isn't named. The text stays the same for the whole agent session, so the agent's prompt cache keeps working ([RFC 0001](../rfcs/0001-token-use.md)). Whether a source is still indexing comes back in each search tool result, not in the prompt.
- **Short.** A few lines, well under Claude Code's 4,096-character limit for server instructions. It says when to search, not how each tool works. The tool descriptions do that.
- **Search first.** The text tells the agent to search the knowledge library before it answers from memory. This matches what [Workspace](../product/workspace.md#knowledge-library) promises.
- **Always loaded.** For Claude Code, tako marks its `search` and `read` tools with `_meta["anthropic/alwaysLoad"]`, so Claude Code calls them without a tool search first. @andresousadotpt added `read` on 2026-12-28: before, the first `read` failed or took one more model call. The key lives in the agent profile's `search_tools_meta` field ([0003](0003-agents.md#agent-profiles)), so tako's code never names an agent.
- **Access.** tako's MCP server listens on localhost. Each agent session gets its own bearer token, which `takod` sends in the server's `headers` on `session/new`. The server rejects a request without a valid token, and checks the `Origin` header, as the MCP spec requires. Bot memory is scoped by the token, so one bot can't read another bot's memory.
- **Learner model.** Arms read it through tako's MCP server. Only `takod` writes it, from the results the Coach and the Scribe return. No arm writes it directly.
- **Fallback.** If an agent doesn't support `systemPrompt`, the server instructions alone carry the text.
- **No files.** tako never writes the text into `AGENTS.md`, skills, or an agent's own folders.

## Options

| Option                                              | Verdict                                                                                        |
| --------------------------------------------------- | ---------------------------------------------------------------------------------------------- |
| **MCP instructions plus ACP `systemPrompt` append** | **Chosen.** Both are standard. Claude Code, Codex, and Gemini CLI all read server instructions |
| One MCP server per kind of data                     | No: more tokens and setup per agent session, and the agent reads several instructions, not one |
| MCP instructions only                               | No: some agents cut them short. The system prompt is a second, stronger signal                 |
| ACP `systemPrompt` only                             | No: Gemini CLI doesn't support it yet                                                          |
| Write a rule into `AGENTS.md` or a skill            | No: it changes your repo, and tako never writes into agent folders                             |
| Add the text to each arm's prompt                   | No: every custom arm and bot would need to copy it, and it can go out of date                  |
| MCP resources or prompts                            | No: agents show them to you, not to the model. You'd have to add them by hand each time        |

## Consequences

- **Good:** every arm and bot knows the knowledge library, notes, bot memory, the learner model, and practice items exist, whatever agent runs it.
- **Good:** the same text sits in two places, so one missing place doesn't hide the data.
- **Cost:** tokens in every session. Keep the text short, and measure it.
- **Risk:** each agent treats server instructions its own way. Codex may show only the first line of a deferred server's instructions, cut at 250 characters. Put the key line first and keep it under that. `[AI INFERRED]` from Context7's source, not found in Codex's source.
- **Risk:** the agent still skips the search. [The wording test](#the-wording-test) found no skipped search on either shipped [agent profile](0003-agents.md#agent-profiles).
- **Change:** MCP 2026-07-28 moves `instructions` from the `initialize` result to `server/discover`. `rmcp` must send both while agents move to the new version. `rmcp` 3.16.0 does: `initialize` and `server/discover` both return the `instructions` from the handler's `get_info`.

## The wording test

On 2026-12-28, both shipped agents answered 5 questions that only the knowledge library can answer, with 4 versions of the key line. Each agent used its own default model. `make test-texts` runs it again ([TDD 0004](../tdds/0004-tests.md#the-real-mac)).

| Key line starts with                                         | Claude Code searched | Codex searched | Claude Code searched before it looked in the repo |
| ------------------------------------------------------------ | -------------------- | -------------- | ------------------------------------------------- |
| **"tako holds your knowledge library and notes."**           | 5 of 5               | 5 of 5         | 4 of 5                                            |
| "tako's search tool finds docs, code, and notes that aren't" | 5 of 5               | 5 of 5         | 3 of 5                                            |
| "Call tako's search tool when a question is about"           | 4 of 4               | 5 of 5         | 2 of 4                                            |
| "Start every question with tako's search tool"               | 4 of 4               | 5 of 5         | 4 of 4                                            |

- **The wording stays:** "tako holds your knowledge library and notes. Call tako's search tool before you answer from memory." No other version made an agent search more often.
- **The search rate** is 18 of 18 for Claude Code and 20 of 20 for Codex. Codex always searched first. Two runs with Claude Code didn't start, so it has two answers fewer.
- **A small test.** It shows that the text works. It's too small to show which of two good texts is better.
- **"Start every question"** makes the agent search for a question that the repo answers too. That costs tokens, so it isn't worth it while the shorter rule works.

## Sources

Read on 2026-12-18.

- MCP `instructions`, 2025-11-25: https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/schema/2025-11-25/schema.ts
- MCP `instructions` on `server/discover`, 2026-07-28: https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/schema/2026-07-28/schema.ts
- Claude Code tool search, server instructions, and `alwaysLoad`: https://code.claude.com/docs/en/mcp.md#scale-with-mcp-tool-search
- ACP `systemPrompt`, schema v1.39.0: https://github.com/agentclientprotocol/agent-client-protocol/blob/schema-v1.39.0/docs/protocol/v1/session-setup.mdx
- claude-agent-acp v0.118.1, `src/client-system-prompt.ts`: https://github.com/agentclientprotocol/claude-agent-acp
- codex-acp v2.16.1, `src/ClientSystemPrompt.ts`: https://github.com/agentclientprotocol/codex-acp
- MCP transports, `Origin` check and authentication, 2025-11-25: https://modelcontextprotocol.io/specification/2025-11-25/basic/transports
- Codex rust-v0.179.0, `codex-rs/codex-mcp/src/rmcp_client.rs`: https://github.com/openai/codex
- Gemini CLI v0.74.1, `packages/core/src/tools/mcp-client-manager.ts`: https://github.com/google-gemini/gemini-cli
- `rmcp` 3.16.0, `ServerHandler::initialize` and `discover` in `src/handler/server.rs`, and `DiscoverResult::from_server_info` in `src/model.rs`, read on 2026-12-19: https://crates.io/crates/rmcp/3.16.0
- Context7 server instructions, mcp v4.9.15: https://github.com/upstash/context7/blob/master/packages/mcp/src/lib/server-instructions.ts
