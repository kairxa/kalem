# Building Kalem for Linux

**Status (2026-10-27): builds and starts.** Both editions build on Linux (WSL included) as a `.deb`. Both open their window under WSLg and log only the expected "updates disabled" line. The checklist below is what a person still has to look at. There is no AppImage: the `.deb` is enough for now, and an AppImage runs from a temporary mount, so the AI edition's `kalem-mcp` path would change on every launch.

## One-time setup (Debian / Ubuntu)

```sh
sudo apt install build-essential curl file libwebkit2gtk-4.1-dev librsvg2-dev libayatana-appindicator3-dev libssl-dev
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh    # then a new terminal
curl -fsSL https://bun.sh/install | bash
git clone https://github.com/kairxa/kalem.git && cd kalem && bun install
```

## Build

```sh
scripts/build-linux.sh                  # the plain flavour
scripts/build-linux.sh --flavour ai     # the AI flavour (kalem-mcp beside kalem)
scripts/build-linux.sh --flavour both   # both, AI first
bun scripts/check-noai.ts --linux       # after both: no AI in the plain .deb, kalem-mcp only in the AI one
```

The files land in `src-tauri/target/flavours-linux/<plain|ai>/`: the binary and `kalem[-ai]_<ver>_amd64.deb`. A first build takes about 10 minutes per flavour. `scripts/check-m1.sh --release` runs both, with the check.

Sizes (first build): the plain binary is 48.1 MB and its `.deb` 22.2 MB; the AI `.deb` is 25.1 MB. A `.deb` uses the system's WebKitGTK.

## Install and run

`sudo apt install ./kalem_<ver>_amd64.deb`. Kalem appears in the app menu (Office / Productivity); `kalem` runs it from a terminal. The AI flavour also installs `/usr/bin/kalem-mcp`. `sudo apt remove kalem` (or `kalem-ai`) removes it; projects and settings stay.

## What to check on the first run

- [ ] **Window:** Kalem's own title bar with the minimise, maximise and close buttons on the right. Drag the bar to move, double-click it to maximise, and drag a window edge to resize.
- [ ] **Shortcut labels** say Ctrl (as on Windows), and the shortcuts work: Ctrl+1–5, Ctrl+\, Ctrl+., Ctrl+B / Ctrl+I.
- [ ] **Copy, cut and paste** in the editor and in text fields, to and from another app.
- [ ] **Quit saves:** type a sentence, close the window straight away, reopen: the sentence is there.
- [ ] **External changes:** edit a scene's `.md` in another editor while Kalem has the project open: Kalem notices.
- [ ] **Compile to PDF, DOCX and EPUB**, with the default fonts and with a system font.
- [ ] **Fonts:** Settings › Writing lists the system's fonts.
- [ ] **Drag and drop** in Contents and on the corkboard (WebKitGTK).
- [ ] **Glass theme:** no frosted window on Linux; the theme falls back to its opaque look.
- [ ] **AI flavour:** an API key is saved through the Secret Service (GNOME Keyring or KWallet). Without one, saving says so.
- [ ] **AI flavour, kalem-mcp:** Settings › AI shows `/usr/bin/kalem-mcp` as present, and its snippet works in Claude Desktop.
- [ ] **Updates:** Settings › Updates says updates aren't available on this system yet (expected for now).

## Known gaps

- **Updates** are off on Linux, as on macOS, until the release tool builds them (a `.deb` would be updated by downloading the next one, or later through an apt repository).
- **Gates:** the automated tests run the page in Chromium, and the real smoke drives Windows only. `scripts/webkitgtk-probe.py` checks the page in WebKitGTK, and the checklist above is the test for the Linux app. The Linux build runs in `scripts/check-m1.sh --release` only.
- **Only x86_64.** ARM64 Linux would need its own build.
