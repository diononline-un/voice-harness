# Voice Harness v1.7.0 — Competitive Benchmark & Architecture Roadmap

**Baseline:** `v1.6.1` (`main`, commit `323e6f5`) · **Target:** `v1.7.0`  
**Filter (Anti-Bloat):** Every item must (1) solve a recurring daily problem for knowledge workers, developers, or freelancers, (2) preserve our calm *Smoky Glassy* / *Light Glassy* UI (`DESIGN.md`, zero native `<select>`, WCAG AA, ≤5% accent), and (3) run **100% Local-First on Linux/Wayland** with strict GDPR privacy (zero meeting bots, zero cloud lock-in, hard `capture_private_notes` firewall).

---

## 1. Benchmark Synthesis: Adopt / Adapt / Reject Matrix

Five desktop peers (**Krisp Work**, **handy.computer**, **Granola**, **Hyprnote/Anarlog**, **Screenpipe**) plus two self-improving agent architectures (**Nous Research Hermes Agent**, **DeepSeek Harness / Agent-Harness**) were audited against our v1.6.1 codebase.

| Source | Decision | Capability / Pattern | v1.7.0 Target & Anti-Bloat Rationale |
|---|---|---|---|
| **Krisp Work** | **ADOPT** | Calm underline Lens Bar (`Notes \| Transcript \| Private (●)`) + inline Profile switcher | Restores `DESIGN.md` §5/§11; eliminates ~400px of stacked above-the-fold cards burying the transcript. |
| **Krisp Work** | **ADOPT** | 1-Click **Pause / Resume** on unified live recording strip | Wires existing backend `pause_recording_session` / `resume_recording_session` for off-the-record moments without splitting notes; collapses duplicate `Stop` chrome. |
| **Krisp Work** | **ADOPT** | Smart `Copy ▾` action + in-note `Ctrl+F` transcript find pill | Copies active lens (Enhanced Markdown vs. Verbatim Transcript) and adds fast match-stepping (`↑ ↓`) inside long calls. |
| **Krisp Work** | **REJECT** | Outbound virtual-mic DSP, live accent conversion, browser chat-scrape extensions, auto-emailing invitees, CRM sync | High CPU/PipeWire hijack risk, violates EU/DACH privacy, and drives Krisp's #1 user bloat complaint. |
| **handy.computer** | **ADOPT** | Unified throttled resumable downloader (`100ms` throttle, speed/ETA, `Content-Range` check) | Closes the silent-hang gap in `local_llm.rs` downloads & unthrottled per-chunk ASR progress spam in `catalog.rs`; powers real progress bars for Updater, ASR, and Local LLM. |
| **handy.computer** | **ADOPT** | Pure `CoordinatorState` dictation state machine + Wayland Clipboard-Preserve Paste (`wl-copy` with `Stdio::null()` + `wtype` → `dotool` → `ydotool` v0.x/v1.x probe → `ClipboardOnly`) | Enables reliable DE+EN (`äöüß`-safe) dictation paste on Hyprland/niri/Sway/GNOME/KDE without `input` group privileges or `wl-copy` pipe hangs. |
| **handy.computer** | **ADAPT** | Compositor-native Wayland trigger (`--toggle-dictate` CLI / `SIGUSR2` — never `SIGUSR1` due to WebKitGTK JSC GC) | Surface ready-to-copy Hyprland & niri keybind snippets + pure state machine; defer `gtk-layer-shell` multi-window daemon unless needed. |
| **handy.computer** | **REJECT** | `handy-keys`/`rdev`/`enigo` default Linux stack, `ydotool type` direct scancodes, `AutoSubmitKey`, `tauri-specta` rewrite, custom `tao` fork | Root/`input` keylogger surface, mangled German umlauts, and unnecessary maintenance drag. |
| **Granola** | **ADOPT** | **Hybrid Notes Merge** (`meeting_notes_md` editable pre/mid/post-call, merged with transcript, primary vs. muted ink provenance) | Solves the #1 meeting-note pain while keeping `capture_private_notes` strictly firewalled. |
| **Granola** | **ADAPT** | Profile / Template switcher + non-destructive output tabs | Unlocks the 4 built-in + custom `polish_profiles` already in `polish.rs` (fixing hardcoded `profiles[0]` and hidden `contentMd`). |
| **Granola** | **REJECT** | Always-on multi-turn Chat Drawer & cloud CRM/Gmail scraping | Breaks calm reading sheet & local-first privacy; stdio `mcp.rs` already connects external AI tools safely. |
| **Hyprnote / Anarlog** | **ADOPT** | Pre-meeting vs. mid-call notes snapshot (`pre_meeting_notes_snapshot`), language-matching output, `brief` mode (<3 min), anti-filler rules | Pure prompt + schema upgrade in `polish.rs` that dramatically improves 4B–12B local GGUF quality and removes the hardcoded `"English"` constraint. |
| **Hyprnote / Anarlog** | **REJECT** | GPUI rewrite & VS Code-style plugin SDK / extension marketplace | Massive engineering drag; Tauri + React Glassy UI is already fast and native on Wayland VRR. |
| **Screenpipe** | **ADOPT** | Declarative Markdown + YAML frontmatter playbooks (`SKILL.md` / profile `.md` sync) | Human-readable, git-friendly, zero sandboxed plugin runtime. |
| **Screenpipe** | **REJECT** | 24/7 continuous screen OCR/video capture & default local HTTP REST server (`localhost:3030`) | Heavy disk/CPU tax, Wayland portal nag fatigue, surveillance anxiety, and unnecessary local attack surface. |
| **Hermes Agent & DeepSeek Harness** | **ADOPT** | Declarative `SKILL.md` playbooks, progressive disclosure (top ≤2 matched skills), telemetry-separated lifecycle (`draft/active/stale/archived` + `pinned`), deterministic 0-LLM mining & compaction, human approval gate, 1-step rollback | Delivers genuine self-improving local personalization with <5ms match latency, zero LLM requirement, and full GDPR transparency. |
| **Hermes Agent & DeepSeek Harness** | **REJECT** | Forked autonomous background daemon agents, inline shell execution (``!`cmd```), remote Skill Hub, 45-file compaction tree | Security/GDPR hazard, battery/RAM overhead, and bloat violating Ponytail principles. |

