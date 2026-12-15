# Voice Harness

Local-first AI voice capture, transcription, and post-processing archive for Linux / Wayland desktops (`Arch / CachyOS`, `Hyprland`, `niri`, Ubuntu/Debian).

`voice-harness` preserves your timestamped spoken **Transcript** and per-block **Editor Notes** as the durable historical source of truth, layers non-destructive multi-provider **Polish Profiles** (`v1`, `v2`, …) alongside it, and continually learns your project vocabulary and local Git context through **Harness Memory** and flashcard **Memory Cards**.

---

## Key Capabilities

- **Calm `25% · 50% · 25%` Workbench (`DESIGN.md` v1.0)**
  - Left `25%`: **Workspace** switcher, `Record` + **Companion Seal** (`idle`, `recording`, `transcribing`, `polishing`, and `?` **Memory Card** indicator), `Import`, **Areas** (`Meetings` with `Work` / `Professional` / `Private` sub-areas, `Recordings`, `Conversations`, `Journal`), frictionless **Unsorted** inbox, single-folder grouping, `#tags`, and `Pinned` vs chronological `History`.
  - Center `50%`: Loopback `127.0.0.1` HTTP `206 Partial Content` media player with pre-computed 20 Hz waveform peaks, synchronized speaker talk-time track (**Capture-Meeting**) or clean continuous notebook prose (**Capture-Single**), inline timestamp-preserving **Transcript** editor, per-block **Editor Notes**, and sibling **Polish Output** tabs.
  - Right `25%`: Read-only `Upcoming` schedule via **Maton AI** (`gateway.maton.ai`) or local/remote `.ics` feeds, plus timestamp-linked `Tasks · This Capture` and `Open Across Workspace`.
  - Bottom `28–32 px` monospace telemetry bar: active speech model, CPU/Vulkan RTF & RSS memory, session **Polish Profile** tokens, **Harness Memory** vocabulary/repo counts, and keyboard shortcuts.
- **Linux PipeWire Per-App Dual-Track Capture & Source Rules**
  - Captures 48 kHz `.opus` from your microphone (`Ch0 = You`) plus selected application streams (`Ch1 = App`, e.g. Discord or browser calls) via a private session-scoped `support.null-audio-sink` (`Stream/Input/Audio`) and passive `link-factory` tees — **never** hijacking your desktop's default audio sink.
  - Resolves Flatpak, portal, and Electron/Chromium (`"WEBRTC VoiceEngine"`) app identities (`portal.app_id` → `application.id` → normalized binary) against toggleable **Source Rules** that pre-select streams and target **Areas** without ever auto-starting recording without your explicit click or hotkey.
- **System + Language-Aware Speech Engine (`transcribe-cpp` `0.6.0` & `handy-models` `0.5.0`)**
  - Bundles `silero-vad-v6.2-F32.gguf` (1.2 MiB, MIT) out of the box for instant offline VAD segmentation and post-recording dual-track `Mic`/`App` open-speaker bleed gating.
  - Probes host CPU (`AVX-512` / `AVX2`), free RAM (`/proc/meminfo`), optional Vulkan GPU, and spoken languages (e.g. `de` + `en`, `en`, or 30+ multilingual setups) to recommend **Best**, **Fastest**, and **Most Accurate** GGUF models from the official `handy-models` catalog with FLEURS accuracy grades and 1-click resumable SHA-256 Hugging Face downloads.
  - Zero-redownload shared cache: automatically discovers existing GGUF models in `~/.cache/huggingface/hub/` and `~/.local/share/com.pais.handy/models/` (read-only).
  - Runs local inference inside an isolated `--worker` subprocess (`voice-harness --worker`, `--cpu-only` default, optional Vulkan GPU with automatic CPU retry) through a serial 1-worker SQLite queue that yields priority whenever live recording is active, or switches per **Workspace** / **Capture** to Cloud STT (`Groq Whisper`, `OpenAI Audio`, `Deepgram`, auto-chunked at VAD silence boundaries `< 25 MB`).
- **Multi-Provider BYOK Polish Profiles & OS Keyring (`libsecret`)**
  - Stores API keys in the Linux Secret Service keyring (`libsecret-1`, GNOME Keyring / KeePassXC) — never in SQLite or plaintext config files.
  - Native adapters for **Anthropic**, **OpenAI**, **Google Gemini**, **OpenRouter**, **DeepSeek** (with `<think>` reasoning stripping), **Qwen / DashScope**, **Moonshot / Kimi**, **Zhipu / GLM**, **MiniMax**, and keyless local OpenAI-compatible servers (**Ollama**, **`llama-server`**, **vLLM**).
  - Ships 4 built-in **Polish Profiles** (`Meeting Distill & Tasks`, `Clean Monologue`, `Technical ADR / Spec Draft`, `Journal Reflection`) + custom profiles with Model-Fit tier badges.
- **Self-Learning Harness Memory, Memory Cards & Linked Project Context**
  - Manual proper-noun corrections and post-polish discrepancy checks enqueue flashcard **Memory Cards** with `±1.5 s` audio snippet playback, candidate pills, `Ignore`, and 1-click Workspace self-healing (recording raw undo metadata in `healed_history_json` for 1-click `Revert`).
  - Links local Git repositories (`GLOSSARY.md`, `README.md`, current branch, recent commit titles), directories, and durable notes within a strict `<= 4,000`-token budget.
- **Safe Media Ingest & Per-Area Retention Policies**
  - Imports `.opus`, `.wav`, `.flac`, `.mp3`, `.mp4`, and `.mkv` via **`Link in-place`** (default for files `> 100 MiB`) or **`Copy to Archive`**, with a multi-track `Mic (You)` vs `App / Speakers` picker for OBS recordings.
  - Per-**Area** **Retention Policies** (`Meetings` 90d, `Conversations` 60d, `Recordings` 30d, `Journal` keep forever; `Pinned` always immune) **only** delete internally managed media copies — user-owned `Link in-place` files are structurally excluded from deletion.
