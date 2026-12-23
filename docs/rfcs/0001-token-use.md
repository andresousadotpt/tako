# 0001 Use fewer tokens

**Status:** Accepted · 2026-12-18

## Summary

Every arm and bot spends tokens from your own plan or API key. tako should spend as few as it can without hurting results. To do that, it runs only the arms a task needs, lets you pick the model for each arm, loop, and session, keeps handoffs short, and shows the tokens each task used.

## Problem

tako runs several agents at once, and that costs a lot of tokens.

- **Parallel agents cost more.** In Anthropic's research system, agents used about 4× the tokens of a chat, and multi-agent systems about 15× ([Anthropic][multi-agent]). Claude Code's agent teams use about 7× a normal session ([Claude Code costs][cc-costs]).
- **The user pays.** Arms and bots draw from each agent's own plan or API key ([ADR 0003](../adrs/0003-agents.md#consequences)). If one tako task uses a day's plan, people stop using tako.
- **More context isn't better.** All 18 models Chroma tested got worse as the input grew, even on simple tasks ([Chroma][context-rot]). Extra tokens cost money and hurt results.
- **The learning layer adds its own cost.** The Coach and the Scribe are arms too. Learning should cost little in tokens as well as in time.
- **tako doesn't own the API calls.** The agent makes them through ACP ([ADR 0003](../adrs/0003-agents.md)). tako can't set prompt caching or thinking budgets directly. It controls only:
    - which arms run,
    - which model each arm uses,
    - what goes into each arm's prompt,
    - which tools each arm may call, through its [permission rules](../adrs/0013-permission-modes.md).

Example: you ask tako to fix a typo in a README. Auto picks the feature loop. The Splitter, Reader, Writer, Reviewer, Coach, and Scribe all start on your strongest model. The fix needed one arm.

## Proposal

Seven rules. tako follows them by default, and you can see and change each one.

### 1. Only the arms the task needs

