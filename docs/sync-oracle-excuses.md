# Excuse catalogue: every S-id tracked for the sync simulator oracle

Reader: an agent changing the engine or the oracle. Each entry names
what the excuse accepts, why that is safe, and the test that pins it.
The structural registry `scripts/oracle-excuses.json` mirrors every
`### SNNN` entry here and is verified against both this document and the
codebase by `scripts/check-sync-legibility.py`.
Symbols are cited by file and name, never by line number. All oracle
symbols live in `crates/kalem-sync-engine/src/sim/oracle.rs` and
`crates/kalem-sync-engine/src/sim/oracle/`, and all pins in
`crates/kalem-sync-engine/src/sim/tests.rs` and
`crates/kalem-sync-engine/src/sim/tests/`, unless an entry says
otherwise.

How to read an entry: the quoted line preserves the original defining
comment from `oracle.rs` or `sim/oracle/` as of commit `5bdaa0c0`
(before the `#10` comment-banning pass removed prose comments from
`sim/oracle*`; the full pre-cleanup oracle commentary remains in git
history at `5bdaa0c0`). The `Oracle:` line names the defining
function and the checks that reach it, and the `Pin:` line names the
excusing test (with its guards). Where an entry says "pin unconfirmed", no pin comment was
found by grep; the excuse may be pinned by a grid cell, by a test that
does not name the id, or not at all. The three L15 excuses (S711–S713)
carry full entries first; the rest follow in numeric order in the same
compact shape.

Format per entry: `### SNNN`, then `Status:`, `Oracle:`, and `Pin:`.
The full L15 entries add `Excuses:` and `Safe because:` lines; the
extracted entries carry no `Excuses:` or `Safe because:` lines yet, and
their quotes may come from a comment that only mentions the id. Each
entry has a Status: live excuse, retired (now fires), rationale only,
superseded by SNNN, sub-clause, notice, or not an excuse (field or
notice).

A lowercase sNNN with an h or l suffix (`s182h`, `s19l`) is a grid cell,
not an excuse id. A cell is a seed, then `h` (hosted) or `l`
(list-only), with an `s` prefix for the shifted op mix
(`docs/sync-e2-known-issues.md`). Excuse ids are uppercase with two or
three digits.

