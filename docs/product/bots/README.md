# Bots

A bot is your AI assistant. You can delegate almost anything to it: a big goal or a small task. It works until the job is done. Use it for work you don't want to do yourself.

Examples:

- Read my emails and tell me what needs an answer.
- Rename these files to kebab-case.
- Find a note in my brain maps.
- Anything about tako itself.

## Bots or schedules

|          | Bots                         | [Schedules](../workspace.md#schedules) |
| -------- | ---------------------------- | -------------------------------------- |
| You give | A goal or a task             | A script or job                        |
| It runs  | A loop until the goal is met | The same steps every time              |
| You talk | Yes, you can chat with it    | No                                     |

## How a bot works

- **A goal or a task.** You write it in plain words. The bot loops: it works, checks if it's done, and goes again until it is.
- **Triggers.** You chat with it (manual), or a cron, a heartbeat, or a webhook starts it. A heartbeat checks something until it changes, like a PR or a deploy.
- **Knowledge.** It uses the [knowledge library](../workspace.md#knowledge-library), its own knowledge, or both.
- **Memory.** Each bot manages its own memory: small files and a short index, not one big file. See [Memory](memory.md).
- **Apps.** A bot reaches your email and other apps through MCP servers. Built-in [integrations](../integrations.md) come later.
- **Reports.** A bot tells you when it's done, in the UI or as a notification. You choose which, per bot.
- **Local only.** Bots run on your computer.
- **No learning.** Bots are for work you delegate. tako doesn't ask you to predict or explain back.

## Where bots live

Bots are files, like skills: what the bot does in the body, the rest in frontmatter. When you create one, tako asks: global or repo?

| Level   | Where             | For                        |
| ------- | ----------------- | -------------------------- |
| Global  | `~/.tako/bots/`   | Your own bots, in any repo |
| Repo    | `.tako/bots/`     | Bots for one repo          |

The UI marks global bots with "(global)", so you can tell them apart from repo bots with the same name.

## Ask, don't guess

A bot must say when it's stuck, not make things up:

- "I don't know where to search for that."
- "I can't find it. Where should I look?"
- "I need more context."

To keep this rare, give each bot enough knowledge to work alone on its goals.

## Open

- **Integrations.** Which apps get built-in [integrations](../integrations.md), beyond MCP.

## Pages

| Page                    | What's in it                               |
| ----------------------- | ------------------------------------------ |
| [Memory](memory.md)     | How a bot keeps and manages its own memory |
| [Research](research.md) | What other products do with bots           |
