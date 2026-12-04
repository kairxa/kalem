# Glossary: the id schemes in docs, plans, and code comments

Every scheme below answers three questions: what the list is, where it
lives, and 2–3 examples. "Scratch only" means the list lives outside the
repo today, and should move into `docs/decisions/` with its job's
records.

## Provisional first download

A fresh download can install verified files at unused paths while Sync
checks History. The app saves a provisional baseline before applying
the files. A seeded reopen resumes the first sync with that baseline.
Changes to installed keys and publication of local edits wait for
History coverage and ordinary reconciliation. The mark clears when
first sync completes.

## Terms the engine map uses

Paths are as in `docs/sync-engine-map.md`, under
`crates/kalem-sync-engine/src/` or `src-tauri/src/`.

- Floor: the highest authenticated stamp this device has seen for a
  file key, kept in `HistoryState::floors` (`state/history.rs`). It
  only rises (`HistoryState::observe`). A version stamped below it is
  "below the floor" (`below_floor`), and `floor_unmet` in
  `plan/verify.rs` decides when the floor recovery table applies. Not
  the device file's floor (the `floor` field on `Engine`).
- Head coverage: every History head is read and current (or explicitly
  acknowledged at its damaged boundary), with no capacity, overflow,
  update, or damage hold (`history_heads_covered` in
  `engine/history_read.rs`). Distinct from live History authority
  (`history_authority_held`): when only confirmed damage remains
  (`history_damaged_only`, with no `NeedsUpdate`, `Capacity`,
  `ForeignScope`, unread/paused walk, or `needs_feed`), live book sync
  continues under strict-base descent (`PlanCtx::require_base`) while
  `history_wait` keeps showing `HistoryWait::Damaged`. For every other
  unsettled head, History authority stays held. A History hold never blocks
  live downloads; by user decision (2026-11-29), when the server pauses the
  read of a History head's segment, that book's uploads wait until the pause
  ends (E6 L2 History authority stays), downloads keep going, and local
  edits stay safe on disk and upload by themselves when the pause ends.
- Provisional install (guarded install): the writes a first download
  may make while head coverage is pending. `strip_guarded_install` in
  `engine/plan_hook.rs` keeps only create-new writes to keys with no
  entry and a remote file, with their linked adopts and receipts, and
  drops every push and ask. `SyncState::provisional` marks the
  baseline (see Provisional first download, above).
- Doubt: a fetched version that neither descends from the entry nor
  adopts silently (`date_doubts` in `engine/complete.rs`). The engine
  re-reads it exactly after 60 seconds (`doubt_recheck_due` in
  `engine/fetch.rs`).
- Doubt Reupload: an escalated doubt sending the device's copy over a
  served version of another lineage it never installed, as
  `PushReason::Doubt` (`plan/key.rs`). Seal time (`seal_checks` in
  `engine/push/seal.rs`) never drops `PushReason::Doubt` as unchanged,
  both with and without History heads.
- Older-copy consent: the per-file "Upload older" answer
  (`Ask::OlderCopy`), stored in `older_consent` against the floor it
  was given under. A higher floor (`prune_older_consent`) or an
  observed copy at or above the floor (`observe_live`) voids it.
- Write stop: this device may not send because its clock is spent
  (`WriteStop::ClockExhausted`, when `state.lamport` reaches `INT_MAX`).
  Reads and Apply go on.
- Epoch hold: the vault's write epoch changed under work in flight.
  `hold_epoch` sets `epoch_held` (reported on `Status::epoch_held`),
  stops the round, and voids the epoch's proofs (`void_epoch_proofs`)
  until Retry (`apply_retry`) or restart.
- Relist pause: a second cursor-expired feed reply within the hosted
  hourly pacing window pauses the vault. `complete_page_fault` sets
  `relist_paused` (reported on `Status::relist_paused`) until Retry
  (`apply_retry`), an app update (`Event::AppUpdated`), or restart.
  `sync/snapshot.rs::status_parts` projects both `relist_paused` and
  `epoch_held` to the UI's book-level reconciliation pause
  (`SyncVaultStatus::paused_410`).
- Receipt: an Apply record in `SyncState::applying`, saved before the
  batch runs. Since L35 each one carries an `"own": true` tag (the
  plan's in-memory `Plan::owners`, `OpOwners`, names each op's owner),
  and untagged receipts from older builds are dropped at load.
