# Shipped loops

The [default loops](../../../docs/loops/README.md) that tako ships. `takod` builds them in, so they're read only. Your own loop file with the same `name` wins ([ADR 0024](../../../docs/adrs/0024-arm-and-loop-files.md#which-file-wins)).

| File                           | For                             |
| ------------------------------ | ------------------------------- |
| [feature.yaml](feature.yaml)   | Building something new          |
| [debug.yaml](debug.yaml)       | An error or a bug               |
| [refactor.yaml](refactor.yaml) | An area you know well           |
| [urgent.yaml](urgent.yaml)     | A hotfix                        |
| [research.yaml](research.yaml) | A question                      |
| [explore.yaml](explore.yaml)   | A new codebase                  |
| [learning.yaml](learning.yaml) | A session only for learning     |
| [socratic.yaml](socratic.yaml) | A bug you want to find yourself |

Each file needs a row in `LOOP_FILES`, in `src/definitions/shipped.rs`. The stages are a first version. #45 and #46 try them on real agents.
