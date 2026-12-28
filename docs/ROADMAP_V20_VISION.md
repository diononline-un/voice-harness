# Voice Harness v2.0 — Cross-Platform, Virtual Audio Routing & Multi-Device Vision

**Baseline:** `v1.9.0` (Linux/Wayland daily-driver milestone) · **Target:** `v2.0.0–v2.0.1`  
**Owner:** Dion · **Status:** Shipped (`v2.0.0` core + `v2.0.1` native macOS/Windows backends, CI matrix fix & Sync CRDT parity); physical macOS/Windows desktop QA ongoing  

### Shipped Status (`v2.0.0–v2.0.1`)

| Pillar | Status | Notes |
|---|---|---|
| **Pillar 1.1 — Cross-Platform Audio** | Shipped (code + CI) | PipeWire (Linux), `cpal 0.18` CoreAudio Process Tap (macOS 14.2+), `cpal 0.18` WASAPI Loopback (Windows 10/11); physical Mac/Win hardware audio QA pending |
| **Pillar 1.2 — Desktop Shell & Keyrings** | Shipped (code + CI) | Tray, Autostart, Unix socket / `SIGUSR2` / Win Named Pipe IPC, `libsecret-1` / Keychain (`security -i`) / Win CredMgr, `dlopen` / `LoadLibraryW` FFI + `.zip` unpack |
| **Pillar 1.3 — Multi-OS Release Matrix** | Shipped (`v2.0.1`) | `ubuntu-24.04`, `macos-15`, `windows-latest`, `icon.ico` + `icon.icns`, unified `latest.json` |
| **Pillar 1.4 — Encrypted Folder CRDT Sync** | Shipped (`v2.0.0–v2.0.1`) | Argon2id + XChaCha20-Poly1305, HLC, LWW, OR-Set add/remove, tombstones, `harness_vocab`, `harness_skills`, `Local-Only` private notes default, opt-in `.opus` blobs |
| **Pillar 2 — Virtual `Voice Harness Output`** | Shipped (Linux) | Opt-in PipeWire `Audio/Sink` (`priority.session=100`, `<10 ms` passthrough, auto-failover, `>40 dB` isolation) |
| **60m & 500-Capture Stress Harness** | Verified (`allPassed: true`) | `4422.7×` VAD/diarization, `0` leaks across 13 surfaces, `searchWorkspace p95 = 6.84 ms`, MCP `p95 = 9.11–9.46 ms` |

**Non-Negotiables (Anti-Bloat & Privacy):**
1. **Local-First & Zero Cloud Lock-In:** Every core workflow (capture, ASR, diarization, Hybrid Notes, Hub, Skills, MCP, Sync) works without a mandatory SaaS account.
2. **Hard Privacy Firewall:** `capture_private_notes` stays strictly excluded from LLM synthesis, Client Recaps, Rolling Briefs, Skills mining, MCP responses, and default multi-device sync unless explicitly opted in.
3. **Calm Glassy Craft (`DESIGN.md`):** Zero native `<select>`, WCAG AA contrast floors, ≤5% accent budget, 0-FPS idle on Wayland/macOS/Windows, and `python3 check-design.py --root .` passing on every commit.
4. **Ponytail Discipline:** Extend existing seams (`AudioCaptureSource`, `TranscriptionBackend`, `LlmProvider`, `VhService`) instead of rewriting working layers.

---

## 1. Pillar 1 — Cross-Platform & Multi-Device (`Linux + macOS + Windows`)

Voice Harness already isolates OS-specific audio capture behind `crates/vh-core/src/traits.rs::AudioCaptureSource` and desktop shell hooks inside `src-tauri/`. v2.0 extends these seams to macOS and Windows while keeping `vh-core` platform-agnostic and testable in headless CI.

### 1.1 `AudioCaptureSource` Backend Matrix

