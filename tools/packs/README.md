# Optional Language Packs

Tools for building, signing, and publishing Kalem's optional offline English language packs (`en-thesaurus` and `en-grammar`).

## Packs

| Pack ID | Source | Licence | Contents | Approx. zip size |
|---|---|---|---|---|
| `en-thesaurus` | Open English WordNet 2025 (`2025-edition`) | CC-BY-4.0 + WordNet License | `oewn.json` (107,519 synsets, 127,311 lemmas: POS, definitions, synonyms, antonyms, `similar` clusters) | ~3.9 MiB |
| `en-grammar` | Harper (`harper-core =3.2.0`, `default-features = false`) | Apache-2.0 | `kalem_harper.wasm` (`wasm32-unknown-unknown` binary executed inside a sandboxed Web Worker) | ~2.5 MiB |

## Building locally

Build both packs into `pack-out/` (requires `rustup target add wasm32-unknown-unknown`, `zip`, and `bun`):

```bash
bun tools/packs/build.ts --out pack-out
```

To also sign both `.zip` archives with Kalem's updater minisign key (at a terminal where you enter the key password):

```bash
bun tools/packs/build.ts --out pack-out --sign --key ~/.config/kalem/updater.key
```

This writes:
- `pack-out/en-thesaurus/2025.1/en-thesaurus-2025.1.zip` (+ `.sig`)
- `pack-out/en-grammar/3.2.0/en-grammar-3.2.0.zip` (+ `.sig`)
- `pack-out/packs.json` (manifest for `https://updates.kalem.ink/packs.json`)
- `pack-out/SHA256SUMS`

## Publishing to Cloudflare R2

Dry-run first (verifies filenames, sizes, `.sig` files, and `packs.json` URLs without uploading):

```bash
bun tools/packs/upload.ts --dir pack-out
```

Upload live when ready (requires `wrangler` / R2 credentials):

```bash
bun tools/packs/upload.ts --dir pack-out --go
```
