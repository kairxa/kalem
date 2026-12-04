# M7a design review: the plot grid, story beats, the context stack and the beat chip

Integration pass, 2026-10-24. Method: `.claude/skills/kalem-design-review` (Huashu critique), against `design-demos/direction-approved.md` (Utsuwa), the mockup `design-demos/3-designer.html` and its corkboard shot `design-demos/shots/3-designer-corkboard.png` (the grid is meant as a quiet ledger of the corkboard's cards). Every PNG below was opened and read. The review judges only what M7a ships; the Snowflake path, families and Lore are M7b (not defects).

## Screenshots read

Review shots (1440×900, mock), first from the integration's first full Playwright run (before the fixes below), then from the full gate run after them (`145` retaken after its capture fix):

- `test-results/design-review/140-plot-empty.png`, `141-plot-planned-input.png` (seed `plot-empty`, grid-first)
- `test-results/design-review/142-plot-grid-beats.png`, `143-plot-story.png`, `144-plot-card-menu.png`, `145-plot-drag-add.png` (seed `plot`)
- `test-results/design-review/146-structure-sheet.png`, `147-write-context.png`, `148-beat-menu.png`, `149-spine-beats.png`
- `test-results/design-review/150-plot-grid-light-id.png`, `151-write-context-light-id.png` (Utsuwa Light, Indonesian)
- the frame strips `test-results/design-review/plot-card-settle.png` (Alt+→, the FLIP settle) and `context-stack.png` (unfolding)
- the new baselines (committed, the durable record): `e2e/__screenshots__/app/visual.spec.ts/plot-empty.png`, `plot-planned.png`, `plot-cell-input.png`, `plot-grid.png`, `plot-grid-light.png`, `plot-beats.png`, `plot-beats-light.png`, `plot-story.png`, `plot-card-menu.png`, `plot-drag.png`, `plot-id.png`, `structure-sheet.png`, `write-context.png`, `write-context-light.png`, `write-context-folded.png`, `beat-menu.png`, `theme-high-contrast-plot.png`, `theme-paper-plot.png` (plus the unchanged `spine-beats.png`, `theme-glass-plot.png`)
- the title bar, cropped from `editor` and `binder-light` before and after (HEAD vs this pass)
- the real app (WebView2): `test-results/real-smoke/smoke-plot-stub.png`, `smoke-plot-move.png`, `smoke-beat.png`

## Score: 8.0 / 10

Concept (gate): 8. One sentence: *the corkboard's cards laid out as a ledger, plotlines as ruled lines and chapters as columns, with the book's structure pencilled above in faint ticks, and the Write view only ever hinting at where you are.* Not capped.

| Dimension | Score | Why |
|---|---|---|
| Philosophy alignment | 8.5 | The grid reuses the corkboard's card (serif title, status-coloured 2 px rule, quiet sans meta) on the vessel's dark ground with hairline rules; no fills, no coloured lanes. A stub is a pencilled card (dashed hairline, "Not written yet" in italic). Beats are hollow / filled ticks and outlined chips, never louder than the scenes. The context stack lives inside the synopsis note as one line of crumbs. |
| Visual hierarchy | 8 | Cards lead; row titles (serif, small-caps "PLOTLINE" kicker) and column titles (part kicker over the chapter) frame them; the toolbar is one line of quiet pills. The beats row sits above the headers and reads as an annotation. With beats on, the row is tall (two lines of unplaced chips, `142`): see 💡3. |
| Craft | 7.5 | Consistent radii, hairlines and type with the corkboard and the M2 menus. Fixed in this pass: a collapsed card menu at the bottom edge (⚠️1), the Contents sheet's shadow cut where the grid starts (⚡3), the title squeezed by five tabs (⚡2), raw ISO dates in story headers (⚡4). |
| Functionality | 8 | Every state reads at a glance: stub vs written card, planned column (italic title, dashed rule), the drop target (akari wash + bar; dashed bar for Shift-add), the focused empty cell's "+ Type to add a scene". Keyboard-first throughout. |
| Originality | 8 | Grid-first planning in the same vessel (no separate planner), beats measured against the real word count ("Midpoint · 88 %"), and the context stack as a margin note rather than a breadcrumb bar. |

## Keep

- The cards (`142`, `plot-grid.png`): the corkboard's card exactly, in 224 px columns; the status rule in the status's colour, the beat as a small-caps akari label, the count right-aligned in ink-3.
- The stub (`plot-grid.png`, "Letters in the Tide"): a dashed hairline border, "Idea" in nezumi, "Not written yet" in italic ink-3. It reads as pencil, not as an error.
- Planned columns (`141`, `plot-planned.png`): "PLANNED" kicker, italic serif title, a dashed rule under the header row; they look provisional without any badge.
- The beats row (`142`): outlined chips "Opening Image · 0 %" in the column of their first scene, the unplaced ones in a quiet tray headed "NOT PLACED", and a ruler of hollow (expected) and filled (actual) ticks across the grid's top.
- The structure sheet (`146`): the Compile/Import sheet family (from the right, scrim), one row per beat with name / at / ends at, a quiet "+ Add beat", Save as the outlined pill.
- The Write view (`147`, `151`): the kicker reads "CHAPTER 1: THE LAST FERRY · Draft · Catalyst", the beat chip a sibling of the status chip; the context stack's crumbs on one line, unfolded into BOOK / PART / CHAPTER with small-caps labels and the serif italic of the synopsis, above SYNOPSIS, joined to the title by the note's own leader.
- The strips: Alt+→ settles in one direction with a stable last frame; unfolding the stack pushes the synopsis down smoothly with no overlap in any frame.
- Indonesian (`150`): "Alur", "Urutan naskah / Urutan cerita", "Tambah alur", "BELUM DITEMPATKAN", "Titik Tengah · 88 %"; nothing truncates that doesn't in English.

## Fix (ranked)

1. ⚠️ **The card menu near the bottom edge collapsed** (`144`, first run) — **fixed**. Current: Shift+F10 on "Cap Pos" (the last row at 900 px) drew a 10 px empty box with "Open" and "Plotlines" spilling over the card. Problem: RowMenu flips up (`.up`: `top:auto; bottom:100%`) but the card's own `top: 26px` override won, so both edges were pinned. Fix: the host overrides now apply `top` only `:not(.up)` (plot card, row and column menus, and the M2 corkboard card, which had the same latent bug). Test: `plot.spec.ts` › "near the window's bottom the card menu opens upwards as a whole box" (fails with the old CSS: height 10).
2. ⚡ **Five tabs squeezed the title** (crops of `editor` / `binder-light`) — **fixed**. Current: at 1440 px "Kapal Lentera · The Lantern Ferry | Platform at Dusk" became "The Lant… | Platform at D…", and with Contents open "The …". Problem: each tab reserves room for its hover key hint (opacity 0 at rest). Fix: below 1,600 px the hints are `display:none` (the shortcuts stay in `aria-keyshortcuts`) and the crumb's reserve drops from 330 to 215 px: the full title shows again at 1440. `views.spec.ts`'s real-size checks (1280, 720–1000) pass.
3. ⚡ **The Contents sheet's shadow stopped where the grid starts** (`plot-grid-light.png`, `143`) — **fixed**. Current: the drawer's 12 px shadow showed beside the view's header, then cut off at the grid's top edge. Problem: the grid's sticky headers (z-index 1–6) shared the drawer's (z 2) stacking context. Fix: `isolation: isolate` on the Plot view's root.
4. ⚡ **Story headers showed raw ISO dates** (`143`, first run) — **fixed**. Current: "1989-08-14" over the second story column while the Write colophon shows "14 Aug 1989" for the same field. Fix: `labels.ts › columnLabel` formats a calendar `story_date` with `formatIsoDate` (free text like "14 Aug 1989, dusk" stays as written).
5. ⚡ **The placeholder kicker carried "· Planned" inside the part's kicker** — **fixed** (DoD #8 wants the kicker to be the part). "Planned" is now a sibling span in the same quiet line; the test asserts the kicker text exactly.
6. 💡 **Shift-add vs move during a drag** (`145`): the add bar is a 2 px dashed akari line, the move bar solid; at a glance they're close. Suggest a small "+ Kai's letters" label at the bar's end in add mode. Left for M7b's polish: the mode is announced by `data-drop-mode`, the bar style and the result.
7. 💡 **The empty-cell hint stays under a drop** (`145`): "+ Type to add a scene" remains visible inside the highlighted target cell. Hide it while `data-drop="true"`.
8. 💡 **Long kickers truncate** in 248 px columns ("PART TWO: UNDERTOW · PLAN…"). Wrap to two lines, or put "Planned" in the title line's italic.
9. 💡 **The beats row is tall with many unplaced beats** (`142`: two lines of chips before the first card). Fold the tray to one line with "+ 9 more" when it wraps.
10. 💡 **The empty project's toolbar sits beside a short title** (`140`) but under a long one (`142`): a flex-wrap effect. Pin the toolbar under the title for one stable place.

## Quick wins

1. Hide the empty-cell hint while a cell is a drop target (one CSS rule).
2. Add-mode label at the drop bar's end.
3. Let the column kicker wrap to two lines instead of truncating.

## Verdict

No ⚠️ fatal item is left: the one found (the collapsed card menu) is fixed with a regression test. Every ⚡ important item (2–5) is fixed in this pass and in the baselines. The 💡 items (6–10) are listed for M7b's polish; none blocks M7a.
