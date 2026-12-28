# 0017 Handoffs: a short summary, the decisions, and file paths

**Status:** Accepted · 2026-12-18

## Context

In a loop, one arm's result goes to the next arm: the Reader's map goes to the Writer, the Writer's diff to the Reviewer. What the next arm gets decides how many tokens it reads, and how good its work is.

- **More context isn't better.** All 18 models Chroma tested got worse as the input grew ([Chroma][context-rot]).
- **Short results work.** Anthropic's subagents return a summary of 1,000 to 2,000 tokens, not their whole work ([Context engineering][context-eng]).
- **Summaries can drop decisions.** Cognition warns that an agent that gets only a summary can act against a choice an earlier agent made ([Cognition][cognition]).
- **Large output still matters.** A plan or a test log can be long, and the next arm may need one part of it.

[RFC 0001](../rfcs/0001-token-use.md), accepted on 2026-12-18, proposes short handoffs (rule 3). No ADR records the shape. [Custom arms](../product/arms.md#custom-arms) and [custom loops](../loops/README.md#custom-loops) that you and your team write depend on it, so it's hard to change later.

## Decision

An arm hands the next arm a **handoff**: a short summary, the decisions it made, and the paths of any large output. Never its transcript.

```markdown
## Summary

The retry goes in `src/http/client.rs`. `backoff.rs` already has the delay logic.

## Decisions

- Reuse `backoff::exponential` instead of a new helper.
- Retry only on 429 and 5xx.

## Files

- .tako/handoffs/reader-map.md
```

| Part      | Rule                                                                                           |
| --------- | ---------------------------------------------------------------------------------------------- |
| Summary   | What the arm found or did, in the [writing rule](../product/arms.md#the-writing-rule)'s style  |
| Decisions | Every choice the arm made that the next arm must keep. Always there, even if empty             |
| Files     | Paths to large output, like a plan or a test log. The next arm reads one only when it needs it |

- **A fixed limit.** A handoff is at most 8,000 characters, about 2,000 tokens `[AI INFERRED]` (about 4 characters per token in English). tako counts characters because each model counts tokens its own way.
- **Over the limit.** tako cuts the summary, never the decisions. It saves the whole message to a file and adds that path under Files. It doesn't ask a model to shorten it, so a cut costs no tokens.
- **Large output** goes to `.tako/handoffs/` in the arm's worktree. tako keeps that folder out of git, so it never lands in a commit or a pull request.
- **The arm writes the handoff.** Every arm's prompt asks for it, like the writing rule. If an arm's last message has no handoff shape, tako treats the whole message as the summary and applies the limit.
- **Every arm,** the Coach and the Scribe too. Learning should cost little in tokens.
- **Your view doesn't change.** The full transcript stays in the arm's agent session. You can open it in tako, or in the agent's own CLI with `tako attach`.

## Options

| Option                                          | Verdict                                                                                                                             |
| ----------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| **Summary, decisions, and file paths**          | **Chosen.** Few tokens, and the next arm still keeps every decision and can read the full output                                    |
| The whole transcript                            | No: the most tokens, and models get worse as the input grows                                                                        |
| A free-form summary with no limit               | No: arms write long messages, and nothing keeps the decisions                                                                       |
| A model call to shorten long handoffs           | No: costs tokens on every long handoff. A cut plus a file path keeps everything for free                                            |
| Large output in `~/.tako`, outside the worktree | No: arms ask before they touch files outside the worktree, and a bot's sandbox can't read `~/.tako` ([0014](0014-trust-sandbox.md)) |

## Consequences

- **Good:** each arm starts with a short, clean prompt, so it reads fewer tokens and works better.
- **Good:** custom arms and loops get one shape to read and write.
- **Cost:** a summary can still drop a detail. The file path limits the harm.
- **Risk:** an arm leaves out its decisions. tako marks a handoff with an empty Decisions list on the arm's chip, so you can check it. [The test](#how-often-decisions-is-empty) counts how often it happens.

## How often Decisions is empty

On 2026-12-28, one arm did each of 9 small tasks, on both shipped [agent profiles](0003-agents.md#agent-profiles): 3 for the Writer, 2 for the Reader, 2 for the Tester, 1 for the Reviewer, and 1 for the Splitter. `make test-texts` runs it again ([TDD 0004](../tdds/0004-tests.md#the-real-mac)).

| Agent       | Empty Decisions | In these tasks                                              |
| ----------- | --------------- | ----------------------------------------------------------- |
| Claude Code | 0 of 9          |                                                             |
| Codex       | 6 of 9          | 2 Reader, 2 Tester, 1 Reviewer, 1 Writer that wrote no code |

- **Codex left out no choice of an arm that wrote code or a plan.** Its Writer and its Splitter listed theirs each time.
- **At most one empty list hid a choice.** A Tester chose which cases to test, and didn't say so. The Readers put what must not change in the Summary, which the next arm reads too.
- **So the mark on the chip shows up often with Codex.** An empty list there is mostly right.

## Sources

Read on 2026-12-18.

- RFC 0001, Use fewer tokens: [0001-token-use.md](../rfcs/0001-token-use.md)
- Context rot: https://www.trychroma.com/research/context-rot
- Context engineering, subagent summaries of 1,000 to 2,000 tokens: https://www.anthropic.com/engineering/effective-context-engineering-for-ai-agents
- Don't build multi-agents: https://cognition.com/blog/dont-build-multi-agents

[context-rot]: https://www.trychroma.com/research/context-rot
[context-eng]: https://www.anthropic.com/engineering/effective-context-engineering-for-ai-agents
[cognition]: https://cognition.com/blog/dont-build-multi-agents
