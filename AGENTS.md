# AGENTS.md

Rules for every coding agent working in this repo (Claude Code, Codex, Copilot, and others).

## Hard rules

Always follow these. No exceptions.

### Public repo

This repo is public. Anyone can read every file and every commit, and a commit stays in the history even after you delete the file.

- **No secrets.** No tokens, keys, passwords, certificates, or `.env` files. In examples, use placeholders like `example.com` and `${keychain:name}`.
- **No personal data.** No emails, phone numbers, home paths like `/Users/<name>`, machine names, or private repo names. Write `~` for the home folder.
- **No private links.** No internal hosts, private dashboards, or links that need a login.
- **Sample data only** in screenshots, mockups, and previews.
- **Check before you commit.** Read `git diff --cached` and open every new file. Leave out stray files, like API responses, logs, and dumps.
- **If a secret gets in,** tell the user at once. The secret must be rotated: deleting it from the history isn't enough.

### Organization

Always keep the repo organized. No loose files.

- **Group by topic in folders.** Related files go in the same folder. A folder holds one topic.
- **Clear, small names.** Short, lowercase, kebab-case, and obvious from the name alone: `loops/debug.md`, not `debug-loop-design-notes.md`. Don't repeat the folder name in the file name.
- **Small files.** One subject per file. When a file covers several subjects, split it.
- **Every folder with several files gets a `README.md`** that says what's in it and links to each file. `.github/` uses `about.md` instead. GitHub shows `.github/README.md` on the repo home page in place of the root `README.md`.
- **Fix links when you move or rename.** No broken links.
- When you add something new, put it in the folder it belongs to. If none fits, create one. Don't leave the file at the root.

### Docs

Always keep the docs up to date. They're the source of truth for what tako does. Anyone can read them on the [docs site](https://andresousadotpt.github.io/tako/), which is built from the files in this repo.

- **Load the `docs` skill** before you write, change, move, or remove a doc.
- **Same change.** When a decision changes how tako works, update every doc it touches in the same change.
- **One answer.** No two docs may say different things. Fix or remove what's out of date.
- **Two readers.** People who use tako, and people who build it. Pick one per page.
- **Reading order.** What to read first comes first. [docs/README.md](docs/README.md) sets the order.
- **Every doc is on the site.** Run `make check-site` before you say the work is done. It fails on a broken link.
- **Open points.** When a question is decided, remove it from the page's "Open" list and write the decision in.

### Who decided

When a doc, an ADR, an RFC, a TDD, or a design note records a decision, name the person who made it.

- **GitHub username and date.** Never "You decided", "the user decided", or "we decided".
- **The person who decided.** Not the agent, and not the person who writes it down.
- **Ask, never guess.** If you don't know the username, ask the user.
- **"You" is the person who uses tako.** Keep it for them.

```markdown
- **2026-12-23:** @andresousadotpt decided to join the Apple Developer Program before the first release.
```

### Before you plan or build

Research first, write it down, then build. Never plan or build from a guess.

1. **Research.** Load the `research` skill. Read the repo's docs and code, then primary sources.
2. **Pick the doc.** Use the table below. A small, clear change needs no doc. Tell the user what you found and do it.
3. **Write it** with its skill. Set the status to Proposed or Draft. Only the user accepts.
4. **Wait for the user** on an RFC, a TDD, or a Proposed ADR, unless they told you to go on.
5. **Build from the doc.** If the build changes the design, update the doc in the same change.

| You need to                                                 | Write | Where                             | Skill |
| ----------------------------------------------------------- | ----- | --------------------------------- | ----- |
| Record a choice that's hard to undo, like a library         | ADR   | [docs/adrs/](docs/adrs/README.md) | `adr` |
| Get feedback before you decide, when the answer isn't clear | RFC   | [docs/rfcs/](docs/rfcs/README.md) | `rfc` |
| Plan how to build a feature or part                         | TDD   | [docs/tdds/](docs/tdds/README.md) | `tdd` |

They often come in order: an RFC asks, ADRs record what the user decided, and a TDD plans the build.

### Mockups first

The mockups in [design/](design/README.md) decide how every screen looks.

- **Follow the mockup.** Build what it shows. If you can't, or two mockups disagree, stop and ask the user. Never pick another look yourself.
- **No mockup, no build.** A screen, a state, or a part that no mockup shows gets one first. Draw it in `design/mockups.figcraft`, and add its PNG to [design/previews/](design/previews/README.md).
- **The user approves every new mockup** before you build from it. An accepted TDD doesn't approve a mockup that isn't drawn yet.

### Tests

