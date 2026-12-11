# Engine map: a sync round, and the app around it

For an agent that must change sync behaviour. Cite by file and symbol;
line numbers go stale. All engine paths below sit under
`crates/kalem-sync-engine/src/`. The app side is split across workspace crates:
`sync/*` (`app/*` in the legibility checker) sits under `crates/kalem-sync-shell/src/`,
`core/*` under `crates/kalem-core/src/`, `core/ai/*` under `crates/kalem-ai/src/ai/`,
and Tauri commands (`commands/*`) under `src-tauri/src/`. Two engine exceptions:
`crypto` and `strict` live in the `kalem-sync-crypto` crate
(`crates/kalem-sync-crypto/src/`), re-exported as `kalem_sync_engine::crypto` and,
within the engine, `crate::strict`. This map names them by module path. Page 3 lists
the guarded invariants and the functions that own them.

## Page 1: a round through the engine

A round starts at `Engine::poll` in `engine/poll.rs`, which answers a
`Step`: `Io` (one local or remote op, answered by `finish` in
`engine/complete.rs`), `Persist` (write the device file, then the
state file), `Ask` (a question, answered by `Event::Answer`, never by
`finish`), or `Wait` (with an optional time). `Engine::event` in
`engine/status.rs` feeds in local changes, hints, answers, and account
and meta views. `Engine::finish` in `engine/complete.rs` lands each
result (`Done::Local`, `Done::Remote`, `Done::Persisted`). Every driver
judges a remote reply once with `Engine::judge_remote`, reports the
judged reply, and lands it through `Engine::finish_judged` in
`engine/epoch.rs` (`I-judge-once`), which refuses
replies that no longer match the work in flight: an epoch change holds
the epoch, `Fault::ThinningBusy` on a fenced `Put` sets
`thinning_until` (on any other op it becomes `Fault::Busy`), and
`Fault::HistoryReserve` on live work, a `HistoryGet`, or an
`EpochCleanup` sets `history_reserve_retry_at`.
Only a matching reply reaches `finish` as `Done::Remote`. The free
functions `drive` and `drive_bounded` in `engine/drive.rs` step one engine
until it waits. The scheduler in `sched.rs` decides what is due; the
planner `plan::plan` in `plan/round.rs` turns state plus views into a `Plan`;
`post_plan` in `engine/plan_hook.rs` applies the plan's pauses and
asks, and raises the queue. Search for `poll`, `maybe_plan`,
`post_plan`, `plan_settles`, and `first_sync_quiet` (`maybe_plan`,
`post_plan`, and `first_sync_quiet` in `engine/plan_hook.rs`) to find
the round's spine.

During a hosted History hold, `post_plan` keeps withheld candidates
owed in `SyncState::pending` (through `publish_plan_pending`);
`defer_history_plan` only marks the authority wait. For an unsettled download with
no state file, `open_vault` in `sync/worker/books.rs` offers a guarded
install. `post_plan` keeps independent create-new writes on entryless
keys and their linked adopts and receipts. The ordinary Pre save
records `SyncState::provisional` and the receipts before Apply. On a
seeded reopen, that mark keeps first sync open. After History coverage
releases the hold, the ordinary first-sync ending clears it.
`engine/history_read.rs` derives `history_wait`, and
`sync/snapshot.rs` reports it with the provisional mark.

The rest of `engine/`:

- `engine/fetch.rs`: `poll_fetch` asks for the next list or feed page,
  then the targeted GETs. In `engine/fetch/page.rs`, `complete_page`
  takes a good page, `page_fault` judges a bad one, and `rows_done`
  ends the rows. In `engine/fetch/get_list.rs`, `build_get_list` picks
  the GETs and `reconcile_get_version` handles a GET that serves another
  version than its row.
- `engine/push.rs`: `poll_push` sends the resend, then the queue.
  In `engine/push/seal.rs`, `seal_checks` and `seal_pointer_inner`
  seal and stamp a write. `engine/push/floors.rs` holds the older-copy
  consent helpers and `drop_invalidated_writes_and_rescan`.
- `engine/persist.rs`: `dirty`, `owe_live_save`, `owe_park_persist`,
  `emit_persist`, and `complete_persist`.
- `engine/poll.rs`: the spine (`poll`, `poll_idle`), `view_object`,
  and `next_wake`. `poll` calls `poll_local` and `poll_execute` in
  `engine/local_apply.rs`.
- `engine/status.rs`: `status`, `event`, `answer`, `apply_retry`, and
  the taps (`take_bulk_grant`, `take_quota_delete`).
- `engine/local_apply.rs`: `complete_scan`, `complete_apply`, and the
  Apply floor recheck.
- `engine/history_read.rs`: the History inventory and head walk, and the
  History holds and waits.
- `engine/harness.rs`: the test harness (`cfg(test)` or the `sim`
  feature).
- `state/history.rs`: the durable History read state, `HistoryState`
  (floors, heads, inventory rows, `exact_gaps`), `GapReason`, and
  `HeadRecord`.
- `hist/codec.rs`: History v2 wire payloads, `Manifest`, `Materialized`,
  and `HeadEvidence`.
- `shared/`: always-compiled pieces the app driver and the simulator
  share (`SplitMix64`, `view_batch`, `ContractControl`).
- `kalem_sync_crypto::strict` (engine alias `crate::strict`): strict hand-JSON reading for sealed meta
  and the state file; a misshapen field refuses the whole value.

### E6 L2 runtime pieces

- `Status::write_stop` holds `WriteStop::ClockExhausted` when
  `clock_exhausted` in `engine/status.rs` sees `state.lamport` at
  `INT_MAX`. `poll_push` then ends the round without sending.
- `Status::hidden_rows` counts witnessed keys missing from a complete,
  covered view with no local file, entry, or pending row
  (`recompute_hidden_rows` in `engine/complete/view.rs`). It reads 0 unless
  the cut is complete and the vault has History heads, all covered.
- `Status::history_hold` (`HistoryHold`: why the reader has no cut) and
  `Status::history_wait` (`HistoryWait`: the vault-wide notice or hold;
  `HistoryWait::Damaged` stays visible even after `history_damaged_only`
  releases live History authority) both come from `engine/history_read.rs`.
  `Status::history_can_restart` (from `engine/history_write/view.rs`,
  mirrored to `SyncVaultStatus::history_restart` unless a worker restart
  request is already pending) reports when same-book restart is available.
  `status_parts` in `sync/snapshot.rs` drops `history_hold`; the app
  shows only `history_wait`.
- `thinning_until` and `thin_recheck_owed`: `finish_judged` sets both
  on `Fault::ThinningBusy` for a fenced `Put`; on any other op the fault
  becomes `Fault::Busy`. `finalise_view` clears them after a proven
  thinning recheck, and `apply_retry` clears `thinning_until`.
- `history_reserve_retry_at`: `finish_judged` sets it when live work
  (`List`, `Changes`, `Get`, `Put`), a `HistoryGet`, or an
  `EpochCleanup` meets `Fault::HistoryReserve`, and `poll` waits until then.
- `Engine::offer_guarded_install` in `engine/init.rs` marks a freshly
  fetched book for the guarded install. `open_vault` in
  `sync/worker/books.rs` calls it. `strip_guarded_install` in
  `engine/plan_hook.rs` keeps only the writes it allows.

### History floor recovery

The shared recovery rule applies in vaults with History heads.
`floor_unmet` in `plan/verify.rs` requires a floor and a cut that
shows an absent row, an authenticated file or tomb below the floor,
or the entry's own version with an entry stamp below the floor.
`copy_known` requires a local entry at or above that floor.
`below_floor` still guards receive work independently.

| Current cut | Known local copy | Older local copy or no entry |
| --- | --- | --- |
| Missing after the E2 absence check | Touched work re-uploads create-only. Unchanged work asks Upload again. | A local file needs per-file Upload older consent before a create-only PUT. An entryless witnessed key with no local file is counted without a request. |
| Present below the floor | After an exact reread at 60 seconds, keep the served bytes as a conflict copy and repair with `If-Match` against that version. | After the reread, ask for per-file Upload older consent if the known entry reaches the served stamp. A newer served copy or a key with no entry waits. |
| At or above the floor | Ordinary guarded Apply. | Ordinary guarded Apply. |

`plan_key` raises the consent question. `post_plan` and
`push_invalidated_by_floor` share `push_needs_older_consent` so both
planning and send admission honor it. Consent applies to the floor
under which it was given. `date_doubts` and `doubt_recheck_due` pace
exact reads, including during incremental silence. The Apply check
allows a preserving Copy in the known-copy rollback plan. New sends
stamp above both the floor and the clock. Clock exhaustion retains
dues and stops sends while reads and Apply continue.

