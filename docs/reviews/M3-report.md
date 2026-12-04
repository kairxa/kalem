# M3 report: history, compare, restore, writing stats, search and replace, sync conflicts

Final state after the review fixes (31 confirmed findings, 0 rejected). Every [auto] item below ran in the final gates on 2026-10-22:

- `scripts/check-m1.sh` (full): **RESULT: PASS**, 14/14 steps.
  - cargo test: 292 passed (8 new in `core/tests/history_store.rs`, plus new cases in `conflicts.rs`, `search.rs`, `history.rs`, `stats.rs`).
  - Vitest: 554 passed.
  - Playwright chromium + review: 291 passed. The `guard.spec` ✘ lines are its expected failures.
  - perf: 3 passed (focus mode keydown→frame p95 5.0 ms on the 60 KB scene).
  - `no openssl`, build-win, the exe + setup check and xbuild-spike all passed.
- `e2e/real/run-smoke.sh --launch` (= `scripts/run-win.sh release --cdp` with `KALEM_CHECKPOINT_IDLE_SECS=3`, then the smoke) against the final exe: **RESULT: PASS (30/30 steps)**. The smoke's last step closes the app (`kalem.exe` exit checked); nothing was left running.

## DoD table (ARCHITECTURE §12 M3)

| # | Item | Result | Evidence |
|---|---|---|---|
| 1 | History location: per-device store in synced folders, `.git` otherwise | PASS (auto + real) | `core/tests/history.rs` location tests; new `history_store.rs` `a_copied_project_gets_its_own_store_and_a_moved_one_keeps_its_store`; mock `mock-history.test.ts` › location. Real: "M3 #1: history location…" (plain `<project>\.git`; synced store under `%LOCALAPPDATA%\ink.kalem\profiles\dev\repos\`, no `.git` in the project) |
| 2 | Checkpoints: idle, interval, close, blur; trailers | PASS (auto + real) | `history.rs` checkpoint tests; mock Vitest. Real: "M3 #2: idle checkpoint" and the new "M3 #2: the exit made a close checkpoint holding the last typed line" (reads `Kalem-Reason: close` and the scene's blob from `<project>\.git`) |
| 3 | Never block typing | PASS | `a_running_checkpoint_never_blocks_doc_write`; new `a_replace_never_applies_offsets_found_in_other_text` (typing lands while the `before_replace` checkpoint runs) |
| 4 | Format safety | PASS | `bytes_are_kept_exactly_and_ignored_files_never_committed`; new `a_file_that_outgrows_history_is_never_overwritten_or_removed_by_a_restore`, `a_project_restore_skips_files_history_does_not_hold_as_they_are` |
| 5 | History is append-only | PASS | `history_only_grows` proptest now 32 cases and includes `Op::Resolve` (mine / theirs / merged) |
| 6 | Snapshots + the snapshot sheet | PASS | `snapshots_are_versions_with_tags`; `history.spec.ts` › snapshots, and new "Ctrl+Shift+S works in focus mode" |
| 7 | History view (grouping, folding, refresh, no git words) | PASS | `history.spec.ts` › the History view; the git scan is now case-insensitive (HEAD/SHA exact) and covers toasts; Vitest `stores/history.test.ts` (fold keys stable when a version joins a run) |
| 8 | Scene versions and project counts | PASS | `scene_versions_follow_renames_and_moves`; new `a_scene_cannot_be_restored_to_a_version_from_before_it_existed` (`Version.absent`); mock parity |
| 9 | **Exit test:** JA char diff, `diff.json` | PASS | `core/tests/diff.rs`, `src/dev/mock-diff.test.ts` |
| 10 | Compare view | PASS | `history.spec.ts` › compare (JA case `雨が[+駅の]ホームの屋根を[+静かに]叩いた。`). Side by side now renders paragraph rows that start at the same height in two equal columns (`history-side.png` re-baselined) |
| 11 | **Exit test:** restore creates a new commit | PASS | `restoring_a_scene_…`, `restoring_the_project_and_back_is_byte_identical`; new `a_failed_project_restore_puts_files_back_into_the_folders_it_emptied` |
| 12 | Restore with the editor open | PASS (auto + real) | `history.spec.ts` › restore now types with `typeLate` after the version is chosen, so the restore's own flush must write it (doc_write before history_restore; the checkpoint holds it); new review-fix tests (a removed scene closes without save/recovery; restore offered only when the scene existed; the fold stays open). Vitest: rebase of typing during the call, `rewriting()` holds autosave, `dropGone`. Real: "M3 #12 … restore it from the History view" |
| 13 | `stats_series` | PASS | `core/tests/stats.rs` (the flushed-row case now asserts equality, so a double count fails); `stats.json` gains "a rotated file is the same device"; new `the_stats_csv_rotates_and_stays_one_device` |
| 14 | Writing tab | PASS | `e2e/app/stats.spec.ts` |
| 15 | Search/replace contract | PASS | `core/tests/search.rs`, `mock-search.test.ts` |
| 16 | **Exit test:** replace takes a checkpoint first | PASS (auto + real) | `replace_takes_its_checkpoint_first_even_when_a_write_fails`; the replan race test; real "M3 #16" |
| 17 | Search panel | PASS | `search.spec.ts`: Replace all now uses `typeLate` (doc_write before replace_apply), plus new tests: Undo withdrawn/refused, empty replacement, hits after an edit, Esc from History, truncated confirmation (seed `perf`) |
| 18 | **Exit test:** conflict copies open the compare view | PASS (auto + real) | `core/tests/conflicts.rs` (OneDrive only under OneDrive, never the writer's own files; new `onedrive_names_outside_onedrive_are_not_conflicts`), `conflicts.json` +3 cases, mock Vitest, `conflicts.spec.ts`. Real "M3 #18" |
| 19 | Resolving | PASS | `conflicts.rs` (Keep mine → `.kalem/recovery/`; new `a_copy_follows_its_scene_through_a_rename_and_never_hits_another`, `folder_and_collections_copies_resolve`); mock Vitest same cases; `conflicts.spec.ts` (Keep mine asks first) |
| 20 | i18n en/id, no git words | PASS | i18n lint, `i18n.test.ts`; 8 new keys in both locales |
| 21 | axe, keyboard | PASS | `visual.spec.ts` axe set (conflict view and merge editor re-run with the new rows and the Keep-mine question); confirms focus their answer, Esc takes it back |
| 22 | Motion + reduced motion | PASS | strips `drawer-swap`, `compare-in`; the reduced-motion control now runs Ctrl+Shift+F and choosing a version with the same probe and sees `.drawer-in` / `section.compare` animating, so the M3 zero is meaningful |
| 23 | Screenshot baselines | PASS | re-baselined on purpose: `history-side.png` (paragraph rows, equal columns), `conflict.png` (rows + "+N −M"), `conflict-merge.png` (equal columns, ruled lede); each opened and checked |
| 24 | Gates + real smoke | PASS | `check-m1.sh` RESULT: PASS; smoke 30/30, `smoke-history.png`, `smoke-conflict.png` (opened) |
| 25 | Design review + dogfooding | MANUAL-PENDING | `docs/reviews/M3-design-review.md` predates these fixes; the changed views (side by side, conflict view) were checked by eye in the new baselines but a fresh `kalem-design-review` pass and the WebKitGTK / Windows dogfooding are for the human |

## What was fixed

**Storage (the "don't fill storage" concern)**
- `core/git.rs`: loose objects are packed (incremental `PackBuilder`) past 1000 objects or 32 MB, checked by the history worker every 10 min; a loose file is removed only after the store finds it in the new pack. Before, libgit2 never packed and every version wrote loose zlib files.
- Stats CSV rotates past 256 KiB to `<device>.<YYYYMMDD-HHMM>.csv`. Every version holds the CSV, so one ever-growing file made history grow with the square of time (the review measured ~550 MB of loose blobs a year). `devices` now counts devices, not files (Rust, mock, `stats.json`).
- A file that grows past 20 MB leaves the index instead of keeping its stale blob.
- `e2e/real/run-smoke.sh` prunes `%TEMP%\kalem-smoke-*` older than a day and orphaned smoke stores; `smoke.mjs` removes its per-device store even when `history_status` never answered.

**History correctness**
- A project restore only overwrites or removes files whose disk bytes equal the newest version's blob (a 25 MB cover, an ignored or changed file is left alone); folders are pruned only after every write and removal succeeded, and the roll-back recreates parent folders.
- A scene can't be restored to a version from before it existed (`not_found`; `Version.absent` marks those rows; the UI shows "This scene didn't exist yet in this version." and no restore button).
- Stale `index.lock` / `refs/**.lock` (older than 30 s) are cleared on open and when a commit hits one; a live one fails with `io` and `history_status.error` (shown as a quiet note in History) until a version is made again.
- A copied project (same id, the original folder still there) gets its own store `<id>-<path hash>.git`; a moved project keeps its store. Opening a store whose old work tree is gone no longer fails (its config is fixed before libgit2 opens it).
- Store errors never reach the UI in git's words or with an object id (`io` "the history could not be read or written", `not_found` "that version").

**Search and replace**
- `replace_apply` plans again under the project lock after its checkpoint (the old offsets corrupted words, or panicked on Japanese text).
- Undo is a whole-project restore offered only while nothing changed: it is withdrawn when the panel closes or another version arrives, and checked against `history_status` after a flush on click.
- Empty replacements work (replace mode starts in the replace field); a truncated list's confirmation claims no count; results re-run when a listed scene is saved; a hit in a scene with unsaved typing is searched again before it opens; the confirm button takes focus; Esc outside Write gives the keys to the view on screen; a "skipped" note when matches changed.

**Sync conflicts**
- OneDrive's loose pattern applies only under a OneDrive folder and only to Kalem's own files (`report-FINAL.pdf` stays the writer's).
- Keep mine asks first and moves the copy to `.kalem/recovery/` (also when theirs has nothing to write to): the other device's text is in no version.
- The sidecar stores the original's id; listing and resolving follow renames/moves and never write into another scene that took the old path.
- The conflict view shows "+N −M", aligns mine/theirs paragraph by paragraph in equal columns and scrolls the first change into view.

**Editor safety**
- `editorSession.rewriting()`: flush, then hold autosave while Rust rewrites files (a save with the old base would otherwise land as a conflict and undo the rewrite). `applyChanges` rebases typing that arrived during the call onto the new body (one undo step) and keeps it dirty. After a project restore, buffers of removed scenes close without a save (typing since goes to recovery).
- History folds are keyed by their oldest version, and a refresh re-opens the selected version's fold.
- Ctrl+Shift+S works in focus mode.

**Tests**
- New `typeLate` helper; the flush-first checks for restore, resolve and Replace all are no longer vacuous. Proptest covers resolutions; the stats double-count check asserts equality; YAML conflict resolves (`_folder.yaml`, `collections.yaml`) are covered in Rust, mock and Playwright; the git-word scan is case-insensitive and includes toasts; the reduced-motion control covers the M3 triggers; the smoke checks the exit `close` checkpoint.

## Deviations (for the orchestrator)

- ARCHITECTURE §7 said "No PackBuilder code"; storage safety needed it. §7, §4 and the contract were updated (incremental packs only; "Compact"/full repack stays deferred).
- On-disk format addition: rotated stats files `<device>.<YYYYMMDD-HHMM>.csv`. The mock never rotates (its files stay tiny); the shared `devices` rule is in both.
- Contract changes: Keep mine keeps the copy in `.kalem/recovery/`; sidecar gains `id`; `Version.absent` (ts-rs type regenerated); `history_status.error` may be set while `enabled`; OneDrive detection gated.
- New selectors: `conflict-keep-mine-confirm`, `conflict-summary`, `restore-absent`, `history-store-trouble`. New mock control `mock.oneDrive(page, on)` / `MockConfig.oneDrive`. New core API `Project::open_env` (env injection for OneDrive), `Disk.onedrive`, `Project::history_pack_now` (tests/diagnostics), `Shared::maintain`.
- No new dependencies.

## Known issues

- A single-scene restore doesn't check the scene's disk bytes against the checkpoint (the project restore does); the window is the few ms between the checkpoint and the write, and the frontend holds autosave around it.
- Incremental packs accumulate (one per ~1000 objects); consolidating them is the deferred "Compact".
- Right after a crash, a restart within 30 s still sees the dead process's lock as live: versions fail (with the History note) until it ages, then the next checkpoint clears it.
- A copy is recognised by `core.worktree`; if the original's `kalem.yaml` can't be read when the copy opens, the copy shares the store (the old behaviour).
- 💡8/💡9 from the design review stay open for M4 (U+2192 in replace rows; the Contents ↔ Search double exposure).

## Manual steps for the human

1. Run `kalem-design-review` on fresh shots (`bun run e2e --project=review`) for the changed views: side by side compare, the conflict view and its Keep-mine question, the History note.
2. Dogfood on Windows: a Syncthing/Dropbox copy → Keep mine (the copy should appear in `.kalem/recovery/`), a Replace all + Undo, a project restore with a new scene open.
3. Under WebKitGTK (`scripts/dev-wslg.sh`): History, compare and search should feel instant on the sample.
