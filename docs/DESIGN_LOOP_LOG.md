# Voice Harness v1.2 — Self-Improving Design & UX Steering Log

This log records how the autonomous multi-agent design/UI/UX critique loop was steered, what comparable desktop products were benchmarked, which findings were accepted vs. rejected against our product vision, and how each fix was verified on real 1440×900 rendered captures.

---

## 1. Benchmark Reference Set (Blind Peer Research)

Two independent critic agents — a **Visual & Interaction Design Critic** and a **Product & UX Ergonomics Critic** — inspected five blind 1440×900 rendered screenshots (`01_home_smoky`, `02_notes_smoky`, `03_calendar_smoky`, `04_notes_light`, `05_settings_smoky`) and compared Voice Harness directly against best-in-class local-first voice, notes, and calendar tools:

- **Granola** — calm borderless meeting notes canvas, 1-click "Record Meeting" from upcoming agenda, unobtrusive transcript flow.
- **Handy.computer & Superwhisper / MacWhisper** — tactile brand identity, explicit dictation vs. meeting capture clarity, 1-click copy transcript, disk hygiene (delete audio while preserving text).
- **Obsidian** — single clean file tree (no competing Workspace + Area + SubArea chrome), draggable resizable/collapsible sidebar.
- **Raycast, Linear & macOS Glass / Antigravity** — sculpted frosted glass with specular edge highlights, thin custom scrollbars, custom pill menus (zero raw OS `<select>` popups), disciplined accent hierarchy, and responsive micro-interactions.
- **Notion Calendar** — readable month/year context, `< Today >` stepping, clear event pills inside day cells, and generous vertical timeline space.

---

## 2. Round-1 Critique Triage (Probed Against Product Vision)

Every finding from both independent critics and the user's explicit feedback was triaged against our core product vision (*calm, minimal glassy local dictation & meeting archive — work instead of managing UI*).

### Accepted & Implemented (v1.2)

