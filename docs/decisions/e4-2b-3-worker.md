# E4 2b-3: the sync worker

Commit `6deddd3` on `main` (built on branch `e4-2b`). Goal: one worker
thread per profile (`docs/sync-e4.md` D1.1), with start, close, cancel,
and the snapshot.

## What was decided

The worker builds all of its state inside the thread, because `Driver`
is `!Send` (Fable M3). It owns the drivers, the account context (the
governor plus a door factory for `Http` and `Live`, rebuilt after any
cancel), and the device-file owner. It idles on
`recv_timeout(min(next wake, a Live tick))`, and `FolderLocal`'s hooks
wake it after they queue an edit (M9). It handles Open, Close, Hint,
Focus, Retry (through the driver, never the governor directly), Answer,
and Shutdown. It reserves today's block before each request, the keys
read included (M6). It builds the snapshot outside its mutex, swaps it
in under it, and emits `SYNC_STATUS` debounced at 500 ms through a
closure, never an `AppHandle`. It reads the lane again before every
remote op, runs the op at a fresh clock reading, and during a close runs
no live step and no vaults poll. A panic publishes Sync off, and the
slot respawns the worker.

Start (M4): `app_capabilities`, `project_open`, and every `sync_*`
command start the worker when none runs. The start only spawns the
thread; the lock, the keychain, and the store read on it. The profile's
lock is `File::try_lock`, held for the process and handed back between
workers, retried at 1, 2, 4, and 8 s, then on focus. A second instance
shows `other_window`. A filesystem without locks fails closed. No worker
starts while a quit still waits for one, so the process lock never
splits.

Close (M2, D1.2, D1.5): under the app lock, the swap is the only work.
Off every lock, in `spawn_blocking`, whoever took the old book drains it
within 5 s: the driver steps until it waits or the deadline passes, and
starts no op after it. Then the old book closes, and only then does the
next book open. A same-root reopen drains before it reads the state, and
its close skips a second drain. The scan and `sync_read` check
`is_open`, again inside the hold before the reconcile, and send nothing
on a closed book. Quit's bound is 12 s: it cancels the door at once only
while the live channel connects, and during routine reads it lets them
end and drains. Exit and the updater wait for every close in progress,
at most 15 s past their own, with no lock held, in every build, since
closes now run off the app lock. L9 closes for a remote op; a large
local op still holds the history lock until it ends, and the
known-issues row says so.

Also: hints resolve by node id; Retry and focus are wired with E3 §8's
per-action fan-out from the live channel; `covered` and `uncovered`
compute only while a first-sync question stands, from a cheap History-on
read and fresh stats; the live channel resolves DNS on a bounded helper
thread, never doubled while one lookup stands (Q13), and checks the
cancel between the TCP connect and the handshakes.

The constants an agent would change: `CLOSE_BOUND` (5 s), `QUIT_BOUND`
(12 s), `LIVE_TICK` (2 s), `EMIT_AFTER` (500 ms), `LOCK_RETRIES` (1, 2,
4, 8 s), and `IDLE_CAP` (60 s) in `sync/worker.rs`;
`PENDING_CLOSE_WAIT` (15 s) in `commands/mod.rs`; the worker `Slot` on
`AppState.sync`.

## Alternatives rejected

- `Rc` to `Arc` conversion so state builds outside the thread: refused;
  building inside keeps `Driver` as is.
- Holding the app lock across the drain: refused as a deadlock; the swap
  is the only work under it.
- O_EXCL pid file for the lock (plan Q8): refused for std
  `File::try_lock`, with the empty file and the fail-closed rule. The
  plan recommended O_EXCL only because `fs2` would add a `Cargo.toml`
  build-path cost; Fable pointed at the std lock, which needs no new
  dependency.
- Cancelling the door at once during routine reads: refused; the reads
  end, then the drain runs, inside the 12 s bound.
- Driving, binding, enable, or fetch in this commit: deferred to 2b-4,
  so a hosted book reads "waiting for keys" until then.

## User calls

No new user Q in 2b-3. Plan questions settled by review: Q1 (handle home
and `close_project` path), Q2 (start from `app_capabilities`,
`project_open`, and every `sync_*` command, with a `None` handle
respawning), Q8 (`File::try_lock`, empty file, fail-closed), Q13 (the
resolver thread in `live.rs`, now), Q15 (settled for 2b-4's audit:
`exec` sends raw and is counted through `Driver::next` then
`Driver::finish`; `Driver::step` stays out of the hosted audit, and the
fetch-book GET is admitted by hand through `hand_get`). The split (2b-3
owns the worker, 2b-4 the binding) is the amendments' call.

## Invariants and pins

- The lanes never wait: pinned by the worker suite (lock and start race,
  keychain on the worker, hints, Retry, debounce, reserves, fan-out,
  cover rule, panic and respawn, cross-account opens), with each test
  red with its code neutered except the cancel check after the TCP
  connect, which loopback cannot reach. The two-start race test catches
  its race only when scheduling exposes it.
- Close drains within 5 s and quits within 12 s: pinned by three timing
  tests run alone (5 s close over a blocking fs seam, quit under a
  stalled handshake, edit-to-round latency with no hint):
  `timing_the_close_returns_within_its_bound_with_the_worker_stuck`,
  `timing_quit_under_a_stalled_handshake_joins_within_the_bound`, and
  `timing_an_edit_reaches_the_remote_one_push_delay_later` (all in
  `sync/worker_tests.rs`).
- Sign-in after a 401 stop works in one process; no op starts past the
  deadline; closed books send nothing. The same-root reopen whose open
  fails after the drain was latent at `6deddd3` (TODO); 2b-4 closed it,
  pinned by
  `a_same_root_reopen_that_fails_drives_the_open_book_again`
  (`commands/project.rs`).

## Unchecked

The debounce-through-closure shape, the DNS resolver thread, and the
cancel check between TCP connect and handshakes match the commit; the
function bodies were not re-read for this record.
