# .github

GitHub settings for this repo.

| Path                                             | What's in it                                                                                                                                                            |
| ------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [ISSUE_TEMPLATE/](ISSUE_TEMPLATE/)               | One issue form per type: Bug, Feature, Task, Spike, Docs, Test. Plus Crash, a Bug form that **Send** fills in from a crash report. Each adds the `triage` label         |
| [workflows/check.yml](workflows/check.yml)       | Checks for PRs and `main`: `make check`, `make test-e2e`, `cargo build --locked`, and `make check-speed` on macOS, `cargo check` on Linux, and zizmor on every workflow |
| [workflows/actions.lock](workflows/actions.lock) | The commit of every action the workflows use. Made with `gh actions-lock`                                                                                               |
| [dependabot.yml](dependabot.yml)                 | Weekly updates for actions, crates, and Prettier, 7 days after each release                                                                                             |
| [CODEOWNERS](CODEOWNERS)                         | The owner reviews every change to `workflows/` and to `CODEOWNERS`                                                                                                      |

Agents file and sort issues with the [`issue` skill](../.agents/skills/issue/SKILL.md). CI rules are in [ADR 0011](../docs/adrs/0011-ci-security.md).

## PR checks

The checks run when a PR has the `run-ci` label. Without it, they show as skipped. They also run on each push to `main`.

| Job         | Runner         | What it runs                                                                                                  |
| ----------- | -------------- | ------------------------------------------------------------------------------------------------------------- |
| `changes`   | `ubuntu-24.04` | [has-code-changes.sh](../scripts/has-code-changes.sh): does the push or PR change more than docs and designs? |
| `docs`      | `ubuntu-24.04` | `make check-md check-comments`, when only docs or designs change                                              |
| `rust`      | `macos-15`     | `make check`, then `make test-e2e`, then `cargo build --workspace --locked`                                   |
| `speed`     | `macos-15`     | `make check-speed` with a real window                                                                         |
| `linux`     | `ubuntu-24.04` | `make check-linux`: `cargo check` on `takod`, the CLI, and `tako-protocol` for Linux                          |
| `workflows` | `ubuntu-24.04` | `make check-workflows`: zizmor with online audits                                                             |

**A change to only docs or designs skips `rust` and `speed`,** the two slow jobs. That's a change to only `docs/`, `design/`, and the Markdown files at the top of the repo.

Run the same checks on your Mac:

```sh
make check
make test-e2e
make check-linux
make check-speed
GH_TOKEN=$(gh auth token) make check-workflows
```

## Change an action

Workflows name each action by its full version tag, like `actions/checkout@v7.0.1`. `actions.lock` holds the commit for that tag. GitHub runs the locked commit and checks that it lives in the action's own repo.

1. Install the extension once: `gh extension install github/gh-actions-lock`.
2. Edit the `uses:` line.
3. Run `gh actions-lock` and commit `actions.lock` with the workflow.

Dependabot updates the tag and the lockfile entry in the same PR.
