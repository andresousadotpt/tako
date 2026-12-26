# 0007 Dictation: Parakeet, an open model

**Status:** Accepted · 2026-12-18

## Context

[Dictation](../product/workspace.md#dictation) is the fastest way to answer a prediction. It must be:

- open source, with open weights,
- local: your voice never leaves your computer,
- fast: text appears in well under a second after you stop talking,
- the same on macOS and Linux,
- held on a key you can reach without looking: right ⌘.

## Decision

Use **NVIDIA Parakeet TDT 0.6B v3**, run through the **`transcribe-rs`** crate on ONNX Runtime's CPU provider, on macOS and Linux. Core ML failed the [speed gate](#speed-gate).

- **Fastest at the same accuracy.** In one test on Apple Silicon, Parakeet took about 0.10 s per clip and Whisper large-v3-turbo 0.68 s. The word error rate (WER) was almost the same: 2.5% and 2.9%. That test ran both on Core ML, not on our stack. See the speed gate below.
- **25 European languages,** English and Portuguese included. It detects the language on its own.
- **Open.** The weights are CC-BY-4.0. NVIDIA's build page names its Open Model License, but only for its hosted service. tako credits NVIDIA in its About window and next to its copy of the files.
- **Proven in Rust.** `transcribe-rs` came out of Handy, an open-source dictation app built with Rust. VoiceInk and MacParakeet use Parakeet too.
- **One path for both OSes.** Same model, crate, and CPU provider on macOS and Linux.
- **Pinned versions.** `transcribe-rs` 0.3.12 doesn't build with `ort` 2.0.0-rc.15, so tako pins `ort = "=2.0.0-rc.12"`. `transcribe-rs` is a thin layer over `ort`. If it stops getting fixes, tako calls `ort` directly with the same model files.
- **Your pick of model.** Parakeet is the default. In Settings › Dictation you can download other models, or point to your own model files, and pick the one to use.

### Credit

The About window and the release notes carry this credit:

> Parakeet TDT 0.6B v3 by NVIDIA, licensed under CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/). Source: https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3. Converted to ONNX and quantized to int8 by istupakov (https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx). Provided as is, without warranty.

### How it works

1. You hold **right ⌘** and talk. The screen shows that tako is recording.
2. The app records 16 kHz mono audio.
3. You let go. The app sends the whole clip to Parakeet, shows "Transcribing…", then the text.

- **Where it runs.** Recording and the model both run in the app, not in `takod`. Dictation only works while tako is in front, so it needs no daemon. The model uses about 2 GB, and `takod` keeps running after you quit ([0002](0002-process-model.md)). In the app, Cmd+Q frees that memory. The audio never crosses the socket either.

