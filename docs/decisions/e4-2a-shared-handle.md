# E4 2a: one shared handle, and no large read under the lock

Commit `a761e68` on `main`. Goal: the driver syncs the app's own project
(`docs/sync-e4.md` D1.2), and autosave waits at most 100 ms on anything
it can measure (K L1, ship-bar items B2 and U-new-3).

## What was decided

`FolderLocal` holds the app's `Arc<Shared>`, and `Driver::open` with
`open_split` take it. `open_synced` seeds the open book's opaque set and
ident paths. Scan events go through `Shared::emit`. A dropped folder
local unhooks only its own hooks through `disk_unsubscribe_if`, matched
by `Arc::ptr_eq`, so an older driver's drop never silences a newer one.
Tests open through `open_at` and its siblings, which keep the book as
the driver's last field so the folder local drops first.

Large reads leave the lock. A file over 1 MiB reads with the project
lock released: stat before, read, then stat after plus
`SelfWrites::written_since`, with one retry. Files at or under 1 MiB
read under the lock as before, so L5 and the stats CSV keep their
behaviour. The push read (`sync_read`) takes the same path. The scan
gains a `(size, mtime)` cache in `FolderLocal`: an entry is trusted only
once its mtime is over 3 s older than the stat that saw it, with an
injectable clock in tests. Eviction runs on watcher change (folder paths
evict everything under them), on applied and read paths, and on a dead
hook.

Apply takes the history lock for the batch and the project lock per op,
with the per-hold emit-silence flag set per hold. A command waiting on
the lock goes first between two ops (`Shared::waiters`, a bounded
yield): without the handoff the batch won every relock. A stash cycle
runs in one hold, inner cycles get their own, and a failed stash-in ends
the hold only when no other stash is out. A failed stash-out drops the
stash node. `Inner::applying` makes a binder command, or a doc command
on a folder, re-read the disk first (`Project::run_on`), since only docs
stay in step between ops. `BatchGuard` clears `applying` and marks the
store stale on unwind. A close between ops answers the rest `Locked`,
keeps the unioned opaque set, and sends no events. The batch's events
diff the first hold's store against the final one, so a rescan between
ops cannot swallow a `DocRemoved` or `DocModified`.

A large `Write` works in two holds. Hold A checks the paths, stats the
target, and makes missing parents. Then, with no lock held, the target
is hashed, the expectation checked, and the bytes written to a unique
temp file ("<name>.<pid><nonce>.kalem-tmp"). Hold B re-checks the target
(an exact probe at or under 1 MiB, stat plus `written_since` above, a
failed stat reads as `Stale`) and renames the temp file in. Hold B never
reads a large target. A failed folder fsync after the rename still
answers `Done`. `deletable` checks size before hashing.

Where the cited fields live: `Shared` with `Shared::waiters` (an
`AtomicUsize`) and the `between_listings` seam are in
`core/project/history.rs`; `Inner::applying` is in
`core/project/mod.rs`, read in `Project::run_on`; `BatchGuard` and
`QuietGuard` are in `core/project/syncapply/apply.rs`; the 1 MiB
threshold is the const `RENAME_HASH_MAX`; the 3 s window is `RACY` with
`outside_racy` in `core/project/syncapply/scan.rs`.

The locking rules an agent must keep (plan.md "biggest risks"): nothing
under `Inner` takes `store()`; `FolderLocal::Drop` never runs under the
queue lock; the `between_ops` closures never call history-taking
commands, since the history `Mutex` is not re-entrant.

## Alternatives rejected

- `parking_lot`'s `unlock_fair` for the waiter handoff: refused because
  making it direct touches `Cargo.toml`, a build path, for what 30 lines
  of hand-rolled handoff do.
- A new `LocalError` for ops cut by close: refused because `Failed`
  with `Locked` needs no engine change, and a cut batch is an I4-clean
  prefix by construction.
- Refusing paths under `.kalem/` in `doc_write` instead of the
  stash-cycle hold: refused because it needs a new error the editor must
  handle.
- Deferring watcher and retry rescans until the closing hold (plan Q5):
  refused by Fable's review, because it fixes neither the binder command
  writing from a stale store (H1) nor the missed `DocModified` (H2).
  `Inner::applying` makes binder and folder commands rescan first
  instead, and the batch's events diff a first-hold snapshot.
