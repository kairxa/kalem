# Indonesian password wordlist sources

Kalem Sync's passphrase strength check (`crates/kalem-sync-crypto/src/strength.rs`, `docs/sync.md`, issue #39) passes a bundled list of 10,000 common Indonesian words to `zxcvbn` alongside the user's login, `fold(login)`, and `"kalem"`, so common single-word Indonesian passwords (and simple digit or l33t variants) are recognised instead of being scored as unknown high-entropy tokens by `zxcvbn`'s English-centric built-in dictionaries.

Only permissive or attribution-only open licences compatible with `GPL-3.0-or-later` are allowed for this wordlist (`CC0-1.0`, `PDDL-1.0`, `MIT`, `BSD`, `BSD-2-Clause`, `BSD-3-Clause`, `Apache-2.0`, `CC-BY-4.0`, `ODC-BY-1.0`, `public-domain`, `PD`). The bundled dataset lives in `crates/kalem-sync-crypto/data/id-common-words.v1.txt` with machine-checked provenance in `crates/kalem-sync-crypto/data/id-common-words.v1.meta.json`, and is credited in-app under Settings › About › Sources (`src/lib/components/settings/AboutSources.svelte`).

| id | Source | Licence | Fetched |
|---|---|---|---|
| `opus-opensubtitles-2024-id` | `@zxcvbn-ts/language-id` `packages/languages/id/src/commonWords.json` (commit `1bbd9db5ed225b9aaa50781b5fa6348bf1852e74`), derived from OpenSubtitles 2024 via OPUS / Helsinki-NLP | ODC-BY-1.0 | 2026-12-03 |

## Licence, notice, and attribution

- **Licence:** Open Data Commons Attribution License 1.0 (**ODC-BY-1.0**), <https://opendatacommons.org/licenses/by/1-0/>, as declared by `@zxcvbn-ts/language-id`'s `NOTICE.md`, `README.md`, and `THIRD_PARTY_LICENSES.md` for its processed frequency derivative (note: OPUS's own `corpus/OpenSubtitles/v2024/LICENSE` disclaims text ownership and asks for a link to `opensubtitles.org` and the Lison & Tiedemann citation rather than granting ODC-BY directly). ODC-BY-1.0 is attribution-only with no share-alike requirement, compatible with `crates/kalem-sync-crypto`'s `GPL-3.0-or-later` licence. The packaging wrapper `@zxcvbn-ts/language-id` is MIT-licensed.
- **Upstream notices (retained verbatim):** see `crates/kalem-sync-crypto/data/id-common-words.v1.NOTICE.md` for the verbatim `@zxcvbn-ts/language-id` `NOTICE.md` and `zxcvbn-ts/zxcvbn` MIT `LICENSE.txt`. Summary credit:
  - Source dataset: OpenSubtitles 2024 (`id`) via OPUS (<https://opus.nlpl.eu/>, <https://www.opensubtitles.org/>).
  - Provider: Helsinki-NLP / OPUS (Pierre Lison and Jörg Tiedemann, 2016, *OpenSubtitles2016: Extracting Large Parallel Corpora from Movie and TV Subtitles*, LREC 2016).
  - Original data is attributed to subtitle contributors and rights holders. This dataset is a processed frequency derivative (tokenized, frequency-aggregated, normalised, and filtered).
- **Pinned source URL:** <https://github.com/zxcvbn-ts/zxcvbn/blob/1bbd9db5ed225b9aaa50781b5fa6348bf1852e74/packages/languages/id/src/commonWords.json>
- **Source raw SHA-256 (`commonWords.json`):** `50ffe5c807279770a99abc7a03dc163d4f63d17c01d7b20652da2e4852a6fd12` (206,226 bytes, 20,227 entries).
- **Output SHA-256 (`id-common-words.v1.txt`):** `6de0aefe0091e68a8da62fb9e79a203830161c855fdc70eae736db1d36e6c8c5` (81,397 bytes, 10,000 lines).

## Filtering and ordering

From `commonWords.json` (already ordered from most frequent to least frequent):

1. Normalise each entry to Unicode NFC and lowercase.
2. Keep tokens matching `^[a-z]{3,24}$` (dropping 1–2 letter fragments, punctuation, digits, and non-Latin noise).
3. Deduplicate while preserving frequency rank order and stop at 10,000 entries.

Rank order matters because `zxcvbn` assigns each `user_inputs` entry a frequency rank equal to its 1-based slice index. At runtime, `password_score` places `[login, fold(login), "kalem"]` first (without duplicates) and skips any colliding word from the Indonesian list so the user's login and app name always keep ranks 1–3. Kalem wraps its own NFC password copy in `Zeroizing`; `zxcvbn` allocates its own internal strings during scoring.

## Known limits

- Subtitle frequency lists favour conversational vocabulary over Indonesian personal names, city names outside the top 10,000, and religious phrases. Concatenated proper-name or religious passwords (e.g. two personal names or uncommon regional phrases) and spaced multi-word phrases (a general `zxcvbn` limitation shared with English) can still score high.

## Verification

```bash
bun scripts/check-wordlist.ts
bun x vitest run --config scripts/vitest.config.ts scripts/check-wordlist.test.ts
cargo test -p kalem-sync-crypto strength
```