- **The key.** Right ⌘ works only while tako is the app in front, so macOS asks for no Input Monitoring permission. If you press any other key while you hold it, tako cancels dictation, so ⌘ shortcuts still work. On Linux, the key is right Super.
- **Telling right ⌘ from left.** GPUI's key events can't: its `Modifiers` has only true or false values, with no key code. So the platform layer ([0006](0006-system.md)) adds a local `NSEvent` monitor for `flagsChanged` and checks key code 54, right ⌘. A local monitor needs no permission. On Linux, it checks the `Super_R` key.
- **Microphone.** The app needs the microphone entitlement and a microphone usage text. See [0008](0008-release.md).
- **Technical words.** Parakeet takes no custom word list, and answers are full of names like `tokio`, `OAuth`, and `camelCase`. tako puts the text in as Parakeet wrote it, and you fix it by hand. No agent cleans it up: that would send your words to a model and add a wait. A set of clips full of these words is a [release check](0008-release.md#release-checks), so we see how often it misses.

### The model file

- tako downloads the model the first time you dictate, not at install. It uses the smaller int8 form.
- The int8 ONNX files come from `istupakov/parakeet-tdt-0.6b-v3-onnx` (CC-BY-4.0, a conversion of NVIDIA's model) at a pinned commit.
- tako keeps a copy of the files on its own GitHub release, and checks a SHA-256 hash that ships in the app. It never downloads from a third-party mirror. [assets/models/](../../assets/models/README.md) lists the files.
- tako loads the model on the first key press. It unloads it after 10 minutes with no dictation, to keep memory low.
- A loaded model uses about 2 GB for Parakeet. The [memory budget](README.md#speed-budget) leaves it out, because you pick the model and its size.
- Which other models tako offers, and which file formats it takes for your own, is for the dictation TDD.

### Speed gate

Before we build dictation, measure `transcribe-rs` with int8 Parakeet on Apple Silicon, with both ONNX Runtime providers: CPU and Core ML. A 10-second clip must turn into text in under 0.5 s. If neither passes, use FluidAudio, which runs Parakeet on Core ML, on macOS.

**Result, 2026-12-18.** Measured on an M4 Pro (24 GB, macOS 26.5.1) with `transcribe-rs` 0.3.12, ONNX Runtime 1.24.2, and int8 Parakeet. Times run from audio in memory to text, without drawing it.

| Provider | Load  | 3 s clip | 10 s clip                              | 30 s clip | Memory     |
| -------- | ----- | -------- | -------------------------------------- | --------- | ---------- |
| CPU      | 0.5 s | 85 ms    | 231 ms (p95 257 ms)                    | 660 ms    | 1.8–2.8 GB |
| Core ML  | 3.7 s | 159 ms   | 380 ms, but 464–578 ms at a new length | 1.2 s     | 8–11 GB    |

Core ML fails the gate: every real clip has a new length, and Core ML is slow on the first run at each length. The CPU provider passes, so tako uses it, not FluidAudio. The 3 s and 10 s transcripts were word for word on both.

### Languages

Parakeet's 25 languages only. You pick **Detect**, or one of them. Other languages come later.

## Options

| Option                     | Verdict                                                                                                                                                    |
| -------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Parakeet TDT 0.6B v3**   | **Chosen.** Fastest at the same accuracy, open, and local                                                                                                  |
| Whisper large-v3-turbo     | No: about 7x slower for dictation-length clips. In `transcribe-rs` it runs on whisper.cpp, a second engine to build and ship. Not even as a fallback in v1 |
| Qwen3-ASR (0.6B, 1.7B)     | No: high accuracy, and the weights are Apache-2.0, but Rust support is young. The 1.7B model averaged 5.4% WER on the Open ASR Leaderboard (Oct 2026)      |
| FluidAudio (Core ML)       | No: macOS only, and Core ML lost to the CPU provider in our [speed gate](#speed-gate)                                                                      |
| Nemotron 3.5 ASR Streaming | No: true streaming in about 40 ms, 40 languages, but its NVIDIA Open Model License isn't an open-source license                                            |
| Moonshine v2               | No: small and streams, but mostly English                                                                                                                  |
| Apple SpeechAnalyzer       | No: not open source, and macOS only                                                                                                                        |

## Consequences

- **Good:** private, fast, and one engine for macOS and Linux.
- **Cost:** a model download the first time you dictate.
- **Cost:** reading right ⌘ needs a small macOS-only part in the platform layer.
- **Cost:** a loaded model adds about 2 GB to the app, not to `takod`.
- **Risk:** `transcribe-rs` had no release since 0.3.12 (2026-10-02), and Handy moved to `transcribe-cpp` (ggml) in v0.10.3, on 2026-12-07. The fallback is `ort` directly.
- **Risk:** a crash in ONNX Runtime takes down the app, not your arms. They run in `takod`.
- **Limit:** Parakeet waits for the whole clip. It doesn't show words while you talk. Fine for short answers.
- **Limit:** only Parakeet's 25 languages in v1.

## Open

- **Check again later.** Qwen3-ASR and Nemotron streaming. Either could replace Parakeet if their licenses and Rust support fit.

## Sources

- Parakeet TDT 0.6B v3 model card, CC-BY-4.0, commit `541d1f99` (read 2026-12-18): https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3
- Parakeet ONNX int8 files, CC-BY-4.0, commit `12905fe4` (read 2026-12-18): https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx
- NVIDIA build page, Open Model License for the hosted service (read 2026-12-18): https://build.nvidia.com/nvidia/parakeet-tdt-0_6b-v2.md
- CC BY 4.0 legal code: https://creativecommons.org/licenses/by/4.0/legalcode.en
- transcribe-rs 0.3.12, ONNX Runtime with an `ort-coreml` feature, Whisper through whisper.cpp (read 2026-12-18): https://docs.rs/crate/transcribe-rs
- transcribe-rs releases, newest 0.3.12 on 2026-10-02 (read 2026-12-18): https://crates.io/crates/transcribe-rs
- GPUI `Modifiers`, no key code, commit `edf25d5c` (read 2026-12-18): https://github.com/zed-industries/gpui
- Qwen3-ASR weights, Apache-2.0 (read 2026-12-18): https://huggingface.co/Qwen/Qwen3-ASR-1.7B
- FluidAudio, Apache-2.0 (read 2026-12-18): https://github.com/FluidInference/FluidAudio
- Parakeet and Whisper on Apple Silicon (third-party test): https://dev.to/konrad_sierzputowski_c86a/how-i-benchmarked-on-device-speech-to-text-on-apple-silicon-whisper-vs-parakeet-dne
- Open ASR models in 2026: https://www.marktechpost.com/2026/07/23/best-open-speech-recognition-asr-models-in-2026-wer-languages-latency-and-license-compared/
- Qwen3-ASR technical report: https://arxiv.org/html/2601.21337
- Nemotron streaming model card: https://build.nvidia.com/nvidia/nemotron-asr-streaming/modelcard
- Moonshine v2: https://arxiv.org/html/2602.12241
- Handy: https://betterstack.com/community/guides/ai/handy-offline/
- Handy v0.10.3, `src-tauri/Cargo.toml` uses `transcribe-cpp` 0.6.0 (read 2026-12-18): https://github.com/cjpais/Handy
