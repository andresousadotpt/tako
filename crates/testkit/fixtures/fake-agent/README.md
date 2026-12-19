# Fake agent scripts

Scripts for `fake-agent`, the test agent that speaks ACP. [TDD 0004](../../../../docs/tdds/0004-tests.md#fake-agent) lists the steps.

| Script                                               | What it does                                                                                            |
| ---------------------------------------------------- | ------------------------------------------------------------------------------------------------------- |
| [every-step.yaml](every-step.yaml)                   | One turn with each step: text, a tool call, a permission prompt, `usage_update`, a handoff, and the end |
| [rate-limit.yaml](rate-limit.yaml)                   | Ends the turn with a rate-limit error and a reset time                                                  |
| [rate-limit-no-reset.yaml](rate-limit-no-reset.yaml) | Ends the turn with a rate-limit error and no reset time                                                 |
| [wrong-answer.yaml](wrong-answer.yaml)               | Expects `reject_once` for a permission prompt, so a test can answer something else                      |
| [out-of-order.yaml](out-of-order.yaml)               | Expects `session/new` first, so `initialize` fails the script                                           |
