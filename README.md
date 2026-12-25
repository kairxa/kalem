<div align="center">
  <img src="src-tauri/icons/source.svg" alt="Kalem" width="56" height="56" />
  <h1>Kalem</h1>
  <p>A writing app for novelists and comic creators — plan, write, storyboard, and keep every draft as plain files you own, in English and Indonesian.</p>
  <p>
    <a href="https://github.com/kairxa/kalem/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/kairxa/kalem/ci.yml?branch=main&style=flat-square&label=CI&labelColor=2a2621&color=6f8a6b" alt="CI" /></a>
    <a href="https://github.com/kairxa/kalem/releases"><img src="https://img.shields.io/github/v/release/kairxa/kalem?include_prereleases&style=flat-square&label=release&labelColor=2a2621&color=b88446" alt="Latest release" /></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0--or--later-5e5952?style=flat-square&labelColor=2a2621" alt="Licence: GPL-3.0-or-later" /></a>
    <img src="https://img.shields.io/badge/platforms-Windows%20%C2%B7%20Linux%20%C2%B7%20Android%20%C2%B7%20macOS%20(source)-5e5952?style=flat-square&labelColor=2a2621" alt="Platforms: Windows, Linux, Android, and macOS (build from source)" />
    <img src="https://img.shields.io/badge/languages-EN%20%C2%B7%20ID-5e5952?style=flat-square&labelColor=2a2621" alt="Languages: English and Indonesian" />
  </p>
</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/hero-write-dark.webp" />
    <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/hero-write-light.webp" />
    <img src="docs/screenshots/hero-write-dark.webp" alt="Kalem Write desk with book spine, prose editor, and linked Codex margin cards" width="100%" />
  </picture>
  <sub><em>The Write desk in Utsuwa — book-spine binder on the left, live-styled Markdown prose in the centre, synopsis and linked Codex cards in the margin.</em></sub>
</p>

Prebuilt releases ship for Windows, Linux (`.deb` for Ubuntu 24.04+, Debian 13+; `.pkg.tar.zst` for Arch Linux / Omarchy), and Android phones and tablets. macOS (Apple Silicon / Universal) builds cleanly from source ([`docs/build/macos.md`](docs/build/macos.md), ad-hoc signed until notarised releases ship); iOS is in the backlog.

Your project is a plain folder of Markdown files, so you can sync it with Dropbox, Syncthing, or a git remote. There is no server or account. Markdown stays the file format, but you never have to type it: formatting, comments, and footnotes are added from the toolbar, menus, and shortcuts.

Built with Tauri 2 (Rust) and Svelte 5, with a CodeMirror 6 editor. The look is called Utsuwa: dark and plain (with a warm light counterpart), with the binder as a book spine on the left and notes in a margin beside the text.

## Inside Kalem

<table>
  <tr>
    <td width="50%" align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/planning-plot-dark.webp" />
        <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/planning-plot-light.webp" />
        <img src="docs/screenshots/planning-plot-dark.webp" alt="Kalem Plot grid showing chapters, plotlines, and scene cards" width="100%" />
      </picture>
      <br />
      <sub><strong>Plot grid</strong> — plotlines, chapters, story beats, and Snowflake Plan.</sub>
    </td>
    <td width="50%" align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/planning-timeline-dark.webp" />
        <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/planning-timeline-light.webp" />
        <img src="docs/screenshots/planning-timeline-dark.webp" alt="Kalem Timeline showing dated scenes, horizon bar, and continuity overview" width="100%" />
      </picture>
      <br />
      <sub><strong>Timeline</strong> — multi-calendar lanes, horizon bar, and continuity checks.</sub>
    </td>
  </tr>
</table>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/comic-studio-dark.webp" />
    <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/comic-studio-light.webp" />
    <img src="docs/screenshots/comic-studio-dark.webp" alt="Kalem Comic Studio with facing Manga RTL spreads and live panel inspector" width="100%" />
  </picture>
  <sub><strong>Comic Studio</strong> — facing-spread pacing (Manga RTL or Western LTR), live panel cards, rough sketch canvas, and 300 DPI layered PSD export.</sub>
</p>

<table>
  <tr>
    <td width="19.5%" align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/mobile-phone-write-dark.webp" />
        <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/mobile-phone-write-light.webp" />
        <img src="docs/screenshots/mobile-phone-write-dark.webp" alt="Kalem on Android phone in Write view" width="100%" />
      </picture>
      <br />
      <sub><strong>Phone</strong> — Write</sub>
    </td>
    <td width="19.5%" align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/mobile-phone-plot-dark.webp" />
        <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/mobile-phone-plot-light.webp" />
        <img src="docs/screenshots/mobile-phone-plot-dark.webp" alt="Kalem on Android phone in Plot view" width="100%" />
      </picture>
      <br />
      <sub><strong>Phone</strong> — Plot</sub>
    </td>
    <td width="61%" align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/mobile-tablet-land-dark.webp" />
        <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/mobile-tablet-land-light.webp" />
        <img src="docs/screenshots/mobile-tablet-land-dark.webp" alt="Kalem on landscape Android tablet with docked right Margin" width="100%" />
      </picture>
      <br />
      <sub><strong>Android tablet</strong> — landscape desk with docked Margin</sub>
    </td>
  </tr>
</table>

## What it does

