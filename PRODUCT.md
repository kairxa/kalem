# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

- **Primary users (open-source public beta):** Novelists and manga/comic creators writing and planning long-form works in English and Indonesian. Both prose novels and manga/comic storyboards are first-class workflows.
- **Job to be done:** Move smoothly from early premise and outlining through drafting, worldbuilding, revision, storyboarding, and manuscript/comic export without fighting tool lock-in, cloud accounts, raw Markdown syntax, or version-control jargon.

## Product Purpose

Kalem gives novelists and comic creators a calm, self-contained studio to plan, write, storyboard, revise, and compile their books while keeping every draft as plain files on disk they permanently own. Success means a writer can spend hours drafting or plotting with zero friction, trust that their work is safe and recoverable on any OS or sync folder, and export publication-ready manuscripts or comic production files in one step.

## Positioning

- **Plain-folder ownership without Markdown friction:** Every project is a plain folder of Markdown files and YAML metadata (`kalem.yaml`, `_folder.yaml`, `_assets/`, `research/`) readable by any tool and syncable via Dropbox, Syncthing, OneDrive, or git—yet writers never have to type or see Markdown syntax unless they choose to.
- **Invisible git-backed safety:** Automatic checkpoints, named snapshots, visual diffs, restore, and sync-conflict merging are backed by git per device without ever exposing git terminology in the UI.
- **Verifiable no-AI purity and open source:** Distributed free under GPLv3 (with App Store exception) with a separate compile-time no-AI build audited to contain zero generative-AI code or dependencies; optional AI, Sync, and Publish remain off by default.
- **First-class English and Indonesian parity:** Every UI string, bundled interactive Guide, searchable Help entry, Typst PDF hyphenation rule, multicultural Name & Family generator, and optional offline grammar/thesaurus pack ships natively in both English and Indonesian.
- **Unified prose and manga/comic studio:** Prose novels and manga/comic storyboards (facing spreads, panel cards, built-in Name Pad rough sketch canvas, Comic PDFs, lettering sheets, and 300 DPI layered PSD / rough overlay PNG export) share one binder, History, and Codex.

## Operating Context

- **App boundary:** Scoped to the Kalem desktop and mobile application UI (Tauri 2 Rust backend + Svelte 5 + CodeMirror 6 webview shell).
- **Devices & OS:** Desktop-first on Windows, Linux (`.deb` for Ubuntu 24.04+, Debian 13+), and macOS; Android phones and tablets via `data-platform="android"`; iOS is in the backlog.
- **Companion tools & file flows:** Imports from Scrivener 3 (`.scriv`) and Markdown folders (such as Obsidian vaults) into a new project without altering the source. Compiles novels to Markdown, HTML, DOCX (with Word comments and tracked changes), EPUB (`epubcheck`-clean), and Typst PDF; compiles manga/comics to Typst Artist Script & Rough Storyboard PDF, lettering/balloons sheets, 300 DPI layered PSD, and transparent rough overlay PNGs for external drawing apps.
- **Sync & offline reality:** Fully local and offline by default with no server or account required. Sync works via third-party folder sync (Dropbox, Syncthing, OneDrive, git) with conflict detection, or via optional end-to-end-encrypted Kalem Sync when enabled.

## Capabilities and Constraints

- **Confirmed built capabilities:**
  - **Write & Margin:** Binder tree with chapters/scenes, drag-and-drop and keyboard reordering, Trash with session-safe Undo and pre-delete History checkpoints, live or hidden Markdown styling, Focus mode, Revision rounds, inline images, CriticMarkup comments/footnotes/suggestions, word/character project & session targets.
  - **Planning & Plotting:** Corkboard, Outliner, Plot grid with story beats and pacing, seven-step Snowflake Plan, multi-calendar Timeline, custom metadata & keywords, manual and smart Collections, templates.
  - **Codex & Research:** Characters, places, items, lore, and custom kinds with auto-linked mentions, Family Tree and Pin-board views, multicultural Name & Family generator, and a Research folder with built-in PDF reader and web clipper.
  - **Comic Studio & Name Pad:** Facing-spread storyboard board, live panel cards, rough sketch canvas, and print/drawing-app exports.
  - **History, Help & Themes:** Device-local History (checkpoints, snapshots, compare/restore), writing stats, project-wide search/replace, built-in searchable Help with interactive "Show me" spotlights, bundled interactive Guide book, optional offline EN/ID language packs, and user-loadable theme files.
