---
name: kalem-skeptic
description: Independent read-only adversarial security and data-safety review for high-risk Kalem changes. Use before gating or landing changes to Sync, cryptography, auth/keychain/OAuth/TLS, updater/pack signature verification, or destructive filesystem/Git/History paths.
---

# Kalem skeptic review

Run this pass alongside [kalem-review](../kalem-review/SKILL.md) (and [kalem-legibility](../kalem-legibility/SKILL.md) for Sync).

## Independence and method

- **Fresh context:** run the reviewer in a new, isolated, read-only context. Never self-review in the author's context.
- **Model diversity:** prefer a different frontier model family from the author when available.
- **Scope:** inspect the commit (`git show <hash>`) or the scoped working-tree diff plus surrounding invariants. Do not edit files; rely on reading and existing or read-only checks.
- **Assume malice and failure:** treat remote servers, wire payloads, persisted state, clocks, and untrusted inputs as adversarial.

## Attack checklist

Check every applicable boundary and try to break it with a concrete scenario:

1. **Cryptography and domain separation**
   - Context/AAD binds every ciphertext to its exact book, slot/key, version, and purpose (no cross-book, cross-slot, or cross-purpose replay).
   - Strict key-type isolation (distinct newtypes and derived keys per purpose; no raw key reuse).
   - Nonce uniqueness and CSPRNG safety (no reused nonces, no weak/predictable randomness, no truncation).
   - Constant-time comparison on MACs, tags, digests, and secret tokens.

2. **Secret lifetime in memory**
   - Secrets live in `Zeroizing` wrappers and are wiped on drop; secret newtypes do not derive `Debug`, `Display`, `Clone`, or `PartialEq`.
   - No accidental copies into `serde_json::Value`, `String`, `Vec`, logs, crash reports, panics, or error strings (e.g. stream/skip secret fields with a visitor instead of materialising a generic DOM).

3. **Input canonicalization and parser differentials**
   - Pinned Unicode NFC / case-folding tables match the contract; unassigned or disallowed code points fail closed.
   - Strict parsing with no silent coercion: duplicate JSON keys, trailing data, non-canonical base64/hex, strict raw token checks (e.g. `1` vs `1.0` vs `1e0`), and depth/size caps.

4. **Protocol and downgrade attacks**
   - KDF floors and per-login parameter pinning are enforced *before* hashing, with ceilings enforced to bound CPU/memory DoS.
   - Version and TLS downgrade resistance; protection against replay, truncation, reordering, silent rollback, and lying-server responses (e.g. mismatched listing vs GET versions, stale cursors, retired echoes).

5. **Auth, keychain, OAuth, TLS trust, and signature verification**
   - Credential storage and keychain fallbacks fail closed without leaking secrets to disk, env, or logs.
   - OAuth state/PKCE/redirect validation, token scoping, and session isolation.
   - TLS certificate/root trust and shared client config; updater manifest and optional-pack signature verification cannot be bypassed, downgraded, or TOCTOU'd between verify and load.

6. **Destructive filesystem, Git, and History paths**
   - No silent data loss, partial/non-atomic writes, or corrupted state on crash/abort.
   - Symlink, path-traversal, and case-insensitive filesystem collision handling stays inside the project/vault root.
   - Lock ordering, rename/delete races, and recovery/rollback windows fail closed without dropping user writing.

## Output and triage

Use [kalem-review](../kalem-review/SKILL.md)'s format, triage, and re-review rules verbatim:

- Tag every claim **[read]**, **[inferred]**, or **unchecked**.
- Give each finding a `file:line`, a concrete exploit or failure scenario, a fix, and its **severity × likelihood** score.
- Follow `kalem-review`'s triage thresholds and **Security is never discounted by likelihood** rule (a privacy, credential, or billing finding is fixed before launch because an attacker makes it likely; lost work or a score of 40+ blocks landing).
- End with a verdict (**land now**, **land after these fixes**, **don't land**) and a **Not checked** list.
- Follow `kalem-review`'s re-review rule: path fixes are verified by the gate and tests; fixes that change a design are re-checked in a fresh read-only reviewer context.