---

## 2. v1.7.0 Work Packages (4 Parallel Tracks)

### WP1 — True 1-Click Auto-Update + Auto-Relaunch & Unified Download Progress
- **Startup Check & Calm Dock Badge:** Non-blocking update check on app startup (persisted/quiet); when a newer GitHub Release exists, renders a subtle update pill/badge in the top dock (`Update vX.Y.Z`) opening directly to the 1-click update action.
- **Unified Throttled Progress Events (`vh://update-download-progress` & `vh://model-download-progress`):**
  - `updater.rs`: streaming chunk progress (100ms throttle, `bytesDownloaded`, `totalBytes`, `percent`, `bytesPerSec`, `phase`).
  - `local_llm.rs` + `catalog.rs`: unified throttled progress emission for ASR models, GGUF models, and `llama-server` runtime installer + `Content-Range` resume integrity check.
- **In-Place Swap + Automatic Relaunch (`updater.rs` + `src-tauri/src/commands.rs`):**
  - **`.AppImage`:** Atomic `.part` download → `0755` → atomic rename over `$APPIMAGE` → detached spawn of updated AppImage (cleaning stale `APPDIR`/`OWD`/`ARGV0` mount env vars so the new AppImage mounts cleanly) + graceful `app.exit(0)`.
  - **`.deb` / `.rpm`:** Clean `pkexec apt install -y <bundle>` / `pkexec dnf install -y <bundle>` execution (falling back cleanly to copyable command if `pkexec` is unavailable or cancelled) → detached relaunch of updated binary + graceful exit.
  - **IPC:** `apply_and_relaunch_app_update(info)` + `relaunch_app()` commands with full Rust unit tests.

### WP2 — Top Competitor UX & Hybrid Notes Engine
- **Granola + Hyprnote Hybrid Notes (`crates/vh-core/src/schema.sql`, `service.rs`, `models.rs`, `polish.rs`):**
  - Add `meeting_notes_md` (user scratchpad editable before, during, and after recording) and `pre_meeting_notes_snapshot` (captured on record start) to `captures`.
  - Keep `capture_private_notes` strictly firewalled and separate.
  - Upgrade `polish.rs`: merge `PRE-MEETING AGENDA` + `LIVE MEETING NOTES` + `EDITOR NOTES` + `TRANSCRIPT`; remove hardcoded `"English"` constraint (match spoken language while keeping tech terms verbatim); add `brief` mode for short captures (`<180s` or `<250` words) and anti-filler rules; enhance offline fallback to weave user bullets cleanly.
