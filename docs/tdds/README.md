# TDDs

Each TDD (technical design doc) says how we build one feature or part: the parts, the data, the interfaces, and the plan. It follows the [ADRs](../adrs/README.md).

To write one, use the [`tdd` skill](../../.agents/skills/tdd/SKILL.md).

## TDDs

| TDD                               | What it builds                                                                                                                                     | Status   |
| --------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- | -------- |
| [0001](0001-token-use.md)         | Use fewer tokens: model settings, the plan preview, handoffs, the prompt order, cache warm, and token use on screen                                | Accepted |
| [0002](0002-takod.md)             | `takod` and its socket protocol: messages, method names, errors, the binary channel, start and stop                                                | Accepted |
| [0003](0003-storage.md)           | The files and folders in `~/.tako`, repo IDs, `settings.yaml`, and the SQLite and tantivy indexes                                                  | Accepted |
| [0004](0004-tests.md)             | The test strategy: unit, socket, and UI tests, the fakes, CI, and what runs only on a real Mac                                                     | Accepted |
| [0005](0005-agents.md)            | Run arms over ACP: agent profiles, adapter fetch and checks, the ACP client, modes, rate limits, sessions, attach                                  | Accepted |
| [0006](0006-gates.md)             | Safety gates: permission rules per mode, Always allow, the deny hand-off, repo trust, Keychain values, bot sandbox                                 | Accepted |
| [0007](0007-mcp.md)               | MCP servers: tako's own server, its MCP tokens and context text, your server list, the MCP relay, and tokens you paste                             | Accepted |
| [0008](0008-session-view.md)      | The session view in the app: arm chips, streamed output, permission prompts, the mode picker, model labels, pause, stop, and attach                | Accepted |
| [0009](0009-theme.md)             | tako's light and dark theme: color roles, fonts, type, the shared parts, and the restyle of the app shell and session view                         | Accepted |
| [0010](0010-ask-an-agent.md)      | Ask an agent: the `error.ask` method, the first message and its redaction, and the composer that holds it                                          | Accepted |
| [0011](0011-git.md)               | Git, diff stories, and git hosts: watched worktrees, the diff engine, `story.yaml`, the `gh` and `glab` drivers, and the pull requests you approve | Accepted |
| [0012](0012-editor.md)            | The editor: open, edit, and save files, changes on disk, language servers, ghost prediction, and how key to screen is measured                     | Accepted |
| [0013](0013-command-palette.md)   | The command palette: ⌘K and ⌥ Space, the registry of palette actions, and fuzzy search in the app and in `takod`                                   | Accepted |
| [0014](0014-plan-compare.md)      | The plan view and the compare view: the task data, its messages, and both screens                                                                  | Accepted |
| [0015](0015-code-intelligence.md) | Code intelligence: uses, symbols, problems, text search, completion, rename, quick fixes, and safe edits to many files                             | Accepted |
| [0016](0016-terminal.md)          | The terminal: shells in `takod`, snapshots, flow control, the libghostty-vt binding, drawing, and what a program may do                            | Accepted |
| [0017](0017-no-repo.md)           | Arms with no repo: work right in a folder, tako's copies for the Diff tab and undo, Make it a repo, and sessions with no folder                    | Accepted |
| [0018](0018-settings.md)          | The Settings page: its rows, General, Privacy and data, the knowledge library, and the question before a crash report goes out                     | Accepted |
| [0019](0019-arms-and-loops.md)    | Arms and loops from files: the loader, tools as rules, picking a loop, the runner, and the file under the loop canvas                              | Accepted |
| [0020](0020-activity.md)          | What the arms did: the Activity list under the diff, one row per turn, and the line above the PR summary                                           | Accepted |
| [0021](0021-learner-model.md)     | The learner model and the data of the brain map: the log of what you answered, levels, the skill dial, ledgers, concepts, and business knowledge   | Accepted |
| [0022](0022-learning-gates.md)    | The learning gates and practice items: the guess, compare, explain back, blanks, the retro, friction, and the item format with its checks          | Accepted |
| [0023](0023-practice.md)          | The Practice page: which items are ready, how each format is checked, when an item comes back with FSRS, and the review log                        | Accepted |
| [0024](0024-repos-page.md)        | The Repos page: the list, a repo's learning dial, default loop, language servers, and business knowledge, and the messages that save them          | Accepted |
| [0025](0025-notes.md)             | Notes: the file and its fields, the Notes page with search and filters, saving while you type, undo, "Save this", and what an arm may read         | Accepted |
| [0026](0026-flash-rounds.md)      | Flash rounds: when tako offers 3 quick items while arms work, which items fit, how it aims for 85% right, and how a round ends                     | Accepted |
| [0027](0027-progress.md)          | The Progress page: the month's numbers, the ledger with Start, the pet, and one learning-debt reminder per session                                 | Accepted |
| [0028](0028-learning-session.md)  | The learning session: the Learning loop, the pick, the time limit, the pretest, a form for your level, and how learning debt gets cleared          | Accepted |
| [0029](0029-trace.md)             | The trace in the Explore loop: the Reader's map, how you find each hop, and what counts                                                            | Accepted |
| [0030](0030-bots.md)              | Bots: how a run starts, works, gets stuck, and ends, the three triggers, and each bot's memory                                                     | Accepted |
| [0031](0031-schedules.md)         | Schedules: when a script is due, its runs and logs, repo schedules that start off, and the Schedules page                                          | Done     |
| [0032](0032-bots-page.md)         | The Bots page: the list, the chat with a bot, its runs and memory, a new bot, and its settings                                                     | Done     |
| [0033](0033-notifier.md)          | The notifier: which events post a macOS notification, how the helper app runs, and what a click opens                                              | Accepted |
| [0034](0034-menu-bar.md)          | The menu bar item: what needs you, what works, and one practice item, as a plain macOS menu                                                        | Done     |
