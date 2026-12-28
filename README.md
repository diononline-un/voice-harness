# Voice Harness

**Local-first voice capture, transcription, and working memory for Linux, macOS, and Windows.**

Voice Harness turns live meetings, quick voice dictations, and imported audio into searchable project context, tracked commitments, and structured notes — running locally on your machine with zero meeting bots and zero cloud lock-in.

> **Current release:** `v2.1.5` · **Platforms:** Linux (`.AppImage`, `.deb`, `.rpm`) · macOS Apple Silicon (`.dmg`, `.app.tar.gz`) · Windows x64 (`-setup.exe`, `.msi`) · **License:** MIT  
> **Stack:** Tauri v2 · Rust (`vh-core`) · PipeWire / CoreAudio / WASAPI (`cpal 0.18`) · SQLite FTS5 · `XChaCha20-Poly1305` Sync · `transcribe.cpp` · `llama.cpp` · React 18 / TypeScript

![Voice Harness — Problem to Local-First Solution](docs/assets/voice-harness-problem-solution.svg)

---

## The Problem → How Voice Harness Solves It

Knowledge workers, consultants, and developers usually split spoken work across three disconnected tools — and accept intrusive bots or cloud lock-in as the price:

| Everyday Friction | Tools Commonly Used | How Voice Harness Handles It Locally |
|---|---|---|
| **Meeting bots join NDA calls** | Granola, Krisp Work, Otter, Fireflies | Bot-free OS-native dual-track capture (`PipeWire` + opt-in Virtual `Voice Harness Output`, `CoreAudio Process Tap`, `WASAPI Loopback`) — zero bots enter the room |
| **Disconnected voice dictation** | handy.computer, Wispr Flow, Superwhisper | Global dictation triggers on Linux Wayland (`--toggle-dictate`, `SIGUSR2`), macOS, and Windows (`\\.\pipe\voice-harness-ctl`) with clipboard-preserving Unicode paste (`äöüß`) |
| **Context lost across meetings** | Ad-hoc Notion / Obsidian pages | Auto-tagged archive with editable `Persons ↔ Projects ↔ Commitments` hub, Pre-Call Briefs, E2EE multi-device CRDT sync, 1-click Notion export, and a 10-tool local MCP server |
| **Internal remarks leak into recaps** | Single-buffer note editors | Isolated `capture_private_notes` table blocked across Polish prompts, Client Recaps, Rolling Briefs, Skills mining, all 10 MCP tools, and default sync |

### How It Fits a Normal Workday
1. **Before a call:** Open the Calendar split pane or Daily Scrub to read the auto-generated **Pre-Call Brief** (linked Project status, last decisions, open `I owe` / `They owe` commitments). Jot agenda bullets in `My Notes`.
2. **During the call:** Start `Record Meeting` (or let the optional Always-On Call Listener prompt/auto-record with a 5-second cancel countdown). Track `Mic | Sys` live levels with 12-second silence alerts and 1-click **Pause / Resume** without splitting the capture. Keep sensitive thoughts in blurred **Private Notes**.
3. **After the call:** Local `transcribe.cpp` transcribes and diarizes Track 0 (`Self`) vs. Track 1 (`Remote/Sys`), then **Auto-Wrap** runs Hybrid Notes merge (`My Notes` + verbatim transcript without overwriting what was actually said), extracts commitments with DE+EN deadlines, auto-tags the capture, and links matching Projects and People.
4. **Next morning & in coding agents:** Review open commitments in **Daily Scrub**, copy a clean **Client Recap** or **Notion-Ready Markdown**, sync encrypted deltas to another laptop via Syncthing/Nextcloud/iCloud/OneDrive, or query the archive directly from Claude Desktop / Cursor over stdio MCP.

---

## Bot-Free Audio Across Linux, macOS & Windows

![Cross-Platform Dual-Track Audio Graph](docs/assets/voice-harness-audio-graph.svg)

