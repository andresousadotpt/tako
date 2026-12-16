# Bot memory

Each bot keeps its own memory in small Markdown files with a short index. The bot manages them itself: it adds, updates, and forgets. This is a proposal, based on what works in other products and in research.

## Why files, not a framework

No memory standard has been adopted yet. The setups that work best are plain files:

- Agents with plain file tools scored 74% on a long-memory test (LoCoMo). Mem0, a memory framework, reported 68.5% ([Letta][letta-bench]).
- Claude Code, Kiro Crew, and Letta all use small Markdown files and a short index.
- Frameworks like Mem0, Zep, and Cognee need graph databases or cloud models by default. basic-memory is close, but its license is AGPL.

So tako builds a small file store and serves it to bots through one MCP server. Any agent can use it. The commands match [Anthropic's memory tool][memory-tool], which models already know.

## Three layers

| Layer    | What it is                                      | Loaded                        |
| -------- | ----------------------------------------------- | ----------------------------- |
| Core     | `MEMORY.md`: one line per memory, plus the goal | Always, with a size limit     |
| Facts    | One fact per file, with frontmatter             | Only when the bot needs it    |
| Episodes | A raw log of each run                           | Only when the bot searches it |

Keep episodes raw. Squeezing runs down to single facts loses detail ([LongMemEval][longmemeval]).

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
~/.tako/bots/<name>/memory/
├── MEMORY.md
├── facts/
└── episodes/
```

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

- merges duplicates,
- rewrites the index,
- drops facts nobody used in a long time,
- marks facts that turned out wrong as stale, instead of deleting them.

Kiro, Codex, and Letta all do this in the background.

## Safety

Input from a webhook, an email, or the web can plant false memories. One attack worked 98% of the time ([MINJA][minja]). So:

- Every fact records where it came from (`source`).
- Facts from outside input wait for your review before the bot keeps them.
- Each bot's memory folder is a git repo. You see every change and can roll it back.

## Limits

- **Core size.** `MEMORY.md` loads up to 200 lines. If it grows past that, the bot cleans it up.
- **Review.** You review facts that come from outside input: a webhook, an email, the web. Facts from your own chat are saved without asking. You can see and undo every change in git.

[letta-bench]: https://www.letta.com/blog/benchmarking-ai-agent-memory
[memory-tool]: https://platform.claude.com/docs/en/agents-and-tools/tool-use/memory-tool
[longmemeval]: https://arxiv.org/abs/2410.10813
[minja]: https://arxiv.org/abs/2503.03704
