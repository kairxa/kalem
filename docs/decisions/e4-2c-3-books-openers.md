# E4 2c-3: books, notices, sizes, the openers, and the web side

Commit `b0ea4d3` on `main`. Sources: the 2c plan (`e4-2c/plan.md`), its
amendments, the fix brief (`e4-2c/fix-brief-2c3.md`), and the commit.
Goal: the rest of row 2c's done-when, with no UI.

Review: a finder and a skeptic per area (lanes, openers and commands,
web side) plus a docs-claims check: 17 findings held, 4 refuted, 4 docs
claims fixed, each fix neutered to red.

## What was decided

Rust lanes (`sync/account.rs`, `account_tests.rs`, `core/sync_model.rs`,
`commands/sync.rs`): new commands `sync_challenge_open`,
`sync_portal_open`, `sync_checkout_open`, `sync_notice_open`,
`sync_books`, `sync_book_remove`, `sync_notices`, `sync_notice_dismiss`,
`sync_sizes`, and `sync_report_context`. `books` stops with `partial`
set only on transport-class failures (network, timeout, transient, a
status-less failure, 5xx); a newer-format or unopenable `k/project`
lists the vault anyway with `title` set to `None` and a new
`SyncBookUnreadable` (`update_kalem` or `damaged`), still with a handle
so it can be removed. Notices gate on `notices_last` alone while signed
in (within the hour with no stored file, the lane sends nothing and
repeats the held error kind); a stored file that vanished after a
success refetches. While signed out a thread-owned, memory-only cache
holds the last instant, file, and ETag (Q11: no file on disk before
sign-in), and `sync_notice_open` resolves against it. A rev move
refetches with no `If-None-Match`. A 304 with no stored file answers as
an error and never panics the thread. `notices_last` and `notices_err`
are single fields on the thread `State`, not keyed by account, which
matters to anyone changing account switching. `sizes` answers
`history: None` unless the open root is bound, and `history_dir`
resolves the store in the same order as `Store::open` through one
shared helper, `core::git::existing_store`, answering
`ExistingStore::Device` or the project `.git`. The S11 fixture uses a
fixed placeholder version (`0.0.0-fixture` in
`src/dev/sync-fixtures.json`, written by a Rust test in
`core/sync_model.rs`), never `CARGO_PKG_VERSION`, and
`KALEM_SYNC_FIXTURES_WRITE` writes only when it equals `1`, with the
gate refusing to run with it set at all.

`sync_book_remove` checks the password through the KDF params, refusing
params below the pin, before `vault_delete`. The worker unbinds and
drops the driver only on the server's yes, and the project folder is
never touched (M1). `sync_report_context` holds only enums and counts,
no free text (`SyncReportContext` in `core/sync_model.rs`).

Openers (`sync/open.rs`): the challenge opens the held reply as given,
pinned to the request host; the portal has no host pin (S8b deviation,
so `strict` is the whole gate); the checkout is offered only where the
build points at production, hides and pins its page, pins `kalem.ink`
with no query or fragment, then appends `#account` with `codeUntil` and
re-checks it with `check_final`; a notice link pins `kalem.ink`.
`check` opens a passing URL byte-for-byte as given, with no lower-casing
or punycode. Portal-link cases pin the ASCII rule and the backslash rule
where `strict` is the only guard (non-ASCII authority, backslash, `%`,
upper case, port, trailing dot, userinfo, overlong URL). The portal and
checkout fetch per call and hold nothing.

Web side (`src/lib/ipc/sync.ts`, `src/dev/mock-sync.ts`,
`src/dev/mock-ipc.ts`, `src/dev/mock-sync.test.ts`):
`src/lib/ipc/sync.ts` holds one
wrapper per `SYNC_COMMANDS` name, with camelCase top-level args (S7);
`src/lib/ipc/index.ts` redacts the IPC log (secret argument fields, kit
and passphrase results, sync-status event payloads); the guard in
`src/lib/ipc/sync-samples.ts` fails any command with no sample call.
`__kalemMock.reset` rebuilds the sync mock from the new config;
`sizes` and `report_context` answer from the mock's own state, not
fixture constants; `sync_signin_replace` leaves no duplicate device id;
the mock's recovery compares the normalised kit (`normaliseKit`), as
Rust does; each dispatched answer is checked against its generated reply
type, so a renamed variant field fails `tsc`.