- **Hard constraints:**
  - Plain files on disk remain the source of truth; no proprietary database lock-in.
  - Optional **Kalem Sync**, **Kalem Publish**, and **AI** integrations stay behind build/feature flags off by default and must never be assumed in core writer workflows.
  - Visual novel / Ink mode is retired and must not be re-introduced.
  - **Content policy boundary:** The local app is strictly neutral (never scans, filters, or reports local files); optional hosted services carry terms and moderation rules.
- **Explicitly undecided / deferred items:**
  - Quick Switcher (`Ctrl+P`) and multi-select batch editing (tracked in `kairxa/kalem#29`).
  - Final pricing tiers and regional IDR pricing for optional hosted services (Sync, Publish, AI token plan).
  - Legal review for Indonesian PSE rules (private encrypted Publish pages) and hosted adult-content policy.
  - Reader-payment checkout/payout integration, iOS release timing, and long-term desktop code-signing path (SignPath / Certum / Apple notarization).

## Brand Commitments

- **Name:** Always written **Kalem** in user-facing copy (`kalem` for code, files, and IDs such as `.kalem/`, `kalem.yaml`, `ink.kalem`). Rooted in Turkish *kalem* (reed pen) and Indonesian *kalem* (calm); domain `kalem.ink`. Never use the retired codename `vibel`.
- **Voice & terminology:** Calm, plain-spoken literary voice in English and casual Indonesian register (`ARCHITECTURE.md` §14 #27). Avoid SaaS hype, developer jargon, and all git terminology in the UI. Keep the core product identity free of AI connotations.
- **Licensing & trademarks:** Source code is licensed under GNU GPLv3 or later with the GPLv3 §7 App Store distribution exception (`LICENSE`, `LICENSE-EXCEPTION-APPSTORE.md`), free to download with optional donations. **Kalem**, **Kalem Sync**, and **Kalem Publish** names and logos are trademarks of Putra Tanzil (`TRADEMARKS.md`).

## Evidence on Hand

- **Product & architecture specs:** `README.md`, `SPEC.md`, `FEATURES.md`, `docs/ARCHITECTURE.md` (§14 overrides prior sections), `docs/dialect.md`, `docs/how-your-book-is-locked.md`, `docs/themes.md`, `docs/mobile.md`, `SECURITY.md`, `TRADEMARKS.md`.
- **Bilingual copy & onboarding:** `src/lib/i18n/en.json`, `src/lib/i18n/id.json`, `src/lib/help/entries.json`, and bundled interactive guides in `src-tauri/resources/guide/en/` and `src-tauri/resources/guide/id/`.
- **Interactive mock & visual baselines:** Browser mock backend with realistic bilingual sample manuscript (*Kapal Lentera · The Lantern Ferry*) in `src/dev/mock-backend.ts` (runnable via `bun run dev:mock`), plus desktop and AI Playwright baselines indexed in `e2e/meta/rebaselines.ts`.
- **Absences not to fabricate:** No user testimonials, press quotes, published adoption/download counts, customer case studies, or finalized paid-service pricing exist on hand—never invent them.

## Product Principles

1. **The writer owns their work:** Every scene, note, revision, and export stays in open, readable files on disk with zero account or vendor lock-in.
2. **Calm focus over feature sprawl:** Drafting comes first; analytical, planning, and configuration tools stay out of the way until invited.
3. **Safety without jargon:** Protect manuscripts with automatic history, clear confirmations, and reversible actions explained in plain writer language rather than developer terms.
4. **Equal craft in both languages and formats:** English and Indonesian—and prose novels alongside manga/comic storyboards—are treated as first-class citizens rather than afterthoughts.
5. **Opt-in everything beyond writing:** Sync, Publish, AI, and offline language packs stay strictly optional and off by default, preserving a verifiable plain writing tool.

## Accessibility & Inclusion

- **Standard:** WCAG 2.1 AA minimum across desktop and Android phone/tablet views, verified continuously with automated `@axe-core/playwright` checks.
- **Interaction & input:** Keyboard-first operation across all rooms, menus, dialogs, and rich formatting (writing without Markdown syntax), roving tabindex for trees/grids/lists, screen-reader landmarks and live announcements, and IME-safe text composition.
- **Reading & comfort:** Bundled Atkinson Hyperlegible font option alongside configurable typography, built-in High Contrast theme, and full respect for `prefers-reduced-motion` and `prefers-reduced-transparency`.
