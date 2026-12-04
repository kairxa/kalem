# M2 design review (Utsuwa)

Method: `.claude/skills/kalem-design-review/SKILL.md` (Huashu critique rubric), against `design-demos/direction-approved.md`, `design-demos/3-designer.html`, `design-demos/shots/3-designer-corkboard.png` and the baselines. Scope is what M2 ships (ARCHITECTURE §12 M2): the corkboard, the outliner, the margin Inspector and the colophon, the view tabs, collections (Contents section, smart editor sheet) and their motion (card settle, view crossfade). Comments with hairline leaders, Codex mentions, revision marks and the names generator are later milestones. They are listed as "not yet built", not judged as defects.

## Screenshots reviewed

I opened and read every image listed here. None of the judgements are inferred from code.

- **Key views** (mock, 1440×900): `test-results/design-review/01-welcome.png` … `22-card-menu.png`. The M2 views are `15-corkboard`, `16-light-corkboard`, `17-outliner`, `18-inspector`, `19-collections`, `20-collection-editor`, `21-id-corkboard`, `22-card-menu`, plus `06-editor-live` for an Inspector with empty fields. Regenerate them with `bun run e2e --project=review`; `scripts/check-m1.sh` leaves them in place too.
- **Before / after this review's fixes:** `/tmp/claude-1000/-home-kairxa-PROJEKT-kairxa-kalem/6f5329fe-d129-43d3-9d7a-19de31e69e7a/scratchpad/integ/before/design-review/` (before) and `…/integ/pw/design-review/` (after). These are scratch copies and are not committed.
- **Frame strips:** `test-results/app-visual-motion-card-set-76d82-a-keyboard-move-frame-strip-chromium/card-settle.png` (10 distinct frames) and `test-results/app-visual-motion-view-switch-crossfade-frame-strip-chromium/view-switch.png` (11 distinct frames). Both are slowed 10×.
- **Baselines** (committed): `e2e/__screenshots__/app/visual.spec.ts/` with `corkboard`, `corkboard-light`, `outliner`, `inspector`, `collections` and `collection-editor`, plus the re-baselined M1b views.
- **Real exe** (WebView2, Windows in light mode, 1280×820): `test-results/real-smoke/smoke-corkboard.png`.
- **Reference:** `design-demos/shots/3-designer-corkboard.png`.

## Score

**Total: 8.0 / 10** (good)

| Dimension | Score | Why |
|---|---|---|
| Concept | 8 | The page is a vessel. Margin notes sit beside the prose, and the corkboard lays the same scenes out as index cards on a dark desk, labelled down a quiet left column. |
| Philosophy alignment | 8 | Status is still carried by ink: the card's 2 px rule, the swatch and the legend use the same dyes, with no badges except the one VN mark. The Inspector reads as notes, not as a form. |
| Visual hierarchy | 8 | The 38 px serif title, then the band titles at 23 px, then the card titles, then the serif synopsis in `--ink-2` form a clean four-step scale. Chrome (kicker, legend, counts) whispers in `--ink-3`. |
| Craft quality | 7.5 | The cards match the demo's dimensions, rule and spacing almost exactly. The outliner's cells now share a baseline. Small items remain: the date format, the menu over its own card, the crossfade double-exposure. |
| Functionality | 8.5 | Everything works by keyboard: the roving grid, Alt+arrows, F2, Shift+F10, the cell editor, Tab through the Inspector and the smart editor. The open card, the revealed card and a sorted column each read at a glance. A bad regex now says plainly what is wrong. |
| Originality | 8 | The margin Inspector and the chapter column make it more than a template grid of cards. The outliner and the smart editor are competent but conventional. |

The concept gate passes (8 > 5), so the total is not capped.

## Keep

- **Corkboard against the demo:** the 224 px chapter column (kicker, serif title, "N scenes · W words"), three columns of index cards, the number and status swatch on one line, the 2 px status rule under the title, the serif synopsis in `--ink-2`, and a foot with POV and the count. The "OPEN" tag sits in the top border like the demo's.
- **The VN badge:** the one boxed mark on the board, in `ai` with the `script` glyph. The binder row uses the same glyph.
- **The Inspector as margin notes:** small-caps `--ink-3` headers, the italic serif synopsis, values in quiet `--ink-2`, chips only where the value is a set (keywords, plotlines). Empty values read "—" in `--ink-3`.
- **The colophon under the title** (POV · When · Where · Keywords): it puts the scene's facts where a book would print them.
- **The outliner:** the serif title column against sans data, the tags in their dyes, and words right-aligned in tabular figures. A sorted header gets `--ink` and an arrow and nothing else.
- **Collections in Contents:** tinted tiles (a stack for manual, a search glyph for smart), each in its collection's ink, between the manuscript and the trash.
- **Light and Indonesian:** the washi set keeps the same hierarchy. "Papan / Kerangka / Tulis", "Bab 1", "adegan" and "kata" all fit with no breakage.
- **Motion:** the card settle is a short FLIP with both cards crossing in one direction and a stable end, and it is off under reduced motion.

