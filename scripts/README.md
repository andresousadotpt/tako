# Scripts

What the `make` targets run. Start them with `make`, not by hand.

| Script                           | Target                           | Job                                                                                                                                                                |
| -------------------------------- | -------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| [check-speed.sh](check-speed.sh) | `make check-speed`               | Check the release build against the [speed budget](../docs/adrs/README.md#speed-budget)                                                                            |
| [copy-build.sh](copy-build.sh)   | `make run-takod`, `make run-app` | Copy programs from a build folder to a private folder, and sign them ad hoc with the Hardened Runtime ([TDD 0016](../docs/tdds/0016-terminal.md#the-private-copy)) |
