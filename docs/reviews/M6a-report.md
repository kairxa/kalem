# M6a report: comments, footnotes, CriticMarkup suggestions, swatch rings

M6a is the first run of M6 (SPEC step 7). Three tracks built it in parallel (rust-compile, editor, harness); the integration pass on 2026-10-23 joined them, fixed what the joins showed, ran the gates, the real smoke, the design review (`docs/reviews/M6a-design-review.md`) and a mutation audit. A review then confirmed 22 findings; the **fix pass** (same day, § "Fix pass" below) fixed each at its root with a regression test, extended the mutation audit to every [auto] item, and ran the full gates and the real smoke again. This file records the DoD status, the exe sizes, the re-baselines, the deviations and what is left for the human.

## Exe and setup size (DoD #27)

| Build | kalem.exe | NSIS setup |
|---|---|---|
| P2 final (before) | 46,019,584 B | 14,392,062 B |
| M6a integration (gate, 2026-10-23) | 46,086,144 B | 14,417,795 B |
| **M6a fix pass (final gate, 2026-10-23)** | **46,099,456 B** | **14,421,519 B** |

+79,872 B on the exe against P2 (`core::critic`, the IR's Ins/Del/Comment, DOCX comments and tracked changes, the new frontend; the fix pass added 13,312 B: the scanner's link/HTML/autolink/table rules), +29,457 B on the setup (NSIS varies by ~1 KB between identical builds). No new dependency (`regex`, already in the graph, now also serves `core::critic`).

## Gates