## Fix

### Fixed in this review

1. **Smart editor with a bad regex** ⚡ important. *Fixed.*
   - **Current:** the count stayed "Counting…" forever, in a 17 px serif, and the raw engine error was shown ("Invalid regular expression: /(/iu: Unterminated group").
   - **Fix:** the count now reads "— scenes" in `--ink-3` while the pattern is invalid. It is set in 15 px sans with tabular figures. The message is plain: "This isn't a pattern Kalem can read. Check the brackets and backslashes, or turn off Regular expression." (id: "Pola ini tidak bisa dibaca Kalem…"). The engine's own words are only in the message's tooltip. Save stays disabled while the pattern is invalid.
   - **Evidence:** `20-collection-editor.png` and the `collection-editor.png` baseline. `collections.spec.ts` now checks the "— scenes" text and that the engine message is not shown.
2. **Corkboard "New scene" slot** ⚡ important. *Fixed.*
   - **Current:** a dashed 52 px box took a grid cell after the last card. In a full band it sat alone on its own row (about 76 px including the gap) and broke the rhythm of the cards.
   - **Fix:** under a band that has cards, "New scene" is now a quiet 13 px `--ink-3` line below the grid (a `+` glyph, `--ink-2` on hover or focus). It is no longer a grid cell. An empty band keeps the dashed slot: there it is the band's only content and the drop target for dragging a card into that folder.
   - **Evidence:** `15-corkboard.png`, `16-light-corkboard.png`, `21-id-corkboard.png`, the `corkboard` / `corkboard-light` baselines, and `smoke-corkboard.png` from the real exe.
3. **Empty Inspector fields** ⚡ important. *Fixed.*
   - **Current:** an empty date showed the native "mm/dd/yyyy" and a calendar icon. The choice select stretched across the whole 236 px margin, with its chevron detached at the far right.
   - **Fix:** an empty, unfocused date now reads "—" like every other empty field. A filled date's calendar button only shows on hover or focus. The select is sized to its value (`field-sizing: content`, min 4ch) with a drawn 5 px chevron that shows on hover or focus only.
   - **Evidence:** `06-editor-live.png` (Mood, Tension and Revised on all read "—"), `18-inspector.png`, and the `inspector`, `editor*` and `binder*` baselines.
4. **Outliner cells on different baselines** 💡 polish. *Fixed.* The 16 px serif title sat about 3 px below the 14 px sans cells beside it. Cells now align on the first baseline (`vertical-align: baseline`). Evidence: `17-outliner.png`, `outliner` baseline.

### Open, for M3

1. **The view crossfade double-exposes both layouts** 💡 polish. In `view-switch.png`, frames 1–3 show the write column and the cards together. The fix is to fade the old view out over the first ~40 % before the new one fades in, or to shorten the out-fade to 150 ms. *For M3:* it is within the DoD as written (a 0.35 s crossfade), and changing it means re-tuning the frame-strip test.
2. **Band labels repeat themselves** 💡 polish. "CHAPTER 1" sits above "Chapter 1: The Last Ferry" because the sample's folder titles carry their own number. The fix is to drop the kicker when the title already starts with a number word in the UI language, or to strip a leading "Chapter n:" from the shown title. *For M3:* the DoD asks for the kicker by position, and this needs a rule for both languages.
3. **A collection board repeats its title** 💡 polish. "Scenes with Kai" appears as the page title and again as the band title. The fix is for a single collection band to show only its kicker and count. *For M3.*
4. **The card menu opens over its own card** 💡 polish. The fix is to open it to the right of the ⋯ button (or to the left at the right edge) so the card stays visible. *For M3.*
5. **The date shows in the browser's locale format** 💡 polish. The native date input shows "10/20/2026" while the colophon says "14 Aug 1989". The fix is to show the stored date through `Intl.DateTimeFormat` until the field is focused. *For M3.*
6. **The spine's Collections tile has no active state** 💡 polish. When a collection is shown, the tile should take the active treatment of the Manuscript tile. *For M3.*

### Not yet built (not judged)

Comments with hairline leaders, Codex mentions, revision marks and the names generator.

## Quick wins

1. Strip a leading "Chapter n:" / "Bab n:" from band titles when the kicker already says it (open item 2).
2. Shorten the out-half of the view crossfade to remove the double exposure (open item 1).
3. Give the Collections spine tile the active state while a collection is shown (open item 6).

## Verdict

**No ⚠️ fatal items.** The three ⚡ important items from the track review are fixed and re-shot. The remaining items are 💡 polish and are listed for M3 above. M2 meets the design exit bar (ARCHITECTURE §12 M2 #24) on the automated side. Still manual: dragging and smoothness under WebKitGTK and in the Windows exe by hand, and the user dogfooding.
