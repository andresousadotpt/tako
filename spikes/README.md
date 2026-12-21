# Spikes

Small programs that answer one question before we build. tako doesn't use this code.

Each spike is its own Cargo workspace, so its dependencies stay out of the app. `make check` doesn't build spikes.

| Spike                              | Question                                                                      | Answer                                                             |
| ---------------------------------- | ----------------------------------------------------------------------------- | ------------------------------------------------------------------ |
| [embeddings](embeddings/README.md) | How fast does Qwen3-Embedding-0.6B run on Apple Silicon, through `ort`?       | [ADR 0005](../docs/adrs/0005-storage-search.md#spike-results)      |
| [terminal](terminal/README.md)     | How fast do libghostty-vt and `alacritty_terminal` draw a real shell in GPUI? | [ADR 0004](../docs/adrs/0004-code-views.md#terminal-spike-results) |
