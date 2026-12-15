---
name: commit
description: Write git commit messages in the Conventional Commits format. Use whenever you make a git commit in this repo.
---

# Commit

Every commit message follows [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/).

## Format

```text
<type>(<scope>): <summary>

<body>

<footer>
```

- **type**: what kind of change it is. See the table below.
- **scope**: optional. The part of the repo you changed, like `skills` or `docs`.
- **summary**: what the commit does. Imperative mood, lowercase, no period, under 72 characters.
- **body**: optional. Why you made the change, if the summary doesn't say it.
- **footer**: optional. `BREAKING CHANGE: <what broke>`, or `Refs: #12`.

## Types

| Type       | Use it for                                     |
| ---------- | ---------------------------------------------- |
| `feat`     | A new feature.                                 |
| `fix`      | A bug fix.                                     |
| `docs`     | Docs only.                                     |
| `style`    | Formatting only. No change in behavior.        |
| `refactor` | A code change that adds no feature and no fix. |
| `perf`     | A faster or lighter change.                    |
| `test`     | Add or fix tests.                              |
| `build`    | Build system or dependencies.                  |
| `ci`       | CI config.                                     |
| `chore`    | Anything else, like repo housekeeping.         |
| `revert`   | Undo an earlier commit.                        |

For a breaking change, add `!` after the type or scope: `feat(api)!: drop v1 routes`.

## Examples

```text
feat(skills): add commit skill
fix: stop crash when config file is empty
docs(readme): fix broken link to agents guide
style: format Markdown with 4-space tabs
```

## Steps

1. Run `git status` and `git diff` to see what changed.
2. Group the change into one commit per logical change.
3. Pick the type and scope.
4. Write the message with the `writing-style` skill.
5. Commit.

## Checklist

- [ ] The first line is `<type>(<scope>): <summary>` or `<type>: <summary>`.
- [ ] The type is one from the table.
- [ ] The summary is imperative, lowercase, with no period.
- [ ] A breaking change has `!` or a `BREAKING CHANGE:` footer.
