# Arms

An arm is an agent with one job. Several arms work in parallel while you stay the brain.

## Default arms

| Arm            | Job                                                                                                                                     |
| -------------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| **Splitter**   | Breaks a task or prompt into small steps. You can watch it work, and a human approves the plan.                                         |
| **Reader**     | Looks **inside** the repo: where the change goes, and what already exists to reuse. A lazy senior dev.                                  |
| **Researcher** | Looks **outside** the repo: official docs, changelogs, issues, other ways to solve the problem. Compares options and cites sources.     |
| **Writer**     | Writes the code. In an area you're learning, it leaves a gap for you.                                                                   |
| **Tester**     | Writes and runs the tests.                                                                                                              |
| **Reviewer**   | Reviews the diff before it ships.                                                                                                       |
| **Skeptic**    | Tries to break the Writer's code. Before it runs, you predict what it will find.                                                        |
| **Coach**      | Decides how much learning a task gets (see [the dose grid](../loops/README.md#how-much-learning-the-dose-grid)) and asks the questions. |
| **Scribe**     | Writes practice items and updates the [learner model](../learning/model.md).                                                            |

The Researcher and the Scribe follow the [source rules](../learning/practice.md#sources) by default.

## The writing rule

Every arm's prompt includes the same rule: **keep it interactive, short, and plain.** Developers have always had a hard time reading docs. A wall of text from an agent is the same problem.

- Short sentences, common words, active voice (ISO 24495-1).
- Explain a term the first time it appears.
- One question at a time.
- Something to click, pick, or type beats a paragraph to read.
- Show code or a diff instead of describing it.
- If a message gets long, cut it or split it into steps the user opens when they want.

## Custom arms

You get full control. An arm is a file (YAML or Markdown). When you create one, tako asks where it goes: `~/.tako/arms/` (global) or `.tako/arms/` in the repo (shared with the team). It sets:

- name and role (its prompt)
- which agent and model runs it (Claude Code, Codex, …)
- which tools it may use
- where it fits in a loop (which stage, before or after which arm)
- what it outputs (a plan, a diff, a practice item, a report)

The default arms are the same kind of file. You can edit, copy, or turn them off. Every arm gets the writing rule by default. Share arms with a team or publicly, like [loops](../loops/README.md#custom-loops).

## Swap a default arm

A custom arm can take a default arm's place in every loop:

```yaml
name: rust-reviewer
replaces: reviewer
```

Every loop now uses `rust-reviewer` where it used the Reviewer. You don't edit the loops.

You can also turn an arm off for one session or one repo.
