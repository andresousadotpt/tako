---
name: research
description: Research a question from the repo and primary sources before you plan or build. Use before you write an ADR, RFC, or TDD, and before any change that isn't small and clear.
---

# Research

Find the facts before you choose. A plan built on a guess is a guess.

## Steps

1. **Write the question** in one sentence. Example: "Which crate should `takod` use to parse cron?"
2. **Read the repo first.**
    - [GLOSSARY.md](../../../GLOSSARY.md) for the right names.
    - The docs on the topic, and every [ADR](../../../docs/adrs/README.md), [RFC](../../../docs/rfcs/README.md), and [TDD](../../../docs/tdds/README.md) it touches.
    - The code, if there is any.
    - If a doc already decides it, follow the doc. Don't decide it again.
3. **Read primary sources.** Official docs, specs, release notes, and the source code at a release tag. Use the [source tiers](../../../docs/learning/practice.md#sources).
4. **Check what others do.** How do similar apps or projects solve it? Name them.
5. **List at least two options,** plus "do nothing" when it's a real choice. For each: what it costs, what it gives, what it blocks.
6. **Check dates and versions.** Versions, limits, prices, and defaults change. Write the version or date you read. Never take them from memory.
7. **Mark guesses.** Anything you reasoned but didn't read in a source gets `[AI INFERRED]`.
8. **Ask the user** when the choice depends on their goals or taste, not on facts.

## Where the results go

Not in a separate file. Put them in the doc you write next:

| Result                  | Section in the ADR, RFC, or TDD |
| ----------------------- | ------------------------------- |
| What you found          | Context                         |
| The options you weighed | Options                         |
| Links you read          | Sources                         |
| What you couldn't find  | Open                            |

For a small change with no doc, tell the user what you found in your reply, with links.

## Checklist

- [ ] You read the related docs and code before the web.
- [ ] Every fact about a tool or library has a Tier 1 source, with a version or date.
- [ ] Every unconfirmed claim has `[AI INFERRED]`.
- [ ] You weighed at least two options.
