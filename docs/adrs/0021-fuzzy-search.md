# 0021 Fuzzy search: frizbee

**Status:** Accepted · 2026-12-21

## Context

The [command palette](../tdds/0013-command-palette.md) ranks names and file paths as you type. The letters you type must appear in order, so "sycl" finds "sync client". Two targets limit the choice: rank 1,000 rows in under 2 ms in the app, and search 256,000 file paths in under 16 ms in `takod`. The license must fit [0015](0015-license.md).

## Decision

Use `frizbee` 0.13.0, pinned to that exact version.

- **Only `tako-search` depends on it.** The app and `takod` call `tako_search::rank`, so tako can swap the library in one place.
- **tako adds its own order on top:** a bonus for an exact name and for a match at the start, then its own rules for ties ([TDD 0013](../tdds/0013-command-palette.md#search-and-rank)).

Times are medians on an Apple M4 Pro, in a release build, with other work running. Each cell shows the fastest and the slowest of five queries, 11 runs each:

| Rows          | `frizbee`, 1 thread | `nucleo-matcher` 0.3.1 |
| ------------- | ------------------- | ---------------------- |
| 1,000         | 0.005 to 0.013 ms   | 0.016 to 0.021 ms      |
| 20,000 paths  | 0.20 to 0.99 ms     | 0.35 to 1.31 ms        |
| 256,000 paths | 4.2 to 11.5 ms      | 6.5 to 29.3 ms         |

## Options

| Option                 | Verdict                                                                                                  |
| ---------------------- | -------------------------------------------------------------------------------------------------------- |
| **`frizbee` 0.13.0**   | **Chosen.** MIT, the fastest one measured, and inside both targets on one thread                         |
| `nucleo-matcher` 0.3.1 | No: it misses 16 ms on 256,000 paths, and MPL-2.0 needs a new license exception. Last release 2024-02-20 |
| `fuzzy-matcher` 0.3.7  | No: no release since 2020-10-04                                                                          |
| Our own matcher        | No: enough for 1,000 rows, but a fast one for 256,000 paths is real work                                 |

## Consequences

- **Good:** the rows change in the same frame as the key press. Its only dependency is `serde`.
- **Cost:** it uses `unsafe` code for SIMD, which tako doesn't review line by line.
- **Risk:** it isn't 1.0, so its API and its scores can change. The exact version and tests on the order in `tako-search` catch that. `nucleo-matcher` is the fallback.

## Sources

- frizbee 0.13.0: https://crates.io/crates/frizbee/0.13.0
- nucleo-matcher 0.3.1: https://crates.io/crates/nucleo-matcher/0.3.1
- fuzzy-matcher 0.3.7: https://crates.io/crates/fuzzy-matcher/0.3.7
