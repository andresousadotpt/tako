# 0005 Storage, search, and embeddings

**Status:** Accepted · 2026-12-18

## Context

`~/.tako` is the one source of truth: plain files you own. See [Where files live](../product/sessions.md#where-files-live). On top of the files, tako needs fast search over:

- thousands of [notes](../learning/notes.md),
- [bot memory](../product/bots/memory.md),
- the [knowledge library](../product/workspace.md#knowledge-library): hundreds of repos.

It also schedules [practice items](../learning/practice.md#scheduling) with FSRS and lays out the [brain map](../learning/model.md#brain-map). Everything stays local, unless you choose a cloud embedding provider.

## Decision

**Files first. Indexes are a cache.** Delete an index and tako rebuilds it from the files.

### Files and cache

| What                                | Where                                           | Kind   |
| ----------------------------------- | ----------------------------------------------- | ------ |
| Notes, bot memory, practice items   | `~/.tako`, as Markdown and YAML                 | Source |
| Learner model                       | `~/.tako`, as Markdown, JSON, and JSONL         | Source |
| FSRS review logs                    | `~/.tako`, one JSONL file per repo, append only | Source |
| SQLite, tantivy, and vector indexes | `~/Library/Caches/tako`, `$XDG_CACHE_HOME/tako` | Cache  |

- Review logs are source data. FSRS needs the full history to schedule your practice, so they never live only in SQLite.
- A practice item with no repo, like one about OAuth, logs its reviews in `~/.tako/practice/reviews.jsonl` ([TDD 0003](../tdds/0003-storage.md#tako)).
- Indexes sit in the OS cache folder. Backups and sync tools skip them, and a synced SQLite file can't break.
- The folder is named `tako`, not the bundle ID, so it has the same name on macOS and Linux. The cask's `zap` removes it ([0008](0008-release.md#the-cask)).

| Part                    | Choice                                                                                                                                                |
| ----------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| Database                | **SQLite** through `rusqlite`, bundled with the app. One writer and many readers. Migrations with `rusqlite_migration`                                |
| Notes and memory search | **FTS5**, SQLite's full-text search                                                                                                                   |
| Code search             | **tantivy**, a keyword search engine (BM25)                                                                                                           |
| Vectors                 | **Optional.** Small int8 vectors in their own SQLite file, with no vector index. Hits by meaning come after the keyword hits. See [Changes](#changes) |
| Embedding model         | **Optional.** **Qwen3-Embedding-0.6B**, local. Or your own provider's API, the one cloud path. See below                                              |
| Code chunks             | tree-sitter, cut at functions and classes, with the symbol name and path on each chunk                                                                |
| Freshness               | `ignore` to walk, `notify` to watch, `blake3` to hash. Re-index only chunks whose hash changed                                                        |
| Markdown                | `pulldown-cmark` and `comrak` to parse notes for the index. You edit notes in the editor from [0004](0004-code-views.md)                              |
| Frontmatter             | Split on the `---` lines ourselves. Parse YAML with `serde-saphyr`                                                                                    |
| FSRS                    | `fsrs` 7 (fsrs-rs). Review logs in JSONL files. `takod` reads them into memory when it starts                                                         |
| Graph data              | `petgraph`, clustered in Rust. Layout and drawing in [0001](0001-app-shell.md)                                                                        |

### Grep first, embeddings second

Arms get fast keyword search and grep first. Claude Code chose agentic grep over embeddings. Cursor and Continue dropped or reduced their embedding indexes and moved to grep. Sourcegraph moved to BM25. So embeddings are only for the knowledge library and the brain map, where meaning across hundreds of repos matters. They're off until you turn them on.

### Embeddings

- **Model: Qwen3-Embedding-0.6B.** Apache-2.0, and anyone can download it. The official repo has no ONNX files, so tako uses the `onnx-community` ONNX version. tako keeps a copy on its own GitHub release and checks its SHA-256 hash, like the dictation model ([0007](0007-dictation.md)). [assets/models/](../../assets/models/README.md) lists the files.
- **You turn it on one repo at a time.** It's off by default. The model is fast enough to search and to keep a repo's vectors current, but too slow to embed hundreds of repos in one go. See the [spike results](#spike-results).
- **Model file:** `int8`, a 0.6 GB download. It takes 0.7 GB of memory once loaded, against 1.9 GB for `fp32`. The cost: it finds the same nearest chunk as `fp32` for 26 of 32 test chunks.
- **Memory:** while the model is loaded, tako may go over the 200 MB of the [speed budget](README.md#speed-budget). It loads the model only when it needs it.
- **Each vector records its model.** If you change the model, tako embeds everything again. It never mixes vectors from two models.
- **Your own provider's API** sends your notes and code to that provider. It's the only part of tako that does. tako warns you when you turn it on, and [Privacy and data](../product/settings.md#privacy-and-data) lists it.

### Brain map without embeddings

Embeddings are off by default, so the brain map can't depend on them. The Scribe tags each note and area with its concepts, like `oauth` or `retry`. Concepts and [bridges](../learning/model.md#two-views) link through shared tags. Embeddings, when on, find more bridges.

## Options

| Area     | Options looked at                      | Why not                                                                                                                                           |
| -------- | -------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------- |
| Database | sqlx, turso (Limbo), libsql            | sqlx adds async overhead. turso isn't 1.0. turso replaces libsql                                                                                  |
| Vectors  | sqlite-vec, LanceDB, hnsw_rs           | sqlite-vec has no stable fast index yet. It checks every vector: fine for notes, too slow for millions of chunks. LanceDB is a good second choice |
| YAML     | serde_yaml, serde_yml                  | Both are deprecated or unmaintained                                                                                                               |
| Models   | jina-code-embeddings, nomic-embed-code | jina is CC-BY-NC-4.0, so no commercial use. nomic is about 7B, too big                                                                            |
| Models   | EmbeddingGemma-300m                    | Gated: you must sign in and wait for approval. Gemma terms, not an open-source license                                                            |

## Consequences

- **Good:** you can read, edit, and back up everything in `~/.tako`. Indexes can't lose data.
- **Good:** no model download until you want semantic search.
- **Good:** your practice history survives an index rebuild or a broken database.
- **Risk:** the ONNX version of Qwen3-Embedding is a community conversion, not Qwen's own. Our hash check catches a changed file. Fallback: convert it ourselves.

### Spike results

A spike on 2026-12-21 measured the model on Apple Silicon ([#74](https://github.com/andresousadotpt/tako/issues/74)). Its code is in [spikes/embeddings](../../spikes/embeddings/README.md).

**Is local search by meaning fast enough to offer? Yes, for a few repos at a time.**

- **Search:** about 25 ms to embed a query, once the model is loaded. Loading takes 0.5 s.
- **Changed code:** 0.3 to 0.4 s per chunk.
- **A new repo:** 9 min 49 s for tako's own repo, on almost five CPU cores. It has to run in the background.
- **A big library:** about 16 hours for 100 repos of that size, worked out from the run above.
- **Memory:** the smallest measured model takes 0.7 GB once loaded. The [speed budget](README.md#speed-budget) allows 200 MB for the app and `takod` together, so tako can't keep the model loaded.

How it was measured:

- **Machine:** Apple M4 Pro (8 performance and 4 efficiency cores), 24 GB of memory, macOS 26.5.1.
- **Versions:** `ort` 2.0.0-rc.15 with ONNX Runtime 1.31.0, `tokenizers` 0.23.2, Rust 1.100.1, release build. Model files from revision `c25a394` of the `onnx-community` repo.
- **Repo:** tako at `5fcce1d`: 603 files, 1,890 chunks, 884,276 tokens. Chunks are 60-line windows, like `takod` cuts them, 467 tokens on average. The limit was 1,024 tokens, and 139 chunks reached it.
- **Runs:** speeds come from 24 chunks spread over the repo, after a warm-up pass, two runs each. Query times are the median of 20 on the CPU, and of 10 on Core ML.
- **The machine wasn't idle.** Other builds ran on and off. The load average was 6 to 10 in the runs below, partly from our own runs. Runs that other builds clearly slowed down were left out. The numbers still move: `int8` gave 2.5 to 2.8 chunks per second on samples, and 3.2 over the whole repo, which started at a load of 2.5.
- **Memory** is the macOS footprint of our process, the number Activity Monitor shows.

On the CPU, one chunk at a time:

| File    | Download | Chunks per second | Embed a query | Memory loaded | Peak memory | Same nearest chunk as `fp32` |
| ------- | -------- | ----------------- | ------------- | ------------- | ----------- | ---------------------------- |
| `fp32`  | 2.4 GB   | 3.1               | 24 ms         | 1.9 GB        | 3.1 GB      | The reference                |
| `fp16`  | 1.2 GB   | 1.2               | 50 ms         | 1.0 GB        | 3.2 GB      | 32 of 32                     |
| `int8`  | 0.6 GB   | 2.6               | 26 ms         | 0.7 GB        | 1.9 GB      | 26 of 32                     |
| `q4`    | 0.9 GB   | 2.1               | 31 ms         | 1.1 GB        | 2.6 GB      | 26 of 32                     |
| `q4f16` | 0.6 GB   | 1.6               | 44 ms         | 0.8 GB        | 2.9 GB      | 25 of 32                     |

- **Bigger batches don't help.** Four chunks at a time were 9 to 15% slower, and peak memory went up to 2.4 times as high.
- **`uint8` is out.** It matched `fp32` on only 21 of 32 chunks, so we didn't time it. We didn't test `bnb4`.

Core ML works best with a fixed size, so it got 512 tokens per chunk. Longer chunks were cut, shorter ones padded. The last column is the CPU with the same limit:

| File    | Core ML may use       | Chunks per second | Embed a query | First load | Peak memory | CPU, chunks per second |
| ------- | --------------------- | ----------------- | ------------- | ---------- | ----------- | ---------------------- |
| `fp16`  | CPU and Neural Engine | 3.9               | 252 ms        | 32 s       | 0.7 GB      | 1.6                    |
| `fp16`  | Everything            | 3.7               | 266 ms        | 32 s       | 1.1 GB      | 1.6                    |
| `fp16`  | CPU and GPU           | 2.6               | 420 ms        | 7 s        | 1.8 GB      | 1.6                    |
| `fp32`  | Everything            | 3.3               | 286 ms        | 22 s       | 3.6 GB      | 4.5                    |
| `fp32`  | CPU and GPU           | 3.2               | 666 ms        | 13 s       | 3.6 GB      | 4.5                    |
| `int8`  | Everything            | 1.9               | 499 ms        | 6 s        | 2.4 GB      | 3.7                    |
| `q4f16` | Everything            | 1.7               | 579 ms        | 4 s        | 1.9 GB      | 2.1                    |

- **Core ML isn't worth it.** The best CPU file beats it, and a query takes ten times as long, padded to 512 tokens. A second run of its best setup gave 3.5 chunks per second. That setup embedded the whole repo in 8 min 56 s, but with every chunk cut at 512 tokens.
- **Most operators stay on the CPU.** Core ML takes 403 of 1,050 for `fp16`, 402 of 1,048 for `fp32`, 794 of 1,748 for `int8`, and 99 of 1,050 for `q4f16`. They come in 30 to 113 separate pieces, with CPU work between them. Attention always runs on the CPU. We didn't check whether Core ML really used the Neural Engine.
- **Without a fixed size** it's far slower: 0.7 chunks per second and 8.6 GB of memory for `fp16`, in one run on 16 chunks.
- **It fills the disk.** Core ML compiles its own copy of the model, 2.2 GB for `fp16`. With that copy, the next load takes 1 s. It also wrote a second cache under `~/Library/Caches`: 13 GB after all our runs.
- **`ort` turns Core ML on by itself** on a Mac. tako must set `AutoDevicePolicy::PreferCPU`.

The vectors are right:

- **Setup:** the last token's output, scaled to length 1, with the model's instruction in front of a query. That's what the model card says.
- **Model card example:** `fp32` gives the card's four scores to within 0.0001. `int8` is off by up to 0.05, and `q4` and `q4f16` by up to 0.10.
- **Related texts** scored above unrelated ones in all 5 test pairs, for every file. One query was in Portuguese, for Go code.
- **`int8` vectors depend on the batch.** The same chunk gets a slightly different vector alone than in a batch of 4 (cosine 0.97 on average). So tako must always embed one chunk at a time with it.

Files and license, checked again:

- **Hashes:** the SHA-256 of all nine files the spike uses matches what Hugging Face lists. They're in [model.sha256](../../spikes/embeddings/model.sha256).
- **License:** Qwen's model is Apache-2.0 and not gated. The `onnx-community` repo names Qwen's model as its base but states no license itself. Neither repo has a license file, so tako must add the Apache-2.0 text to its own copy.

## Changes

- **2026-12-26:** @andresousadotpt decided to drop `usearch`. tako compares a search with every vector, which took 0.5 ms for 20,000 of them, and 13 ms with reading them from SQLite. See [TDD 0018](../tdds/0018-settings.md#search-by-meaning).
- **2026-12-28:** @andresousadotpt decided to keep no copy of the review logs in SQLite. 20 answers a day are 7,300 lines a year, so memory holds them all. See [TDD 0023](../tdds/0023-practice.md#the-review-log).
- **2026-12-26:** @andresousadotpt decided how to run the model: [ADR 0022](0022-model-engine.md).

## Open

- **Check again later.** sqlite-vec's fast index and turso 1.0. Either could simplify this stack.

## Sources

- turso: https://github.com/tursodatabase/turso
- sqlite-vec releases: https://github.com/asg017/sqlite-vec/releases
- LanceDB search: https://docs.lancedb.com/search
- Qwen3-Embedding-0.6B, Apache-2.0, not gated (read 2026-12-18): https://huggingface.co/Qwen/Qwen3-Embedding-0.6B
- Qwen3-Embedding-0.6B in ONNX (read 2026-12-18): https://huggingface.co/onnx-community/Qwen3-Embedding-0.6B-ONNX
- Qwen3-Embedding-0.6B model card at `97b0c61`: pooling, instruction, example scores, and license (read 2026-12-21): https://huggingface.co/Qwen/Qwen3-Embedding-0.6B/blob/97b0c614be4d77ee51c0cef4e5f07c00f9eb65b3/README.md
- The ONNX files the spike ran, at `c25a394` (read 2026-12-21): https://huggingface.co/onnx-community/Qwen3-Embedding-0.6B-ONNX/tree/c25a394dd583836952667c12f008335071b3f43d
- `ort` 2.0.0-rc.15, `with_auto_device` picks Core ML on macOS (read 2026-12-21): https://docs.rs/crate/ort/2.0.0-rc.15/source/src/session/builder/impl_options.rs
- EmbeddingGemma, gated, Gemma license (read 2026-12-18): https://huggingface.co/google/embeddinggemma-300m
- Code embedding scores: https://arxiv.org/html/2508.21290v1
- Cursor on semantic search: https://cursor.com/blog/semsearch
- Cursor moves to grep: https://forum.cursor.com/t/what-do-you-think-about-cursor-removing-the-codebase-indexing-settings/165899
- Continue drops `@Codebase`: https://docs.continue.dev/reference/deprecated-codebase
- Sourcegraph and BM25F: https://sourcegraph.com/blog/keeping-it-boring-and-relevant-with-bm25f
- serde_yml status: https://docs.rs/serde_yml/0.0.13
- fsrs-rs: https://github.com/open-spaced-repetition/fsrs-rs/releases
