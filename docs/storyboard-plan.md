# Kalem 0.2.0 — Manga & Comic Storyboard Plan (`docs/storyboard-plan.md`)

**Status:** Approved & Reconciled with `#18` — v1.8.1 (2026-12-10) — Cleared multi-model adversarial review in Round 8 (**Opus 9.1 / 10 Ready**, **Neon 9.8 / 10 Ready**, zero Blocking findings).  
**Tracking issue:** `#18` (`Refs #18` / `Closes #18`).  
**Target branch:** `main` (`0.2.0-dev`, isolated from `release/0.1`).  
**Approved UX prototype:** `https://dl.kalem.ink/dev/manga-storyboard.html` (`Kalem 0.2.0 — Storyboard Preview`).  
**Companion docs:** [SPEC.md](../SPEC.md), [ARCHITECTURE.md](ARCHITECTURE.md), [sync.md](sync.md), [mobile.md](mobile.md).

---

## 1. Product Goal, Boundaries & Explicit Non-Goals

Kalem Storyboard brings **manga, comic, and webtoon pre-production** into Kalem as a first-class, local-first workflow designed to sit alongside external art apps (Clip Studio Paint, Procreate, Photoshop) and complement Kalem Publish Studio (`studio.kalem.ink`).

### 1.1 Ecosystem Split (Zero Overlap)
- **Kalem (`0.2.0`, this plan):** Private, offline, local-first **scripting, spread/turn pacing, rough-sketch review, lettering handoff, and editor/artist PDF export**. Normalized storyboard roughs (~40–150 KB/page) live under `_assets/roughs/` and are synced, tracked in Git, and included in E6 Synced History exactly like all other `_assets/` images.
- **Local Drawing App Folder (never synced):** Full-resolution `.clip`, `.psd`, and print PNGs live in the artist's own folder on disk; Kalem links to it per-device via `Refresh roughs` using sanitized per-project local app-data metadata (never written inside the project folder, so neither `kalem-sync` nor Dropbox/OneDrive/Syncthing can leak local OS paths).
- **Kalem Publish Studio (`studio.kalem.ink`, separate repo):** Non-E2EE hosting, CSAM scanning, L0/L1/L2 DRM, and finished chapter/CBZ uploads. Kalem never pushes `contentKind: 'pages'` to Publish.

### 1.2 Explicit Non-Goals for v0.2.0
1. **No built-in drawing or vector-inking canvas** (artists draw in CSP/Procreate/Photoshop and link/drop roughs).
2. **No webtoon vertical-strip visual board in v0.2.0** (`webtoon` format is script-only in 0.2.0, matching the prototype; vertical strip preview is deferred).
3. **No CBZ or fixed-layout manga EPUB export from Kalem** (finished distribution belongs in Publish Studio; v0.2.0 exports `Chapter sheet` `.txt`/clipboard and Artist Script / Rough Storyboard PDFs).
4. **No raw art backup in `kalem-sync`** (never store or sync unmodified 300-DPI `.psd`/`.clip`/multi-MB PNGs through Storyboard; linked folders inside the project root are rejected).
5. **No Android linked-folder watcher or full Storyboard drag-grid in v0.2.0** (Android gets `Script` editing and lazy-loaded touch `Read` preview).