- **Binder and editor:** chapters and scenes, drag-and-drop reordering, Markdown with live styling (or marks completely hidden), autosave, labels and status, word targets, focus mode, revision rounds.
- **Planning & plotting:** corkboard, outliner, Plot grid with story beats and seven-step Snowflake Plan, multi-calendar Timeline, keywords and custom metadata, collections (hand-picked and saved searches), templates.
- **Codex & research:** characters, places, items, lore, and your own custom kinds. Names are linked in the text automatically with margin cards. Includes a multicultural name & family generator, plus a Research folder with a built-in PDF reader and web clipper.
- **Manga & comic storyboard:** side-by-side Comic Studio (desktop and landscape Android tablets), facing-spread pacing, live editable panel cards, built-in Name Pad rough sketch canvas, Typst Comic PDFs, lettering/balloons sheets, and 300 DPI layered PSD / rough overlay PNG export for drawing apps.
- **History:** automatic checkpoints, snapshots, compare and restore, writing stats, project-wide search and replace, and sync-conflict merging. It is backed by git, but the UI never uses git words.
- **Pictures** in scenes (insert, paste, or drop) with captions.
- **Comments, footnotes, and suggestions** added from the text and shown in the margin; Word comments and tracked changes in DOCX.
- **Compile** to Markdown, HTML, DOCX, EPUB (passes epubcheck), and PDF (Typst, with English and Indonesian hyphenation).
- **Import** from Scrivener 3 (`.scriv`) and from a folder of Markdown files.
- **Optional offline packs:** English dictionary/thesaurus & grammar and Indonesian thesaurus & EYD V packs, downloaded only if you want them.
- **Themes:** Utsuwa Dark and Light, Paper, High contrast, and Glass (Mica on Windows 11), plus theme files you add yourself.

## Status

Open-source beta in active development. Core writing is 100% local and offline with no account required; optional **Kalem Sync** (zero-knowledge E2EE) and **Kalem Publish** (hosted reader sites at `*.kalem.page`) are strictly opt-in, and the plain edition stays compile-time free of AI code. What's built, planned, and left out: [`FEATURES.md`](FEATURES.md).

## Docs

- [`SPEC.md`](SPEC.md): the requirements.
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md): design and decisions, with each milestone's definition of done in §12. §14 overrides the rest.
- [`docs/how-your-book-is-locked.md`](docs/how-your-book-is-locked.md): plain-language explainer of Kalem Sync's end-to-end encryption.
- [`docs/themes.md`](docs/themes.md): the theme file format and token list, for theme authors.
- [`docs/dialect.md`](docs/dialect.md): Kalem's Markdown on disk: CriticMarkup comments and suggestions, footnotes.
- [`src/lib/ipc/contract.md`](src/lib/ipc/contract.md): the commands and events between the UI and the Rust backend.
- [`CHANGELOG.md`](CHANGELOG.md): release notes.
- [`SECURITY.md`](SECURITY.md): responsible vulnerability disclosure and threat model.
- [`AGENTS.md`](AGENTS.md): rules for contributors and coding agents (disk space, test data).

## Development

The main setup is WSL2 (Ubuntu) on Windows 11: the Windows exe is cross-built from WSL with `cargo-xwin`. You need [bun](https://bun.sh) and a Rust toolchain.

```bash
bun install

bun run dev:mock          # the UI in a browser with a fake backend (sample project)
scripts/dev-wslg.sh       # the real app on Linux under WSLg
scripts/build-win.sh      # Windows release: kalem.exe + NSIS setup in
                          # src-tauri/target/x86_64-pc-windows-msvc/release/
scripts/run-win.sh release --start   # copy the exe to C:\Users\<you>\kalem-dev\ and start it
bun scripts/readme-shots.ts          # refresh Dark/Light WebP screenshots in docs/screenshots/
```

### Tests

```bash
scripts/gate.sh --fast   # fmt, clippy, cargo test, svelte-check, Vitest, i18n lint
scripts/gate.sh          # everything: + Playwright, perf, epubcheck, Windows build
bun run e2e e2e/app/flows.spec.ts   # one Playwright file against the fake backend
```

The full gate takes a while (the Playwright suite alone is about 17 minutes). Run `scripts/disk-guard.sh` before heavy builds: WSL's disk file never shrinks. The complete testing recipe (real-app smoke over CDP, screenshots, the fake backend's controls) is in [`.claude/skills/kalem-verify/SKILL.md`](.claude/skills/kalem-verify/SKILL.md).

## Layout

```
src/            Svelte UI: views, components, stores, editor extensions
src/dev/        the fake backend used by the browser and Playwright
src-tauri/      Rust: Tauri commands (thin) over core/ (files, history, compile, import)
e2e/            Playwright specs, screenshot baselines, the real-app smoke
scripts/        gates, Windows build and run, disk guard, README screenshots
docs/           architecture, theme format, milestone reports, design reviews, screenshots
```

## Licence and trademarks

Kalem is free software: you can use, study, share, and change it under the
[GNU General Public License, version 3 or later](LICENSE), together with the
[GPLv3 §7 App Store distribution exception](LICENSE-EXCEPTION-APPSTORE.md).
Kalem is free to download; if it helps you, you can support it with an optional
donation. Contributions are welcome under a DCO sign-off: see
[CONTRIBUTING.md](CONTRIBUTING.md).

Bundled fonts keep their own licence (SIL Open Font License,
`src-tauri/resources/fonts/OFL.txt`). The **Kalem**, **Kalem Sync**, and
**Kalem Publish** names and logos are trademarks of Putra Tanzil and are not
covered by the source code licence: see [TRADEMARKS.md](TRADEMARKS.md).
