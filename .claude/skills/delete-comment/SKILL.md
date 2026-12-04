---
name: delete-comment
description: Audit and remove banned comments section by section, filing issues for hack notes, moving decision records to ADRs or pin tests, and lowering the comment ratchet.
---

# Delete comments (ratcheted comment-banning pass)

Kalem bans unapproved comments across source files via [scripts/check-comments.py](../../../scripts/check-comments.py) and its per-file ceiling table [scripts/comment-ratchet.json](../../../scripts/comment-ratchet.json). New files start at ceiling `0`, existing files may never grow, and every cleaned file must ratchet down in the same change.

## Classification

Before deleting any comment block, classify it into one of four buckets:

1. **Tautology or stale / orphaned comment** → **delete**.
   - Restates the identifier, signature, or obvious control flow (e.g., `/// The account.`, `/// Whether the stop is set.`).
   - Describes behaviour that moved or changed (e.g., orphaned doc comments left after a refactor, outdated protocol assumptions).
2. **Hack note ("Excuse")** → **delete and file a GitHub Issue**.
   - Explains a workaround, temporary shortcut, or known bug kept in place.
   - File a dedicated GitHub Issue describing the underlying fix needed (link it with `link_issue` when working in T3 Code), then delete the comment. Never leave a hack note undocumented or hidden.
3. **Decision record** → **enforce as a named pin test or move to an ADR in `docs/decisions/`**.
   - If the rule is testable behaviour, pin it in a descriptively named test so the suite enforces it instead of prose.
   - If the rationale is durable context that a test cannot capture alone, record it in `docs/decisions/<slug>.md` (following [docs/decisions/README.md](../../../docs/decisions/README.md)) and leave at most a one-line pointer: `// adr:<slug>`.
4. **Allowed forms** → **keep**.
   - `// SAFETY: ...` — Rust `unsafe` soundness justifications.
   - `// adr:<slug>` — short pointers to an ADR in `docs/decisions/`.
   - `#[allow(..., reason = "...")]` — Rust lint allowances (attributes, not comments).
   - Required tool directives: `#!/...` shebangs, `// @ts-expect-error`, `// @ts-ignore`, `// eslint-disable`, `<!-- svelte-ignore -->`, `# shellcheck`, `SPDX-License-Identifier:`.

### Oracle S-id comments

`crates/kalem-sync-engine/src/sim/oracle*` S-id excuses are structurally tracked in [scripts/oracle-excuses.json](../../../scripts/oracle-excuses.json) and documented in [docs/sync-oracle-excuses.md](../../../docs/sync-oracle-excuses.md), verified by `python3 scripts/check-sync-legibility.py`. Before deleting an S-id comment in `sim/oracle*`, confirm its S-id, oracle symbol, and pin/guard tests are present in both the JSON registry and `docs/sync-oracle-excuses.md`.

## Workflow

1. Pick one cohesive module or directory (e.g., `crates/kalem-sync-engine/src/engine/`).
2. Inspect its current comment count:
   ```bash
   python3 scripts/check-comments.py --summary
   ```
3. Audit every comment block in the chosen files using the classification above:
   - Delete tautologies and stale comments.
   - File GitHub Issues for hack notes, then delete the hack notes.
   - Move durable decision records to `docs/decisions/` (`// adr:<slug>`) or named pin tests.
   - Leave `// SAFETY:`, `// adr:<slug>`, `#[allow(..., reason = "...")]`, and required tool directives intact.
4. Lower the ratchet ceilings for the cleaned files:
   ```bash
   python3 scripts/check-comments.py --ratchet-down
   ```
   When renaming an existing file that still has comments, transfer its ceiling first with `python3 scripts/check-comments.py --rename <old-path> <new-path>`, then run `--ratchet-down` if you also removed comments.
5. Verify both linters and the affected test suite:
   ```bash
   python3 scripts/check-comments.py --self-test
   python3 scripts/check-comments.py
   python3 scripts/check-sync-legibility.py
   ```
   Then run the targeted unit tests for the touched crate/package (e.g. `cargo test -p kalem-sync-engine --features sim` and `--features vectors`, or `bun run test`).
6. Report the exact lines shed (`before -> after`) and any GitHub Issues or ADRs created.
