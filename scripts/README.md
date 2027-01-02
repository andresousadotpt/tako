# Scripts

What the `make` targets and CI run. Start them with `make`, not by hand.

| Script                                                 | Target                                            | Job                                                                                                                                                                |
| ------------------------------------------------------ | ------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| [check-speed.sh](check-speed.sh)                       | `make check-speed`                                | Check the release build against the [speed budget](../docs/adrs/README.md#speed-budget)                                                                            |
| [typing-samples.sh](typing-samples.sh)                 | `make check-speed`, `make check-typing`           | Write the sample files the typing measure opens ([TDD 0012](../docs/tdds/0012-editor.md#speed))                                                                    |
| [has-code-changes.sh](has-code-changes.sh)             | None: the `changes` job in CI                     | Say if more than docs, designs, and the docs site changed since a commit ([PR checks](../.github/about.md#pr-checks))                                              |
| [last-checked-commit.sh](last-checked-commit.sh)       | None: the `changes` job in CI                     | Say which commit on `main` passed its checks last, or `none` ([PR checks](../.github/about.md#pr-checks))                                                          |
| [check-language-servers.sh](check-language-servers.sh) | `make check-language-servers`                     | Fail unless the `PATH` has the pinned rust-analyzer and TypeScript ([TDD 0004](../docs/tdds/0004-tests.md#ci))                                                     |
| [copy-build.sh](copy-build.sh)                         | `make run-takod`, `make run-app`, `make notifier` | Copy programs from a build folder to a private folder, and sign them ad hoc with the Hardened Runtime ([TDD 0016](../docs/tdds/0016-terminal.md#the-private-copy)) |
| [notifier-app.sh](notifier-app.sh)                     | None: `copy-build.sh`                             | Put the notifier in its app, `tako Notifier.app`, with its icon ([TDD 0033](../docs/tdds/0033-notifier.md#who-posts))                                              |
