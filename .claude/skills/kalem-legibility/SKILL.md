---
name: kalem-legibility
description: Apply Kalem's sync legibility rules when writing a sync build brief, changing or reviewing sync code, or updating an invariant or its source guard.
---

# Kalem sync legibility

For verification commands, including both engine feature suites, use [kalem-verify](../kalem-verify/SKILL.md).

- Give each invariant one enforcement point. Funnel callers through it and use shared predicates for the same decision. When a rule takes over an old special case, guard against reintroducing the old form.
- Name functions, fields, and states for what they guarantee at the point of use. Distinguish an observed version, an opened body, and a durable fact in the names.
- Keep files, functions, and branches within the size and complexity caps. Extract cohesive operations with names that make their inputs and effects clear.
- Pin observable decisions in tests, including the branch that used to fail. Plant a violation to confirm the new test rejects it. Keep cross-layer behaviour pinned through the normal entry points.
- Keep comments that record a decision or its rationale. Prefer a named test for decisions the suite can enforce and an ADR in `docs/decisions/` for durable context. Use [delete-comment](../delete-comment/SKILL.md) and `scripts/check-comments.py` when removing banned comments and lowering the comment ratchet.

## Add an invariant

1. Add one row in `REGISTRY` in [the source test](../../../scripts/check-sync-legibility.py). Give it an `I-...` ID, then list the guarded writes or calls and their owning file and function for each pattern. Use paths relative to the scanned source roots. Engine paths have no prefix. Use `crypto/` for `crates/kalem-sync-crypto/src/`, `app/` for `src-tauri/src/sync/`, and `core/` or `commands/` for the scanned app core and command paths. See `read_sources` and the core invariant lists for scope. Qualify ambiguous method names with their type, as in `engine.rs::Engine::new`. An owner `file::*` names every function in a file, so `("*", "!state/history.rs::*")` forbids a write inside one file only.
2. Add the forms the choke point replaced. Use a pattern with an empty owner list for a form that must disappear throughout the scan. The scan ignores comments and literals and matches across formatting changes. Use `mutations(field, methods)` to catch assignments, the specified mutating methods, and `std::mem::{take,replace,swap}`. Use a receiver-free field such as `.restarts_left` when other bindings can reach the owner's type. The source test checks syntax. Use a behavioural pin for semantic rules.
3. Start a bullet with the backticked ID followed by a period or colon, then name its owner in [the engine map](../../../docs/sync-engine-map.md). The source test compares IDs in both directions. As you document an existing ID, remove it from the drift baseline in the same change.
4. Run `python3 scripts/check-sync-legibility.py` with a scratch violation and again after reverting it. The commit gate runs this test before the build steps.

## Reduce existing allowances

- The file cap is 1,000 production lines for scanned engine, crypto, and app Sync Rust, including simulator runtime. The size scan excludes test-only source, lint metadata, the generated Unicode table, and support sources called out by the checker. Lower a recorded file ceiling when the file shrinks and delete the entry when it reaches the cap.
- The root [Clippy config](../../../clippy.toml) sets 150 lines per function and cognitive complexity 25. The source check rejects nested overrides. Each existing allowance names its function and lint, with a `legibility ratchet:` reason. When a function drops within the threshold, remove that lint from its attribute and its registry entry together.
- Existing choke-point exceptions give a maximum count for each pattern in a named function. Reduce the recorded count as you remove occurrences, and delete the entry at zero. The ratchets fail on growth or stale counts.