- A `Book` struct for the test seam: replaced by a `cfg(test)` book field
  as the driver's last field, which orders the drops with no new type.

## User calls

No user Q in 2a beyond U-new-3 (user, 2026-11-12: fix the autosave
stall in 2a, per `docs/sync-e4.md`). Plan Q1 through Q8 (in
`e4-2a/plan.md`) were settled by review, not by the user: the verdicts
are Fable's in `e4-2a/fable-review.md`, accepted by Claude in
`e4-2a/plan-amendments.md` (inferred, not quoted). Q1 (the helper plus
a `cfg(sync)` arm that answers unbound until 2b): agree. Q2
(`Failed` with `Locked` for the rest, drop order with a `debug_assert` for
the close race): agree, with three additions (skip emits when closed,
keep the unioned opaque set on a cut batch, arm `StaleGuard` after the
closed check). Q3 (per op, except a stash cycle runs in one hold):
agree. Q4 (hand-rolled handoff over `parking_lot`): differ on waiting
for the measurement; the handoff is built at once. Q5 (deferring
rescans with an `applying` flag): differ; no deferral. The flag instead
makes a binder command, or a doc command on a folder, rescan first
(`run_on`); a doc command on a doc does not. Q6 (the 5 s TTL tradeoff
for renames): agree, and record that the editor's watcher misses it too.
Q7 (large Rename and Remove probes): agree conditionally; the probes
were deferred to L13. Q8 (re-ask U-new-3 if reconcile alone reddens
T2): moot, T2 stayed green.

## Invariants and pins

- Over 1 MiB, no read holds the lock; at or under, reads stay under it.
  Pinned by the timing tests T1 (scan over a 200 MB file: 419 ms down to
  0.3–0.4 ms), T2 (500-op batch: 106 ms down to 0.8–44.6 ms), and T3 (one
  200 MB `Write`: 263 ms down to 0.3 ms creating, and 0.5–2.0 ms
  replacing), each marked `ignore` with a `timing:` reason and run alone:
  `autosave_waits_at_most_100ms_while_a_scan_reads_200mb`,
  `autosave_waits_at_most_100ms_while_a_500_op_batch_applies`, and
  `autosave_waits_at_most_100ms_while_one_200mb_write_applies` (in
  `core/project/syncapply/timing_tests.rs`). Follow-up `37568ac`: the
  T1 and T3 setups sync their 200 MB file before measuring, after two
  gate reds from writeback stalls; the budget is unchanged.
- `written_since` errs safe: `since` at or before the prune watermark
  answers true. Pinned by
  `written_since_reads_records_and_the_prune_watermark` (`core/watch.rs`).
  The scan cache's 3 s racy window is pinned by
  `the_scan_cache_rereads_a_racy_or_changed_or_evicted_file`, whose clock
  is pinned.
- Mid-batch rescans lose no events. Pinned by
  `a_move_during_the_scan_never_tears_the_view` (via the
  `between_listings` seam),
  `an_id_changing_write_is_announced_after_a_binder_command_rescanned`,
  `a_doc_the_batch_wrote_and_the_writer_moved_is_announced_modified`,
  `a_folder_command_mid_batch_reads_the_moved_folder_file`,
  `a_cycle_nested_after_a_failed_stash_in_still_runs_in_one_hold`,
  `a_failed_stash_in_with_another_outstanding_keeps_the_hold`, and
  `a_large_target_changed_between_the_holds_is_stale` (all in
  `core/project/syncapply/interleave_tests.rs`).
- Hold B never reads a large target, and a failed stat reads as `Stale`.
  Pinned by the hold-B large-read test (red with the probe neutered);
  the failed-stat arm has no pin, which the commit message admits.
- Unhooking is per-owner. Pinned by
  `a_dropped_folder_local_unhooks_only_its_own_hooks` (`sync/local.rs`),
  red with `Drop` neutered.
- L1 closed with the numbers above; new rows L8 through L14 recorded in
  `docs/sync-e2-known-issues.md`. The engine crate is untouched, so the
  grid cannot move.

## Unchecked

The timing numbers, the grid counts, and the "red with its code
neutered" claims match the commit message; nothing was re-run for this
record.