Auto already starts only the arms a task needs ([Pick a loop](../loops/README.md#pick-a-loop)). Make it a hard rule:

- A small, low-stakes task gets one or two arms.
- The Skeptic and the Researcher start only when the stakes or the task call for them.
- Before arms start, tako shows the arms and the model each one uses. You can change both.

### 2. You pick the model, with one default

Arms that read, sort, or write short text don't need the strongest model. The price gap is large: Sonnet 5.5 costs half of Opus 5.5, and Haiku 5.5 costs 1/20 of Sonnet 5.5 ([Anthropic pricing][pricing]). OpenAI's prices show similar steps ([OpenAI pricing][openai-pricing]).

So the model is a setting. A model setting has three parts: the agent, the model, and the effort.

```yaml
model:
    agent: claude-code
    name: sonnet
    effort: low
```

- **One default.** In [Settings](../product/settings.md#agents-and-models), you pick the agent, the model, and the effort. Every arm and session that doesn't set its own uses it.
- **Overrides.** An arm, a loop, a loop stage, or a session can set its own model and effort.
- **The first one set wins:**
    1. **Arm**: in the arm's file.
    2. **Loop**: for every arm in the loop.
    3. **Session**: for every arm in the session.
    4. **You**: your default.
- **You see what runs.** Each arm shows its model and where the choice came from, like "Sonnet 5.5 · low · from the loop".
- tako's code never names a model. The agent profile lists the models the agent offers.
- Anthropic's docs suggest `low` effort for subagents ([Effort][effort]). The default arm files set no model, so they use yours until you change them.

### 3. Short handoffs

An arm hands the next arm a short summary, not its whole transcript:

- A summary has a fixed size limit. Anthropic's subagents return 1,000 to 2,000 tokens ([Context engineering][context-eng]).
- Large output goes to a file in the worktree, like a plan or a test log. The next arm gets the path and reads it only when it needs it.
- Cognition warns that summaries can drop decisions ([Cognition][cognition]). So the summary always lists the decisions the arm made.

### 4. The same prompt start for every arm

Model providers cache the start of a prompt. A cached read costs 10% or less of the normal input price at Anthropic, OpenAI, and Google ([Anthropic caching][caching], [OpenAI caching][openai-caching], [Gemini caching][gemini-caching]). The cache works only when the start is byte-for-byte the same.

tako writes the parts of each arm's prompt that it controls in one fixed order:

1. The writing rule and tako's shared rules, the same for every arm.
2. The repo context the task shares, like `AGENTS.md` and the task.
3. The arm's role, last.

tako never puts a time, a random ID, or anything else that changes into the first two parts. The cache is shared only between arms with the same agent, model, and tools: tool definitions sit at the start of each API call, so a different list means a different start. `[AI INFERRED]` Whether the agent keeps this order in its own API call depends on the agent. Test it per shipped profile.

**Warm the cache first.** A cache entry exists only after the first reply starts ([Anthropic caching][caching]). So when two or more arms share an agent, a model, and tools, tako starts one of them, then the rest a second or two later. It does this only when you won't notice: while you predict, the result is hidden anyway. With no prediction, all arms start at once.

### 5. Few tools

Tool definitions are part of every prompt. Five MCP servers with 58 tools took about 55,000 tokens ([Advanced tool use][tool-use]).

- An arm may call only the tools its rules allow. The Reader doesn't need a write tool. Over ACP, tako can't remove an agent's built-in tools or the agent's own MCP servers. So tako limits tools through the arm's [permission rules](../adrs/0013-permission-modes.md), and refuses the calls they deny. Arms with the same rules keep the same tool list, so they share the cache (rule 4).
- tako's own MCP server, with tools like [bot memory](../product/bots/memory.md#what-a-bot-can-do), keeps its tool list short.
- Prefer a CLI over an MCP server when both exist. Claude Code's docs say CLI tools cost less ([Claude Code costs][cc-costs]). tako already does this for git hosts ([ADR 0009](../adrs/0009-git-hosts.md)).

### 6. Load context when it's needed

- Arms search first and read files when they need them. They never load the whole repo. Search is keyword-first ([ADR 0005](../adrs/0005-storage-search.md#grep-first-embeddings-second)).
- Bot memory already loads only its index, up to 200 lines ([Bot memory](../product/bots/memory.md#limits)).
- Large tool output is cut, with a note on how to get the rest. Anthropic's example showed the model 5 rows of a table, not 10,000 ([Code execution with MCP][code-mcp]).

### 7. Show tokens and the context window

- tako shows how many tokens each arm, task, and session used.
- It shows the context window size and how much is in use, like "84k / 200k".
- No money, no estimate before a task, and no limit.
- No "% of plan". No agent reports its plan limits over ACP, so tako shows tokens only, per agent, per bot, and per session.
- The context comes from ACP's `usage_update`. It reports tokens in context and the context size ([ACP schema][acp-schema]). Tokens used come from the per-turn `usage` on the `session/prompt` result ([TDD 0001](../tdds/0001-token-use.md#usage-meter)).
- Bots already show their usage ([Settings](../product/settings.md#agents-and-models)).
- **Each arm** has a small ring on its chip that fills as its context fills. Hover shows the numbers: "Context 84k / 200k" and "Used in this task". Each arm has its own context, so each gets its own ring.
- **The session** shows its total in the top bar: "412k tokens used".
- At 80% full, the ring turns amber. The agent compacts its context on its own.
- **Rate limits.** When an agent hits a rate limit (HTTP 429) or a plan limit, `takod` pauses that agent's arms and queues them. Each paused arm shows when it goes on, like "Paused: Claude Code limit. Resumes at 14:00" ([ADR 0003](../adrs/0003-agents.md)).
- Cursor, Cline, Codex, and Zed show context in similar places. See [Design research](../../design/research.md).

## Options

| Option                               | Gives                                            | Costs                                                          | Verdict                                                      |
| ------------------------------------ | ------------------------------------------------ | -------------------------------------------------------------- | ------------------------------------------------------------ |
| **The seven rules**                  | Lower cost by default, and you see where it goes | Model settings, a fixed prompt order, a usage view             | **Proposed**                                                 |
| Call model APIs from tako            | Full control of caching, effort, and budgets     | tako must call each vendor's API itself, not through the agent | No: goes against [ADR 0003](../adrs/0003-agents.md)          |
| Token limits per task or day         | Cost can never run away                          | Work stops halfway, often at the worst time                    | No: tako shows use, and you decide                           |
| One agent per task, no parallel arms | The fewest tokens                                | Gives up tako's main promise: ship more with parallel arms     | No: keep parallel arms, start fewer of them                  |
| Do nothing: leave it to each agent   | No work                                          | Every arm runs on one model with a full transcript             | No: tako decides which arms run, so it owns most of the cost |

## Drawbacks

- **Cheap models make mistakes.** A Reader on a small model can miss a file, and the Writer then works from a bad map.
- **Summaries lose detail.** A short handoff can drop something the next arm needs. The path to the full output limits the harm.
- **Token counts vary by agent.** Per-turn token counts in ACP are still a draft ([ACP token usage RFD][acp-rfd]). Until they're stable, some agents may show only the context window.
- **Caching is a guess.** tako controls only its part of the prompt. The agent adds its own system prompt and tools in front.

## Decisions so far

From @andresousadotpt's review on 2026-12-18:

- **Models.** No tiers. One default (agent, model, effort), and overrides per arm, loop, and session.
- **Loops.** A loop can set a model for all its arms, or per stage.
- **Cost.** Show tokens used and the context window. No money, and no estimate before a task.
- **Limits.** No token limits and no limit on how many arms run. When an agent hits a rate limit, tako pauses and queues its arms.
- **Warm the cache.** Yes, only when you won't notice the delay.
- **Model per repo.** Not now. Nobody has asked for it. Add it if someone does.
- **Small-model warning.** None. @andresousadotpt decided this on 2026-12-19: with no tiers, tako can't tell which model is small.

## Outcome

Accepted by @andresousadotpt on 2026-12-18. The decisions are in these docs:

- [ADR 0003](../adrs/0003-agents.md): the `models` list in agent profiles, rate-limit pauses, and tokens per agent.
- [ADR 0010](../adrs/0010-agent-context.md): the system prompt text stays the same for a whole agent session.
- [ADR 0013](../adrs/0013-permission-modes.md): an arm's permission rules limit its tools.
- [ADR 0016](../adrs/0016-model-settings.md): model settings, and which one wins. Accepted.
- [ADR 0017](../adrs/0017-handoffs.md): handoffs. Accepted.
- [TDD 0001](../tdds/0001-token-use.md): the plan to build it. Draft.

## Sources

Read on 2026-12-18.

- Multi-agent token use: https://www.anthropic.com/engineering/multi-agent-research-system
- Claude Code costs and agent teams: https://code.claude.com/docs/en/costs
- Context rot: https://www.trychroma.com/research/context-rot
- Context engineering: https://www.anthropic.com/engineering/effective-context-engineering-for-ai-agents
- Don't build multi-agents: https://cognition.com/blog/dont-build-multi-agents
- Anthropic pricing: https://platform.claude.com/docs/en/about-claude/pricing
- OpenAI pricing: https://developers.openai.com/api/docs/pricing
- Anthropic prompt caching: https://platform.claude.com/docs/en/build-with-claude/prompt-caching
- OpenAI prompt caching: https://developers.openai.com/api/docs/guides/prompt-caching
- Gemini caching: https://aistudio.google.com/docs/caching
- Effort: https://platform.claude.com/docs/en/build-with-claude/effort
- Advanced tool use: https://www.anthropic.com/engineering/advanced-tool-use
- Code execution with MCP: https://www.anthropic.com/engineering/code-execution-with-mcp
- ACP schema, `usage_update`: https://agentclientprotocol.com/protocol/schema
- ACP token usage RFD (draft): https://agentclientprotocol.com/rfds/end-turn-token-usage
- Claude Code subagent models: https://code.claude.com/docs/en/sub-agents
- Aider repo map, 1k tokens by default: https://aider.chat/docs/repomap.html
- Zed compacts at 90% of the context: https://zed.dev/docs/ai/agent-panel

[multi-agent]: https://www.anthropic.com/engineering/multi-agent-research-system
[cc-costs]: https://code.claude.com/docs/en/costs
[context-rot]: https://www.trychroma.com/research/context-rot
[context-eng]: https://www.anthropic.com/engineering/effective-context-engineering-for-ai-agents
[cognition]: https://cognition.com/blog/dont-build-multi-agents
[pricing]: https://platform.claude.com/docs/en/about-claude/pricing
[openai-pricing]: https://developers.openai.com/api/docs/pricing
[caching]: https://platform.claude.com/docs/en/build-with-claude/prompt-caching
[openai-caching]: https://developers.openai.com/api/docs/guides/prompt-caching
[gemini-caching]: https://aistudio.google.com/docs/caching
[effort]: https://platform.claude.com/docs/en/build-with-claude/effort
[tool-use]: https://www.anthropic.com/engineering/advanced-tool-use
[code-mcp]: https://www.anthropic.com/engineering/code-execution-with-mcp
[acp-schema]: https://agentclientprotocol.com/protocol/schema
[acp-rfd]: https://agentclientprotocol.com/rfds/end-turn-token-usage