All three operating systems share the same lock-free SPSC ring buffers, 48 kHz mono resampler (`downmix_and_resample_to_48k_mono`), 200 ms dual-track jitter watermark (`drain_capture_rings`), live RMS meters, and crash-safe page-flushed **48 kHz Ogg Opus** writer (`OpusTrackWriter`).

| OS | System / Call Audio Capture | Mic Capture | Local ASR / LLM Accel | IPC & Autostart | Keyring |
|---|---|---|---|---|---|
| **Linux** | PipeWire passive link tees + opt-in Virtual `Voice Harness Output` `Audio/Sink` (`priority.session=100`, `<10 ms` passthrough, auto-failover) | PipeWire `Audio/Source` (`preferredMicDeviceId`) | CPU + Vulkan | `0600` Unix socket (`$XDG_RUNTIME_DIR/voice-harness.ctl.sock`) + `SIGUSR2` · XDG `.desktop` | `libsecret-1` |
| **macOS 14.2+** | CoreAudio Process Tap (`AudioHardwareCreateProcessTap` via `cpal 0.18`, zero Screen Recording prompt) | CoreAudio input (`cpal 0.18` + `system_profiler` fallback) | Apple Silicon Metal (`-ngl 99`) + CPU | `0600` Unix socket (`$TMPDIR/voice-harness.ctl.sock`) · `LaunchAgents` plist | macOS Keychain (`security -i`) |
| **Windows 10/11** | WASAPI Loopback (`AUDCLNT_STREAMFLAGS_LOOPBACK` via `cpal 0.18`) + third-party virtual cable detection (VB-Cable, VoiceMeeter) | WASAPI `eCapture` (`cpal 0.18`) | Vulkan / CPU AVX2 | Named Pipe (`\\.\pipe\voice-harness-ctl`) · `HKCU\...\Run` | Credential Manager (`CredReadW`/`CredWriteW`) |

---

## Privacy Firewall & Zero-Cloud Encrypted Sync

![Privacy Firewall & Encrypted Sync](docs/assets/voice-harness-privacy-sync.svg)

Voice Harness is built for sensitive DACH/EU work (NDA client calls, consulting, engineering, legal, research):

1. **Zero meeting bots:** Audio capture runs inside your desktop audio graph. Obtain participant consent before recording conversations (§ 201 StGB / GDPR).
2. **Hard `capture_private_notes` firewall:** Private notes live in an isolated SQLite table and stay strictly excluded from LLM Polish prompts, Auto-Wrap, Client Recap generation, Rolling Project Briefs, Skill mining, all 10 MCP tools, and default encrypted sync.
3. **Local PII Pseudonymizer:** Replaces detected personal identifiers (`[PERSON_N]`, `[EMAIL_N]`, `[IBAN_N]`, `[PHONE_N]`) locally before optional external LLM or MCP handoff.
4. **Encrypted Multi-Device Sync (zero proprietary cloud):** Point any workspace at a Syncthing, Nextcloud, iCloud Drive, OneDrive, or NAS folder. `Argon2id` derives the 32-byte key stored strictly in OS keyring; append-only `ops-*.jsonl.enc` segments, checkpoints, snapshots, and opt-in `blobs/<sha256>.opus.enc` files use `XChaCha20-Poly1305` with fresh 24-byte CSPRNG nonces and AAD domain binding. CRDT convergence uses Hybrid Logical Clocks (`HLC`), LWW registers, immutable transcript bases, OR-Sets (with `OrSetRemove` for detached tags/links), `TombstoneEntity` deletes, plus `harness_vocab` and `harness_skills` sync.
5. **Per-Area Retention Policies:** Automatically prune unpinned audio after `7d`–`365d` per area (`Meetings`, `Conversations`, `Recordings`, `Journal`) while keeping transcripts, Hybrid Notes, and Polish outputs searchable.

