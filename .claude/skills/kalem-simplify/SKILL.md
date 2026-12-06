---
name: kalem-simplify
description: Run a deterministic simplification pass on Kalem to question big-picture abstractions, cut branch count, replace mutually exclusive state flags with discriminated unions, and permanently lower complexity/LOC ratchets.
---

# Kalem Simplify

Use this skill for deliberate structural simplification passes (after a milestone or when a file/store accumulates overlapping flags, nested conditionals, or duplicated layout rules). Never chase an arbitrary LOC ratio at the expense of correctness or clarity; measure progress by **fewer illegal states, fewer branches, fewer places a change must touch, and lower deterministic ceilings**.

## Deterministic Tools

1. **Rank hotspots (TypeScript, Svelte, CSS, non-Sync Rust):**
   ```bash
   bun run lint:hotspots
   ```
2. **Verify the complexity & type-discipline ratchet (zero explicit `any` and zero floating promises in linted production `src/`, plus ratcheted branch, nesting, exhaustiveness, and file-size ceilings):**
   ```bash
   bun run lint:complexity
   ```
   *(Limit to keep in mind: `complexity-ratchet.json` counts diagnostics per file and rule, so a function that is already over the complexity or line limit can grow without changing its count. Always check both the diff and `bun run lint:hotspots`.)*
3. **Sync Rust legibility & Clippy thresholds (`clippy.toml`: 150 lines/fn, cognitive complexity 25):**
   ```bash
   python3 scripts/check-sync-legibility.py
   ```
   See [kalem-legibility](../kalem-legibility/SKILL.md) for Sync choke points and Rust allowance ratchets.
4. **Dead code & unused exports/deps:**
   ```bash
   scripts/check-dead-code.sh
   ```

## Simplification Loop (One Hotspot Per Pass)

1. **Pick one cohesive target** from `bun run lint:hotspots` (e.g., a store with overlapping async phases, a giant view component, or duplicated responsive CSS). Read it end-to-end before touching a line.
2. **Question every abstraction:**
   - Delete wrappers, adapters, or indirection layers with a single caller.
   - Replace **mutually exclusive** mutable booleans/nullables (e.g., `idle` / `loading` / `saving` / `failed`, or mutually exclusive modal/view modes) with a single **discriminated union** (`type Phase = { kind: 'idle' } | { kind: 'saving'; ... } | ...` in TypeScript, `enum` in Rust) handled via exhaustive `switch`/`match`. Keep genuinely orthogonal independent flags (such as a panel being `open` while an operation is `saving`) separate.
   - Collapse repeated responsive or platform branches onto shared CSS custom properties (like `--room-x`, `--room-top`) or data tables rather than duplicated `@media` / selector cascades.
   - Extract pure state transitions / geometry math into small, directly unit-tested helpers with shallow nesting (`max-depth <= 4`, `complexity <= 18`).
3. **Preserve hard-won invariants (anti-code-golf guardrail):**
   - Never delete edge-case defenses (IME composition, Unicode/CJK/RTL, hostile filesystem/symlink checks, WCAG AA contrast, keyboard focus traps, Android/iOS insets, or `frozen.test.ts` byte-pinned paths).
   - Keep code plain and obvious; reject clever one-liners that hide control flow.
4. **Lock in the win permanently:**
   - Run `python3 scripts/check-complexity-ratchet.py --update` to lower recorded ceilings in `scripts/complexity-ratchet.json` (the tool refuses to raise ceilings unless `--allow-increase` is explicitly passed, and deletes entries that drop to 0).
   - For Sync Rust, lower allowances in `scripts/check-sync-legibility.py` per [kalem-legibility](../kalem-legibility/SKILL.md).
5. **Prove behavior and review:**
   - Run targeted Vitest, Cargo, and Playwright specs for the touched surface (see [kalem-verify](../kalem-verify/SKILL.md)).
   - Run an independent cross-family adversarial review before gating.
   - Run one clean `scripts/gate.sh` and commit with DCO (`git commit -s`).
