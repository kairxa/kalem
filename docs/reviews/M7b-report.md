# M7b report: the Snowflake path (the Plan view), families in the name generator, Lore in the Codex

M7b is the second run of M7 (SPEC step 8). Three tracks built it in parallel (Rust + contract, frontend, harness); the integration pass on 2026-10-24 joined them, fixed what the joins, the never-run specs, the design review and the real smoke showed, ran the gates and the real smoke, and audited the new tests by mutation. A **review-fix pass** (2026-10-24/25) then fixed the 15 confirmed findings of the code review at their root (§ Review-fix pass) and ran the full gate and the real smoke again. This file records the DoD status, the exe sizes, the re-baselines, the mutation audit, the deviations and what is left for the human.

## Exe and setup size (DoD #29)

| Build | kalem.exe | NSIS setup |
|---|---|---|
| M7a final (before) | 50,867,712 B | 16,617,718 B |
| M7b integration | 51,137,024 B | 16,715,778 B |
| **M7b after the review fixes (the build the final gate and real smoke ran)** | **51,145,216 B** | **16,714,553 B** |

+277 KB on the exe, +97 KB on the setup against M7a (the review fixes add 8 KB to the exe): the Plan view (`Plan-*.js`, ~24 KB) and family panel (`FamilyPanel-*.js`, ~22 KB) chunks, the new en/id strings, the embedded `family.v1.json` and the Rust `core/names/family.rs`, `core/project/family.rs`, `core/project/book.rs`. No dependency was added.

## Gates

**Final (after the review fixes):**

