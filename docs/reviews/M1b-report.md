# M1b report

Date: 2026-10-22. Scope: M1b (live styling, labels and status, counts/targets/stats, focus mode, theme/type/icons, window, i18n and Settings). This report covers the closing fix round. It fixes every CONFIRMED finding from the M1b code, UX and test review, then reruns all gates.

## Gate results (after the fixes)

| Check | Result | Evidence |
|---|---|---|
| Full gates | PASS | `scripts/check-m1.sh` → `RESULT: PASS` (13 steps: fmt, clippy, cargo test, ts-rs clean, svelte-check, e2e tsc, vitest, i18n lint, Playwright e2e 118 passed, perf 2 passed, build-win, exe + setup, xbuild-spike) |
| Perf (Chromium, 60 KB EN+ID, live styling on) | PASS | write view p95 6.0 ms, focus mode p95 6.3 ms (`/tmp/kalem-check-m1/playwright_perf.log`) |
| Real-app smoke | PASS | `scripts/run-win.sh release --cdp && e2e/real/run-smoke.sh` → `RESULT: PASS (20/20 steps)`. WebView2 keystroke p95 11.6 ms on a 60 KB scene full of Markdown. The stats CSV has 1 row and 49 net words for the new scene. `test-results/real-smoke/smoke.png` checked: the active paragraph shows its markup and the paragraph below hides it. The app exited. `run-win.sh --stop` was run. |
| Screenshot stability | PASS | Rebaselined, then `e2e/app/visual.spec.ts` ran twice in a row with 20/20 passing each time. The tighter tolerance fails all five injected regressions: grey tiles, no label marks, no spine fill, `##` on the heading, and a literal `* * *`. Each differed by 96–2745 px against an allowance of 24. |

## DoD table

| # | Item | Result | Evidence |
|---|---|---|---|
| 1 | Live styling, exact hidden ranges | PASS | `live.test.ts` (24 cases). The fixture now also has `***`, a blank-line `---` (break) and a `Sub\n---` setext H2 (underline hidden). |
| 2 | Live styling e2e | PASS | `e2e/app/live.spec.ts` |
| 3 | IME rule (`imeSafeDecorations`, composition mapping) | PASS (CDP IME deferred with CJK) | `ime.test.ts`. `live` also rebuilds when the editor locale facet changes. |
| 4 | Perf with live styling | PASS / MANUAL-PENDING (WebKitGTK) | Chromium p95 6.0 / 6.3 ms. WebView2 p95 11.6 ms on a Markdown-rich body, after checking that live styling is active. WebKitGTK overlay still needs a human. |
| 5 | `TagDef[]`, colours, never a format error | PASS | `format.rs` `tag_lists_never_fail_the_file`, `tests/project.rs` `odd_tag_entries_never_stop_a_project_opening`, new-project golden unchanged |
| 6 | Status/label from the menu and chip, one-line edits | PASS | `tests/docs.rs` (docs, plus the new `folder_label_touches_only_its_line`), `status.spec.ts`, smoke step "Status ▸ Draft" |
| 7 | Counting contract | PASS | `counts.json` now has 51 cases (32 new, with Rust as the source of truth). `counts.rs` and `mock-counts.ts` both pass it. A 20,055-input differential fuzz (Rust vs JS) found 0 diffs. |
| 8 | `BinderNode.counts` everywhere | PASS | `tests/counts.rs`, Vitest, `targets.spec.ts` |
| 9 | Stats CSV | PASS | `tests/stats.rs` (including the new `a_failed_append_keeps_its_rows` and `a_torn_or_empty_csv_is_repaired_before_appending`), mock parity test, smoke CSV step (delta bound, no stray `.kalem/` files) |
| 10 | Session status | PASS | `tests/stats.rs` (midnight-crossing clock), mock tests |
| 11 | Targets: only the `targets` entry changes | PASS | `tests/stats.rs` `targets_set_keeps_comments_unknown_keys_and_order` (trailing comment, block style, missing line, unknown keys), `format.rs` tests, `project.svelte.test.ts` (queued and merged edits), `targets.spec.ts` |
| 12 | Show/hide targets | PASS | `targets.spec.ts`, `focus.spec.ts` |
| 13 | Focus mode enter/exit | PASS | `focus.spec.ts`, smoke focus step. Ctrl+. and Ctrl+\\ are now ignored while Settings is open. |
| 14 | Dimming plus ≥ 4.5:1 | PASS | `tokens.test.ts`. `focus.spec.ts` now measures the contrast: canvas-composited over `--bg` and over the glow peak, both themes. axe also runs with the glow off, and the dimmed lines must come back as *passes*, not as *incomplete*. |
| 15 | Focus whisper | PASS | `focus.spec.ts` checks the `--ink-3` colour (probe), 12 px and a 1 px `.bar`. The no-target case reads `N this session` with no bar. |
| 16 | Frame strips, reduced motion | PASS | `visual.spec.ts` › motion. The reduced-motion control now uses the caret-filtered probe, starts quiet, and sees the transitions for Ctrl+., Esc and Ctrl+\\ separately. |
| 17 | Tokens | PASS | `tokens.test.ts` |
| 18 | Theme follows OS/override, CodeMirror too | PASS | `settings.spec.ts` now reads `.cm-editor[data-theme]`, which only the theme compartment sets. Also covered by `setup.test.ts`. |
| 19 | Bundled fonts, same-origin | PASS | `fonts.spec.ts` |
| 20 | Icon sprite | PASS | Vitest |
| 21 | Frameless title bar | PASS / MANUAL-PENDING | Vitest, smoke title-bar step. Drag, double-click and edge resize still need a manual check on Windows and WSLg. |
| 22 | i18n everywhere, lint | PASS | `check-m1.sh` i18n lint, key parity tests |
| 23 | Language live and persisted | PASS | `settings.spec.ts`. New: the editor's aria-label ("Teks naskah") and the ⁂ name ("Jeda adegan") switch live as well. |
| 24 | Settings sheet | PASS | `settings.spec.ts`, `focus.spec.ts` (Esc closes the sheet wherever focus is; the Focus and Close project buttons are inert behind the modal) |
| 25 | Baselines | PASS | Rebaselined on purpose (all 9). The tolerance is now `maxDiffPixels: 24, threshold: 0.1`, and the M1b shots also assert in the DOM what they are meant to show. |
| 26 | Gates | PASS | See above. |
| 27 | Design review and dogfooding | MANUAL-PENDING | `docs/reviews/M1b-design-review.md` has no ⚠️ items. The UI changes in this round are small: the drawer is clipped, two buttons are inert behind the modal, and the caret keeps scroll margins. The user still needs to dogfood the Windows exe. |

