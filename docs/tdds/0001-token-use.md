# 0001 Use fewer tokens

**Status:** Accepted · 2026-12-27

## Context

Every arm and bot spends tokens from your own plan or API key. [RFC 0001](../rfcs/0001-token-use.md) was accepted on 2026-12-18 with seven rules to spend fewer. This TDD plans how to build them.

It follows these ADRs:

| ADR                                      | What it decides for this build                                             |
| ---------------------------------------- | -------------------------------------------------------------------------- |
| [0002](../adrs/0002-process-model.md)    | `takod` runs arms. The app talks to it over JSON-RPC on a Unix socket      |
| [0003](../adrs/0003-agents.md)           | ACP, agent profiles and their `models`, rate-limit pauses, usage per agent |
| [0005](../adrs/0005-storage-search.md)   | Files in `~/.tako` are the source. SQLite is a cache. Grep first           |
| [0010](../adrs/0010-agent-context.md)    | The system prompt text stays the same for a whole agent session            |
| [0013](../adrs/0013-permission-modes.md) | An arm's permission rules limit its tools                                  |
| [0016](../adrs/0016-model-settings.md)   | Model settings: agent, model, effort. The first one set wins               |
| [0017](../adrs/0017-handoffs.md)         | Handoffs: a short summary, the decisions, and file paths                   |

## Goals

- Every arm runs on the model setting [ADR 0016](../adrs/0016-model-settings.md) picks, and its chip shows the model, the effort, and where they came from.
- Before arms start, you see each arm and its model, and can change both.
- In Auto, a small, low-stakes task starts one or two arms. The Skeptic and the Researcher start only when the stakes or the task call for them.
- No handoff is longer than 8,000 characters ([ADR 0017](../adrs/0017-handoffs.md)).
- In one session, arms with the same agent, model, effort, and permission rules get a byte-for-byte equal start of tako's part of the prompt.
- Each arm shows its context ("84k / 200k").
- Each arm, session, agent, and bot shows the tokens it used, when its agent reports them.
- When an agent hits a rate limit, its arms pause and say when they go on ([ADR 0003](../adrs/0003-agents.md)).

## Non-goals