- `scripts/check-m1.sh` (full, fix pass): **RESULT: PASS** (fmt, clippy, cargo test, no-openssl, ts-rs clean, svelte-check, e2e tsc, Vitest, i18n lint, names, epubcheck, Playwright chromium + review: 1,126 passed, 1 skipped, 0 flaky in 20.2 min; perf alone: 16 passed; build-win, exe + setup, xbuild-spike). Perf (#26): annotated 60 KB p95 15.0 ms (active-line), 13.3 ms (never); comment-text work p95 11.7 ms.
- Real app (fix pass): `e2e/real/run-smoke.sh --launch` → last line **`RESULT: PASS  (steps: PASS  (60/62 steps, 2 MANUAL); epubcheck: PASS)`** (the run's verdict now comes after epubcheck); WebView2 60 KB p95 12.8 ms; the four M6a steps pass (comment `{==harbour light==}{>>Real comment<<}`, footnote `[^1]: Real footnote`, DOCX 552,892 B with one `w:comment`, the footnote, 2 overrides, 2 relationships and `w:ins`, EPUB epubcheck clean). Integration pass, for the record: The two MANUAL steps are P2's Mica captures (GDI can't capture this window on this machine; unchanged since P2). The four M6a steps pass: comment through the bubble (`test-results/real-smoke/smoke-comment.png`), Ctrl+Alt+F footnote (`smoke-footnote.png`), DOCX with `comments: keep` + `suggestions: marked` (552,892 B: one `w:comment` "Real comment", the footnote, both Overrides and Relationships, `w:ins`, the comment range and reference), EPUB marked (epubcheck 0/0/0). WebView2 60 KB keystroke step p95 12.8 ms. The app was closed by the smoke's last step (`scripts/run-win.sh --stop` afterwards; the skill forbids `taskkill /IM kalem.exe`, which would also kill an installed Kalem).

## What the integration pass changed

Product code:
1. **The caret's Codex card gives way while a note is written** (`CodexCard.svelte`, `stores/notes.svelte.ts` › `writing`, set by `CommentNote` / `FootnoteNote` on focus/blur/destroy). In seed `mockup` the Tokio card came first on the footnote's line and pushed the new note ~130 px off its line (editor-track open problem; DoD #11 ±4 px). A card the pointer asked for still shows.
2. **`autosize` refits on width changes** (`src/lib/actions/autosize.ts`, a ResizeObserver, one rAF later). Leaving focus mode, the notes' text boxes had been fitted while the margin was a few px wide and stayed hundreds of px tall: the layer then hid the notes after them (found as a 6/16 flake in `notes.spec`). Also helps the Inspector synopsis, entry fields and cards.
3. **The footnote note is anchored on its line** (the character before the reference), not on the raised superscript (4 px higher). It also carries `data-from` (its first reference) so the harness can order it.
4. **ThemePicker** passes `chosen` to `ThemeSwatch` and drops its own `outline`, so the swatch's first ring is always the page's `--line` (rust-compile track request).

Harness (the specs were written blind by the test track):
- `fresh()` in comments/footnotes specs no longer calls `mock.reset` before a page exists; disabled items are clicked with `force: true`; new notes are addressed by `[data-note-id]` / `[data-label]` (ids are positional) in comments, footnotes, notes, mentions specs and review shot 114.
- `selectByDrag` centres a text that ends inside the desk's bottom scroll margin (CodeMirror's drag auto-scroll made selections run on by a line on a loaded machine).
- `suggestions.spec` `spanBox` centres over a wrapped span's first-line part (the bubble's rule); `compile.spec` `DOCX_KEPT` inserts before the line's last ` }`; `format.spec` / `images.spec` menu orders updated (Comment, Footnote, then Insert image, then the review group).
- `comments.spec` point comment: on its own (active) line active-line mode shows the comment's text (DoD #4), so the point widget is checked after moving the caret off it (the editor track's DoD conflict, resolved for the DoD).
- `notes.spec`: the relayout test waits for the Codex card's glide before timing; the focus-mode test now checks the whole layout after leaving focus mode.
- `helpers/notes.ts` `expectNotesPlaced` models the layer with `layoutNotes` itself (bottom-up lift and notes hidden for room included); `NotesGeometry.hiddenNotes`; a footnote's anchor is measured on its visual line.
- `helpers/colour.ts` `parseColour` converts `oklch()` / `oklab()` to sRGB (the swatch-edge test compared raw oklch numbers; `expectSameColour` was lax on L and C).
- `helpers/axe.ts` `contrastScan`: a node in an open `[popover]` filed `elmPartiallyObscured` is dropped only when `elementFromPoint` at its centre and corners hits it (axe doesn't know the top layer; rust-compile track request).
- `perf/keystroke.spec.ts` typing in a comment note: see Deviations 1.

## Fix pass (after the review: 22 confirmed findings)

Each finding is fixed at its cause, with the test that now pins it. Severity as the review gave it.

| Finding | Sev. | Cause → fix | Regression test |
|---|---|---|---|
| correctness-cut-with-footnote-breaks-marks | high | Transaction filters run last-registered first, so `footnoteCleanup` ran before never mode's `replaceVisible` and its out-of-selection removal made `replaceVisible` pass the raw cut through. → `footnoteCleanup` is `Prec.high`: it runs after `replaceVisible`, on the edit that keeps the marks (`footnotes.ts`). | `marks.test.ts` +6 exact cases with the app's full extensions (cut / type / paste over `**…[^1]**`, `{++…[^1]++}`, a commented highlight's end, a deletion's start); all 6 fail without `Prec.high` |
| correctness-cut-paste-loses-footnote-text | med | The cleanup removed the definition on `delete.cut`, so cut + paste lost the footnote's text. → A cut remembers the definitions it took; a paste holding one of those references into a scene with no definition for the label writes it back in the same edit, in display order (DoD #10's "cutting removes the definition" kept; `docs/dialect.md` › Footnotes says so). | `footnotes.test.ts`: cut + paste a sentence (exact bytes; each step one undo), a reference pasted back between two others, a paste into a scene that defines the label adds nothing |
| correctness-next-label-partial-tree-duplicate | med | `dialectOf(state, 50)` fell back to a partial tree on a long scene, missing labels and definitions at the end. → `dialectFull(state)` (`dialect/state.ts`): the editor's tree when complete, else a parse of the whole text (cached per doc). Used by Insert footnote, the footnote note, delete, the cleanup, Accept all / Reject all and the "No suggestions" check. | `footnotes.test.ts` "a long scene": `dialectFull` sees the definitions past the tree; Insert footnote on a ~600 KB scene with the clock made slow (`Date.now` spy, so the parse budget runs out on any machine) picks label 3, writes one `[^2]:`, places its definition first. Fails with `dialectOf(state, 50)` |
| correctness-comment-note-id-shift-overwrites-other-comment, ux-1, ux-2 | med/high/med | A focused note wrote its stale `draft` to whatever comment had its positional id. → A note session follows its note's place (`{>>`, mapped through every change; `editing.ts` › `at`/`idAt`/`bound`); the comment note reads and writes the comment at that place. Any doc change not made by the session (the note's Ctrl+Z, a reload) re-syncs the box from the doc (`resync`), or, when the note is gone or its id now names another comment, gives the focus back to the editor first. The footnote note re-syncs too. | `comments.spec.ts` "the note session follows its own comment": Ctrl+Z then a key (exact bytes), an undone resolve while another note is written in (no comment overwritten, the focus in the editor, writing in the right note afterwards); `footnotes.spec.ts` Ctrl+Z + key |
| ux-3 | med | The notes store listed only notes near the viewport, so scrolling away unmounted the focused note. → `notes.refresh` keeps `notes.writing` listed. | `comments.spec.ts` seed `perf-annotated`: type, wheel 12,000 px away and back, keep typing: every key lands in the comment, on disk |
| ux-4 | med | Removing a focused note blurred it during Svelte's teardown, and MarginNote's focusout wrote the layer's state there (`state_unsafe_mutation`), the focus falling to `<body>`. → The focus goes to the editor before a note can go: on an outside change that removes it (above), when the margin hides under the box (the box blurs unrendered: `CommentNote`/`FootnoteNote` `onblur`), and after Shift+Tab to the note's own button of a note left empty (`editing.end(next)`). MarginNote's focusout is deferred a microtask (a layer component, not one of the two frozen files). | `comments.spec.ts`: Ctrl+Z in a fresh note, Ctrl+. right after Comment, the window narrowed to 1,180 px while writing, Tab and Shift+Tab out of a fresh note, all under the console guard; `footnotes.spec.ts` Ctrl+Z in a fresh note |
| ux-5 | med | `commentTarget` took only a caret strictly inside a comment. → A caret touching one (its highlight's start, right after its hidden `{>>…<<}`, either side of a point comment) opens its note. | `comments.test.ts` +4 exact cases (fail with the strict test); `comments.spec.ts` both edges in seed `annotated`, never mode |
| ux-6 | low | `.cm-critic-mark` could break after `-` / `~`. → `white-space: nowrap` on shown marks and on a shown `[^n]`. | `suggestions-active-line.png`, `suggestion-bar.png` re-made (new M6a baselines: `--}` now wraps whole) |
| ux-7 | low | The comment box had no paste handler. → `pasteOneLine` (`notes/util.ts`, shared with the footnote note's rule): pasted line breaks and tabs become spaces in the box too; a typed `<<}` shows as `<< }` as it is written. | `comments.spec.ts` paste `one\ntwo\r\n\tthree` → box and disk `one two three` |
| correctness-rust-lezer-span-divergence | low | Rust read `{` inside link destinations, titles, reference labels, inline HTML tags, autolinks, GFM bare links and across table pipes, where Lezer never does; an inline `<!--` over a blank line swallowed a span in `rewrite`. → `core::critic` skips each as Lezer's inline parsers do (`link_tail_end`, `inline_html_end`, `bare_link_end`, a link-start stack with "no links in links"), scans each GFM table cell on its own (comrak tables on in the block pass only), and `rewrite` keeps a comment that would swallow a span as text (as the mock). `docs/dialect.md` › Where it is read. | `corpus.json` +22 cases (tables, links, titles, labels, images, tags, autolinks, bare links, PI/declarations, the blank-line comment), passing in Lezer and Rust (mutation: comrak tables off fails the table case); `counts.json` +5 (Rust + mock); `critic.rs` unit |
| correctness-multiparagraph-footnote-def | low | A definition's indented continuation paragraphs (Pandoc/CommonMark, as Compile reads them) were left behind on delete. → `continuationEnd` (`footnotes.ts`): deleting a footnote or its last reference takes them; a new definition after a continued one goes after its continuation; the note shows the first paragraph read-only (`FootnoteInfo.continued`, `note.footnoteLong` en/id). `docs/dialect.md` › Footnotes. | `footnotes.test.ts`: delete with one / several (spaces, tab, lazy line) continuations, Backspace on the last reference, Insert after a continued definition, the `continued` flag |
| tests-focus-dim-vacuous | med | The test asserted only the `.cm-line`'s colour. → It asserts every annotation span in a dimmed line (ins, new, del, old, highlight, superscript, definition number) is `--ink-dim`, and the ins wash, highlight ground and its line are transparent. | Mutations: drop the superscript/number rule → fails; keep the grounds → fails |
| tests-smoke-result-before-epubcheck | med | smoke.mjs printed `RESULT:` before run-smoke.sh ran epubcheck. → smoke.mjs prints `STEPS: …`; run-smoke.sh prints the run's verdict last: `RESULT: PASS|FAIL  (steps: …; epubcheck: PASS|SKIP|FAIL)`, FAIL when either fails; the exit code matches. kalem-verify says which line is authoritative. | the real smoke below |
| tests-notes-oracle-self-referential | med | `expectNotesPlaced` ran layout.ts's `layoutNotes` on the measured boxes. → An independent oracle in `e2e/helpers/notes.ts` (`oraclePlaces`, written from the P1.5 rules with the DoD's numbers; `layoutConstantsAreTheDoDs` pins layout.ts to them); every note the page hides must be one the rules hide; the M6a combination test asserts, per combination, that every comment/footnote anchored in view has its note shown unless the rules leave it no room. | `notes.spec.ts` (all), `mentions.spec.ts` |
| tests-mutation-audit-incomplete | med | 10 mutations over ~9 items. → One recorded mutation per [auto] item (§ Mutation audit). | below |
| tests-rebuild-on-selection-untested | low | → `critic.test.ts`, `footnote.test.ts`: a same-line caret move keeps the very same DecorationSet (`toBe`), another line rebuilds, both marks modes. | `u.selectionSet \|\|` mutation fails 4 |
| tests-pdf-ins-del-not-rendered-checked | low | → `compile_critic.rs` `decorated()`: walks the PagedDocument's frames for a line shape under "dozens" / the insertion and through "hundreds" / "loose" (marked), none under "dozens" accepted. | template.typ ins → plain fails; del → plain fails |
| tests-glass-settings-baseline-masks-ring | low | → `theme-glass-settings.png` re-made with `--update-snapshots=all` (looked at: the Utsuwa Dark card and the chosen Glass card now show the ring). | the baseline |
| tests-renumber-property-weak | low | → Each inserted footnote gets a text only it has; after every step each definition must still hold its text under its label. | a "renumber on delete" mutation fails (`[^1] relabelled`) |
| tests-placement-after-settle-not-2-frames | low | → Read the note's placed top (the layer's `top`, without the entrance's 3 px rise: `placedNote`) after 2 frames, ±4 px, before the settled check. | `comments.spec.ts`, `footnotes.spec.ts` (both modes) |
| tests-review-items-partial | low | → `suggestions.spec.ts` runs `editor-menu-reject` and `editor-menu-reject-all` (exact bytes; one Ctrl+Z restores what Reject all took); `footnotes.spec.ts` Backspace after the superscript checks exact bytes; `critic.spec.ts` emptying an insertion checks exact bytes. | — |

Rejected by the verifiers and left as is: *tests-perf-comment-excludes-microtasks* (the window's bubble-phase `input` listener runs after the app's handlers and their microtask checkpoints, so Svelte's effect flush is counted; I agree with the rejection).

## Re-baselined on purpose (`e2e/meta/baselines.spec.ts` › `M6A_REBASELINED`, each with its reason)

`format-bubble.png`, `format-bubble-hint.png`, `editor-menu.png`, `format-menu.png`, `link-popover.png` (the bubble above the popover gains Comment / Footnote: added to the list), `compile-sheet.png`, `compile-sheet-light.png`, `compile-progress.png`, `theme-{paper,high-contrast,glass,glass-solid}-compile.png` (Suggestions control; the rust track's tighter sheet layout), `settings.png` (rings: added to the list), `settings-themes{,-light,-follow,-community}.png`, `select-open{,-light}.png`, `theme-{paper,high-contrast,glass-solid}-settings.png` (rings). Every `-actual` was looked at before it was accepted. New: `comment-note{,-hot,-editing}.png`, `footnote-note.png`, `suggestions{,-never,-active-line}.png`, `suggestion-bar.png`, `annotated-light.png`, `theme-{paper,high-contrast,glass}-annotated.png`. The guard passes; no other baseline changed.

Fix pass: `theme-glass-settings.png` re-made on purpose (`--update-snapshots=all`: the ring fitted inside Glass's 1,500 px tolerance, so the old ringless image still passed; it was already listed); `suggestions-active-line.png` and `suggestion-bar.png` (new M6a baselines) re-made for `nowrap` on shown marks (ux-6: `--}` now wraps whole). No other baseline changed.

Changed on purpose besides baselines (from the tracks): `counts.json` (+14 `M6a:` cases, noncharacters U+FDD0–U+FDEF don't count), `mentions.json` › `critic` (10 cases), `search.json` (+3 search, +1 replace), `compile.json` (+2 config, +5 set), `compile_pdf_input_{en,id}.snap` (template text only), M5a #9's registry test and the menu-order tests (format.spec, images.spec), M5a's "typing over the whole inside of a pair keeps the marks" (`**⟦bold⟧**` + Z → `**Z**`; marks.test).

## Mutation audit

One-line mutations to feature code, each restored after (the new test must fail):

| # | Mutation | Test that failed |
|---|---|---|
| 1 | `suggestions.ts` `tidyAt` returns null (no space rule) | `suggestions.test.ts`: 12 cases |
| 2 | `footnotes.ts` `footnoteCleanup` returns the transaction untouched | `footnotes.test.ts`: 3 cases (cut, rejected insertion, …) |
| 3 | `comments.ts` `setCommentText` no longer writes `<<}` as `<< }` | `comments.test.ts` "one line, never its closer" |
| 4 | `docx.rs` drops `Child::CommentEnd` | `docx_parts.rs`: 3 tests (structural validator) |
| 5 | `config.rs` writes `comments:` even at the default | `core::tests::compile`: 3 (incl. `contract_set_cases`) |
| 6 | `critic.rs` `kept`: an accepted deletion keeps its text | `core::counts`: `shared_contract_table`, `markup_variants` |
| 7 | `SuggestionBar` Accept button focusable, no `preventDefault` | `suggestions.spec` "Accept keeps the editor focused" (2) |
| 8 | `ThemeSwatch` sets the swatch theme's own `--line` inline | `themes.spec` swatch rings (5) |
| 9 | `CodexCard` no longer yields to a note being written | `footnotes.spec` "the note level with the line" (both modes) |
| 10 | `autosize` without the width refit | `notes.spec` M6a "hidden in focus mode" (4/4) |

Fix pass: one recorded mutation per [auto] DoD item (each restored after; "fails" = the named test failed):

| DoD | Mutation | Test that failed |
|---|---|---|
| #1 | scanner mutations (inline code / blank line / `{~~x~~}`) | `dialect.test.ts` (automated, 2 / 3 / 1 cases) |
| #2 | comrak tables off in `prose_blocks` (and the three scanner rules, automated) | `core::tests::dialect` corpus: the table-pipe case |
| #3 | `critic.rs` `kept`: an accepted deletion keeps its text (#6 above) | `core::counts` |
| #4 | `critic.ts` / `footnote.ts` `needsRebuild`: `u.selectionSet \|\|` | `critic.test.ts`, `footnote.test.ts` rebuild cases (4) |
| #5 | `footnoteCleanup` without `Prec.high` | `marks.test.ts` (6); Playwright: the critic layer's `HIDE` without `live: 'hide'` → `critic.spec` key-by-key stops (3) |
| #6 | the focus-dim rule for superscripts/numbers renamed away; the grounds' rule renamed away | `critic.spec` focus mode (each) |
| #7 | `commentTarget` back to a strict inside test | `comments.test.ts` (4 edge cases) |
| #8 | comment note `resync` a no-op; the session never leaves a shifted note; no `onpaste`; no refocus when the margin hides under the box | `comments.spec` (each fails its test) |
| #9 | the notes store no longer keeps `notes.writing`; MarginNote focusout not deferred | `comments.spec` scroll test; `comments.spec` session tests (console guard) |
| #10 | Insert footnote on `dialectOf(state, 50)` again; "renumber on delete" | `footnotes.test.ts` long-scene test; property test (`relabelled`) |
| #11 | footnote note `resync` a no-op; `CodexCard` not yielding (#9 above) | `footnotes.spec` Ctrl+Z test |
| #12 | `tidyAt` returns null (#1 above) | `suggestions.test.ts` (12) |
| #13 | the bar's top + 30 px | `suggestions.spec` "a click into dozens" (2) |
| #14 | `maskCritic` returns the text unmasked | `mentions.spec` M6a (2) |
| #15 | `Matcher::find` searches the masked body | `core::tests::search` (2) |
| #16 | `config.rs` writes `comments:` at the default (#5 above) | `core::tests::compile` (3) |
| #17 | the pre-pass keeps noncharacters already in the text | `compile_critic` / `export::critic` (4) |
| #18 | `docx.rs` drops `Child::CommentEnd` (#4 above) | `docx_parts.rs` (3) |
| #19 | `template.typ`: ins drawn plain; del drawn plain | `compile_critic::pdf_marks_both_sides…` (each) |
| #20 | `html.rs` drops `epub:type="noteref"` | `core::tests::compile*` (2) |
| #21 | `USES.comments`: every format but PDF | `compile.spec` M6a (1) |
| #22 | `ThemeSwatch` sets the swatch theme's own `--line` (#8 above) | `themes.spec` (5) |
| #23 | `note.footnoteLong` removed from `id.json` | `i18n.test.ts` key parity |
| #24 | the Resolve button without `aria-label` and `title` | `comments.spec` axe (2). (Removing only the text box's `aria-label` survives: its placeholder still names it, which axe accepts) |
| #25 | the highlight's ground 30 % instead of 12 % | `visual.spec` `comment-note*.png` |
| #26 | `buildCritic` 20 ms slower | perf "Long Night (annotated), book, never" |
| #27 | — (the sum of the above; the smoke's RESULT line now includes epubcheck) | — |

Plus the tracks' own: the scanner mutations (inline code, blank line, `{~~x~~}`) are automated in `core/tests/dialect.rs` and checked in `dialect.test.ts`; mock counts / compile / codex mutations (harness report). No test survived its mutation, so none needed strengthening beyond the focus-mode notes test (made deterministic in this pass).

## DoD

| # | Status | Evidence |
|---|---|---|
| 1 Lezer | PASS | `dialect.test.ts` (65): 57 corpus cases (fix pass: +22, where Lezer never reads a `{`), node names, no nesting, CRLF offsets, mutations fail (2 / 3 / 1 cases); 60 KB scan 15.4 ms (editor track, printed; ≤ 30) |
| 2 Rust spans | PASS | `core/tests/dialect.rs`: corpus (57) + comrak refs/defs; Rust now skips link tails, inline HTML, autolinks, bare links and reads table cells one by one, as Lezer; `every_rule_is_pinned_by_the_corpus` (2 / 5 / 1) |
| 3 Counts | PASS | `counts.json` +19 cases (Rust + mock; fix pass +5); invariant on EN/ID/critic fixtures; 61 KB counted in 23.7 ms, spans 1.4 ms (`cargo test … -- --nocapture`) |
| 4 Styling and hiding | PASS | `critic.test.ts`, `footnote.test.ts` (exact tables, both modes; fix pass: the same-line caret move keeps the very DecorationSet, both modes), `ime.test.ts` with critic + footnote |
| 5 Never-mode units | PASS | `marks.test.ts` (37 new exact cases; fix pass +6 with a footnote reference inside a cut/typed/pasted selection whose partner mark is outside), `critic.spec.ts` key by key |
| 6 Look in the page | PASS | `critic.spec.ts` (computed styles from tokens, no mark characters; focus dim now asserted on every annotation span and ground) |
| 7 Comment commands | PASS | `comments.test.ts` (43: +4 a caret touching a comment) |
| 8 Comment note | PASS | `comments.spec.ts` (30: both modes, every route, placed ±4 px at 2 frames, Esc, undo, resolve, hot, disabled, ID, axe; fix pass: the note session follows its comment, Ctrl+Z in the note, undone resolve, focus never lost (Ctrl+Z, Ctrl+., 1,180 px, Tab, Shift+Tab), paste, touching edges, the written note kept while the desk scrolls) |
| 9 Layer unchanged | PASS | `frozen.test.ts` (sha256 of `layout.ts`, `MarginNotes.svelte` as of P2, unchanged); `notes.spec` M6a block (combinations with an independent oracle and a per-combination "anchored in view → shown or no room" check, alignment, re-layout, focus mode / 1,180 px). MarginNote.svelte (not frozen) defers its focusout by a microtask |
| 10 Footnote commands | PASS | `footnotes.test.ts` (49, incl. the 200-sequence property test, now with identity; cut + paste keeps the text; multi-paragraph definitions; a 600 KB scene with the parse budget run out) |
| 11 Footnote note | PASS | `footnotes.spec.ts` (16; level ±4 px at 2 frames and settled, with the card yielding, Ctrl+Z in the note re-syncs, numbering, delete, routes, Esc, 1,180 px, Backspace + undo, ID, axe) |
| 12 Suggestion commands | PASS | `suggestions.test.ts` (36) |
| 13 Suggestion UI | PASS | `suggestions.spec.ts` (15; + the editor menu's Reject and Reject all, one undo) |
| 14 Mentions | PASS | `mentions.json` › critic (Rust, JS, mock); `mentions.spec` M6a |
| 15 Search | PASS | `search.json` + `core/tests/search.rs`, mock; `search.spec` M6a |
| 16 Presets on disk | PASS | `compile.json` config/set (Rust `contract_set_cases`, `mock-compile.test.ts`) |
| 17 IR | PASS | `compile_critic.rs` snapshots (accept/drop, reject/drop, marked/keep), sentinel scan over 5 formats × 3 modes; M5a/M5b snapshots unchanged except the PDF template text |
| 18 DOCX | PASS (auto) / MANUAL-PENDING (Word) | `docx_parts.rs` structural validator + `read_docx`; real smoke DOCX checks. Human: open the DOCX in Word (no repair prompt, comments on their text, tracked changes; Accept All = the `accept` text) |
| 19 Other formats | PASS | `compile_writers.rs` / `compile_critic.rs` snapshots; PDF: the underline and strike lines found on the PagedDocument (marked), none accepted; epubcheck on `en-marked.epub`, `id-marked.epub`: 0/0 |
| 20 Footnotes in all formats | PASS (one deviation) | EPUB noteref/endnote with back links (epubcheck 0), DOCX `w:footnote`, PDF on the page of its reference, unique ids. `role="doc-endnote"` not written (Deviation 3) |
| 21 Compile sheet | PASS | `compile.spec.ts` M6a; `compile.svelte.test.ts` `warningText` |
| 22 Swatch rings | PASS | `themes.spec.ts` (ring = the page's `--line` under every theme; Utsuwa Dark edge on High contrast and Glass, ≥ 25 sRGB units); `theme-glass-settings.png` re-made so it shows the ring |
| 23 i18n | PASS | i18n lint + key parity; the flows run once in Indonesian (comments, footnotes, suggestions specs) |
| 24 axe | PASS | comments / footnotes / suggestions / compile specs (dark, light); `themes.spec` annotated Write per theme |
| 25 Baselines | PASS | 12 new, the listed re-baselines, the `suggestion-bar` strip (≤ 150 ms, reduced motion), review shots 106–119 |
| 26 Speed | PASS (one deviation) / MANUAL-PENDING (WebKitGTK) | perf (fix pass): annotated 60 KB p95 15.0 ms (active-line), 13.3 ms (never); comment-text work p95 11.7 ms (Deviation 1); layout no IPC (`notes.spec` P1.5 #12). Real WebView2 60 KB p95 12.8 ms. Human: WebKitGTK debug overlay on the annotated scene |
| 27 Gates | PASS | fix pass: full `check-m1.sh` RESULT: PASS (1,126 Playwright, 0 flaky); real smoke `RESULT: PASS  (steps: PASS  (60/62 steps, 2 MANUAL); epubcheck: PASS)` (the 2 MANUAL are P2's Mica captures); sizes above |
| 28 Design review | PASS | `docs/reviews/M6a-design-review.md`: no ⚠️ fatal; three ⚡ found and fixed |
| 29 Dogfood | MANUAL-PENDING | the user: comments and footnotes on a real chapter in both marks modes, accept/reject an imported Scrivener scene's suggestions, DOCX with comments + tracked changes opened in Word |

## Deviations

1. **Comment-text perf is measured as work, not keydown→frame** (`perf/keystroke.spec.ts`). Chromium paces the frame after a `<textarea>` input on its own clock (headless, vsync off): a bare textarea added to the page, with no handler, scores keydown→frame p95 ≈ 18 ms with ~3 ms of work, while the contenteditable editor's frame starts within 1 ms (traced: the gap is idle time before `BeginMainFrame`). The test measures keydown → end of `input` + first rAF → frame done (p95 9.3 ms, budget 16) and prints the raw number (p95 ~21 ms) and the bare-textarea control beside it. The real WebView2 check of typing in a note is part of the dogfood (#29).
2. **The caret's Codex card hides while a note's text box has the focus** (see change 1). Not in the DoD; needed for #11's "level with the line" in seed `mockup`.
3. From the rust-compile track (recorded in `contract.md`): a default DOCX no longer contains the empty `comments.xml` / `commentsExtended.xml` (DoD #18 asks for none; the default zip isn't byte-identical to M5a's, `document.xml` is); `role="doc-endnote"` is not written (deprecated in DPUB-ARIA 1.1; epubcheck warned RSC-017); `Del` has a `sub` flag (Markdown writes substitutions back as in the source); `_x_` underscore emphasis right at a kept span's edge stays text in marked/keep modes; the Compile sheet's format radios are in two columns and rows are tighter (to fit 1440×900).
4. From the editor track: a comment's markup stays hidden on its own line while its note is being written (else the text shows twice); a comment on an empty line writes `{>><<}` plus a line break; new i18n key `format.notHere`; ID `note.footnoteText` = "Catatan kaki {n}".

## Known issues

- The annotated 60 KB scene in active-line mode runs at p95 15.0–15.5 ms against the 16 ms budget: little headroom. The profile shows the Codex matcher (~0.45 ms/key) and the whole-doc dialect index walk per edit as the next things to trim.
- `notes.spec` › M6a "scroll, resize … within 2 frames" missed once by 0.8 px (4.8 vs 4) under a 5-worker load in the integration pass; it passes alone (8/8) and in all three full gate runs (fix pass included).
- Fix pass, by design: a paste that brings back a cut footnote's definition does not also remove an orphan in the same edit (a paste over a selection holding another label's last reference leaves that definition until it is deleted from its note); only the last cut is remembered. A comment's text where the margin is hidden stays deferred (DoD); a focused note whose comment is renumbered by an outside change (an undo, a reload) hands the focus to the editor rather than following its comment to the new note.
- The footnote note of an imported multi-paragraph footnote is read-only (its first paragraph shows; the rest is edited in the text).
- 💡 items 4–6 of the design review are open with reasons.

## Manual steps for the human

1. **Word (#18):** compile the Lantern Ferry sample to DOCX with Comments "As Word comments" and Suggestions "As tracked changes"; open it in Word on Windows: no repair prompt, the comments sit on their text, the tracked changes show; Review › Accept All gives the text of an `accept` compile.
2. **WebKitGTK (#26):** the WSLg dev window with the debug overlay on "Long Night (annotated)" (seed `perf-annotated`): p95 < 16 ms while typing.
3. **Glass (P2 #20, unchanged):** the two Mica captures are MANUAL on this machine: check by eye that Mica shows through the title bar, and that Utsuwa Dark is solid again.
4. **Dogfood (#29):** comments and footnotes on a real chapter in both marks modes (try a cut and paste of a sentence holding a footnote, and Ctrl+Z inside a note), accept and reject an imported Scrivener scene's suggestions, compile to DOCX with comments and tracked changes and open it in Word.

