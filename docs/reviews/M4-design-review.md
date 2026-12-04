# M4 design review (Utsuwa)

Method: `.claude/skills/kalem-design-review/SKILL.md` (the Huashu critique rubric), checked against `design-demos/direction-approved.md`, `design-demos/3-designer.html` (`.cx`, `.note.codex`, `.leaders`, `layoutNotes()`), its `shots/3-designer-editor.png` and the baselines. The scope is what M4 ships (ARCHITECTURE §12 M4 #8–#29, §14 #11 and #15): mention marks, the hover card, the Write-margin Codex card and its hairline leader, the Contents Codex section and the spine's Codex tile, the Entry desk, the create popover, the template picker, the Names view (en, id) and Settings › About › Sources. These are still to come and are listed as "not yet built", not as defects:
- the generic margin-notes layer (§14 #15 "order of delivery": a focused pass right after M4). It adds the synopsis leader, the card following the hovered mention and the collision layout for several notes.
- footnotes and comments (M6).
- revision marks.
- compile.
- VN.

## Screenshots reviewed

I opened and read every image listed below on 2026-10-22, at 1440×900 in mock mode. I judged what I saw, not what the code says.

- **Before** (the review run at 18:28, from the fresh review project): `test-results/design-review/44-codex-contents.png`, `45-codex-entry.png`, `46-mention-card.png`, `47-mention-hover.png`, `48-codex-create.png`, `49-template-picker.png`, `50-names.png`, `51-names-id.png`, `52-settings-about.png`, `53-light-codex-entry.png`, `54-light-mention-card.png`, plus the strips `codex-card.png` (14 frames, slowed 10×) and `codex-card-move.png` (14 frames).
- **After the fixes** (a fresh `bun run e2e --project=review` run, 56 passed): the same paths, plus `codex-card-move.png` from `visual.spec.ts` › motion (16 frames, 16 distinct).
- **Reference:** `design-demos/shots/3-designer-editor.png`. I compared it side by side with `46` at the same viewport, zoomed 3×, on the card, the leader and the marks.
- **Baselines:** `e2e/__screenshots__/app/visual.spec.ts/{codex-contents,codex-entry,codex-entry-light,mention-card,mention-hover,codex-create,template-picker,names,names-id,settings-about,spine-codex}.png`.

### Side by side with the mockup (§14 #15)

| | Mockup (`3-designer-editor.png`, Kai Asano) | App (`46-mention-card.png`, Mara Kisaragi) |
|---|---|---|
| Marks | Dotted underline, 1.5 px, offset 5 px, in the kind's ink at 70 %; the text keeps its colour. | The same values (`.cm-codex-mention` and `.cx` are identical; Shiomi Harbour is koke-dotted in `45`, as Shiomi is in the demo). |
| Card | Header `CHARACTER` in kaki, 12 px, letter-spacing 0.08em, uppercase; serif name at 16 px in `--ink`; summary in sans at 14/1.48 in `--ink-2`; no box. | The same. |
| Alignment | The header sits about 4 px above the middle of the mention's line. | The header sits 4 px above the middle of the line (header at 334, line middle at 338). |
| Leader | A dot at the text column's edge, a short horizontal, a diagonal, a short horizontal into the header, stroke opacity 0.5 in the note's ink. | The same path (`M6 y H14 L… H…`) and the same 0.5 opacity. In the dot-to-header direction it rises 3 px where the demo falls 6 px; both are correct, because the direction depends on which side of the line the header sits. |
| Synopsis leader | The synopsis is joined to the title. | Not yet built (post-M4 notes-layer pass). |

## Score

**Total: 8.2 / 10** (good; 8.1 before the two fixes below)

| Dimension | Score | Why |
|---|---|---|
| Concept | 8 | The Codex is marginalia, not a wiki: a character is a dotted mark in the prose and a proof-leader note beside the line where they appear, and the entry itself is written in the same manuscript editor. |
| Philosophy alignment | 8.5 | Nothing shouts. The marks never recolour the text, the card has no box or shadow, and the Entry desk is the Write desk with its margin swapped. The Names view is a serif list in an empty field. The one loud spot is the row of nine outlined culture capsules (⚡3). |
| Visual hierarchy | 8 | The prose stays first in `46` and `47`. In `50` the names are the largest thing after the title, and native script and culture tags sit in `--ink-3`. The Entry desk margin is a long stack of seven small-caps sections, denser than a scene's folded margin, but it reads in order. |
| Craft quality | 8 (7.5 before) | Token values match the demo exactly. Before the fixes, the leader came loose from the card mid-move and inputs selected text in browser blue; both are fixed. Left: two wrapping pill rows and some loose spacing (💡). |
| Functionality | 8.5 | Ctrl+Shift+E on a word gives a prefilled popover. The hover card has "Open entry" and a scene count. "Appears in" rows open the first mention. A clash mark shows before you create a duplicate. Hovering either end of the card lights the other. |
| Originality | 8 | The demo's signature detail, a note joined to its line by a hairline proof leader, now works for real with live data. "Appears in → Save as collection" and the shortlist kept as a margin note are specific, unforced ideas. |

The concept gate passes (8 > 5), so the total isn't capped. **There's no ⚠️ fatal item.**

## Keep

- **The marks are exactly `.cx`.** They stay on the active line, around hidden markup and inside entries. Hovering a mark tints it 14 % and lights the card. The text keeps its ink, so the prose never reads as hyperlinked.
- **The margin card as marginalia.** It has the kind header in its ink, the serif name and the summary, with no frame. It's level with the line, and the synopsis and Details never move (probed every frame by `mentions.spec.ts`). It fades in over ≤ 200 ms with a 3 px rise (`codex-card.png`: 11 distinct frames, no flash).
- **The Contents Codex section.** It matches the demo's: Characters / Places / Items sub-headings at 108 px, 15 % kaki, koke and akari tiles, and the alias "· the ferryman" in `--ink-3`. The spine's Codex tile uses the demo's bookmark glyph on kaki, between Manuscript and Collections.
- **The Entry desk is the same vessel.** The kicker "CODEX • CHARACTER" is in kaki, the title is the serif 38 px of a scene, and the body uses the one editor. The fields are quiet margin notes: summary in serif italic, alias chips, the eight inks as 10 px dots with "kind colour" shown as a ring.
- **The hover card.** Small caps in the kind's ink, serif name, summary, then "Appears in 3 scenes" and "Open entry" on one quiet foot line, on `--bg-raise` with a hairline.
- **The create popover.** It sits at the selection with the name prefilled and Character and its sheet chosen, and Create is the only outlined button.
- **The Names view.** A list in the serif with native script kept quiet in `--ink-3`, Arabic and Han rendered correctly, row tools only on hover, the star in akari, and the clash mark as the Codex glyph in kaki. The shortlist sits in the margin in the same note style. In Indonesian (`51`) the filter fits on one line.
- **Settings › About › Sources.** Plain text, with the licence and the culture list in `--ink-3` and no links inside the app.

## Fix

### ⚠️ fatal

None.

### ⚡ important

1. **The leader comes loose from the card while it re-anchors** ⚡. **FIXED.** (`src/lib/components/codex/CodexCard.svelte`)
   - **Current:** when the caret moves to another mention's line, the card glides with `top 0.3s`, but the SVG path and dot jump at once. For 300 ms the leader points at the old card's summary text, not its header (`codex-card-move.png` before, frames #0–#4).
   - **Problem:** the leader is what ties the note to its line. A detached leader is the one thing the demo's `layoutNotes()` never shows, and it shows on every caret move between mention lines.
   - **Fix:** transition the path's `d` and the dot's `cy` with the card's own `0.3s var(--ease)`. They stay instant on the first placement and on scroll (the existing `instant` flag, now also on the SVG), and there's no animation under reduced motion. WebKitGTK has no CSS `d` property, so it falls back to the old jump.
   - **After:** `codex-card-move.png` has 16 distinct frames, and the leader meets the header in every frame. `visual.spec.ts` › motion (including reduced motion) and `mentions.spec.ts` pass.
2. **Selected text in inputs is the browser's saturated blue** ⚡. **FIXED.** (`src/lib/styles/typography.css`)
   - **Current:** `48-codex-create.png` shows the prefilled name "clerk" selected in pure system blue inside the warm popover. The same blue appears in every rename box and field, because the app had no `::selection` rule. Only CodeMirror had its own.
   - **Problem:** it's the only off-palette colour on screen, in the M4 exit flow.
   - **Fix:** a global `::selection { background: color-mix(in oklch, var(--akari) 26%, transparent) }`, the editor's focused selection wash. CodeMirror's `drawSelection` keeps its own (its native-selection rule is `!important`).
   - **After:** `48-codex-create.png` and the re-baselined `codex-create.png` (the only baseline that changed) show a lantern wash under "clerk".
3. **The Names culture filter isn't "one quiet filter line"** ⚡. **OPEN, listed for M5.**
   - **Current:** in English (`50`), the nine cultures are outlined capsules (`1px var(--line)`, padding 1px 10px, gap 6px). They wrap, and "Chinese" sits alone on a second row above the gender/commonness line, so the filter is three rows. With nothing chosen, every chip looks the same, so it's hard to tell whether "all" or "none" is active.
   - **Problem:** it's the busiest strip in M4, and it draws in a different style from the borderless Any/Male/Female toggles right under it.
   - **Fix:** draw the culture chips like `.opt`: borderless, `--ink-3`, padding `1px 8px`, gap `2px`, with a pressed chip getting `color-mix(in oklch, var(--kaki) 12%, transparent)` and `--ink`. That fits nine cultures in 680 px in both languages and gives the filter one visual language. When nothing is chosen, show a quiet "All cultures" lead-in. If the list grows past about 10, fold the extras into "+3 ▾".
   - **Why it's open:** the name dataset and the `names` / `names-id` baselines were being changed by the name-data work while this review ran (`src-tauri/resources/names.v1.json` at 18:38, the baselines at 18:40). Re-baselining the Names view over data in progress would pin the wrong thing. Do it together with the next intentional names re-baseline.

### 💡 polish (M5 or a polish pass)

4. **Entry desk: the Kind pills wrap** (`45`, `53`, `EntryFields.svelte` `.radios`/`.pill`). Character, Place and Item need about 251 px in a 236 px margin, so "Item" sits alone on a second row. Fix: replace each pill's 22 px `IconTile` with an 8 px dot in the kind's ink, and set the gap to 4 px. That saves about 40 px and matches the colour dots just below.
5. **"Save as template" floats** (`45`). It sits 24 px under "Save as collection", outside the Appears-in note, so it reads as a stray. Fix: end the margin with one hairline (`border-top: 1px solid var(--line-soft)`, 12 px above) and both entry-level actions in a row, or move it under the title's colophon position.
6. **Doubled underline in a link on the caret line** (`46`, the raw `[Kai's old chart](… "Kai's chart")`). The mention's dotted underline stacks under the link's solid one, including inside the URL title. Fix: don't mark text inside `URL`/`LinkTitle` syntax nodes. Inside link text, keep the mark but drop the link's own underline while a mark is present.
7. **Names: the gaps between name parts are wider than a word space** (`50`: "Joseph  Wood"), because of the lock toggles' padding. Fix: give the part buttons `padding: 0 0.12em` and `margin: 0` so the visible gap is one serif space (about 0.25em).
8. **Template picker over the empty desk** (`49`). The dimmed empty-desk line runs under the sheet ("…create a new o"). Fix: hide `empty-desk` while a sheet is open, or centre it on the area the sheet leaves visible.
9. **About: URLs break mid-token** (`52`: `…/data/2` | `010_surnames.html`). Fix: insert `<wbr>` after each `/` and use `overflow-wrap: anywhere` only as the last resort.
10. **Hover card placement** (`47`). It opens below the mark and covers the next three lines, including the line the caret may move to. Consider opening it above the line when there's room. Low priority: CodeMirror's default is below.

**Carried over from `P1-design-review.md`:** these weren't re-judged here because they're outside the M4 views. They're re-listed for M5:
- 💡3: the calendar opens upward over the field above it.
- 💡4: the week start. Indonesian is still Sunday-first in `dates.ts`, so ask the user.
- 💡5: heading spacing in spaced style.
- 💡6: the bookmark inset at the ends of the rule (it needs a DoD change).

💡2 was fixed in P1.

### Not yet built (not defects)

These are the post-M4 margin-notes layer (§14 #15):
- the synopsis's own leader to the title;
- the card following the mention under the pointer (in `47`, the hover card is on Kai while the margin card stays on the caret line's Mara, which matches M4 DoD #12);
- collision layout for several notes;
- the measured side-by-side fidelity pass.

Later milestones bring footnote and comment notes (M6), revision marks, compile (M5) and VN (M8).

## Quick wins

1. ⚡3: restyle the culture chips as `.opt` toggles. It's one CSS block in `src/views/Names.svelte`, re-baselined with the next names data change.
2. 💡4: dots instead of tiles in the Kind pills, so the three kinds fit on one row.
3. 💡6: skip marks inside link URL/title nodes. It's one check in `editor/extensions/codex.ts`.

## Gates after the fixes

- `bun run e2e e2e/app/visual.spec.ts`: 76 passed. The one failure was `codex-create`, an intended change, re-baselined on its own with `-g codex-create --update-snapshots`; no other baseline was touched. `codex-entry-light` failed once on a 29-pixel antialiasing difference in "APPEARS IN" (unrelated), then passed 6/6 with `--repeat-each=3`.
- `bun run e2e e2e/app/{mentions,codex,margin,templates,inspector}.spec.ts`: 95 passed.
- `scripts/check-m1.sh --fast`: PASS (cargo fmt, clippy, test, no openssl, ts-rs, svelte-check, e2e typecheck, vitest, i18n lint, names dataset).
- `bun run e2e --project=review`: 56 passed (fresh shots 44–54 and both strips).

## Verdict

M4 passes the design exit bar (§12 M4 #29): **there's no ⚠️ fatal item**.
- ⚡1 and ⚡2 are fixed.
- ⚡3 is listed for M5, for the reason given under it (the Names baselines are mid-change with the name data).
- The 💡 items and the P1 carry-overs are listed for M5.

The [manual] half of #29 stays with the user: dogfooding the Windows exe with a real cast, and judging WebKitGTK by eye. Under WebKitGTK the leader will still jump on re-anchor (no CSS `d`), which is the pre-fix behaviour and acceptable there.
