# 0022 Model engine: ONNX Runtime through ort

**Status:** Accepted · 2026-12-26

## Context

[Search by meaning](../tdds/0018-settings.md#search-by-meaning) runs a small model on your Mac: Qwen3-Embedding-0.6B, as an ONNX file ([ADR 0005](0005-storage-search.md#embeddings)). Something has to run it. [Dictation](0007-dictation.md) will need the same later.

- The `ort` crate connects Rust to ONNX Runtime, Microsoft's engine.
- By default, its build downloads a ready-made ONNX Runtime from pyke, the maker of `ort`. tako would ship a file that pyke built and hosts.
- The model takes 0.7 GB of memory once loaded, and more while it reads files. `takod` and the app together may use 200 MB ([speed budget](README.md#speed-budget)).

## Decision

@andresousadotpt decided on 2026-12-26: run models with `ort` 2.0.0-rc.15 and **Microsoft's own release** of ONNX Runtime 1.31.1, in a process of their own.

- **The engine file:** `libonnxruntime.dylib` from Microsoft's GitHub release. Its SHA-256 is in the repo, and the build stops when it differs. The release build signs it and puts it in `tako.app/Contents/Frameworks/`.
- **No download from pyke.** tako turns off `ort`'s `download-binaries`, and uses `load-dynamic`.
- **A process of its own,** `tako-model`. `takod` starts it when there's work, and it quits after 1 minute without any. Its memory goes back to macOS, and a crash in the engine can't end `takod` or your arms.
- **Little CPU:** two threads, at low priority.
- **Signing.** Under the Hardened Runtime, macOS loads only libraries that Apple or the same team signed. So the release signs the engine with tako's Developer ID, before `tako-model`. A dev build has no team, so `scripts/copy-build.sh` signs only `tako-model` without the Hardened Runtime. tako never adds `disable-library-validation`.
- **CPU only.** Core ML was slower ([ADR 0005](0005-storage-search.md#spike-results)).

Measured on 2026-12-26 on an Apple M4 Pro with 24 GB, macOS 26.5.1, and other work running. The sample is 12 chunks of tako's repo, one run each after a warm-up, with the `int8` file:

| Setup                              | Chunks per second | Embed a query | CPU cores in use | tako's repo, worked out |
| ---------------------------------- | ----------------- | ------------- | ---------------- | ----------------------- |
| 1 thread                           | 0.98              | 56 ms         | 1.0              | 32 min                  |
| **2 threads**                      | **1.65**          | **35 ms**     | **1.9**          | **19 min**              |
| 4 threads                          | 2.18              | 26 ms         | 3.2              | 14 min                  |
| 2 threads, macOS's background mode | 0.25              | 170 ms        | 1.6              | 2 h                     |
| 2 threads, **Microsoft's** engine  | 1.65              | 34 ms         | Not measured     | 19 min                  |

- **Microsoft's file is as fast as pyke's.** The other rows ran with pyke's.
- **Memory:** 0.7 GB once loaded, 1.5 GB after the sample, and 1.7 GB at the highest point.

## Options

| Option                               | Verdict                                                                                        |
| ------------------------------------ | ---------------------------------------------------------------------------------------------- |
| **`ort` with Microsoft's release**   | **Chosen.** The model is measured with it, and what tako ships comes from the engine's maker   |
| `ort` with pyke's ready-made file    | No: one more party builds and hosts what tako ships. Same speed                                |
| ONNX Runtime built from source by us | Not now: a long C++ build in each release. It's the fallback if Microsoft stops its macOS file |
| Inside `takod`                       | No: the engine keeps its memory, and a crash in it would end your arms                         |
| `candle` or `llama.cpp`              | Not measured. They need the model in another format, and dictation already depends on `ort`    |

## Consequences

- **Good:** search by meaning costs nothing until you turn it on, and its memory is free again a minute after the last use.
- **Good:** `takod` gets no C++ code.
- **Cost:** `tako.app` grows by 45 MB.
- **Cost:** the first search after a pause waits about 0.5 s for the model. Keyword hits don't wait for it.
- **Risk:** `ort` 2.0 is still a release candidate. tako pins the exact version, and only `tako-model` uses it.
- **Risk:** a workspace can hold only one version of `ort`. [ADR 0007](0007-dictation.md) pins rc.12 for `transcribe-rs` 0.3.12, which doesn't build with rc.15. Dictation then needs a newer `transcribe-rs`, or calls `ort` itself. ADR 0007 names that fallback already.

## Sources

- ort 2.0.0-rc.15: https://crates.io/crates/ort/2.0.0-rc.15
- ONNX Runtime 1.31.1, Microsoft's release: https://github.com/microsoft/onnxruntime/releases/tag/v1.31.1
- transcribe-rs 0.3.12, needs `ort` ^2.0.0-rc.12: https://crates.io/crates/transcribe-rs/0.3.12
