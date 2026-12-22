# Scripts

What the `make` targets run. Start them with `make`, not by hand.

| Script                           | Target             | Job                                                                                                                                          |
| -------------------------------- | ------------------ | -------------------------------------------------------------------------------------------------------------------------------------------- |
| [check-speed.sh](check-speed.sh) | `make check-speed` | Check the release build against the [speed budget](../docs/adrs/README.md#speed-budget)                                                      |
| [sign-app.sh](sign-app.sh)       | `make run-app`     | Sign the development app ad hoc, with the Hardened Runtime. It uses no certificate ([TDD 0016](../docs/tdds/0016-terminal.md#the-app-check)) |