- **Wayland Themes & Live User CSS Canvas**
  - Ships 5 themes (`Carbon Dark` + `Copper` default, `Smoke Black Glass`, `Apple White Glass`, `Graphite Midnight`, `Warm Paper`) and 3 signal accents (`Copper`, `Teal`, `Cobalt`), watching `~/.config/voice-harness/theme.css` for live hot-reload.

---

## Linux System Prerequisites

### Arch Linux / CachyOS

```bash
sudo pacman -S --needed \
  base-devel cmake clang pkgconf git ffmpeg \
  pipewire libpipewire opus libsecret sqlite \
  webkit2gtk-4.1 gtk3 libayatana-appindicator librsvg \
  nodejs pnpm rust

# Optional (for Vulkan GPU local GGUF acceleration):
sudo pacman -S --needed vulkan-icd-loader vulkan-headers shaderc
```

### Ubuntu 24.04 / Debian

```bash
sudo apt-get update && sudo apt-get install -y \
  build-essential cmake clang libclang-dev pkg-config git ffmpeg \
  libpipewire-0.3-dev libspa-0.2-dev libopus-dev libsecret-1-dev libsqlite3-dev \
  libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev patchelf

# Optional (for Vulkan GPU local GGUF acceleration):
sudo apt-get install -y libvulkan-dev glslc
```

---

## Quickstart: Development & Production Builds

```bash
# 1. Install frontend dependencies
pnpm install

# 2. Launch Tauri v2 desktop app in development mode (CPU-first local GGUF + PipeWire)
pnpm tauri dev

# 3. Build optimized release bundle (CPU AVX2 / AVX-512)
pnpm tauri build

# Optional: build with Vulkan GPU backend enabled alongside CPU
pnpm tauri build -- --features vulkan
```

---

## First-Run Workflow (Models, Language & BYOK)

1. **Choose Spoken Languages & Speech Model (`Engine` button or bottom telemetry bar)**:
   - Open **Engine** (`Transcription engine`). `voice-harness` automatically detects your CPU vector extensions, available RAM, Vulkan GPU, and system locale (e.g. `de` + `en`), and scans `~/.cache/huggingface/hub/` and `~/.local/share/com.pais.handy/models/`.
   - Toggle your spoken languages (e.g. `de`, `en`) to view tailored **Best**, **Fastest**, and **Most Accurate** GGUF picks (such as `parakeet-ultra` / `parakeet-tdt-0.6b-v3` for 25 European languages including German & English, `cohere-transcribe-2.0-nano` for 14 languages on light hardware, or `cohere-transcribe-2.0` for maximum accuracy) and click **Download & Use** — or switch to **Cloud STT API** (`Groq Whisper`, `OpenAI Audio`, `Deepgram`).
2. **Record or Import Media (`Record` / `Ctrl+Shift+R` or `Import`)**:
   - Click `Record` top-left to select a live PipeWire application call stream + microphone (**Capture-Meeting**) or single microphone (**Capture-Single**), or click `Import` to link/copy an existing audio/video file.
3. **Configure Polish Providers (`+ Polish` → `Providers & Keys`)**:
   - Connect any BYOK API key (stored in `libsecret`) or point **Local OpenAI-compatible** at `Ollama` (`http://127.0.0.1:11434/v1`), `llama-server`, or `vLLM`.
4. **Teach Harness Memory (`Companion Seal` `?` badge or `Memory`)**:
   - Review uncertain proper nouns as flashcard **Memory Cards** with audio snippet playback and 1-click Workspace self-healing, and attach local Git repositories under **Project Context**.

---

## User Paths & Keyboard Shortcuts

| Path / Shortcut | Purpose |
| :--- | :--- |
| `~/.local/share/voice-harness/archive.db` | SQLite WAL + FTS5 archive database |
| `~/.local/share/voice-harness/media/` | Managed `.opus` / imported media copies (`Link in-place` files stay at their original paths) |
| `~/.local/share/voice-harness/models/` | Bundled `silero-vad-v6.2-F32.gguf` and downloaded GGUF speech models |
| `~/.cache/huggingface/hub/` & `~/.local/share/com.pais.handy/models/` | Read-only zero-copy shared GGUF model discovery |
| `~/.config/voice-harness/theme.css` | Live hot-reloaded user CSS override canvas (`--tile-opacity`, `--glass-blur`, custom tokens) |
| `Ctrl+Shift+R` | Start / stop recording |
| `Ctrl+K` | Instant 6-facet FTS5 archive search with jump-to-timestamp |
| `Space` | Play / pause active Capture media (when outside text inputs) |
| `Enter` / `Backspace` (at block start) | Proportionally split / merge adjacent **Transcript** blocks while preserving timestamps |

---

## Verification Suite

```bash
# Rust core + boundary contract + loopback HTTP 206 + Tauri unit tests
cargo test --workspace

# React 25-50-25 workbench workflow tests (Vitest + Testing Library)
pnpm test

# Production TypeScript + Vite bundle check
pnpm build

# Binding DESIGN.md v1.0 token, 4px spacing grid, WCAG AA contrast & English copy guardrail
python3 check-design.py --root .
```

## Architecture & Governance Documents

- Domain vocabulary: [`GLOSSARY.md`](./GLOSSARY.md)
- Visual, token & layout constitution: [`DESIGN.md`](./DESIGN.md)
- Architectural Decision Record: [`docs/adr/0001-tauri-linux-pipewire-cpu-first-e1.md`](./docs/adr/0001-tauri-linux-pipewire-cpu-first-e1.md)
