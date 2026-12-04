# P2 report: themes, Glass, the custom Select, import `unsupported`

P2 is the second polish pass and the last scope addition. It delivers themes (§14 #20: the token list, the validator, five built-ins, community theme files, the no-flash boot, Glass on Mica) and three carry-overs: the custom Select (M5a 💡2), the import `unsupported` row (M5b 💡4) and a deterministic bubble frame strip.

Three tracks built it in parallel (platform, themes, harness). The integration pass on 2026-10-23 joined them up, then ran the gates, the real smoke, the design review and a mutation audit. A review then confirmed 16 findings, and the **post-review fix pass** (also 2026-10-23, below) fixed all of them. This file records the DoD status, the exe sizes, what each pass changed, and what is left for the human.

## Exe and setup size (DoD #20)

Release builds with cargo-xwin and Kalem's release profile (LTO).

| Build | kalem.exe | NSIS setup |
|---|---|---|
| M5b final (before) | 45,913,600 B | 14,350,702 B |
| P2 integration (final gate, 2026-10-23) | 46,005,760 B | 14,386,282 B |
| **P2 post-review fix pass (final gate, 2026-10-23)** | **46,019,584 B** | **14,392,062 B** |

Against M5b that is +105,984 B on the exe and +41,360 B on the setup (the setup varies by about 1 KB between identical builds; the run before measured 14,391,334 B). The fix pass added 13,824 B to the exe (the confirm flows, the `removed/` move, the window `Material` trait). The setup varies by about 1 KB between identical builds (NSIS compression): it was 14,385,279 B in run 2, and the smoke ran on that build. `window-vibrancy`, `windows-version` and `windows-sys` were already in the graph through `tauri`. The growth is the vibrancy and themes commands plus the new frontend (validator, built-in JSON, Select, picker). The real smoke reads the dev copy's size (`test-results/real-smoke/report.json` › `exe.bytes` = 46,019,584 after the fix pass).

## What the post-review fix pass changed

Each confirmed finding was fixed at its root, with a regression test. "Mutation" means the fix was reverted and the new test was seen to fail.

| Finding | Fix | Regression test |
|---|---|---|
| **correctness-1**, **ux-3**, **ux-5**: Remove deleted a theme file at once; Add theme silently overwrote a file of the same name | **Kalem never deletes a theme file.** `theme_remove` moves the file to `<themes>/removed/` (an older copy there is replaced). Remove asks first on the confirm sheet, which names the file; after OK the focus goes to the card now in its place, else to Add theme (`ConfirmRequest.afterRun`). `theme_import(path, replace?)`: the same bytes again do nothing; a different file of the copy's name answers `already_exists` unless `replace: true`. The UI then asks "Replace <file>?" and the old file moves to `removed/`. The docs/themes.md sentence is rewritten. | Contract `themes.json` (both backends): `removed`/`removed_after` on remove; refuse, replace and same-bytes import cases. Rust `a_refused_replace_names_the_file_already_there`. `themes.svelte.test.ts` (confirm before remove, replace flow), `ConfirmSheet.test.ts` (`afterRun`). `themes.spec.ts`: Cancel keeps the file and the focus; OK removes and focuses a card; replace flow with `removed/` checked. |
| **correctness-2**: a FIFO or device named `*.json` was listed or imported, and reads were unbounded | `Entry.is_file` (a regular file). `list`, `import` and `remove` accept only regular files; `import` follows a link with `stat`, so a link to `/dev/zero` is `not_file`. New `ProjectFs::read_max` reads at most 65,537 bytes, so the size check no longer trusts `stat` alone. | `only_regular_files_are_listed_or_imported` (mkfifo plus a link to /dev/zero: never read), `a_file_that_grew_after_stat_is_refused_with_a_bounded_read`, and `fs.rs` tests for `read_max` and `is_file` |
| **correctness-3**: Rust and the mock disagreed on hidden names | Rust `remove` refuses any name starting with `.` (the rule `list` uses). | Contract case `refuses a hidden ".hidden.json"` (Rust and mock); the mock's `.hidden.json` case |
| **ux-1**: Space never chose again after a type-ahead | An expired type-ahead buffer counts as empty in the Space branch. | `Select.test.ts` "Space chooses again once the type-ahead has expired" (mutation: fails) |
| **ux-2**: following the system hid community files; an unusable add said "Theme added" | While following, the files are listed in `theme-files` (cards are `role="group"`, not radios) with notes, reasons and Remove. `add()` checks the card: unusable → a warning toast with the first reason; with notes → "It has notes (n)". The new card is revealed and focused. | `SettingsSheet.test.ts` (follow-mode list), `themes.svelte.test.ts` (warn and notes toasts), `themes.spec.ts` (follow mode with axe; unusable add focused) |
| **ux-4**: 26 focus outlines mixed akari by hand | Every focus outline is now `var(--focus-ring-width) solid var(--focus-ring)` (26 rules, plus DateInput's day). | A `tokens.test.ts` scan: any `:focus` outline that isn't the token, and any outline that mixes akari, fails (mutation: fails). No baseline changed. |
| **ux-6**: an unusable card didn't say why to a screen reader | `aria-describedby` points at the reason (`.why`) or the author line (`.meta`). | `SettingsSheet.test.ts` |
| **tests-glass-axe-vacuous** | `axeOnGlass` (`e2e/helpers/axe.ts`) runs over solid black and solid white grounds, with the page's gradients removed (the Write view's glow showed through sheets). It also fails when a node on `[data-chrome]` is left unmeasured or nothing is measured. Used in `glass.spec.ts` and for Glass (mica) in "axe per theme". | `glass.spec.ts` control: over the wallpaper axe measures 0 nodes; dim `#333` text over a solid ground is a violation, and `axeOnGlass` reports it |
| **tests-real-glass-unverified** | The window sequence moved to `core::window::run` over a `Material` trait, implemented in `commands/window.rs`. The smoke now samples captures: one of the full UI (capture health), then one with the page made see-through, where Mica must show rather than rgb(15,12,10); back on Utsuwa Dark it must be rgb(15,12,10) again. A capture that GDI can't take makes the step **MANUAL**, never PASS. | `core::window` tests: transparent last on apply; opaque on clear/refuse; `failed: <msg>` and opaque on either error |
| **tests-outliner-choice-keys-untested** | Four outliner e2e tests on the mood cell. (1) Esc closes the list, then a second Esc ends the edit with no write. (2) Enter on a closed list changes nothing. (3) Open, ArrowDown, Enter makes one write and one changed YAML line. (4) Open, ArrowUp, Tab commits and the next cell becomes active. | Mutations: Tab with the list open not reaching `onkeydown` fails (4); Esc not calling `onkey('escape')` fails (1) |
| **tests-feature-name-parity** | The names live once, in `contract/import.json` › `features`. | Rust `feature_names_match_the_contract`; Vitest checks the mock's `FEATURE_NAMES` and `import.feature.*` in en/id against it (mutation: renaming "Penanda" fails) |
| **tests-smoke-leftovers-on-failure** | The theme cleanup is registered as soon as the folder is known and runs from the outer `finally` if a later step fails. The first P2 step deletes `smoke-*` leftovers (also in `removed/`) and logs them instead of failing. | Seen live: a run that failed at the Utsuwa Dark step cleaned up after itself ("theme cleanup after a failure: files removed, back on utsuwa-light"), and the next run started clean |
| **tests-select-vacuous-ipc-checks** | The two IPC assertions that could not fail are dropped from the Compile tests, with a note. A new Inspector test chooses the value the field already has with Enter, Space and a click: no `doc_set_meta`, plus a positive control. The Select's own "onchange once" stays with Vitest, which fails under the mutation. | `select.spec.ts` "the value it already has writes nothing" |
| **tests-axe-theme-select-wrong-theme** | "Axe per theme" now sets `themeLight` and `themeDark` to the theme under test. Before scanning the open theme Select it asserts `html[data-theme-id]` is that theme (and `data-glass=on` on Glass), and it also scans the listbox. Glass (mica) cases are `test.slow()`. | The test itself |

No finding was rejected. The new UI strings are in en and id: `toast.themeAddedNotes`, `toast.themeAddedUnusable`, `confirm.themeRemove*`, `confirm.themeReplace*` and `settings.themeFiles`.

## What the integration pass changed

1. **Community card a11y.** The Notes and Remove buttons and the notes list moved out of the `role=radio` card into a `theme-cell` beside it, to avoid axe `nested-interactive` (themes track open problem 2). Built-in cards render the same. New tests:
   - `themes.spec.ts`: "axe is clean on Appearance with community cards, their notes open";
   - `SettingsSheet.test.ts`: no `button` inside any card.

   The harness gained `themeCell(page, id)`. The selector sentence in ARCHITECTURE §12 P2 and the SKILL now say this.
2. **Glass sheet footer.** On glass, the Compile and Import sheets' sticky footer was a solid `--bg-drawer` band. It is now the sheet's own glass (`glass.css`). `glass.spec.ts` asserts it (design review ⚡1).
3. **Select placement.** The listbox is placed again on `transitionend` and `animationend` while it is open. Before, if it was opened during the sheet's slide-in, it stayed where the trigger was mid-slide; a flaky `theme-glass-compile` run caught this. A new `select.spec.ts` test opens it with focus + Enter during the slide (design review ⚡2).
4. **Theme tokens in the editor's image styles.** `images.ts`'s ring, caption focus and caption selection now use `--focus-ring`, `--focus-ring-width` and `--selection` (themes track open problem 3).
5. **Harness:**
   - `glass.spec` axe test marked `test.slow()` (platform request);
   - the smoke's M5a #24 `data-compile` read now polls instead of reading once (platform request; it raced the tree refresh).
6. **Re-baselined, new P2 shots only:**
   - `settings-themes-community.png`: the notes list moves 2 px in the cell layout;
   - `theme-glass-compile.png`: the footer seam is gone, measured (28,24,21) against the sheet's (26,23,20), where the footer was (20,17,14) before.

   Both `-actual` images were read before they were accepted. No pre-P2 baseline changed beyond `P2_REBASELINED`, and `meta/baselines.spec.ts` passes.

Already resolved by the tracks before integration, and checked here:
- the "removing the theme in use" spec (it removes `twin.json` first);
- the `settings.spec` theme tests moved to the picker;
- the `theme-glass-*` baselines re-shot after the platform's Glass alpha change.

## Commands and results

| Check | Result | Evidence |
|---|---|---|
| `scripts/check-m1.sh --fast` (start of pass) | PASS | all 10 fast steps |
| `scripts/check-m1.sh` run 1 | FAIL → fixed | Only Vitest failed: `SettingsSheet.test.ts` looked for the card tools inside the card, which my cell change moved; updated, 15/15. Playwright e2e 965 passed, 1 skipped; perf 13/13; build-win, exe + setup, xbuild-spike and epubcheck PASS. |
| `scripts/check-m1.sh` run 2 | FAIL → fixed | Playwright e2e **966 passed**, 1 skipped; perf 13/13; build-win PASS. `cargo test` failed in `report.rs` only: my mutation audit restored files with their old mtime (`shutil.copy2`), so cargo kept the binary built from the mutated `report.rs`. Touching the files fixed it: `cargo test` 519 passed. The runner now sets a fresh mtime. |
| `scripts/check-m1.sh` run 3 | FAIL (flake) | Only `visual.spec.ts` › `names-id` failed: 66 px of anti-aliasing in the "DAFTAR PILIHAN" kicker, an M4 shot that P2 doesn't touch. Run alone with `--repeat-each=5`: 20/20 pass. Everything else PASS (e2e 965 passed). |
| Fix pass: `scripts/check-m1.sh` run 1 | FAIL → fixed | Only "axe per theme › glass (mica): the Compile sheet, Settings…" timed out (30 s). The Glass scans now run twice per region over two grounds, so those two cases are `test.slow()`, like `glass.spec`'s; then 15/15 axe tests passed with `--repeat-each=3`. Everything else PASS, including build-win (the Windows `Material` impl compiles and links). |
| **Fix pass: `scripts/check-m1.sh` run 2 (final)** | **RESULT: PASS** | All 16 steps; Playwright e2e **975 passed, 1 skipped** (16.7 min); perf PASS; cargo test 528; Vitest **1,801 tests in 92 files**; build-win, exe + setup, xbuild-spike, epubcheck PASS. No baseline changed (`meta/baselines.spec.ts` passes, `P2_REBASELINED` untouched). |
| Fix pass: real smoke `e2e/real/run-smoke.sh --launch` | **PASS (56/58, 2 MANUAL)** | Every earlier step passes. P2: `theme_remove` leaves the file in `themes\removed\` (checked); cleanup also clears `removed\`. Glass: `applied: "mica"` on build 22631, then `none` when leaving. The two desktop-capture checks are **MANUAL**: GDI can't see the window here (plain capture all white; with `CAPTUREBLT` all transparent black, which first passed falsely, so capture health is now judged from the full-UI capture). One run failed mid-P2 while that was being found, and its `finally` removed the smoke files and restored `utsuwa-light`; the next run started clean. The app exited (no `kalem-dev` process). |
| Integration: **`scripts/check-m1.sh` run 4 (final)** | **RESULT: PASS** | All 16 steps; Playwright e2e **966 passed, 1 skipped** (16.4 min); perf 13/13; cargo test 519; Vitest 92 files; build-win, exe + setup, xbuild-spike, epubcheck PASS. |
| Real smoke `e2e/real/run-smoke.sh --launch` | **PASS (58/58 steps)** | `test-results/real-smoke/report.json`. P2 steps: `themes_list` (profiles\dev\themes); smoke-moss + smoke-hostile cards (hostile has Notes (20), inline style 236 chars with no `url(` or `expression`); `theme_import` from %TEMP% + `theme_remove`; a live switch to Paper and High contrast (ink/bg 19.0:1); Glass → `window_vibrancy_set("mica", true)` → `{applied: "mica"}` on Windows 11 build 22631, then `("none", true)` → `none` when leaving; reload → first frame High contrast `oklch(0.13 0.004 70)`; cleanup back to `utsuwa-light`. The app exited (`tasklist`: no kalem.exe). |

## DoD table (ARCHITECTURE §12, "P2: definition of done")

| # | Item | Result | Evidence |
|---|---|---|---|
| 1 | Token list | PASS | `src/lib/themes/tokens.test.ts` (TOKENS kinds/required/alpha/fallback/meaning; `docs/themes.md` table = TOKENS; tokens.css defines all, light overrides every required one, derived tokens are `color-mix` of the theme's own tokens; colour-literal scan with the reviewed allowlist; `:focus-visible`, `::selection` and the editor selection use the tokens). Integration: `images.ts` swept to the tokens. |
| 2 | Validator | PASS | `validate.test.ts`, 112 cases (every colour form and canonical output, lengths, each fatal/warning code+key, names, BOM, CRLF, the full hostile list, `__proto__`, 70 KB, not_object, not_json, the mutation check with a loosened grammar). Audit A1b: writing the file's raw text instead of the canonical value fails 20 cases. |
| 3 | Applying | PASS | `apply.test.ts` (8): Paper → HC → Utsuwa Dark, exact inline props, attrs, boot cache, hostile files leave no `url(`/`expression`/`var(`/`;}`/`<`, switching cleared after two frames. Audit A2: not removing the previous props fails 3 tests. |
| 4 | Built-ins | PASS | `builtin.test.ts`: five themes parse with zero problems, en + id names, utsuwa-dark/light = tokens.css numerically, demo test passes. |
| 5 | Contrast | PASS | `contrast.test.ts`: C1–C10 for every built-in, the HC and Glass extras, the Paper ink-3 mutation. Audit A6: Paper ink-3 at L 0.58 fails C1. |
| 6 | Settings keys | PASS | `settings.svelte.test.ts`, `themes.svelte.test.ts`: auto/id, legacy dark/light, themeLight/themeDark, unknown id → system Utsuwa + `missing`, effectiveTheme. |
| 7 | Picker | PASS | `themes.spec.ts` › picker (#7): order, swatches, click and keys apply within one frame, no transition, no reload, saved and kept on reload, follow mode with `emulateMedia`, glass note, Indonesian. Audit A5: letting transitions run during a switch fails "repaints … within one frame". |
| 8 | No flash | PASS | `themes.spec.ts` › no flash (#8) with its negative control (boot script routed empty); `boot.test.ts` (8). Audits A3 (cache values not re-checked → boot.test fails) and A4 (no first-paint ground → both first-frame tests fail). **Real:** a reload starts in High contrast at the first frame. |
| 9 | Community UI | PASS | Fix pass: Remove confirms and moves the file to `removed/` with the focus placed; Replace confirms; added cards are focused with a toast for their state; files are listed in follow mode (`theme-files`). `themes.spec.ts` › community themes (#9): moss/dusk/broken/big/clash/twin, notes (3), unusable with reason, Add theme → `theme_import`, refused toast, remove, remove the active one → system Utsuwa + `theme-missing`, missing at start, 30 files, CRLF + BOM, no outside requests. New: axe with community cards. |
| 10 | Rust themes folder | PASS | Fix pass: regular files only (FIFO/device never read), bounded reads, hidden names refused by remove, `removed/` instead of delete, `replace`. `core/tests/themes.rs` + `contract/themes.json` (5 list, 16 import, 17 remove cases), also run by `src/dev/mock-themes.test.ts`. Audit A7: not stripping the BOM fails `list_follows_the_table` and `import_follows_the_table`. |
| 11 | Rust vibrancy | PASS | `core/window.rs` › `the_plan_table` (21 rows), and (fix pass) the `run` tests over the `Material` trait: transparent after apply, opaque after clear/refuse/failure, `failed: <msg>`; `cargo tree -i openssl-sys` / `aws-lc-sys` empty (check-m1 "no openssl"); the Windows release links (build-win). Audit A8: Mica from build 21000 fails the table at 21999. |
| 12 | Glass UI | PASS | `glass.spec.ts`: one call per switch, transparent html/body, opaque `main[data-page]` in five views, every `[data-chrome]` frosted, refraction on Chromium only, WebKit UA, axe on the chrome measured over black and white grounds (fix pass: over the gradient wallpaper it measured nothing; control test added), fallbacks none / failed / transparency_off, reduced transparency over CDP, the mutation controls. New: the sheet footer check. Audit A9: a transparent page fails all five "page stays solid" tests; A14: a solid footer fails. |
| 13 | Real Mica | PASS (in-page) / **MANUAL-PENDING** (Mica on the desktop; transparency off) | Smoke: `window_vibrancy_set` → applied `mica` (Win11 22631), `data-glass=on`, `main[data-page]` alpha 1 = `--bg`, blurred title bar, `smoke-glass.png`; back to Utsuwa Dark: `none`, data-glass gone, body opaque. Fix pass: the smoke now samples desktop captures and requires Mica behind the see-through page (and rgb(15,12,10) after leaving). On this machine GDI can't see the window (all white with plain `CopyFromScreen`, all transparent black with `CAPTUREBLT`), so both capture checks report **MANUAL** instead of passing. The Rust sequence behind them is unit-tested (#11). **Manual:** check by eye that Mica shows through the title bar, and that it is solid after switching back; turn off Windows "Transparency effects" → solid with the note. |
| 14 | Select | PASS | Fix pass: Space after an expired type-ahead chooses again (Vitest); outliner choice-cell keys by keyboard (4 e2e); vacuous IPC checks replaced by the Inspector "same value writes nothing". `Select.test.ts` (37, incl. the scan for no native `<select>` in src/); `select.spec.ts`: keys, type-ahead, Tab, Esc/outside, onchange once, corners and flip on compile-font, axe dark/light open/closed, Inspector Esc/Enter. New: the sliding-sheet placement test. Every adoption spec passes via `pickOption`. Audits A10 (5 s type-ahead window fails "forgotten after 600 ms") and A13b (no re-placing fails the slide test 3/3). |
| 15 | Import unsupported | PASS | Rust `unsupported()` emits the feature code with `detail: null`; fix pass: one names table in `contract/import.json` › `features`, which Rust `FEATURES`, the mock and en/id.json are each tested equal to; the insta snapshot diff is exactly `- Bintang: custom metadata` → `- Custom metadata`; `contract/import.json`; `ImportSheet.test.ts`; `import.spec.ts`. Audit A11: renaming the feature in `report.rs` fails the report test and the insta snapshot. |
| 16 | Deterministic bubble strip | PASS | `visual.spec.ts` › motion (M5a #30) strip with the settle hook, and its three controls (400 ms, infinite, none). The harness ran it 20/20 with `--repeat-each=20 --workers=4` under load. Audit A12: a 400 ms fade fails the strip. |
| 17 | i18n | PASS | i18n lint and parity in `check-m1.sh --fast`; Appearance and Select run once in Indonesian (themes.spec, select.spec); `import.feature.*` en + id; Rust report strings parity. |
| 18 | axe for every built-in | PASS | `themes.spec.ts` › "axe per theme (#18)": Paper, HC, Glass on/off, Utsuwa Dark/Light × Write, Contents, corkboard, Compile (+ Select open), Settings › Appearance (+ Select open, its listbox too); plus community cards, also in follow mode. Fix pass: the open theme Select now runs under the theme being tested (it ran under Utsuwa Dark before), and Glass (mica) is measured over black and white grounds with no unmeasured chrome node. |
| 19 | Baselines | PASS | `meta/baselines.spec.ts`: the modified pre-P2 baselines are exactly `P2_REBASELINED` (15 files with reasons); no Write/corkboard/outliner/focus/margin-notes/Codex/history/names/welcome shot moved. 22 new shots (theme-*, settings-themes*, select-open*). |
| 20 | Gates | PASS (Mica capture MANUAL) | Full `check-m1.sh` PASS after the fix pass; real smoke PASS 56/58 with 2 MANUAL (the desktop captures, #13) and every other P2 step; sizes above. |
| 21 | Design review | PASS | `docs/reviews/P2-design-review.md`: 7.7/10, no ⚠️ fatal in any theme, three ⚡ fixed, four 💡 listed. |
| 22 | User dogfoods | MANUAL-PENDING | Switch themes, follow the system, add a theme file (Settings › Appearance › Add theme…), write in Paper and in Glass, use the Selects by keyboard. Since the fix pass, also: remove a theme (confirm, then find it in `themes\removed\`), add a second file with the same name ("Replace …?"), and try Space after typing a letter in an open Select. |

## Test audit (mutation)

Each mutation is a one-line change to feature code, run against its test, then restored. The runner is in the scratchpad (`mutate.py`); the repo is unchanged.

| # | Mutation | Test | Result |
|---|---|---|---|
| A1 | `color.ts`: drop the `INNER` argument check | `validate.test.ts` | **Missed.** The check is redundant: `split`/`num` downstream refuse the same inputs, so behaviour doesn't change. It is defence in depth, not a test gap, and was replaced by A1b. |
| A1b | `validate.ts`: write the file's raw value instead of the canonical one | validate + apply | Caught (20 failures) |
| A2 | `apply.ts`: don't remove the previous theme's props | `apply.test.ts` | Caught (3) |
| A3 | `theme-boot.js`: don't re-check cached values | `boot.test.ts` | Caught |
| A4 | `theme-boot.js`: no first-paint ground (exit, #8) | themes.spec "first frame" | Caught (2) |
| A5 | `typography.css`: transitions run during a switch (exit, #7) | themes.spec "within one frame" | Caught |
| A6 | Paper `ink-3` L 0.45 → 0.58 | `contrast.test.ts` | Caught |
| A7 | `themes.rs`: strip U+FFFE instead of the BOM | cargo `themes` | Caught (2) |
| A8 | `window.rs`: Mica from build 21000 | cargo `window` | Caught |
| A9 | `glass.css`: transparent `main[data-page]` (exit, #12) | glass.spec "page stays solid" | Caught (5 views) |
| A10 | `Select.svelte`: type-ahead window 5000 ms | select.spec "600 ms" | Caught |
| A11 | `report.rs`: "Custom metadata" renamed | cargo `import` | Caught (report test + insta) |
| A12 | `FormatBubble.svelte`: 0.4 s fade (exit, #16) | visual "format-bubble.png strip" | Caught |
| A13 | `Select.svelte`: drop the `animationend` re-place only | select.spec "sliding" | **Missed.** `transitionend` fires too (a child transition ends after the slide), so one listener is enough. Covered by A13b. |
| A13b | `Select.svelte`: drop both re-place listeners | select.spec "sliding" | Caught (3/3: "listbox x 1085.66 vs trigger x 1083") |
| A14 | `glass.css`: the sheet footer solid again | glass.spec "Compile sheet are frosted" | Caught |

No test needed strengthening: both misses are redundant code paths. While I was checking it, the new sliding-sheet test was itself strengthened: with `click()` it couldn't fail, because Playwright waits for the trigger to stop moving, so it now uses focus + Enter.

## Deviations (accepted)

- **Fix pass: a `removed/` folder instead of the OS trash** (correctness-1 offered either). It needs no new dependency (the `trash` crate would bring its own `windows` version), works the same on every OS and in the mock, and is never listed. Nothing empties it.
- **Fix pass: `theme_import` gained an optional `replace`** (default `false`) and the `already_exists` answer. It replaces instead of picking a free name (`moss-2.json`): a renamed copy with the same id would lose to the old file ("first file by name wins"), so a theme update would never take effect.
- **Fix pass: the follow-mode community list uses `role="group"` cards** (not radios: choosing happens in the two Selects); the cells, notes and Remove are the same as in the grid.
- **Fix pass: the Glass (mica) "axe per theme" cases are `test.slow()`.**

- **Inspector Enter on a closed choice opens the list** instead of committing (platform decision). There is nothing to commit until an option is chosen; once one is chosen, Enter commits (select.spec "Esc cancels the pick; Enter after choosing commits once"). Outliner cells: Enter commits and ends the edit, as the DoD says.
- **Utsuwa Light's focus ring is 75 %, not 70 %.** At 70 % it fails the DoD's own C9 (2.78:1 against bg-raise); at 75 % it is 3.05. No light baseline changed.
- **Utsuwa JSONs leave out the derived tokens** (`color-mix` isn't theme syntax); problem keys are written `bg` / `glass.blur`; `--depth` (the Select's indent) is a documented local variable.
- **The unfocused editor selection stays at akari 14 %** (there is no token for it).
- **Glass alphas 0.90 / 0.93 / 0.96** (platform): the lowest values that pass DoD #5's Glass rule over pure white. The frost is subtle (design review 💡4).
- **The Windows main window is created transparent** in `lib.rs` (Windows only; the webview background is set to Utsuwa Dark at build time, so it never flashes white). Mica over a normal window showed solid black.
- **Bubble strip:** animations are frozen and seeked per frame (playback rate 0) instead of slowed to 0.25×, which was 10/20 under load.
- **Glass screenshots use `maxDiffPixels: 1500`** (frosted anti-aliasing varies by up to ~800 px between runs); nothing else is relaxed.
- **Community card tools sit beside the radio in `theme-cell`,** not inside `theme-card` (a11y; ARCHITECTURE §12 P2 Selectors updated).

## Known issues and notes for the human

- **Desktop captures can't see the Kalem window on this machine** (see #13): the smoke reports its two capture checks as MANUAL. Check Mica by eye: Settings › Appearance › Glass in the dev or installed app, then back to Utsuwa Dark.
- **Removed theme files collect in `<themes>/removed/`.** Nothing empties that folder (by design: Kalem never deletes a theme file); delete files there by hand if you like.
- **The shared dev settings.** The platform track's Mica spike changed `%APPDATA%\ink.kalem\settings.json` › `theme`. It now reads `utsuwa-light`, which is what the smoke restores to and renders the same as the old `light`. Please confirm it is the theme you had.
- **Open 💡 items** (design review): dark swatches on a dark sheet need an outer `--line` ring; the Select's swatch dots need the same; Glass is subtle; card focus *borders* (not outlines) still mix akari 70 % directly (changing them would move `corkboard-light`). Every focus *outline* uses `--focus-ring` since the fix pass.
- **Perf budgets** pass on an idle machine (13/13); with other agents running Playwright, they miss by 2–4×.
