# E4 2c-1: the account store, registry, and thread

Commits `916fa64` (step 0, precursor) and `ae73549` on `main`. Goal: the
account lane (`docs/sync-e4.md` D1.1, D1.7 lane 3) with its own door,
running the token-only account commands.

## What was decided

Step 0 adds `crypto/wrap.rs` in the engine: it seals and opens the
`wrap-pw` and `wrap-rec` envelopes and the device label
(`seal_wrap_pw` with `open_wrap_pw`, `seal_wrap_rec` with
`open_wrap_rec`, `seal_device_label` with `open_device_label`, plus
`new_account_key` and `new_recovery`) per contract v0.10 §8.4, with the
contexts and meta built in the engine. 2c-1 wires it into the app; until
then only the tests use it. It is pinned by contract v0.10's frozen
vectors (`seal.json`, `open-fail.json`): renaming a meta field in both
seal and open leaves the round-trip tests green, and both vector opens
go red.

The account thread (`sync/account.rs`) has its own `Http::new` door,
never `for_vault`, on a per-account governor registry (`Govs` in
`sync/worker.rs`, beside `Lanes`) that the worker and the lane share.
Token-class commands use
`start.govs.get_or(&current, || (start.fresh_gov)())`. (The pre-identity
`lobby` governor came with the auth flows in 2c-2.) A `Feed` carries
what the worker must hear: signed in and out, `account_gone`,
`vault_gone`, the account view, `kit_pending`, and refresh. `Feed` is a
trait in `sync/worker.rs`, implemented by `Handle`; beside the
enqueuing notify methods it has reads (`running`, `current_account`,
`book_handle`, `book`, `snapshot`, `driven_books`), and no method ever
waits. The worker owns its files (M1): vault-gone and account-delete
run as worker arms, and a source check proves the lane never unbinds,
retires, or removes. The store holds the pins, the current-account
pointer, and notices. Keychain items name the login (`login_user`) and
the recovery-pending key (`recovery_pending_user`). A worker that
panics is replaced, and the lane repoints to it (M10).

`sync_account`'s exact shape (M5): `SyncAccount` holds `present`,
`view`, `kit_pending`, `keys_store`, and `unavailable`, with
`SyncUnavailable` one of `Offline`, `Stopped`, or `KeysUnavailable`.
Stopped means `present: true`, `view: None`, and `unavailable` set to
`Stopped`.

Guarantees: the snapshot stays truthful (a stop with no book open
reaches it from the registry's governor, M3; "signed in" shows offline
and at launch with no request, M5, including when a project open wins
the start race); the day count never goes down (a second context resumes
it only when the count does not already cover the bound, M4); sign-out
releases cleanly (M7: clear the current account, then send, then cancel;
one short refusal retried, a failed keychain delete reported); the
worker builds a context only for the current account, so a token left
behind by a failed delete never syncs again; removals are guarded
(sign-out and removing this device wait for a pending kit, device ids
check against the one spelling); failures read as plain kinds (keychain
failures are fixed kinds naming no id or login, a `/meta` failure after
a good `/account` answers with the view and never an `IpcError`); the
lane is fenced (no app, history, or project lock, the quit bound covers
a stalled account call, `sync-args.json` pins each command's arguments).

## Alternatives rejected

- `for_vault` off the worker's door, or a clone of it: refused by D1.1;
  the account thread's door is its own `Http::new` through its own
  factory.
- The worker writing the pins, pointer, or notices: refused by the
  ownership table; those three are the lane's, everything else under
  `sync/` is the worker's.
- `Msg::Wake` for the lane's refresh: refused, because its arm sets every
  driven vault to `Wake::Now` and would turn each account call into an
  extra turn for every driver. The lane sends the no-op `Msg::Refresh`.
- A last-view cache under a stop: refused for 2c; `sync_account` answers
  `view: None` with `stopped`, and the cache stays owed to 3a.
- M2's retire and the drop-everything arm in this commit: deferred to
  2c-2 by design (on their own they reopen the old account, proven red),
  with the KDF-quit test and `keys_not_saved`.

## User calls

2c's user decisions (2026-11-16, in `e4-2c/plan-amendments.md`): Q12
(book removal asks the password; IPC shape fixed as
`sync_book_remove` with a handle and a password), Q13 (recovery always
mints a new kit behind the sign-up kit gate), Q14 (sign-out while the
kit is unsaved refuses with `kit_pending`, a `SyncSignout` variant
rather than an `IpcError`, with no keychain delete, no feed, and no
request; showing the kit on that answer is owed by 3a; the same refusal
guards M2's retire, so no adopting command deletes another account's
pending kit), Q18 (Linux without Secret Service: deferred to the
U-E4-3 revisit; 2c keeps `SecretStore` as the one seam). Plan calls
carried here (amendments §4, decided by the plan or the reviewer, not
the user): Q5 (the trailing day bound accepted and documented; a
reserve message stays rejected, plus M4's resume-once guard) and Q8 (the
platform comes from `cfg!(target_os)`, never from the page). Q10 (the
titles cache) lands with `sync_books` in 2c-3.

## Invariants and pins

- Twenty new ts-rs types; `SYNC_COMMANDS` gains the 2c-1 commands; the
  hosted-fake floor rose to 75 at this commit. No engine, Cargo, or
  Tauri config change, so no grid and no Windows build.
- Eight review findings confirmed (four medium), all fixed with tests
  red when neutered, including the two dying-token paths and the two
  tests that could not fail.
- Key pins (all in `sync/account_tests.rs` unless named):
  `the_lane_runs_on_its_own_door`,
  `a_stop_with_no_book_open_reaches_the_snapshot`,
  `a_stop_refuses_token_commands_without_a_request`,
  `sign_out_sends_no_dying_token_after_the_revoke`,
  `sign_out_retries_one_short_refusal`,
  `sign_out_and_remove_wait_for_the_pending_kit`,
  `a_respelled_own_id_still_takes_the_this_device_path`,
  `timing_quit_with_a_stalled_account_call_joins_within_the_bound`,
  `signed_in_shows_without_a_request`,
  `an_account_command_survives_a_worker_panic`,
  `keychain_failures_answer_fixed_kinds`, and the `/meta` tests
  (`a_meta_timeout_keeps_the_view` and others).

## Unchecked

The M3, M4, M7, and M10 behaviours match the amendments and the test
names; the function bodies were not re-read for this record.
