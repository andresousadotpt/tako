# Arms

An arm is an agent with one job. Several arms work in parallel, and you make the decisions.

## Default arms

| Arm            | Job                                                                                                                                 |
| -------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| **Splitter**   | Breaks a task or prompt into small steps. You can watch it work, and you approve the plan.                                          |
| **Reader**     | Looks **inside** the repo: where the change goes, and what already exists to reuse.                                                 |
| **Researcher** | Looks **outside** the repo: official docs, changelogs, issues, other ways to solve the problem. Compares options and cites sources. |
| **Writer**     | Writes the code. In an area you're learning, it leaves a [blank](../learning/model.md#the-skill-dial) for you to write.             |
| **Tester**     | Writes and runs the tests.                                                                                                          |
| **Reviewer**   | Reviews the diff before it ships.                                                                                                   |
| **Skeptic**    | Tries to break the Writer's code. Before it runs, you predict what it will find.                                                    |
| **Coach**      | Asks the learning questions, as many as [the dose grid](../loops/README.md#how-much-learning-the-dose-grid) allows.                 |
| **Scribe**     | Writes practice items and tells tako what to change in the [learner model](../learning/model.md). Only tako writes it.              |

The Researcher and the Scribe follow the [source rules](../learning/practice.md#sources) by default.

## The writing rule

Every arm's prompt includes the same rule: **keep it interactive, short, and plain.** Developers find long docs hard to read. Long messages from an agent have the same problem.

- Short sentences, common words, active voice (ISO 24495-1).
- Explain a term the first time it appears.
- One question at a time.
- Something to click, pick, or type beats a paragraph to read.
- Show code or a diff instead of describing it.
- If a message gets long, cut it or split it into steps the user opens when they want.

## Handoffs

An arm hands the next arm a short handoff, not its whole transcript:

- **Summary**: what it found or did.
- **Decisions**: every choice the next arm must keep.
- **Files**: paths to large output, like a plan or a test log. The next arm reads them only when it needs them.

When an arm names no decision, its chip says "No decisions". Often there was nothing to decide, but you can check what it wrote.

A handoff is at most 8,000 characters. You can still read an arm's full transcript. See [ADR 0017](../adrs/0017-handoffs.md).

## What the arms did

You can start arms and look away. The **Activity** list under the diff says what each one did while you were gone ([screen](../../design/previews/ship-a-feature/237-activity.png)):

- **One row is one turn of one arm,** like "12:08 Writer done, +9 −2 in client.ts". The row changes while the arm works, and stays when it ends.
- **An amber row needs you.** The arm asks for something, or its agent is at its limit. A red row failed, and says why.
- **Click a row** to read that turn in the arm's thread.
- **"14 actions" next to the arm chips** opens the list. An action is one thing an arm did, like reading a file or running a command.

The list is still there after a restart. It costs no tokens: a line like "done: All 14 tests pass." comes from the arm's own handoff.

When every step of the plan is done, the same words show above the PR summary: "Tester: All 14 tests pass." The Tester says so, not tako. When no arm ran the tests, tako says that.

## Token use

Every arm uses tokens from your own plan or API key. tako shows how many, in the numbers your agent reports ([screen](../../design/previews/build-your-own/235-token-use.png)):

- **The ring on an arm's chip** fills as the arm's context fills. The context is what the agent can keep in mind at once. From 80%, the ring is amber: the agent may compact its context soon, and the arm can lose details.
- **The arm's card** has the numbers, like "84k / 200k", and the tokens the arm used in this task.
- **The top bar** has the total of the session's arms.
- **[Settings › Agents and models](settings.md#agents-and-models)** has the tokens each agent and bot used this week.

tako shows tokens, never a price. An agent that doesn't report them has no ring, and its card says so.

## Custom arms

An arm is a file (YAML or Markdown). When you create one, tako asks where it goes: `~/.tako/arms/` (global) or `.tako/arms/` in the repo (shared with the team). An arm file sets:

- its name and its role (the prompt)
- its model setting: the agent, the model, and the effort, like Claude Code, Sonnet, and low. Without one, it uses your default. See [ADR 0016](../adrs/0016-model-settings.md)
- which tools it may use: `read`, `edit`, `run`, `fetch`, and `mcp`. Without a list, it only reads. It gets no other tool, in every permission mode
- which stage it joins, and which changed files it waits for

```markdown
---
name: rollback-check
shown_name: Rollback check
tools: [read]
stage: review
when:
    changes: [migrations/**]
---

Every migration needs a down step. List any that don't.
```

This arm runs in the Review stage of every loop, when a task changes a migration. The file is named `rollback-check.md`, like its `name`. [ADR 0024](../adrs/0024-arm-and-loop-files.md#arm-file) lists every field.

The default arms are the same kind of file. You can edit, copy, or turn them off. Every arm gets the writing rule by default. Share arms with a team or publicly, like [loops](../loops/README.md#custom-loops).

## Swap a default arm

A custom arm can take a default arm's place in every loop:

```yaml
name: rust-reviewer
replaces: reviewer
```

Every loop now uses `rust-reviewer` where it used the Reviewer. You don't edit the loops.

You can also turn an arm off for one session, for one repo, or everywhere. Use its switch on the [Arms and loops page](../../design/previews/build-your-own/13-arms.png). The plan still lists the arm and says where it's off. There, **Undo** turns it on again for the session, and **Turn on** turns it on in a repo or everywhere.

When every arm of a loop is off, **Go** is off too. Turn one on, or pick another loop.

## Arms from a repo

A repo can have its own arms and loops, in `.tako/arms/` and `.tako/loops/`. They run only after you trust the repo. Until then, the Arms and loops page says that the repo's config is off, and **Review** [opens the question](../../design/previews/build-your-own/228-arms-not-trusted.png).