Scope: this catalogue covers only S-tagged excuses cited in
`oracle.rs` or `sim/oracle/`, plus S530 (named only in
`sim/tests/`). Excuses tagged with no S-id (lettered ids such as
LBa–LBe and L2-B, DQ rulings, R-rule clauses) are not catalogued,
except the two line-ending arms L5-791 added, which carry full entries
in their own section below the L15 ones.
Some oracle excuses mirror an engine rule in `plan/` or
`plan/tests/` (S104 with S301 and S302 in the blocker-never-moves
rule in `plan/receive.rs`, S471 live in `plan/r5.rs` beside lane
A's superseded S471); an entry notes its twin where one is known.

Proving a pin: neuter the excuse (stub its arm to false) and watch its
pin go red while its guards still pass. Every new excuse needs both an
excusing pin and a catching guard, as the L15 job's skeptic pass
required (`ca93b4a`: every test went red with its rule neutered).

## S711, S712, S713 in full (L15, commit ca93b4a; cells 192h, 666l, and S712's follow shape 252l/133h)

### S711 — a same-tick race ours lost, then followed

Excuses: a P4 (names that do not stick) where both our act and the
rival's writer act are Kalem renames, our push was refused in the same
round with a tying stamp counter, and we then followed the rival's
name. Safe because: both intents are genuine, the refusal ties the two
ops to one round, and the follow lands every device on one name with
all texts surviving. Oracle: `same_tick_race_followed`, called from
the widened-rival branch of the P4 check through `rival_won_at_key`.
It also requires the rival's act at or before ours, with both acts
Kalem renames. Pin:
`p4_excuses_a_same_tick_race_our_device_lost_then_followed` (fixture
`s711_summary`); guard:
`p4_catches_a_refused_push_from_another_round_or_counter`.

### S712 — a same-fold intermediate apply-carry

Excuses: an I3-rename where some source key's live version minted this
round sits at the source, the batch carries its bytes to a spelling R
never held, and the key stands live at its R-final path on every device
and in the vault. Two shapes: the intermediate hop (192h) and the
pre-ratified follow (133h, 252l). Safe because: the bytes are a live
same-round version, nothing is dropped, and the key ends live at its
final path everywhere. Oracle: `same_fold_intermediate_carry`. The
code's conditions: same fold; no key's op-final path is the target; the
version has op equal to the batch op and at equal to the batch at, and
sits exactly at the source; the batch writes hold that blake3 at the
target; and the R-final live path is held by the vault and every joined
device. Pins:
`i3_rename_excuses_a_same_fold_intermediate_apply_carry`,
`i3_rename_excuses_a_same_fold_pre_ratified_follow`; guards:
`i3_rename_catches_a_hop_followed_by_a_lost_file`,
`i3_rename_catches_a_follow_followed_by_a_lost_file`. Note: S712 also
clears case-only folder respellings in six baseline cells, each checked
harmless from its dump.

### S713 — a masked-source follow

Excuses: an I3-rename where another program's clobber with a changed id
masks the Kalem rename at the source, this device's own push carries
the moved bytes to the target, and the previous vault text dropped
exempt in the clobber. Safe because: the mask is another program's
clobber (not a lost Kalem write), our push preserves the moved bytes,
and the dropped text was exempt. Oracle: `masked_source_follow`. It
also requires: the mask never stored, no batch wrote the source after
the mask, and no later Kalem act moved the file away. Pin:
`i3_rename_excuses_a_masked_source_follow`; guard:
`i3_rename_catches_a_masked_move_over_owed_text` (no exempt drop covers
the previous vault text, or the mask's key pushed).

## L5-791's two line-ending arms (U7 widened, user 2026-11-27)

### I1c respell link
Status: live excuse (an untagged arm of I1c).
Oracle: `respelled_entry_version`, read by `check_i1c` (I1c) for its
two line-ending excuses only.
Pin: `i1c_excuses_a_line_ending_flip_at_a_respelled_entry_path` (in
`sim/tests/i1.rs`; the first case excuses, the other three are its
guards); world level, `sim_p3_a_line_ending_flip_at_a_case_respelled_path_loses_to_a_newer_tomb`
and `sim_a_line_ending_flip_at_a_respelled_name_loses_to_a_newer_tomb`.
> The log version of the one entry at a case-only respelling of `path`
> (fold-equal: NFC and simple case folding) when the batch ran, for
> I1c's line-ending excuses. The entry must be the only one at that
> fold, and the dropped file's own.
Excuses: a batch that removes L at a case-only respelling of the
entry's path, where no entry stands at L's own spelling, when L is the
base up to line endings: the tomb row's widened same (791).
Safe because: the link only supplies a base to the two line-ending
tests, so a dropped side with any other byte change still fires; it
needs the one entry at L's fold (a case twin makes it ambiguous) and
that entry must be the dropped file's key (`dropped_side_keys` or its
id line), so another key's twin links nothing. Each guard goes red with
its test dropped: the fold test, the uniqueness test, the key link.

### I3-tomb respelled flip
Status: live excuse (an untagged arm of I3-tomb, beside S72's rule B).
Oracle: `eol_respell_under_tomb` in `sim/oracle/tombs/evidence.rs`,
read by `check_tombs` (I3-tomb) for rule B's `under_placement` only;
it shares `peer_version_under_tomb` with `placement_under_tomb`.
S715's `moved_from_tomb` does not read it.
Pin: `i3_tomb_links_a_tomb_over_a_respelled_line_ending_flip_to_the_delete`
(in `sim/tests/tombs_twins.rs`; two excusing cases, two guards); world
level, `sim_a_line_ending_flip_at_a_respelled_remote_loses_to_a_writer_delete`.
> Rule C's mirror under U7 widened: the tomb went over another device's
> version R that is its base S with only the line endings changed, at a
> case-only respelling of S's path (fold-equal), so the tomb carries R's
> path. Returns S's path.
Excuses: the deleter's tomb over a line-ending-only R at a case-only
respelling of S's path, linked to the writer's delete at S's path
(791's mirror, the `live | gone | newer file` row).
Safe because: R must be S up to line endings by the world's own bytes
(`LogVersion::eol_forms`, read either way), R's path must fold to S's,
and the delete must still be the deleting device's act on the tomb's
key at S's path, as rule B's link requires. Each guard goes red with
`forms_hold` stubbed to true or with the fold test dropped. On a
case-insensitive deleter S391's fold link passes such a tomb before any
byte test, so I1 marker survival is the backstop there.

## Every S-id the oracle cites (extracted)

S711, S712, and S713 carry full entries above and are not repeated here.

### S17
Status: live excuse.
Oracle: first cited in `check_bases` (I2-base).
Pin: `i2_base_excuses_a_held_external_rewrite`; `i2_excuses_a_held_external_rewrite`; guards: `i2_base_catches_an_unpushed_edit`; `i2_catches_an_unpushed_edit`.
> labelled waits with reason when its file is S17's external rewrite,

### S27
Status: live excuse for a respelling onto R’s current path with a different batch-time entry stamp.
Oracle: `check_renames` (I3-rename).
Pin: `i3_rename_excuses_a_respelling_onto_r_s_newer_path`; `sim_s27_a_follower_respells_onto_r_s_newer_path`; guards: `i3_rename_catches_a_respelling_to_a_newer_path_without_an_entry`; `i3_rename_catches_a_respelling_when_the_entry_matches_r`.
> A respelling onto R's newer path: the same fold, R holds the target's key there, and the device's batch-time entry for that key is older.

### S37
Status: live excuse.
Oracle: `swap_partner_parked`, `locked_rename_into`, `locked_rename_source`, `failed_parked`, `r_key_parked` (I1b, I2, I2-base, I2-wait, L1, L2, P3, P4).
Pin: `i2_excuses_a_parked_download_on_a_locked_file`; `i2_excuses_an_entryless_locked_download`; `sim_s37_a_locked_download_parks`; guards: `i2_catches_a_parked_download_on_an_unlocked_file`; `i2_catches_an_entryless_unlocked_download`.
> the partner's file, and the lock bars it (S37); the edit waits with

### S45
Status: live excuse.
Oracle: first cited in `p1_excused` (I4-opaque, P1, P2).
Pin: `i2_base_excuses_a_re_id_the_pairing_plan_pushed`; `sim_s45_pairing_pushed_re_id_holds_its_base`; guards: `i2_base_catches_a_re_id_a_normal_round_pushed`; `i2_base_catches_a_re_id_another_device_pushed`.
> the answer's bytes win) displaces by design, like S45's.

### S49
Status: live excuse.
Oracle: `dodge_first_claim` (I3-rename).
Pin: `sim_s49_a_smaller_onesided_claim_goes_at_a_free_name`.
> S49). A vacate is immediate — no writer act links the source and

### S54
Status: live excuse.
Oracle: `held_occupant_wait` (I1b, I2, I2-base, I2-wait, L1, L2, P3, P4).
Pin: `i2_wait_excuses_a_key_behind_a_staying_shadow`; guards: `i2_wait_catches_a_wait_off_the_shadowed_path`.
> permanent (S54).

### S55
Status: live excuse.
Oracle: first cited in `p1_excused` (I4-opaque, P1, P2).
Pin: `p1_excuses_a_pairing_takeover`; guards: `p1_catches_a_displacement_past_its_pairing_round`.
> S55 (Q5: narrowed to UseThis): W rode its device's

### S59
Status: live excuse.
Oracle: first cited in `check_noop` (X-noop).
Pin: `x_noop_excuses_a_respelling_flip_flop`; guards: `x_noop_catches_a_same_path_echo`.
> S59: the put's own version matches by path too. One op

### S60
Status: live excuse.
Oracle: first cited in `check_i2` (I2).
Pin: `i2_base_excuses_a_broken_edit_at_a_respelled_fold`; `i2_excuses_a_broken_edit_at_a_respelled_fold`; `sim_s60_a_broken_edit_at_a_respelled_fold_syncs`; `sim_s60_a_recreate_over_an_adopted_tomb_syncs`; guards: `i2_base_catches_a_respelled_broken_edit_with_no_break`; `i2_catches_a_respelled_broken_edit_with_no_break`.
> respelling (S60).

### S62
Status: live excuse.
Oracle: first cited in `check_reids` (I4-reid).
Pin: `sim_s62_a_claim_behind_a_parked_vacate_waits`; `sim_s62_a_rotation_landing_at_a_respelled_fold_syncs`; `sim_s62_an_over_max_vacate_holds_its_cycle`.
> apart after a folder respelling (S62).

### S64
Status: live excuse.
Oracle: first cited in `id_arrived_quietly` (I1b, I2, I2-base, I2-wait, L1, L2, P3, P4).
Pin: `sim_s64_a_parked_rename_waits_quiet_and_retries_on_cadence`.
> either end is permanent (S37/S64).

### S65
Status: live excuse.
Oracle: `p1_excused` (P1, P2) for (a); `check_p4` (P4) for (b).
Pin: `an_external_break_records_the_markers_it_orphans`; `an_external_strip_records_the_markers_it_orphans`; `p4_excuses_a_dodge_whose_holder_moved_on`; `sim_s65a_an_external_break_excuses_the_rewrite_push`; `sim_s65b_a_squatter_dodges_and_the_download_lands`.
> W is a recorded exempt act: a drop by W's writer covering V's markers.
>
> A one-sided claim dodges behind any taken fold (R4 (b)'s "smaller key included"), so a larger holder that has since moved on — live entry elsewhere on our device — excuses too (S65); a larger holder that stayed does not.

### S66
Status: live excuse.
Oracle: `put_seq` (I2, I3-tomb, P3, P4).
Pin: `p4_excuses_a_race_loss_despite_a_later_same_path_push`; `sim_s66_a_later_same_path_push_keeps_the_race_loss_excuse`.
> The PUT's own version in the write log, by key and stamp (S66: a

### S67
Status: live excuse.
Oracle: `rename_source_parked` (I1b, I2, I2-base, I2-wait, L1, L2, P3, P4).
Pin: `p4_excuses_a_name_waiting_on_a_locked_rename_source`; `sim_s67_a_failed_rename_parks_its_missing_target`.
> (S67).

### S68
Status: live excuse.
Oracle: `check_copy_descent` (X-copy).
Pin: `x_copy_excuses_a_one_ident_copy_renamed_then_written`; guards: `x_copy_catches_a_rename_write_pair_behind_a_live_entry`.
> key is entered nowhere (one ident is one file, S68). A 412 or a

### S69
Status: live excuse.
Oracle: first cited in `check_renames` (I3-rename).
Pin: `i3_rename_excuses_a_placed_loser_following_r`; guards: `i3_rename_catches_a_follow_without_placement_bytes`.
> confirms the move below (S69).

### S71
Status: live excuse.
Oracle: first cited in `check_tombs` (I3-tomb).
Pin: `i3_tomb_excuses_a_trash_path_delete_act`; guards: `i3_tomb_catches_a_trash_delete_of_another_key`.
> S71: a DeleteForGood records its act at the trash path while

### S72
Status: live excuse.
Oracle: `check_spelling` (X-spell).
Pin: `x_spell_skips_tombstones`; guards: `x_spell_catches_a_file_at_a_stale_caps_path`.
> S72: tombstones carry the remote version's path, never a disk spelling: a tomb pushes no bytes.

### S73
Status: live excuse.
Oracle: first cited in `check_tombs` (I3-tomb).
Pin: `i3_tomb_excuses_a_merge_rewrite_at_another_spelling`; guards: `i3_tomb_catches_a_tomb_beside_an_exact_path_write`.
> not a dropped file (S73). Same op only: any earlier write

### S74
Status: live excuse.
Oracle: first cited in `check_vanish` (X-vanish).
Pin: `x_vanish_skips_a_tomb_of_another_key`; guards: `x_vanish_catches_a_tomb_of_the_renamed_key`.
> S74: the vanish must be the renamed file: a tomb of

### S75
Status: live excuse.
Oracle: first cited in `writer_act_at_key` (P4).
Pin: `p4_excuses_a_name_when_a_rival_edit_won_the_key`; guards: `p4_catches_a_name_when_the_rival_only_deleted`.
> S75: a plain edit at the key backs the winning move like a

### S78
Status: live excuse.
Oracle: first cited in `move_to_r_path` (I3-rename).
Pin: `i3_rename_excuses_a_first_claim_after_an_external_reid`; guards: `i3_rename_catches_a_first_claim_after_a_writer_create`.
> new file) still waits out the grace (S78).

### S79
Status: live excuse.
Oracle: first cited in `check_twins` (I4).
Pin: `i4_reid_excuses_a_folder_merge_survivor`.
> path excuses the re-ids of the files under it, S79).

### S87
Status: live excuse.
Oracle: `blind_dodge_chain`, `dodge_race_claim` (I3-chain, I3-rename).
Pin: `i3_rename_excuses_a_blind_dodge_onto_a_same_op_claim`; guards: `i3_rename_catches_a_blind_dodge_with_entries_showing_it`; `i3_rename_catches_a_dodge_onto_an_earlier_claim`.
> Whether the rename is a blind dodge onto a same-op race (S87): a

### S88
Status: live excuse.
Oracle: `rot_pending` (I1b, I2, I2-base, I2-wait).
Pin: `i2_excuses_a_rot_key_held_pending_without_an_entry`; guards: `i2_catches_a_rot_key_never_fetched`.
> pending while it names a rot key (S88): the vault object is

### S89
Status: live excuse.
Oracle: `first_sync_answer_discarded` (I2, P3, P4).
Pin: `p4_excuses_a_name_a_first_sync_answer_discarded`; guards: `p4_catches_a_name_after_a_use_this_answer`; `p4_catches_a_name_with_no_first_sync_answer`.
> Whether a first-sync answer discarded the name (S89): the device

### S90
Status: live excuse.
Oracle: first cited in `check_renames` (I3-rename).
Pin: `i3_rename_excuses_a_same_op_respelling_follow`.
> A same-op respelling follow (S90): the same fold, R

### S91
Status: live excuse.
Oracle: first cited in `check_renames` (I3-rename).
Pin: `i3_rename_excuses_a_cross_fold_follow_of_r_current_then`; `i3_rename_excuses_a_follow_of_r_current_then_trash_superseded`; `i3_rename_excuses_a_follow_superseded_same_op`; guards: `i3_rename_catches_a_respelling_superseded_before_this_op`.
> A follow of R-current-then (S91): some key's latest

### S92
Status: live excuse.
Oracle: `dodge_chain_respelt` (I3-rename).
Pin: `i3_rename_excuses_a_dodge_chain_through_a_respelled_link`; guards: `i3_rename_catches_a_respelled_chain_with_no_tenant`.
> (S92): 'dodge_chain_to_r''s shape with every comparison by

### S94
Status: live excuse.
Oracle: `blind_dodge_chain` (I3-chain, I3-rename).
Pin: `i3_rename_excuses_a_blind_chain_landed_onward_by_another_push`; guards: `i3_rename_catches_a_blind_chain_whose_key_missed_onward`.
> the device's stored push lands at the onward path, or (S94)

### S97
Status: live excuse.
Oracle: first cited in `grace_settled` (I3-rename).
Pin: `i3_rename_excuses_a_dodge_before_its_grace_was_seen`; guards: `i3_rename_catches_a_dodge_inside_its_seen_grace`.
> true before the first sighting (S97).

### S98
Status: live excuse.
Oracle: `revert_stale_entry` (I3-rename).
Pin: `i3_rename_excuses_a_412_revert_to_the_stale_entry_spelling`; guards: `i3_rename_catches_a_revert_to_a_current_entry_spelling`; `i3_rename_catches_a_revert_with_no_rejected_push`.
> A 412's revert to the stale entry spelling (S98): the

### S100
Status: rationale only: cited in S250’s comment, excuses nothing.
Oracle: the S250 comment.
Pin: none: rationale citation.
> (S100/S170 rationale). A clobber onto a path the key

### S105
Status: retired: transit corruption excuses nothing, so the check fires.
Oracle: `rot_unopenable`.
Pin: retired: the former pins now guard (`i2_catches_a_file_behind_a_transient_unopenable`, `i2_wait_catches_a_transient_unopenable_with_no_new_version`).
> transit-corrupted key is a Retry that didn't re-GET (S105).

### S109
Status: live excuse.
Oracle: `dodge_race_claim` (I3-rename).
Pin: `i3_rename_excuses_a_vacate_onto_a_race_free_target`; guards: `i3_rename_catches_a_vacate_onto_a_seen_target`.
> by a same-op race (S109): the batch never saw it.

### S113
Status: live excuse.
Oracle: `frozen_behind_shadow` (I1b, I2, I2-base, I2-wait, P3).
Pin: `i2_excuses_a_download_behind_a_frozen_hold`; `i2_wait_excuses_a_frozen_hold_behind_a_shadow`; guards: `i2_catches_a_download_behind_an_unshadowed_frozen_hold`; `i2_wait_catches_a_frozen_hold_with_no_shadow`.
> (S113): the engine labeled the wait frozen, and a live holder

### S114
Status: live excuse.
Oracle: first cited in `check_bases` (I2-base).
Pin: `i2_base_excuses_a_rot_key_held_pending`; guards: `i2_base_catches_a_rot_key_never_fetched`.
> staleness is permanent with reason (S114,

### S115
Status: live excuse.
Oracle: `rot_file_pending` (I1b, I2, I2-base, I2-wait).
Pin: `i2_excuses_a_rot_key_s_file_at_a_non_entry_path`; guards: `i2_catches_a_healthy_key_s_file_at_a_non_entry_path`; `i2_catches_a_rot_key_s_file_never_pushed`.
> (S115): the file is ours at a non-entry path (a dodge or a move

### S116
Status: live excuse.
Oracle: `dodge_reid_chain` (I3-rename).
Pin: `i3_rename_excuses_a_dodge_into_a_re_id_s_first_claim`; guards: `i3_rename_catches_a_dodge_into_an_established_key`.
> claim (S116): the onward key is fresh.

### S141
Status: live excuse.
Oracle: `seeded_join` (I3-chain, I3-rename).
Pin: `i3_rename_excuses_a_seeded_file_s_first_join`; guards: `i3_rename_catches_a_join_of_the_wrong_file`.
> A seeded file's first join (S141): the batch moves an untracked

### S142
Status: live excuse.
Oracle: `dodge_fold_claim` (I3-rename).
Pin: `i3_rename_excuses_a_first_claim_at_the_dodge_fold`; guards: `i3_rename_catches_a_first_claim_for_another_file`.
> directory (S142): the folder flip moved the spelling.

### S143
Status: live excuse.
Oracle: first cited in `check_p4` (P4).
Pin: `p4_excuses_a_dodge_whose_holder_tombed`; guards: `p4_catches_a_dodge_whose_holder_left_first`.
> that moved on (S143): the dodge was correct behind the

### S147
Status: live excuse for an L2-B split with a notice-backed placement wait.
Oracle: `split_waits_behind_case_folder` (L2), using `CASE_FOLDER_NOTICE` or the rename-wait notice. The engine's placement rule is documented in `plan/types.rs`.
Pin: `l2_excuses_a_split_behind_a_noticed_case_folder_straggler`; `sim_l2_a_case_folder_straggler_says_why_it_stays`; guards: `l2_catches_a_case_folder_straggler_without_a_notice`; `l2_catches_a_case_folder_straggler_without_an_id_line`; `l2_catches_a_case_folder_split_with_a_non_straggler_file`.
> With some spelling target, every vault file spelled otherwise is out of scope, reads an id line, lands in scope at the target spelling, and every joined device holding it live says why: S147's notice, or, where its file folds in and re-keys onto a held key, the rename's wait.

### S170
Status: rationale only in the oracle; the tests pin the sim world’s drop recording.
Oracle: rationale citation; `write_file` (world.rs).
Pin: `sim_s170_an_external_replace_with_loss_records_the_drop`; guards: `sim_s170_a_pure_append_records_no_drop`, `sim_s170_a_true_create_records_no_drop`.
> (S100/S170 rationale). A clobber onto a path the key

### S171
Status: live excuse.
Oracle: `proof_key_linked`, behind the copy gate in `check_removes`'s entryless arm (`proof_linked_remove` was folded into it, L5 oracle job) (I2-wait, I3-remove, I4-opaque, P1, P2, X-stamp).
Pin: `i3_remove_excuses_a_first_sync_remove_on_its_ident_link`; `i3_remove_excuses_an_entryless_path_remove_with_a_descending_proof`; guards: `i3_remove_catches_a_proof_key_entry_without_descent`; `i3_remove_catches_an_entryless_remove_citing_another_key_s_tomb`.
> (S171): copied aside, citing a real tomb, with the remove's

### S172
Status: live excuse.
Oracle: first cited in `check_tombs` (I3-tomb).
Pin: `i3_tomb_excuses_a_break_then_clobber_chain`; guards: `i3_tomb_catches_a_break_then_clobber_chain_at_another_path`; `i3_tomb_catches_a_break_then_clobber_chain_without_the_lineage`; `i3_tomb_catches_a_break_with_only_an_orphaning_drop`.
> A break-then-clobber chain (S172): another program

### S173
Status: live excuse.
Oracle: first cited in `p1_excused` (I4-opaque, P1, P2).
Pin: `p1_excuses_an_overwrite_after_a_move_out_and_recreate`; guards: `p1_catches_a_drop_whose_move_out_happened_elsewhere`; `p1_catches_a_move_out_and_recreate_whose_moved_file_lost_the_markers`; `p1_catches_a_recreate_before_its_move_out`.
> device (S173): the move-out precedes the re-take, the

### S174
Status: live excuse.
Oracle: `markerless_byte_touch`, `writer_op_unadopted` (I4-opaque, P1, P2).
Pin: `p1_excuses_a_displacement_behind_a_markerless_byte_touch`; guards: `p1_catches_a_byte_touch_after_its_displacer`; `p1_catches_a_byte_touch_that_changed_nothing`; `p1_catches_a_byte_touch_v_already_carries`; `p1_catches_a_marker_adding_touch_without_novelty`.
> (S174): another program's write (Normalize's EOL flip) on the key

### S176
Status: live excuse.
Oracle: first cited in `check_reids` (I4-reid).
Pin: `i4_reid_excuses_a_twin_loser_reid`; guards: `i4_reid_catches_a_reid_of_the_entry_holder`; `i4_reid_catches_a_reid_onto_a_live_ident`.
> had no key, so nothing is lost (S176).

### S177
Status: live excuse.
Oracle: `held_occupant_wait`, `held_occupant` (I1b, I2, I2-base, I2-wait, L1, L2, P3, P4).
Pin: `i2_excuses_a_divergence_behind_a_fold_shadow`; `i2_wait_excuses_a_key_behind_a_fold_shadow`; guards: `i2_catches_a_divergence_behind_a_lone_fold_file`; `i2_wait_catches_a_key_behind_a_lone_fold_file`.
> holds the fold (S177). A held file never moves, so the wait is

### S178
Status: live excuse.
Oracle: first cited in `check_waiting` (I2-wait).
Pin: `i2_wait_excuses_an_applying_record_riding_a_park`; guards: `i2_wait_catches_an_applying_record_off_its_lock`; `i2_wait_catches_an_unparked_key_beside_a_parked_one`.
> An applying record riding an S37 park (S178): every

### S179
Status: live excuse.
Oracle: `rot_unopenable`, `rot_ident_pending` (I1b, I2, I2-base, I2-wait).
Pin: `i2_excuses_a_rot_key_s_file_without_an_entry`; guards: `i2_catches_a_rotted_key_with_a_successor`; `i2_catches_a_rotted_key_without_its_hold`; `i2_catches_a_transit_corrupt_divergence`.
> divergence (S179): the key rotted at rest, nothing newer

### S180
Status: live excuse.
Oracle: first cited in `check_reids` (I4-reid).
Pin: `i4_reid_excuses_a_twin_loser_reid_before_its_entry_arrived`; guards: `i4_reid_catches_a_twin_loser_reid_of_the_flip_time_holder`.
> (S180). With no batch, the end entry stands. The

### S181
Status: live excuse.
Oracle: `claim_fold_looked_free` (X-frozen, X-order).
Pin: `x_order_excuses_an_unstored_vacater_behind_a_free_fold`; guards: `x_order_catches_a_claim_jumping_a_lost_vacater`; `x_order_catches_a_claim_jumping_a_stored_vacater`; `x_order_catches_a_claim_on_a_known_taken_fold`.
> fold (S181): every batch it ran in the claim's op shows no other

### S182
Status: live excuse.
Oracle: first cited in `p1_excused` (I4-opaque, P1, P2).
Pin: `p1_excuses_a_crash_settle_twin_switch`; guards: `p1_catches_a_crash_push_with_no_fork_behind_it`; `p1_catches_a_twin_switch_past_a_moved_remote`; `p1_catches_a_twin_switch_whose_markers_died_at_the_push`; `p1_catches_a_twin_switch_with_no_crash`.
> A crash-settle twin switch (S182): a fork of the key (same

### S183
Status: live excuse.
Oracle: first cited in `check_p4` (P4).
Pin: `p4_excuses_an_untracked_name_dropped_by_a_join`; guards: `p4_catches_a_join_whose_copy_misses_the_bytes`; `p4_catches_a_tracked_name_dropped_by_a_join`.
> A join dropped the name (Q2, S183, narrowed by sweep-16

### S184
Status: live excuse.
Oracle: `rename_lost_to_a_race` (I3-chain, I3-rename).
Pin: `i3_rename_excuses_a_layout_placement_lost_to_a_race`; guards: `i3_rename_catches_a_move_on_with_no_race`; `i3_rename_catches_a_race_loss_with_no_adopt`; `i3_rename_catches_a_race_loss_with_no_move_on`.
> S184: a placement rename the race then made pointless is no

### S210
Status: live excuse.
Oracle: first cited in `check_i1b` (I1b).
Pin: `i1b_excuses_a_marker_the_receiver_itself_dropped`.
> S210 (LBa): a marker the receiver's own device dropped

### S211
Status: live excuse.
Oracle: first cited in `check_vanish` (X-vanish).
Pin: `x_vanish_skips_a_folder_respell`.
> S211 (LBb): file renames only — a folder respell (keyless,

### S212
Status: live excuse.
Oracle: first cited in `check_tombs` (I3-tomb).
Pin: `i3_tomb_excuses_a_dodge_then_claim_crossing`; guards: `i3_tomb_catches_a_move_out_whose_dodge_never_created`.
> A dodge-then-claim crossing (S212, LBc): the writer moved

### S213
Status: live excuse.
Oracle: first cited in `check_tombs` (I3-tomb).
Pin: `i3_tomb_excuses_a_rekeyed_trash_delete`; guards: `i3_tomb_catches_a_rekeyed_trash_delete_from_elsewhere`.
> S213 (LBd): trashing a file whose trash spelling is out of

### S214
Status: live excuse.
Oracle: first cited in `check_tombs` (I3-tomb).
Pin: `i3_tomb_excuses_a_reidentify_at_another_spelling`; guards: `i3_tomb_catches_a_respelling_the_engine_never_renamed`; `i3_tomb_catches_a_respelling_without_an_id_change`.
> A key change recorded at another spelling (S214): the writer

### S215
Status: live excuse.
Oracle: first cited in `proof_key_linked`, reached from `check_removes`'s stale-entry arm (I2-wait, I3-remove, I4-opaque, P1, P2, X-stamp).
Pin: `i3_remove_excuses_a_mismatched_remove_on_its_proof_link`; `i3_remove_excuses_a_mismatched_remove_with_descent`; guards: `i3_remove_catches_a_mismatched_remove_citing_no_tomb`.
> alone (S171's first-sync clause); S215 reuses it for a stale

### S250
Status: live excuse.
Oracle: first cited in `check_tombs` (I3-tomb).
Pin: `i3_tomb_excuses_a_moved_then_clobbered_vanish`; guards: `i3_tomb_catches_a_clobber_without_the_user_move`; `i3_tomb_catches_a_moved_clobber_without_the_lineage`.
> A moved-then-clobbered vanish (S250, LBe-111): the user

### S251
Status: live excuse.
Oracle: first cited in `check_tombs` (I3-tomb).
Pin: `i3_tomb_excuses_a_break_then_move_away_reidentify`; guards: `i3_tomb_catches_a_move_away_whose_target_never_created`; `i3_tomb_catches_a_move_away_without_a_break`.
> A break-then-move-away re-identification (S251, LBe):

### S252
Status: live excuse.
Oracle: first cited in `check_tombs` (I3-tomb).
Pin: `i3_tomb_excuses_a_break_then_dodge_reidentify`; guards: `i3_tomb_catches_a_dodge_whose_target_never_created`; `i3_tomb_catches_a_dodge_without_a_break`.
> An adopt-in-place re-identification behind a dodge (S252,

### S253
Status: live excuse.
Oracle: first cited in `check_tombs` (I3-tomb).
Pin: `i3_tomb_excuses_a_strip_then_late_create_reidentify`; guards: `i3_tomb_catches_a_late_create_without_a_break`; `i3_tomb_catches_a_strip_whose_file_never_came_back`.
> A strip-then-late-create re-identification (S253, LBg):

### S254
Status: live excuse.
Oracle: first cited in `writer_op_unadopted` (I4-opaque, P1, P2).
Pin: `p1_excuses_a_writer_op_at_another_spelling`; guards: `p1_catches_a_writer_op_at_another_spelling_on_a_sensitive_disk`.
> (S254, LB-P1a): on an insensitive disk the spellings name

### S255
Status: live excuse.
Oracle: first cited in `p1_excused` (I4-opaque, P1, P2).
Pin: `p1_excuses_a_full_copy_without_a_writer_op`; guards: `p1_catches_a_partial_copy_without_a_writer_op`.
> An R7.3 copy carrying every V marker (S255, LB-P1b): W's base

### S256
Status: live excuse.
Oracle: first cited in `p1_excused` (I4-opaque, P1, P2).
Pin: `p1_excuses_a_displacement_where_remote_added_nothing`; guards: `p1_catches_a_displacement_where_remote_added_bytes`.
> R added nothing since the entry base (S256, LB-P1c): W's writer

### S257
Status: live excuse.
Oracle: `adopted_own_write_moved` (I4, I4-reid).
Pin: `i4_reid_excuses_a_holder_whose_entry_moved_without_a_batch`; guards: `i4_reid_catches_a_holder_moved_only_after_the_flip`; `i4_reid_catches_a_holder_moved_only_by_an_edit`.
> between the batch and the flip (S257): a stored move-push lands,

### S258
Status: live excuse.
Oracle: first cited in `check_twins` (I4).
Pin: `i4_excuses_a_locked_twin_the_engine_never_wrote`; guards: `i4_catches_a_locked_twin_the_engine_wrote`.
> A locked twin the engine never wrote (S258): one of

### S259
Status: live excuse.
Oracle: first cited in `check_waiting` (I2-wait).
Pin: `i2_wait_excuses_a_wait_behind_an_unanswered_first_sync`; guards: `i2_wait_catches_a_wait_behind_an_answered_first_sync`; `i2_wait_catches_an_unlabelled_wait_behind_an_unanswered_first_sync`.
> user never answered (S259): the device is

### S260
Status: live excuse.
Oracle: `order_converged_retry` (X-frozen, X-order).
Pin: `x_order_excuses_a_vacater_whose_retry_landed`; guards: `x_order_catches_a_retry_at_another_path`; `x_order_catches_a_retry_of_an_older_rounds_vacater`.
> (S260, S181-extend): the 412'd attempt went in the claim's round

### S290
Status: live excuse.
Oracle: `dropped_side_keys`, `path_key`, `tomb_path_meets` (I1, I1b, I1c, I2, I2-base, I2-wait, I3-tomb, P3, P4).
Pin: `i2_excuses_a_rot_key_at_a_fold_spelling_on_an_insensitive_disk`; guards: `i2_catches_a_fold_spelling_rot_on_a_sensitive_disk`.
> (followed back), matched by fold on a case-insensitive disk (S290);

### S291
Status: live excuse.
Oracle: `locked_rename_into`, `locked_rename_source` (I1b, I2, I2-base, I2-wait, L1, L2, P3, P4).
Pin: `i2_and_base_excuse_a_locked_rename_source`; `i2_wait_excuses_applying_behind_a_locked_rename_source`; guards: `i2_catches_a_locked_path_never_tried_as_a_rename_source`; `i2_catches_a_rename_source_unlocked`; `i2_wait_catches_applying_behind_an_unlocked_rename_source`.
> local-only file into the target (S291): the source sits on the

### S292
Status: live excuse.
Oracle: `frozen_behind_foreign_shadow` (I1b, I2, I2-base, I2-wait, P3).
Pin: `i2_wait_excuses_a_freeze_behind_a_foreign_shadow`; guards: `i2_wait_catches_a_freeze_behind_a_standing_winner`; `i2_wait_catches_a_freeze_behind_an_unidentified_shadow`; `i2_wait_catches_a_freeze_with_no_blocker`.
> key's standing shadow (S292): the wait is labelled, R names

### S293
Status: live excuse.
Oracle: `order_rejected_retry_clears` (X-frozen, X-order).
Pin: `x_order_excuses_a_rejected_push_whose_retry_shows_no_vacate`; guards: `x_order_catches_a_rejected_push_whose_retry_really_vacates`.
> no vacate (S293): the 412'd attempt reads a stale prev-fold

### S301
Status: live excuse: a Frozen wait behind a broken non-holder.
Oracle: `frozen_behind_broken_non_holder` (I2 family).
Pin: via the S396 shape: `i2_excuses_a_frozen_key_behind_a_broken_non_holder`; engine twin: plan/receive.rs blocker-never-moves rule, `a_merge_blocked_by_a_broken_non_holder_names_its_wait` (seed 124).
> labelled Frozen (S301, DQ-A2). A parseable blocker, or a broken

### S302
Status: live excuse: a Frozen wait behind an R1-held occupant.
Oracle: `frozen_behind_held_occupant` (I2 family).
Pin: via the S397 shape: `i2_wait_excuses_a_frozen_key_behind_an_r1_held_occupant`; engine twin: plan/receive.rs blocker-never-moves rule, `a_download_blocked_by_an_unopenable_holder_names_its_wait` (seed 121).
> its own and the wait is labelled Frozen (S302, DQ-A2). An occupant

### S391
Status: live excuse.
Oracle: `tomb_path_meets` (I3-tomb).
Pin: `i3_tomb_links_a_delete_spelled_the_disks_way`; guards: `i3_tomb_catches_a_folded_delete_of_another_key_or_disk`.
> S391 (158h): on a case-insensitive disk the delete spells

### S392
Status: live excuse.
Oracle: `moved_from_tomb` (I3-tomb).
Pin: `i3_tomb_links_a_move_out_spelled_the_disks_way`; guards: `i3_tomb_catches_a_folded_move_of_another_file_or_disk`.
> leaves the old key live, not tombed. S392 (179): on a

### S393
Status: live excuse.
Oracle: `placed_into_scope` (I3-tomb).
Pin: `i3_tomb_excuses_a_folded_oid_shadow_of_another_keys_version`; guards: `i3_tomb_catches_an_oid_key_holding_its_own_bytes`.
> A re-key dedupe on a case-insensitive disk (S393, 135h and

### S394
Status: live excuse.
Oracle: first cited in `p1_excused` (I4-opaque, P1, P2).
Pin: `p1_excuses_a_holder_push_beside_a_reided_download`; guards: `p1_catches_a_holder_push_without_its_reided_copy`.
> A re-ID'd download (S394, 138h): W's device downloaded V's

### S395
Status: live excuse.
Oracle: first cited in `check_p3` (P3).
Pin: `p4_excuses_a_name_parked_behind_its_own_lock`; guards: `p4_catches_a_parked_name_whose_lock_lifted_or_key_moved_on`.
> S395 for P4): at least one joined device still holds the

### S396
Status: live excuse.
Oracle: `frozen_behind_broken_non_holder`, `frozen_entry_blocked` (I1b, I2, I2-base, I2-wait, P3).
Pin: `i2_excuses_a_frozen_key_behind_a_broken_non_holder`; guards: `i2_catches_a_frozen_key_behind_a_parseable_or_holding_blocker`.
> non-holder of another ident (S396, 124l, 168): the wait is

### S397
Status: live excuse.
Oracle: `frozen_behind_held_occupant` (I1b, I2, I2-base, I2-wait, P3).
Pin: `i2_wait_excuses_a_frozen_key_behind_an_r1_held_occupant`; guards: `i2_wait_catches_a_frozen_key_behind_an_openable_occupant`.
> occupant (S397, 121h): the wait is labelled, and R's path for the

### S410
Status: live excuse.
Oracle: first cited in `check_bases` (I2-base).
Pin: `i2_base_excuses_a_tomb_whose_file_a_respelled_live_entry_owns`; guards: `i2_base_catches_a_tomb_squatter_no_live_entry_folds_to`.
> at a tomb's spelling (S410, 119: S290's fold link; a

### S450
Status: live excuse.
Oracle: first cited in `check_tombs` (I3-tomb).
Pin: `i3_tomb_excuses_a_vanish_moved_and_clobbered_by_another_program`; guards: `i3_tomb_catches_another_program_s_move_without_a_lineage_clobber`.
> fires. S450 (240h, 240l): the move may be another

### S451
Status: live excuse.
Oracle: first cited in `check_tombs` (I3-tomb).
Pin: `i3_tomb_excuses_a_dodge_whose_adoption_lands_after_the_tomb`; guards: `i3_tomb_catches_a_late_adoption_without_the_replaced_bytes`.
> came after the tomb (S451, 258h and 258l): S252's shape, but

### S452
Status: live excuse.
Oracle: `placed_into_scope` (I3-tomb).
Pin: `i3_tomb_excuses_an_oid_shadow_the_layout_respelled_into_scope`; guards: `i3_tomb_catches_an_oid_shadow_placed_apart_or_edited`.
> fold (S452, 227l: R4's folder spelling respells the folder

### S453
Status: live excuse (re-linked by key, L5 oracle job, 2026-11-27; exam 5's Shifted 467).
Oracle: `p3_tomb_parked_on_lock` in `sim/oracle/p3/links.rs`, reached from `check_p3` (P3). Its holders come from `p3_tomb_holders`, shared with S705 and S708.
Excuses: a P3 where the delete reached the vault (the key's latest logged version is a tomb), at least one joined device still holds a live entry for the key, and on every such device a file stands at the entry's path (fold-equal on a case-insensitive disk), that path is locked at the end, the key still waits there, and a batch there at or after the delete tried `Remove` of that path citing the key.
Safe because: the tomb stands, the remove was tried, and only another program's lock holds the file; nothing was re-stored. The holder is found by the key's entry, never by the delete act's path: a delete from the trash records the trash path (S71), where another key's file may stand. The old path link also passed the wrong way: another key's locked file at the trash path excused a delete whose own file stood unlocked. The tomb clause is a tightening: a key pushed back live is a return the lock does not explain.
Pin: `p3_excuses_a_delete_parked_behind_another_device_s_lock`, `p3_excuses_a_trash_delete_parked_behind_the_key_s_lock`, and `s453_shifted_467_parks_a_trash_delete_behind_the_holder_s_lock` (Standard schedule: Shifted 467, hosted). Guards: `p3_catches_a_parked_delete_whose_lock_lifted_or_remove_never_went`; `p3_catches_a_lock_park_pushed_back_live_or_held_unlocked_elsewhere`; `p3_catches_a_lock_park_linked_by_another_key_s_lock_at_the_trash_path` (the old trash-path mis-link); the Shifted 467 test's knock-outs (unlocked, not pending, no remove tried, pushed back live).
> S453 (91h, 91l, s467h; S37 and sweep 15's 33h ruling, as S395 for
> P4): the delete reached the vault, and on every joined device still
> holding the key live (at least one) the key's file stands at the
> entry's path, another program keeps that path locked at the end

### S454
Status: live excuse.
Oracle: `rival_won_at_key` (P4).
Pin: `p4_excuses_a_lost_name_whose_device_then_followed_the_rival`; `p4_excuses_a_lost_name_whose_rival_the_layout_placed_on`; guards: `p4_catches_a_lost_name_whose_later_push_built_on_another_version`; `p4_catches_a_lost_name_whose_live_path_no_rival_placement_explains`; `p4_catches_a_name_whose_device_followed_a_later_rival`.
> S454 (51h, 165h): the live path may be the layout's placement of

### S471
Status: superseded in the oracle: lane A’s S471 is now the S530 shape. Separately, `plan/r5.rs` carries a live S471 (DQ-A15 (c’)).
Oracle: `id_put_back` (I1c).
Pin: `i1c_excuses_an_id_only_put_back`; guard: `i1c_catches_a_put_back_that_changes_more_than_the_id`.
> id-only put-back (I1c, DQ-A20; lane A's S471): the same batch wrote

### S472
Status: superseded by S535.
Oracle: `unparseable_rewrite_held`.
Pin: `i2_wait_excuses_an_unparseable_hold_on_an_external_rewrite`; guard: `i2_wait_catches_an_unparseable_hold_with_no_rewrite`.
> S535 (S472, 245): a key held 'Unparseable' with its pending row so

### S491
Status: live excuse.
Oracle: `arrived_after_left` (I4, I4-reid).
Pin: `i4_reid_excuses_a_newcomer_at_the_path_its_entry_s_file_left`; guards: `i4_reid_catches_a_reid_of_the_file_that_stayed`.
> it by a writer act (S491; 266l, 268h, 268l): a writer rename of the

### S492
Status: live excuse.
Oracle: `p1_kept_elsewhere` (I4-opaque, P1, P2).
Pin: `p1_kept_reads_a_displacement_whose_markers_live_in_another_key`; guards: `p1_catches_a_displacement_whose_markers_are_gone`.
> Whether an unexcused P1 displacement kept its words (S492, DQ-A14;

### S493
Status: live excuse.
Oracle: first cited in `check_p4` (P4).
Pin: `p4_excuses_a_pushed_name_whose_join_copy_stands`; guards: `p4_catches_a_pushed_name_whose_join_copy_is_gone`.
> without the adopt. S493 (E6, DQ-A16; 56h, 56l, 82l): a pushed

### S495
Status: live excuse.
Oracle: `p3_lost_with_state`, `p3_stateless_delete` (P3).
Pin: `p3_excuses_a_delete_lost_with_the_vault_state`; guards: `p3_catches_a_delete_whose_tomb_went_before_the_state_loss`.
> S495 (E9 (a), 38h): the deleting device lost its vault state

### S496
Status: live excuse.
Oracle: `p3_edit_beat_delete` (P3).
Pin: `p3_excuses_a_delete_a_writer_s_rename_beat`; `p3_excuses_a_delete_an_edit_beat`; guards: `p3_catches_a_delete_a_same_bytes_respell_beat`; `p3_catches_a_delete_no_edit_beat`; `p3_catches_a_rename_beat_whose_move_was_already_sent`; `p3_catches_a_delete_a_case_only_folder_respell_beat`.
Rename leg: a writer's rename counts only when it leaves the fold (`rename_leaves_fold`, shared with S700, S701, and S703; L5-791 r2): a case-only respell is no move against a delete (U7).
> S496 (E9 (b), 25h, 25l): another device's newer version of the

### S497
Status: live excuse.
Oracle: `p3_key_brought_back`, `p3_other_device_brought_back`, `p4_moved_by_key` (I2, I3-tomb, P3, P4).
Pin: `p3_excuses_a_delete_the_writer_brought_back_by_key`; guards: `p3_catches_a_delete_no_act_on_its_key_brought_back`.
> S497 (E22, DQ-B12; 66h, 66l): a later act on the deleting

### S498
Status: live excuse.
Oracle: first cited in `frozen_onesided_uncontested` (X-frozen, X-park).
Pin: `x_frozen_ignores_a_smaller_key_tombed_before_the_push`; guards: `x_frozen_catches_a_push_behind_a_live_smaller_key`.
> S498 (E26, DQ-B10; 266l): a smaller key tombed after its push and

### S499
Status: superseded by S534.
Oracle: `adoption_recorded`.
Pin: `i4_opaque_catches_a_recorded_adoption_of_a_receipt`; guard: `i4_opaque_spares_an_adoption_of_other_bytes_or_after_a_writer_act`.
> adoptions, at any op; it replaces S499's quiescence-only undo test

### S510
Status: not an excuse: the `Summary.key_notices` field.
Oracle: field `key_notices`.
Pin: none: not an excuse.
> The latest plan's per-key notices per device at the end (S510's

### S531
Status: live excuse.
Oracle: `ours_first_stored` (I2, I3-tomb, P3, P4).
Pin: `p4_catches_a_name_a_rival_followed_after_it_landed`; guards: `p4_passes_a_rival_move_that_landed_first`.
> or after the act (S531, S533): when its name landed, if it did.

### S532
Status: superseded by S574.
Oracle: `p4_name_split`.
Pin: `p4_catches_a_name_the_devices_split_between_two_keys`; guard: `p4_passes_a_name_every_device_agrees_on`.
> S574 (DQ-B23 (c), the split S532 was ruled for; 241): the act's

### S533
Status: live excuse.
Oracle: `p4_moved_by_key` (P4).
Pin: `p4_excuses_a_name_a_later_act_at_its_key_moved`; guards: `p4_catches_a_later_act_that_did_not_move_the_key`.
> S533 (DQ-B18, E27): "a later act moved it" links by key (R0), as S497 does for P3.

### S534
Status: live excuse.
Oracle: `adoption_recorded` (I4-opaque, I4-reid).
Pin: `i4_opaque_catches_a_recorded_adoption_of_a_receipt`; guards: `i4_opaque_spares_an_adoption_of_other_bytes_or_after_a_writer_act`.
> S534 (DQ-B19): whether reconcile adopted a received id-less write

### S535
Status: live excuse.
Oracle: `unparseable_rewrite_held` (I2-base, I2-wait).
Pin: `i2_wait_excuses_an_unparseable_hold_on_an_external_rewrite`; guards: `i2_wait_catches_an_unparseable_hold_with_no_rewrite`.
> S535 (S472, 245): a key held 'Unparseable' with its pending row so

### S552
Status: not an excuse: a notice.
Oracle: const `PARKED_NOTICE`.
Pin: none: not an excuse.
> S552's notice for a key whose apply failed and parked.

### S570
Status: live excuse.
Oracle: `split_waits_behind_shadow` (I1b, I2, I2-base, I2-wait, L1, L2, P3, P4).
Pin: `l2_excuses_a_split_whose_placement_waits_behind_a_shadow`; guards: `l2_catches_a_split_with_no_shadow_notice`.
> S570 (DQ-A17, E14: 32l, 140h): a split directory whose placement

### S571
Status: live excuse.
Oracle: `locked_key_file` (I1b, I2, I2-base, I2-wait, P3, P4).
Pin: `i2_rows_excuse_a_key_whose_file_stays_locked`; guards: `i2_rows_catch_a_wait_with_no_locked_file_of_the_key`.
> S571 (SS8b: 288, 207l; S37, a locked file is waited out): the device

### S572
Status: live excuse.
Oracle: `p4_held_broken_taken` (P4).
Pin: `p4_excuses_a_held_broken_name_r7_3_took_with_its_copy`; guards: `p4_catches_a_held_broken_name_with_no_standing_copy`.
> S572 (DQ-B22, 116l row 2): the act's own file was held

### S573
Status: live excuse.
Oracle: `ours_first_seq` (I2, I3-tomb, P3, P4).
Pin: `p4_orders_a_same_op_rival_by_the_log`; guards: `p4_passes_a_same_op_rival_the_log_puts_first`.
> S573 (DQ-B24): the log sequence of the act's device's first stored

### S574
Status: live excuse.
Oracle: `p4_name_split` (P4).
Pin: `p4_catches_a_name_the_devices_split_between_two_keys`; guards: `p4_passes_a_name_every_device_agrees_on`.
> S574: another key's file renamed onto the name supersedes

### S610
Status: live excuse.
Oracle: `held_tomb_bytes` (I3-tomb).
Pin: `i3_tomb_excuses_a_clobber_where_the_file_stood`; guards: `i3_tomb_catches_a_clobber_of_other_bytes_or_lineage`.
> A clobber where the file stood (S610, 392h, 395h, 395l): another

### S611
Status: live excuse.
Oracle: `adopted_after_move` (I3-tomb).
Pin: `i3_tomb_excuses_a_break_moved_away_and_adopted_late`; guards: `i3_tomb_catches_a_late_adoption_without_the_break_or_bytes`.
> A break, a move away, and a late adoption (S611, 395l, 428h,

### S612
Status: live excuse.
Oracle: `joined_with_copy` (I3-tomb).
Pin: `i3_tomb_excuses_a_key_change_joined_into_a_stored_key`; guards: `i3_tomb_catches_a_key_change_join_without_its_copy`.
> A key change into a key the vault already holds (S612, s38l):

### S613
Status: live excuse.
Oracle: `ident_unknown` (I2-wait, I3-remove, I4-opaque, P1, P2, X-stamp).
Pin: `i3_remove_excuses_a_copied_file_with_an_unknown_ident_at_the_fold`; guards: `i3_remove_catches_a_fold_remove_of_a_known_ident`.
> Whether an ident names no key the batch's device knows (S613): no

### S614
Status: live excuse.
Oracle: `free_name_of`, `fold_held_before` (I2, I3-tomb, P3, P4).
Pin: `p4_excuses_a_later_act_whose_push_took_its_free_name`; guards: `p4_catches_a_later_push_at_an_unrelated_or_unforced_name`.
> Whether 'dodge' is R4 (b)'s free name for 'name' (S614, 126): the

### S615
Status: live excuse.
Oracle: `p4_case_respell_tombed` (P4).
Pin: `p4_excuses_a_move_that_lost_to_a_recreation_over_a_tomb`; guards: `p4_catches_a_move_lost_with_no_tomb_or_no_recreation`.
> S615 (DQ-A28 (a), 92l): the move lost to a recreation of its key on

### S616
Status: live excuse.
Oracle: `p4_moved_inside_hold` (P4).
Pin: `p4_excuses_a_move_inside_an_unopened_hold_without_an_entry`; guards: `p4_catches_a_move_undone_with_an_entry_or_no_hold`.
> S616 (DQ-A27 (a), 239): the move was made while its device had no

### S617
Status: live excuse.
Oracle: `frozen_labelled` (I1b, I2, I2-base, I2-wait, P3).
Pin: `i2_rows_catch_a_locked_wait_whose_key_carries_no_notice`; `i2_wait_catches_frozen_and_occupied_waits_with_no_notice`.
> key carries a notice for its wait on the device at the end (S617,

### S650
Status: live excuse.
Oracle: `copied_after_act` (I3-tomb).
Pin: `i3_tomb_excuses_a_key_change_joined_after_the_tomb`; guards: `i3_tomb_catches_a_late_join_without_its_copy_or_bytes`.
> S612 in either order, or after a move (S650, 463l, 472h): the

### S651
Status: live excuse.
Oracle: `held_other_version` (I3-tomb).
Pin: `i3_tomb_excuses_a_broken_file_moved_onto_another_scene`; guards: `i3_tomb_catches_a_broken_move_without_its_copy_or_target`.
> A broken file moved onto another scene's file (S651, 466h,

### S652
Status: live excuse.
Oracle: first cited in `check_tombs` (I3-tomb).
Pin: `i3_tomb_excuses_a_late_adoption_dodged_from_another_spelling`; guards: `i3_tomb_catches_a_spelt_dodge_without_the_bytes_or_break`.
> S451 at another spelling of the fold (S652, s202h, s202l):

### S653
Status: live excuse.
Oracle: `moved_off_base` (I3-tomb).
Pin: `i3_tomb_excuses_an_unpaired_scope_crossing_created_late`; guards: `i3_tomb_catches_a_paired_crossing_sent_before_its_create`.
> An unpaired scope crossing (S653, s203h, s203l): a writer moved

### S654
Status: live excuse.
Oracle: `adopted_and_created` (I3-tomb).
Pin: `i3_tomb_excuses_an_opaque_key_adopted_into_a_new_key`; guards: `i3_tomb_catches_an_opaque_tomb_without_its_adoption_or_markers`.
> An opaque key's file that gained an ident by reconcile (S654,

### S655
Status: live excuse.
Oracle: `held_key_version` (I3-tomb).
Pin: `i3_tomb_excuses_a_move_copied_over_by_another_program`; guards: `i3_tomb_catches_a_copy_over_other_bytes_or_lineage`.
> A move, then another program's copy over the moved file (S655,

### S656
Status: live excuse.
Oracle: first cited in `check_tombs` (I3-tomb).
Pin: `i4_opaque_catches_an_adoption_after_a_case_only_folder_move`; guards: `i4_opaque_passes_an_adoption_after_an_edit_or_of_other_bytes`.
> allowed is I4-opaque's question (S656), not this one's. No

### S690
Status: live excuse.
Oracle: first cited in `check_tombs` (I3-tomb).
Pin: `i3_tomb_excuses_a_rewrite_dodged_in_its_own_op`; guards: `i3_tomb_catches_a_same_op_dodge_without_the_act_or_the_bytes`.
> S252 in one op (S690, s273h, s273l): another program rewrote or

### S691
Status: live excuse.
Oracle: `dodge_chain` (I3-tomb).
Pin: `i3_tomb_excuses_a_crossing_created_down_a_dodge_chain`; guards: `i3_tomb_catches_a_broken_dodge_chain_or_a_late_create`.
> A dodge-then-claim crossing down a dodge chain (S691, s321l):

### S692
Status: live excuse.
Oracle: `pushed_as_target` (I3-tomb).
Pin: `i3_tomb_excuses_a_stripped_file_moved_onto_another_scene_and_pushed`; guards: `i3_tomb_catches_a_moved_push_without_its_bytes_key_or_break`.
> S651 with the moved file taken in (S692, s357h, s357l): another

### S694
Status: live excuse.
Oracle: `twin_formed`, `write_landed` (I3-tomb, I4).
Pin: `i4_excuses_a_locked_twin_whose_writes_never_landed`; guards: `i4_catches_a_locked_twin_written_after_it_formed`.
> The op that formed a group of ident twins on a device (S694): the op

### S695
Status: live excuse.
Oracle: first cited in `move_to_r_path` (I3-rename).
Pin: `i3_rename_excuses_a_reuse_delivering_a_key_the_device_never_held`; guards: `i3_rename_catches_a_held_key_moved_inside_the_grace_or_off_r`.
> S695 (s51h, s51l): a source key no batch-time entry

### S696
Status: live excuse.
Oracle: first cited in `check_twins` (I4).
Pin: `i4_excuses_a_locked_twin_whose_holder_got_its_own_version`.
> twins' ident (S696: the holder's own version over its

### S697
Status: live excuse.
Oracle: first cited in `check_p3` (P3). Its key link is `p3_act_names_key` (S719), shared with S703.
Pin: `p3_excuses_a_delete_whose_unadopted_edit_was_superseded`; `p3_excuses_an_edit_elsewhere_before_the_delete_by_key`; guards: `p3_catches_a_delete_after_an_edit_of_another_scene`; `p3_catches_a_delete_whose_unadopted_edit_landed_elsewhere`.
> S697 (291h, 291l): the other device's writer op names the

### S698
Status: live excuse.
Oracle: `shadowed_live_applies` (I3-rename).
Pin: `i3_rename_excuses_a_shadowed_live_key_applying_a_remote_move`; guards: `i3_rename_catches_a_relive_shaped_rename_with_no_live_key`; `i3_rename_catches_a_shadowed_live_key_matching_r_under_grace`; `i3_rename_catches_a_shadowed_live_key_with_an_older_move`; `i3_rename_catches_a_shadowed_live_key_with_an_own_move`; `i3_rename_catches_a_shadowed_live_key_with_an_unrelated_source`; `i3_rename_defers_to_a_tried_stamp_over_the_shadow`.
> S698 (T7): a rename the batch's applying record ties

### S699
Status: live excuse.
Oracle: `p3_stateless_delete` (P3).
Pin: `p3_excuses_a_delete_after_a_stateless_window`; `p3_excuses_lost_pages_in_a_stateless_window`; `s699_seed_581_hosted`; `s699_seed_581_list_only`.
Guards: `p3_catches_a_stateless_delete_with_a_word_between` (answered page, Lost GET, Lost PUT, answered PUT, Lost upload call, and successful sighting alongside a Lost page); `p3_requires_the_stateless_delete_tomb_and_writeback_proofs`. Recording: `s699_records_lost_and_answered_pages`, `s699_records_get_put_and_upload_as_non_pages`.

2026-11-21, S699 ruling by Claude for owed batch 2, adopting the rule in Fable's ruling §3. From the device's state loss through its writer's delete, inclusive, a list or feed page answered `Fault::Lost` gives the engine no row and no cursor. This is the only request the excuse passes over. An answered page, any GET, and any PUT or upload call, lost or answered, still void it. The device must still have stored no tomb for the key from the delete onward, and its write-back must match a stored live version of the file.
> S699 (P3-2; 581h, 581l, s293h, s293l, 701l): state loss before the delete.
> Only list and feed pages answered Lost may occur in that window.
> First sync then downloads the live file back.

### S700
Status: live excuse.
Oracle: `p3_other_device_brought_back`, `p3_move_beat_tomb` (P3).
Pin: `p3_excuses_a_delete_a_writer_s_rename_beat_over_the_tomb`; `p3_excuses_a_delete_whose_mover_push_revived_through_its_child`; guards: `p3_catches_a_move_beating_a_tomb_without_its_evidence`; `p3_catches_a_move_whose_child_line_passes_through_a_tomb`; `p3_catches_a_move_whose_mover_renamed_around_the_push`; `p3_catches_a_move_whose_push_cites_no_tomb_or_never_came_back`; `p3_catches_a_move_whose_push_left_the_renamed_folder`; `p3_catches_a_case_only_respell_beating_a_tomb`.
Rename leg: only a rename out of the fold is a move (`rename_leaves_fold`; L5-791 r2, U7).
> S700 (P3-3; U7): a writer's rename on another device moved

### S701
Status: live excuse.
Oracle: `p3_stale_delete_unadopted` (P3).
Pin: `p3_excuses_a_delete_of_a_scene_moved_before_it_landed`; guards: `p3_catches_a_stale_delete_that_was_adopted_or_sent`; `p3_catches_a_stale_delete_whose_entry_had_moved_on`; `p3_catches_a_stale_delete_with_no_writer_change_behind_it`; `p3_catches_a_stale_delete_a_case_only_respell_beat`.
Rename leg: only a rename out of the fold is a move (`rename_leaves_fold`; L5-791 r2, U7).
> S701 (stale delete; 628's shape): the newer version landed

### S702
Status: live excuse.
Oracle: `p3_tomb_unopenable`, `p3_twin_delete` (P3).
Pin: `p3_excuses_a_delete_of_a_later_born_same_id_twin`; guards: `p3_catches_a_twin_delete_that_breaks_a_clause`.
> S702 (428l, 650h, 650l, 658l): the deleted file was a later-born

### S703
Status: live excuse.
Oracle: `p3_other_device_brought_back` (P3). Its key link is `p3_act_names_key` (S719), shared with S697; the old id-strip arm and its `!writer.broke` refusal are gone.
Pin: `p3_excuses_a_delete_another_device_s_edit_beat`; `p3_excuses_a_delete_another_device_s_rename_beat`; guards: `p3_catches_a_return_with_no_writer_change_behind_it`; `p3_catches_a_rename_beat_whose_move_was_already_held`; `p3_catches_a_return_a_case_only_respell_brought_back`.
Rename leg: only a rename out of the fold explains a return (`rename_leaves_fold`; L5-791 r2, U7). The marker legs are unchanged.
> S703 (S497's sibling for another device; 111h, 152h, 13h,

### S704
Status: live excuse.
Oracle: `p3_deleted_stale_copy` (P3).
Pin: `p3_excuses_a_delete_of_a_stale_copy`, `p3_excuses_only_an_unchanged_respell_after_a_stale_copy_delete`, and `s704_excuses_standard_571_only_while_the_respell_keeps_the_base_bytes` (the Standard 571 schedule at all four delays). The guards include a later version carrying a one-byte edit, in the fixture and in Standard 571's own run.
Excuses a stale copy's deletion when the stored live file survives elsewhere. Every version stored at or after the delete must have the surviving base's exact bytes at a fold-equal respelling of the base's path. Standard 571's later stored version satisfies both conditions.

### S705
Status: live excuse.
Oracle: `p3_tomb_unopenable` (P3).
Pin: `sim_p3_excuses_a_tomb_that_rotted_at_rest`.
> S705 (s227h, s227l): the delete reached the vault (its latest

### S706
Status: live excuse (dodge leg added, L5 oracle job, 2026-11-27; exam 5's Shifted 474).
Oracle: `p3_copy_survives` (P3); the dodge leg is `p3_copy_dodged` in `sim/oracle/p3/links.rs`.
Excuses: as before, where the return is the deleting device's push from the copy's path; or from the copy's free name, when all of these hold: the return's path is `free_name_of` the copy's path; `fold_held_before`: another key's live version stood at the copy's fold in the write log before the return; a batch of the deleting device, no later than the return's `(op, at)`, renamed the copy's path to the return's path, from a source (`BatchSeen::sources`) that read the deleted ident and holds the returned bytes. The id must read at the copy's path from after the copy was made until after the delete (the snapshots are read at the copy's path, never the return's).
Safe because: the batch record proves the pushed file is the writer-made copy, moved once by the engine for a name another key really held (R4 (b)). A re-download or re-upload of the deleted file has no copy act and no such rename source.
Pin: `sim_p3_excuses_a_delete_whose_same_id_copy_stays` (undodged), `s706_shifted_474_follows_the_engine_s_dodge_of_the_copy` (dodged). Guards: the Shifted 474 test's knock-outs (no other key at the copy's name, no dodge rename, the source reading another id, the id leaving the copy before the delete, and a return with other bytes).
> S706 (615h, 615l, s474h): the mirror of S702. A writer act on the

### S707
Status: live excuse.
Oracle: `p4_case_respell_tombed` (P4).
Pin: `sim_p4_excuses_a_case_respell_that_lost_to_a_delete`.
Scope: the excuse reads no bytes, so it covers a respell with the base's bytes up to line endings as well (U7 widened, user 2026-11-27); "same-bytes" below predates the widening.
> S707 (U7's exception, s207, 401l): a same-bytes case-only respell

### S708
Status: live excuse.
Oracle: `p3_tomb_frozen` (P3).
Pin: `sim_p3_excuses_a_tomb_frozen_behind_a_held_name`.
> S708 (396l): the delete reached the vault, but every joined

### S709
Status: live excuse.
Oracle: `p3_copy_took_key_after_crash` (P3).
Pin: `sim_p3_excuses_a_copy_that_took_the_key_after_a_crash`.
> S709 (s19h, s19l): another program's same-id copy took the key

### S710
Status: live excuse.
Oracle: `first_sync_removed_tombed` (I2, P3, P4).
Pin: `sim_p4_excuses_a_name_a_first_sync_removed_with_its_tomb`.
> S710 (659h, s377h; R9, R24): the vault had tombed the act's key

### S714
Status: live excuse (L35, 2026-11-24).
Oracle: `check_removes` in `sim/oracle/removes.rs` (I3-remove, via the `paired` check).
Excuses: a first-sync Keep both / Use synced remove of a local key that cites another key's tomb at the same folded path.
Safe because: the answer's comparison and the earlier Copy prove the local side, and the cited tomb is checked on its own: a tomb, at or before the batch, at the same folded path, with a stamp the key's chain holds. Removing that evidence revives the finding (L35 report, hosted and list-only shifted 227 at 61 and 122 s).
Pin: `l35_oracle_checks_the_copied_first_sync_pair_against_its_tomb`.
> S714: a first-sync answer can pair the removed local key with another key's tomb at the same folded path

### S715
Status: live excuse (2026-11-24).
Oracle: `moved_from_tomb` in `sim/oracle/tombs.rs`, reached from `check_tombs` (`crossed`, `crossed_dodge`, `crossed_unpaired`, `crossed_chain`; I3-tomb).
Excuses: a scope-crossing move whose source meets `s_path` (the path of base `S` under another device's placement-only version `R`, rule B) while carrying the tomb's ident, when the tomb carries `R`'s path on a case-sensitive disk.
Safe because: `placement_under_tomb` proves `R` is another device's byte-identical placement over `S`, `act.ident == tomb.ident` proves the moved file is the tomb's file (not a sibling at `s_path`), and the caller still requires the new key's create to land before the tomb (R4 create-before-vanish; shifted 54 at 0 and 1,000 ms).
Pin: `i3_tomb_excuses_a_crossing_move_from_placement_s_path`; guard: `i3_tomb_catches_an_unlinked_or_uncrossed_move_under_placement`.
> S715 (s54h, s54l): a tomb over another device's placement-only R (rule B, :798) carries R's path, so the move also links from S's path (`s_path`) when the moved bytes carry the tomb's ident.

### S716
Status: live excuse (2026-11-24).
Oracle: `check_renames` in `sim/oracle/renames.rs` (stepping-stone source lookup; I3-rename).
Excuses: a one-link dodge stepping-stone batch that shares `(op, at)` with the follow-up rename batch on the same device when it precedes the follow-up in `summary.batches` order.
Safe because: `summary.batches` records batches oldest-first in execution order, a dodge and its post-412 follow run in the same settle tick without advancing the clock, and the follow still has to pass `move_to_r_path` against R's path with the linked key; reversed batch order or an off-R target still fires (standard 133 at 0, 1,000, 61,000 and 122,000 ms).
Pin: `i3_rename_excuses_a_same_tick_stepping_stone_by_batch_order`; guard: `i3_rename_catches_a_same_tick_stepping_stone_out_of_order_or_off_r`.
> S716 (133h): a dodge and its post-412 follow can run in one settle tick with the same `(op, at)`, so order by `(op, at, batch_idx)`.

### S717
Status: live excuse (2026-11-24).
Oracle: `dirsplit_fold_intermediate` in `sim/oracle/renames.rs`, reached from `check_renames` (the newer-R respelling arm and S90's same-op respelling arm) and `same_fold_intermediate_carry` (S712; I3-rename).
Excuses: a same-fold rename whose target `to` keeps `from`'s directory spelling while adopting R's exact file name (`r_path`'s basename) when every directory segment where `to` and `r_path` differ is inside its active dir-split grace on this device at the batch.
Safe because: during dir-split grace the planner keeps the local folder spelling while applying R's filename change, so the target is the deterministic fold intermediate (`from_dir == to_dir`, `to_name == r_name`, same fold) rather than an arbitrary spelling; settled grace, missing dir-split, wrong filename casing, crossing the split directory, or an up-to-date entry without carried bytes all still fire (standard 694 at 0, 1,000, 61,000 and 122,000 ms).
Pin: `i3_rename_excuses_a_dirsplit_fold_intermediate_respelling`; guard: `i3_rename_catches_a_fold_intermediate_outside_dirsplit_grace_or_off_r`.
> S717 (694h, 694l): during dir-split grace, keeping the local folder spelling while adopting R's filename yields a fold intermediate between `from` and R's path.

### S718
Status: live excuse.
Oracle: `frozen_behind_unopened_holder` in `sim/oracle.rs`, reached from the I2 family.
Excuses: a labelled Frozen wait behind the ident holder at the remote target fold when the holder has no entry and its pending row is Unopenable or NeedsUpdate.
Safe because: the waiting version's bytes are in the vault and R1 keeps the holder's bytes at their local path. If the opened inventory omits the waiting key, its original sealed write supplies the target only when the same version still stands in the vault and a joined peer has the authenticated bytes live. The holder's own pending row is checked separately, so a transit-corrupt holder still fires. An openable holder, a file with another ident, and an unlabelled wait still fire.
Pin: `i2_wait_excuses_a_frozen_key_behind_an_entry_less_r1_held_holder`; guards: `i2_wait_catches_an_unlabelled_wait_behind_an_entry_less_holder`, `i2_wait_catches_a_frozen_key_behind_an_openable_entry_less_holder`, and `i2_wait_catches_a_frozen_key_whose_blocker_names_no_held_key`.

### S719 — an act on the key through reconcile's give-back
Status: live excuse (L5 oracle job, 2026-11-27; exam 5's Shifted 455).
Oracle: `p3_act_names_key` in `sim/oracle/p3/links.rs`, reached from `p3_other_device_brought_back` (S703) and `check_p3`'s `unadopted` (S697).
Excuses: nothing on its own. It widens which acts S703 and S697 count as "on the deleted key": another program's write that leaves an id-less file (an id strip or a fence break; not a folder act, a rename or a delete) at a path that read the key's id on that device just before, where that device's reconcile then adopted the file at that path (a recorded `Summary::adoptions` row at or after the act; fold-equal on a case-insensitive disk).
Safe because: the adoption is recorded, not assumed, and S703 still needs the return to come from that device and carry a marker the act added and the deleter lacked. It is narrower than the old id-strip arm (it adds the adoption proof) and drops that arm's `!writer.broke`, which refused a fence break on purpose. Reversal: job 3j pinned that a fence break (ExtBreak variant 0) fires P3; this ruling (Fable, L5 checker gaps) makes a fence break the same designed outcome as an id strip, because in both reconcile gives the id back and the file goes up as a normal edit (U7).
Pin: `sim_p3_counts_an_id_strip_at_the_keys_path_as_the_keys_edit` (variant 1, and variant 0 as the flipped guard, both clean); `s719_shifted_455_counts_a_fence_break_reconcile_gave_back` (Shifted 455, list at 0 s and hosted at 0 and 1 s). Guards: that test's knock-outs (no adoption, another id at the path before the act, and a return without the act's words).

### S720 — a remove's file is keyed by scope, then by id
Status: live excuse (L5 oracle job, 2026-11-27; exam 5's Standard 739).
Oracle: `removed_file_key` in `sim/oracle/removes.rs`, used by `proof_key_linked` (S171, S215). `remove_entry`'s fold match keeps its chain-ident link: an out-of-scope respelling of an entry's path that reads the entry's id is the entry's file, exiled (job 4). Re-keying that link by path, as the L5 ruling also proposed, flagged Standard 69's designed remove in all eight cells, so it was not built.
Excuses: nothing new in kind. S171 and S215 ask whether the removed file is the proof key's file; the answer now follows R10, mirroring the sim world's `key_and_ident`: out of the id scope a file keys by its path whatever id line it reads; in scope by its id line, else by its path.
Safe because: the key is derived exactly as the engine and the sim world derive it; the tomb must still be the proof key's own, logged at or before the batch; the file must still be copied aside; and an entry for the proof key, when the batch holds one, must still descend to the tomb. It closes the old false pass: an out-of-scope file's remove citing the tomb of the in-scope scene its id line names.
Pin: `i3_remove_excuses_an_out_of_scope_first_sync_remove_on_its_path_key`; `s720_standard_739_keys_an_out_of_scope_remove_by_its_path` (Standard 739, both dialects). Guards: `i3_remove_catches_an_out_of_scope_remove_citing_its_id_line_s_key` (the id line's key, no copy, no tomb of the path key) and the Standard 739 test's knock-outs (the same three on the real cell).

### S721
Status: live excuse (amended by the L5 oracle job, 2026-11-27; exam 5's Standard 754).
Oracle: `placed_base_remove` (I3-remove).
Pin and edited-byte guard: `sim_a_line_ending_flip_at_a_respelled_placement_loses_to_a_newer_tomb`; `s721_standard_754_removes_a_placed_base_under_an_unseen_tomb` (Standard 754, hosted, 0 and 1 s), with knock-outs: no placement rename, no stamp for the proof key (first sync's shape), another key's id, and edited bytes.
Excuses an entryless-by-path remove when the proof key's saved stamp (`batch.stamps`, never the one-key-per-path `batch.entries`) descends to the cited tomb, the removed ident names that key, the device has applied a placement of its base at that fold, and the removed bytes equal the base up to line endings. The placement may have been respelled inside the fold. A writer move out of the fold into that path breaks its link to the placement.
Amendment (754): the placement batch held the base when the vault's latest version of the key then was the base, **or a tomb whose chain descends from the base** that the device had not seen yet (its stamp for the key was still the base's). In Standard 754 d0 dodged its unchanged scene to `scene1-2.md` at op 78, after d1's tomb (op 37) and before d0 saw it.

### S722 — the fold group's winner, pushed as its own key
Status: live excuse (L5 oracle job, 2026-11-27; exam 5's Standard 739 hosted and Shifted 485).
Oracle: `frozen_group_winner` in `sim/oracle/hygiene.rs`, reached from `check_frozen` (X-frozen).
Excuses: an X-frozen for a file PUT at a fold twinned on its writer, when all of these hold: the pushed path is the bytes-smallest twin in the device's last scan at or before the push (R0: "otherwise the smallest by bytes"); the pushed bytes are that path's file (`hash_snaps`); the push is keyed as that file keys (R10: out of the id scope with no ident, in scope with its ident equal to its id line); no entry of the device names another twin (no batch-time entry at another twin's path, and no earlier push of its own there); and the device had sighted no other key with a logged version at this fold (`put.sighted`).
Safe because: the winner is chosen exactly as the engine chooses it, the bytes and the key are the winner's own, and a device that knew of an entry or of another key at the fold fails a clause. A shadow pushed, a held twin escaping behind a known key, and another file's bytes or key sent from a twinned name all still fire.
Pin: `s722_standard_739_pushes_its_fold_group_s_winner` (Standard 739, hosted), with knock-outs: an ident on the path-keyed push, an entry at the other twin, a sighted rival at the fold, and another file's bytes; `s722_shifted_485_pushes_its_fold_group_s_winner` (both dialects, no X-frozen).

### S723 — a first claim's dodge whose file then left under its key's tomb
Status: live excuse (L5 oracle job, 2026-11-27; exam 5's Standard 754 hosted at 61 and 122 s).
Oracle: `dodge_left_by_tomb` in `sim/oracle/renames/evidence.rs`, reached from `check_renames`'s `-n` sibling arms (I3-rename).
Excuses: an I3-rename `from → to` in batch B of device D, when all of these hold: `free_name_of(from, to)`; the source names key K by D's latest writer act there (`rename_source_key`), and D holds no entry for K (`B.stamps`) and none at `from` (`B.entries`); another key's live version holds `from` in R (`tenant_holds`); D's own create of K (`base: None`) was refused, not stored and not lost, at or before B; a later batch of D copies `to`, removes it citing K, and drops exactly the bytes the rename moved (`B.sources[from]`); K's latest logged version at that batch is a tomb; and D stored no live version of K from B on.
Safe because: the rename moved D's own unsynced claim off a name another key really held (R4 (b)), and the file then left by a copied remove under its own key's tomb with unchanged bytes (first sync's Keep both, R24). No name and no word is lost, and I3-remove still judges the remove. Claude's ruling (L5-3c §2.6): the `Frozen` hold for a key that answers 412 and then NotFound with no entry (`docs/sync-e2.md`, the 412 path) binds normal rounds only, not first sync.
Pin: `s723_standard_754_dodges_a_claim_that_left_under_its_tomb` (Standard 754, hosted, 61 and 122 s), with knock-outs: an entry for the key at the dodge, no refused create, the remove citing another key, the key live at the remove, no copy, and other bytes removed.

### S724 — HP-promise's age allows clock skew between proof and append
Status: live excuse (E6 L5, the 30-day rule, 2026-11-28; updated for Job B vouched markers, 2026-11-30; the `HistoryProof` mix's `ClockSkew` and `HistoryClock`'s `WallStep`).
Oracle: `check_blob_promise` in `sim/oracle/history_proof.rs` (HP-promise), from `TrueBytes::{skew, wall_skew}` and `AppendSeen::{skew, min_wall_skew, max_skew}` in `sim/world/history_proof.rs`.
Excuses: a named blob whose true bytes are 30 days old or more at the append's send, by the world's clock, when (a) for own bytes, the age is still under 30 days plus how far the writer's injected elapsed clock offset fell between the bytes' event and the send, or (b) for vouched bytes carried through an archive marker, the age is still under 30 days plus `max(0, bytes.wall_skew - append.min_wall_skew) + max(0, append.max_skew - append.skew)`.
Safe because: the engine stamps an own proof and judges its age on the writer's elapsed clock, and judges a vouched marker's initial age from the writer's wall reading at `revouch` plus elapsed time since `revouch` (never making a marker younger than the prover's wall reading); only a prover's ahead wall clock, a voucher's behind wall clock, or a falling elapsed offset makes the engine's age smaller, and the excuse is bounded by that exact difference.
Pin: `hp_promise_ages_own_bytes_at_30_days_plus_the_skew_fall_between_events` and `hp_anchor_and_vouched_promise_require_a_matching_marker_and_anchor` (`sim/oracle/history_proof/tests.rs`); `a_skewed_clock_ages_proofs_on_its_own_time` (`sim/tests/history_proof.rs`).

### S725 — a refused create's descriptor that echoes the request after a lost send
Status: live excuse (E6 L5 §4, the `HistoryProof` mix's `Contradict412 { Echo }`; recorded in job A's commit 6; narrowed by A2 commit 3, H1; tied to its event by A2 commit 5, M1).
Oracle: `own_bytes` in `sim/oracle/history_proof.rs` (HP-promise and HP-dispute) reads a `Truth::Echoed` entry, which `reply_records` in `sim/world/history_proof.rs` makes only for a seal in `lost_seals`; `ProofEvidence::echoed` counts them.
Excuses: the echo itself stands as the device's own bytes of the echoed tuple, at that event: for that device's later appends in the same session, aged from the event and settling a dispute only after it, when the device took a 412 whose descriptor stated the request's own hash, size, and part count while the key held other bytes, and that device's earlier send of the same seal in the same session got no usable reply (a lost, cancelled, or edge fault, an unusable response, or a receipt the door refused).
Safe because: after a lost send, a descriptor that states exactly the sent bytes is what that write landing late looks like, and no client can tell the two apart without reading; the engine takes the echo only then (`echo_proof`). An echo of a first send is no such write (every seal starts with a random nonce), so the engine reads, and the oracle makes no entry. Being an event, it excuses nothing about other devices, other sessions, earlier appends, or ages past 30 days from it. Counted (`echoed=` in the exam's `TMP-history-proof` line).
Pin: `hp_promise_needs_true_bytes_of_the_last_stated_tuple` (a `Truth::Echoed` entry is own bytes; a count alone excuses nothing) and `hp_promise_reads_the_writers_own_events_in_the_appends_session_and_epoch` (not another device's, another session's, or a later one), `sim/oracle/history_proof/tests.rs`; `an_echo_of_a_first_create_is_read_and_not_excused` (`sim/tests/history_proof.rs`).

### S726 — a write receipt's version lie over the bytes it stored
Status: no excuse since A2 (ruling (a) on H1): the promise holds the version as the server's label, checked against every later statement and never authenticated. A2 commit 5 makes every receipt the door accepts a `Truth::Acknowledged` entry of the tuple it stated, so a lie about the version alone is inside the promise; `ProofEvidence::misversioned` counts it.
Oracle: `own_bytes` in `sim/oracle/history_proof.rs` (HP-promise and HP-dispute), from the `Truth::Acknowledged` entries `reply_records` makes in `sim/world/history_proof.rs`.
Excuses: nothing beyond the promise: the receipt is the device's own proof that it sent the bytes and was told they were stored at that label, at that event, for that device's later appends in the same session.
Safe because: the request names no version, so the door cannot judge one (B1 sees key, hash, size, and parts only); the bytes are truly stored and readers fetch by key, and the manifest row names no version. The lie is caught at the next statement: a true row disputes the lied label and the ledger entry goes. Counted (`misversioned=`).
Pin: `every_receipt_lie_on_a_history_create_publishes_with_no_hp_finding` (kind 4 only), with `hp_promise_needs_true_bytes_of_the_last_stated_tuple` (a `Truth::Acknowledged` entry is own bytes).

### S727 — HP-request counts no refused, rejected, or transport-failed listing
Status: live excuse (E6 L5 job S commit 1, 2026-11-29; extended in Job B for transport retries and per-send epoch attribution, 2026-11-30; `HistoryClock` `ServerPause`, `HistoryLies` `RevertTuple`, and `HistoryProof` `EpochBump` / `LoseReply`).
Oracle: the `ListingSeen` record in `sim/world/history_proof/records.rs`, counted by HP-request in `sim/oracle/history_proof.rs` (`LISTINGS_MAX`).
Excuses: a first listing page (`List { after: None }`) whose reply is a budget 429 (`Fault::Budget`), a transport fault with no server answer (`Lost`, `Cancelled`, `Edge`, `UnusableResponse`), or a hosted page with no cursor (`complete_page`) is not recorded as a complete listing. Each counted listing is attributed to the proof epoch the device held at send (`device_epoch`), so a listing that discovers an epoch bump charges the old epoch rather than the new epoch's reconciliation listing.
Safe because: a budget 429 or transport drop never delivered a listing, a cursorless page is rejected, and an epoch-mismatched listing ran under the old epoch before `Retry` reconciled the new epoch. Any other reply in the same epoch (including `ThinningBusy` or other faults) still counts, so a session that truly lists twice in one epoch is still caught.
Pin: `s727_a_listing_a_budget_pause_refused_is_no_listing` (`sim/world/clock.rs`), `live_receipt_lies_raise_no_finding` (seed 10) and `b1_m3_pre_anchor_disputes_and_lost_anchor_retries_raise_no_finding` (seed 429, `sim/tests/history_proof.rs`).

### S728 — HP-request excuses one recovery listing provoked by a repeated read-path mismatch
Status: live excuse (`#18`, 2026-12-01; `HistoryClock` seed 467 where a session runs an anchor listing and later encounters a silent delete `OmitDelete` on a live pointer's blob).
Oracle: `ReadMismatchTracker` in `sim/world/history_proof/mismatch.rs`, setting `ListingSeen::mismatch_relist` in `sim/world/history_proof/records.rs`, skipped by `HP-request` in `sim/oracle/history_proof.rs`.
Excuses: a single complete listing (`List { after: None }`) in `(dev, session, epoch)` immediately following a wire-observable two-wave read-path mismatch on the same stated `f/` or `b/` key (`Get`/`GetRange` returning `404 NotFound` or another version than the wire-stated row, an intervening incremental `Changes` wave, and a second contradicting `Get`/`GetRange` on that same key with no intervening matching read, gone marker, or completed listing).
Safe because: the tracker reads only wire replies (no engine state), requires two contradicting waves separated by a `Changes` wave on the same key in the same `(session, epoch)` (so neither a single History dependency 404 nor multiple mismatched range spans in one wave earn credit), grants a one-shot credit consumed by the next complete listing, and expires any unused credit as soon as a subsequent incremental `Changes` wave runs instead of a listing. Any second unprovoked listing, or any extra listing after a single mismatch recovery, still fails `HP-request` under `LISTINGS_MAX = 1`.
Pin: `s728_tracker_requires_repeated_mismatch_and_grants_one_shot_credit` (`sim/world/history_proof/mismatch.rs`), `s728_mismatch_relist_excuses_one_provoked_listing_only` (`sim/oracle/history_proof/tests.rs`), and `issue_18_history_clock_seeds_147_331_467_pass_all_delays` (`sim/tests/history_proof.rs`).

### S530
Status: live excuse. Named only in `sim/tests/i1.rs`: the current name of lane A’s S471, the I1c id-only put-back (DQ-A20).
Oracle: `id_put_back` (I1c).
Pin: `i1c_excuses_an_id_only_put_back`; guard: `i1c_catches_a_put_back_that_changes_more_than_the_id`.
> id-only put-back (I1c, DQ-A20; lane A's S471): the same batch wrote
## Retired: the uncovered-cut hold (no S-id)

Until A3 commit 2 (2026-11-28), `history_proof_holds` in
`sim/world/history_proof.rs` excused any Conflict hold at quiescence
whose staged cut no longer covered the device's floors ("uncovered cut",
checked before every other reason). It hid the L5 stall: a version staged
during a live write, held for the whole session. Since the engine
restages such a cut (`I-history-restage`), the excuse is gone: a hold that
also left the cut uncovered is HP-live ("Conflict, cut also uncovered"),
counted in the exam's `held_uncovered` column.
Pin: `a_checkpoint_staged_before_its_live_write_lands_publishes_with_no_hold`
(`sim/tests/history_proof.rs`); with the old Conflict planted back in
`poll_history_write`, it, the mix test and `live_receipt_lies_raise_no_finding`
fail on HP-live; with the excuse back as well, only its publish assert fails.

## Retired: HP-live's Conflict-only skip (no S-id)

Until the L5 A4 job (2026-11-28), `history_proof_holds` skipped every
device at quiescence that was neither waiting on a read nor held as
exactly `Conflict`, and looked at the cut only inside that branch. A
stall that set no Conflict (a restage that never ran, or one that failed
into `Preflight`, `InvalidIntent` or `CounterExhausted`) passed unseen
(L5 final review, M2). Now `hold_reason` names an uncovered cut whatever
the hold ("cut uncovered" with no hold or a benign one), and every hold
but `Capacity`, `Reserve` and `ClosedInterval` (space, the reserve's
wait, a closed interval: none a proof decision). The swap excuse still
covers only a Conflict hold on the swapped blob with its cut covered.
Pin: `m2_hp_live_names_an_uncovered_cut_and_every_proof_hold`
(`sim/world/history_proof.rs`) and
`a_checkpoint_staged_before_its_live_write_lands_publishes_with_no_hold`
(`sim/tests/history_proof.rs`): with the restage in `poll_history_write`
turned into a plain return (a stall with no hold), it fails on HP-live
("cut uncovered"); with the skip back, only its publish assert fails.

## Retired: the swapped-bytes excuse for a waiting read (no S-id)

Since A3 commit 3, a History dependency read whose bytes do not prove
leaves the version waiting (`I-history-read-waits`), not held. Until the
L5 A4 job (2026-11-28), `history_proof_holds` excused a device still
waiting at quiescence when the blob it waited to read was one this
session was served swapped bytes of (`swap_excused`, checked first for a
waiting read). The excuse was never needed: quiescence heals the swapped
bytes before its rounds settle, and a settled round sends the read
again, so a device still waiting at the end waits for good, which is the
regression A3 commit 3 guards against. Every waiting case in the mix
comes from `SwapBytes`, so with the excuse the exam was blind to it
(L5 final review, M1). Now a device still waiting is always HP-live,
"waiting on a read that did not prove". The swap excuse stays for a
Conflict hold only (`held_excused`, "swapped bytes").
Pin: `a_read_served_swapped_bytes_waits_and_publishes_once_the_server_is_honest`
(`sim/tests/history_proof.rs`): after the heal and a settled round the
version publishes and nothing is held or excused. With the wait never
ending (`history_read_waiting` ignoring the settled round), it fails on
HP-live; with the excuse back, only its later asserts fail.

## A History head read's three rounds in the scans check (no S-id)

Since the L5 open triage (2026-11-28), `check_scans` in
`sim/oracle/hygiene.rs` allows a hosted device three scans in the final
window (the last loud pass and the three quiet ones), not one, when it
read a History head there (`read_history_head`: a `h/` GET on the read
lane at or after the window's start).
Excuses: the head's discovery round, the confirmation fetch that
`needs_confirmation` forces after the head's GET, and the release round
(`history_release_ready`); every round scans.
Safe because: the extra scans are tied to the read that causes them, in
that window, on that device; a device with no History head read there
keeps the old allowance of one, and quiescence still needs three quiet
passes. The restages (A3 commit 1) publish versions late in quiescence,
so the last loud pass can be another device hearing the last one (seeds
41 and 117 of the exam, every delay).
Pin: `a_history_head_read_past_rest_scans_in_its_three_rounds`
(`sim/tests/history_proof.rs`).

## Parked faults (no excuse yet)

`DropWithReceipt`, `SnapshotRemote` and `RestoreRemote` (A2 commit 6,
L1) are parked until triaged (2026-11-28). The `HistoryProof` generator
no longer draws them (`history_proof_ops` in `sim/scenarios/history.rs`),
so no excuse covers them and none is owed yet. Drawn, they brought live
findings (I2, I2-wait, X-client, P1, I2-base, I3-chain, F1, scans,
H-hold, X-noop, P4, X-base, HP-live) that nobody has ruled engine or
oracle. Only their pin runs them:
`l1_a_dropped_write_and_a_remote_restore_fire_with_no_hp_finding`
(`sim/tests/history_proof.rs`). The triage job draws them again and adds
an entry here for any excuse it rules safe.

**`DropWithReceipt`, triaged (L5 open triage, 2026-11-28): no excuse is
owed.** Every finding it brought (I2, I2-wait, X-client, P1, I2-base, P4
in 14 seeds, the same at all four delays) came from a drop still armed
when quiescence started: it fired on a blob write during the passes,
after the remote's heal had already put dropped blobs back, so nothing
ever restored it. Quiescence now disarms it (`disarm_drop_with_receipt`
in `sim/world/history_proof.rs`). Drawn again with that disarm, all 128
seeds converge with no finding at every delay (40–42 drops fire and
heal). While a drop stands, the reading device holds the key and shows
"a key missed its fetch", and the writer keeps its text. Pin:
`a_drop_still_armed_at_quiescence_is_disarmed_by_the_heal`
(`sim/tests/history_proof.rs`). Its roll stays parked until the restore
is ruled on too.

## Method note

The numeric section above was extracted, not hand-written: for each id,
one matching comment line in `oracle.rs`, the defining function (the
function whose doc comment introduces the id, else the function of its
first cite), the checks that reach it, and the pin and guard tests from
`tests.rs`. Oracle.rs ids are matched with a case-sensitive two-or-three
digit pattern; `tests.rs` pins are found as pin, guard, or control
comments, each mapped to its enclosing test function. Lowercase cell ids
never match. A `Pin:` line names the excusing test and its guard, never
a fixture builder: builders such as `s391_summary` carry no test
attribute, and the tests are the functions that call them. The three
L15 entries at the top were written by hand from the commit message,
the trace synthesis, and the pin tests, and are the model for upgrading
the rest.
