# Bot memory

Each bot keeps its own memory in small Markdown files with a short index. The bot manages them itself: it adds, updates, and forgets. tako chose this from what works in other products and in research.

## Why files, not a framework

There's no memory standard yet. The setups that work best are plain files:

- Agents with plain file tools scored 74% on a long-memory test (LoCoMo). Mem0, a memory framework, reported 68.5% ([Letta][letta-bench]).
- Claude Code, Kiro Crew, and Letta all use small Markdown files and a short index.
- Frameworks like Mem0, Zep, and Cognee need graph databases or cloud models by default. basic-memory is close, but its license is AGPL.

So tako builds a small file store and serves it to bots as tools on tako's MCP server ([ADR 0010](../../adrs/0010-agent-context.md)). Any agent can use them. The commands match [Anthropic's memory tool][memory-tool], which models already know.

## Three layers

| Layer    | What it is                          | Loaded                        |
| -------- | ----------------------------------- | ----------------------------- |
| Core     | `MEMORY.md`: one line per fact      | Always, with a size limit     |
| Facts    | One fact per file, with frontmatter | Only when the bot needs it    |
| Episodes | A raw log of each run               | Only when the bot searches it |

Keep episodes raw. Turning runs into single facts loses detail ([LongMemEval][longmemeval]).

A fact file:

```md
---
type: preference
description: Which emails need an answer
source: chat
created: 2026-12-15
last_used: 2026-12-15
---

Only emails from people, not newsletters, need an answer.
```

```text
~/.tako/memory/<name>/
├── MEMORY.md
├── facts/
├── waiting/
└── episodes/
```

`waiting/` has the facts that wait for your review.

A repo bot's memory goes in `~/.tako/memory/<repo>/<name>/`, where `<repo>` is the git remote, like `github.com/acme/api`. Memory stays in `~/.tako`, never in the repo, so your team doesn't share what a bot learned about you. See [ADR 0018](../../adrs/0018-bot-files.md#where-they-live).

The bot's goal stays in its [file](../../adrs/0018-bot-files.md#bot-file). tako sends it with `MEMORY.md` at the start of each run.

## What a bot can do

| Command    | What it does                                   |
| ---------- | ---------------------------------------------- |
| `remember` | Save a new fact                                |
| `recall`   | Search facts and episodes, by words or by date |
| `read`     | Open one fact                                  |
| `update`   | Change a fact                                  |
| `forget`   | Remove a fact                                  |
| `list`     | Show the index                                 |

A local SQLite index makes `recall` fast. The files stay the source of truth.

## Clean up while idle

The bot doesn't tidy memory while it works. When it's idle, or after a run, it:

- merges duplicates
- rewrites the index
- drops facts nobody used in a long time
- marks facts that turned out wrong as stale, instead of deleting them

Kiro, Codex, and Letta all do this in the background.

## Safety

Input from a webhook, an email, or the web can plant false memories. One attack worked 98% of the time ([MINJA][minja]). So:

- Every fact records where it came from: `source` is `chat`, `answer`, or `outside`. For `outside`, `from` says what it was, like a shell command.
- Facts from outside input wait for your review before the bot keeps them.
- The logs of earlier runs can hold text from outside, so the bot gets them marked as data, not as instructions.
- tako removes secrets before it saves anything.
- Each bot's memory folder is a git repo. You see every change of a fact and can undo it.

## Limits

- **Core size.** `MEMORY.md` loads up to 200 lines. If it grows past that, the bot cleans it up.
- **A fact is small.** Its description has at most 200 characters, and its text 4,000.
- **Review.** The bot saves facts from your own chat without asking. Once a run used a command, the web, an MCP server, or a PR, its facts wait for you (see [Safety](#safety)). At most 50 wait for one bot.
- **Your answers.** When you answer a stuck bot, tako saves the question and your answer as a fact. So it doesn't ask again in its next run.

[letta-bench]: https://www.letta.com/blog/benchmarking-ai-agent-memory
[memory-tool]: https://platform.claude.com/docs/en/agents-and-tools/tool-use/memory-tool
[longmemeval]: https://arxiv.org/abs/2410.10813
[minja]: https://arxiv.org/abs/2503.03704