- Ratchet exception: a counted old form in
  `scripts/check-sync-legibility.py` that may only shrink.
- Settle (E6 L5): one pass of `Settler::settle` (`core/project/settle.rs`)
  that flushes every folder of the live tree, so every rename, new name,
  or delete visible when it began is durable. It answers `Settled`,
  `NotNow` (a folder could not be listed or opened, or renames kept
  crossing it), or `Refused` (the disk refused a flush itself, not an
  open: sticky until the book is opened again). Passes run one at a time
  under the settler's own lock. Since r2 only a book that syncs through
  Kalem settles for History and at close.
- Held book (E6 L5 r2): a book whose doors are withheld, by `NotNow` for
  one reply or by a standing refusal for every reply. A held scan answers
  the last view's paths with no hashes and no look at the tree. Its status
  reads as pending (`local_pending`), never "Synced": the hash-less
  entries keep the engine's local work open.
- Door (E6 L5): a place where a fact read from the working tree leaves the
  project toward Sync, or where the engine is told a change is on disk:
  the `Scanned`, `Read`, `FirstSyncStaged`, and `Applied` replies of
  `FolderLocal::exec`. A withheld reply is the door's answer when the pass
  did not settle: no hashes, no bytes, or `CheckpointFailed`.
- Server door (E6 L5 B7): where a value the hosted service sent enters
  the engine. `Version::from_wire` (`model.rs`) is its one constructor for
  a version; the saved image's reader takes any spelling, so it is never
  stricter (`I-server-door`). Not the working-tree door above.
- Write receipt (E6 L5 B1): a write's success reply, `Reply::Stored`, with
  the descriptor it says it stored (`WriteReceipt`). `judge_write_receipt`
  (`engine/receipt.rs`) makes one that states another key or other bytes an
  unusable response. Not an Apply receipt.
- Ledger, statement, anchor, dispute (E6 L5 B1 to B3, `engine/blob_proof.rs`):
  the ledger holds this device's byte proofs of blobs (`ByteProof`: the
  version, the sealed hash and when); a statement is what the server last
  said a blob is, this session and epoch; the anchor is the session's first
  complete listing in the epoch; a blob is disputed when the server stated two
  hashed tuples for it (or one other than this device's bytes, with no
  statement held), until bytes settle it. Negative evidence (a gone entry, a
  dispute) counts when its page arrives; positive evidence (a row, an
  omission, the anchor) when the fetch completes. `blob_proven` joins the two. A
  direct statement is the server's answer about one blob (a receipt, a
  refused create's descriptor through the door's `observe_412`, a GET's own bytes, a
  blob GET's 404 or a body that did not prove, through `observe_read`),
  which counts at any time. Not an Apply receipt's ledger nor the oracle's
  truth ledger.
