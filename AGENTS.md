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

### Docs

Always keep the docs up to date. They're the source of truth for what tako does.

- **Same change.** When a decision changes how tako works, update every doc it touches in the same change.
- **One answer.** No two docs may say different things. Fix or remove what's out of date.
- **New terms** go in the [glossary](docs/glossary.md).
- **Open points.** When a question is decided, remove it from the page's "Open" list and write the decision in.

### Consistency

Keep things consistent everywhere: docs, designs, UI text, and code. Names most of all.

- **One name per thing.** Use the name from the [glossary](docs/glossary.md). No synonyms: "loop", never "workflow".
- **One meaning per name.** A word can't mean two things. If it does, rename one of them.
- **Rename everywhere.** When a name changes, change it in every file in the same change, and update the glossary.
- **Same pattern, same way.** Do the same kind of thing the same way, like file locations, page layout, and table formats.

### Writing

- Before you write or edit any text (docs, comments, UI text, arm prompts, etc...), load the `writing-style` skill.

### Commits

- Before you make a git commit, load the `commit` skill. Every commit follows Conventional Commits.

### Agent-agnostic

- Project rules go in `AGENTS.md`, skills in `.agents/skills/`. Never in agent-specific folders (`.claude/`, `.codex/`, …).
- Before you create, change, or delete a skill, load the `create-skill` skill.

### Code comments

Don't write code comments. None.

A comment describes the code, and it can drift from what the code does. Read the code, not its description.

So the code must explain itself:

- **Clear names.** A variable or function name says what it holds or does.
- **Small functions.** One job each. Extract a block into a named function instead of commenting it.
- **Simple over clever.** Pick the plain solution. No tricks, no workarounds, no hacks.
- **Fix the cause.** If code needs a comment to make sense, rewrite the code.

If you edit a file that already has comments, remove them and make the code clear enough without them.
