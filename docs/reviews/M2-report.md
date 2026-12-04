# M2 report: corkboard, outliner, Inspector, collections

Final state after the review fixes. Every [auto] item below ran in the final gates on 2026-10-22:

- `scripts/check-m1.sh` (full): **RESULT: PASS**, 13/13 steps.
  - cargo test: 203 passed.
  - Vitest: 337 passed.
  - Playwright chromium + review: 220 passed. The `guard.spec` ✘ lines are its expected failures.
  - perf: 3 passed (corkboard: 200 cards visible 125 ms after Ctrl+2; keydown→frame p95 6.4 ms in Write, 5.5 ms in focus mode).
  - build-win, the exe + setup check and xbuild-spike all passed.
- `scripts/run-win.sh release --cdp && e2e/real/run-smoke.sh` against the final exe: **RESULT: PASS (24/24 steps)**. The smoke's last step closes the app, and `scripts/run-win.sh --stop` ran afterwards.

## DoD table (ARCHITECTURE §12 M2)

| # | Item | Result | Evidence |
|---|---|---|---|
| 1 | Fields model: file order, then reserved; lenient types and keys | PASS | `core/tests/fields.rs` `contract_fields_and_plotlines`, `fields_are_read_leniently`; Vitest `mock-backend.test.ts` "lists the fields…". The shared table `collections.json` now holds the lenient cases (`Bad`, `1a`, a blank name, options on a date, a non-mapping entry), so Rust and the mock check the same ones. New-project golden: `a_new_project_lists_the_reserved_fields_and_its_kalem_yaml_is_unchanged` |
| 2 | `fields_set` rewrites only `fields:`; rejects bad lists; no `PROJECT_RELOADED` | PASS | `fields_set_rewrites_only_the_fields_block`, `fields_set_rejects_bad_lists_and_writes_nothing`, new `fields_set_keeps_what_it_does_not_change`; mock parity in `mock-backend.test.ts` § Fields |
| 3 | `BinderNode` synopsis/keywords/meta/doc_type; no `doc_read` on boards; external edits emit `tree_changed` | PASS | `contract_doc_types`, `tests/watch.rs`; `corkboard.spec.ts` (no `doc_read`) |
| 4 | One-line metadata writes | PASS (auto + real) | `tests/docs.rs` line diffs; Playwright reads the mock disk (`inspector.spec.ts`, `outliner.spec.ts`, `corkboard.spec.ts`); real smoke: "a synopsis typed on a card changes only the synopsis: line of that .md" |
| 5 | Inspector in the margin, every control type, colophon, hidden in focus | PASS | `inspector.spec.ts` (21 tests), `components/inspector/Inspector.test.ts` |
| 6 | Edits patch the tree in place (no `binder_tree`); external edits spare the field being typed in | PASS | Inspector, the card F2 and card menu status edits, and every outliner `editCell` now assert there is no `binder_tree` call. `inspector.spec.ts` "an external frontmatter edit refreshes every field except…" |
| 7 | Corkboard scope, header, bands, grid, card | PASS | `corkboard.spec.ts` "corkboard of the sample"; Vitest `stores/board.test.ts`; the scope while a scene is still loading: `collections.svelte.test.ts` "Ctrl+2 right after a click…" |
| 8 | **Exit test:** a corkboard reorder = the binder reorder | PASS (auto + real) | `corkboard.spec.ts` exit tests (same-band drag = Alt+↑, cross-band drag = binder drag, Esc / drop outside). Real smoke: "a corkboard drag = the binder reorder", `order: [hn3jg1kq, g0reswhc] -> order: [g0reswhc, hn3jg1kq]`, then Alt+↓ restores and Alt+↑ reproduces the bytes |
| 9 | Corkboard keyboard and editing | PASS | `corkboard.spec.ts` (roving grid, Enter/Ctrl+2, Alt+arrows, Shift+F10, F2, New scene; new: the app shortcuts work while a synopsis is edited) |
| 10 | FLIP settle ≤ 280 ms, one direction, no blank frame; none under reduced motion | PASS | `visual.spec.ts` › motion › card settle now measures the moved card's x on every frame (only ever grows, ≥ 4 in-between places), reads every settle animation's duration (≤ 280), and checks each frame's contrast (no blank frame). Checked by mutation: a 340 ms settle fails the test. Strip: `test-results/app-visual-motion-card-set-76d82-a-keyboard-move-frame-strip-chromium/card-settle.png`. Reduced motion: `visual.spec.ts` › reduced motion |
| 11 | Outliner grid, columns, column menu, persistence | PASS | `outliner.spec.ts` "the grid" |
| 12 | View-only sort | PASS | `outliner.spec.ts` sort cycle (no `node_move`, `_folder.yaml` unchanged); Vitest `outliner.test.ts`. The unit test now uses counts where words and chars give different orders |
| 13 | Outliner inline editing, New field… | PASS | `outliner.spec.ts` "inline editing" and the new "editing ends cleanly" tests |
| 14 | View switching, tabs, per-scope view, 0.35 s crossfade | PASS | `views.spec.ts`. The `view-switch` strip now samples the corkboard's own opacity on every frame (it rises through ≥ 2 in-between values to 1 while the Write view only fades out), checks for blank frames, and checks that the last frame equals a settled screenshot. Checked by mutation: a board that pops in at full opacity fails the test |
| 15 | `collections.yaml`: created on first save, lenient read, one line per collection, `COLLECTIONS_CHANGED` | PASS | `core/tests/collections.rs`: `saving_writes_one_line_per_collection` (now line-level), `saving_keeps_what_kalem_does_not_understand`, `a_flow_style_file_is_rewritten_whole_and_keeps_skipped_entries`, `an_unreadable_file_…`, `external_edits_…`; mock parity in Vitest |
| 16 | **Exit test:** the smart-collection fixture returns the expected ids | PASS | Rust `contract_preview_cases` / `contract_eval_cases` and Vitest `mock-backend.test.ts` run every case. New cases: trimmed filter and stored values, case-sensitive regex with title/body scope, Rust's inline `(?i)`, and lookahead and backreferences (both `invalid`) |
| 17 | Collections UI | PASS (auto + real) | `collections.spec.ts` (16 tests). Real smoke: the smart collection "status: draft" writes one `collections.yaml` line and its board lists 3 cards |
| 18 | Freshness | PASS | `collections.svelte.test.ts`: metadata edit, tree change, `COLLECTIONS_CHANGED`, a body save (`written` → `setCounts`, new), and trash/restore; `collections.spec.ts` freshness test |
| 19 | i18n: en + id, names, 1.840 grouping | PASS | i18n lint; `views.spec.ts` "M2 names switch to Indonesian live"; Indonesian tests in `corkboard.spec.ts` and `outliner.spec.ts` |
| 20 | axe; Tab reaches every control; accessible names | PASS | `visual.spec.ts` axe cases; `inspector.spec.ts` and `collections.spec.ts` Tab walks |
| 21 | `script` glyph for `vn`; richer sample | PASS | `corkboard.spec.ts` (VN badge); binder baselines |
| 22 | Screenshot baselines, review shots, perf | PASS | Baselines are unchanged by this pass. `perf`: 200 cards in 125 ms (< 500 ms) |
| 23 | Gates: full check and real smoke | PASS | See the top of this report |
| 24 | Design review; drag and smoothness by hand in the exe and WebKitGTK; dogfooding | MANUAL-PENDING | `docs/reviews/M2-design-review.md` found no ⚠️ fatal items, and its ⚡ items are fixed. The title bar changed in this pass (see ux-2): checked by eye at 720, 1100/1101 and 1280 px, and in the real exe's `smoke-corkboard.png` |