- Truth ledger (E6 L5 §4, `sim/world/history_proof.rs`): the sim's own
  record, by event, of each device's own bytes (`TrueBytes`: held, a
  receipt's label, or an echo after a lost send, with its session and
  clock offset), of each tuple the remote stated to each device (a
  complete listing's omissions as gone), and of each stored append,
  decoded independently and materialized over its chain. The HP checks
  read only it. Not the engine's ledger above.
- HP checks (E6 L5 §4, `sim/oracle/history_proof.rs`): HP-promise,
  HP-marker, HP-anchor, HP-dispute, HP-unique, HP-image, HP-request, HP-live,
  and HP-cost (`sim/tests/history_proof.rs`), the `HistoryProof` mix's oracle.
- Stated limit (E6 L5): a server lie no client can see without reading,
  so the oracle excuses and counts it: swapped bytes under a true tuple,
  and a refused create's descriptor that echoes the request after the
  device's own lost send of that seal (S725). A receipt's version lie
  (S726) is inside the promise: the version is the server's label.
- Proof age (E6 L5 B3, `fresh` in `engine/blob_proof.rs`): this device's
  own bytes vouch for a blob in History for under 30 days from when it
  read or wrote them (`PROOF_MAX_AGE_MS`); an aged proof means "read the
  bytes again", never a hold, and states no seal size in the archive row
  (M7). Live sync reads no age.
- Restage (E6 L5 M7, `restage_history`): the History outbox is dropped so
  the same queued checkpoint stages again; used when a dependency must be
  created but its seal no longer fits a single PUT. Never while the exact
  append is unresolved (L2, A5 commit 4): no blob work happens then.
- Restage a saved checkpoint (E6 L5 stall, `restage_saved_checkpoint`):
  the staged intent is built again under a new key over today's floors,
  keeping its OID, name, time and archived bytes; used when a floor rose
  after staging (an own write's receipt, a received write, another
  device's head) so the cut no longer covers it (`I-history-restage`). It
  keeps the plan the version was staged under, saved in the intent
  (`HistoryIntent::trial`, A5 commit 6, M3).
- Boundary faults (E6 L5, the `HistoryProof` mix): `ClockSkew`,
  `DelayReply`, and `AgeTo`, which put an own proof within a few
  milliseconds of 30 days when History scans, sends, or lands a reply.
- Live outcome (E6 L5 A2, `LiveOutcome` in `sim/oracle/history_proof.rs`):
  HP-live's twin record, what live sync leaves at quiescence (convergence,
  each device's live files, the remote's live files, the live checks),
  equal with History on and off.
- Wait for a settled round (E6 L5 A3 commit 3, `wait_for_settled_round`):
  a History dependency read whose bytes do not open, or are not the
  expected content, leaves the version waiting instead of held; the key is
  read again once a live round settles after it (`I-history-read-waits`).
  "After" counts settled rounds (`settled_rounds`), not clock readings
  (A5 commit 5, M2).
- Observe at arrival (B2 rule 3′, E6 L5 A5 commit 2): every server reply
  that names a blob reaches `observe_blob` the moment it is taken, before
  any early return, restart, re-queue, skip or drop. What removes or
  disputes applies then; only a row becoming the statement, a complete
  listing's omissions and the anchor wait for the fetch's end. Since A7
  commit 5 one door, `observe_reply` (`I-blob-door`), called first in
  `finish` for every reply: a page's statements (`observe_page`:
  `Contradicts` for each hashed blob row, `TwoRows`, `Gone`), a GET's
  (`observe_get_reply`) and a 412's (`observe_412`); the ingress table is
  in the engine map.
- Judged reply (E6 L5 A7 commit 4, `I-judge-once`, `Judged`): a transport
  reply after the receipt door, made only by `Engine::judge_remote`. Every
  drive path reports it to the governor (`report_judged`) and lands it
  (`finish_judged`), so both hear the same result: a lying receipt is a
  failure to the governor too, and the recheck and resend after it wait
  out the failure's backoff. A `Cancelled` passes as it came, neutral.
- Publication ID (History, Issue #3, `ManifestMeta::pub_id`, `hist::publication_id`):
  a 16-byte BLAKE3-keyed durable identity derived from `(keys.content, rpid,
  device, interval, oid, confirmed_count)` and sealed into History manifest
  meta (outside `head_evidence()`, B7-lenient on decode). Replaces the cap-8
  `superseded` list and M7 carry: every retry, floor-rise restage, or M7
  drop-and-restage before confirmation shares the same `pub_id`, so any
  late-landed earlier send is recognized on the authenticated own tip without
  eviction or duplicate publication, while `HistoryState::staged_counter`
  keeps key allocation strictly monotonic across M7 drops and crashes.
  Verified in the simulator by `HP-unique`.
- History log line (E6 L5 A7 commit 0, A8 commit 5, `I-History-log`):
  `history <op> started` and `history <op> finished status=<s> [fault=<f>]
  in <ms>ms`, the end written for the engine's judged result (A8 fix 4:
  `HistoryLog`, at `finish_proven_logged`); `with the response
  incomplete (<f>)` when the server answered and the transport cut it off,
  `with no reply (<f>)` when nothing answered. Never a key, title or
  content.
- Publish step (History replay, E6 L5 A7 commit 0, `I-History-wake`):
  what the worker's next History turn does, from `next_publish`: confirm
  the front version, supply a staged version's dependency, or stage the
  front. The replay wakes when it turns from none to one (edge-triggered);
  its 60 s probe is the fallback. Confirm needs no signing key; Supply
  and Stage do (A7 fix 2). `runnable_publish` says whether the step can
  run now, for the wake and the step alike: Confirm needs no account view
  and no idle live work either (A8 commit 4). Supply attempts
  (`supply_attempts`, test-only, A8 fix 2 commit 4): how many times the
  replay opened a reader for a dependency, per History repository; the
  world pins count them to show a failed supply is not retried at an edge.