The three mid-round rechecks can invalidate a planned Apply
(`apply_invalidated_by_floor` and `abort_apply_and_rescan` in
`engine/local_apply.rs`), a queued write (`push_invalidated_by_floor`,
`resend_invalidated_by_floor`, `sending_invalidated_by_floor`, and
`drop_invalidated_writes_and_rescan` in `engine/push/floors.rs`), or a
below-floor adoption. The adoption recheck is written out three times:
in `post_plan` (`engine/plan_hook.rs`), `complete_apply`
(`engine/local_apply.rs`), and `confirm_push` (`engine/complete/confirm.rs`).
FloorGrid recorded 172 Apply aborts, 172 write drops and 168 adoption
rejections. The engine counts them in `recheck_apply_aborts`,
`recheck_write_drops`, and `recheck_adopt_rejects`, read through
`Engine::recheck_gate_counts`. FloorGrid's two 512-cell runs matched byte for byte and converged, with zero
protected findings, honest F1, X-stamp, H-floor, H-stamp, H-hold or
missing writer copies. The final 5a comparison also matched all
8,704 Standard and Shifted cells across the two dialects, 1,024 Faults
cells, 512 HostedGov cells and 512 DamagedHead cells. Steps 9–11 are
outside the engine. See the [known issues](sync-e2-known-issues.md#e6-l2-history-head-coverage)
for the accepted Adopt resend and the cold-reader limit.

The local suite proves History tip and parent CAS against the pinned
fake, completion for both valid and repaired heads, and the
provisional edit's survival through completion. The staging steps for
this work are in [sync-e4.md §3](sync-e4.md#3-the-staging-app-variant).

When a fetch waits for the read lane, `poll_fetch` can scan and read
locally. When the remote view is ready, `plan_after_fetch` compares
the epoch from the scan's start with the latest local change and
checks for a hook death since the scan began. If either check requires
a fresh scan, `Stage::Local` scans and reads again with the completed
remote view, including the cached view used after two failed pages
(S93). Complete scans still advance the vanish history in scan order.

`plan/key.rs` holds the per-key planner `plan_key` with its adoption
helpers (`adopt_file`, `adopt_tomb`); `plan/r5.rs` holds the R5 rule
`plan_r5`, and `plan/r5/remote_rows.rs` holds its receive helpers
(`plan_tomb_entry`, `apply_newer_file`, `remote_is_same_tomb`,
`clash_keep_ours`, `one_ident_one_file`). `plan/r5/eol.rs` holds
the EOL forms. `plan/receive.rs` keeps
`merge_fields` and `never_moves`; the cross-key passes live in
`plan/claims.rs` (`plan_claim_renames`), `plan/placements.rs`
(`plan_placements`), `plan/merges.rs` (`plan_merges`), and
`plan/applying.rs` (`plan_applying`); and the first-sync planner
`plan_first_sync` lives in `plan/first.rs`, with its answer applier
`apply_first_answer` in `plan/first/answers.rs`. The other planner modules: `plan/batch.rs` orders
the batch (`order_ops`, `order_owned_ops`, `plan_unstash`);
`plan/bulk.rs` is the bulk guard (`count`, `trips`, `ask`);
`plan/clash.rs` holds the clashes and the 412 path (`plan_clash`,
`after_412`); `plan/layout.rs` settles names and folder spellings
(`layout`, `collisions`); `plan/opaque.rs` derives the received-opaque
set (`opaque_set`); `plan/sender.rs` orders the pushes (`order`,
`is_claim`); and `plan/verify.rs` is the receive check, with the floor
predicates `below_floor`, `floor_unmet`, and `copy_known`. `plan/scope.rs` judges scope, `plan/types.rs`
holds `Plan` and `PlanCtx` (which carries `first_sync_settled`), and
`plan/adopt.rs`'s `adoption_new_key` (self-adoption, T8) and
`plan/r5/identity.rs`'s `key_change_new_key` (a key change whose new key holds
the old base's bytes, tried after the adoption, T10) match a vanished
key to its new one. State lives in `state.rs` (`SyncState`, with
`adopted_reports`), views in `local.rs` and `remote.rs` (the in-memory
remote is `remote/mem.rs`), keys and idents in `model.rs`, sealed meta
in `meta.rs`, paths in `paths.rs`, and the synced-History manifest
rules (E6, fixed at E1) in `hist.rs`.

The top-level planner entry is `plan::plan`, called twice or three
times per round from `maybe_plan` in `engine/plan_hook.rs`.
`plan/first/compare.rs` holds `same_name_pairs`,
`differs_only_in_id_line`, and `is_different_book` (the first-sync
book check). `first_sync_reopens` (also in `plan/first.rs`) is the L15
helper that both `plan_first_sync` and `log_cover_ended` (in
`engine/plan_hook.rs`) use. Keys come from `VaultKeys::key_of` in
`vault.rs`; `model.rs` holds only the `Key`, `Ident`, and `IdentOf`
types.

The governor in `gov.rs` gates every request. In `gov/admission.rs`, `Governor::admits` gates
vault lanes and `budget_hold` answers the budget rule's governor half (`I-budget-rule`),
`admits_account` gates account calls,
`wait_until` and `wait_until_account` name the next opening.
`report_remote_charged` in `gov/outcomes.rs` is every driver's funnel for vault ops,
reached through `report_judged` with the engine's judged reply (`I-judge-once`): it
spends pace and the day, debits the reply's charged bytes from the
download headroom even when the body was lost, then maps the result
through `report`. `report_remote` wraps it with the body's own charge;
only tests call it. `report_account` does the same for account calls,
while `report` only maps an outcome onto backoff. `note_account`
adopts pauses from the account view, and `set_stop` with `clear_stop`
holds the sticky stops. `SharedGovernor` is the `Clone` handle over
`Arc<Mutex<Governor>>`. The app owns one per account (see page 2).

`hosted/` speaks the server: `hosted/auth.rs` (`classify_login`,
`Signup`, `SignedIn` with `wrap_pw`, `RecoverBegun`, `RecoverFinish`,
`RecoveryKit`, `unpin`), `hosted/auth/account_calls.rs` (`Device`),
`hosted/account.rs` (`AccountView`,
`MetaView`, `checkout_open_url`, `Notice`), `hosted/objects.rs` (ranges,
uploads), and `kalem_sync_engine::crypto` (`crypto::derive` for
`master`, `auth_key`, `unlock_key`, `recovery_auth`, and
`recovery_unseal`; `crypto::envelope` for `seal` and `open`;
`crypto::wrap` for `seal_wrap_pw` with `open_wrap_pw`, `seal_wrap_rec`
with `open_wrap_rec`, `seal_device_label` with `open_device_label`,
`new_account_key`, and `new_recovery`; `crypto::secret` for `expose`
and `random_array`).

Where the five behaviours live:

- First sync: `Binding::first_sync` in `engine/interface.rs` with `first_done` in `engine.rs`,
  `plan_first_sync` in `plan/first.rs`, `first_sync_quiet` in `engine/plan_hook.rs`,
  and the comparison/resolved-pause helpers (`clear_resolved_first_sync_pause`) in
  `engine/plan_hook/first_sync.rs`. Search for `first_done`, `first_sync`, and
  `Pause::FirstSync`.
- Vanish: `vanish_candidates` in `engine.rs`, needing the file absent
  from two successive complete scans. It is computed in
  `engine/local_apply.rs`'s scan completion (`complete_scan`'s
  `std::mem::replace` of `prev_absent`), an incomplete scan clears
  both `prev_absent` and `vanish_candidates`, and `plan/round.rs` consumes it
  through `PlanCtx::vanish_candidates`. Search for
  `vanish_candidates` and `prev_absent`.
- Adoption (self-adoption, T8/T12): `LocalView::adopted`
  (`AdoptedFile`: path, id, bytes' hash before), remembered across
  scans as `SyncState::adopted_reports`, matched by
  `adoption_new_key`, with `key_change_new_key` as the fallback (T10).
  Note that `adopt_file` and `adopt_tomb` are something else: they
  adopt remote versions into state.
- Holds: `hold_of`, `held_lands_theirs`, `name_frozen_wait`, and
  `name_wait` in `plan/holds.rs`, with notices per key. Search for
  `Hold`, `Frozen`, and `parked`.
- The L15 cover: `first_sync_settled` (a `BTreeSet<Key>`, memory only, never
  persisted) is filled by `mark_settled_at_rest` in `engine/local_apply.rs`
  on each complete scan with no unreadable in-scope file while first
  sync lasts, and only grows. `maybe_plan` passes it in `PlanCtx`
  only when no `Pause::FirstSync` ask stands, and `plan_first_sync`
  skips covered live keys. If the first-sync plan has no work, first
  sync ends and the round plans normally; if not, the round plans
  again without the cover. The `cfg(test)` `log_cover_ended` in
  `engine/plan_hook.rs` records the keys the cover let through in
  `settled_ended`, which the sim reads (no print). Search for
  `first_sync_settled`, `mark_settled_at_rest`, and `settled_ended`.

Name clash warning: "cover" means two unrelated things. The engine's
L15 `first_sync_settled` with `mark_settled_at_rest` is one; the app's D2.7 History
cover (`worker::first_sync_cover`, `SyncAsk::FirstSync` with `cover`,
`covered`, and `uncovered`) is the other.

The sim and the oracle (`src/sim`, the excuse fns, the grid runs under
the E4 lane's run-grid scratch scripts) are how an engine change is
validated: engine touches get a full-grid baseline comparison by hand
(`docs/sync-e4.md` rows 1b and 1c), and the grid must not move. The
excuses live in `docs/sync-oracle-excuses.md`.

## Page 2: the app side

The worker (`sync/worker.rs`, with `sync/worker/doors.rs`,
`sync/worker/govs.rs`, `sync/worker/handle.rs`, `sync/worker/slot.rs`,
`sync/worker/drive.rs`, `sync/worker/books.rs`, `sync/worker/book_enrollment.rs`,
`sync/worker/jobs.rs`,
`sync/worker/history_consent.rs`, `sync/worker/cover.rs`, and
`sync/worker/recovery.rs`) owns one thread
per profile. `Start` builds
it, `spawn` in `sync/worker/slot.rs` runs it, `Handle` in
`sync/worker/handle.rs` is the cross-thread handle (`signed_in`,
`signed_out`, `account_gone`, `refresh`, `cancel_current`,
`book_handle`, `book`, `lookup`, `snapshot`, `drain`, `shutdown`),
`Slot` in `sync/worker/slot.rs` holds the current handle (`start`,
`account`, `shutdown`, `govs`), and `Msg` carries CleanOpenRecovery,
Open, WrongBook, Close, Hint, NetworkDown and NetworkRestored (OS
connectivity edges), Focus, Retry, Answer, Enable, Disable, FetchBook,
SignedIn, SignedOut, Account, VaultGone, AccountGone, KitPending,
DeleteOn, KeychainFailed, Refresh, Wake (a disk hook queued a change),
HistoryWake (a Git version committed), and Shutdown. `SetJoinTargetForTest` is `cfg(test)`. The three IPC lanes (D1.7) are the
event lane (`Msg` through `Handle::send`, never blocking), the
snapshot lane (`Handle::snapshot`, a clone under a leaf mutex), and the
account lane (`account::Lane::call` on its own thread). The `Lanes`
struct in `sync/worker/drive.rs` is just what the worker shares with
its `Handle`. `Govs` in `sync/worker/govs.rs` is the per-account
governor registry (`get_or`, `get`, `adopt`, `remove`, `claim_resume`,
`note_view`, `view`), shared by the worker and the account thread.
`Worker::handle` in `sync/worker/drive_dispatch.rs` handles messages.
`sync/worker/drive_live.rs` handles live events, polling, and stop rechecks.
`sync/worker/drive_network.rs` handles door readiness, reservations, and network recovery.
`Worker::build` in `sync/worker/drive_status.rs` renders the snapshot (the
stop reads the registry's governor when no context stands),
`ensure_ctx`, `drop_account`, and `rebuild_account` in
`sync/worker/books.rs` build and retire contexts, and
`first_sync_cover` in `sync/worker/cover.rs` (D2.7, History's cover
and not the engine's L15 cover) returns a `SyncHistoryCover` for the
paths a first-sync answer would overwrite: `HistoryOff`, `Unverified`
(no sizes, or a size not yet known), `Verified`, or `Oversize { n }`
(`n` files over History's 20 MB `core::git::MAX_FILE`). `ask` in
`sync/snapshot.rs` puts it on `SyncAsk::FirstSync` as `cover`, and
derives `covered` (only for `Verified`) and `uncovered` (the oversize
count, else 0) from it.
`HostedDoors` in `sync/worker/doors.rs` holds the secrets store and
the door factory; `DoorCancel` in `sync/worker/handle.rs` carries the
born-cancelled-after-quit rule.

The hosted production path never calls `drive` or `drive_bounded`.
`Driver::step` (`sync/mod.rs`) panics on a split driver and under a
hosted governor. The worker drives through the split entry,
`Driver::open_split` with `Driver::next` and `Driver::finish_proven`
(E3 D1.3 and D1.9: one remote op per clock reading, governor lock never
held across a send), from `Worker::turn` in `sync/worker/drive.rs`.
`Driver::finish_proven` judges the reply with `Engine::judge_remote`,
reports it through `report_judged`, and lands it with
`Engine::finish_judged`. `Driver::finish` is
`cfg(test)`.

For a damaged History head, the Settings › Sync notice offers same-book
recovery through `sync_restart_history` (`apply_restart_history` in
`sync/worker/history_replay.rs`): it commits a manual checkpoint (reusing a
verified signed `HEAD` or taking `Project::history_restart_checkpoint` when
`HEAD` predates the interval), stages a `restart: true` `full: true`
checkpoint through the existing `HistoryIntent` outbox, and commits foreign
damaged boundaries to `HistoryState::acknowledged_gaps` only after verified
readback. The optional `fresh_binding` argument to `sync_enable`
(`freshBinding` over IPC) remains in `worker/recovery.rs` for wrong-book
create/claim paths and fresh-binding recovery tests: it saves the intent,
drops the old driver before discovery, writes the prior link to
`superseded`, and replays the reserved target after an interrupted create.

- `I-vault-inventory`. Enrollment, recovery ownership checks, and Books
  use `vaults_list` for one `GET /v1/vaults?limit=1000`. The conditional
  poll uses the same `parse_vaults` for a 200 and accepts a 304 with an
  ETag. The parser rejects repeated members in the inventory object and
  each row. It requires explicit null `next`, at most 1,000 rows and
  strictly increasing, valid vault IDs. A contract error prevents the
  inventory from authorizing a create or seal. Normal first-enable and
  wrong-book recovery `PUT /v1/vaults/{v}` (`vault_create_request` in
  `app/hosted/vaults.rs`, keyed via `project_claim_key` in
  `app/worker/doors.rs::project_claim`) attach an opaque 32-byte blinded
  `Kalem-Project-Claim` MAC over `project_id`; the Account DO enforces
  per-account uniqueness among live vaults and answers
  `409 project_claimed {vault}` on a concurrent clash so the losing
  device re-lists `/v1/vaults` and joins the winning vault — or, if the
  named vault remains empty (`objects == 0 && bytes == 0`) past a short
  grace window (after a crash or lost reply between create and seal),
  proves it empty and adopts it with a create-only `k/project` seal. A
  `412` on create also checks the authenticated inventory before
  regenerating so a lost 201 seals its own empty vault rather than
  orphaning the claim. Deliberate replacement recovery (`fresh_binding`)
  omits `Kalem-Project-Claim` so replacement vaults are never blocked.
  Launch limit: a plausible sorted subset with explicit null is
  undetectable.

- `I-project-scan`. `KProjectScan` owns the inventory and metadata index
  of one enrollment or Books request. An unsent pace refusal retains its
  place and wakes that request at the governor deadline. A server pause
  ends the request, and Books returns the partial list on a transport
  failure. A damaged or newer candidate shows as an unreadable row
  in Books and prevents enrollment treating a completed scan as a miss. An
  independently matched project can still be joined.
  `ProjectReader::lookup` samples the elapsed clock for every read and
  remembers only successfully opened project IDs and titles. The registry
  scopes these titles to its sign-in generation. Sign-out and account
  replacement discard the cache, terminal scan errors clear it and
  invalidate sibling scans, and vault removal prunes its title and
  invalidates outstanding inventories.
  An enable job retains the validated miss, the intended ID and exact
  sealed bytes, and the next create or seal step across pace waits.
  Recovery keeps its separate authenticated ownership check and exact PK
  proof and resumes the same durable reservation. The final decision
  checks the current scope and open book.
- `I-history-write-headers`. `HostedRemote::exchange_put` in
  `sync/hosted/remote.rs` attaches the exact tip and optional parent to
  create-only History appends and the History write class to single-PUT
  History-only blob creates. Both headers are built in `sync/http.rs`.
- `E6 history counter`. `next_history_key_above` (wrapped by
  `next_history_key`) in `engine/history_write.rs` allocates the next key
  above this device's accepted, listed, staged and durable `staged_counter`
  high-waters in the vault. `note_staged_counter` in
  `engine/history_write/recovery.rs` is the sole mutator of
  `HistoryState::staged_counter`, called by `save_history_intent` and
  `restage_history`. `HistoryKey::parse` reads existing keys.
- `E6 history consent`. The binding writer `set_history_consent` records
  the random interval ID, key ID, repository identity and first-parent
  boundary. `bind_at` and `supersede_binding` zero the interval on a fresh
  link. The worker saves explicit changes between driver turns through
  `apply_history_consent`. It installs the grant there or restores it
  from a fresh binding read through `open_vault`. A failed or ambiguous
  save clears the grant and triggers a reread. Sync Off, a rebind,
  sign-out and sign-in end consent. A provisional download cannot open
  an interval. The account-session counter is written only by its three
  existing account message arms.
- `E6 history checkpoint signing`. `Store::commit_once` signs through the
  immutable context under the History lock. The worker prepares the key
  before taking that lock. After `CoreEvent::Committed`, a pending-bit
  check coalesces the wake on the worker's unbounded lane. The wake takes
  no Sync or keyring lock and issues no network request.

- `I-History-capture`. `CaptureReader::open` matches the physical
  repository to the consent context. `verified_tree` runs the checkpoint
  verifier before a tree is eligible. The reader opens, discovers first
  parents, enumerates trees and reads blobs through scoped background I/O.
  The capture API supplies complete eligible trees with coverage for sizing.
- `I-History-replay`. The worker's `step_history_replay` runs one turn
  after live work or during the bounded book drain. `record_ready` moves
  discovery only after the immutable tree passes eligibility.
  `record_parked` keeps one active exception and can advance past a
  failed retry with a known successor, carrying a gap to the next
  eligible version. `save_history_replay` writes the cursor, captured
  end, bounded OID queue and gaps on the open consent record. It
  confirms durability before the worker advances. `set_history_consent`
  discards replay on closure and keeps the interval endpoints.
- `I-History-wake`. Staging r3, A7 commit 0: the replay's `next_publish`
  is the one decision of what a publish turn does (confirm the front
  version, acknowledge a late-landed own tip matching the front version's
  `pub_id`, supply a staged version's dependency, or stage the front), and
  `turn_history` reads the same predicate every loop: when it turns from
  nothing to something (`note_publish_ready`, edge-triggered), the replay
  is due at once. So a staged version whose next step waits on the worker
  (a dependency's bytes, the confirmation) moves as soon as the engine is
  ready again (after a hint's round, a persist, or a History reply), never
  after the 60 s probe. The probe stays the fallback for a turn that had
  work and could not do it. History requests log their start and reply
  status (`with_history_log`, `sync/hosted/remote.rs`), with no key or
  title. A confirmation needs no signing key: `publish` dispatches
  Confirm before it asks for the replay's context, and only Supply and
  Stage read the repository (A7 fix 2, Astra M1: after a restart with the
  keychain unavailable, a version the engine had confirmed stayed queued;
  pinned by `a7_fix2_a_confirmed_version_leaves_the_queue_with_no_signing_key`).
  Since A8 commit 4 (Opus L3) one predicate, `runnable_publish`, says
  whether a publish turn can run now: `turn_history` hands its result to
  `note_publish_ready`, and `step_history_replay` runs only the step it
  chose (`publish` takes it), so the wake and the step cannot drift. A
  closing book publishes nothing. Confirm needs only the restored driver
  (the engine's durable acknowledgment of the front version, the replay's
  binding and its saved image, in `next_publish`): no account view and no
  idle live work, so a confirmed version leaves the queue after a cold
  restart before any account refresh and under continuous live work
  (Astra M1 of the A7 fix round; pinned by
  `a8_c4_a_confirmed_version_leaves_the_queue_with_no_account_view`, and
  under live work held due for a 10-minute file budget by
  `a8_fix6_a_confirmed_version_leaves_the_queue_during_continuous_live_work`:
  a Confirm that waits for idle live work fails it; A8 fix 6, Opus F4).
  Supply and Stage wait while live work is due, and Stage needs the view
  for its limits. M7's drop during a supply is progress (Opus L4): the
  engine's pending OID changed, so the restaged version stages on the next
  turn instead of the 60 s probe; a supply that fails otherwise notes its
  dependency's key (`failed_supply`, written only by `supply` and lifted by
  the replay's `wake`) and is not offered again until the probe. Both
  halves are pinned in the two-profile world since A8 fix 2 commit 4
  (Astra's fix-3 ruling), counting the replay's reader attempts
  (`supply_attempts`, test-only):
  `a8_fix2_c4_a_checkpoint_wake_lifts_a_failed_supply_and_edges_leave_it`
  (the failed supply is tried once, a live edit's push inside the probe
  opens no reader again, and a later checkpoint's wake does, well before
  the probe) and
  `a8_fix2_c4_an_oversized_dependency_restage_is_progress_before_the_probe`
  (an object max lowered under the scene's sealed body after the first
  create restages the version, which publishes before the probe; the
  progress return alone has no red there, since the replay's walk is still
  running and keeps the turn due). The probe
  follows no clock that can jump (A8 fix 3, Opus F2): the failure's
  reading is kept and the gate stands only from that reading until one
  probe later (`supply_failed_recently`), so a clock that goes back ends it
  instead of holding the version for the step; a local checkpoint's wake
  lifts it; the replay's wait ends when the gate does, not one probe
  after the last turn; and the replay's own next turn is due when it lies
  more than one probe ahead (`HistoryReplay::due`, `wait_time` capped at the
  probe), since no wait it sets is longer: its time was a wall reading too
  (pinned by
  `a8_fix3_a_failed_supply_still_publishes_within_the_probe_after_the_clock_goes_back`).
- `I-History-log`. A8 commit 5 (Opus L5, Astra L2): a History request's
  log line tells what the engine took. `with_history_log`
  (`sync/hosted/remote.rs`, through `with_history_log_into`) wraps the
  worker's `exec_at` and writes the end line after it returns, so
  `exec_proven`'s rewrites show (a 404 with no epoch header is an
  `UnusableResponse`); `exchange` only notes the HTTP status and whether a
  transport failure came after the server answered
  (`note_history_reply`). `history_end_line` prints the status, the fault
  beside it when the result is an error, and "response incomplete" for an
  answer cut off in transit ("no reply" only when nothing answered).
  `Fault` holds no key or title and the operation names are static, so no
  key, title or content is logged. The old in-exchange logger
  (`history_log_start`, `log_history_end`) is retired. Since A8 fix 4
  (Astra L1, Opus F3) the line reports the judged result: `with_history_log`
  logs the start and returns a `HistoryLog` (the status, the answered flag
  and the exchange's time), which the worker's turn hands to
  `Driver::finish_proven_logged`; the end line is written there, right
  after the one judgment (`judge_remote`), so a receipt the engine refuses
  or a `507 quota_vaults` it judges unusable logs `fault=UnusableResponse`,
  never the bare status. No second judgment; a turn whose driver is gone
  logs the result as it came.

The sync module's other pieces: `sync/mod.rs` (`Driver`), `sync/bind.rs`
(the seeded open and its `Msg::Open`, D1.9), `sync/store.rs`
(`SyncPaths`, `DeviceOwner`), `sync/store/bindings.rs`
(bindings and `root_key`), `sync/store/recovery.rs` (durable recovery records), `sync/local.rs`
(`FolderLocal`, the hooks), `sync/hosted.rs` (`HostedRemote::exec_proven`
in `sync/hosted/remote.rs`, which `VaultRemote::exec_at` in
`sync/worker/doors.rs` calls, the flows in `sync/hosted/auth.rs`,
`sync/hosted/account_calls.rs`, and `sync/hosted/vaults.rs`,
`log_failure`), `sync/snapshot.rs`, `sync/live.rs`, `sync/live/socket.rs` (live socket I/O),
`sync/keys.rs` (wrapping `net/secret_store.rs`), `sync/open.rs` (wrapping `net/browser.rs`), and `commands/sync.rs`
(`SYNC_COMMANDS`, the `ask` helper that wraps `Lane::call` in
`tauri::async_runtime::spawn_blocking`).

More app modules:

- `sync/account/auth.rs` (signup, signin, and account recovery),
  `sync/account/credentials.rs` (credential changes and recovery kits),
  `sync/account/books.rs` (books, sizes, and account deletion),
  `sync/account/devices.rs` (device listing, labels, and removal),
  `sync/account/session.rs` (session adoption, sign-out, and the account read),
  and `sync/account/notices.rs` (notices, openers, and the report
  context) split the account thread's requests.
- `sync/hosted/notices.rs`: the notices fetch.
- `sync/worker/recovery.rs`: recovers a wrong-book link or a damaged
  History head through enable.
- `sync/connectivity.rs`: OS connectivity changes feed the worker's
  offline state and the reconnect retry (Windows and Linux).
- `sync/tls.rs`: the TLS setup (wrapping `net/tls.rs`) shared by the HTTP door and the live
  socket.
- `sync/passphrase.rs`: the passphrase word list (E4 2c, D4.4).
- `sync/staging_file.rs`: the staging header file (`cfg(any(test,
  kalem_staging))`). `sync/staging.rs` is the staging smoke
  (`cfg(test)`).
- `sync/dir.rs` is the folder remote for tests and dev. Its listings, change feed,
  and object reads are in `sync/dir/read.rs`.
- `sync/stub.rs`: the loopback HTTP stub (`cfg(test)`).

Anyone adding a request must update `docs/sync-e4-audit.md` §1 and §1b
(the table of every driver-level and account-lane call, with its class
and who admits and reports it) and keep green the source check
`every_worker_request_passes_an_admitting_door` in
`sync/bind_tests.rs`.

The account thread (`sync/account.rs`) serves every account call on one
thread named `kalem-sync-account`. `Start::production` wires the paths,
secrets, door factory, governor factory, registry, feed, opener, clock,
platform, and version. `Req` names each request, `Reply` each answer,
and `Lane::call` blocks on the reply (commands wrap it in
`spawn_blocking`, since `tokio` is an `ai`-only dependency).
Thread state stays in plain values (`State`): the door, the `lobby`
governor, the held challenge, the recovery between its halves, the
device-limit hold, the unsaved-keys hold, `/meta`'s checkout flag, the
current device id (M6), the titles map (Q10), and the notices clock,
error, and signed-out copy (Q11, memory only). The `Feed`
(implemented by `Handle`; no method ever waits) tells the worker about
sign-in, sign-out, `account_gone`, `vault_gone`, account views,
`kit_pending`, and refresh, and reads the current account, book
handles, the snapshot, and the driven count. Search for `Req::`,
`Reply::`, `Feed`, and `Lane::call`.

Lock order: app, then history, then project, then the hooks' leaf mutex
(`sync/worker.rs` module docs, `sync/local.rs` module docs). The worker
never takes the app lock. A command closing or switching a book swaps
it out under the app lock, releases that lock, and only then drains
through `Handle::drain`, off every lock. The account lane takes no app,
history, or project lock at all (pinned by
`the_lane_takes_no_app_history_or_project_lock` in
`sync/bind_tests.rs`). That pin is a source-text scan of `account.rs`
and its `account/` children:
it fails on the words `AppState`, `core::project`, `History`, `Shared`
other than `SharedGovernor`, and `Project` other than `ProjectFs`, so
an agent adding a harmless identifier with those words will trip it.

The Http door rule: the account thread uses its own `Http::new` through
its own factory, never `for_vault` off the worker's door, and never a
clone of it (`sync/http.rs`: `Http::new`, `for_vault`, `cancel_flag`,
`Http::call`, `account_outcome`). `Http::wire_attempt` in `sync/http/wire.rs`
sends the request and enforces the stall limits. Every account call goes through
`Http::call` with its `AccountCall` class (admit, send,
`report_account`); the one exception is `Notices::fetch`
(`send_notices`, its own hourly limiter). Vault ops go through
`HostedRemote::exec_proven` (`HostedRemote::exchange`'s raw
`Http::send_with_charge`): the drive path admits them and
reports them through `gov.report_judged`, so nothing is counted
twice.
See `docs/sync-e4-audit.md` §1 and §1b, pinned by
`every_worker_request_passes_an_admitting_door`. Log lines are fixed
words: no id, login, URL, path, or secret (see `log_failure` in
`sync/hosted.rs`).

## Page 3: the guarded invariants

Each invariant below is one row of `REGISTRY` in
`scripts/check-sync-legibility.py`. The row names the writes and calls
that only its owners may make, as file and function, and the old forms
that must not come back. The quick gate fails when a guarded write sits
outside its owners, and when this page and the registry disagree on an
ID. A ratchet exception is a counted old form that may only shrink. To
add or change a row, follow
[kalem-legibility](../.claude/skills/kalem-legibility/SKILL.md).

The `I-` rows are the E6 L2 read-path invariants. They are not the
oracle's I1 to I4 checks (see the [glossary](sync-glossary.md)).

- `E6 history admission`: `engine/history_write.rs` stages the outbox and emits
  History-class work after checking the active interval, the live write stop,
  the witness cut, the persist barrier and the governor. The same gate admits
  retries and the worker checks the token again at handoff.
  `record_history_publication` saves the confirmed OID with outbox removal.
  `confirm_history_append` is a second owner of the History inventory row,
  exact head and proved archive existence.
- `I-history-restage`: a staged cut that no longer covers
  `state.history.floors` is restaged, never held (L5 stall).
  `poll_history_write` hands it to `restage_uncovered_cut`
  (`engine/history_write/recovery.rs`), and neither may set
  `HistoryPublishHold::Conflict`. When this session staged the intent and
  never emitted its append (`unsent_since_staged`, memory only; a resumed
  outbox starts as possibly sent), it restages at once
  with no read; otherwise it settles the exact key first
  (`recheck_history_append`), and `retry_history_append` restages when the
  key is absent or another append took it, or records the landed one.
  An uncovered cut with the same tip spends no CAS retry.
  `restage_saved_checkpoint` keeps the OID, time, reason, title, archive
  and coverage (the bytes the writer saw), takes a new key above the tip
  and the staged key, today's floors as witnesses, and the plan it was
  staged under (`HistoryIntent::trial`, saved with the intent since A5
  commit 6, M3, so a restart keeps it; an intent saved before guesses from
  the coverage's plaintext limit; A7 commit 7 pins a paid full between the
  two allowances across a restart). Retired: `staged_trial` (memory only).
  Issue #3 (replacing the cap-8 `superseded` list and M7 `supersededAppends`
  carry): every staged attempt and replacement of one local checkpoint carries
  the same authenticated 16-byte durable publication identity
  `ManifestMeta::pub_id` (`"pub_id"` in sealed meta, outside `head_evidence()`
  so equivalent full rewrites without it still match, and decoded leniently per
  B7). `history_publication_id` (`engine/history_write/recovery.rs`) is the sole caller
  of `hist::publication_id`, deriving a dedicated BLAKE3 subkey from
  `keys.content` over `(rpid, device, interval, oid, confirmed_count)` so
  retries, arbitrary floor-rise restages, and M7 drop-and-restages derive the
  identical `pub_id` until confirmation increments `confirmed_count`, while
  subsequent checkpoints and tip repairs derive fresh IDs.
  `own_tip_matches_publication` (`engine/history_write/recovery.rs`) is the sole
  predicate matching an authenticated readable own tip against a `pub_id`
  strictly above its base tip (and strictly below `intent.meta.key` for
  in-flight replacements, leaving `key == intent.meta.key` to exact
  reconciliation): `retry_history_append` and unsent
  `history_append_reconciled` confirm any late-landed earlier attempt without a
  second append, and `confirm_landed_history_oid` (called by `stage_history` and
  the worker's `PublishStep::Acknowledge` in `app/worker/history_replay.rs`,
  with no signing key or account view required) confirms a late-landed attempt
  after an M7 drop and restart directly via `record_landed_history_publication`. `HistoryState::staged_counter`
  (`stagedCounter`, B7-lenient) keeps the key high-water across M7 drops and
  crashes. Retired: `SUPERSEDED_MAX`, `SupersededAppends`,
  `superseded_after_restage`, `superseded_for_stage`,
  `superseded_append_landed`, `keep_newest`, and `drop_foreign_carry`.
- `I-history-read-waits`: a History dependency read whose bytes do not
  prove (B2 rule 6 states its tuple) leaves the version waiting, never
  held (A3 commit 3's ruling). `complete_history_blob_read` calls
  `wait_for_settled_round` (`engine/history_write/recovery.rs`), which
  marks the key with the count of settled live rounds of that moment
  (`history_write.disproved` and `settled_rounds`, memory only; M2, A5
  commit 5: a count, never a clock reading, so a clock that goes back or
  stands still cannot extend the wait; only `note_settled_round`, from
  `end_round`, counts, and History reads no `last_settled`). `history_read_waiting` gates
  `emit_history_write`'s read and `history_write_wake` until a live round
  settles after the mark (an edit's push, a hint's fetch, or the 10-minute
  scan), then one GET reads the key again; a proof clears the mark
  (`clear_history_blob_work`). Live sync never waits on it. A body that
  failed its `Kalem-Hash` (`Refused(200)`) waits the same way (A5 commit 1).
  The read completion keeps one Conflict arm, for an `Ok` reply of the
  wrong shape; its faults go to the classifier (`I-history-transient`); a
  404 for a key the cut no longer names holds nothing.
- `I-history-transient`: a transient fault on History's own work retries
  after the governor's backoff and never holds (A5 commit 1; A7 commit 1,
  Opus H1 and L3, Astra 1). One classifier decides every fault that is not
  an answer, for all four History requests:
  `history_fault_action` (`engine/history_write/faults.rs`) maps each
  request and fault to one action, and `apply_history_fault` is the only
  door from that action to its effect. `Recheck`: a write that may have
  landed is read (an append's exact key; a create's key, its send noted
  as lost so a 412 echo proves it). `Resend`: nothing was stored, or the
  request reads; it goes again once the governor's backoff for its lane
  ends. `WaitUntil`: a budget pause whose scope the governor does not pace
  for this request (A7 commit 2, Opus M1, Astra 5: `large` pauses only
  uploads, `file` only live sync's own key hold, and a scope for the other
  lane pauses that lane): History keeps the pause's `until` for the
  request's key (`history_write.budget_waits`, memory only, written only by
  `hold_history_key` and dropped only on expiry), as an elapsed deadline
  (`I-budget-rule`). A usable file pause names the request's own key, so
  it holds for exactly the server's duration (E6 L5 T commit 5, the A8 fix
  2 review's finding 2: it was clamped to 2 s through 1 h, so a two-hour
  pause let the key go after one and a one-second pause lasted two); any
  other scope reaching here keeps the clamped recovery (2 s to 1 h), and an
  unusable wait doubles per key like `hold_file` (2 s to 1 h, sharing
  `file_hold_misses`, reset per key on success) while always keeping the
  longer of a new and a standing hold (T fix round 2, Neon H1). The segment
  reader records a file pause on its GET's key the same way (it used to drop
  it). The T fix round (Neon H1, Astra 2 and 3; fix round 2, Neon H1 / Astra
  M5): the walk never stages a segment read its key's pause holds
  (`history_next_hold`, through the choke point, in `poll_history` and
  `history_wake`, so the wake arms the pause's end), and a segment read
  already staged when a pause lands steps aside in `poll_step` instead of
  standing ahead of the round's work; the decoder keeps a file pause's `h/`
  key (`budget_details` parses any remote key); the app's adapter
  (`own_file_key`) turns a keyless File pause (`List`, `Changes`,
  `UploadAbort`) or one with no key into `Refused(429)` (lane backoff),
  keeps a keyed op's pause only for its own key (a mismatch drops to
  `BudgetWait::Unusable`), and carries `UploadPart`/`UploadComplete`'s named
  key on `RemoteResult::budget_key` so `Engine::judge_remote`
  (`judge_file_budget`) compares it with the upload's real target key. A
  History hold never blocks live downloads, and by user decision (2026-11-29)
  when the server pauses the read of a History head's segment, that book's
  uploads wait until the pause ends (E6 L2's History authority stays),
  downloads keep going, and local edits stay safe on disk and upload by
  themselves when the pause ends. `emit_history_write` and the
  worker's `history_handoff` refuse the key through the budget rule's
  choke point, and `history_write_wake` asks the same choke point about
  the same request. One selector, `next_history_request` (`faults.rs`, A8
  commit 6, Opus L8), chooses the next request (the outstanding write, the
  exact read, a dependency's read, its create, or the append), and one
  builder, `history_candidate`, turns it into the request both the
  emission and the wake judge: the same key, lane and sealed length (E6 L5
  T commit 5, finding 3: the wake asked only the key's wait and the lane,
  so a large pause holding a big body woke the engine at once on every
  poll), so the two cannot drift and spin the engine. The
  essential calls are counted exactly (Astra L1): the budget wait's insert
  and expiry, its checks at emission, handoff and wake, the stop
  predicate at send and wake, and the selector's two callers; deleting one
  fails the scan as a stray one does. `WaitRound`: a
  dependency body that failed its `Kalem-Hash`
  (`I-history-read-waits`). `WaitStop` (A7 commit 3, Opus M2): a `Stop`
  (401, 402 at a trial's end, 403 held, 426) or a `Quota` (507); the
  governor holds it, and `history_stopped` (asked only by
  `history_send_blocked` and `history_write_wake`) keeps every History
  request, reads included, and every timed wake off while any stop or
  quota hold stands, since `admits` lets reads through under 402 and held
  and never checks quota. Each clears by its own event (an Account that
  can write, a notice other than held, a sign-in, a fresh `/meta`, an
  Account showing room, Retry, a confirmed delete), which wakes the
  drivers, and History goes on where live sync does. A stop the governor
  records no hold for is no stop (A7 fix 3, Opus L1, Astra M3):
  `Governor::records_stop` says which set a hold (every `Stop`, the
  storage and objects quotas; not `quota_vaults`, vault creation's
  answer), `judge_remote`'s `judge_unrecorded_stop` makes any other stop
  or quota answer to a History request an `UnusableResponse` before the
  governor hears it, so both back off as for one, and the classifier keeps
  `WaitStop` for the recorded ones (a raw unrecorded one is unanswered
  there too). Before, `507 quota_vaults` on an object request was a
  `WaitStop` with nothing to wait on, resent at the pace limit.
  `ResendOnce` (A8 commit 3, Opus L6): a `HashMismatch` on an append or a
  create (`400 hash_mismatch`, an inspecting proxy that corrupted one
  body) stored nothing, so the request goes again once per key after the
  governor's backoff; the applier notes the key in
  `history_write.hash_resent` (memory only), and a second refusal of that
  key holds, as live sync seals again once and then parks the file. Before,
  the first one held History for the session. The once is per episode
  (A8 fix 5, Astra M3): `retire_hash_resend` drops a key's mark when its
  operation is definitively resolved, a confirmed blob
  (`prove_history_blob`) or a confirmed checkpoint
  (`record_history_publication`), and nowhere else, so an ambiguous
  outcome (a lost reply, a recheck) keeps it. The checkpoint's own
  retirement is pinned since A8 fix 2 commit 4 (Astra 5):
  `a8_fix2_c4_a_completed_append_retires_its_own_hash_mark` refuses one
  Append by its hash, completes it, and finds its mark gone (the episode
  test set only a blob's mark). `Hold`: anything else (`NoResend`, a 4xx
  `Refused`).
  Transient: `Lost`, `Cancelled`, `Edge`, `UnusableResponse`, `Busy`, a
  `Budget` pause, any `Refused(5xx)` (the server answers an uncaught
  exception, a Durable Object reset during a deploy among them, with `500
  internal`), a `Refused(429)` whose detail did not parse, and on the
  exact read a `Refused(200)` the codec rejected. A create's `Busy` or
  `Refused(429)` is resent, since a forwarded create's resend gets the
  412. Each completion keeps only its answers (a reply, a 404, a refused
  CAS) and one `Err(fault)` arm to the classifier (guard: only the
  classifier names these faults in the History writer, every fault that
  is not an answer included, `NoResend`, `HashMismatch`, `UploadExpired`
  and `CursorExpired` since A8 commit 6, and each of the four completions
  calls `apply_history_fault` exactly once); the append
  and create keep one Conflict arm each, for an `Ok` reply of the wrong
  shape. M4: only a refused CAS (a 412, `StaleTip`, `StaleParent`:
  `cas_refused`, memory only, set by `recheck_refused_append`), a
  competing append or a moved tip spends one of `CAS_RETRIES` in
  `retry_history_append`; an append with no answer that the exact read
  finds absent at the same tip is sent again for free. A refusal stands
  through the read and fetch retries for the same send (A8 commit 2, Astra
  L3): `recheck_history_append` keeps `cas_refused`, and only a new send
  (`note_append_sent`, from `emit_history_write`) or a new intent
  (`save_history_intent`) clears it.
  Before, an inconsistent exact read (a listed row, a 404) cleared it, so
  the consistent absent answer after it took the free retry, and a server
  alternating the two got a free append after each real refusal.

### Read path

- `I-view`: a fetch is a transaction, and `finalise_view` in
  `engine/complete/view.rs` is its commit. Only `finalise_view` moves
  `state.cursor` and `history.live_epoch` and clears
  `history.rebuild_view`. The History inventory commits through
  `reconcile_history_inventory` in `engine/history_read.rs`: the walk
  and listing cursors and the inventory rows, and, with
  `accept_history_cursor`, the accepted cursor and epoch.
  `reconcile_archive_rows` writes the archive rows, and
  `void_epoch_proofs` clears them. Retired: `finish_410_relist` and
  `state.cursor = None`. `live_gap_reason` may not read
  `missing_confirmed`.
- `I-owed`: owed fetch and relist work clears only at that commit.
  `finalise_view` alone clears `relist_owed` and `fetch_forced`, except
  `drop_anchor_relist` (`engine/blob_proof/marker.rs`, called only from
  `abandon_fetch`) which drops an optional `RelistWhy::AnchorProofs`
  optimization so live receive returns to incremental `Changes` while
  History falls back to byte reads. Only `complete_page_fault`
  (`engine/fetch/page.rs`), `arm_history_gap_relist`, `poll_history`
  (`engine/history_read.rs`), and `arm_anchor_relist`
  (`engine/blob_proof/marker.rs`, at most once per session and epoch for
  `RelistWhy::AnchorProofs`) set `relist_owed`. Any function may set
  `fetch_forced = true`. Retired: `relist_410_pending`,
  `take_history_gap_relist`, and `use_cached_after_failed_fetch`.
- `I-pace`: `page_fault` in `engine/fetch/page.rs` is the one verdict on a
  failed or malformed page: retry, abandon after the second failure,
  restart on a feed's 410, or pause (after a hosted relist within the
  hour, or when the server refuses this app version). Only `page_fault`
  counts `page_fails`, and only `complete_page` resets it on a good
  page. `FetchState::take_restart` spends the restart budget (3, from
  `FetchState::new`). `defer_page_retry` alone sets `page_retry_after`.
  Only `complete_page_fault` sets `relist_paused`, and only `apply_retry`
  and `event` (`Event::AppUpdated`, `engine/status.rs`) clear it;
  `Status::relist_paused` and `Status::epoch_held` report the two holds
  separately, and `paused_410` appears only in the IPC mirror
  (`sync/snapshot.rs::status_parts` and `sync/worker/cover.rs::waiting_status`).
  A `Fault::NotFound` arm may never answer `Ok`. Retired:
  `begin_fetch_attempt` and engine-side `paused_410`.
- `I-grant`: an unpaced 410 relist grants the bulk allowance once.
  Only the restart arm of `complete_page_fault` sets `cursor_relist_at`
  and `bulk_grant_owed` (hosted only), and only `take_bulk_grant` in
  `engine/status.rs` clears the grant. `add_day_allowance` is called
  only from `drive_bounded` (`engine/drive.rs`), `Driver::finish_proven`
  (`sync/mod.rs`), `enable_book` (`sync/worker/book_enrollment.rs`),
  `admit_recovered_open` (`sync/worker/recovery.rs`), and the harness's
  `run_staged`, never from inside the governor.
- `I-durable`: state a send relies on reaches disk before the send.
  Only `owe_live_save` in `engine/persist.rs` sets `live_save_owed`.
  `complete_persist` clears it after a save. `poll_push` clears it
  only when the planned state is already on disk; otherwise it emits a
  persist before any queued send. `observe_live` owes the save when a
  floor rises, unless the stamp is an acknowledged own write already
  within the durable lease. The History sender owes this save when it
  stages the outbox and checks the barrier before any dependency or append.
  Confirmation saves the exact head and acknowledged OID before replay
  can advance.
- `I-unproved`: an unopened version is never `Same`. `view_object` in
  `engine/poll.rs` resolves a version to the adopted entry (through
  `cached_or_same`), an opened body, `Unopenable` for a read-parked
  key, or `Unknown`. The ratchet allows one `Unknown` each in
  `complete_fetch_get` and `open_fetched` (`engine/complete/get.rs`)
  and `finalise_view` (`engine/complete/view.rs`). It allows one
  `Same` each in `complete_fetch_get` and `push_412`
  (`engine/complete/precondition.rs`). Only `reconcile_live_gaps` writes `history.exact_gaps`,
  each with a `GapReason` (`Mismatch` or `Held`). `reconcile_get_version`
  in `engine/fetch/get_list.rs` resolves a second mismatch through `view_object`
  (`Unknown` for non-parked keys, never `Unopenable`), and `finalise_view` holds
  mismatched listed rows as `Unknown` with owed `pending` while discarding
  retired own echoes tracked in `passed` (cleared by `void_epoch_proofs`).
- `I-epoch`: one routine voids an epoch's proofs. Only `hold_epoch`
  (`engine/epoch.rs`) sets `epoch_held`; only `apply_retry`
  (`engine/status.rs`) clears it and sets `epoch_reconciling`, which
  `finalise_view` clears. Both call `void_epoch_proofs`, the one place
  that clears `index` and `pointer_bids`. It also clears `passed`, the server's blob
  statements (`void_blob_statements`, `I-blob-proof`), the blob cache, the
  uploaded blobs, the archive rows, and the History walk and invalidates the
  writer's exact-key and dependency proofs. This device's own byte proofs (the
  ledger) survive the void (B5). Only `capture_abandoned_upload` and `finish_judged`
  write `stale_upload`; only `finish_judged` clears it, when the
  abandoned upload's cleanup answers. Non-terminal cleanup failures that do
  not back off the writes lane set `stale_upload_retry_at` (2 s to 1 h via
  `stale_upload_misses`, reset on a new upload, completion, or explicit
  `apply_retry`), so epoch cleanup never loops at write pace (T fix round 2,
  Neon H1 / Astra M5). A cleanup DELETE answered with `429 history_reserve`
  uses this same per-upload deadline, taking the longer of the local delay
  and the server wait, capped at one hour. Live operations keep their own
  gates during the cleanup wait.
- `I-reserve`: the governor adopts the server's time and account balance at
  `note_account_stamped` (`gov/account.rs`). `report_remote_stamped` can
  exhaust the balance when the server sends a download-budget fault. The
  HTTP reader (`sync/http/wire.rs`) and live socket (`Live::read_open`) take
  the receipt before publishing the reply for parsing or reporting. One
  ledger (`gov/receipts.rs`) orders equal-clock observations across callers.
  Object GET headers and chunks charge the account's UTC-day meter even
  on a partial reply, including metadata GETs. Account receipt baselines
  let the governor subtract exactly the charges after that observation.
  The live channel's `run` passes no server date. `note_fresh_account`
  (`sync/hosted/remote.rs`) is the one dated adoption call.
  `Governor::adopt_account` owns the winning view, its decision receipt, and
  the separate measured-usage receipt (`usage_stamp`), so a newer grant never
  masks a late meter. Confirmed deletes order quota releases through
  `note_quota_delete` (`quota_release`), and `DownloadHeadroom::at` resolves
  daily headroom against the calibrated server day while preserving active
  exhaustion holds.
  Account stops, quota holds, and download exhaustion carry ingress stamps.
  A delayed hold cannot undo a newer view that shows room. An independently
  valid budget pause still holds through its deadline.
  `Govs::authenticate` keeps the same account governor and rotates its
  credential generation under the registry and governor locks. The handoff
  merges lobby admissions and clears the previous token's 401. Auth grants
  carry their actual receipt through key-save retry and preserve known
  byte usage. Worker notifications read the winner for their generation.
  A driver opened after publication applies its generation's winner before
  its first poll, so a raised object limit can release a saved write park.
  The account lane files a deletion day only for the current generation and
  winning receipt, holding both locks through the write.
  Redeem publishes the stamped grant before the checkout lookup. A failed
  lookup leaves the grant in place and can be retried separately. The
  redeem response has no usage provenance, so the grant preserves the
  governor's established usage, holds and download headroom.
  The worker's `reserve` samples the wall before it reads the request
  day, on every path that reserves (Neon M2).
  No guarded code calls `report_remote` or unstamped `note_account`.
  `history_read_wait` keeps request and byte headroom for foreground work.
- `I-budget-pause`: a 429 budget pause always lasts (A8 commit 1, Opus
  L7, Astra M2). `Governor::note_budget_pause` (`gov/outcomes.rs`, called
  only from `report_remote_charged`) and `note_account` start a scope's
  pause, and only `hold_budget` (`gov/hold.rs`) writes it (`budget_until`).
  A scope pauses for its wait; a reply with no usable wait (no future
  `until` and no positive `Retry-After`) pauses the scope for a positive
  fallback, from 2 s and doubling on each such reply in a row
  (`budget_fallbacks`, per scope: a reads success resets reads, a writes
  success writes and large), and the scope's pause ends no sooner. Before,
  such a reply paused nothing and the request went again at the pace limit,
  live and History alike, until the day's allowance ran out.
  `Governor::budget_paces` is the one scope-to-lane mapping, for `admits`
  and History's classifier (`I-history-transient`): reads and download pause
  reads, writes pause writes, large and file pause no lane. The fallback
  stays in its scope (A8 fix 1, Astra M1, Opus F1, F5): a lane-wide scope
  pauses its own lane (a reads budget on a write pauses reads, not writes);
  `large` only sends over 2 MiB; the file scope's fallback is the key's hold
  in the engine (`Engine::hold_file`: 2 s doubling per key,
  `file_hold_misses`, reset by any successful reply), and the governor
  pauses nothing for it. A request a scope does not cover waits by its own
  rule (History's `WaitUntil`). A scope's pause writes the trace line
  `backoff budget=<scope> at=… wait=…`.
- `I-budget-rule`: the budget rule (A8 fix 2, Astra 2 and 3). A budget
  pause is enforced exactly at the scope the server named, on every send
  and wake path, and timed as a duration from the reply's completion on one
  monotonic basis. Enforcement: `Engine::budget_hold` (`engine/budget.rs`)
  is the one choke point that decides whether a request may go now against
  a budget. It asks the governor's half, `Governor::budget_hold` (the lane's
  own scope, and `large` for every declared body over 2 MiB: a single PUT,
  a multipart step, a resend and a History body alike; a Retry credit
  pierces once), and adds the key's file hold and History's own wait for the
  key. The send paths ask it before they emit (the push, the resend, the
  queue's head, the blob verify and 412 follow, the 412 GET, the fetch's
  GETs, History's emission and the worker's handoff), `Engine::budget_gate`
  asks it again for every request leaving `Engine::poll` (re-emits
  included: a held request stays outstanding and unsent), and the wakes read
  the same holds (the lane's `wait_until`, the sending object's large hold,
  `file_hold_ends`, which chains History's key waits through
  `history_budget_wait_ends`: the keys are shared, so a live push History's
  wait holds wakes at its end; T fix round, Neon M1). Before, the large scope gated only
  multipart steps (`admits_upload`), so a 3 MiB single PUT went again at the
  writes pace for the whole pause. Timing: the reply carries a duration,
  never a reading (`Fault::Budget { wait: BudgetWait }`: the app's
  `budget_wait` takes the server's `until − Date`, or `Retry-After`, and
  `Unusable` when neither gives a positive wait), and the one completion
  decision `gov::hold_end` (`gov/hold.rs`) turns it into an elapsed
  deadline at the finish's reading. Every reading is the shared elapsed
  clock (`I-wall-edge`), so a wall step in either direction neither
  stretches nor shortens a hold, and a short usable wait is never taken for
  none. The time model's commit 3 deleted the hold basis (`HoldBasis`,
  `HoldEnd`: the caller's saved wall reading plus a fresh steady reading
  minus a fresh wall reading, which a step between the two samples moved;
  finding 1 of the A8 fix 2 review), the answer clock and the reading
  conversion of thinning and History-reserve replies, which now carry
  durations too. Before, the
  translator added the wait to a reading taken on the wire and the finish
  compared it with a separate wall reading, so a step while waiting, or a
  late handoff, stretched a one-second pause to hours or took it for
  unusable. The guard: only the choke point's helpers read `budget_until`,
  `file_holds` and `budget_waits`, only the three hold makers start a hold,
  only `poll` runs the gate, exactly once (E6 L5 T commit 5, the A8 fix 2
  review's finding 6: deleting the call used to leave the guard satisfied;
  `engine/tests/blob.rs::t_c5_the_exit_gate_holds_a_staged_re_emit_under_a_later_pause`
  is its behavioural pin, a staged PUT re-emitted under a later writes
  pause), and the replaced forms (`admits_upload`,
  `wait_until_upload`, `large_paused`, `file_held`, `history_op_waits`,
  `budget_lane`) must not return. The wake follows the request that
  actually waited (A8 fix 2 commit 2, Astra 4): when the push stage's own
  request is held (a blob PUT, its verification, a 412 follow, a resend,
  the queue's head), `wait_on_held_push` marks it for that poll, and while
  it is marked the round can do nothing else, so the push dues, fetches and
  scans arm no wake; the hold's end and the timers `poll` serves ahead of
  its stage (the lanes' ends, the persist retry, History) still do. The
  mark was a guess from the sending pointer, the resend and the queue's
  front (`push_head_file_held`), which missed a held blob, and a due scan
  the held round could not run woke the engine at once on every poll. A
  lane's own refusal of the push stage's request waits the same way (E6 L5
  T commit 5, the A8 fix 2 review's finding 4): the blob verify and 412
  follow reads, the 412 GET, the resend, the queue's head, the push's read
  and the sending's PUT all mark it, so a blocked verification GET no
  longer lets an unrelated due edit win every wake while the push stage
  cannot reach it; the lane's end is among the timers that still wake it,
  and a refusal that ended by the wake retries at once. Pin:
  `engine/tests/blob.rs::t_c5_a_blocked_verification_get_wakes_at_its_lane_not_at_a_due_edit`.
- `I-wall-edge`: the time model (E6 L5 T). Every `now` the engine, its
  governor, the scheduler, History's replay, the Live machine, the worker
  and the account lane read is one process-wide elapsed clock,
  `worker/doors.rs::elapsed_clock`: monotonic and suspend-inclusive
  (`CLOCK_BOOTTIME` on Linux and every Android ABI, which is Android's
  `elapsedRealtime`; `Instant`, which is QueryPerformanceCounter, on
  Windows; `Instant` elsewhere, which stops in sleep and so errs long). One
  origin per process, so every worker and the account lane, which share a
  governor, read one basis. Wall time is a separate type, `WallMillis`, read
  only by `wall_clock` (the one `SystemTime::now` in sync); its raw
  milliseconds leave it only at the named calendar edges (a UTC day, a file
  name, an audit stamp, a display, History's saved retry date, or History's
  cross-device archive marker proof time in `engine/blob_proof/marker.rs`). Enforcement: the guard allows the wall
  read, the `WallMillis` constructor and `.unix_ms()` only in their named
  owners, the elapsed clock only in production's starts, and forbids the
  wall-read-as-`now` (`system_clock`) and the wall-anchored steady clock
  (`steady_clock`) it replaced. Since the T fix round (commit 5, Neon M3)
  it also names the owners of `wall_clock(`, `wall_now(`, `.unix_secs(`,
  `.utc_day(` and `clock_gettime(`, forbids `Local::now(` outright, and
  covers `commands/sync.rs` beside the sync tree; a planted read in each
  new spot fails it. A wall clock cannot be injected as `now`:
  `Clock` returns `Millis` and `WallClock` returns `WallMillis`, and the
  only crossing is `.unix_ms()`. Before, `now` was the wall clock, so a
  clock correction stretched a pause to hours, ended it at once, froze the
  pace bucket's refill (every request waited while the worker woke every
  125 ms), or left an edit unpublished for hours behind the scheduler's
  debounce (A8 fix 2 review finding 5). Pins:
  `hosted_fake/two_profile/time_model.rs` (a held edit's resend while the
  wall stays rewound, a drained bucket after a rewind, an edit's debounce
  across a step either way) and `budget_rule.rs`. The calendar edges take a
  wall reading explicitly (commit 2): the governor keeps the newest wall
  sample (`Governor::sync_wall`, taken at every worker turn, at a context's
  open before the day's resume, and by production's door before every
  account call; an older sample is dropped) and projects the request day
  from it; the day's midnight is a date for the display
  (`request_midnight_wall`) and, apart, an elapsed deadline bounded to two
  days for every wait (`request_midnight_due`: the day budget, the reserve
  retry, History's headroom). Each engine takes its governor's sample at
  every poll (`engine/calendar.rs`) for the transfer activity's UTC day
  (both counting paths), the conflict copy's second and the last settled
  round's stamp. The worker reads the wall for the retired-vault names, the
  superseded binding's stamp, the deleted-screen comparison and the
  snapshot's dates (`snapshot::Reading::display` projects a deadline); the
  account lane for the recovery kit's day and the checkout day. Hosted usage
  keeps the newer observation by its elapsed reading, so a wall step cannot
  hide a newer row; its wall stamp is only shown. Pins:
  `engine/tests/activity.rs` (a restart after a correction keeps the saved
  day and its count) and `time_model.rs` (in a world whose elapsed origin is
  decades from its wall, the activity day and a conflict copy's date are the
  wall's). Suspend (commit 4): the elapsed clock counts the sleep, so a hold
  the device slept past has ended and a byte proof that aged 30 days in it
  is proved again (`blob_proof::fresh` on the same reading). The worker's
  receive sleeps on a timer that stops in suspend, so the resume watch
  (`worker/resume.rs`, a thread sleeping `RESUME_PROBE` and comparing the
  elapsed clock) sends one `Msg::Resumed` when the elapsed clock ran well
  past its period. The message itself is the wake: it ends the receive,
  and the next turn reads every deadline at a fresh reading; nothing is
  forced awake (T fix commit 5 dropped `resumed()`'s `Wake::Now` for every
  vault and its History wake, which no pin could tell apart), and no
  missed tick is replayed (every timer is a deadline from the reading that
  set it). Pins: `resume.rs` (one wake per sleep, none at the period's pace,
  the watch ends with its worker) and `time_model.rs` (an hour's sleep past
  a 30-second hold: the first turn after the wake sends the PUT).
- `I-hold`: a wait with no wake needs a visible hold. A bare
  `Step::Wait(None)` is allowed in `next_wake` (`engine/poll.rs`), plus
  one ratcheted site each in `poll` (an epoch held with no abandoned
  upload) and `poll_idle` (`idle_paused`: a relist pause or a different
  book). Other waits use `next_wake`, whose debug assertion checks that
  actionable work has a wake or a visible hold. `finish_judged` sets
  `thinning_until`; `finalise_view` and `apply_retry` clear it. Only
  `defer_history_io` and `reset_history_io_wait` write the History I/O
  retry time and delay.

### Server input and archive proofs (E6 L5)

- `I-server-door`: a value the hosted service sends is built once, at the door,
  and a write receipt is judged once, against its own request.
  `Version::from_wire` (`model.rs`) is the one constructor for a version
  the service sent: 1 to 64 visible ASCII characters other than `"`
  (CONTRACT §2), used by `unquote_etag` (a GET's and a range's ETag; a
  304 is unusable, since no read is conditional), `decode_object_info` (listing and feed rows, write receipts, a
  412's `current`) and the gone arm of `parse_change` in `hosted/mod.rs`,
  and by `other_key_version` (`sync/hosted/remote.rs`). Nothing else in
  those files calls `Version::new`. The state reader keeps `Version::new`,
  which takes any spelling, so it is never stricter than the door. A
  receipt that is not the shape is `HostedError::Unusable`, which becomes
  `Fault::UnusableResponse`, never `Fault::Refused`. `Reply::Stored`
  carries the receipt's descriptor (`WriteReceipt`: key, hash, size, parts),
  and `judge_write_receipt` (`engine/receipt.rs`), run only by
  `judge_remote`, turns a receipt that names another key or other bytes
  than the outstanding write into an unusable response: the write's
  outcome is unknown, so live sync resends the same bytes and History
  reads the key. `Outstanding::Put` keeps the write it sent
  (`sent_write`, built in `emit_write`). E6 L5 B1 and B7 (r2-H1, r2-H2).
- `I-judge-once`: a reply is judged once, before the governor hears it.
  `Engine::judge_remote` (`engine/receipt.rs`) makes the one `Judged`
  form; every drive path (`drive`, the harness's runners, the sim's
  `step`, `Driver::finish_proven`, and the hosted fake's drivers) reports
  it with `Governor::report_judged` and lands it with
  `Engine::finish_judged`, so the governor hears a lying receipt as the
  unusable response the engine lands, and the recheck and the free
  same-tip resend after it wait out the failure's backoff. A `Cancelled`
  passes as it came, neutral. `finish_remote` (judge and land, no
  governor) is for tests; no guarded code calls it. The raw
  `report_remote_charged` is called only by `report_judged`,
  `report_remote`, and `hand_get` (`sync/worker/drive.rs`: the download's
  `kalem.yaml` GET, which states no receipt and has no engine). E6 L5 A7
  commit 4 (Opus M3). `Engine::finish` stays public for local and persist
  results, so a raw `Done::Remote` is built only by `finish_judged` and
  by `complete_reserve_reply`, which reroutes a judged reserve fault
  (`finish` itself destructures it): no drive path can land a remote reply
  around the judge (A8 commit 6, Opus L8).
- `I-blob-door`: B2 rule 3′ has one door. `Engine::finish` hands every
  remote reply to `observe_reply` (`engine/blob_proof/door.rs`) once,
  before its routing match, and only the door observes a page (its hashed
  rows, second rows and gone blobs, in page order, through `observe_page`),
  a GET (`observe_get_reply`, the slot's or the request's key) or a 412
  (`observe_412`, a hosted live blob send's and a History create's). Only
  the door makes the `Contradicts`, `TwoRows` and `Gone` statements (and a
  GET's 404 in `observe_get_reply`). A first hosted listing page with no
  cursor, which `complete_page` rejects and retries, is observed like any
  other. What adds (a row becoming the statement, a complete listing's
  omissions, the anchor) and what moves the fetch (its rows, cursor and
  disputed set, `FetchState::take_row`) stay behind page validation.
  Retired: `observe_page_blobs`, `PageNegatives`, and the per-completion
  first-call guard. E6 L5 A7 commit 5 (Astra 2, Opus L4). The door's
  match lists every `Outstanding` variant, with no wildcard arm, so a new
  request kind fails to compile until it says whether its replies speak
  for a blob (A8 commit 6, Opus L8).
- `I-blob-proof`: whether a blob may be named is computed, never stored
  (`engine/blob_proof.rs`, `engine/blob_proof/marker.rs`, E6 L5 B1 to B7).
  Five memory-only maps, private to the module: the ledger (blob id to an
  `OwnEntry { proof: ByteProof, wall_at }`, this device's own read or
  write of exactly those bytes, with its elapsed and wall times), the
  statements (`said`: blob id to the tuple the server last stated this
  session and epoch, or `Disputed`), `heard` (blob id to the first hashed
  tuple the server stated in this session and epoch, including pre-anchor
  rows and rejected pages, so a later differing tuple always disputes),
  `vouched` (blob id to `VouchedProof`, recomputed from accepted heads'
  archive markers), and `marker_seen` (monotonic elapsed age floor per
  `(digest, proved_at)` so backward wall steps never extend a marker's
  30-day window across `revouch`), with the session's `anchored` and
  `anchor_asked` flags. `ByteProof` has two constructors: `of_read` (the
  bytes open at the key, their content is what the request expected, and the
  hash is theirs; called by `complete_verify_blob`, `join_blob_412`,
  `join_blob` and `complete_history_blob_read`) and `of_write` (the
  receipt's or the 412's descriptor names this key and states the sent
  bytes; called by `confirm_blob_send` and `complete_history_blob`). Only
  `admit_blob_proof` takes one: it writes the ledger and states the proof's
  tuple, which settles a dispute. Every statement reaches `observe_blob`.
  Rule 3′ (A5 commit 2, Astra H2 and H3; one door since A7 commit 5,
  `I-blob-door`): every reply that names a blob is observed at arrival,
  before routing; what removes or disputes applies then, and only what
  adds waits for the fetch's end. Each page's gone entries, each hashed
  blob row's dispute half (`Statement::Contradicts`, which disputes a held
  statement, or with none this device's bytes, of another tuple and never
  adds) and the blobs its rows newly dispute against an earlier hashed row
  of the fetch or the page (`Statement::TwoRows`, `FetchState::second_row`)
  reach it from the door's `observe_page`, in page order, before
  `complete_page` validates the page, so a page it rejects and a fetch
  that later restarts or is abandoned cannot lose them;
  the rows, a complete view's omissions and the anchor reach it from
  `observe_fetch_blobs`, which `reconcile_blob_rows` calls when the pages
  are done. A hashless row says nothing and takes no part in a comparison;
  before the anchor a row only disputes; a gone entry removes the statement
  and the ledger entry; a complete listing anchors and drops the undisputed
  statements it did not show; a second, different hashed tuple disputes the
  blob and drops its ledger entry whether or not a statement is held (the
  other tuple is the held statement, or with none this device's bytes), and
  two different hashed rows for one key in one fetch
  (`FetchState::blob_disputed`, `Statement::TwoRows`) count as that too
  (H2). Only `observe_blob` disputes. A direct read is a statement (rule
  6, H4), whatever its version: the door calls `observe_get_reply` for
  every GET's reply (the slot's or the request's key; only a blob key
  states anything) before the completion (`complete_verify_blob`,
  `complete_blob_412`, `complete_blob_get` or
  `complete_history_blob_read`) runs any version check, re-route or
  skip. It takes a 404 as a gone entry, a whole body as a direct statement
  of its version and the hash it hashes to, and a range as one of its
  version and stated hash. `observe_read` restates an assembled or whole
  body that did not prove where the bytes are judged (`complete_verify_blob`,
  `join_blob_412`, `join_blob`). Faults that are not answers state nothing. `void_blob_statements`, from
  `void_epoch_proofs`, clears the statements and the anchor and keeps the
  ledger. `blob_proven(bid, use)` is the one answer for History and live
  (`blob_known`, the blob cache, the dependency scan, the archive row size).
  No blob read is conditional (B3): a refused create's descriptor is a direct
  statement, through `observe_412` (from the door, for a hosted live
  blob send's and a History create's 412), and when it states the tuple the ledger holds
  the blob is proven with no read; otherwise one plain GET reads it. A
  descriptor that echoes the send is a byte proof only through
  `echo_proof`, after a committing send of that exact seal got no usable
  reply (`note_lost_blob_send`, from the live blob slot's lost and edge
  arms and History's lost create, through `apply_history_fault`, into `BlobProofs::lost_sends`, which a
  proof of the blob ends): every seal starts with a random nonce, so an
  honest server holds a seal only once it was sent (H1). A receipt still
  proves through `ByteProof::of_write`. A
  resumed History outbox reads its dependency first only when the ledger
  holds none of this device's bytes for it (`ledger_holds`). A 304 is
  `HostedError::Unusable`. Multi-device and restart vouching (B4–B7): each
  checkpoint seals an `ArchiveMarker` (`archive_digest` over `(epoch, sorted
  (bid, version, hash))` and `archive_proved_at`, the earliest of each named
  blob's later proof time, clamped to `wall_now`, built only by
  `archive_marker_of` in `history_candidate`; preflight reserves
  `ARCHIVE_MARKER_META_MAX = 100` bytes in `encode_representation`, B6).
  Each accepted `HeadRecord` persists its optional marker (`finish_history_head`
  and `confirm_history_append` via `read_sealed_marker`), decoded leniently
  in both manifest meta and saved state (B7); when `finalise_view` adopts a
  new `live_epoch`, `HistoryState::clear_head_markers` clears prior-epoch
  markers so restarts never waste an anchor listing. Before History checks
  dependencies, `poll_history_write` calls `revouch(now)` when `vouch_stale`
  is set: once anchored in the confirmed live epoch, every accepted head
  whose recomputed digest matches its marker (and whose `proved_at` is at
  most `MARKER_FUTURE_MAX_MS` = 1 day ahead of `wall_now`) vouches its blobs
  for History use only, aged monotonically via `young(age_ms)` and
  `marker_seen` so backward wall steps never extend the 30-day window. When
  an unanchored session needs a blob named by a fresh head marker and has no
  fresh own proof, `history_anchor_needed` + `arm_anchor_relist` request at
  most one complete listing (`RelistWhy::AnchorProofs`) per session and
  epoch (dropped with `fetch_forced = true` via `drop_anchor_relist` if the
  fetch is abandoned). `void_blob_statements` clears `vouched`, `said`,
  `heard`, `marker_seen`, `anchored`, and `anchor_asked` on epoch change
  while keeping the own-byte `ledger` (B5).
  Retired for good: `verified_blobs`, `checked_blobs`,
  `note_verified_blob`, `ProofSource`, `GetConditional`, `saved_proofs`,
  `admit_archive_marker`, `history_marked_len_fits`,
  `Reply::NotModified`, `conditional_get_request`, `restate_by_304`.
  A row that states another tuple than this device's bytes still disputes
  them when no statement is held, before the anchor or after it (rule 5),
  so after an epoch change or an omission a contradicting row followed by a
  restating one needs bytes. Retired too: `FetchState::blob_went` (the gone
  entries waited for the fetch's end), `ReadSaid::Absent` (a 404 is taken
  at arrival).

  The blob ingress table (rule 3′): one row per arm that receives a
  blob-keyed reply. "At arrival" means before any early return, restart,
  re-queue, skip or drop. Since A7 commit 5 "the door" is
  `Engine::observe_reply` (`engine/blob_proof/door.rs`), which
  `Engine::finish` (`engine/complete.rs`) calls once for every remote
  reply, before its routing match (`I-blob-door`).

  | Arm | Where | Statement it carries | Observed | At arrival |
  |---|---|---|---|---|
  | listing page rows | `fetch/page.rs` `complete_page`, `Listed` arm → `FetchState::take_row` | each hashed row's (version, hash); two rows in the fetch or page | the door's `observe_page` (`Contradicts`, `TwoRows`); the addition in `observe_fetch_blobs` | yes, even for a first hosted page with no cursor that `complete_page` rejects (the addition at the fetch's end) |
  | feed page rows and gone entries | `fetch/page.rs` `complete_page`, `Changes` arm | each hashed row; a gone entry | the door's `observe_page` (`Contradicts`, `TwoRows`, `Gone`) | yes (the addition at the fetch's end) |
  | complete listing's omissions, the anchor | `fetch/get_list.rs` `reconcile_blob_rows` | what the view did not show | `observe_fetch_blobs` | at the fetch's end, by rule |
  | pointer's blob GET (whole, range, 404) | `complete/blob.rs` `complete_blob_get` | the body's version and its hash; a range's stated tuple; gone | the door's `observe_get_reply` | yes (before `reconcile_get_version` and the multipart re-queue) |
  | the same body, judged | `complete/blob.rs` `join_blob` | a whole or assembled body that did not prove | `observe_read` | after the bytes are judged (whole: already taken) |
  | 412 follow's blob GET | `complete/blob.rs` `complete_blob_412`, then `join_blob_412` | as above | the door's `observe_get_reply`; `observe_read` | yes |
  | live blob verify GET | `complete/blob.rs` `complete_verify_blob` | as above, at any version | the door's `observe_get_reply`; `observe_read` | yes (before the expected-version check) |
  | History dependency GET | `history_write.rs` `complete_history_blob_read` | as above | the door's `observe_get_reply` | yes (before the cut-row and hash checks) |
  | live blob create's 412 | `complete/put.rs` `complete_put`, blob slot | the descriptor's (version, hash) | the door's `observe_412` (a hosted send's), then `echo_proof` → `admit_blob_proof` in the completion | yes (the statement before the route; an echo's proof then replaces it) |
  | live blob receipt | `complete/put.rs` `complete_put`, blob slot → `confirm_blob_send` | the sent tuple | `ByteProof::of_write` → `admit_blob_proof` | yes; a receipt stating another write is made `UnusableResponse` by `judge_write_receipt` (B1's door) and states nothing |
  | History create's 412 | `history_write.rs` `complete_history_blob` | the descriptor | the door's `observe_412`, then `echo_proof` → `prove_history_blob` in the completion | yes |
  | History create's receipt | `history_write.rs` `complete_history_blob` | the sent tuple | `ByteProof::of_write` → `prove_history_blob` | yes; another write's receipt as above |
  | an epoch change | `epoch.rs` `void_epoch_proofs` | every statement and the anchor go | `void_blob_statements` | yes |

The `HistoryProof` mix (E6 L5 §4) makes the sim publish. The in-memory
remote takes History's two writes on hosted (`remote/mem/history.rs`: a
blob create is a create-only PUT, an append a create-only PUT at its `h/`
key under the device's tip and the delta's parent, with a History late-commit
delay hook `delay_history_append` that re-checks epoch, key absence, tip,
and parent CAS at commit time) and arms the proof
faults (`remote/mem/proof_faults.rs`: `MisstateHash`, `FeedReplay`,
`OmitDelete`, `SwapBytes`, `FeedTwice`, `Contradict412`, `LongVersions`,
with `LyingReceipt` from the door and `DelayHistoryAppend` in `history_proof_ops`), all healed at quiescence. The world
(`sim/world/history_proof.rs`) stages a checkpoint of a device's own files
when History can take one (`Op::Checkpoint`, a full manifest after a gap),
supplies its dependencies, passes whole days (`Op::TickDays`), and keeps
an independent truth ledger: each device's own bytes by event (`TrueBytes`,
with its session and clock offset): those that truly reached it in a reply
its engine took or that the remote truly stored from it (`Truth::Held`),
a receipt's label for bytes it sent (`Truth::Acknowledged`), and a 412
echo after a lost send (`Truth::Echoed`); each tuple the remote stated to
each device, by session and epoch, with a complete listing's omissions
stated gone (`list_page`); and every stored append (including late commits
drained in commit order), tagged with simulator ground-truth `StagedOrigin`,
decoded by the sim's
own decoder and materialized over its stored chain (`materialize`; an
undecodable append or a missing base is a finding), plus every completed
inventory view (`AnchorSeen`, `list_page`). HP-promise tracks inductive
true-byte provenance (`own_bytes` of the append's session, or bytes carried
through an earlier matching archive marker in the same epoch); HP-marker
verifies marker presence, independently computed BLAKE3 digest, and
`proved_at` bounds; HP-anchor verifies every vouched blob has a complete
inventory view in the append's session and epoch; HP-dispute settles a
dispute only by own bytes of the tuple named (A2 commit 5 + Job B);
HP-unique checks both `pub_id` presence/uniqueness across epochs and
independent simulator `StagedOrigin` uniqueness (per-staging uniqueness in
the `HistoryProof` mix, catching `ProofPlant::NewPubIdOnRestage`, plus
unit-tested OID uniqueness with tip repairs exempt on OID). The
checks (`sim/oracle/history_proof.rs`) are HP-promise, HP-marker,
HP-anchor, HP-dispute, HP-unique, HP-image, HP-request, HP-live, and HP-cost
(`sim/tests/history_proof.rs`). One lie no client can see is excused and counted
as the stated limit: a refused create's descriptor that echoes the request
while the key holds other bytes, after this device's own send of that seal
got no usable reply (S725). A receipt that names another version for the
bytes it truly stored is counted, not a limit: the promise holds the
version as the server's label (S726).

The promise (ruling (a) on H1): No checkpoint names a blob unless this vault's device, within the last 30 days, opened those sealed bytes under the vault key or sent them and was told they were stored, and the server's current statement of the blob agrees with that proof's (version, hash). The version is the server's label: it is checked against every later statement, never authenticated. Stated limits: a server that swaps or drops bytes after a proof, or that acknowledges a write it did not keep, while stating the same tuple (bounded by 30 days: an aged proof is read again, and a 404 re-creates); the writer's own clock skew. A test-only plant per check
(`ProofPlant`, `sim/tests/history_proof.rs`) shows each one red; the
HP-image and HP-request plants go in through the world's own hooks before
the summary collects (`plant_proof_records`).

A2 commit 6 (M2, M5, M6, L1). The truth ledger's records live in
`sim/world/history_proof/records.rs`. A blob read's bytes are true only
when the sim's own decoder opens them (`history::decode_blob`), at the
protocol hash its part count gives (`protocol_hash` in
`remote/mem/proof_faults.rs`, computed apart from the engine's
`parts_hash`; the remote's `true_tuple` uses it too); a completed upload
the remote truly stored is true at its multipart hash (`uploaded`); a
range read is a statement and true bytes once its spans cover the object
(`range_span`). HP-live's twin compares outcome records
(`LiveOutcome`: convergence, every device's live files, the remote's live
files, the live checks) through `hp_live_twins`, in its test and in the
exam (`TMP-hp-live`); a Conflict hold is excused as swapped bytes only
for the blob History reads (`swap_excused`, through the sim view
`history_read_key`). An uncovered cut is no excuse (A3 commit 2, after
the L5 stall fix): `history_proof_holds` names a hold whose cut the floors
also outgrew "Conflict, cut also uncovered". Since the L5 A4 job
(`hold_reason`), an uncovered cut is HP-live whatever the hold, with no
hold at all ("cut uncovered"), and so is every hold but `Capacity`,
`Reserve` and `ClosedInterval`; the exam's `held_uncovered` column counts
every uncovered-cut finding. The generator adds `DropWithReceipt` (an honest
receipt for a blob write the remote then drops, put back at quiescence:
the stated limit) and `SnapshotRemote`/`RestoreRemote` (the service
restores the vault: rows roll back under new versions, cursors expire,
the epoch moves), counted at their target (`dropped=`, `restores=`).
These three are parked until triaged (2026-11-28): the generator no longer
draws them (their rolls 97–99 went back to the tick they drew before, so
the exam's op lists are A2 commit 5's), and only their pin
(`l1_a_dropped_write_and_a_remote_restore_fire_with_no_hp_finding`) runs
them. A separate job triages their live findings and draws them again.
The open triage ruled on `DropWithReceipt` (no excuse owed): its findings
all came from a drop still armed when quiescence started, which fired
after the remote's one heal; quiescence now disarms it
(`disarm_drop_with_receipt`).

The `HistoryClock` mix (E6 L5 job S) runs HistoryProof on the time
model's two clocks (`sim/world/clock.rs`, its own salt, so no other mix's
op list moves; HistoryProof's draws go through the shared `proof_ops`
unchanged). Each device keeps its own hosted governor and an elapsed and
a wall offset from the world's clock, both starting at
`CLOCK_EPOCH_MS`. The engine's `now` is the device's elapsed reading
(`dev_at`); the wall (`dev_wall`) goes to its governor at every turn
(`clock_turn`, as `sync_gov_wall` does) and is the checkpoint time. Three
ops: `WallStep` moves one device's wall alone, minutes to days either
way; `Sleep` stops one device (no turn, no hook) while both its clocks
run on with the world's, under a minute to two days; `ServerPause` arms
a budget 429 with a usable wait (1 s to 1 h) on the next request its
scope covers (`scope_covers`), served at the request's completion and
recorded (`PauseServed`). A restart re-anchors the elapsed clock at the
wall with a fresh governor (`clock_restart`), as the app's
`elapsed_clock` does. Quiescence disarms the pause and runs past every
pause still standing (`heal_clock`). `TMP_STRIP=clock` makes the clock
ops no-op ticks, the mix's control; the exam prints `TMP-clock`. HP-request
counts no listing a budget pause or transport fault refused (S727) and excuses
one recovery listing immediately following a wire-observable two-wave read-path
mismatch (S728).

The time rule's checks (`sim/oracle/clock.rs`, job S commit 2) read the
mix's evidence: every request a device sent at its elapsed completion
reading (`SendSeen`), the pauses served, the holds still standing at a
turn past a served pause's stated end (`Overheld`, read at each turn
through the governor and, for a key, the engine's choke point via
`Engine::sim_budget_hold`), and saved dates that are not the wall's
(`DateWrong`). The server keeps a served pause standing until its stated
end on the world's clock and refuses every request it covers, from any
device, with the wait left. `HC-pause`: no covered request leaves inside
a pause the device was told of, and at its first turn past the end
nothing holds that no other pause of its life explains (the sim moves time
only at ops, so "plus one step" is that turn). `HC-quiet`: convergence,
and no pending entry past quiescence beyond History's excused holds.
`HC-storm`: at most `STORM_MAX` (3) refused requests into one of a
device's own pauses. `HC-date`: every new activity day is the wall's UTC
day at that turn or the last one, and every conflict copy is named at the
wall's seconds at one of the device's turns (the sim can apply a plan a
turn after it was made). Each has a planted regression in the engine
(the job S report).

The `HistoryLies` mix (job S commit 3, B2 rule 3′) runs HistoryProof with
two once-only lies from the in-memory remote (`remote/mem/proof_faults.rs`),
its own salt: `RevertTuple` states another hash for a blob in the next
listing or feed row that names it, then the truth again (with `reject`, on
a hosted first listing page that also drops its cursor, so the client
rejects the page and lists again, and only the observation at arrival
sees the lie); `WrongVersionGet` serves the next GET of a blob under
another version label with the true bytes. The sim records every
statement as delivered to each writer, whatever the engine then does with
the page, and now a blob GET's or range's 404 as the blob stated gone to
that writer (`reply_records`). `TMP_STRIP=lies` is the control; the exam
prints `TMP-lies` (lies told). With the arrival dispute removed from the
door (`observe_page`'s `Contradicts`), HP-dispute names a run of this mix
and of no other: the fetch's end disputes every row of a page it keeps,
so only a rejected page needs the arrival rule.

B3's age (E6 L5, the 30-day rule on own proofs): for History,
`blob_proven(bid, ProofUse::History { now })` also needs this device's
bytes to be under 30 days old at `now` (`fresh`, `PROOF_MAX_AGE_MS` in
`engine/blob_proof.rs`); live sync reads no age. Freshness is read only
when History asks (the archive row size, the dependency scan, an
append's validity), never when a reply lands, so a reply that crosses
the boundary holds nothing (r2-M3). An aged proof stays in the ledger
and only means "prove by bytes": `history_blob_recheck_needed` reads
the key once (`ledger_aged`), since a create seals the bytes again and
its refusal would state the old seal; a read that finds no object leaves
the create. Two proofs of one tuple keep the later time, and a clock
that went back counts a proof as new. The sim's boundary faults:
`ClockSkew` (a per-device clock offset), `DelayReply` (a reply lands
later than its send), and `AgeTo` (the clock moves to 30 days plus a few
ms on a device's oldest own proof, and a full checkpoint follows).
HP-promise's age term: some of the writer's own bytes of the named tuple
are under 30 days old when the append was sent, plus the writer's clock
offset's fall between those bytes' event and the send (S724). The archive row's seal size asks
`blob_proven(bid, ProofUse::Live)` (M7): an aged proof states no size, so
the single-PUT limit never drops a blob whose object exists; only a
create must fit. When a dependency must be created and its seal does not
fit (its proof went after staging), `supply_history_blob` calls
`restage_history` (`engine/history_write/recovery.rs`): with no append
out, the outbox goes and the queued checkpoint stages again, its row
now stating the seal's size, so the limit omits the file. It is the third
owner of `history.outbox` writes. L2 (A5 commit 4): `history_blob_needed`
and `supply_history_blob` do no blob work while `history_exact_key()` is
`Some` (a lost append is unresolved and may have landed), so the exact
append resolves before any dependency is supplied or the outbox dropped.

### Apply receipts (L35)

- `L35 receipts`: each apply operation has explicit owners.
  `Plan::owners` holds one `OpOwners` per batch operation
  (`plan/types.rs`): `File` with its `planner`, `owner`, and `displaced`
  keys, or `Copy` with every key that planned the copy. `plan_applying`
  in `plan/applying.rs` builds the receipts from them, and `Plan::linked`
  holds the adopts that wait for their batch operations. A receipt
  loads only when tagged `own` (`read_applying` in `state.rs`);
  `parse_with_migration_stats` counts the untagged ones it drops. Only
  `complete_apply`, `abort_apply_and_rescan`, `clear_writer_moved_placements`
  (on the read after each scan, through `placement_cleared_by_writer`),
  `retire_placement_on_adopt` (`engine/local_apply.rs`), `post_plan`
  (`engine/plan_hook.rs`), and `retire_confirmed_placement`
  (`engine/complete/confirm.rs`) change `state.applying`. `placement_confirmed`
  in `plan/applying.rs` is the one placement test. `obsolete` uses it,
  and so do `retire_placement_on_adopt` (shared by `post_plan` and
  `complete_apply`) and `retire_confirmed_placement` (on push
  confirmation).
  `settle` in `plan/applying.rs` is the one test that settles a receipt
  against a scan after a reload; `plan_key` (`plan/key.rs`) and the
  first-sync planner (`plan/first.rs`) both call it, and a pure adopt it
  yields clears the receipt in `post_plan`. A recorded absence matches
  only on a complete scan: an incomplete one (a directory that could not
  be listed, or a held scan) can omit a file whose removal is not yet
  durable, so its absence settles no receipt (L44).
  The one other adopt that rests on absence, R5's live entry with no
  file against a newer tomb, is guarded in `plan_key` before it calls
  `plan_r5`: a missing file adopts a newer tomb only on a complete scan:
  an incomplete one (a directory that could not be listed, or a held
  scan) can omit a file whose removal is not yet durable, so its absence
  proves no delete and the tomb waits, like a vanish (L44).

### History floors and their uses (E6 L2)

- `E6 floors`: only `HistoryState::observe` (`state/history.rs`)
  writes `floors`. It raises a key's floor and never lowers it. Only
  `observe_live` (`engine/history_read.rs`) and `finish_history_head`
  (`engine/history_read/walk.rs`) call it. The predicates are `HistoryState::below_floor` and
  `plan::verify`'s `below_floor`, `floor_unmet`, and `copy_known`.
- `E6 head-coverage`: only `maybe_plan` (clearing it when first sync
  ends quietly) and `post_plan` (setting it under a History hold)
  write `SyncState::provisional`. Only `defer_history_plan` and
  `finish_history_release` write `authority_waiting`.
  `history_authority_held` holds when the vault needs a write epoch
  and History is at capacity, has overflowed, or has heads that
  `history_heads_covered` does not cover — except when
  `history_damaged_only` (`engine/history_read/damage.rs`) holds (all
  non-current heads are confirmed damaged, with no `NeedsUpdate`,
  `Capacity`, `ForeignScope`, unread/paused walk, or `needs_feed`), in
  which case live book sync continues while `history_wait` reports
  `HistoryWait::Damaged` (and only then — if `NeedsUpdate`, `Capacity`,
  `ForeignScope`, an active/paused walk, or `needs_feed` also holds
  authority, that holding reason wins over `Damaged` so the UI never says
  "Your book still syncs" while uploads wait). While relying on this
  exception (`relying_on_damage_exception`), `PlanCtx::require_base`
  tightens `plan::verify::descends` to reject `base == None` returns as
  doubt (visible Conflicts + `PushReason::Doubt` convergence instead of
  silently replacing local bytes). Unconditionally across both healthy and
  damaged books, `same_stamp && same_bytes` requires `same_path`,
  equal-bytes adoption requires `meta.stamp >= entry.stamp`, and
  `repair_known_copy` / escalated doubt skips `ApplyOp::Copy` when
  `meta.blake3 == hash`. `history_plan_blocked` also
  waits for the release fetch. User decision (2026-11-29): a History hold
  never blocks live downloads, and when the server pauses the read of a
  History head's segment, that book's uploads wait until the pause ends
  (History authority stays), downloads keep going, and edits remain safe on
  disk and upload by themselves when the pause ends.
- `I-history-damage`. E6 L5 A6 jobs 1–3. In the bound vault, an unreadable
  chain, a completed inventory below an accepted head, or authenticated
  contradictory evidence at the accepted key confirms damage. A missing
  or mismatched segment GET (including its version and part count) needs
  two failures for the same advertised row separated by a completed feed
  refresh. A foreign-scope head retains the History hold as a separate
  reason. Read pauses, local retries, unwalked heads, newer formats and
  capacity waits have their own paths. `engine/history_read/damage.rs`
  owns each writer's block and retry, plus `acknowledged_gaps`
  (`commit_acknowledged_gaps` is the sole inserter; `restore_damage`,
  `retain_history_damage`, and `clear_history_damage` prune or clear it
  whenever a writer advances or its row changes). It preserves the wait
  across other writers' inventory changes. A due regression builds a complete
  inventory from the start of the hosted change feed. Other due probes walk
  the chain. The elapsed wait doubles from two
  minutes to one hour. Verification clears the record. Retry or a changed
  boundary resets the wait and keeps verification owed. The optional
  `damagedBackoff` and `acknowledgedGaps` fields (`state/history_damage.rs`,
  both B7-lenient) store the wall date and previous delay (or zero delay
  for verification still owed) and the foreign boundaries acknowledged by a
  same-book restart. At reopen the engine clamps the remaining wait to that
  delay and anchors it once to the elapsed clock. When only confirmed
  damage remains (`history_damaged_only`), live book sync continues under
  `PlanCtx::require_base`; own damaged heads (`Unreadable`, `Regression`,
  `Contradiction`, or missing all `h/own/*` via `Kalem-History-Tip: *`)
  heal automatically on the next local save via a plain v2 `full: true`
  checkpoint with verified readback (`repair_source_ok`), while live floor
  rises restage without spending `CAS_RETRIES`. Explicit same-book restart
  (`sync_restart_history` → `HistoryCheckpoint::restart`) publishes a full
  checkpoint and commits `ack_gaps` to `acknowledged_gaps` only after
  verified readback; a foreign writer advancing past the acknowledged
  boundary automatically resumes normal reading.
- `E6 older-consent`: only `answer` (`engine/status.rs`) inserts into
  `older_consent`, keyed to the key's floor at the answer. Only
  `void_older_consent` removes and only `prune_older_consent` retains
  (`engine/push/floors.rs`); no other change is allowed. `post_plan` and
  `push_invalidated_by_floor` both ask `push_needs_older_consent`.
- `E6 doubt Reupload`: only `date_doubts` and `date_older_own_versions`
  (`engine/complete/view.rs`) and `clear_doubt`
  (`engine/complete/confirm.rs`) change `doubts`. Only
  `clear_doubt` changes `doubt_checked`, plus three ratcheted writes in
  `build_get_list` (`engine/fetch/get_list.rs`). The 60-second recheck test on
  `doubt_checked` sits only in `doubt_recheck_due` and `next_wake`.
  Escalated doubts in `plan/key.rs` always send the device's copy as
  `PushReason::Doubt` (with or without History heads; the head-gated
  `over_served_reason` split is retired), and `seal_checks` in
  `engine/push/seal.rs` never drops `PushReason::Doubt` as unchanged.
- `E6 write stop`: `WriteStop::ClockExhausted` is built only in
  `Engine::status` and mirrored only by `SyncWriteStop::from`
  (`sync/snapshot.rs`). Only `Engine::new`, `absorb`,
  `lift_history_clock`, and `seal_pointer_inner` write `state.lamport`.
  Each only raises it, and `seal_pointer_inner` refuses a stamp past
  `INT_MAX`.

### Sync activity ("Synced most often")

Settings › Sync lists the files this device synced most often, per book,
from an advisory `activity` block inside each vault's state file
(`state/activity.rs`): per UTC day, the last seven days, a Misra–Gries
counter with k = 9 keyed by the `f/` key, in 10 rows. Over a day's n
transfers it guarantees exactly this: a file whose share exceeds
n/(k + 1) keeps its row; a shown count is a lower bound, short of the
truth by at most floor(n/10); a day of at most 10 files counts exactly.
It does not promise the top-three order among files whose lead is within
that shortfall (two accepted limits are pinned as such in
`state/activity_tests.rs`); a real loop, such as 300 of 2,000 transfers,
always shows first. Settings shows the kept count as a plain number (the
approved copy), a lower bound. Ten rows a day, seven days, and path
hints of at most 96 bytes keep a full block near 10 KB. It
never refuses the state file: one rule (`VaultActivity::parse`, over the
field's original text, bounded before any tree is built) reads it for
the engine and for Settings' projection (`from_state_file`), a misshapen
block reads as empty, and a newer format is kept byte for byte. It is
written only when a day holds a count. A state write that fails for space
or size retries once without it (`sync/store.rs`'s
`write_vault_state`), so the block never holds Sync or a first-sync
choice when the core image fits. Stated limit: the atomic write stages
the new image beside the old file, which may still hold its few KB of
counts, so a disk too full to stage the core image beside them refuses
that save. Accepted limit: a download applied just before a crash, ahead
of its persist, is not counted again when the reboot adopts that version
without a new write.

- `I-activity`: only `count_upload` and `count_downloads`
  (`engine/complete/activity.rs`) count. `store_entry`
  (`engine/complete/confirm.rs`) calls `count_upload` for every entry it
  installs, and it counts a live entry carrying this device's stamp the
  stored entry did not hold: every confirmation of our write, by any path
  (direct or multipart `Stored`, resend, 412 adoption, salvaged row, or the
  plan adopting our own landed version), counts once. A fresh enrollment
  (`Engine::new` over a state that never synced) notes its stamp floor in
  memory, and this device's stamps at or under it (a re-added book's
  earlier uploads) are a baseline, never counted. `finish`
  (`engine/complete.rs`) calls `count_downloads` just before
  `complete_apply`, for each done op of the batch: a `Write`, or a
  conflict copy of another device's bytes, credited to the key whose
  remote version holds the copied bytes. Neither dirties:
  both sites already owe the persist that saves the count. Only the state
  codec, the counters, the open book's title note (`worker/books.rs`'s
  `open_vault`) and the Settings list (`sync/most_synced.rs`) read or write
  the field (and `Engine::new` its enrollment note), so no request,
  decision or hold can depend on it.

### Save durability (E6 L5)

A rename, a new folder or a delete is visible to every reader at once and
durable only once its folder is flushed. The barrier in
`core/project/settle.rs` keeps no ledger of what is pending: the kernel
holds it. Pinned by `sync/settle_tests.rs`, `sync/settle_interleave_tests.rs`,
`sync/driver_settle_tests.rs`, `core/project/settle_tests.rs` and the P13
counts in `core/tests/scale.rs`, against the crash model `core/volatile_fs.rs`.

- `I-export`: a reply built from the working tree (`Scanned`, `Read`,
  `FirstSyncStaged`) or one that tells the engine a change is on disk
  (`Applied`) leaves `FolderLocal::exec` (`sync/local.rs`) only through
  `Shared::settled`, after a settle pass that began after the reply was
  built. A reply that hands on no fact (a closed book's empty view, a read
  with no bytes, a stage that did not happen) needs no pass.
  `exec_unsettled` builds the reply and only `exec` calls it; the seam's
  `sync_scan_cached`, `sync_read` and `sync_apply` are called only there
  (and by the local wrappers and `stage_first_sync`), and the public
  `sync_scan` wrapper only by its `Project` forwarder. History segments and
  `CleanFirstSync` pass through. Two tree facts leave outside `exec`, and
  each settles first: turning a new book on (its id and title, before
  discovery and a new vault) and a download (its folder chain, before its
  binding).
- `I-live-tree`: `Settler::settle` lists the live tree on every pass and
  remembers no path. Each folder is listed before it is flushed, so a child
  removed after the listing answers `NotFound` when the walk reaches it.
  `Disk::rename`, `Disk::rename_new` and `Disk::remove_dir` bracket their fs
  call with `MoveSeq::begin`; an attempt waits a moment for a rename in
  flight to end without spending itself; a pass that a rename crossed, or
  in which a folder went away (`NotFound`, `NotADirectory`), is void and
  runs again (three attempts, then `NotNow`). A folder that cannot be listed
  or opened answers `NotNow`. The folder above the book is flushed once per
  open, at best effort. No fs-level rename sits outside the two bracketed
  `Disk` methods in the project, AI and command code (the registry scans all
  of `core/project/`, `core/ai/` and `commands/`).
- `I-refuse`: only `Settler::settle` sets `refused`, and only when a folder
  flush itself failed (a folder that did not open flushed nothing); it is
  sticky until the book is opened again. Passes and the latch run under the
  settler's own lock, never the project lock, so a pass that began before a
  refusal never answers `Settled`. While it stands,
  `Shared::held_while_refused` answers every door without running: a scan
  holds the last view this door handed on (`held_scan`: no tree access, no
  project lock; `held_listing` only before the first scan; nothing for a
  closed book), no bytes, a failed first-sync stage, and `CheckpointFailed`
  for an apply. A `NotNow` reply is withheld whole by `withhold` (the same
  paths, no hashes, incomplete, its adoptions requeued); `held_entry` is the
  shape both share with the scan's unread file after a failed reconcile.
- `I-capture`: in a book that syncs through Kalem
  (`Disk::syncs_through_kalem`, the one field that knows), `Store::commit_once`
  (`core/git.rs`) calls its `settled` closure after staging read the working
  files and before the commit; `Shared::commit_with` passes `Shared::settle`.
  No version is made from a tree that did not settle; while a refusal stands
  nothing is staged, and the History timer backs off a held tree (2 s,
  doubling to a minute). A book that does not sync, and any build without
  Sync, makes versions as before the barrier (the user's decision, r2).
  `Drop for Project` settles a syncing book after the last stats flush.
- `I-whole`: a file Kalem writes is visible under its name only after its
  content was flushed. The stats CSV's rows are installed through a flushed
  temp file (`Disk::install_appended`), not appended in place; the crash
  model reports any content write over a live file's final name.
- `I-order`: a flush that orders two local steps for crash recovery is
  called by name at that step and is not the barrier's: `sync_dir` is
  called only in `core/fs.rs` (the `write_atomic` family), `settle.rs`,
  `sync_copy_dirs`, the conflict resolver's `sync_directory`,
  `stage_first_sync`, `clean_first_sync_stage`, `apply_large_write`, the
  store's `write_confirmed` and recovery file, the History consent's
  `close_file`, `Disk::mkdir_durable` (the kept folders before a file moves
  in), and the download's `flush_new_chain`.
- `I-protocol-boundary`: `Sealed` lives in `kalem-sync-crypto` (`sealed.rs`,
  re-exported at `vault::Sealed`), and the protocol-layer modules (`remote`,
  `hosted`, and `gov`) never import `crate::{vault,meta,plan,state,local,sched}`
  in production code.
