# Design Constitution — Voice Harness

**Version** 1.0 · **Date** 2026-12-15 · **Amended by** Dion
**Status:** binding. Read before any UI work. Amend via §12, never by improvisation.

---

## 0. Why this document exists

Without a written constitution, a local voice archive drifts into a cluttered multi-column cockpit of cards, badges, model strings, and permanent dropdown forms. This paper locks the calm `25% · 50% · 25%` workbench, English-first interface language, high-contrast solid and glass themes, and user-editable CSS canvas validated in the E1 UI prototype (`prototype/antigravity-ui-shell`, Variant E).

---

## 1. Positioning

- **For:** Linux-first builders and thinkers (starting on Arch / CachyOS with Ryoku on Hyprland or niri) who want a calm, local-first voice archive with Hermes-like **Harness Memory**, CPU-first transcription, and non-destructive **Polish Profiles** — plus a themeable CSS canvas others can make their own.
- **Not for:** Ephemeral push-to-talk clipboard dictation or cloud-locked enterprise call surveillance dashboards.
- **First 3 seconds should feel:** quiet, tactile, readable.
- **One thing to remember tomorrow:** Your spoken **Transcript** stays untouched in the center sheet while **Polish Outputs** open as calm sibling tabs and every extracted task jumps straight back to the second it was spoken.
- **Convention stance:** Fits desktop note/archive conventions on the left, deliberately simplifies the center and right panes — because removing card boxes, duplicate trees, and sidebar forms keeps long-form reading effortless.
- **Evidence:** Validated interactively across five structural variants (`?variant=A..E`) on branch `prototype/antigravity-ui-shell` (Issue #4).

---

## 2. Colour

| Role | Token | Light (`Warm Paper` / `Apple White Glass`) | Dark (`Carbon Dark` / `Smoke Black Glass`) | Allowed to | Never |
|---|---|---|---|---|---|
| Ground | `--ground` | `#f6f4ef` / `#eef1f5` | `#111316` / `#0d1015` | window canvas, reading sheet | carry semantic meaning |
| Surface 1 | `--surface-1` | `#efece4` / `rgb(255 255 255 / var(--tile-opacity))` | `#171a1f` / `rgb(26 31 40 / var(--tile-opacity))` | status bar, popovers, active blocks | nested card-in-card |
| Surface 2 | `--surface-2` | `#e6e2d8` / `rgb(244 247 251 / var(--tile-opacity))` | `#1e2229` / `rgb(36 43 56 / var(--tile-opacity))` | active row pill, hover state | full-page fill |
| Ink | `--ink-primary` | `#1b1a17` / `#14181f` | `#eceef2` / `#f1f4f9` | headings, transcript prose, active labels | decoration |
| Ink secondary | `--ink-secondary` | `#49463e` / `#3e4652` | `#b3bac6` / `#bcc6d6` | inactive tabs, metadata, polish bullets | primary headlines |
| Ink muted | `--ink-muted` | `#5c584f` / `#555f6e` | `#959ead` / `#9aa7bc` | timestamps, durations, section labels | body paragraphs |
| Line | `--line` | `rgb(27 26 23 / 0.12)` | `rgb(236 238 242 / 0.10)` | pane hairlines, player rules | thick callout stripes |
| Accent | `--accent-fill` | `#9a4412` (Copper) · `#0f6a5e` (Teal) · `#1d4ed8` (Cobalt) | `#ee9b63` (Copper) · `#3dd6be` (Teal) · `#7aa7f7` (Cobalt) | primary Record/Play button, active lens underline, played waveform | body text, large backgrounds |
| Accent ink | `--accent-on-fill` | `#ffffff` | `#1b1008` (Copper) · `#0b1413` (Teal) · `#091322` (Cobalt) | text/icons placed on `--accent-fill` | anything else |

<!-- TOKENS
ground: #f6f4ef #efece4 #e6e2d8 #eef1f5
ink: #1b1a17 #49463e #5c584f #14181f #3e4652 #555f6e
accent: #9a4412
on-accent: #ffffff
ground-dark: #111316 #171a1f #1e2229 #0d1015 #10151c #161d27 #1d2633
ink-dark: #eceef2 #b3bac6 #959ead #f1f4f9 #bcc6d6 #9aa7bc #edf1f7 #b2bfd1 #94a4ba
accent-dark: #ee9b63
on-accent-dark: #1b1008
color: #0f6a5e #1d4ed8 #3dd6be #5eead4 #7aa7f7 #8ab4f8 #f6ad7b #0b1413 #091322 #6ee7b7 #065f46 #fcd34d #92400e #0f766e #b45309 #93c5fd #fdba74
radius: 0 2 3 4 6 8 12 16 20 24 999
spacing: 0 2 4 6 8 10 12 16 20 24 28 32 40 48 64
fonts: "VH Inter" Inter "JetBrains Mono" "DejaVu Sans Mono"
allow: backdrop-filter
-->

**Contrast floors** — measured via `audit.py contrast --paper DESIGN.md`:
- Body text and placeholders ≥ **4.5:1** against actual painted surfaces (all default pairs measure **5.48:1 to 16.16:1**).
- Large text (≥24 px or ≥19 px bold) and interactive boundaries ≥ **3:1**.
- Text on accent ≥ **4.5:1** (**6.47:1 to 10.29:1** across Copper, Teal, and Cobalt).

**Accent budget:** ≤ 5 % of any screen (`Record`, `Play` + played waveform bars, active lens underline, and companion seal north needle).
**Borders:** Translucent `1px` hairlines (`rgb(var(--ink-rgb) / 0.10–0.14)`).
**Dark mode & Glass canvas:** `Carbon Dark` is the default out-of-the-box ground. `Smoke Black Glass` and `Apple White Glass` expose `--tile-opacity` and `--glass-blur` so Wayland compositors (Hyprland / niri on Ryoku) and custom user stylesheets (`~/.config/voice-harness/theme.css` + in-app CSS editor) can tune translucency without breaking contrast tokens.
**Banned colours:** Purple-to-blue gradients, gradient-clipped text, neon borders, and zero-offset coloured glow shadows.

**Reason for this palette:** Warm studio carbon paired with analog copper reads like a dedicated acoustic instrument rather than a generic SaaS dashboard, while first-class CSS token overrides let Linux desktop users match their compositor theme.

---

## 3. Typography

**Faces**

| Job | Face | Weights | Used for | Never for |
|---|---|---|---|---|
| Body / UI | `Inter` (self-hosted variable) | 400, 500, 600 | navigation, headings, **Transcript** prose, **Polish Outputs**, tasks | ASCII tables or telemetry counters |
| Mono | `JetBrains Mono` / `DejaVu Sans Mono` (self-hosted) | 400, 500 | timestamps, durations, talk-time %, bottom telemetry bar, CSS editor | multi-line prose |

**Scale**

| Role | Size | Line height | Tracking |
|---|---|---|---|
| Capture Title (`h1`) | `1.5rem` (24 px) | `1.25` | `-0.015em` |
| Section / Modal Heading | `1.125rem` (18 px) | `1.35` | `-0.01em` |
| Transcript & Polish Prose | `0.9375rem` (15 px) | `1.65` | `0` |
| Primary UI & Tabs | `0.875rem` (14 px) | `1.45` | `0` |
| Compact List & Tasks | `0.8125rem` (13 px) | `1.45` | `0` |
| Meta & Telemetry Bar | `0.75rem` (12 px) | `1.4` | `0.01em` |

**Rules**
- Hierarchy comes from **size and ink step first**, weight second; avoid 700+ bold blocks.
- Body measure stays within **45–75 characters** (target `65ch`, `max-width: 640px` center sheet).
- `font-variant-numeric: tabular-nums` is mandatory on every timestamp, duration, percentage, token counter, and RTF readout.
- Product interface language is **English (`en`)** in sentence case; user content (**Transcripts**, **Polish Outputs**, titles, tags) renders in whatever language was spoken.
- Self-hosted font files only; zero third-party network font requests.

**Reason:** 80 % of the interface is either dense 12–13 px navigation/telemetry or long-form 15 px reading; `Inter` + a crisp monospace partner keeps both effortless offline.

---

## 4. Space

- **Base unit:** `4 px`
- **Scale:** `4 · 8 · 12 · 16 · 20 · 24 · 28 · 32 · 48 · 64`
- **Density:** Calm compact — `16–20 px` side-pane padding, `28–32 px` center-sheet padding, `32 px` minimum row height (`≥ 24×24 px` WCAG tap target floor on all interactive controls).
- **Grouping:** Whitespace and quiet muted group labels (`Pinned`, `Folders`, `History`, `Upcoming & Active`) replace boxed cards in side rails.
- **Off-scale values:** Not permitted.

**Reason:** Removing card borders and outer boxes from list rows lets `25% · 50% · 25%` breathe on 13–14" laptop displays without feeling cramped.

---

## 5. Layout

- **Desktop workbench (`> 1100 px`):** Three independently scrolling panes (`24% · 52% · 24%`, `grid-template-columns: minmax(240px, 1fr) minmax(0, 2.05fr) minmax(240px, 1fr)`) resting above a full-width `28–32 px` **Bottom Telemetry & Shortcut Bar**.
  1. **Left (~25 %) — Archive & Navigation:** Companion seal + **Workspace** switcher, discrete Appearance/CSS popover trigger, primary `Record` CTA, `Search…`, flat borderless filter tabs (`All`, `Unsorted`, `Meetings`, `Recordings`, `Conversations`, `Journal` + inline sub-areas when active), followed by separated `Pinned`, in-place expandable `Folders`, and date-grouped `History` (`Today`, `Yesterday`, `This Week`, `Older`).
  2. **Center (~50 %) — Listening, Reading & Processing:** Quiet metadata/tag breadcrumb, **Capture** title, frameless 20 Hz waveform + synchronized speaker talk-time track (`Capture-Meeting` shows speaker track & blocks; `Capture-Single` renders continuous time-marked prose), and an underline **Lens Bar** (`Transcript` · persisted **Polish Outputs** · `+ Polish` inline profile picker).
  3. **Right (~25 %) — Horizon & Workspace Tasks:** `Upcoming & Active` (live PipeWire stream detection + local schedule) above lightly subdivided `Tasks` (`This Capture` with jump-to-second, and `Open Across Workspace` jumping directly to the source **Capture** and timestamp).
- **Breakpoints:** `1100 px` (right pane flows below) and `760 px` (single-column stack, zero horizontal page overflow down to `390 px`).

**Reason:** Keeping navigation strictly on the left, all active-capture work (including polishing) in the center, and cross-capture tasks/horizon on the right eliminates cockpit clutter while keeping everything one click away.

---

## 6. Shape & depth

- **Radius scale:** `2–4 px` waveform bars & micro-badges · `6 px` controls & rows · `8 px` popovers & active transcript highlight · `12 px` floating overlays.
- **Elevation model:** Hairline borders + subtle surface lightness steps in solid themes; opt-in `backdrop-filter: blur(var(--glass-blur, 16px))` with user-tunable `--tile-opacity` in `Smoke Black Glass` and `Apple White Glass` presets.
- **User CSS Canvas:** The app loads `~/.config/voice-harness/theme.css` (and exposes an in-app CSS/opacity editor) after base tokens so users can customize tile opacity, blur, and palette freely.

**Reason:** Supports both distraction-free solid reading and native Wayland glass aesthetics on Hyprland / niri without forcing glass on users who prefer matte surfaces.

---

## 7. Motion

- **Durations:** `100 ms` waveform playhead · `140 ms` hover/focus transitions · `1.6 s` companion seal state pulse when actively recording, playing, or polishing.
- **Easing:** `cubic-bezier(0.16, 1, 0.3, 1)` (exponential ease-out).
- **Patterns allowed (max two):** (1) Color/background state transitions on controls and active transcript blocks; (2) Companion seal needle pulse reflecting live engine activity (`recording`, `transcribing`, `polishing`) — completely still when idle.
- **Reduced motion:** `@media (prefers-reduced-motion: reduce)` disables seal transforms and shortens transitions to instant feedback.

**Reason:** Motion answers "is the harness actively recording or processing right now?" — never idle eye-candy.

---

## 8. Imagery & Companion Mark

- **Type:** Code-drawn geometric SVG (`1.6 px` uniform stroke icons + geometric **Companion Seal**).
- **Companion Seal:** Inspired by Ryoku's Rashin compass mark — a rounded square squircle housing an acoustic horizon bar and a two-part vertical resonance needle whose upper half carries `--accent-fill`. It acts as both app mark and quiet living indicator of harness state.
- **When media is unavailable:** When a **Retention Policy** cleans up an unpinned audio/video file, the player renders a calm single-line notice (*"Media file removed per Retention Policy · Transcript and Polish Outputs preserved"*), never a broken player box.

**Reason:** A crisp geometric vector companion feels native alongside Ryoku/Quickshell and scales cleanly from 16 px tray icons to onboarding headers.

---

## 9. Voice

- **Language:** English (`en`) across all UI chrome, empty states, errors, and documentation.
- **Tone:** direct, calm, technical-when-needed.
- **Banned words:** seamless, revolutionary, supercharge, AI-powered magic, effortless.
- **Rules:** Controls name their exact noun or verb (`Record`, `Pin`, `Transcript`, `+ Polish`, `Jump to 01:34`). No trailing periods on labels, headings, or buttons. Engine details (`cohere-transcribe-2.0 · Q8_0 · CPU 38x RTF · 3,420 tok`) live quietly in the bottom telemetry bar, never shouting inside the reading sheet.
- **Example of our voice:** *"Media file removed per 90-day Retention Policy. Your Transcript and 2 Polish Outputs remain searchable."*

**Reason:** The user's own spoken words are the protagonist; the UI chrome stays out of the way.

---

## 10. Precedent

| Right, because | Wrong, because |
|---|---|
| `Variant E` (`prototype/antigravity-ui-shell`) — borderless left history, unified center reading + `+ Polish` tabs, right tasks/upcoming rail, bottom telemetry bar | `Variant D` (`prototype/antigravity-ui-shell`) — four simultaneous columns + boxed history cards + open sidebar forms create visual overload |
| Appearance & Custom CSS tucked inside a single top-left sliders popover | Permanent theme dropdowns, accent swatches, and ASR model strings exposed inside the main header |

---

## 11. We deliberately do not

- **Overwrite the Transcript when polishing** — rejected because spoken nuances vanish if an LLM summary mutates the historical source of truth; **Polish Profiles** always open as non-destructive sibling tabs.
- **Wrap every sidebar item in a bordered card** — rejected because stacked card borders + multiple badges turn a 200-item archive into visual noise.
- **Split navigation across a 2-tier horizontal topbar** — rejected after prototyping Variants A & C because folders, pinned items, and long chronological histories scale vertically on the left.
- **Put Polish Profile forms in the right rail** — rejected because polishing belongs directly to the active document in the center `50%` workspace, freeing the right `25%` rail for upcoming/active calls and cross-workspace tasks.

---

## 12. Amendment

- **Proposer:** Dion or an active engineering session · **Decides:** Dion.
- **Version bump:** Minor for additive tokens/components, major for layout or hierarchy shifts.
- **Uncovered decision:** Amend this file first, then build.

### Log

| Version | Date | Change | Why |
|---|---|---|---|
| 1.0 | 2026-12-15 | Initial constitution derived from Issue #4 UI prototype (`Variant E`) | Lock calm `25 · 50 · 25` layout, solid + glass CSS canvas, companion seal, bottom telemetry bar, and English UI |
