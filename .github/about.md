# .github

GitHub settings for this repo.

| Path                                             | What's in it                                                                                                                                                                                                                                                                            |
| ------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [ISSUE_TEMPLATE/](ISSUE_TEMPLATE/)               | One issue form per type: Bug, Feature, Task, Spike, Docs, Test. Plus Crash, a Bug form that **Send** fills in from a crash report. Each adds the `triage` label                                                                                                                         |
| [workflows/check.yml](workflows/check.yml)       | Checks for PRs and `main`: `make check`, `make test-e2e`, `cargo build --locked`, `make check-speed`, the language server tests, and the previews on macOS, `cargo check` on Linux, and zizmor on every workflow. The docs site too: its tests, and a build that fails on a broken link |
| [workflows/pages.yml](workflows/pages.yml)       | Build the docs site and publish it on GitHub Pages, on each push to `main` that changes a doc or the site                                                                                                                                                                               |
| [workflows/actions.lock](workflows/actions.lock) | The commit of every action the workflows use. Made with `gh actions-lock`                                                                                                                                                                                                               |
| [dependabot.yml](dependabot.yml)                 | Weekly updates for actions, crates, Prettier, TypeScript for the language server tests, and the docs site's packages, 7 days after each release. Not for the tree-sitter grammars: they keep the versions gpui-component has                                                            |
| [CODEOWNERS](CODEOWNERS)                         | Names the owner for files that need their review, like CI, dependencies, ADRs, mockups, agent instructions, and code for permissions, secrets, and deleting data                                                                                                                        |

Agents file and sort issues with the [`issue` skill](../.agents/skills/issue/SKILL.md). CI rules are in [ADR 0011](../docs/adrs/0011-ci-security.md).

## PR checks

The checks run when a PR has the `run-ci` label. Without it, they show as skipped, and `gate` fails. [CONTRIBUTING.md](../CONTRIBUTING.md#pull-requests) says who adds it. They also run on each push to `main`.

| Job                | Runner         | What it runs                                                                                                                                                                                                       |
| ------------------ | -------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `changes`          | `ubuntu-24.04` | [has-code-changes.sh](../scripts/has-code-changes.sh): does the push or PR change more than docs, designs, and the docs site?                                                                                      |
| `docs`             | `ubuntu-24.04` | `make check-md check-comments`, when only docs, designs, or the docs site change                                                                                                                                   |
| `rust`             | `macos-15`     | `make check`, then `make test-e2e`, then `cargo build --workspace --locked`                                                                                                                                        |
| `speed`            | `macos-15`     | `make check-speed` with a real window                                                                                                                                                                              |
| `language-servers` | `macos-15`     | `make install-language-servers check-language-servers test-language-servers`: `takod` and the editor's keys with the real rust-analyzer and TypeScript 7. Then `make test-git-lfs`: a push with the real `git-lfs` |
| `previews`         | `macos-15`     | `make previews`. The pictures stay with the run for 14 days                                                                                                                                                        |
| `site`             | `ubuntu-24.04` | `make check-site`: the docs site's tests and build, for every change                                                                                                                                               |
| `linux`            | `ubuntu-24.04` | `make check-linux`: `cargo check` on `takod`, the CLI, and `tako-protocol` for Linux                                                                                                                               |
| `workflows`        | `ubuntu-24.04` | `make check-workflows`: zizmor with online audits                                                                                                                                                                  |
| `gate`             | `ubuntu-24.04` | Fails without the `run-ci` label, or when a job above didn't pass. A job the change doesn't need may be skipped                                                                                                    |

**A change to only docs, designs, or the docs site skips the four Mac jobs,** the slow ones. That's a change to only `docs/`, `design/`, `site/`, and the Markdown files at the top of the repo.

**`site` runs for every change,** because a file anywhere in the repo can break a link. It also fails when a Markdown file is neither on the site nor on its list of files left out.

**A newer run cancels the PR's older one,** so old commits don't hold Mac runners. A push or adding `run-ci` starts a newer run. Adding any other label cancels nothing. Runs on `main` are never canceled.

Run the same checks on your Mac:

```sh
make check
make check-site
make test-e2e
make test-language-servers
make test-git-lfs
make previews
make check-linux
make check-speed
GH_TOKEN=$(gh auth token) make check-workflows
```

## Docs site

[pages.yml](workflows/pages.yml) has two jobs, so code from npm never runs with a token that can write ([ADR 0011](../docs/adrs/0011-ci-security.md)):

| Job      | Token                         | What it does                                               |
| -------- | ----------------------------- | ---------------------------------------------------------- |
| `build`  | Reads the repo                | `make check-site`, then uploads the site as an artifact    |
| `deploy` | Writes to Pages, nothing else | Publishes that artifact, in the `github-pages` environment |

- **It runs only on `main`.** To publish again without a push: `gh workflow run pages.yml`.
- **The repo's setting:** Settings › Pages › Source is **GitHub Actions**.

## Change an action

Workflows name each action by its full version tag, like `actions/checkout@v7.0.1`. `actions.lock` holds the commit for that tag. GitHub runs the locked commit and checks that it lives in the action's own repo.

1. Install the extension once: `gh extension install github/gh-actions-lock`.
2. Edit the `uses:` line.
3. Run `gh actions-lock` and commit `actions.lock` with the workflow.

Dependabot updates the tag and the lockfile entry in the same PR.