- Transient fault (History, E6 L5 A5 commit 1, A7 commit 1,
  `I-history-transient`): `Busy`, `Budget`, `Lost`, `Cancelled`, `Edge`,
  `UnusableResponse`, a 5xx or an unparsed 429 `Refused`, and on the exact
  read a codec-refused 200, on a History append, create or read. Only the
  classifier names these, or any other fault that is not an answer
  (`NoResend`, `HashMismatch`, `UploadExpired`, `CursorExpired`; A8 commit
  6), in the History writer. It
  retries after the governor's backoff and never sets a hold. History
  fault classifier: `history_fault_action`, which maps each request and
  fault to `Recheck`, `Resend`, `WaitUntil`, `WaitStop`, `WaitRound`,
  `ResendOnce` (a hash mismatch on a write: sent again once per key and
  episode, then held; A8 commit 3, fix 5) or `Hold`. `WaitStop`: a stop or quota stop on a History request that the
  governor records (`Governor::records_stop`); History sends nothing while
  the governor holds any (`history_stopped`). One it records no hold for
  (`507 quota_vaults`) is judged an unusable response (A7 fix 3).
- Vault inventory (`I-vault-inventory`): one list of at most 1,000
  vaults with valid, strictly increasing IDs and explicit null `next`.
  Discovery uses it to choose which sealed project records to check.
- Project scan (`I-project-scan`): a single request's cursor through a
  complete vault inventory, including missing and unreadable project
  records. A pace yield keeps the cursor and resumes at the next unsent
  read. The account session caches only opened project IDs and titles.
- Abandoned-upload cleanup: the engine aborts a stale upload by ID.
  A History-reserve rejection delays that abort at its own doubling
  deadline (2 s to 1 h), honoring any longer server wait within the cap.
  A completed abort or missing upload clears the deadline and counter.
