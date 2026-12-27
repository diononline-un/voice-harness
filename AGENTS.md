# Voice Harness

Local-first AI voice capture, transcription, and post-processing archive.

## Agent skills

### Issue tracker

Issues, Wayfinder maps, and specs are tracked in GitHub Issues on `diononline-un/voice-harness` via `gh`. See `docs/agents/issue-tracker.md`.

### Triage labels

Uses the five default canonical triage labels (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context layout (`GLOSSARY.md` + `docs/adr/` at the repo root). See `docs/agents/domain.md`.

## Release & Update Workflow

Every user-facing milestone pushed to `main` MUST ship as a versioned GitHub Release so desktop users receive one-click update notifications via the built-in updater:

1. **Synchronized version bump:** Keep `version` identical across `Cargo.toml` (`[workspace.package]`), `package.json`, and `src-tauri/tauri.conf.json` (SemVer `X.Y.Z`).
2. **Mandatory pre-release checks:**
   - `cargo test --workspace -q`
   - `pnpm test`
   - `pnpm build`
   - `python3 check-design.py --root .`
3. **Commit, tag, and push:** Commit cleanly on `main`, create an annotated tag `vX.Y.Z`, and push both `main` and the tag (`git push origin main --tags`).
4. **Automated release build:** Pushing `v*` triggers `.github/workflows/release.yml`, which builds Linux `.AppImage`, `.deb`, and `.rpm` bundles plus the updater manifest (`latest.json`) and publishes the GitHub Release on `diononline-un/voice-harness`.

