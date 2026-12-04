# M4 rust-core track: report (written by the orchestrator)

The workflow's `build:rust-core` agent was killed by an API content filter ("Output blocked by content filtering policy"). It was cleaning the name dataset at the time, most likely while printing long lists of real people's names. A replacement agent was killed the same way before it saved any change. The orchestrator then checked the Rust side directly.

## State of the Rust side (checked 2026-10-22 17:00 WIB)
- **Built and in the tree:**
  - `core/codex/{mod,matcher}.rs`: aho-corasick matcher plus patterns;
  - `core/project/{codex,names,templates}.rs`;
  - `core/names/`;
  - `commands/{codex,names}.rs`: codex_list/create/set/from_name/patterns, templates_list, template_save, names_info/generate/shortlist/shortlist_set;
  - contract fixtures `{codex,mentions,names}.json`;
  - `resources/names.v1.json` (240 KB) and `resources/templates/`;
  - `tools/names/{build.ts,romanize.ts,README.md}`.
- `cargo test --lib`: **363 passed, 0 failed** (run twice).
- `cargo fmt --check`: ok. `cargo clippy --all-targets -D warnings`: clean. `cargo xwin build --target x86_64-pc-windows-msvc`: ok.
- **Scale test** `core::tests::scale::mentions_index_of_a_long_series_with_200_entries_within_budget`: 91.5 ms against a 200 ms budget for the full index, and 13.4 ms against 50 ms for a doc_write. It failed once while the machine's load average was 16 (parallel agents building). **Make the timing robust under load** (for example, a few more repetitions with the minimum taken, or a single retry). Do not loosen the budget.

## Open items for integration
1. **Name data quality (unfinished; this is what the agent was doing).** Counts only:

   | culture | order | sizes | note |
   |---|---|---|---|
   | ar | given-family | 400 / 300 | |
   | en | given-family | 400 / 400 | |
   | es | given-family | 400 / 400 | |
   | id | given-family | 400 / 300 | the agent flagged odd Indonesian "family name" entries; many Indonesians have no family name (§10) |
   | ja | family-given | 935 / 700 | 138 with macrons |
   | jv | single | 500 | |
   | ko | family-given | 400 / 200 | the agent flagged Western-sounding names in this block |
   | su | single | 187 | |
   | zh | family-given | 400 / 300 | **169 entries fail a pinyin-syllable check**; the agent also flagged Western names and traditional/simplified mismatches |

   - **Fix through rules in `tools/names/build.ts`** (a pinyin syllable validator, a script/character-set filter per culture, dropping or relabelling bad Indonesian family entries), then rebuild the JSON. Add Rust tests that assert the rules (e.g. every zh entry is valid pinyin with tone marks optional; ko entries use Revised Romanization).
   - **CONTENT FILTER WARNING:** never print, echo or type long lists of names in messages or tool inputs. Print counts and at most ~10 samples. This is what killed two agents.
2. **Sources:** `names.v1.json` lists 3 sources: wikidata (CC0-1.0), census2010 (public domain), jpnd (MIT). Check that the plan's About › Sources UI and any `NAMES-SOURCES.md` the DoD names exist. No `NAMES-SOURCES.md` exists at the repo root yet.
3. **Not re-audited item by item against the M4 DoD Rust items** (the orchestrator checked only tests, lint and the cross-build). Integration must go through the Rust DoD items itself.
