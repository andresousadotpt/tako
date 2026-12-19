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
| Learner model                       | `~/.tako`, as Markdown and JSON                 | Source |
| FSRS review logs                    | `~/.tako`, one JSONL file per repo, append only | Source |
| SQLite, tantivy, and vector indexes | `~/Library/Caches/tako`, `$XDG_CACHE_HOME/tako` | Cache  |

- Review logs are source data. FSRS needs the full history to schedule your practice, so they never live only in SQLite.
- A practice item with no repo, like one about OAuth, logs its reviews in `~/.tako/practice/reviews.jsonl` ([TDD 0003](../tdds/0003-storage.md#tako)).
- Indexes sit in the OS cache folder. Backups and sync tools skip them, and a synced SQLite file can't break.
- The folder is named `tako`, not the bundle ID, so it has the same name on macOS and Linux. The cask's `zap` removes it ([0008](0008-release.md#the-cask)).

| Part                    | Choice                                                                                                                               |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| Database                | **SQLite** through `rusqlite`, bundled with the app. One writer and many readers. Migrations with `rusqlite_migration`               |
| Notes and memory search | **FTS5**, SQLite's full-text search                                                                                                  |
| Code search             | **tantivy**, a keyword search engine (BM25)                                                                                          |
| Vectors                 | **Optional.** `usearch`, a fast vector index, in its own file. Small int8 vectors save memory. tako merges them with keyword results |
| Embedding model         | **Optional.** **Qwen3-Embedding-0.6B**, local. Or your own provider's API, the one cloud path. See below                             |
| Code chunks             | tree-sitter, cut at functions and classes, with the symbol name and path on each chunk                                               |
| Freshness               | `ignore` to walk, `notify` to watch, `blake3` to hash. Re-index only chunks whose hash changed                                       |
| Markdown                | `pulldown-cmark` and `comrak` to parse notes for the index. You edit notes in the editor from [0004](0004-code-views.md)             |
| Frontmatter             | Split on the `---` lines ourselves. Parse YAML with `serde-saphyr`                                                                   |
| FSRS                    | `fsrs` 7 (fsrs-rs). Review logs in JSONL files, copied into SQLite for speed                                                         |
| Graph data              | `petgraph`, clustered in Rust. Layout and drawing in [0001](0001-app-shell.md)                                                       |

### Grep first, embeddings second

Arms get fast keyword search and grep first. Claude Code chose agentic grep over embeddings. Cursor and Continue dropped or reduced their embedding indexes and moved to grep. Sourcegraph moved to BM25. So embeddings are only for the knowledge library and the brain map, where meaning across hundreds of repos matters. They're off until you turn them on.

### Embeddings

- **Model: Qwen3-Embedding-0.6B.** Apache-2.0, and anyone can download it. The official repo has no ONNX files, so tako uses the `onnx-community` ONNX version. tako keeps a copy on its own GitHub release and checks its SHA-256 hash, like the dictation model ([0007](0007-dictation.md)).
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
- **Cost:** two copies of the review logs: the files and SQLite. tako writes the file first.
- **Risk:** the ONNX version of Qwen3-Embedding is a community conversion, not Qwen's own. Our hash check catches a changed file. Fallback: convert it ourselves.

## Open

- **Embedding speed.** Measure it on Apple Silicon ourselves. No trusted numbers exist.
- **Check again later.** sqlite-vec's fast index and turso 1.0. Either could simplify this stack.

## Sources

- turso: https://github.com/tursodatabase/turso
- sqlite-vec releases: https://github.com/asg017/sqlite-vec/releases
- LanceDB search: https://docs.lancedb.com/search
- Qwen3-Embedding-0.6B, Apache-2.0, not gated (read 2026-12-18): https://huggingface.co/Qwen/Qwen3-Embedding-0.6B
- Qwen3-Embedding-0.6B in ONNX (read 2026-12-18): https://huggingface.co/onnx-community/Qwen3-Embedding-0.6B-ONNX
- EmbeddingGemma, gated, Gemma license (read 2026-12-18): https://huggingface.co/google/embeddinggemma-300m
- Code embedding scores: https://arxiv.org/html/2508.21290v1
- Cursor on semantic search: https://cursor.com/blog/semsearch
- Cursor moves to grep: https://forum.cursor.com/t/what-do-you-think-about-cursor-removing-the-codebase-indexing-settings/165899
- Continue drops `@Codebase`: https://docs.continue.dev/reference/deprecated-codebase
- Sourcegraph and BM25F: https://sourcegraph.com/blog/keeping-it-boring-and-relevant-with-bm25f
- serde_yml status: https://docs.rs/serde_yml/0.0.13
- fsrs-rs: https://github.com/open-spaced-repetition/fsrs-rs/releases
