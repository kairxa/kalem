# Kalem Sync E4: the desktop

Status: design, revised 2026-11-12 after Fable's review (REVISE:
7 blockers, 9 high, 11 medium, 6 low) and Fable's re-check (READY:
eight must-fix items F1–F8, eight mediums, seven lows; every finding
taken, none refused) and the user's approvals and kalem-sync's
answers of the same day (§8: every user question decided, U-new-6
included: `before_sync`, user 2026-11-12; K-E4-2 and K-E4-3 agreed for
v0.10). No code was written for this design.
Update 2026-11-13: contract v0.10 landed (kalem-sync eb7d56d) and kalem
pins it, with T12, in the commit that precedes this doc. The codec has
`POST /auth/recovery` and `/meta` `checkoutUrl`, so the "until v0.10"
paths below are gone at E4's start: 3a draws Make a new kit and reads
`checkoutUrl` (staging still serves `checkout: false` until H8c).
Update 2026-11-22. Contract v0.11 lets a device retry a pending vault
read or write once early when its OS reports that connectivity returned.
The current backoff must come from a missing response. Each class counts
at most one early request per minute. Server waits, pace limits, and
sticky stops still apply. The existing vault-list poll keeps its own
schedule and limits.

Contract v0.12 assigns network-error escalation to the request's class.
A read or write without a response gives the other vault class the same
nominal pause, with jitter. A failed account request gives both vault
classes the 2 s minimum, with jitter. A shared pause contributes at most
the first step of the receiving class's doubling schedule. Longer waits,
including server waits, stay in force.

Appendix C holds the naming rule and the Indonesian strings.
E2 (the engine) and E3 (the hosted client) are done on kalem `main`
(0fdbfcc). Kalem code citations name files and line numbers as of
0fdbfcc; rows 9 and T5 landed since as c47eb1b (noted where
mentioned). E4 is the desktop app's Sync: the worker thread, the
account thread, the store, Settings › Sync, the status pill, notices,
conflict copies, the sync-root warning, the books flows, and the
keychain behind one seam, so mobile P8 plugs in Android's. No own
storage (E5), no synced History (E6), no beta (E7). Background
catch-up of books that aren't open waits for its own commit after the
scan cache (U-new-2); commit 2b drives the open book only.

**Sources:**
- S = `sync.md` (§5's E4 row is the done-when).
- E2 = `sync-e2.md` (§§1–5 the seams and state, §6 the planner's
  rules, §7 the scheduler, §10 the open questions, carried in §8).
- E3 = `sync-e3.md` (§8 the E4 handoff: thread, store, schedule,
  screens, the lock, the governor owner, the cancel wiring, the state
  fields, the load-side `AccountKey` bridge, TLS roots, socket
  keepalive).
- K = `sync-e2-known-issues.md` (the ship bar; the rows owed
  before E4; T1's notice with an action). Rows 9 and T5 landed as
  c47eb1b; commit 1b keeps T12, P3, and L2 only.
- C = `../kalem-sync/docs/CONTRACT.md`, draft v0.9 (2026-11-12).
- D = `../kalem-sync/docs/DECISIONS.md`.
- P = `../kalem-sync/docs/PLAN.md` (§8 the checkout URL shape only;
  the rest unread for this design).
- M = `mobile.md` (P8 plugs in Android's keychain; the phone
  reuses Settings › Sync).
- A = `ARCHITECTURE.md` (§14 overrides; §6 the IPC rules).
- V = the approved Sync notice voice (EN + ID, user-approved
  2026-11-09): the base of every string below. The copy rules are
  `copy-voice` (never "quiet" or "calm"; "serene" or "private";
  Indonesian santai-rapi) and `serial-comma` (Oxford comma in
  English).
- F = the Fable review (REVISE: 7 blockers, 9 high, 11 medium,
  6 low; kept outside the repo with the E4 review notes).
- R = the Fable re-check (READY: F1–F8 with eight mediums and
  seven lows; kept the same way).
- gate = `../scripts/check-m1.sh`.

Where they differ, D wins over P, and C wins over S (S §6). This
design reconciles the rows that drifted: E3 §8's "rows owed before
E4" names T6 but not T12, P3, or L2, while K's ship bar names the
owed rows (9, T5, T12) plus P3 and L2 (§6 names the winner; 9 and T5
landed as c47eb1b); E3
§8's handoff lists "Thin old versions" on E4's Settings page while E6
owns Thin (§2 names the winner); the checkout URL shape lives in P §8,
not in C (§2 pins it with no contract-level guard); E3's cancel wiring
("quit, sign-out, and the 401 stop end the in-flight request", `http.rs`
D1.2 comment) is overridden for 401 (D1.5: the trigger is vacuous on
one thread and the sticky flag would block the sign-in that clears
the stop); and the vault binding lives in app data, never in
`kalem.yaml` (H3, U-new-1: S §2 keeps sync state out of the project).

**Summary**
1. **What this is.** E4 owns one sync worker thread per profile, one
   account thread per profile, the `store.rs` state files, the
   cross-process lock file, the account governor's owner, the cancel
   life, the Tauri IPC surface in three lanes, and every screen a
   writer sees: Settings › Sync, the title-bar status pill, the books
   flows, notices, conflict copies with the compare view, the
   sync-root warning, and first sync's choices. The engine and the
   hosted codec are E2's and E3's, plus the riders in commit 1b, the
   status surface in commit 1c, the load-side `AccountKey` bridge, and
   the shared project handle in commit 2a (the driver no longer owns
   the project).
2. **The thread never blocks the UI, and autosave waits at most 100
   ms on anything it can measure.** The worker owns its drivers as
   plain values and never takes the app lock; the full lock order is
   app, then history, then project, then the hooks' leaf mutex.
   Commands are `async fn` in three lanes: fire-and-forget events,
   snapshot reads that never round-trip, and account calls on their
   own thread with its own door, so a 17-minute part upload queues
   nothing behind it. Autosave's waits are pinned by three timing
   tests with a 100 ms budget, after L1's read-outside-the-lock fix,
   per-op locking in apply, and the scan cache land in commit 2a.
3. **The writer's Sync** is one Settings page (account, kit, devices,
   books, sizes, notices), one status pill with an Offline state, and
   a small set of sheets: sign up (notices first, the challenge in
   the system browser, the gated recovery kit on paper), sign in
   (with the replace-device ask), recovery, password change, devices,
   plans and redeem with the portal and checkout handoff, the books
   flows (turn on, list, download to this device, stop, delete from
   Sync), sign out, and delete account. Every sticky stop gets one
   screen that says what clears it (§2, D2.8). Every string starts
   from the approved voice, verbatim where it exists.
4. **The staging variant** is a test-only build flag, never in a
   release: `../scripts/build-staging.sh` bakes the staging base URL and
   a staging app identifier (separate keychain service, STAGING pill)
   behind `cfg(kalem_staging)`, under which no production door can be
   constructed; the WAF header comes from a file at run time; the gate
   proves shipped binaries hold no staging string, including inside
   setups, and an order test proves a plain build after a staging
   build is clean.
5. **Help and the guide** gain one topic and five entries in both
   languages, plus two "Show me" places, behind the same capability
   gate as the screens (changed Help entries as overrides, the guide
   scene and both edits behind `cfg(feature = "sync")`,
   `GUIDE_VERSION` 4 only under the feature), with a gate check that
   a default build's guide and Help hold no Sync text.
6. **The proof** is the two-profile test (in-process on Linux with
   injected secrets, a Windows-disk run for the store and L4, and a
   two-profile staging smoke by hand), e2e for the screens over
   mock IPC with fixtures serialized by the Rust test, the canary end
   to end (status line, toasts, report payload, keychain names,
   checkout and challenge URLs, traffic), axe on every new sheet, and
   the no-regressions: the default build with the capability off, the
   no-AI edition, and the plain baselines.
7. **Fourteen commits on `main`** (0, P, 1a, 1b, 1c, 2a, 2b, 2c, 3a,
   3b, 4, 5, 6, 7), each one Muse job and one commit-gate run, plus
   a later commit for background vaults after the scan cache. The
   plumbing lands once (commit P), the known-issues riders land
   before any writer sees Sync (commit 1b), the engine status surface
   lands before the screens (commit 1c), the shared project handle
   with the L1 stall fix lands before the thread (commit 2a), and
   the account thread with its commands lands as its own commit
   (2c) after the worker. Only P and 5 pay the Windows build and
   the full no-AI gate; the web commits (P, 2b, 2c, 3a, 3b, 4, 5,
   6) pay e2e and burn-in.
8. **Questions** are in §8: eight carried user questions and six new
   ones (each with a recommendation, its blocking commit, and its
   decision mark — all decided 2026-11-12), three kalem-sync questions (K-E4-2 and K-E4-3 answered and
   approved for v0.10, K-E4-1 met under the standing staging go),
   and the builder decisions taken in this doc (the
   capability gate, the read-first `Live` step, and the re-check's
   three: withheld, the download that opens, the 100 ms budget). The
   device-removal
   wording (U-E3-1, moved to E4) is U-E4-1. A new trial starting empty
   is decided by DECISIONS, with the re-bind sheet designed (U-E4-4).

## 0. Gate facts and decision index

**Gate facts** (read at 0fdbfcc for this design; the builder re-checks
on its tree):
- **Build paths.** `BUILD_PATHS` (`gate:126`) holds
  both `Cargo.toml` files, the engine's `Cargo.toml`, the cargo
  configs, `src-tauri/build.rs`, the Tauri configs, `src-tauri/src/`
  `lib.rs`, `commands/ai`, `core/ai`, `mcp`, `bin`, the AI web seam,
  the AI IPC types, the build and no-AI scripts, `vite.config`,
  `package.json`, and `bun.lock`. New files under
  `src-tauri/src/sync/` touch no build path; neither does the
  `SYNC_COMMANDS` list in the `commands!` macro (`commands/mod.rs`,
  raised in 2b and extended in 2c) nor command registration (E2's
  commit 7 already added `mod sync`, and E3 landed with no `lib.rs`
  change). The worker starts lazily from `app_capabilities` and its
  join rides the exit hook's `close_project`, so no commit edits
  `lib.rs` (D1.1). The E4 build-path edits are: three dependency
  lines in `src-tauri/Cargo.toml` with their uses (commit P: the
  shared verifier and TCP keepalive land with their crates, so
  `cargo-machete` never sees an unused line), `src-tauri/build.rs`
  (commit 5, the staging cfg), one new Tauri config overlay
  (commit 5), and the gate script itself (commit P, the timing line
  and the sync-test filter; commit 5, the staging scan). The gate
  script is in every step's inputs (`gate:367`), so
  P's edit reruns the whole gate once — P already pays everything,
  which is why the edit goes there.
- **`cargo test (sync)`** reruns on engine, driver, and generated-type
  changes; the sibling hash stays in its key (E3 commit G). E4's Rust
  commits (P, 1a, 1b, 1c, 2a, 2b, 2c) pay it (~2 min); the web
  commits reuse it unless they touch `src-tauri` (commit 6's
  `GUIDE_VERSION` bump does). Its filter names
  `core::project::syncapply`, three test modules, and `sync::`
  (`gate:2304`); commit P adds `core::guide` and
  `commands::project`, so the gated guide-rebuild test and the
  seeded-open tests run.
- **The `timing tests` step** runs `cargo test --tests -- --ignored`
  (plain and `ai`) and the engine crate, never with `--features
  sync` (`gate:2233-2239`) — so commit P adds one
  line, `cargo test -p kalem --features sync --lib -- --ignored
  --test-threads=1 core::project::syncapply sync:: --skip staging::`
  (the staging smoke is `#[ignore]`d too and stays a hand run).
  That line is what runs commit 2a's three timing tests and D1.5's
  cancel-bound test.
- **e2e and burn-in** (~19.5 min + the burn-in at 5 workers) rerun when
  web files change: commits P (the seam and the empty page), 2b (the
  ts-rs regen lands in `src/`), 2c (the wrappers and the mock table),
  3a, 3b, 4, 5 (the STAGING pill is a title-bar edit), and 6. One
  `chromium` project, mock-mode production builds, motion off, no
  video, the trace's action timeline only; no third e2e build and no
  gate project-list edit (T-new-1; P's gate-script edits are the
  timing line and the sync-test filter only).
- **The sans-IO, no-sync, no-AI, and no-openssl gates** stay green by
  construction: the engine crate gains no dependency (1c is types
  only), E4 adds no shipped `sync` edge, no AI word, and no TLS
  crate outside rustls (D1.10's verifier is rustls's). Commit 5
  extends the marker scan with the staging string (D3.3).
- **Windows clippy** already compiles `sync` and `sync,ai` (E3 commit
  G); E4's keychain, thread, and file code is covered on every
  commit. Timing tests stay `#[ignore]`d and alone (A §14 #24).
- **`sync wasm32`** is unaffected: E4's engine changes are the
  `AccountKey` constructor (commit 1a, pure Rust, no new dependency)
  and the status types (commit 1c, types only, no new dependency).

**Decisions** (each with its reason; OPEN items name who decides):
D1.1–D1.14 place the threads, the shared handle and lock order, the
store, the governor and device-file owner, the cancel life, the
bridge, the IPC lanes, the hints, the binding, the TLS and keepalive
follow-ups, the capability gate, the open-first drive, the
cross-process lock, and the download that opens (§1), D2.1–D2.9 the
screens (§2), D3.1–D3.5 the
staging variant (§3), D4.1–D4.4 Help and the guide (§4), and D5.1–D5.6
testing (§5). §6 is the commits, §7 what E4 leaves out, §8 the open
questions and risks, appendix A the IPC surface, and appendix B the
notice inventory with the EN and ID line of every kind.

## 1. The app-side architecture

The engine plans and the hosted codec speaks; E4 owns everything that
runs them on desktop: the threads, the shared project handle, the
store, the lock file, the governor's owner, the cancel life, and the
IPC boundary. The split driver entry (E3 D1.3) is what makes this
possible: remote IO runs outside the project lock, so a 64 MiB PUT
never holds autosave.

- **D1.1. One worker thread per profile, owning its vault drivers as
  plain values, one `Live` per account, one `Http` per thread per
  account, and one account thread.** The worker (named `kalem-sync`)
  loops: pick the open vault's driver when it has work due (D1.12),
  call `next()` at a fresh clock reading, run a handed-out op
  through that account's worker `Http` with no project lock held,
  call `finish()` at a fresh reading, and step that account's `Live`
  between remote ops. One door per thread per account: the worker's
  door is shared by all its vault remotes and its `Live`, because
  tickets are account-level (E3 §8) and the governor is per account
  (E3 D1.6), while the account thread's door is its own
  (`Http::new`, its own flag), sharing only the `SharedGovernor`,
  which `Http::call` takes as an argument anyway
  (`http.rs:1139-1141`) — `Http::for_vault()` clones the `Arc` that
  holds the flag (`http.rs:373-378`), so a clone would die with the
  worker's cancel (D1.5). The worker owns its drivers as plain
  values: nothing else touches them, so there is no per-driver mutex
  and no deadlock class around it (B1). No new runtime: reqwest's
  blocking client and tungstenite's blocking client, as E3 built
  them. The worker starts lazily from `app_capabilities` (D1.11: the
  first call of every start, and commands get the `AppHandle`), all
  under `cfg(feature = "sync")`, and its join rides
  `AppState::close_project`, which the exit hook already calls
  (`lib.rs:139-141`, `commands/mod.rs:229`); no `lib.rs` edit at all
  (§0). Past the join bound the process exits and E2's persist
  points make that a crash, which is safe (D1.5). The worker also
  owns E3 §8's schedules: the hourly rechecks (`GET /meta` on 426,
  `GET /account` on 402/held, only then), the notices rev/24 h fetch
  with its held ETag, and the day-counter writes. `Live` steps
  read-first (T-new-2, decided): the step reads waiting messages off
  an open socket before it runs the timers, so one op longer than
  the 150 s pong grace never declares a live socket dead (H8); the
  loopback test holds a 200 s op with no reconnect. The account
  thread is B3's second lane: it runs the account flows on its own
  door (`Account` class, E3 D1.6), so a 17-minute part never queues
  a sign-out behind it (D1.7).
- **D1.2. The app keeps its project; the driver borrows it through a
  shared handle. The full lock order is app, then history, then
  project, then the hooks' leaf mutex, and the worker never takes
  the app lock.** At 0fdbfcc the driver opens the project itself
  (`Driver::build` calls `Project::open_env_seeded`, `sync/mod.rs`),
  while the app holds its own `Project` in `AppState.project`
  (`commands/mod.rs:217-218`); neither "two projects on one folder"
  (two DocStores, two reconciles, Kalem's write hook subscribed on
  the wrong `Disk`, remote applies landing in a project with no
  sink) nor "every command takes a driver mutex" (autosave waits for
  `next()`) is shippable. So commit 2a moves first: `FolderLocal`
  holds the app's `Arc<Shared>` alone — `Shared` already holds the
  inner lock (`core/project/history.rs`), and `sync_apply` is
  already a `Shared` method (`syncapply/apply.rs:44`) — and
  `Driver::open_split` takes the handle, not a root. The scan's
  events go through `Shared::emit`, not `Project.sink`, which the
  driver won't have.
  The seeded open (the opaque seed, row 9's ident-to-path seed,
  landed as c47eb1b) moves into `project_open` under `cfg(feature =
  "sync")`. Tier 2 and the E3 split tests adapt; this is not "the
  engine and driver unchanged". The lock `doc_write` takes first is
  the app lock, and the draft names it now: app → history → project →
  hooks leaf. The worker takes the project handle's mutex (the
  "project" step) but never the app lock; apply takes it per op
  (commit 2a), never for the batch. Lifecycle: close or switch
  while an op is in flight sets a per-driver `closing` flag (the
  worker checks it between ops — M10); `project_close` waits out the
  in-flight op under a 5 s bound, then persists and drops — an
  undelivered upload resumes next launch and no version is ever lost
  by stopping (E2 §6 R-persist) — and nothing is applied to a folder
  after its close returns. Past the bound, close cancels the
  worker's door (a new generation), the worker persists and drops,
  and an open of any root queues behind that drop. A background
  vault becoming the open
  project moves the same handle; there are never two `Project`s on
  one root.
