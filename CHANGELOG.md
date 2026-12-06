# Changelog

All notable changes to Kalem are documented in this file.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and
Kalem uses [Semantic Versioning](https://semver.org/) with pre-release labels
during `0.1.0`.

## [Unreleased]

## [0.1.0-alpha.8] - 2026-12-06

### Added
- Offline Indonesian Writer's Pack (`id-thesaurus` and `id-grammar`): curated
  literary thesaurus with register and nuance notes layered over Wordnet Bahasa
  (OMW Indonesian 2.0) with an Indonesian affix/reduplication stemmer, plus a
  Tier 1 EYD V and prose checker (`kata baku`, `di-` prefix vs preposition,
  pleonasms, dialogue punctuation, repeated words, crutch words, and echoes)
  running inside the sandboxed grammar Web Worker.
- Hybrid post-quantum TLS key exchange (`X25519MLKEM768`, RFC 10024 / FIPS 203)
  via pure-Rust `ml-kem` + `ring` across desktop, Android, and Sync, keeping
  1-RTT classical X25519 and TLS 1.2 fallback intact.
- Bilingual English and Indonesian Help entries and bundled Guide updates for
  the Indonesian Writer's Pack (`BASE_GUIDE_VERSION` 11 / `ANDROID_GUIDE_VERSION`
  9), plus Wordnet Bahasa attribution in Settings › About.
- Native `windows-latest` GitHub Actions CI job for `kalem-installer` clippy
  and security/staging tests.

### Changed
- Upgraded `@tauri-apps/cli` to `2.13.0` and retired the Windows NSIS
  cross-build `seed_nsis` workaround.
- Switched release Rust builds to parallel ThinLTO (`codegen-units=16`,
  `opt-level="z"`, `strip=true`) for ~5× faster warm rebuilds.

### Fixed
- Dropped `DELETE` access from the Windows stub installer lock handle so NSIS
  self-open succeeds when launching the verified setup executable, and marked
  update test fixture blobs binary in `.gitattributes` for Windows checkouts.

## [0.1.0-alpha.7] - 2026-12-05

### Added
- Full Android phone room parity: native mobile layouts for Corkboard, Names,
  History (manual Snapshots, Restore, and Conflicts with merge-draft
  preservation), Plan, Research (SAF file import), vertical Plot Grid, and
  compact Outliner, removing all remaining desktop-only room dead ends on phone
  and portrait tablet.
- Apple platforms verification and polish: macOS Apple Silicon packaging and
  vibrancy/titlebar/menu fixes, iOS and iPadOS safe-area and layout parity, and
  the iPhone Duo vertical spine.
- Reusable scroll-safe touch long-press and visible mobile overflow menus
  across Cast & world (list and grid with inline rename and trash), Manuscript,
  Trash, Corkboard, Codex, Research, Collections, and Phone Plot, plus a mobile
  Move to trash action in Entry details.
- Calm Utsuwa enter animations across mobile sheets (honouring
  `prefers-reduced-motion: reduce`).
- Settings › About trademark notice for Kalem and Kalem Sync (EN/ID).

### Changed
- Standardised card containers across FontPicker, MobileOutliner, PhonePlot,
  Codex Particulars, Plot beat banner, Plot Inspector, and Timeline echoes on
  Corkboard's Utsuwa paper-card geometry (removing thick/curved left-border
  highlights and adding an automated test guard).

### Fixed
- View-local modal isolation (`viewModalLock`), Titlebar focus guard while
  locked Sync sub-sheets are open, Android FontPicker chevron alignment, and
  Codex new-entry empty summary layout collision on mobile.

## [0.1.0-alpha.6] - 2026-12-04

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
