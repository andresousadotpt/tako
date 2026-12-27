---
name: tdd
description: Write a TDD (technical design doc) in docs/tdds/. Use before you build a feature or part that spans several files or modules, adds data or an interface, or needs more than one day of work.
---

# TDD

A TDD says how we build one thing: the parts, the data, the interfaces, and the trade-offs. It follows the decisions in the ADRs. It's the plan you build from.

## When

Write a TDD before you build something that:

- spans several modules, or `takod` and the app,
- adds data on disk, a protocol message, or a public interface,
- takes more than a day of work.

Skip it for a small, clear change. If you still need to decide whether to build it, write an [RFC](../rfc/SKILL.md) first.

## UI TDDs

A TDD that builds or changes a screen also follows the [rule for UI TDDs](../../../docs/tdds/0009-theme.md#rule-for-ui-tdds):

1. **Name the mockup screens** in Context, like "screens 1 and 8", with links to their PNGs in `design/previews/`.
2. **Use the shared parts and the color roles.** No hex value in a view. A new part goes in `crates/app/src/parts/`, on the parts sheet, and in TDD 0009's Shared parts table.
3. **End the Plan with a side-by-side check** against those PNGs, in light and dark, with `make previews`. See the [visual check](../../../docs/tdds/0009-theme.md#visual-check).

If the screen has no mockup yet, draw it first.

## Steps

1. Load the `docs` skill, then the `research` skill. Research the design.
2. Read [docs/tdds/README.md](../../../docs/tdds/README.md), the related ADRs, the RFC if there is one, and the product docs for the feature.
3. Take the next free number. Create `docs/tdds/NNNN-short-name.md` from the template below, with status **Draft**.
4. Add a row to the table in [docs/tdds/README.md](../../../docs/tdds/README.md).
5. If the design needs a new lasting decision, write an [ADR](../adr/SKILL.md) for it and link it.
6. Set the status to **Review** and ask the user the open questions.
7. When the user accepts it, build from it. Split the work into the steps under Plan.
8. When it ships, set the status to **Done**. If the build changed the design, update the TDD first.

## Template

```markdown
# NNNN Short title

**Status:** Draft · YYYY-MM-DD

## Context

What we build and why. Link the product doc, the RFC, and the ADRs.

## Goals

- What it must do. Measurable when you can.

## Non-goals

- What it could do, but won't. Not "it won't crash".

## Design

An overview first: a diagram or a short list of the parts. Then the parts that matter:

- **Parts:** each module and its one job.
- **Data:** what's stored, where, and its format.
- **Interfaces:** commands, messages, and functions other parts call.
- **Flow:** what happens, step by step, for the main case.
- **Errors:** what can fail, and what the user sees.

## Options

| Option     | Verdict             |
| ---------- | ------------------- |
| **Chosen** | **Chosen.** Why     |
| Other      | No: the main reason |

## Checks

- **Speed:** how it stays inside the speed budget.
- **Security and privacy:** secrets, user data, what leaves the computer.
- **Tests:** what proves it works.

## Plan

Numbered steps. Each one ships on its own and leaves tako working.

## Open

What's still to decide. Then "What @username decided on YYYY-MM-DD:", with a list.

## Sources

- What it is: https://link
```

## Status

| Status   | Meaning                         |
| -------- | ------------------------------- |
| Draft    | Being written                   |
| Review   | Waiting for the user's feedback |
| Accepted | The user agreed. Build from it  |
| Done     | Built. The TDD matches the code |

Only the user sets Accepted.

## Checklist

- [ ] Goals and non-goals are there, and non-goals are real choices.
- [ ] The design links the ADRs it follows.
- [ ] Each decision names who made it, by GitHub username, with the date.
- [ ] Every plan step leaves tako working.
- [ ] Every fact has a source, or `[AI INFERRED]`.
- [ ] The table in `docs/tdds/README.md` has the new row.
- [ ] The TDD shows on the Decisions page, and `make check-site` passes.
- [ ] A UI TDD names its mockup screens and ends its Plan with a side-by-side check.
