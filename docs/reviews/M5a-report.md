# M5a report: writing without Markdown, and Compile

M5a is the first run of M5 (SPEC step 6). It has two parts:
- the formatting commands, the selection bubble, the menus and "Never show marks" (§14 #21);
- Compile to Markdown, HTML, DOCX, EPUB and PDF from one IR, with the Compile sheet, presets in `kalem.yaml` and a per-doc include flag (§9).

Three tracks built it in parallel (rust-compile, frontend, harness), and the integration pass on 2026-10-23 joined them up. A review pass the same day fixed 20 confirmed findings (section "Review fixes"). This file records the DoD status, the exe sizes, what both passes changed, and what's left for the human.

## Exe and setup size (DoD #14, #18, #24)

Release builds with cargo-xwin and Kalem's release profile (LTO).

| Build | kalem.exe | NSIS setup |
|---|---|---|
| Before Typst (P1.5, recorded in ARCHITECTURE §12 M5a #24) | 14,249,984 B | 4,741,364 B |
| **M5a as shipped**: Typst with the four vendored Libertinus Serif faces, typst-kit `scan-fonts` only | **44,766,208 B** | **13,952,990 B** |
| M5a with typst-kit `embedded-fonts` instead, measured once in the integration pass, not shipped | 53,232,128 B | 17,443,155 B |
| M5a after the review pass (this build) | 44,775,424 B | 13,962,704 B |

The `embedded-fonts` variant added the feature and loaded `typst_kit::fonts::embedded()` in `bundled_store()`, so LTO couldn't drop the data. Both files were restored afterwards. Vendoring saves 8,465,920 B on the exe and 3,490,165 B on the setup. The Typst spike measured 1,475,072 B → 40,257,024 B (DoD #14). The real smoke reads the size of the dev copy's `kalem.exe` (`test-results/real-smoke/report.json` › `exe.bytes` = 44,766,208).

## DoD table (ARCHITECTURE §12, "M5a: definition of done")

| # | Item | Result | Evidence |
|---|---|---|---|
| 1 | Toggle commands | PASS | `src/lib/editor/format.test.ts`, 62 exact before/after cases. Each is checked with undo/redo, the Lezer node, `activeFormats`, round trips and no-op while composing or read-only (vitest step of check-m1). Mutation audit #1 below. |
| 2 | Keys | PASS | `formatKeys.test.ts` (`runScopeHandlers`, composing and keyCode 229 not handled); `e2e/app/format.spec.ts` › shortcuts (key by key, mock disk bytes, twice → original, one Ctrl+Z; Ctrl+Alt+1 keeps the view, Ctrl+1 switches). |
| 3 | The marks setting | PASS | `format.spec.ts`, `writing.spec.ts`, `settings.spec.ts`; Vitest on the store and `WritingSettings.test.ts`. |
| 4 | Hidden on the active line too | PASS | `live.test.ts` (never vs active-line hidden ranges); `format.spec.ts` (`lineShown`). Mutation audit #4. |
| 5 | Arrows step over marks | PASS | `marks.test.ts` (stops 0 1 2 5 6 7 8 11 12 / 12 11 10 7 6 5 4 1 0; Shift, Home/End, Ctrl+arrows; line-start prefixes); `format.spec.ts` (caret x changes on every press). Mutation audit #3. |
| 6 | Deleting never breaks a mark | PASS | `marks.test.ts` (35 exact-bytes cases, a stray-mark parse check, one undo each; the active-line case now presses the real keys through the keymaps, with a never-mode NEG); `format.spec.ts` (Backspace/Delete/Ctrl+Backspace, 11 selection cases, paste, a heading moved by cut and paste, Backspace after a hard break). Mutation audit #2. |
| 7 | IME rule kept | PASS | `ime.test.ts`: the composition-mapping case with `marksFor.never` (highlight + live + focus + paragraphs + codex + marks): every plugin's set equals its pre-composition set mapped through the changes, the hidden marks are `**`, `# `, `*`, `*` on their text, the Codex mark moved with "Mara", and the rebuild at compositionend drops the unpaired `**`. A "rebuild while composing" mutation fails it (and two other cases). The CDP IME case in `format.spec.ts` is `test.skip` (headless Chromium doesn't mark keydowns as composing). |
| 8 | When the bubble shows | PASS | `format.spec.ts`: timing from release to the bubble, a drag probe, geometry, scroll-follow, hidden while the selection is scrolled out of the desk and back on return, every hide path, Esc in focus mode, never for a synopsis selection (sampled every frame for 450 ms with an editor selection held). `place.test.ts`. Mutation audit #7. |
| 9 | What the bubble does; one registry | PASS | `format.spec.ts` (each button checked on the mock disk, `aria-pressed`, the link popover, Codex entry); `formatItems.test.ts` (the same ids in the same order, the fake `insert` item). |
| 10 | Editor menu | PASS | `format.spec.ts` (right-click in a selection, Shift+F10, ContextMenu: focus lands on Bold, ArrowDown/Up wrap, Home/End, Heading ▸ by ArrowRight and Heading 3 by Enter; near the window bottom it opens upwards and stays inside, Heading unfolded too; closed by a view or scene switch; the empty-selection right-click not `defaultPrevented`); `place.test.ts` (`placeMenu`). |
| 11 | Format menu | PASS | `format.spec.ts` (reached with a real Tab, Enter focuses the first item, arrows move), `views.spec.ts` (title bar fit at 1280×820 and 1000 px, en and id). |
| 12 | Hints and the synopsis placeholder | PASS | `format.spec.ts` (hint once per device, `hintsSeen`, "Add a synopsis" en/id). |
| 13 | Speed and safety | PASS | `e2e/perf/keystroke.spec.ts` in the final gate: never mode (write view, book) p50 8.00 / p95 10.70 ms; bold toggle p50 9.80 / p95 13.80 ms over exactly 20 toggles (the review pass's full gate; the toggle test's shape is described below, and a negative control fails it). `format.spec.ts`: no IPC and no dispatch from the bubble's listeners; **layout reads now measured**: every `coordsAtPos` / `getBoundingClientRect` from the bubble's code is inside CodeMirror's measure phase and there is at most one read batch per frame (document-timeline frame) while it follows a scroll. |
| 14 | Typst spike | PASS | check-m1 `xbuild-spike` step (host `cargo test` + cargo-xwin build). |
| 15 | Presets and author on disk | PASS | `core/tests/compile.rs` (`contract_set_cases`, `contract_config_cases`) and `src/dev/mock-compile.test.ts` run every `compile.json` › `config`/`set` case. That now includes the trailing-comment case added in this pass (both sides). The new-project golden is unchanged. Mutation audit #9. |
| 16 | The include flag | PASS | `compile.json` › `include` in Rust and the mock (now with a hand-written `compile: true` removed by `null` and rewritten in place by `false`); `BinderNode.compile` after open, set_meta, move, trash, restore and an external edit (Rust). |
| 17 | The walk and the IR | PASS | `compile.json` › `walk` (Rust + mock); the insta IR snapshot of `src-tauri/tests/fixtures/compile/` (unchanged by this pass); the count invariant for EN and ID; `ir.rs` unit tests: prose under a tag-only line kept and counted like the body (`<END OF FILE>`, `<Main …`, `<Kai>`, a `<div>` block, `<title …>`, `<?php`), control characters, two labels that make the same note id. Mutation audit #10 (footnote numbering). |
| 18 | Fonts | PASS | Libertinus Serif vendored (`src-tauri/resources/fonts/` + `OFL.txt`); a `font_missing` Rust test; Settings › About and `src/lib/styles/FONTS.md` list it. The exe was measured both ways (table above). |
| 19 | Markdown and HTML | PASS | insta snapshots (EN, ID); strict XHTML parse; footnote links both ways; the hostile-text scene in all five formats; U+000B / U+000C / U+0001 never reach a file (`compile_writers.rs` › `control_characters_make_well_formed_files`). |
| 20 | DOCX | PASS / MANUAL-PENDING | `docx_rs::read_docx`, the `document.xml` snapshot, styles, indents, page breaks, footnotes, `w:pgSz`, the running head (`compile_writers.rs`); a scene, title, author and chapter title with U+000B, U+000C and U+0001 give well-formed XML (strict parse, no C0 control left) that `read_docx` reads back. **[manual]** The "opens in Word without a repair prompt" check is pending: open `src-tauri/target/compile-fixtures/en.docx` and `id.docx`. |
| 21 | EPUB | PASS | Snapshots plus the structural validator in `cargo test`; check-m1 `epubcheck` step: 0 fatals, 0 errors, 0 warnings on the EN and ID fixtures (epubcheck 5.2.1); the self-test fails an EPUB with its nav removed. check-m1 now empties `src-tauri/target/compile-fixtures/` before `cargo test`, and a missing `en.epub` / `id.epub` is a FAIL (exit 1), not a SKIP. |
| 22 | PDF | PASS | Page count stable, fonts embedded, title page, chapter breaks, heads and numbers, four sizes within 0.5 pt, the Typst input snapshot; hyphenation EN + ID with a 24-word `hyphen_id` table (`compile_writers.rs`, `hyphen_id.rs`). Mutation audit #8. |
| 23 | The `compile` command | PASS | `compile.rs`: temp file plus rename, nothing left on `io`; `invalid` for relative paths and project folders, **now through the command's own way in** (`Project::compile_input_for`, which the Tauri adapter calls), including `nowhere/../manuscript/` and `./manuscript/./`, with no file or temp file left; `not_found`; progress order; `compile_reveal`. The real smoke refuses `manuscript/`, a `..` detour and `templates/` through raw IPC. The fixture PDF compiles in 29 ms (printed). Mutation audit #6 and #13. |
| 24 | Real smoke | PASS | `e2e/real/run-smoke.sh --launch` → `RESULT: PASS (45/45 steps)`: all five formats through raw IPC (md 677 B, html 2362 B, docx 28079 B, epub 5236 B, pdf 20876 B with 7 pages, magic bytes checked); `compile` into `manuscript/`, `nowhere/../manuscript/` and `templates/` → `invalid`, nothing written (new); Ctrl+B → `smoke **boldword** end`; never-mode Backspace → `smoke **boldwor** end`; one `compile: false` line; `smoke-compile.png`. The exe under test: 44,775,424 B. |
| 25 | The Compile sheet | PASS | `e2e/app/compile.spec.ts` (the sheet tests; a saved scope whose folder is gone falls back to the whole manuscript with a note, and compiles). `compile.svelte.test.ts` (gone folder or collection, also while the sheet is open). |
| 26 | Compiling | PASS | `compile.spec.ts` (flush first, `compile_config_set` only on change, the save dialog, progress "Reading 2 of N scenes…" mid-read with `aria-valuenow` 2 and then "Writing the file…", foreign jobs ignored, the toast with Show in folder, `compile-error` worded by kind in the UI language, an empty scope disables Compile… with its reason before any dialog). Mutation audits #5 and #11. |
| 27 | Include in compile | PASS | `compile.spec.ts` (one `doc_set_meta`, one line on the mock disk, `data-compile`, the description, no `binder_tree`; rows under a left-out folder recede too, `data-compile="folder"`, "Not included in compile: its folder is left out", and their item is unchecked, `aria-disabled` and writes nothing). |
| 28 | i18n | PASS | check-m1 `i18n lint` (key parity, no hard-coded text); the Indonesian runs of the bubble, the menu and the sheet are in `format.spec.ts` and `compile.spec.ts`. |
| 29 | axe | PASS | `visual.spec.ts` › accessibility (axe, M5a): the bubble ± hint, the link popover, both menus, Settings › Writing, the Compile sheet for each format, in progress and with an error, and Contents with an excluded row; dark and light. |
| 30 | Screenshot baselines | PASS | The new baselines, the re-baselines and the strip `format-bubble.png` are in `visual.spec.ts`; review shots 59–71. Every re-baselined file and its reason: section "Re-baselined screenshots". |
| 31 | Gates | PASS | The full `scripts/check-m1.sh` ends `RESULT: PASS` (16 steps: Playwright 700 passed, 1 skipped; perf; epubcheck on this run's EPUBs; build-win; xbuild-spike with Typst; no openssl), and the real smoke ends `RESULT: PASS (45/45 steps)`. |
| 32 | Design review | PASS | `docs/reviews/M5a-design-review.md`: no ⚠️ fatal items; two ⚡ important items found and fixed; five 💡 items listed for M5b. |
| 33 | Dogfooding | MANUAL-PENDING | The human: write a scene with only shortcuts and the bubble in "Never show marks"; compile to all five formats; open the DOCX in Word, the EPUB in a reader and the PDF; judge the Indonesian hyphenation. |

## Review fixes (second pass, 2026-10-23)

Every CONFIRMED finding of the review, fixed at the root, each with a test that fails without the fix (checked by mutation where marked ✱).

| Finding | Fix | Test |
|---|---|---|
| correctness-html-block-drops-prose | `ir.rs`: an `HtmlBlock` is no longer dropped. Its tags go (the counting rules' tag test), a line left empty goes, a `<` that starts no tag is escaped, and the rest is parsed as Markdown into the scene. Contract § Compile › Text says so. | `ir.rs` `prose_under_a_tag_line_is_kept` (the finding's scene, `<Main …`, `<Kai>`, a `<div>` block, `<title …>`, `<?php`; each counted like the body), `pipes_stay_text_and_raw_html_is_dropped` updated |
| correctness-docx-control-chars | `ir::clean` on every text the writers get (scene text, code, link URLs and titles, image fields, the book title, author, part and chapter titles): U+000B → a line break (in text) or a space, U+000C → a space, other C0 controls (not tab, LF, CR) and U+FFFE/U+FFFF dropped. | `control_characters_never_reach_a_writer` ✱, `compile_writers.rs` `control_characters_make_well_formed_files` (DOCX + EPUB strict XML, `read_docx`, HTML, Markdown) ✱ |
| correctness-footnote-id-collision | `SceneNotes::id_of`: ids stay `<scene>-<label>`, and a later label that makes an id already taken gets `-2`, `-3`, … The fixture's ids and snapshots are unchanged. | `labels_that_make_the_same_id_stay_two_notes` |
| correctness-mock-include-flag-divergence | `setCompileFlag` in the mock removes any `compile:` line on `null` / `true`, as Rust does. | two new `compile.json` › `include` cases (hand-written `compile: true` + `null` → removed; + `false` → rewritten in place), passed by Rust and the mock (the mock failed the first before the fix) |
| ux-editor-menu-offscreen | `placeMenu` (`format/place.ts`) + a `fitMenu` action in `Write.svelte`: the menu opens at its anchor, flips above it (above the caret line for the keys) near the bottom, clamps 8 px inside, and is placed again by a ResizeObserver when Heading unfolds. | `place.test.ts` › `placeMenu`; `format.spec.ts` "near the window bottom…" |
| ux-compile-stale-scope | `compile.fixScopes()` on load and whenever the tree or collections change while the sheet is open: a scope whose folder or collection is gone becomes the whole manuscript, with the note `compile-scope-gone`. | `compile.svelte.test.ts`, `compile.spec.ts` "a saved scope whose folder is gone…" |
| ux-excluded-folder-children | `Binder.svelte` works out rows left out by a folder above them: the same receded look, `data-compile="folder"`, the description "Not included in compile: its folder is left out"; their menu item is unchecked, `aria-disabled` with the note "its folder is left out", and does nothing (`RowMenu` gained `disabled` and `note`). | `compile.spec.ts` "scenes in a left-out folder…" |
| ux-never-cut-moves-lose-prefix | `marks.ts`: a deleted or cut selection that empties its line from the text start takes the line's prefix too (the line becomes an empty paragraph); typing over keeps it. `copyPrefix` (`clipboardOutputFilter`): copying or cutting a line's whole text carries its hidden prefix; part of a line copies plain. | `marks.test.ts` (6 new cases + the finding's cut-and-paste flow), `format.spec.ts` "a heading moved by cut and paste…" (real Ctrl+X / Ctrl+V) |
| ux-bubble-pinned-offscreen-selection | `placeBubble` returns null when the whole selection is above the desk or below the window; the bubble parks (hidden) and comes back when the selection scrolls back. | `place.test.ts`, `format.spec.ts` "it hides while its selection is scrolled out…" |
| ux-popovers-survive-view-switch | `Write.svelte`: an effect on the view and the scene clears `ui.editorMenu` and `ui.linkPopover`. | `format.spec.ts` "a view or scene switch closes…" |
| ux-link-popover-focus-escape | `LinkPopover.svelte`: Tab and Shift+Tab go round the field and its buttons; focus moved elsewhere closes it. | `format.spec.ts` "the link popover keeps Tab inside it…" |
| ux-compile-empty-and-raw-errors | Compile… is disabled with the reason `compile-nothing` when the scope has 0 scenes (`run()` refuses too); `compileErrorText` words failures by kind (invalid path, nothing to compile, not found, io + detail) in en and id. | `compile.svelte.test.ts`, `compile.spec.ts` "a scope with every scene left out…", "failures are worded…" |
| ux-never-hardbreak-backslash | `paragraphs.ts` `hardBreakBefore` + `joinHardBreak` (active-line keymap) and `marks.ts` `join` (never mode): joining across a hard break removes its `\` (or trailing spaces) with the line break. | `marks.test.ts` (3 never-mode cases, an active-line case), `format.spec.ts` (Shift+Enter, Home, Backspace on the mock disk) |
| tests-01 | The target check moved into core: `Project::compile_input_for(preset, path)` runs `check_target` (now resolving `.` and `..` by hand before canonicalising) and is the command's only way in. The mock resolves `.`/`..` too. | `compile_errors_leave_nothing_behind` runs every forbidden path through `compile_input_for` + `compile_to` (no file, no temp) ✱ (both "skip the check" and "no `..` resolving" fail it); `mock-compile.test.ts`; real smoke step "M5a #23: the command refuses a target inside the project" |
| tests-02 | `epubcheck.sh`: no file given and `en.epub` or `id.epub` missing → exit 1; exit 3 only for fetch failures. `check-m1.sh` empties the fixtures folder before `cargo test`. | run by hand: an empty folder → `FAIL … en.epub is missing`, rc 1 |
| tests-03 | `ime.test.ts` never-mode case: each plugin's set equals the pre-composition set mapped through the composed changes; hidden marks and the Codex mark re-asserted on their text; the vacuous `size >= 0` replaced by the post-rebuild expectation. | ✱ "rebuild while composing" fails it |
| tests-04 | `mock.holdCompile(page, at)` (`'read'`, `n`, `'writing'`). | `compile.spec.ts` "progress words…", `mock-compile.test.ts` |
| tests-05 | Real keyboard paths for both menus (see #10, #11 above). | `format.spec.ts` |
| tests-06 | A layout-read probe (stack-attributed `coordsAtPos` / `getBoundingClientRect`, `view.updateState`, frames by `document.timeline.currentTime`). It found a real double read in one frame under load (CodeMirror's synchronous scroll measure plus its frame measure), so the bubble now skips a second read in the same frame and reads again next frame. | `format.spec.ts` "showing it and following a scroll read layout at most once per frame…" |
| tests-07 | Every re-baselined file is listed below with its reason, checked by a pixel diff against HEAD. | — |
| tests-08 | (a) the active-line case presses Backspace/Delete through the keymaps (`runScopeHandlers` + the default keymap) and has a never-mode NEG; (b) the synopsis test holds an editor selection, then samples the bubble every frame for 450 ms. | `marks.test.ts`, `format.spec.ts` |

### Re-baselined screenshots (existing files changed in M5a)

Checked with a pixel diff against `HEAD` (threshold 24 on the RGB sum): where each file changed.

| Files | What changed | Reason |
|---|---|---|
| `binder-light`, `binder-open`, `binder-status`, `codex-create`, `codex-entry`, `codex-entry-light`, `date-picker`, `editor`, `editor-book`, `editor-light`, `editor-spaced`, `inspector`, `margin-details`, `margin-notes`, `margin-notes-details`, `margin-notes-light`, `mention-card`, `mention-hover`, `search` | only the title bar, x 1082–1125, y 11–23 | the Format and Compile buttons (a doc on the Write desk shows both) |
| `editor-live`, `margin-notes-hot` | the same title bar box plus 2 isolated pixels (anti-aliasing) | the same |
| `collection-editor`, `collections`, `conflict`, `conflict-merge`, `corkboard`, `corkboard-light`, `empty-desk`, `history`, `history-light`, `history-project`, `history-side`, `names`, `names-id`, `outliner`, `stats`, `template-picker` | only x 1115–1125, y 11–23 | the Compile button alone (no Format button off the Write desk or without a scene) |
| `settings`, `settings-writing`, `settings-writing-light`, `snapshot-sheet` | the title bar box, and grey → subpixel (LCD) anti-aliasing of the text behind the scrim (sampled pixels: `[46,43,40]` → `[67,47,34]`); the sheets themselves are unchanged | the title bar buttons; the anti-aliasing mode of the dimmed desk changed with them, nothing visible. The marks group is in the new `settings-writing-marks(-light).png` |
| `font-picker` (clip) | the bottom 55 px (y 809–863) | the Formatting marks group above the font list pushes "Reset to defaults" out of the clip |
| `settings-about` (clip) | the whole list | Libertinus Serif added to "Bundled fonts" |

This pass changed no baseline.

## What the integration pass changed

1. **The bold-toggle perf test (DoD #13) failed at p95 18.7 ms.** The cause was the test's shape, not the format code. I profiled it with a CDP CPU profile, a Chrome trace and in-page probes:
   - **Off-screen words.** `setCaret` didn't scroll, so each of the 20 words lay outside the viewport, and every press made CodeMirror draw an extra viewport around the selection (gap elements, a line added and removed). With the words scrolled into view, p50 fell from 16 to 13 ms.
   - **Same-frame keyup.** `press('b')` releases the key at once, so the keyup's handlers ran inside the measured frame (about 2 ms). The typing runs hold each key 25 ms (`type(…, { delay: 25 })`).
   - **The same cost when typing.** Typing one character at a freshly placed caret with `press` measured the same as a toggle (p50 13, p95 17–19 ms). So a toggle costs no more than a typed key.

   The test now scrolls each word into view (`setCaret(…, { scrollIntoView: true })`), waits for the margin notes (`notesSettled`), holds the key 25 ms like the typing runs, and clears Control's own keydown so exactly 20 samples count. Result: p95 12.3–15.1 ms over six runs (four repeats and two full gates). A 6 ms busy loop in `format.ts` › `commit` makes it fail (p95 19.0 ms), so it still catches a regression. Files: `e2e/perf/keystroke.spec.ts`, `e2e/helpers/ui.ts` (`setCaret` option).
2. **Mock vs Rust: the trailing `# comment` on a rewritten preset line.** Rust kept it and the mock dropped it. The mock now does what Rust does (`trailingComment` in `src/dev/mock-compile.ts`, a port of `format::trailing_comment`). The case is now in `compile.json` › `set` (`last:` and a preset line keep their comments; missing formats are appended), and both sides pass it (Rust `contract_set_cases`, mock 50/50).
3. **ARCHITECTURE §2/§9** no longer name `epub-builder` or typst-kit `embedded-fonts`. They now name `zip` 8.6.0 with the hand-written EPUB writer and its reason, the vendored Libertinus Serif, and the Typst template reading the IR as JSON. The MPL-2.0 licence note went with epub-builder.
4. **Design fixes** (`docs/reviews/M5a-design-review.md`):
   - the Compile sheet's footer (error, progress, Compile…) is sticky, so the action no longer scrolls off at 900 px;
   - an excluded binder row is italic with its icon tile faded, besides `--ink-3`, so it reads at a glance and not by colour alone.
5. **The verify skill** documents the perf test's shape, `setCaret`'s new option and the mock's comment rule.

## Test audit (one-line mutations to the feature code, each restored from a backup)

| # | Test | Mutation | Result |
|---|---|---|---|
| 1 | `format.test.ts` | `segments()` no longer trims trailing spaces | caught (2 failed) |
| 2 | `marks.test.ts` | `visibleDeletion` never drops an emptied pair | caught (≥ 5 failed) |
| 3 | `marks.test.ts` | `keepPrefixes` doesn't move a caret at the line's very start (`pos > line.from`) | caught (2 failed) |
| 4 | `marks.test.ts` / `live.test.ts` | `live.ts` reveals the active line in never mode | caught (≥ 6 failed) |
| 5 | `compile.svelte.test.ts` | the store always calls `compile_config_set` | caught |
| 6 | `core/tests/compile.rs` | `templates` dropped from the forbidden folders | caught (`compile_errors_leave_nothing_behind`) |
| 7 | `format.spec.ts` (Playwright) | the bubble's Esc handler no longer stops propagation | caught ("Esc only hides it in focus mode") |
| 8 | `hyphen_id.rs` tests | a break needs ≥ 2 letters after it instead of ≥ 3 | caught (`kbbi_table`, `soft_hyphens_only_in_plain_latin_words`) |
| 9 | `compile.rs` | a rewritten line drops its trailing comment | caught (`contract_set_cases` with the new case, `a_changed_line_keeps_its_trailing_comment`) |
| 10a | `compile.rs` / `compile_writers.rs` | remove the de-duplication guard on IR notes | survived in the integration pass, and the review showed it was not harmless: two labels could make the same id (`a.1`, `a_1`) and lose a note. Ids are unique per scene now (`SceneNotes::id_of`), which makes the guard truly redundant; `labels_that_make_the_same_id_stay_two_notes` pins the case |
| 10b | `compile.rs` / `compile_writers.rs` | a note referenced twice gets a new number each time | caught (8 failed) |
| 11 | `compile.spec.ts` (Playwright) | COMPILE_PROGRESS of another job is no longer ignored | caught |
| 12 | `perf/keystroke.spec.ts` | a 6 ms busy loop in the format command | caught (p95 19.0 ms) |
| 13 | `core/tests/compile.rs` | `compile_input_for` ignores `check_target`; `check_target` without the `..` resolving | both caught (`compile_errors_leave_nothing_behind`) |
| 14 | `ir.rs` / `compile_writers.rs` | `clean()` returns its input | caught (2 failed) |
| 15 | `ime.test.ts` | the IME-safe plugins rebuild on a doc change while composing | caught (3 failed, the never-mode case among them) |

The harness track already ran 10 mutations of `src/dev/mock-compile.ts` against `mock-compile.test.ts`, all caught.

## Deviations (from the plan, all recorded in contract.md or ARCHITECTURE)

- EPUB is written with `zip` 8.6.0 (no new crate: already in the graph through docx-rs). `epub-builder` was removed, because 0.8.3 gives `dc:language` and `dc:creator` the same id.
- Dev-dependency `quick-xml` 0.41.0 (already in the graph) for the strict XML checks.
- The DOCX body style is "Body Text", because docx-rs always writes an empty Normal.
- The title bar's Format and Compile buttons are icons with `aria-label` and tooltips, since text buttons overlapped the tabs at 720–1280 px. Below 820 px "Close project" shrinks to its ×.
- While compiling, only Compile… is disabled. axe flagged a sheet with nothing focusable, so the sheet can be closed mid-run, and a failure after that comes as an error toast.
- `DocMeta` has no `compile` field: the frontend sets `BinderNode.compile` from the change it sent.

## Known issues / follow-ups (M5b)

- DoD #20 [manual]: Word's repair prompt is unchecked.
- The five 💡 design items in `M5a-design-review.md`: "not installed" only for PDF, the native `select`s, the hint's placement, the bubble's edge over the line above, and tighter sheet spacing.
- The CDP IME test in `format.spec.ts` stays skipped (headless Chromium can't mark keydowns as composing); Vitest covers the rule.
- `src-tauri/target/` is at the disk guard's 15 GB limit (the guard cleans it automatically when it's over).
- HTML blocks (review fix): a footnote reference inside an HTML block whose definition is outside it stays text (comrak resolves references per parse), so the count invariant would differ by that reference for such a scene. Rare; no fixture has it.
- Control characters other than U+000B / U+000C (U+0001 …) are dropped from the compiled text but still counted as characters by the counting rules, so a scene holding them breaks the count invariant by those characters. The counting rules are unchanged on purpose (they are shared with the binder and stats).
- A leftover `%TEMP%\kalem-smoke-1792690035395` (00:27, from an earlier run, not this pass) is still on the Windows side; `run-smoke.sh` prunes such folders once they are a day old.

## Manual steps for the human

1. Open `src-tauri/target/compile-fixtures/en.docx` and `id.docx` in Word on Windows: no repair prompt (#20).
2. Dogfood the release exe (#33):
   - Settings › Writing › "Never show marks".
   - Write a scene with only Ctrl+B / Ctrl+I / Ctrl+K / Ctrl+Alt+1–3 and the bubble.
   - Compile the project to all five formats (title bar → Compile).
   - Open the DOCX in Word, the EPUB in an e-book reader and the PDF.
   - Judge the Indonesian hyphenation in the PDF.
3. Paste a paragraph that holds a Shift+Enter line break from Word into a scene, compile to DOCX and open it in Word: no repair prompt (the review's control-character fix; the automated check is `control_characters_make_well_formed_files`).
4. In "Never show marks": cut a whole heading (Home, Shift+End, Ctrl+X) and paste it on a new paragraph: it stays a heading and no empty heading is left behind.
