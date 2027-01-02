# Settings

Settings holds your own defaults, for every repo. The ⚙ in the sidebar footer, **Settings…** in the app menu, the command palette, and ⌘, open it. A section or a row that tako can't do yet says "Soon" or doesn't show. See [TDD 0018](../tdds/0018-settings.md).

Repo settings (a repo's learning dial, default loop, language servers, and business knowledge) live on the Repos page, not here. **Use my default** on that page takes a repo's own dial or loop away, so yours applies again. A language has a row there once you chose in the editor when its server runs. See [Where files live](sessions.md#where-files-live).

## One file

Every setting is one line in `~/.tako/settings.yaml`. Change it in the UI or in the file, and the other one updates. The file is the source of truth, like every other file in `~/.tako`.

```yaml
appearance: system
default_loop: auto
learning_dial: balanced
notify:
    bot_stuck: notification
    guess_waits: in-tako
permission_mode: accept_edits
permissions:
    allow:
        - run(npm test *)
```

A new file holds only a link to the docs. A setting that isn't in the file uses tako's default, so new defaults reach you.

## Sections

The list on the left shows the sections, with a search field on top.

| Section            | What you set                                                                                                                                                         |
| ------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| General            | Appearance, fonts, syntax theme, open at login, practice in the menu bar, the shortcut to open tako, completion and hints in the editor, the `tako` command, updates |
| Agents and models  | The agents tako found, your default agent, model, and effort, permission modes and rules, token use                                                                  |
| MCP servers        | Your MCP servers, global or repo, and the ones found in your agents' own configs                                                                                     |
| Loops and learning | Your default loop, the learning dial for new repos, flash rounds, ghost prediction, retro, drills                                                                    |
| Notifications      | Where each event goes, and macOS Focus                                                                                                                               |
| Dictation          | The key you hold to talk, the language, the microphone, and the models on your Mac                                                                                   |
| Knowledge library  | Linked repos and folders, indexing, and search by meaning                                                                                                            |
| Privacy and data   | `~/.tako`, indexes, crash reports, secrets, and resetting the learner model                                                                                          |
| Tour and checklist | Start the [tour](onboarding.md) again, or open a step you skipped                                                                                                    |
| Integrations       | Soon. See [Integrations](integrations.md)                                                                                                                            |
| Sharing            | Soon. See [Sharing](../learning/motivation.md#sharing)                                                                                                               |

## General

A choice shows each value as a picture, like a small window or a few lines of code. Click one to pick it. See [Pictures](../tdds/0018-settings.md#pictures).

| Setting                  | Default        | Notes                                                                                                                                                                                                                                                                                 |
| ------------------------ | -------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Appearance               | Same as macOS  | Light, dark, or the same as macOS. Also in View › Appearance and the [first-run notice](onboarding.md#first-run).                                                                                                                                                                     |
| UI font                  | Inter          | Any font on your Mac. The row shows a sample, and the menu shows each name in its own font. See [TDD 0009](../tdds/0009-theme.md#your-own-fonts)                                                                                                                                      |
| Code font                | JetBrains Mono | For code, the editor, and the terminal. Any font on your Mac                                                                                                                                                                                                                          |
| Syntax theme             | tako           | The colors of code, one theme for light and one for dark. Pick a built-in one, or add your own file in `~/.tako/syntax-themes/`. See [TDD 0012](../tdds/0012-editor.md#syntax-themes)                                                                                                 |
| Open at login            | On             | So bots and schedules run after a restart                                                                                                                                                                                                                                             |
| Practice in the menu bar | On             | One practice item in the menu. See [Menu bar](workspace.md#menu-bar)                                                                                                                                                                                                                  |
| Open from any app        | ⌥ Space        | Opens the command palette on top of the app you're in. In `settings.yaml` it's `open_from_any_app`: a shortcut with ⌘, ⌃, or ⌥, like `alt-space`, or `off`                                                                                                                            |
| Completion               | As you type    | Names from the language server. Or only with ⌃Space, or off. In `settings.yaml` it's `completion`: `as_you_type`, `on_request`, or `off`. In a [blank](../learning/model.md#the-skill-dial), only ⌃Space opens the list. See [TDD 0015](../tdds/0015-code-intelligence.md#completion) |
| Inlay hints              | Off            | Types and parameter names in the code. Also in the editor's menu. In `settings.yaml` it's `inlay_hints`: `on` or `off`. See [TDD 0015](../tdds/0015-code-intelligence.md#inlay-hints)                                                                                                 |
| Semantic colors          | Off            | The language server colors types, constants, and functions. In `settings.yaml` it's `semantic_colors`: `on` or `off`. See [TDD 0015](../tdds/0015-code-intelligence.md#semantic-colors)                                                                                               |
| `tako` command           | -              | **Install** links it to `/usr/local/bin`, and macOS asks for your password. **Install CLI** is also in the app menu                                                                                                                                                                   |
| Update on its own        | On             | Installs when nothing runs. See [ADR 0008](../adrs/0008-release.md)                                                                                                                                                                                                                   |
| Update channel           | Stable         | Stable or Beta. Beta also gets every stable update                                                                                                                                                                                                                                    |

## Agents and models

tako runs the agents you already use, over ACP, with their own login. With Claude Code or Codex on your Mac, your first message works: tako fetches a small [adapter](../../GLOSSARY.md) once, and shows the progress in the arm. With no agent, the New session page offers three to install, and your message stays. tako never sees your tokens ([ADR 0003](../adrs/0003-agents.md)).

- **Agents found on this Mac**: each agent on your Mac that has a [profile](workspace.md#agent-profiles). Each row says if it's yours or tako's copy, and its version. ACP is the protocol tako uses to talk to agents.
    - An agent with ACP gets a model picker.
    - A signed-out agent has **Sign in**. It runs the agent's own sign-in command in the **Terminal** tab of your last session, and you sign in there. tako knows that you're signed out only after the agent says so. With no session, the row only says **Signed out**, and the next arm that needs it offers **Sign in**.
    - An agent that's too old for tako says so, with **Get tako's copy**.
    - An agent that tako installed has **Remove**. One that isn't tested with tako also has **Update**, when a newer version is out.
    - An agent without ACP runs in a terminal pane, with raw output only. It's off until you turn it on.
- **Add agent** opens the [list of agents](../../design/previews/repos-and-settings/257-add-agent.png) that tako can install ([ADR 0025](../adrs/0025-getting-agents.md)).
    - **Tested with tako**: tako knows their modes and settings.
    - **More agents**: from the ACP registry, a public list. tako hasn't tested these, and can't pass them your deny rules.
    - Each card shows who makes the agent, its license, and the size, when tako knows it. **Install** puts it in `~/.tako`, and changes nothing else on your Mac.
    - tako installs only what it can check with a checksum. For the rest, the card links to the agent's own page.
    - Offline, you see the last list, and can't install.
    - **Add your own with a file** opens `~/.tako/agents/`, for an agent that isn't in the list. It needs a [profile](workspace.md#agent-profiles).
- **Default**: one agent, model, and effort for every arm that doesn't set its own. An arm, a loop, or a session can set its own. See [ADR 0016](../adrs/0016-model-settings.md).
- **Permission mode for sessions**: Accept edits. Arms edit their own worktree without asking, and ask before commands, the network, or files outside it. Your agent settings can let a command in the agent's sandbox run without asking. The modes are Read only, Ask, Accept edits, Auto review, and Full access. A mode the agent doesn't offer is grayed out. See [ADR 0013](../adrs/0013-permission-modes.md).
- **Permission rules**: your allow, ask, and deny rules, like `run(npm test *)` or `read(.env)`. tako ships deny rules for pushes and your keys. To turn one off, list it under `permissions.drop`. **Always allow** on a prompt adds a rule here.
- **Permission mode for new bots**: Ask, with your rules. Bots run while you're away, so tako refuses what your rules don't allow, and the bot's report lists it. Each bot can set its own mode in its file. See [ADR 0013](../adrs/0013-permission-modes.md).
- **Tokens this week**: how many tokens each agent and each bot used since Monday. Agents don't report how much of your plan is left, so tako shows tokens, not a percentage.

## MCP servers

Add a server once, and every arm gets it, on any agent. tako sends the list over ACP. See [ADR 0012](../adrs/0012-mcp-servers.md).

- **Yours (global)** in `~/.tako/mcp.json`, and **the repo's** in `.agents/mcp.json`, shared with the team.
- Each row shows which agents get the server. If an agent can't take it, the row says why.
- **Add to an agent** also writes the server into that agent's own config, through its own CLI. You only need it when you use the agent outside tako. It's off for a server with a Keychain value: the agent would save the secret in plain text.
- **Sign in** shows when an agent needs you to sign in to a server. tako opens the agent's sign-in link in your browser. The agent keeps the token.
- **Add with an agent** opens a session that writes the entry for you. You approve it, like a new arm. A token you paste goes to the Keychain.
- **Found in your agents' own configs** lists servers only one agent sees, with **Copy to tako**. It warns when a name clashes with yours.
- A bot gets only the servers its file names.
- A repo's servers run only after you trust the repo. A repo file can't read Keychain values. See [ADR 0014](../adrs/0014-trust-sandbox.md).

## Loops and learning

| Setting                     | Default  | Notes                                                                                                                     |
| --------------------------- | -------- | ------------------------------------------------------------------------------------------------------------------------- |
| Your default loop           | Auto     | Used when nothing else sets a loop. See [Pick a loop](../loops/README.md#pick-a-loop)                                     |
| Learning dial for new repos | Balanced | Each repo can change it on the Repos page                                                                                 |
| Flash rounds                | On       | See [Flash rounds](../learning/practice.md#flash-rounds). In `settings.yaml` it's `flash_rounds`: `on` or `off`           |
| Ghost prediction            | On       | See [Editor](workspace.md#editor). In `settings.yaml` it's `ghost_prediction`: `on` or `off`                              |
| Retro                       | On       | One line, once per session. See [The retro](../loops/README.md#the-retro). In `settings.yaml` it's `retro`: `on` or `off` |
| No-AI drills                | Off      | Rare and optional. See [Formats](../learning/practice.md#formats). In `settings.yaml` it's `no_ai_drills`: `on` or `off`  |

With every learning setting off, tako is still a full agent workspace. Learning prompts never show while you type fast, whatever you set here. See [Respect flow](workspace.md#respect-flow).

## Notifications

Each event goes to a macOS notification, stays in tako, or is off.

| Event                            | Default      |
| -------------------------------- | ------------ |
| A bot is stuck                   | Notification |
| A bot is done                    | Notification |
| A schedule fails                 | Notification |
| Arms finish and your guess waits | In tako only |
| Practice items are ready         | In tako only |

In `settings.yaml`, `notify` holds one line per event: `bot_stuck`, `bot_done`, `schedule_fails`, `guess_waits`, and `practice_ready`. Each is `notification`, `in-tako`, or `off`. `focus` and `sound` are in there too, each `on` or `off`.

- A bot's file can change where its own reports go. See [How a bot works](bots/README.md#how-a-bot-works).
- **A failed or paused bot** counts as stuck: it waits for you.
- **While tako is in front,** you get no macOS notification. The sidebar shows what needs you.
- **An agent that asks for permission while tako is closed** always sends a notification. It has no setting, because the agent waits and nothing else can tell you.
- **A click** opens tako on the bot, the schedule, or the session. A failed schedule also has **Ask an agent** under its notification. It opens a question about that run, and sends nothing until you press **Send**.
- **Follow macOS Focus** (on): while Focus is on, notifications wait in Notification Center. When it's off, the ones that need you show anyway.
- **Sound** (off).

## Dictation

- **Hold to talk**: right ⌘. Press any other key while you hold it, and dictation stops, so ⌘ shortcuts still work.
- **Language**: Detect, or pick one of the 25 European languages Parakeet covers. Other languages come later.
- **Microphone**.
- **Model**: Parakeet by default. It downloads the first time you dictate. Download another model or add your own files, and pick the one to use. See [ADR 0007](../adrs/0007-dictation.md).

## Knowledge library

- Link repos and folders. Each one shows how many files are indexed, or how far indexing got. The list is `knowledge_library` in `settings.yaml`.
- A folder that disappears, like one on a disk you eject, says so. Search still finds what tako indexed before.
- **Unlink** a folder when you don't need it. tako drops its index, never your files.
- Search the library from here. You see each file's best line, with secrets removed. Click one to show it in Finder.
- tako leaves out hidden files, and files whose names often hold secrets, like `*.pem`.
- **Search by meaning**: off until you turn it on, one folder at a time. Then a small model runs on your Mac, and your files stay there. The first time, tako downloads it: 625 MB. Later you can use your own provider's API instead. The API sends your files to that provider, so tako warns you first. Arms always get keyword hits first. See [TDD 0018](../tdds/0018-settings.md#search-by-meaning) and [ADR 0005](../adrs/0005-storage-search.md#grep-first-embeddings-second).
- A folder that stopped shows why, and **Ask an agent**.

## Privacy and data

- **`~/.tako`**: its size, a bar of what fills it, and **Show in Finder**.
- **Indexes**: **Rebuild**. Indexes are a cache in `~/Library/Caches/tako`, so you lose nothing.
- **Disk encryption**: tako doesn't encrypt `~/.tako`. It relies on FileVault, and warns you if FileVault is off.
- **Your agents**: a drawing of what leaves your Mac. Your prompts and code go to each agent's own provider. Search by meaning joins it when it uses an API.
- **Crash reports**: Ask each time (default), Always, or Never. After a crash, tako looks for the report when it starts. It asks you first and shows what it would send, opens a GitHub issue draft at once, or does nothing. tako always saves the report in `~/.tako/crashes`. A report is a stack trace with secrets removed, not a memory dump. In `settings.yaml` it's `crash_reports`: `ask`, `always`, or `never`.
- **Remove secrets from Ask an agent**: always on. It has no switch.
- **Reset the learner model**: the brain map goes back to fog. Your practice items, business knowledge, notes, skills, arms, loops, and bots stay. tako asks before it resets, and you can't undo it. See [screen 241](../../design/previews/repos-and-settings/241-reset-the-learner-model.png).
