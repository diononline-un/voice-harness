# Voice Harness

**Local-first voice capture, transcription, and working memory for Linux, macOS, and Windows.**

Voice Harness turns live meetings, quick voice dictations, and imported audio into searchable project context, tracked commitments, and structured notes — running locally on your machine with zero meeting bots and zero cloud lock-in.

> **Current release:** `v2.0.0` · **Stack:** Tauri v2 · Rust (`vh-core`) · PipeWire / CoreAudio / WASAPI · SQLite FTS5 · XChaCha20-Poly1305 Sync · `transcribe.cpp` · `llama.cpp` · React 18 / TypeScript

---

## What Voice Harness Replaces

Knowledge workers and developers typically split spoken work across three disconnected tools:

| Category | Cloud / Single-Purpose Tools Replaced | How Voice Harness Handles It Locally |
|---|---|---|
| **Meeting notetakers** | Granola, Krisp Work, Otter, Fireflies | Bot-free dual-track capture (`PipeWire`, `CoreAudio`, `WASAPI`), Virtual `Voice Harness Output` routing, Hybrid Notes merge, speaker diarization, and firewalled Private Notes |
| **Voice dictation** | handy.computer, Wispr Flow, Superwhisper | Global triggers across Linux Wayland (`--toggle-dictate`, `SIGUSR2`), macOS, and Windows with clipboard-preserving paste safe for German + English (`äöüß`) |
| **Scattered meeting pages** | Ad-hoc Notion / Obsidian docs | Auto-tagged, auto-sorted local archive with E2EE multi-device sync, editable `Persons ↔ Projects ↔ Commitments` hub, 1-click Notion export, and a 10-tool local MCP server |

---

## Capabilities Shipped Today (v2.0.0)

### Virtual Audio Output, Bot-Free Capture & Cross-Platform Triggers
- **Opt-in Virtual `Voice Harness Output` (Linux PipeWire):** Creates a low-priority `Audio/Sink` routing call/browser audio to your real headphones with zero feedback-loop guards, unplug failover, clean exit teardown, and automatic Track 1 capture on `Record Meeting`.
- **Cross-Platform Audio Backends:** Linux PipeWire `Mic + App` dual-track capture, macOS CoreAudio Process Tap (`macOS 14.2+`) with ScreenCaptureKit fallback (`13.0–14.1`), and Windows WASAPI Process Loopback (`Win10 2004+ / Win11`) with device loopback fallback.
- **Encrypted Local-First Multi-Device Sync:** Sync across Syncthing, Nextcloud, iCloud Drive, OneDrive, or NAS folders using append-only `XChaCha20-Poly1305` event logs (`Argon2id` key stored solely in OS keyring), HLC + CRDT merge, `Local-Only` default firewall for `capture_private_notes`, and opt-in encrypted Opus blobs (`Text & Context Only` default).
- **Live monitoring & ergonomics:** Real-time `Mic | Sys` RMS level meters, automatic 12-second silence alert, in-banner microphone switcher, 1-click **Pause / Resume** without splitting notes, retroactive calendar linking (`±25 min`), and a 6-second Undo toast on delete.
- **Always-On Call Listener:** Optional background detection (`Off | Notify | Auto-Record` with 5-second cancellable countdown) combining duplex streams, camera activity, and calendar matching.
- **Global Dictation, Clipboard-Preserve Paste & System Tray:** Instant control socket (`$XDG_RUNTIME_DIR/voice-harness.ctl.sock` / `$TMPDIR` / Named Pipe), `SIGUSR2` toggle on Unix, OS-native paste (`wtype`/`dotool`/`ydotool` on Wayland, `Cmd+V` on macOS, `Ctrl+V` on Windows), 3-state tray icon, Close-to-Tray, and login autostart.
- **60-Minute & 500-Capture Stress Benchmark:** Verified repeatable pipeline harness (`docs/benchmarks/v20-stress-report.json`) — 60 min audio decode/VAD/diarization at `4337×` real-time, `0` dropped words, `0` canary leaks across 13 firewall surfaces, and FTS5 / MCP queries (`p95 < 12 ms` across 500 captures / 50,000 blocks).

### 100% Local AI — with Optional Hybrid & Cloud Modes
- **Three setup profiles:** Switch cleanly between **`100% Local`**, **`Hybrid`**, and **`Cloud API (Low-RAM)`** (BYOK / Zero-Retention enterprise endpoints).
- **Local Speech-to-Text & Diarization (`transcribe.cpp`):** Hardware-tiered CPU and Vulkan GPU inference with curated Parakeet, Cohere, and Whisper GGUF models, Silero VAD chunking, bleed gating, and **Nemotron-3 Diarization** (8-speaker neural diarizer).
- **Managed `llama-server` GGUF Sidecar:** 1-click runtime installer and curated Apache-2.0 DE+EN GGUF catalog (e.g., Qwen 3.5, Gemma 4, Muse Glimmer) with live CPU (`-ngl 0`) ↔ Vulkan GPU (`-ngl 99`) switching, resumable streaming downloads (`Range` + throttled progress bars), and 3-stage GBNF anti-hallucination reconciliation.

