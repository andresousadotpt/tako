# Bots

A bot is your AI assistant. Give it a big goal or a small task, and it works until the job is done. Use it for work you don't want to do yourself.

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

A schedule runs no agent. For agent work at set times, give a bot a cron trigger.

## How a bot works

- **A goal or a task.** You write it in plain words. The bot loops: it works, checks if it's done, and goes again until it is. It works alone. When its file names a [loop](../../loops/README.md), it can give a task to that loop.
- **Triggers.** You chat with it (manual), or a cron, a heartbeat, or a webhook starts it. A heartbeat checks something until it changes, like a PR or a deploy. A bot that reads text from other people, like issues or email, can't use Auto review or Full access. See [Triggers](../../adrs/0018-bot-files.md#triggers).
- **Knowledge.** It uses the [knowledge library](../workspace.md#knowledge-library), its own knowledge, or both. It sees your notes only when its file asks for them.
- **Model.** A bot sets no model. Its arms and loops use their own, or your default. See [ADR 0016](../../adrs/0016-model-settings.md).
- **Memory.** Each bot manages its own memory: small files and a short index, not one big file. See [Memory](memory.md).
- **Apps.** A bot reaches your email and other apps through the MCP servers its file names. See [ADR 0012](../../adrs/0012-mcp-servers.md). Built-in [integrations](../integrations.md) come later.
- **Reports.** A bot tells you when it's done, in the UI or as a notification. You choose which, per bot, with `reports`.
- **Local only.** Bots run on your computer, in a sandbox: a bot writes only to its own worktree, and can't read your keys. tako commits its changes and pushes them only to `tako/` branches, then opens draft PRs. See [ADR 0014](../../adrs/0014-trust-sandbox.md).
- **No learning gates.** tako doesn't ask you to predict or explain back.

## Make a bot

Click **+ New bot** on the **Bots** page:

1. **Write its goal.** tako takes a name from it, and you can change it.
2. **Pick what starts it:** your chat, set times, a change, or GitHub. A change is one of your pull requests, or a command that prints something new.
3. **Pick where it lives.** "Only for me" keeps it in `~/.tako/bots`. Then pick the repo it works in, if it needs one. A repo shares it with your team, in `.tako/bots`.
4. **Click Create.** The bot is on, in Ask mode: tako blocks what none of your rules allow, and its report lists it. It has no MCP servers.

With no bots yet, the page shows three ideas. Each one fills in the form.

## Run a bot

The **Bots** page in the sidebar lists your bots, with what each one does or waits for. Pick one to see its goal and what starts it. There you start, stop, or turn on a bot, and chat with it:

- **Your message** reaches a bot that works after its turn. It answers a bot that's stuck. When the bot is done, it goes on from its last run.
- **The report** says what it did, with its pull request and what tako blocked. Check what you want to allow, and click **Allow and run again**. tako adds those rules to the bot's file.
- **Show the changes,** under the report, opens the diff of that run. Open a file from it in the editor, and close the file to come back.
- **Runs** lists what it did before, the newest first. Open one to read its report or its whole chat.
- **Memory** shows what the bot knows. Keep or drop what it learned from outside, and change or undo the rest. See [Memory](memory.md#check-its-memory).

The **Settings** tab changes the bot's goal, what starts it, its permission mode, MCP servers, rules, and the rest. Each change goes into the bot's file right away, and your comments in it stay. A bot that reads text from strangers can't have Auto review or Full access.

**+ Rule** adds a rule that allows or denies something, like `run(npm test *)` or `edit(src/**)`. A rule starts with `run`, `edit`, `read`, `fetch`, or `mcp`.

Click a bot's face to pick another one, or to use your own image. **Delete** is in the **⋯** menu: it removes the bot with its runs, its worktrees, and its memory. Its branches and pull requests stay.

A terminal works too:

```sh
tako bot list
tako bot run inbox-triage
tako bot answer inbox-triage "Skip the newsletters"
tako bot stop inbox-triage
```

`tako bot run` waits for the bot and prints its report: what it did, its commit, and what tako refused. Each refused command comes with the rule that allows it. Add that rule to the bot's `permissions`, and start it again. The bot goes on when you close the terminal.

A bot that is stuck stops and shows its question. Answer it now or days later, also after a restart. A bot also stops after 30 turns or 2 hours, and goes on when you tell it to.

A bot can open a pull request when its goal asks for one. It's always a draft, from a branch with the bot's name, and its link is in the report. tako opens none when the changes may have a secret. A bot can also read a pull request with its checks and comments.

A bot that comes with a repo starts off, also after you trust the repo. You turn it on from the Bots page.

A bot whose file names a loop decides when a task needs it. The loop's arms work in the bot's folder, and the bot checks what they did. A plan goes ahead without your OK. So name a loop that has no check only you can pass, like Feature or Urgent. tako refuses the others.

A bot with a cron trigger starts at its times, also when tako's window is closed:

- **The Mac slept,** or tako wasn't running: the bot runs once when it can, however many times it missed. It knows that it's late.
- **It still works** when its next time comes: one more run waits until it ends.
- **Three bots work already:** the next one waits for its turn. `tako bot list` shows it.
- **It can't start,** like when its repo is gone: the run is in its list as failed, with the reason.

While a bot or an arm works, tako keeps the Mac from going to sleep on its own. A closed lid still sleeps.

tako keeps the last 50 runs of each bot, and every run that waits for your answer or has an open pull request. An older run goes with its worktree and what it didn't commit. Its commits stay on their branch, and its log stays in the bot's memory.

A bot with a heartbeat looks again and again, every minute if its file doesn't say otherwise. It starts when something changed:

- **Your pull requests.** New commits, a failed check, all checks done, a review, a comment, a merge, or a close. The bot works from the newest commit of that pull request. Its own pull requests don't start it.
- **A command.** tako runs it in the bot's sandbox, and starts the bot when its output is different. Keep times and other things that always change out of the output.

The first look only remembers what's there. `tako bot list` says when tako can't look, like when you aren't signed in to GitHub. It tries again on its own.

A bot with a webhook starts when GitHub sends one of its `events`, like a new issue. GitHub can't reach your Mac on its own, so you need a tunnel, like Tailscale Funnel or Cloudflare Tunnel:

1. Make the bot in tako. It shows the address on your Mac, and the secret. tako shows the secret only once. In a terminal, `tako bot webhook issue-triage` prints both.
2. Point your tunnel at the address.
3. In your GitHub repo, open **Settings › Webhooks › Add webhook**. Enter your tunnel's address with the same path, the secret, and `application/json` as the content type. Pick the same events as in the bot's file.
4. GitHub sends a test. tako says when it came, and GitHub shows a green check.

tako ignores everything that isn't signed with the secret. If the secret leaks, run `tako bot webhook issue-triage --new-secret`, and enter the new one on GitHub. To use another port than 47130, set `webhooks.port` in `settings.yaml`.

tako pauses a bot when:

- a heartbeat or a webhook started it 12 times in an hour,
- its command failed 3 times in a row,
- or your agent's settings changed while it worked, like a new MCP server.

`tako bot list` shows why. Start the bot yourself to end the pause.

## Where bots live

A bot is one Markdown file. The body is its goal. The frontmatter holds the rest: its face, trigger, loop, knowledge, MCP servers, permission mode, rules, and reports. See [ADR 0018](../../adrs/0018-bot-files.md) for the format and a full example.

```markdown
---
name: inbox-triage
face: cat
trigger:
    cron: "0 8 * * *"
mcp: [gmail]
---

Read my new emails and tell me which ones need an answer.
```

When you create one, tako asks: global or repo?

| Scope  | Where           | For                        |
| ------ | --------------- | -------------------------- |
| Global | `~/.tako/bots/` | Your own bots, in any repo |
| Repo   | `.tako/bots/`   | Bots for one repo          |

The UI marks global bots with "(global)", so you can tell them apart from repo bots with the same name. A bot's [memory](memory.md) always stays in `~/.tako`, even for a repo bot.

## Ask, don't guess

A bot must say when it's stuck, not make things up:

- "I don't know where to search for that."
- "I can't find it. Where should I look?"
- "I need more context."

To keep this rare, give each bot enough knowledge to work alone on its goals.

## Pages

| Page                    | What's in it                               |
| ----------------------- | ------------------------------------------ |
| [Memory](memory.md)     | How a bot keeps and manages its own memory |
| [Research](research.md) | What other products do with bots           |
