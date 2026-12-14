# Local CPU Transcription and Speaker Diarization Engine

Research resolution for [Issue #2](https://github.com/diononline-un/voice-harness/issues/2), aligned with [ADR-0001](../adr/0001-tauri-linux-pipewire-cpu-first-e1.md) and [`GLOSSARY.md`](../../GLOSSARY.md).

## Executive Recommendation for E1

1. **Single Native Inference Engine (`transcribe-cpp` `0.6.0`, MIT)**: Use [`transcribe-cpp` `0.6.0`](https://crates.io/crates/transcribe-cpp) (`default-features = false`, `features = ["serde", "dynamic-backends", "vulkan"]`) for **all** local speech roles in E1 — ASR (`Session`), Voice Activity Detection (`VadSession` with `silero-vad-v6.2`), Speaker Diarization (`DiarizeSession` with `Nemotron-3-Diarization`), and optional Language ID (`LangIdSession` with `lang-id-voxlingua107-ecapa`). **Do not add `ort` / `pyannote-rs` / `sherpa-rs` in E1**: `transcribe-cpp` `0.6.0` already ships a production, numerically NeMo-validated Rust `DiarizeSession` API on `ggml`.
2. **Isolated Worker Subprocess + Linux `glibc` Tuning**: Run `transcribe-cpp` inside a self-spawned `--worker` child process (following `cjpais/Handy`'s `engine_supervisor` pattern). Start the worker with `BackendMask::CPU` by default so Vulkan drivers and GPU VRAM are never touched unless the user enables Vulkan acceleration, and apply `libc::mallopt(libc::M_MMAP_THRESHOLD, 128 * 1024)` at startup plus `libc::malloc_trim(0)` after runs so `glibc` arenas immediately return multi-megabyte PCM/mel buffers to the OS. Pass file paths (or chunked slices) for multi-hour **Captures** rather than piping whole-recording PCM over `stdin` (`MAX_SECTION_BYTES = 1 GiB`).
3. **Recommended German + English CPU/RAM Model Defaults (`Q8_0`)**:
   - **Balanced CPU Default**: `cohere-transcribe-2.0-nano` (`Q8_0`, 503 MiB, Apache-2.0) — native **10 ms word timestamps**, native `Verbatim`/`Clean` decode style, unbounded energy-chunked audio, **4.05% EN / 4.40% DE** FLEURS WER, **18.9× real-time** on an 8-core Zen 2 mobile Ryzen 7 PRO 4750U CPU (~38–50× estimated on an 8-core Zen 4 Ryzen 7 7800X3D with AVX-512), and **0.65–0.97 GB** peak RSS. (`parakeet-ultra` `Q8_0`, 706 MiB, CC-BY-4.0, 13.3× 4750U CPU RTFx, 4.26% EN / 4.58% DE WER is the top transducer alternative, with the caveat that v3-lineage Parakeet emits `ss` instead of German `ß`).
   - **High-Accuracy Offline Tier**: `cohere-transcribe-2.0` (`Q8_0`, 2,243 MiB, Apache-2.0) — **3.27% EN / 3.31% DE** FLEURS WER (lowest DE+EN error in the catalog), 10 ms word timestamps, **5.1× real-time** on Ryzen 4750U CPU (~10–14× estimated on Ryzen 7800X3D), **2.35–2.65 GB** peak RSS.
   - **Auxiliary Pipeline Models**: `silero-vad-v6.2` (`F32`, 1.2 MiB, MIT, ~1,900× RTFx on 1 CPU thread), `Nemotron-3-Diarization` (`Q8_0`, 104 MiB, OpenMDW-1.1, up to 8 speakers, 10 ms resolution, **43.5× real-time** on Ryzen 4750U CPU, 216 MB peak RSS), and `lang-id-voxlingua107-ecapa` (`F16`, 43.2 MiB, for models lacking native LID).
4. **Dual-Track vs. Single-Track `Capture-Meeting`**:
   - **Dual-Track PipeWire `Capture-Meeting` (`Mic` + `App`)**: Run `silero-vad-v6.2` + ASR on the `Mic` channel to deterministically label `You` (preserving clean overlap transcription without diarizer error), and run ASR + `Nemotron-3-Diarization` (`VERY_HIGH_LATENCY` offline preset) exclusively on the `App` channel for remote speakers (`Speaker 1..N`, up to 8 remote speakers + `You` = 9 total participants).
   - **Single-Track Uploaded `Capture-Meeting`**: Run ASR + `Nemotron-3-Diarization` on the mixed mono waveform and align words/segments to diarizer speaker turns by maximum temporal overlap.
5. **Catalog & Shared Cache Reuse**: Depend directly on [`handy-models = "0.5.0"`](https://crates.io/crates/handy-models) (Rust, MIT) and [`@handy-computer/models = "0.5.0"`](https://www.npmjs.com/package/@handy-computer/models) (TypeScript, MIT). Resolve GGUF files from the standard Hugging Face Hub cache (`~/.cache/huggingface/hub` via `hf-hub` `Cache::from_env()`) so weights downloaded by Handy (`v0.9.6+`) or `hf` CLI are shared zero-copy, with read-only fallback discovery on `~/.local/share/com.pais.handy/models`. Fetch missing files directly from `huggingface.co/handy-computer/*-gguf` at pinned commit revisions with SHA-256 verification (do not use Handy's private `blob.handy.computer` mirror fallback without explicit maintainer permission).

---

## 1. Timestamp Capabilities & Linux CPU/RAM Runtime Behavior in `transcribe-cpp` (`0.6.0`)

### Rust Timestamp Contract

In `transcribe-cpp` `0.6.0` ([`bindings/rust/transcribe-cpp-types/src/result.rs`](https://github.com/handy-computer/transcribe.cpp/blob/main/bindings/rust/transcribe-cpp-types/src/result.rs), [`include/transcribe.h` L486–L507](https://github.com/handy-computer/transcribe.cpp/blob/main/include/transcribe.h#L486-L507)):

- `RunOptions::default()` sets `timestamps: TimestampKind::Auto`, which never fails and resolves at runtime to `Capabilities::max_timestamp_kind` (`Token` > `Word` > `Segment` > `None`).
- `Transcript` returns owned Rust vectors copied across FFI:
  - `words: Vec<Word>` (`t0_ms`, `t1_ms`, `seg_index`, `text`) — populated whenever returned `timestamp_kind` is `Word` or `Token`.
  - `segments: Vec<Segment>` (`t0_ms`, `t1_ms`, `speaker_id`, `text`) — populated for `Segment`, `Word`, and `Token`.
  - `tokens: Vec<Token>` (`id`, `p`, `t0_ms`, `t1_ms`, `word_index`, `text`) — populated when `timestamp_kind == Token`.

### Curated Model Family Comparison (Primary Benchmarks)

Speed figures in `@handy-computer/models@0.5.0` [`catalog.json`](https://github.com/handy-computer/models/blob/main/packages/models/catalog.json) and `transcribe.cpp` [`docs/models/*.md`](https://github.com/handy-computer/transcribe.cpp/tree/main/docs/models) are measured under profile `asr-publication-v2` (mean over `jfk` 11.0 s and `dots` 35.3 s clips at `Q8_0`) on the Linux x86_64 reference rig: **AMD Ryzen 7 PRO 4750U** (8C/16T Zen 2 15 W mobile APU, AVX2, Radeon Vega RADV Vulkan). Accuracy figures are FLEURS test WER at `Q8_0`.

| Model (`Q8_0` default) | Size (MiB) | Max Timestamps | Max Input / Long-Form | Auto LID | FLEURS EN WER | FLEURS DE WER | 4750U CPU RTFx | 4750U Vulkan RTFx | Weights License |
| --- | ---: | --- | --- | :---: | ---: | ---: | ---: | ---: | --- |
| `cohere-transcribe-2.0-nano` | 503.3 | **`Word` (10 ms)** | Unbounded (`≤35 s` energy split) | Partial¹ | 4.05% | 4.40% | **18.93×** | 31.34× | Apache-2.0 |
| `cohere-transcribe-2.0` | 2,243.4 | **`Word` (10 ms)** | Unbounded (`≤35 s` energy split) | Partial¹ | **3.27%** | **3.31%** | **5.09×** | 9.41× | Apache-2.0 |
| `parakeet-ultra` | 706.1 | **`Token` + `Word`** | Unbounded (`≤30 s` internal VAD) | Yes (25 langs) | 4.26% | 4.58%² | **13.29×** | 23.00× | CC-BY-4.0 |
| `parakeet-tdt-0.6b-v3` | 705.3 | **`Token` + `Word`** | Unbounded (`[256,256]` local attn) | Yes (25 langs) | 4.83% | 5.24%² | **13.66×** | 25.07× | CC-BY-4.0 |
| `parakeet-unified-en-0.6b` | 697.5 | **`Token` + `Word`** | Unbounded + buffered streaming | EN only | 3.99% | — | **13.96×** | 25.28× | CC-BY-4.0 |
| `whisper-large-v3-turbo` | 845.3 | **`Segment` only**³ | Unbounded (`30 s` windows) | Yes (100 langs) | 4.38% | 4.54% | **1.43×** | 3.10× | MIT |
| `whisper-medium` | 793.0 | **`Segment` only**³ | Unbounded (`30 s` windows) | Yes (99 langs) | 4.64% | 6.23% | **1.93×** | 4.09× | MIT |
| `Qwen3-ASR-0.6B` | 811.0 | **`None`**⁴ | Hard cap **~87 min** (65,536 ctx) | Yes (30 langs) | 4.23% | 6.80% | **5.30×** | 9.71× | Apache-2.0 |
| `Qwen3-ASR-1.7B` | 2,083.8 | **`None`**⁴ | Hard cap **~87 min** (65,536 ctx) | Yes (30 langs) | 3.23% | 4.25% | **2.47×** | 4.09× | Apache-2.0 |
| `canary-180m-flash` | 208.3 | **`None`**⁴ | Hard cap **6.7 min (400 s)** | No (hint req.) | 5.98% | 7.33% | **21.73×** | 33.09× | CC-BY-4.0 |
| `canary-1b-v2` | 1,091.3 | **`None`**⁴ | Hard cap **6.7 min (400 s)** | No (hint req.) | 4.47% | 4.46% | **8.33×** | 14.13× | Apache-2.0 / CC-BY-4.0 |

*Notes from primary model docs:*
1. **Cohere Transcribe 2 (`cohere_v2`)**: Uses an intermediate layer-8 CTC head + dilated-convolution word boundary head (kept `F32` in every quant preset) to emit 10 ms `Word` timestamps ([`docs/models/cohere-v2.md`](https://github.com/handy-computer/transcribe.cpp/blob/main/docs/models/cohere-v2.md)). In auto language mode (`<|unklang|>`), it transcribes any of its 14 languages (`en`, `de`, `fr`, `es`, `it`, `pt`, `nl`, `pl`, `el`, `ar`, `zh`, `ja`, `ko`, `vi`) without a language hint, but does not emit a detected language code in `Transcript.language`. Segment rows alone correspond to `≤35 s` energy-split chunks, so `voice-harness` should build sentence/paragraph or speaker-turn blocks from `Transcript.words`. Also uniquely exposes `RunOptions::transcript_style` (`TranscriptStyle::Verbatim` vs. `TranscriptStyle::Clean` filler removal) at zero extra pass cost.
2. **Parakeet v3 lineage (`parakeet-ultra`, `parakeet-tdt-0.6b-v3`, `parakeet-primeline`)**: Emits Swiss-style `ss` instead of standard German `ß` (`docs/models/parakeet.md`), whereas Cohere Transcribe 2, Whisper, Qwen3-ASR, and Canary emit standard `ß`.
3. **Whisper**: `transcribe-cpp` `0.6.0` exposes `TimestampKind::Segment` only (`docs/models/whisper.md`: *"Word-level timestamps are not currently exposed"*), pads short clips to full 30-second encoder windows, and is ~10–13× slower on CPU than `cohere-transcribe-2.0-nano` or `parakeet-ultra`. Retain Whisper for 100-language coverage and `Task::Translate` (`any -> en`), not as the default German/English CPU engine.
4. **Timestamp-less & Hard-Cap Families (`Qwen3-ASR`, `Canary`, `Cohere v1`)**: `Canary` rejects clips over 400 s with `TRANSCRIBE_ERR_INPUT_TOO_LONG` ([`docs/input-limits.md`](https://github.com/handy-computer/transcribe.cpp/blob/main/docs/input-limits.md)) and requires an explicit `language` hint; neither `Canary` nor `Qwen3-ASR` produces internal word/segment timestamps. **Required Harness Adaptation**: Whenever `model.capabilities()?.max_timestamp_kind == TimestampKind::None` or `max_audio_ms > 0`, `voice-harness` must pre-segment audio at speech pauses (`≤30 s` utterances) using `silero-vad-v6.2` (`VadSession::run`) — and probe language once on the leading speech window via `lang-id-voxlingua107-ecapa` if `supports_language_detect == false` — stamping each returned utterance with its VAD `[t0_ms, t1_ms]` span.

### Realistic Behavior on Desktop 8-Core Ryzen 7 7800X3D + 64 GB RAM

- **Runtime AVX2 / AVX-512 Dispatch (`dynamic-backends`)**: In [`bindings/rust/sys/build.rs` L163–L170](https://github.com/handy-computer/transcribe.cpp/blob/main/bindings/rust/sys/build.rs#L163-L170), enabling Cargo feature `dynamic-backends` compiles `libtranscribe.so` with `TRANSCRIBE_GGML_BACKEND_DL=ON`, `TRANSCRIBE_X86_CONSERVATIVE=ON`, and `GGML_CPU_ALL_VARIANTS=ON`. At startup, `transcribe_init_backends()` scores the host CPU and `dlopen`s the optimal per-ISA `ggml-cpu` variant module. On a Zen 4 **Ryzen 7 7800X3D** (8C/16T, 5.0 GHz boost, 96 MB 3D V-Cache, native AVX-512 + AVX-512 VNNI + AVX-512 BF16), `ggml` automatically selects the AVX-512 VNNI/BF16 backend while remaining binary-portable to older AVX2-only Linux machines. Compared to the 15 W Zen 2 Ryzen 7 PRO 4750U benchmark baseline, sustained multi-core `Q8_0` CPU throughput on a 7800X3D is ~2.0×–2.8× higher:
  - **60-minute **Capture** on 7800X3D CPU (`Q8_0`)**: ~1.3–1.8 min wall-clock with `cohere-transcribe-2.0-nano` (~35–45× RTFx), ~1.8–2.3 min with `parakeet-ultra` (~26–33× RTFx), or ~4.5–6.0 min with `cohere-transcribe-2.0` 2.1B (~10–13× RTFx).
- **Why `Q8_0` Is Mandatory Over `BF16`/`F16` on CPU**: `transcribe.cpp` widens `BF16`/`F16` weights to `F32` at CPU load time for parity (`docs/models/cohere-v2.md` "Memory", `docs/models/Nemotron-3-Diarization.md` "Performance"). On CPU, `cohere-transcribe-2.0` uses **2.35–2.65 GB RSS** at `Q8_0` (mmap) vs. **~13 GB RSS** at `BF16`/`F16`, with `<0.03 pp` WER difference; `Nemotron-3-Diarization` uses **216 MB RSS** at `Q8_0` vs. **~730 MB RSS** at `BF16`/`F16` at identical DER (9.22% vs. 9.21%).
- **Optional Vulkan Toggle**: With `features = ["dynamic-backends", "vulkan"]`, `ggml-vulkan` ships as a sibling `.so` module (`build.rs` sets `-Wl,-rpath,$ORIGIN/../lib/<AppName>:$ORIGIN/../lib` as in [`cjpais/Handy/src-tauri/build.rs`](https://github.com/cjpais/Handy/blob/main/src-tauri/build.rs)). When CPU mode is active, `transcribe_cpp::init_backends_with(None, BackendMask::CPU)` skips loading `ggml-vulkan` completely — zero VRAM allocation and zero exposure to broken Vulkan drivers. When the user toggles Vulkan on, `EngineSupervisor` spawns the worker with `init_backends_default()` and automatically retries on a `BackendMask::CPU` worker if a GPU hang or driver crash occurs ([`cjpais/Handy/src-tauri/src/engine_supervisor/supervisor.rs`](https://github.com/cjpais/Handy/blob/main/src-tauri/src/engine_supervisor/supervisor.rs)).

---

## 2. Speaker Diarization Reality Check

### `transcribe-cpp` `0.6.0` Already Exposes Native Rust Diarization

Inspecting [`bindings/rust/transcribe-cpp/src/diarize.rs`](https://github.com/handy-computer/transcribe.cpp/blob/main/bindings/rust/transcribe-cpp/src/diarize.rs), [`bindings/rust/transcribe-cpp-types/src/diarize.rs`](https://github.com/handy-computer/transcribe.cpp/blob/main/bindings/rust/transcribe-cpp-types/src/diarize.rs), and [`docs/diarize.md`](https://github.com/handy-computer/transcribe.cpp/blob/main/docs/diarize.md) confirms that `transcribe-cpp` `0.6.0` has a complete, thread-safe Rust diarization API:

- **Standalone Acoustic Diarization (`Role::Diarize`)**: `model.diarize_session()?` returns a `DiarizeSession` supporting both whole-recording `session.run(&pcm_16khz_mono, &DiarizeOptions)` and bounded-memory live/chunked streaming `session.stream(&options)` (`feed` / `flush`, where `flush()` is verified bit-identical to `run()` on CPU). Returns `Vec<SpeakerSegment>` (`t0_ms`, `t1_ms`, 1-based arrival-order `speaker_id`, `p`), allowing overlapping speaker turns across speakers.
- **Joint Speaker-Attributed ASR (`Role::Asr` with `RunOptions { diarize: Diarize::On, .. }`)**: Supported by three ASR checkpoints (`multitalker-parakeet-streaming-0.6b-v1`, `granite-speech-4.1-2b-plus`, `MOSS-Transcribe-Diarize`), populating `Segment.speaker_id` and `Transcript.speaker_segments`.

### Primary-Source Comparison of All Diarization Options

| Diarizer / Crate | Runtime | Role / Mode | Max Speakers | Languages | Accuracy (AMI / NOTSOFAR) | CPU Speed & Peak RSS | Verdict for E1 (DE + EN) |
| --- | --- | --- | :---: | --- | --- | --- | --- |
| **`Nemotron-3-Diarization`** (`Q8_0`, 104 MiB, OpenMDW-1.1) | `transcribe-cpp` `0.6.0` (`DiarizeSession`) | Acoustic `Role::Diarize` (10 ms frames, AOSC+FIFO) | **8** | **Language-agnostic acoustic** (trained on 92.6k h incl. 21-lang David AI, Mandarin, Indic, EN; eval on multilingual DIHARD III & CALLHOME)¹ | **9.22% DER** (AMI IHM) / **9.78% DER** (NOTSOFAR) | **43.5× RTFx** on Ryzen 4750U CPU (`0.023` RTF offline; ~85 s for 1 h audio; <40 s est. on 7800X3D); **216 MB RSS** | **Primary E1 Diarizer**: fast, tiny, accurate, handles overlap, decouples cleanly from any ASR model (Cohere v2, Parakeet, Whisper). |
| `diar_streaming_sortformer_4spk-v2.1` (`Q8_0`, 133 MiB, NVIDIA Open Model) | `transcribe-cpp` `0.6.0` (`DiarizeSession`) | Acoustic `Role::Diarize` (80 ms frames) | 4 | Acoustic (EN, ZH AliMeeting/AISHELL-4, multilingual DIHARD III/CALLHOME) | 14.73% DER (AMI IHM) | ~51.6× RTFx on Apple M4 CPU | **Superseded by `Nemotron-3-Diarization`** (worse DER: 14.73% vs 9.22%, 4-spk cap vs 8-spk, larger file: 133 vs 104 MiB). |
| `multitalker-parakeet-streaming-0.6b-v1` (`Q8_0`, 833 MiB, NVIDIA Open Model) | `transcribe-cpp` `0.6.0` (`Session` + `Diarize::On`) | Joint ASR + embedded Sortformer bundle | 4 | **English only** | **19.35% cpWER** (AMI IHM kernel mode, beats NeMo ref) | 13.4× single-spk; linear ~5 MB state/active spk | **Optional EN-only specialist** for heavy simultaneous English cross-talk; **cannot transcribe German**. |
| `granite-speech-4.1-2b-plus` (`Q8_0`, 2,237 MiB, Apache-2.0) | `transcribe-cpp` `0.6.0` (`Session` + `Diarize::On`) | Prompted audio-LLM `[Speaker N]:` markers | Unfixed | `en`, `de`, `fr`, `es`, `pt` | 8.06% DE FLEURS WER | 2.60× RTFx on 4750U CPU | **Reject as primary**: hard 6-min input limit, weak DE WER (8.06%), and `--diarize` cannot be combined with `--timestamps word` (`docs/models/granite-speech.md`). |
| `MOSS-Transcribe-Diarize` (`Q8_0`, 941 MiB, Apache-2.0) | `transcribe-cpp` `0.6.0` (`Session` + `Diarize::On`) | Audio-LLM `[start][Sxx]text[end]` | Unfixed | **English & Chinese only** | EN/ZH only | 1.57× RTFx; **+85 MB RAM/min** (~5 GB/hr) | **Reject for DE+EN**: lacks German and has O(T) ~5 GB/hour memory growth (`docs/models/moss-transcribe-diarize.md`). |
| `pyannote-rs` `0.3.4` / `sherpa-rs` `0.6.8` (`segmentation-3.0` + `wespeaker`) | ONNX Runtime (`ort` `2.0.0-rc.10`/`rc.15` + `knf-rs` C++) | 10 s sliding segmentation + cosine clustering | Unlimited (clustering) | Language-agnostic acoustic | ~11–16% AMI DER (pyannote 3.0 ONNX pipeline) | ~60× RTFx on CPU | **Defer beyond E1**: pulls in `libonnxruntime` (~40–70 MB extra native runtime), `ort` 2.0 release-candidate churn, and Kaldi FFI (`knf-rs`), while only winning if a single mixed track exceeds 8 speakers or needs cross-**Capture** voiceprint embeddings. |

¹ *Multilingual verification for `Nemotron-3-Diarization`*: Although `transcribe.cpp/catalog/Nemotron-3-Diarization.json` lists `"languages": ["en"]` (reflecting `transcribe.cpp`'s automated AMI/NOTSOFAR English test manifest), NVIDIA's upstream [`nvidia/Nemotron-3-Diarization` model card](https://huggingface.co/nvidia/Nemotron-3-Diarization/blob/main/README.md) documents that the model operates purely on 10 ms Mel-spectrogram features (zero lexical/tokenizer dependency), was trained on ~10,000 hours of real conversations + 82,611 hours of FastMSS mixtures including `David AI [D12]` (**21 languages**, 19,216 mixture hours) and `AliMeeting` (Mandarin), and is evaluated on multilingual `DIHARD III` and `CALLHOME`.

---

## 3. Dual-Track `Capture-Meeting` Shortcut vs. Single-Track Mixed Uploads

### Path A: Dual-Track Live PipeWire `Capture-Meeting` (`Mic` + `App` Channels)

When PipeWire records the user's microphone (`Mic`) and the target communication application (`App`, e.g., Discord, Chrome, Brave) as two sample-synchronized 16 kHz mono tracks (or a stereo L=`Mic` / R=`App` container):

1. **Deterministic `You` Attribution on `Mic` Track (Zero Diarizer Error)**:
   - Run `silero-vad-v6.2` via `VadSession::run(&mic_pcm, &VadOptions::default())` (`threshold: 0.5`, `min_speech_ms: 250`, `min_silence_ms: 100`, `speech_pad_ms: 30` — [`bindings/rust/transcribe-cpp-types/src/vad.rs`](https://github.com/handy-computer/transcribe.cpp/blob/main/bindings/rust/transcribe-cpp-types/src/vad.rs)). Processing 60 minutes of `Mic` audio takes **~1.9 seconds** on a single CPU thread (`1957×` RTFx on Apple M4, [`docs/models/silero-vad-v6.2.md`](https://github.com/handy-computer/transcribe.cpp/blob/main/docs/models/silero-vad-v6.2.md)).
   - *Headphone vs. Open-Speaker Bleed Guard*: With headphones (the common desktop call case), every `Mic` VAD speech segment is unconditionally `Speaker: You`. To protect open-speaker users without acoustic echo cancellation (AEC), compare short-time RMS energy / normalized cross-correlation between `Mic` and `App` inside each `Mic` VAD window: suppress windows where `Mic` is strictly a delayed, attenuated echo of `App` (`E_mic << E_app` with high lag correlation).
   - Transcribe only active `Mic` speech chunks (or full `Mic` track for chunked long-form models like `cohere-transcribe-2.0-nano`) and tag every resulting word/segment `You`. Because `Mic` and `App` are transcribed independently, **simultaneous cross-talk (`You` + remote participant speaking over each other) is transcribed cleanly on both tracks** without single-channel overlap WER degradation.
2. **Remote Speaker Diarization on `App` Track Only (`Speaker 1..N`)**:
   - Run ASR (`Session::run` with `TimestampKind::Auto`) on `App` to get timed words (`Vec<Word>`) or VAD-chunked segments.
   - Run `Nemotron-3-Diarization` (`Q8_0`) via `DiarizeSession::run(&app_pcm, &DiarizeOptions::default())` (which defaults to `VERY_HIGH_LATENCY` 30.4 s lookahead — optimal DER and **43.5×** faster than real-time on CPU vs. `LOW_LATENCY`'s 0.48 RTF streaming cost).
   - **Word-to-Turn Attribution**: Map each `App` word `[w.t0_ms, w.t1_ms]` to the remote `SpeakerSegment` `S1..S8` with maximum overlap duration `max(0, min(w.t1, s.t1) - max(w.t0, s.t0))`; if a word straddles a brief pause with zero overlap, assign the nearest `SpeakerSegment` within a `250 ms` collar.
3. **Chronological Merge & Talk-Time Share**:
   - Coalesce consecutive same-speaker words on each track into speaker blocks (splitting a block when intra-speaker silence exceeds ~1.5 s), interleave `You` (`Mic`) and `Remote Speaker 1..N` (`App`) blocks sorted by `t0_ms`, and compute each speaker's talk-time share from the merged interval union of their speech spans (handling overlap accurately so individual talk times and overlap percentage are both exact).

### Path B: Single-Track Imported `Capture-Meeting` Files

When a user imports an already-mixed single-track audio/video item and selects **Capture-Meeting**:

1. Decode and resample to 16 kHz mono `f32` (`symphonia` + `symphonia-adapter-libopus` + `rubato`, matching `cjpais/Handy/src-tauri/Cargo.toml`).
2. Run ASR (`Session::run` with `TimestampKind::Auto`, or `silero-vad-v6.2` pre-chunking for timestamp-less models) + `Nemotron-3-Diarization` (`DiarizeSession::run`) over the single mono buffer.
3. Apply the same maximum-overlap word-to-turn alignment across `Speaker 1..8`. The **Transcript** UI exposes non-destructive speaker-label renaming (e.g., mapping `Speaker 1` → `You` or `Alex`) stored as speaker-entity metadata rather than mutating **Transcript** prose.

For **Capture-Single** (voice notes, journal entries, monologues), skip `DiarizeSession` completely and emit continuous time-marked prose from ASR `Transcript.words` / `Transcript.segments`.

---

## 4. Catalog & Shared Cache Reuse Under MIT

### Consuming `@handy-computer/models` and `handy-models` Directly

The catalog repository [`handy-computer/models`](https://github.com/handy-computer/models) publishes two lockstep **MIT-licensed** packages (currently `0.5.0`, schema `2`, built from `transcribe.cpp` `0.6.0`):

1. **Rust Backend — [`handy-models = "0.5.0"`](https://crates.io/crates/handy-models)** ([`crates/handy-models/src/lib.rs`](https://github.com/handy-computer/models/blob/main/crates/handy-models/src/lib.rs)):
   - Compiles `catalog.json` offline into the Rust binary (`serde` + `serde_json` only) with typed `Catalog`, `Model`, `Role` (`Asr`, `Diarize`, `LangId`, `Vad`, `Turn`), pinned Hugging Face `repository` (`handy-computer/<id>-gguf`), exact git `revision`, `files` (`filename`, `size`, `sha256`), and `model.download_url(file)`.
   - Note that `catalog.curated()` filters to `model.curated && model.role == Role::Asr` (31 curated ASR models), while auxiliary models (`silero-vad-v6.2`, `Nemotron-3-Diarization`, `diar_streaming_sortformer_4spk-v2.1`, `lang-id-voxlingua107-ecapa`) sit in `catalog.models` with `curated == false` and are looked up directly via `catalog.model("Nemotron-3-Diarization")` / `catalog.model("silero-vad-v6.2")` / `catalog.language_detector()`.
2. **React/TypeScript UI — [`@handy-computer/models = "0.5.0"`](https://www.npmjs.com/package/@handy-computer/models)** ([`packages/models/src/recommendations.ts`](https://github.com/handy-computer/models/blob/main/packages/models/src/recommendations.ts)):
   - Exposes `recommendModels(context, models, languages)` (computing `"best"`, `"fast"`, and `"accurate"` picks and `A`–`F` accuracy grades for arbitrary user language sets like `["de", "en"]`), which `handy-models` intentionally leaves to the TypeScript package.
   - `voice-harness` should layer one archive-specific filter/badge in UI on top of `recommendModels`: surface a **"Word Timestamps"** badge (`capabilities.timestamps == true`) and warn when selecting timestamp-less models (`Qwen3-ASR`, `Canary`) that **Capture-Meeting** speaker alignment falls back to VAD utterance granularity rather than word granularity.

### Zero-Copy Hugging Face & Handy Cache Sharing (and Mirror Policy)

Inspecting [`cjpais/Handy/src-tauri/src/managers/model.rs` L318–L385](https://github.com/cjpais/Handy/blob/main/src-tauri/src/managers/model.rs#L318-L385) and [`catalog/mod.rs` L34](https://github.com/cjpais/Handy/blob/main/src-tauri/src/catalog/mod.rs#L34) reveals how Handy stores GGUF models on Linux:

- **Primary Shared Cache (`~/.cache/huggingface/hub`)**: All catalog GGUF models in Handy (`v0.9.6+`) are stored in the standard Hugging Face Hub cache (`hf_hub::Cache::from_env()`, honoring `$HF_HUB_CACHE` and `$HF_HOME/hub`) under `models--handy-computer--<repo>-gguf/snapshots/<revision>/<filename>` (symlinked to `blobs/<hash>`). By using `hf-hub` with the same `Cache::from_env()` lookup order (pinned `revision` → `refs/main` → any existing snapshot containing `<filename>` whose size/hash matches), `voice-harness` reuses every GGUF model already downloaded by Handy, `hf` CLI, or Python tools with **zero duplication**.
- **Secondary Read-Only Discovery (`~/.local/share/com.pais.handy/models` + App Data `models/`)**: Handy keeps `~/.local/share/com.pais.handy/models` for legacy `.bin` files and user-dropped custom `.gguf` files. `voice-harness` can optionally scan `~/.local/share/com.pais.handy/models` read-only (never deleting from Handy's app dir) alongside its own `~/.local/share/<app-identifier>/models` custom GGUF folder, probing unknown `.gguf` headers cheaply via `transcribe_cpp::Model::load_with(path, &ModelOptions { metadata_only: true, .. })`.
- **No Custom Mirror Required — and Do Not Freeload on `blob.handy.computer`**: Handy defines `const MIRRORS: &[&str] = &["https://blob.handy.computer"]` as a private fallback mirror when Hugging Face stalls. While Handy's code is MIT, `blob.handy.computer` is Handy's project-funded static bucket; `voice-harness` should download directly from Hugging Face (`https://huggingface.co/handy-computer/<repo>-gguf/resolve/<revision>/<filename>`) with HTTP `Range` resume and `catalog.json` `sha256` verification, requiring zero custom mirror infrastructure.
- **Weight Licensing Hygiene**: All engine and catalog code (`transcribe-cpp`, `ggml`, `handy-models`, `@handy-computer/models`) is **MIT**. Model weights are fetched on-demand by the user from Hugging Face under their respective upstream licenses (`Apache-2.0` for Cohere Transcribe 2 & Qwen3-ASR; `CC-BY-4.0` for Parakeet Ultra/TDT & Canary Flash/v2; `MIT` for Whisper & Silero VAD; `OpenMDW-1.1` for Nemotron 3 Diarization). Avoid recommending non-commercial weights (`cohere-transcribe-03-2026`, `canary-1b` v1, `granite-speech-5.0-470m-turboctc-nc`) as defaults, and surface each model's `license` string from `catalog.json` in the download UI.

---

## 5. Newly Surfaced Follow-Up Decisions & Fog

1. **Open-Speaker Echo / Bleed Suppression on Dual-Track `Capture-Meeting`**: When a user records a call on open desktop speakers (no headphones), `App` audio bleeds acoustically into `Mic`. Decide whether E1 ships a lightweight energy-ratio + cross-correlation gate on `Mic` VAD segments (fast, pure Rust, zero extra dependencies) or integrates PipeWire `module-echo-cancel` / WebRTC AEC3.
2. **Bundling `silero-vad-v6.2` (1.2 MiB MIT) vs. First-Run Fetch**: Because `silero-vad-v6.2-F32.gguf` is only **1.2 MiB** and MIT-licensed, bundling it as a Tauri resource makes VAD-based `Mic` segmentation and chunked long-form fallback work completely offline out of the box before any multi-hundred-MB ASR model is downloaded.
3. **Non-Destructive Speaker Entity Schema in SQLite**: Since `Nemotron-3-Diarization` emits arrival-order `speaker_id`s (`1..8`) per **Capture** (and `Mic` emits deterministic `0` / `You`), the SQLite schema ticket should model a per-**Capture** `capture_speakers` table (`capture_id`, `slot_id`, `display_name`, `is_self`, `talk_ms`) referenced by `transcript_segments` / `transcript_words`, so renaming `Speaker 1` → `Maria` updates attribution across the **Capture** instantaneously without rewriting **Transcript** text.

---

## Primary Sources Cited

- [`handy-computer/transcribe.cpp`](https://github.com/handy-computer/transcribe.cpp) (`v0.6.0`, MIT):
  - [`README.md`](https://github.com/handy-computer/transcribe.cpp/blob/main/README.md), [`CMakeLists.txt`](https://github.com/handy-computer/transcribe.cpp/blob/main/CMakeLists.txt), [`include/transcribe.h`](https://github.com/handy-computer/transcribe.cpp/blob/main/include/transcribe.h)
  - [`bindings/rust/sys/build.rs`](https://github.com/handy-computer/transcribe.cpp/blob/main/bindings/rust/sys/build.rs), [`bindings/rust/transcribe-cpp/Cargo.toml`](https://github.com/handy-computer/transcribe.cpp/blob/main/bindings/rust/transcribe-cpp/Cargo.toml), [`bindings/rust/transcribe-cpp/src/diarize.rs`](https://github.com/handy-computer/transcribe.cpp/blob/main/bindings/rust/transcribe-cpp/src/diarize.rs), [`bindings/rust/transcribe-cpp/src/model.rs`](https://github.com/handy-computer/transcribe.cpp/blob/main/bindings/rust/transcribe-cpp/src/model.rs)
  - [`bindings/rust/transcribe-cpp-types/src/result.rs`](https://github.com/handy-computer/transcribe.cpp/blob/main/bindings/rust/transcribe-cpp-types/src/result.rs), [`diarize.rs`](https://github.com/handy-computer/transcribe.cpp/blob/main/bindings/rust/transcribe-cpp-types/src/diarize.rs), [`vad.rs`](https://github.com/handy-computer/transcribe.cpp/blob/main/bindings/rust/transcribe-cpp-types/src/vad.rs), [`types.rs`](https://github.com/handy-computer/transcribe.cpp/blob/main/bindings/rust/transcribe-cpp-types/src/types.rs), [`session.rs`](https://github.com/handy-computer/transcribe.cpp/blob/main/bindings/rust/transcribe-cpp-types/src/session.rs)
  - [`docs/diarize.md`](https://github.com/handy-computer/transcribe.cpp/blob/main/docs/diarize.md), [`docs/input-limits.md`](https://github.com/handy-computer/transcribe.cpp/blob/main/docs/input-limits.md), and [`docs/models/`](https://github.com/handy-computer/transcribe.cpp/tree/main/docs/models) (`Nemotron-3-Diarization.md`, `diar_streaming_sortformer_4spk-v2.1.md`, `multitalker-parakeet-streaming-0.6b-v1.md`, `moss-transcribe-diarize.md`, `granite-speech.md`, `cohere-v2.md`, `parakeet.md`, `parakeet-ultra.md`, `whisper.md`, `qwen3-asr.md`, `canary.md`, `silero-vad-v6.2.md`)
- [`handy-computer/models`](https://github.com/handy-computer/models) (`v0.5.0`, MIT):
  - [`packages/models/catalog.json`](https://github.com/handy-computer/models/blob/main/packages/models/catalog.json), [`packages/models/curation.yaml`](https://github.com/handy-computer/models/blob/main/packages/models/curation.yaml), [`packages/models/src/recommendations.ts`](https://github.com/handy-computer/models/blob/main/packages/models/src/recommendations.ts)
  - [`crates/handy-models/Cargo.toml`](https://github.com/handy-computer/models/blob/main/crates/handy-models/Cargo.toml), [`crates/handy-models/src/lib.rs`](https://github.com/handy-computer/models/blob/main/crates/handy-models/src/lib.rs)
- [`cjpais/Handy`](https://github.com/cjpais/Handy) (`v0.10.3`, MIT):
  - [`src-tauri/Cargo.toml`](https://github.com/cjpais/Handy/blob/main/src-tauri/Cargo.toml), [`src-tauri/build.rs`](https://github.com/cjpais/Handy/blob/main/src-tauri/build.rs), [`src-tauri/src/memory.rs`](https://github.com/cjpais/Handy/blob/main/src-tauri/src/memory.rs)
  - [`src-tauri/src/catalog/mod.rs`](https://github.com/cjpais/Handy/blob/main/src-tauri/src/catalog/mod.rs), [`src-tauri/src/managers/model.rs`](https://github.com/cjpais/Handy/blob/main/src-tauri/src/managers/model.rs), [`src-tauri/src/managers/model/download.rs`](https://github.com/cjpais/Handy/blob/main/src-tauri/src/managers/model/download.rs)
  - [`src-tauri/src/engine_supervisor/supervisor.rs`](https://github.com/cjpais/Handy/blob/main/src-tauri/src/engine_supervisor/supervisor.rs), [`worker.rs`](https://github.com/cjpais/Handy/blob/main/src-tauri/src/engine_supervisor/worker.rs), [`protocol.rs`](https://github.com/cjpais/Handy/blob/main/src-tauri/src/engine_supervisor/protocol.rs)
  - [`src-tauri/src/managers/transcription/policy.rs`](https://github.com/cjpais/Handy/blob/main/src-tauri/src/managers/transcription/policy.rs), [`chunked.rs`](https://github.com/cjpais/Handy/blob/main/src-tauri/src/managers/transcription/chunked.rs)
- Upstream Diarization Model Cards & ONNX Crates:
  - [`nvidia/Nemotron-3-Diarization`](https://huggingface.co/nvidia/Nemotron-3-Diarization) (OpenMDW License 1.1)
  - [`nvidia/diar_streaming_sortformer_4spk-v2.1`](https://huggingface.co/nvidia/diar_streaming_sortformer_4spk-v2.1) (NVIDIA Open Model License)
  - [`thewh1teagle/pyannote-rs` `0.3.4`](https://github.com/thewh1teagle/pyannote-rs), [`thewh1teagle/sherpa-rs` `0.6.8`](https://github.com/thewh1teagle/sherpa-rs), [`pykeio/ort` `2.0.0-rc.15`](https://crates.io/crates/ort)
