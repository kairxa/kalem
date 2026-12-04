# Adding a UI language

The UI languages live in one registry: `src/lib/i18n/locales.ts` (alpha-3 job 5). The Locale type,
browser-language detection, the strings, date and number formats, the week's first day, the Settings
picker, the stored-settings check and the e2e helpers all read it. The tests tell you what is still
missing, so the loop is: add the entry, run the tests, fill what fails.

## 1. The UI itself (the registry does the rest)

1. `src/lib/i18n/locales.ts`: one entry (`code`, `nativeName`, `intl` (the Intl tag for dates and
   numbers, day-first), `weekStart`, `settingsKey`, `messages`) and its import line. The code is two or
   three lower-case letters (`fr`, `fil`), never a region tag like `pt-BR`: the file scans (the tests,
   the e2e helpers, the no-AI gate) find a language's files by `^[a-z]{2,3}\.json$`.
2. `src/lib/i18n/<code>.json`: every key of `en.json`. Add the picker label key
   (`settings.language<Code>`) to every language's file.
3. `src/lib/ai/i18n/<code>.json`: every key of the AI strings (picked up by file name; the no-AI gate
   scans every language's file too).
4. Run `bun x vitest run src/lib` and `bun run check`. `i18n.test.ts` fails while a file, key or
   registry field is missing (placeholders included); the help and plot tests fail while bundled
   content is (below); the type checker flags the code typed per language (next list).
5. Code still written for English and Indonesian, which the type checker or a test points at:
   - **Typed dates**: `MONTHS` in `src/lib/i18n/dates.ts` knows English and Indonesian month names only,
     so a date written in the new language can't be read back. Add its names (full and short); the
     round-trip test in `dates.test.ts` fails until you do.
   - **Theme names**: the `Theme.name` type and the parser in `src/lib/themes/validate.ts` read
     `name.en` / `name.id` only (a missing one takes the other's); `themeName` in
     `src/lib/stores/themes.svelte.ts` falls back to English. Key them by `Locale`.
   - **Help entries**: `HelpEntry` in `src/lib/help/index.ts` has one field per language (`en`, `id`).
   - **The mock's guide** (`guideOpen` in `src/dev/mock-backend.ts`) opens English for anything but `id`;
     e2e runs in the new language would show the English guide until it reads the code.

## 2. Bundled content (tests name each gap)

- **Help** (`src/lib/help/entries.json`): each entry's text in the new language; `TOPIC_NAMES` and
  `GUIDE_CHAPTERS` in `src/lib/help/index.ts`; `SHOW_PLACE_NAMES` in `src/lib/help/show.ts`.
- **The guide** (`src-tauri/resources/guide/<code>/`, 12 scenes) and its Rust titles (`CHAPTERS_*` in
  `src-tauri/src/core/guide.rs`; bump `GUIDE_VERSION`).
- **Codex sheet templates** (`src-tauri/resources/templates/<code>/`).
- **Plot templates and beats**: their names are UI strings (`plot.template.*`, `beat.*`).
- **Theme names**: `name.<code>` in `src/lib/themes/builtin/*.json`, once the parser reads it (above).

## 3. Rust's own strings (still per language, outside the registry)

These pick `id` or fall back to English today; a new language needs each one taught:
`core/import/report.rs` (the import report; the mock's copy is `src/dev/mock-import.ts`),
`core/import/mod.rs`, `core/project/templates.rs` (starter templates), `commands/guide.rs` and
`core/guide.rs` (which guide to open), `core/ai/oauth.rs` (the sign-in done page), and export:
`core/export/pdf/mod.rs` (hyphenation), and the EPUB's `lang` with its table-of-contents and notes
titles (`toc_title` / `notes_title` in `core/export/epub.rs`, which match `lang` by prefix today).

## 4. Outside this repo

The website's language list: `../kalem-site/site.config.json`.

## Not needed

The mock's one-language sample (`SAMPLE_LANGS` in `src/dev/mock-sample-lang.ts`) is for the site's
screenshots only; a new UI language doesn't need it.

## How to translate

Use the method from Indonesian: a style guide and glossary first (see `id-style.md`), translators
working from it, one consistency reviewer, then a native speaker's review. CJK languages also need
product work: character counts instead of words, a bundled CJK font for PDF and EPUB, and perhaps
vertical writing.
