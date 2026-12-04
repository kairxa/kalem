# Name generator sources

The name generator's dataset, `src-tauri/resources/names.v1.json` (ARCHITECTURE §10, §14 #11,
contract § Names), is built by `tools/names/build.ts` from the sources below. Only open
licences are used (ARCHITECTURE §12 M4 #19: CC0-1.0, PDDL-1.0, public domain, MIT, BSD,
Apache-2.0, CC-BY-4.0, CC-BY-SA-4.0, ODbL-1.0); no proprietary popularity ranking is used.
The same list is in `names.v1.json` › `sources` and in the app under Settings › About ›
Sources. Rust tests check the licences, the cultures and the list sizes on the embedded file
(`src-tauri/src/core/tests/names.rs`); `scripts/check-names.ts` checks size, schema and
licences in `check-m1.sh --fast`.

All three sources were fetched on **2026-10-22** (the dates of the cached downloads in
`tools/names/.cache/`).

| id | Source | Licence | Cultures |
|---|---|---|---|
| `wikidata` | Wikidata, <https://www.wikidata.org/> (SPARQL endpoint <https://query.wikidata.org/>) | CC0-1.0 | ar, en (given names), es, id, jv, ko, su, zh |
| `census2010` | U.S. Census Bureau, *Frequently Occurring Surnames from the 2010 Census*, <https://www.census.gov/topics/population/genealogy/data/2010_surnames.html> | public domain (U.S. federal government work) | en (family names) |
| `jpnd` | *Japanese Personal Name Dataset*, Copyright (c) 2022 shuheilocale, <https://github.com/shuheilocale/japanese-personal-name-dataset> | MIT | ja |

## What is taken from each

### Wikidata (CC0-1.0)

- **Given and family names by citizenship.** For each culture, the items used as "given name"
  (P735) or "family name" (P734) of humans (P31 Q5) whose citizenship (P27) is one of the
  culture's countries, counted by how many people carry them, with the share of male and
  female holders (P21). Countries: English: US, UK, Canada, Australia, Ireland, New Zealand;
  Spanish: Spain, Mexico, Argentina, Colombia; Arabic: eighteen Arabic-speaking states;
  Chinese: PRC, Taiwan, Hong Kong; Korean: South Korea, North Korea; Indonesian: Indonesia.
- **Single names (Javanese, Sundanese).** One-word Indonesian labels of Indonesian citizens
  born in the Javanese provinces (Central Java, East Java, Yogyakarta) or in West Java and
  Banten.
- Kept per name: the English (Latin) label, the native label where there is one (Arabic,
  Han, Hangul script), the holder count as the weight, and a gender (`m` or `f` when at least
  80 % of holders are; else `u`). Chinese labels lose their tone marks; Korean given names are
  romanised from the Hangul with Revised Romanization (family names keep their customary
  spelling: Kim, Lee, Park). Labels that aren't plain Latin names are dropped.
- **Per-culture filters** (`tools/names/build.ts`, asserted by Rust tests in
  `core/tests/names.rs`):
  - Chinese: Mandarin only. A name needs a Han label and a Latin label that splits into pinyin
    syllables (`tools/names/pinyin.ts`), which drops Western names of Chinese citizens and
    Cantonese/Hokkien spellings.
  - Korean: every name needs a Hangul label; family names are one or two syllables.
  - Indonesian family names: names that are also common English or Spanish names (the
    English and Spanish lists, plus the 5,000 most common US surnames) are dropped. Many
    Indonesians have no family name; this list holds second names and clan names.
- **Attribution:** none required (CC0). Suggested credit: "Name data from Wikidata (CC0)."

### U.S. Census Bureau 2010 surnames (public domain)

- `Names_2010Census.csv` from <https://www2.census.gov/topics/genealogy/2010surnames/names.zip>:
  the surname and its count, the top 400, written in title case (`Mc` names keep their
  capital). English given names come from Wikidata.
- **Attribution:** none required. Suggested credit: "Surnames: U.S. Census Bureau, 2010 Census."

### Japanese Personal Name Dataset (MIT)

- From `japanese_personal_name_dataset/dataset/`: `first_name_man_opti.csv` and
  `first_name_woman_opti.csv` (a reading in kana and its kanji spellings) and
  `last_name_org.csv` (a family name in kanji, its count and its reading).
- Kept: the reading, romanised with **modified Hepburn with macrons** (`tools/names/romanize.ts`:
  long vowels take a macron, さとう → Satō; a vowel boundary stays, いのうえ → Inoue), the native form (the kanji for family names;
  the reading in hiragana for given names, because one kanji spelling out of many would be a
  guess), the gender from the file it came from, and a weight (family names: the count;
  given names: how many kanji spellings the reading has, the source has no counts).
- Romanised spellings with `ou`, `uu` or `oo` that are right as written (a vowel boundary,
  such as 井上 Inoue) are listed in the reviewed exception list in
  `src-tauri/src/core/tests/names.rs` (`LONG_VOWEL_EXCEPTIONS`); any other such spelling fails
  the tests.
- **Attribution (MIT):** "Japanese Personal Name Dataset, Copyright (c) 2022 shuheilocale,
  MIT License." The MIT licence text: Permission is hereby granted, free of charge, to any
  person obtaining a copy of this software and associated documentation files (the
  "Software"), to deal in the Software without restriction, including without limitation the
  rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of
  the Software, and to permit persons to whom the Software is furnished to do so, subject to
  the following conditions: The above copyright notice and this permission notice shall be
  included in all copies or substantial portions of the Software. THE SOFTWARE IS PROVIDED
  "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED.

## Rebuilding

```bash
bun tools/names/build.ts
```

Needs network on the first run (later runs use `tools/names/.cache/`, git-ignored) and
`unzip` on PATH. The build prints each culture's list sizes, fails below the DoD minimums
(given ≥ 100 with ≥ 30 male and ≥ 30 female, family ≥ 50, single ≥ 60) and prints the
Japanese spellings to review against the exception list. Then run
`bun scripts/check-names.ts` and `cd src-tauri && cargo test --lib core::tests::names`.

## Known limits

- Japanese given names carry their reading in hiragana, not a kanji spelling (see above), so
  the DoD's checked names 優子 Yūko, 翔太 Shōta and 雄一 Yūichi are checked as ゆうこ, しょうた
  and ゆういち.
- The Wikidata lists reflect who has a Wikidata item (public figures), not birth registers.
  The per-culture filters above remove the worst mismatches; some names a reader would not
  expect can remain.
