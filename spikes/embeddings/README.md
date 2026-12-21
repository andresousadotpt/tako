# Embeddings spike

Measures Qwen3-Embedding-0.6B on Apple Silicon through the `ort` crate, on the CPU and on Core ML ([#74](https://github.com/andresousadotpt/tako/issues/74)). The results are in [ADR 0005](../../docs/adrs/0005-storage-search.md#spike-results).

## Run it

Get the model. It's 6.3 GB, from a pinned revision, and the script checks each file against [model.sha256](model.sha256):

```sh
./fetch-model.sh "$TMPDIR/embedding-model"
```

Then run a command on a repo:

```sh
cargo run --release --locked -- --model-folder "$TMPDIR/embedding-model" bench ~/repos/api
```

| Command       | What it reports                                                                                                   |
| ------------- | ----------------------------------------------------------------------------------------------------------------- |
| `chunks REPO` | The repo's files, chunks, and tokens                                                                              |
| `bench REPO`  | Load time, time per query, chunks per second on a sample, and memory                                              |
| `check REPO`  | Whether the vectors are right: the model card's scores, related and unrelated texts, and the distance from `fp32` |
| `index REPO`  | The time to embed the whole repo, then the best hits for a few searches                                           |
| `placement`   | How many operators run on Core ML and on the CPU                                                                  |

Options go before the command:

- `--quantization`: `fp32`, `fp16`, `int8`, `uint8`, `q4`, or `q4f16`.
- `--provider`: `cpu`, `coreml-all`, `coreml-gpu`, or `coreml-neural-engine`.
- `--fixed-shape 1x512`: always one text of 512 tokens. Shorter texts get padding, longer ones are cut. The Neural Engine needs a fixed size.
- `--coreml-cache FOLDER`: where to keep the compiled Core ML model. Use a new folder for each set of options.
- `--report FILE`: write the report to a file. Core ML prints its own messages to the terminal.

## How it works

- **Chunks** are cut like `takod` cuts them: 60-line windows ([TDD 0003](../../docs/tdds/0003-storage.md#chunks)). The path is the first line of each chunk.
- **Vectors** follow the model card: the last token's output, scaled to length 1. A query gets the model's instruction in front, a chunk doesn't.
- **Memory** is macOS's physical footprint, the number Activity Monitor shows.
- **`ort` picks Core ML by itself** on a Mac. The CPU runs turn that off with `AutoDevicePolicy::PreferCPU`.