### 1.3 Governance & Design Records (`ARCHITECTURE.md` §14 + `SPEC.md`)
Before landing M1/M2 implementation commits, record explicit addenda in [`docs/ARCHITECTURE.md`](ARCHITECTURE.md) §14 and [`SPEC.md`](../SPEC.md) covering:
1. **`type: comic` document mode** (explicit frontmatter `type: comic` + `compile: false`, optional project-level `kalem.yaml` `storyboard:` defaults, and Comic starter project template).
2. **Normalized roughs under `_assets/roughs/`** (pure-Rust JPEG q78 ≤1600px; deterministic filename hash `blake3("kalem-rough-v1\0" || source_bytes)[..12]` refining M5b's raw source-bytes hash at [`ARCHITECTURE.md:1173`](ARCHITECTURE.md#L1173) for `_assets/roughs/` only, while regular prose `_assets/` keeps M5b unchanged; synced, in Git, and in E6 Synced History per [`ARCHITECTURE.md:1180`](ARCHITECTURE.md#L1180)).
3. **Per-project local app-data storage for device-local linked folders** (`<app_local_data>/profiles/<p>/storyboard/...` when `crate::profile()` is `Some(p)` or `<app_local_data>/storyboard/...` when `None`, matching `repos_root` at [`commands/project.rs:371-377`](../src-tauri/src/commands/project.rs#L371-L377) and strengthening `device_dir` at [`git.rs:966-987`](../src-tauri/src/core/git.rs#L966-L987) with explicit `project_id` + `project_root` disambiguation).
4. **Extended `export::check_target` boundary** refusing `_assets/`, `.kalem/`, `.git/`, `research/`, and root project config files across all exports (with updated EN/ID `compile.errInvalidPath` copy).

---

## 2. Feature Flag & Gate Execution Strategy

To land M1–M4 incrementally on `main` without exposing unfinished UI before M5 certification:

- Register `storyboard` in [`src/lib/flags.ts`](../src/lib/flags.ts) (`default: false`, `removeBy: 'v0.2.0 release'`), keeping `example` registered for [`src/lib/flags.test.ts:7-14,37-43`](../src/lib/flags.test.ts#L7-L14) and updating `example.removeBy` ([`flags.ts:13`](../src/lib/flags.ts#L13)) to `"keep as test sentinel for flags.test.ts"`.
- **Scope of flag gating:**
  - **UI-gated behind `isEnabled('storyboard')`:** Manga/Comic starter project template option, "New Comic Chapter" / `type: comic` switcher, Storyboard/Read mode bar in Write, `Chapter sheet`, Comic PDF export UI, and dynamic loading of `src/lib/storyboard/*` + `extensions/comic.ts`.
  - **Always active in backend/data model (inert for existing prose/VN projects):** Optional `ProjectInfo.storyboard` / `BinderNode.comic` / `DocMeta.{doc_type,compile,comic}` DTO fields, `plan.rs` / `compile.svelte.ts` / `mock-backend.ts` `doc_type == "comic"` exclusion, and extended `export::check_target`.
- **How M3/M4 E2E tests run while `storyboard` is flagged off (`flags.ts` + [`playwright.config.ts:66,116`](../playwright.config.ts#L66) + [`mobile.md:28-29`](mobile.md#L28-L29)):**
  - `isEnabled()` always returns `def.default` in production builds (`import.meta.env.PROD`), including `staticMockWebServers` (`vite build --mode mock` at `playwright.config.ts:66`) used by `scripts/gate.sh` and Android APKs—preserving `mobile.md` Rule 9 with zero production override backdoors.
  - Every storyboard Playwright spec (`e2e/app/storyboard.spec.ts`, `e2e/phone/storyboard.spec.ts`, `e2e/tablet/storyboard.spec.ts`) guards with:
    `test.skip(process.env.VITE_KALEM_FLAG_STORYBOARD !== '1' || process.env.KALEM_E2E_DEV_SERVER !== '1', 'storyboard flag requires dev server until M5');`
  - Add a named targeted check to [`.claude/skills/kalem-verify/SKILL.md`](../.claude/skills/kalem-verify/SKILL.md):
    `KALEM_E2E_DEV_SERVER=1 VITE_KALEM_FLAG_STORYBOARD=1 bun run e2e --project=chromium --project=phone --project=tablet e2e/app/storyboard.spec.ts e2e/phone/storyboard.spec.ts e2e/tablet/storyboard.spec.ts`
    and record its pass output in M3/M4 commit messages.
- **M5 Flag Removal (NOT `default: true`!):**
  - Because `flags.test.ts:11` asserts `def.default === false` for every registered flag, M5 **removes** the `storyboard` entry from `FLAGS` and all `isEnabled('storyboard')` guards per its `removeBy` lifecycle (leaving `example` intact for `flags.test.ts:8,38`), removes `test.skip(...)` from storyboard E2E specs, adds `STORYBOARD_MARKER` to `LAZY_VIEWS` in [`scripts/check-bundle.ts:21-32`](../scripts/check-bundle.ts#L21-L32), and runs the full production `scripts/gate.sh` (certifying prod-mock Playwright E2E and Android APK builds).
- **Graceful downgrade:** Because every comic chapter writes explicit `type: comic` and `compile: false` to frontmatter, opening a comic chapter with the flag off—or on a `release/0.1` peer—keeps it as valid UTF-8 Markdown excluded from prose Compile with zero data loss.

---

## 3. Data Model, Frontmatter & Lossless Markdown Grammar

### 3.1 Project-Level Defaults (`kalem.yaml`) & Starter Template
Comic chapters are **document-level (`type: comic`)**, allowing prose and comic chapters to coexist in any Kalem project while sharing Binder, Codex, Plot Grid, Research, and Targets.

- **Explicit frontmatter rule (no root `default_type: comic`):**
  - In [`store.rs:277-284`](../src-tauri/src/core/store.rs#L277-L284), folder `default_type` is a view-time inheritance rule (`own_type.or(inherited)`) that writes nothing to disk ([`ARCHITECTURE.md:755`](ARCHITECTURE.md#L755)). Setting `default_type: comic` on `manuscript/_folder.yaml` would break mixing prose docs in the manuscript and leave `compile: false` absent on disk for `release/0.1` Sync peers.
  - Therefore, **never set `default_type: comic` on `manuscript/_folder.yaml`**. Instead:
    1. **"New Comic Chapter"** and the **Comic starter template** always write explicit `type: comic` and `compile: false` into the new `.md` file's YAML frontmatter (via [`binder.rs:68-94`](../src-tauri/src/core/project/binder.rs#L68-L94) `Inner::node_create` + matching `mock-backend.ts`).
    2. If a user manually places `default_type: comic` on a subfolder, `node_create` also materializes explicit `type: comic` and `compile: false` on newly created docs inside it (unless `meta.compile` is explicitly provided).
    3. **Type-switcher semantics (`prose ↔ comic`):** Switching `prose → comic` writes `type: comic` and `compile: false`. Switching `comic → prose` clears `type` (or writes `type: prose` under an inherited `default_type: comic` folder, treated as non-comic in `store.rs:280-284`) AND clears `compile` (`compile: null`, matching [`binder.svelte.ts:256`](../src/lib/stores/binder.svelte.ts#L256) `setCompile`) so the chapter returns to default-included prose Compile!
- **Optional `storyboard:` block in `kalem.yaml`** (stored via `ProjectFile.extra`, exposed as `ProjectInfo.storyboard: Option<StoryboardDefaults>`, and updated via `project_storyboard_set(defaults)` using the `export/config.rs:97` comment-preserving patch + `reads_back` whole-file fallback pattern at [`project/compile.rs:57-83`](../src-tauri/src/core/project/compile.rs#L57-L83); unusual/malformed YAML falls back to whole-file rewrite):
  ```yaml
  storyboard:
    format: manga          # manga | comic | webtoon (default: manga)
    first_page_side: left  # left | right (default: left for manga, right for comic)
    page_target: 16        # integer 1..=500 (default: 16)
  ```
- **Manga / Comic Starter Template** (in Welcome / New Project dialog, EN & ID):
  - Extend `project_create` ([`commands/project.rs:29-34`](../src-tauri/src/commands/project.rs#L29-L34), Android, and `mock-backend.ts`) with optional `template: Option<ProjectTemplate>` (`Novel` | `Comic`) and optional `lang: Option<String>` (defaulting to `"en"` when omitted so existing callers stay byte-identical).
  - `Comic` writes `lang`, `storyboard:` defaults, and comic status IDs (`outline`, `rough`, `pencils`, `inks`, `lettered`, `done`) into `kalem.yaml`, adds `status.{outline,rough,pencils,inks,lettered}` EN/ID keys in `src/lib/i18n/{en,id}.json` (used by [`tags.ts:6-10`](../src/lib/stores/tags.ts#L6-L10)) plus default ink colors in `status_ink` ([`format.rs:540-547`](../src-tauri/src/core/project/format.rs#L540-L547)), and creates one starter `type: comic` chapter (`Chapter 1` / `Bab 1`, explicit `type: comic` + `compile: false`) with a minimal 2-page scaffold.

### 3.2 Chapter Frontmatter, DTOs & Live Tree Sync
```yaml
---
id: ch-01
title: Rain at the Station
type: comic
compile: false
status: rough
comic_format: manga       # optional override; inherits kalem.yaml storyboard.format
first_page_side: left     # optional override; inherits kalem.yaml storyboard.first_page_side
first_folio: 1            # integer >= 1 (default: 1)
page_target: 16           # optional override 1..=500; inherits kalem.yaml storyboard.page_target
---
```
- **DTOs & Live `binder.tree` Updates:**
  - Add `pub comic: Option<ComicDocMeta>` (`format`, `first_page_side`, `first_folio`, `page_target`) to `BinderNode` ([`model.rs:48-64`](../src-tauri/src/core/model.rs#L48-L64)).
  - Add `pub doc_type: Option<String>`, `#[serde(default = "included")] pub compile: bool`, and `pub comic: Option<ComicDocMeta>` to `DocMeta` ([`model.rs:366-378`](../src-tauri/src/core/model.rs#L366-L378)), replacing `#[derive(Default)]` on `DocMeta` with a manual `Default` impl setting `compile: true` so `DocMeta::default()` matches `#[serde(default = "included")]`.
  - Add `DocStore::meta_of(&self, id: &str) -> Result<DocMeta>` in [`store.rs`](../src-tauri/src/core/store.rs) that resolves effective `doc_type` by walking ancestor folders identically to `DocStore::view`, replacing bare `Node::meta()` in `doc_read` ([`project/mod.rs:1345-1355`](../src-tauri/src/core/project/mod.rs#L1345-L1355)) and `doc_set_meta` ([`project/mod.rs:1683-1690`](../src-tauri/src/core/project/mod.rs#L1683-L1690)).
  - Add `#[serde(default, deserialize_with = "nullable")] #[ts(optional)] pub doc_type: Option<Option<String>>` and `#[serde(default)] #[ts(optional)] pub comic: Option<ComicMetaPatch>` to `MetaPatch` ([`model.rs:425-447`](../src-tauri/src/core/model.rs#L425-L447)), matching the other nullable/optional patch fields and exported via `ts-rs`.
  - Update [`binder.svelte.ts:294-306`](../src/lib/stores/binder.svelte.ts#L294-L306) (`applyMeta`) to copy `doc_type`, `comic`, and `compile` from `DocMeta` onto the live `BinderNode` (so self-write `doc_set_meta` immediately updates `comicMode` and layout/compile indicators without reopening!).
  - Because `BinderNode` carries `comic`, any frontmatter-only change from Sync or an external editor changes `old.tree() != new.tree()` and emits `TreeChanged`, bypassing [`editorSessionHelpers.ts:250`](../src/lib/stores/editorSessionHelpers.ts#L250)'s body-hash short-circuit.
  - Extend private [`frontmatter::edit_yaml_lines_in`](../src-tauri/src/core/project/frontmatter.rs#L158-L180) to patch `type`, `comic_format`, `first_page_side`, `first_folio`, and `page_target` in place when possible (intentionally updating the `type`-returns-`None` unit test at [`frontmatter.rs:598`](../src-tauri/src/core/project/frontmatter.rs#L598)), retaining `edit_front_as`'s existing whole-frontmatter fallback when formatting cannot be patched in place.
- **Prose Compile exclusion (all 3 sites updated together):**
  1. Explicit `compile: false` written on new `type: comic` docs.
  2. Rust [`src-tauri/src/core/export/ir/plan.rs:177`](../src-tauri/src/core/export/ir/plan.rs#L177) `left_out()` skips `n.doc_type.as_deref() == Some("comic")` alongside `Some("vn")`.
  3. Frontend [`src/lib/stores/compile.svelte.ts:74,91`](../src/lib/stores/compile.svelte.ts#L74) and [`src/dev/mock-backend.ts:3824`](../src/dev/mock-backend.ts#L3824) exclude `doc_type === 'comic'` alongside `'vn'`.
- **Word Counts & Cross-Room Integration:**
  - [`counts.rs:21`](../src-tauri/src/core/counts.rs#L21) (`critic::resolve`) and [`mock-counts.ts`](../src/dev/mock-counts.ts) **already** strip `<!-- ... -->` HTML comments (pinned in [`counts.json:77,257`](../src-tauri/tests/fixtures/contract/counts.json#L77)); add a `<!-- spread-meta: ... -->` regression case to `src-tauri/tests/fixtures/contract/counts.json`.
  - Add a subtle `comic` badge/icon in [`Binder.svelte:165`](../src/lib/components/binder/Binder.svelte#L165), [`Card.svelte:159`](../src/lib/components/board/Card.svelte#L159), and [`trashConfirm.ts:24`](../src/lib/components/binder/trashConfirm.ts#L24).
  - In `TargetMeter`, when the active doc is `type: comic` with a `page_target`, show the page budget (`{n} / {t} pages`).
  - In AI edition's [`src-tauri/src/core/ai/book.rs`](../src-tauri/src/core/ai/book.rs), strip `<!-- spread-meta: ... -->`, `![rough](...)`, and `![prior rough ...](...)` lines before sending comic scenes to AI tasks (zero effect on no-AI builds).
- **Chapter continuation (`Continue side and folio from <prev>`):**
  - `storyboard_prev_chapter_end(doc_id)` walks the Binder in manuscript order for the preceding `type: comic` doc, runs the spread engine on it, and returns `{ title, side, folio }`.

### 3.3 Canonical Markdown Grammar & Lossless Round-Trip Contract
One chapter `.md` file is the single source of truth for `Script`, `Storyboard`, and `Read`:

```markdown
## Page — Last train

![rough](../_assets/roughs/ch01-p01-a1b2c3d4e5f6.jpg)

### Panel
[wide] Empty platform under flickering lamps. Rain streaks the glass.
SFX: ZAAAAA (heavy rain)
REN: The 11:40 isn’t coming.

## Spread — The 11:40 arrives
<!-- spread-meta: {"lead_label":"Doors","trail_label":"The 11:40"} -->

![rough](../_assets/roughs/ch01-sp06-9f8e7d6c5b4a.jpg)
![prior rough (leading)](../_assets/roughs/ch01-p05-112233445566.jpg)
![prior rough (trailing)](../_assets/roughs/ch01-p06-778899aabbcc.jpg)

### Panel
[reveal] [wide] The train slides past the dark canopy.
REN (whisper): Neither is she.
  Not even a single headlight.

## Blank
```

**Exact Parsing, Escaping & Cross-Language Parity Rules (Rust & TypeScript):**
1. **Masking protected spans FIRST:**
   - Mask fenced code blocks (matching [`assets.rs:413`](../src-tauri/src/core/assets.rs#L413) `without_fences`), CriticMarkup spans (`{++...++}`, `{--...--}`, `{~~...~~}`, `{>>...<<}`, `{==...==}` via `src/lib/editor/dialect/` rules), and multi-line HTML comments before scanning `## Page|Spread|Blank` or `### Panel` boundaries.
   - If a CriticMarkup/comment span crosses a real block boundary, structural Storyboard operations touching that boundary **refuse cleanly** with a non-destructive toast instead of splitting `{-- ... --}`.
   - If an unterminated `<!--` comment masks subsequent blocks, emit a non-blocking Storyboard/Script diagnostic warning so the author sees why blocks disappeared.
2. **Block headers (`## `):**
   - Accepts CommonMark `0..=3` leading spaces before `## Page`, `## Spread`, or `## Blank`; optional trailing ATX `#` markers (`## Page — Title ##`) are stripped on parse and preserved if untouched.
   - Label separators accepted on parse: `—`, `--`, `:`, or `-` **with mandatory surrounding ASCII whitespace** (` - `) so `## Page-turn notes` never parses as a page. Serializer emits ` — ` when creating/renaming labels.
3. **Spread merge metadata (`<!-- spread-meta: ... -->`):**
   - Single-line JSON object immediately after `## Spread` (`lead_label`, `trail_label`, and optional `rough_side: "leading" | "trailing"` when merging a pair where only one source page had a rough so `Split spread` returns it to its exact original side).
   - Serializer escapes `<`, `>`, and `-` inside JSON strings as `\u003c`, `\u003e`, `\u002d` (disallowing raw CR/LF) so a label containing `-->` can never terminate the HTML comment early. Malformed hand-edited comments fall back safely to preserved raw lines.
   - `![prior rough (leading)](...)` and `![prior rough (trailing)](...)` preserve pre-merge single-page rough paths across `Merge into spread` → `Split spread`.
4. **Rough attachment paths:**
   - Written via [`assets::relative(doc_path, asset_path)`](../src-tauri/src/core/assets.rs#L122-L135) and resolved via `assets::resolve`. Non-rough images inside panels remain regular Markdown lines.
5. **Panels (`### Panel`):**
   - Accepts `0..=3` leading spaces; optional suffix (`### Panel 2 — Close on hands`) preserved verbatim on round-trip. Leading bracketed cues `[wide]`, `[medium]`, `[close]`, `[silent]`, `[inset]`, `[reveal]` (or `[a-z0-9_-]{1,24}`) parse from the start of the beat line.
6. **Script lines (SFX / Caption / Dialogue) & Ambiguity Prevention:**
   - **Whitespace & length parity:** Explicit ASCII whitespace `[ \t]` only (never `\s`). Limits (`speaker <= 48`, `modifier <= 32`) measured in **Unicode scalar values** (`str.chars().count()` in Rust, `[...str].length` in TS). Prefix checks (`SFX:`, `CAPTION:`) use **ASCII-only case folding** (`eq_ignore_ascii_case`).
   - **Speaker classification (cross-language Unicode derived properties):**
     - Reject URLs (`://`), footnote definitions (`[^id]:`), bare times (`\d+:\d+` without space after `:`), Markdown block prefixes (`#`, `>`, `- `, `* `, `` ` ``, `!`), and a localized non-speaker reserved keyword list covering EN/ID/JA (`NOTE`, `TODO`, `FIXME`, `BG`, `BGM`, `CUT`, `FX`, `TITLE`, `END`, `SCENE`, `PANEL`, `PAGE`, `SPREAD`, `CATATAN`, `LATAR`, `ADEGAN`, `HALAMAN`, `背景`, `場所`, `時間`, `場面`, `シーン`, `効果音`, `モノローグ`, `ナレーション`, `回想`, `注`, `備考`, `ト書き`) so editorial/stage notes never leak into lettering!
     - Use the identical Unicode **derived properties** in both languages—Rust `char::is_uppercase` / `char::is_lowercase` / `char::is_alphabetic` and JS `/\p{Uppercase}/u` / `/\p{Lowercase}/u` / `/\p{Alphabetic}/u`—accepting `<SPEAKER> [(<mod>)]: <text>` (supporting ASCII `:` and full-width `：`, **preserved verbatim** on round-trip) iff `<SPEAKER>` satisfies at least one of:
       1. **ALL-CAPS cased script:** contains at least one `Uppercase` char and zero `Lowercase` chars (covers Latin `REN`, `DR. K`, Cyrillic `АЛЕКС`, Greek `ΔΗΜΗΤΡΗΣ`), **or**
       2. **Short caseless alphabetic script (heuristic):** contains at least one `Alphabetic` char, zero `Uppercase`/`Lowercase` chars, **length `<= 8` Unicode scalar values**, and zero whitespace or CJK punctuation (`、`, `。`, `「`, `」`, `（`, `）`)—covering short CJK/Kana/Hangul/Thai/Arabic names (`駅員`, `アヤ`) while rejecting descriptive stage notes; because caseless scripts have no capitalization signal, this rule is an acknowledged heuristic backed by Codex matching and an Inspector beat/dialogue toggle, **or**
       3. Matches an exact **Codex character entry name or alias** passed into the parser (`codexNames: &[String]`, supporting longer/mixed-case/CJK multi-word character names cleanly).
     - Mixed-case beats like `Close-up: Ren's hands.` and stage notes like `場所：駅` or `効果音：ドン` stay panel beats and never leak into lettering.
   - **Multi-line bubbles (`Shift+Enter`) & Paste Tolerance:**
     - Canonical continuation: **2–3 leading spaces** (`< 4` spaces so 4-space Markdown code blocks are never swallowed) immediately following a dialogue, caption, SFX, or continuation line.
     - Also accept trailing backslash hard breaks (`\` + newline) on dialogue/caption/SFX lines, stripping `\` in `Chapter sheet` lettering output while preserving source bytes untouched. Blank lines inside a panel stay inside that panel.
7. **Lossless Round-Trip & Shared Contract Vectors:**
   - Preamble, CRLF/LF endings, UTF-8 BOM, unrecognized lines, comments, CriticMarkup, footnotes, and `[[Codex]]` links stay byte-identical when untouched.
   - Shared golden fixture suite at **`src-tauri/tests/fixtures/contract/storyboard.json`** (including per-case `codexNames` input arrays, astral CJK, Cyrillic/Greek, emoji, `U+3000`, CRLF, BOM, CriticMarkup crossing blocks, unterminated `<!--`, `-->` in labels, `NOTE:`/`CATATAN:`/`場所：`/`背景：`/`効果音：`/`Close-up:` beats, URLs, `[^id]:`, `## Page-turn notes`, full-width `：`, `\` continuations, spread rows, straddles, and reveals) runs in both `cargo test` and `vitest`.

---

## 4. Spread Engine, Editor Integration & UI Modes

### 4.1 Deterministic Spread & Pacing Engine
Identical in Rust (`core/storyboard/engine.rs`) and TypeScript (`src/lib/storyboard/engine.ts`), pinned by `contract/storyboard.json`:
- `manga` (R→L): `leadSide = 'right'`, `trailSide = 'left'`.
- `comic` (L→R): `leadSide = 'left'`, `trailSide = 'right'`.
- `webtoon`: script-only in 0.2.0 (Storyboard shows the prototype's explicit script-only notice; strip view deferred).
- `first_page_side != leadSide` opens Row 0 with a `prev` ghost slot so page 1 stands alone on `trail` (`s = 1`), turning immediately after page 1.
- `Spread` at `s == 0` emits a full `span` row (`f0..=f0+1`, `s` stays `0`); `Spread` at `s == 1` emits a **straddle diagnostic (`diag`)** keeping folios counted, with 1-click fixes (`Insert a Blank before it` / `Move <prev> after it`).
- `[reveal]` passes iff on `lead` of any row `i > 0` (including non-straddling `span`), and warns on opening row, `trail` slot, or `diag` straddle.

### 4.2 Unified Write Room, CM6 Facet, `pinnedRoughsField`, Undo & Bundle Budget
When the active doc has `type: comic` (and `isEnabled('storyboard')`), Write displays the compact mode bar (`Script` · `Storyboard` · `Read`), layout popover, `Refresh roughs` (desktop), and `Chapter sheet`. Storyboard matches the Editable Storyboard Workbench prototype (`#18`): toolbar **`+ Page`** (`P`) and **`+ Blank`** (`B`, inserting **after** the current selection; `Shift+B` or Inspector `Blank before` inserts before, and straddling-spread banners keep one-click `Insert a Blank before it`), an end-of-chapter **`+ Add page`** ghost card, direct **`Attach rough…` / `Replace rough…`** + drag-and-drop on cards, Inspector, and Script Companion Pane, and full inline editing in the right-hand `Selected` Inspector.

1. **Lazy Chunk Loading (Startup Bundle & Dead-Code Rules — [`check-bundle.ts:5-6`](../scripts/check-bundle.ts#L5-L6), [`check-dead-code.sh:10-24`](../scripts/check-dead-code.sh#L10-L24)):**
   - Kalem enforces `STARTUP_JUMP = 16_384 B` on the startup chunk set (which includes `Write.svelte`).
   - All Storyboard views (`StoryboardBoard`, `StoryboardRead`, `StoryboardInspector`, `ScriptCompanion`), dialogs (`RefreshRoughsDialog`, `ChapterSheetDialog`, `ComicPdfDialog`), `src/lib/storyboard/*`, and `extensions/comic.ts` are dynamically imported using destructured `const { ... } = await import(...)` syntax (required by `check-dead-code.sh:11-19`) only when `isEnabled('storyboard')` and a `type: comic` doc is active, keeping startup growth near 0 KB.
2. **Dynamic CM6 `comicMode` Facet, 1-Arg `applyEditorMode(view)` & `paragraphs.ts` ([`setup.ts:322-344,365-397,417-425`](../src/lib/editor/setup.ts#L322-L344), [`editorSession.svelte.ts:53-59`](../src/lib/stores/editorSession.svelte.ts#L53-L59), [`App.svelte:163,182-189`](../src/App.svelte#L163)):**
   - Keep `applyEditorMode(view)`'s **1-argument signature** so all six `liveViews` setters in `setup.ts:365-397` (`setCodexExtension`, `setRevisionMode`, `setGrammarExtension`, `setMobileNotesExtension`, `setParagraphStyle`, `setFormattingMarks`) plus `#show` (`editorSession.svelte.ts:53-59`) and `App.svelte:188` stay 100% consistent!
   - Keep the `compartments.comicMode`, `compartments.comicExt`, and `compartments.paragraphs` values **referentially stable** (module-level `COMIC_MODE_ON = comicMode.of(true)`, `COMIC_MODE_OFF = []`, `NO_PARAGRAPHS: Extension = []`, and separate `compartments.comicExt` for the lazy-loaded decoration extension) so `Compartment.get(state) !== next` does not dispatch redundant reconfigures on every `applyEditorMode(view)` call!
   - Import `imageDocId` ([`images.ts:47`](../src/lib/editor/extensions/images.ts#L47), already attached to every doc `EditorState` at `App.svelte:163`) in `setup.ts`, register an `editorMode.isComic: (id: string | null) => boolean` resolver callback from `App.svelte` (wrapping `binder.find(id)` in `untrack(...)` so calling `applyEditorMode` never subscribes `$effect` to `binder.tree`!), and compute `const isComic = editorMode.isComic(view.state.facet(imageDocId));` **before** building the `effects` batch inside `applyEditorMode(view)`—flipping `compartments.comicMode`, `compartments.comicExt`, and `compartments.paragraphs` (`NO_PARAGRAPHS` when `isComic`, disabling `.cm-para-indent` AND `1px` atomic `.cm-para-gap` from `book` mode!) atomically in one transaction (tests without `imageDocId` default to `null -> false`).
   - In `App.svelte:182-189`, derive `const activeDocType = $derived(activeId ? binder.find(activeId)?.node.doc_type ?? null : null);` so the `applyEditorMode(view)` `$effect` re-runs **only** when `activeId` or `activeDocType` actually changes—NOT on every autosave `setCounts` tree patch ([`editorSessionHelpers.ts:173`](../src/lib/stores/editorSessionHelpers.ts#L173))!
   - `paragraphs.ts` ([`paragraphs.ts:26-56`](../src/lib/editor/extensions/paragraphs.ts#L26-L56)) checks the `comicMode` facet directly inside `insertParagraph` (inserting single `\n` / `\r\n`) and `insertHardBreak` (inserting `\n  ` on dialogue/caption/SFX/continuation lines, tested with IME + Android soft keyboards).
3. **`imageSpots.ts` & `imagesField` Coexistence ([`imageSpots.ts:54-68`](../src/lib/editor/extensions/imageSpots.ts#L54-L68), [`images.ts:197-212,259-373`](../src/lib/editor/extensions/images.ts#L197-L212)):**
   - When `comicMode` is active, `findImages(state)` in `imageSpots.ts` skips rough directives (`![rough](...)`, `![prior rough (leading|trailing)](...)`, or resolved `_assets/roughs/...` paths). Doing this in `findImages` protects `buildImages`, `imageOnLine`, `imageNextTo`, and `Prec.highest` `imageCommands` so Backspace/Delete/Arrow keys never treat rough lines as prose image widgets and users never overwrite the `rough` alt role.
   - `needsRebuild` (`images.ts:197-212`) checks `a.facet(comicMode) !== b.facet(comicMode)` so live type toggles rebuild decorations immediately.
   - `extensions/comic.ts` renders compact inline rough chips bound to a reactive `storyboardRoughs` store (refetched on `ASSETS_CHANGED` and after local rough commands). When a referenced rough file is missing on disk (e.g. after cross-device undo or History-off removal), the inline chip, Storyboard card (showing the wari card + missing-rough badge), and Read view show an explicit **missing-rough** state with a `"Refresh roughs / Attach rough"` action rather than a broken image.
4. **Always-On CM6 `pinnedRoughsField` (Zero Dangling Undo Across All Code Paths!):**
   - Mount a tiny (~15-line, zero storyboard imports) CM6 `StateField<ReadonlySet<string>>` (`pinnedRoughsField`) in the base editor extensions (`setup.ts`), resolving image targets via `resolveAsset('', src)` ([`src/lib/assets.ts:19-25`](../src/lib/assets.ts#L19-L25), whose `_assets`-segment shortcut matches backend `assets::resolve` without needing `docPath`):
     - `create(state)`: collects every resolved `_assets/roughs/...` path present in `state.doc`.
     - `update(set, tr)`: whenever `tr.docChanged`, scans **only lines touched by `tr.changes.iterChangedRanges(...)` in `tr.state.doc`** (fast-skipping lines that do not contain `_assets/roughs/`; by induction from `create`, all roughs in `tr.startState.doc` are already in `set`, keeping prose typing O(changed lines) with zero full-doc allocation!).
   - Read via `state.field(pinnedRoughsField, false)` (safe for `emptyState()`). Because CM6 `StateField` runs on **every** `EditorState`—with or without a mounted `EditorView`—it automatically captures roughs from initial doc opens, `#show`, non-activating loads, background-tab Sync rebases (`editorSessionHelpers.ts:86,305` via `state.update()` at `editorSession.svelte.ts:76-77`), and edits made before lazy `store.svelte.ts` even loads!
5. **Reactive Document Binding, Unambiguous `flush()` Contract & Editor-Only Single-Step Undo:**
   - Update `editorSession.flush(id, opts)` ([`editorSession.svelte.ts:355-372,391-419`](../src/lib/stores/editorSession.svelte.ts#L355-L372)) to return **`Promise<boolean>`** derived from the **final** post-write state (including Conflict's single automatic retry at `:412-415`):
     - `true` when there is no `DocEntry` for `id` (disk is already the truth);
     - `true` when, after awaiting any `#inflight` write, `docs[id] === entry && !entry.dirty && !entry.orphan`;
     - `true` when the final write (initial or Conflict retry) succeeded, `docs[id] === entry`, and `bodyOf(id) === written`;
     - `false` when the doc closed mid-write (`docs[id] !== entry` at `:404`), `entry.orphan`, skipped (`#isComposing` / `#paused` when `!force`), failed (`Busy` / exhausted `Conflict` / error), or re-dirtied mid-write.
     (`flushAll` returns `Promise<boolean>` matching `every` entry returning `true`.) Also expose `editorSession.isPaused` (`#paused` rewrite-pause state at `:378-389`) as an advisory UX guard so Refresh and Prune defer cleanly when a whole-project rewrite is active (noting `rewriting()` awaits `flushAll()` before incrementing `#paused`, while backend `self.inner()` ref counting remains the hard safety barrier!).
   - Add `async editorSession.edit(id: string, buildSpec: (state: EditorState) => TransactionSpec | null, isCurrent: () => boolean): Promise<boolean>` extending [`editorSession.svelte.ts:71-78`](../src/lib/stores/editorSession.svelte.ts#L71-L78) (taking an `isCurrent` predicate matching `open()`'s `shouldApply` at `:137`, so `editorSession.svelte.ts` imports neither `project` nor `src/lib/storyboard/*`!):
     1. Verifies `isCurrent()` and `!this.isPaused`, returning `false` if switched/closed/paused.
     2. If `id` is not cached in `#states`, loads it via a **non-activating** load helper that mirrors [`editorSession.svelte.ts:181-184`](../src/lib/stores/editorSession.svelte.ts#L181-L184): keeps the "don't overwrite if already loaded" guard, sets `#base` (needed by Sync rebase at [`editorSessionHelpers.ts:290`](../src/lib/stores/editorSessionHelpers.ts#L290)), populates `docs[id]` (with `hash`, required by `markDirty` at `:311-313`) and `#states` **without** touching `activeId` (`:194`) or bumping `#openToken` (`:152`), then re-verifies `isCurrent()`, `!this.isPaused`, and `#states.has(id)` after `await ipc.docRead(id)`.
     3. Invokes `buildSpec(state)` against the live/loaded `EditorState` (resolving `{ old_asset_path, target_block_ref, new_asset_path }` anchors at dispatch time), applies with `isolateHistory.of('full')` (automatically updating `pinnedRoughsField`), calls `this.markDirty(id)`, bumps a reactive `$state` `docRev` signal (alongside active-view `onViewUpdate` at [`viewUpdates.ts:5`](../src/lib/editor/viewUpdates.ts#L5)), and returns `true` iff applied.
   - **NEVER call `doc_write` from Storyboard mutations.** Every structural Storyboard mutation goes through `editorSession.edit` as one atomic CM6 transaction annotated with `isolateHistory.of('full')` so `Ctrl+Z` undoes the entire operation in one step.
   - **Unfocused Undo routing:** Keep CM6 `.host` mounted (hidden) while viewing `Storyboard`; bind a Storyboard container keydown handler for `Mod-z` / `Mod-Shift-z` / `Mod-y` (when focus is outside inline `<input>`/`<textarea>`) calling CM6 `undo(view)` / `redo(view)` directly.
   - **Frontmatter Layout Undo:** Layout-popover changes (`comic_format`, `first_page_side`, `first_folio`, `page_target`) sit outside CM6 body state ([`editorSessionHelpers.ts:70`](../src/lib/stores/editorSessionHelpers.ts#L70)) and record a small frontmatter undo snapshot exposed via an Undo toast action.
6. **Layout, Drag-Drop, Android Memory & Back Seams:**
   - Render `Storyboard` and `Read` in a **full-width sibling container** inside [`Write.svelte`](../src/views/Write.svelte) outside `.sheet`'s `--sheet-span` max-width clamp.
   - Whitelist `[data-storyboard-drop]` in [`App.svelte:198-204`](../src/App.svelte#L198-L204) (`onWindowDrag`).
   - Scope the `<= 780px` companion-beside-drawing-app breakpoint strictly to active comic docs and `:not([data-platform='android'])`, preserving [`mobile.md:550`](mobile.md#L550)'s `720×480` test and zero desktop visual rebaselines.
   - In `StoryboardRead.svelte`, **virtualize/lazy-load** rough `<img>` elements to only the active spread ± 1 adjacent spread (avoiding decoding 40 × 1600px JPEGs ≈ 280 MB RAM simultaneously on Android!).
   - Register Android `Read` mode and Storyboard dialogs/popovers in [`src/lib/mobile/back.ts`](../src/lib/mobile/back.ts) and [`MobileShell.svelte`](../src/lib/mobile/MobileShell.svelte) using lightweight state on `ui`/`mobile` (zero static import of `src/lib/storyboard/*` in `back.ts`!) so hardware Back exits `Read` → `Script` cleanly.

---

## 5. Rough Asset Pipeline, Sync/History Semantics & `Refresh roughs`

### 5.1 Normalized Rough Format (ADR: Pure-Rust JPEG q78 vs. WebP)
**Codebase constraint:** `Cargo.lock` pins `image = 0.25.10` with `image-webp = 0.2.4` (pure Rust, lossless WebP encoding only → 400 KB–1.5 MB on scanned roughs), while adding C `libwebp-sys` risks breaking `cargo-xwin` Windows and Android NDK builds.

**Decision:** Normalize all attached/refreshed roughs into **`_assets/roughs/<slug>-<hash12>.jpg`** via `core/storyboard/roughs.rs::prepare_rough` (decoding/normalizing **outside** `self.inner()` like [`project/assets.rs:156-170`](../src-tauri/src/core/project/assets.rs#L156-L170), then performing the dedupe re-check, directory/leaf symlink checks via [`ProjectFs::is_link`](../src-tauri/src/core/fs.rs#L59) since [`Disk::checked_abs`](../src-tauri/src/core/project/mod.rs#L272-L287) validates segment names only, write through `Inner`/`Disk`, and optional `token_lock` registration inside one `self.inner()` block):
1. **Deterministic naming, collision rule & pre-decode dedupe:**
   - Compute `hash12 = blake3(b"kalem-rough-v1\0" || source_bytes)[..12]` (matching M5b's trust-the-hash model at [`project/assets.rs:107-120`](../src-tauri/src/core/project/assets.rs#L107-L120), documented as a §14 refinement for `_assets/roughs/` only).
   - **Never overwrite an existing rough:** Scan `_assets/roughs/` for files matching `*-{hash12}(-[0-9]+)?.jpg` and reuse the first candidate that passes `assets::probe` without re-decoding; only if every existing matching candidate fails to probe (corrupt) write the next `-N` disambiguated file (`-2`, `-3`, …).
   - **Attach-reuse race guard:** When `storyboard_attach_rough` reuses an existing rough file (which might be >24 h old and currently unreferenced before the attach edit lands), register a short-lived **`token_lock` pin** inside the same `self.inner()` block (zero filesystem write, zero watcher/`ASSETS_CHANGED` churn, safe on read-only files) so a concurrent prune cannot unlink it before the editor inserts the link!
   - *(Cross-architecture note: if two offline desktops encode the exact same raw source file concurrently and SIMD/f32 rounding produces slightly different JPEG bytes at the same path, `kalem-sync` handles it safely via its standard conflict-copy mechanism without data loss; M2 also adds a same-platform deterministic bytes test.)*
2. **Validation, real `max_alloc` enforcement, two-stage shrink & 1-permit semaphore:**
   - Accepts PNG, JPEG, WebP, GIF, BMP, TIFF (`MAX_INPUT = 50 MB`); rejects empty, folder, PDF, HEIC, SVG via [`assets::Refusal`](../src-tauri/src/core/assets.rs) (UI copy explicitly states HEIC is unsupported—save as PNG/JPG/WebP—and that 16-bit RGBA 600-DPI B4 pages (~394 MB decoded) exceed the `256 MiB` decode cap and should be exported as 8-bit PNG/JPEG).
   - `storyboard_attach_rough` matches Kalem's existing `asset_add` / `asset_import` IPC pattern (`call()` wrapper + `mock-backend.ts` parity): picker/Refresh pass file paths directly to Rust (zero IPC byte copy) read through `open_regular_no_follow` (which verifies `fstat` size `<= MAX_INPUT` upfront!) wrapped in `BoundedSeekFile(MAX_INPUT)`, while HTML5 drag-and-drop sends base64 **sequentially 1 file at a time** (matching the 1-permit Rust decode semaphore) with a pre-decode cap (`<= 68 MiB` encoded).
   - **Serialized decode semaphore:** Guard `prepare_rough` behind a **1-permit semaphore** so concurrent `Attach` / `Refresh` calls never stack decode buffers.
   - **Explicit `into_decoder()` + `limits.reserve` + post-reservation `set_limits` (matching `image 0.25.10` `ImageReader::decode`!):** Build `reader` with `limits` (`max_image_width = 10_000`, `max_image_height = 10_000`, `max_alloc = 256 MiB`—covering transparent 8-bit 600-DPI B4 CSP exports at ~199 MiB), call `let mut decoder = reader.into_decoder()?;`, read `let orient = decoder.orientation()?;`, explicitly call **`limits.reserve(decoder.total_bytes())?;`** AND **`decoder.set_limits(limits)?;`** so codecs receive only the remaining budget (refusing 800 MB 16-bit TIFF bombs and bounding codec scratch buffers!), then `let img = DynamicImage::from_decoder(decoder)?;`.
   - **Two-stage downscale BEFORE orienting:** If `img.width().max(img.height()) > 3200`, first fast-shrink via `imageops::thumbnail` to `<= 3200px` (avoiding `resize_exact`'s 256 MB full-width f32 RGBA intermediate buffer!), then finish to `<= 1600px` via `pub(crate) scale_down` ([`assets.rs:313`](../src-tauri/src/core/assets.rs#L313)), **then** call `img.apply_orientation(orient);` on the tiny ≤1600px buffer! Honest peak working-set budget: ~350–400 MiB for an 8-bit 600-DPI B4 RGBA page (verified by M2 memory/limits test).
   - Composite RGBA over opaque `#FFFFFF` paper white (`out = src * alpha + 255 * (1 - alpha)`) before RGB8 conversion so transparent CSP/Procreate PNGs never render black, and encode `JpegEncoder::new_with_quality(&mut out, 78)` (zero EXIF/GPS/XMP; minor wide-gamut ICC shift acceptable for storyboard roughs and documented).
   - Typical output: **40–150 KB/page** (~2–6 MB per 40-page chapter).
   - **Realistic churn & quota math:** Steady-state live roughs cost ~2–6 MB/chapter (~800–2,500 chapters in 5 GB Paid, ~16–50 chapters in 100 MB Trial). Superseded roughs from repeated `Refresh roughs` remain in local `.git` and in E6 History's 30-day rolling retention ([`sync.md:228`](sync.md#L228)), counting toward quota / `429 history_reserve` (e.g., 20 full-chapter refreshes of 40 pages × 100 KB ≈ 80 MB churn—comfortable on 5 GB Paid, tight on 100 MB Trial). Skipping unchanged sources keeps churn low.

### 5.2 Sync, Git & E6 Synced History Semantics (Zero Custom Exclusions!)
Per [`docs/ARCHITECTURE.md:1180`](ARCHITECTURE.md#L1180) (`"Images: _assets/ (synced, in history; > 20 MB not in history)"`), **`_assets/roughs/` stays tracked in Git, synced by `kalem-sync`, and included in E6 Synced History—leaving `.gitignore`, `git.rs`, `staging.rs`, `eligibility.rs`, `history.rs`, and `syncapply/apply.rs` 100% untouched.**
- **Live blobs cost 0 extra History bytes** ([`history_write.rs:217-221`](../crates/kalem-sync-engine/src/engine/history_write.rs#L217-L221)); E6's `16 MiB` Paid / `4,000,000 B` Trial limits ([`history_intent.rs:18`](../crates/kalem-sync-engine/src/state/history_intent.rs#L18), [`codec.rs:29-30`](../crates/kalem-sync-engine/src/hist/codec.rs#L29-L30)) cap the **manifest**, not blob payloads.
- **Preserves `syncapply`'s deletion safety net:** [`apply.rs:1552-1564`](../src-tauri/src/core/project/syncapply/apply.rs#L1552-L1564) `deletable()` returns `true` for tracked roughs on History-enabled peers, so pruning on Device A deletes cleanly on a History-enabled Device B with **0 files leaked into `.kalem/kept/`** (while a peer with History off intentionally preserves deleted files in `.kalem/kept/` via `Held::Nothing` per [`apply.rs:50-70`](../src-tauri/src/core/project/syncapply/apply.rs#L50-L70)).
- **M2 quantitative verification:** Automated E6 History test measures both steady-state live cost (0 extra blob bytes for already-synced roughs) and superseded-refresh churn bytes across a 40-page chapter + 20 refreshes.

### 5.3 Asset Listing, Watcher Parity & Cross-Device Safe Pruning
- [`project/assets.rs:55`](../src-tauri/src/core/project/assets.rs#L55) `assets_list()` already skips subdirectories (`if e.is_dir { continue; }`), keeping the prose Assets drawer clean.
- [`project/mod.rs:1798,1817`](../src-tauri/src/core/project/mod.rs#L1798) **already** emits `CoreEvent::Assets` when files under `_assets/roughs/` change externally (self-writes suppressed at `:1748`). No watcher change is needed: `storyboardRoughs` refetches `storyboard_roughs_list()` on every `ASSETS_CHANGED` event and after every local attach/refresh/prune command.
- Filter [`trash.rs:355`](../src-tauri/src/core/project/trash.rs#L355) `TrashDeleted.unused_assets` to omit `_assets/roughs/` so the prose `"N unused images"` toast never counts roughs that the prose Assets drawer cannot display.
- **Merged-spread `prior rough` retention:** Because [`project/assets.rs:16-36`](../src-tauri/src/core/project/assets.rs#L16-L36) scans all `![...](...)` refs in doc bodies, `![prior rough (leading|trailing)](...)` lines stay protected (`refs > 0`) from pruning so `Split spread` stays lossless.
- **Scene-level History restore of pruned roughs (`history.rs:961-964`):** When restoring a single comic scene to an older version, also restore any `_assets/roughs/*` blobs referenced by that version's body that are currently missing on disk (from the same target Git tree under the held `Slot` + `ProjectFs::is_link` check on `_assets`/`_assets/roughs`) so prune → scene restore recovers the rough seamlessly instead of leaving a dead link!
- **Cross-device, Undo-safe & History-off-safe pruning (implemented inside `core/project/storyboard.rs`, reusing `Inner`/`Disk`/`keep_as` so `check-sync-legibility.py`'s `I-live-tree` `FS_RENAME` guard stays green; M2 brief links [`kalem-legibility`](../.claude/skills/kalem-legibility/SKILL.md) for the `trash.rs` `Held::Nothing` change!):**
  1. Replacing/removing a rough never auto-deletes files during the session.
  2. **Complete session-wide Undo protection via `pinnedRoughsField`:** Before listing **and again** right before calling `storyboard_prune_unused_roughs(paths)`, the frontend verifies `!editorSession.isPaused`, calls `await editorSession.flushAll({ force: true })`, re-verifies `!editorSession.isPaused && Object.values(editorSession.docs).every((d) => !d.dirty)` (failing closed and naming the unsaved/orphaned doc in the refusal message if any buffer remains dirty!), computes `exclude` as the union of `state.field(pinnedRoughsField, false)` across every open `EditorState` in `editorSession`, passes `exclude` to `storyboard_unused_roughs(exclude)`, and subtracts `exclude` from `paths` right before calling `storyboard_prune_unused_roughs(paths)`.
  3. **Concurrency & age guards:** Prune serializes against Sync apply using the **store `Slot` lock** (matching [`apply.rs:46-74`](../src-tauri/src/core/project/syncapply/apply.rs#L46-L74), never lazily starting the Sync worker!), excludes any `new_asset_path` belonging to pending refresh/attach tokens (acquiring `token_lock` under `self.inner()` so dedupe-reuse + token registration in `apply_refresh` is atomic with prune's token read!), and only offers roughs whose file mtime is **older than 24 h** (mitigating [`sched.rs:14-36`](../crates/kalem-sync-engine/src/sched.rs#L14-L36) fresh-attach races; note Syncthing/cross-device undo can preserve older mtimes, so users confirm explicitly in the prune dialog).
  4. **Exact lock, flush, checkpoint, rescan, directory-symlink & content-OID verification:**
     - Un-gate `Held::Nothing` out of `#[cfg(feature = "sync")]` in [`trash.rs:208-213,239`](../src-tauri/src/core/project/trash.rs#L208-L213).
     - Take store slot → call `flush_past_rows()` (matching [`trash.rs:282`](../src-tauri/src/core/project/trash.rs#L282)) → under `Slot::On(store)`, run `commit_locked(BeforeDelete)` with **`?`** (propagating `Err` such as `SyncPaused` or `not_durable_yet` to abort cleanly!), inspect `store.head()` directly, and collect `(path, oid)` pairs under `_assets/roughs/` from `files_at(tree)`. Under `Slot::Off(_)` or `store.head().is_none()`, use **`Held::Nothing`**.
     - Acquire `let mut g = self.inner();` → call **`g.rescan()` once inside this held lock** (eliminating any stale-store window between `commit_locked` and ref counting!) → verify `_assets`, `_assets/roughs`, and each candidate leaf file via `ProjectFs::is_link` ([`fs.rs:59`](../src-tauri/src/core/fs.rs#L59), closing `Disk::checked_abs`'s segment-only check!) → validate every candidate strictly matches `_assets/roughs/<single-non-dot-filename>` → recompute refs across **all** store docs, Trash, templates, `research/` Markdown notes, `.kalem/conflicts/`, and `.kalem/recovery/`, plus pending tokens (via `token_lock`), skipping any path with `refs > 0`, pending token reference, or `age < 24 h`.
     - **Content-OID check before unlink:** Under `Slot::On`, read the candidate's bytes and verify `Oid::hash_object(git2::ObjectType::Blob, &bytes) == expected_oid` (matching [`apply.rs:1552-1564`](../src-tauri/src/core/project/syncapply/apply.rs#L1552-L1564) `deletable()`) before unlinking; if unheld or modified externally since the checkpoint—or under `Slot::Off` (`Held::Nothing`)—move it safely to `.kalem/kept/<timestamp>/_assets/roughs/` via `keep_as`!
     - **Honest History-off UI copy:** When History is off, the prune dialog/toast explicitly states roughs were **moved to `.kalem/kept/`** (not permanently deleted/freed, noting `.kalem/kept/` is not in default `.gitignore`).
  5. **Strict lock ordering:** Always decode/normalize **outside** `self.inner()`; inside `self.inner()`, acquire `token_lock` or `storyboard_lock` last (`self.inner() → token_lock` / `self.inner() → storyboard_lock`, never reversed!).

### 5.4 Device-Local `Linked Folder` & Two-Phase `Refresh roughs` (Sanitized Local App Data)
- **Storage path (matching `repos_root` and stronger than `device_dir`):**
  - Base directory: `<app_local_data>/profiles/<p>/storyboard/` when `crate::profile()` is `Some(p)`, else `<app_local_data>/storyboard/` (exact match to `repos_root` at [`commands/project.rs:371-377`](../src-tauri/src/commands/project.rs#L371-L377), never Windows Roaming `app_data_dir()`).
  - File path: `{safe_part(id)}[-{hash(norm_root)[..8]}].json`, reusing [`naming.rs:72-79`](../src-tauri/src/core/project/naming.rs#L72-L79) and **strengthening** `device_dir` ([`git.rs:966-987`](../src-tauri/src/core/git.rs#L966-L987)): because `device_dir` does not disambiguate distinct IDs colliding via `safe_part` **character filtering** (stripping outside `[A-Za-z0-9_-]`, e.g. `a.b` vs `ab`) **or 32-char truncation**, our JSON stores **both** raw `project_id` and `project_root` (compared via `norm_path`). The first folder claims the unsuffixed name; a moved folder takes it over only if its `project_id` matches and the prior root no longer holds that `project_id`; any live duplicate folder OR `safe_part` filtering/truncation collision gets `-<tag>`.
  - Lives in `core/storyboard/roughs.rs` (outside `check-sync-legibility.py`'s `BARRIER_SOURCES`), calls `fs.create_dir_all(&dir)` before `fs.write_atomic(&path, &bytes)` ([`fs.rs:67-71,310-325`](../src-tauri/src/core/fs.rs#L310-L325)), and on corrupt JSON or `version > 1` backs up via `fs.write_atomic(&bak, &raw)` + `fs.remove_file(&path)` (never raw `fs.rename`) before resetting cleanly.
- **Schema (`version: 1`):**
  ```json
  {
    "version": 1,
    "project_id": "<raw kalem.yaml id>",
    "project_root": "/canonical/project/root",
    "chapters": {
      "<doc_id>": {
        "folder": "/abs/local/path",
        "records": {
          "ch01_p01.png": {
            "page_anchor": "last-train",
            "page_index": 0,
            "source_size": 2418902,
            "source_mtime_ms": 1733450000000,
            "source_blake3": "9f86d0...",
            "width": 1440,
            "height": 2048,
            "orientation": 1,
            "asset_path": "_assets/roughs/ch01-p01-a1b2c3d4e5f6.jpg"
          }
        }
      }
    }
  }
  ```
- **True TOCTOU-Free `open_regular_no_follow`, `BoundedSeekFile` & Cloud-Placeholder Safety:**
  - **Cargo promotion:** Promote `libc = "=0.2.191"` (already pinned in `Cargo.lock`) from optional `sync`-only `linux|android` ([`Cargo.toml:34,181-182`](../src-tauri/Cargo.toml#L34)) to non-optional `[target.'cfg(unix)'.dependencies]` (removing `"dep:libc"` from `sync`), and promote `Win32_Storage_FileSystem` on Windows out of `sync` (`gate.sh:3843` `no-sync deps` allows both). Define the Microsoft `IO_REPARSE_TAG_*` u32 constants in `core/storyboard/roughs.rs` (or add `Win32_System_SystemServices`).
  - **Shared `open_regular_no_follow(path)` + `BoundedSeekFile` helper (aligned with [`fs.rs:708-726`](../src-tauri/src/core/fs.rs#L708-L726); used by scan, apply, AND `storyboard_attach_rough(path)`):**
    - Upfront `fstat` / handle metadata check enforces **`size <= MAX_INPUT`** (strictly refusing files over 50 MB!), then wraps the opened `File` in `BoundedSeekFile { file: File, max: MAX_INPUT }` implementing `Read + Seek` (rejecting reads/seeks past `MAX_INPUT`) so `ImageReader::new(BufReader::new(BoundedSeekFile::new(file, MAX_INPUT))).with_guessed_format()` satisfies `BufRead + Seek` cleanly!
    - **Unix (Linux/macOS):** Detect legacy macOS `.name.icloud` stub filenames as `status: 'not_downloaded'`. Open with `libc::O_NOFOLLOW | libc::O_NONBLOCK` (matching [`fs.rs:717`](../src-tauri/src/core/fs.rs#L717) so a swapped FIFO never hangs the thread!), `fstat` the opened fd to verify `S_IFREG` and `size <= MAX_INPUT` (and on macOS check `SF_DATALESS` `0x4000_0000` in `st_flags` on the opened fd—opening does not hydrate iCloud files!), then clear `O_NONBLOCK` via `fcntl` before reading. *(macOS `SF_DATALESS` builds/tests on the macOS lane per [`docs/build/macos.md`](build/macos.md); Linux CI/gate tests `O_NOFOLLOW | O_NONBLOCK`, symlinks, and FIFOs.)*
    - **Windows (zero TOCTOU + verified WOF/Dedup/Cloud reads + `FILE_ID_INFO` fallback!):**
      1. Open with `OpenOptionsExt::custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)` and call `GetFileInformationByHandleEx(FileAttributeTagInfo)` on the **opened handle**.
      2. Reject immediately if `(FileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_OFFLINE)) != 0` (reporting `not_downloaded` for recall/offline without hydrating cloud files, rejecting directories).
      3. If `(FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) == 0`, verify `size <= MAX_INPUT` on the handle and read directly.
      4. If `(FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0` and `ReparseTag` matches the strict **allow-list** (`IO_REPARSE_TAG_CLOUD*`, `IO_REPARSE_TAG_DEDUP`, `IO_REPARSE_TAG_WOF`), reopen via `ReOpenFile(handle, FILE_GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, 0)`—or, **explicit fallback** if `ReOpenFile` does not re-engage `wof`/`dedup`/`cldflt` filters on the tested Windows build: reopen by path without `FILE_FLAG_OPEN_REPARSE_POINT` and immediately verify `GetFileInformationByHandleEx(FileIdInfo)` (`FILE_ID_INFO`: volume serial + 128-bit file ID) matches the first handle identically (zero TOCTOU swap!). Reject symlinks, mount points, `LX_SYMLINK`, `NFS`, and all unknown reparse tags!
      5. **Concrete Windows test execution:** Run the `cargo-xwin`-built `core::storyboard` test executable directly on the Windows host via WSL interop AND add a dedicated `windows-latest` job (separate from `kalem-installer`'s 20-min job at [`ci.yml:132-147`](../.github/workflows/ci.yml#L132-L147), gated to `paths:` touching `src-tauri/src/core/storyboard/**` and `src-tauri/src/core/fs.rs` or nightly while the repo is private) to test `core::storyboard::` including `compact /exe` (WOF) reads & reparse rejections; OneDrive/iCloud cloud-placeholder cases are verified via manual host smoke tests (cannot be provisioned on CI runners).
  - **Rust-owned directory picker (`#[cfg(desktop)]`) & scan/apply folder re-validation:** Expose `storyboard_pick_linked_folder(doc_id)` (opens `tauri_plugin_dialog` folder picker under `#[cfg(desktop)]`, returns `Err(Error::Unavailable(...))` under `#[cfg(not(desktop))]` so M2 Android Clippy compiles cleanly!) and `storyboard_clear_linked_folder(doc_id)` (clears to `null`), with no freeform webview folder setter. Canonicalize & reject filesystem roots, user home root, symlinks, and **any** folder inside the open project root at **pick, scan, AND apply time**!
  - **Pre-scan flush & bounded, streamed, advisory-record scan (`storyboard_scan_linked_folder`):**
    - Before invoking `storyboard_scan_linked_folder`, frontend verifies `!editorSession.isPaused` and runs **`await editorSession.flush(doc_id, { force: true }) === true`** (returning `true` both when already clean on disk and after flushing recent edits / `Ctrl+Z` undos!) and re-verifies `!editorSession.isPaused`.
    - Non-recursive, read-only on linked folder, caps **total directory entries read** (`MAX_DIR_ENTRIES = 2_000`) AND **image files** (`MAX_IMAGE_FILES = 500`), wraps every opened file in `BoundedSeekFile(MAX_INPUT)` after `fstat` size check, streams `blake3::Hasher` in 64 KiB chunks, emits progress events, supports cancellation (`storyboard_scan_cancel`), and stores the scan result in backend memory under a `scan_id` bound to `(open_gen, doc_id)`.
    - **`open_gen` & map clearing:** Bump `open_gen: u64` and clear both scan & refresh-token maps inside the same `state.lock()` block across all three project lifecycle sites: `AppState::close_project` ([`commands/mod.rs:382-396`](../src-tauri/src/commands/mod.rs#L382-L396)), `project_close` ([`commands/project.rs:204-217`](../src-tauri/src/commands/project.rs#L204-L217)), and `replace_open` / `replace_open_drained` ([`commands/project.rs:319-369`](../src-tauri/src/commands/project.rs#L319-L369), specifically `:343-349`)—centralized via one `AppState` helper!
    - **Advisory unchanged fast-skip (handles `Ctrl+Z` & crashes!):** A file counts as `unchanged` ONLY if `(size, mtime)` matches `records` **AND** `record.asset_path` is **still referenced in the chapter's anchored page block** (reusing cached `{ width, height, orientation, source_blake3 }` with zero file read!). If the user undid a previous Refresh (`Ctrl+Z`), the pre-scan flush updates disk and the file is cleanly offered again.
    - **Changed/new files only:** Probe EXIF-oriented dimensions (using a bounded `<= 256 KiB` header parser for JPEG SOF/EXIF-APP1 so scanning 500 JPEGs never triggers `image 0.25.10`'s `JpegDecoder::new` `read_to_end` whole-file read, falling back to `ImageReader::new(BufReader::new(BoundedSeekFile::new(file, MAX_INPUT))).with_guessed_format()` for PNG/WebP/GIF/BMP/TIFF or rare extended EXIF) and stream-hash `source_blake3` only on changed/new candidates (handling FAT/exFAT 2-second mtime jitter).
    - NFC-normalizes and case-folds filenames cleanly for macOS/Windows matching.
    - **Matching & Anchor Resolution:** Match by import record first (`record.asset_path` currently referenced in a page block—correctly handling unlabeled `## Page` blocks after reordering!—then `page_anchor` / filename page number fallback; flag `conflict` when record and filename number disagree).
  - **Two-Phase Atomic Apply + Verified Commit (`storyboard_apply_refresh` → `editorSession.edit` → `flush` → `storyboard_commit_refresh`):**
    1. `storyboard_apply_refresh(doc_id, scan_id, decisions)` accepts **only `(scan_id, entry_index)`** references into the Rust-held scan result (single-component validated names, zero untrusted paths from webview!), re-validates the linked folder, re-opens each selected file via `open_regular_no_follow` + `BoundedSeekFile(MAX_INPUT)`, verifies `source_blake3` matches the scan (refusing silently modified files), normalizes **outside** `self.inner()`, then inside one `self.inner()` block performs the dedupe re-check, symlink check (`ProjectFs::is_link`), write into `_assets/roughs/` via `Inner`/`Disk`, and atomically registers the single-use `refresh_token` under `token_lock` (`self.inner() → token_lock`), bound to `(open_gen, doc_id)` (invalidating any older token for that doc), returning `{ token, replacements }` (anchor-based `{ old_asset_path, target_block_ref, new_asset_path }`, never Rust byte offsets!) **without** writing local app data yet.
    2. Frontend runs `const applied = await editorSession.edit(doc_id, (state) => buildRefreshTransaction(state, replacements), () => project.session === expectedSession)` (with `isolateHistory.of('full')`), re-checks `!editorSession.isPaused`, then runs `const saved = applied && !editorSession.isPaused && await editorSession.flush(doc_id, { force: true })`.
    3. Frontend calls `storyboard_commit_refresh(token)` **only if** `saved === true`, `!editorSession.isPaused`, `project.session === expectedSession`, and the doc's `DocEntry` exists with `!entry.dirty && !entry.orphan && entry.save === 'saved'`; otherwise it aborts without committing and surfaces the save error!

---

## 6. Output, Export & Publish Bridge

### 6.1 `Chapter sheet` (Desktop + Android Script)
- **Lettering only:** Clean page/panel headers + speaker + dialogue/caption/SFX text with **all Markdown emphasis (`*`, `_`), CriticMarkup, footnotes, inline comments, and trailing `\` hard-break markers stripped**.
- **Full script:** Includes `[cues]`, beats, SFX, captions, and dialogue.
- **Safe `.txt` save (`storyboard_sheet_save`):** Actions include `Copy chapter`, per-page `Copy page lettering`, per-bubble click-to-copy, and desktop `Save .txt` backed by **`storyboard_sheet_save(doc_id, mode, out_path)`** (following `sync_kit_save` at [`commands/sync.rs:667`](../src-tauri/src/commands/sync.rs#L667)): Rust generates the text from `core/storyboard/sheet.rs` (zero arbitrary-write primitive from the webview!), enforces the `.txt` extension **before** validating `out_path` through extended `export::check_target` (landing in M3 alongside this command!), and writes via `write_atomic`.

### 6.2 Artist Script & Rough Storyboard PDF (`Typst 0.15.1`)
New IPC command **`comic_export_pdf(doc_id, options: ComicPdfOptions, out_path) -> Result<ComicPdfResult, IpcError>`** (`ComicPdfResult { path, pages, warnings }`) extending [`src-tauri/src/core/export/pdf/mod.rs`](../src-tauri/src/core/export/pdf/mod.rs):
- **Enforced extension & target validation:** Forces the `.pdf` extension **before** validating `out_path` via extended `export::check_target`, and writes via `write_atomic`.
- **Extended `export::check_target` (lands in M3 at [`export/mod.rs:111-134`](../src-tauri/src/core/export/mod.rs#L111-L134) + [`mock-backend.ts:3843`](../src/dev/mock-backend.ts#L3843)):** Extend `check_target` for **all** exports (prose compile, `storyboard_sheet_save`, and `comic_export_pdf`) to refuse:
  - Folders: `manuscript`, `trash`, `codex`, `templates`, **`_assets`, `.kalem`, `.git`, `research`** (canonicalizing the deepest existing parent of both `target` and each blocked folder so non-existent subpaths like `_assets/roughs/out.pdf` are refused even on symlinked macOS `/var` → `/private/var` roots, and comparing folder names **case-insensitively on macOS and Windows**!).
  - Project-root config files (built from existing constants, compared case-insensitively on macOS and Windows): **`kalem.yaml`, `collections.yaml`, `timeline.yaml`, `_folder.yaml`, `.gitignore`, `.gitattributes`**, plus Windows trailing-dot/space normalization, NTFS `:` stream refusal, and 8.3 short-name safety (tested in M3).
  - Update `compile.errInvalidPath` in EN/ID ([`en.json:879`](../src/lib/i18n/en.json#L879), `id.json`) and `mock-backend.ts` in the same M3 commit.
- **Parameterized JSON-only Typst World:** `BookWorld` already reads JSON-only `/book.json` ([`pdf/mod.rs:270-296`](../src-tauri/src/core/export/pdf/mod.rs#L270-L296)) and hard-wires `TEMPLATE` at `:19,288,291`. Parameterize it to accept `&'static str` template source (`comic.typ`), keeping all user text strictly in JSON data (zero Typst code injection) and mounting only the chapter's resolved `_assets/roughs/` images under **synthetic virtual image IDs** (`rough-0.jpg`, `rough-1.jpg`, …) so `VirtualPath::new` ([`pdf/mod.rs:279-285`](../src-tauri/src/core/export/pdf/mod.rs#L279-L285)) can never panic on unusual filenames!
- **CJK Font Fallback & `CompileWarning::GlyphsMissing`:** Uses `system_fonts()` (backed by `bundled_fonts()` Libertinus Serif) with CJK fallback families (Noto Serif/Sans CJK, Yu Gothic/Mincho, Hiragino, PingFang, Meiryo). Add `CompileWarning::GlyphsMissing { script: String }` in [`model/output.rs:119-123`](../src-tauri/src/core/model/output.rs#L119-L123) (with `ts-rs`, [`compile.svelte.ts:118`](../src/lib/stores/compile.svelte.ts#L118) `warningText`, `mock-backend.ts`, and EN/ID i18n) when non-Latin/CJK characters lack font coverage.
- **Two Modes & Graceful Fallback:**
  1. **Artist Script PDF:** A4/Letter script with folio/side badges, turn markers, panel numbers, cues, beats, dialogue/SFX/captions, and per-panel draw/letter checkboxes.
  2. **Rough Storyboard PDF:** Spread-paired (or single-page) proof layout honoring R→L vs L→R spread order, embedding `_assets/roughs/*.jpg` alongside panel text; any missing or undecodable rough degrades cleanly to the typographic wari card + `CompileWarning::ImagesSkipped`.

### 6.3 Publish Studio Seam (Zero Coupling Now)
- Finished manga hosting, CSAM scanning, and L1/L2 DRM stay strictly in `kalem-publish` (`studio.kalem.ink`).
- When the `kalem → publish` client lands, `type: comic` docs will surface `"Open Studio to upload finished pages"` via Publish's `POST /v1/auth/studio-code` handoff.

---

## 7. Desktop vs. Android Scope (v0.2.0)

| Capability | Desktop (Linux/Win/macOS) | Android (Phone/Tablet) |
|---|---|---|
| `Script` editing (CM6 `comicMode` + Codex) | Full + Rough/Lettering companion pane | Full mobile editor (no side companion pane) |
| `Storyboard` spread grid + merge/split + drag reorder | Full | Deferred post-0.2.0 |
| `Read` spread/page preview + wari fallback + dialogue | Full (keyboard + zoom) | Full (touch swipe R→L/L→R + lazy spread decoding + dialogue drawer + hardware Back) |
| `Attach rough…` / drag-drop onto card | Full | Deferred post-0.2.0 |
| `Refresh roughs` (`Linked folder`) | Full | Desktop-only (`#[cfg(not(desktop))]` returns `Unavailable`) |
| `Chapter sheet` (Copy / `.txt`) | Full (`Copy` + `storyboard_sheet_save`) | `Copy` (clipboard) |
| Comic PDF export (Artist Script / Rough Storyboard) | Full | Deferred post-0.2.0 |
| `720px` companion layout beside drawing app | Automatic breakpoint (`<= 780px`, comic docs, `:not([data-platform='android'])`) | N/A |

All Android UI obeys [`docs/mobile.md`](mobile.md) (`data-platform="android"`).

---

## 8. IPC Surface & Module Layout

All new commands and DTO updates are mirrored across [`src/lib/ipc/contract.md`](../src/lib/ipc/contract.md), [`src/lib/ipc/index.ts`](../src/lib/ipc/index.ts), [`src/lib/ipc/types/commands.ts`](../src/lib/ipc/types/commands.ts), `ts-rs` exports, and [`src/dev/mock-backend.ts`](../src/dev/mock-backend.ts).

### 8.1 Rust (`src-tauri/src/`)
- `core/storyboard/` (pure Rust, sans-UI, outside `check-sync-legibility.py` `BARRIER_SOURCES`):
  - `ast.rs` — lossless Markdown parser & canonical serializer (span masking, unterminated-comment warning, escaped `spread-meta`, Unicode derived-property + short-caseless + localized EN/ID/JA reserved-word + Codex speaker classifier, CRLF/BOM preservation).
  - `engine.rs` — spread slot allocator, folio math, straddle diagnostics, `[reveal]` checker, chapter continuation helper.
  - `sheet.rs` — markup-stripped `Lettering` and `Full script` formatters.
  - `roughs.rs` — `prepare_rough` (1-permit decode semaphore, `PIPELINE_VERSION || source` hash, `into_decoder()` + explicit `limits.reserve(decoder.total_bytes())` + `decoder.set_limits(limits)` at `10_000×10_000`/`256 MiB`, two-stage `thumbnail` → `pub(crate) scale_down` before `apply_orientation`, metadata strip, white-paper alpha composite, ≤1600px JPEG q78), `open_regular_no_follow` + `BoundedSeekFile` (Unix `O_NOFOLLOW | O_NONBLOCK` + macOS `fstat` `SF_DATALESS`/`.icloud`; Windows `FILE_FLAG_OPEN_REPARSE_POINT` + handle allow-list + `ReOpenFile` / `FILE_ID_INFO` fallback), bounded header-only JPEG SOF/APP1 probe, sanitized local app-data store (`project_id` + `project_root`), and streamed/cancellable scanner/matcher.
- `core/project/storyboard.rs` (inside `core/project/`, reusing `Inner`/`Disk`/`keep_as` + `Held::These`/`Held::Nothing` to satisfy `check-sync-legibility.py`'s `I-live-tree` barrier):
  - Rough writes into `_assets/roughs/` (`*-{hash12}(-[0-9]+)?.jpg` never-overwrite dedupe, attach-reuse `token_lock` pin protection, `ProjectFs::is_link` check on `_assets`/`_assets/roughs`/leaf), `storyboard_roughs_list`, and Slot-serialized / `flush_past_rows` / post-commit `rescan()` / OID-verified / History-off-safe `storyboard_unused_roughs` / `storyboard_prune_unused_roughs`.
- `core/export/pdf/comic.rs` + `comic.typ` — Typst Artist Script & Rough Storyboard PDF generator over parameterized `BookWorld` with synthetic virtual image IDs.
- `commands/storyboard.rs` (thin Tauri IPC commands):
  - `project_storyboard_set(defaults)` — `kalem.yaml` `storyboard:` update (`config.rs`-style patch + `reads_back` fallback).
  - `doc_set_meta` (extended `MetaPatch` with `doc_type` & `comic`; `DocMeta` gains `doc_type`, `compile`, & `comic` via `DocStore::meta_of`).
  - `project_create` (extended optional `template?: 'novel' | 'comic'` & `lang?: string`, desktop + Android).
  - `storyboard_roughs_list()` — lists `_assets/roughs/*` with ref counts.
  - `storyboard_attach_rough(doc_id, name, bytes_b64 | path)` — pre-decode cap / `open_regular_no_follow` + `BoundedSeekFile(MAX_INPUT)` + decode outside `self.inner()` + write/reuse-pin inside `self.inner()`.
  - `storyboard_linked_folder_get(doc_id)` / `storyboard_pick_linked_folder(doc_id)` (`#[cfg(desktop)]`) / `storyboard_clear_linked_folder(doc_id)`.
  - `storyboard_scan_linked_folder(doc_id)` / `storyboard_scan_cancel()` — streamed, cancellable scan bound to `(open_gen, doc_id)` (centralized `AppState` clear on `close_project`, `project_close`, & `replace_open_drained`) returning `scan_id` + match/conflict/unchanged/not_downloaded/oriented-landscape plan.
  - `storyboard_apply_refresh(doc_id, scan_id, decisions)` → `{ token, replacements }`, followed by `storyboard_commit_refresh(token)` only after verified CM6 edit + `!isPaused` + verified `flush() === true`.
  - `storyboard_prev_chapter_end(doc_id)` — `{ title, side, folio } | null`.
  - `storyboard_unused_roughs(exclude)` / `storyboard_prune_unused_roughs(paths)`.
  - `storyboard_sheet_save(doc_id, mode, out_path)` — Rust-generated `.txt` (enforced before `check_target`) + `write_atomic`.
  - `comic_export_pdf(doc_id, options: ComicPdfOptions, out_path) -> ComicPdfResult` — enforces `.pdf` before extended `export::check_target` + `write_atomic`.

### 8.2 Frontend (`src/`)
- `src/lib/storyboard/` (dynamically imported via `const { ... } = await import(...)` only on active comic docs):
  - `ast.ts`, `engine.ts`, `sheet.ts` — mirrored TypeScript parser, spread engine, and sheet formatter pinned to `src-tauri/tests/fixtures/contract/storyboard.json`.
  - `store.svelte.ts` — reactive `$state` `docRev` subscriber, `storyboardRoughs` refetched on `ASSETS_CHANGED` & local commands, two-phase verified refresh coordinator, layout undo helper.
- `src/lib/editor/extensions/comic.ts` — dynamically loaded CM6 comic syntax decorations + compact inline rough chips; base `setup.ts` holds only lightweight `comicMode` facet, referentially stable `compartments.{comicMode,comicExt}`, and always-on `pinnedRoughsField` (~15 lines, zero storyboard imports); `imageSpots.ts` & `paragraphs.ts` check `comicMode`; 1-arg `applyEditorMode(view)` reads `view.state.facet(imageDocId)` via `untrack`-wrapped `editorMode.isComic`.
- `src/lib/components/storyboard/` (dynamically loaded) — `StoryboardBoard.svelte`, `StoryboardRead.svelte` (lazy spread decoding), `StoryboardInspector.svelte`, `ScriptCompanion.svelte`, `LayoutPopover.svelte`, `RefreshRoughsDialog.svelte`, `ChapterSheetDialog.svelte`, `ComicPdfDialog.svelte`.

---

## 9. Security, Privacy, Help/Guide & Gate Invariants

1. **Zero path or metadata leaks:**
   - Device-local linked folders live in `<app_local_data>[/profiles/<p>]/storyboard/{safe_part(id)}[-<tag>].json` (outside the project folder), verified by tests proving traversal `id`s are sanitized, duplicated project folders & `safe_part` filtering/truncation collisions are disambiguated, and zero linked-folder paths appear inside the project directory, Git, `kalem-sync`, or third-party cloud folders.
   - EXIF/GPS/XMP metadata is stripped on every normalized rough JPEG.
2. **Symlink, FIFO, cloud-placeholder, TOCTOU & target safety:**
   - `open_regular_no_follow` + `BoundedSeekFile(MAX_INPUT)` compiles on default Linux, macOS, and Windows (promoted `libc` with `O_NOFOLLOW | O_NONBLOCK` + `fstat` regular/size check, macOS `fstat` `SF_DATALESS`/`.icloud`, Windows `FILE_FLAG_OPEN_REPARSE_POINT` + handle-based directory/recall/offline/allow-list reparse-tag check + `ReOpenFile` / `FILE_ID_INFO` fallback).
   - Rust-owned `storyboard_pick_linked_folder` (`#[cfg(desktop)]`) rejects system/home/project-root folders at pick, scan, AND apply time; `apply_refresh` accepts only `(scan_id, entry_index)` into Rust-held scan entries; scan caps total dir entries (`2_000`) and image files (`500`), probes changed JPEGs via bounded header parser, and apply re-verifies `source_blake3` before verified two-phase commit.
   - `storyboard_prune_unused_roughs` runs inside `core/project/storyboard.rs`, serializes via store `Slot` lock (never starting Sync worker), runs `flush_past_rows()`, propagates `commit_locked` errors (`?`), runs `g.rescan()` inside the held `self.inner()` lock, checks `_assets`, `_assets/roughs`, and leaf files via `ProjectFs::is_link`, verifies `Oid::hash_object(bytes) == oid` before unlink on `Slot::On`, uses un-gated `Held::Nothing` on `Slot::Off` (moving to `.kalem/kept/` with honest UI copy), checks refs across store/Trash/templates/`research/`/`.kalem/conflicts/`/`.kalem/recovery/` + pending refresh/attach tokens (atomic via `self.inner() → token_lock`), requires >24 h age, and protects every open doc's full undo chain via always-on `pinnedRoughsField`.
   - Extended `export::check_target` blocks `_assets/`, `.kalem/`, `.git/`, `research/`, and root config files (`kalem.yaml`, `collections.yaml`, `timeline.yaml`, `_folder.yaml`, `.gitignore`, `.gitattributes`, case-insensitive on macOS/Windows, including non-existent subpaths on symlinked roots and Windows trailing-dot/space/stream/8.3 forms) for all exports (`comic_export_pdf` forcing `.pdf`, `storyboard_sheet_save` forcing `.txt` before target validation, and prose compile).
3. **Per-milestone adversarial review (`AGENTS.md` compliance):**
   - Run a fresh read-only [kalem-skeptic](../.claude/skills/kalem-skeptic/SKILL.md) review before gating/landing **M2** (prune / `Held::Nothing` / `open_regular_no_follow` / app-data writes), **M3** (extended `export::check_target` + `storyboard_sheet_save`), **M4** (`comic_export_pdf` file writes), AND **M5** (pre-release full surface), and link M2's `trash.rs` brief to [kalem-legibility](../.claude/skills/kalem-legibility/SKILL.md).
4. **No-AI, No-Sync & Bundle isolation:**
   - Zero AI imports in Storyboard (`bun scripts/check-noai.ts` passes).
   - Zero changes to `kalem-sync-engine`, `.gitignore`, `git.rs`, `staging.rs`, `eligibility.rs`, `history.rs`, or `syncapply/apply.rs` (`python3 scripts/check-sync-legibility.py` stays green).
   - Destructured dynamic `import()` keeps startup bundle growth under `check-bundle.ts`'s `16_384 B` `STARTUP_JUMP` budget and satisfies `check-dead-code.sh`.
5. **Help, Guide & Localization (`AGENTS.md`):**
   - Full EN & ID keys in `src/lib/i18n/{en,id}.json` (`bun scripts/lint-i18n.ts`), including `status.{outline,rough,pencils,inks,lettered}`, updated `compile.errInvalidPath`, and 16-bit B4 / HEIC refusal guidance.
   - In M5: update `src/lib/help/entries.json` (EN + ID + `android` overrides + valid `show` targets), add/update desktop and `.android.md` guide scenes (evaluating `12-your-files.sync*.md` for `_assets/roughs/`), update `check_tree` in `src-tauri/src/core/tests/guide.rs:50-97`, and bump only the guide-version constant(s) (`BASE_GUIDE_VERSION` / `ANDROID_GUIDE_VERSION` in [`guide.rs:10-12`](../src-tauri/src/core/guide.rs#L10-L12)) whose scenes changed.

---

## 10. Phased Implementation Milestones & Exit Gates

*(Tracked under parent issue **`#18`** — reference `Refs #18` on M1–M4 commits and `Closes #18` on M5 per `AGENTS.md`.)*

1. **M1 — Design Records, Core Grammar, Spread Engine, DTOs & Starter Template:**
   - Add `ARCHITECTURE.md` §14 + `SPEC.md` addenda; implement `core/storyboard/{ast,engine,sheet}.rs`, `src/lib/storyboard/{ast,engine,sheet}.ts`, shared `src-tauri/tests/fixtures/contract/storyboard.json`, `ProjectInfo.storyboard` / `BinderNode.comic` / `DocMeta.{doc_type,compile,comic}` (manual `Default`, `DocStore::meta_of`) / `MetaPatch` (`deserialize_with = "nullable"`, `#[ts(optional)]`) + `binder.applyMeta` + `edit_yaml_lines_in`, `kalem.yaml` `storyboard:` defaults, Comic starter template (`template` + `lang` on `project_create`, comic `status_ink` + i18n), explicit `type: comic` + `compile: false` on creation & `comic → prose` `compile: null` reset, 3-site comic compile skip (`plan.rs`, `compile.svelte.ts`, `mock-backend.ts`), `<!-- spread-meta -->` case in `contract/counts.json`, and IPC contract/types updates.
   - *Exit gate:* Rust + Vitest pass 100% of `contract/storyboard.json` + `contract/counts.json` + lossless round-trip tests (astral CJK, Cyrillic/Greek, emoji, `U+3000`, CRLF, BOM, CriticMarkup crossing blocks, unterminated `<!--`, `-->` in labels, `NOTE:`/`CATATAN:`/`場所：`/`背景：`/`効果音：`/`Close-up:` beats, URLs, `[^id]:`, `## Page-turn notes`, full-width `：`, `\` continuations); frontmatter-only external change triggers `TreeChanged`; live `binder.applyMeta` updates `doc_type`/`compile`/`comic` in `binder.tree`.
2. **M2 — Rough Pipeline, E6 History Measurement & Safe Two-Phase `Refresh roughs`:**
   - Link brief to `kalem-legibility` (for `trash.rs` `Held::Nothing`); promote `libc` (`cfg(unix)`) + Windows `Win32_Storage_FileSystem`; un-gate `Held::Nothing` in `trash.rs`; expose `pub(crate) scale_down` in `assets.rs`; implement `prepare_rough` (1-permit semaphore, `PIPELINE_VERSION || source` hash, `into_decoder()` + explicit `limits.reserve(decoder.total_bytes())` + `decoder.set_limits(limits)` at `10_000×10_000`/`256 MiB`, two-stage `thumbnail` → `scale_down` before `apply_orientation`, metadata strip, white-paper alpha composite, ≤1600px JPEG q78, `*-{hash12}(-[0-9]+)?.jpg` never-overwrite collision rule), `open_regular_no_follow` + `BoundedSeekFile(MAX_INPUT)` (upfront `fstat` size check, Unix `O_NOFOLLOW | O_NONBLOCK` + FIFO/symlink checks, macOS `fstat` `SF_DATALESS`/`.icloud`, Windows `FILE_FLAG_OPEN_REPARSE_POINT` + handle allow-list + `ReOpenFile` / `FILE_ID_INFO` fallback), bounded JPEG header probe, sanitized local app-data store (`repos_root` parity + stronger `project_id`/`project_root` disambiguation, `create_dir_all` + `write_atomic` + non-rename `.bak`), streamed/cancellable scan (`scan_id` bound to `(open_gen, doc_id)`, centralized `AppState` clear on `close_project`, `project_close`, & `replace_open_drained`) + advisory unchanged check, two-phase `storyboard_apply_refresh` / `storyboard_commit_refresh`, `#[cfg(desktop)]` `storyboard_pick_linked_folder`, and `core/project/storyboard.rs` rough writes (decode outside `self.inner()`, attach-reuse `token_lock` pin guard, `ProjectFs::is_link` dir/leaf check) + Slot/`flush_past_rows`/post-commit `rescan()`/OID-verified pruning.
   - *Exit gate:* Fresh read-only **`kalem-skeptic` review** before gating/landing; unit & integration tests prove: (a) transparent PNG composites white, 8-bit 600-DPI B4 RGBA fits peak working-set budget (~350–400 MiB) while a 10k×10k 16-bit TIFF bomb is refused by `limits.reserve` + `set_limits`, (b) EXIF-rotated portrait JPEG probes portrait via bounded header read and normalizes upright with EXIF stripped, (c) traversal `project_id`, `safe_part` filtering (`a.b` vs `ab`) & 32-char truncation collisions, and duplicated project folders isolate cleanly in local app data with zero paths inside the project dir, (d) E6 Synced History test measures 0 extra blob bytes for live roughs + logs exact churn bytes for 40-page × 20-refresh churn, and two-device Sync prune deletes cleanly with **0 files in `.kalem/kept/` when peer History is on**, (e) `commit_locked` `Err` aborts prune, symlinked `_assets`/`_assets/roughs` fails closed, externally modified roughs move to `.kalem/kept/`, pending refresh/attach tokens are excluded atomically from prune, and `Slot::Off` moves to `.kalem/kept/`, (f) un-committed `storyboard_apply_refresh` does not advance records and post-commit `Ctrl+Z` + flush re-offers the file on next scan, (g) symlink / FIFO / `MAX_INPUT + 1` / modified-mid-modal / 2001-entry / inside-project-root scans fail closed; Windows host execution (via WSL interop of `xwin`-built `core::storyboard` test binary + dedicated `windows-latest` CI job in `.github/workflows/ci.yml`) verifies `compact /exe` (WOF) reads & reparse rejections (OneDrive/iCloud placeholder checks run as manual host smoke tests), (h) default Linux, Windows (`cargo-xwin`), and Android Clippy + `check-sync-legibility.py` all pass.
3. **M3 — Desktop UI, Extended `check_target` & `storyboard_sheet_save`:**
   - Register `storyboard` flag in `src/lib/flags.ts` (`default: false`, updating `example.removeBy`); extend `export::check_target` (`export/mod.rs:111-134` + `mock-backend.ts:3843` + EN/ID `compile.errInvalidPath`) for `_assets`/`.kalem`/`.git`/`research` and root config files (`kalem.yaml`, `collections.yaml`, `timeline.yaml`, `_folder.yaml`, `.gitignore`, `.gitattributes`, case-insensitive on macOS/Windows, symlinked-root canonicalization, Windows trailing dots/spaces/streams/8.3); implement `storyboard_sheet_save` (`.txt` forced before `check_target`); implement 1-arg `applyEditorMode(view)` reading `view.state.facet(imageDocId)` via `untrack`-wrapped `editorMode.isComic` + referentially stable `compartments.{comicMode,comicExt}` + `$derived` `activeDocType` in `App.svelte:182-189` + always-on `pinnedRoughsField` in `setup.ts` + lightweight `comicMode` facet (`imageSpots.ts`, `images.ts`, `paragraphs.ts`), final-state `editorSession.flush() -> Promise<boolean>` + `editorSession.isPaused` + `editorSession.edit(id, buildSpec, isCurrent)` (non-activating load mirroring `:181-184` with `#base`, session re-check), pre-scan flush & `!isPaused` re-checks + `pinnedRoughsField` union `exclude` subtraction before prune, destructured dynamic `import()` for Storyboard views/dialogs/`extensions/comic.ts`, `[data-storyboard-drop]`, CM6 `isolateHistory.of('full')` single-step Undo + unfocused `Mod-z` + layout undo, `storyboardRoughs` refetch on `ASSETS_CHANGED`, two-phase verified refresh, Binder/Card/TargetMeter comic badges, `780px` desktop-comic companion breakpoint, `mock-backend.ts` parity, and `kalem-verify` targeted dev-server E2E command.
   - *Exit gate:* Fresh read-only **`kalem-skeptic` review** over extended `export::check_target` & `storyboard_sheet_save` before gating/landing; Rust tests verify extended `check_target` refuses `_assets/roughs/out.txt`, `.kalem/out.txt`, `.git/out.txt`, `research/out.txt`, `kalem.yaml`, and `timeline.yaml` (case-insensitively on macOS/Windows, on symlinked roots, and Windows trailing-dot/space/stream/8.3 paths); targeted dev-server Playwright specs (`KALEM_E2E_DEV_SERVER=1 VITE_KALEM_FLAG_STORYBOARD=1`) pass create comic chapter, live prose↔comic switch, Script typing (`Enter`/`Shift+Enter`/IME/CRLF), reorder/merge/split + single-step Undo, open-delete-prune-Undo, background-Sync-rebase-prune-Undo (`pinnedRoughsField`), prune → scene History restore (restoring roughs + missing-rough chip/card fallback), straddle & reveal diagnostics, attach/refresh roughs (including clean-doc pre-scan flush, failed-save non-commit, and post-commit `Ctrl+Z` + flush re-offer) + `ASSETS_CHANGED` live reload, lettering copy & `.txt` save (markup stripped), `720px` companion layout, zero desktop visual rebaselines (`720×480` preserved), `axe()` (0 violations), `check-dead-code.sh`, and `check-bundle.ts` within `STARTUP_JUMP`.
4. **M4 — Comic PDF Export (Typst) & Android `Script` + `Read` Parity:**
   - Parameterize `BookWorld` with synthetic virtual image IDs + add `comic.typ` (Artist Script + Rough Storyboard PDF, `.pdf` enforced before extended `check_target`, CJK fallback + `CompileWarning::GlyphsMissing`, wari fallback on missing roughs); implement Android `Script` `comicMode` + lazy-decoded touch `Read` preview + lightweight `back.ts` / `MobileShell.svelte` Back integration.
   - *Exit gate:* Fresh read-only **`kalem-skeptic` review** over `comic_export_pdf` file writes & Typst `BookWorld` isolation before gating/landing; Rust PDF tests validate multi-page Artist Script & Rough Storyboard PDFs (R→L & L→R spreads, embedded rough JPEGs, wari fallback, `GlyphsMissing` warning, `.pdf` enforcement, and `check_target` refusal of `_assets/roughs/out.pdf`, `.kalem/out.pdf`, `.git/out.pdf`, `research/out.pdf`, `kalem.yaml`, `timeline.yaml`); mobile dev-server Playwright specs pass Android phone/tablet `Script` + `Read` + Back flows.
5. **M5 — Help, Guide, Final Skeptic Review, Flag Removal & Full Production Gate (`0.2.0`):**
   - Add EN/ID Help (`entries.json` + Android overrides) + desktop & `.android.md` Guide scenes + bump changed guide-version constants + update `tests/guide.rs`; run final read-only [kalem-skeptic](../.claude/skills/kalem-skeptic/SKILL.md) review over the complete integrated surface; **remove** the `storyboard` flag & `isEnabled('storyboard')` guards (keeping `example`), remove `test.skip(...)` from storyboard E2E specs, add `STORYBOARD_MARKER` to `LAZY_VIEWS` in `check-bundle.ts`; run full production `scripts/gate.sh` (prod-mock Playwright E2E, Android Gradle/Clippy, `check-bundle.ts`, `check-dead-code.sh`, `check-sync-legibility.py`, `check-noai.ts`).
