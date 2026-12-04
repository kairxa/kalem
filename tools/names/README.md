# tools/names

Builds `src-tauri/resources/names.v1.json` (the name generator's dataset, ARCHITECTURE §10,
contract § Names) from openly licensed sources listed in `docs/NAMES-SOURCES.md`.

Rebuild (one command, from the repo root):

```bash
bun tools/names/build.ts
```

It prints each culture's list sizes, exits 1 below the M4 #19 minimums, and prints the
Japanese `ou`/`uu`/`oo` spellings to review against `LONG_VOWEL_EXCEPTIONS` in
`src-tauri/src/core/tests/names.rs`. Then: `bun scripts/check-names.ts` and
`cd src-tauri && cargo test --lib core::tests::names`.

Downloads are cached in `tools/names/.cache/` (git-ignored); the built file is committed.
