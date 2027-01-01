# Changelog

All notable changes to Kalem are documented in this file.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and
Kalem uses [Semantic Versioning](https://semver.org/) with pre-release labels
during `0.x`.

## [Unreleased]

### Added
- **Manga & comic storyboard studio:** side-by-side Comic Studio on desktop and
  landscape Android tablets (`>= 1180px`), Manga RTL and Western LTR facing
  spreads, live editable panel cards, built-in Name Pad rough sketch canvas
  with diagonal Gutter Knife, Typst Comic PDF export, lettering/balloons sheet,
  300 DPI layered PSD and rough-overlay PNG export, Android Share sheet, and
  bilingual EN/ID Help and Guide coverage.
- **Craft Lenses, DOCX Import & Editorial Review, Book Studio, Scene Ops, Series Universe, and Furigana:** live prose craft lenses (passive voice, dialogue balance, sentence rhythm, crutch words), Word `.docx` import and tracked-changes editorial review round-trip, Book Studio typography/margins/headers and live reading preview, Scene Split/Merge and Cuttings scratchpad, multi-book Series Universe with Codex inheritance, and Japanese Ruby/Furigana authoring and export.
- **Kalem Publish (desktop client included):** sans-IO publishing protocol, engine, UI, and guide integration compiled into desktop builds, ready for server activation.
- **Stable updater channel & automatic Early Access bridge:** version-derived `alpha`/`stable` update channels, channel eligibility checks (Stable clients reject prerelease offers), first-launch Stable update notice across all project-entry flows, `kalem.yaml` forward-format version guard, and automatic Early Access bridge publication on clean releases.
- **Mobile room switcher & drafting ergonomics:** room-aware phone bottom spine,
  stationery `MobileRoomSheet` (5 unified rooms) and one-tap Return to Write,
  IME- and inline-note-safe touch Undo/Redo, Format Bar Dismiss control,
  four-column landscape format pad, single-page phone Storyboard preview with
  side badges and scoped dialogue drawer, and `MobileFocusBar` tap-to-retry.
- **Design system & README documentation:** `DESIGN.md` and `.impeccable/`
  design sidecar, reproducible Dark/Light WebP README screenshots
  (`scripts/readme-shots.ts`), and Utsuwa-tinted README status badges.
- **Workspace modularity & QA hardening:** extracted Rust workspace crates
  (`kalem-core`, `kalem-ai`, `kalem-net`, `kalem-publish`, `kalem-sync-shell`),
  added dual PSD/PDF oracles, `qa_torture` soak tests, seeded chaos monkeys for
  Comic Studio/Sketch/Publish, and pre-release hand QA smoke checklist.

### Changed
- **Utsuwa desktop & responsive UX overhaul:** unified Spine navigation, Book
  Header, and Room Headers; standardised `--radius-*` tokens across buttons,
  cards, and sheets (`--radius-sheet`, `--radius-sheet-float`); enforced the
  One-Location Rule on desktop, tablet, phone portrait, and iOS Duo; aligned
  Codex/Storyboard/Plot/Plan/Timeline headers and empty states to `--room-x`
  and `16px`/`26px` phone rhythm.
- **Mobile modal & tablet geometry:** unified modal sheet layering (`z-index`
  `27/28/29`) with `inert` Spine and desk behind open sheets (`Settings`,
  `Contents`, `RoomSheet`, non-docked `Margin`, `CodexCard`, and `MobileNotYet`),
  unlocked docked right Margin and Comic Studio at `1180×820` `tablet-land`,
  kept inline Codex fields on wide portrait tablets (`1200×1600`), and added
  safe-area and `--kb` insets across Plot, Timeline, and tablet Snapshot sheets.
- **Bilingual Help & Guide:** refreshed EN/ID Android Help entries and bundled
  Android guides (`ANDROID_GUIDE_VERSION` 21) and reconciled Indonesian Plot
  switcher copy (`Tabel · Rencana · Lini masa`).

### Fixed
- Replaced bare `outline: none` on mobile note inputs and `StoryboardRead` with
  `2px solid var(--focus-ring)` `:focus-visible` outlines, added `Tab`/`Escape`
  focus trapping and guarded opener restoration to `sketch-underlay-prompt`,
  and added `ArrowLeft`/`ArrowRight` roving focus to the Plan step rail.
- Removed double `--mobile-spine-h` bottom offsets on tablet Timeline
  `.margin.slide` and `.m-dim`, cleared `notYetView` when entering Focus mode,
  fixed `.m-save-retry` height inflation in portrait and landscape mobile bars,
  and added smooth drag-cancel snapback transitions on Contents and Codex cards.
- Hardened `ProjectFs` durability, mid-sheet project switch guards, and `360px`
  compact SketchSheet toolbar fit in EN and ID.
- Reported flattened Scrivener RTF tables (`tables`) in the import report and
  corrected the grammar rule-ignored toast copy (rule ignores apply app-wide).

### Removed
- Retired Visual Novel mode from public docs and shipped feature lists.

## [0.1.0-beta.1] - 2026-12-07

### Changed
- Defaulted `formattingMarks` to `never` so Markdown syntax stays hidden in
  live-styled prose out of the box, with refreshed bilingual EN/ID copy and
  bundled guides.
- Completed a 3-reviewer beta design polish pass across desktop, phone, and
  tablet surfaces and introduced the deterministic complexity ratchet.

### Fixed
- Promoted clipped `RowMenu` submenus into the top layer while preserving
  container scroll position.
- Fixed `FormatBubble` same-frame retry and Wave 5 QA issues across Android
  Back handling, Windows redo, and tablet touch targets.
- Hardened modal focus traps, mobile Back cascades, store concurrency, grammar
  worker performance, import/restore/disk path safety, room alignment, and
  opening Write from compact Contents.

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

[Unreleased]: https://github.com/kairxa/kalem/compare/v0.1.0-beta.1...HEAD
[0.1.0-beta.1]: https://github.com/kairxa/kalem/compare/v0.1.0-alpha.8...v0.1.0-beta.1
[0.1.0-alpha.8]: https://github.com/kairxa/kalem/compare/v0.1.0-alpha.7...v0.1.0-alpha.8
[0.1.0-alpha.7]: https://github.com/kairxa/kalem/compare/v0.1.0-alpha.6...v0.1.0-alpha.7
[0.1.0-alpha.6]: https://github.com/kairxa/kalem/releases/tag/v0.1.0-alpha.6