| # | Finding / Request | Source | Decision & Implementation |
|---|---|---|---|
| 1 | **Missing Brand Logo** | User + Visual Critic | Designed a custom geometric acoustic-capsule + 4-bar waveform SVG mark (`VoiceHarnessLogo`) placed beside `Voice Harness` in both the Home Launcher and top-left docked header. |
| 2 | **Native `<select>` breaking glass design (`De ⌄` clipped in Settings, GTK popups)** | User + Both Critics (P0) | Built a reusable, keyboard-accessible (`Escape` + click-outside) custom glassy dropdown (`src/components/GlassSelect.tsx`) and replaced every `<select>` in `SettingsModal` and `SortPopover`. Zero native `<select>` elements remain. |
| 3 | **"Personal Studio" / Workspace picker & empty `General (0)` noise under logo** | User + Both Critics (P0) | Removed the workspace `<select>` from the left sidebar (moved cleanly into Settings → Appearance & Audio), removed synthetic empty `General (0)` folders, and merged `Professional` into `Work` so sub-projects are never duplicated. |
| 4 | **Missing Note Metadata & Delete Audio / Delete Note lifecycle** | User + UX Critic (P0) | Added `media_size_bytes` on `CaptureDetail` and `speaker_names` on `CaptureSummary` in `vh-core`; wired `delete_capture` (reclaiming managed audio + scratch WAVs) and `update_capture_title` in `src-tauri`; added Date/Time + Duration + Audio Size strip, inline title rename, 1-click **Copy**, and a glass `⋯` menu offering **Delete audio only (keep note)** and 2-step **Delete note & audio**. |
| 5 | **Duplicate Speaker Talk-Time Bar eating ~110px** | Both Critics (P0) | Removed the duplicate bar from `PlayerWaveform` (`hideSpeakerBar`) and unified seekable timeline + filter chips + ICS attendee assignment dropdown (`▾`) into a single `SpeakerBar`. Upgraded player with pill `Play`, `−10s / +10s`, and `1×–2×` playback speed. |
| 6 | **Non-resizable fixed `280px` sidebar + unhydrated `People` view** | User + Both Critics (P0/P2) | Added a smooth draggable resize sash (`220px–460px`, persisted in `localStorage`) with a subtle grip indicator, sidebar collapse toggle (`Ctrl+\`), full-title hover tooltips, platform-correct `Ctrl+K` / `⌘K`, functional flat-sorted list toggle (`SortPopover`), and immediate `People` hydration from backend `speakerNames`. |
| 7 | **Magnetic interactive button feel & micro-interactions** | User + Visual Critic (P2) | Added `src/lib/magnetic.ts` — a zero-rerender delegated pointer tracker for `.vh-magnetic` controls that gently scales (`1.035×`) and pulls buttons up to `±4.5px` toward the mouse with spring easing (and `:active` tactile press), strictly honoring `prefers-reduced-motion: reduce`. |
| 8 | **True Transparent Glass Mode in non-text areas + Specular depth + Accent restraint** | User + Visual Critic (P1) | Enabled `"transparent": true` on the Tauri window (`tauri.conf.json`), applied true translucent alpha ground (`rgb(13 16 21 / 0.68)` Smoky / `rgb(238 241 245 / 0.72)` Light) in non-text areas while keeping reading cards frosted and WCAG-AA legible, added specular top-edge highlights, removed double-bordered transcript boxes in favor of a calm borderless Granola-style flow, and switched default accent to crisp `Cobalt`. |
| 9 | **Chunky native WebKitGTK scrollbars & OS checkboxes** | Both Critics (P0) | Replaced native scrollbars globally with 6px translucent zero-arrow scrollbars (`::-webkit-scrollbar-button { display: none; }` with `@supports` guard) and styled custom glass checkboxes + accessible `role="switch"` toggles + `CPU \| Vulkan GPU` segmented control. |
| 10 | **Calendar grid empty-cell bug, missing `< Today >`, clipped `FOLLOWING` & `.ics` file picker** | Both Critics (P1) | Fixed Today/Tomorrow event ISO timestamps so events render inside day cells, added Month/Year heading + `< Today >` stepping, real `<input type="file" accept=".ics">` picker, full-height scrollable timeline, and 1-click **Record Meeting** alongside **Open Note** on `Up Next`. |
| 11 | **Explicit Dictate vs. Meeting mode & dead legacy cleanup** | UX Critic (P1) + Ponytail | Added compact `Mic \| Meeting` mode toggle beside `Instant Record` so background music never accidentally creates a meeting; pruned 14 unused legacy 3-pane components from `src/components/`. |

### Rejected / Deferred Against Vision

| Finding | Source | Rationale |
|---|---|---|
| **Remove the 3-pill Home Launcher screen entirely** | UX Critic (P2) | **Rejected.** The user explicitly envisioned a calm glassy Home Launcher (`Instant Record`, `Calendar`, `Notes`) whose 3 pills glide to the top bar upon action. Instead of removing it, we refined its proportions, added the logo mark, and moved theme/settings icons to the top-right viewport corner. |
| **Global OS Hotkey grabber & automated Retention Policy sliders in Settings** | UX Critic (P1) | **Deferred to v1.3.** On Linux Wayland (`niri`), compositor-level keybinds are safer than X11 grabs; immediate manual "Delete audio only (keep transcript)" already delivers clean disk hygiene without bloating Settings. |

---

## 3. Round-2 Independent Visual Judge & Round-3 Polish Closure

An independent **Round-2 Visual & UX Judge** evaluated fresh 1440×900 captures of the v1.2 build and scored:
- Brand identity & logo craft: **5/5**
- Note canvas hierarchy: **5/5**
- Custom controls: **4/5** (flagged lingering scrollbar stepper arrows in Chromium due to `scrollbar-width: thin` overriding `::-webkit-scrollbar`)
- Sidebar cleanliness: **4/5** (flagged subtle resize-grip cue + `Unsorted` chevron alignment)
- Glass aesthetic & accent restraint: **4/5** (flagged Light→Smoky toggle resetting accent from `cobalt` to `copper`)
- Calendar layout & legibility: **3/5** (flagged duplicate `Tomorrow · Tomorrow, 10:00` label, 1-word clipping in 5-day cells, and dim `FOLLOWING` contrast)

All three Round-2 P1 polish items were resolved immediately:
1. Stripped duplicate relative day prefixes via `formatClockOnly()`, stacked time above title in 5-day calendar grid cells so titles get full width, and lifted `FOLLOWING` opacity (`0.86` / `0.68`) for clear legibility.
2. Preserved active `accent` cleanly when toggling between Smoky Glassy and Light Glassy (`handleToggleGlassLook`).
3. Scoped `scrollbar-width: thin` inside `@supports not selector(::-webkit-scrollbar)` so Chromium/WebKitGTK renders zero-arrow thin custom scrollbars cleanly, added a subtle centered grip bar on `.vh-sidebar-resizer`, and unified `Unsorted` as a collapsible tree header.

---

## 4. v1.3 Ergonomics, Connectors & Split View Upgrades

1. **Calendar & Notes Split View (`src/App.tsx`, `src/components/MinimalCalendarView.tsx`):** Added a docked `Split` pill (preserving the pure 3-pill Home Launcher) opening a compact resizable Calendar + Timeline pane alongside the active Note/Transcript canvas, with a draggable splitter persisted in `localStorage` and in-place note switching + `Join Call` links for meetings with conferencing URLs.
2. **Audio Device Picker & Per-Area Retention Policy UI (`src/components/SettingsModal.tsx`):** Exposed PipeWire `Audio/Source` microphone selection (`GlassSelect` + Refresh, persisted in `CaptureWorkbenchPrefs.preferredMicDeviceId`) and per-Area Retention Policy controls (`Meetings`, `Conversations`, `Recordings`, `Journal` with `7d..365d / Keep forever` + `GlassSwitch` + 1-click **Run Cleanup Sweep**). Zero native `<select>` elements introduced.
3. **Google Calendar, Outlook / Microsoft 365 & Notion Enhancements (`crates/vh-core/src/calendar.rs`, `notion.rs`):** Added first-class Google Calendar (Secret ICS or Direct OAuth API v3) and Outlook/M365 (Published ICS or Microsoft Graph API) connectors with safe SQLite schema migration, plus Notion **Test Connection**, Database Title Property mapping, and transcript toggle.
4. **Product Strategy & Competitive Analysis (`docs/PRODUCT_STRATEGY_V13.md`):** Benchmarked Krisp Work, Granola, Wispr Flow, Anarlog/Hyprnote, Voibe, and Otter/Fireflies, evaluated Meeting Invitee Bot feasibility vs. bot-free local capture, and defined the v1.4 Lightweight Project Hub architecture.

---

## 5. v1.4 / v1.5 Local-First Voice Operating System (Hub, Commitments, Daily Scrub, Listener & Local Polishing)

1. **Direct 1-Click Capture CTAs & Magnetic Restraint (`src/App.tsx`, `src/components/MinimalSidebar.tsx`, `src/components/SettingsModal.tsx`):** Removed the awkward `Mic | Meeting` mode switcher that mutated the primary button in favor of direct 1-click **`Record Meeting`** (Mic + System + Diarization) and **`Dictate`** (Mic-only) pills. Restricted `.vh-magnetic` strictly to primary hero and navigation pills.
2. **Speaker Diarization & Always-On Call Listener (`crates/vh-core/src/transcription/`, `crates/vh-core/src/listener.rs`):** Promoted **`Nemotron-3-Diarization`** (104 MiB, 8-speaker neural diarizer) ahead of legacy Sortformer v2.1 and eliminated noisy silent ZCR fallback turns. Added an Always-On Call Listener (`Off | Notify [default] | Auto-Record [5s cancellable countdown]`) with PipeWire duplex stream detection, Linux V4L2 (`/dev/video*`) camera monitoring, ignored media apps, 15-minute calendar reverse-matching, a non-focus-stealing floating banner, and native Linux desktop notifications (`notify-send`).
3. **Unified `Persons ↔ Projects ↔ Notes` Hub, Bidirectional Commitment Ledger & Daily Scrub (`crates/vh-core/src/hub.rs`, `src/components/DailyScrubView.tsx`, `src/components/HubDetailPanel.tsx`):** Upgraded the sidebar to **`Files | Projects | Persons | Topics`** backed by a single SQLite graph tracking `I owe` / `They owe` / `Mutual` commitments, deterministic DE+EN deadline parsing, deferral counters (`Deferred ×N`), objective Meeting ROI (time spent, recurring topics, structural async-candidate notice — zero subjective sentiment/vibe scoring), and a **Daily Scrub** Morning Brief with silence-over-filler Pre-Call Briefs.
4. **Private Notes Firewall, Client-Facing Recap & On-Device Local Polishing (`crates/vh-core/src/local_llm.rs`, `src/components/ClientRecapModal.tsx`):** Added Fellow-style blurred-by-default **Private Notes** strictly excluded from 1-click **Client Recap** drafts; wired managed `llama-server` sidecar configuration with curated Apache-2.0 DE+EN GGUF presets (`Qwen 3.5 4B/9B`, `Gemma 4 12B/26B-A4B`, `Qwen 3.8 27B`, `Qwen 3 Embedding 0.6B`), 3-stage GBNF anti-hallucination & mid-call resolution reconciliation (preventing already-resolved items from polluting To-Dos), and a local PII Pseudonymizer (`[PERSON_N]`, `[EMAIL_N]`, `[IBAN_N]`, `[PHONE_N]`) for safe Claude Desktop / MCP handoff.

---

## 6. v1.6.0 Zero-Setup Local AI, Auto-Updater, Personal Review, Rituals & Voicey Companion

1. **Zero-Setup Local AI Engine & 3-Mode Setup Profile (`crates/vh-core/src/local_llm.rs`, `src/components/SettingsModal.tsx`):** Added a 3-mode setup profile switcher (**`100% Local`** | **`Hybrid`** | **`Cloud API (Low-RAM)`** with Cloud STT fallback for older hardware / zero-retention enterprise accounts). Replaced external Ollama/LM Studio setup steps with a 1-click **Install Local AI Engine** (`ggml-org/llama.cpp` `llama-server` CPU+Vulkan binary) and 1-click GGUF model downloads, expanding the curated catalog to 8 Apache-2.0 models including **`Gemma 4 E4B Instruct`** (compact low-RAM DE+EN) and **`Meta Muse Glimmer 1.5 (30B)`** (1M context agentic reasoning).
2. **GitHub Releases Update Checker & Automated Linux Release Pipeline (`crates/vh-core/src/updater.rs`, `.github/workflows/release.yml`, `AGENTS.md`):** Added an in-app GitHub Releases checker with Linux install channel detection (`AppImage`, `.deb`, `.rpm`, Arch/source), atomic `.part` download with safe AppImage replacement + copyable Linux update command, and a GitHub Actions workflow publishing `.AppImage`, `.deb`, `.rpm`, and `latest.json` automatically on `v*` tags.
3. **Personal Review Mode, Private Self-Coaching & Science-Backed Daily Rituals (`crates/vh-core/src/review.rs`, `src/components/ReviewView.tsx`, `src/components/RitualModal.tsx`):** Added a docked `Review` pill (keeping the Home Launcher calm) with deterministic local analysis of low-participation calls (`<5%` self talk), zero-outcome calls, DE+EN filler words & hedging phrases on raw self transcripts, prior-meeting prep contradiction hints, and a strictly private local energy/tone mirror. Added **Morning Braindump** (Masicampo & Baumeister 2011) and **Evening "Speak it down"** (Scullin et al. 2018) rituals that extract tracked commitments and support 1-click **Push to Calendar** (Google Calendar / Outlook Graph `[VH]` reminders or offline `.ics` fallback).
4. **GitHub Repo Context & Floating "Voicey" Companion (`crates/vh-core/src/github_context.rs`, `src/components/VoiceyOverlay.tsx`):** Added workspace-scoped GitHub repo linking & Issue/PR syncing (including `requested_reviewers`) feeding a sub-5ms 0-LLM local matcher (`#555`, `Issue 555`, topic tokens, attendee commitments, past notes), paired with the opt-in floating glass audio-bubble companion **Voicey** (cursor proximity tracking + subtle wave on match + optional 3-line Wayland/`niri` floating window-rule snippet). Zero native `<select>` elements; 100% `check-design.py` compliant.

---

## 7. v1.6.1 Download Reliability, Wayland VRR/FPS Optimization & Adversarial Krisp-Work UI/UX Audit

1. **Live-Verified HuggingFace GGUF URLs & Streaming Downloads (`crates/vh-core/src/local_llm.rs`, `catalog.rs`, `updater.rs`, `src/lib/ipc.ts`):** Audited all 8 curated local LLM download URLs live against HuggingFace and fixed 404 mismatches (`unsloth/gemma-4-E4B-it-GGUF`, `unsloth/Qwen3.5-4B-GGUF`, `unsloth/Qwen3.5-9B-GGUF`, `ggml-org/gemma-4-12B-it-GGUF`, `unsloth/gemma-4-26B-A4B-it-GGUF`, `unsloth/Muse-Glimmer-1.5-30B-GGUF`, `unsloth/Qwen3.8-27B-GGUF`, `Qwen/Qwen3-Embedding-0.6B-GGUF`). Replaced 60-second total timeouts and in-RAM `resp.bytes()` buffering with chunked `tokio::fs` streaming + HTTP `Range` `.part` resume via `build_streaming_download_http_client`.
2. **Wayland GPU Compositing & 0-FPS Idle / High-FPS Scroll (`src-tauri/src/webkit_renderer.rs`, `src/lib/magnetic.ts`, `src/components/VoiceyOverlay.tsx`, `src/styles.css`):** Scoped `WEBKIT_DISABLE_DMABUF_RENDERER=1` strictly to proprietary NVIDIA drivers (`is_nvidia_linux_driver_loaded()`) so AMD/Intel Mesa GPUs retain full hardware DMA-BUF compositing and native Wayland damage-driven VRR (0 FPS idle, native refresh rate while scrolling). Removed fullscreen modal backdrop blur and nested inner-card `backdrop-filter` layers, switched `.vh-voicey-orb.is-alert` from infinite to finite 2-cycle wave, cached `DOMRect` + `rAF`-batched pointer transforms in `magnetic.ts` and `VoiceyOverlay.tsx`, and added `contain: layout style` on scroll containers.
3. **Calendar Layout, `×` Close Icons & Settings Decluttering (`src/App.tsx`, `src/components/SettingsModal.tsx`, `RitualModal.tsx`, `ClientRecapModal.tsx`, `MinimalCalendarView.tsx`):** Moved the Split View Calendar pane to the **right** (with inverted drag resizer math and non-overflowing wrapped compact header) and centered full Calendar & Notes canvases cleanly inside the workspace column. Replaced text `"Done"` / `"Close"` modal buttons with crisp circular `×` (`IconClose`) buttons across all modals and trimmed verbose Settings copy.
4. **Adversarial Krisp-Work Browser UI/UX Audit (8/8 P0 & P1/P2 Fixes Verified Live):** Ran an adversarial Krisp-Work power-user browser subagent across every screen, tab, dropdown, and modal at `1440×900`, triaged findings, and fixed:
   - Opaque frosted glass surface on `.vh-speaker-popover` & `.vh-glass-select-menu` (zero text bleed-through).
   - Smart flip-up positioning (`is-up`) in `GlassSelect` so bottom-edge dropdowns (`LLM provider`, `Archive workspace`) never clip.
   - Voicey respects manual minimize (`X`) and only auto-expands once for genuinely new matches during live recording (never occluding Home, Calendar `UP NEXT`, or modals).
   - Authentic Monday-first Month calendar grid (`is-outside` dimming + real month stepping).
   - Modernized `ImportMediaModal` (`GlassSelect`, zero native `<select>`, `×` close icon) and `SearchModal` (full-width input + `×` close icon).
   - Dimmed `:disabled` states on primary/ghost pills, `inline-flex` icon gap on `.vh-ghost-pill`, deduplicated `Daily Scrub` deferred commitments, canvas scroll-to-top on view switches, top-dock capture/nav divider, unified `IconRadio` on `Record Meeting`, and inline SVG favicon (zero 404 console errors).




---

## 8. v1.7.0 Competitive Benchmark Synthesis, True Auto-Relaunch Updater, Hybrid Notes, Wayland Dictate Paste & Local Self-Improving Skill Engine

1. **Competitive Benchmark & Anti-Bloat Roadmap (`docs/ROADMAP_V17_BENCHMARK.md`):** Audited Krisp Work, handy.computer, Granola, Hyprnote/Anarlog, Screenpipe, Nous Research Hermes Agent, and DeepSeek Harness patterns against our calm Glassy local-first Linux/Wayland architecture, establishing a strict Adopt / Adapt / Reject matrix.
2. **True 1-Click Auto-Update + Auto-Relaunch & Unified Throttled Download Progress (`crates/vh-core/src/updater.rs`, `local_llm.rs`, `catalog.rs`, `src-tauri/src/commands.rs`, `src/App.tsx`, `SettingsModal.tsx`):** Added non-blocking startup release checks with a calm top-dock `Update vX.Y.Z` badge, `>= 100ms` throttled byte-level progress bars (`vh://update-download-progress`, `vh://local-llm-download-progress`, `vh://model-download-progress`) with `Content-Range` resume integrity checks across Updater, Local LLM GGUF/runtime, and ASR models, plus true in-place replacement (atomic `.AppImage` swap stripping stale mount env vars, or `pkexec apt/dnf install -y` with copyable fallback for `.deb`/`.rpm`) followed by detached process relaunch and clean exit.
3. **Granola + Hyprnote Hybrid Notes Merge, Krisp Calm Lens Bar & Wayland Dictate Paste (`crates/vh-core/src/polish.rs`, `dictation.rs`, `src-tauri/src/paste.rs`, `src/App.tsx`, `TranscriptSurface.tsx`):** Added capture-level `meeting_notes_md` + `pre_meeting_notes_snapshot` (strictly separate from firewalled `capture_private_notes`), removed the hardcoded English constraint in `polish.rs`, added `brief` mode & anti-filler guardrails, replaced stacked cards with a calm underline Lens Bar (`Notes | Transcript | Private (●)`), unlocked all built-in/custom `polish_profiles` via `GlassSelect`, added 1-click live `Pause / Resume`, Smart `Copy ▾`, and in-note `Ctrl+F` transcript find. Added pure `DictationCoordinator` state machine + Wayland clipboard-preserve paste (`wl-copy` with `Stdio::null()`, `wtype` → `dotool` → `ydotool` v0.x/v1.x probe → `ClipboardOnly`) and copyable Hyprland/niri/Sway (`SIGUSR2`) keybind snippets.
4. **Local Self-Improving Skill Engine (`crates/vh-core/src/skills.rs`, `github_context.rs`, `hub.rs`, `src/components/SkillsSection.tsx`, `ClientRecapModal.tsx`, `VoiceyOverlay.tsx`):** Added SQLite `harness_skills` + `skill_applications` with atomic YAML-frontmatter `SKILL.md` workspace sync, 100% local 0-LLM deterministic pattern mining (`glossary_pack`, `meeting_format`, `polish_playbook`, `client_recap`) honoring the hard `capture_private_notes` firewall, sub-5ms top-2 progressive-disclosure matching across transcript healing (`healed_history_json` revert), Polish prompt injection, Client Recap templates, and live Voicey `"Skill"` cards, plus `👍/👎` feedback, 1-step rollback, optional local `llama-server` refinement, and deterministic stale compaction.
5. **Live Krisp-Work / Granola UX Audit Closure (`1440×900`):** Verified 0 console errors and 0 native `<select>` elements across all views, and fixed all audit findings before release: left-anchored `.vh-copy-menu-popover` inside header bounds (eliminating left-edge clipping), capture-phase `Escape` isolation in `GlassSelect` (preventing Settings modal dismissal), opaque frosted `.vh-toast` legibility in Smoky & Light Glassy, and explicit pill affordance on Wayland Keybind Snippets.

---

## 9. v1.7.1 Deep Bug-Hunt Hardening, True CPU/Vulkan Switching, Managed `llama-server` Supervisor & Harness Memory UI (Issue #15)

1. **True CPU ↔ Vulkan GPU Switching & Transcription Reliability (`crates/vh-core/src/transcription/`, `src/components/SettingsModal.tsx`, `src/App.tsx`):** Fixed the 4-layer CPU/GPU switch bug where `SettingsModal` locked `useVulkan` on via `|| loadedBackend.includes("vulkan")` and `warmup_transcription_model` overrode `CpuOnly` on Vulkan hosts (`&& !hw.profile.has_vulkan`). Added `unload_warm_native_sessions()` on backend/model changes, immediate reload on toggle, Vulkan-failure blacklisting + diarizer CPU fallback, accurate actual-backend RTF telemetry, `CloudSttProvider::OpenAiAudio` `"openai_audio"` serde parity, Cloud STT `"auto"` language filtering, `"Auto-detect (Multilingual)"` UI persistence, and poison-pill / crash-stuck job queue recovery.
2. **Managed `llama-server` Sidecar Supervisor & End-to-End Local Polishing (`crates/vh-core/src/local_llm.rs`, `llm.rs`, `polish.rs`, `src-tauri/src/lib.rs`):** Fixed tarball installation to copy sibling `*.so*` shared libraries alongside `llama-server`, added a supervised loopback `llama-server` process manager that lazily spawns with `-ngl 99` (Vulkan) or `-ngl 0` (CPU), restarts cleanly on GPU/model/ctx changes, wires automatically into `polish.rs` with 180s loopback timeout, and terminates cleanly on Tauri `RunEvent::Exit`.
3. **PipeWire Audio Integrity, Hybrid Notes Continuity & Search Safety (`crates/vh-core/src/pipewire_linux.rs`, `capture.rs`, `search.rs`, `service.rs`, `updater.rs`):** Fixed `spa_chunk.offset` slicing, 200ms dual-track jitter buffering in `drain_capture_rings` (eliminating cumulative silence drift), paused-stop drain guard, session-scoped virtual mixer naming, concurrent-start guard, unplugged saved-mic fallback to System Default, `preparedCaptureId` Hybrid Notes transfer + empty calendar placeholder cleanup, Unicode `ẞ`/`İ` search panic fix, FTS5 indexing for `meeting_notes_md`, and updater `.deb` world-readable `/tmp` staging + `LD_LIBRARY_PATH` sanitization.
4. **Harness Memory UI (Issue #15) & Frontend State/Audio Hardening (`src/components/MemorySection.tsx`, `App.tsx`, `TranscriptSurface.tsx`, `PlayerWaveform.tsx`, `MinimalCalendarView.tsx`, `MinimalSidebar.tsx`, `ExportModal.tsx`, `ClientRecapModal.tsx`):** Wired the full Harness Memory UI (`Skills → Memory` sub-tab: Pending Memory Cards confirm/ignore, Workspace Vocabulary + 1-click Self-Heal, Linked Project Context sources) with zero native `<select>` elements; debounced transcript editing without killing audio playback; added `openCapture` request-sequence + dirty-notes flush guards; fixed live recording timer, audio `playbackRate` sync & seek-to-`00:00`, calendar horizon stepping & Split Sync, sidebar `Flat list` tab exit, `"Carbon Solid"` persistence + live `theme.css` reload, modal shortcut gating, and Voicey test-fixture removal.
