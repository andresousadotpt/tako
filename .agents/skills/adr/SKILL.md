---
name: adr
description: Write an ADR (architecture decision record) in docs/adrs/. Use when a choice has lasting impact and would be hard to undo, like a framework, library, protocol, storage format, or process model.
---

# ADR

An ADR records one decision: what we chose, what else we looked at, and why. Someone who wants to change it later reads the ADR first.

## When

Write an ADR when the answer to one of these is yes:

- Would it take more than a day to undo?
- Does it pick a tool, library, protocol, or file format?
- Will someone ask "why did we do it this way?" in six months?

If you still need feedback to choose, write an [RFC](../rfc/SKILL.md) first. If the decision is about how to build one feature, put it in a [TDD](../tdd/SKILL.md).

## Steps

1. Load the `docs` skill, then the `research` skill. Research the question.
2. Read [docs/adrs/README.md](../../../docs/adrs/README.md). Check the goals there, and that no ADR covers it already.
3. Take the next free number. Create `docs/adrs/NNNN-short-name.md` from the template below.
4. Set the status to **Proposed**. Only the user accepts an ADR.
5. Add a row to the table in [docs/adrs/README.md](../../../docs/adrs/README.md).
6. Update every doc the decision touches, and the glossary if it adds a term.

## Template

```markdown
# NNNN Short title: the choice

**Status:** Proposed · YYYY-MM-DD

## Context

What we need, and what limits the choice. Link the docs it comes from.

## Decision

What we chose, in one line, and who decided it: `@username` on YYYY-MM-DD. Then the details, as a list or a table.

## Options

| Option     | Verdict             |
| ---------- | ------------------- |
| **Chosen** | **Chosen.** Why     |
| Other      | No: the main reason |

## Consequences

- **Good:** what it gives us.
- **Cost:** what we pay.
- **Risk:** what can go wrong, and the fallback.

## Open

Only if something is still to check.

## Changes

Only for a later decision that doesn't replace this one:

- **YYYY-MM-DD:** @username decided that …

## Sources

- What it is: https://link
```

## Status

| Status           | Meaning                                   |
| ---------------- | ----------------------------------------- |
| Proposed         | Written, waiting for the user             |
| Accepted         | The user agreed. Build on it              |
| Replaced by NNNN | A newer ADR changed the decision. Link it |

Never delete or rewrite an old decision. Write a new ADR, and mark the old one **Replaced by NNNN**. You can fix typos and links.

## Checklist

- [ ] One decision per file.
- [ ] At least two options, each with a reason.
- [ ] Each decision names who made it, by GitHub username, with the date.
- [ ] Every fact has a source, or `[AI INFERRED]`.
- [ ] The status is Proposed, with today's date.
- [ ] The table in `docs/adrs/README.md` has the new row.
- [ ] The ADR shows on the Decisions page, and `make check-site` passes.
