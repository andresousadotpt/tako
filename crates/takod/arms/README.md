# Shipped arms

The nine [default arms](../../../docs/product/arms.md#default-arms) that tako ships. `takod` builds them in, so they're read only. Your own arm file with the same `name` wins ([ADR 0024](../../../docs/adrs/0024-arm-and-loop-files.md#which-file-wins)).

| File                               | Its job                                                 |
| ---------------------------------- | ------------------------------------------------------- |
| [splitter.yaml](splitter.yaml)     | Breaks the task into steps                              |
| [reader.yaml](reader.yaml)         | Looks inside the repo                                   |
| [researcher.yaml](researcher.yaml) | Looks outside the repo                                  |
| [writer.yaml](writer.yaml)         | Writes the code                                         |
| [tester.yaml](tester.yaml)         | Writes and runs the tests                               |
| [reviewer.yaml](reviewer.yaml)     | Reviews the diff                                        |
| [skeptic.yaml](skeptic.yaml)       | Tries to break the change                               |
| [coach.yaml](coach.yaml)           | Asks the learning questions                             |
| [scribe.yaml](scribe.yaml)         | Writes practice items and changes for the learner model |

Each file needs a row in `ARM_FILES`, in `src/definitions/shipped.rs`. The prompts are a first version. #45 and #46 try them on real agents.
