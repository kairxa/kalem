# Contributing to Kalem

Thank you for helping improve Kalem. This guide covers how to set up a local
dev environment, run fast checks before opening a pull request, and sign off
your commits.

## Quick start

Kalem is a Tauri 2 (Rust) + Svelte 5 (TypeScript) desktop and mobile app.
You need:

- [Bun](https://bun.sh) (matches `package.json` / `bun.lock`)
- [Rust](https://rustup.rs) (`rust-version = "1.99"`, `rustfmt`, `clippy`)
- Platform Tauri prerequisites (on Ubuntu/Debian: `libwebkit2gtk-4.1-dev`,
  `libgtk-3-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `patchelf`,
  `libssl-dev`, `pkg-config`)

```bash
bun install
bun run dev:mock     # Run the UI in a browser with the built-in mock backend
bun run tauri dev    # Run the real desktop app locally
```

## Fast local checks (before opening a PR)

GitHub Actions runs the same checks on every pull request (`.github/workflows/ci.yml`):

```bash
# Frontend, TypeScript, i18n, scripts, dead code, and repo hygiene
bun run check
bun run test
bun x tsc -p e2e/tsconfig.json
bun scripts/lint-i18n.ts
bun scripts/check-names.ts
bun x vitest run --config scripts/vitest.config.ts
bun x knip --no-progress --treat-config-hints-as-errors
python3 scripts/check-comments.py --self-test && python3 scripts/check-comments.py
python3 scripts/check-sync-legibility.py
bun scripts/check-update-config.ts --self-test && bun scripts/check-update-config.ts
python3 scripts/pre-public-audit.py --self-test && python3 scripts/pre-public-audit.py

# Rust formatting, lints, and unit/crate tests
cargo fmt --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
cargo test -p kalem-sync-crypto
cargo test -p kalem-sync-engine --features vectors
cargo test -p kalem-sync-engine --features sim
```

If you change UI flows, you can also run targeted Playwright tests against the
mock backend:

```bash
bun run e2e e2e/app/flows.spec.ts
```

> **Maintainer full gate:** `scripts/gate.sh` (and `scripts/gate.sh --fast`) is
> the maintainer's full release/commit gate covering cross-compiled Windows
> builds, Android Gradle, EPUB validation, Playwright burn-in, and bundle
> budgets. External contributors do not need WSL, `cargo-xwin`, or the Android
> SDK to open a PR—passing the fast checks above and GitHub Actions CI is
> enough.

## Project map

- `src/`: Svelte 5 UI, stores, CodeMirror 6 editor, themes, i18n (`src/lib/i18n/`),
  and Help entries (`src/lib/help/entries.json`).
- `src/dev/`: Mock backend for browser development and Playwright E2E tests.
- `src-tauri/`: Rust backend (thin Tauri commands over `src/core/`, plus
  feature-gated `ai` and `sync` modules and bundled guide scenes in
  `resources/guide/`).
- `crates/kalem-sync-crypto/`: Sans-IO encryption envelopes, key derivation, and
  strict JSON parsing.
- `crates/kalem-sync-engine/`: Sans-IO sync state machine, History engine, and
  deterministic fault simulator.
- `e2e/`: Playwright E2E and accessibility specs.
- `docs/`: Architecture (`docs/ARCHITECTURE.md` — §14 takes precedence),
  `SPEC.md`, Sync docs (`docs/sync.md`, `docs/sync-engine-map.md`,
  `docs/sync-glossary.md`), and security docs (`docs/how-your-book-is-locked.md`).
- `AGENTS.md`: Concise contributor and coding-agent rules.

## Conventions

- **Don't weaken checks:** Fix root causes instead of loosening tests, lints,
  or budgets.
- **No-AI isolation:** The plain edition (`default` Cargo features) must never
  compile AI code, providers, or dependencies.
- **Bilingual Help & Guide:** If you change a user-facing feature, update both
  English and Indonesian copy (`src/lib/i18n/`, `src/lib/help/entries.json`,
  `src-tauri/resources/guide/`) and bump `GUIDE_VERSION` when guide scenes
  change.
- **Comments:** Kalem enforces a ratcheted comment policy
  (`scripts/check-comments.py`). Write self-explanatory code; use `// SAFETY:`
  or `// adr:<slug>` only where required.
- **Commit messages:** `Area: what changed`, one topic per commit, plain English.

## Sign off your commits (DCO)

Kalem uses the [Developer Certificate of Origin](https://developercertificate.org/)
instead of a contributor licence agreement (CLA). By adding a `Signed-off-by`
line to each commit, you certify that you wrote the change, or otherwise have
the right to submit it, under Kalem's licence:

```bash
git commit -s -m "Area: what changed"
```

That adds `Signed-off-by: Your Name <you@example.com>`, using your git name and
email. Pull requests with unsigned commits cannot be merged.

## Licence and trademarks

By contributing, you agree that your contribution is licensed under
**`GPL-3.0-or-later`** with Kalem's GPLv3 §7 App Store distribution exception
(see [`LICENSE`](LICENSE) and
[`LICENSE-EXCEPTION-APPSTORE.md`](LICENSE-EXCEPTION-APPSTORE.md)). Trademarks
and branding remain reserved under [`TRADEMARKS.md`](TRADEMARKS.md).
