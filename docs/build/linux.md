# Building Kalem for Linux

Kalem ships two native Linux package formats for x86_64:

- **Debian / Ubuntu (`.deb`):** built on Ubuntu 24.04+ / Debian 13+ with `scripts/build-linux.sh` (so glibc stays compatible with Ubuntu 24.04+ and Debian 13+).
- **Arch Linux / Omarchy (`.pkg.tar.zst`):** built natively on Arch with `scripts/build-arch.sh` and `packaging/arch/PKGBUILD`.

There is no AppImage: native packages integrate cleanly with the system WebKitGTK and keep the AI edition's `/usr/bin/kalem-mcp` path stable across launches.

## Arch Linux / Omarchy

### One-time setup (Arch)

```sh
sudo pacman -S --needed base-devel webkit2gtk-4.1 gtk3 hicolor-icon-theme librsvg
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh    # then a new terminal
curl -fsSL https://bun.sh/install | bash
git clone https://github.com/kairxa/kalem.git && cd kalem && bun install
```

### Build (Arch)

```sh
scripts/build-arch.sh                  # the plain flavour
scripts/build-arch.sh --flavour ai     # the AI flavour (kalem-mcp beside kalem)
scripts/build-arch.sh --flavour both   # both, AI first
bun scripts/check-noai.ts --arch       # after both: no AI in the plain package, kalem-mcp only in the AI one
```

Outputs land in `src-tauri/target/flavours-arch/<plain|ai>/`: the loose binary (`kalem`, plus `kalem-mcp` for AI), `kalem[-ai]_<ver>_x86_64.pkg.tar.zst`, and `build-receipt.json`. `scripts/build-arch.sh` uses an isolated `makepkg.conf` (omitting workstation package lists and local packager settings) for clean release packages. For a personal local install, you can also build directly from the tracked `PKGBUILD` (this uses your local `/etc/makepkg.conf` flags):

```sh
cd packaging/arch && makepkg -si                  # plain
cd packaging/arch && KALEM_FLAVOUR=ai makepkg -si # AI flavour
```

### Install and run (Arch)

```sh
sudo pacman -U src-tauri/target/flavours-arch/plain/kalem_<ver>_x86_64.pkg.tar.zst
# or for the AI flavour:
sudo pacman -U src-tauri/target/flavours-arch/ai/kalem-ai_<ver>_x86_64.pkg.tar.zst
```

Kalem appears in the app launcher (`Office` / `WordProcessor`), and `kalem` runs it from a terminal. `kalem` and `kalem-ai` conflict with each other cleanly; `sudo pacman -R kalem` (or `kalem-ai`) removes it while leaving projects and settings untouched.

## Debian / Ubuntu

### One-time setup (Debian / Ubuntu)

```sh
sudo apt install build-essential curl file libwebkit2gtk-4.1-dev librsvg2-dev libayatana-appindicator3-dev libssl-dev
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh    # then a new terminal
curl -fsSL https://bun.sh/install | bash
git clone https://github.com/kairxa/kalem.git && cd kalem && bun install
```

### Build (Debian / Ubuntu)

```sh
scripts/build-linux.sh                  # the plain flavour
scripts/build-linux.sh --flavour ai     # the AI flavour (kalem-mcp beside kalem)
scripts/build-linux.sh --flavour both   # both, AI first
bun scripts/check-noai.ts --linux       # after both: no AI in the plain .deb, kalem-mcp only in the AI one
```

`scripts/build-linux.sh` refuses to run on non-Debian/Ubuntu hosts (such as Arch/Omarchy) so `.deb` packages are never accidentally linked against a newer rolling-release `glibc`. When building releases from an Arch workstation, run `build-linux` on an Ubuntu 24.04 / Debian 13 build host or through `gate.sh`'s optional remote build runner (`remote-build.conf`).

The files land in `src-tauri/target/flavours-linux/<plain|ai>/`: the binary and `kalem[-ai]_<ver>_amd64.deb`. `scripts/check-m1.sh --release` runs both Linux `.deb` and Arch `.pkg.tar.zst` (skipping Arch on non-Arch hosts).

### Install and run (Debian / Ubuntu)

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

- **Updates** are off on Linux, as on macOS, until the release tool builds them (update by installing the next `.deb` or `.pkg.tar.zst`).
- **Gates:** the automated tests run the page in Chromium, and the real smoke drives Windows only. `scripts/webkitgtk-probe.py` checks the page in WebKitGTK, and the checklist above is the test for the Linux app. The Linux `.deb` and Arch builds run in `scripts/check-m1.sh --release` only.
- **Only x86_64.** ARM64 Linux would need its own build.
