# M3 design review (Utsuwa)

Method: `.claude/skills/kalem-design-review/SKILL.md` (Huashu critique rubric), against `design-demos/direction-approved.md`, `design-demos/3-designer.html` and the baselines. Scope is what M3 ships (ARCHITECTURE §12 M3): the History view (versions by day, snapshots, compare inline / side by side, restore), the Writing tab, project search and replace in the Contents sheet's place, the Conflicts tab and the merge editor, the snapshot sheet, the spine's search and history tiles with the conflicts badge, and their motion (Contents ↔ Search crossfade, compare fade-in). They are judged as new views of the same vessel: prose first, chrome receding, one ink per meaning, and no git word or hash anywhere. Comments with hairline leaders, Codex mentions, revision marks and the names generator are later milestones ("not yet built", not defects).

## Screenshots reviewed

I opened and read every image listed here. None of the judgements are inferred from code.

- **Key views** (mock, 1440×900; read at 09:56 on 2026-10-22 by the harness track, re-read after the integration pass from the final `scripts/check-m1.sh` run): `test-results/design-review/23-history.png` … `34-restore-confirm.png` (`23-history`, `24-history-side`, `25-history-project`, `26-light-history`, `27-writing`, `28-search`, `29-conflict`, `30-conflict-merge`, `31-snapshot-sheet`, `32-id-history`, `33-id-writing`, `34-restore-confirm`), and for the carried-over M2 items `test-results/design-review/{15-corkboard,18-inspector,19-collections,22-card-menu}.png`. Regenerate with `bun run e2e --project=review` (they land in `test-results/design-review/`).
- **Frame strips** (slowed 10×): `drawer-swap.png` (Contents ↔ Search, 9 distinct frames), `compare-in.png` (10 distinct), `view-switch.png` (M2, re-checked). Paths in the kalem-verify skill's artifact table.
- **Baselines** (new): `e2e/__screenshots__/app/visual.spec.ts/{history,history-side,history-light,history-project,stats,search,conflict,conflict-merge,snapshot-sheet}.png`.
- **Real exe** (WebView2, Windows light, 1280×820): `test-results/real-smoke/smoke-history.png`, `test-results/real-smoke/smoke-conflict.png`.

## Integration pass (M3 close-out, 2026-10-22)

The orchestrator's integration pass fixed both ⚡ items and six 💡 items, then re-read the re-baselined shots (`e2e/__screenshots__/app/visual.spec.ts/{stats,conflict,conflict-merge,history,history-project,search}.png`), the fresh review set in `test-results/design-review/` (23–34, read: `25-history-project`, `27-writing`, `28-search`, `33-id-writing`, `34-restore-confirm`), the `drawer-swap.png` strip (one direction, stable end) and the real exe's `test-results/real-smoke/smoke-history.png` and `smoke-conflict.png`:

