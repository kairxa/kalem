# Approved mobile direction

**Date:** 2026-11-04 (initial pick); **confirmed 2026-12-01** for P5–P7 build
**Chosen:** Direction A, **Spine at the thumb**, with C's **notes under the line** as a toggleable option the writer switches on.
**Files:** `design/mobile/a-spine-at-the-thumb.html` (the pick, revised with the option and closed gaps), `design/mobile/c-marginalia-under-the-line.html` (the option's source)
**Screenshots:** `shots/a-*.png`; for the option, `shots/c-phone-notes.png`
**Seen as:** private claude.ai pages, on the phone and the tablet (MOBILE-SPEC §2)

## What was shown
1. **A, Spine at the thumb:** the spine lies down as a bottom bar; Contents and the Margin rise as sheets.
2. **B, Edge drawers:** no fixed chrome; drawers from the sides, opened by visible controls.
3. **C, Marginalia under the line:** notes fold open under their paragraph; a format strip above the keyboard.

## User's words
> "Seems like I'm leaning towards A. Though the marginalia under the line seems interesting as toggle-able option."

## Carry into the build (P5–P7)
From A (its file's header has the full answers):
- **Getting around:** the spine as a 56 px bottom bar that never changes with the view: Contents and the Codex tile at the left end, Focus and the Margin at the right, Saved, Sync, and the session count between. Contents is a bottom sheet holding the views and the Settings gear; views not on the phone yet open "Open this on your computer".
- **Notes:** the Margin is a half-height sheet in text order (Synopsis, Details, footnotes, comments). Each note quotes its words, and a hairline leader runs from a gutter dot at the anchor line. Vermilion belongs to comments alone.
- **Formatting:** no bubble. With a selection, the spine turns over into the format bar, below the text, clear of Android's selection bar.
- **Keyboard:** the spine rides on the keyboard. The caret line is held about two-thirds down the space above it.
- **Focus mode:** one lit column with no spine. "Return to the desk" sits bottom left, and Saved and the session sit bottom right.
- **Back:** closes the top layer, then leaves focus mode. At rest it backgrounds the app, with no listener registered.
- **A phone on its side:** the spine stands up as a 72 px left rail, with a 560 px reading column.
- **Tablet:** portrait is the phone set, larger, with the views in the spine. Landscape with the keys is the desktop layout, margin included, with 44 px controls and no window buttons.

From C, as an option:
- **Notes under the line:** comments and footnotes fold open under their paragraph instead of in the Margin sheet. It is switched on by the writer via a toggle placed in **both the Margin sheet header and Settings › General** (confirmed 2026-12-01). C's designer asked whether paragraphs folded around notes read as hidden text — verify on the device.

## Pre-P5 revision (completed 2026-12-01)
- **Drew A with the option:** added the **Notes under the line** (`Catatan di bawah baris`) toggle to both the Margin sheet header and Settings › General in `design/mobile/a-spine-at-the-thumb.html`, rendering C's inline marginalia slips in A's chrome when enabled (`?inline=1` or toggled live). Added phone and tablet rows to `.claude/skills/kalem-design-review/SKILL.md`.
- **Closed A's gaps:**
  - the comment composer keeps Saved/Edited visible in its header while open;
  - the Codex card rises under the tapped line on the tablet (`tab`) and at the thumb on the phone (`floor`, `pixel7`, `phone`, `phone-land`);
  - the Android Help and guide wording drafted in A's closing comment carries into `entries.json` and the bundled `.android.md` guide scenes in P6 (MOBILE-SPEC §5).
