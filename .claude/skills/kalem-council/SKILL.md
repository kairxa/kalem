---
name: kalem-council
description: Dual-model independent grill and review loop (Claude Opus high + Gemini Neon high in parallel read-only contexts). Use for UX/design grills, technical implementation plan grills, and pre-gate code reviews before building or landing changes.
---

# Kalem Council (Dual-Model Grill & Review)

Run two fresh, independent, read-only reviewers from **two distinct frontier model families** in parallel to catch false premises, hidden codebase traps, and subtle regressions before building or landing.

Combine with [kalem-review](../kalem-review/SKILL.md) (severity × likelihood triage), [kalem-design-review](../kalem-design-review/SKILL.md) (visual/UX critique), [kalem-legibility](../kalem-legibility/SKILL.md) (Sync), and [kalem-skeptic](../kalem-skeptic/SKILL.md) (security/auth/crypto/TLS/destructive paths).

## Setup & Invocation

- **Two fresh independent reviewers in parallel** (`delegate_task`, `isolation: "shared"`, `role: "review"`, `mode: "async"`):
  - **Preferred (two distinct frontier model families):**
    - **Reviewer A:** `claudeAgent` (`claude-opus-5-5`, `options: { effort: "high" }`)
    - **Reviewer B:** `antigravity` (`gemini-4-neon`, `options: { thought_level: "high" }`)
    - *(If model IDs advance, pick the two strongest distinct frontier families available in `orchestrator_capabilities`.)*
  - **Single-provider fallback (for contributors with one active model/subscription):** run two fresh, independent read-only contexts on your strongest available model with distinct review lenses (e.g. Reviewer A: architecture, contracts & edge cases; Reviewer B: adversarial, security & silent regressions). Both independent reviewers still return written sign-off.
- **Strictly read-only:** Every reviewer prompt must forbid editing repository files and running commit gates.
- **No polling:** Launch both in one turn and wait reactively for completion notifications.
- **Evidence tagging:** Require reviewers to tag claims `[read]` (verified in live files), `[inferred]`, or `unchecked`, and to return a numeric score (`/10`) plus an explicit verdict.

## Modes & Exit Criteria

### 1. Design / UX Grill (before writing a build spec)
- Pass the interactive HTML mockup / sketch, target screenshots, and relevant live Svelte/CSS files.
- Check: real layout geometry & breakpoints, shortcut clashes (`src/lib/app/shortcuts.ts`, CodeMirror keymaps), Kalem Utsuwa tokens, Issue #21 `--radius-*` ladder (`3px` card, `4px` sm, `6px` desktop CTA, `8px` mobile/dialog, `999px` non-CTA badges/dots only, uniform `1px` hairlines), and desktop + Android parity.
- **Exit:** Both models **≥ 8.5 / 10** (`ready to build`) with zero blocking defects.

### 2. Implementation Plan Grill (before coding or filing the locked plan in a GitHub issue)
- Write the full plan to a scratchpad file first, grounded in live file paths and line numbers.
- Brief both reviewers to verify every symbol, crate/Cargo feature, `ts-rs` type, `gate.sh` step input, linter (`check-comments.py`, `check-complexity-ratchet.py`, `knip.ts`, `check-sync-legibility.py`, `pre-public-audit.py`), and cross-repo contract against the actual working tree.
- **Round 1:** Full audit. Fold all verified blockers and high-value catches from both models into v2.
- **Round 2 (scoped sign-off):** Re-send ONLY the checklist of fixed R1 items to both models.
- **Exit:** Both models **≥ 8.5 / 10** (`ready to build`) with zero open blockers. *(If R2 only surfaces tiny wording/path nits, patch them directly into v2.1 without a third round.)*

### 3. Pre-Gate Code Review (before running `scripts/gate.sh` and committing)
- Brief both reviewers on the commit/working-tree diff against the locked spec using [kalem-review](../kalem-review/SKILL.md) scoring (`S × L ≥ 40` or any data loss / security flaw blocks).
- For high-risk boundaries (Sync, crypto, auth/keychain/OAuth/TLS, signature verification, destructive FS/Git/History), run [kalem-skeptic](../kalem-skeptic/SKILL.md) in a fresh context before gating.
- **Round 1 → Fix → Round 2 scoped re-check:** Fix every blocker and cheap high-value finding, add targeted regression tests, then run a fast scoped R2 check on the fixed items only.
- **Exit:** Both models return **`land now`** with zero blockers.

## Guardrails

- **Written sign-off is mandatory:** Never file a locked plan/issue, start building from a grilled plan, or claim Council approval until **both** reviewers have returned explicit written sign-off (`≥ 8.5 / 10` + `ready to build` for design/plan grills; `land now` with zero blockers for code reviews) on the current revision. Record both models' scores and verdicts (with thread links where available) in the plan/issue or handoff summary — never extrapolate sign-off from one reviewer or a `revise plan first` round.
- **Stop patching if R2 finds a new design blocker:** Rethink the architecture cleanly instead of stacking band-aids.
- **Synthesize, don't blindly copy:** When the two reviewers disagree on a trade-off, verify against the real code and keep the simpler, safer option (citing why).
- **Never skip verification:** Council sign-off is a pre-flight check, never a replacement for tests, `pre-public-audit.py`, or `scripts/gate.sh`.
