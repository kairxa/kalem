# M7b design review: the Plan view (Snowflake path), families, Lore

Integration pass, 2026-10-24. Method: `.claude/skills/kalem-design-review` (Huashu critique), against `design-demos/direction-approved.md` (Utsuwa) and the mockup `design-demos/3-designer.html` (its margin notes, `.cx` marks and sheets). Every PNG below was opened and read. The review judges only what M7b ships: the Plan view, the family panel and the Entry desk's relations, Lore (its marks, card, desk and the Contents filter), and the Plot head's new Plan button. A family tree view is later (not a defect).

## Screenshots read

Review shots (1440×900, mock; `bun run e2e e2e/review/shots.spec.ts --project=review -g M7b`), first before the fixes below, then again from the full gate run after them:

- `test-results/design-review/160-plan-1-sentence.png`, `161-plan-3-characters.png`, `162-plan-4-page.png`, `163-plan-6-scenes.png`, `164-plan-7-notes.png`, `165-plan-5-charts.png` (seed `plan`)
- `test-results/design-review/166-plan-empty-1.png`, `167-plan-empty-5.png` (seed `plan-empty`)
- `test-results/design-review/168-plan-4-light-id.png` (Utsuwa Light, Indonesian)
- `test-results/design-review/170-family-panel-es.png`, `171-family-rules-ko.png`, `172-entry-relations.png`
- `test-results/design-review/180-lore-entry.png`, `181-lore-card.png`, `182-lore-contents-filtered.png`
- the frame strip `test-results/design-review/plan-step.png` (a Next: fade and 4 px lift)
- the baselines (the durable record): `e2e/__screenshots__/app/visual.spec.ts/plan-1.png` … `plan-7.png`, `plan-1-light.png`, `plan-4-light.png`, `plan-6-light.png`, `plan-empty.png`, `plan-id.png`, `family-panel.png`, `family-panel-light.png`, `family-rules.png`, `entry-relations.png`, `lore-entry.png`, `lore-entry-light.png`, `lore-card.png`, `lore-contents.png`, `theme-{paper,high-contrast,glass}-plan.png`
- the Plot head before and after the Plan button fix: `test-results/…/plot-id-actual.png` and `plot-empty-actual.png` of the first run (toolbar wrapped under the title) and the re-composed `plot-id.png`, `plot-empty.png`, `plot-grid.png`
- the real app (WebView2): `test-results/real-smoke/smoke-plan.png`, `smoke-family.png`, `smoke-lore.png`

## Score: 8.1 / 10

Concept (gate): 8. One sentence: *planning as a quiet room of the same vessel — one question per screen in the manuscript's serif, the seven steps receding into a rail, and every answer written straight into the book's own files.* Not capped.

| Dimension | Score | Why |
|---|---|---|
| Philosophy alignment | 8.5 | The Plan is a text column with one serif question, one ink-3 hint line and the fields set in the prose face; the rail is numerals and names in ink-2 with tiny state dots, nothing filled. The family panel is a sheet of names in the serif with the derived parts underlined in dotted akari ("ink only where a rule links a part"); Lore uses fuji, already the quietest ink. |
| Visual hierarchy | 8 | The question and its answer lead; the rail, the step counter ("4 / 7") and the nav recede. In the family panel the person's name is the largest thing, the slots step down cleanly. On the lore desk the switch sits with the aliases as a margin note. |
| Craft | 8 | Same radii, hairlines and pills as the toolbar and sheets; the focused field is the one boxed element (an akari hairline at 1 px). Fixed in this pass: the Plot toolbar wrapping (⚡1), an orphan word under the question (💡4), a misleading note in the child slot (💡5). |
| Functionality | 8 | Progress reads at a glance (dot + "3 of 4"); every field commits on Enter or blur; Back/Next always work and show the next step's name; candidates are a listbox with ↑↓, Enter, S, L, F, R. The relation reads as a sentence and is a link. |
| Originality | 8 | Snowflake without a new file kind: each step is a view of data the book already has (the context stack and grid show the answers at once). Families as a naming tool, not a genealogy app. Lore with a per-entry "Underline mentions". |

## Keep

