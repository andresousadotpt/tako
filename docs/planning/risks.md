# Risks

What can go wrong, and how tako deals with it.

## Friction

Every second of learning feels like a tax. There's no single fix, but there are rules:

- **The agent never waits for you.** Arms start as soon as you send the prompt. You predict while they work; only the result is hidden. Predicting adds no delay.
- **During delivery, learning happens in wait time.** In feature, debug, refactor, and urgent work, learning ends when the arms finish. There are two exceptions: explain back for high-stakes changes, and the open item of a [flash round](../learning/practice.md#flash-rounds), which you can still answer.
- **Learning sessions are separate.** When you want to take your time, use a [learning session](../loops/learning.md).
    - **Use the time your estimate leaves free.** A story estimated at 1 point is about 1 day. With arms, you deliver in the morning. The rest of the day can go to learning what you shipped.
    - **Count review time.** Review uses that time too: others review your work, and you fix their comments. tako subtracts it first. A review comment that surprised you is also a wrong prediction, so it's good material for the session.
- **Flash rounds** are short and review-only. See [Practice](../learning/practice.md#flash-rounds).
- **Cheapest input first.** Tap, then pick from a list, then dictate, then type. Typing is only for the one-line explain back.
- **A budget per task.** One prediction and one compare per task by default. Fewer in areas you know.
- **Measure friction like a performance bug.** Track the time and skip rate of each question type. If people skip a type, tako tries a faster one first. If they skip that too, and predictions don't get better, tako asks less. See [Learner model › Friction](../learning/model.md#friction).
- **Show the cost.** "Learning took 40 seconds of this 12-minute task."

## People skip everything

tako must be worth using as a workspace, even with learning turned down. If it's only a learning tool, people leave when they're busy.

- **Useful first.** Parallel arms, git, the editor, schedules, and bots work without the learning layer.
- **A learning dial, not a switch.** Per repo or area:
    - _Learn_: the full loop.
    - _Balanced_ (default): the [dose grid](../loops/README.md#how-much-learning-the-dose-grid) decides.
    - _Ship_: no gates. Skipped learning goes to learning debt.
- **Skipping is allowed.** tako doesn't punish a skip. Your level stays, and it goes to learning debt.
- **Never nag.** At most one learning-debt reminder per session. The rest waits in the [brain map](../learning/model.md#brain-map).

## Wrong practice items

A wrong item teaches a wrong fact. Every item needs a source. See [Practice › Sources](../learning/practice.md#sources).

## Learning trivia

"Which file has X" isn't worth remembering, and it goes stale. Prefer reasons and concepts.

## Feeling slower

Learning feels slower step by step, even when it works better. But parallel arms still deliver big features much faster than working alone. tako shows both delivery and learning with real numbers. See [Motivation](../learning/motivation.md#show-progress-with-real-numbers).

## Technical

Risks from the [ADRs](../adrs/README.md), and how each one is handled.

| Risk                                                                                                                  | How tako handles it                                                                                                           | ADR                                                                             |
| --------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------- |
| **A cloned repo runs its own code.** A repo's MCP servers, arms, and bots could run commands or send your secrets out | Repo trust: nothing from a repo runs until you trust it. Repo files can't read Keychain values. Repo bots start off           | [0014](../adrs/0014-trust-sandbox.md)                                           |
| **An arm uses your git host login.** It could push, force-push, or read your token                                    | Only `takod` pushes, after you approve. Default deny rules block `gh`, `glab`, and `git push` for arms                        | [0014](../adrs/0014-trust-sandbox.md)                                           |
| **Prompt injection.** Issues, PR comments, CI logs, web pages, and email come from strangers                          | tako marks that text as untrusted. Bots that read it can't use Auto review or Full access                                     | [0014](../adrs/0014-trust-sandbox.md)                                           |
| **A bot does damage while you're away**                                                                               | Bots run in an OS sandbox, in Ask with your rules. They push only to `tako/` branches and open draft PRs                      | [0013](../adrs/0013-permission-modes.md), [0014](../adrs/0014-trust-sandbox.md) |
| **Vendor terms.** Anthropic's Agent SDK docs don't allow other apps to offer a Claude plan login                      | tako uses ACP for every agent, with the agent's own login. If Anthropic enforces it, you set an API key in Claude Code itself | [0003](../adrs/0003-agents.md)                                                  |
| **Supply chain.** A bad crate, adapter, or model file                                                                 | `cargo deny` and `--locked` in CI. Profiles pin adapters with checksums. Model files have hashes. Signing runs in its own job | [0003](../adrs/0003-agents.md), [0011](../adrs/0011-ci-security.md)             |
| **Unstable foundations for one maintainer.** GPUI is pre-1.0, ACP changes often, libghostty is new                    | Each sits behind a small layer. Track releases. Fallbacks are written down, with their real cost                              | [0001](../adrs/0001-app-shell.md), [0003](../adrs/0003-agents.md)               |
| **An update kills running work**                                                                                      | Updates install only when nothing runs                                                                                        | [0002](../adrs/0002-process-model.md), [0008](../adrs/0008-release.md)          |
| **Lost learning data.** A cache rebuild could wipe review history                                                     | Review logs, practice items, and the learner model are files. Only indexes live in the cache                                  | [0005](../adrs/0005-storage-search.md)                                          |
| **Rate limits.** Parallel arms on one plan hit the agent's limit                                                      | tako pauses that agent's arms and shows when they resume                                                                      | [0003](../adrs/0003-agents.md)                                                  |
| **Memory.** Language servers and local models use a lot of RAM                                                        | Language servers start on demand, stop when idle, at most 4 (2 rust-analyzers). Models load on use and unload when idle       | [0004](../adrs/0004-code-views.md), [0007](../adrs/0007-dictation.md)           |
| **Dictation is slower or less accurate than tested**                                                                  | A speed gate on the real stack before building. The CPU provider passed. FluidAudio is the fallback                           | [0007](../adrs/0007-dictation.md)                                               |
| **Model licenses.** A model's terms or a gated download block shipping                                                | Only open-licensed, ungated models, mirrored by tako with hashes                                                              | [0005](../adrs/0005-storage-search.md), [0007](../adrs/0007-dictation.md)       |
| **Data at rest.** `~/.tako` holds notes, bot episodes, and crash reports                                              | tako relies on FileVault and warns if it's off. Episodes and crash reports go through secret removal                          | [0006](../adrs/0006-system.md)                                                  |
