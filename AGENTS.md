# AGENTS.md

Rules for every coding agent working in this repo (Claude Code, Codex, Copilot, and others).

## Hard rules

Always follow these. No exceptions.

### Organization

Always keep the repo organized. No loose files.

- **Group by topic in folders.** Related files go in the same folder. A folder holds one topic.
- **Clear, small names.** Short, lowercase, kebab-case, and obvious from the name alone: `loops/debug.md`, not `debug-loop-design-notes.md`. Don't repeat the folder name in the file name.
- **Small files.** One subject per file. When a file covers several subjects, split it.
- **Every folder with several files gets a `README.md`** that says what's in it and links to each file.
- **Fix links when you move or rename.** No broken links.
- When you add something new, put it in the folder it belongs to. If none fits, create one, don't leave the file at the root.

### Writing

- Before you write or edit any text (docs, comments, UI text, arm prompts, etc...), load the `writing-style` skill.

### Agent-agnostic

- Project rules go in `AGENTS.md`, skills in `.agents/skills/`. Never in agent-specific folders (`.claude/`, `.codex/`, …).
- Before you create, change, or delete a skill, load the `create-skill` skill.