- ⚡1 **fixed**: the Writing bars use new tokens `--chart-ink` (dark `oklch(0.53 0.05 240)`, light `oklch(0.6 0.07 245)`) and `--chart-neg` for negative days; today's bar and the hovered one take the full `--ai`. `tokens.test.ts` checks both are ≥ 3:1 on `--bg` and quieter than `--ink-2`. The prose and the title are the loudest things on the tab again (`stats.png`).
- ⚡2 **fixed**: the merge box grows with its text (no inner scroller, no resize handle), so mine and theirs scroll together in the view (`conflict-merge.png`).
- 💡3 **fixed**: a fold whose versions share a minute shows one time ("08:09").
- 💡4 **fixed**: the restore prompt names a snapshot by its title and any other version by its time ("Put the version from 20 Oct, 11:05 back in this scene?" / "Kembalikan versi 20 Okt 11.05 ke adegan ini?").
- 💡5 **fixed**: an insertion that is only whitespace is a koke hairline where it went in, not a tinted sliver.
- 💡6 **fixed**: in project scope the compared scene's name is a small-caps kicker above the compare, not a third item in the toggles row (`history-project.png`).
- 💡7 **fixed**: the conflict header shows where the scene lives in the binder (Part One: Low Tide › Chapter 1: The Last Ferry; nothing for a top-level scene, so the title isn't said twice, as the real exe showed in `smoke-conflict.png`); the raw path is its tooltip, and non-scene files (`kalem.yaml`, `_folder.yaml`) still show their path (`conflict.png`).
- **New, fixed**: the search preview drew "ferry" struck and "boat" underlined touching, reading as one word "ferryboat" (`28-search.png`); the insertion now sits 3 px after the deletion (`search.png`).
- 💡8 **partly fixed**: `version-changes` uses a sprite arrow icon. The "Replaced “ferry” → “boat”" row keeps U+2192 (the DoD's own wording), which still comes from a system font: M4.
- 💡9 **open (M4)**: the Contents ↔ Search crossfade still double-exposes briefly. A sequential fade would leave a near-blank frame, which the strip test rightly refuses; the fix is to fade the old panel faster than the new one comes in, done together with the M2 view switch.

## Score

**Total: 8.0 / 10** (good) at the track review; **8.4 / 10** after the integration pass (craft 8.5, hierarchy 8.5: the chart no longer outshouts the prose, the merge box and the conflict header read as finished).

| Dimension | Score | Why |
|---|---|---|
| Concept | 8 | History is a quiet ledger beside the page: days as small headings, snapshots as named serif entries, everything automatic folded away, and the compare is the manuscript itself with its changes marked. |
| Philosophy alignment | 8 | One ink per meaning holds: koke for what was added, nezumi strike for what went, shu only for the conflict dot, akari only for selection and focus. The git machinery never shows: no id, hash, "commit" or "branch" (checked by `history.spec.ts` in text and accessible names). |
| Visual hierarchy | 8 | The 38 px serif title, the serif version names, then sans meta in `--ink-3`; the compare body uses the editor's serif at reading size, so the prose stays the loudest thing on the page, except in the Writing tab (Fix ⚡1). |
| Craft quality | 7.5 | Rows, pills and the segmented scope share the radii and hairlines of M2. Rough edges: the merge box's fixed height, a one-time range ("08:09–08:09"), a lone whitespace insertion drawn as a tinted sliver, a raw file path in the conflict header. |
| Functionality | 8.5 | Every list is one tab stop with arrows and Enter; restore asks first and says what happens to the current text; search shows the replacement inline before anything is written, and Undo is right there. The badge, the tab count and the toast make conflicts hard to miss without shouting. |
| Originality | 7.5 | The folded day rows and "Restored to 'Before the rooftop rewrite'" read like a writer's notebook, not a VCS log. The search panel and the chart are competent but conventional. |

The concept gate passes (8 > 5), so the total is not capped.

## Keep

- **Versions as a writer's ledger:** local-day headings ("Thursday 22 October", "Kamis, 22 Oktober"), snapshots in the serif with a small camera glyph, automatic versions folded into one quiet "3 checkpoints" row with its time span and net delta, unfolded rows that say why ("after a pause", "while writing").
- **Compare in the manuscript's own type:** additions underlined with a faint koke wash, deletions struck in nezumi, the "+16 words −0 words" header from the backend's counts, Side by side and Characters as two small toggles. The Japanese char compare marks exactly 駅の and 静かに.
- **Restore that explains itself:** the inline confirm ("The text as it is now is kept as a checkpoint first") instead of a modal, and the result named after the snapshot.
- **Search in the sheet's place:** the find / replace pair, three glyph toggles with `aria-pressed`, results grouped by scene in the serif with the line number, and the preview as `ferry→boat` struck and underlined in the same inks as the compare.
- **Conflicts:** a shu dot and a count on the History tile, the same dot in the list, mine | theirs side by side, three plain choices ("Keep mine", "Take theirs", "Merge by hand"), nothing merged behind the writer's back.
- **The snapshot sheet:** the Settings sheet's form, one optional name, a sentence that says what a snapshot is, and the shortcut as a kbd hint.
- **Light and Indonesian:** the washi set keeps the hierarchy; "Riwayat / Versi / Tulisan / Konflik", "titik simpan", "Pulihkan versi ini", 08.09 times and 6.542 grouping all fit.
- **Motion:** the compare fades in (0.22 s, one direction, a stable end); the Contents ↔ Search swap is a 0.2 s crossfade; both are off under reduced motion.

## Fix

### ⚡ important (frontend; for the M3 fix pass or listed for M4)

1. **The Writing chart is the loudest thing on the page** ⚡ important.
   - **Current:** solid `--ai` bars at full opacity (`StatsChart.svelte` `.bar { fill: var(--ai) }`), a block of saturated blue brighter than the serif prose and the title (`27-writing.png`, `33-id-writing.png`).
   - **Problem:** Utsuwa asks for "one quiet chart"; here the chart outshouts the manuscript and the progress column beside it.
   - **Fix:** `fill: color-mix(in oklch, var(--ai) 62%, var(--bg))`, tuned so the bars keep ≥ 3:1 against `--bg` (WCAG 1.4.11, measure it); full `--ai` only for the hovered bar and today's; the same mix in light. Re-baseline `stats.png`.
2. **The merge editor is a small fixed box** ⚡ important.
   - **Current:** `conflict-merge-text` is about 320 px tall in a 280 px column (`30-conflict-merge.png`); mine shows about 7 lines while theirs runs to the bottom of the page.
   - **Problem:** merging by hand means scrolling inside a small box while comparing against a long column; the two sides don't line up.
   - **Fix:** let the textarea grow with its text (`field-sizing: content; min-height: 24em`) and scroll the two columns together in the view's scroller, in the same serif 17 px / 1.6 as theirs. Re-baseline `conflict-merge.png`.

### 💡 polish (for M4)

3. **A one-version fold shows a range:** "1 checkpoint 08:09–08:09" (`23-history.png`). Show one time when the first and last are the same.
4. **Restoring an unnamed checkpoint says "Put “Checkpoint” back…"** (`34-restore-confirm.png`). Name it by its time: "Put the version from Tuesday 20 October, 11:05 back in this scene?".
5. **A whitespace-only insertion is drawn as a tinted sliver** at a line end (`34-restore-confirm.png`, after "remember it,"). Skip the wash and underline for ops that are only whitespace, or mark them with a thin caret-like bar.
6. **The project-scope compare puts the chosen scene's name at the end of the toggles row** ("… Characters Platform at Dusk", `25-history-project.png`), where it reads as a third toggle. Move it above the diff as a kicker ("Platform at Dusk · 51 → 98 words").
7. **The conflict header shows a raw file path** ("manuscript/Part One Low Tide/Chapter 1 The Last Ferry/Platform at Dusk.md", `29-conflict.png`). Show the binder crumb (Part One › Chapter 1 › Platform at Dusk); keep the path in a tooltip.
8. **The "→" in `version-changes` ("51 words → 98 words") is drawn from a system fallback font:** U+2192 is in none of the bundled Literata / IBM Plex subsets (`src/lib/styles/fonts.css` lists U+2191 and U+2193 only), so its shape and anti-aliasing depend on the machine. Use the sprite's arrow icon, or add U+2192 to the latin subset.
9. **The Contents ↔ Search crossfade double-exposes** for its first ~40 % (`drawer-swap.png` frames 1–3 show "Contents" and "Find" over each other), like the M2 view switch. Fade the old panel out over the first 120 ms, then the new one in.

### Carried over from `M2-design-review.md`

- **Fixed:** a collection board no longer repeats its title (`19-collections.png`: "SMART COLLECTION · 2 scenes · 53 words" in the band column); the Inspector's date shows in the locale's format ("20 Oct 2026", `28-search.png`); the Collections spine tile takes the active state while a collection is shown (`19-collections.png`).
- **Still open (re-listed for M4):** the view crossfade double-exposes both layouts (`view-switch.png` frames 1–2; same fix as item 9); band labels repeat ("CHAPTER 1" over "Chapter 1: The Last Ferry", `15-corkboard.png`); the card menu still opens over its own card (`22-card-menu.png`).

### Not yet built (not judged)

Comments with hairline leaders, Codex mentions, revision marks, the names generator; in-scene Ctrl+F; remote push/pull.

## Quick wins

1. Mix the chart's ink down to ~62 % (item 1): one CSS line.
2. One time for a one-version fold (item 3): a condition in `VersionList.svelte`.
3. Name an unnamed checkpoint by its time in the restore confirm (item 4): one i18n string pair.

## Verdict

**No ⚠️ fatal items, and no ⚡ important item left open**: both (the chart's ink, the merge box) were fixed in the integration pass. Open 💡 polish for M4: U+2192 in the replace row from a system font, the Contents ↔ Search crossfade double exposure, the short chart leaving the Writing page empty below it, and from M2 the view crossfade, the repeated band labels and the card menu over its card. On the automated side M3 meets the design exit bar (ARCHITECTURE §12 M3 #25). Still manual: the History view, compare and search "feel instant" in the Windows exe and under WebKitGTK, and the user dogfooding.
