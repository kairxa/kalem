# alpha.2 UI/UX review (2026-10-29)

A design review of the whole app for alpha.2: five reviewers (title bar and shell, the Write desk, the planning rooms,
history and output, a new writer's first week) over 184 fresh screenshots (`bun run e2e --project=review`, mock
mode, 1440×900), within the Utsuwa direction (`design-demos/direction-approved.md`), scored with the Huashu method;
then one lead merged them and spot-checked the most consequential claims against the screenshots. Nothing here is
built yet: `docs/alpha-2.md` › Ideas lists them for the user to pick.

Notes from the main session:
- **U3 goes against the user's own spec of the gear menu** (General, AI, Check for updates, About; 2026-10-29). Its
  other parts (a named Compile button, the update line not wrapping) stand on their own.
- **U16 (Recent first on Welcome)** matters less now that the last project reopens at start.
- Most items move screenshots in every theme; each needs its own re-baseline list (`e2e/meta/baselines.spec.ts`).

## Scores
Average of the five reviews: philosophy 8.0, hierarchy 7.0, craft 7.2, functionality 7.1, originality 7.8.

Spot-checks:
- **Conflict view (29, 30): confirmed.** In 29 the item's title and the Keep mine / Take theirs buttons are scrolled out of view. In 30 the top of the merge box is cut off.
- **Settings scrim (41): confirmed.** The prose sits under a dim wash and is cut off at x≈1060.
- **Item colour: confirmed.** `src/lib/styles/tokens.css:115` sets `.c-item` to `--akari`.
- **Empty new project: confirmed, but from code, not from 38.** Shot 38 shows a project that has scenes. Creating a project makes only the Manuscript folder, and the `editor.empty` line has no button.
- **One claim is wrong: "the seeded prose uses curly quotes".** The seeded prose has straight quotes too (41). The curly-quotes fix still stands.

## Quick wins (S, ready to build)
**U1. Conflicts you can act on**
Current: opening a conflict scrolls to the first difference and hides its title and buttons. The toast shows a hashed `.kalem/conflicts/...theirs.md` path. -> Fix: make `header.chead` and `p.sum` sticky (`top:0; z-index:1; background:var(--bg); border-bottom:1px solid var(--line-soft)`). Give `ins, del` a `scroll-margin-top` of ~150px. Set `scrollTop=0` in `startMerge()`. Toast copy: "This scene changed in another app too. Kalem kept your version; compare both in History." Add a **Compare** button, put the path in the tooltip, and set the toast to `bottom:56px`.
[high, fatal, moves 29, 30 + theme variants, 05]

**U2. An empty book that invites you in**
Current: a new project has no scenes. Write shows "Choose a scene in Contents, or create a new one." with no button. -> Fix: when the manuscript is empty, show a serif italic line, "An empty book. Where would you like to begin?". Under it, at a 16px gap, two buttons, 32px high: **Write the first scene** (accent hairline; creates a scene with the caret in it) and **Plan it first**. New empty-state copy:
- codex: "Select a name in a scene and press Ctrl Shift E, or add one with +."
- empty scene body: "Begin here." placeholder in `--ink-faint`.
- Add the matching Indonesian strings.
[high, important, moves new empty-project shots (en/id), 140, 166, 39]

**U3. Title bar: name Compile, hide Close project**
Current: Compile is a bare icon, while "Close project" is the only text button. The gear menu says "General", and the update line wraps "install." onto its own line. -> Fix:
- Compile gets icon + "Compile" in the `.tb-btn` text style.
- Close project moves into the gear menu, after a hairline, above "About Kalem".
- "General" becomes "Settings…", with "Ctrl+," on the right in `--ink-3` 11px.
- New key `settings.menuReady`: "{version} is ready." Set `.upd max-width:none` and the menu to `min-width:240px`.
- Set `.alpha` to `margin:0 12px 0 4px`.
[high, important, moves nearly every project baseline, a2-settings-menu-*, m10-titlebar-alpha]

**U4. History counts that don't contradict**
Current: a version row says "+11 words", but its compare header says "+16 words −0 words". -> Fix: prefix the header with "Since then:" (id "Sejak itu:"). Show each side only when it is > 0.
[medium, important, moves 23–26, 32, 34, conflict summaries]

**U5. Floating bars sit on the line grid**
Current: the format bubble cuts a line in half, and the suggestion bar's bare ✓ × covers the text one line away from its target. -> Fix: centre the bubble on the line box above the selection (line pitch from CodeMirror, 30px), with `BUBBLE_H` 28 and 26px buttons. Place the SuggestionBar the same way, labelled "Accept · Reject" in 12px `--ink-2`.
[medium, important, moves 59, 60, 63, 71, 111]

**U6. Mentions belong in the margin**
Current: hovering "Kai" opens an in-text card that repeats the margin note, and Focus keeps the dotted underlines. -> Fix: when the margin is visible, hover only puts the margin note in its hot state and adds "Appears in 3 scenes" in `--ink-3`. Keep the floating card only when there is no margin, and in Focus. In Focus, make the underline transparent, showing 40% `--kaki` only while the pointer is on the word.
[medium, important, moves 47, 56, 07, 12, theme focus shots]

