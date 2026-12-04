# M6a design review: comments, footnotes, suggestions, swatch rings

Integration pass, 2026-10-23. Method: `.claude/skills/kalem-design-review` (Huashu critique), against `design-demos/direction-approved.md` (Utsuwa) and the mockup `design-demos/3-designer.html` (`.note.cmt`, `.note.fnote`, `.cm`, `.fn`). Every PNG below was opened and read; the review judges only what M6a ships (revision rounds and the Research folder are M6b: not yet built, not defects).

## Screenshots read

Fresh, `bun run e2e --project=review -g "M6a|suggestion-bar"` (1440×900, mock):

- `test-results/design-review/106-comment-note.png`, `107-comment-note-hot.png`, `108-footnote-note.png`
- `test-results/design-review/109-suggestions.png`, `110-suggestions-active-line.png`, `111-suggestion-bar.png`
- `test-results/design-review/112-editor-menu-review.png`, `113-format-menu-review.png`, `114-comment-editing.png`
- `test-results/design-review/115-compile-docx-review.png`, `116-light-annotated.png`
- `test-results/design-review/117-paper-annotated.png`, `118-high-contrast-annotated.png`, `119-glass-annotated.png`
- the frame strip `test-results/design-review/suggestion-bar.png`
- the new and re-made baselines in `e2e/__screenshots__/app/visual.spec.ts/` (`comment-note*.png`, `footnote-note.png`, `suggestions*.png`, `suggestion-bar.png`, `annotated-light.png`, `theme-*-annotated.png`, `settings-themes*.png`, `select-open*.png`, `compile-sheet*.png`, `format-bubble*.png`, `editor-menu.png`, `format-menu.png`, `link-popover.png`)
- the real app: `test-results/real-smoke/smoke-comment.png`, `smoke-footnote.png` (WebView2, Utsuwa Light)

## Score: 8.1 / 10

Concept (gate): 8. One sentence: *a proofreader's margin on the same vessel: notes stand in the margin by their lines, joined by hairlines, and the page itself stays clean.* Not capped.

| Dimension | Score | Why |
|---|---|---|
| Philosophy alignment | 8.5 | The comment arrives as a red-pencil note in the true margin (small-caps "COMMENT" in shu, a hairline leader to its line), the footnote in akari with its serif number; the page only carries a 12 % wash and a hairline under the highlighted words. Nothing on the desk asks for attention. |
| Visual hierarchy | 8 | Prose first; the suggestion marks (koke wash and underline for insertions, `--del-ink` strike for deletions) read at a glance yet stay quieter than a Codex mark. On the caret line in active-line mode the raw marks come back small and sans, which is the M5a rule. |
| Craft | 8 | Notes sit level with their lines (the layer's rules hold, `notes.spec`), leaders and dots in the note's ink, rings on swatches give Utsuwa Dark an edge on dark sheets. The suggestion bar shares the bubble's chrome, radius and placement exactly. |
| Functionality | 8 | Every action has a visible place: the bubble's two new glyph buttons, the menus' Comment / Footnote and the review group with its disabled reasons ("Put the caret in a suggestion", "Part of this text is already marked."), Accept / Reject on the bar, Resolve and Delete on the notes. Keyboard: Ctrl+Alt+M / Ctrl+Alt+F, Enter / Esc leave a note. |
| Originality | 8 | The margin idea now carries three kinds of notes on one layer without a sidebar, a panel or a pop-up. |

## Keep

- The comment note: shu header, ink body, the resolve tick at the right edge; hot from either end (`107`): the note steps 3 px left, the leader brightens, the highlight goes to 24 %. Exactly the mockup's `.note.cmt` / `.cm.hot`.
- The footnote superscript (`.fn`): akari, sans 12 px, raised; the note's `FOOTNOTE 1` with the serif lining numeral (`.num`).
- Suggestions at rest (`109`): "hundreds" struck in del ink, "dozens" on the koke wash, the deleted "loose" struck: legible in all five built-in themes (`117`–`119`, `116`), never louder than the dotted Codex marks.
- The suggestion bar (`111`, the strip): a sibling of the bubble, same 150 ms fade-and-rise, nothing else moves.
- The Compile sheet (`115`): Suggestions and Comments are two more quiet Selects at the foot of the preset; the DOCX labels speak Word ("As Word comments", "As tracked changes").
- The swatch rings (`settings-themes*.png`): a 1 px `--line` ring separates every swatch from the sheet; the chosen card keeps the lantern hairline outside it.

## Fix (ranked)

No ⚠️ fatal item.

1. ⚡ **A note being written was pushed away from its line by the caret's Codex card** (seed `mockup`, Ctrl+Alt+F after "eighty-nine": the Tokio card comes first on that line and pushed the new footnote note ~130 px down, its leader slanting across three lines). **Fixed:** while a comment or footnote note's text box has the focus, the caret's Codex card gives way (`CodexCard.svelte`, `notes.writing`); a card the pointer asked for still shows. The note now stays level with its line while it is written (`footnotes.spec` ±4 px; mutation: removing the rule fails both modes).
2. ⚡ **After focus mode, the review notes vanished or stood far from their lines** (found by `notes.spec`, flaky 6/16): the notes' text boxes were fitted (`autosize`) while the margin unfolded from 0 px and stayed hundreds of px tall, so the layer hid the notes after them. **Fixed:** `autosize` refits when the box's width changes (one rAF later). Test: `notes.spec` › M6a "hidden in focus mode" now checks the full layout after leaving focus mode (fails 4/4 without the fix).
3. ⚡ **The footnote note sat 4 px above its line** (it was measured on the raised superscript's box). **Fixed:** the note is anchored on the character before the reference (its line), as the comment and Codex notes are.
4. 💡 On the caret line in active-line mode a comment's text shows twice: inline (`{>>Decide the colour…<<}`, small shu sans) and in its note (`106`). It is DoD #4's rule (every mark shows on the active line); a later polish could show only `{>>…<<}` as a collapsed chip there. Left as is (DoD).
5. 💡 In active-line mode, a click into a suggestion reveals its marks, so the line reflows and the span can wrap; the bar then sits over the first part, 6–12 px above it, which can cover the line above (`111`). Same rule as the bubble (M5a); left as is.
6. 💡 The disabled-reason text in the menus (`112`: "Part of this text is already marked.") is ink-3 at 12 px: legible, but long reasons crowd the shortcut column. Fine at today's lengths.

## Quick wins

1. (done) The Codex card yields while a note is written.
2. (done) `autosize` refits on width changes.
3. (open, 💡4) A collapsed `{>>…<<}` chip on the active line instead of the full comment text, once the DoD allows it.

## Verdict

No ⚠️ fatal items; the three ⚡ items found during integration are fixed with regression tests. M6a passes the design bar. Open for later: 💡4–6 above (with reasons), and, from DoD #29, the user's dogfood on the Windows exe.
