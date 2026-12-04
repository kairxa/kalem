# P1 report: paragraphs, the Write margin, spine marks and scale, editor typography, dates

This is the final state after the review fixes: 11 confirmed findings were fixed, and the 2 rejected findings are discussed below. Every [auto] item ran in the final gates on 2026-10-22:

- `scripts/check-m1.sh` (full): **RESULT: PASS**, 14/14 steps.
  - cargo test: 298 passed, including `core::tests::scale::long_series_opens_lists_and_writes_within_budget` and the `core/fonts.rs` tests.
  - Vitest: 716 passed.
  - Playwright chromium + review: 406 passed. The `guard.spec` ✘ lines are its expected failures.
  - perf: 10 passed.
  - no openssl, build-win, the exe + setup check and xbuild-spike all passed.
- `e2e/real/run-smoke.sh --launch` (= `scripts/run-win.sh release --cdp`, then the smoke) against the final exe: **RESULT: PASS (34/34 steps)**. The last step closes the app and checks that `kalem.exe` exited. `scripts/run-win.sh --stop` was run afterwards, and nothing is left running.

## DoD table (ARCHITECTURE §12 P1)

| # | Item | Result | Evidence |
|---|---|---|---|
| 1 | Enter / Shift+Enter bytes, lists, quotes, code, CRLF, undo, IME, paste | PASS (auto + real) | Vitest `paragraphs.test.ts` › Enter and Shift+Enter; `paragraphs.spec.ts` › P1 #1. Real: "P1 #4: Enter writes \n\n and Shift+Enter \\ + \n" → `"First paragraph\n\nSecond paragraph\n\nline one\\\nline two"` |
| 2 | A separator never takes the caret; arrows, Shift+arrows, click, Backspace/Delete | PASS | `paragraphs.spec.ts` › P1 #2. New: Enter at a paragraph's start puts the caret on the new empty line, and Backspace there gives the exact bytes back (book and spaced). Backspace/Delete next to a run of ≥ 2 blank lines first trims the run to one (Vitest + Playwright) |
| 3 | Display: spaced 0.25–0.75 of a line, book ≤ 2 px + 1.6em indent; live switch | PASS | `paragraphs.spec.ts` › display. New: from Enter to the first letter, the caret line moves neither up nor sideways (top ±1 px, left = the glyph width only), in book and spaced; Vitest "the first letter changes no decoration" |
| 4 | Never normalised; one char = one line; counts.json | PASS (auto + real) | `paragraphs.spec.ts` › P1 #4 now snapshots the disk and the IPC mark **before** the first open and checks that the body on disk is the fixture, unchanged by the open. Rust and mock counts.json pass. Real: as in #1 |
| 5 | imeSafeDecorations; keystroke p95 | PASS (auto + real) / MANUAL-PENDING (WebKitGTK) | perf: write-book p95 4.8 ms, focus-book 4.8 ms, write-spaced 5.3 ms, focus-spaced 5.0 ms (budget 16). Real WebView2 p95 9.9 ms (budget 33). WebKitGTK still needs a human measurement |
| 6 | Details folded by default; persists; hidden in focus | PASS | `margin.spec.ts` › P1 #6. New: folding keeps unsaved drafts. A failed save, folded before or after the failure arrives, comes back on unfold and the next blur saves it; the same holds for a keyword whose save failed and for a date that doesn't parse |
| 7 | Colophon opens Details at the field; plain text < 1,181 px; rename regression | PASS | `margin.spec.ts` › P1 #7; `flows.spec.ts` rename tests. New: a rename box keeps focus and its keys when a row arrives above it at a group boundary (seed `series`, rows 63/64/127) |
| 8 | editor-empty centred | PASS | `margin.spec.ts` › P1 #8 (1280×820, 1000×700, Contents open and folded, en and id) |
| 9 | Details motion ≤ 250 ms, column x fixed, reduced motion | PASS | `visual.spec.ts` › details-toggle / details-fold strips; reduced motion |
| 10 | One spine mark, precedence, tile clicks, no IPC | PASS | `spine.spec.ts`, Vitest `spine.test.ts`. New: at 1440×900, on a sheet that can't scroll, a tile's mark gives way when a scene opens, a row is chosen or the view changes. It holds while the desk shows that section (Collections tile → a collection's board) |
| 11 | Bookmark: manuscriptPosition, place, updates without binder_tree, reveal | PASS | `spine.spec.ts`. The unit test now uses "Platform at Dusk" and asserts that chars differ from words by > 0.01. The scene-switch test now asserts no `binder_tree`. Vitest `tree.test.ts` uses chars that are not proportional to words |
| 12 | Mock scale (seed series) | PASS | perf: open 745 ms (≤ 1,500); scroll rAF p95 8.3 ms, 0 long tasks (≤ 25 / 100); switch p95 40 ms (≤ 150); corkboard 58 ms (≤ 300); typing p95 7.7 ms with 3 autosaves (< 16). The sticky Contents groups added no cost |
| 13 | Rust scale (2,000 docs) | PASS | `core/tests/scale.rs` passed in `cargo test` |
| 14 | Settings › Writing fonts | PASS (auto + real) | `writing.spec.ts` › P1 #14. Real `smoke-writing.png` (opened): Georgia applied |
| 15 | Sliders, Reset, focus mode | PASS | `writing.spec.ts` › P1 #15. New: at 1280×820 with Contents open, `settings-column-fits` says "This window fits 588 px. Fold Contents for more room." and disappears at 520. With Contents folded at 900, it shows the Indonesian text. Visible in the real `smoke-writing.png` |
| 16 | Missing font fallback; bundled fonts; FONTS.md | PASS (auto + real) | `writing.spec.ts`, `fonts.spec.ts`. Real: `fonts_list` 240 families incl. Segoe UI. The font step now proves the face renders: canvas width 340.7 px for Georgia against 386.0 px for the monospace fallback |
| 17 | core/fonts.rs, cache, fontdb cross-build, OpenSSL gate | PASS | cargo test; build-win; no openssl. The cache itself is not tested directly (see rejected finding 2) |
| 18 | dates.ts format/parse | PASS | Vitest `dates.test.ts`. New: years before 1000 are shown with four digits ("1 Mar 0850"), and a round trip formatIsoDate → parseUserDate holds for 0001–9999 in en and id |
| 19 | DateInput, no input[type=date], locale everywhere | PASS (auto + real) | `dates.spec.ts`. New: an early year picked in the calendar commits `0850-03-02` (the ISO value directly) and is re-saved from its own text. Real "P1 #19" → `revised_on: "2026-10-20"`, shown "20 Oct 2026" |
| 20 | en/id strings, axe, Tab | PASS | i18n lint + key parity; axe sets in `margin`, `writing`, `dates`, `spine`, `visual`. New keys: `settings.columnFits`, `settings.columnFitsContents`. The `settings.resetTypography` label changed |
| 21 | Baselines, review shots, strip | PASS | One deliberate re-baseline, `font-picker.png`: the reset now reads "Reset to defaults". I opened the diff, and only that label changed. `collections` / `collection-editor` were kept: the pin rule keeps Collections marked there |
| 22 | Gates + real smoke | PASS | check-m1 RESULT: PASS (14/14); smoke 34/34 |
| 23 | Design review; dogfooding | MANUAL-PENDING | `docs/reviews/P1-design-review.md` (8.2/10, no fatal item). The user still has to dogfood |

## What was fixed (review findings)

1. **Early-year dates** (`dates.ts`, `FieldControl.svelte`): `formatDate` pads years below 1000 to four digits, so the shown text parses back. A calendar pick commits its ISO day directly (`commit({ ok: true, value: iso })`) instead of re-parsing the formatted text. Parsing still needs a four-digit year, so "20 Oct 26" is refused, never read as year 26.
2. **Folding Details dropped a failed draft** (`Inspector.svelte`, `FieldControl.svelte`, `KeywordsInput.svelte`): DoD #6 requires the form out of the DOM, so it stays unmounted. Each control now hands its unsaved draft to the Inspector (`onkeep`) when it goes, or when a save fails after it went, and gets it back (`kept`) on the next mount. Keywords do the same, and a failed keyword save puts its text back in the box.
3. **A row being renamed was rebuilt across a group boundary** (`binder/chunks.ts`, new; `Binder.svelte`): Contents groups are now sticky and keyed by a stable key. A row keeps its group when rows come or go above it. New rows join the group they land in until it holds 128, and a dragged row joins the group it lands in. Vitest `chunks.test.ts` covers this, and the Playwright regression fails on the old code (checked).
4. **ux-1, Enter at a paragraph's start** (`paragraphs.ts`): the caret goes onto the new middle line, which stays held and visible, with a plain gap on both sides and the indent. Backspace then gives the bytes back. A new `trimRun` command makes Backspace/Delete next to a run of ≥ 2 blank lines first trim the run to one.
5. **ux-2, the first-letter jump in book style** (`paragraphs.ts`): a held blank line next to a separator counts as a paragraph. The gap above it is plain (not `data-gap="block"`) after a paragraph, and in book style it is indented already. The new Playwright test fails on the old code (checked).
6. **ux-3, the column slider looked dead** (`WritingSettings.svelte`): a ResizeObserver on the Write view's text column shows "This window fits N px." (plus "Fold Contents for more room." while Contents is open) whenever the window caps the setting. Both strings are in en and id.
7. **ux-4, the spine mark stuck on a tile's section** (`ui.svelte.ts` `unpinSection`/`watchSection`, `contentsSection.ts`, `Spine.svelte`, `spine.ts` `deskSection`): the pin is released when a scene opens, a row is chosen, or the view or board changes, unless the desk now shows the pinned section. The new Playwright test fails on the old code (checked).
8. **ux-5**: "Reset to defaults" / "Kembalikan ke bawaan", with ARCHITECTURE §12 P1 #15/#20/§14 and the code comments updated.
9. **Bookmark unit test was vacuous**: as described in DoD #11 above (e2e on "Platform at Dusk"; Vitest with non-proportional chars).
10. **Smoke font check was vacuous** (`e2e/real/smoke.mjs`): `document.fonts.check` was replaced by a canvas width comparison against the monospace fallback, and a match fails the step.
11. **Normalise test snapshot after open** and **scene switch without binder_tree**: as described in DoD #4 and #11.

Docs: `src/lib/ipc/contract.md` § Paragraphs on disk (Enter at a start, run trimming, the held line counting as a paragraph); ARCHITECTURE §12 P1 has a "P1 review fixes" line before *Deferred*; the kalem-verify skill has its spec table, re-baseline list and smoke step updated. No new dependencies, no IPC changes, no Rust changes.

## Rejected findings (context)

- **tests-scale-open-partial**: I agree with the rejection. DoD #13 scopes the budget to `Project::open`, and `scale.rs` times exactly that. The untimed history setup (`Store::open` + `dirty()`) on 2,000 docs has not been measured. It is a candidate check for M4, not a DoD failure.
- **tests-fonts-cache-unproven**: this is real as a test gap. No test proves the `OnceLock` in `commands/fonts.rs`, and the smoke's "same list twice" would also pass on a rescan. The frontend memoises the call per page, so the behaviour holds in practice. I left it as a known gap.

## Deliberate behaviour changes in the review fixes

- Backspace at a paragraph start next to two or more blank lines now trims them to one first. A second Backspace joins the paragraphs, as before. DoD #2's "removes the whole separator" still holds for a one-line separator.
- Enter at a paragraph start leaves the caret on the new empty line, not at the start of the moved paragraph.
- Dates before year 1000 show four-digit years ("24 Aug 0079" instead of "24 Aug 79").
- With Contents open, a tile's mark now gives way to the scroll position after a desk action. On a short sheet this means Manuscript.

## Known issues

- WebKitGTK keystroke latency (#5) and the dogfooding (#23) are manual.
- The polish items in the design review are still open: 💡3 (the calendar opens upward over the field), 💡4 (Indonesian week start), 💡5 (heading spacing in spaced style) and 💡6 (bookmark inset at the ends).
- Sticky Contents groups: if more than 128 − (group size) rows are added into one group at once, the rows after them in that group move to a new group and are rebuilt. A rename box in exactly that spot would lose focus. This is far rarer than the old case, which happened on any single insertion near a boundary.
- The `fonts_list` cache has no direct test (see above).

## Manual steps for the human

1. Dogfood the default (book) style: write forward at the end of a scene, press Enter at a paragraph's start, then Backspace, and check that nothing jumps.
2. In the WSLg window (`scripts/dev-wslg.sh`), type on a long scene and judge latency by eye (WebKitGTK has no automation here).
3. Open Settings › Writing at your usual window size and check that the column-fits note reads well in en and id.
4. Optionally decide on the Indonesian week start (design review 💡4).
