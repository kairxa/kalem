# E4 2b-2: the sync lanes and the snapshot types

Commit `924d943` on `main` (built on branch `e4-2b`). Goal: the IPC
surface the worker in 2b-3 needs (`docs/sync-e4.md` D1.7 and Appendix
A), as stubs.

## What was decided

The `commands!` macro gains a third list, `sync:`. `SYNC_COMMANDS` holds
names only and builds in every build (Fable M5), because the gate's
types-clean step sees only the plain and `ai` runs. Four handler arms
cover the `ai` by `sync` combinations: a build without `sync` registers
no `sync_*` command and compiles none of `commands/sync.rs`. An
unconditional test writes `sync-commands.ts`, checks the `sync_` prefix
both ways, and refuses name clashes.

`commands/sync.rs` holds the 2b set, all async: `sync_status`,
`sync_hint`, `sync_focus`, `sync_retry`, `sync_answer`, `sync_enable`,
`sync_disable`, and `sync_fetch_book`. Until 2b-3 the snapshot reads
"Sync off, not started", and the event lane answers at once and does
nothing. Two shape choices: the scene-switch hint takes a node id, and
Rust finds the path; fetching a book takes an opaque book handle,
because the web view never holds an `rpid` (D1.9).

`core/sync_model.rs` holds the snapshot's mirror types, unconditional
and with no engine types: the run state; the stop, the notice code, and
the account placeholder (2c); the open book's vault status (stage, pause,
round notices and key notices by kind and home, counts, last settled,
book bytes, `state_not_saved`, the 410 flag, and the keys state); the
pending ask (first sync with `covered` and `uncovered`, bulk delete with
at most ten titles, the missing object, and the join question, each with
its id); and the fetch state. Conversions from the engine live in
`sync/snapshot.rs` as exhaustive matches with no wildcard arm, so a new
engine variant fails to compile. `contract.md` gains § Sync: the
commands with their lanes, the types, the event, and the account lane
marked as 2c.

## Alternatives rejected

- Annotating engine types for TS export (plan Q3): refused. The engine
  has no ts-rs dependency, and every exported type lives in src-tauri.
  The mirrors in `core/sync_model.rs` stay unconditional (M5), so
  types-clean sees them, and the exhaustive conversions in
  `sync/snapshot.rs` keep them in step. Separately, key notices carry no
  engine text, since it can name a path (an accepted deviation).
- A conditional `SYNC_COMMANDS`: refused, because types-clean would miss
  it in plain builds.
- Passing `rpid` to the page: refused; the book handle maps to an `rpid`
  only in Rust.
- One TS file for all types: refused; the repo keeps one file per type,
  and `ask` with `fetch` sit at the top level. Fields use snake_case, as
  every payload already does.

## User calls

No new user Q in 2b-2. The subagent's four questions were answered by
Claude during review (recorded in `e4-2b/plan-amendments.md`): with
History off, `covered: false` and `uncovered: 0`, stated in
`contract.md`; join answers `join` or `cancel`, showing the sealed
`k/project` title; while waiting for keys the vault status uses defaults
with `keys: waiting`; the `Record<symbol, never>` account placeholder
stands until 2c. Fable M5 (unconditional `SYNC_COMMANDS`) and Q3 (mirror
types) stand as reviewed. For Q4, 2b-2 added only the `SYNC_STATUS`
event const; the `onSyncStatus` wrapper landed in 2c-3.

## Invariants and pins

- The command set is exact: `the_sync_command_set_is_listed` in
  `commands/sync.rs` (named the_2b_command_set_is_listed at `924d943`,
  renamed in 2c-1) pins the macro's `sync:` list, and
  `export_sync_commands_ts` (`commands/mod.rs`) fails on a prefix or
  clash violation.
- Every engine `(AskId, Choice)` pair round-trips through the ask id to
  its answer. Each round and key kind lands on its own mirror; swapping
  two arms goes red, and a new engine variant fails to compile for lack
  of a wildcard.
- Clippy runs over all four feature sets, so each handler arm compiles.
  Built by a subagent, reviewed with its tests by Claude.

## Unchecked

The "at most ten titles" bulk-delete bound and the clippy feature-set
coverage match the commit; the Linux sets were not traced for this
record.