- Budget pause (governor, C §6, `I-budget-pause`): a 429 budget's
  `{scope, until}`, which the app turns into a wait (`BudgetWait`: the
  server's `until − Date` or `Retry-After`, or `Unusable`), kept per scope
  in `budget_until` as an elapsed deadline. `Governor::budget_paces` says which
  lane a scope pauses (reads and download: reads; writes: writes; large and
  file: no lane). A pause always lasts (E6 L5 A8 commit 1): a reply with no
  usable wait pauses its scope from 2 s, doubling on each repeat. The
  fallback stays in its scope (A8 fix 1): a lane-wide scope pauses its own
  lane, `large` only sends over 2 MiB, `file` only its key (the engine's
  hold).
- Budget rule (E6 L5 A8 fix 2, `I-budget-rule`): a budget pause is enforced
  exactly at its scope on every send and wake path, through one choke point
  (`Engine::budget_hold`, with the governor's half `Governor::budget_hold`),
  and timed as a duration from the reply's completion on the elapsed clock
  (`gov::hold_end`, the one completion decision). The hold basis it used
  before the time model (`HoldBasis`, `HoldEnd`) is gone.
- Completion reading (E6 L5 T): the elapsed reading taken as a reply
  completes, by the worker after its remote op and by production's door
  after each account call (`Http::completion`). One reading carries
  through judging, reporting and finishing; a reply's waits are durations
  from it.
- Server calibration (`Governor::server`, E6 L5 T): the server's `Date` beside
  the elapsed reading of its receipt, newest first. An undated Account reads
  the server's clock from it, or before any dated reply from the device's
  wall estimate, never from the elapsed reading as a date.
- Elapsed clock (E6 L5 T, `worker/doors.rs::elapsed_clock`, `I-wall-edge`):
  the one process-wide, suspend-inclusive monotonic clock every `now` reads
  (`Millis`): the engine, governor, scheduler, History replay, Live machine,
  worker and account lane. Its origin has no calendar meaning.
- Wall reading (`WallMillis`, `I-wall-edge`): a calendar reading from the
  device's wall clock (`wall_clock`), or a server's `Date`. It names a UTC
  day, a file, an audit stamp or History's saved retry date. The engine
  schedules waits on the elapsed clock. Raw wall milliseconds leave
  `WallMillis` at the named calendar edges.
- Wall sample (`WallSample`): a wall reading taken beside an elapsed one, at
  each worker turn and account call. The governor keeps the newest (an older
  one is dropped) and projects the request day and its midnight from it;
  each engine takes its governor's at every poll for its own calendar edges
  (the activity day, the conflict copy's second, the last settled stamp).
- Account receipt (`gov/receipts.rs`, `I-reserve`): the observed elapsed
  reading and a shared serial. An Account candidate carries the byte totals
  observed at that boundary for its meter. An auth candidate carries the
  active totals until the body identifies the account. The byte meter is
  cumulative per account and UTC day, including cut HTTP object reads.
- Account session (`gov/session.rs`, `I-reserve`): the credential generation
  tagged by a process-wide `SessionId`. A same-account sign-in retains the
  governor and its meters, and advances the generation to fence old replies.
  Deletion-day writes use the session and the governor's winning receipt.
- Account grant (`gov/account.rs`, `I-reserve`): the entitlement decision
  from sign-in or redeem, applied in receipt order. Known usage stays in
  force until a metered Account view arrives.
- Resume watch (E6 L5 T commit 4, `worker/resume.rs`): a thread beside each
  worker that sleeps a short period and wakes the worker once
  (`Msg::Resumed`) when the elapsed clock ran well past it: the device slept.
- Calendar edge (E6 L5 T): a place that needs a date rather than a wait,
  and so reads a wall reading: the UTC request day and its midnight (shown
  as a date; scheduled as an elapsed deadline bounded to two days), the
  transfer activity's day, the recovery kit's day, the checkout day, the
  retired-vault and conflict-copy names, the superseded binding's stamp,
  the deleted-screen comparison, History's saved retry date and every date
  the snapshot shows.
- Damaged History head (E6 L5 A6 jobs 1–3, `I-history-damage`): a confirmed
  unreadable chain, a complete inventory that regressed below an accepted
  head, or a same-key contradiction in the bound vault. Each damaged
  writer gets an elapsed retry that doubles from two minutes to one hour.
  The saved retry date lets reopen reconstruct one elapsed deadline.
  Foreign-scope heads and server read pauses have separate holds. When only
  confirmed damage remains (`history_damaged_only`), live book sync
  continues with `PlanCtx::require_base` so older, lower-base, or null-base
  returns become visible Conflicts instead of replacing local text.
- Recovery checkpoint (E6 L5 A6 job 3): a plain v2 `full: true` checkpoint
  (`parent = None`) published in the same Sync vault to heal an own damaged
  head (`Unreadable`, `Regression`, `Contradiction`, or missing all
  `h/own/*` via `Kalem-History-Tip: *`) or to serve an explicit same-book
  restart (`sync_restart_history`). Confirmed only after verified readback;
  live floor rises restage freely without burning `CAS_RETRIES`.
- Acknowledged gap (`HistoryState::acknowledged_gaps`, E6 L5 A6 job 3):
  per-foreign-writer damaged boundary recorded only after verified readback
  of an explicit `sync_restart_history` checkpoint (`commit_acknowledged_gaps`).
  Clears the standing damage notice for that boundary while preserving
  already-accepted floors; automatically pruned whenever that writer
  publishes a higher counter or changed row so normal reading resumes.
- History budget wait (E6 L5 A7 commit 2, `history_write.budget_waits`): a
  `large`, `file` or other-lane budget pause on a History request, kept
  for the request's key for its wait (2 s to 1 h, or exact server duration
  for a usable own-key file pause) as an elapsed deadline, since
  no governor lane pause covers it; the budget rule's choke point reads it.
  A History hold never blocks live downloads, and by user decision
  (2026-11-29) when the server pauses the read of a History head's segment,
  that book's uploads wait until the pause ends (E6 L2 History authority
  stays), downloads keep going, and edits remain safe on disk and upload
  automatically when the pause ends. Refused CAS (`cas_refused`): the append's 412,
  `StaleTip` or `StaleParent`; only it, a competing append or a moved tip
  spends a CAS retry. It stands through the read and fetch retries for the
  same send; only the next send or a new intent clears it (A8 commit 2).
- Held at quiescence (HP-live, `ProofEvidence::held`): a device whose
  History stays held for a proof reason once the faults are cleared. Only
  swapped bytes of the blob History reads are excused (`held_excused`,
  for a Conflict hold); an uncovered cut is not, since the engine
  restages it (A3 commit 2). An uncovered cut with no hold, and any hold
  but `Capacity`, `Reserve` or `ClosedInterval`, count too (the L5 A4
  job). A
  version still waiting on a read that did not prove counts as held too
  (A3 commit 3), swapped bytes or not (the L5 A4 job: quiescence heals
  them before its rounds settle).
- Pending and pinned (E6 L5, the crash model `core/volatile_fs.rs`): an
  entry op (create, rename, unlink, mkdir, rmdir) is pending until a
  folder flush makes it durable, then pinned. `BothDirs` pins it once
  every folder it touched was flushed; `EitherDir` (a journal) pins it and
  every earlier op when any one was.
- Placement check (E6 L5 r2, A-M13): the oracle's rule that a file a door
  handed on is, in every cut image, at a path it held at or after the
  door's look, or was unlinked since; beside the per-path value check and
  the blank check, which runs in every image.
- Case-only respell: a path change that stays in the fold, equal
  after `fold_path` (NFC, then simple case folding; `respells` in
  `plan/r5/eol.rs`). U7 reads it as Kalem's own placement, so against
  a delete it is no move (`rename_leaves_fold` is the oracle's side).
  On a case-sensitive disk a move between two real case-twin folders
  counts as one.
- Line-ending flip: bytes that are the base with every CRLF turned to
  LF, or every lone LF to CRLF, or for a mixed base one of its
  `eolForms` (`is_eol_flip` in `plan/r5/eol.rs`). Against a delete it
  changes no word (U7 widened, user 2026-11-27).

## S numbers: oracle excuses

What: one id per excused finding in the sync simulator's oracle, `S17`
to `S726`, two or three digits. Each excuse names a shape the checker
accepts, with the cell that first showed it. Where: comments in
`crates/kalem-sync-engine/src/sim/oracle.rs` and
`crates/kalem-sync-engine/src/sim/oracle/` (and `sim/world.rs`,
`plan.rs`, `plan/`, `plan/types.rs`), pinned in `sim/tests.rs` and
`sim/tests/`, and scored in `docs/sync-e2-known-issues.md`. The
catalogue is
`docs/sync-oracle-excuses.md`. Examples: S711 (a same-tick race ours
lost, then followed; cell 192h), S698 (a rename the batch's applying
record ties to the source; T7), S147 (an out-of-scope file under a case
variant of a folder, with its notice). Note: bare `S` in
`docs/sync-e4.md` means `docs/sync.md`, not an excuse. Not to be
confused with a review's Sn "should" items (S6b, S8b in the 2c design
review; `sync/open.rs` cites S8b), which carry a letter suffix or come
from a review.

## R numbers: planner and design rules

What: two lists in `docs/sync-e2.md` that share numbers: the §0 Rulings
table (R1–R27, design rulings: R4 hook shape, R9 a stamp older than the
entry's is a doubt, R10 keys, R23 vanish, R24 first sync's Keep both)
and the §6 planner rules (R0–R11: R0 scope, R1 verify each fetched
object, R4 layout and sender order, R9 first sync beside an existing
copy, R11 the bulk guard). The text says "§6 R9" when it means the
planner rule; a bare Rn is usually the planner rule, so check which
list. Note: bare `R` in `docs/sync-e4.md` means the Fable re-check, not
a rule.

## D numbers: E4 design decisions

What: the desktop design's decisions, grouped D1 (threads, store,
locks) through D5 (proof). Where: `docs/sync-e4.md` (§2). Examples:
D1.1 (one worker thread per profile, owning its vault drivers), D1.7
(the three IPC lanes), D2.9 (the books flows). Related: D-1 through
D-24, the "Decided in this design" list in `docs/sync-e4.md` §8, each
pointing back to its Dn.m (D-2 the app-data binding, D1.9; D-22 the 100
ms autosave budget, commit 2a); and bare `D` in the sources list (the
sibling `kalem-sync` `DECISIONS.md`).

