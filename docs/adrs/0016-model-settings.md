# 0016 Model settings: one default, and the first one set wins

**Status:** Accepted · 2026-12-18 · Changed 2026-12-19: no small-model warning

## Context

Every arm spends tokens from your own plan or API key ([ADR 0003](0003-agents.md#consequences)). Arms that read, sort, or write short text don't need the strongest model. [RFC 0001](../rfcs/0001-token-use.md) was accepted on 2026-12-18 with these decisions:

- No model tiers. One default, plus overrides per arm, loop, and session.
- A loop can set a model for all its arms, or per stage.
- No model per repo for now.
- tako's code never names a model.

ADR 0003 already holds the `models` field of an [agent profile](0003-agents.md#agent-profiles): the models you can pick for an agent. No ADR says how you write a model choice, where you write it, or which one wins. That format sits in arm, loop, bot, and settings files that you and your team write, so it's hard to change later.

What limits the choice:

- **ACP sets the model and the effort as config options.** ACP schema v1.39.0 has the categories `model` and `thought_level`. A client sets them with `session/set_config_option`, or sends them in `configOptions` on `session/new`. The agent ignores a value it doesn't offer, without an error. `session/options` lists the options before a session starts. In schema crate 1.25.0, which tako pins, `configOptions` on `session/new` and `session/options` are unstable, so tako doesn't use them ([0003](0003-agents.md#consequences)).
- **Effort names differ per agent and per model.** `claude-agent-acp` v0.118.1 lists Claude Code's levels, from `low` to `max`, and only for models that support effort. `codex-acp` v2.16.1 lists the reasoning efforts Codex reports for each model.
- **Others use the same pattern.** Claude Code subagents take a `model` and an `effort` field, and use the first source that sets one: the call, the subagent file, an environment variable, then the main conversation.

## Decision

A **model setting** has three parts: the agent, the model, and the effort. You set one default. An arm, a loop, a loop stage, or a session can set its own. tako uses the first one set.

```yaml
model:
    agent: claude-code
    name: sonnet
    effort: low
```

| Field    | What it holds                                                                        | If you leave it out            |
| -------- | ------------------------------------------------------------------------------------ | ------------------------------ |
| `agent`  | The `name` of an [agent profile](0003-agents.md#agent-profiles)                      | Your default agent             |
| `name`   | One of the models you can pick for that agent                                        | The agent's own default model  |
| `effort` | An effort level the agent lists for that model, in the agent's own words, like `low` | The agent's own default effort |

### Where you set it

| Level   | Where                                                                              |
| ------- | ---------------------------------------------------------------------------------- |
| Arm     | `model` in the arm's file                                                          |
| Loop    | `model` in a loop stage, or `model` at the top of the loop file. Never for one arm |
| Session | The model you pick when you start the session                                      |
| You     | `model` in `~/.tako/settings.yaml`, from Settings › Agents and models              |

### Which one wins

For each arm, tako uses the first level that sets `model`:

1. **Arm**: the arm's file. An arm that sets a model runs on it in every loop.
2. **Loop**: the stage, then the whole loop.
3. **Session**.
4. **You**: your default.

- **One whole setting.** tako takes the model and the effort from the same level, because effort levels depend on the model. A field you leave out falls back as the table above says, never to another level.
- **Bots set no model.** A bot's arms use the same order, without the session level.
- **Default arms set no model.** They use yours until you change them.
- **You see what runs.** Each arm shows its model, its effort, and the level it came from, like "Sonnet 5.5 · low · from the loop". Before arms start, you can change it.

### How tako applies it

- tako sets the model and the effort with `session/set_config_option`, after `session/new` and before the first prompt, so the arm runs on the right model from its first turn. An agent with only [ACP's older model list](0019-shipped-agents.md#models) gets `session/set_model` instead.
- tako reads the values back from the agent's answer. The agent ignores values it doesn't offer, so tako never assumes they took.
- **Only real models.** tako shows the models in the profile's `models` list that the agent also lists in its `model` option. When the profile has no list, tako shows all the models the agent lists. Before an agent's first agent session, tako knows only the profile's list. A model the agent doesn't offer is grayed out, with the reason. tako never swaps it for another model.
- **A model the agent doesn't offer:** the arm fails. Its chip shows the error with the model's name. tako doesn't pick another model.
- **Only real efforts.** tako shows the efforts the agent listed for a model in an earlier agent session. Before tako runs on a model, it shows the efforts in the profile's [`efforts`](0003-agents.md#efforts) list, if it has one. What the agent lists wins over the profile.
- **An effort the model doesn't offer:** the arm runs with the agent's default effort, and its chip says so.

## Options

| Option                                                         | Verdict                                                                                                                   |
| -------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------- |
| **One default, overrides per arm, loop, and session**          | **Chosen.** One place to start, and every override is visible. Matches how Claude Code subagents pick a model             |
| Tiers like "small", "medium", "large", mapped per agent        | No: @andresousadotpt decided against tiers. A tier hides which model runs, and the map goes out of date with each release |
| One model for everything                                       | No: every arm pays for the strongest model, even the ones that only read or sort                                          |
| A model per repo                                               | Not now. Nobody has asked for it. Add it as a new level if someone does                                                   |
| Mix fields across levels (model from one, effort from another) | No: effort levels depend on the model. A mixed setting can name an effort the model doesn't have                          |
| Session wins over the arm                                      | No: the arm's author knows what the arm needs. You still change any arm before it starts                                  |
| A model per bot                                                | No: @andresousadotpt decided against it. A bot's arms and loops already set what they need                                |
| A loop sets a model for one arm                                | No: an arm set one way stays that way. A loop that needs another model uses another arm                                   |
| Warn when an arm that needs care gets a small model            | No: @andresousadotpt dropped it on 2026-12-19. tako has no tiers, so it can't tell which model is small                   |
| Map a missing model to the closest one                         | No: you'd pay for, or get, a model you didn't pick. Same rule as for [permission modes](0013-permission-modes.md#modes)   |

## Consequences

- **Good:** cheap arms on cheap models, with one line in a file.
- **Good:** an arm or loop you share runs on the same model for your team, as long as they use the same agent.
- **Cost:** model names live in your files. When an agent renames or drops a model, those files need an edit. tako grays out the old name and says why.
- **Risk:** a cheap model makes mistakes, like a Reviewer that misses a bug. Each arm shows its model before it starts, so you see the choice. tako doesn't warn about small models: with no tiers, it can't tell which model is small. @andresousadotpt decided this on 2026-12-19.
- **Risk:** an agent may not list `model` or `thought_level` options. Then the arm runs on the agent's defaults, and its chip says "Model set by the agent".

## Sources

Read on 2026-12-18.

- RFC 0001, Use fewer tokens: [0001-token-use.md](../rfcs/0001-token-use.md)
- ACP session config options, categories and initial values: https://agentclientprotocol.com/protocol/session-config-options
- ACP schema v1.39.0, `NewSessionRequest.configOptions`, `session/options`, `SessionConfigOptionCategory`: https://github.com/agentclientprotocol/agent-client-protocol/releases/tag/schema-v1.39.0
- claude-agent-acp v0.118.1, `src/session-effort.ts`: https://github.com/agentclientprotocol/claude-agent-acp
- codex-acp v2.16.1, `src/ModelConfigOption.ts`: https://github.com/agentclientprotocol/codex-acp
- Claude Code subagents, `model` and `effort` fields and their order: https://code.claude.com/docs/en/sub-agents
- Effort, low for subagents: https://platform.claude.com/docs/en/build-with-claude/effort
- Anthropic pricing: https://platform.claude.com/docs/en/about-claude/pricing