M1b baselines that were re-baselined earlier in M2 on purpose (none changed in this pass):

| Baseline | Why it changed |
|---|---|
| `editor`, `editor-live` and `editor-light` | The Write view's right margin now holds the Inspector, and the title bar has the view tabs |
| `settings` | The Write view behind the sheet shows the Inspector, and the title bar has the tabs |
| `binder-open`, `binder-status` and `binder-light` | The richer sample. "Kai Returns" is `vn` and uses the `script` glyph. Contents gains the Collections section, and the title bar has the tabs |

## What was fixed in this pass (all CONFIRMED findings)

**Data safety (Rust + mock)**

- **collections-save-drops-entries.** `collection_save` and `collection_delete` now edit only the changed entry's lines: replace the entry with one line, append one line, or remove the entry's lines.
  - Comments, blank lines, block-style entries and entries Kalem can't read (no id, an unknown `kind`, not a mapping) are kept exactly as written.
  - Unknown `query` members, unknown `scope` values and an unknown `color` are kept while the user hasn't changed that part.
  - A file that isn't a plain block list falls back to a whole rewrite. Skipped entries are still kept in that case, with their keys sorted.
  - A new id never takes an id that a skipped entry already uses.
  - The mock keeps the same data (it re-renders the file, without comments).
  - Tests: `saving_keeps_what_kalem_does_not_understand`, `a_flow_style_file_…`, Vitest "keeps entries, query members…".
