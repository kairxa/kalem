# Kalem

A writing app for novelists: plan, write, and keep every draft as plain files you own, in English and Indonesian. Windows comes first, with a Linux .deb (Ubuntu 24.04+, Debian 13+); macOS is planned (Tauri supports all three). Mobile builds (Android, iOS) are feasible with the same Tauri 2 code base; they're in the backlog.

Your project is a plain folder of Markdown files, so you can sync it with Dropbox, Syncthing, or a git remote. There is no server or account. Markdown stays the file format, but you never have to type it: formatting, comments, and footnotes are added from the toolbar, menus, and shortcuts.

Built with Tauri 2 (Rust) and Svelte 5, with a CodeMirror 6 editor. The look is called Utsuwa: dark and plain, with the binder as a book spine on the left and notes in a margin beside the text.

## What it does

- **Binder and editor:** chapters and scenes, drag-and-drop reordering, Markdown with live styling, autosave, labels and status, word targets, focus mode.
- **Planning:** corkboard, outliner, keywords and custom metadata, collections (hand-picked and saved searches), templates.
- **Codex:** characters, places, and items. Their names are linked in the text automatically, and an entry's card shows in the margin. Also a multicultural name generator.
- **History:** automatic checkpoints, snapshots, compare and restore, writing stats, project-wide search and replace, and sync-conflict merging. It is backed by git, but the UI never uses git words.
- **Pictures** in scenes (insert, paste, or drop) with captions.
- **Comments, footnotes, and suggestions** added from the text and shown in the margin; Word comments and tracked changes in DOCX.
- **Compile** to Markdown, HTML, DOCX, EPUB (passes epubcheck), and PDF (Typst, with hyphenation).
- **Import** from Scrivener 3 (`.scriv`) and from a folder of Markdown files.
- **Themes:** Utsuwa Dark and Light, Paper, High contrast, and Glass (Mica on Windows 11), plus theme files you add yourself.

## Status

Personal project, in active development and not released yet. What's built, in progress, planned, and left out: [`FEATURES.md`](FEATURES.md).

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
scripts/        gates, Windows build and run, disk guard
docs/           architecture, theme format, milestone reports, and design reviews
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
