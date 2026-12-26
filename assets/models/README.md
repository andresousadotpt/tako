# Models

The model files tako downloads when you turn on a feature that needs one. They're too big for the repo, so they live on tako's own GitHub release [`models-1`](https://github.com/andresousadotpt/tako/releases/tag/models-1). tako never downloads them from anyone else.

[models.sha256](models.sha256) holds each file's hash. The app must check it before it uses a file.

| File on the release                      | Size   | Source                                                |
| ---------------------------------------- | ------ | ----------------------------------------------------- |
| `qwen3-embedding-0.6b.int8.onnx`         | 614 MB | `onnx/model_int8.onnx` from [Qwen3 ONNX][qwen]        |
| `qwen3-embedding-0.6b.tokenizer.json`    | 11 MB  | `tokenizer.json` from [Qwen3 ONNX][qwen]              |
| `parakeet-tdt-0.6b-v3.encoder.int8.onnx` | 636 MB | `encoder-model.int8.onnx` from [Parakeet][para]       |
| `parakeet-tdt-0.6b-v3.decoder.int8.onnx` | 30 MB  | `decoder_joint-model.int8.onnx` from [Parakeet][para] |
| `parakeet-tdt-0.6b-v3.nemo128.onnx`      | 139 KB | `nemo128.onnx` from [Parakeet][para]                  |
| `parakeet-tdt-0.6b-v3.vocab.txt`         | 94 KB  | `vocab.txt` from [Parakeet][para]                     |

[qwen]: https://huggingface.co/onnx-community/Qwen3-Embedding-0.6B-ONNX/tree/c25a394dd583836952667c12f008335071b3f43d
[para]: https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx/tree/12905fe4f1766394867ef901b8ef4673a1f4fe2b

- **Qwen3-Embedding-0.6B** is for search by meaning ([ADR 0005](../../docs/adrs/0005-storage-search.md#embeddings)). License: Apache-2.0.
- **Parakeet TDT 0.6B v3** is for dictation ([ADR 0007](../../docs/adrs/0007-dictation.md)). License: CC BY 4.0, with the [credit](../../docs/adrs/0007-dictation.md#credit) in the release notes. `transcribe-rs` needs the source's file names, so the app saves the files under those.

Each license is on the release too, as `<model>.license.txt`.

## Update a model file

1. **Pick the commit.** Read the model's page and license again. Use the full commit, never `main`.
2. **Measure it** as its ADR did, and update the ADR.
3. **Download the files** from that commit, and give them the names above.
4. **Check them** against the hashes Hugging Face lists for that commit.
5. **Make a new release,** `models-2` after `models-1`. Never change or delete an old one: an older tako still downloads from it.

    ```sh
    gh release create models-2 --latest=false --title "Model files 2" --notes-file notes.md <files>
    ```

6. **Update this page** and `models.sha256`.
7. **Check the release:** download the files into an empty folder, and run `shasum -a 256 --check` with `models.sha256` there.
