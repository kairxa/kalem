# E4 2b-1: the sync store, the device-file owner, the keyless seed, and `before_sync`

Commits `2910f68` (job L10, precursor) and `84ad62c` on `main` (built
on branch `e4-2b`). Goal: the store and owner of `docs/sync-e4.md` D1.3
and D1.4, the engine edits 2b needs, and the sync batch's checkpoint
reason. 2b-1 and 2b-2 shared one gate with L10.

## What was decided

L10 first (Fable H4). Since 2a the scan ran on the app's shared handle
and took the project lock per directory, so a Kalem move or trash
landing between two listings could show its file at both paths, or at
neither, in a view that says `complete`. The fix keeps every rule and
changes only the locking: the walk lists every directory under one hold
and collects the files, then reads them as before (small files in brief
holds, large ones with the lock released). Listings are cheap, and T1's
scan still waits at most 0.4 ms for `doc_read`.

The engine gains two edits in one grid run. `opaque_set_keyless` seeds a
bound book whose keys are missing (signed out, offline, the keychain
refused) from its state file alone: without keys every `applying`
record counts, a superset in the safe direction. The synced copy's
id-less files stay held, and a brand-new id-less file gets an id, as in
any seeded open. D2.9 says so now. `DeviceState::hosted_device_id`
carries the server's id for this install (E3 D3.6), written as
`hostedDeviceId` only when set, so existing files stay byte-identical;
a non-string or empty one refuses the file.

`sync/store.rs` holds `SyncPaths` (the E2 §3 layout under app data,
profiled like the History repos; an account or vault id that cannot be
one path component is refused), the vault and device files (each through
`write_atomic`, one writer thread per file; a torn file reads as
`Corrupt`, never a crash; errors carry no path, since a path names the
account and the vault), `DeviceOwner` (the one in-memory owner of
`device.json`), and `Bindings` (D1.9, canonical root to vault, project
id, and an `off` flag, so turning Sync off keeps the entry and the next
open still seeds). Pins and notices files wait for 2c, which uses them.

`DeviceOwner` keeps five rules: the floor only rises; today's block of
200 writes before an account's first request, and another block when the
count is within 50; the file writes first and the governor rises after,
so while a block writes the governor still holds the old bound; a block
that is not saved holds the governor at what the file covers, so no
request goes out that the disk does not count; a new UTC day starts a
fresh block, and a launch resumes today's. The constants are
`RESERVE_BLOCK` (200) and `RESERVE_MARGIN` (50) in `sync/store.rs`.

`before_sync` (U-new-6) is the sync batch's checkpoint reason, with the
AI apply keeping `before_apply`.

## Alternatives rejected

- Leaving the per-directory scan walk: checked first (a torn view could
  do no harm: a vanish needs two complete scans in a row per
  `vanish_candidates`, and the move's own `Changed` events arm a healing
  scan; both paths: the entry's path holds, and the other copy plans
  nothing), then closed anyway with no rule change, because a view that
  says `complete` should be complete.
- An `opaque_set` taking `Option<&VaultKeys>`: the standalone
  `opaque_set_keyless` won. Both wrap `opaque_set_of` in
  `plan/opaque.rs`; the amendments allowed either shape, so no reason
  beyond the shape is recorded.
- Caching the project key in the keychain: deferred as a question for
  later, not 2b.
- A launch-time stale-day check in the owner: removed after it stayed
  green, because the governor already ignores a stale day.

## User calls

- Q14 (user, 2026-11-14): approved. `history.reason.before_sync` reads
  "before syncing" in English, and "sebelum menyinkronkan" in
  Indonesian. Only the product name "Sync" stays untranslated.
- M1/Q10 (user, 2026-11-14): the keyless seed. A bound book opens seeded
  from its state file alone, with no keychain, no network, and no hold
  flag in `Project::open`. "Waiting for keys" is a driver state only.
- Q6 (plan): the hosted device id lives in `device.json`, emitted only
  when set. Accepted as built (inferred from the amendments, not quoted
  from a user message).

## Invariants and pins

- The walk never interleaves a Kalem move between listings. Pinned by
  `a_move_during_the_scan_never_tears_the_view`
  (`core/project/syncapply/interleave_tests.rs`), which uses the
  `between_listings` seam to start a `node_move` after the scene's
  folder or its target lists; the view shows the scene at exactly one
  path; red 10 of 10 with the per-folder lock back.
- Grid byte-identical to baseline (2176 cells, 1593 clean, all converged).
- Each owner rule goes red with its code neutered: the floor's max, the
  hold on a failed write, the day rollover, the margin, and
  write-then-raise. Twelve store tests in all, plus the keyless set
  against the keyed one, the hosted id round trip
  (`the_hosted_device_id_is_kept_with_the_counters` in
  `sync/store_tests.rs`), and the History label in both languages.

## Unchecked

The grid counts and the "red with its code neutered" claims match the
commit messages; nothing was re-run for this record.
