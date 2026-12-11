---
name: kalem-qa-hunt
description: Run Kalem's two-layer QA Hunt harness — the seeded Playwright invariant monkey (Layer 1) and charter-driven exploratory QA across desktop and Android (Layer 2) — with strict Repro-or-Don't-File triage and beta Go/No-Go exit gates.
---

# Kalem QA Hunt

Use this skill for pre-release bug hunts, soak checks, and structured exploratory testing across Kalem's desktop builds (Windows and Linux) and Android builds (`data-platform="android"`).

Run all commands from the repository root. Check disk space (`scripts/disk-guard.sh`, or `scripts/disk-guard.sh --android` before Android builds) and follow the [device access rules](../../../docs/mobile.md#44-agents-and-the-users-own-devices-the-adb-rule) whenever touching a physical device.

## Layer 1 — Seeded Invariant Monkey

Layer 1 lives in [e2e/qa/invariant-monkey.spec.ts](../../../e2e/qa/invariant-monkey.spec.ts) under the opt-in Playwright project `qa`. It is intentionally excluded from `chromium` and commit gates so normal `scripts/gate.sh` runs stay fast.

### Running the monkey

```bash
# Default run (seed=1337, steps=180)
bun run e2e --project=qa

# Custom seed and longer soak (150–300+ steps)
KALEM_MONKEY_SEED=4242 KALEM_MONKEY_STEPS=300 bun run e2e --project=qa

# Multi-seed sweep
for seed in 101 202 303; do
  KALEM_MONKEY_SEED="$seed" KALEM_MONKEY_STEPS=180 bun run e2e --project=qa || break
done
```

For parallel runs beside another Playwright session, isolate ports and output directories:

```bash
KALEM_E2E_PORT=4173 KALEM_E2E_AI_PORT=4174 \
  KALEM_E2E_OUT=/tmp/kalem-e2e-qa \
  KALEM_E2E_REPORT=/tmp/kalem-e2e-report-qa \
  KALEM_MONKEY_SEED=101 KALEM_MONKEY_STEPS=180 \
  bun run e2e --project=qa
```

### What Layer 1 exercises and asserts

`e2e/qa/invariant-monkey.spec.ts` runs two seeded Mulberry32 monkeys under `--project=qa` (desktop + Android phone):

1. **Desktop invariant monkey** (with `reopenAtStart: true` and EN + ID Writer's Packs installed):
   - All 9 desktop rooms/views: `Write`, `Corkboard`, `Outliner`, `Plot` (including delegated card/slot focus + horizontal scroll), `Plan` (7-step Snowflake Plan), `Timeline` (including Filter/Unscheduled/Add Event drawers and Calendar/Guide sheets), `Codex`, `History`, and `Names`.
   - Real prose typing into manuscript scenes (both English and Indonesian EYD V probes when `locale === 'id'`) with periodic `Ctrl+S` save flushes.
   - Offline writing packs: EN & ID thesaurus popover (`Shift+F7` with curated Indonesian register/nuance notes) and grammar worker checks without errors or stuck popovers.
   - Undo and redo (`ControlOrMeta+z` / `ControlOrMeta+Shift+z` across macOS/Linux/Windows, plus `Control+y` on Windows/Linux).
   - All 5 built-in themes (`utsuwa-dark`, `utsuwa-light`, `paper`, `high-contrast`, `glass`).
   - Locale toggles (`en` ↔ `id`).
   - Desktop viewport resizes (`1440×900`, `1280×800`, `1180×800`, `1024×768`, `900×700`).
   - Transient sheets, menus, and popovers (Settings General/Writing/Help/Sync/About, Compile, Snapshot, Codex quick-create popover, Format menu, Timeline Calendar & Guide sheets) opened and dismissed with `Esc`.

2. **Android phone invariant monkey** (`data-platform="android"`, touch viewport `412×839` / `360×740`):
   - Full mobile room parity: `Write`, `Corkboard`, `Outliner`, vertical `Plot` (with plotline filter / synopsis toggle), `Plan` (steps 1–7), `Timeline`, `Codex`, `History` (Versions / Writing / Conflicts tabs), and `Names` (star/shortlist).
   - Real prose edits + `page.reload()` persistence oracle, theme & locale (`en` ↔ `id`) switching via mobile Settings, and mobile sheets/menus dismissed cleanly via Android Back (`__kalemAndroidBack`) or `Esc`, asserting zero `mobile-not-yet` dead ends, zero horizontal overflow, zero stuck overlays, and zero runtime/IPC errors.

Hard invariants asserted after **every** step:

1. **Zero runtime errors:** no `console.error`, `pageerror`, `unhandledrejection`, failed network/HTTP requests, rejected IPC calls, or error toasts.
2. **Zero horizontal overflow:** `document.documentElement.scrollWidth <= document.documentElement.clientWidth`.
3. **Zero stuck overlays:** no visible `[role="dialog"]`, `[role="alertdialog"]`, `[aria-modal="true"]`, `dialog[open]`, `[role="menu"]`, or `[data-chrome="sheet|popover|menu"]` after `Esc`.
4. **Zero prose or word-count loss across reload:** every 50 steps and at the end of the run, flushes autosave, snapshots live editor prose, backend body, and word counts (backend + binder UI) for all edited scenes, runs `page.reload()`, and verifies exact preservation after reopen.

### Replay debugging on failure

1. Read the failing error message or open the attached `monkey-replay.txt`, `console-guard.txt`, and `ipc-log.json` artifacts in the Playwright report directory.
2. Re-run the exact failing seed with trace/video enabled:
   ```bash
   KALEM_E2E_DEBUG=1 KALEM_MONKEY_SEED=<seed> KALEM_MONKEY_STEPS=<steps> bun run e2e --project=qa
   ```
3. Narrow the numbered replay log (`#1 ... #N`) to the smallest action prefix that still reproduces the invariant violation.
4. Once confirmed against the real code path, file/fix the bug under the Repro-or-Don't-File gate below and add a permanent focused regression test under `e2e/app/`.

---

## Layer 2 — Exploratory QA Charters

Run these 9 time-boxed charters on live desktop builds (Windows and Linux) and on an Android emulator or device (`data-platform="android"` for phone and tablet layouts; also run mocked `--project=phone`, `--project=tablet`, `--project=tablet-landscape` checks where helpful). Start every charter with a fresh scratch project unless noted.

### Charter 1 — Editor torture

- **Goal:** Break editing, undo/redo history, formatting, and long-scene stability.
- **Desktop + Android probes:**
  - Rapidly edit Scene A, switch to Scene B, edit Scene B, return to Scene A, and undo/redo repeatedly; confirm per-scene undo stacks never leak across scenes or lose committed characters.
  - Paste and type mixed Unicode (Indonesian diacritics, CJK, emoji/ZWJ clusters, RTL snippets), Markdown emphasis/headings/links, smart quotes, and smart dashes; verify clean round-trip on disk and across restart.
  - Add, edit, resolve, and delete margin comments, footnotes, and CriticMarkup suggestions; verify leader lines, numbering, and accept/reject behavior.
  - Start a revision round, edit paragraphs, toggle revision marks on/off, and inspect revision compare.
  - Paste a huge scene (20,000+ words), scroll top-to-bottom, type at the middle and end, and verify responsiveness and autosave stability.
  - **Offline Writing Packs (EN & ID):** install/enable `en-thesaurus`, `en-grammar`, `id-thesaurus`, and `id-grammar` in Settings › Writing. Open the thesaurus (`Shift+F7`) on English and Indonesian affixed/reduplicated words (e.g., *menatap*, *pelan-pelan*), confirm curated Indonesian register and nuance notes render and replace cleanly, and verify Tier 1 EYD V grammar checks (*kata baku* like `resiko` → `risiko`, `di-` prefix vs preposition like `dirumah` / `di makan`, pleonasms, dialogue punctuation, echoes) run cleanly in the Web Worker and fix/ignore without corrupting prose or undo history.
  - Toggle Focus mode (`Ctrl+.`) and exit via `Esc`; on Android, test on-screen keyboard insets, IME composition mid-autosave, and backgrounding/resuming while dirty.

### Charter 2 — Binder & cross-room consistency

- **Goal:** Catch state drift between the binder tree, disk files, and all rooms.
- **Desktop + Android probes:**
  - Create nested folders and scenes, rename inline (`F2`), and drag/drop reorder and reparent across folders in Binder and Corkboard.
  - Move scenes and non-empty folders to Trash, inspect them, restore them, and permanently empty trash; confirm deleted files vanish cleanly and restored items keep prose and metadata.
  - Split/merge content via new scenes, duplicate/move text, and update status, label, synopsis, keywords, and custom fields.
  - Switch across all 7 rooms (`Write`, `Corkboard`, `Outliner`, `Plot`, `Timeline`, `Codex`, `History`) and verify titles, hierarchy, metadata, and word counts stay synchronized everywhere and survive full app restart.

### Charter 3 — Plot Grid + Snowflake Plan + Dated Timeline

- **Goal:** Stress structural planning and calendar math across Plot, Plan, and Timeline.
- **Desktop + Android probes:**
  - Switch beat structures (e.g. Save the Cat, Three-Act), customize beats, toggle synopses, and add/remove plotlines and planned placeholder chapters.
  - Scroll a wide Plot Grid horizontally (including fast trackpad/wheel sweeps), click/keyboard-navigate cards and unplotted slots (`NO_PLOTLINE`), and confirm zero dropped clicks, stale metadata, or jank spikes.
  - Walk through Snowflake Plan steps (1–7) on both desktop and phone and verify changes reflect back in Plot Grid and project metadata.
  - Open Timeline (`Ctrl+Shift+T`), switch calendars (Gregorian, Hijri, custom preset, primary + secondary calendar), and schedule/reschedule scenes and world events from the unscheduled tray. Verify empty-state and populated-state header/content alignment at wide and narrow widths.
  - Trigger chronology warnings (e.g. scene dated before birth or after death of a Codex character) and verify flags clear when dates are fixed.
  - Round-trip edits: edit dates/plotlines in Plot Grid → inspect in Timeline → jump to scene in Write → restart app and confirm exact persistence.

### Charter 4 — Codex, Name Marks, Templates & Research

- **Goal:** Verify cross-references, assets, and entity lifecycle integrity.
- **Desktop + Android probes:**
  - Create entries across built-in kinds (character, place, item, lore) and a custom Codex kind; add aliases, summaries, portraits (including focal-point adjustment), and family links.
  - Confirm inline Name Marks highlight in Write, hover/margin cards resolve accurately, and "Appears in" updates live as prose changes.
  - Rename, change aliases, trash, and restore a Codex entry while it is actively mentioned in open prose; confirm zero crashes, stale links, or orphaned asset refs.
  - Save a scene and a Codex entry as templates and instantiate new items from those templates.
  - Import research files (images, multi-page PDFs, text notes, and web clip fallback/URL), zoom/paginate PDFs, rename, and remove items; verify clean cleanup and mobile graceful handling.

### Charter 5 — History, Snapshots & Filesystem hostility

- **Goal:** Prove Kalem never silently drops writing under disk interference or restarts.
- **Desktop + Android probes:**
  - Trigger automatic checkpoints (idle/blur/save) and manual snapshots (`Ctrl+Shift+S`); compare versions in both word and character diff granularity, then restore an older version and verify a safety checkpoint is preserved.
  - While a scene is open in Kalem, edit its `.md` file externally on disk (both while clean and while dirty in the editor) and verify reload or conflict surfacing without silent overwrite.
  - Drop synthetic cloud conflict copies (Syncthing/Dropbox/OneDrive naming patterns) into the project folder; resolve via Keep mine, Take theirs, and manual Merge in History → Conflicts.
  - Force-close/restart mid-session after edits (and simulate a background kill on Android) and confirm reopen-last recovery restores the saved manuscript cleanly.

### Charter 6 — Import & Compile round-trips

- **Goal:** Verify end-to-end portability in and out of Kalem.
- **Desktop + Android probes:**
  - Import a Scrivener (`.scriv`) project and a Markdown/Obsidian folder; inspect the import report for warnings, binder hierarchy, prose, and metadata fidelity.
  - Edit imported scenes, toggle per-scene compile inclusion/exclusion, configure front matter, author, paragraph style, page size, running heads, comments, and suggestions.
  - Compile to every supported format (`PDF`, `EPUB`, `DOCX`, `HTML`, `Markdown`) and open each output to check structure, typography, and images.
  - Validate compiled EPUB outputs with:
    ```bash
    scripts/epubcheck.sh /path/to/compiled.epub
    ```
    Confirm zero EPUB errors.

### Charter 7 — Layout, Themes, Indonesian (`id`) locale, Narrow/Tablet/Android ergonomics & keyboard-only navigation

- **Goal:** Catch layout breaks, clipped strings, contrast issues, and keyboard traps.
- **Desktop + Android probes:**
  - Switch through every built-in theme (`utsuwa-dark`, `utsuwa-light`, `paper`, `high-contrast`, `glass`) plus a custom theme file; verify instant repaint, readability, and persistence across restart.
  - Switch locale to Indonesian (`id`) and sweep every room, Settings tab, Help page, Compile sheet, Timeline calendar sheet, and empty state for truncation, overflow, or untranslated keys.
  - Resize desktop windows from wide (`1440×900`) down to `minWidth` (`720×480`), watching for horizontal overflow, overlapping titlebar controls, or clipped dialogs.
  - Test Android phone (`data-platform="android"`, compact `360px`–`412px` layout) and tablet portrait/landscape layouts (`825×1318`, `1318×825`, plus window resize): confirm full native room parity with **zero** desktop-only dead ends (`Corkboard`, `Names`, `History` + Snapshots/Restore/Conflicts with merge-draft preservation, `Plan`, `Research` with SAF file import, vertical `PhonePlot`, and compact `Outliner`), 44px touch targets, scroll-safe touch long-press + visible overflow menus across Cast & world / Manuscript / Trash / Corkboard / Codex / Research / Collections / Phone Plot, mobile Move to trash in Entry details, and Utsuwa enter animations (honouring `prefers-reduced-motion: reduce`).
  - On macOS / iOS / iPadOS builds (when available): verify titlebar/vibrancy/menu parity, iOS/iPadOS safe areas, and iPhone Duo vertical spine.
  - Complete a full write → switch room → open Settings/Help → compile → dismiss workflow using **keyboard only** (`Tab`, `Shift+Tab`, arrows, `Enter`, `Esc`, shortcuts); confirm visible focus rings, proper modal focus traps, and focus restoration on close.

### Charter 8 — Settings, AI failure/offline/cancel modes, No-AI purity, Sync "Coming soon" tab & Report a problem

- **Goal:** Verify failure modes, edition boundaries, and feedback flows.
- **Desktop + Android probes:**
  - **AI build:** test offline/disconnected network, invalid API key, provider timeout/error, and mid-stream cancel; confirm clean cancellation, clear actionable error states, no corrupted prose, and no leaked credentials in logs or UI.
  - **No-AI build:** confirm zero AI settings tab, zero AI actions/menus, zero AI network calls, and verify build artifacts with `bun scripts/check-noai.ts --dist-only` (or `--linux` / Windows mode when packaged).
  - **Installers, TLS & About notices:** on Windows, verify the perpetual stub installers (`kalem-installer.exe` and `kalem-ai-installer.exe`) fetch, verify, and launch NSIS cleanly without lock-handle failures; confirm outbound update/pack/Sync HTTPS requests succeed with hybrid post-quantum TLS (`X25519MLKEM768` + classical fallback); check Settings › About displays the Kalem / Kalem Sync trademark notice and Wordnet Bahasa attribution in both `en` and `id`.
  - **Sync tab (without `sync` feature):** open Settings → Sync and verify the "Coming soon" badge, copy, and layout in both `en` and `id`, with no broken controls or failed Sync IPC calls.
  - **Report a problem:** open from the Alpha pill, Settings → About, and Settings → Help; verify draft persistence across `Esc`/reopen, optional screenshot attach/remove, crash-log toggle/preview, privacy notice, and graceful handling when offline/send fails.

### Charter 9 — Android Storyboard Studio + Sketch Share (Tier 4 Mobile Release Gate)

- **Goal:** Verify Android phone and tablet Comic Studio editing, live orientation changes, palm-rejection drawing, and `FileProvider` `ACTION_SEND` sharing before any Android APK or Play release.
- **Driver:** Run via T3 `agent-device` tools (`device_list` → `device_open` → `device_screenshot`) on a booted Android Phone + Tablet Emulator (respecting [device access rules](../../../docs/mobile.md#44-agents-and-the-users-own-devices-the-adb-rule)).
- **Android probes:**
  1. **Tablet landscape side-by-side Comic Studio + Gboard IME:** open a Manga/Comic storyboard chapter on a landscape Android tablet emulator, focus a panel card, compose multi-word text with real Gboard IME (including Indonesian diacritics/autocorrect), and confirm zero dropped composition characters, zero caret jumps, and clean autosave.
  2. **Live orientation rotation mid-panel-edit:** while a panel card has an uncommitted/dirty draft on the tablet emulator, rotate the device live (`landscape` ↔ `portrait`) and confirm zero draft loss, no stuck modal/sheet, and intact panel ordering.
  3. **Phone Sketch canvas + palm rejection + `FileProvider` `ACTION_SEND` share:** on a phone emulator, open the Sketch canvas, draw rough + ink strokes, toggle pen-only palm rejection, and tap `Share page…` for both `.psd` and `.png`. Confirm the native Android `ACTION_SEND` share chooser opens with a valid `content://` URI, and inspect `logcat` scoped to `ink.kalem` to verify **0** `SecurityException` or `FileUriExposedException` occurrences.

---

## Repro-or-Don't-File Gate

Never file speculative, unverified, or duplicate bug reports. Every filed issue MUST pass all five checks:

1. **Reproduce twice on a clean scratch project:** confirm the failure occurs deterministically twice starting from a fresh scratch project (or twice with the same `KALEM_MONKEY_SEED` for Layer 1).
2. **Dedupe first:** search open GitHub issues (`gh issue list --state open --search "<keywords>"`) before opening a new issue; if an issue already exists, append new evidence as a comment instead of creating a duplicate.
3. **Attach concrete evidence:** include exact numbered reproduction steps, app version/platform/flavour (plain vs AI, OS/device), and logs, screenshot, or a minimal failing test (`KALEM_MONKEY_SEED` + `monkey-replay.txt` when found by Layer 1).
4. **Assign severity tag:**
   - `P0` — data loss, crash, silent file/history corruption, or security/privacy leak.
   - `P1` — broken core writer workflow, stuck modal/dialog/state, or severe layout/input failure.
   - `P2` — minor defect, visual polish, or non-blocking edge case.
5. **Permanent regression test required:** every `P0` and `P1` fix MUST land together with a permanent regression test (Rust test, Vitest unit test, or Playwright spec in `e2e/app/` / `e2e/ai/` / `e2e/phone/` / `e2e/tablet/`).

---

## `0.1.0-beta.1` Go/No-Go Exit Criteria

Do not cut `0.1.0-beta.1` until all criteria are green:

- **Zero open `P0` issues** and **zero open `P1` issues** in the tracker.
- **2 consecutive clean passes** of:
  - Layer 1 seeded invariant monkey (multi-seed sweep, 0 invariant violations), **and**
  - All 8 Layer 2 exploratory charters across desktop (Windows/Linux) and Android (`data-platform="android"`).
- **Schedule policy:** target **7 days** after the `0.1.0-alpha.6` launch; if any `P0` or `P1` bugs surface during the hunt, slip the beta cut up to **21–24 days** so fixes land with permanent regression tests and complete 2 consecutive clean passes before release.
