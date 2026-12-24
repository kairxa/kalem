# Pre-Release Hand QA Smoke Checklist (~10–15 min)

Run this on real hardware **before** `bun scripts/release-upload.ts ... --go` (automated E2E, chaos monkeys, and Rust durability/oracle tests already cover logic, layouts, and file formats; this checklist covers OS compositors, real WebViews, OS keychains, real installers, and external drawing/reading apps).

---

## 1. Windows Desktop (real installer & WebView2)

- [ ] **Install / upgrade:** Run `kalem_<version>_x64-setup.exe` (or upgrade from the previous release via **Settings › Updates**). App launches cleanly and reopens the last project.
- [ ] **Upgrade project safety:** Open a project created in the previous release — manuscript, Codex, Storyboard, and History load with zero warnings; type a sentence, wait for **Saved**, close, reopen, confirm edit persists.
- [ ] **OS compositor & DPI:** Toggle **Glass (Mica/Acrylic)**, Light, and Dark themes; drag across displays / check DPI scaling (100% / 125% / 150%) — titlebar controls and modals stay sharp with no clipping or flicker.
- [ ] **Windows locking & Research:** Open a Research attachment via **Open in its app** and **Show in folder** (Explorer selects the file); edit a scene while Explorer or another viewer has the folder open (no sharing-violation crash).
- [ ] **AI edition spot-check (`kalem-ai_<version>_x64-setup.exe`, if changed):** Save and reload an API key in Windows Credential Manager; verify `kalem-mcp.exe` starts cleanly. *(Confirm plain edition has zero AI UI and no `kalem-mcp.exe`.)*

## 2. External App Interop (bytes opened in real third-party apps)

- [ ] **Storyboard → Drawing App (PSD & PNG):** Export a chapter (**Layered PSD**) and a single page (**Rough overlay PNG**) from Storyboard. Open the `.psd` in **Clip Studio Paint / Krita / Photoshop** — confirm 300 DPI canvas, trim/safe guides, hidden `Underlay`, blue-pencil `Draft`, `Lines`, `Panel Frames`, and clean alpha.
- [ ] **Storyboard → Refresh roughs round-trip:** Save an edited page back as `p01.png` in the linked folder and run **Refresh roughs** — confirm finished art imports while Kalem's own `*-rough.png` / `.psd` exports are skipped.
- [ ] **Compile outputs:** Compile one **EPUB** and one **PDF**; open in a real reader/viewer (e.g., Thorium/Calibre/Edge) and spot-check typography, images, and TOC.

## 3. Android (real phone + landscape tablet)

- [ ] **Install & startup:** Sideload the signed APK (`kalem_<version>_arm64.apk`) on a real device (never uninstall `ink.kalem` on a user device without checking backups). Cold launch opens smoothly.
- [ ] **Phone writing & IME:** Open a scene, type with the virtual keyboard (EN + ID / autocorrect / emoji), test Android system **Back** gesture to dismiss sheets/menus cleanly, kill and relaunch — edit persists.
- [ ] **Android Share to drawing app:** Inside Sketch `⋯` → **Share page…** (Layered PSD & Rough overlay PNG) — share via Android chooser into **CSP Android / ibisPaint X / Krita Android** (confirm file opens without `FileProvider` permission errors).
- [ ] **Tablet landscape Comic Studio:** Open a comic project on a landscape tablet — verify side-by-side Storyboard + Script/Sketch panes, rotate portrait ↔ landscape, verify zero clipped top-bar buttons or stuck sheets.

## 4. Linux Desktop *(if shipping `.deb`)*

- [ ] **Install & launch:** Install `.deb` on a real Linux desktop, verify window chrome, fonts, compile PDF/EPUB, and clean shutdown.

## 5. Conditional Checks *(only when enabled in this release)*

### Kalem Sync (Desktop + Android)

- [ ] **Sign-up & recovery kit:** Create a Sync account on a clean test profile, confirm OS keychain persistence across restart, save the recovery kit PDF/file, and verify the kit banner clears after confirmation.
- [ ] **Second-device sync & offline recovery:** Sign in on a second device (desktop or Android) with the same account, join the test book, verify edits converge in both directions, toggle network offline/online, and confirm clean reconnect without duplicate scenes.
- [ ] **Invite / license code redeem:** Redeem a valid test code in **Settings › Sync** and verify account tier/status updates without restarting the app.
- [ ] **Account deletion:** Trigger **Delete account…** on the disposable test account — confirm the dialog explicitly warns that both synced copies and any linked Kalem Publish sites are deleted for good while local folders stay untouched, complete deletion, and verify local book files remain intact and both Sync and Publish report signed out.

### Kalem Publish (Desktop) *(requires `PUBLISH_ENV` enabled on `kalem-sync` and Kalem version `>= MIN_CLIENT` `0.1.0-beta.2`)*

- [ ] **Sync-federated sign-in (Path A):** While signed in to Kalem Sync, open **Compile › Publish online…** (or **Settings › Publish**) and confirm **Continue with your Kalem account** signs in via the Sync assertion exchange, persists across app restart via OS keychain, and shows no dead browser sign-in button.
- [ ] **Publish & weekly drop:** Create a site on `*.kalem.page`, publish one prose chapter, verify the live public page loads cleanly with expected typography/images and zero Codex/Research/draft leakage, then edit the chapter and run a follow-up release + **Undo release**.
- [ ] **Hosted quote card link:** From a published public prose chapter, open **Make quote card…**, opt in to **Share quote link**, open the generated `kalem.page/q/…` link in a real browser (verify chapter jump + OpenGraph card metadata), and revoke it under **Shared quote links**.
- [ ] **Unpublish & revocation (`401`) hygiene:** Unpublish the test site, confirm readers no longer see the live book, and revoke the Publish device (or sign out of Sync) — confirm desktop Publish clears its local session and returns to the signed-out state instead of serving stale cached account data.