- `160` / `plan-1.png`: "MANUSCRIPT · PLAN" kicker, a 34 px serif "One sentence", the hint in ink-3, the answer in the prose serif at ~24 px, a quiet "17 words", and the next step's name beside a single outlined Next pill.
- The rail (`160`–`165`): numerals in ink-3, the current step marked by the same 2 px akari bar as the binder's open row; done = filled koke dot, partial = ring with a dot, empty = ring; "3 of 4" under the name. It recedes.
- Step 4 (`162`): the book's paragraph quoted above in italic with a hairline rule and a small-caps "THE PARAGRAPH" caption; chapters indented one step under their part.
- Step 6 (`163`): groups exactly like the grid's columns (the part as a small-caps kicker over the chapter's serif title), each row a title input and a quiet POV select on the right, "+ Add a scene" at each group's foot.
- Step 5 (`165`): the chart as label / value rows (small-caps labels, sans values), "—" where blank, "Open sheet" at the right of the character's line.
- `plan-step.png`: the panel fades in and lifts 4 px in one direction, no blank frame, a stable last frame; nothing moves under reduced motion.
- `170`: the family panel as a sibling of Settings and Compile (from the right, scrim): the person centred in a 32 px serif with the culture in ink-3; "+ Father / + Mother / …" as small outlined pills; a chosen member as a quiet card with Change / Remove; the choosing slot's five candidates in the serif with the derived "González" dotted in akari and lockless, the drawn parts with a small lock.
- `171`: only the rule the culture knows ("Generation name · First syllable"); Hangul in ink-3 beside each candidate.
- `172`: "FAMILY" after Aliases, "Harriet Kisaragi's child" as a plain link line, "Family…" under it.
- `180`–`182`: "CODEX · LORE" kicker in fuji; the lore card's "LORE" header in fuji over the serif name; "Underline mentions" as a small switch in fuji; Contents' "Lore" group with fuji tiles; the filtered Contents with "Show all" in the section header.

## Fix (ranked)

1. ⚡ **The Plan button pushed the Plot toolbar under the title** (first-run `plot-empty-actual.png`, `plot-id-actual.png`) — **fixed**. Current: as the toolbar's last pill in its row, "Plan" made the row too wide to sit beside a short title (an empty project) and wrapped "Rencana" to a second line in Indonesian; the whole grid moved down ~47 px. Problem: one new control re-flowed the view's head and shifted every card. Fix: the button stays the toolbar's last control in DOM and Tab order but is drawn at the head's top right, on the kicker's line (`position: absolute; top: calc(var(--head-top) - 6px); right: var(--head-right)` against `.phead`): a door to another room, apart from the grid tools. The grid's layout is M7a's to the pixel (the baseline guard checks it: every Plot shot differs from M7a's only inside the Plan button's box, and the hint's).
2. ⚡ **axe: `label-content-name-mismatch` on a case-sensitive alias chip** (Mara's desk, `172`; an M4 bug the family spec had to scope around) — **fixed**. Current: the chip button read "KisaragiAa" (the case mark is text) while its label is "Options for Kisaragi". Fix: the mark is drawn with `::before { content: attr(data-mark) }`, the same pixels; `family.spec.ts` now runs axe on Mara's whole desk.
3. 💡 **Step 4: an empty top-level folder reads as a chapter** (`162`: "Part Two: Undertow" as a serif heading while "Part One" is a small-caps part). The part style is derived (a folder holding only folders), and an empty folder could be either. Left: guessing from the name or position would mislabel "Add a chapter"'s new root folder.
4. 💡 **A lone last word under the question** (`160`, `162`: "way." / "page.") — **fixed** with `text-wrap: pretty` on the hint (Chromium and WebView2; WebKitGTK ignores it harmlessly).
5. 💡 **The child slot of a mother-person said "Choose a father first"** (`170`) — **fixed**: when the missing parent is the person's spouse the note reads "Choose a spouse first to pass the name on." (`family.note.spouse_first`, en + id; a Vitest case).
6. 💡 **The Lore kind pill wraps alone onto a second row** on the Entry desk (`172`, `180`): four pills don't fit the 236 px margin. Left: shrinking the pills would make them smaller than the other margin controls; a second row reads fine.
7. 💡 **A small candidate pool shows fewer than five names without a word** (`171`: two Korean siblings share 연). The contract allows fewer when the pool is small and notes only an empty match. Suggest a quiet "Only 2 names fit" line in M8+.
8. 💡 **The state dots for partial and empty are close at 6 px** (`160`). The count under the name carries the difference; keep.

## Quick wins (taken)

1. The Plan button out of the toolbar's row (no re-flow of the Plot head).
2. `text-wrap: pretty` on the Plan's hint line.
3. The spouse-aware note in the child slot.

## Verdict

No ⚠️ fatal item. Both ⚡ important items are fixed (the Plot head re-flow and the alias chip's accessible name). The 💡 items left open (3, 6, 7, 8) are listed with reasons. M7b passes its design exit bar (DoD #30), pending the human's WebKitGTK look (#31).
