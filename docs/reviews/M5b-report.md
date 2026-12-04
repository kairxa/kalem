# M5b report: illustrations, import, trash delete, polish

M5b is the second run of M5 (SPEC step 6 plus the import groundwork). It covers four things:
- illustrations in the manuscript (§14 #19), served by the `kalem-asset://` scheme;
- import from Scrivener 3 (`.scriv`, Mac and Windows flavours) and from a Markdown folder;
- trash delete and empty (§4 Rules);
- a polish slice from the M5a design review (💡1, 3, 4, 5).

Three tracks built it in parallel (rust-core, frontend, harness). The integration pass on 2026-10-23 joined them up, ran the gates, the real smoke, the design review and a mutation audit. This file records the DoD status, the exe sizes, what the integration pass changed, and what's left for the human.

## Exe and setup size (DoD #30)

Release builds with cargo-xwin and Kalem's release profile (LTO).

| Build | kalem.exe | NSIS setup |
|---|---|---|
| M5a after its review pass (before) | 44,775,424 B | 13,962,704 B |
| M5b integration pass | 45,904,384 B | 14,344,890 B |
| **M5b after the review fixes (final gate, 2026-10-23)** | **45,913,600 B** | **14,350,702 B** |

That is +1.14 MB on the exe and +0.39 MB on the setup against M5a (the review fixes added 9,216 B / 5,812 B). The `image` crate was already in the graph through docx-rs and Typst, but M5b is the first code that calls its PNG, JPEG, GIF, WebP, BMP and TIFF codecs, so LTO now keeps them. The real smoke reads the size of the dev copy (`test-results/real-smoke/report.json` › `exe.bytes`).

## DoD table (ARCHITECTURE §12, "M5b: definition of done")

| # | Item | Result | Evidence |
|---|---|---|---|
| 1 | Path rules | PASS | `contract/assets.json` (40 `resolve`, 9 `relative`, 13 `names` cases plus the round trip) run in Rust (`core/assets.rs` › `resolve_matches_the_contract`, `relative_matches_the_contract_and_round_trips`, `slugs_match_the_contract`) and in TypeScript (`src/lib/assets.test.ts`); the mock uses `src/lib/assets.ts`. |
| 2 | `asset_add` / `asset_import` | PASS | `core/tests/assets.rs` › `names_and_dedupe`, `kept_byte_for_byte`, `converted_never_upscaled`, `refused_and_nothing_written`, `import_reads_the_file_and_writes_atomically`; review fixes: `keep_or_convert_matches_the_contract` and `refusal_messages_match_the_contract` run `assets.json` › `prepare` / `refusals` on the `e2e/fixtures/images` files, and the mock runs the same tables in `src/dev/mock-assets.test.ts` (the mock now reads alpha, so a flat WebP is JPEG on both sides). |
| 3 | `assets_list`, `ASSETS_CHANGED` | PASS | `list_is_sorted_with_refs_that_follow_the_docs`, `external_changes_send_the_list` (our own writes send nothing); `mock-assets.test.ts`. |
| 4 | `core::assets::serve` | PASS | `serve_answers_inside_the_project_only` (200 + headers, 403 for every `..` spelling, absolute, drive, UNC, backslash, NUL, dot folders, non-image; 404), `symlinks_out_of_the_project_are_refused`, a counting fs proving no read outside the root; `lib.rs` tests the exact CSP `img-src` and the response headers. **Real:** the smoke loads `_assets/lanterns-….png` (naturalWidth 1600) through `http://kalem-asset.localhost/`, and `..%2Fkalem.yaml`, `kalem.yaml` and `C:\Windows\win.ini` all fail. Mutation audit C1, C2. |
| 5 | The widget | PASS | Vitest `images.test.ts`, `ime.test.ts` (the image case); `e2e/app/images.spec.ts` › the widget (column ±1 px, 16:9, ≤ 60 vh; 64×48 at its own size; active-line source above with the plate unmoved; a paragraph with an inline image keeps its source; no `doc_write` from opening) and never mode (one-press arrows, Backspace select → remove line + one blank line, exact bytes, one Ctrl+Z). Mutation audit A. |
| 6 | Missing / outside / undecodable / arrival | PASS | `images.spec.ts` › missing, outside, broken (`assetSrcCalls` empty for the missing file, no request for remote or absolute, the img error with no console error, arrival and removal within 1 s, the cached-scene case). |
| 7 | Caption | PASS | `images.spec.ts` › the caption, in both marks modes (select-all, escaped alt as one undo step, Esc, blur commits, empty → "Add a caption" in `--ink-3`, Enter on the button, focus after the image, no bubble). |
| 8 | Insert image from the menus | PASS | `insertImage.test.ts` (exact bytes: mid, empty paragraph, end, empty doc, CRLF); `formatItems.test.ts` (registry `image`, insert group, after Codex entry, not in the bubble); `images.spec.ts` › Insert image (dialog filter, `asset_import`, `../_assets/` and `../../_assets/` by `BinderNode.path`, the caption input focused, cancel, `invalid` → error toast, `large` → info toast). Mutation audit G. |
| 9 | Paste and drop | PASS | Review fixes: a clipboard with text and a picture of it pastes text (`insertImage.test.ts`, `images.spec.ts` "text copied from Excel or OneNote"); `lib.rs` › `the_main_window_leaves_file_drops_to_the_webview`. `images.spec.ts` › paste and drop (one `asset_add` per image, `pasted-image.png`, drop cursor, drop order, one undo, a text file skipped with one toast, an outside drop never navigates, same file twice → one file, held `asset_add` with typing going on). |
| 10 | IR `Block::Image` + fixture | PASS | `compile_fixture_ir` snapshot (re-made: `asset`, 7 docs, 5 images, `images_skipped {count: 2}` for the missing file and the remote URL); the count invariant test. |
| 11 | Writers | PASS | `compile_writers.rs`: MD copies (`files` = 1 + copies), HTML `data:` figures, DOCX `word/media/` once per image with `<wp:extent cx="731520" cy="487680">` for the 120×80 JPEG, EPUB `OEBPS/images/` + one manifest item per file, PDF widths (the JPEG 57.6 pt, the PNG = the text width) and one `/Subtype /Image` per distinct image; check-m1 `epubcheck`: 0 fatal / 0 errors on `en.epub` and `id.epub` (which carry images). Mutation audit E. |
| 12 | Compile never fails on an image | PASS | `compile.rs` › `a_failed_markdown_images_write_leaves_nothing` (`io`, nothing left). **Real:** the smoke pastes the lanterns PNG and compiles to md (+1 copied image, byte-identical), html (`data:image/png`), docx (`word/media/`), epub (`OEBPS/images/` + an `image/png` manifest item) and pdf (`/Subtype /Image`), with no `images_skipped`. |
| 13 | Trash in Rust and the mock | PASS | `core/tests/trash.rs` (8 tests: doc, folder with descendants, Codex entry; `invalid` / `not_found`; the forced `before_delete` checkpoint brings the files back byte-identical; history off still deletes; a failure part-way keeps store and disk in step; `unused_assets` listed and kept; no EXTERNAL_CHANGE); `src/dev/mock-trash.test.ts` (13). Mutation audit B. |
| 14 | Trash UI | PASS | `e2e/app/trash.spec.ts` (20 tests, none parked): row ⋯ menu (Restore / Delete permanently, keyboard, danger ink, **stays inside the window**), Empty trash only when non-empty, the confirm sheet (alertdialog, title, ≤ 8 + "and n more", "with n scenes", entry kind, the History note or "can't be undone", focus on Cancel, trap, Esc, focus return), OK (flush, one call, toast + unused images), an open buffer deleted from outside (empty desk, no `doc_write` / `recovery_save`), a failure (toast, tree refreshed). Vitest `trash.svelte.test.ts`, `ConfirmSheet.test.ts`. **Real:** Empty trash through the UI removes the file and the `before_delete` checkpoint holds it (`smoke-trash-confirm.png`). |
| 15 | History lists it | PASS | `trash.spec.ts` › recoverable from History (en and id): "Before deleting from the trash" listed, restoring brings the scene back. |
| 16 | Scrivener fixtures | PASS | `core/tests/import.rs` › `both_scrivener_flavours_match_the_outline_and_each_other` (Mac: LF, Cocoa RTF + NeXTGraphic; Windows: CRLF, ansicpg1252 + `\pict`, BOM synopsis) against `contract/import.json`, one `import_scrivener` insta snapshot (ids redacted). |
| 17 | RTF → Markdown | PASS | `core/import/rtf.rs` › `the_case_table` (48 exact cases; review fix: a trailing typed backslash stays, a trailing hard break goes), two proptests, hostile input (unbalanced braces, `\bin`, 100,000-deep nesting). Mutation audit D. |
| 18 | Scrivener mapping | PASS | `scrivener_details`, `a_scrivener_2_project_is_refused`, the outline (Draft → manuscript, other roots and Research `compile:false`, research binaries, trash, labels/statuses by title, keywords, notes at the end, unsupported features one issue each). |
| 19 | Markdown folder | PASS | `the_markdown_folder_matches_the_outline`, `markdown_odds_and_ends` (natural sort, prefixes stripped, frontmatter mapped, `![](…)` / `![[…|cap]]` → assets, wiki links kept + issue, hidden files silent, Windows-1252 decoded, > 10 MB skipped, CRLF → LF); the `import_markdown` snapshot. |
| 20 | Safety and progress | PASS | `dest_and_source_rules` (source bytes + mtime untouched), `a_failed_build_removes_what_it_made` (the old project stays open), `progress_comes_in_order`, `hostile_scrivener_inputs` (non-XML scrivx, missing RTF, odd titles, duplicate UUIDs, a 60 MB RTF, `\ansicpg9999`). |
| 21 | The report | PASS | `the_report_is_saved_in_both_languages` and the parity test in `report.rs`. **New in this pass:** `import.json` lists every issue exactly; Rust asserts them; the mock returns them and writes Rust's `report::render` text, which `mock-import.test.ts` compares with Rust's insta snapshots (a one-word change fails it). |
| 22 | Import sheet | PASS | `e2e/app/import.spec.ts` (13): opens from Welcome, radios, Choose… → source + prefilled title, Run disabled until both, `import_project(kind, source, parent/folderName(title), lang)`, progress with a foreign job ignored and the sheet locked, the counts "7 scenes · 5 folders · 1 image · 1 in the trash", issues grouped by kind **with their items and details** (new), Done focuses the desk, error alert, cancelled dialogs, Indonesian, axe. Vitest `import.svelte.test.ts`, `ImportSheet.test.ts`. **Real:** both Scrivener flavours and the Markdown folder through raw IPC: outline = `import.json`, report counts and kinds, `.kalem/import-report.md` written, every source file's sha256 + size + mtime unchanged. Mutation audit F. |
| 23 | "not installed" for PDF only | PASS | `compile.spec.ts` › "not installed" (M5b #23). |
| 24 | The hint under the selection | PASS | `format.spec.ts` › the hint and the bubble (M5b #24, #25). |
| 25 | Opaque bubble, 2 px ring | PASS | Same describe; `format-bubble*.png` re-baselined. |
| 26 | Compile sheet fits 1440×900 | PASS | `compile.spec.ts` › the sheet fits 1440 × 900 (en, id), PDF and DOCX. |
| 27 | i18n | PASS | check-m1 `i18n lint` (key parity, no hard-coded text); Indonesian runs in `images.spec.ts`, `trash.spec.ts`, `import.spec.ts`, `compile.spec.ts`; Rust report parity. New key in this pass: `confirm.noteHistory1` (en + id). |
| 28 | axe | PASS | The axe describes of `images.spec.ts` (loaded, missing, selected, caption editing), `trash.spec.ts` (confirm sheet for delete and empty, the open row menu) and `import.spec.ts` (every state), dark and light. |
| 29 | Screenshot baselines | PASS | 12 new baselines and the re-baselines listed below; the strip `confirm-sheet.png`; review shots 72–83. |
| 30 | Gates and the real smoke | PASS | After the review fixes (2026-10-23): the full `scripts/check-m1.sh` → `RESULT: PASS` (16 steps: cargo test 501, Vitest 1,489, Playwright chromium + review 826 passed / 1 skipped (the `guard.spec.ts` ✘ is its expected-failure meta test), perf 13 passed, epubcheck 0/0 on the image EPUBs, build-win, exe + setup, xbuild-spike, no openssl). `KALEM_CHECKPOINT_IDLE_SECS=3 scripts/run-win.sh release --cdp && e2e/real/run-smoke.sh` → `RESULT: PASS (50/50 steps)`, including the five M5b steps (`smoke-image.png`; scheme refusals, now with decodable PNG copies outside the project and in `.kalem/`; compile ×5 with the image; import ×3; `smoke-trash-confirm.png`). WebView2 keystroke latency: p50 9.9 ms, p95 12.4 ms over 200 keys on the 60 KB scene. The app closed itself in the smoke's last step; `scripts/run-win.sh --stop` confirmed. Exe sizes above. |
| 31 | Design review | PASS | `docs/reviews/M5b-design-review.md`: no ⚠️ fatal items; three ⚡ important items found and fixed (the trash menu off the window, image paragraphs indented in book style, the mock report's "…" issues); two 💡 fixed, three listed with reasons. |
| 32 | Dogfooding | MANUAL-PENDING | For the human: |

The dogfooding checks for #32:
- paste and drop a few real photos into a scene;
- caption one and undo it;
- compile to all five formats and look at the images in Word, an EPUB reader and the PDF;
- import a real Scrivener 3 project (Mac or Windows) and an Obsidian vault, and read `.kalem/import-report.md`;
- empty the trash, then restore from History.

## What the integration pass changed

| Change | Why | Test |
|---|---|---|
| `RowMenu.svelte` opens upwards when it would leave the window or its scroll area and there's more room above | Harness open problem: the last trash row's "Delete permanently" ended at y≈920 at 900 px | `trash.spec.ts` "the open row menu stays inside the window" moved from `test.fixme` to a running test; it fails with the flip disabled. The baseline `binder-trash-menu.png` is back at 1440×900. |
| `paragraphs.ts`: a paragraph that is only an image counts as a block (`data-gap="block"`, no indent after it in book style) | Frontend request; design review ⚡2 | `paragraphs.test.ts` "an image on its own line is a block"; the six `editor-image*` baselines |
| `contract/import.json` gains `report.issues` (the fixtures' exact issues); Rust asserts them; the mock returns them instead of `item: '…'`; the mock's `import-report.md` is now Rust's `report::render` text | Mock vs Rust divergence; design review ⚡3 | `core/tests/import.rs` (`check_outline`), `mock-import.test.ts` (exact issues + text vs the insta snapshots), `import.spec.ts` (rows show item and detail) |
| The caption input's selection uses the editor's wash instead of CodeMirror's forced `Highlight` | Design review 💡1 | `editor-image-caption.png` |
| `confirm.noteHistory1` ("…get it back…") for one scene or entry | Design review 💡2 | `trash.svelte.test.ts` (one, several, a folder), `trash.spec.ts` (en, id) |
| `kalem-verify` skill: the mock's report and issues, smoke step count (50), `run-smoke.sh --launch` for M3 #2, a filtered Playwright run empties `test-results/` | Commands and artifacts changed | — |
| `contract.md` § Import › Report: where the fixtures' exact issues live | Contract | — |

The track reports' other open items were already closed by the time the integration pass started:
- the clippy errors (fixed by rust-core);
- the 50 MB mock test timeout (now 60 s);
- the `format.spec.ts` item lists and the hint-scroll test (fixed by the harness).

## Review fixes (after the M5b code review)

Every CONFIRMED finding of the review was fixed at the root, each with a regression test. Nothing was rejected.

| Finding | Fix | Regression test |
|---|---|---|
| correctness-trash-symlink-follow (high) | `ProjectFs` gains `is_link` (an lstat; `is_symlink` covers Windows junctions) and `remove_link`; `remove_tree` removes a link itself and never recurses into it. | `core/tests/trash.rs` › `a_link_out_of_the_project_is_removed_never_followed` (Unix; a folder link, a file link and a nested link to a "Dropbox" folder outside the project, history on and off; the target is untouched). It fails with the guard disabled (checked). |
| correctness-trash-delete-uncheckpointed-files (medium) | After the `before_delete` checkpoint, `trash_remove` reads the checkpoint's tree; a file under `trash/` that isn't in it (over 20 MB, a sync conflict copy, ignored by `.gitignore`) is **moved** to `.kalem/kept/<local time>/<path below trash/>` instead of deleted. `TrashDeleted.kept` lists them (ts-rs, contract, mock `unheldFiles`), and the toast says so (`trash.kept` / `trash.kept1`, en + id). History off: everything goes, as the sheet says. | `files_history_cannot_hold_are_moved_to_kept_not_deleted` (a 21 MB sparse PDF, a Syncthing copy, a `.gitignore`d `.psd`; the plain file comes back from the checkpoint), `with_history_off_nothing_is_kept`; `mock-trash.test.ts`; `trash.spec.ts` "files History cannot hold …". |
| correctness-paste-image-over-text, ux-1 | `pastedImages(clipboardData)`: the paste is an image only when the clipboard has no text (plain or HTML), unless its HTML is only `<img>` (a browser's Copy image). | `insertImage.test.ts` (Excel/LibreOffice/HTML-only text, whitespace, Copy image); `images.spec.ts` "text copied from Excel or OneNote …" (text pasted, no `asset_add`, no asset). |
| ux-2 | The image selection clears on any transaction with a selection (equal ones too), a `select.pointer`, a `mousedown` in the text (CodeMirror sends nothing for a click on the caret's own place) and a `focusout` leaving the editor. | `images.test.ts` "a click back on the caret's own place …"; `images.spec.ts` "a click back on the caret's own place lets go of the image" (Backspace deletes one letter on disk). |
| correctness-caption-blur-rewrites-alt | `writeCaption` writes nothing when the input equals `captionText(alt)`; escapes and spaces stay. | `images.test.ts` "opening the caption and leaving it unchanged writes nothing" (`\*`, `\_`, `\#`, spaces, brackets; blur and Enter). |
| ux-3 | `ConfirmSheet` restores focus only after the request settled: the opener if it is still there, else `onreturn`, which is now the editor when a scene is open, else the first trash row's ⋯, else the trash list (`tabindex="-1"`). | `trash.spec.ts` "after OK the focus never falls to the page". |
| ux-4 | Esc, × and the scrim on the import report act like Done (the first scene opens with the keys). | `import.spec.ts` "closing the report with Escape / the close button / the scrim is like Done". |
| ux-5 | Refusal messages are contract tables: `assets.json` › `refusals` (Rust `core::assets::Refusal`, TS `REFUSALS` / `refusalCode`, the mock) and `import.json` › `refusals` (Rust `core::import::REFUSALS`, TS `src/lib/importRefusals.ts`, the mock). The toast shows `image.reason.<code>`; the import error shows `import.why.<code>` (en + id). | Rust `refusal_messages_match_the_contract` (assets and import), `assets.test.ts`, `mock-assets.test.ts` (each refused fixture gets Rust's message), `insertImage.test.ts` (Indonesian toast has no English), `import.svelte.test.ts` (every refusal in en and id). |
| correctness-import-pua-placeholder | The placeholder is `U+E000 kalem-asset:<file> U+E001`, and only a well-formed `<slug>-<hash12>.<png|jpg|gif>` inside it is replaced; any other text with U+E000/U+E001 stays as written. | `import::tests::private_use_characters_in_the_text_stay_text`; `core/tests/import.rs` › `private_use_glyphs_in_a_note_stay_and_its_image_still_comes_across`. |
| correctness-rtf-trailing-backslash | `render_para` drops hard breaks (and blank runs) at either end of the run list before rendering, instead of popping every trailing `\`. | 5 new cases in `rtf.rs` › `the_case_table` (now 48), including `C:\\` with and without a trailing `\line`. |
| tests-1 | The real smoke's scheme step writes decodable PNG copies next to the project and in `.kalem/`, and checks that `..%2F`, `%2E%2E%2F`, `..%5C`, `_assets%2F..%2F..%2F`, `.kalem%2F…` and the absolute path all fail to load (the copies are removed after). | `e2e/real/smoke.mjs` "M5b #4". |
| tests-2 | New fixture `tall-400x2000.png`. **The test found a real bug:** the img kept its `width` attribute, so a tall scan was a 400 × 540 box letterboxed by `object-fit` (ring included). `.cm-image-img` now has `width: auto`, so both max constraints keep the ratio. | `images.spec.ts` "a tall 400 × 2000 scan is capped at 60% of the window …" (height = 60vh ±1, aspect ±1 px). |
| tests-3 | `ir::fit_pt` gets a table test: portrait (the 60 % cap), small (150 dpi), wide, a small portrait, square, 0 × 0, and invariants (never wider than the text, never upscaled, aspect kept). | `export::ir::tests::fit_pt_size_rule`. |
| tests-4 | `assets.json` › `prepare` lists every fixture with the ext written, `converted` and size; Rust and the mock both run it. The mock now reads alpha (PNG type 4/6 / `tRNS`, WebP VP8X flag / VP8L bit, TIFF ExtraSamples), so a flat WebP or TIFF becomes JPEG, as in Rust (`tiny-1x1.webp` → `jpg`). | `keep_or_convert_matches_the_contract` (Rust), `mock-assets.test.ts` (the table and an alpha WebP / TIFF pair). |
| tests-5 | `import.spec.ts` walks the report in DOM order: every row sits under its kind's heading, each heading once, rows per kind equal `import.json`. | `import.spec.ts` "the report: …". |
| tests-6 | `lib.rs` asserts the main window's `dragDropEnabled: false` (raw JSON and the parsed `WindowConfig`). | `the_main_window_leaves_file_drops_to_the_webview`. |

Contract, docs and skill: `contract.md` (§ Assets refusal messages and the `prepare` table, § Trash links and `kept`, § Import refusals, `TrashDeleted.kept`); `ARCHITECTURE.md` §12 M5b gets a "M5b review fixes" paragraph; the `kalem-verify` skill lists the new fixture, mock control and spec cases, and the smoke's new refusal list.

## Mutation audit (DoD exit tests)

Each mutation is a one-line change to feature code, followed by a run of the named tests, after which the line was restored.

| # | Mutation | Tests that failed |
|---|---|---|
| A | `images.ts` `removeImage`: delete up to the next line instead of past the blank line | Vitest `images.test.ts` (3: Backspace, Delete, doc edges); `images.spec.ts` › never mode Backspace |
| B | `project/trash.rs`: the `before_delete` checkpoint not forced (`true` → `false`) | `core::tests::trash::an_empty_trash_makes_no_checkpoint` (its "nothing pending still checkpoints" half) |
| C1 | `assets.rs` `serve`: no `.` / `..` / dot-folder segment check | `serve_answers_inside_the_project_only` |
| C2 | `assets.rs` `serve`: no `starts_with(root)` check after canonicalising | `symlinks_out_of_the_project_are_refused` |
| D | `import/rtf.rs`: `\line` emits nothing | `rtf::tests::the_case_table` |
| E | `export/ir.rs` `fit_pt`: no 150 dpi cap (upscales the JPEG) | `docx_manuscript_format`, `pdf_pages_fonts_and_input_are_stable` (each has an explicit `731520` EMU / `57.6` pt assertion after its snapshot, so a careless re-snapshot can't hide it) |
| F | `import.svelte.ts`: every job's progress accepted | Vitest `import.svelte.test.ts` "our job only"; `import.spec.ts` "progress follows its own job only" |
| G | `insertImage.ts`: path relative to the project root, not the scene | Vitest `insertImage.test.ts` (5 cases); `images.spec.ts` (7: Insert image, Format menu, depth 2, CRLF, exact bytes, paste, drop) |
| H | `RowMenu.svelte`: never flip | `trash.spec.ts` "stays inside the window" |

Every mutation was caught, so no test needed strengthening for it. Two tests were strengthened anyway:
- `mock-import.test.ts` asserted `item === '…'`; it now asserts the exact issues and the report text;
- `import.spec.ts` now reads each issue row's text.

## Re-baselined screenshots

There are 12 new baselines:
- `editor-image`, `editor-image-active`, `editor-image-never`, `editor-image-missing`, `editor-image-caption`, `editor-image-light`;
- `import-sheet`, `import-progress`, `import-report`;
- `confirm-empty-trash`, `confirm-empty-trash-light`;
- `binder-trash-menu`.

46 existing baselines changed, each on purpose:
- **The Trash header's "Empty trash" button** (Contents shots): `binder-open`, `binder-light`, `binder-status`, `binder-excluded`, `codex-contents`, `codex-create`, `codex-entry`, `codex-entry-light`, `collections`, `collection-editor`, `corkboard`, `corkboard-light`, `outliner`, `history`, `history-side`, `history-light`, `history-project`, `conflict`, `conflict-merge`, `snapshot-sheet`, `empty-desk`, `stats`, `template-picker`, `names`, `names-id`, `margin-notes`, `margin-notes-hot`, `margin-notes-details`, `margin-notes-light`, `mention-card`, `mention-hover`, `settings`.
- **Settings › Writing gained the smart-dashes row** (commit 74492cd, re-shot with M5b): `settings-writing`, `settings-writing-light`, `settings-writing-marks`, `settings-writing-marks-light`, and `settings-about` (a subpixel shift; re-shot in the integration pass).
- **Welcome's Import… button:** `welcome`.
- **Insert image in the menus:** `editor-menu`, `format-menu`.
- **Polish #24/#25** (the hint under the selection, the opaque bubble with its 2 px ring): `format-bubble`, `format-bubble-hint`, `link-popover`.
- **Polish #23/#26** (PDF-only "not installed", the tighter sheet): `compile-sheet`, `compile-sheet-light`, `compile-progress`.

The strip interval of `format-bubble.png` went from 20 ms to 90 ms: the bubble's 140 ms animation was still running at the last frame. The 150 ms limit assertion is unchanged.

## Deviations (accepted)

From the tracks:
- **Unusable images** (missing, outside, remote, undecodable) are left out in every format, Markdown included, so `images_skipped` is the same whatever the format.
- **Project title:** the imported project's title is `dest`'s folder name; the frontend makes that from the title field.
- **Missing `content.rtf`:** it is `unreadable` only when the item's data folder exists. Scrivener writes no file for an empty text.
- **Images in a scene's RTF** are named after the doc title, so both flavours give identical files.
- **Scrivener inline-note syntax** is reverse-engineered. The sources are at the top of `scrivener.rs`.
- **Headings imported from RTF** drop their bold.
- **Import build path:** it writes the Kalem format directly (`Project::create_with`), not one `node_create` per item, which would rescan once per item.
- **Active-line arrows:** ArrowUp/Down land on the image line, because CodeMirror's vertical motion skips block widgets.
- **The caret-line source** is small dim monospace with no indent, so it stays one line.
- **Done in the import report** opens the new project's first scene and focuses it.
- **`import-error`** holds the translated sentence. The backend's message, such as the Scrivener 2 hint, is a dim line under it.
- **With history off,** the toast reads "Deleted permanently." (`trash.deletedNoHistory`).
- **Paste or drop while the writer types:** the image goes in, but the caret stays with the typing and no caption input opens.
- **An insert whose scene was switched away** before `asset_add` returned is dropped. The file stays in `_assets/`.
- **Insert-image specs** use seed `mockup`, because the lanterns bytes would dedupe to `lanterns-…`.
- **Depth rule:** a scene directly in the manuscript gets `../_assets/`, and one inside a top-level folder gets `../../_assets/`.

From the integration pass:
- **Image-only paragraphs** are blocks in book style (above).
- **Closing the app:** the smoke's app was closed with `scripts/run-win.sh --stop` rather than `taskkill /IM kalem.exe`, which would also kill an installed Kalem (the kalem-verify skill's rule).

No new dependencies.

## Known issues / for later

- **Links in the trash on Windows:** the link test (`a_link_out_of_the_project_is_removed_never_followed`) runs on Unix only (making a junction needs Windows). `is_link` uses `FileType::is_symlink`, which Rust's std sets for junctions too, and `remove_link` falls back to `remove_dir` for a directory link; no real-exe step exercises a junction yet.
- **`.kalem/kept/`** is never cleaned up by kalem: the writer deletes it by hand. The confirm sheet doesn't list those files beforehand (the toast names how many afterwards).
- **The import error detail** for kinds other than `invalid` (a path, an OS error such as "Access is denied") stays as the backend wrote it: it isn't prose to translate.

- **`unsupported` import issues** name the project as `item` and the feature as `detail`. The report would read better with the feature as the row (design review 💡4; contract item rule).
- **CDP IME test:** still `test.skip`, as in M5a (headless Chromium doesn't mark keydowns as composing).
- **Deferred by the DoD:**
  - image roles and the sidecar;
  - images inside a paragraph;
  - "Fix image paths";
  - deleting unused images;
  - Scrivener 2;
  - the Compile sheet's custom selects.