- **handy.computer Wayland Dictate & Paste (`crates/vh-core/src/dictation.rs`, `src-tauri/src/paste.rs`):**
  - Pure unit-tested `CoordinatorState` (`Toggle` / `HoldOrToggle`, 50ms release grace, busy-queue parity) + `SIGUSR2` safe signal helper & Wayland clipboard-preserve paste (`wl-copy` with `Stdio::null()` + `wtype` → `dotool` → `ydotool` v0.x/v1.x probe → `ClipboardOnly` fallback).
  - Add opt-in `autoPasteDictation` preference in `CaptureWorkbenchPrefs` + Hyprland/niri bind snippet in Settings.
- **Krisp Work Calm Note Sheet & Recording Ergonomics (`src/App.tsx`, `src/components/TranscriptSurface.tsx`):**
  - Underline Lens Bar (`Notes` · `Transcript` · `Private (●)`) replacing stacked cards above the transcript.
  - Inline Polish Profile `GlassSelect` switcher & full `contentMd` rendering (with primary vs. muted ink distinction for user notes vs. AI synthesis).
  - Unified live recording strip with **Pause / Resume**, elapsed timer, and live **My Notes** scratchpad while recording.
  - Smart `Copy ▾` menu (active lens default + Markdown/Transcript options) and in-note `Ctrl+F` transcript search pill (`X / Y`, `↑ ↓`, `×`).

### WP3 — Local Self-Improving Skill Engine (`crates/vh-core/src/skills.rs`)
- **Storage & Portable Sync:** 2 lean SQLite tables (`harness_skills`, `skill_applications`) + `app_settings.extra_json["skills_prefs_v1"]` + atomic YAML-frontmatter `SKILL.md` mirror under `<data_root>/skills/<workspace_id>/<slug>.md` with 1-step `previous_revision_json` rollback.
- **100% Local-First Deterministic Miner (0 LLM required):**
  - Mines `glossary_pack` (confirmed vocab + edit hunks), `meeting_format` / `polish_playbook` (recurring titles/projects/attendees + dominant profiles/headings), and `client_recap` (external contacts + recap structure) into `draft` proposals (deduplicated via Jaccard trigger overlap ≥ 0.70, strictly excluding `capture_private_notes`).
- **Sub-5ms Local Matcher & 4 Runtime Hooks:**
  1. Non-destructive transcript glossary post-correction (with `healed_history_json` 1-click revert).
  2. `polish.rs` bounded tail injection (preserving local `llama-server` KV prefix cache) + offline fallback.
  3. `hub.rs::generate_client_recap` template customization (preserving `excluded_private_notes: true`).
  4. `github_context.rs::match_live_context_for_text` emitting `kind: "skill_match"` cards for `VoiceyOverlay.tsx`.
- **Feedback, Optional Local LLM Refine & Compaction:** `👍/👎` feedback, post-edit tracking, optional local `llama-server` GBNF refinement (respecting `SetupProfileMode::LocalOnly`), and deterministic `active → stale → archived` compaction.
- **UI:** Dedicated `Skills` tab in `SettingsModal.tsx` (Draft Proposals with 1-click Approve/Dismiss, Active Library with toggle/pin/edit/test/rollback/Markdown export, `Mine Patterns Now`, `Compact Stale Skills`), subtle applied-skill pill + `👍/👎` on Polish & Client Recap, and `"Skill"` badge in `VoiceyOverlay.tsx`.

### WP4 — Glassy Consistency, Wayland VRR & Verification
- Maintain Wayland DMA-BUF / VRR 0-FPS idle, right-side Split Calendar & centered Full Calendar, circular `×` modal close icons, `GlassSelect` everywhere (zero native `<select>`), and `check-design.py --root .` compliance.
- Mandatory verification before `v1.7.0` release: all 4 automated checks, live desktop Tauri binary launch & click-through verification, and a strict Krisp-Work/Granola UX review pass.
