# Voice Harness

Local-first AI voice capture, transcription, and post-processing archive for Linux (Tauri v2 + Rust + PipeWire + SQLite FTS5).

## Highlights

- **Per-App Linux PipeWire Capture**: Dual-track Opus capture separating microphone and target application audio via `Source Rules`, with top-left Companion recording indicator.
- **CPU-First Transcription Engine**: Unified `TranscriptionBackend` with GGUF model discovery, Silero VAD chunking, bleed gating, Class A/B/C hardware tiering, and optional Cloud STT fallback.
- **Non-Destructive BYOK Polish**: Multi-provider polish profiles stored safely via `libsecret` OS keyring, preserving raw transcripts alongside structured outputs and cross-workspace tasks.
- **Self-Learning Harness Memory**: Vocabulary/entity `Memory Cards`, bounded Git project context linking, and 1-click transcript self-healing.
- **Searchable Local Archive**: SQLite + FTS5 full-text search, 20 Hz waveform HTTP 206 range playback, calendar horizon (`ICS` / Maton), and configurable retention policies.

## Architecture

- `crates/vh-core`: Pure Rust core library (PipeWire capture, DSP/VAD, transcription backends, SQLite/FTS5 archive, libsecret keyring, polish & memory engines, seam test suites).
- `src-tauri`: Thin Tauri v2 desktop IPC shell.
- `src`: React 18 + TypeScript + Vite three-pane workbench (`LeftArchivePane`, `CenterCapturePane`, `RightHorizonPane`).
- `GLOSSARY.md` & `DESIGN.md`: Binding domain model and UI design specification (`python3 check-design.py --root .`).

## Development

```bash
pnpm install
pnpm test          # Run Vitest frontend test suite
cargo test         # Run vh-core Rust seam & integration tests
pnpm build         # Typecheck & bundle frontend
```
