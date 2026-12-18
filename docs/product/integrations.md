# Integrations

> **Later.** Not part of the first version. Until then, bots and arms reach apps through MCP servers.

An integration connects tako to an app you already use, like Google or Slack. You sign in once, and tako, its arms, and its bots can use the app.

## Why not MCP alone

MCP already works, so integrations must add more:

- **Sign in once.** No server to install or configure. You click "Connect" and log in.
- **Triggers.** An app can start a bot: a new email, a PR comment, a failed deploy. Until then, a heartbeat checks PRs ([ADR 0009](../adrs/0009-git-hosts.md)).
- **Knowledge.** tako can index an app's content into the [knowledge library](workspace.md#knowledge-library).

## Where tokens live

Local only, in the macOS Keychain (Secret Service on Linux). Only `takod` reads them. See [ADR 0006](../adrs/0006-system.md).

## Ideas

| App                | What tako could do with it                                                               |
| ------------------ | ---------------------------------------------------------------------------------------- |
| Gmail              | A bot reads your email and tells you what needs an answer                                |
| Google Calendar    | Plan work around meetings. Show learning prompts in free gaps                            |
| Google Drive, Docs | Index specs and notes into the knowledge library                                         |
| GitHub, GitLab     | Sign in once. Today tako uses `gh` and `glab`. See [ADR 0009](../adrs/0009-git-hosts.md) |
| Slack              | Chat with a bot, get its reports, start it from a message                                |
| Linear, Jira       | Turn an issue into a plan. Update the issue when the work ships                          |
| Notion, Obsidian   | Index notes. Save what you learned as a note                                             |
| Sentry             | An error starts a bot that opens a [debug loop](../loops/debug.md)                       |
| Vercel, Coolify    | A heartbeat watches a deploy until it's done                                             |

## What a bot may do

A bot uses only the MCP servers its file names ([ADR 0012](../adrs/0012-mcp-servers.md#bots)). Within them, it does only what its `mcp(server/tool)` rules allow, and tako refuses the rest ([ADR 0013](../adrs/0013-permission-modes.md#bots)). An integration follows the same rules.

## Open

- **Which apps first.** Google is likely first. We pick when we build integrations, from the MCP servers people use most with bots.