| OS | Primary System-Audio Capture | Fallback / Legacy Path | Mic Capture | Permission & Consent Model | Target Module |
|---|---|---|---|---|---|
| **Linux** (Shipped) | PipeWire passive link tees (`libpipewire`, merged `Node`+`Client` identity) | PipeWire default monitor (`Virtual Output` in Pillar 2) | PipeWire `Audio/Source` (`preferredMicDeviceId`) | User session PipeWire socket (`$XDG_RUNTIME_DIR/pipewire-0`), zero root | `crates/vh-core/src/pipewire_linux.rs` |
| **macOS** (v2.0) | **CoreAudio Process Tap** (`AudioHardwareCreateProcessTap` + `CATapDescription`, macOS 14.2+) — audio-only, no Screen Recording prompt | **ScreenCaptureKit** (`SCStream` audio-only configuration, macOS 13.0–14.1) | CoreAudio `AVAudioEngine` / `AudioUnit` (`kAudioUnitSubType_HALOutput`) | `NSAudioCaptureUsageDescription` + `NSMicrophoneUsageDescription` (System Audio Recording Only entitlement on 14.2+) | `crates/vh-core/src/coreaudio_macos.rs` |
| **Windows** (v2.0) | **WASAPI Process Loopback** (`ActivateAudioInterfaceAsync` + `AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS`, Windows 10 2004+ / Win11) | **WASAPI Device Loopback** (`IAudioClient` + `AUDCLNT_STREAMFLAGS_LOOPBACK` on default render endpoint) | WASAPI `eCapture` endpoint (`IMMDeviceEnumerator`) | Standard user-mode audio session (zero admin rights, zero kernel driver) | `crates/vh-core/src/wasapi_windows.rs` |

**Shared Pipeline Guarantees Across All 3 OS Backends:**
- Emit identical 48 kHz mono/stereo SPSC rings into `crates/vh-core/src/capture.rs` (`drain_capture_rings` with 200 ms dual-track jitter buffer, `OpusTrackWriter`, `SpscLevelObserver` for live `Mic | Sys` RMS meters, and 20 Hz waveform peak generation).
- Keep `AudioCaptureSource::list_streams`, `list_input_devices`, `start_session`, `pause_session`, `resume_session`, `stop_session`, and `read_live_levels` 100% uniform so `service.rs`, `listener.rs`, and the React UI need zero OS branching.
- Support optional hardware-accelerated local inference on each OS:
  - **Linux:** CPU + Vulkan (`transcribe.cpp` + `llama-server`)
  - **macOS (Apple Silicon):** Metal (`-ngl 99` default on unified memory) + CPU fallback
  - **Windows:** Vulkan / CUDA (when present) + CPU AVX2 fallback

### 1.2 Cross-Platform Desktop Shell: Tray, Autostart, Triggers, Paste & Keyring

| Subsystem | Linux (Shipped) | macOS (v2.0) | Windows (v2.0) |
|---|---|---|---|
| **System Tray (3-state)** | `libayatana-appindicator3` (StatusNotifierItem) + `Show` / `Toggle Dictate` / `Quit` | `NSStatusItem` monochrome template icon + optional `ActivationPolicy::Accessory` when hidden | `Shell_NotifyIcon` (`tray-icon`) + Close-to-Tray minimize |
| **Control IPC (`<1 ms`)** | `0600` Unix socket `$XDG_RUNTIME_DIR/voice-harness.ctl.sock` + `SIGUSR2` | `0600` Unix socket `$TMPDIR/voice-harness.ctl.sock` + AppleScript/CLI `--toggle-dictate` | Named Pipe `\\.\pipe\voice-harness-ctl` (same wire commands: `toggle_dictate`, `toggle_recording`, `cancel`, `show`) |
| **Login Autostart** | `~/.config/autostart/voice-harness.desktop` (`--start-hidden`) | `SMAppService` (macOS 13+) or `~/Library/LaunchAgents/io.diononline.voice-harness.plist` | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (per-user, no UAC) |
| **Global Dictation Trigger** | Compositor keybinds (`Hyprland`/`niri`/`Sway` → `--toggle-dictate`) | Global hotkey (`RegisterEventHotKey` / `CGEventTap` with Accessibility prompt) feeding existing `DictationCoordinator` | `RegisterHotKey` (`Win32`) feeding existing `DictationCoordinator` |
| **Clipboard-Preserve Paste** | `wl-copy` (`Stdio::null()`) → `wtype` / `dotool` / `ydotool` → `ClipboardOnly` | `NSPasteboard` save/restore → `CGEvent` synthetic `Cmd+V` (Unicode-safe for DE+EN `äöüß`) | Win32 Clipboard save/restore → `SendInput` synthetic `Ctrl+V` (UTF-16 safe) |
| **OS Keyring (BYOK & Sync Keys)** | `libsecret` (D-Bus Secret Service) | macOS Keychain (`security -i`) | Windows Credential Manager (`CredWriteW` / `CredReadW`) |

