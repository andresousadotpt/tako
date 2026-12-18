# Research: bots in other products

Research from December 2026. Kiro Crew and Grok Bot are the closest to what tako wants.

| Product                   | Bot is                                                       | Triggers                                        | Runs                          | Worth copying                                                                   |
| ------------------------- | ------------------------------------------------------------ | ----------------------------------------------- | ----------------------------- | ------------------------------------------------------------------------------- |
| [Kiro Crew][kiro]         | Config file. Bots work toward goals and hand work to helpers | Cron, heartbeat, webhook, file and tool hooks   | Local, Docker, your own cloud | Runs over Claude Code, Codex, and others. Knowledge kept apart from memory      |
| [Grok Bot][grok]          | A named teammate with its own chat                           | Schedule in plain words, Slack, GitHub, webhook | Vendor cloud                  | Do it once, save as a skill, then automate. Each skill names its approval gates |
| [Grok Build][build]       | Trigger + prompt + model + repos (was Cursor)                | Cron, PR, push, Slack, Sentry, PagerDuty        | Cloud or your own workers     | Memory file per bot. Warns that bad input can poison it                         |
| [Claude Code][cc]         | Markdown file (subagent) or scheduled task                   | Manual, schedule, API, GitHub                   | Local or cloud                | Same file works locally and in the cloud. Pushes only to `claude/` branches     |
| [GitHub Copilot][copilot] | Markdown profile in the repo                                 | Manual, issue assigned                          | GitHub cloud                  | Repo, org, and enterprise levels. Reads `AGENTS.md`                             |
| [Devin][devin]            | Scheduled session with a playbook                            | Cron, one-off                                   | Cloud                         | Turns a good session into a skill. Weekly bot cleans up memory                  |
| [Notion][notion]          | Instructions, triggers, tools, access                        | Schedule, page changes, Slack                   | Notion cloud                  | Chat, Activity, and Settings tabs. Roll back a bot's settings                   |
| [ChatGPT][chatgpt]        | Steps you describe in chat                                   | Schedule, Slack                                 | Cloud                         | Approval before sensitive steps. Team directory of bots                         |
| [Warp Oz][warp]           | Cloud agent                                                  | Cron, CLI, API, Slack, Linear, Jira, GitHub     | Cloud                         | Filter runs by what started them                                                |

Two big differences between products:

- **Teammate or job.** Some bots are named teammates you chat with (Grok, Kiro, Devin). Others are headless jobs (Grok Build, Claude Code, Warp).
- **Where they run.** Vendor cloud only (Grok, ChatGPT), or local and self-hosted too (Kiro, Claude Code).

[kiro]: https://kiro.dev/docs/crew/bots/
[grok]: https://docs.grok.com/grok-bot/bots.md
[build]: https://docs.grok.com/build/agents-window/cloud-agent/automations.md
[cc]: https://code.claude.com/docs/en/sub-agents.md
[copilot]: https://docs.github.com/en/copilot/reference/custom-agents-configuration
[devin]: https://docs.devin.ai/product-guides/scheduled-sessions.md
[notion]: https://www.notion.com/help/custom-agent
[chatgpt]: https://openai.com/blog/introducing-workspace-agents-in-chatgpt
[warp]: https://docs.warp.dev/platform/triggers/