```mermaid
flowchart LR
    subgraph OS["OS Audio & Triggers"]
        A["Mic + Call Audio\n(PipeWire / CoreAudio / WASAPI)"]
        T["Global Triggers\n(Unix Socket / SIGUSR2 / Named Pipe)"]
    end

    subgraph Core["vh-core (Local Rust Engine)"]
        R["48 kHz SPSC Rings\n+ OpusTrackWriter"]
        ASR["transcribe.cpp\n+ Silero VAD + Nemotron-3"]
        LLM["llama-server Sidecar\n(CPU / Vulkan / Metal)"]
        DB[("SQLite FTS5\nArchive + CRM Hub")]
        FW["capture_private_notes\n(Isolated Table)"]
        SYNC["E2EE CRDT Sync\n(Argon2id + XChaCha20)"]
    end

    subgraph Out["Outputs & Integrations"]
        UI["Tauri v2 + React Workbench\n(Smoky / Light Glassy)"]
        MCP["10-Tool Local MCP\n(Claude Desktop / Cursor)"]
        EXP["Client Recap\n& Notion-Ready MD"]
    end

    A --> R --> ASR --> DB
    T --> UI
    DB --> LLM --> DB
    DB --> UI
    DB --> MCP
    DB --> EXP
    DB <--> SYNC
    FW -. "Blocked by default" .-x LLM
    FW -. "Blocked" .-x MCP
    FW -. "Blocked" .-x EXP
    FW -. "Local-Only default" .-x SYNC
```

---

## Verified Scale & Latency (`v2.0` Stress Harness)

Measured by the repeatable 5-stage stress harness ([podcast_stress_harness.rs](crates/vh-core/examples/podcast_stress_harness.rs), full report in [v20-stress-report.json](docs/benchmarks/v20-stress-report.json)) on a 60-minute synthetic DE+EN multi-speaker recording and a 500-capture / 50,000-block / 1,200-commitment archive (`allPassed: true`):

| Stage | Metric | Result | Budget / Target |
|---|---|---|---|
| **1. Decode & Waveform** | 60 min audio decode + 3,601 peaks | `464.16 ms` | Pass |
| **2. VAD & Diarization** | 600 turns, 200 aligned blocks | `4422.7×` real-time (`813.99 ms`) | `0` dropped words · `0` phantom turns |
| **3. Auto-Tag & Skills** | Skill match latency (50 queries) | `p50 = 0.04 ms` · `p95 = 0.08 ms` | `< 5.0 ms` p95 |
| **4. Polish & Firewall** | GBNF schema + private canary scan | `0 / 13` canary leaks | `0` leaks |
| **5. Archive FTS5 Search** | 500 captures / 50,000 blocks | `p50 = 3.71 ms` · `p95 = 6.84 ms` | `< 15.0 ms` p95 |
| **5. MCP `daily_digest`** | Cross-hub digest query | `p50 = 9.15 ms` · `p95 = 9.46 ms` | `< 15.0 ms` p95 |
| **5. MCP `get_project_brief`** | Project brief + commitments | `p50 = 9.16 ms` · `p95 = 9.32 ms` | `< 15.0 ms` p95 |
| **5. MCP `get_person_context`** | Person profile + history | `p50 = 8.75 ms` · `p95 = 9.11 ms` | `< 15.0 ms` p95 |
| **Memory** | Peak RSS during 60m + 500-capture run | `341.7 MiB` | Local laptop friendly |

---

## Capabilities Shipped (`v2.1.5`)