## What was fixed

**Rust core**
- **Tag lists can no longer lock a project out.** `TagEntry` is read leniently with a hand-written visitor:
  - any scalar becomes its text;
  - `kalem.yaml` is read with YAML 1.2 booleans (`strict_booleans`), so `Yes`, `no` and `y` stay text;
  - `~` items, entries without an id and nested lists are skipped and logged;
  - a tag list that isn't a list becomes empty;
  - unknown keys inside `{…}` are kept (`extra`).
- **`targets_set` only touches the `targets:` entry.**
  - `TargetsFile` keeps unknown keys (`extra`).
  - A trailing `# comment` survives.
  - A block-style entry becomes one line.
  - A missing entry is inserted after `lang`/`title`/`id`/`format`.
  - The result must parse back to the intended config. Only if it doesn't is the file fully rewritten (logged).
- **Stats rows are no longer lost.**
  - A failed append re-queues its rows (`Session::requeue`). They still count in `midnight` and go out with the next append.
  - On close, the append is retried with the save backoff.
  - The header is written when the file is missing *or empty*.
  - A torn last line gets a newline first.
  - The mock matches all of this, and its CSV reader now skips malformed lines the way `Row::parse` does.
- **Label ▸ on a folder edits one line of `_folder.yaml`.** It reuses the line editor, now split out as `frontmatter::set_yaml_scalar`, so comments and a block `order:` survive.

**Mock**
- `mock-counts.ts` is now a 1:1 port of `core/counts.rs`. Decided and documented: an unclosed `<!--` stays text and counts.

**Frontend**
- **Targets edits can't overwrite each other.** `project.setTargets(patch)` queues its calls, and each patch is merged onto the targets the previous call returned. Settings sends patches.
- **Focus mode:** the caret line stays at 22–72 % of the scroller (`EditorView.scrollMargins` in the focus compartment).
- **Desk:** a ≥ 96 px bottom margin keeps the line being typed off the meter.
- **Settings modal:** while it is open, Ctrl+. and Ctrl+\\ do nothing, Esc closes it wherever focus is, and Focus and Close project are `inert`.
- **Menus:** the status chip and the binder ⋯ close their menu when clicked again. The opener is no longer counted as "outside".
- **Editor strings follow a live language switch.** They live in a `strings` compartment: the content aria-label plus an `editorLocale` facet, and `live` rebuilds when that facet changes.
- **Status and label ids match regardless of case and spaces in the UI** (`Draft` → `draft`). The file is not rewritten.
- **The drawer is `overflow: clip`.** Focusing a row scrolled the 300 px sheet 1 px sideways inside its 299 px box. Under load this made the binder baselines flake, and mid-fold it could shift further.

**Tests:** all the test findings (tests-1, 2, 4, 6, 7, 8, 9, 10) are addressed as described in the table. Rejected tests-5 was left as is: the verifier's reasoning holds.

## Known issues

- An f64 status id loses its formatting (`1.50` → `1.5`), because serde-saphyr infers the type. This is only possible from a hand-edited `kalem.yaml`. It is harmless: the id simply doesn't match.
- `append_rows` reads the device CSV before each append to check the last byte. That costs one read per active minute. It is fine at realistic sizes (a year of writing is a few MB); a cached "tail checked" flag would remove it.
- Rows re-queued on close are lost if every retry fails (about 2 s of backoff). This is logged.
- The mock has no append-failure injection, so re-queueing is covered by Rust tests only.
- Pending: the IME/CJK manual checklist (deferred with CJK, per Decisions) and the WebKitGTK perf overlay.

## Manual steps for the human

1. Dogfood `kalem.exe` (`scripts/run-win.sh release`). Write in focus mode at the end of a long scene: the line should stay in the lit band. Try Ctrl+, followed by Ctrl+. (nothing should happen), Status ▸ / Label ▸ on a chapter, and the Settings unit toggle right after typing a target.
2. Windows and WSLg: drag the title bar, double-click it to maximise, and resize from the edges (DoD #21).
3. WebKitGTK (`scripts/dev-wslg.sh`): with the Ctrl+Alt+P overlay, p95 should be < 16 ms while typing (DoD #4).
