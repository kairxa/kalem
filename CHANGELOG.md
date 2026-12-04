# Changelog

All notable changes to Kalem are documented in this file.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and
Kalem uses [Semantic Versioning](https://semver.org/) with pre-release labels
during `0.1.0`.

## [Unreleased]

### Added
- Android phone and tablet UI (`MobileShell`, touch drag handles, Direction A
  spine and opt-in Direction C margin notes, comment/footnote composer,
  Android Help/Guide copy, and immersive status-bar handling).
- End-to-end encrypted Kalem Sync client and Synced History engine (gated behind
  the `sync` Cargo feature until production launch), including Android Keystore
  key sealing, blinded project-claim vault joining, and `cargo-fuzz` envelope
  and decode harnesses.
- Plain-language security explainer (`docs/how-your-book-is-locked.md`) and
  privacy surface audit (`docs/sync-privacy-audit.md`).
- Public open-source repository readiness: GPLv3 §7 App Store distribution
  exception (`LICENSE-EXCEPTION-APPSTORE.md`), `TRADEMARKS.md`, `SECURITY.md`,
  GitHub Actions PR CI workflow, issue/PR templates, and pre-public audit
  script.

## [0.1.0-alpha.5] - 2026-11-04

### Added
- Multicultural name generator and family-tree builder.
- Plot grid with beat-sheet templates (Three-Act, Save the Cat, custom) and
  word-count beat placement, plus the seven-step Plan workflow.
- Revision rounds (up to four coloured rounds) and Research support (PDFs,
  images, notes, and web clips).
- Signed in-app updater (Minisign verification, daily check toggle, separate
  plain and AI edition channels).
- Optional AI edition (`kalem-ai`) with user-provided API keys, local models,
  Story Memory, and read-only `kalem-mcp` server, compiled out of the plain
  edition at build time.
- Linux 64-bit `.deb` packaging alongside Windows `.exe` NSIS installers.

## [0.1.0-alpha.1] - 2026-10-28

### Added
- Initial alpha build: binder, CodeMirror 6 live-styled Markdown editor, focus
  mode, corkboard, outliner, Codex with automatic mention linking, git-backed
  local History with inline comparison and restore, CriticMarkup comments,
  footnotes, and tracked suggestions.
- Compile to Markdown, HTML, DOCX, EPUB (validated with `epubcheck`), and PDF
  (embedded Typst).
- Import from Scrivener 3 (`.scriv`) and Markdown folders.
- Utsuwa Dark, Light, Paper, High Contrast, and Glass themes, plus bilingual
  English and Indonesian UI, Help, and bundled guide.