- **Money.** tako shows tokens, never a price or a cost, even when the agent sends `cost`.
- **Estimates.** No token guess before a task starts.
- **Limits.** No token limit per task or per day, and no limit on how many arms run.
- **Model per repo.** Not now ([RFC 0001](../rfcs/0001-token-use.md#decisions-so-far)).
- **Model API calls.** tako never calls a model API itself, so it doesn't set prompt caching or thinking budgets ([ADR 0003](../adrs/0003-agents.md)).
- **A tokenizer.** tako counts characters, not tokens, where it needs a size. Token counts come only from the agent.

## Design

```
  arm, loop, session, settings files
              │
              ▼
  ┌────────── takod ──────────────────────────────────────┐
  │ planner ── model resolver ── prompt builder           │
  │    │                              │                   │
  │    ▼                              ▼                   │
  │ launcher (cache warm) ──► ACP client ◄── usage meter  │
  │                              │   ▲          │         │
  │                   handoffs ◄─┘   │          ▼         │
  │                              rate-limit   usage log   │
  │                                queue                  │
  └───────────────────────────────────────────────────────┘
              │ JSON-RPC (ADR 0002)
              ▼
  app: plan view, arm chips and context rings, top bar, Settings
```

### Parts

| Part           | Job                                                                                                       |
| -------------- | --------------------------------------------------------------------------------------------------------- |
| Planner        | Picks the arms a task needs from the loop, the intent, and the stakes                                     |
| Model resolver | Finds each arm's model setting and the level it came from ([ADR 0016](../adrs/0016-model-settings.md))    |
| Prompt builder | Writes tako's part of each arm's prompt in a fixed order                                                  |
| Launcher       | Starts the arms. Staggers arms that share a cache                                                         |
| Handoffs       | Reads each arm's last message, applies the limit, and passes it on ([ADR 0017](../adrs/0017-handoffs.md)) |
| Usage meter    | Reads each arm's context and tokens used, sends them to the app, and writes the usage log                 |
| Pause queue    | Pauses an agent's arms on a rate limit, and starts them again ([TDD 0005](0005-agents.md#pause-queue))    |

### Planner

1. Take the loop from [Pick a loop](../loops/README.md#pick-a-loop).
2. Read the prompt with the rules in [Read the prompt](../loops/README.md#read-the-prompt): the intent, the area, whether you know it, and the stakes. No model call.
3. In Auto, start with the Writer, then add arms only for a reason the rules found:

    | Add              | When                                                                                  |
    | ---------------- | ------------------------------------------------------------------------------------- |
    | Reader           | A new area, or two or more repos in the session                                       |
    | Splitter         | Two or more repos. Or a new area or high stakes, when the prompt names more than docs |
    | Tester, Reviewer | Always, except when the prompt names nothing but docs                                 |
    | Skeptic          | High stakes                                                                           |
    | Researcher       | The research or the learning intent                                                   |
    | Coach, Scribe    | The dose grid says anything but "Just ship". The Scribe comes with #54                |
    - An arm of your own always starts. So does an arm in a stage with its own `prompt`, because the stage gives it a job.
    - A loop you pick starts all of its arms.

4. Send the plan to the app, with each arm's model and what the rules found. You change arms, models, or the stakes, then go.
5. While arms run, check each diff against the stakes list. A match turns the task high stakes: add explain back before approval.

A change of yours goes through [`task.change_plan`](0014-plan-compare.md#interfaces).

tako doesn't measure a task's size. A small task is one where none of the rules above adds an arm.

### Model resolver

For each arm, take the first `model` set, in this order ([ADR 0016](../adrs/0016-model-settings.md#which-one-wins)):

1. the arm's file,
2. the loop stage,
3. the loop,
4. the session, except for bots,
5. your default in `~/.tako/settings.yaml`.

It returns the setting and its source, like `{agent: claude-code, name: sonnet, effort: low, from: loop}`. The chip turns `from` into "from the loop".

`takod` reads the arm, session, and your default levels today ([TDD 0005](0005-agents.md#models)). The loop and loop stage levels come with loop files.

Before the plan shows, tako grays out models that aren't in the profile's `models` list. It also grays out models the agent didn't list in its last agent session, when there was one, and offers the efforts the agent listed for each model. `takod` keeps the `model` option and each model's `thought_level` option from its agent sessions ([TDD 0005](0005-agents.md#models)). `session/options` would list them before any agent session, but it's unstable ACP, so tako doesn't call it.

### Prompt builder

tako writes its part of each arm's prompt in this order:

| Part | What                                                                                               | Changes                  |
| ---- | -------------------------------------------------------------------------------------------------- | ------------------------ |
| 1    | The [writing rule](../product/arms.md#the-writing-rule), the handoff rule, and tako's shared rules | Only with a tako release |
| 2    | The task                                                                                           | Once per task            |
| 3    | The arm's role, then the handoffs it gets                                                          | Per arm                  |

- Parts 1 and 2 hold no time, ID, path to a temp file, or anything else that changes between arms.
- Part 1 goes in the ACP `systemPrompt` append, after the text from [ADR 0010](../adrs/0010-agent-context.md). Parts 2 and 3 go in the first `session/prompt`, under one line that says where the rules are. An agent without `systemPrompt` gets all three parts there, in the same order.
- Part 1 is saved with the arm. So an arm that comes back gets the same bytes, even after a tako update.
- The Coach and the Scribe [work beside the loop](0022-learning-gates.md#the-guess) and hand nothing over. Their part 1 has no handoff rule, so they don't share a cache with the other arms.
- tako doesn't send `AGENTS.md`, because the agent reads it on its own. Sending it again would cost its tokens twice. Codex always reads it. Claude Code 2.1.277 and later reads it when the repo has no `CLAUDE.md` ([Claude Code memory][claude-memory]).
- The agent puts its own system prompt and tools in front. Arms share a cache only with the same agent, model, and tool list. `[AI INFERRED]` A different effort may also change the start of the call. The builder treats it as a different group.

### Launcher and cache warm

A cache entry exists only after the first reply starts ([Anthropic caching][caching]). So:

1. Group the arms that start together by agent, model, effort, and a hash of their permission rules.
2. In a group of two or more, start one arm. Wait for its first `session/update`, or 2 seconds at most `[AI INFERRED]`.
3. Then start the rest of the group.

The launcher staggers only while you predict, when the result is hidden anyway. With no Predict stage, every arm starts at once.

### Handoffs

1. When an arm's turn ends, read its last agent message.
2. Find the Summary, Decisions, and Files headings. With none, the whole message is the summary.
3. Over 8,000 characters: save the whole message to `.tako/handoffs/{arm}-{n}.md`, cut the summary until it fits, and add the path under Files. Never cut Decisions. In a [plain folder](0017-no-repo.md), the file goes in the arm's temp folder.
4. Put the handoff in part 3 of the next arms' prompts.

`takod` writes `.tako/handoffs/.gitignore` with `*` before the first arm starts in a worktree, so handoff files never reach a commit ([TDD 0011](0011-git.md#the-diff-story)).

### Usage meter

The usage meter reads two things from ACP (schema crate 1.25.0):

| ACP part                               | Stable                              | What tako reads                                                        |
| -------------------------------------- | ----------------------------------- | ---------------------------------------------------------------------- |
| `usage_update`                         | Yes                                 | `used` (tokens in context) and `size` (the context window). Not `cost` |
| `usage` on the `session/prompt` result | No: `unstable_end_turn_token_usage` | `totalTokens`: the tokens of one turn                                  |

tako turns on that one unstable feature for the token totals ([ADR 0003](../adrs/0003-agents.md#consequences)).

| Shows                             | Where                        | Comes from                                            |
| --------------------------------- | ---------------------------- | ----------------------------------------------------- |
| Arm context, "84k / 200k"         | The arm chip                 | The last `used` and `size` of the arm's agent session |
| "Used in this task"               | The arm chip's hover card    | The sum of `totalTokens` over the arm's turns         |
| Session total, "412k tokens used" | The top bar                  | The sum over the session's arms                       |
| Tokens per agent and per bot      | Settings › Agents and models | The usage totals for this week                        |

- **Per turn, so tako adds them up.** Checked on 2026-12-19 ([ADR 0003](../adrs/0003-agents.md#spike-results)): both shipped adapters put `usage` with `totalTokens` for one turn on the `session/prompt` result. Neither sends `cumulativeUsage`, which is in the draft schema only ([ACP schema][acp-schema]).
- **No per-turn `usage`:** an agent that doesn't send it shows the context only. The hover card shows "Context 84k / 200k" and no "Used in this task". The session total and the totals in Settings leave that agent's turns out.
- **A turn that fails** returns an error, not a result, so it adds no tokens.
- **Side agents.** A [ghost prediction](0012-editor.md), the check of a pull request's summary, the check of your words in [Practice](0023-practice.md), and the [cleanup of a bot's memory](0030-bots.md#cleanup) run beside the arms. Their tokens count for the agent, in Settings. They don't count for an arm or for the session total, because no chip shows them. The log names them `ghost_prediction`, `summary_check`, `practice_words`, and `memory_cleanup`.
- **A new agent session** starts with an empty context, so the ring goes until the agent reports again. The arm's tokens stay.
- **`usage_update` stops at `takod`.** The app gets `arm.usage` instead, so `cost` never leaves `takod`, and the arm's history doesn't hold it.

### Pause queue

When a turn ends with a rate-limit error, `takod` marks every arm of that agent as paused. It starts them again at the reset time, or tries again with backoff when the agent gives none.

Both shipped adapters report rate limits the same way, by their source ([ADR 0003](../adrs/0003-agents.md#spike-results)):

| Error    | When                                                 | Reset time                                         |
| -------- | ---------------------------------------------------- | -------------------------------------------------- |
| `-32003` | The plan or a spend limit is used up                 | `data.resetsAt`, RFC 3339, when the agent knows it |
| `-32603` | Too many requests at once, with the plan not used up | None: back off                                     |

- `-32003` is ACP's Quota exceeded, from the unstable `quota` feature. `data` also names the `poolId` and `meterId`. tako doesn't turn the feature on: it reads the error's `code` and `data` as raw JSON ([TDD 0005](0005-agents.md#pause-queue)).
- Claude's adapter adds `errorKind: "rate_limit"` to `data` in both cases. Codex's adapter sends only Codex's message, so its `-32603` looks like any other failure.
- Before the error, both send `quota/status_update` with the pool's `resetsAt`. tako doesn't use it: it's unstable ACP.

### Data

| What           | Where                                                                               | Format                                                      | Kind   |
| -------------- | ----------------------------------------------------------------------------------- | ----------------------------------------------------------- | ------ |
| Model settings | Arm, loop, and session files, and `settings.yaml`                                   | `model:` block ([ADR 0016](../adrs/0016-model-settings.md)) | Source |
| Usage log      | `~/.tako/usage/YYYY-MM.jsonl`, append only                                          | One line per turn                                           | Source |
| Usage totals   | `usage.db`, SQLite in the cache folder                                              | Built from the log: tokens per session, agent, and bot      | Cache  |
| Handoff files  | `.tako/handoffs/` in the arm's worktree, or the arm's temp folder in a plain folder | Markdown                                                    | Source |
| Plans          | `~/.tako/sessions/<session>/task-<n>.yaml`                                          | One file per task ([TDD 0014](0014-plan-compare.md#data))   | Source |

A usage log line holds no prompt text:

```json
{
    "at": "2026-12-18T14:02:11Z",
    "session": "api-2",
    "arm": "reader-1",
    "agent": "claude-code",
    "model": "sonnet",
    "effort": "low",
    "bot": null,
    "tokens": 31200,
    "used": 84210,
    "size": 200000
}
```

`tokens` is the turn's `totalTokens`, or `null` when the agent sent no `usage`. `used` and `size` are the context when the turn ended.

`takod` reads only the new bytes of the log into `usage.db`. It builds the file again when it's missing or broken, or when the log got shorter.

### Interfaces

`takod` adds these JSON-RPC methods and notifications ([ADR 0002](../adrs/0002-process-model.md)):

| Name            | Kind         | What                                                                                                                                                                                                     |
| --------------- | ------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `task.plan`     | Request      | Reads the prompt, and returns the task with its plan: the loop, and each arm with its model setting and source ([TDD 0014](0014-plan-compare.md#data))                                                   |
| `task.start`    | Request      | Starts the plan you saw. Changes to arms and models go through `task.change_plan` ([TDD 0014](0014-plan-compare.md#interfaces))                                                                          |
| `arm.usage`     | Notification | `arm`, and its `usage`: `context` with `used` and `size`, and `tokens` so far. Each is `null` when the agent doesn't report it. At most 4 times a second. `session.get` has the same `usage` on each arm |
| `usage_log.sum` | Request      | `since`: a time in RFC 3339, because your week starts at your own midnight. Returns `agents` and `bots`, each with its `name` and its `tokens` since then                                                |
| `arm.paused`    | Notification | An arm paused for a rate limit, with the time it goes on                                                                                                                                                 |

### UI

[Screen 235](../../design/previews/build-your-own/235-token-use.png) shows the ring, the card, the session total, and the tokens in Settings.

- **Plan view:** each arm with "Sonnet 5.5 · low · from the loop". Click to change.
- **Arm chip:** a small ring fills as the context fills. At 80% it turns amber. Hover shows "Context 84k / 200k" and "Used in this task 31k tokens".
- **Top bar:** the session total, "412k tokens used". It shows once a turn has reported its tokens. It hides before the title is cut, and in a window under 1,180 px.
- **Settings › Agents and models:** a bar per agent and per bot, with the tokens used since Monday, from `usage_log.sum`.
- **Paused arm:** "Paused: Claude Code limit. Resumes at 14:00".

### Errors

| What fails                               | What you see                                                            |
| ---------------------------------------- | ----------------------------------------------------------------------- |
| The agent doesn't offer the arm's model  | The arm fails. Its chip shows the error with the model's name           |
| The model doesn't offer the arm's effort | The arm runs on the agent's default effort. The chip says so            |
| The agent lists no `model` option        | "Model set by the agent" on the chip                                    |
| No `usage_update` from the agent         | No ring. The hover card says "This agent doesn't report its token use." |
| No per-turn `usage` from the agent       | The hover card shows the context only. Totals leave it out              |
| A handoff has no Decisions               | "No decisions" on the chip, so you can check the handoff                |
| A rate limit                             | The arm pauses and shows when it goes on                                |

## Options

| Option                                    | Verdict                                                                                                      |
| ----------------------------------------- | ------------------------------------------------------------------------------------------------------------ |
| **Usage log as JSONL in `~/.tako`**       | **Chosen.** Files are the source ([ADR 0005](../adrs/0005-storage-search.md)). Weekly totals rebuild from it |
| Usage only in SQLite                      | No: SQLite is a cache in tako. Delete it, and your history is gone                                           |
| **Cache warm: wait for the first update** | **Chosen.** Starts the rest as soon as the cache can exist                                                   |
| Cache warm: a fixed delay                 | No: too short misses the cache, too long wastes your time                                                    |
| **Count handoff size in characters**      | **Chosen.** Works for every agent, with no tokenizer to ship                                                 |
| A tokenizer per model                     | No: tako would ship and update a tokenizer for each vendor                                                   |
| **Planner: fixed rules in `takod`**       | **Chosen.** Instant, free, the same answer every time. You fix a wrong guess in the plan                     |
| Planner: ask the agent to sort the prompt | No: costs tokens, and you wait for a reply before arms start                                                 |
| Planner: you pick every time              | No: a question before every task. Auto exists so you don't have to                                           |

## Checks

- **Speed:** `arm.usage` is sent at most 4 times a second per arm, so the rings never cost a frame. The ring draws in the chip's own layer. The model resolver reads files `takod` already holds in memory. Nothing here touches the [speed budget](../adrs/README.md#speed-budget) paths.
- **Security and privacy:** the usage log holds counts, names, and times, never prompt text or file content. Handoff files stay in the worktree and never reach git. Nothing new leaves your Mac.
- **Tests:**
    - Model resolver: a table test for every level and every mix of levels.
    - Planner: a table test of prompts, areas, and stakes, and the arms each one gets.
    - Prompt builder: for each shipped agent profile, two arms with the same group key get the same bytes in parts 1 and 2.
    - Cache: run two arms on each shipped profile and check the second arm's cache reads, where the agent reports them.
    - Handoffs: messages under, at, and over the limit. Decisions never cut. Handoff files never show in `git status`.
    - Usage: a fake agent that sends `usage_update`, and one that sends none. One that ends turns with `usage`, and one that ends them without it. The totals add up per arm, session, agent, and bot.
    - Rate limits: a fake agent that returns a rate-limit error, with and without a reset time.

## Plan

Each step ships on its own and leaves tako working.

1. **Model settings.** Parse the `model` block in arm, loop, and settings files. Resolve it, set it with `session/set_config_option` after `session/new` and before the first prompt, and show it on the chip.
2. **Plan view.** `task.plan` and `task.start`. Show each arm and its model before it starts, and let you change them.
3. **Usage meter.** Turn on `unstable_end_turn_token_usage`. Read `usage_update` and the per-turn `usage`, write the usage log, and show the ring and the totals. Built (#50).
4. **Pause queue.** Pause and start again an agent's arms.
5. **Handoffs.** Ask for the handoff shape in every arm's prompt. Apply the limit and write handoff files. Built (#49).
6. **Prompt order.** Move tako's prompt parts into the fixed order. Add the byte test per shipped profile. Built (#48).
7. **Cache warm.** Stagger arms that share a group, only while you predict. Done.
8. **Arms the task needs.** The planner rules for Auto. Built (#47).
9. **Short tool output.** tako's own MCP server returns at most 8,000 characters, the same limit as a handoff. A longer result is cut, and the cut says how many results were left out and how to get the next page. Built (#48).

## Open

- **Rate limits, live.** The spike got the error shapes from the adapters' source, not from a real limit ([ADR 0003](../adrs/0003-agents.md#spike-results)). Step 4 of the plan checks them on the first real limit. Until then, a fake agent tests both errors.

What @andresousadotpt decided on 2026-12-27:

- **In Auto, the Tester and the Reviewer stay out** only when the prompt names nothing but docs.
- **Token use looks like [screen 235](../../design/previews/build-your-own/235-token-use.png).** Until #13 builds the rest, Settings › Agents and models shows only the tokens.

## Sources

Read on 2026-12-18.

- RFC 0001, Use fewer tokens: [0001-token-use.md](../rfcs/0001-token-use.md)
- ACP schema v1.39.0 and the unstable schema, `usage_update` and `cumulativeUsage`: https://github.com/agentclientprotocol/agent-client-protocol/releases/tag/schema-v1.39.0
- ACP session config options: https://agentclientprotocol.com/protocol/session-config-options
- `agent-client-protocol-schema` 1.25.0, read 2026-12-19: `UsageUpdate`, and the unstable `PromptResponse.usage`, `session/options`, and quota types: https://docs.rs/agent-client-protocol-schema/1.25.0
- `agent-client-protocol-schema` 1.25.0 features, read 2026-12-19: `unstable_end_turn_token_usage`: https://docs.rs/crate/agent-client-protocol-schema/1.25.0/features
- ACP token usage RFD (draft): https://agentclientprotocol.com/rfds/end-turn-token-usage
- claude-agent-acp v0.118.1 and codex-acp v2.16.1, run and read on 2026-12-19: [ADR 0003 spike results](../adrs/0003-agents.md#spike-results)
- Anthropic prompt caching: https://platform.claude.com/docs/en/build-with-claude/prompt-caching
- Code execution with MCP, short tool output: https://www.anthropic.com/engineering/code-execution-with-mcp
- Zed compacts at 90% of the context: https://zed.dev/docs/ai/agent-panel
- Claude Code memory, `AGENTS.md`, read on 2026-12-27: https://code.claude.com/docs/en/memory.md
- Context window UI in other tools: [Design research](../../design/research.md#tokens-and-the-context-window)

[claude-memory]: https://code.claude.com/docs/en/memory.md
[caching]: https://platform.claude.com/docs/en/build-with-claude/prompt-caching
[acp-schema]: https://github.com/agentclientprotocol/agent-client-protocol/releases/tag/schema-v1.39.0