**U7. No machine words or dead rows on daily paths**
Current:
- Details and Plot columns show raw sort keys ("1989-08-14T18").
- Every menu carries four greyed suggestion rows.
- "Rename file to match title" always shows.

-> Fix:
- `labels.ts` parses `YYYY-MM-DDTHH[:MM]` into "14 Aug 1989, 18:00" (Intl, UI locale).
- The suggestion group shows only when the scene has suggestions, and Accept/Reject only with the caret inside one.
- Rename shows only when the file name differs from the title.

[medium, important, moves 37, 43, 57, 143, 04, 61, 62, 112, 113]

**U8. Compile errors in the writer's words**
Current: "Couldn't compile: the file couldn't be written (The disk is full)." -> Fix: start with "Couldn't save the {format}:". Then map the cause:
- File locked: "the file is open in another app. Close it there, then compile again."
- Disk full: "the disk is full. Free some space, then compile again."
- No permission: "Kalem can't write to that folder. Choose another one."

Keep any other detail in lower case. Add Indonesian strings.
[medium, important, moves 68]

Next small fixes if there is room:
- corkboard cards as a subgrid, with h3 clamped to 3 lines
- the outliner's active-cell box only during keyboard navigation, and the open row filled across all cells
- `.group { padding-inline:8px; margin-inline:-8px }` in Plan steps 6 and 7
- sticky heads in Contents and Settings

## Worth doing (M)
**U9. Settings shows the prose it changes**
Current: a 60% wash dims the prose, and the 380px sheet hides the right edge of the text (confirmed in 41). -> Fix: on General, make the scrim transparent but keep click-outside and Esc. Set `data-sheet=settings` to give the stage `padding-right:380px` and hide the margin column, so the 680px text column fits in the 700px left. Keep the wash on About and AI.
[high, important, moves settings-*, ai-settings*, theme-*-settings]

**U10. Show only the markup the caret touches**
Current: entering a paragraph shows every mark in it, so it reflows, the margin notes jump, and the comment text appears twice. -> Fix: never show an anchored `{>>…<<}` inline. Show a construct's marks only when the selection is inside [from−1, to+1]. Show link and image addresses as a `(…)` in `--ink-3` until the caret is inside them.
[high, important, moves editor-live, mention-card, comment/footnote notes, suggestions-active-line, *-annotated, 73]

**U11. Curly quotes as you type**
Current: dialogue in Literata keeps straight quotes. -> Fix: a `quotes.ts` that follows the `dashes.ts` rules (separate undo step, same exclusions). Opening “ goes after start, space, ( [ or —. ’ by default, ‘ after a space. Add a Writing setting, on by default.
[high, important, moves settings-writing* only]

**U12. Search marks its matches in the scene**
Current: hits appear only in the panel. -> Fix: a CodeMirror decoration that follows the query flags. Each match gets an 18% `--akari` wash, and the current hit a 1px akari underline. Clear the marks when the panel closes.
[high, important, moves 28 + variants]

**U13. A colour of its own for Items**
Current: `.c-item` uses `--akari` (the caret and progress colour), and the Item dot sits close to Character's `--kaki`. -> Fix: add `--seiji: oklch(0.76 0.06 190)` for dark and `oklch(0.50 0.07 195)` for light, plus high-contrast and glass values and a ≥4.5:1 test. Keep akari only for "where you are".
[high, important, moves Codex, binder, margin and swatch shots in all themes]

**U14. Notes stay by their lines**
Current: opening Context or Details pushes notes up to 300px below their anchors, and empty fields show as rows of "—". -> Fix: fold Context and Details on the first keystroke in the prose. If a note would land more than 120px below its anchor, let the stack scroll with a 24px fade. Hide empty fields behind "Add a field".
[medium, important, moves 57, 147, 151, margin-details]

## Bigger ideas, need a decision
- **U15. Plan as a "Grid · Plan" switch in Plot, showing "Plan 3/7".** Writers would find Plan, and the × that reads as "discard" goes away. The cost is renaming a flow people already use, and it moves 140–168 in every theme.
- **U16. Welcome puts Recent first when there are recent projects.** It is faster for the common case, a returning writer. The cost is that the screen changes shape between the first run and later runs.
- **U17. One RoomHeader for every room, and one rule for sheet buttons** (accent hairline, right-aligned, Cancel as text). It stops headers jumping 4–16px on Ctrl 1–5 and removes the blue Save. It is broad churn: every room and sheet baseline in all five themes.
- **U18. Unknown research files get "Open in its app" and "Show in folder".** It fixes a dead end. The cost is a new opener command, which widens the Tauri permission surface.
- **U19. A calmer Plot.** Fold the beats Plot hasn't placed yet into "11 beats not placed ›" and keep the band ≤ 72px. With 0 scenes, show only "Add plotline". The plot grid moves above the fold, but the controls become harder to discover.

## Keep
- **K1. The book spine and Contents:** the vertical serif title, the bookmark notch, 26px rows, and excluded scenes in dim italic.
- **K2. The true margin:** hairline leaders, one ink per kind of note, the hot state, and comments edited in place.
- **K3. Focus:** one lit column, with the dimmed prose still readable.
- **K4. The corkboard card and the Plan room:** the status rule under the title, and one question per step.
- **K5. Plain words and prose-first diffs:** sheets that say what will happen, and History compare set in the manuscript serif.