- **Hyprland / Wayland Tiling-WM Companion Pill Fix (`v2.1.5`):** Sets Wayland fixed-size hints (`min_inner_size == max_inner_size` at `460 × 56 px`) and transparent window backgrounds, auto-floats/resizes/centers the Companion Pill (below Waybar/reserved bars, portrait-monitor aware) and pins it across workspaces via Hyprland IPC (plus Sway fallback), docks the Live Scratchpad top-right, and locks `.vh-companion-pill.is-standalone` to `48 px` height so tiling WMs can never stretch it to `100vh`.
- **Single-Instance Enforcement, Instant `Notes` & Persistent Updates (`v2.1.4`):** Process-wide single-instance lock (`flock` on Unix / named mutex on Windows) forwards duplicate launches to show the existing window with safe `--relaunch` handoff; `<audio>`/`<video>` mount lazily only on `Play` and GStreamer reuses a single persistent scanner (`GST_REGISTRY_REUSE_PLUGIN_SCANNER=yes`) so opening `Notes` is instantaneous; Linux AppImage updates persist to `~/.local/share/voice-harness/VoiceHarness.AppImage` (following symlinks, updating `.desktop` launchers/autostart/XDG overrides/`~/.local/bin/voice-harness`, and self-promoting from `updates/` on startup) so quitting never regresses to an older build.
- **Linux AppImage Stability, Lazy Media Loading & Crash Diagnostics (`v2.1.3`):** Bundles GStreamer media plugins (`bundleMediaFramework: true`) with an isolated AppImage registry cache and startup env safeguards so WebKitGTK never crashes when opening `Notes`, switches audio/video elements to `preload="none"`, sanitizes stale AppImage GTK/GStreamer env vars across 1-click update relaunches, resolves exact GitHub asset URLs in `latest.json`, and adds a React `ErrorBoundary` plus Rust `<config_dir>/crash.log` panic logging.
- **Contextual Companion Pill, Detachable Live Scratchpad & Flagged Moments (`v2.1.2`):** Always-on-top glassy status pill shown only while recording, dictating, transcribing, or confirming a detected call (0-FPS idle, toggleable in `Settings → Audio & Look`) with live `Mic | Sys` RMS meters, silence alerts, `Flag [MM:SS]` timestamp markers, and a detachable always-on-top **Live Scratchpad** supporting interactive `- [ ]` / `- [x]` checklists in `Hybrid Notes` plus a 1-click switch to blurred, firewalled `Private Notes` (`capture_private_notes`).
- **Virtual Output & Bot-Free Capture:** Opt-in Linux PipeWire `Voice Harness Output` `Audio/Sink`, cross-platform `cpal 0.18` live Mic + System Loopback capture on macOS 14.2+ and Windows 10/11, live `Mic | Sys` RMS meters, 12-second silence alert, Pause/Resume, Always-On Call Listener (`Off | Notify | Auto-Record`), retroactive calendar linking (`±25 min`), and 6-second Undo toast on delete.
- **100% Local AI (+ Optional Hybrid & Cloud Modes):** Switch cleanly between **`100% Local`**, **`Hybrid`**, and **`Cloud API (Low-RAM)`** (BYOK / Zero-Retention). Includes `transcribe.cpp` native runtime installer (`.tar.gz` on Linux/macOS, `.zip` via PowerShell `Expand-Archive` on Windows, `dlopen` / `LoadLibraryW` FFI), Silero VAD, **Nemotron-3 Diarization**, and supervised `llama-server` GGUF sidecar with CPU ↔ Vulkan/Metal switching, HTTP `Range` resume, and 3-stage GBNF anti-hallucination reconciliation.
- **Hybrid Notes, Local CRM Hub & Daily Rituals:** Granola-style `My Notes` merge preserving verbatim transcripts, auto-tagging and auto-sort, inline-editable `Persons`, `Projects`, deterministic **Rolling Briefs**, bidirectional **`I owe` / `They owe` / `Mutual`** commitments with DE+EN deadline parsing, Morning/Evening rituals, and local self-coaching review.
- **Self-Improving Local Skills (`SKILL.md`) & Harness Memory:** Deterministic 0-LLM pattern mining synced atomically to YAML-frontmatter `SKILL.md` files with approval gates, `👍/👎` feedback, 1-step rollback, workspace vocabulary (`HarnessVocab`), non-destructive transcript self-healing, and linked repo context powering optional **Voicey** hints.
- **Encrypted Multi-Device Sync:** Transport-agnostic folder sync (`Syncthing`, `Nextcloud`, `iCloud Drive`, `OneDrive`, NAS) with `Argon2id` + `XChaCha20-Poly1305`, HLC + CRDT convergence (including `OrSetRemove`, `TombstoneEntity`, `harness_vocab`, and `harness_skills`), `Local-Only` private notes default, and opt-in encrypted `.opus` blobs (`Text & Context Only` default).
- **1-Click Exports, Calendar Connectors & 10-Tool MCP Server:** Google Calendar (ICS / OAuth REST API), Outlook / M365 (ICS / Graph API), Notion Database export + Notion-ready Markdown, and stdio JSON-RPC 2.0 MCP server (`voice-harness --mcp`):
  `list_workspaces`, `list_captures`, `get_capture_transcript`, `search_archive`, `generate_summary_and_action_items`, `list_upcoming_calendar`, `get_project_tracking`, `get_project_brief`, `get_person_context`, `daily_digest`.

