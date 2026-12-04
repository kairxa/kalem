# Kalem on Android phones and tablets

Status: **P4a go/no-go passed** (2026-11-22). The first APK ran on the user's phone. P4b completes build and gate
plumbing, with the signed install and Argon2id measurement still to run on the phone. Sync E2 comes first. The
P-steps fit between Sync's E-steps and never hold them up. This file is the source of truth for the track
(it replaces the session's working plan, which went through two skeptic rounds).

The request (the user, 2026-11-04): "Please queue mobile/tablet designs ya. We want to release it alongside Sync,
since I might want to dogfood it myself via web interface or even outright apk install via adb." Then: "If web app
brings storage complication, we don't have to ya. Apk adb should be ok." On the questions (same day): "Android 11
floor is ok. Increasing parity ok", and every other recommendation in §7 accepted.

## 1. Summary

1. Kalem for Android phones and tablets ships together with Kalem Sync: its own track inside M11's adjusted scope,
   in steps P0–P10. One APK serves both.
2. Dogfooding uses an APK on the user's own phone and tablet. No web client (that is the later step L1).
3. The APK reuses the Rust core and Sync's driver: the phone is one more native device.
4. Sync's E-steps never wait on mobile. Until P8, the gate's Android steps are advisory unless the change being
   gated touches an Android path (§5.6).
5. The user's own phone joins Sync's friends-only start once P8 passes; the desktop start doesn't wait. Before
   launch, only the user's devices get the APK (Q9).
6. The first phone set (§4.2) comes first, then parity grows step by step (P8a–P8f) until launch. A view not yet
   ported by launch says "Open this on your computer"; the user decides at P10 whether launch waits for it.
7. The Android edition is the plain edition, plus `sync` from P8. The AI edition for Android is P8f. Neither has
   the updater; a new-version notice (P9) links to the next APK.
8. Floor: Android 11 (minSdk 30), aarch64 only.
9. The phone layout is switched on by platform (`data-platform="android"`), not a `flags.ts` flag: flags never apply
   in production builds (flags.ts:6, :63), and both the e2e build and the APK are production builds.
10. Release APKs are signed by the user at a terminal; the password is never stored. Agents build unsigned and debug
    APKs only (§5.3).

## 2. The devices

| | Phone | Tablet |
|---|---|---|
| Model | Xiaomi 15T Pro | Samsung Galaxy Tab S8+ |
| Android | launched on HyperOS 2 (Android 15); HyperOS 3 (Android 16) since | launched on Android 12; One UI 8 (Android 16), its last major update |
| RAM | 12 GB | 8 GB (unverified) |
| Screen | 6.83 in, 1280 × 2772 (493 × 1067 CSS px, measured) | 12.4 in, 2800 × 1752 (825 × 1318 CSS px, measured) |
| Keyboard | on-screen | the keyboard cover (hardware keys) |

What follows from them:
- **The phone is all on-screen keyboard:** the keyboard inset, the IME, and saving mid-composition (§5.4, §5.5) are
  the core of P5, not edge cases. Test with the keyboard the user actually uses.
- **The tablet is mostly landscape with keys.** Measured at the user's display size, it is 1318 px wide in
  landscape, above 1180, so it gets the near-desktop layout (margin included), and 825 px in portrait, the tablet
  set (Notes as a sheet). Keyboard shortcuts work as on the desktop; Samsung DeX can
  resize the window, so layouts must follow resizes (a P7 device check).
- **HyperOS kills background apps hard.** The hide flush (§5.5) is the defence; P5's force-stop test stands in for it.
- **HyperOS's USB installs:** `adb install` is refused (INSTALL_FAILED_USER_RESTRICTED) unless Developer options ›
  "Install via USB" is on, which asks for a Mi account sign-in (known MIUI behaviour; check at P4).
- **Neither device is a low-end phone.** The Argon2id timing on one (docs/sync.md E1, "still open") stays open:
  the 15T Pro's figure is recorded at P4 as a flagship figure, not the floor.

## 3. What changes in earlier decisions

### 3.1 In kalem (P0, one docs commit)

| Where | Says now | After |
|---|---|---|
| SPEC.md:10 | "Desktop first … Keep the architecture ready for mobile later" | Desktop first. Android phones and tablets are planned to ship with Kalem Sync (pending P4, docs/mobile.md). iOS later. |
| SPEC.md:182 | "Mobile apps and Scapple integration" left out | Only Scapple stays here. |
| SPEC.md:150-154 | Web app "later, after Kalem Sync" | Unchanged (the user, 2026-11-04). |
| FEATURES.md backlog | "Android first (Syncthing), iOS with Kalem Sync" | Planned: Android through Kalem Sync, in app-private storage, as an APK (docs/mobile.md). iOS stays in the backlog with the Mac. |
| FEATURES.md M11 row, ARCHITECTURE.md milestone table | no mobile | M11 gains "with Android (P-steps, docs/mobile.md)". |
| ARCHITECTURE.md §14 #5 | "mobile later mostly via Syncthing" | A new §14 entry (#61) replaces that clause: mobile syncs through Kalem Sync from app-private storage; the phone layout is switched on by platform; Auto Backup off; release APKs signed by hand; Android 11 floor; pending P4. |
| ARCHITECTURE.md:10, :138 | `ProjectFs` is the only mobile preparation | Still enough: app-private storage is a real path, so `StdFs` and git2 work there. No SAF in v1. |
| docs/sync.md E1 row | "Still open: the low-end-phone timing" | P4 records the 15T Pro's figure as a flagship figure; the low-end item stays open. |
| docs/sync.md E4, E7 rows | E4 "Desktop"; E7 "two machines" | E4 stays desktop-only (P8 adds Android); E7 becomes "two machines and a phone". |
| CLAUDE.md "Branches and releases" | "a small runtime flag for half-done UI" | Add: until launch, phone and tablet UI is switched on by platform (`data-platform="android"`), not a flag; release APKs are signed by the user at a terminal. |
| CLAUDE.md "Gates" | no Android steps | Added at P4: the Android steps, when they count (§5.6), and their measured times. |
| CLAUDE.md "Disk space" | one target dir, all in the WSL image | Added at P3: the Android toolchain, its cargo target, and every Gradle output live on the D: VHDX; no Android build runs without it. |
| CLAUDE.md (new, at P4) | nothing on devices | The adb rule for agents (§4.4). |
| Guide scene 12 (`12-your-files.md:3-5`) | "a plain folder on your computer … Dropbox, OneDrive, Google Drive, and Syncthing" | Android wording at P6/P8 (§5.7). |
| README.md:3, docs/launch/pitch.md:15 | mobile "in the backlog"; Sync "works on iPhone" | At launch (P10): "Android phones and tablets"; drop "iPhone". |
| kalem-site `src/note/{en,id}.md:11` | "I plan to have Android and iOS versions as well" | The user's own voice: the user rewords it at launch. |
| src-tauri/tauri.conf.json:20-21 | `minWidth` 720 | Unchanged; Android ignores it. |

### 3.2 kalem-sync (sent 2026-11-04; its DECISIONS wins there)

Sent: Android at launch as a native client through the Rust exit door (no CORS, `platform: android` already in
the enum), pending P4; the trial device count; a sideloaded APK has no updater; phones reconnect on every return
to the foreground; the challenge page in the system browser; the native Argon2id figure; the E1/E7 rows; store
builds can't link to checkout. Its answers (2026-11-04):
- **Dogfood on months codes:** a months code grants paid time and paid limits (10 devices); only a trial code
  grants trial limits.
- **Reconnects:** the live channel caps each device at 30 sockets an hour and 200 a UTC day (kalem-sync PLAN:953);
  past that, the ticket gets `429` with Retry-After and the client polls. So on resume the phone catches up with
  one `/changes` call and opens the socket only after about 10 s in the foreground (P8). H8's load script gets a
  phone profile, measured at H8b, before any cap moves.
- **`426`:** no server field; the app shows its own "download from kalem.ink" link (the URL is fixed). A
  per-platform `minClient` is a `/meta` shape change, on H9's freeze list.
- **Trial devices:** 3 goes into H8a's docs pass, before launch (no notice due); kalem-sync confirms the number with
  the user.
- The platform line, the challenge flow, the Argon2id figure, and the E1/E7 rows go into the same docs pass.

**For kalem-reports (before P6):** accept `os: "android"` and an Android `osVersion`; the schema allows only
`z.enum(['windows', 'macos', 'linux'])` today (kalem-reports/src/report.ts:21). Not sent yet.

## 4. The dogfood path

### 4.1 Installing
- `scripts/build-android.sh` makes an unsigned release APK for aarch64; the user signs it with
  `scripts/sign-android.sh` (§5.3). The same APK goes on the phone and the tablet.
- **Two ways onto the device:**
  - `adb install -r` (keeps app data). From WSL: Windows `adb.exe` through interop (`adb.exe install -r "$(wslpath -w <apk>)"`),
    or wireless debugging (`adb pair`, then `adb connect`). Linux adb over USB would need usbipd-win (not installed).
    Needs Developer options, which the user turns on for a device session and off after (Q11). Turning them off
    resets the switches inside (USB debugging, HyperOS's "Install via USB"), so each session turns those on again.
  - **Without Developer options:** copy the signed APK to the device and tap it (allow "install unknown apps" for
    the file app once). Updates keep data while the certificate matches. Whether Indonesia's developer verification
    (enforced since 2026-09-30) covers a direct file install is unverified: the guide names seven participating
    stores; the FAQ says unregistered apps install "when the advanced flow is enabled or by using ADB" (2026-03-25).
    P4 tries it once.
- Google's developer-verification FAQ (fetched 2026-11-04): "Apps installed using ADB won't require verification"
  (2025-09-11); the advanced flow's wait "does not apply to ADB installs" (2026-03-23).
- No `tauri android dev`: it needs a dev server the phone reaches over Wi-Fi (`--host`). We build and install.

### 4.2 What it needs from Sync
- **App side:** E2 (the engine), E3 (the hosted client), E4 (the driver, Settings › Sync, the status line, the
  keychain seam, device-id binding). One request to E4's author, not a wait: keep key storage behind one seam, so
  P8 plugs in Android's.
- **Streaming before P8:** Sync E3 holds whole objects in memory on desktop (about 0.5 GB peak at the paid cap,
  `docs/sync-e3.md` D4.9, U-new-2). Before the phone syncs, one job builds streaming seal, streaming open, a
  streaming apply, and the spool together, so a 200 MB file never sits whole in memory on phones. E3 names it here;
  the E-steps schedule it.
- **Server side:** H8b, production with payments off, on codes. P8 waits for it.
- **If H8b slips:** own storage (E5, S3 or WebDAV) gives the same loop; that would pull E5 forward (the E-steps'
  call).

### 4.3 What can be dogfooded before Sync
1. **From P2:** the design directions as private claude.ai pages; the mock build on the phone through Chrome
   DevTools port forwarding (`localhost`, a secure context; nothing listens on Wi-Fi). The mock keeps nothing after the tab closes.
2. **From P4:** the APK: the guide, new projects, saves, History checkpoints, a force-stop. **Practice text only:**
   the phone's copy is the only copy, and uninstalling deletes it. Auto Backup is off, and v1 has no export.
3. **From P5 to P7:** the phone and tablet layouts, in the same APK.
4. **Test copies of a real project** only in the debug build (`ink.kalem.debug`: `adb push`, then `run-as`), for
   size and data checks. A debug build compiles dependencies at opt-level 1 (Cargo.toml:18-20), so speed figures
   come from the release APK only.
5. **From P8:** the real loop: write on the phone, and it syncs.

### 4.4 Agents and the user's own devices (the adb rule)
The devices are the user's personal phone and tablet. Agents may only:
- `install`, `uninstall`, `shell am`, `shell pm`, `shell pidof`, `shell dumpsys package`, and `shell bmgr` on
  `ink.kalem` and `ink.kalem.debug`; `run-as ink.kalem.debug`;
- read the log only as Kalem's own: `logcat --pid=$(adb shell pidof ink.kalem)` or Kalem's tag filter; a canary
  check greps for its marker and prints only a count;
- uninstall `ink.kalem` (which deletes its projects) only with the user's OK in that session.

Never: an unfiltered `logcat`, `screencap` or `screenrecord`, `pull`, anything under `/sdcard`, another app's
package or data, `adb backup`, or a system setting. Device logs land in the session scratchpad and go when the step
ends. Agents don't keep wireless debugging paired between sessions; the user plugs in or pairs for a device session.
The adb keys live in `ANDROID_USER_HOME` on the VHDX.

### 4.5 What needs the user's hands
Agents install and check `ink.kalem.debug`; everything on the release package `ink.kalem` (which only the user can
sign) is the user's. Rough time per step, by the user: P3 about 30 min (Windows admin: attach the VHDX, the logon
task); P4 about 30 min (sign, install, the first checks); P5 about 45 min (keyboard, IME, Back, force-stop); P6 and
P7 about 30 min each; P8 about 1 h (convergence, airplane mode, a reinstall); P9 about 15 min; each parity step
about 20 min. Estimates; each step records the real figure.

## 5. Design: phone and tablet

### 5.1 Starting point
- Nothing has been laid out below 720 px (tauri.conf.json:20); every Playwright project runs at 1440 × 900.
- `src/` has no touch, `dvh`, safe-area, or `visibilitychange` code; the viewport meta is plain (index.html:7).
- P4b sets `<html data-platform="android">` from the WebView user agent. In P5, phone and tablet layout
  rules use that attribute, including which title-bar controls are available.

### 5.2 Which views first, then parity
- **Phone, first set (shorter side under 600 px, Android's smallest-width rule, so a phone on its side stays a
  phone: the 15T Pro is 1067 × 493 in landscape), in order:**
  1. Write, with a touch exit from focus mode.
  2. Contents as a sheet: open, new scene, rename, status.
  3. Notes as a sheet: synopsis, comments (read, resolve, add from a selection), footnotes.
  4. The Codex card, by tap.
  5. Saved (and, from P8, Sync) state, always visible.
  6. A Settings subset: theme, text size, Help, About, and Report (from P6); Sync from P8.
  7. Search, if time allows.
- **Tablet (shorter side 600 px or more; the same APK):** portrait gets the phone set plus the Corkboard (it already reflows),
  Names, Plan, the Plot grid (#49: tap a card to inspect it, Open in Write from the margin; 44 px targets), and a read-only History. Landscape wider than 1180 px is close to today's desktop, margin included.
  On Android at 1180 px or less, Notes become the sheet (today the margin disappears at that width,
  Write.svelte:711-725). Narrow desktop windows keep today's behaviour (desktop tests pin 1093–1180 px).
- **Parity, after P8 (P8a–P8f, in this order unless the user reorders):**
  - **P8a History and conflicts:** History restore and the Conflicts merge on touch. First, because Sync makes
    conflicts happen on the phone.
  - **P8b Outliner and Plot:** touch versions (drag handles, a tap path for double-click, §5.3).
  - **P8c Research:** viewing images and PDFs (pdf.js already renders on both desktop webviews), adding a file
    through Android's picker, and web clips (TLS through webpki roots, on since P4).
  - **P8d Files:** Compile and Import through Android's file picker and share sheet (single documents, not folders;
    the dialog plugin "does not support folder picker" on Android), and `.zip` import and export. Typst adds about
    39 MB to the APK: P8d measures it and decides whether PDF ships in the APK.
  - **P8e The rest of the desk:** the Family panel, Names on the phone, all of Settings › General.
  - **P8f The AI edition for Android:** a second APK (`--features ai,sync`), with the cloud providers and
    OpenRouter sign-in through the system browser, keys in P8's Android key storage, Ollama or your own endpoint on
    another machine (so the "local, never asks" rule doesn't apply: it isn't this device). No kalem-mcp (a desktop
    stdio server). The APK scan (P9) proves the plain APK stays AI-free.
- **Never on Android:** "Show in folder" and the system-font list (no Android path), and kalem-mcp.
- Until a view's parity step lands, it shows one line: "Open this on your computer".

### 5.3 Touch
- **Hit areas:** many controls are under WCAG 2.2's 24 × 24 (the binder "⋯" is 22 × 20, Binder.svelte:705-718). On
  Android every control gets a 44 px hit area by padding or `::before`, and every "⋯" shows all the time. Drawn
  sizes don't change.
- **Drag:** `sortable.ts` and `gridDrag.ts` lose the gesture to scrolling (`pointercancel`, sortable.ts:149). A drag
  handle with `touch-action: none` on the handle only, or long-press to lift. Alt+↑/↓ stays for keyboards.
- **A tap path for double-click and hover-only actions:** card open (board/Card.svelte:135), outliner edit
  (Outliner.svelte:354), the plot card (plot/grid/Card.svelte:91); the Codex `hoverTooltip` (extensions/codex.ts:274-293);
  comment actions at `opacity: 0` (CommentNote.svelte:186-201).
- **Long-press** opens row and card menus. The editor keeps Android's selection menu; Kalem's items move to the
  format strip or bubble.
- **Focus mode:** Esc and Ctrl+. leave it (App.svelte:343-351), and the exit hint is text (Write.svelte:530):
  without keys it is a trap. A real exit button, and top padding that allows for the keyboard (today `30vh`).
- **Back:** registering Tauri's `onBackButtonPress` takes over Android's default ("the app no longer navigates back
  or closes on its own"). So the listener is registered only while a sheet, drawer, or focus mode is open, and
  unregistered otherwise: Back closes the top layer, then leaves focus mode, and at rest Android's own Back sends
  the app to the background (never `exit()`, which races the hide flush). `allow-register-listener` is already
  granted. A phone test and a device check: Back at rest backgrounds the app, and the hide flush still runs.
- **The format bubble and Android's selection bar** probably sit in the same spot (unverified); each direction
  gives its answer (the bubble below the selection, FormatBubble.svelte:10, or a strip above the keyboard).

### 5.4 The keyboard
- The app's height is `100vh` (App.svelte:545; Write.svelte:669; Research.svelte:202).
- In Chrome the browser, the keyboard shrinks only the visual viewport (since Chrome 108); in an app WebView the
  activity's soft-input mode decides (unverified for Android System WebView). With targetSdk 35 or later,
  edge-to-edge is enforced and `adjustResize` no longer resizes the window, so `dvh`, `interactive-widget`, and a
  `visualViewport` listener may all stay put.
- **The expected path:** a small native IME-inset bridge (Kotlin in MainActivity) that passes the keyboard's inset
  in as `--kb`; Android 11 is where the IME insets API arrived, one reason for the floor. That Kotlin makes P5 an
  Android-path change. P4 records the targetSdk Tauri's template uses.
- Shortcut hints live only in `title` tooltips, which touch never shows; with the tablet's keys, the Ctrl labels
  stay as they are.

### 5.4a System bars and display cutouts (updated 2026-12-04)
- **Seamless themed status bar.** The Android status bar (clock, notifications, battery) stays visible and is painted
  with Kalem's `--bg-rail` surface color so the cutout band blends seamlessly into the mobile header instead of leaving
  a blank pinhole strip. `MainActivity` sets `LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS`, shows
  `WindowInsetsCompat.Type.statusBars()`, sets `isAppearanceLightStatusBars` / `isAppearanceLightNavigationBars` from
  the resolved rail color's luminance, and applies `statusBars() | displayCutout() | navigationBars() | ime()` padding
  on `android.R.id.content` (returning `WindowInsetsCompat.CONSUMED` to avoid One UI double-padding).
- **Theme sync bridge.** `MainActivity` registers an origin-scoped AndroidX `WebViewCompat.addWebMessageListener`
  (`KalemAndroidChrome`, restricted to `https://tauri.localhost` and `http://tauri.localhost` and `isMainFrame`). Both
  `public/theme-boot.js` (first paint) and `src/lib/themes/apply.ts` (live theme switches) resolve the painted rail
  color and WCAG luminance and post `{ argb, lightIcons }` so native bars match the active theme without cold-start
  flash. `MainActivity` re-applies system bar styling in `onResume()` and `onWindowFocusChanged(true)`.
- **Foldables:** on Android the status bar is always at the top, folded or open, so nothing changes.

### 5.5 IME and saving
- **The seam is Kalem's own flag:** `compositionstart`/`compositionend` on `contentDOM` set it (codemirror.ts:25-28);
  a flush is skipped while `this.composing || view.composing` (editorSession.svelte.ts:422-426, :440).
- **CodeMirror's fix doesn't reach it:** CodeMirror works around Chrome Android skipping `compositionend` only for
  its own `view.composing`. A missed end leaves Kalem's flag set and saves stall. And a skipped flush doesn't
  reschedule: only `setComposing(false)` does.
- **The fix (P5, Android only):** trust `view.composing` alone, and retry a skipped flush on a short held timer
  (`later()`) until it clears. The hide flush calls `flush(id, { force: true })`.
- **Saves today:** a 1 s debounce (2 s cap), on doc switch, on blur, and on close; stats rows of earlier minutes go
  with each write; closing writes the current minute's row and takes a `close` checkpoint; the desktop takes a
  `blur` checkpoint 60 s after blur. Android may kill the app before any of these.
- **P5's hide flush:** on `visibilitychange`/`pagehide`, the page force-flushes drafts, then calls a new Rust
  command, `project_flush`: the pending stats row, and a checkpoint if anything changed. It doesn't close the project.
- **Device tests:** edit, switch away, force-stop, reopen: the text is there, History shows the checkpoint, and the
  stats CSV has the minute. Text saves within 2 s after a stalled composition. Smart dashes and quotes skip during
  composition. A keyboard may "correct" Codex names despite `autocorrect: 'off'`: a Help tip first, a per-project
  "spellcheck off" only if the test shows harm.

### 5.6 The process: a brief, three directions, the user picks
Mobile's design files live in `design/mobile/`, not `design-demos/` (an input of the e2e step: each design commit
there would rerun the 16-minute e2e and hold the gate lock E2 needs).
1. **The brief (P1):** `design/mobile/MOBILE-SPEC.md`, shaped like `design-demos/DESIGN-SPEC.md`, with the same
   "Lantern Ferry" sample. Canvases: 360 × 800 (the floor); 412 × 839 (the e2e phone, Playwright's Pixel 7); the
   15T Pro and the Tab S8+ at the widths P1 measures, both orientations. States: write at rest, with the keyboard
   up, Contents, Notes, the Codex card, focus mode and its exit, Back from each sheet, the tablet's Corkboard, and
   the tablet with its keys in landscape. Constraints: Utsuwa tokens, serif prose, vermilion comments, the spine as
   wayfinding (design-demos/direction-approved.md:24-29); the copy voice (no "quiet" or "calm"; Indonesian
   santai-rapi). And the platform text mechanism (§5.7).
2. **Three directions (P2):** self-contained HTML in `design/mobile/`, screenshots in `design/mobile/shots/`.
   - **A, "Spine at the thumb":** the spine becomes a bottom bar; Contents and Notes are bottom sheets.
   - **B, "Edge drawers":** no fixed chrome; Contents swipes in from the left, the margin from the right; one thin
     top line holds the title, Saved, and the view.
   - **C, "Marginalia under the line":** notes fold open under their paragraph; a format strip above the keyboard.
   - Each shows its answer for formatting on touch, Notes without the margin, and Back.
3. **The user picks** on the phone and the tablet, from private claude.ai pages (2026-11-04); the pick goes into
   `design/mobile/direction-mobile-approved.md`.
4. **Build it** (P5–P7), then score it with `kalem-design-review`, which gains phone and tablet rows reading that
   file. The bar: nothing fatal.

### 5.7 Help and the guide on Android
- Help and the guide follow the features on Android too (CLAUDE.md), in both languages. Today each holds one text
  per language (`entries.json`; the guide's `include_str!` per language), with no platform variants.
- **P1's brief and P6's scope** add a platform text mechanism: variant answers in `entries.json` and variant scene
  texts keyed by platform, chosen at build time for the guide.
- **`GUIDE_VERSION`:** Android-only wording must not rebuild every desktop's practised copy, so the stamp becomes
  per platform (`android-<n>` on Android; P6 decides the exact form).
- **Before P6,** the guide on the phone still says "a plain folder on your computer": accepted, since only the
  user's devices have the APK. P5's Android-only controls (the focus exit, Back) get their Help and guide wording in
  P6, the first step whose Help walk runs on the phone.

## 6. Engineering steps

### 6.1 The P-steps, between the E-steps

The order: E2, with P0, P1, and P2 alongside; E3, with P3 and P4 between its gates; E4, with P5, P6, and P7 between
its gates; then P8 (after E4 and H8b) → P8a–P8f, E5, and E6 → P9 → E7 with the phone → launch (P10). Mobile work
never runs while a gate runs. Every P-step's done-check includes a required `cargo clippy (Android)` PASS on its own
tree (`--android`, §6.6), so Android breaks from E-steps surface at the next P-step at the latest.

| Step | When | Scope | Done when (each check can fail) |
|---|---|---|---|
| P0 Decisions | alongside E2 | The §3.1 edits worded "planned, pending P4", the new §14 entry, P-rows in docs/sync.md | The docs-only gate passes. `git grep -n "mostly via Syncthing" docs/` finds the clause only in #5, marked superseded by #61. |
| P1 Brief | alongside E2 | `design/mobile/MOBILE-SPEC.md` (§5.6), with the devices' measured widths and the platform text mechanism (§5.7) | The user approves it. |
| P2 Three directions | alongside E2 or E3 | HTML demos, screenshots, a preview on the phone | The user picks one; `direction-mobile-approved.md` exists. |
| P3 Toolchain | between E3's gates | The D: VHDX and §6.2 | Neither `df --output=used /` nor the size of the WSL image file (`ext4.vhdx`, read on Windows) grows by more than 1 GB across P3 and P4's first build. `adb.exe devices` lists the phone. `disk-guard.sh` refuses an Android build with the VHDX detached (tried once). Two `--fast` runs, one attached and one detached, reuse every non-Android step. |
| P4 First APK (go/no-go passed, phone follow-ups open) | after P3, between E3 or E4 gates; E4 doesn't wait | **Seams:** `#[cfg_attr(mobile, tauri::mobile_entry_point)]` (lib.rs:31); single-instance, window-state, and the updater on desktop only (lib.rs:36-54); setup builds the main window everywhere (`"create": false`, lib.rs:94-127), and only the profile `data_directory`, `background_color`, `set_background_color` (Android: unsupported), and the Windows and macOS blocks become desktop-only; capabilities split by platform. **Project:** `tauri android init --skip-targets-install` (then `rustup target add aarch64-linux-android` alone), committed without secrets or build output; projects in `<app_local_data_dir>/projects/`; Welcome without the folder dialog; minSdk 30; `bundle.android.versionCode` set per release (the default ignores the pre-release part, so alpha.4 and alpha.5 would share one code); a start-up line when the WebView's major version is below 126 asking to update Android System WebView (CodeMirror's EditContext path needs 126; this keeps the contenteditable path out of the test matrix). **Scripts:** `build-android.sh` (unsigned release APK and debug APK, no `sync` feature until P8, web build to `dist-android/`), `sign-android.sh` (§6.3). **Network:** web clips off; TLS roots from webpki-roots (the platform verifier panics until set up over JNI); `android` in `platform.ts` and `ReportOs`, Report hidden until P6. **Also:** Auto Backup off (§6.3), the Gradle pins (§6.3), the Android gate steps and guards (§6.6), `.gitignore` for `dist-android/` and every in-repo Gradle or Tauri output | On the phone: the guide opens, a scene saves and survives a force-stop, and History makes a checkpoint. The engine's Argon2id timing test (contract_vectors.rs:924), cross-built in release and run over `adb shell`, gives a figure; docs/sync.md E1 records it as the flagship figure. The backup check passes on the merged manifest and the built APK, and fails on a planted `allowBackup="true"` (self-test). After `build-android.sh`, `git status --porcelain` is empty. `android gradle` passes after `git clean -fdX src-tauri/gen/android`. An E-style commit on top of an unpushed P-step commit, with the disk detached, still ends PASS. A tap-to-install of the signed APK is tried once (§4.1). The Android steps' cold and incremental times go into CLAUDE.md. The gate passes, long path included (lib.rs, the Cargo files, tauri.conf.json, and capabilities/ are BUILD_PATHS). |
| P5 Layout and input base | after the P2 pick and P4; between E4's gates | `data-platform="android"`. The phone and tablet shell, sheets, and touch helpers in chunks only Android loads (as `platform-mac.ts` is only loaded on a Mac, main.ts:18-22). `dvh`, `interactive-widget`, the IME-inset bridge (§5.4), safe areas, hit areas, Back (§5.3), the hide flush and `project_flush` (§5.5), and the IME fix. The `phone`, `tablet`, and `tablet-landscape` Playwright projects, wired into the gate (§6.6) | A phone test proves the phone shell renders in the e2e production build; a chromium test at 720 × 480 proves it doesn't there. `e2e/__screenshots__/app` and `/ai` are untouched, and `e2e/meta/rebaselines.ts` gains no desktop entry. The desktop startup set (the `bundle` step) grows by less than STARTUP_JUMP (16,384 B) across P5 and P6 together. The new tests pass burn-in; the e2e step grows by at most 3 min (measured). On the device: the keyboard never covers the caret line; Back closes a sheet, then leaves focus mode, and at rest backgrounds the app; text saves within 2 s after a stalled composition; after a force-stop, History shows the hide checkpoint. |
| P6 Phone views, first set | after P5; between E4's gates | The §5.2 phone set (Sync excepted) and "Open this on your computer". Report on once kalem-reports accepts `android`. Help and the guide in both languages with the platform text mechanism (§5.7); phone places in `show.ts` (desktop-only places marked so); the guide stamp per platform. The help walk moves into a shared helper in `e2e/helpers/`, used by `e2e/app/help.spec.ts` and a new `e2e/phone/help.spec.ts` | The phone walk visits every entry with a `show` and fails if its count differs from `entries.json`; a desktop-only place shows "Open this on your computer". A desktop guide copy is not rebuilt by the Android wording (a Rust test). The gate passes. A report from the phone gets a 2xx from kalem-reports. `kalem-design-review` shows nothing fatal. |
| P7 Tablet | after P6 | The portrait set, touch drag, the Notes sheet on Android at 1180 px or less, the landscape-with-keys layout. Help and the guide for what changed | The same checks on both tablet projects. Desktop tests at 1093–1180 px pass unchanged. On the Tab S8+: a drag reorders a scene; the shortcuts work from the keyboard cover; a DeX window resize keeps the layout whole. |
| P8 Android sync | after E4 and H8b (or E5, §4.2) | `build-android.sh` turns `sync` on. **Keys:** `android-native-keyring-store` as a direct `[target.'cfg(target_os = "android")'.dependencies]` entry with `keyring_core::set_default_store` on Android (never keyring's `cli` feature, which adds desktop stores to the shipped Windows and Linux graphs); or a file sealed by an Android Keystore key. Its JNI setup is unverified. **Flow:** the system browser for the challenge, polling again on resume (no Android opener exists today, commands/ai/mod.rs:33); upload on hide; on resume one `/changes` catch-up, and the live socket only after ~10 s in the foreground (§3.2); the `426` line with its own download link; `Kalem-Client: kalem/<v> (android)`. Settings › Sync on the phone. Help and the guide for Sync on the phone, scene 12's Android wording | The desktop and the phone converge on months codes. A force-stop mid-upload loses nothing; airplane mode, then back, converges. The canary on the device (count only, §4.4): no marker in Kalem's log, the keystore alias names, the challenge URL, or traffic at a fake server. The exit-door gate covers `cfg(target_os = "android")` code. The Windows and Linux graphs gain no crate (a guard). A reinstall gets a new device id. A day of normal use stays under 200 sockets (counted). From here on, the Android steps are required in every gate (§6.6). |
| P8a–P8f Parity | after P8; around E5–E7 | §5.2's parity list, one step each, each with its Help and guide changes and phone or tablet tests | Each step's own checks plus the gate; the view no longer says "Open this on your computer". P8f: the AI APK installs over the plain one with the same key and keeps the projects, and the plain APK's scan (P9) still passes. |
| P9 Release plumbing | before E7 | `build-android` and `no-AI gate (APK)` steps in `--release` (check-noai.ts gains an APK mode; the APK is unsigned or on a throwaway key). The new-version notice and the manifest's Android entry (§6.4). Package registration (Q9) | A `--release` run builds and scans the APK; the scan fails on a planted AI marker (self-test). A user-signed build installed over the last one keeps the projects. Against a local fake server with a newer manifest, the notice shows and its link answers 200. The Windows updater still reads a manifest that holds the Android entry (a test). |
| E7 + phone | E7 | A week on two machines and the phone | As E7, with the phone. |
| P10 Launch | with H9 and W3 | The APK on `dl.kalem.ink`; `build-android.sh` joins `release.ts` when the no-sync guard retires with Sync's launch; the README, pitch, and site wording. The user decides whether launch waits for an unfinished parity step | The launch notes name Android. `ink.kalem` is registered with the release key. The live manifest's Android link answers 200. The user has reworded the site note. |

**If P4 fails:**
- **libgit2 won't build with the NDK:** History off on Android, as real work: git2 is a required dependency
  (src-tauri/Cargo.toml:66) used all through the core, so git2 and `core::git` move behind a feature (a Cargo change,
  the long gate path). The desktop keeps History for whatever arrives from the phone.
- **ring won't build:** no TLS at all (web clips, Report, Sync's HTTP, and the live socket all use rustls with ring).
  Stop and decide with the user.

### 6.2 Toolchain and disk
- **Measured 2026-11-04:** `df /` 109 GB used of 1007 GB; C: 73 GB free; the WSL image 153.8 GB (it never shrinks);
  D: 3.2 TB free; `src-tauri/target` 12 GB against disk-guard's 15 GB cap.
- **Estimated, about 6–10 GB:** NDK r30 (a 739 MB zip, 2–3 GB unpacked), SDK parts (0.5–0.8 GB), a headless JDK
  (0.2–0.4 GB), Gradle caches (1–2 GB), the aarch64 cargo target (about 1.2 GB release, several GB debug).
- **On the D: VHDX** (ext4, `wsl --mount --vhd`): `ANDROID_HOME`, `NDK_HOME`, `JAVA_HOME`, `GRADLE_USER_HOME`,
  `ANDROID_USER_HOME` (the debug key and the adb keys); the Android `CARGO_TARGET_DIR`; every Gradle project's build
  dir (the tauri-android, dialog, and fs modules have theirs inside `~/.cargo/registry`, so the root
  `build.gradle.kts` sets `layout.buildDirectory` in `allprojects`); Gradle's project cache
  (`--project-cache-dir`). The app module's build dir stays at its default path as a symlink to the VHDX, since the
  Tauri CLI looks for the APK under `app/build/outputs/apk/` (or `build-android.sh` calls Gradle directly).
- **Every download goes straight onto the VHDX** (the NDK zip, SDK archives): `/tmp` is on the WSL image, and freed
  blocks stay allocated there.
- **Set only inside `build-android.sh` and the Android gate steps, never in the shell profile:** a global
  `CARGO_TARGET_DIR` would move every desktop cargo step, and the shared env id hashes every `CARGO_*` variable and
  `command -v java` (check-m1.sh:421-428).
- **Stays in the WSL image (accepted):** the `aarch64-linux-android` rustup target (about 0.15 GB); the shared cargo
  registry and the `.tauri` copies plugin build scripts put there; the `gen/android` sources and `jniLibs`. The size
  check repeats after each P-step's builds.
- **One Rust target:** every build passes `--target aarch64 --apk` (Tauri builds every target by default).
- **Mounting** needs Windows admin, and `wsl --shutdown` detaches the disk, so it is attached again after each
  reboot: by hand, or by a Windows logon task with the highest privileges (unverified).
- **disk-guard learns about the VHDX:** it refuses an Android build when the disk isn't attached and never lets one
  fall back to `src-tauri/target`.
- On Windows only `adb.exe`, kept on D:. No emulator. No build trees on `/mnt/d` (slow 9p).
- **As built (P3, 2026-11-22):** the disk is `D:\KalemAndroid\kalem-android2.vhdx` (expandable, 128 GB maximum),
  ext4 labelled `kalem-android`, mounted at `/mnt/kalem-android`. `wsl --mount --name` failed on this machine (the
  first disk's format met four writes refused by the host, `0xc00000a1`, and the named mount then left WSL holding a
  disk it couldn't mount), so the Windows logon task "Kalem Android disk" attaches the file **bare**
  (`wsl --mount --vhd … --bare`, highest privileges), and an `/etc/fstab` line (`LABEL=kalem-android`, `nofail`,
  `x-systemd.automount`) mounts it whenever it's attached; a missing disk never blocks WSL's start. On it: Temurin
  21.0.13.1 (`jdk/`), `sdk/` (cmdline-tools 23.0 as `latest`, platform-tools 37.0.3, `platforms;android-36`,
  `build-tools;36.1.0`, `ndk/30.0.16248370` = r30), `gradle-home/`, `android-user-home/`, `cargo-target/`: 3.4 GB.
  The archives were downloaded to `D:\KalemAndroid\downloads` and checked against their published checksums.
  `adb.exe` 37.0.3 is in `D:\KalemAndroid\platform-tools`; it keeps its keys in the Windows profile
  (`%USERPROFILE%\.android`, two small files), because the Windows binary ignores the Linux-side
  `ANDROID_USER_HOME`. The phone (Android 16, SDK 36) is authorized. The WSL image file stayed at 172.9 GB and
  `df /` grew 0.77 GB across P3 (including other builds in that window); the rustup target is 145 MB.
  `scripts/disk-guard.sh --android` refuses an Android build unless the labelled disk is mounted with 10 GB free.
- **P4a go/no-go: GO (2026-11-22, b4ce4a6's debug APK, the user's phone, Android 16):** cold start ~2 s (0.5 s
  warm); the guide opens and reads; Welcome creates a book under the app's data folder; a typed line survived
  `am force-stop` and a cold relaunch, which reopened the book; History › Take snapshot made a snapshot that reads as
  the text. Seen on the phone, for P4b/P5: Kalem's own log lines don't reach logcat (Rust stderr is dropped: route
  them to the Android log); after the guide was closed by swiping the app away, the next start showed Welcome
  (check whether the guide copy is meant to stay out of startup reopen); keyboard autocorrect doesn't apply in the
  editor; the status bar draws over the title bar (no system-bar insets yet); the desktop window buttons and
  shortcut hints ("Ctrl \", "Ctrl Shift E") show; Close project sits off-screen in portrait.

- **P4b build and gate:** `scripts/build-android.sh --debug` and `--release` build the plain APK for arm64.
  The script checks the APK versionCode, native library, Sync marker and backup rules. Gradle uses the same
  checked versionCode for both variants. The decimal fields allow up to 99 minors and patches, and reserve
  separate ordered ranges for alpha, beta, rc and stable. On a version bump, `bun scripts/android-version.ts`
  reports the required value if `tauri.android.conf.json` needs updating.
- Android writes `core::log` and Sync timing messages to logcat under the `kalem` tag.
  Web clips and Report are disabled on Android, and the TLS clients use bundled webpki roots.
  The WebView version line has a copy placeholder in both locales.
  Guide startup reopen uses the same persisted state as a regular project. The swipe-away report still needs
  a device reproduction. The editor explicitly uses `autocorrect: 'off'`; P5 owns changes to that policy.
- **Open for completing P4:** the user creates the release key, pins its public certificate SHA-256 digest and
  tries signed tap-to-install. The flagship Argon2id measurement needs the phone. The P4b fast gate and
  standalone Android checks cover the local implementation. The full commit gate and a full E-style run
  against a missing Android mount remain integration checks.
- **P8 Android Sync and immersive full-screen (#11):**
  - **Keystore (`KalemKeystore.kt` + `AndroidKeyStore` in `src-tauri/src/sync/keys.rs`):** seals each Sync secret with
    an Android Keystore TEE AES-256-GCM key (`kalem.keystore.v1.<sha256(service)[..32]>`) into app-private
    `filesDir/kalem-keystore/<serviceHash>/<entryHash>.enc` with AAD binding `service` + `user`, atomic `fsync` +
    rename writes, randomized IVs (`setRandomizedEncryptionRequired(true)`), and `setUserAuthenticationRequired(false)`
    so biometric enrollment changes on HyperOS/One UI never cause `KeyPermanentlyInvalidatedException` crash loops.
    StrongBox is intentionally avoided due to Xiaomi/Samsung KeyMint HAL latency and flakiness; unrecoverable keys
    reset cleanly on `set()`. Account IDs and secrets never appear in aliases, filenames, or logs.
  - **JNI bridge (`src-tauri/src/mobile/jni_bridge.rs`, `KalemBridge.kt`):** resolves Kotlin classes through
    `applicationContext.getClassLoader()` so background worker threads never hit system-classloader failures, wraps
    calls in local JNI frames, and is kept in `proguard-rules.pro`. `openInBrowser` validates `https://` + length cap
    before `Intent.ACTION_VIEW` + `CATEGORY_BROWSABLE`; `startNetworkMonitor` registers
    `ConnectivityManager.registerDefaultNetworkCallback` checking `NET_CAPABILITY_INTERNET && NET_CAPABILITY_VALIDATED`
    and re-checks `activeNetwork` on `onLost` so Wi-Fi/cellular handoffs do not emit false offline edges.
  - **Lifecycle, UI, and staging builds:** `WindowEvent::Suspended` flushes pending uploads (`Hint::Hidden`) and pauses
    the live WebSocket; `WindowEvent::Resumed` triggers one `/changes` catch-up and delays live reconnect by 10 s
    (`Config::foreground_delay`). On Android, Sync book download skips the folder picker and resolves a deduplicated
    folder under `<app_local_data_dir>/projects/`, `SignUp` polls immediately on `visibilitychange`/`focus` when
    returning from the browser, `Stops` makes the `426` download link tappable via `syncLegalOpen('download')`, and
    `KitPaper` hides unsupported `Save…`/`Print…` buttons. Shipped `scripts/build-android.sh` stays plain until the
    launch flip (`#22`); `scripts/build-staging.sh android` builds staging Sync APKs (`ink.kalem.staging[.debug]`)
    without modifying tracked Gradle files. `scripts/gate.sh` now requires Android checks on commit and release gates
    and guards desktop graphs against `jni`/`ndk-context`.
  - **Filesystem no-replace (`src-tauri/src/core/fs.rs`):** Android SELinux denies `link(2)` (`avc: denied { link }`) on
    `app_data_file`, so `StdFs::rename_new_once` now uses `renameat2(..., RENAME_NOREPLACE)` on Android (in Android's
    app seccomp allowlist since API 26) with graceful fallback to `recheck_and_rename` if an OEM filesystem returns
    `EINVAL`/`EOPNOTSUPP`.
  - **Android 16 (API 36) emulator & two-device staging Sync verification (2026-12-01, `ink.kalem.staging.debug` on
    local KVM Pixel 7 AVD ↔ Linux staging desktop against `https://sync-staging.kalem.ink`, contract v0.15):**
    - Immersive sticky full-screen: `StatusBar` `isVisible=false` on launch and after returning from Chrome;
      `NavigationBar` `isVisible=true`; `layoutInDisplayCutoutMode=always`; `sim={adjust=resize}`; WebView frame
      `screenY=136, height=2201` on `1080×2400`.
    - Keystore TEE: `keychain_ok=true`, `keys_store=keychain`, sealed `.enc` files verified under
      `files/kalem-keystore/<hash>/` with `KLKS\x01` header (`4b 4c 4b 53 01`), persisted across `am force-stop` + cold
      restart; canary check = `0` matches across `logcat -s kalem:V` and keystore filenames.
    - System browser opener: `sync_legal_open('download')` launched `com.android.chrome` with `0` URL leaks in `logcat`.
    - Two-device convergence: book created on Linux desktop synced & downloaded on Android into
      `/data/user/0/ink.kalem.staging.debug/projects/Lantern Android E2E` (no folder picker); Android edit +
      backgrounding (`WindowEvent::Suspended` -> `AppBackground` -> `Hint::Hidden`) converged to Linux; post-force-stop
      edit converged to Linux; airplane-mode offline detection (`OS connectivity edge=down`, `offline=true`) + offline
      edit + reconnect (`OS connectivity edge=up`, `offline=false`) converged to Linux; live socket observed 10 s
      `foreground_delay` (`+372s` -> `+382s` in `logcat`); uninstall + reinstall wiped session and minted a fresh
      `device_id` (`platform=android`).
  - **Physical-device follow-ups (deferred until user installs APK on Xiaomi 15T Pro & Galaxy Tab S8+):** hardware TEE
    KeyMint timing, 15T Pro punch-hole cutout & HyperOS gesture-edge swipe behavior, Tab S8+ keyboard cover shortcuts
    and DeX resize with immersive status bar.

### 6.3 Signing, secrets, backups, and the Gradle supply chain
- **Release-signed from the first dogfood build:** Android updates an app only when the certificate matches; a key
  change means an uninstall, which deletes the device's projects.
- **The key:** `~/.config/kalem/android-release.jks` (mode 600), alias `kalem`, beside `updater.key`. The user makes
  it by hand (`keytool -genkeypair …`) and backs it up off the WSL image. A lost key is final for registration.
- **The password is never written down** (the updater key's rule, 2026-10-29): no `keystore.properties`, keychain,
  or env var.
- **Who does what:** Gradle has no release signing config; `build-android.sh` makes an unsigned release APK, and
  agents may run it. `scripts/sign-android.sh <apk>` is the user's: it refuses to run without a terminal (as
  release.ts:133 does), runs `zipalign`, then `apksigner sign --ks … --ks-key-alias kalem` (which asks for the
  password), then `apksigner verify --print-certs` must show the pinned certificate digest (public, in the script).
  The script refuses to sign until the user has pinned the public release certificate digest.
  The gate, tests, and agents use unsigned APKs, the debug key, or a throwaway key. Once the repo is public, signing
  can move to GitHub Actions with an approval click.
- **Nothing in the tree:** `update config` gains two checks: no tracked `*.jks`, `*.keystore`, or
  `keystore.properties`; no `signingConfigs` block with a password in `build.gradle.kts`.
- **Debug builds** get `debugApplicationIdSuffix: ".debug"` and install beside the dogfood build with their own data.
- **Play, later (L3):** this key becomes Play's app-signing key, with a separate upload key.
- **Auto Backup off.** `allowBackup` defaults to true and Auto Backup uploads app files to the user's Google Drive
  and restores them on install, which would bring back a stale project copy and the old device's sync identity. P4
  sets `allowBackup="false"`; `dataExtractionRules` excluding every domain under `<cloud-backup>`,
  `<device-transfer>`, and `<cross-platform-transfer platform="ios">` (Android 12 and later; on some makers' phones
  `allowBackup="false"` alone doesn't stop device-to-device transfers); and `fullBackupContent` excluding everything
  for Android 11. If the build rejects the iOS section without a `bundleId` and `teamId` (Kalem has none until L2),
  the §14 entry records why no transfer can match (unverified). The backup check reads the merged manifest
  (`android gradle`) and the built APK (`aapt2 dump xmltree`). So "only your devices hold your book" stays true.
- **Gradle, pinned like Rust and JS (P4):** `distributionSha256Sum` in `gradle-wrapper.properties`; Gradle
  dependency verification (`verification-metadata.xml`) and dependency locking; the gate's Gradle runs `--offline`
  (a cache miss fails, never downloads mid-gate); `update config` checks the wrapper jar's checksum.

### 6.4 The Android edition
- The plain edition, plus `sync` from P8, built by `build-android.sh`. Before P8 the APK has no `sync`:
  `build-android.sh` checks the native library for the engine's marker string and fails if it is there.
- **Before launch,** APKs go only to the user's own devices; never uploaded to `dl.kalem.ink` before P10.
- **The no-sync guard stays and stays green:** it checks `build-win.sh`, `build-linux.sh`, `build-mac.sh`,
  `release.ts`, and every `src-tauri/[tT]auri*` config (any `tauri.android.conf.json` included), so the feature
  comes from the script, never a config. At launch `sync` turns on in both editions, the guard retires, and
  `release.ts` gains the APK.
- **The AI edition (P8f):** `--features ai,sync`, a second APK, the same package name and key.
- **No updater:** the plugin's Android support is "none", and Kalem turns updates off everywhere but Windows.
- **The new-version notice (P9) is new code:** a small Android `Source` fetches `https://updates.kalem.ink/alpha.json`
  (§14 #57) with the shared reqwest client and reads only `version` and the Android entry's URL; `disabled_reason`
  gains an Android case that allows the check and never an install. `release.ts` writes an `android-aarch64` entry
  only when the release has an APK, with a URL and a minisign signature (the desktop parser needs both in every
  entry). The notice shows "Kalem <v> is out" with a link to the exact APK file (its name pinned in
  `release.test.ts`); no Android entry, no notice, so a desktop-only release never sends a phone to a 404.

### 6.5 Testing on the device
- Each P-step's device part: the keyboard in EN and ID, glide typing, autocorrect next to a Codex name; keyboard up
  and down, rotation, split screen, Back from each sheet; a force-stop mid-word, 10 minutes in the background,
  airplane mode. On the tablet: the keyboard cover's shortcuts and a DeX resize.
- Playwright's Android WebView support is experimental, so device automation is the later step L7, not a gate step.

### 6.6 How the gate sees Android code and the phone and tablet layouts
- **Two Android steps (from P4):**
  - `cargo clippy (Android)`, a fast step: `--target aarch64-linux-android`, both the plain graph and
    `--features sync`, the target dir on the VHDX, the NDK's clang for the C dependencies. Inputs: the Rust
    sources, the Cargo files, and the engine crate.
  - `android gradle`, a commit step: first `cargo check --target aarch64-linux-android` with the Tauri Android env
    vars set (`TAURI_ANDROID_PROJECT_PATH`, `WRY_ANDROID_PACKAGE`, `WRY_ANDROID_LIBRARY`,
    `WRY_ANDROID_KOTLIN_FILES_OUT_DIR`, and `TAURI_ANDROID_PACKAGE_UNESCAPED`), which regenerates the Gradle
    files and the generated Kotlin that plain `cargo` never writes (tauri-build lib.rs:705); then Gradle compiles the
    Kotlin and packages an isolated check APK with offline dependency resolution and strict verification.
    The pinned Gradle distribution must already be cached. The backup check reads the merged manifest and
    the XML resources referenced by the APK. Inputs include the Android project, the Tauri configs,
    capabilities, Cargo inputs and check scripts.
  - **The NDK, SDK and JDK versions are pinned** in `scripts/android-env.sh`. Each Android step checks the
    versions declared by the installed tools. So a step's reuse key is the same with the disk attached
    or detached, and nothing Android enters the shared env id.
- **When they count:**
  - **Before P8, advisory** unless the change being gated touches an Android path (`ANDROID_PATHS`:
    `src-tauri/gen/android/`, `src-tauri/src/mobile/`, `tauri.android.conf.json` and the Android scripts).
    The gate checks the working tree against HEAD, or HEAD's own commit when the tree is clean. An earlier
    unpublished P-step commit does not make later E-step gates depend on Android. Advisory means a WARN line that never fails the run (counted in the
    summary like a SKIP). Advisory steps skip with the disk detached. When an Android path is in the change,
    the applicable steps are required. With the disk detached, the failure prints the mount command.
  - `--fast` runs them only when the change touches an Android path, or with `--android`, which makes them required
    (every P-step's done-check uses it).
  - A non-Android commit or release before P8 runs them advisory when the disk is attached.
  - **From P8,** required in every commit gate and `--release`.
- **Dependency guards on the Android graph** (`cargo tree --target` resolves without the NDK): `no openssl` and
  `updater deps` on Android with `--features sync`; `no-AI deps` on Android's plain graph with no features, as on
  host and Windows (with `sync` the graph holds `keyring`, which that guard bans). If P4 moves the updater to a
  desktop-only table, `updater deps` asserts it is absent on Android.
- **Input sets:** the steps that take all of `src-tauri` (cargo fmt, both clippys, both cargo tests, ts-rs types
  clean, timing tests, build-win, build-linux) gain `:(exclude)src-tauri/gen/android`, each set staying
  multi-positive; `--plan` and `step inputs self-test` check it. BUILD_PATHS stays as it is.
- **The APK** builds in `--release` from P9, and by hand at each P-step.
- **Layouts (from P5):**
  - **Three Playwright projects** with touch and an Android user agent; the descriptors claim Chrome 147, so all
    run CodeMirror's EditContext path: `phone` (Pixel 7, 412 × 839), `tablet` (825 × 1318, the Tab S8+ as P1
    measured it, on the Galaxy Tab S4 user agent with the viewport overridden), `tablet-landscape` (1318 × 825, above
    1180 px, so the near-desktop layout). The phone stays at Pixel 7's size, narrower than the 15T Pro's 493 px.
  - **Spec folders** `e2e/phone/` and `e2e/tablet/`; `chromium`'s `testIgnore` gains both. Shared walks live in
    `e2e/helpers/`.
  - **Snapshots:** the new projects set their own `snapshotPathTemplate` with `{projectName}`; the 220 desktop
    baselines don't move.
  - **Gate wiring:** the e2e step and burn-in (`e2e/burn-in.ts:11`) gain the three projects; the step fails if any
    of them lists no tests. Editing check-m1.sh reruns the whole gate once; keep the suites small, so the commit
    gate stays near 25 min.

## 7. Risks and defences

| # | Risk | Defence |
|---|---|---|
| 1 | libgit2 or ring won't cross-compile | P4 comes first; libgit2: History off, sized as real work; ring: stop and decide. |
| 2 | The phone layout never renders where it's tested or dogfooded | Switched by platform, not a flag; P5's render test fails if it's off. |
| 3 | Android code rots between P-steps | Every P-step's done-check requires `cargo clippy (Android)` (`--android`); required in every gate from P8; the guards cover the Android graph; the APK builds in `--release` from P9. |
| 4 | Gradle, Kotlin, or the manifest breaks unseen | `android gradle` regenerates the Tauri files first, passes after a clean, and runs the backup check on the merged manifest and the APK. |
| 5 | Phone or tablet tests silently don't run | In the e2e and burn-in commands; zero tests fails the step; the phone help walk checks its count. |
| 6 | Mobile code changes or slows the desktop | Every rule under `data-platform="android"`, phone code in Android-only chunks, zero desktop rebaselines, a chromium test at 720 × 480, the startup-set limit. |
| 7 | The WSL image grows for good | The VHDX, downloads straight onto it, Gradle dirs for every project, the size check on `df` and the image file, disk-guard refusing without the mount, one ABI, no emulator, `--skip-targets-install`. |
| 8 | The signing key is lost, leaks, or signs without the user | Never stored, only the user signs, backed up off WSL, a gate check for tracked keystores. |
| 9 | Auto Backup restores a stale copy and an old device id | Off from P4 in all modes, checked on the manifest and the APK, a reinstall test in P8. |
| 10 | Sync on the phone before key storage exists | No `sync` in the APK until P8 (checked on the native library); Settings › Sync appears with it. |
| 11 | The first HTTPS call panics | webpki-roots on Android from P4, web clips off, Report off until P6. |
| 12 | Reports from phones are rejected | kalem-reports accepts `android` before P6. |
| 13 | Android (HyperOS above all) kills the app and the last text or checkpoint is lost | The forced hide flush and `project_flush` (P5); the force-stop device test. |
| 14 | A missed `compositionend` stalls saves | Trust `view.composing` and retry on a held timer (P5), the 2 s device test, Saved always visible. |
| 15 | A sync-on APK reaches others before launch | Only the user's devices; never uploaded before P10; kept out of `release.ts`. |
| 16 | A phone is stuck behind a `426`, or its notice links to a 404 | The app's own download link on `426`; the notice only with an Android entry, linking the exact file, checked for a 200. |
| 17 | Sideloads need a registered developer from 2027 | Register `ink.kalem` with the release key before launch (Q9). |
| 18 | Mobile slows Sync down | No E-step waits on a P-step; Android steps advisory before P8 unless the change itself is Android; design files outside the e2e inputs. |
| 19 | Uploads cut off in the background | The server's open-upload rule and expiry, plus the catch-up on resume. |
| 20 | "Show me" and the guide drift on phones | The phone help walk; the platform text mechanism; Help and the guide change in both languages with each step. |
| 21 | Back leaves the app from inside a sheet, or never leaves | The listener only while a layer is open; a phone test and a device check both ways. |
| 22 | Agents see the user's personal data on the phone | The adb rule (§4.4): Kalem's packages and Kalem's log only, counts not dumps, no screenshots or pulls. |
| 23 | The Gradle supply chain changes under us | The wrapper checksum, dependency verification and locking, `--offline` in the gate. |
| 24 | The phone burns through the live channel's caps | One `/changes` on resume, the socket after ~10 s in the foreground, a counted day of use in P8. |
| 25 | Scope creep (a web client, iOS) | Named later steps; parity grows in P8a–P8f, and the user decides at P10. |

## 8. Decisions and questions

Decided (the user, 2026-11-04): Q1 projects stay inside the app until Sync (no Syncthing route; that is L5);
Q2 switched on by platform; Q3 Android 11 floor, aarch64 only (32-bit phones decided before P10), a 360 px floor,
the devices in §2; Q4 the first phone set, then increasing parity (P8a–P8f); Q5 a VHDX on D:; Q6 Android steps
advisory before P8 unless the change is Android (§6.6); Q7 the user signs at a terminal; Q8 the AI edition as a
parity step (P8f), not in the first APK; Q9 only the user's devices before launch, by adb or a direct install; at
launch the APK on `dl.kalem.ink` and `ink.kalem` registered ($25, with ID); Q10 trial devices 3 (kalem-sync).

Decided later the same day: Q11 Developer options come on for each device session and off after, so banking
apps that refuse developer mode keep working between sessions ("I can turn on developer options on and off
anyway"); the direct file install (§4.1) stays the fallback. Q12 the tablet is a Galaxy Tab S8+.

## 9. Later (named, not in this plan)
- **L1 Web client** (after M11): the core as its own crate (git2, notify, fontdb behind features; an injected clock),
  an OPFS `ProjectFs` in a worker, a wasm dispatcher, a browser driver, served from `sync.kalem.ink`.
- **L2 iOS and iPad:** needs the Mac and $99 a year; WKWebView. Design for the foldable **iPhone Duo** and its own
  design language: folded, the status bar runs down the right edge, with heavy radii on the top-right and bottom-right
  corners; opened, heavy radii on all four corners (user, 2026-11-23). The safe areas move with the fold, so no chrome
  may assume a top status bar or square corners. Check Apple's current guidelines then.
- **L3 Store listings:** a Play closed test and F-Droid; the release key becomes Play's app-signing key; no payment
  links in store builds.
- **L5 Shared folders:** SAF or all-files access, Syncthing, "Open with / Share to Kalem".
- **L6 Background sync on Android:** WorkManager (every 15 minutes at most, unverified).
- **L7 Device automation:** Playwright's Android WebView support over adb.

## Sources
- **Fetched 2026-11-04:** Android developer verification guide and FAQ (developer.android.com/developer-verification);
  Android Auto Backup (developer.android.com/identity/data/autobackup); Play Console Help, "Use Play App Signing";
  Tauri, "Android code signing" and the CLI reference; Microsoft, "Mount a Linux disk in WSL 2"; StatCounter,
  Android versions in Indonesia, October 2026 (Android 11–16 listed at 88.8%).
- **Searched 2026-11-04:** Chrome 139 sets the Android minimum to 10 (Chromium dev group; Chrome 138 the last for 8
  and 9); the Xiaomi 15T Pro's specs (GSMArena and others); the Tab S8+'s One UI 8 update (SamMobile, Sammy Fans).
- **Code read for the plan (read-only):** check-m1.sh (:118, :160-290, :421-428, :1500-1660, :1744);
  e2e/burn-in.ts:11; playwright.config.ts; flags.ts; main.ts; platform.ts; lib.rs:31-140; the Cargo files;
  tauri.conf.json; update_source.rs; core/update.rs:297-340; core/project/mod.rs; stores/backend.ts;
  editorSession.svelte.ts; release.ts; tauri, tauri-build, tauri-plugin, tauri-plugin-updater, keyring 4.2.0, and
  @codemirror/view sources; kalem-reports/src/report.ts:21; kalem-sync DECISIONS, PLAN, and CONTRACT.
