# Building Kalem on a Mac

**Status (2026-12-04): verified on Apple Silicon (`aarch64`).** Both `plain` and `ai` flavours build cleanly via `scripts/build-mac.sh`, produce verified `.dmg` and `.app.zip` outputs, pass `codesign --verify --deep --strict` (including the bundled `kalem-mcp` sidecar in `ai`), and pass macOS Rust/Vitest/Playwright checks. Interactive desktop checks that require a human at the macOS screen (Gatekeeper prompt, Keychain, iCloud Drive, live Glass vibrancy eye-check) remain open below.

## One-time setup

1. The Xcode command line tools: `xcode-select --install`
2. Rust: `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`, then a new terminal
3. bun: `curl -fsSL https://bun.sh/install | bash`
4. The repo: `git clone https://github.com/kairxa/kalem.git && cd kalem && bun install`

For an Intel + Apple Silicon (universal) build: `rustup target add aarch64-apple-darwin x86_64-apple-darwin`.

## Build

```sh
scripts/build-mac.sh                  # the plain flavour, for this Mac's CPU
scripts/build-mac.sh --flavour ai     # the AI flavour
scripts/build-mac.sh --universal      # one build for both CPUs
```

The files land in `src-tauri/target/flavours-mac/<plain|ai>/`: a `.dmg` and the `.app` zipped. The first build takes a while (Rust compiles everything once).

To try it without building a bundle: `bun tauri dev` (the dev window, with live reload of the page).

## First launch

The app is signed ad hoc (Apple Silicon needs that to run) but not notarised: macOS says it can't check the developer. Open it once from Finder with right-click › Open, or after the warning go to System Settings › Privacy & Security › "Open Anyway". Notarisation (the $99/year Apple Developer membership) is planned for later (SPEC.md).

## What to check on the first run

What was changed for macOS, and what could still be wrong:

- [x] **Packaging (`scripts/build-mac.sh`):** verified on Apple Silicon (`aarch64`) for both `--flavour plain` and `--flavour ai`. `Kalem.app` (and `Contents/MacOS/kalem-mcp` in `ai`) passes `codesign --verify --deep --strict` before DMG creation via `ditto` + `hdiutil create -srcfolder`, and the resulting `.dmg` passes `hdiutil verify`.
- [ ] **Window:** the red/yellow/green traffic lights sit at the top left, inside Kalem's own title bar (`traffic_light_position(12.0, 20.0)` with `72px` clearance; no Windows-style buttons on the right). Verify live vertical alignment and full-screen exit on macOS.
- [ ] **Copy and paste:** ⌘C, ⌘X, ⌘V and ⌘A work in the editor and in text fields (they go through the new Edit menu, which omits Undo/Redo so CodeMirror keeps ⌘Z/⇧⌘Z).
- [ ] **Quit saves:** type a sentence, press ⌘Q straight away, reopen: the sentence is there (Quit closes the window the way its close button does, so the page saves first).
- [x] **Shortcut labels** show ⌘ glyphs: verified in automated macOS tests (`e2e/app/platform.spec.ts`) for Contents (`⌘\`), Format menu (`⌘B`, `⇧⌘X`, `⌥⌘M`), and view tabs (`Meta+1`..).
- [ ] **Shortcuts work:** ⌘1–5 (views), ⌘\ (Contents), ⌘. (focus mode), ⌘, (Settings), ⌘B / ⌘I in the editor, ⌘Z / ⇧⌘Z (undo / redo).
- [ ] **"Never show marks"** (Settings › Writing): ⌥←/→ move by word, ⌘←/→ to the line's start / end, ⌥⌫ deletes a word.
- [ ] **External changes:** edit a scene's `.md` in TextEdit while Kalem has the project open: Kalem notices. (macOS reports files under `/private/…`; this was fixed for it.)
- [ ] **Glass theme** (Settings › Appearance): the window frosts with macOS vibrancy (`.transparent(true)` and AppKit main-thread dispatch verified in build; visually verify live frost on macOS).
- [ ] **Compile to PDF and EPUB**, with the default fonts and with a system font.
- [ ] **Fonts:** Settings › Writing lists your Mac's fonts.
- [ ] **AI flavour:** an API key is saved in the macOS Keychain (Keychain Access › "kalem-ai").
- [ ] **AI flavour, kalem-mcp:** `…/Kalem.app/Contents/MacOS/kalem-mcp` is bundled and signed in the AI build; verify Settings › AI reports it present and its snippet works in Claude Desktop.
- [ ] **iCloud Drive:** a project in iCloud Drive (or in `~/Documents` with iCloud's "Desktop & Documents" on) keeps its History outside the synced folder, like a Dropbox one.
- [ ] **Updates:** Settings › Updates says updates aren't available on this system yet (expected for now).

## Known gaps

- **Updates** are off on macOS until the release tool builds Mac updates (planned with the first Mac release).
- **Gates:** the automated tests run in Chromium, and the real smoke drives Windows only; on macOS the checklist above is the test. `e2e/app/platform.spec.ts` runs the mocked app as a Mac (⌘ labels, Meta hints, no window buttons), so the Mac look can't break unnoticed.

Closed in the second draft commit: `kalem-mcp` inside the AI `.app` (`src-tauri/tauri.ai.macos.conf.json`), iCloud Drive and `~/Library/CloudStorage` folders recognised as synced (by location), and screen-reader shortcut hints that say Meta+… on a Mac.

The full inventory of what assumes Windows, with file and line, priorities and suggested changes for macOS and Linux: [platform-inventory.md](platform-inventory.md) (2026-10-27).