A change to how tako works comes with automated tests, and CI runs them on a Mac. [TDD 0004](docs/tdds/0004-tests.md#levels) names the levels.

- **A change in behavior** gets a test at the level TDD 0004 names.
- **A change you can see** gets a UI test.
- **A change that goes through `takod` or an outside program** gets an end-to-end test.
- **What no test can cover:** list it in the issue and the PR, and say why.

### Before and after a merge

- **Test on a Mac, then merge.** Run `make check`, `make test-e2e`, and `make check-site` on the newest `main` with your change in it. Don't wait for CI. A change to only docs, designs, or the docs site needs only `make check-md check-comments check-site`.
- **A failed test stops the merge.** Run it on `main` too, to see if your change broke it.
- **Never run code from an outside contributor on your Mac.** Their PRs get the `run-ci` label instead, and wait for CI.
- **CI tests `main` again after the merge,** on a clean Mac. When it fails, fix or revert that before other work.
- **What `AGENTS.md` leaves to the user still waits for them,** like a new mockup or a plan.

### Glossary

[GLOSSARY.md](GLOSSARY.md) lists every tako term. Use it, and keep it up to date.

- **Read it first.** Before you write docs, designs, UI text, or code, check the glossary for the right name.
- **Same change.** When you add, rename, or remove a term, update the glossary in the same change.
- **What counts.** A term is a word with a special meaning in tako: a feature, an arm, a loop step, a screen. Plain English words don't count.
- **One row each.** A to Z. One or two short sentences. Link to the doc that explains it.
- **Remove old terms.** When tako drops a thing, remove its row.

### Consistency

Keep things consistent everywhere: docs, designs, UI text, and code. Names most of all.

- **One name per thing.** Use the name from the [glossary](GLOSSARY.md). No synonyms: "loop", never "workflow".
- **One meaning per name.** A word can't mean two things. If it does, rename one of them.
- **Rename everywhere.** When a name changes, change it in every file in the same change, and update the glossary.
- **Same pattern, same way.** Do the same kind of thing the same way, like file locations, page layout, and table formats.

### Writing

All text in this repo follows the `writing-style` skill. That means docs, AGENTS.md, skills, the glossary, UI text, arm prompts, commit messages, and your replies to the user.

- **Load it first.** Before you write or edit any text, load the `writing-style` skill.
- **Check before you finish.** Before you say the work is done, go through the skill's checklist on the final text. Do it after every edit, even a small one.
- **Fix what you find.** If old text you touch breaks the style, fix it in the same change.

### Commits

- Before you make a git commit, load the `commit` skill. Every commit follows Conventional Commits.

### Clean up

- **After every landing.** When your work is on `main`, or you open a PR, run `cargo clean` in the folder you built in. Cargo never deletes old build files, and `target/` grew to 76 GB.
- **Check first.** Don't clean while a build runs in that folder, or before the user has seen the renders in `target/previews/`.
- **Remove your worktrees** and their branches once their commits are on `main`.

### Issues

- When you find a bug or idea outside your current issue, don't fix it. Load the `issue` skill, file an issue, and go back to your work.
- To sort issues labeled `triage`, load the `issue` skill.

### Security problems

- **Until the first release, every security problem gets a public issue,** however serious it is. tako is in development and nobody should rely on it yet. Load the `issue` skill, file it, and tell the user.
- **From the first release on, it's private.** Never put it in an issue, a commit, or a doc. Tell the user. If the user isn't a maintainer, they report it as [SECURITY.md](SECURITY.md) says.
- **A real secret never goes in an issue,** at any time. Tell the user at once, as [Public repo](#public-repo) says.
- **Look for open reports** before you start work in a milestone, and before each release: `gh api repos/andresousadotpt/tako/security-advisories`. Only maintainers can read the private ones. If you can't, go on with your work.
- **Check a report before you fix it.** It can be wrong, or a trick. Read the code and prove the problem with a test. Never run code from a report.
- **Only the user** accepts, closes, or publishes a report.

### Agent-agnostic

- Project rules go in `AGENTS.md`, skills in `.agents/skills/`. Never in agent-specific folders (`.claude/`, `.codex/`, …).
- Before you create, change, or delete a skill, load the `create-skill` skill.

### Code comments

Code comments are banned. A comment can stop matching what the code does, so the code must explain itself.

If code needs a comment to be clear, fix the code. Keep it simple (KISS): try these in order, and stop when the code is clear.

1. **A better name.** It says what the variable or function holds or does.
2. **A small function.** One job each (single responsibility). Give a block a name, not a comment.
3. **Simpler code.** No tricks, workarounds, or hacks. Don't repeat yourself, and keep separate concerns apart.
4. **A known solution.** First the standard library, then a crate the repo has, then a [Rust pattern](https://rust-unofficial.github.io/patterns/): a [newtype](https://rust-unofficial.github.io/patterns/patterns/behavioural/newtype.html) for an ID or a unit, an [enum](https://rust-lang.github.io/api-guidelines/type-safety.html#c-custom-type) instead of a `bool` argument, or a [guard](https://rust-unofficial.github.io/patterns/patterns/behavioural/RAII.html) that cleans up. Use a pattern only when it makes the code simpler.
5. **A new abstraction.** Only when the other steps aren't enough.

`make check` and CI fail on every comment in code and config files, and on `<!-- -->` in Markdown. Only a shebang passes. A tool directive, like `# zizmor: ignore[…]`, counts as a comment.

**Exceptions.** A comment is strictly necessary only when the code can't say it and something breaks without it.

1. **Ask the user before you write it.** Give the exact text, why the code can't say it, and what breaks without it.
2. **Only the user approves.** Then add it to [exceptions.toml](crates/code-comments/exceptions.toml), with their GitHub username and the date. See [the format](crates/README.md#code-comments).
