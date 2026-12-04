# E4 2c-2: the auth flows

Commit `695f963` on `main`. Goal: the account lane's twelve auth flows
on the account thread with its own door.

## What was decided

The flows: sign-up with the challenge; sign-in, and sign-in that
replaces a device at the limit; recovery begin and finish; password
change; Make a new kit (rotate); account delete; the kit, and confirming
it saved; keys-retry; and the passphrase offer. Each seals and opens the
`wrap-pw` and `wrap-rec` envelopes and the device label through the
engine's wrap helper. Sign-up answers `closing` and `no_challenge`
plainly. The passphrase offer draws five words from the bundled EFF long
word list (CC BY 3.0), credited in Settings › About › Sources.

Account switching (M2): signing in as another account retires the old
one first: its keychain items, the pointer, its worker context, and its
governor. The worker drives only the current account, so two open books
on two accounts no longer fight over one context. Signing in again to
the current account revokes the old token. A retire clears the pointer
before the worker hears it.

How secrets are held (S1, S2, M8): the ticket and the challenge never
leave the thread (a source check); holds expire after ten minutes and
drop at sign-out or delete. A failed keychain write becomes a keys hold:
"Discard" restores the current account's stored items, and if nothing
usable remains it signs out locally. An unclear answer to a call that
changes the recovery key keeps the pending kit. An unconfirmed kit is
flagged, and gates nothing. Fresh credentials derive at least at the
login's pin, so recovery and sign-up work on a device whose pin sits
above the floor.

M8's shape an agent must keep: rotate and finish pre-write the new R to
the pending-kit item (`recovery_pending_user`) before the request. A
rotate is refused with `kit_pending` while a kit is already pending,
because the pre-write would overwrite a valid R0. An `unknown` finish
sets the unconfirmed marker (`recovery_unconfirmed_user`), and any
successful adopt deletes an unconfirmed kit (item and marker): deletion,
not withholding.

Also: the pre-identity `lobby` governor (`State.lobby`) is introduced
here: sign-up and sign-in run on it, and a success adopts it into `Govs`
and makes a new lobby. The login keychain item (`login_user`, Q3) is
deleted at sign-out and on every rollback, never a file or log line.
Account delete
wipes the account locally (M1, lane half), with the worker doing the
files. Sign-in holds this device's id, so removing it needs no listing
(M6). The engine gains `unpin` in `hosted/auth.rs`, the one safe way to
drop a pin. Wiping the app's own copies of passwords from memory is owed
(`docs/sync-e4-audit.md` §4); the IPC hands the app a plain `String`
anyway.

## Alternatives rejected

- Keeping the old account's context beside the new one: refused; one
  context stands, and the retire drops the old before the adopt.
- Deleting another account's unsaved kit on switch: refused; the retire
  refuses with `kit_pending` while the old kit stands (Q14's shape).
- Gating begins and polls on the kit: refused; `SignupStart`,
  `ChallengePoll`, and `RecoverBegin` adopt nothing, so they proceed.
- Holding the ticket, the challenge, or the opened account key anywhere
  but account-thread memory: refused (plan hard rules, S1 and S2). They
  never reach the snapshot, a store file, the keychain, or a log line.
  The pending kit is different: it lives in the keychain
  (`recovery_pending_user`, with `recovery_unconfirmed_user` after an
  unclear finish), so it survives a restart until `sync_kit_done`.

## User calls

- Q12 (2026-11-16): deleting a book asks for the password. The line of
  copy saying why is owed by 3b's confirm prompt.
- Q13 (2026-11-16): a recovery always makes a new kit, behind the same
  kit gate as sign-up. The used kit stops working.
- Q14 (2026-11-16): sign-out and every adopting command refuse with
  `kit_pending` while the kit is unsaved, and never delete another
  account's unsaved kit.

## Invariants and pins

- Grid byte-identical to L15's (2176 cells, 1596 clean) despite the
  `unpin` addition.
- Ten review findings confirmed (one medium: a same-account discard
  wiped the current account's keys), all fixed with tests red when
  neutered. The hosted-fake floor rose to 84 at this commit.
- The `settings-about` shots re-baselined on purpose (record
  `EFF_WORDLIST`).
- Key pins (all in `sync/account_tests.rs` unless named):
  `sign_in_as_another_account_retires_the_old`,
  `sign_in_waits_for_the_old_kit`,
  `sign_in_to_the_same_account_retires_nothing`,
  `signin_holds_this_device_without_a_listing`,
  `a_same_account_discard_restores_the_stored_keys`,
  `a_same_account_discard_signs_out_when_nothing_restores`,
  `a_retire_before_a_failed_write_clears_the_pointer`,
  `an_unconfirmed_kit_flags_and_gates_nothing`,
  `an_unclear_rotate_keeps_the_pending_kit`,
  `a_rotate_waits_for_the_pending_kit`,
  `a_refused_rotate_drops_the_pending_kit`,
  `an_unclear_finish_withholds_its_kit_after_a_fresh_sign_in`,
  `recover_finish_rises_to_a_pin_above_the_floor`,
  `a_quit_during_the_kdf_ends_the_lane`,
  `account_delete_through_the_lane_wipes_the_account_and_no_book`,
  `passphrase_answers_five_words_with_no_request`, plus
  `the_list_is_7776_unique_lines` (`sync/passphrase.rs`).

## Unchecked

The sign-in revocation, discard-restore, and credential-pin claims match
the test names and the commit message; the "ticket never leaves the
thread" source check was not located for this record.
