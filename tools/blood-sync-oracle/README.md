# Blood Sync Trace Checker (`tools/blood-sync-oracle`)

An independent, pure-`std` Blood (`0.0.28+`, evergreen — no `toolchain:` pin and zero external Blood dependencies) JSONL Sync trace checker.

Strictly isolated from `Cargo.toml`, `scripts/gate.sh`, `env_id`, and production crates.

> **Current producer scope:** Kalem's Rust Sync engine does not yet emit this JSONL trace format directly. Today this tool judges its own clean/mutant fixture suite and any manually supplied JSONL trace via `--check`. Wiring an optional Rust trace emitter is a separate future step; see the stop rule below.

## Usage

```bash
# Run Blood check, lint, unit tests (> 0 required), clean traces, and all mutant traces:
tools/blood-sync-oracle/run.sh

# Judge a specific JSONL trace file:
tools/blood-sync-oracle/run.sh --check /path/to/trace.jsonl
```

### Exit codes

- `0` — Blood check, lint, tests (`> 0`), clean trace(s), and all registered mutant traces passed on their exact named invariant IDs.
- `1` — Invariant violation, parse/grammar error, invalid CLI arguments, mutant escape, unregistered mutant fixture, or 0 executed tests.
- `2` — Advisory skip: Blood toolchain is not installed, `KALEM_BLOOD_BIN` points to a non-executable path, or `blood --version` fails (never fails Kalem).

## Verified Invariants

| Invariant ID | Contract |
| --- | --- |
| `L44_INCOMPLETE_REMOVE_RETIRE` | A `Remove` receipt retires only during a `Complete` scan, and a deleted path (or one with a pending `Remove` receipt) is never emitted via `outbound` (`send`) or `resend_live` without a new `user_write`. |
| `L44_INCOMPLETE_TOMB_ADOPT` | A missing file adopts a newer tombstone only during a `Complete` scan. |
| `L45_UNFLUSHED_OUTBOUND` | Every `(path, hash)` emitted in an `outbound` fact (`scanned`, `read`, `applied`, `stats_send`, `send`) or `resend_live` matches the latest durable `flush` for that path (rewrites/removals invalidate prior flush marks). |
| `L45_REFUSED_LEAK` | `not_now` withholds outbound facts and `resend_live` until `retry_ready` (preserved across `book_reopen`, cleared on `crash_cut`); `refused` latches outbound facts, `resend_live`, and `settle` until `book_reopen` (or `crash_cut`). |
| `L46_PRE_SETTLE_ACTIVATE_OR_BIND` | `discover_or_vault` requires a prior settled `sync_activate_begin`; `save_binding` requires the downloaded project file AND every enclosing folder in its chain to be durable (both parent-first and Kalem's child-first `flush_new_chain` order are valid). |
| `L47_UNPINNED_KEEP_DIR` | Every new directory in a `.kalem/kept/...` chain must be created and synced in its parent before `keep_move_in` (both parent-first and Kalem's child-first `mkdir_durable` order are valid; no cycles, max 64 hops). Re-creating any directory invalidates creation and durability evidence for it and its descendants. |
| `NO_LOST_EDIT` | Every user-written `(path, hash)` survives in live tree, conflict copy, history, or kept copy at every `settle` and at end-of-trace (EOF). A subsequent `user_write` on the same path supersedes an earlier `user_write` only when that earlier edit is still the current live hash; if a `live_overwrite` clobbered it first, the earlier edit must still survive in one of the four stores. |
| `TRACE_PARSE_ERROR` | Empty traces, mid-line truncated JSON, non-object lines, duplicate keys, unknown/extra fields, missing required fields (including explicit `parent`), control characters (`\t`, `\n`, `\r`), invalid paths, unknown ops, and malformed/nested scan transitions are rejected fail-closed. |

### `crash_cut` Semantics

- **Transient state cleared on `crash_cut`:** active scan (`ScanKind.None`), activation/settle authorization (`activate_begun`, `settled_for_activate`), in-memory withholding/refused latches (`not_now_withholding`, `refused_latched`), and created-but-unsynced entries in `keep_created_dirs`.
- **Durable state preserved across `crash_cut`:** `remove_receipts`, `deleted_paths`, `flushed_hash`, `download_durable_dirs`, `download_durable_projects`, `keep_durable_dirs`, `user_edits`, `live_hashes`, `conflict_copies`, `history_hashes`, and `kept_copies`.

## Evergreen Upgrade & Stop Rules

- **Evergreen rule:** `package.blood` omits `toolchain:` and depends only on `std`. Any Blood minor upgrade fix counts only when `run.sh` passes all clean traces, rejects every mutant fixture on its exact anchored invariant ID with zero unexpected IDs, and executes `> 0` Blood tests.
- **Stop rule:** If this checker catches nothing missed by the Rust Sync oracle across ~3 Blood upgrades or 1 Sync milestone (including after evaluating whether to wire a Rust trace emitter), retire `tools/blood-sync-oracle/` cleanly.
