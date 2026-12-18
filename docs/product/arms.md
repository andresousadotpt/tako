# Arms

An arm is an agent with one job. Several arms work in parallel, and you make the decisions.

## Default arms

| Arm            | Job                                                                                                                                     |
| -------------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| **Splitter**   | Breaks a task or prompt into small steps. You can watch it work, and you approve the plan.                                              |
| **Reader**     | Looks **inside** the repo: where the change goes, and what already exists to reuse.                                                     |
| **Researcher** | Looks **outside** the repo: official docs, changelogs, issues, other ways to solve the problem. Compares options and cites sources.     |
| **Writer**     | Writes the code. In an area you're learning, it leaves a gap for you.                                                                   |
| **Tester**     | Writes and runs the tests.                                                                                                              |
| **Reviewer**   | Reviews the diff before it ships.                                                                                                       |
| **Skeptic**    | Tries to break the Writer's code. Before it runs, you predict what it will find.                                                        |
| **Coach**      | Decides how much learning a task gets (see [the dose grid](../loops/README.md#how-much-learning-the-dose-grid)) and asks the questions. |
| **Scribe**     | Writes practice items and tells tako what to change in the [learner model](../learning/model.md). Only tako writes it.                  |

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

A handoff is at most 8,000 characters. You can still read an arm's full transcript. See [ADR 0017](../adrs/0017-handoffs.md).

## Custom arms

An arm is a file (YAML or Markdown). When you create one, tako asks where it goes: `~/.tako/arms/` (global) or `.tako/arms/` in the repo (shared with the team). An arm file sets:

- name and role (its prompt)
- its model setting: the agent, the model, and the effort, like Claude Code, Sonnet, and low. Without one, it uses your default. See [ADR 0016](../adrs/0016-model-settings.md)
- which tools it may use
- where it fits in a loop (which stage, before or after which arm)
- what it outputs (a plan, a diff, a practice item, a report), passed on as a [handoff](#handoffs)

The default arms are the same kind of file. You can edit, copy, or turn them off. Every arm gets the writing rule by default. Share arms with a team or publicly, like [loops](../loops/README.md#custom-loops).

## Swap a default arm

A custom arm can take a default arm's place in every loop:

```yaml
name: rust-reviewer
replaces: reviewer
```

Every loop now uses `rust-reviewer` where it used the Reviewer. You don't edit the loops.

You can also turn an arm off for one session or one repo.
