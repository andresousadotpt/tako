# 0018 Bot and schedule files: a Markdown bot, a YAML schedule

**Status:** Accepted · 2026-12-18

## Context

[Bots](../product/bots/README.md) and [schedules](../product/workspace.md#schedules) are files you and your team write, global or repo, like arms and loops ([Global or repo](../product/sessions.md#global-or-repo)). Other docs already decide parts of a bot's file:

- **Body and frontmatter.** What the bot does goes in the body, the rest in frontmatter ([Bots](../product/bots/README.md#where-bots-live)).
- **Permission mode and rules.** A bot starts in Ask. Auto review and Full access need an explicit `mode:`. Rules go under `permissions` ([0013](0013-permission-modes.md#bots)).
- **MCP servers.** A bot gets only the servers its file names ([0012](0012-mcp-servers.md#bots)).
- **Sandbox and trust.** A bot writes only to its worktree. Repo bots start off. A bot that reads text from strangers can't use Auto review or Full access ([0014](0014-trust-sandbox.md)).
- **No model.** A bot's arms and loops set their own model, or use yours ([0016](0016-model-settings.md#which-one-wins)).
- **Triggers.** Manual, cron, heartbeat, or webhook. `takod` parses cron with `croner`, and checks GitHub webhook signatures ([0002](0002-process-model.md#sleep-schedules-and-webhooks)). A heartbeat on a PR polls every 60 seconds ([0009](0009-git-hosts.md#watching-a-pr)).
- **Face and reports.** Each bot picks a face, saved in its file ([Design](../../design/README.md#bot-faces)). Each bot picks where its reports go ([Settings](../product/settings.md#notifications)).

A schedule runs a script, the same steps every time, with no agent and no chat. A bot works toward a goal with an agent.

What others do:

| Product         | File                                                                                                                         |
| --------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| Claude Code     | A subagent is Markdown with YAML frontmatter, in `~/.claude/agents/` or `.claude/agents/`. The body is its prompt            |
| GitHub Copilot  | A custom agent is Markdown with YAML frontmatter, with `tools`, `model`, and `mcp-servers`. The body is its prompt           |
| Kiro Crew       | A bot owns a goal. A scheduled job runs a set task at set times. They are separate things                                    |
| tako arms/loops | Arms are YAML or Markdown files. Loops are YAML files ([Arms](../product/arms.md), [Loops](../loops/README.md#custom-loops)) |

## Decision

A bot is one Markdown file with YAML frontmatter. The body is its goal. A schedule is one YAML file. A schedule isn't a bot: for agent work at set times, give a bot a cron trigger.

### Where they live

| Thing      | Global                   | Repo                            | File                                        |
| ---------- | ------------------------ | ------------------------------- | ------------------------------------------- |
| Bots       | `~/.tako/bots/`          | `.tako/bots/`                   | `<name>.md`                                 |
| Schedules  | `~/.tako/schedules/`     | `.tako/schedules/`              | `<name>.yaml`                               |
| Bot memory | `~/.tako/memory/<name>/` | `~/.tako/memory/<repo>/<name>/` | See [Bot memory](../product/bots/memory.md) |

- **Memory stays in `~/.tako`,** even for a repo bot. tako writes to a repo only when you ask, and memory is yours, not the team's. `<repo>` is the repo's git remote, like `github.com/acme/api`.
- **Trust.** Repo bots and repo schedules run only after you trust the repo, and start off. You turn each one on ([0014](0014-trust-sandbox.md#repo-trust)).
- **`tako check`** checks every bot and schedule file, like arm and loop files.

### Bot file

`.tako/bots/pr-watcher.md`:

```markdown
---
name: pr-watcher
face: robot
trigger:
    heartbeat:
        prs: mine
loop: feature
knowledge: [library, docs/runbooks]
mcp: [sentry]
mode: ask
permissions:
    allow:
        - run(npm test *)
        - edit(src/**)
        - mcp(sentry/get_issue)
reports: notification
---

Watch my open PRs until each one is merged.

When CI fails, find out why. Fix it on a `tako/` branch and tell me what you changed. If you can't find the log, ask me where it is.
```

| Field         | What it holds                                                                                                                                                            | If you leave it out                                |
| ------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------- |
| `name`        | The bot's name, in kebab-case. Must match the file name. Can't be `local` or `folder`, which would clash with memory paths ([TDD 0003](../tdds/0003-storage.md#repo-id)) | Required                                           |
| `face`        | `robot`, `cat`, `ghost`, `frog`, `initials`, or the path of an image, relative to the bot's file                                                                         | `initials`                                         |
| `trigger`     | One of `cron`, `heartbeat`, or `webhook`. See [Triggers](#triggers)                                                                                                      | Manual: the bot starts when you chat with it       |
| `repos`       | Global bots only. Paths of the repos it works in, like `~/repos/api`. Each gets a worktree                                                                               | A repo bot works in its repo. A global bot in none |
| `loop`        | The name of a loop that the bot can run for a part of its work                                                                                                           | No loop: the bot works alone                       |
| `knowledge`   | `library` for the [knowledge library](../product/workspace.md#knowledge-library), `notes` for [your notes](../learning/notes.md), plus paths of its own files            | `[library]`                                        |
| `mcp`         | Names of servers in your global or repo MCP list                                                                                                                         | No MCP servers, except tako's own                  |
| `mode`        | A [permission mode](0013-permission-modes.md#modes): `read-only`, `ask`, `accept-edits`, `auto-review`, `full-access`                                                    | `ask`                                              |
| `permissions` | `allow`, `ask`, and `deny` rules, in the [0013 format](0013-permission-modes.md#rules)                                                                                   | Only your global and repo rules                    |
| `reports`     | Where the bot's "done" report goes: `notification` or `tako`                                                                                                             | Your setting for "A bot is done"                   |

- **Body.** The goal or task, in plain words. tako sends it to the bot at the start of each run, with its memory index.
- **Rules add up.** tako merges the bot's rules with your global and repo rules. Deny beats ask, and ask beats allow.
- **Knowledge paths** start at the repo's root in a repo bot, like `docs/runbooks`. In a global bot they start with `~/` or `/`.
- **No model field.** See [0016](0016-model-settings.md#which-one-wins).
- **A missing MCP server.** If a name isn't in any list, the bot doesn't start. Its row says which server it needs.
- **An uploaded face** goes next to the bot's file, in `faces/<name>.png`, so a repo bot's face is shared with the team.
- **Stuck reports** always follow your setting for "A bot is stuck", so you never miss a question.

### Triggers

You can always chat with a bot. `trigger` adds one way to start it on its own:

```yaml
trigger:
    cron: "0 9 * * 1"
```

```yaml
trigger:
    heartbeat:
        run: ./scripts/deploy-status.sh
        every: 5m
```

```yaml
trigger:
    webhook:
        from: github
        events: [issue_comment, check_run]
```

| Trigger     | Starts the bot when                                                                                                                                       |
| ----------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `cron`      | The cron time comes, in your time zone. A run missed during sleep runs once on wake                                                                       |
| `heartbeat` | `prs: mine`: one of your open PRs in its repos changes. `run`: the command's output changes. Checks every `every`, from `1m` to `7d`. Left out, it's `1m` |
| `webhook`   | GitHub sends one of the `events`. tako makes the secret, keeps it in the Keychain, and shows the URL                                                      |

- **One trigger per bot.** A bot that needs two is two bots.
- **Heartbeat commands** run inside the bot's sandbox.
- **Webhooks** come from GitHub only for now. They need your own tunnel ([0002](0002-process-model.md#sleep-schedules-and-webhooks)).
- **Text from strangers.** tako counts a bot as reading it when a heartbeat or a webhook starts it, or when it names any MCP server. Such a bot can't use `auto-review` or `full-access`, and `tako check` fails its file ([0014](0014-trust-sandbox.md#untrusted-text)).

### Schedule file

`.tako/schedules/stale-branches.yaml`:

```yaml
name: stale-branches
run: ts-node scripts/stale-branches.ts
cron: "0 9 * * 1"
```

| Field    | What it holds                                                | If you leave it out                                                                   |
| -------- | ------------------------------------------------------------ | ------------------------------------------------------------------------------------- |
| `name`   | The schedule's name, in kebab-case. Must match the file name | Required                                                                              |
| `run`    | The shell command                                            | Required                                                                              |
| `cron`   | When it runs, in your time zone                              | Required                                                                              |
| `folder` | Global schedules only. The folder it runs in                 | A repo schedule runs at the root of the repo you turned it on in. A global one in `~` |

- **No agent, no sandbox.** A schedule runs your own script, as you, like cron. That's why a repo schedule waits for repo trust and starts off.
- **Missed runs.** A run missed during sleep runs once on wake.
- **Overlap.** If the last run still runs, tako skips the next one and says so.
- **Failure.** A failed run notifies you, by your setting for "A schedule fails", and has [Ask an agent](../product/workspace.md#ask-an-agent).

## Options

| Option                                                 | Verdict                                                                                                                        |
| ------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------ |
| **Bot: Markdown with frontmatter. Schedule: YAML**     | **Chosen.** A goal is prose, so it fits a Markdown body. A schedule has no prose. Same shape as Claude Code and Copilot agents |
| A schedule is a bot with a cron trigger and a script   | No: two kinds of bot, one with an agent and one without. A schedule would carry fields it never uses, like `mode` and `mcp`    |
| A bot is a folder, like a skill                        | No: one file is easier to read, review, and share. Only the face image needs a second file                                     |
| A bot is a YAML file, with the goal in a `goal:` field | No: a long goal in a YAML string is hard to write and to review                                                                |
| Bot memory next to the bot's file                      | No: a repo bot's memory would go into the repo, and your team would share what the bot learned about you                       |
| Several triggers per bot                               | No: one trigger is easier to read and to report on. Two bots do the same job                                                   |
| Mark "reads text from strangers" with a field          | No: a wrong value turns off a safety rule. tako works it out from the trigger and the MCP servers                              |

## Consequences

- **Good:** you read a bot's file and know what starts it, what it may do, and what it reaches.
- **Good:** a schedule costs no tokens. Agent work at set times is a bot with a cron trigger, so there's one way to do each.
- **Cost:** a bot with any MCP server can't use Auto review or Full access, even when the server reads nothing from strangers. You add `allow` rules instead.
- **Risk:** a heartbeat command or a schedule from a repo runs code. Repo trust and "starts off" cover both. A schedule runs outside any sandbox, like your own cron jobs.

## Changes

- **2027-01-01:** @andresousadotpt decided that a bot works alone unless its file names a loop. Before, tako picked a loop from the goal. Most bot tasks are small, and a loop starts several agents. See [TDD 0030](../tdds/0030-bots.md#work-until-its-done).
- **2027-01-01:** @andresousadotpt decided that a bot gets your notes only when `knowledge` has `notes`.
- **2027-01-01:** @andresousadotpt decided that a schedule you make in tako is on from the start, also in a repo. One that comes with a repo starts off. See [TDD 0031](../tdds/0031-schedules.md#on-and-off).

## Sources

Read on 2026-12-18. The doc pages show no version, so the date is the only marker.

- Claude Code subagents, file format and fields: https://code.claude.com/docs/en/sub-agents
- GitHub Copilot custom agents, frontmatter fields: https://docs.github.com/en/copilot/reference/custom-agents-configuration
- Kiro Crew bots, bots and scheduled jobs: https://kiro.dev/docs/crew/bots/