### Hybrid Notes, Local CRM Hub & Daily Workflows
- **Granola-style Hybrid Notes Merge:** Write scratchpad bullets in `My Notes` before, during, or after a call; Polish merges your agenda and live notes with the verbatim transcript without ever mutating the spoken source of truth.
- **Auto-Tagging & Auto-Sort Pipeline:** Automatically classifies captures into workspace areas, extracts tags, runs single-pass Auto-Wrap (Polish + Commitments), and links related projects and people.
- **Editable Local CRM & Project Hub:** Unified `Files | Projects | Persons | Topics` SQLite graph tracking inline-editable Person profiles, Project status & deterministic **Rolling Briefs**, and bidirectional **`I owe` / `They owe` / `Mutual`** commitments with DE+EN deadline parsing and deferral counters.
- **Daily / Evening Scrub & Personal Review:** Morning brief with pre-call context strips, Morning Braindump & Evening *"Speak it down"* rituals with calendar push, and a strictly local self-coaching view (talk ratio, filler/hedging cues, zero-outcome call audit).
- **Firewalled Private Notes & Client Recap:** Blurred-by-default Private Notes stored in an isolated table (`capture_private_notes`) so 1-click **Client Recap** drafts and exports never leak internal remarks.
- **1-Click Notion-Ready Export & Calendar Connectors:** Direct Google Calendar (ICS / OAuth REST API), Outlook / Microsoft 365 (ICS / Graph API), and Notion Database export with connection testing, property mapping, and Markdown / JSON archive exports.

### Self-Improving Local Skills, Memory & MCP Server
- **Local Self-Improving Skill Engine (`SKILL.md`):** Deterministic, 0-LLM pattern mining over confirmed edits, recurring meeting formats, and recap structures — synced atomically to human-readable YAML-frontmatter `SKILL.md` files with approval gates, `👍/👎` feedback, 1-step rollback, and stale compaction.
- **Harness Memory Cards:** Workspace vocabulary (`HarnessVocab`), 1-click non-destructive transcript self-healing, and linked GitHub / local repo context powering optional live **Voicey** context cards.
- **10-Tool Local MCP Server (`voice-harness --mcp`):** Stdio JSON-RPC 2.0 server for Claude Desktop, Cursor, and local coding agents:
  - `list_workspaces`, `list_captures`, `get_capture_transcript`, `search_archive`
  - `generate_summary_and_action_items`, `list_upcoming_calendar`, `get_project_tracking`
  - `get_project_brief`, `get_person_context`, `daily_digest`

---

## Installation & Updates (Linux)