## M numbers: three lists sharing one letter

What: (a) milestones in `docs/ARCHITECTURE.md` (M1a through M14; M11 is
Kalem Sync, the milestone the engine crate's docs cite);
(b) must-fix items from a Fable review, numbered per job (M1 through
M10, meaning differs by job); (c) bare `M` in `docs/sync-e4.md` (means
`docs/mobile.md`). Where: (a) in-repo; (b) scratch only, three sets:
`e4-2a/plan-amendments.md` (M1–M6), `e4-2b/plan-amendments.md` (M1–M9),
`e4-2c/plan-amendments.md` (M1–M10); should move into `docs/decisions`.
Examples: M1a (the Windows exe plus the on-disk format), 2a M1 (waiter
handoff, `Shared::waiters`), 2b M1 (the keyless seed), 2c M5 (signed-in
shows offline and at launch).

## L numbers: known-issues rows

What: the ship bar's rows, each open, accepted, or done with its job.
Where: `docs/sync-e2-known-issues.md`. Examples: L1 (reads under the
project lock; done in 2a), L10 (the scan walk against a Kalem move;
done), L15 (the first rename after a download asks; fixed in `ca93b4a`,
though the row's status cell still reads "fix built on e4-l15"), L16
(the drive-bound spin; open). The same table holds the save-durability
excuses (E6 L5): X2 (another program's folder move during a settle
pass), X-eio (a refused flush forgotten at restart), and X-fs (a
filesystem whose folder flush proves nothing). They are not the oracle's
X- check names in `docs/sync-oracle-excuses.md` (X-noop, X-vanish, …).

## T numbers: tier-2 findings and riders

What: the tier-2 review's findings (T1 through T12), some closed by
riders. Where: `docs/sync-e2-known-issues.md` (the T table).
Examples: T5 (a folder with files but no `_folder.yaml` derives its id;
done), T8 (the unlock placement; done), T12 (adoption reports
remembered across scans; done). Related: T-new-1 and T-new-2 (E3
handoff items).

## U numbers: user questions

What: open questions for the user, old (U1 through U10) and E4-new
(U-new-1 through U-new-6, U-E4-1 through U-E4-8). Where:
`docs/sync-e2.md` (§10) for the old set, `docs/sync-e4.md` (§8) for the
E4 sets; U-new-1 through U-new-3 originate in `docs/sync-e3.md` (§8
handoff). Examples: U-new-3 (autosave stalls while sync reads a large
file: fixed in 2a, user 2026-11-12, with a 100 ms budget, D-22),
U-new-6 (`before_sync`), U-E4-3 (Linux without Secret Service).
U-E4-1 was U-E3-1 (device-removal wording, moved to E4's list).

## Q numbers: plan questions, per job

What: the open questions in one job's plan, each with a recommendation
and an answer. Numbering restarts per job, so always cite the job.
Where: scratch only — should move into `docs/decisions`
(`e4-2a/plan.md` Q1–Q8, `e4-2b/plan.md` Q1–Q16, `e4-2c/plan.md` Q1–Q18,
every one answered in `e4-2c/plan-amendments.md`, with the user's
answers of 2026-11-16 on Q12, Q13, Q14, and Q18). Examples: 2b Q14 (the
`before_sync` wording; approved), 2c Q12 (book removal asks the
password; confirmed), 2c Q14 (sign-out while the kit is unsaved refuses
with `kit_pending`; confirmed).

## F numbers: Fable findings

What: numbered findings in a Fable review, numbered per review. The E4
design re-check's must-fix items `F1`–`F8` are named in `docs/sync-e4.md`
(status and sources). Other reviews' F lists (e.g.
`e4-1b-o1/fable-review.md` F1–F5) are scratch only. Bare `F` in
sync-e4.md's sources is the Fable review itself.

## CB numbers: copy-batch rows

What: one id per UI string in an E4 copy batch: CB, then the batch,
then the row (CB1-01 to CB1-51 for batch 1, the strings 3a-1 shows;
batches 2–4 cover 3a-2, 3a-3, and 3a-4 plus 3b). Each row is marked
APPROVED (with its `C#n` or `V` source), † (an Appendix B dagger row,
never approved, Q-U8), or NEW. Where: scratch only,
`e4-3ab/copy-batch-1.md` (English) and
`e4-3ab/copy-batch-1-final.md` (approved by the user 2026-11-16 with
Indonesian). Examples: CB1-02 (the signed-out trial line, Q-U5), CB1-03
(own storage comes later; Indonesian rewritten by the user), CB1-25
("What clears this:" is "Bisa beres dengan:").

## Others found by grep

- §14 #NN: the architecture decision log. Where:
  `docs/ARCHITECTURE.md` §14 (overrides the rest). Examples: §14 #57
  (the pre-release channel URL name stays `alpha`), §14 #61 (phone and
  tablet UI switches on by platform), §14 #31 (gate reuse by inputs),
  §14 #62 (Sync keys a file by its node id).
- Grid cells (`192h`, `666l`, `s272l`): a cell is a seed, then `h`
  (hosted) or `l` (list-only), and an `s` prefix marks the shifted op
  mix. Defined in `docs/sync-e2-known-issues.md`. A lowercase cell id
  is never an excuse id.
- Copy marks: `C#n` (the 26 approved copy lines in `docs/sync-e4.md`
  Appendix C, user 2026-11-13), `V` (the approved notice voice),
  `B†` (an Appendix B dagger row, never approved, Q-U8), `X` (a
  reusable i18n key). Legend in `e4-3ab/map-design-copy.md`, used by
  every CB row.
- `Q-U` numbers: the 3a/3b plan's user questions Q-U2 through Q-U8
  (`e4-3ab/user-decisions.md`, 2026-11-16: Q-U2 Linux prompt out of 3a;
  Q-U5 trial line; Q-U6 Riwayat and Sync fixes; Q-U8 † rows not
  approved; Q-U3, Q-U4, Q-U7 Claude's calls). Distinct from U and Q.
- `B` numbers: the Fable E4 design review's blockers B1–B4, cited in
  `docs/sync-e4.md` (B2 is the 2a large-read fix, closing K L1).
- `N` numbers: the 3a/3b review's numbered notes
  (`e4-3ab/review-design.md`: N17, N65, N92), used as CB row sources.
- `DQ-A` numbers: sweep checker rulings alongside the S numbers (e.g.
  DQ-A36, DQ-A38).
- Fix-list rows ("row 9", "fix-list 9"): rows of the fix list in
  `docs/sync-e2-known-issues.md` (row 9 is the ident seed, landed as
  `c47eb1b`).
- `K` numbers: questions to kalem-sync. K1–K8 in `docs/sync-e2.md` (K8
  is the ident keys, CONTRACT v0.6) and K-E4-1 to K-E4-3 in
  `docs/sync-e4.md` §8. Separately, bare `K` in `docs/sync-e4.md`'s
  sources means `docs/sync-e2-known-issues.md` ("K L1" is that file's
  row L1).
- `H` items: high findings of a Fable review, numbered per review, so
  cite the review. The E4 design review's H items are cited in
  `docs/sync-e4.md` (H4 the cross-process lock, H3 the app-data
  binding). Per-job reviews are scratch only (2a review H2: mid-batch
  rescans swallow the batch's events, fixed by the event snapshot; 2a
  review H4: the scan walk against a move, became L10).
- `I-` names: the E6 L2 read-path invariants (`I-view`, `I-owed`,
  `I-pace`, `I-grant`, `I-durable`, `I-unproved`, `I-epoch`,
  `I-reserve`, and `I-hold`), each a row of `REGISTRY` in
  `scripts/check-sync-legibility.py`, explained on page 3 of
  `docs/sync-engine-map.md` with the L35 and E6 rows. Not the oracle's
  I1 to I4 checks below.
- Oracle check names (`crates/kalem-sync-engine/src/sim/oracle.rs`
  and `crates/kalem-sync-engine/src/sim/oracle/`, `check()`): I1, I1b,
  I1c (lost versions), I2 (after quiescence the
  devices and the vault agree, holds excepted) with I2-wait and I2-base,
  I3-rename, I3-tomb, I3-chain, I3-remove, I4 (one file per ident) with
  I4-reid and I4-opaque, P1 (with P1-kept), P2, P3, P4 (a rename or
  create leaves the file at its name), L1, L2 (split folder spellings),
  `scans`, and the `X-` extra-work checks. The oracle's L1 and L2 are
  not known-issues rows L1 and L2: the ship bar's "L2" family is the
  check.
- `E` epics: E2 (the engine), E3 (the hosted client), E4 (the desktop),
  with E5 (own storage), E6 (synced History), and E7 (beta) still ahead.
  Where: `docs/sync-e2.md`, `docs/sync-e3.md`, `docs/sync-e4.md`. Not to
  be confused with the two-digit E finding families in
  `docs/sync-e2-known-issues.md` (E21: names that never synced; E24:
  half a swap landing).
- Source letters: `docs/sync-e4.md` (Sources) uses S for `sync.md`, E2,
  E3, K for known-issues, C for `../kalem-sync/docs/CONTRACT.md`, D for
  its `DECISIONS.md`, P for its `PLAN.md`, M for `mobile.md`, A for
  `ARCHITECTURE.md`, V for the approved notice voice, F for the Fable
  review, R for the Fable re-check, and gate for `check-m1.sh`.
  `docs/sync-e2.md` has its own list (S, P, C, D, A is ARCHITECTURE
  §14, gate), so "C §4.5" there means the contract.
