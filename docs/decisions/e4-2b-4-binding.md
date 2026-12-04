# E4 2b-4: binding, turn on and join, Get a book, the audit, and two profiles

Commit `e6f0d6a` on `main` (built on branch `e4-2b`). Goal: row 2b's
done-when, the last part of commit 2b.

## What was decided

The bound open (M1): a bound root, looked up by its canonical path
across this device's bindings with the current account's entry first,
opens seeded from its state file alone (`opaque_set_keyless` plus
`ident_paths`), with no keychain and no network. The worker reads
`k/project` on its own door; until then the book shows `keys: waiting`.
A book switched off still opens seeded but never drives. A lookup that
cannot decide (an unreadable or newer-format bindings file) never falls
back to the plain open: store reads retry briefly, and past that the
book opens seeded from the union of every state file on the device, as
a synced book, and never drives. Where the union would be incomplete,
or the book's own state file does not read, the open is refused with an
error that names no path: nothing is adopted, and nothing changes. A
book bound with no state file writes no missing `_folder.yaml` until
its first settled round, so a scene made on a fresh download asks
nothing. First sync runs while this device holds no state file for the
vault, or while a saved first-sync pause stands, so an answer given
after a restart is kept. A failed same-root reopen drives the
still-open book again.

Turn on and join (M7, D1.9): `sync_enable` first looks for a synced copy
with the book's project id. On a hit it asks `join_existing` and mints
nothing; `join` binds the found vault and answers `reopen`, so the page
reopens the book through the seeded open. With no copy found it mints
the vault (one retry on a 412), then binds, then drives. Before a join
or a download binds a vault, every other binding to it on this device is
checked: a folder that still holds the book refuses (`elsewhere`);
otherwise the stale binding goes, and the old state moves aside to
"<rpid>.json.retired-<millis>", never deleted, so the new folder runs a
true first sync. `sync_disable` sets `off` and keeps the entry and the
state, closing every driver at that root. A book driven in one binding
and given another closes its old driver with its last round. A new vault
gets the first-day allowance for its first upload. A second turn-on
before the page's reopen answers `reopen` again, and a vault cannot be
claimed while a driver on it still runs.

Get a book from Sync (D1.14, M8): `sync_fetch_book` answers at once. The
worker checks that the folder is new or empty, reads `k/project`, fetches
the vault's `kalem.yaml` through a request it admits and reports by
hand, checks the id against the sealed one, checks the folder again, and
writes with `create_new`, binds, and sets the fetch state to ready. The
caller then opens the book. The book handle maps to an `rpid` only in
Rust.

The audit (`docs/sync-e4-audit.md`): every driver-level call named with
its class, with a source check that every worker request passes an
admitting door. Every shared log line a sync scan or batch reaches is
masked in a synced book: paths show by a per-process salted tag, errors
by kind, and the Codex warnings by count. Git errors log their class and
code only, in every book. The canary carries markers in folder names
too. `folder_holds` has three answers, so an unreadable `kalem.yaml`
refuses instead of unbinding; the folder-file hold sets only for a
binding that is on, ends when the worker stops driving the book, and
survives a restart through a `settled` mark in the binding.

Two profiles (D5.1), over the hosted fake: A turns Sync on and syncs. B
has no folder, downloads the book, opens it as the page would, and
matches A byte for byte with no question. B's token sends no mutating
request of any kind, B adopts nothing, and no conflict copy or kept file
exists. An edit on A then reaches B with no hint sent. A scene made on B
before its first round ends asks nothing, and both devices end with both
scenes.

Round-2 fixes the first draft left out: an unreadable current-account
bindings file fails a turn-on; the folder-file hold's refusal is a
`busy` with fixed words; trash and restore under the hold complete,
keeping the folder's front in memory; a drain waits for every vault on
its handle. Where things live: `folder_holds` and its `Holds` enum
(`Yes`, `No`, `Unknown`) are in `sync/worker.rs`; `Binding.settled` and
`Binding.off` are in `sync/store.rs`, with the retire helper.

## Alternatives rejected

- Falling back to the plain open on an undecidable lookup: refused; the
  union-seeded open (or refusal) never lets an unbound driver adopt.
- Deleting the retired state: refused; it moves aside with a timestamp,
  so the new folder's first sync is true and nothing is lost.
- A second vault with the same project id: refused; discovery runs
  first, and a hit joins instead of minting.
- Binding plus opening in one step for downloads: refused; the fetch
  sets ready, and the caller opens, so the seeded open stays the one
  path.

## User calls

- M1 (user, 2026-11-14): the bound open seeds from the state file alone,
  as in 2b-1's Q10. Confirmed for the worker path.
- First-sync edge cases: ruled by Fable (first-sync questions 1 and 2),
  including the no-`_folder.yaml` rule. L15 (the first rename after a
  download asks) was owed at `e6f0d6a`. It closed at `ca93b4a` with
  Fable's memory-only `first_sync_settled` set; see
  `e4-l15-first-cover.md`.

## Invariants and pins

- An undecidable lookup never adopts: pinned by the union and refusal
  tests
  (`an_undecided_lookup_opens_held_and_does_not_drive`,
  `an_unlisting_store_refuses_the_open`,
  `an_unreadable_state_file_refuses_the_open`, all in
  `sync/bind_tests.rs`), each red with its fix neutered. The
  driver-level admit rule is pinned by
  `every_worker_request_passes_an_admitting_door` and
  `the_download_get_is_admitted_and_reported_by_hand` (also in
  `sync/bind_tests.rs`).
- A download converges byte for byte with no question, no mutating
  request, no adoption, and no conflict copy: pinned by the two-profile
  test
  `two_profiles_converge_and_b_with_no_folder_downloads_the_book`
  (`sync/hosted_fake/two_profile.rs`). The hosted-fake floor
  (`src-tauri/src/sync/hosted_fake/floor-count`, checked by the gate)
  rose to 73 at this commit; read the file for the current value.
- `tier2_idle_list_only` (`sync/tests.rs`) failed once in a parallel run
  and never reproduced in three parallel runs of the sync and core
  modules nor alone: recorded as an owed flake check, not an explained
  red.

## Unchecked

The salted path tags, the canary folder markers, the 412 mint retry,
and the first-day upload allowance match the commit; the code paths
were not re-read for this record.
