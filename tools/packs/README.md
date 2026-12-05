# Optional Language Packs

Tools for building, signing, and publishing Kalem's optional offline language packs (English: `en-thesaurus`, `en-grammar`; Indonesian: `id-thesaurus`, `id-grammar`).

## Packs

| Pack ID | Source | Licence | Contents | Approx. zip size |
|---|---|---|---|---|
| `en-thesaurus` | Open English WordNet 2025 (`2025-edition`) | CC-BY-4.0 + WordNet License | `thesaurus.json` (`v: 1`, 107,519 synsets, 127,311 lemmas: POS, definitions, synonyms, antonyms, `similar` clusters) | ~3.9 MiB |
| `en-grammar` | Harper (`harper-core =3.2.0`, `default-features = false`) | Apache-2.0 | `kalem_harper.wasm` (`wasm32-unknown-unknown` binary executed inside a sandboxed Web Worker) | ~2.5 MiB |
| `id-thesaurus` | Wordnet Bahasa (`omw-id 2.0`, SHA-256 pinned) + Kalem curated literary nuance layer (`id-thesaurus-curated.json`) | MIT + GPL-3.0-or-later | `thesaurus.json` (`v: 2`, curated register/nuance synsets + Wordnet Bahasa baseline) + `LICENSE-WORDNET-BAHASA.txt` | ~0.7 MiB |
| `id-grammar` | Kalem Tier 1 EYD V & Prose rules (`id-grammar-rules.json`) | GPL-3.0-or-later | `id_grammar.json` (pure static data: `kata baku`, `di-` lexicon, pleonasms, dialogue tags, crutch words; executed by deterministic linear-time rules inside the sandboxed Web Worker) | ~0.02 MiB |

## Building locally

Build all packs into `pack-out/` (requires `rustup target add wasm32-unknown-unknown`, `python3`, `curl`, and `bun`):

```bash
bun tools/packs/build.ts --out pack-out
```

Use `--only <pack-id>` (`en-thesaurus`, `en-grammar`, `id-thesaurus`, or `id-grammar`) to build a single pack and merge it into `pack-out/packs.json`. To sign the built `.zip` archives with Kalem's updater minisign key (at a terminal where you enter the key password), pass `--key`:

```bash
bun tools/packs/build.ts --out pack-out --key ~/.config/kalem/updater.key
```

For local verification without the release key, pass `--test-key`.

This writes:
- `pack-out/en-thesaurus_2025.1.zip` (+ `.sig`)
- `pack-out/en-grammar_3.2.0.zip` (+ `.sig`)
- `pack-out/id-thesaurus_2026.1.zip` (+ `.sig`)
- `pack-out/id-grammar_1.0.0.zip` (+ `.sig`)
- `pack-out/packs.json` (manifest for `https://updates.kalem.ink/packs.json`)
- `pack-out/SHA256SUMS`

## Publishing to Cloudflare R2

When adding or updating a subset of packs (for example, building only `id-thesaurus` and `id-grammar`), first copy the live `https://updates.kalem.ink/packs.json` into `pack-out/packs.json`, then run `build.ts --only ... --key ...`. `upload.ts` verifies already-live immutable packs directly against `dl.kalem.ink` and uploads only the new local archives before updating `packs.json`.

Dry-run first (verifies filenames, sizes, `.sig` signatures, and `packs.json` URLs without uploading):

```bash
bun tools/packs/upload.ts pack-out
```

Upload live when ready (requires `rclone` and `~/.config/kalem/release.env`):

```bash
bun tools/packs/upload.ts pack-out --go
```