---

## Installation & Updates

Download the latest release from [GitHub Releases](https://github.com/diononline-un/voice-harness/releases):

### Linux
- **AppImage (recommended for 1-click in-app updates):**
  ```bash
  chmod +x Voice-Harness_*.AppImage
  ./Voice-Harness_*.AppImage
  ```
- **Debian / Ubuntu (`.deb`):** `sudo apt install ./voice-harness_*.deb`
- **Fedora / openSUSE (`.rpm`):** `sudo dnf install ./voice-harness-*.rpm`

### macOS (Apple Silicon, macOS 14.2+)
- Download **`VoiceHarness_*_aarch64.dmg`** (or `.app.tar.gz` for updater installs), drag **Voice Harness** into `/Applications`, and grant **Microphone** + **System Audio Recording** permissions when prompted.
- Note: CoreAudio Process Tap runs on macOS 14.2+ without requiring the full Screen Recording prompt.

### Windows (x64, Windows 10 2004+ / Windows 11)
- Download **`VoiceHarness_*_x64-setup.exe`** (NSIS installer, recommended for updates) or **`VoiceHarness_*_x64_en-US.msi`** (WiX).
- First launch uses standard user-mode WASAPI audio sessions (no admin rights or kernel audio driver required).

### Built-In 1-Click Auto-Updater
Voice Harness checks the unified multi-OS `latest.json` manifest quietly on startup and shows a subtle `Update vX.Y.Z` badge in the top dock when a newer release exists:
- **Linux AppImage:** Resumable download, atomic `$APPIMAGE` swap clearing stale mount env vars, clean relaunch.
- **Linux `.deb` / `.rpm`:** Runs `pkexec apt install -y` or `pkexec dnf install -y` with a copyable terminal fallback.
- **macOS / Windows:** Resolves the matching `darwin-aarch64` (`.app.tar.gz` / `.dmg`) or `windows-x86_64` (`-setup.exe` / `.msi`) release asset channel directly.

### Global Dictation Keybinds & CLI Triggers
Bind your desktop hotkey directly to the IPC control CLI — zero background keylogger hooks or `input`-group permissions required:

- **Hyprland (`hyprland.conf`):**
  ```conf
  bind = SUPER, D, exec, voice-harness --toggle-dictate
  ```
  Voice Harness automatically floats, sizes, pins, and top-centers the `Voice Harness Pill` (and floats the `Live Scratchpad`) via Hyprland IPC. Optional static rules for zero-flash first frame (Hyprland 0.53+):
  ```conf
  windowrule = float on, pin on, size 460 56, match:title ^(Voice Harness Pill)$
  windowrule = float on, size 380 460, match:title ^(Voice Harness — Live Scratchpad)$
  ```
- **niri (`config.kdl`):**
  ```kdl
  Super+D { spawn "voice-harness" "--toggle-dictate"; }
  ```
- **Sway (`config`):**
  ```conf
  bindsym $mod+d exec voice-harness --toggle-dictate
  ```
- **Zero-fork Linux/Unix signal toggle:** `pkill -USR2 voice-harness` (always use `SIGUSR2`, never `SIGUSR1` — WebKitGTK's JavaScriptCore GC uses `SIGUSR1` internally).
- **Windows:** Invoke `voice-harness.exe --toggle-dictate` (forwards via Named Pipe `\\.\pipe\voice-harness-ctl`). Supported flags across all OSes: `--toggle-dictate`, `--toggle-recording`, `--cancel`, `--show`, `--start-hidden`.

### Connect to Claude Desktop / Coding Agents (MCP)
Configure automatically in `Settings → Connectors` (1-click install) or manually in `claude_desktop_config.json`:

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

## Architecture & Development

### Workspace Layout
- `crates/vh-core` — Pure Rust core library (`pipewire_linux`, `pipewire_virtual_sink`, `coreaudio_macos`, `wasapi_windows`, `cpal_audio`, DSP/VAD, `transcribe.cpp` & Cloud STT backends, managed `llama-server` sidecar, SQLite/FTS5 archive, Hub/CRM/Commitments, Polish & Hybrid Notes, Skills Engine, Harness Memory, `sync.rs` E2EE CRDT sync, MCP stdio server, Auto-Updater, stress harness).
- `src-tauri` — Thin Tauri v2 desktop shell (IPC commands, 3-state system tray, Unix control socket / Windows Named Pipe, `SIGUSR2` handler, OS-native paste bridge, WebKitGTK DMA-BUF / VRR tuning, platform icons `.png`/`.icns`/`.ico`).
- `src` — React 18 + TypeScript + Vite workbench with Smoky/Light Glassy & solid themes plus live user CSS canvas (`~/.config/voice-harness/theme.css`).
- `DESIGN.md` & `GLOSSARY.md` — Binding UI design constitution and domain vocabulary (`python3 check-design.py --root .`).
- `docs/assets/` — Version-controlled architecture & problem-solution SVG diagrams.

### Architecture Decisions & Roadmap
- [docs/ROADMAP_V20_VISION.md](docs/ROADMAP_V20_VISION.md) — v2.0 engineering blueprint and current shipped status matrix (plus remaining physical macOS/Windows hardware QA checklist).
- [docs/adr/0001-tauri-linux-pipewire-cpu-first-e1.md](docs/adr/0001-tauri-linux-pipewire-cpu-first-e1.md) — Initial E1 architecture decision (Tauri v2, Linux/PipeWire-first, CPU/RAM-first).
- [docs/adr/0002-v20-virtual-sink-e2ee-sync-cross-platform.md](docs/adr/0002-v20-virtual-sink-e2ee-sync-cross-platform.md) — v2.0 decision record (Virtual PipeWire sink, E2EE folder CRDT sync, `cpal 0.18` + Win32 native backends).
- [docs/DESIGN_LOOP_LOG.md](docs/DESIGN_LOOP_LOG.md) — Chronological engineering & visual verification log (`v1.0` through `v2.0.1`).

### Verification Commands
Run all four checks before committing or cutting a release:

```bash
pnpm install
cargo test --workspace -q          # Run vh-core & Tauri Rust test suites
pnpm test                          # Run Vitest frontend test suite
pnpm build                         # Typecheck (tsc) & bundle frontend (Vite)
python3 check-design.py --root .   # Enforce DESIGN.md contrast, token & UI rules
```

Local desktop development:

```bash
pnpm dev                           # Frontend dev server on :1420
cargo tauri dev                    # Full Tauri v2 desktop app
```

*(Requires Rust 1.85+, Node.js 22+, `pnpm`, and OS audio/webview headers — see `.github/workflows/release.yml` for exact Linux, macOS, and Windows CI dependencies.)*

## License

MIT — see `Cargo.toml`.