- **D1.3. `store.rs` builds E2 §3's paths, atomically, with no
  secrets in them.** `<app local data>/[profiles/<p>/]sync/<account>/`
  holds `<rpid>.json` per vault and `device.json` beside it (as
  `repos_root`, `commands/project.rs:226`); own storage uses
  `<account>` = `own-<b32(blake3(endpoint ‖ prefix))[..16]>` (E2 §3,
  E5's shape, reserved now). The pins file is one per profile,
  `sync/pins.json`, mapping keyed entries by unkeyed BLAKE3 of
  `utf8(fold(login))`, first 16 bytes, hex — never the login in the
  clear (E3 D3.2). The hash hides a number login from a glance, not
  from an attacker with the file (about 2^53 guesses — L6); lookup
  re-folds the typed login, so no reversal path is needed. The
  notices file is one per account, `sync/<account>/notices.json`:
  the held ETag, the last seen `rev`, and the dismissed notice ids
  (dismissals stay on the device, C §3.7). The current-account pointer
  is one per profile, `sync/account.json` (`{"v":1,"account":"<id>"}`,
  commit 2c-3 amendment S6b: the account thread writes it before it
  replies and deletes it before sign-out — it was missing from this
  list). The day counter
  `{utc_day, reserved}` lives in `device.json` (E3 D1.6); the hosted
  device ID lives there too (E3 D3.6). The bindings file is one per
  account, `sync/<account>/bindings.json` (D1.9). Every write is
  tmp-file plus rename through `write_atomic` (`core/fs.rs`): a torn
  state file must be impossible, since an unreadable one means
  redoing first sync (E2 §3). Unknown fields are ignored within
  format 1 (E2 §3), so E5/E6 extend without migration. The two files
  of a vault stay together: both lost means a new device ID (E2 §3).
- **D1.4. E4 owns one governor and one device-file owner per
  (profile, account) on the worker thread.** An `AccountCtx` holds
  the `SharedGovernor`, the worker's `Http`, and the `Live`;
  drivers borrow the governor at `open_split`, and the account
  thread holds its own door on the same governor (D1.1, D1.5). It
  is created at sign-in (or at launch when a token is kept), and
  dropped at sign-out after the token call (or locally under a 401
  stop, E3 §8). Commit 2c-3 amendment (Q6): against "at launch when
  a token is kept", only the pointer is read at launch — the context
  stays lazy until a book or a job builds it, the account view
  arrives with the first `sync_account` or the live hello, and no
  request goes out at launch for a writer with no synced book open.
  The store raises
  `reserved` in blocks of 200 before use and calls `resume_day` at
  launch (E3 §8); stops stay memory-only, so a launch rebuilds `Live`
  and tries the kept token once (C §6). The governor's lock is never
  held across a send, in `finish` or in `Http::call` (E3 D1.3).
  `device.json` has three writers — every vault's persist (the
  floor), the governor's day counter, and sign-in (the device ID) —
  so the `AccountCtx` is its one in-memory owner (M6): every write goes
  through it, counters merge by max, and a persist closure can never
  write a stale copy that lowers `reserved` (the billing-safety
  counter). The test runs two drivers plus a counter block against
  one owner.
- **D1.5. Cancel is one flag per door, with the life of one
  `AccountCtx` generation.** `CancelFlag` has `cancel()` and no reset
  (`http.rs:103-121`), and a set flag fails every later send before
  it goes — so after any cancel the worker builds a fresh `Http` and
  `Live` before the next call. Quit sets both doors' flags and
  joins the worker with a 12 s bound (a stalled handshake waits out
  one 10 s slice at most, E3 §8); sign-out sets the worker door's
  flag, sends the token call on the account door at once, and tells
  the worker to drop that account's drivers and context, so the
  device token is actually revoked — the worker builds its next door
  at the next sign-in. An account call's timeout is its door's own
  stall limits; there is no second cancel. There is no 401 trigger:
  on one worker thread the request that returned 401 has already
  ended, so there is nothing in flight to cancel, and a set flag
  would cancel the sign-in that is the only thing clearing the stop
  (this overrides E3's D1.2 wiring, whose 401 arm is vacuous here —
  B4). The updater's restart with the worker mid-request is a named
  check on `e2e/real/update-smoke` (M10).
  Tests: sign-in succeeds after a 401 stop in one process; sign-out
  during a stalled PUT returns within the bound and the stub sees
  the token call. A cut-off GET resumes from the kept partial bytes
  (E3 D4.6), never restarted. The bound is a wall-clock test with
  the loopback stub, `#[ignore]`d into the timing step.
- **D1.6. The load-side `AccountKey` bridge is an engine constructor
  from bytes.** The store reloads account keys as base64url
  (`decode_account_key`, E3 §8); the engine gains
  `AccountKey::from_bytes([u8; 32])`, taking the array by value and
  wrapping it in the secret type at once. The app decodes, passes,
  and drops; the transient stack copy between decode and wrap is
  accepted and documented, the same shape AI keys already have
  (`core/ai/secrets.rs`). The alternative — a constructor from
  base64url text — would only move the transient copy into the
  engine's decoder. This settles E3 §8's first handoff item, and lands
  in commit 1a, before any screen needs a key.