- `scripts/check-m1.sh` (full), second run of the pass → **`RESULT: PASS`** (all 17 steps; Playwright chromium + review **1,655 passed, 1 skipped** in 35.9 min; perf alone **30 / 30**; build-win; exe + setup 51,145,216 B / 16,714,553 B; bundle: startup set `index-*.js` + `Icon-*.js` **1,063,755 B** ≤ 1,082,300; xbuild-spike). Its perf numbers: `perf-lore` write view p95 11.2 ms, focus mode 7.2 ms, switching to the 60 KB scene p95 36 ms; `plot-series` step 7 first viewport 344 ms, step 6 scroll rAF p95 8.3 ms with no long task, step 7 typing p95 4.9 ms; M6a annotated active-line p95 15.0 ms.
- The first run of the pass failed two steps: (1) Playwright: `review/shots.spec.ts` › 170–172 closed the family panel with Esc after choosing members, which now asks first (review fix ux-5); the shot now closes with Cancel and asserts the panel is gone (fixed, green alone and in the second run); (2) perf: M6a "annotated active-line" p95 17.6 ms (< 16). Alone it gave 15.5 / 17.0 / 15.1 ms, and with the only change on that path (the colophon's POV lookup) reverted 16.0 / 15.9 / 14.8 ms: the same spread, so not a regression of this pass; it is the marginal budget noted since M6b (15.8) and M7a (16.1). The second run gave 15.0 ms.
- Real app: `e2e/real/run-smoke.sh --launch` → **`RESULT: PASS  (steps: PASS  (69/71 steps, 2 MANUAL); epubcheck: PASS)`**: logline on disk 10 ms after Enter; Create all → 3 files 32 ms after the click, each naming the other two; lore linked p95 10.6 ms; WebView2 60 KB p95 12.7 ms. The run before it failed once at the M2 step "a corkboard drag = the binder reorder" (`locator.boundingBox` timeout after the board showed; no M7b code on that path; the known drag flake on the user's desktop) and passed on the rerun. The dev exe was stopped with `scripts/run-win.sh --stop`; the failed run's temp project was deleted.

**Integration pass (before the review):**

- `scripts/check-m1.sh` (full), final (fifth) run → **`RESULT: PASS`** (all 17 steps: fmt, clippy, cargo test 713, no openssl, ts-rs clean, svelte-check, e2e tsc, Vitest 3,037, i18n lint, names, epubcheck, Playwright chromium + review **1,645 passed, 1 skipped** in 35.1 min, perf alone **30 / 30**, build-win, exe + setup (51,137,024 B / 16,718,254 B: NSIS output varies by a few KB per build), bundle (startup set **1,062,200 B** ≤ 1,082,300), xbuild-spike).
- The third and fourth runs (the same app code) each failed one or two old-milestone timings under load, all green alone 3 / 3 right after: M5a bold toggle p95 17.3 ms (< 16; alone 11.6–12.1), M6a annotated active-line p95 16.1 ms (< 16; alone 14.9–15.5: marginal since M6b's 15.8 and M7a's 16.1), M6b revision "one call 400 ms (± 150) after the last key" at 247 ms (≥ 250; alone 3 / 3). None of them touches M7b code.
- The second run passed every step but one: Playwright chromium + review **1,644 passed, 1 skipped, 1 failed** in 35.6 min; the failure was `margin.spec.ts` › "Tab reaches the colophon button and the Details toggle": its 40-press loop guard, which M7b's three Codex group filters (#20, Tab stops on purpose) pushed Details past (it is the 42nd stop from Settings). The guard is now 60 (the assertion is unchanged). Perf alone 30 / 30; build-win, exe + setup, bundle (startup set `index-*.js` + `Icon-*.js` **1,062,200 B** ≤ 1,082,300), xbuild-spike PASS.
- Real app: `e2e/real/run-smoke.sh --launch` → **`RESULT: PASS  (steps: PASS  (69/71 steps, 2 MANUAL); epubcheck: PASS)`**. The M7b steps: `plot-plan` → step 1, "A ferry that never came." + Enter → `logline:` right after `title:` in `kalem.yaml` **7 ms** after Enter, "Add a chapter" + a synopsis → `synopsis:` in the new `_folder.yaml` (`smoke-plan.png`); Names (`ja`) › `name-family` on row 1, + Father, + Mother, Create all → three files in `codex\characters\` **26 ms** after the click, each `family:` line naming the other two (`smoke-family.png`); New entry › Lore renamed "Obon", "Obon came early." → a `data-kind="lore"` mark and the fuji card, the 60 KB scene with it linked **p50 8.0 / p95 11.0 ms** (< 33), `entry-link` off → `link: false` in the lore file and the mark gone, on again → the line gone (`smoke-lore.png`). WebView2 60 KB keystroke p95 12.7 ms. The two MANUAL steps are P2's Mica captures again. The dev exe was stopped afterwards with `scripts/run-win.sh --stop` (the kalem-verify skill forbids `taskkill /IM kalem.exe`, which would also kill an installed Kalem).
- The two smoke runs before it failed only "no console errors": `IPC custom protocol failed … Failed to fetch` from `codexPatterns`. Cause: the smoke's `reopenProject` reloaded the page ~30 ms after Create all's files appeared, while the app's follow-up `codex_patterns` (new aliases) was just starting; the aborted fetch makes Tauri warn and fall back. Not an app fault (the call succeeds when the page stays). Fix in the smoke: `reopenProject` waits for 300 ms with no IPC in flight (tracked from `request` / `requestfinished` / `requestfailed`). The third run's log shows `codex_patterns` answered right after `family_create`.

## Review-fix pass (the 15 confirmed findings)

| Finding | Root cause | Fix | Regression test |
|---|---|---|---|
| correctness-plan-add-focus-jump, ux-1 (steps 3 / 4: keys typed during a create split across two rows, a stray item) | after the create the step moved the focus to the new row unconditionally; the box's blur then added the half-typed text; steps 3 and 4 ran their adds concurrently | `src/lib/plan/adds.ts`: `addQueue()` runs adds one after another (a failure doesn't stop the queue; step 6 uses it too) and `mayMoveFocus()` moves the keys only when nothing else is queued and the box is still focused and empty | `adds.test.ts` (4); `plan.spec.ts` › the add boxes (steps 3 and 4 at `mock.latency(150)`: "Chap", a create lands, "ter 4", Enter → exactly two creates in order and nothing else written, the keys end in the second row) |
| ux-7 (a blur that leaves the window adds half-typed names) | `AddInput` added on any blur | it adds on blur only when `relatedTarget` is a control inside the Plan view and the document has focus; otherwise the text stays in the box | `plan.spec.ts` › a blur outside the Plan keeps the text and adds nothing; Tab to Back adds it |
| correctness-patronym-alias-codex-from-name | `name_aliases` (Rust) and the mock's `codexFromName` kept a patronym as an alias, in different orders | both leave `patronym` parts out (contract § Codex › `codex_from_name`); the mock's `patronymAlias` flag is gone | `codex.json › m7b_create`: the `ar` case now expects `aliases: [Ahmad]`; new `id` case "Sari Budi Santoso" → `[Sari, Santoso]` (Rust + mock) |
| correctness-unlinked-kind-move-trap | the `entry-link` switch rendered for lore entries only | it shows on any entry whose linking is off (and stays while that desk is open after turning it on) | `codex.spec.ts` › an unlinked lore entry moved to Item keeps its switch (one `codex_set { link: true }`, the line goes, focus kept) |
| ux-2 (a woman from the Codex treated as the children's father) | `personFromEntry` gives `u` and the panel had no control | `family-person-gender` (Not set / Male / Female) beside the culture for a person from an entry; default from the dataset (one `names_generate` with the given part as `fixed.given`; slots wait for it), a change re-asks the open slots | `family.spec.ts` › Mara as ar + bin: female → no "bin Mara", the "spouse first" note; not set → "bin Mara"; a female en name made an entry → its desk's panel defaults to `f` |
| ux-3 (Plan POV ids shown raw; smart collections by name miss them) | display sites printed `meta.pov` as text; collection matching compared text only | `codex.refText()` (a live entry's id reads as its title) in the colophon, card, Inspector (value and suggestions), outliner cell and sort; smart matching (Rust `collections.rs` and the mock) matches a `meta.<key>` value that is a live entry's id by the entry's title and enabled aliases (contract § Collections, § Fields) | `collections.json`: `scen0004`'s POV is now `kaia0001` and the `meta.pov: [Kai]` cases still find it, + 2 cases (title, id); `outliner.test.ts`; `plan.spec.ts` › a POV chosen in the Plan reads "Kai Asano" in the colophon, the card and the outliner |
| ux-4 (a new entry hidden by the Codex filter, its rename box invisible) | creates and kind moves never touched `codex.filter` | `codex.reveal(kind)` in `create`, `fromName`, `adopt` (family) and `set { kind }`; Contents also lets go when the renaming row is of another kind | `codex.svelte.test.ts`; `codex.spec.ts` › New entry › Character while Lore is pressed |
| ux-5 (Esc / the scrim threw away a family being built) | the panel closed on any Esc outside a choosing slot and on a scrim click | with a member chosen, both ask first through the shared confirm sheet ("Discard this family?", Discard / Cancel); × and Cancel still close at once | `family.spec.ts` › Esc asks first (Cancel keeps it, the scrim asks, Discard closes, the focus back on `name-family`, no `family_create`) |
| ux-6 (a duplicate entry from a name already in the Codex) | the panel always sent `person.entry: null` from Names | a character whose title equals the person's display is shown (`family-person-existing`) and Create all writes onto it (`family-person-use-existing`, on by default; off → a new entry); the target is read before the reply | `family.spec.ts` › already in the Codex (one entry, `person.entry` = its id) and › switched off (two) |
| tests-ko-generation-escape | the ko test returned early on the note; the mock had no real-dataset rule checks | `mock-family.test.ts` › the rules on the real dataset (ko generation, ja reading, es child, ar bin; 5 / 5 each, counts only); the ko e2e picks a row whose first syllable ≥ 7 names share (`helpers/resources.ts` › `namesData()`) and asserts no note | mutation: the generation syllable at the wrong place fails the new mock test |
| tests-plot-empty-plan-fallback | `openPlanFromPlot` silently fell back to `plot-plan` | the helper takes `via: 'toolbar' \| 'hint'` (`openPlanEmpty` uses the hint, asserted visible); the plan-empty test clicks `plot-empty-plan` inside `plot-empty` itself | — |
| tests-tab-rail-unproven | the Tab test focused the rail programmatically and filtered it out | it starts at `plan-close`, asserts the first stop is the current `plan-step` (one stop for the whole rail), the panel order after it, and Shift+Tab back to `plan-close` | mutation: every rail button `tabindex=-1` fails it |
| tests-glass-plot-stale-baseline | `theme-glass-plot.png` was M7a's file | re-composed by the box method (M7a's image + the Plan button's box from a fresh render; the glass and default looks put the button at the same box, measured) and added to `M7B_TOOLBAR_STATE` | the box guard covers it (0 pixels outside) |
| tests-step7-one-line | step 7 only checked `toContain` | `diffLines(before, after)` = one added `synopsis:` line | — |

Mutations run in this pass (each restored byte for byte): StepPage's focus guard and AddInput's blur rule reverted → the add-box tests fail (2); the mock's patronym alias back → both `m7b_create` patronym cases fail; the mock's entry-id matching dropped → `collections.json` "different keys are AND" fails; the generation syllable at the wrong place → the mock real-dataset ko test fails; the rail at `tabindex=-1` → the Tab test fails.

## What the integration pass changed

- **The Plot head (design review ⚡1):** the Plan button, as the toolbar's last pill, made the toolbar wrap under the title in an empty project and in Indonesian, moving the grid ~47 px (four M7a baselines failed beyond the toolbar's box). It stays the toolbar's last control in DOM and Tab order but is drawn at the head's top right on the kicker's line (`Toolbar.svelte` `.plan`, `Plot.svelte` `--head-top` / `--head-right`, documented locals in `tokens.test.ts` and `docs/themes.md`).
- **The baseline guard** (`e2e/meta/baselines.spec.ts`): `firstDifferenceOutside` takes a list of boxes; `M7B_TOOLBAR_STATE` maps every Plot shot to the state its boxes are measured in (`plot`, `plot-id`, `plot-empty`: + the hint). 13 shots re-composed (M7a's image + the Plan button's box, + the hint's for the three empty-project shots); 0 pixels differ outside.
- **The bundle check** resolved `dist` relative and absolute paths differently: a relative `dist` named `Icon-*.js` twice (the "1,792,457 B, bundle ok" print) and could drop a transitive import. Paths are now absolute; a Vitest case with a relative `dist` (3 chunks, the transitive one over the limit fails).
- **axe `label-content-name-mismatch`** on a case-sensitive alias chip (an M4 bug): the "Aa" mark is drawn with `::before { content: attr(data-mark) }`; `family.spec.ts` now runs axe on Mara's whole desk instead of only the relations block.
- **The child slot's note** for a person who is the other parent reads "Choose a spouse first to pass the name on." (`family.note.spouse_first`, en + id; `FamilyPanel.test.ts`).
- **Mock parity:** the mock's `codex_from_name` joined Hangul natives with a space (its CJK test was `[　-鿿]`, "contains"); it now uses `nativeOfParts` from `mock-family.ts`, Rust's rule. New `codex.json › m7b_create` case "a Korean name: Hangul natives join without a space" (passes in Rust and the mock; the old mock code fails it).
- **The Plan's hint** gets `text-wrap: pretty` (no lone "way." under the question).
- **Smoke:** step 1 opens the Plan with `plot-plan` (DoD #29) instead of the hint's link; `reopenProject` waits for IPC to be quiet (above).
- **Skills:** kalem-verify gains "M7b integration notes" (seeds, specs, the Plan button's place, re-baselining a box, the bundle check, the smoke steps); kalem-design-review lists shots 160–182 and `plan-step.png` and M7b's scope.

## Re-baselined on purpose (`M7B_REBASELINED`)

- **The Plan button (14, composed: M7a's image + the button's box, `M7B_BASE = 137667e`):** `plot-beats`, `plot-beats-light`, `plot-card-menu`, `plot-drag`, `plot-grid`, `plot-grid-light`, `plot-story`, `theme-high-contrast-plot`, `theme-paper-plot`, `theme-glass-plot` (review fix: no longer M7a's file, so its 1,500 px tolerance isn't spent on the button), `plot-id` (the wider "Rencana" box), and `plot-empty`, `plot-planned`, `plot-cell-input` (+ the hint's box: "Or start with one sentence").
- **By design (5):** `codex-entry`, `codex-entry-light` (Lore radio, Family…), `codex-create` (Lore radio), `names`, `names-id` (Family… on each row).
- **New (23):** `plan-1` … `plan-7`, `plan-1-light`, `plan-4-light`, `plan-6-light`, `plan-empty`, `plan-id`, `family-panel`, `family-panel-light`, `family-rules`, `entry-relations`, `lore-entry`, `lore-entry-light`, `lore-card`, `lore-contents`, `theme-paper-plan`, `theme-high-contrast-plan`, `theme-glass-plan`. Re-recorded in this pass: `family-panel(-light)` (the spouse note), `plan-1`, `plan-4`, `plan-1-light`, `plan-4-light`, `plan-empty` (`text-wrap: pretty`). Each was opened and read.

## Mutation audit

The tracks had already run the DoD's named mutations (Rust: #1 ×3, #2 ×3, #3 ×2, #4 ×3, #5 ×2, #6 ×2; mock: #4, #5; frontend: #7 ×2, #3; harness: #1, #3 ×2, #5 ×2, #16, #21, #13/#15, #26, #28). The integration pass mutated feature code once more for seven new tests, each run alone with a scripted apply / run / restore (bytes restored, mtime touched):

| # | DoD | Mutation (one line) | Test | Result |
|---|---|---|---|---|
| 1 | #15 (exit) | `StepScenes.svelte`: "Add a scene" always adds to the first group's folder | `plan-walk.spec.ts` › Snowflake from nothing (the IPC oracle) | killed |
| 2 | #21 (exit) | `codex/patterns.ts`: `link === false` no longer skips the entry (`=== null`) | `mentions.spec.ts` › Lore: linking (4 of 5 tests) | killed |
| 3 | #18 (§14 #22 example) | `FamilyPanel.svelte`: Create all sends `entry: null` for a person from an entry | `family.spec.ts` › Mara Kisaragi + Mother; from step 3 | killed (2) |
| 4 | #16 | `FamilyPanel.svelte`: the members sent to `family_suggest` leave out the spouse | `family.spec.ts` › the whole flow ("child candidate 1") | killed |
| 5 | #9 | `PlanField.svelte`: Enter during an IME composition commits (`isImeKey` check removed) | `plan.spec.ts` › isComposing | killed |
| 6 | #20 | `CodexSection.svelte`: the filter is ignored (`groups = allGroups`) | `codex.spec.ts` › Lore: Contents and the filter (3 tests) | killed |
| 7 | #7 | `progress.ts`: step 4 counts only folders holding scenes (parts dropped) | `progress.test.ts` (2 tests) | killed |

No test survived; none needed strengthening.

## DoD

| # | Item | Status | Evidence |
|---|---|---|---|
| 1 | `book_set` | PASS | `plot.json › book_set` (20 cases) in Rust (`contract_book_set`, `book_set_long_and_round_trip`) and the mock (`mock-plot.test.ts`); `watch.rs › book_set_is_a_self_write`; golden `kalem.yaml` unchanged; Rust mutations ×3 |
| 2 | Lore on disk | PASS | `codex.json › m7b_read / m7b_create / m7b_set / m7b_templates / m7b_list` in Rust (`core/tests/codex.rs`) and the mock; `trash_and_restore_a_lore_entry`, `lore_steps_never_write_a_folder_file_under_codex`; Rust mutations ×3 |
| 3 | Linking off | PASS | `linking_off_and_on_again`, `mentions.json › unlinked` (Rust, `buildPatterns`, mock), smart collection empty; Rust + harness mutations |
| 4 | Family suggestions | PASS | `family.json › suggest` (70 cases) Rust + mock; real-dataset checks 5/5 each in Rust (`real_dataset_rules_hold`) and, since the review fixes, in the mock too (`mock-family.test.ts` › the rules on the real dataset); Rust and mock mutations ×3 + the review pass's generation mutation |
| 5 | Create all | PASS | `family.json › links` (4), `› create` (16) Rust (counting `ProjectFs`) + mock (`mock-family-create.test.ts`); mutations ×2 each side. "An equal pair skipped" is unreachable through `family_create` (every member gets a fresh id); the code skips it, no case can produce it |
| 6 | Reading entries | PASS | `m7b_read` (lenient `family:`, `name:` with `patronym`), `edits_keep_the_family_line`; mutations ×2 |
| 7 | Progress | PASS | `progress.test.ts` (27 cases; 2,000 scenes + 300 entries timed ≤ 5 ms); frontend mutations ×2; audit #7 |
| 8 | Opening and moving | PASS | `plan.spec.ts` › opening and moving (no IPC, focus, Tab order from `plan-close` with the rail as one stop, Ctrl+5 / `plan-close` / Ctrl+1; `plot-empty-plan` clicked explicitly on `plan-empty`); the `plan-step.png` strip in `visual.spec.ts` |
| 9 | Steps 1 and 2 | PASS | `plan.spec.ts` › steps 1 and 2 (Enter, blur, Esc, unchanged, isComposing, paste, word count, `synopsis:` after `logline:`, the context stack, external edits, busy retry); audit #5 |
| 10 | Step 3 | PASS | `plan.spec.ts` › step 3; › the add boxes (keys typed during a create, a blur outside the Plan) |
| 11 | Step 4 | PASS | `plan.spec.ts` › step 4 (depths, one changed line, Enter moves, Add a chapter, the context stack); › the add boxes |
| 12 | Step 5 | PASS | `plan.spec.ts` › step 5 (`role: ""` kept, tabbing sends nothing, `plan-empty`) |
| 13 | Step 6 | PASS | `plan.spec.ts` › step 6 (groups = the grid's columns, POV, the stub's exact bytes, three quick titles with and without `mock.latency(200)`, Loose scenes) |
| 14 | Step 7 | PASS | `plan.spec.ts` › step 7 (exactly one added `synopsis:` line, the corkboard card shows it) |
| 15 | Nothing locked in (exit) | PASS | `plan-walk.spec.ts` (IPC oracle, disk keys, once in Indonesian); audit #1. The walk goes 1 → Next twice → the rail to 4 (Next twice from 1 lands on 3) |
| 16 | From a generated name | PASS | `family.spec.ts` › from a generated name (es); audit #4; review fixes: Esc with members asks first, a name already in the Codex |
| 17 | Culture rules | PASS | `family.spec.ts` › culture rules (strip per culture, ko with a shared syllable and no note, ar, id, mixed, re-ask only open slots) |
| 18 | From a Codex entry | PASS | `family.spec.ts` › Mara + Mother, from step 3, characters only; audit #3; the person's gender (review fix) |
| 19 | Relations stay true | PASS | `family.spec.ts` › external line, trash / restore, rename, bytes kept |
| 20 | Contents and the filter | PASS | `codex.spec.ts` › Lore (group, New entry › Lore, filter with no IPC, Enter / Space; `sample` Contents pixel-identical); audit #6 |
| 21 | Linking (exit) | PASS | `mentions.spec.ts` › Lore: linking (the alias is `paper lanterns`, see Deviations); audit #2; harness mutation |
| 22 | Create from the selection | PASS | `mentions.spec.ts` › Lore: create from the selection |
| 23 | The lore desk | PASS | `codex.spec.ts` › the lore desk; an unlinked entry moved to Item keeps its switch |
| 24 | i18n | PASS | i18n lint + parity; `scripts/i18n-m7b.test.ts` and `i18n.test.ts` (the named pairs, every `family.rel.*` / `family.note.*`); Indonesian runs in `plan-walk`, `family`, `codex` specs |
| 25 | axe | PASS | `plan.spec.ts` (every step, Dark and Light), `family.spec.ts` (choosing, chosen, rules + note, Names, Mara's whole desk), `codex.spec.ts` (lore desk, filtered Contents), `themes.spec.ts` (Plan step 1 and the family panel per theme) |
| 26 | Baselines | PASS | 23 new, 19 re-baselined (above; `theme-glass-plot` added in the review pass); the box guard holds exactly for the 13 Plot shots; the strip `plan-step.png` (≥ 3 frames, opacity rising, ≤ 4 px one way, ≤ 200 ms) and reduced motion; review shots 160–182 |
| 27 | Speed | PASS | perf (one worker, 30 / 30, final run): `perf-lore` write view p95 10.7 ms, focus mode 6.9 ms (< 16), switching to the 60 KB scene p95 34 ms (≤ 150); `plot-series` step 7 first viewport 339 ms (≤ 1,000), step 6 wheel scroll rAF p95 8.9 ms (≤ 25), no long task, typing in a step 7 synopsis p95 4.8 ms (< 16); every earlier budget held; Rust scale with lore: index 107.5 ms (≤ 200), `doc_write` + mentions 5.4 ms (≤ 50); `family_suggest` 100 calls 53–59 ms Rust (≤ 100), 39 ms mock (≤ 300); real: WebView2 60 KB with lore linked p95 11.0 ms (< 33) |
| 28 | Bundle | PASS | startup set 1,062,200 B ≤ 1,082,300 (2 chunks); Plan, family panel, Names, History, Plot, Research outside it; `--self-test` incl. the two static imports and the split set; the relative-path fix |
| 29 | Gates | PASS | full gate `RESULT: PASS` (after the review fixes); real smoke `RESULT: PASS` (69/71, 2 MANUAL) with the three M7b steps; sizes above |
| 30 | [manual] design review, report, FEATURES | PASS (review by the integrator; the human may re-read) | `docs/reviews/M7b-design-review.md` (8.1 / 10, no ⚠️, both ⚡ fixed, 💡 listed); this file; `FEATURES.md` (M7b → Built, deferrals → Backlog) |
| 31 | [manual] WebKitGTK + dogfood | MANUAL-PENDING | see § Manual steps |

## Deviations

- **Review pass, on purpose:** `entry-link` also shows on a non-lore entry whose linking is off (the DoD says "lore entries only"; otherwise a moved lore entry could never be linked again). The family panel's Esc and scrim ask before discarding chosen members (the DoD's "Esc closes" holds with none chosen; × and Cancel always close). The panel gains `family-person-gender` (from an entry) and `family-person-existing` / `family-person-use-existing` (from a name already in the Codex), selectors outside the DoD's list. A codex-ref value that is an entry id reads as its title everywhere and matches smart collections by title and aliases (contract updated); `codex_from_name` never makes a patronym an alias (contract updated; the `ar` `m7b_create` case changed with both implementations). The smoke unticks `family-person-use-existing` if it shows (a fresh project never shows it).
- **The Plan button's place:** the toolbar's last control in DOM and Tab order, drawn at the Plot head's top right (not in the toolbar's row). The DoD's "differs only inside the toolbar's box" holds as "only inside the Plan button's box" (and the hint's).
- **The `lore` seed's festival alias is `paper lanterns`** (no sample scene says "festival"; "Paper lanterns" is in "Lanterns on the Water"); `last ferry` occurs in two scenes. Exported as `LORE_FEST_ALIAS` / `LORE_FERRY_ALIAS` (harness).
- **`mentions.json`:** the unlinked entries are a section of their own (`unlinked`: the M4 entries + two `link: false` ones, patterns equal M4's, 3 cases) instead of an addition to `entries`; same proof, every runner unchanged (Rust).
- **Changed on purpose (from the tracks):** a Codex summary / field / kind / tint edit no longer re-asks `codex_patterns` (a Plan commit is one IPC call); M4's store test now expects `['codex_set']` for a kind move. Alias and linking changes still ask.
- **Candidate controls** (lock, ★, Choose) are `span role="button"` inside each `role="option"` (real buttons there fail axe's nested-interactive); the keyboard uses the listbox's keys (↑↓, Home/End, Enter, S, L, F, R).
- **Rail counts:** none for steps 1–2; "6 scenes" for step 6; `plan-next` reads "Next" with the next step's name beside it (hidden from screen readers).
- **`family-rules` is always present** (a quiet line when the culture has no switch, e.g. "Spanish names pass on by themselves").
- **Lore sheet language** follows the project's language, not the UI locale (as the other sheets).
- **Contract additions (Rust track, in `contract.md`):** a string `"false"` counts as linked; a template's `link: false` makes unlinked entries; `template_save` drops `family:`; § Families "Settled in M7b" (given-pool order, birth order vs reading, `no_family_name`, `double` grandparents of gender `any`, particle stripping, part order, `family_create` text-level append); `codex_create` gained `family` and `id` (used by `family_create`); `create_base` in `family.json`.
- **Smoke:** the lore file keeps the stem of its first title (`New lore entry.md`); the smoke finds it by `title: Obon`.
- **Not `taskkill /IM kalem.exe /F`:** the dev exe is stopped with `scripts/run-win.sh --stop` (the skill's rule: never kill an installed Kalem).

## Known issues

- M6a "annotated active-line" keydown→frame p95 sits at the 16 ms line (15.0–17.6 ms over this pass's runs, alone and with the pass's only change on that path reverted): pre-existing, not a regression; a candidate for optimisation in its own task.
- The person-gender default reads the dataset through one `names_generate`; for a single-name culture the mock finds no match (`u`) where Rust may return the single part's gender. Only the default differs; the writer can set it.
- The real smoke's M2 corkboard drag can time out on the user's desktop (seen once in this pass, green on the rerun).
- A `busy` `book_set` shows the generic error toast once (the draft stays, the next blur retries, as specified); the Inspector also toasts, after its retries.
- `plan-chart-field`'s accessible name is the field ("Age"); the character is the labelled section around it.
- Design 💡 items 3, 6, 7, 8 (`M7b-design-review.md`): an empty top-level folder reads as a chapter in step 4; the Lore kind pill wraps to a second row; a small candidate pool shows fewer than five names without a note; the partial / empty rail dots are close at 6 px.
- Timing tests that fail only under load (pass alone): `plot/grid.test.ts` speed, `editor/dialect/dialect.test.ts`.

## Manual steps for the human

1. DoD #31: `scripts/dev-wslg.sh` (WebKitGTK): open the Plan from the Plot toolbar, walk a few steps (the fade, the fields, Back / Next), open the family panel from a Names row and choose a father and a mother; scroll step 7 on a long project by eye.
2. Dogfood the Windows exe: walk the Snowflake path on a new idea (skip steps and come back), build a family from a generated name and from an existing character, add lore facts with and without "Underline mentions". Review fixes to try by hand: type the next chapter or character name right after Enter in steps 3 and 4 (nothing splits), Alt+Tab away from a half-typed add box (nothing is added), set a woman's gender in the family panel before adding children, press Esc with members chosen (it asks), open Family… on a name you already made an entry for (it says so and adds to that entry), and check that a POV chosen in step 6 reads as the name in the colophon, the card and the outliner.
3. P2's Mica: check by eye that Glass shows Mica through the title bar and that Utsuwa Dark is solid again (the smoke's two MANUAL steps).