Docs: `docs/sync-e4.md` names the real keychain kinds only (no
`keys_not_removed`: sign-out's delete failure arrives as `signed_out`
with `keys_removed` false), with the per-flow table. Known drift:
`src/lib/ipc/contract.md`'s 2c-1 `account` paragraph still lists
`keys_not_removed` among the fixed kinds and needs the same fix. The
test `sign_out_reports_keys_not_removed` asserts `keys_removed` is
false; only its name keeps the old word.

## Alternatives rejected

- Stopping the book listing on any `read_kproject` error: refused; only
  transport-class failures stop with partial, the rest list with
  `unreadable`.
- A signed-out notices file on disk: refused (Q11); the cache is
  memory-only.
- Re-deriving the store order in `history_dir`: refused; one helper
  shared with `Store::open` keeps them from drifting.
- Untyped mock replies: refused; the dispatch is typed, with a neuter
  proving a renamed field fails typecheck.

## User calls

Plan calls carried from 2c (amendments §4, decided by the plan or the
reviewer, not the user): Q10 (a launch-long title cache by `rpid`; a
title renamed elsewhere shows after a restart) and Q11 (notices before
an account exists: memory-only, no file, no dismissals; the file starts
at sign-in). User call: Q12 (2026-11-16: `sync_book_remove` with a
handle and a password; the copy saying why is owed by 3b). Refuted with
no change: `web-side-error-entry-unredacted`,
`web-side-event-guard-literal`, `openers-commands-quote-in-url`, and
`rust-lanes-report-books-count`.

## Invariants and pins

- Books: `the_books_list_mints_handles_and_names_no_vault`,
  `a_failed_book_read_lists_the_books_so_far_as_partial`,
  `an_unopenable_middle_vault_lists_damaged`,
  `a_newer_format_middle_vault_lists_update_kalem`; removal:
  `removing_a_book_needs_the_password_and_unbinds` (its wrong-password
  half waits for the worker like the right-password half; the fix was
  neutered 5 times to red),
  `book_remove_refuses_params_below_the_pin`.
- Notices: `notices_keep_their_etag_and_dismissals`,
  `an_hourly_notices_fetch_answers_the_cache`,
  `notices_answer_the_cache_when_the_fetch_fails`,
  `notices_refetch_when_the_rev_moves`,
  `notices_signed_out_fetch_from_memory_only`,
  `a_broken_first_fetch_holds_its_error_for_the_hour`,
  `a_304_with_no_stored_file_errors_without_ending_the_lane`.
- Sizes: `sizes_sum_the_live_plaintext_and_the_store`,
  `sizes_answer_null_without_a_synced_book`, and
  `the_sizes_probe_finds_the_project_and_device_stores` (in
  `commands/sync.rs`). Report context:
  `the_report_context_holds_no_free_text`.
- Openers: `open.rs`
  `the_portal_checks_strictly_without_pinning_its_host` (each of the
  ASCII and backslash rules goes red on its own neuter),
  `a_challenge_opens_only_on_the_request_host`,
  `the_checkout_checks_its_base_and_its_final_fragment`,
  `a_notice_link_stays_on_kalem_ink`; no URL:
  `the_openers_take_no_url` (in `account_tests`) plus the S7
  `sync-args.json` check.
- Web: `src/dev/mock-sync.test.ts` (every `SYNC_COMMANDS` name handled,
  S7 args, S11 fixtures hold every reply variant),
  `src/dev/mock-ipc.test.ts` ("rebuilds the sync table from the new
  config").

## Unchecked

The `sync_signin_replace` device-id claim, the mock recovery's kit
comparison, the renamed-field `tsc` neuter, and the audit's openers and
notices rows match the brief and the commit; they were not re-run for
this record.