Download the latest release from [GitHub Releases](https://github.com/diononline-un/voice-harness/releases):

- **AppImage (recommended for 1-click in-app auto-updates):**
  ```bash
  chmod +x Voice-Harness_*.AppImage
  ./Voice-Harness_*.AppImage
  ```
- **Debian / Ubuntu (`.deb`):**
  ```bash
  sudo apt install ./voice-harness_*.deb
  ```
- **Fedora / openSUSE (`.rpm`):**
  ```bash
  sudo dnf install ./voice-harness-*.rpm
  ```

### Built-In 1-Click Auto-Updater
Voice Harness checks GitHub Releases quietly on startup and shows a subtle `Update vX.Y.Z` badge in the top dock when a newer build is available:
- **AppImage:** Downloads with resumable progress, atomically swaps `$APPIMAGE`, clears stale mount environment variables, and relaunches automatically.
- **`.deb` / `.rpm`:** Runs `pkexec apt install -y` or `pkexec dnf install -y` (with a copyable terminal fallback if cancelled) and relaunches cleanly.

### Wayland Global Dictation Keybinds
Bind your compositor directly to the control socket CLI — no `input` group privileges or background keylogger hooks required:

- **Hyprland (`hyprland.conf`):**
  ```conf
  bind = SUPER, D, exec, voice-harness --toggle-dictate
  ```
- **niri (`config.kdl`):**
  ```kdl
  Super+D { spawn "voice-harness" "--toggle-dictate"; }
  ```
- **Sway (`config`):**
  ```conf
  bindsym $mod+d exec voice-harness --toggle-dictate
  ```
- **Zero-fork signal toggle:** `pkill -USR2 voice-harness` (always use `SIGUSR2`, never `SIGUSR1` — WebKitGTK's JavaScriptCore GC uses `SIGUSR1` internally).

### Connect to Claude Desktop / Coding Agents (MCP)
Add the local stdio server in `Settings → Connectors` (1-click install) or manually in `claude_desktop_config.json`:

```json
{
  "mcpServers": {
    "voice-harness": {
      "command": "/path/to/voice-harness",
      "args": ["--mcp"]
    }
  }
}
```

---

## Privacy & GDPR Architecture

Voice Harness is built for sensitive DACH/EU work (NDA client calls, consulting, engineering, legal, research):

1. **Zero meeting bots:** All audio capture runs locally through your desktop audio graph. Remember to obtain participant consent before recording conversations (§ 201 StGB / GDPR).
2. **Zero cloud lock-in:** Your database (SQLite + FTS5), Opus recordings, Polish outputs, and `SKILL.md` playbooks live in standard local directories under your user profile. No account signup required.
3. **Hard `capture_private_notes` firewall:** Private notes are stored in a dedicated table and strictly excluded from LLM Polish prompts, Client Recap generation, Rolling Project Briefs, Skill mining, and all 10 MCP tools.
4. **Local PII Pseudonymizer:** Replaces detected personal identifiers (`[PERSON_N]`, `[EMAIL_N]`, `[IBAN_N]`, `[PHONE_N]`) locally before optional external LLM or MCP handoff.
5. **Per-Area Retention Policies:** Automatically prune unpinned audio files after `7d`–`365d` per area (`Meetings`, `Conversations`, `Recordings`, `Journal`) while keeping transcripts, Hybrid Notes, and Polish outputs searchable.

---

## Cross-Platform & Multi-Device Roadmap (`v2.0`)

`v1.9.0` completes the Linux/Wayland daily-driver foundation. The **`v2.0`** engineering blueprint is documented in **[docs/ROADMAP_V20_VISION.md](docs/ROADMAP_V20_VISION.md)** and covers:

1. **Cross-Platform Desktop (`Linux + macOS + Windows`):** Native `AudioCaptureSource` adapters (CoreAudio Process Tap / ScreenCaptureKit on macOS, WASAPI Loopback on Windows), OS-native Tray / Autostart / Text Injection, and a multi-OS GitHub Actions release matrix (`.AppImage/.deb/.rpm`, `.dmg`, `.msi/.exe`).
2. **Local-First Encrypted Multi-Device Sync:** Zero-cloud-lock-in sync over Syncthing, Nextcloud, or iCloud Drive using encrypted append-only JSONL logs + deterministic CRDT snapshots (text & commitments always synced; audio blobs opt-in).
3. **Virtual `Voice Harness Output` Audio Device:** Dedicated virtual `Audio/Sink` with low-latency passthrough loopback to your real headphones/DAC so browser calls (Google Meet, Teams Web, Discord, Jitsi) route cleanly without per-tab stream hunting.
4. **Showcase UI Benchmarking & Real-Audio Stress Harness:** Automated 1h+ multi-speaker podcast ingest verification and multi-viewport visual benchmarking against `DESIGN.md`.

---

## Architecture & Development

### Workspace Layout
- `crates/vh-core` — Pure Rust core library (PipeWire capture, DSP/VAD, `transcribe.cpp` & Cloud STT backends, managed `llama-server` sidecar, SQLite/FTS5 archive, Hub/CRM/Commitments, Polish & Hybrid Notes, Skills Engine, Harness Memory, MCP stdio server, Auto-Updater, seam & integration tests).
- `src-tauri` — Thin Tauri v2 desktop shell (IPC commands, 3-state system tray, Unix control socket, `SIGUSR2` handler, Wayland paste bridge, WebKitGTK DMA-BUF / VRR tuning).
- `src` — React 18 + TypeScript + Vite workbench with Smoky/Light Glassy & solid themes plus live user CSS canvas (`~/.config/voice-harness/theme.css`).
- `DESIGN.md` & `GLOSSARY.md` — Binding UI design constitution and domain vocabulary (`python3 check-design.py --root .`).
- `docs/` — Product strategy (`PRODUCT_STRATEGY_V13.md`), competitive benchmark (`ROADMAP_V17_BENCHMARK.md`), v2.0 vision (`ROADMAP_V20_VISION.md`), and engineering loop log (`DESIGN_LOOP_LOG.md`).

### Prerequisites (Linux)
Install Rust stable, Node.js 22+, `pnpm`, and system headers for Tauri v2 + PipeWire + Opus + `libsecret` (see `.github/workflows/release.yml` for the exact Ubuntu/Debian package list).

### Verification Commands
Run all four checks before committing or cutting a release:

```bash
pnpm install
cargo test --workspace -q          # Run vh-core & Tauri Rust test suites
pnpm test                          # Run Vitest frontend test suite
pnpm build                         # Typecheck (tsc) & bundle frontend (Vite)
python3 check-design.py --root .   # Enforce DESIGN.md contrast, token & UI rules
```

For local desktop development:

```bash
pnpm dev                           # Frontend dev server on :1420
cargo tauri dev                    # Full Tauri v2 desktop app
```

## License

MIT — see `Cargo.toml`.
