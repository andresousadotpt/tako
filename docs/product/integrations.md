# Integrations

> **Later.** Not part of the first version. Until then, bots and arms reach apps through MCP servers.

An integration connects tako to an app you already use, like Google or Slack. You sign in once, and tako, its arms, and its bots can use the app.

## Why not just MCP

MCP already works, so integrations must add something on top:

- **Sign in once.** No server to install or configure. You click "Connect" and log in.
- **Triggers.** An app can start a bot: a new email, a PR comment, a failed deploy.
- **Knowledge.** tako can index an app's content into the [knowledge library](workspace.md#knowledge-library).

## Ideas

| App                | What tako could do with it                                         |
| ------------------ | ------------------------------------------------------------------ |
| Gmail              | A bot reads your email and tells you what needs an answer          |
| Google Calendar    | Plan work around meetings. Show learning prompts in free gaps      |
| Google Drive, Docs | Index specs and notes into the knowledge library                   |
| GitHub, GitLab     | Issues to tasks, PR comments as bot triggers, CI status            |
| Slack              | Chat with a bot, get its reports, start it from a message          |
| Linear, Jira       | Turn an issue into a plan. Update the issue when the work ships    |
| Notion, Obsidian   | Index notes. Save what you learned as a note                       |
| Sentry             | An error starts a bot that opens a [debug loop](../loops/debug.md) |
| Vercel, Coolify    | A heartbeat watches a deploy until it's done                       |

## Open

- **Which apps first.** Google is the likely start.
- **Where tokens live.** Local only, like bots, in the macOS Keychain.
- **Access per bot.** Which bot can use which app, and what it may do without asking.