- **fields-set-drops-defs.** `fields_set` merges with what was read:
  - an entry whose definition reads the same is kept verbatim (an unknown `type`, `options` on a non-choice field);
  - a bad-key entry (`Mood`) stays in place;
  - a comment line inside the block stays above the entry it precedes.
  - Tests: `fields_set_keeps_what_it_does_not_change`, Vitest "a new field keeps unknown types and bad keys in place".
- **synopsis-newlines / ux-5.** One rule everywhere: a synopsis is one paragraph.
  - In the Inspector, plain Enter saves too, and pasted line breaks become spaces.
  - The card and cell editors start from the one-line text, and they commit only when the user typed something.
  - An `<input>` never sees a raw newline (`inputText` → `oneLine`).
  - Test: `inspector.spec.ts` "a stored multi-line synopsis is never rewritten by opening and closing an editor" covers the Inspector, the card F2, a card click-away, and the outliner Enter/Enter and click-away paths.
- **number-thousands-separator.** `12,000`, `1,500` and `1.840` are refused inline (the message now says "without thousands separators"). `2,5`, `0.125` and `1234,5` still parse. Tests: Vitest `fields.test.ts`, Playwright "a number with a thousands separator is refused inline".
- **stale-list-commits.** `binder.setMeta` now runs one call per doc at a time and accepts a function patch, which it computes from the node when its turn comes. Keywords and plotline toggles send such functions, so quick edits build on each other. Tests: Vitest "setMeta runs one edit per doc at a time…" and Playwright "quick keyword and plotline edits on a slow disk…" (`mock.latency(200)`).
- **inspector-failed-save-looks-saved.**
  - A failed save keeps the draft dirty (Inspector synopsis and every field), so the next blur retries.
  - `busy` is retried 5×, 1 s apart, before it is reported.
  - On window close, `flushDrafts()` blurs the focused control and awaits every queued metadata write before the buffers are flushed and the window is destroyed.
  - Tests: Playwright "a failed save keeps the draft…", Vitest "setMeta retries busy quietly…" and "flushDrafts (window close)…".
- **smart-filter-comma-split.** A filter row and the keywords keep their stored values whole until their text is edited. Test: "saving from the editor keeps a filter value that holds a comma whole".

**UX**

- **ux-1.** The outliner cell editor ends when focus leaves it: it commits, and focus stays where it went. A click on another cell ends the edit first. Words (and a meta column with no definition) never mount an editor. Test: "a click outside the editor commits and ends the edit…".
- **ux-2.** In the title bar, the project and scene titles ellipsize and the save state never shrinks.
  - The title bar can't grow past the window (it is a grid item with `min-width: 0`).
  - Below 1100 px, the tabs join the row without their key hints. Below 820 px, the project title hides (it is on the spine).
  - Tests: `views.spec.ts` "the title bar at real window sizes" covers 1280×820 in en and id, and 720/760/1000 px.