### 1.3 Multi-OS GitHub Actions Release Matrix

Extend `.github/workflows/release.yml` into a 3-platform matrix triggered on `v*` tags:

1. **`publish-linux` (`ubuntu-24.04`):** Builds `.AppImage`, `.deb`, `.rpm` + signs updater payload.
2. **`publish-macos` (`macos-15`):** Builds `aarch64-apple-darwin` (plus optional `universal-apple-darwin`) `.dmg` and `.app.tar.gz` updater archive; supports Apple Developer ID signing + `xcrun notarytool` notarization via repo secrets (`APPLE_CERTIFICATE`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID`).
3. **`publish-windows` (`windows-latest`):** Builds `x86_64-pc-windows-msvc` `.msi` (WiX) and `-setup.exe` (NSIS) + updater bundle; optional Authenticode signing.
4. **`publish-manifest` (final aggregation job):** Merges per-OS signatures and download URLs into one unified `latest.json` (`linux-x86_64`, `darwin-aarch64`, `darwin-x86_64`, `windows-x86_64`) and updates `crates/vh-core/src/updater.rs` with per-OS install channel detection and relaunch logic.

### 1.4 Local-First Multi-Device Sync (Zero Cloud Lock-In)

**Design Principle:** Never force users onto a proprietary Voice Harness cloud server. Sync must work over any folder the user already owns and trusts (**Syncthing**, **Nextcloud**, **iCloud Drive**, **Dropbox**, **local NAS / WebDAV**, or **Git/rsync**), while defending against SQLite file corruption from concurrent edits.

#### Why Raw SQLite File Sync Fails — And How We Solve It
Copying `voice-harness.sqlite` directly across devices causes split-brain corruption when two machines record offline. Instead, `crates/vh-core/src/sync.rs` introduces an **Encrypted Append-Only Event Log + Periodic Snapshot** layer:

```text
<sync_folder>/voice-harness-sync/
├── manifest.json                         # Protocol version, KDF salt/params, workspace UUID
├── devices/<device_id>/
│   ├── ops-000001.jsonl.enc              # Append-only encrypted HLC-timestamped operations
│   └── checkpoint.json.enc               # Last compacted HLC + state digest
├── snapshots/
│   └── state-<hlc>.json.enc              # Periodic compacted CRDT snapshot for fast cold join
└── blobs/                                # Optional (opt-in) content-addressed encrypted Opus audio
    └── <sha256>.opus.enc
```

#### Concrete Sync Guarantees
1. **Conflict-Free Merge Semantics (CRDT + HLC):**
   - Hybrid Logical Clocks (`(wall_ms, logical_counter, device_id)`) order mutations deterministically without relying on perfectly synchronized OS clocks.
   - **LWW-Register** per scalar field (`title`, `meeting_notes_md`, `person.role`, `project.status`, `commitment.status`).
   - **OR-Set (Observed-Remove Set)** for tags, project links, person links, `HarnessVocab`, and `SKILL.md` rules.
   - **Append-only immutable blobs** for raw spoken `transcript_blocks` (edits create revision events referencing block IDs, preserving spoken truth).
   - **Tombstone set** for deletes (respecting the 6-second Undo window before emitting delete ops).
2. **End-to-End Encryption Envelope:**
   - All payloads encrypted client-side with **XChaCha20-Poly1305** using a workspace sync key derived via **Argon2id** from a user recovery passphrase (cached locally in the OS keyring — never written to the sync folder in plaintext).
3. **Privacy & Bandwidth Tiering (User-Configurable):**
   - **Always synced (tiny, kilobytes):** Captures metadata, spoken transcripts, `My Notes`, Polish Outputs, Projects, Persons, Commitments, Rolling Briefs, Skills, and Harness Memory Cards.
   - **`capture_private_notes`:** **`Local-Only` by default**; explicit opt-in toggle to include in E2EE sync.
   - **Opus audio files (`blobs/`):** Strictly **opt-in** (`Text & Context Only [default]` · `Last 30 Days Audio` · `Full Audio Archive`). Devices without a local audio blob render the calm retention-style notice with an on-demand fetch button if the blob exists in `<sync_folder>/blobs/`.
4. **Local Background Watcher:** Uses `notify` (already in `Cargo.toml`) to watch `<sync_folder>/devices/` for incoming peer `ops-*.jsonl.enc` files, decrypt, validate schema, merge inside a single SQLite transaction, refresh FTS5 indexes, and emit a quiet UI refresh event.

---

## 2. Pillar 2 — Virtual `Voice Harness Output` Audio Device + Real-Output Passthrough

### 2.1 The Real-World Problem
Browser-based meetings (**Google Meet, MS Teams Web, Discord Web, Jitsi, Slack Huddles, Zoom PWA**) dynamically spawn, pause, and destroy PipeWire/WebRTC playback streams when tabs reload, participants mute, or calls transfer. Even with merged `Node`+`Client` identity rules, per-tab stream hunting occasionally misses a newly spawned browser stream or captures an unrelated YouTube tab in the same browser process.

### 2.2 The Krisp-Style Solution (Local-Only, Zero Cloud DSP)
Expose an opt-in virtual output device named **`Voice Harness Output`** that acts as a clean capture tap with transparent passthrough to the user's actual hardware speakers/headphones:

```text
[Browser Call / Teams / Meet / Discord / Zoom]
        │  (User selects "Voice Harness Output" in app or OS sound menu)
        ▼
┌──────────────────────────────────────────────────────────┐
│  Virtual Audio/Sink: "Voice Harness Output"              │
│  (48 kHz stereo, low-latency quantum, managed by VH)     │
└───────────────┬──────────────────────────┬───────────────┘
                │ (Passthrough Loopback)   │ (Monitor Tap — Track 1)
                ▼                          ▼
   [Real Hardware Output]       [Voice Harness Capture Ring]
   (Headphones / USB DAC /      + [Real Microphone — Track 0]
    Monitors — <10 ms latency)  → Dual-Track Opus + Bleed Gate
```

### 2.3 Platform Implementation Blueprint

1. **Linux / PipeWire (`crates/vh-core/src/pipewire_virtual_sink.rs`):**
   - **Opt-in toggle in Settings → Audio:** `Enable "Voice Harness Output" Virtual Device` + `Passthrough Hardware Output` (`GlassSelect` listing real `Audio/Sink` devices, defaulting to `Follow System Default`).
   - **Graph Topology:** Create a session-owned PipeWire loopback pair (`node.name = "voice-harness-output"`, `node.description = "Voice Harness Output"`, `media.class = "Audio/Sink"`, `audio.position = [FL, FR]`, `node.virtual = "true"`) paired with a low-latency playback stream targeting the selected real hardware sink (`target.object = <real_sink_name>` or WirePlumber default when set to `Follow System Default`).
   - **Never hijack desktop audio:** `priority.session` and `priority.driver` are intentionally set lower than real hardware sinks so WirePlumber never auto-switches system audio or Spotify/games onto `Voice Harness Output` unless the user explicitly selects it.
   - **Capture Integration:** When `Voice Harness Output` is active and has signal, `Record Meeting` automatically taps its `.monitor` ports as Track 1 (with live `Sys` meter verification) — eliminating browser tab hunting while keeping per-app passive tees available for apps routed to real speakers.
   - **Unplug & Shutdown Resilience:** If the selected USB headset/Bluetooth DAC disconnects, passthrough automatically fails over to the next active real sink (excluding `voice-harness-output` itself to prevent feedback loops!) and shows a quiet status toast. On app exit (`RunEvent::Exit`) or toggle-off, the virtual sink tears down cleanly (`object.linger = "false"`).
2. **macOS (v2.0):**
   - **Default (Zero Install):** CoreAudio Process Tap captures any meeting app directly with zero virtual driver installation.
   - **Optional Power-User Mode:** Signed CoreAudio `AudioServerPlugIn` HAL virtual device (`Voice Harness Output.driver`, BlackHole-inspired minimal ring buffer) with CoreAudio passthrough unit to the user's chosen output device.
3. **Windows (v2.0):**
   - **Default (Zero Install):** WASAPI Process Loopback captures target apps directly with zero driver install.
   - **Optional Power-User Mode:** Detect and bind an existing virtual cable (or optional signed APO/virtual render endpoint) with WASAPI shared-mode passthrough to real speakers.

### 2.4 Verification Criteria for Virtual Audio Routing
- **Zero feedback loop invariant:** Unit + integration guard guaranteeing passthrough target can NEVER resolve to `voice-harness-output` or its own monitor node.
- **Latency budget:** Round-trip passthrough latency `< 15 ms` (target `5–10 ms` at 48 kHz / 256–512 sample quantum) with zero XRuns over a 60-minute continuous test.
- **Live meter parity:** `Mic | Sys` RMS meters visibly animate during active playback through `Voice Harness Output`, and Track 0 (Mic) vs. Track 1 (Remote) maintain `> 40 dB` isolation.

---

## 3. Pillar 3 — Showcase-Grade UI Evolution & Podcast/Real-Data Verification Harness

### 3.1 Recursive Visual Benchmarking Across Viewports
Every major UI wave in v2.0 runs an adversarial visual benchmark pass comparing Voice Harness against best-in-class desktop peers:

| Reference Peer | What We Benchmark Against | What We Explicitly Reject |
|---|---|---|
| **Linear** | Keyboard-first command speed, razor-sharp typography hierarchy, instant filter feedback, micro-interaction restraint | Heavy project-management boards, sprints, story points |
| **Raycast** | Sub-50 ms search/command responsiveness, crisp dark/light surface elevation, clean icon discipline | Plugin marketplace bloat |
| **Granola** | Calm meeting reading sheet, human-notes-first Hybrid Merge provenance (`My Notes` vs. AI fill) | Cloud-only notes, 30-day history paywall |
| **Krisp Work** | Frictionless live recording strip, clean audio device confidence (`Mic | Sys` + Virtual Output) | Outbound voice-changer bloat, cluttered multi-card banners |
| **Obsidian / Notion** | Clean long-form reading measure (`65ch`), scannable project hubs, exportable plain Markdown | Nested card-in-card chrome, sluggish Electron boot |

**Viewport Matrix (Mandatory Screenshot & Overflow Audit):**
- **13" Laptop (`1280×800` and `1440×900`):** Verify `25% · 50% · 25%` breathing room, zero clipped popovers, crisp Split Calendar, readable transcript without horizontal scroll.
- **Ultrawide / 4K (`2560×1440` and `3840×1600`):** Verify centered reading sheet measure (`max-width: 640–720px` prose measure), balanced glass density, and scaled typography without awkward void gaps.
- **Compact Window (`760×700` and `390×560`):** Verify responsive collapse with zero horizontal overflow (`document.documentElement.scrollWidth <= window.innerWidth`).

### 3.2 Automated Real-Audio / Podcast Ingest Stress Harness

Unit tests on 5-second synthetic clips do not expose real-world memory spikes, diarization drift, or FTS5 slowdowns. v2.0 adds a repeatable real-audio benchmark harness (`crates/vh-core/examples/podcast_stress_harness.rs` + optional CI/local make target):

1. **Test Corpus (User-Provided or Public-Domain Creative Commons Fixtures):**
   - 60–90 minute multi-speaker German + English podcast/interview audio (`.mp3` / `.m4a` / `.opus` / `.wav`, 2–4 speakers, overlapping crosstalk, varying mic volumes).
   - Synthetic scale corpus: 500 pre-indexed captures (~50,000 transcript blocks, 1,200 commitments, 40 projects, 120 persons).
2. **End-to-End Measured Pipeline Stages:**
   - **Stage 1 — Media Decode & Waveform:** Symphonia decode -> 16 kHz mono / 48 kHz Opus -> 20 Hz waveform peaks.
   - **Stage 2 — Silero VAD + Local ASR + Nemotron-3 Diarization:** Measure wall-clock **RTF** (CPU and Vulkan/Metal), peak **RSS MiB**, chunk boundary word continuity, and speaker turn stability (zero empty/phantom turns).
   - **Stage 3 — Auto-Tag, Auto-Sort & Attribution:** Measure classification accuracy, Project/Person matching, and `SKILL.md` sub-5 ms match latency.
   - **Stage 4 — Hybrid Notes Polish & Commitment Reconciliation:** Verify GBNF JSON validity, mid-call resolved items excluded from open To-Dos, and `capture_private_notes` firewall integrity (0 leaked tokens across 100% of prompts/recaps/MCP calls).
   - **Stage 5 — Archive Search & Hub Query Latency:** Assert SQLite FTS5 `search_archive`, `daily_digest`, `get_project_brief`, and `get_person_context` stay under **`p95 < 15 ms`** at 500+ captures.
3. **JSON Benchmark Report:** Outputs a machine-readable report under `docs/benchmarks/v20-stress-report.json` so regressions between commits are caught quantitatively.

---

## 4. Suggested v2.0 Execution Waves

| Wave | Focus | Parallel Workers | Key Exit Gate |
|---|---|---|---|
| **Wave 1** | Virtual `Voice Harness Output` Sink (Linux PipeWire) + Podcast/Real-Data Stress Harness | `w1-virtual-sink`, `w1-stress-harness` | `<15 ms` passthrough verified, zero feedback loop, 1h+ real-audio report green |
| **Wave 2** | Local-First Encrypted Multi-Device Sync (`sync.rs` CRDT + XChaCha20-Poly1305 + Settings UI) | `w2-sync-core`, `w2-sync-ui` | 2-node offline-edit conflict-free merge test + E2EE private-notes isolation test |
| **Wave 3** | Cross-Platform Backends (`coreaudio_macos.rs`, `wasapi_windows.rs`, Tray/Autostart/Paste/Keyring) | `w3-macos-backend`, `w3-windows-backend`, `w3-shell-crossplat` | Cross-platform `cargo check` / CI build + multi-OS `.github/workflows/release.yml` matrix |
| **Wave 4** | Showcase UI Visual Benchmark (`1280×800` & `3840×1600`) + Final v2.0.0 Release Cut | `w4-visual-audit`, `w4-release-verify` | All 4 checks green, live screenshot audit signed off, `v2.0.0` tagged & published |

---

## 5. Ready-to-Use Recursive Teamwork Prompt (Next Cloud or Local Session)

Copy and paste the block below into a fresh Antigravity / Claude / coding-agent session to kick off Voice Harness v2.0 with full context:

````markdown
You are the lead architect and coordinator for **Voice Harness v2.0.0** in `/home/dion/Projekte/voice-harness`.

### Context & Mandatory Reads First
Before editing any file, read in parallel:
1. `AGENTS.md` (release rules, mandatory checks, issue tracker)
2. `DESIGN.md` (binding UI design constitution — zero native `<select>`, WCAG AA, ≤5% accent, banned words)
3. `docs/ROADMAP_V20_VISION.md` (full v2.0 blueprint: Virtual Output Audio Device, Encrypted Local-First Sync, macOS/Windows Backends, Showcase UI & Real-Audio Stress Harness)
4. `docs/DESIGN_LOOP_LOG.md` (tail — v1.7–v1.9 architectural state)
5. `crates/vh-core/src/traits.rs` and `crates/vh-core/src/pipewire_linux.rs`

### Non-Negotiable Guardrails
- Follow Ponytail discipline: smallest complete change, reuse existing traits/seams, zero SaaS/cloud lock-in, zero bloat.
- Strictly preserve the `capture_private_notes` privacy firewall across Polish, Client Recap, Rolling Briefs, Skills, MCP, and Sync (`Local-Only` default).
- Follow `DESIGN.md` §9 voice rules (direct, calm, technical-when-needed; zero banned marketing hype).
- Every UI change must use `GlassSelect` / `GlassSwitch` (zero native `<select>`), respect Wayland DMA-BUF / VRR 0-FPS idle, and pass `python3 check-design.py --root .`.

### Execution Strategy (Parallel Waves with Strict File Ownership)
Execute `docs/ROADMAP_V20_VISION.md` §4 wave by wave using parallel workers with non-overlapping file ownership:
1. **Wave 1 — Linux Virtual `Voice Harness Output` Audio Device + 1h+ Podcast/Real-Data Stress Harness:**
   - Implement opt-in PipeWire virtual `Audio/Sink` (`Voice Harness Output`) with low-latency passthrough loopback to real hardware output, feedback-loop guard, unplug failover, clean teardown, and Settings → Audio controls.
   - Build `crates/vh-core/examples/podcast_stress_harness.rs` measuring decode, VAD, ASR, Nemotron-3 Diarization, Auto-Tag/Sort, Hybrid Polish, private-notes firewall integrity, and FTS5 `p95 < 15 ms` latency at 500+ captures.
2. **Wave 2 — Encrypted Local-First Multi-Device Sync:**
   - Implement `crates/vh-core/src/sync.rs` (HLC + CRDT append-only `ops-*.jsonl.enc`, Argon2id + XChaCha20-Poly1305 encryption, `Local-Only` default for `capture_private_notes`, opt-in encrypted Opus blobs, `notify` watcher) + clean Settings → Sync UI.
3. **Wave 3 — Cross-Platform Desktop (`macOS` + `Windows`) & Release Matrix:**
   - Implement `coreaudio_macos.rs` (CoreAudio Process Tap + ScreenCaptureKit fallback), `wasapi_windows.rs` (WASAPI Process/Device Loopback), cross-platform Tray / Control IPC / Autostart / Clipboard-Preserve Paste / OS Keyring, and upgrade `.github/workflows/release.yml` to publish Linux + macOS + Windows bundles with a unified `latest.json`.
4. **Wave 4 — Showcase UI Audit (`1280×800`, `1440×900`, `3840×1600`) & v2.0.0 Release:**
   - Run an adversarial visual & UX review against Linear, Raycast, Granola, Krisp, and Obsidian; fix all P0/P1 findings.
   - Run all mandatory checks (`cargo test --workspace -q`, `pnpm test`, `pnpm build`, `python3 check-design.py --root .`), verify live desktop startup, and prepare the synchronized `2.0.0` version bump across `Cargo.toml`, `package.json`, and `src-tauri/tauri.conf.json`.

Start by inspecting the current repo state (`git status`, `git log -n 5 --oneline`) and proposing the exact Wave 1 worker split, then execute Wave 1 immediately.
````
