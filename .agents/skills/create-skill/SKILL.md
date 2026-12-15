---
name: create-skill
description: How to add or change a project skill in tako so every agent finds it, Claude Code included. Use whenever you create, rename, move, or delete a skill.
---

# Create a skill

Skills live in `.agents/skills/`. Claude Code only reads `.claude/skills/`, so that folder is a symlink to `.agents/skills/`. Keep both in sync.

## Steps

1. Create the skill in `.agents/skills/<name>/SKILL.md`. Never put files in `.claude/skills/` directly.
2. Start `SKILL.md` with this front matter:

    ```markdown
    ---
    name: <name>
    description: <what it does>. Use when <the trigger>.
    ---
    ```

    `name` must match the folder name. Use lowercase and hyphens.

3. Check that the symlink exists and points to the right place:

    ```sh
    ls -l .claude/skills   # must show: skills -> ../.agents/skills
    ```

    If it's missing or wrong, fix it:

    ```sh
    rm -rf .claude/skills && ln -s ../.agents/skills .claude/skills
    ```

4. Check that git tracks the symlink. `.gitignore` must keep `!.claude/skills`.
5. Write the skill text with the `writing-style` skill.
6. Tell the user to restart Claude Code. New skills show up as `/<name>` after a restart.

## Checklist

- [ ] The skill is in `.agents/skills/<name>/SKILL.md`.
- [ ] `name` matches the folder name.
- [ ] `description` says what it does and when to use it.
- [ ] `.claude/skills` is a symlink to `../.agents/skills`.
