# M5a design review (Utsuwa)

Method: `.claude/skills/kalem-design-review/SKILL.md` (the Huashu critique rubric), checked against `design-demos/direction-approved.md`, `design-demos/3-designer.html` and the baselines. The scope is what M5a ships (ARCHITECTURE §12 M5a #8–#12, #25–#27, #29–#30):
- the selection bubble and its one-time hint;
- the link popover;
- the editor menu and the title bar's Format menu;
- Settings › Writing › Formatting marks;
- the Compile sheet in its idle, progress and error states;
- the excluded binder row.

These come later and are not defects here: illustrations, import and trash delete/empty (M5b); comments, footnotes and CriticMarkup compile options (M6); VN as screenplay.

## Screenshots reviewed

I opened and read every image below on 2026-10-23, at 1440×900 in mock mode (the real-app one at 1280×820 on Windows).

- **Before** (the integration run's review project, 688 passed): `test-results/design-review/59-format-bubble.png`, `60-format-bubble-hint.png`, `61-editor-menu.png`, `62-format-menu.png`, `63-link-popover.png`, `64-settings-writing-marks.png`, `65-compile-sheet-pdf.png`, `66-compile-sheet-docx.png`, `67-compile-progress.png`, `68-compile-error.png`, `69-binder-excluded.png`, `70-light-compile-sheet.png`, `71-light-format-bubble.png`, and the strip `format-bubble.png` (10 frames, 20 ms, slowed 4×).
- **After the two fixes** (a fresh review run of the M5a shots, 44 passed with `compile.spec.ts` and `status.spec.ts`): `65`–`70` at the same paths. The new baselines are `e2e/__screenshots__/app/visual.spec.ts/{compile-sheet,compile-sheet-light,compile-progress,binder-excluded}.png`; I read the `-actual` images before accepting them.
- **Real app:** `test-results/real-smoke/smoke-compile.png`, the Compile sheet in WebView2 at 1280×820, light theme, with the sticky footer and an excluded row.
- **Baselines:** `format-bubble.png` (Bold pressed: the B in the accent), `format-bubble-hint.png`, `editor-menu.png`, `format-menu.png`, `link-popover.png`, `settings-writing-marks(-light).png`.

## Score

**Total: 7.7 / 10** (good; 7.3 before the two fixes)

| Dimension | Score | Why |
|---|---|---|
| Concept (gate) | 8 | "The tools appear only around what you touch and leave again": the bubble, the menus and the hint are summoned by a selection and recede. The Compile sheet is one more sheet of the same vessel, a sibling of Settings. |
| Philosophy alignment | 8 | Hairline borders, ink-2 glyphs, no colour except the accent on a pressed toggle and the primary action. Marks hidden in "never" mode leave only the prose. |
| Visual hierarchy | 8 | The prose stays first: the bubble is 6 small glyphs on the desk tone, the hint is one line in ink-3, and the menus list name then shortcut with the shortcut quieter. The sheet groups Format / Include / layout with small-caps headers like Settings. |
| Craft quality | 7.5 (7) | The radii, the 1 px lines and the 8 px menu rhythm match Settings and the row menu. Before the fix, the sheet's footer scrolled off at 900 px (below). Its native `select`s are the one foreign texture. |
| Functionality | 8 (7.5) | Shortcuts are shown in both menus, `aria-pressed`/`aria-checked` state is visible (accent B), and the Compile progress is a 2 px akari line plus one sentence. Before the fix, the excluded row was told apart by colour alone. |
| Originality | 6.5 | The bubble and the context menu are the familiar patterns, done quietly. The excluded row and the sheet carry the vessel idea more than invent anything. |

## Keep

- **The bubble recedes:** `--bg-raise` on the desk with a hairline, glyphs in ink-2 and a 1 px divider before the insert group (Codex entry). It sits centred over the selection (centre 901 vs the selection's 901 in `59`), and its 140 ms rise of 3 px is calm (the strip shows 4 in-between frames, one direction, no flash).
- **Pressed state:** Bold pressed is the accent-coloured B and nothing else (`format-bubble.png`). One ink, one meaning.
- **Menus:** the editor menu and the Format menu are the row menu's family. They have the same hairline box, the shortcuts in quiet keycaps aligned right, a gap before the insert group and "Heading ›" as a submenu. Both menus are built from one registry, so they never drift.
- **The link popover:** a label, a field and one Apply. It doesn't use a modal.
- **Settings › Writing › Formatting marks** reads as a sentence choice ("Show marks on the line I'm editing" / "Never show marks"), and its note says what the setting doesn't touch ("Compile has its own layout").
- **The Compile sheet** is Settings' sibling: it enters from the right, has the scrim, the serif title and small-caps group headers. The count "4 scenes · 1 left out" sits in ink-3 right under the scope, where the question arises. Controls a format doesn't use are absent rather than disabled.
- **Progress** is a 2 px akari line and "Reading 4 of 4 scenes…", and **errors** are one line in shu ("Couldn't compile: The disk is full") right above the button. There's no error toast.

## Fix

### ⚠️ fatal

None.

### ⚡ important (both fixed in this pass)

1. **The Compile sheet's action scrolled out of view.** Fixed.
   - **Current:** at 1440×900 the PDF and DOCX presets are taller than the sheet. In the progress and error states the footer grew, so the sheet scrolled: the title rose 16 px (`67`, `68` before), and Compile… was cut off at the bottom edge (y 893 of 900 in `67`). In `66` the body is scrolled 16 px both before and after the fix; that is fine now, because the body scrolls and the footer doesn't.
   - **Problem:** the primary action and its live state, the one thing the writer waits on, are clipped on the design canvas.
   - **Fix (done):** the footer (error, progress, Compile…) is `position: sticky; bottom: 0` on `--bg-drawer` with its own 16/24 px padding, and the sheet loses its bottom padding. The controls scroll under a fixed footer, and Compile… sits at y 858 in every state (`67`, `68` after; `smoke-compile.png` at 820 px high).
2. **The excluded row was told by colour alone.** Fixed.
   - **Current:** "Cap Pos" changed from `--ink-2` to `--ink-3` and nothing else (`69` before). At 1× I couldn't tell which row was excluded without the test's hint.
   - **Problem:** the state doesn't read at a glance, and it relies on colour alone (WCAG 1.4.1). The accessible description covers screen readers only.
   - **Fix (done):** the title is also italic (IBM Plex Sans italic is bundled), and the icon tile fades to 45 %. The row recedes as a whole. It reads at a glance in `69` after and in `smoke-compile.png` (the third "Untitled scene"). axe stays clean (`visual.spec.ts` › accessibility (axe, M5a), dark and light).

### 💡 polish (listed for M5b, with the reason)

1. **"Times New Roman (not installed)" in the DOCX preset** (`66`). This appears in mock mode, and on Linux. For DOCX, EPUB and HTML Kalem only writes the font's name, and the reader's machine renders it. "Not installed" matters only for PDF, which embeds the font.
   - **Fix:** show the mark for PDF only.
   - **Why later:** on Windows, Times New Roman is installed, so the user's dogfood build doesn't show it.
2. **Native `select`s in the Compile sheet** (scope, page size, font). They are the one control the rest of the app doesn't use. Settings' font picker is a list with previews.
   - **Fix:** use the font picker's list for the font, and a quiet custom select for scope and page.
   - **Why later:** the native ones are accessible and correct, and this is a texture issue only.
3. **The hint covers two lines of prose** (`60`). It sits above the bubble, over the text the writer is reading.
   - **Fix:** put it under the selection when there is room.
   - **Why later:** it shows once per device.
4. **The bubble covers the end of the line above** (`59`: "…a great deal more." is under it). This is inherent to "6–12 px above the first line" (DoD #8).
   - **Fix:** a little more opacity on `--bg-raise`, or a 2 px soft edge, so the covered glyphs don't show as dots at its border.
   - **Why later:** it's a pixel-level change to a fresh baseline.
5. **The PDF/DOCX sheet needs a scroll at 900 px.** The group gaps (24 px) and the paragraph radios could tighten by about 40 px so that Page numbers fits. With the sticky footer this is comfort, not function.

## Quick wins

1. The sticky Compile footer (done).
2. The italic and faded excluded row (done).
3. The "not installed" mark for PDF only (M5b, 5 minutes in `CompileSheet.svelte`).

## Gates after the fixes

- `bun run e2e --project=chromium e2e/app/visual.spec.ts -g 'compile|excluded|M5a'`: the four baselines `compile-sheet`, `compile-sheet-light`, `compile-progress` and `binder-excluded` were re-baselined on purpose (the sticky footer; the excluded row's italic and faded tile), then 4/4 passed again, and the axe tests passed in dark and light.
- `compile.spec.ts`, `status.spec.ts` and the M5a review shots: 44 passed.
- The full `scripts/check-m1.sh` and the real smoke were rerun afterwards (see `docs/reviews/M5a-report.md`).

## Verdict

**There are no ⚠️ fatal items.** Both ⚡ important items are fixed, and five 💡 items are listed for M5b with their reasons. M5a meets the design exit bar (DoD #32), pending the human's dogfooding (#33).