- **D1.7. The IPC boundary is three lanes, all `async fn` like every
  other command.** A Tauri command that is not `async` runs on the
  main thread, and the worker sits inside `Http::send` for up to 17
  minutes on one 16 MiB part (`http.rs`: 60 s plus 60 s per sent
  MiB) — so "plain sync fns with a 30 s timeout, all answered from
  the worker" would freeze the window on every scene switch and
  answer `busy` to "Keep both" during any long upload. Instead:
  1. Events (hint, focus, Retry, answer, enable/disable): a channel
     send that returns at once, no reply awaited.
  2. Status: a read of a snapshot the worker publishes (an
     `Arc<Mutex<Snapshot>>`), never a round trip, plus the pushed
     `SYNC_STATUS` event debounced at 500 ms after a change. One
     snapshot — per-vault stage and pause, `Status` notices and
     `key_notices`, the stop, the notice code, the 410 flag, the
     account view, and the pending asks — not one event per concern,
     so the page can never show a status from before its ask.
     `CoreEvent::Conflicts` stays the conflict-copy path (E2 §5; the
     existing `SYNC_CONFLICT` event carries the whole list).
  3. Account flows (sign-up, sign-in, recovery, devices, redeem,
     billing, delete): the account thread (D1.1) with its own door
     (`Http::new`, its own flag, the shared governor), awaited
     through a oneshot, each call bounded by its door's own stall
     limits.
  ts-rs generates `sync-types.ts` with the `sync` feature; the
  wrappers live in `ipc/sync.ts`, mirroring `ipc/index.ts`, and land
  in commit 2c with the account commands they call. No
  derived secret crosses in either direction: inbound, the password
  and the recovery key, once each; outbound, the recovery key for the
  kit only. No auth key, wrap, ticket, token, or account key appears
  in any `sync-types.ts` type (appendix A is written to this rule:
  Rust holds the recovery ticket between begin and finish, and the
  challenge poll takes no id since there is only ever one). At the
  device limit the password still crosses once: the lane holds the
  derived key with the fresh list, and `sync_signin_replace(id)`
  completes it with the id alone (commit 2c-3 amendment S1 — appendix
  A's `replaceDevice` parameter is gone). The URL
  opener is four commands that take no URL (`sync_challenge_open`,
  `sync_portal_open`, `sync_checkout_open`, `sync_notice_open(id)`):
  Rust holds the server's reply, checks it against its own compiled
  host, and opens it as given — except the portal, whose billing
  provider's host is not ours to pin: it gets the same strict parse
  (no userinfo, ASCII-only, the size cap) with no host pin (commit
  2c-3 amendment S8b, against "its own compiled host" for all four).
  The dev IPC log redacts `sync_*`
  arguments (`ipc/index.ts` logs `args`), landing with the wrappers
  in commit 2c, with its vitest.
- **D1.8. Hints, focus, Retry, version changes, and E3 §8's per-action
  fan-out are wired once, each to its engine event.** Scene switch,
  window hidden, and close send `Hint::SceneSwitch(p)` / `Hidden` /
  `Close` (E2 §7: due now); open sends `Hint::Open`; window focus
  sends `note_focus` to the `Live` (a 4002 wait ends, E3 D5.5) and
  quickens nothing else (the 15-minute poll already runs on focus, E3
  D5.6). Retry fans to `gov.retry` plus `Engine::apply_retry`, never
  clears a stop, and never touches `Live` (E3 §8); it sends at most
  one request per class per tap and counts one tap a minute (C §6).
  At launch under a new `app_version`, the worker feeds
  `Event::AppUpdated` (parks lift, `NoResend` pauses lift,
  `NeedsUpdate` objects re-read once, E2 §7) and
  `Event::ObjectMaxChanged` from the fresh Account (E3 D4.10). The
  socket's actions fan out as E3 §8 names them: `RemoteMoved` feeds
  that vault's `engine.event(RemoteMoved)` (unknown vaults dropped);
  `Account` feeds every driver's `engine.event(Account)` with no
  second `note_account` (the socket's fan-out already ran);
  `NoticesRev` feeds the rev/24 h notices schedule; `Up`/`Down` (or
  `is_up()`) pick the 15 min / 1 min vault polls; `Stopped` shows
  the stop's screen; `Off` needs nothing (the polls continue). After
  every `/changes` lands, `set_vault_cursor` (and `remove_vault` on
  vault delete); `HostedRemote::set_now` runs before every `exec`.
- **D1.9. A project binds its vault in app data, never in
  `kalem.yaml`.** `sync/<account>/bindings.json` maps each root to
  its `rpid`, per device; the sealed `k/project` id stays the truth,
  and E3's discovery (`GET /vaults`, then `k/project` of each, E3
  D1.7) is the join path. Three reasons: S §2 keeps sync state out
  of the project ("never in the project"); C §2 treats the account
  ID as identifying, and it would travel with every copy of the
  manuscript — Dropbox, a zip to an editor, a backup; and a binding
  in a synced file turns "off on this device" into "off for the
  book", forces Delete account to edit every bound folder, and makes
  first sync beside a copy always find `kalem.yaml` differing. The
  copied-folder rule: a second root carrying a bound vault id asks
  before it binds (the join sheet, D2.7's `DifferentBook` arm). As
  built (2b-4, amendment M7): `sync_enable` runs discovery for the
  book's project id first, so a copy finds its vault and raises the
  join question (`join_existing`) instead of minting a second vault
  with the same id.
  `sync_enable(root)` mints a new vault first (Rust mints the `rpid`
  at bind, E3 D4.4), then writes the binding; joining an existing
  vault is the `DifferentBook` answer or the download that opens
  (D1.14). A failure shows in the snapshot, never silently. The web
  view never holds an `rpid`. Background vaults read the same file
  (their roots have to come from somewhere per device: the state
  file holds no path). The binding check fills
  `Binding.remote_project_id` from the sealed
  `k/project`: a sealed id that differs from the bound one is the
  `DifferentBook` pause and the join UX (D2.7), never a silent adopt
  (S §2). One synced project per vault; one vault per synced
  project. Decided app data (U-new-1, user, 2026-11-12); it blocks
  commit 2b.
- **D1.10. The two one-line follow-ups land in commit P with their
  crates, with E4 as owner.** Same-verifier TLS: `live.rs` moves
  from tungstenite's bundled roots to `rustls-platform-verifier`
  (L1) — already in the lock as reqwest 0.13's verifier
  (`Cargo.lock`), which is what E3's T-E3-4 expects on Android,
  where native-certs has no support — so the socket trusts what HTTP
  trusts with one verifier for both channels (E3 D2.2's split ends;
  behind a TLS-inspecting proxy both channels now behave the same).
  The builder confirms with `cargo tree -i`. TCP keepalive:
  `socket2` sets keepalive on the `Live` stream (the 150 s pong
  grace stays the backstop, E3 §8). Neither changes behaviour the
  sim pins. Each crate lands with its use, so `cargo-machete`
  (whose ignore list is empty on purpose) never sees an unused line;
  tungstenite's feature line stays as it is
  (`rustls-tls-webpki-roots` is how rustls is switched on; the
  connector is passed in, `live.rs:1246`), so commit 1a touches no
  build path. The three Cargo lines (the verifier, `socket2`, and
  `windows-sys/Win32_UI_Shell` under `sync` for the browser opener,
  which today exists only under `ai`) land in commit P, so P pays
  the Windows build and the full no-AI gate once (~15 min). What
  the loopback test proves for P is that both channels build their
  TLS config from one function (a loopback cannot prove the trust
  roots themselves) and that keepalive is set; the 200 s op with no
  reconnect is commit 1a's read-first proof.
- **D1.11. Sync UI ships behind a backend capability, through a seam
  the title bar may not import.** A small always-registered command,
  `app_capabilities` → `{ sync: boolean }`, compiled from
  `cfg!(feature = "sync")`, called once at start before the gear
  renders (T-new-1, decided: a capability gate, not a third web
  flavour — H6, no `vite.config` edit, no third e2e build, no
  gate-list edit, and the `flags.ts` route is out since flags never
  apply in production builds). It cannot ride `project_startup`:
  that call answers null with nothing to reopen, and the page skips
  it when "Reopen the last project" is off, so a fresh install
  would never learn the bit. It lives in the base `COMMANDS` list,
  in `contract.md`, and in the mock (off unless a spec seeds it on).
  The Settings page, the status pill slot, and every sheet live in a
  `sync` chunk loaded lazily only when the capability is on;
  `SettingsPage` gains `'sync'`, and the label arrives through a
  `syncHooks` seam in `main.ts`, mirroring `aiHooks` (A §14 #41: the
  title bar may not import the seam). Help's `entries-sync.json` is
  merged at run time when the capability is on (changed entries as
  overrides, D4.1), so the no-sync edition promises no feature it
  lacks. The empty page, the seam, and `entries-sync.json` are each
  imported from the start, or knip fails the same step
  `cargo-machete` would. With the capability off, Settings shows a
  quiet static Sync coming-soon notice (Issue #50), the chunk never
  loads, and Help holds no sync entry — all three asserted in e2e
  (D5.5). The sync chunk counts against
  `STARTUP_JUMP` like any change (A §14 #29); in mock builds the
  capability comes from the mock's `sync` table, off unless the spec
  seeds it on (D5.2).
- **D1.12. The open book drives eagerly; background vaults are their
  own commit after the scan cache.** While Kalem runs, commit 2b
  drives the open book only: a driver opens at `project_open` when
  the bindings file binds a vault for the open root and the account
  is signed in (the shared handle from D1.2, the opaque seed plus
  row 9's ident-to-path seed, landed as c47eb1b); it closes at
  `project_close` after a
  `Close` hint and the 5 s drain with the `closing` flag (D1.2).
  Opening a project whose vault is mid-pause re-raises its ask from
  the persisted pause (E2 §6 R11). First sync runs only while this
  device holds no state file for the vault (2b-4): a reopen after any
  persist resumes as a normal round, except while a first-sync
  question it saved still stands (so an answer given after a restart
  is honoured), and a vault `sync_enable` just made starts with an empty
  state file, since it holds no copy to join beside (its first upload
  still gets the first sync's day allowance). A crash mid-download with
  no question standing resumes as a normal sync (decided, 2b-4). Background catch-up of the other
  synced books (D, Clients, 2026-10-31) is the later commit: each is
  an open `Project` with a full hash scan every 10 minutes on the
  one worker, which is too heavy to land with the thread (ten books
  with research folders is gigabytes hashed per interval), so it
  waits for the scan cache from commit 2a and stays switched off
  until then (U-new-2). The later commit carries B1's constraints:
  background `Project`s get the device/history wiring the open path
  does (`set_device` and the history hookup in `project_open`), or
  every remote delete lands in `.kalem/kept/` and no apply is
  checkpointed; a background vault becoming the open project moves
  the same handle, never a second `Project` on one root.
- **D1.13. One OS file lock per profile serializes two instances.**
  Single-instance is registered only when no `KALEM_PROFILE` is set
  (`lib.rs:36-38`), so two instances on one profile would run two
  workers on one device token, one device file, and one lease (the
  4002 tug-of-war PLAN names). The worker instead holds an OS file
  lock at `[profiles/<p>/]sync/lock` for the process (H4); the second
  instance shows one line ("Sync is already running in another
  window. Close it to sync here." — new string, U-E4-8 batch) and
  leaves Sync off, with the pill's Sync-off state (D2.3). One test
  starts two hosts on one data dir.
- **D1.14. "Choose a folder…" downloads into a folder, binds it,
  and opens it.** `sync_fetch_book(rpid, folder)` is a worker event,
  not an account call. Rust refuses a folder that is not new or
  empty, reads the sealed `k/project` for the title, fetches the
  vault's `kalem.yaml` object, writes it, binds the root (D1.9),
  opens it as the app's project, and the worker drives it. As built
  (2b-4, amendment M8): the snapshot's `fetch` reads `ready` and the
  page opens the folder with `project_open`, which binds the open as
  any bound root's; the writer sees the same outcome. Until the book's
  first round settles (the engine's `last_settled`), a book bound with no
  state file on this device writes no missing `_folder.yaml` in any
  folder (the bound open sets the hold; the worker lifts it): the vault
  may own that folder's identity, and a file written here would make
  first sync ask over a file the writer never saw (Fable's first-sync
  ruling, question 2). A scene made meanwhile is unlisted until the next
  binder change after the vault's folder file lands (T4). The binding
  records its first settled round, so a restart before it holds again;
  an off binding holds nothing, and the worker ends the hold whenever it
  stops driving the book. A download or a
  join into a vault another folder on this device still holds is refused
  (`elsewhere`); a stale binding or state file for it is moved aside
  first, so the new root runs a true first sync (2b-4 review). With
  only the vault's own `kalem.yaml` on disk nothing differs, so
  first sync asks nothing. The pill shows "Syncing \<n> scenes…"
  and the book is usable as files land. Commit 2b's two-profile
  test proves it: B has no folder and converges with A — if the
  engine asks or adopts on that path, the builder stops and reports
  before commit 3b draws the screen.

## 2. The screens and surfaces

Wireframe-level, in words; Claude does the visual design. Every string
below starts from the approved voice (V), verbatim where it exists;
new strings carry a † and go to the user in one batch before commit
3a (U-E4-8). The page follows the sheet-button rule (A §14 #47: Cancel
as text, then the action as an akari hairline pill, shu when something
is lost) and the room header (A §14 #47).

- **D2.1. Settings › Sync is one page with three states.** Signed
  out: what Sync is in two lines ("Your books on every device,
  encrypted so only you can read them"), the choice of hosted ("Kalem
  Sync", the paid service) with Sign up and Sign in (the line that own
  storage comes later was removed 2026-11-20: E5 is deferred). Signing: the flow's steps (D2.2) inside the page, Back
  kept. Signed in: the account block (login kind — username or number,
  never the login text, C §3.3 — state, paid/trial-until and
  delete-on dates from `/account` only, S §6), the recovery-kit block
  ("kit saved on <day>" plus the plain line "If you lose this kit, it
  can't be remade."† / "Kalau kit ini hilang, nggak bisa dibuat
  lagi."† until v0.10; the Make a new kit button lands with K-E4-2's
  pickup — 3a if v0.10 lands first, else the next open commit — H7),
  devices, the Books section (D2.9), storage sizes ("Book 120
  MB · History 340 MB": Book from the vault entries' plaintext
  sizes, History from the local store and labelled "on this device"
  until E6 syncs it — the named sources B6 asks for), the Notices
  list (D2.4), and Sign out and Delete account. "Thin old versions"
  is E6's action and E6's row: E4 ships the sizes only. (E3 §8's
  handoff lists Thin on E4's page; E3 §8 also gives E6 "Thin" and
  `lock/gc`. The action without its lock would be a dead button, so
  the row waits for the action. This design records E6's row as the
  winner.)
- **D2.2. The account flows run inside the page, with the browser and
  paper at the edges.** Sign-up shows the current service notices
  first (S §6: legal), then login kind (username or generated
  number), then the password (zxcvbn 4 with the login, its fold, and
  "kalem" as inputs, per the 2026-10-31 ruling; the 5-word
  passphrase from the EFF long list offered by default (S §1, L2); the
  Indonesian word list stays out of E4, D4.4) with the strength
  meter, then the challenge: the app opens the `url` **as given** in
  the system browser through `sync_challenge_open`, which takes no
  URL — Rust holds the server's reply and checks it against its own
  compiled host (E3 D3.1) — and polls until `{passed: true}` with a
  "waiting for the browser" line. Sign-up retries its login on `409
  login_taken` with the same challenge (C §3.4); `403 closing` says
  sign-ups are closed (C §3.5). The kit step is a gate: the flow ends
  only after the writer types back the requested group and presses Enter,
  and R stays in the keychain as `…/recovery-pending` until then, so
  a restart re-offers the kit (no endpoint makes a new kit while
  signed in — C §3.3 — so a closed sheet without this gate would
  leave an account with no way back, H7). Sign-in sends login plus
  password (derivation is Rust's, H5); at the device limit the `409
  device_limit` list becomes "which device should go?", completed by
  `sync_signin_replace(id)` with one id from the held list — never
  labels, since the reply carries no key to open them with (M9)
  (commit 2c-3 amendment S1: appendix A's `replaceDevice` parameter
  moved into its own command, so the password crosses once). Recovery
  is login plus recovery key, then a
  new password, then the new-kit offer (S §1); other devices sign out
  (C §3.4) and the page says so. Commit 2c-3 amendment (M8, owed by
  3a): after an unclear answer to a sign-up or a finish, 3a offers
  "Make a new kit" when the account has no confirmed kit on this
  device, so the writer converges on a shown kit either way. Password change carries the
  sign-out-others confirm. The recovery kit renders as paper: the
  login name plus the 28-character key in 7 groups of 4 (C §8.1),
  with Save, Print, and "write it down" lines (D, Accounts: the only
  way back). Devices list sealed labels, editable (the 1,024-byte
  envelope, E3 D3.7), with the default "{Platform} device" plus
  suffix for new ones (E3 D3.7, U-E3-2 decided); removal carries
  U-E4-1's wording. Redeem takes a code (`code_unknown`, `code_used`,
  `not_applicable` each get their line, C §3.3). Billing shows the
  `/billing` rows read-only (status, until, endedAt); the portal
  opens in the browser through `sync_portal_open` (no URL arg, D1.7);
  Subscribe opens the compiled
  `https://kalem.ink/sync/checkout#account=<id>&codeUntil=<day>`
  through `sync_checkout_open` (P §8: the fragment never reaches a
  server), only against `sync.kalem.ink` and hidden while `/meta`
  says `checkout: false` (C §1); staging hides it (staging says
  `checkout: false`, no sandbox until H8c — H9). Once v0.10 lands
  K-E4-3's `checkoutUrl`, Subscribe opens /meta's URL with
  `#account=…&codeUntil=…` appended, and the app hard-codes no
  checkout URL.
  Sign out shows how many changes haven't synced and that they stay
  on this device, removes the token **and the account key** from the
  keychain, and keeps the state files, so signing in again resumes
  instead of running first sync (M5); removing "this device" from
  the list is sign-out. Delete account asks for the password
  (derivation is Rust's), then wipes local state for the account.
- **D2.3. The status line is a pill in the title bar, beside the save
  state.** `data-testid="sync-state"`, in the crumb after `save-state`
  (`Titlebar.svelte:168`), needing a project with Sync on; without
  one it renders nothing (no layout shift, no baseline move). Its
  states: Syncing with a count while a first sync or bulk runs (V:
  "Syncing 3 scenes…" / "Menyinkronkan 3 adegan…"), "Synced · <ago>"
  (the short line; the page and tooltip take V's sentence: "Synced.
  Your book is the same on every device." / "Tersinkron. Bukumu sama
  di semua perangkat."), Offline (V: "Offline. Your writing is saved
  here and syncs when you're back online." / "Sedang offline.
  Tulisanmu tersimpan di sini dan ikut tersinkron begitu kamu online
  lagi."),
  Paused with its reason (D2.8), "waiting for keys" when a bound book
  opens without its keys (D2.9), the stop's one-liner with its pill,
  and Sync off (D1.13's second instance or D2.9's blocked keychain).
  The OS down edge shows Offline at once (G1). Failed service retries
  can also show Offline. The pill opens Settings › Sync. The "ago"
  ticks on a `later()` timer (A §14 #58: a
  new name, `sync-ago`, held by default in mock builds) over the
  last-settled time from commit 1c. It never names a file, a title,
  or an error detail: counts and kinds only (S §6). Reduced motion:
  no pulse, the text alone.
- **D2.4. Notices arrive in three lanes, each with its own home.**
  Service notices (`notices.json`, C §3.7): `change` is a banner
  until dismissed, `urgent` a banner at every start until
  `effectiveOn` (hidable for the session), `info` listed only; all
  three live in Settings › Sync › Notices with both days; a link
  opens in the browser through `sync_notice_open(id)` (an
  `https://kalem.ink/` URL only, C §3.7). The fetch follows C §3.7's
  who and when (signed in, or signing up; never on the choice screen,
  never on own storage). Account notices (`/account`'s `notice`,
  `read_only`, held, refund dates, C §3.6) render on the account
  block and, when they stop writes, on the status pill (D2.8).
  Engine notices (commit 1c's kinds, appendix B) render as Settings ›
  Sync › "Files needing attention" (one row per key: the file's name
  from the local entry, the reason in the approved voice, its
  release); a held file never blocks the pill's "Synced" for the
  rest (its count shows beside it). Retries, stale versions, and
  rescans are log only (V), shown only if lasting — a minute of
  failed retries turns the pill to Offline. Quota (`quota_storage`,
  `quota_objects`) takes V's storage-full pair and offers the real
  ways out: Subscribe, Redeem, delete, or wait for room (Thin waits
  for E6 and is named as later; the near-cap hold gets its own row,
  appendix B). The 410 pause offers the problem report (E3 D4.12):
  the button opens the existing Report sheet. Amendment 1 (see §9,
  3a-4) moves redacted Sync details to E7 with report filing. T1's
  hand-edited id hold shows its notice with an action (K, T1): the
  settled line (appendix B:
  the writer's own Kalem edit reads as their own, DQ-B34/B39) with
  "Review the file" (opens it at the `id:` line) beside "Retry sync"
  — UI-only, no engine change, since release is a Kalem edit or
  Retry (E2 §7).
- **D2.5. Conflict copies land in History › Conflicts, classed, and
  `_folder.yaml` compares as titles.** The engine writes copies
  through `conflicts::put_copy` with provenance on the sidecar. The
  open-scoped `CONFLICT_ARRIVAL` event carries a sequence, the current
  list, and the new rows. The M3 `SYNC_CONFLICT` event still carries the
  whole list. In 4b, the list gains a `kalem-sync` filter. A clash
  in a scene, a research note, or any file the writer knows takes V's
  conflict pair ("<title>" changed on two devices at once. Both versions
  are kept: yours is in the book, the other is in Conflicts." /
  ""<title>" berubah di dua perangkat sekaligus. Dua-duanya
  disimpan: versimu ada di buku, yang satunya ada di Konflik.") with
  Compare. Copies of internal files such as `.kalem/ai/`, `kalem.yaml`
  and `collections.yaml` appear in the list and can be resolved there.

  The 4b compare reads through `conflicts_open` and `conflict_compare`.
  `conflict_choose` checks the open instance and the revision before
  applying Keep mine or Take theirs. It reports a refusal, an applied
  choice, or an applied choice with cleanup pending. For `_folder.yaml`,
  both orders are read-only lists of child titles and saved positions.
  A missing or ambiguous child keeps its place. Taking the saved
  order copies the file with its metadata and keeps the folder id.
  The editable reorder list is deferred under U4-2. The shipped M3
  screen continues to use `conflict_read` and `conflict_resolve`,
  including its Merge by hand text editor. A dirty open buffer takes
  the existing `doc_write` conflict path (S §2).
- **D2.6. The sync-root warning asks once at enable and shows one
  toast at open.** `syncroot::detect` (`core/project/syncroot.rs`)
  already knows Dropbox, Syncthing, OneDrive, and Google Drive
  streamed and mirrored (S §6). Turning Sync on for a project under
  one opens the confirm sheet ("This folder already syncs with
  <tool>. Two syncs on one folder fight over the same files."† with
  Turn on anyway / Cancel). Opening such a project with Sync on
  shows one toast per project per launch, with "Don't warn again"
  (per device, beside the reopen mark, A §14 #41). The
  warning never blocks: a writer mid-migration may run both for a
  day.
- **D2.7. First sync, the bulk guard, and the missing object each get
  one sheet, and each answer maps to one `Choice`.** `Ask::FirstSync
  { n }` opens "This folder already has <n> files that differ" with
  the three choices — Keep both (default, R24), Use the synced copy,
  Use this copy — and what each does to the differing files, the
  same-name pairs, and the tombstoned files (E2 §6 R9). The
  checkpoint line ("Kalem takes a History checkpoint first, so
  nothing is lost."†) shows only when it is true. The snapshot
  carries `covered: bool` and `uncovered: u32`, computed in commit
  2b from the first-sync paths (commit 1c's accessor) and the
  History slot: with History off, or a differing file over 20 MB
  that History leaves out (S §3), "Use the synced copy" is withheld
  — never shown as a shu action — since that click destroys words
  nothing holds (B5). One line says why ("History is off, so Kalem
  keeps both."† / "History mati, jadi Kalem menyimpan
  dua-duanya."†; "<m> files are too big for History, so Kalem keeps
  both."† / "<m> file kebesaran untuk History, jadi Kalem menyimpan
  dua-duanya."†). A writer who wants the synced copy picks Keep both
  and deletes the copies: nothing is lost on any path, which is what
  the sheet promises. The Rust test pins History off and one 21 MB
  file; the e2e case asserts the choice is absent.
  `Ask::BulkDelete { n }` opens "Delete <n> files on
  every device?" with the local titles of the first ten from commit
  1c's bulk accessor and a count (paths stay on the device: the
  sheet shows them, the pill and the log never do), Keep them
  (default) / Delete them
  (`KeepThem` / `DeleteThem`; E2 §6 R11), and the kept line on a
  receiver ("moved to `.kalem/kept/`, not deleted", V's pair).
  Known limit (3a-1 notes): the titles memo is in-memory, so a bulk
  ask that stands across a relaunch shows its count with `titles:
  []` — no persistence yet. The sheet must read well nameless,
  showing the count without names.
  `Ask::RemoteMissing` opens "Kalem can't find one file on the
  server" with Upload it again (default, `Reupload`) / Stop asking
  (`Dismiss`). Answers feed `Event::Answer(AskId, Choice)`; a reload
  re-raises a persisted pause before any other step (E2 §6 R11), so
  an unanswered ask survives a restart. The `DifferentBook` pause
  (D1.9) opens V's wrong-folder pair with Sync it as a separate book (new
  vault, first sync beside it) / Cancel — and the copied-folder rule
  lands here too (D1.9).
- **D2.8. Every sticky stop gets one screen that says what clears
  it.** Retry never clears a stop (C §6), held clears only by the
  admin's release (C §3.5), so the screen must say so, or the writer
  taps Retry forever (E3 §8). No engine word reaches the writer: no
  "relist", no "state", no "held", and midnight is local time (H2). The
  matrix (pill one-liner → screen → what clears it; † = new string,
  U-E4-8 batch):

  | Stop | The pill | The screen (Settings › Sync) | Clears on |
  |---|---|---|---|
  | 426 `ClientTooOld` | "Update Kalem to keep syncing" / "Perbarui Kalem supaya sinkron lanjut"† | "This Kalem is too old for Sync" / "Kalem ini terlalu lama untuk Sinkron"†, with the version line and the download link (`https://kalem.ink`, fixed, M §3.2) | an app update; `GET /meta` hourly meanwhile |
  | 401 `Unauthorized` | "Sign in again to keep syncing" / "Masuk lagi agar sinkron tetap jalan"† | the sign-in form, with "your files on this device still work" / "file di perangkat ini tetap bisa dipakai"† (E3 D1.7: local files keep working) | a sign-in (or `recover/finish`) that returns a token; the kept token tried once per launch |
  | 401, account deleted | same pill | "This account was deleted on <day>. The files on this device are untouched." / "Akun ini dihapus pada <day>. File di perangkat ini tidak berubah."† (the app knows the last `deleteOn`; sign-in would only answer `bad_credentials`) | a sign-in with another account |
  | 402 `ReadOnly` | "Sync needs payment" / "Sinkron butuh pembayaran" | state, paid/trial-until, delete-on, Subscribe / Redeem (D2.2) | an `account` message or the hourly `GET /account` showing a state that can write |
  | 403 `Held` | "Sync is on hold" / "Sinkron ditahan"† | "Kalem put this account on hold. Write to hello@kalem.ink to clear it." / "Kalem menahan akun ini. Tulis ke hello@kalem.ink untuk membukanya."†, and what still works (reads, deletes, sign-out, D2.2) | the admin's release only, seen via an `account` message or the hourly `GET /account` |
  | `paused_410` | "Sync paused for this book" / "Sinkron dijeda untuk buku ini"† | "Kalem paused this book to check it against the server." / "Kalem menjeda sinkronisasi buku ini sebentar untuk mencocokkannya dengan server."†, with Retry and the problem-report offer (D2.4) | Retry, an app update, or the next launch (C §4.5) |
  | day budget spent | "Sync pauses until midnight" / "Sinkron dijeda sampai tengah malam"† | "Today's sync budget is spent. Kalem continues at <local time>." / "Jatah sinkron hari ini habis. Kalem lanjut pukul <local time>."†, with Retry and the problem-report offer (C §6) | 00:00 UTC (shown local), or Retry |
  | edge / a minute of failed retries | Offline (V's pair) | "Kalem's sync service isn't answering. Kalem keeps trying; your writing is saved here." / "Layanan sinkron Kalem belum menjawab. Kalem terus mencoba; tulisanmu tersimpan di sini."†, no action | the next request succeeding |
  | `state_not_saved` | "Sync can't save its files" / "Sinkron tidak bisa menyimpan file-nya"† | "Sync can't save its own files (<error>). Nothing uploads until it can." / "Sinkron tidak bisa menyimpan file-nya sendiri (<error>). Tidak ada yang diunggah sampai bisa."†, with Retry | a persist succeeding |
  | `Pause::NoResend` (vault reads) | "Sync needs an update for this book" / "Buku ini butuh Kalem yang lebih baru"† | V's update-needed pair | an app update |

  Under every stop, reads, deletes, and everything C §3.5 allows keep
  working, and the screen says so where it matters (401, 402, held).
- **D2.9. The books flows: turn on, list, download, stop, delete —
  and the ways out (H1).** Settings › Sync › Books is the one place a
  writer turns Sync on for a book and sees which books are synced:
  the open book with Turn on / Turn off, and every book bound on
  this device with its state. Enabling under a sync root shows
  D2.6's confirm first; enabling then shows V's first-upload pair
  once per book ("Before the first sync: 48 scenes will upload,
  nothing on this device will change. Start?" / "Sebelum sinkron
  pertama: 48 adegan akan diunggah, tidak ada yang berubah di
  perangkat ini. Mulai?", U-new-4) when discovery finds no matching
  vault. Books lists vaults by their sealed `k/project` titles (E3's
  discovery). A "Not on this device" row offers "Choose a folder…"
  to download through D1.14 (beside a copy: the join path, D2.7). Stopping
  syncing a book unbinds it on
  this device only (app data, D1.9: no cross-device effect) and keeps
  the state files, so turning it on again resumes. Deleting a book
  from Sync removes the vault server-side with a shu confirm ("deletes
  the synced copy; the folder on this device stays"†). A book bound
  to account A, opened under B, gets one sheet: "This book syncs with
  another account. Sync it with this one? It uploads again."† /
  "Buku ini tersinkron dengan akun lain. Sinkronkan dengan akun ini?
  Buku ini akan diunggah ulang."† — which is also the re-bind sheet
  for a new trial, since a new trial starts empty (U-E4-4, decided).
  Q-U2 superseded U-E4-3's startup password prompt. On Linux without
  a working Secret Service, Sync stays off and Settings › Sync shows
  the keychain hint and Help link (`0534069`). The "Keys" row names
  the active store ("System keychain" / "Keychain sistem"). A later
  store plugs in behind `SecretStore` (§7). A keychain write failure
  offers Retry or Discard. Commit 2c-3 amendment (S10): the lane's keychain
  failures answer fixed kinds, never forwarded text — `keys_not_saved`
  (a write failed), `keys_unavailable` (a read failed) — and a failed
  sign-out delete arrives as `signed_out { keys_removed: false }`
  (sign-out only: no `keys_not_removed` kind exists); 3a renders one
  fixed line per (flow, kind) on that sheet:

  | Flow (command) | Kind | The sheet line (3a) |
  |---|---|---|
  | `sync_signup_finish`, `sync_signin`, `sync_signin_replace`, `sync_recover_finish` | `keys_not_saved` | the new sign-in did not save — Retry or Discard (`sync_keys_retry`) |
  | `sync_account` (as `unavailable`), `sync_devices`, `sync_device_label`, `sync_device_remove`, `sync_redeem`, `sync_billing`, `sync_signout`, `sync_signup_finish`, `sync_signin`, `sync_signin_replace`, `sync_recover_finish`, `sync_password_change`, `sync_recovery_rotate`, `sync_account_delete`, `sync_portal_open`, `sync_books`, `sync_book_remove` | `keys_unavailable` | the keychain would not answer the read — the flow's error line |
  | `sync_signout` | `signed_out { keys_removed: false }` | signed out with the keys left behind — the sheet says so |
  | `sync_kit`, `sync_keys_retry` (the guard read) | `io` "the keychain would not answer the read" (no variant fits) | the read failed — the flow's error line |
  | `sync_kit_done` | `io` "the confirmed kit was not cleared" | the confirm did not land — the kit still waits |
  | `sync_keys_retry` (the adopt write) | `io` "the held keys were not saved" | the retry did not land — Retry stays |

  The rest — the challenge, recovery-begin, notices, sizes, the report,
  the openers — touch no keychain item and answer no keychain kind. A bound
  book opened while keys are unavailable (signed out or keychain
  refused) opens with its vault in "waiting for
  keys", seeded from its state file alone (no keychain, no network:
  `opaque_set_keyless` counts every `applying` record, a superset), so
  the synced copy's id-less files stay held (M8, decided: no silent
  adopt off an unseeded open). A brand-new local id-less file added
  while the keys are missing gets an id, as in any seeded open (user,
  2026-11-14, Fable 2b M1). The worker reads `k/project` once it can
  and sends the exact set with its first scan.

## 3. The staging app variant

The user dogfoods the two-device test on staging by hand (S §5's E4
row). The variant is a build flag plus a script, never a third
edition (S §5: there is never a third edition): it exists only as
unsigned local builds, and the gate proves no release contains it.

- **D3.1. `../scripts/build-staging.sh` bakes staging in behind
  `cfg(kalem_staging)`.** The script wraps the Windows and Linux
  flavour builds with `KALEM_SYNC_STAGING=1` (a build-time env the
  build script turns into the cfg; no new Cargo feature, so no
  feature unification can leak it into another build) plus a
  `--config src-tauri/tauri.staging.conf.json` overlay: app
  identifier `ink.kalem.staging`, updater off, outputs into
  `src-tauri/target/flavours/staging/`. Under the cfg, `Http::new`
  is the staging door and no production door can be constructed (the
  constant and both header hooks widen from `cfg(test)` to
  `cfg(any(test, kalem_staging))`, `http.rs` and `live.rs`; the live
  upgrade carries the header too); the title bar shows a STAGING pill
  beside the Alpha pill, and Settings › Sync names staging on its
  account block. The staging identifier gives staging its own
  keychain service (`kalem-sync-staging` through `service_for`,
  `sync/keys.rs:15`), so a staging build never reads or writes the
  writer's keys — the same rule the update smoke's identifier
  follows. `build.rs` emits `cargo:rerun-if-env-changed=
  KALEM_SYNC_STAGING` and `rustc-check-cfg`, or a release built after
  a staging build in the same `target` could keep the cfg. Agents
  build it unsigned; the user runs it as-is (no signing: it is never
  installed, only run from its folder).
- **D3.2. The WAF header comes from a file at run time, and nothing
  runs without it.** The app reads the header line from the file
  `KALEM_SYNC_STAGING_SECRET_FILE` names — the same variable and the
  same file shape the smoke parses (`sync/staging.rs`: one header
  line beside `login`/`password`/`host`; the smoke's parse moves to a
  module shared under `cfg(any(test, kalem_staging))`, both callers
  kept). With no file, Sync stays off with one line ("Staging needs
  its header file"); it never falls back to production and never
  sends a request without the header. The header's name and value
  travel by hand into the file, never through chat or commits (E3
  K-E3-2, answered: `../kalem-sync/docs/runbooks/h8b-setup.md`).
- **D3.3. The gate proves no shipped build contains staging, three
  ways, and the order test proves a plain build after a staging
  build is clean.** First, `update config` gains a source check: the
  staging base URL and the `kalem_staging` cfg appear only in
  `src-tauri/src/sync/`, `src-tauri/build.rs`, and
  `../scripts/build-staging.sh` (a grep with a negative control, like
  the keystore check, M §6.3). Second, the marker scan
  (`../scripts/check-noai.ts`, the sync-marker half) fails a shipped exe
  or setup that holds the staging URL string, a dedicated staging
  marker compiled only under the cfg (as the sync marker does), or
  the staging host alone `sync-staging.kalem.ink` (a base URL
  assembled from parts would slip a whole-URL scan) — plain
  substring, UTF-8 and UTF-16LE, like the sync marker. NSIS
  compresses its payload, so a plain substring never shows in the
  setup itself: the scan reads the exe the setup installs (extract
  it, or match its CRC from `7z l -slt` to the scanned exe). Third,
  `../scripts/release.ts` refuses to run with `KALEM_SYNC_STAGING` set.
  The order test builds staging, then a plain build, then proves the
  scan passes on the plain exe and fails on the staging one — the
  real staging exe as the positive control, not only a planted
  string. Each check self-tests with a planted string, as the APK
  scan does (M §6.1 P9). With those, no release can contain staging
  (until launch the sync marker scan catches it too, since the code
  is under `sync`), and neither build can reach the other's host. A
  staging build hides Subscribe (it would send its account ID to the
  production checkout): staging's /meta says `checkout: false`, and
  there is no sandbox until H8c. Once v0.10 lands `checkoutUrl`
  (null whenever `checkout` is false), commit 5 re-verifies
  Subscribe against the sandbox page; until v0.10, any build pointed
  at anything other than `sync.kalem.ink` never offers Subscribe,
  whatever `checkout` says (K-E4-3).
  **Row 5 landing.** Build unsigned local executables with
  `scripts/build-staging.sh [windows|linux|both]` (default `both`).
  Run the executable from `src-tauri/target/flavours/staging/windows/`
  or `src-tauri/target/flavours/staging/linux/`. Set
  `KALEM_SYNC_STAGING_SECRET_FILE` in the app process's environment to
  the local header file before launch. Relaunch after correcting or
  replacing the file. Windows needs a path readable by the Windows process.
  The account and device keys use the staging identifier. The updater
  and the production problem-report upload are off.
  The app understands v0.10's `checkoutUrl`; Subscribe stays hidden on
  staging even when `/meta` offers checkout.

  Run `scripts/build-staging.sh --order-test` to verify Cargo invalidates
  the staging cfg when the staging environment flag is removed. Both
  Windows compilations use Sync and share their Cargo target, feature
  flags, and test-only Tauri identifier. The first executable must contain
  the staging URL, host, and marker and lack the production URL. The second
  must contain the production URL and engine marker and lack all staging
  markers. The order identifier permits both compiles and disables Sync
  at startup. The normal staging overlay requires the staging env in
  both directions at build time and startup. The release gate runs the
  Windows order test (17–28 min measured). Cargo's environment
  invalidation is shared, so Linux avoids the duplicate order builds.
  The release scans cover both flavours' actual Windows and Linux
  package executables, including the companion, and the uncompressed
  frontend outputs. Every gate runs the planted source, executable,
  package, and release refusal checks. Release refusal covers both the
  process environment and Cargo `[env]` settings.
  History › Conflicts offers Finish it for the exact prepared plan and
  Discard and choose again to return to the current choices. A stale
  plan shows the existing stale line and offers Discard. The prepared-plan
  controls are hidden while the merge editor is open. Discard focuses
  Keep mine on success, the heading on failure, or the next row or the
  Conflicts tab when the selected row disappears.

- **D3.4. The manual two-device protocol runs on trial accounts.**
  Staging sign-ups start the 14-day trial (C §3.4), and the trial
  allows 3 devices (C §6) — enough for two machines with no codes to
  mint and no Paddle. The protocol (the builder writes it as
  `sync-e4-manual.md` in commit 7): sign up on machine A,
  enable Sync on a copy of a real book, sign in on machine B, join
  beside its copy, then download a second book onto B with no copy
  (D1.14), edit both sides, force a clash, trash and restore,
  delete permanently, go offline and back, sign out, delete the
  account; each step names what the pill, the page, and History show.
  The WAF lets a browser pass a staging challenge (runbook §6), so
  the hand run's challenge step is real. It ends with both accounts
  deleted (staging workers and their data go after each campaign, D,
  Cost guards) and a report after the run (E3 U-E3-3's standing-go
  shape, applied to the manual test).
- **D3.5. Staging's clock is the user's.** Staging workers are deleted
  with their data after each test campaign (D, Cost guards), so the
  manual test needs a live staging: K-E4-1 asks kalem-sync for the
  window. It blocks only the manual run in commit 7, nothing coded.

**E6 L2 History head coverage on staging.** The local suite proves the
History head work against the pinned fake (see the
[engine map](sync-engine-map.md#history-floor-recovery)). Staging
evidence is a separate run:

- Record the app and server SHAs, the staging executables' hashes and
  advertised version, the effective minimum-client row and its
  activation time, and the platform results.
- Run the protected v0.13 HTTP probes for old, missing and current
  client fences, the staging smoke, and the Windows and Linux
  two-profile flows, including a disposable provisional download.
- Record the Windows offline/reconnect check and the sibling's Durable
  Object staging soak.

The deployment, rollout and soak have their own evidence records.

## 4. Help and the guide

Help and the guide follow the features in both languages, in the same
change (CLAUDE.md, A §14 #49). Nothing here ships before its screen,
and nothing Sync ships in a build without Sync.

- **D4.1. Help gains one topic and nine entries (L3). Three entries
  change as overrides (B7).** Topic 13 is "Sync" in both languages,
  matching the guide scene's `# ` title (D4.2). `what-is-sync` explains
  the service. `sync-status` points to `sync-state` and explains the
  pill, including Offline. `sync-sign-up`, `sync-recovery-kit`,
  `sync-stop`, `sync-first-choice`, `sync-many-deletions`,
  `sync-different-book` and `sync-keychain` point to `sync-settings`.
  The keychain entry covers the Linux keyring hint on the blocked Sync page.
  Changed entries are
  `do-i-need-to-save` (the save line vs the Sync line),
  `edit-at-same-time` (the `kalem-sync` source joins the list, with
  the conflict toast), and `open-drive-project` (the Dropbox/Drive
  answer gains Sync as the third way). The changed entries live as
  overrides in `entries-sync.json`, merged at run time only when the
  capability is on (D1.11) — the base `entries.json` keeps its old
  text everywhere. New `show` places: `sync-state` (the title-bar
  pill, needs a synced project) and `sync-settings` (the Settings ›
  Sync tab, kept open like `marks-setting`); the e2e walk
  (`e2e/app/help.spec.ts`) runs once per capability state (off: no
  sync entry; on: 39 entries and 34 links across the existing and
  Sync destinations), and checks the counts (A §14
  #49, M §6.1 P6's count rule, applied now).
- **D4.2. The guide gains scene 13 and two edits, all gated;
  `GUIDE_VERSION` moves 3 → 4 under the feature only.** New
  `13-sync.md` in `en` and `id`: one idea (your book on two machines,
  encrypted), the sign-up, the kit on paper, the Sync line, and one
  clash resolved — practised on the guide's own project with Sync off
  (the guide must stay openable with no account and no network).
  Scene 13 follows the project folders scene in chapter 4.
  The two edited scenes get sibling files
  (`07-history.sync.md`, `12-your-files.sync.md`), picked by `cfg`:
  `07-history` gains that conflict copies from Sync land in
  Conflicts, `12-your-files` gains Sync as the third way beside
  Dropbox and Syncthing. Scene 13 and both siblings sit behind
  `cfg(feature = "sync")` (B7); `GUIDE_VERSION` is 4 only under the
  feature, 3 otherwise — or the next alpha would rebuild every
  practised guide to teach a feature the app lacks. The
  default-build check is structural, not a word scan (scene 12 and
  two Help entries already say "sync" for Dropbox): 12 scenes,
  `GUIDE_VERSION` 3, no topic 13, no `sync-` slug or `show`. The
  stamp bump rebuilds
  practised copies (A §14 #49); Android-only wording stays P6's
  (M §5.7), untouched here.
- **D4.3. The Sync notice voice is approved and is the base.**
  `sync-notice-voice.md` (user-approved 2026-11-09, with the user's
  own Indonesian for three lines) is the base (M4) of every string in §2
  and appendix B: commits 3a, 3b, and 4 land with it, never with
  draft copy reworded later. The pill keeps the short line ("Synced
  · <ago>"); the page and tooltip take the approved sentence; the
  conflict toast takes the approved pair. U-E4-8 shrinks to the new
  strings only (†), in one batch before commit 3a. A late voice
  rewords, it does not re-lay-out: it blocks copy only, never code.
- **D4.4. The copy rules are the existing ones, plus the passphrase
  list.** Santai-rapi Indonesian ("kamu", no slang, A §14 #27), no
  "quiet"/"calm"/"calmly" (copy-voice: "serene" or "private"),
  shortcuts in Kalem's label form ("Ctrl B", through `shortcutsFor`,
  A §14 #49), Oxford comma in English (serial-comma), one idea per
  scene. The 5-word passphrase offer needs the EFF long list (L2): a new
  Rust-side asset under `cfg(feature = "sync")` with a CC BY 3.0 US
  notice, served to the sheet through `sync_passphrase`, so the
  no-sync build holds no list. The Indonesian zxcvbn word list
  (`strength.rs`: still open) stays out of E4 — sign-up scores with
  the login, its fold, and "kalem" per the ruling — with its source
  decision a follow-up, not a blocker. New keys under `sync.*`,
  `toast.sync*`, and `help` entries, with key parity in `en.json`
  and `id.json` (the i18n lint).

## 5. Testing

- **D5.1. Two profiles run in-process on Linux, and against staging
  on Windows and Linux.** Automated (`cargo
  test (sync)`, over the fake on loopback): `KALEM_PROFILE` is
  process-global, so one cargo test can't hold two profiles (M1) — the
  store and worker take the data dir and the `SecretStore` injected,
  and two profiles (A and B, two device tokens, two keychain
  services, S §6) run through the real threads and stores. An edit
  on A appears on B, and B with no folder converges with A (D1.14).
  Separate tests check the clash sidecar, sign-out, and answering
  a first-sync question after restart. The gate runs the in-process
  test on Linux with memory secrets. The
  separate L4 run cross-builds the Sync test binary and runs it on
  a Windows disk. It checks store renames, the case-only respell
  allow branch with `Straße`/`Straẞe`, and `contained`'s Windows arm.
  The `e2e/real` staging runners passed the shared 13-step checklist
  on both OSes under the standing staging go. Linux uses a private
  GNOME Keyring. In the WSLg hand run, a working Secret Service kept
  sign-in across a relaunch. Without one, Sync stays off (Q-U2).
  The [hand checklist](sync-e4-manual.md) includes the browser challenge
  on both OSes. The [run report](decisions/e4-7-close.md) records what ran.
- **D5.2. e2e covers the screens over mock IPC that can't go hollow.**
  The dev mock gains a `sync` table (account flows, devices, books,
  asks, notices, stops, the status snapshot) beside the existing
  tables in commit 2c, in the one `chromium` project — no third e2e
  build (T-new-1): specs that need Sync seed the capability on (the
  bit itself lands in commit P, D1.11), and one spec asserts the
  capability-off page shows no Sync tab, loads no chunk, and holds
  no sync Help entry (D5.5).
  `e2e/app/sync*.spec.ts` walks sign-up to delete-account, the books
  flows, every stop's screen (D2.8), every ask's sheet (D2.7), the
  first-sync choices with History off, the sync-root confirm, and the
  conflict toast with Compare — each in both languages once, axe on
  every sheet (D5.4). Against hollow e2e: mock fixtures are snapshots
  serialized by the Rust two-profile test; the mock table is typed by
  `sync-types.ts`; every command has a mock (a parity test over the
  generated list); each sheet's test asserts the command and arguments
  sent, not only that the sheet closed (M2). The `sync-ago` timer is held
  by default (D2.3, A §14 #58); time-ago tests release it. New
  baselines only; the 220 desktop baselines don't move (M §6.6's rule
  for layouts, applied to the pill: it renders nothing with no synced
  project).
- **D5.3. The canary runs end to end.** E3's traffic canary
  (`hosted_fake/canary.rs`) extends to the app surfaces C §11 names:
  plant the markers in a scene body, a title, a file name, a folder
  name, a Codex alias, `kalem.yaml`, a research note, and the device
  hostname; run a sync, an edit, a rename, a delete, a clash, a
  checkpoint, and every ask; record HTTP bodies, URLs, and headers,
  WebSocket frames, app logs including Sync timing, panic output, the
  dev/mock IPC log and console, keychain item names, the checkout URL,
  the challenge URL, the status pill's text, and the Report sheet's
  payload. Toasts and Sync rows may show the writer's own names on
  the device (user decision 2026-11-22). Those names must stay out of
  the network, logs, dev/mock IPC log, and generated Report details.
  Pass when no marker appears on the protected surfaces
  in UTF-8, UTF-16, NFD, lowercase, percent-encoding, base64 at three
  offsets, or hex. Hosted request bodies that carry data use a
  `Sealed` or typed JSON as appropriate to the route. Login text is permitted in the
  typed authentication fields that take it (E3 D6.2). The shared log
  lines the engine
  reaches are E4's canary worklist (K T3, S §6): each is named in
  commit 2b's report (`docs/sync-e4-audit.md`) as masked or moved. `report.rs` masking itself
  stays E7's (S §5).
- **D5.4. Accessibility is axe plus focus plus announcements.** Axe
  (both themes) on Settings › Sync in all three states, every sheet
  in §2, and the Notices list; focus trapped in sheets and returned
  to the opener (A §14 #47's rule); the pill's state changes
  announced politely, asks assertively; every stop's screen reachable
  by keyboard alone. The suite runs in the web commits' e2e, not as a
  separate step.
- **D5.5. What must not regress.** The default build (capability off):
  the gear shows no Sync tab, the sync chunk never loads, Help holds
  no sync entry, and the guide holds no Sync scene (D1.11, D4.2 —
  the last two by the structural gate check); the startup set moves
  within
  `STARTUP_JUMP` (A §14 #29). The no-AI edition: no AI word in any
  sync string (the marker scan's word list), and `sync,ai` clippy on
  host and Windows (already in the gate, E3 commit G). The plain
  baselines: untouched (D5.2). The exit-door gate: every new
  driver-level call passes `Http::call` (E3 D1.6) — a source audit in
  commit 2b's report (`docs/sync-e4-audit.md`), naming each call and its class (`Account`),
  plus the staging header hook's cfg (D3.3) and the four no-URL
  openers (D1.7).
- **D5.6. Gate cost.** Only P and 5 pay the Windows build and the full
  no-AI gate (~15 min) for their build-path edits. The web commits
  (P, 2b, 2c, 3a, 3b, 4, 5, 6) add e2e and burn-in. The rest pay the
  cargo-side steps plus `epubcheck` and `no-AI dist`, as in E2 §9.
  Commit 7 is docs plus the manual runs. No commit pays for a step
  its inputs don't touch (A §14 #31).

## 6. The commits

Each commit is one Muse job and one commit-gate run on `main`, with
`disk-guard.sh` first. Help and the guide change only in commit 6 (no
UI before commit 3a, no copy before the U-E4-8 batch); every earlier
summary says so (CLAUDE.md, A §14 #49).

| # | Content | Gate cost | Done when | Blocked by |
|---|---|---|---|---|
| 0 | **The doc.** This design as `sync-e4.md`, with the superseded rows recorded in §7. | docs-only (seconds) | the doc lands; S rows marked where they live | — |
| P | **Plumbing, once.** The three Cargo lines with their uses: the shared verifier and TCP keepalive (D1.10); `app_capabilities` with the seam, the empty page, and the pill slot (D1.11; each imported, or knip fails); the empty `entries-sync.json` with the run-time merge; the gate-script edits (the timing line, the sync-test filter's `core::guide` and `commands::project`); and the default-build checks (structural: 12 scenes, `GUIDE_VERSION` 3, no topic 13, no `sync-` slug or `show`; chunk idle when off). | cargo-side **+ Windows build and no-AI gate (~15 min)** for `Cargo.toml` and the gate script **+ e2e and burn-in** for the seam and empty page | capability on renders the empty page in mock, off shows nothing; both channels build their TLS config from one function and keepalive is set (loopback); the default checks green | — |
| 1a | **The bridge and the read-first step.** `AccountKey::from_bytes` (D1.6) and the read-first `Live` step (T-new-2). Touches no build path (tungstenite's feature line stays as it is, D1.10). | cargo-side | the key round-trips from `decode_account_key` into the secret type; the loopback test holds a 200 s op with no reconnect; E3's suites green, untouched | P (the Cargo lines) |
| 1b | **The known-issues riders, before any writer sees Sync.** T12 (the engine remembers adoption reports across scans), P3 and L2 (re-run the named cells on this tree: close what E2's later commits fixed with their evidence, fix the rest). Rows 9 and T5 landed as c47eb1b, not here (M11). | cargo-side; engine touches get a full-grid baseline comparison by hand (K: the S671 lesson) | the T12 shapes keep their names; P3 and L2 cells explained per the ship bar; no other grid cell moves | — (first behaviour commit) |
| 1c | **The engine status surface, before the screens.** Round notices become typed (`Status.notices` is `Vec<String>` today; both it and `plan::Notice` gain a `kind` enum beside `text`, and the checker keeps matching text); `Status` gains the stage, counts by class, and the last-settled time; sizes get their named sources (D2.1). Every notice site in `plan.rs` and `engine.rs` gets its kind (appendix B is the map, including the unopenable object, the per-key 413 blob, the dropped seal, and the parked key that sends nothing); DQ-B34/B39 settle here (own Kalem edit vs another program's). Two read-only accessors: the local paths a first-sync answer would overwrite, and the paths a bulk delete counts (types only, grid unmoved; paths stay on the device). | cargo-side + a full-grid baseline comparison by hand | every kind renders through appendix B's map, which is a `match` with no wildcard arm; the stage, counts, and time read live; the grid does not move | 1b (grid discipline) |
| 2a | **Core first: the shared handle and the L1 stall fix.** `FolderLocal` holds the app's `Arc<Shared>`, `Driver::open_split` takes it, the seeded open moves into `project_open`, the scan's events go through `Shared::emit` (D1.2, L2); reads hash outside the project lock with a stat re-check under it (closes K L1 — B2); the `(size, mtime)` scan cache lands; apply takes the project lock per op — the history lock stays held for the batch, the `expect` re-check is already per op, the quiet flag is set per op, and a large write puts its temp file down outside the lock and renames under it. Three timing tests with the budget in this doc: at most 100 ms for the longest single `doc_write` and `doc_read` wait on the gate machine, while a scan reads a 200 MB file, while a 500-op batch applies, and while one 200 MB `Write` op applies. | cargo-side | the open book syncs through the shared handle (Tier 2 and the split tests adapted); all three timing tests green against the 100 ms budget — or the builder stops, reports the measured stall, and U-new-3 is asked again with that number (per-op locking must still hold E2's batch rules I1c and I4) | c47eb1b (row 9's ident seed, landed), U-new-3 (decided: fix) |
| 2b | **Worker, store, lock, cancel, lanes, binding.** The worker thread with lazy start from `app_capabilities` and no `lib.rs` edit (D1.1), `store.rs` with the `AccountCtx` device-file owner (D1.3, D1.4), the lock file (D1.13), the cancel life with the bound tests (D1.5), the event and snapshot lanes with `SYNC_COMMANDS` raised (the `commands!` macro's third list, four cfg arms — L5), `contract.md` § Sync, and the ts-rs regen (D1.7), the snapshot's `covered`/`uncovered` from 1c's accessors (D2.7), the app-data binding with the copied-folder rule and discovery join (D1.9), `sync_fetch_book` as a worker event (D1.14), hints/focus/Retry/version with the per-action fan-out (D1.8), the `closing` flag, the keys-missing rule (D2.9), the driver-level call audit, and the canary worklist T3 (D5.3). No UI, no account commands (those are 2c). | cargo-side **+ e2e and burn-in** (the ts-rs regen lands in `src/`) | the two-profile automated test green incl. B with no folder converging with A (D5.1); quit under a stalled handshake joins within the bound; sign-in after a 401 stop works in one process; every driver-level call named with its class; the shared log lines each masked or moved | 1a, 1c, 2a, U-new-1 (decided), U-new-6 (decided: `before_sync`) |
| 2c | **The account thread and its commands.** The account thread with its own door on the shared governor (D1.1, D1.5), the account-lane commands with `SYNC_COMMANDS` extended, `contract.md` § Sync extended, and the ts-rs regen (D1.7), `ipc/sync.ts` (the wrappers), the dev mock's `sync` table with the command-parity test (D5.2), and the IPC-log redaction with its vitest (D1.7). No UI. | cargo-side **+ e2e and burn-in** (the wrappers and the mock table land in `src/`) | every account command answers through its lane with the right call and arguments; the mock holds every command (the parity test); the password and recovery key never reach the IPC log | 2b (lanes, binding, store) |
| 3a | **Settings › Sync, the status pill, notices, and the account flows.** The page in three states (D2.1), every flow of D2.2 (challenge open, gated kit paper, devices, redeem, billing, portal, checkout, sign out, delete), the pill with Offline (D2.3), the three notice lanes (D2.4), every stop's screen incl. the deleted-account screen (D2.8), the Keys row and the keychain-failure sheet (D2.9). No Linux password prompt: Q-U2 moves it to the U-E4-3 keyring revisit, and Sync stays off (blocked, R8's probe) on a Linux desktop with no Secret Service until then. Copy from the approved voice plus the U-E4-8 batch. | cargo-side + **e2e and burn-in** | the e2e walk green incl. both languages and axe; capability-off asserts hold; plain baselines untouched; startup within the jump | 2c, U-E4-1, U-E4-3 (decided), U-E4-8 batch (decided; read before 3a), U-new-5 (decided) |
| 3b | **Books.** Turn on with the first-upload confirm (D2.9, U-new-4) and the sync-root enable confirm (D2.6), the synced list, download to this device through D1.14, stop, delete from Sync, the switching sheet with the re-bind arm (D2.9, U-E4-4 decided). Copy from the approved voice plus the U-E4-8 batch. | cargo-side + **e2e and burn-in** | each flow answers to the right call and state; the e2e walk green in both languages with axe | 2c, 3a, U-new-1 (decided), U-new-4 (decided) |
| 4 | **Asks, conflicts, the compare, first sync, and the sync-root open toast.** The three ask sheets plus `DifferentBook` (D2.7, with the History check and the withheld arm), the classed arrival toast with Compare, the `_folder.yaml` title-list compare (D2.5), the open toast (D2.6). Copy from the approved voice plus the U-E4-8 batch. | cargo-side + **e2e and burn-in** | the ask sheets answer to the right `Choice` and survive a restart; the History-off case withholds "Use the synced copy"; the compare resolves both ways; the toast shows once per project per launch | 2b (runs after 3a: the snapshot shapes settle there), U-E4-2, U-E4-5, U-E4-6, U-E4-7 (all decided) |
| 5 | **The staging variant and its gate checks.** `../scripts/build-staging.sh`, the `tauri.staging.conf.json` overlay, the cfg wiring with the STAGING pill (D3.1), the shared header-file parse (D3.2), and the three gate checks plus the order test with self-tests (D3.3). Subscribe stays hidden on staging until the H8c sandbox. | cargo-side + **Windows build and no-AI gate (~15 min)** for the Tauri config and the gate script **+ e2e and burn-in** for the STAGING pill | a staging build talks to staging with the header file and stays off without it; a shipped build with a planted staging string fails; the order test proves plain-after-staging clean; `release.ts` refuses the env | 2b, 3a |
| 6 | **Help and the guide, gated.** Topic 13 with eight entries plus three overrides, the two `show` places with the per-capability-state walk (D4.1), scene 13 plus two gated edits and `GUIDE_VERSION` 4 under the feature (D4.2), both languages. | cargo-side (the stamp) + **e2e and burn-in** (the walk) | the walk visits every `show` and checks its count per build; a practised guide copy rebuilds (the Rust test); the default build holds no Sync text; the approved batch text is included in both languages | 3a, 3b, 4 |
| 7 | **The two-profile runs, the canary, and the close.** The Windows-disk run (L4), the two-profile staging smoke and hand runs (D5.1), the end-to-end canary (D5.3), the [hand checklist](sync-e4-manual.md) (D3.4), S §5's E4 row, the ARCH entry, and tidy-up (`../scripts/tidy-tmp.sh`). | cargo-side + the manual runs | Both staging runners passed 13/13. The canary passed. The [run report](decisions/e4-7-close.md) records hand checks, account cleanup, and follow-ups. | 5, 6, K-E4-1 (met) |
| later | **Background vaults, after the scan cache.** The other synced books catch up at low priority on the one worker (D1.12), switched off until this lands. | cargo-side (+ e2e if web moves) | ten-book catch-up within the poll budget; open→background→open moves one handle | 2b (the cache is 2a's), U-new-2 |

**Row 6 landing.** Commit 6 added eight Help entries under Sync in
both languages and overrode three existing answers. The Linux keychain
hint added one more entry. The Show me walk
covers the Sync Settings page and the title-bar pill with a synced
book. Scene 13 ends chapter 4, Gathering and sharing, after the scene
on project folders. The guide teaches Sync with Sync turned off for
the guide book. At close, Sync builds use guide stamp 9 and plain builds
use stamp 5. Plain builds have 12 scenes and 30 Help answers. The wording
review in both languages remains open (Q-U23).

## 7. What E4 leaves out

**E5 (Own storage)** takes S3, WebDAV, the probe, the fallback, the
liar fake, and the backend script — plus the Settings page's
own-storage section, which E4 leaves as one sentence (D2.1).
**E6 (Synced History)** takes manifest uploads, manifests as heads,
the rollback floor, History sizes, Thin with its row (D2.1), and
`lock/gc`. **E7 (Beta)** takes `report.rs` masking, privacy strings,
the problem-report filing E4's offers point to (D2.4, D2.8), and the
alpha release. The streaming job (streaming seal, streaming open, a
streaming apply, and the spool together) stays owed before mobile P8
(E3 §8; M §4.2), scheduled by the E-steps, not here. T-E3-4 (the
Android compile check) stays with P8. T6 (the bursts job) and exam 5
(the held-out seeds) stay before release (K). Background vaults are
the later commit (D1.12, U-new-2), not E4 proper. The Indonesian
zxcvbn word list waits for its source decision (D4.4). Linux without
a working Secret Service keeps Sync off and shows a keychain hint
(Q-U2, superseding U-E4-3's prompt). The revisit is due before Sync
ships on Linux. It weighs a password-encrypted local file (a key
derived with the account's Argon2id), an optional "remember on this device" with a
clear warning, the kernel keyring for the session only, or detecting
KWallet, GNOME Keyring, or KeePassXC's Secret Service and guiding the
writer to turn one on. Plaintext storage stays forbidden, and the
winner plugs in behind `SecretStore` with no screen change beyond its
settings row (D2.9). The phone reuses E4's Settings
page at P8 (M §4.2); E4 keeps it desktop-shaped and the `syncHooks`
seam narrow for that.

**S rows this design consumes or supersedes, with winners:** S §5's E4
row is this design's done-when (commit 7 marks it). S §2's "a status
line, and Settings › Sync with account, recovery kit, own storage,
devices, sizes, Thin old versions, and Delete account" is built minus
own storage (E5's) and Thin (E6's row, D2.1). S §2's
"`syncroot::detect` warns when sync is turned on, and whenever such a
project opens" is built as ask-once plus one toast (D2.6). S §6's
"fetches `notices.json` (E3) and shows it (E4)" is built (D2.4). S
§6's open checks decided here: the `_folder.yaml` compare (U-E4-2),
the blocked Linux keychain state (Q-U2), text-first's class list (E2 §7's,
per E3 D4.10), and the new-trial path (U-E4-4, decided). E3 §8's
handoff is consumed item by item (§1 names each, with the per-action
fan-out in D1.8); its "rows owed before E4" list is widened to K's
ship bar (commit 1b keeps T12, P3, L2; rows 9 and T5 landed as
c47eb1b).

## 8. Open questions, decided items, and risks

**The user questions** (each with a recommendation; the last column
names the blocked commit; the user approved every recommendation on
2026-11-12, U-new-6 included (`before_sync`), and U-E4-4 is decided by
DECISIONS):

| # | Question | Recommendation | Blocks |
|---|---|---|---|
| U-E4-1 (was U-E3-1) | Device-removal wording: "Removing this device ends its Sync access at once, but files already on its disk stay there. Anything it hasn't synced yet stays only on that device." | Approve the wording. | 3a (devices). Decided (user, 2026-11-12). |
| U-E4-2 | `_folder.yaml` clashes stay conflict-copy plus title-list compare for beta, no union merge. | Confirm. | 4 (compare). Decided (user, 2026-11-12). |
| U-E4-3 | Linux without a working Secret Service. | Q-U2 superseded the startup password prompt. Sync stays off and Settings › Sync shows a keychain hint. | Landed in `0534069`. Revisit before Sync ships on Linux. |
| U-E4-4 | A new trial starts empty: new kit, the book uploaded again. | Decided by DECISIONS (2026-10-30): not a question. The re-bind sheet is designed (D2.9). | 3b (switching sheet). |
| U-E4-5 | The bulk guard trips past 50 files or 20% with n ≥ 5. Kalem's own confirmed deletes do NOT skip the count: a writer emptying a big trash offline is exactly who the ask protects, and "Delete them" is one click. | Confirm the numbers and the no-skip. | 4 (bulk sheet). Decided (user, 2026-11-12). |
| U-E4-6 | A file a normaliser keeps rewriting stays held until a Kalem edit of it or Retry, with its notice, and never releases on a timer — with E2 U3's other two parts answered at the same time (external editors: the wide rule; copies on a held file: one per remote edit; a held file never wins a clash, and loses to a tombstone after a copy). | Confirm as built. | 4 (notices copy). Decided (user, 2026-11-12). |
| U-E4-7 | First sync defaults to Keep both. The checkpoint line shows only where it is true; where it isn't, "Use the synced copy" is withheld, with one line saying why. | Confirm the default and the conditional line. | 4 (first-sync sheet). Decided (user, 2026-11-12). |
| U-E4-8 | The notice voice is approved (2026-11-09). Only the new strings (†) need a look, in one batch before commit 3a, plus the Indonesian review in commit 6. | Approve after reading the batch. | 3a (copy), 6 (review). Decided (user, 2026-11-12); the batch approved, with the new 16 and 25 (user, 2026-11-13; Appendix C). |
| U-new-1 | Where a book's Sync binding lives: app data (`sync/<account>/bindings.json`), never `kalem.yaml`. | App data (H3). | 2b (binding). Decided (user, 2026-11-12). |
| U-new-2 | Background catch-up of books that aren't open: in E4, or its own commit after the scan cache? | After (M7): the later commit, switched off until then. | Nothing; sizes 2b. Decided (user, 2026-11-12). |
| U-new-3 | Autosave may wait while sync reads one large file (K L1): fix it in 2a, or accept it for E4? | Fix it in 2a (B2). | 2a (scope). Decided (user, 2026-11-12). |
| U-new-4 | The first-upload confirm from the approved voice ("48 scenes will upload … Start?"): keep it? | Yes, once per book (D2.9). | 3b (enable flow). Decided (user, 2026-11-12). |
| U-new-5 | E2's open questions U1, U4, U6, U7, U8 (external deletes, History off on a receiver, two files with one name, edits against moves, names that can't sync everywhere): confirm as built, in one sitting, before 3a. | Confirm as built. | 3a (copy). Decided (user, 2026-11-12). |
| U-new-6 | E2's U5: the sync checkpoint reason — reuse `before_apply`, or add `before_sync` (ts-rs types, `en.json`/`id.json`, `contract.md`)? | Add `before_sync`: the reason names what happened. | 2b (checkpoint) only, not 2c. Decided (user, 2026-11-12): `before_sync`. |

E2's U2 is answered inside U-E4-5 (the numbers) with the skip split
off and not built (M3). E2's U3 is answered inside U-E4-6. E2's U9 is
answered inside U-E4-7. E2's U10 is answered by implementation: row 9
landed its proposal as c47eb1b.

**kalem-sync (two answered for v0.10, one staging window used):**
- **K-E4-1 The staging window for the manual two-device run.** Met
  under the standing staging go on 2026-11-21 and 2026-11-22. Staging
  needs its header on every request and limits daily sign-ups.
  The [run report](decisions/e4-7-close.md) records the checks and cleanup.
- **K-E4-2 A signed-in way to make a new recovery kit. Answered and
  approved for v0.10 (user, 2026-11-12): `POST /auth/recovery
  {authKey, recoveryAuth, wrap: {rec}}` → `204`, or `401
  bad_credentials`.** Authenticated by the current password, like a
  password change — someone with the password could already change
  it, so this adds no new power to a stolen one — it swaps the
  recovery pair in one statement, voids outstanding recovery
  tickets, and leaves devices, the account key, and every object
  alone. Until v0.10, E4 says plainly that the kit can't be remade
  (D2.1), and H7's pending-gate covers the signup window. Pickup:
  3a if v0.10 lands first (the codec call, `sync_recovery_rotate`
  on the account thread, the kit-block button with the new-kit
  paper, and e2e), else a rider on the next open commit (3b, else
  4).
- **K-E4-3 Staging's checkout. Answered and approved for v0.10 (user,
  2026-11-12): `/meta` gains `checkoutUrl`.** It is the page the app
  opens, with `#account=…&codeUntil=…` appended, and null whenever
  `checkout` is false: the live page on production, the sandbox page
  on staging once H8c turns it on. The app never hard-codes a
  checkout URL. Until v0.10, Subscribe is offered only against
  `sync.kalem.ink`, and staging hides it (`checkout: false`, no
  sandbox until H8c); any build pointed at anything else never
  offers Subscribe, whatever `checkout` says (or a real payment
  could be made for an account id that exists only on staging).
  The D5.3 canary verifies the built URL. The staging page hand
  check moves to H8c, when the sandbox is available.

**Decided in this design:** D-1 the worker owns its drivers as plain
values and never takes the app lock; the full order is app, history,
project, hooks leaf (D1.2); D-2 the app-data vault binding with the
copied-folder rule — decided app data (U-new-1, user, 2026-11-12)
(D1.9); D-3 the `AccountKey` constructor from bytes (D1.6);
D-4 the three IPC lanes, all `async fn` (D1.7); D-5 the pins hash
(unkeyed BLAKE3, 16 bytes hex; hides from a glance, D1.3); D-6 Thin's
row waits for E6 (D2.1); D-7 the staging flag as env plus cfg, never a
feature (D3.1); D-8 T1's action UI-only (D2.4); D-9 the 410/edge/budget
offers point at the Report sheet until E7 files (D2.4); D-10 L4 folds
into E4's Windows-disk run and staging smoke (D5.1); D-11 the
capability gate, not a third web flavour (T-new-1, D1.11); D-12 the
read-first `Live` step on the worker (T-new-2, D1.1); D-13
`rustls-platform-verifier` for both channels (D1.10); D-14 the
conflict-toast classes (D2.5); D-15 keys missing at open: "waiting for
keys" with adoption held while a state file exists (D2.9); D-16 the
EFF list as a gated Rust asset, the Indonesian zxcvbn list out of E4
(D4.4); D-17 the 401 arm of E3's cancel wiring is dropped as vacuous
(D1.5); D-18 the capability bit rides `app_capabilities`, not
`project_startup` (D1.11); D-19 the worker starts lazily with no
`lib.rs` edit (D1.1); D-20 the account thread's door is its own
(D1.1, D1.5); D-21 "Use the synced copy" is withheld, never shu,
when History can't hold every replaced file (D2.7); D-22 the 100 ms
autosave budget with per-op locking in apply (commit 2a); D-23 the
download that opens, as a worker event (D1.14); D-24 the two edited
guide scenes as `cfg`-picked siblings with a structural
default-build check (D4.2).

**Risks:**
- **Commit 1b is the biggest unknown.** T12 needs an engine-grid run
  to certify (K), and P3/L2 may each reopen into a real fix; rows 9
  and T5 landed as c47eb1b. If 1b grows past one job, it splits (T12
  first, P3/L2 verification second) with no other commit moving. 2a's
  seeded open builds on c47eb1b's ident seed.
- **The shared-handle lock discipline.** A worker path that takes the
  app lock deadlocks autosave. The mitigation is the order (D1.2),
  review of every worker path against it, and the two-profile test
  syncing through the shared handle — plus `next()` never calling
  back into a command path.
- **The L1 fix is measured, not asserted.** Per the user's rule (a
  load red is a speed signal), the three timing tests and their
  100 ms budget are the proof; if the budget fails, the doc says so
  in those words and U-new-3 is re-asked with the measured stall,
  not silently accepted.
- **Sealing inside `poll` still holds no app lock, but answers wait.**
  A 200 MB seal is seconds of CPU with events queued behind the
  worker's turn (E3's risk list names the deep-cloned `Sending` too).
  Accepted for desktop: lane 1 sends never block, autosave doesn't
  wait on the worker at all; the streaming job reshapes these paths
  anyway (E3 §8).
- **Staging/production confusion.** A staging build pointed at
  production (or the reverse) would mix test books into a real
  account. The mitigation is fivefold: no production door
  constructible under the cfg, the identifier (separate keychain
  service), the STAGING pill, the header file that staging cannot run
  without (D3.2), and the three gate checks plus the order test
  (D3.3).
- **First-sync fear.** "Two copies of my book?" is the scariest sheet
  in §2. The mitigation is the checkpoint-true line, the Keep-both
  default, the sheet saying what each choice does to each file kind,
  the withheld destructive arm with its one line saying why (D2.7)
  — plus the guide scene practising it with Sync off (D4.2).
- **Notice fatigue.** Three lanes plus toasts can nag. The mitigation
  is the homes (D2.4): banners only for service `change`/`urgent`,
  one row per held file, retries/stale/rescans log only, and the pill
  staying "Synced" for the rest.
- **Checkout verification.** v0.10 pins `checkoutUrl` in `/meta`.
  D5.3 checks the URL the app opens. The staging page hand check
  waits for the H8c sandbox, where Subscribe can be enabled.
- **Whole objects in memory.** E4 inherits E3's desktop-only 0.5 GB
  peak (E3 U-new-2). No E4 screen changes it; the streaming job is
  owed before P8, not here (§7).
- **The grid must not move.** Commits 1b, 1c, and 2a each touch the
  engine or its seam; K's S671 lesson (a freeze that moved 55 cells)
  is why each carries a baseline comparison by hand in its
  done-when.
- **Second-instance discovery.** The one line (D1.13) must say how to
  fix it — close the other window — or Sync silently stays off and
  the writer never knows why.

## Appendix A. The IPC surface

Commands (all `sync_*`, all `async fn`, in three lanes per D1.7;
ts-rs types in `sync-types.ts`; the `commands!` macro's third list,
`SYNC_COMMANDS`, with four cfg arms of the handler). No derived secret
crosses: inbound, the password and the recovery key, once each;
outbound, the recovery key for the kit only. The openers take no URL.

| Command | Lane | Args | Replies |
|---|---|---|---|
| `sync_status` | snapshot | — | the snapshot (D1.7), read, never a round trip |
| `sync_hint` | event | the hint | ok at once (scene switch, hidden, close, open) |
| `sync_focus` | event | — | ok at once (`note_focus`) |
| `sync_retry` | event | — | ok at once (one tap counted, C §6) |
| `sync_answer` | event | `AskId`, `Choice` | ok at once |
| `sync_enable` / `sync_disable` | event | root / root | ok at once (mints the vault, then writes `bindings.json`, D1.9) |
| `sync_signup_start` | account | — | ok, nothing crosses (E3 D3.1: the challenge waits on the account thread) |
| `sync_challenge_open` | account | — | `opened` / `refused` (Rust holds the reply, checks its own host; `invalid` with none held) |
| `sync_challenge_poll` | account | — | `passed` / `pending` / `gone` (one challenge at a time) |
| `sync_signup_finish` | account | login kind+value, password | account view, or `login_taken` / `login_invalid` / `closing` / `no_challenge` (Q8: no platform arg — Rust's `cfg!`; the kit waits in `sync_kit`) |
| `sync_signin` | account | login, password | account view, or `bad_credentials` / `device_limit {devices}` (held for `sync_signin_replace`) / `kdf_refused` |
| `sync_signin_replace` | account | id | completes the held limit with one id from its list (2c-3 S1: appendix A's `replaceDevice` parameter moved into its own command, so the password crosses once) |
| `sync_recover_begin` | account | login, recovery key | ok (Rust holds the ticket; nothing derived crosses) |
| `sync_recover_finish` | account | new password | account view (the login rides the held ticket, not the args; Q13: always mints a new kit behind the sign-up gate) |
| `sync_password_change` | account | current + new passwords, `signOutOthers` | `204`-equivalent, or `bad_credentials` |
| `sync_recovery_rotate` | account | password | `rotated` (the new kit waits in `sync_kit`; v0.10 landed, so E4 proper) |
| `sync_signout` | account | — | always ok (locally under a 401 stop), or `kit_pending` while the kit is unsaved (Q14) |
| `sync_account` | account | — | the account view (hourly rechecks call it) |
| `sync_account_delete` | account | password | `202`-equivalent, then local wipe |
| `sync_kit` / `sync_kit_done` | account | — / — | the pending kit or null (the one outbound secret) / ok (2c-3 Q2: the kit rides no flow reply) |
| `sync_keys_retry` | account | `retry` / `discard` | lands the held keys, or revokes and reports `orphaned` (2c-3 S2, past the review: the `discard` choice, and the hold extends to sign-in — the review's sign-out-again is `discard` with `orphaned: false`. `orphaned: true` after sign-up or finish: the server account persists with a kit nobody saved, and the login stays taken until the writer signs in with the password and remakes the kit) |
| `sync_devices` / `sync_device_label` / `sync_device_remove` | account | — / id+label / id | the list / ok / ok |
| `sync_redeem` | account | code | the account view, or the code errors |
| `sync_billing` | account | — | the rows |
| `sync_portal_open` / `sync_checkout_open` / `sync_notice_open` | account | — / — / id | `opened` / `refused`, plus `no_customer` (portal) / `hidden` (checkout) / `unknown` (notice) |
| `sync_books` | account | — | vaults with sealed titles + this device's bindings |
| `sync_fetch_book` | event | handle + folder | ok at once (the download that opens, D1.14) |
| `sync_book_remove` | account | handle + password | `removed` / `gone` (Q12: the password goes because the server requires it; the worker unbinds without the reply waiting) |
| `sync_notices` / `sync_notice_dismiss` | account | — / id | the cached notices file + dismissals / ok |
| `sync_sizes` | account | — | Book + History bytes (D2.1) |
| `sync_report_context` | account | — | the redacted sync context. Report integration moves to E7 under Amendment 1 (§9, 3a-4) |
| `sync_passphrase` | account | — | one 5-word EFF offer (D4.4) |

Events: `SYNC_STATUS` (the snapshot, D1.7); the existing
`SYNC_CONFLICT` (the whole copy list). No other event: asks, stops,
and notices all ride the snapshot. The capability bit rides
`app_capabilities` (`{ sync }`, D1.11), not a sync command.

## 9. Commit 3a-1: build record (the runtime, the strings' home, the pill, the stops, files needing attention)

3a-1 builds the web half's foundation (A1–A10 as amended) over the
riders 3a-0 landed. The capability stays off by default in every
shipped build; the signed-out blurb lands with Sign up and Sign in
ABSENT until 3a-3 (Q-C9). Help and the guide are unchanged (commit 6).

**A1–A10 as amended.** A1: `syncHooks.start()` awaits the bit, then
fires `import('./runtime.svelte')` without awaiting (destructured, so
knip follows it). A2: the pill reaches the title bar through
`capabilities.pill`, set by the runtime; the runtime receives the store
as an argument, so the boundary lists don't move. One deviation from
A2's sketch: the pill takes no `onsettings` prop — it asks through
`ui.openSettings`, so it can never bypass the modal guard. A3: the pill
renders nothing without a synced book, or with the worker off and
nothing bound; `sync-capability.spec.ts` and `Titlebar.test.ts` say
this now. A4: Sync strings live in `src/lib/sync/i18n/{en,id}.json`
with `ts()` (the AI precedent) — a recorded deviation from appendix C's
"Who drafts" paragraph, which names `src/lib/i18n/{en,id}.json` as the
one set (not from D4.4). A5: every Sync sheet opens inside the Settings
chunk (no new `ui.*` modal flag); 3a-1 opens no sheet. A6: `portal` and
`sheetKeys` are copied to `src/lib/components/ui/sheet.ts`; the AI copy
stays until a commit pays the Windows build anyway. A7: `ui.openSettings`
opens-or-switches and never toggles (S1); Settings' focus fallback is
the opener, else the pill (via the ui store, never a selector, so the
bundle markers stay exact), else the gear. A8 is 3a-4's (M15 replaces
it with a real banner row). A9: `status.svelte.ts` is the one reader
(one `sync_status` after the subscribe; a read older than the newest
event is dropped, S4), with `derive.ts` beside it and exhaustive
`Record`s over both kind enums. A10 with M13's mapping: `hidden` on
`visibilitychange` to hidden, `open` on the wake, `close` from inside
the app's own close path (an `onAppClose` hook that runs after the
save, before the destroy — a second `onCloseRequested` listener would
destroy the window mid-save; plus `pagehide`, once per page lifetime,
so the mock path stays testable), `scene_switch` on a scene change, and
`sync_focus` on focus; window events send regardless of the book,
`scene_switch` only with a synced book open.

**D2.3 slot rule.** The pill is a `<button data-testid="sync-state">`
with the save state's dot grammar, the existing tokens and type scale,
and a breath on its own class (never `pulse`) over the app's `breathe`
keyframes (moved to `motion.css`, same rhythm), gated on
`prefers-reduced-motion` in its own CSS. It truncates (`max-width`
280 px, ellipsis, flex shrink) with the full sentence in
`aria-describedby` (and `title` as a supplement, never alone); the hit
area stays 24 px high. Announcements fire only into or out of a problem
state (asks assertively); "Syncing…" shows past a 1.5 s round — the
store's one `sync.syncingDelay` timer matures it for the pill and the
page together — and the status line never changes across an ordinary
round. Shu only where writing can't leave the device (in the light
theme the bad line takes a breath more ink, for 4.5:1 on the title
bar). D2.3's `sync-ago` spelling is a recorded deviation: the timer is
`sync.ago` (dotted, held by default in mock builds).

**The riders 3a-1 reads (3a-0's).** R1 the hourly rechecks; R2
`limits_now`, `offline`, `state_error`, `node_id`; R3 `deleted_on`; R4
`kit_saved_day`; R5 `keys_wait` and `bound`; R8 the keychain probe
(`keychain_ok`). R6 (`sync_strength`, `sync_kit_save`) rides 3a-3; R7
(`sync_root_check`) rides 3b. No `pending` field: counts run only from
`first_sync.n` and `bulk_delete.n` (Q-C3), and an ordinary round shows
bare "Syncing…".

**The pill matrix (M8, frozen).** 426; a standing ask; 401 (the deleted
variant keeps the 401 pill); held; 402; 410; the day budget;
`state_not_saved`; no-resend; offline; quota full; keys waiting, by
reason (a deliberate sign-out reads the plain neutral tone, never shu,
and announces nothing); syncing past the delay; synced with the
"except" rule, which counts the standing round rows too, so V's "same
on every device" sentence never shows beside one. Readings
pinned in `derive.test.ts`: the "ask or pause" arm is an ask object or
the wrong-folder pause (the only pause with no ask object), so answered
first-sync and bulk pauses fall through to the counted "Syncing…"; the
offline arm reads the worker's flag only (`edge_paused` feeds it, never
stands in for it); `run.off` renders "Sync off" for another window and
an unlockable disk, and nothing for `not_started` (no launch flash)
and `keys_unavailable` (Q-U2 dropped its copy); a round younger than
the delay reads as settled; `last_settled: null` reads "just now"; a
waiting vault with no reason falls through (the contract always sets
one). The offline pill's sentence is CB1-08's; the page's offline screen
is C#19's, which covers the edge case and no network alike. Near-cap is
a row, never the pill. The page's status line shows only while no stop
section carries the sentence (synced, syncing, or ask).

**The stops (D2.8), each with its done-when.** 426, 401 (with the deleted
variant), 402, held, 410, the day budget (local `{time}`), the edge
screen, `state_not_saved` (the `{error}` word), and no-resend each have
their screen; Retry rides only 410, the day budget, and the unsaved
state (busy with its line until the next snapshot, else the 5 s bound,
announced politely through a region mounted from the start; busy is
`aria-disabled`, never `disabled`, so the focus stays). Rows navigate
through the binder, so the selection follows; a trashed or non-doc id
takes the no-action form.
Closes later: the 401 form in 3a-3 (`sync-signin.spec.ts`), 402's
Subscribe and Redeem in 3a-2 (`sync-billing.spec.ts`), the report
offers on the 410 screen, the day-budget screen, the `failed_apply`
row, and the `unopenable` row in 3a-4 (`sync-report.spec.ts`). Known
limit (M6): a 401 with no cached `delete_on` after a true remote delete
reads the ordinary screen — recorded, not silent.

**M10 action table (kind → line → actions → calls).** Key rows navigate
to the scene by `node_id` where one resolves; a null id takes the
no-action form. `held_rewrite` / `held_rewrite_own`: their line →
Review the file (the scene, at its start — the editor shows the body,
not frontmatter, so the `id:` line itself is never in view to land on;
recorded deviation) + Retry sync (`sync_retry`). `broken_local` /
`unparseable`: their line → Review the file. `unsafe_name`,
`case_twins` (one name only — the other never crosses — so the row
always reads the no-name twins line; needs the user), `renamed_to_free`,
`case_folder` (recorded deviation: the scene, not the folder),
`locked_path`, `unreadable_file`, the five
wait-behinds, `unplaced` / `deferred` / `shadowed`, `unopenable`,
`blob_parked`, key `failed_apply`: their lines → Open the file, plus
Retry sync for the wait-behinds, the unplaced three, and `failed_apply`.
`folder_merge`: its line → Open the file where an id resolves.
`needs_update`: V's pair → the download text (plain selectable
`Get the new Kalem: https://kalem.ink`). `stash_to_kept`: its line, no
action (the scene is gone from the book). Quota and near-cap: their
rows, no action yet (Subscribe/Redeem in 3a-2). Round rows take the
no-name form (round notices carry no name): round `failed_apply` →
Retry sync; round `writes_parked413` → line only; `reads_parked_update`
→ the download text. `repaired_from_vault` toasts once per standing
with a "Show me" action into Settings › Sync, never a row. Log-only,
sheet, and first-sync-line kinds render nothing
(the sheets are commit 4's). Every link-looking control is a `<button>`;
the Settings trap holds no `a[href]`.

**Commit 4 inherits (M14).** A standing ask with Settings closed shows
the pill line with one assertive announcement; the sheet appears when
Settings › Sync opens. Esc on the join sheet answers `cancel`.
`reopen` and `ready` go through the project store, which secures open
buffers first. The join sheet gains "Files that are only in Sync are
added here. Kalem asks before changing any file that differs."

**Copy notes.** "What clears this" renders as the CB1-25 label plus a
reason key per stop (split mechanically on the approved label).
No-name rows read the Q-U8 lines (2026-11-18): "A file" at the start of
a sentence, "a file" mid-sentence, the twins line "Two files differ…",
"sebuah file" in Indonesian — no quotes. The `case_folder` Indonesian
ships appendix B's approved Carbon line verbatim, including "nggak".
Q-U7's pill reads "Sync needs payment" / "Sync perlu pembayaran" (the
batch-1 final's Indonesian wins over the earlier "butuh" draft).
C#13, C#14, C#21 and C#24 read appendix C verbatim (the header rule:
APPROVED rows keep their appendix C Indonesian, over the batch
table's redrafts). Q-U6's two fixes are in (`Riwayat`, storage-full
`Sync`). No interim copy remains: all 26 Indonesian keys and the 16
no-name English lines are pinned in `i18n.test.ts`.

**3a-2 fix round.** `sync.signout.keysLeftClause` is CB2-46's own
Indonesian with its first clause removed, as CB2-46's stacking rule
allows ("Both false: CB2-45's text first, then …"), so it stays as
written — no new copy, no change.

**3a-3 build record (the account flows; uncommitted).** R6 rides here:
`sync_strength(login, password)` answers `{score 0–4, strong}` over
the engine's scorer with no lane and no request (the score crosses as
a number, so `zxcvbn`'s type is never named — claim 4 holds without an
engine edit); `sync_kit_save(path)` has the lane write the paper's
text to the chosen path, so the key never crosses a second time
(`invalid` for a non-file path, with no kit waiting, or under a keys
hold; `io` for a keychain or write failure; saving never confirms).
The kit file's text is the paper's heading and two labeled lines
(CB3-38, CB3-40 verbatim), English only — the lane holds no UI
locale. The S7 params check now skips the `pub async fn` prefix (its
old slice swallowed `sync_strength`'s first parameter), and
contract.md's busy line is corrected: `sync_account_delete` refuses
under a hold too, as `books.rs` does. `SYNC_COMMANDS` reads 41; the
redaction allowlist gains `path`; the strength table
(`src/dev/sync-strength.json`, regen by hand) pins the mock's meter
walks to the real scorer's verdicts.

The web half: the sign-up and recovery reducers (`flows/signup.ts`,
`flows/recover.ts`) are pure and tested over every reply arm and
rejection; the shared new-password box offers five words by default
with New words, Write your own, Show/Hide, the meter (0–1 too easy,
2–3 getting there, 4 strong enough), and the no-reset warning on all
three new passwords. `PasswordSheet` serves rotate, change (with the
sign-out-others check), and delete (the shu action); `KeysSheet`
answers the hold (Esc and the scrim wait — the hold needs an answer);
`DeviceLimitSheet` replaces with one id and no second password. The
signed-in page renders a pending kit as the gate (paper, warning,
type the requested group and press Enter, Save/Print); sign-out and remove-this jump to
it; the restart re-offer toasts sticky with Show the kit and
re-raises on every Settings close with a kit pending. The number
login is minted client-side, shown spaced, and sent stripped
(CONTRACT §3.1). A `busy` rejection names the hold (CB3-37) only
while the page's own hold flag stands, else the passing line
(CB3-79). Print is `window.print()` with a paper-only stylesheet,
hidden on Linux. Copy: batch 3 as approved (Q-U9), all pinned; the
sheet Show/Hide and the submit labels reuse
approved words. Help and the guide: unchanged, commit 6 (sync-e4.md
§6).

**3a-3 fix round (uncommitted).** The strength check fails closed: a
blank new password never passes in any reducer, an unscored one refuses
with the meter's line (CB3-12) after one retry, and `sync_kit_save`
writes through `<path>.kalem-tmp` and a rename with mode 0600 on unix,
refusing a special file without ever opening it (so a FIFO can never
block the lane) and leaving the old file intact on failure. The
challenge finish runs only when its poll answer moved the reducer to
it; the poll stops at unmount; the keys hold's sheet lives at the Sync
page root, so a hold raised after its flow unmounted still shows its
sheet on reopen. A reaped sign-up or recovery hold reads the orphaned
line (CB3-35); delete warns (CB3-64) while the view is unknown.
Deviation: password change still scores without the login (the login
never reaches the web side, D2.1, and scoring it needs Rust outside
R6 — the ruling is pending), so the login-aware rule does not apply to
that one entry. No new copy; the save dialog names no file. Help and
the guide: unchanged, commit 6 (sync-e4.md §6).

**3a-3 security follow-up (uncommitted).** Rust enforces the password
rule the web meter only displayed: `signup_finish`, `recover_finish`,
and `password_change` refuse a blank or login-weak password as
`too_weak` before any derivation or request (the challenge and the
ticket survive; current-password paths stay ungated). The engine
scores the pinned NFC text Argon2 reads. Sign-up and recovery show
CB3-12 on the arm; password change, which scores against the keychain
login the page never learns, shows CB3-88. The kit save refuses link
targets without following them and holds its text wiped on drop; the
paper carries the cloud-folder warning (CB3-89). Owed, per the
security ruling (Fable refereeing Carbon, 3a-3): the Rust-owned save
dialog (`sync_kit_save` takes no path), hiding Save on Android until
that picker exists, input `maxlength`, edge-whitespace refusal, the
Indonesian word list, and U+00A0 inside passphrases. Help and the
guide: unchanged, commit 6 (sync-e4.md §6).

**3a-4 build record (service notices and Report).** Settings loads the
notice list for a signed-in account. Each row shows both calendar days.
Read more passes only the notice id to Rust. Dismiss removes the row
immediately and restores it if the write fails. The runtime reads the
list on sign-in and window focus (S5) and shows the banner below the
title bar beside the docked AI panel (M15, Q-C7). The notice timer
ends busy feedback while the account lane finishes the request.
Change notices stay until dismissed. Urgent notices can be hidden for
the launch and expire when their effective day starts in the local zone.
Focus and visibility changes update that day and re-arm the midnight
timer. Focus mode hides the row.

M10's 410, day-budget, failed-apply, and unopenable homes share the
Report button. Closing Report reopens Settings › Sync and focuses the
offer, or the Sync heading if the offer has cleared. Sync details in
reports move to E7 with the filing; the server drops unknown details
keys (Amendment 1). Q-U14 supplies the same browser-refusal line for all four openers.
The notice opener keeps a separate line for the `unknown` arm (M16).

The bilingual walks check the notice and report controls with axe.
Review shots 183–198 use mock seeds. Help and the guide: unchanged,
commit 6 (sync-e4.md §6).

**3b build record (Books).** R7 adds one feature-gated, local
`sync_root_check` command. It classifies the existing History detector's
markers and OS roots on the supplied and resolved paths, plus whole ancestor
folder names for the warning. The
tool comes back as an enum. The check starts no worker and writes nothing.
The argument table, generated types, and mock share the command.

Settings shows the open book from the current project and snapshot. The other
rows distinguish off, bound, absent, and unreadable. A partial list keeps the
rows it received and offers Try again. Offline keeps the open row and displays
the connection line. The quota row links to Books beside Subscribe and Redeem.
Turn on checks the folder first, then asks about the manuscript scene count
once per book on this device. Switching has its own confirmation. A join
appears in Settings and announces in the pill even before the book has a
vault on this device. Escape sends `cancel`. A join or a ready download
goes through the project store with discarding disabled. If a buffer cannot
be saved or backed up, Books shows the editor’s refusal and Try again repeats
the safe open. The empty-folder download is the 3b walk.
Comparing an existing copy after joining remains commit 4 (Q-C9).

Turn off and Stop syncing on this device share a confirmation and send the
chosen row's own root. Delete sends the opaque handle and a redacted
password through the shared PasswordSheet. The delete and stop sheets use
the local-copy assurance only for the open book. `SyncBook.here` is a
binding path and can survive a moved or deleted folder. The current wire
has no presence check for a closed book. For Delete with a binding and
unverified folder, the sheet gives the approved neutral consequence
and password explanation and uses the shorter result line. Q-U16 also
supplies the neutral Stop explanation for that folder.

R9 puts a finished-job count beside each enable and fetch lane’s terminal
state, so it survives the worker’s coalescing. The worker session identifies
which counts are comparable. Books releases its guard when an enqueue is
refused or the worker goes off, and shows the existing failure line.
The Books job store serializes
actions, checks the account and project session, and keeps listening after
the busy line times out. The list and remove reply use the
same I/O error kind for connection and local failures, so the UI cannot
reliably tell them apart. A cancelled root or upload confirmation sends
no command. A successful reopen or download opens as soon as its outcome lands, even
when Settings is closed. A failure or elsewhere stays visible on returning
to Books while the same account and project are active. A standing join is
scoped to the project session that raised it. The pill hides a stale join ask.
The worker clears the join ask when its book closes. It mints an opaque
handle for each discovery, and only an answer with the standing handle can
join its vault. On a complete list, an unbound open copy matches a unique
readable row with the same project ID and no local binding. The identity
survives reopen and restart.
The Books confirmations use the shared portal and
focus trap with `role="dialog"`. The existing `ui.confirm` surface uses
`alertdialog`. Quiet button and sheet styles follow adjacent Sync sections. The Billing section's top border separates it from the last device row.

The CB4-to-key inventory is pinned in `src/lib/sync/i18n.test.ts`. CB4-54
reuses CB4-44 as directed in the copy table. CB4-17's approved Indonesian
uses *Sinkron* as a verb. Q-U15 checks the switches in the Sync subtree
and the mock with TypeScript and an AST test. Review shots 199–204 cover
the Books section and sheets. Help and the guide: unchanged, commit 6
(sync-e4.md §6).

**4a-1 coverage owed.** Add a separate seeded simulator sweep that
uses Use the synced copy and Use this copy and exercises staged
replacements and protection refusals. The baseline grid answers
first-sync questions with Keep both. A focused simulator test injects a
protection refusal and checks that it preserves consent. The simulator
does not model filesystem permission and sync failures for conflict copies.

**4a-1 first-sync question owed.** In both shifted seed 364 cells,
the joiner already holds the exact version of scene1 that the vault
presents in a same-name pair. An external ID break left a temporary ID
on disk. The original scene's ID and both local edits now survive on its
vault key, and Keep both still asks about the pair before that repair.
Decide whether a joiner that already holds the compared vault version
needs that question.

**4a-3 conflicts and the open warning.** The backend now exposes
open-scoped conflict lists, arrivals, and guarded choices. Each choice
checks the compared bytes and destination. Replacements save the prior
bytes to recovery when History cannot prove it holds them. A persisted
resolution can resume cleanup after restart. The open warning uses
the binding seen when the project opened. Turning Sync on during that
open leaves the captured binding intact.

The review fixes restore M3 folder text merges and allow a fresh M3
choice after an interrupted rename. The legacy reply carries the
written body and the current tree while cleanup is pending. The
conflict list can refresh at the same sequence. Rust tests exercise
the stored copies, provenance and retry paths. The guarded compare
screen, arrival toast, and open warning presentation remain 4b work.

## Appendix B. The notice inventory

Every kind commit 1c defines, and where it lands (as built in 1c:
`RoundKind` and `KeyKind`, each with an exhaustive `home()`; `OldCopy`
and `FailedApply` sit in both enums, since the planner emits the old
copy and the S552 park keyed, and the engine's pause text is spelled
"Sync paused"), log only, row
(Settings › Sync › "Files needing attention"), toast, or sheet. `V`
marks the approved voice verbatim; † marks a new string for the
U-E4-8 batch. `<file>` is the local entry's name. The checker keeps
matching `text`; the grid must not move.

**Round kinds** (`Status.notices`; engine texts from `engine.rs`):

| Kind (engine text) | Home | EN | ID | Action |
|---|---|---|---|---|
| `StaleVersion` ("a version proved stale"), `OldCopy` ("the storage served an old copy"), `Fetch412` ("a 412-key fetched as missing"), `KeyMissedFetch` ("a key missed its fetch"), `FileStaleRescan` ("a file went stale twice, rescanning") | log only | — (V: retries, stale versions, and rescans are log only) | — | none; a minute of failed retries turns the pill to Offline |
| `LostWriteResend` ("a write was lost, resending it"), `PushFailedRetry` ("a push failed, retrying it"), `ApplyFailedRetry` ("an apply failed, retrying it") | log only | — (V, as above) | — | none, as above |
| `SealFailed` ("sealing failed, dropping the push") | log only | — (V, as above) | — | none, as above |
| `FailedApply` (the persistent apply failure) | row | "Kalem couldn't apply a change to "<file>". Kalem keeps trying."† | ""<file>" belum bisa diperbarui Kalem. Kalem terus mencoba."† | Retry; the problem-report offer |
| `EdgePaused` ("sync paused") | pill | Offline: V's pair (D2.8) | V's pair | none (D2.8) |
| `WritesParked413` ("writes parked until they fit") | row | ""<file>" is bigger than this plan allows, so it stays on this device."† | ""<file>" lebih besar dari batas paket ini, jadi hanya masih di perangkat ini."† | Subscribe / Redeem (D2.4) |
| `ReadsParkedUpdate` ("reads paused/parked until the app updates") | row + pill (D2.8) | V's update-needed pair | V's pair | the download link |
| `RelistPause` (the 410 pause) | pill + screen (D2.8) | D2.8's 410 row (no "relist" word) | D2.8's 410 row | Retry; the problem-report offer |

**Key kinds** (`Status.key_notices`; engine texts from `plan.rs`):

| Kind (engine text) | Home | EN | ID | Action |
|---|---|---|---|---|
| `HeldRewrite` ("another program rewrote the id line" — external origin, T1) | row | ""<file>"'s id line was rewritten outside Kalem. Edit the file in Kalem, or Retry, to sync it."† | "Baris id "<file>" ditulis ulang di luar Kalem. Ubah file-nya di Kalem, atau Retry, supaya tersinkron."† | "Review the file" (opens it at the `id:` line); "Retry sync" |
| `HeldRewriteOwn` (same, Kalem origin — DQ-B34/B39 settled) | row | ""<file>"'s id line changed in Kalem. Edit the file, or Retry, to sync it."† | "Baris id "<file>" berubah di Kalem. Ubah file-nya, atau Retry, supaya tersinkron."† | same |
| `BrokenLocal` ("a broken edit stays local"), `Unparseable` | row | V's broken-frontmatter pair | V's pair | "Show me" (opens the file) |
| `RepairedFromVault` ("a broken file was repaired from the vault") | toast once | ""<file>" was repaired from the synced copy."† | ""<file>" diperbaiki dari salinan yang tersinkron."† | none |
| `UnsafeName` | row | V's unusable-name pair | V's pair | none (rename it) |
| `CaseTwins` (U8 case twins) | row | ""<a>" and "<b>" differ only in capital letters. One stays on this device until it is renamed."† | ""<a>" dan "<b>" cuma beda huruf besar-kecil. Satunya hanya masih di perangkat ini sampai diganti namanya."† | none (rename one) |
| `FolderMerge` ("a folder claim merged into the taken fold") | row | "Two folders with the same name were merged into one spelling."† | "Dua folder dengan nama yang sama digabung ke satu ejaan."† | none |
| `RenamedToFree` ("renamed to a free name before its claim" — the `-2` rename) | row | ""<file>" got a numbered name because another file took its name."† | ""<file>" dapat nama bernomor karena namanya dipakai file lain."† | none |
| `CaseFolder` ("a folder differs from another only by capitals": S147's hold, an out-of-scope file under a case variant of a scope folder; added after the U-E4-8 batch) | row | ""<file>" is in a folder whose name differs from another only by capital letters, so it can't sync. Move it into the other folder, or rename this one."† (approved, user 2026-11-14) | "“<file>” ada di folder yang namanya hanya beda huruf besar-kecil dengan folder lain, jadi nggak bisa tersinkron. Pindahkan file ini ke folder satunya, atau ganti nama folder ini."† (Carbon; approved, user 2026-11-14) | "Show me" (opens the folder) |
| `HeldNormaliser` (the repetition hold, U-E4-6) | row | ""<file>" keeps changing outside Kalem, so Kalem holds it here. Edit it in Kalem, or tap Retry, to sync it."† | ""<file>" berubah terus di luar Kalem, jadi Kalem menahannya di sini. Ubah di Kalem, atau ketuk Retry, supaya tersinkron."† | "Retry sync" |
| `LockedPath` (E2 §7's locked path) | row | ""<file>" is locked by another program. Kalem tries again when it changes."† | ""<file>" dikunci program lain. Kalem mencoba lagi begitu berubah."† | none |
| `UnreadableFile` ("an unreadable file waits") | row | "Kalem can't read "<file>", so it waits."† | "Kalem tidak bisa membaca "<file>", jadi menunggu."† | none |
| `FrozenBehindHeld` ("the key is frozen behind a held name"), `OccupiedTarget` ("a target is occupied"), `ClaimWaitsHeld` ("a claim waits behind a held key"), `MergeWaitsHeld` ("a merge waits behind a held key"), `RenameWaitsHeld` ("a rename waits behind a held file") | row | ""<file>" waits behind another file Kalem is holding."† | ""<file>" menunggu di belakang file lain yang sedang ditahan Kalem."† | "Retry sync" |
| `Unplaced`, `Deferred`, `Shadowed` | row | ""<file>" needs attention before it can sync."† | ""<file>" perlu diperhatikan sebelum bisa tersinkron."† | open the file; "Retry sync" |
| `NeedsUpdate` ("Update Kalem": R1's newer-format hold on one key) | row | V's update-needed pair | V's pair | the download link |
| `Unopenable` ("the object cannot be opened", "the object failed the receive check") | row | "Kalem couldn't open "<file>" from the synced copy, so your copy stays as it is."† | "Kalem tidak bisa membuka "<file>" dari salinan yang tersinkron, jadi salinanmu tetap seperti semula."† | the problem-report offer |
| `BlobParked` ("its blob is parked until it fits") | row | ""<file>" is bigger than this plan allows, so it stays on this device."† | ""<file>" lebih besar dari batas paket ini, jadi hanya masih di perangkat ini."† | Subscribe / Redeem (D2.4) |
| `ParkedSendsNothing` ("a parked key sends nothing") | log only | — (nothing was lost; the parked rows above carry the file) | — | none |
| `DifferentBook` ("this is a different book") | sheet (D2.7) | V's wrong-folder pair | V's pair | Sync it as a separate book / Cancel |
| `RemoteLostObject` ("the remote lost an object"), `KeptFileWaitsBytes` ("a kept file waits for its bytes") | sheet (D2.7) | D2.7's missing-object sheet | D2.7's sheet | Upload it again / Stop asking |
| `StashToKept` ("a stash moved to kept") | row | V's kept-not-deleted pair | V's pair | none |
| `EditBeatDelete` ("an edit beat a delete"), `KeptOverDelete` ("kept over a delete"), `KeptOursCopy` ("kept ours with theirs as a copy"), `KeptSynced` ("kept the synced file"), `KeptOldId` ("kept the old id") | log only | — (nothing was lost; copies are in Conflicts) | — | none |
| Waiting kinds (`ClaimWaitsLayout` "a pair waits for layout", `RenameWaitsKey` "a rename waits for its new key", `MergeWaitsBytes` "a merge waits for the winner's/loser's bytes", `MergeWaitsParked` "a merge waits behind a parked key", `DeleteWaitsBehind` "a delete waits behind {unknown}", `ContradictedWaitsFetch` "a contradicted key waits for the fetch", `StashHome` "a stashed file is on its way home", `PlacedAfterGrace` "placed after the grace", `IdentJoined` "one ident joined one file", `UploadedAgain` "the missing file is uploaded again") | log only | — (each clears by itself within rounds) | — | none |
| `FirstSyncInfo` ("first sync kept both / took this copy / took the synced copy", "first sync asks") | the first-sync sheet's result line (D2.7) | per choice | per choice | none |

**Account signals** (appendix to D2.4/D2.8, not engine kinds):

| Signal | Home | EN | ID | Action |
|---|---|---|---|---|
| quota (`quota_storage`, `quota_objects`) | account block + pill (D2.8) | V's storage-full pair | V's pair | Subscribe / Redeem / delete / wait |
| near-cap hold | row | "Sync storage is almost full. Your writing is safe on this device."† | "Tempat penyimpanan sinkron hampir penuh. Tulisanmu aman di perangkat ini."† | Subscribe / Redeem |
| service notices | banner / Notices list | the file's own title + body (C §3.7) | the file's own | `sync_notice_open(id)` |
| sync-root at open | toast once per project per launch | "This folder also syncs with <tool>."† (D2.6) | "Folder ini juga tersinkron dengan <tool>."† | "Don't warn again" |
| conflict copy arrival | classed toast (D2.5) | V's conflict pair / row only | V's pair / row only | Compare |

## Appendix C. Naming and the Indonesian strings

**Naming rule (user, 2026-11-12).** "Sync" is the product's name (Kalem
Sync, the paid service) and stays untranslated wherever it names the
feature, in both languages: "Sync mati", "Sync ditahan", Settings › Sync.
Indonesian verbs describe the action: tersinkron, menyinkronkan
("Tersinkron. Bukumu sama di semua perangkat.", from the approved voice).
History is an ordinary app feature and is translated: the Indonesian UI
already calls it "Riwayat" (`src/lib/i18n/id.json`: `view.history`), so no
Indonesian string says "History".

**Who drafts the Indonesian.** Gemini 4 Carbon (medium), run headless
through `agy -p` with the English only plus this rule (user, 2026-11-12:
its Indonesian reads most natural). Desktop and Android share
`src/lib/i18n/{en,id}.json`, so one set serves both. Claude checks meaning
and flags slips to the user; the user reviews the batch before commit 3a
(U-E4-8).

**The new strings (†), Carbon's draft with the naming rule applied.**
Three lines Carbon left as "sinkronisasi" are set to the rule here
(18, 19, 25: "Jatah Sync", "Layanan Sync", "kata sandi Sync-mu").
Lines 16 and 25 have their new English ("check it against the
server"; "unlock your synced books on this device"), and Carbon redid
their Indonesian.

**Approved (user, 2026-11-13).** The user approved the Indonesian lines as
they stand here, including the new 16 and 25 ("a bit long, but they're
notices, so fine"). Commit 3a takes them as written; U-E4-8 is answered. Where a body table above
quotes an older Indonesian line (before the naming rule, e.g. "Sinkron
dijeda"), this appendix wins.

| # | English | Indonesian (Carbon, rule applied) |
|---|---|---|
| 1 | If you lose this kit, it can't be remade. | Kalau kit ini hilang, tidak bisa dibuat ulang. (until v0.10; superseded by Make a new kit) |
| 3 | Sync off | Sync nonaktif |
| 4 | This folder already syncs with <tool>. Two syncs on one folder fight over the same files. | Folder ini sudah disinkronkan dengan <tool>. Dua sinkronisasi di satu folder akan berebut file yang sama. |
| 5 | Kalem takes a History checkpoint first, so nothing is lost. | Kalem menyimpan titik Riwayat lebih dulu, jadi tidak ada yang hilang. |
| 6 | History is off, so Kalem keeps both. | Riwayat tidak aktif, jadi Kalem menyimpan keduanya. |
| 7 | <m> files are too big for History, so Kalem keeps both. | <m> file terlalu besar untuk Riwayat, jadi Kalem menyimpan keduanya. |
| 8 | Update Kalem to keep syncing | Perbarui Kalem untuk terus menyinkronkan |
| 9 | This Kalem is too old for Sync | Versi Kalem ini terlalu lama untuk Sync |
| 10 | Sign in again to keep syncing | Masuk lagi untuk terus menyinkronkan |
| 11 | Your files on this device still work | File kamu di perangkat ini tetap bisa dipakai |
| 12 | This account was deleted on <day>. The files on this device are untouched. | Akun ini dihapus pada <day>. File di perangkat ini tetap utuh. |
| 13 | Sync is on hold | Sync sedang ditahan |
| 14 | Kalem put this account on hold. Write to hello@kalem.ink to clear it. | Kalem menahan sementara akun ini. Kirim email ke hello@kalem.ink untuk menyelesaikannya. |
| 15 | Sync paused for this book | Sync dijeda untuk buku ini |
| 16 | Kalem paused this book to check it against the server. | Kalem menjeda sinkronisasi buku ini sebentar untuk mencocokkannya dengan server. |
| 17 | Sync pauses until midnight | Sync dijeda sampai tengah malam |
| 18 | Today's sync budget is spent. Kalem continues at <local time>. | Jatah Sync hari ini sudah habis. Kalem lanjut lagi pukul <local time>. |
| 19 | Kalem's sync service isn't answering. Kalem keeps trying; your writing is saved here. | Layanan Sync Kalem belum merespons. Kalem terus mencoba; tulisanmu tetap tersimpan di sini. |
| 20 | Sync can't save its files | Sync tidak bisa menyimpan filenya |
| 21 | Sync can't save its own files (<error>). Nothing uploads until it can. | Sync tidak bisa menyimpan filenya sendiri (<error>). Tidak ada yang diunggah sampai bisa menyimpan lagi. |
| 22 | Sync needs an update for this book | Sync butuh pembaruan Kalem untuk buku ini |
| 23 | Deletes the synced copy; the folder on this device stays | Menghapus salinan yang disinkronkan; folder di perangkat ini tetap ada |
| 24 | This book syncs with another account. Sync it with this one? It uploads again. | Buku ini disinkronkan dengan akun lain. Sinkronkan dengan akun ini? Buku akan diunggah ulang. |
| 25 | Kalem needs your Sync password to unlock your synced books on this device. | Kalem perlu kata sandi Sync-mu untuk membuka kunci buku-buku yang kamu sinkronkan di perangkat ini. |
| 26 | Asked at each start | Ditanyakan setiap kali dibuka |

The approved voice's own strings (status lines and notices of
2026-11-09) keep their Indonesian; where they say "sinkron" as a name,
commit 6's pass applies the rule.
