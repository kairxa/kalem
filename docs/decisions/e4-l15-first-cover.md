# E4 L15: the first rename after a download no longer asks

Commit `ca93b4a` on `main` (job branch `e4-l15`). Goal: after "Get a book
from Sync", the writer's own first rename must push without raising a
first-sync question.

## What was decided

The engine keeps a memory-only `first_sync_settled` set. During first sync, a
key whose only local file sits at its entry's path with the entry's
bytes, on a complete view with no unreadable file, is covered (filled at
each complete scan by `mark_settled_at_rest`, one pass per scan). The cover can
only end first sync, never plan a first-sync round. `maybe_plan` builds
the plan context with the cover only when no `Pause::FirstSync` stands;
if skipping the covered keys makes the first-sync plan a no-work plan,
first sync ends and the round plans normally. Otherwise that plan is
thrown away, and the round plans without the cover, exactly as before
L15. Once an ask stands, the cover is not consulted at all, so the
answer decides, and a restart cannot change the ask's count. The cover
applies to live entries only; a tomb entry is never covered, a same-id
file beside the download (S55 and S56, a locked duplicate) keeps the key
uncovered, and a scan with any unreadable in-scope file covers nothing
at all (it may be a same-key file the scan could not count). No
first-sync round ever runs with a key set aside. The cover is never
removed while the mode lasts, and it is memory-only, so a restart in
first sync with no ask starts empty.

What it gives up (recorded in the L15 row): the first rename still asks
when it lands in the same round as other first-sync work, such as a new
local file not yet pushed, a vault file not yet downloaded, or an answer
whose parts still wait. That is the old behaviour in a much narrower
window.

The grid moved four cells (2176 cells, 1596 clean against 1593 before,
all converged). Two were oracle gaps, closed by new excuses S711, S712,
and S713 (S711 and S712 on `192h`, S713 on `666l`), each tightened by a
skeptic so it still fires on its harmful variant (see
`docs/sync-oracle-excuses.md`). Two (`675h`, `168h`) are recorded as
known and harmless: the words are safe, and the devices converge. S712
also clears case-only folder respellings in six baseline cells, each
checked harmless from its dump (`133l` by its twin `133h`). The full
record is in `docs/sync-e2-known-issues.md` rows L15 and L16.

## Alternatives rejected

- The build at `99b587d` (a first-sync round running ungated with a
  covered key skipped, a "limbo round"): rejected after seven traced
  cells, each with an Opus skeptic, showed the skipped key's change
  waiting with no ask and no push. The synthesis (`trace-synthesis.md`
  §3) replaced it with the end-only rule, which keeps every round either
  the baseline's first-sync plan, a no-work round that ends the mode, or
  a normal-mode plan.
- `plan_key` for the covered key inside the round: rejected for this job
  (it drops a real ask and bypasses the bulk guard); recorded as the
  separate job that would close the remaining window.
- An eager no-work check with an extra round: rejected (it poses the S55
  ask inside the download round's drive, against the pins as written).
- Making a drive-bound hit an oracle finding: rejected for L15; the
  `DRIVE_BOUND_HITS` counter showed Standard 146 slow on both builds,
  not hung, with identical counts on `main` and L15. That spin is L16.

## User calls

No new user Q for L15. The fix shape is Fable's (first-sync ruling,
question 1), the end-only rule is the synthesis verdict, and the two
recorded cells are accepted as known and harmless by the reviewers. Two
method lessons are recorded: shrink a moved cell differentially, and
time the baseline before calling a hang.

## Invariants and pins

- The rename after a download pushes without asking; a same-key file
  beside a download still asks; a rename beside other first-sync work
  still asks; a standing ask keeps the cover out, and its count survives
  a restart. Pinned by the engine tests
  `a_first_rename_after_a_download_pushes_without_asking`,
  `a_same_key_file_beside_a_download_still_asks`,
  `a_first_rename_beside_other_first_sync_work_still_asks`,
  `a_covered_rename_joins_a_standing_ask_and_a_restart_keeps_its_count`,
  and `a_standing_first_sync_ask_keeps_the_cover_out`, plus the plan
  tests `first_sync_skips_a_covered_key_with_a_renamed_file` and
  `first_sync_never_skips_a_covered_key_with_a_tomb_entry`, and the
  designer's five fill guards
  (`a_locked_duplicate_beside_a_download_is_never_covered`,
  `an_unreadable_file_at_the_at_rest_scan_covers_nothing`,
  `an_incomplete_view_covers_nothing`,
  `a_fold_equal_respelling_is_at_rest_only_on_a_folding_disk`,
  `a_covered_key_stays_covered_through_an_edit_and_a_rename`).
  Every test went red with its rule neutered.
- Each excuse carries its pin and guard (see
  `docs/sync-oracle-excuses.md`).
- A `cfg(test)` record names every round where the cover ended first
  sync: `Engine::settled_ended` (filled by `log_settled_ended`), read by
  the sim into `World::cover_log` as (device, op, key), for tracing
  moved grid cells without shrinking. The engine prints nothing; a probe
  prints the log.

## Unchecked

The grid numbers, the six S712 baseline cells, and the "red with its
rule neutered" claims match the commit; the neuters were not reproduced
for this record.