- **ux-3.** The outliner's sticky header sits at the scroll edge (`top: -padding`), and `scroll-padding-top` keeps the active row below it. Test: seed `board`, 40↓ 15↑.
- **ux-4.** The card and cell editors stop only non-app keys (`isAppShortcut`), so Ctrl+1/2/3, Ctrl+., Ctrl+\, Ctrl+, and Ctrl+S work while editing. A board unmounted mid-edit saves what was typed. Tests in `corkboard.spec.ts` and `outliner.spec.ts`.
- **ux-6.** The view tabs, Focus, Close project and Settings are inert while the smart editor is open, and `showView` / `setFocus` refuse to act. Test: "the smart editor is modal…".
- **ux-7.** Deleting a collection asks first: the menu item turns into "Delete “Name” for good?" and a second activation deletes it. Test: the row-menu test in `collections.spec.ts`.
- **ux-8.** A failed `collection_eval` clears the board's ids and shows a quiet error line under the title: the plain bad-regex sentence for `invalid`, otherwise a generic line. Test: "a stored search that no longer runs…".
- **ux-9.** A committed field keeps the typed value until the saved value arrives, so it never flickers back. Test: "a committed field shows the new value at once…".

**Tests**

- view-switch and card-settle strips are no longer vacuous (see items 10 and 14).
- `written` freshness has a Vitest case.
- Lenient-field parity now lives in the shared table, and the mock maps a blank name to `null`.
- The smart fixture gained the trim, case, scope and engine-difference cases. The mock has a `rustRegex` shim, so `(?i)` works and lookaround and backreferences are `invalid`, as in Rust.
- The debounce test types character by character and expects exactly one preview. Checked by mutation: `PREVIEW_MS = 0` fails it.
- The unit-sort Vitest uses counts whose word and char orders differ.
- The DoD 6 `binder_tree` checks cover card and outliner edits.
- `cardTitles` reads after scope changes now poll.

**Found and fixed while verifying**

- The real smoke failed once: Ctrl+2 pressed right after a click in Contents showed the manuscript, because the scene was still loading.
- `editorSession.openingId` now marks a scene that is being opened, and the board scope counts it as open.
- Test: Vitest "Ctrl+2 right after a click in Contents shows the part of the scene still loading".

## Deviations

- **The collections writer is now line-based.** It is no longer a whole-file re-serialise. A hand-written block-style entry stays as written until that collection is saved, and then it becomes one line. contract.md § Collections is updated.
- **The mock still re-renders `collections.yaml` and `kalem.yaml` whole.** It keeps the same entries, members and colours as Rust but not comments, so its bytes differ from Rust's in those cases. This is documented in contract.md and the kalem-verify skill.
- **DoD 5 wording updated (ARCHITECTURE §12):** the synopsis also saves on plain Enter, and it is one paragraph everywhere.
- **No new dependencies.**

## Known issues and limits

- **The mock regex is still JS underneath.** `rustRegex` covers the common divergences (inline flags, `(?P<`, lookaround, backreferences), but exotic syntax may still differ from Rust's `regex`.
- **An unknown `scope` value is kept on disk but still widens matching.** A scope with only unknown values reads as "all scopes", as before. It is only no longer lost on save.
- **Duplicate keys inside `fields:` are still skipped** by the reader and dropped on the next `fields_set` (a YAML error in strict parsers anyway).
- **Renaming a field that has an unknown `type` writes the type that was sent** (text), because the user changed that definition.
- **The design review's 💡 polish items stay open for M3** (`M2-design-review.md`): crossfade double exposure, band label repetition, collection title repetition, card menu placement, date display format, and the spine Collections active state.

## Manual steps for the human

1. **Windows exe.** Install or run `scripts/run-win.sh release`.
   - Drag cards within and across bands with the mouse.
   - Type a synopsis in the Inspector, then Alt+F4 at once. Check that the `.md` has it.
   - Narrow the window to its minimum and check the title bar (save state, tabs, buttons).
2. **WebKitGTK** (`scripts/dev-wslg.sh`). Drag cards and judge the smoothness of the board and the view crossfade by eye. No automation is available there.
3. **Collections.yaml by hand.** Add a comment and an entry with `kind: something-new`, then rename another collection in the app. Both must survive.
4. **Dogfood:** write with the corkboard and outliner on a real project for a session.
