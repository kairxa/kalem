# P1 design review (Utsuwa)

Method: `.claude/skills/kalem-design-review/SKILL.md` (Huashu critique rubric), against `design-demos/direction-approved.md`, `design-demos/3-designer.html` (its `shots/3-designer-editor.png`) and the baselines. Scope is what P1 ships (ARCHITECTURE §12 P1, §14 #14–#17): paragraphs (spaced / book display, Enter and Shift+Enter), the Write margin's folded "Details" and the colophon that opens it, the centred empty desk, the spine's lantern mark and bookmark, Settings › Writing (fonts, size, spacing, width, paragraph style) and dates in the UI language with the calendar popover. Line-anchored margin notes (Codex cards M4, footnotes and comments M6) are later milestones: "not yet built", not defects.

## Screenshots reviewed

I opened and read every image listed here (2026-10-22, harness track, from the full `scripts/check-m1.sh` run of 13:45 and the runs before it). None of the judgements are inferred from code.

- **Key views** (mock, 1440×900): `test-results/design-review/35-editor-spaced.png`, `36-editor-book.png`, `37-margin-details.png`, `38-empty-desk.png`, `39-spine-trash.png`, `40-settings-writing.png`, `41-settings-writing-lower.png`, `42-date-picker-id.png` (as the `date-picker.png` baseline), `43-light-margin-details.png`. Regenerate with `bun run e2e --project=review`.
- **Frame strip** (slowed 10×): `test-results/design-review/details-toggle.png` (18 frames, 10 distinct; also `test-results/app-visual-motion-Details-unfold-fold-frame-strip-P1-9--chromium/details-toggle.png` and `details-fold.png`).
- **Baselines** (new and re-baselined): `e2e/__screenshots__/app/visual.spec.ts/{editor-book,editor-spaced,margin-details,empty-desk,spine-manuscript,settings-writing,date-picker,editor,inspector,focus,settings,welcome,history}.png`.
- **Reference:** `design-demos/shots/3-designer-editor.png` (book-style prose: first-line indents, no gaps, dialogue lines indented too).
- **Real exe** (WebView2, Windows light theme, 1280×820): `test-results/real-smoke/smoke-writing.png` (Georgia chosen in Settings › Writing).

## Score

**Total: 8.2 / 10** (good; 8.1 before the integration fixes below)

| Dimension | Score | Why |
|---|---|---|
| Concept | 8 | The page reads like a printed book by default (indents, no gaps) while the file stays plain Markdown with blank lines: the manuscript's form comes from the writing, not from the editor. |
| Philosophy alignment | 8.5 | Every P1 control recedes: "Details" is a small-caps margin header with a hairline chevron, the colophon is a borderless button, the bookmark is a 2 px akari notch on the existing rule, and nothing new is coloured except where akari already meant "here". |
| Visual hierarchy | 8.5 | Book style now matches the demo's prose (`36-editor-book.png` vs `3-designer-editor.png`): 1.6em indents, dialogue lines indented, no paragraph gaps. With Details folded the margin is synopsis + one quiet line, so the prose is again the only loud thing on the desk (`38`, `editor.png`). |
| Craft quality | 8 | Sliders, font rows, the calendar and the unfold share the sheet's hairlines and radii. Book style now sets quotes, lists and the scene break off with the spaced gap (⚡1, fixed in integration), and installed mono fonts say "Monospace" (💡2, fixed). Left: the calendar opening upward over the field above it. |
| Functionality | 8.5 | Enter just works (the blank line is written for you, Backspace takes it back in one step); the colophon unfolds Details at the field you clicked; a date can be typed day first in either language or picked with the keyboard; the font list says when a saved font is missing instead of silently swapping it. |
| Originality | 7.5 | The bookmark on the progress rule ("38 % into the manuscript", click to reveal) and the colophon-as-door are small, specific ideas; the settings sheet and the calendar are competent but conventional. |

The concept gate passes (8 > 5), so the total is not capped. **No ⚠️ fatal item.**

## Keep

- **Book paragraphs that look like the demo:** first-line indents of 1.6em only after a paragraph (never the scene's first, never after a heading, break, list or quote), dialogue lines indented like the demo's, separators drawn at ≤ 2 px, and the caret's empty paragraph shown as a real line until you leave it.
- **Spaced as a calm alternative:** half-line gaps (`35-editor-spaced.png`), the same blocks, no indents; switching is live with no reload.
- **The folded margin:** synopsis in the serif italic, then "› DETAILS" in the demo's `.nh` small caps (`37`, `43`); unfolded, the M2 form is unchanged. The unfold grows downward in one direction, ≤ 250 ms, the text column never moves, and it is off under reduced motion (`details-toggle.png`).
- **The colophon as the door to Details:** no chrome, an item brightens under the pointer, a click lands in that item's field; plain text where the margin is hidden.
- **The empty desk:** one italic serif line in `--ink-3`, centred on the whole desk with Contents open or folded (`38-empty-desk.png`).
- **Spine marks:** exactly one akari bar, on the section actually shown; the bookmark notch on the rule moves with the open scene (`39-spine-trash.png`, `spine-*.png`).
- **Settings › Writing:** bundled faces first, each previewed in its own face, the chosen one with the akari inset bar used for "here" elsewhere; installed families previewed in their own faces; values shown beside each slider ("18 px", "1.66", "680 px"); "Reset to Utsuwa defaults" as a plain link; one hint line that says Compile has its own layout (`40`, `41`).
- **Dates:** "20 Oct 2026" / "20 Okt 2026" everywhere, a calendar with Indonesian month and weekday names, today underlined, the stored day ringed in akari (`42-date-picker-id.png`).

## Fix

### ⚡ important (fixed in the P1 integration pass)

1. **Book style: blocks sit flush against the prose** ⚡ important. **FIXED (integration).** *Track A* (`src/lib/editor/extensions/paragraphs.ts` / the book rules in `src/lib/editor/setup.ts` theme).
   - **Current:** in book, every separator is ≤ 2 px, including the ones around a blockquote, a list and the `⁂` break, and after a heading (`36-editor-book.png`: "…along the folds." touches the quote; the list touches the quote; the break has only its own line height).
   - **Problem:** a book sets paragraphs flush, but sets off quotes, lists and section breaks with space; without it the quote reads as a paragraph in italics and the break loses its pause.
   - **Fix:** keep ≤ 2 px between two paragraphs (the DoD case), but draw a separator that touches a non-paragraph block (quote, list, code, break, heading below) at the spaced height, `0.5 × line-height` (≈ 15 px at 18/1.66). The P1 #3 test pins only paragraph-to-paragraph gaps in book, so this needs no test change beyond a new assertion.
   - **Done:** a separator whose neighbours are not both paragraphs carries `data-gap="block"` (`paragraphs.ts` › `betweenParagraphs`) and book style draws it at the spaced height, `0.4 × line-height` (≈ 12 px at 18/1.66, the same gap as spaced style, so switching styles moves only paragraph↔paragraph gaps). Paragraph↔paragraph stays 1 px with the 1.6em indent. Tests: Vitest `paragraphs.test.ts` › "data-gap=block", `setup.test.ts` (the CSS rule), Playwright `paragraphs.spec.ts` › book (flush gaps ≤ 2 px, block gaps 0.25–0.75 of a line). After: `test-results/design-review/36-editor-book.png` and the re-baselined `editor-book`, `editor-live`, `editor-light`, `binder-status` (read: the heading, quote, list and ⁂ now have air around them; "The harbour…" → "Mara counted…" stays flush and indented). ARCHITECTURE §12 P1 #3 and contract § Paragraphs on disk record the rule.

### 💡 polish (for M4 or a polish pass)

2. **"Typewriter" on installed monospace fonts** 💡 **FIXED (integration):** new key `settings.fontMonospace` (Monospace / Monospasi) for installed families; bundled Plex Mono keeps "Typewriter" (`WritingSettings.test.ts`, `writing.spec.ts`; re-baselined `settings-writing`, `settings-writing-light`, `font-picker`). Was (*Track A*, `FontPicker.svelte`): the tag fits IBM Plex Mono (a deliberate typewriter choice) but reads oddly on DejaVu Sans Mono or Consolas; use a separate "Monospace / Monospasi" key for system fonts.
3. **The calendar opens upward over the field above** 💡 (*Track B*, `DateInput.svelte`): at the bottom of the margin it flips up and covers "Story order" (`42-date-picker-id.png`). It is correct (it stays on screen), but scrolling the margin so the field sits higher before opening would keep the label readable.
4. **Week start** 💡 (*Track B*, `dates.ts`): the Indonesian month view starts on Minggu; many Indonesian calendars start on Senin. Worth asking the user once; keep Sunday for English.
5. **Heading spacing in spaced style** 💡 (*Track A*): after `## The Harbour at Night` the gap equals a paragraph gap; a heading usually keeps a little more space above than below. Leave as is unless ⚡1's change makes it stand out.
6. **The bookmark at an end** 💡 (*Track B*; left for M4: an inset would break P1 #11's "at that height ±1 px", so it needs a DoD change first): a last scene with 0 words sits at `at ≈ 1`, the notch at the very top of the rule touching the vertical total's baseline area (`39-spine-trash.png`); a 4 px inset at both ends would keep it off the rule's caps.

## Quick wins

1. ⚡1: a non-paragraph neighbour turns a book separator into a spaced one (one condition in the gap decoration, one CSS rule).
2. 💡2: one i18n key for system monospace fonts.
3. 💡6: clamp the notch's `bottom` to `calc(4px + var(--at) * (100% - 8px))`.

## Verdict

P1 passes the design exit bar (§12 P1 #23): **no ⚠️ fatal item**. ⚡1 is listed for track A (fix in the P1 integration pass if cheap, otherwise M4, reason: it changes how quotes and lists sit in book style, which the user should see while dogfooding). The 💡 items are listed for M4. WebKitGTK and the long-series feel in the Windows exe remain [manual] for the user.

## P1 integration pass (2026-10-22, 14:20–15:00)

Re-read after the fixes, from the full `scripts/check-m1.sh` run (RESULT: PASS): `test-results/design-review/35-editor-spaced.png`, `36-editor-book.png`, `37-margin-details.png`, `38-empty-desk.png`, `39-spine-trash.png`, `40-settings-writing.png`, `42-date-picker-id.png`, `43-light-margin-details.png`, `details-toggle.png` (18 frames: the form grows downward only, the synopsis and the text column don't move), and the real exe's `test-results/real-smoke/smoke-writing.png` (Georgia, book indents in WebView2). No ⚠️ item; ⚡1 fixed; 💡2 fixed; 💡3, 💡4, 💡5, 💡6 open for M4.
