# Sample tasks

Task files with the data of the mockups, for tests and `make previews`. `tako_testkit::sample_task(name)` reads one. [TDD 0014](../../../../docs/tdds/0014-plan-compare.md#data) explains the fields.

| Sample                                 | What it holds                                                                                                                      |
| -------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| [plan-waiting.yaml](plan-waiting.yaml) | A plan that waits for you, as in [screen 10](../../../../design/previews/ship-a-feature/10-plan.png), without the step being added |
| [plan-running.yaml](plan-running.yaml) | A plan you approved, with step 3 of 4 running, as in [screen 1](../../../../design/previews/ship-a-feature/1-workspace.png)        |
| [compare-open.yaml](compare-open.yaml) | An open compare with one surprise and two pins, as in [screen 2](../../../../design/previews/ship-a-feature/2-compare.png)         |

To see one in tako, put it in a tako home as `sessions/retry/task-1.yaml`, next to a session file `sessions/retry.yaml`.
