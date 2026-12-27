---
name: rfc
description: Write an RFC (request for comments) in docs/rfcs/. Use when the best answer isn't clear yet and you need the user's feedback before you decide, like a new feature, a big change to how tako works, or a change across several parts.
---

# RFC

An RFC proposes a change and asks for feedback before anyone decides. It answers "should we do this, and in what shape?" It doesn't say how to build it. That's a [TDD](../tdd/SKILL.md).

## When

Write an RFC when:

- the problem is clear, but the answer isn't,
- the change touches several parts of tako, or how people use it,
- the user should weigh in before you spend time on a design.

If the answer is clear and only needs writing down, write an [ADR](../adr/SKILL.md) instead.

## Steps

1. Load the `docs` skill, then the `research` skill. Research the problem.
2. Read [docs/rfcs/README.md](../../../docs/rfcs/README.md). Check that no RFC covers it already.
3. Take the next free number. Create `docs/rfcs/NNNN-short-name.md` from the template below, with status **Draft**.
4. Add a row to the table in [docs/rfcs/README.md](../../../docs/rfcs/README.md).
5. When it's ready, set the status to **Review** and ask the user the open questions.
6. The user decides. Then:
    - **Accepted:** write an ADR for each lasting decision, and a TDD if there's something to build. Link them under Outcome.
    - **Rejected:** write why under Outcome. Keep the file.
    - **Both:** say who decided, by GitHub username, and when.
7. Update every doc the outcome touches.

## Template

```markdown
# NNNN Short title

**Status:** Draft · YYYY-MM-DD

## Summary

The proposal in two or three lines.

## Problem

What's wrong or missing today, and who it hurts. Examples beat theory.

## Proposal

What changes, from the user's side. Show it: a flow, a screen, a command.

## Options

| Option       | Gives | Costs | Verdict        |
| ------------ | ----- | ----- | -------------- |
| **Proposal** |       |       | **Proposed**   |
| Other        |       |       | No: the reason |
| Do nothing   |       |       | No: the reason |

## Drawbacks

Why we might not want this.

## Open questions

Numbered, so the user can answer by number.

## Outcome

Empty until the user decides. Then "Accepted by @username on YYYY-MM-DD.", the decision, and links to the ADRs and TDD.

## Sources

- What it is: https://link
```

## Status

| Status   | Meaning                                |
| -------- | -------------------------------------- |
| Draft    | Being written                          |
| Review   | Waiting for the user's feedback        |
| Accepted | The user agreed. ADRs and a TDD follow |
| Rejected | The user said no. Outcome says why     |

Only the user sets Accepted or Rejected.

## Checklist

- [ ] The problem stands on its own, without the proposal.
- [ ] At least two options, plus "do nothing".
- [ ] Open questions are numbered.
- [ ] Each decision names who made it, by GitHub username, with the date.
- [ ] Every fact has a source, or `[AI INFERRED]`.
- [ ] The table in `docs/rfcs/README.md` has the new row.
- [ ] The RFC shows on the Decisions page, and `make check-site` passes.
