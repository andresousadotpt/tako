---
name: issue
description: File a GitHub issue for work you find outside your current issue, and triage open issues. Use when you find a bug or idea you won't fix now, or when the user asks you to sort the `triage` issues.
---

# Issue

When you find work outside the issue you're on, don't fix it. File an issue and go back to your work.

## File an issue

Is it a security problem? Until tako's first release, it gets an issue like any other bug. Say what an attacker could do with it. After the release, it's private: read [Security problems](../../../AGENTS.md#security-problems).

1. **Look for a duplicate.** Run `gh issue list --state all --search "<words>"`. If you find one, add a comment to it instead.
2. **Pick a type** from the [table](#types).
3. **Pick one area label**, like `area:bots`, and a milestone, like `M6 Bots`. If you aren't sure, add `triage`.
4. **Write the body** in the [format](#body-format) for its type.
5. **Create it:**

    ```sh
    gh issue create --type Bug --title "Bot stops answering after a restart" \
      --label area:bots --milestone "M6 Bots" --body-file "$TMPDIR/issue.md"
    ```

6. **Tell the user in one line:** `Filed #84: Bot stops answering after a restart.` Then go back to your work.

## Types

| Type    | Use it when                                                 |
| ------- | ----------------------------------------------------------- |
| Bug     | Something doesn't work as the docs say.                     |
| Feature | tako needs to do something new.                             |
| Task    | Work that adds no feature and fixes no bug, like a cleanup. |
| Spike   | You must research a question before you can build.          |
| Docs    | A doc is wrong, missing, or out of date.                    |
| Test    | A test is missing, wrong, or flaky.                         |

## Body format

Every issue uses the same headings as the [issue forms](../../../.github/ISSUE_TEMPLATE/).

A Bug:

```markdown
### What happened

The bot stopped answering after `takod` restarted.

### Steps

1. Start a bot.
2. Restart `takod`.

### Expected

The bot answers again.

Found while working on #62.
```

Every other type:

```markdown
### Goal

<The goal in one line. For a Spike: the question and the time box.>

### Scope

- <What's in.>

### Done when

- <A check anyone can run. For a Spike: the doc or decision it ends in.>

### Docs

- <Links to the docs it touches.>

### Depends on

- #<issue>

Found while working on #<issue>.
```

Leave out Scope, Docs, or Depends on when it has nothing in it.

## Triage

Go through the open issues that have the `triage` label or no type:

```sh
gh issue list --label triage
gh issue list --search "no:type"
```

For each issue:

1. If it's a duplicate, close it with a link to the first one: `gh issue close 84 --duplicate-of 62`.
2. Else set the type, one area label, and the milestone, and remove `triage`:

    ```sh
    gh issue edit 84 --type Bug --add-label area:bots --milestone "M6 Bots" --remove-label triage
    ```

Ask the user only when the priority or the scope isn't clear.

## Public repo

Anyone can read the issues. Never put these in a title, body, or comment:

- secrets, like tokens, keys, or passwords
- personal data, like emails or names
- home paths: write `~`, not `/Users/<name>`
- logs or dumps that you didn't check line by line

## Checklist

- [ ] You searched for a duplicate first.
- [ ] The issue has a type and either an area label and a milestone, or `triage`.
- [ ] The body links the issue you were on.
- [ ] The text has no secrets, personal data, or home paths.
- [ ] If tako has a release, it isn't a security problem.
- [ ] You told the user in one line and went back to your work.
