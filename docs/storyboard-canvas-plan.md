# Kalem 0.2.x — Storyboard Minimal Stroke Canvas ("Name Pad") Plan (`docs/storyboard-canvas-plan.md`)

**Status:** Approved v1.4 (2026-12-10) — Cleared Round 4 two-model adversarial review (**Neon high 9.1 / 10**, **Opus high 8.6 / 10**, **zero blockers** from both) with all final R4 path/wording refinements folded in. Ready for C1.  
**Target branch:** `main` (builds directly on Kalem 0.2.0 Storyboard `d6ce9905`, isolated from `release/0.1`).  
**Companion docs:** [storyboard-plan.md](storyboard-plan.md), [SPEC.md](../SPEC.md), [ARCHITECTURE.md](ARCHITECTURE.md), [sync.md](sync.md), [mobile.md](mobile.md).

---

## 1. Product Goal, Scope & Explicit Non-Goals

Kalem Storyboard 0.2.0 (`d6ce9905`) shipped scripting, spread/turn pacing, external rough linking/refresh, Chapter Sheet export, and Typst Comic PDF export. **Name Pad** adds a fast, minimal, Sync-friendly **stroke-based thumbnailing canvas** directly inside Storyboard so manga/comic creators can sketch *name* (ネーム) roughs on **Desktop, Android Tablet, and Android Phone** without leaving Kalem, while preserving full round-trip handoff to Clip Studio Paint / Procreate.

> **Governance note:** This `0.2.x` plan explicitly amends [storyboard-plan.md](storyboard-plan.md) §1.2 #1 (*"No built-in drawing or vector-inking canvas"* for `0.2.0`) by adding a bounded rough *name* pad while keeping full inking/painting/screentones strictly outside Kalem. Before landing C1, record [`docs/ARCHITECTURE.md`](ARCHITECTURE.md) §14 **#71** (covering `.ksketch.json`, direct `tiny-skia = "=0.12.0"` dependency, `![rough underlay](...)`, and `SKETCH_SAVED` IPC event) and update [`SPEC.md`](../SPEC.md), [`src/lib/ipc/contract.md`](../src/lib/ipc/contract.md), and `NO_MENTIONS` in [`src/dev/mock-backend.ts:600`](../src/dev/mock-backend.ts#L600).

### 1.1 Locked Product & Visual Decisions
1. **Entry & workspace:** Full-focus `<SketchSheet>` overlay mounted at top level (sibling in `StoryboardWorkbench.svelte` with top priority at `StoryboardWorkbench.svelte:76-81`, outside `StoryboardBoard` keyboard handlers and outside `StoryboardRead` swipe handlers), launched from any Board card, Storyboard Inspector, or Read page (Desktop + Android Tablet + Android Phone). Includes a collapsible Script reference strip (side panel on `≥ 720px`, collapsible bottom sheet on `< 720px`) and Prev/Next page navigation.
2. **Locked visual direction (user-approved, Utsuwa chrome `--bg`, `--bg-raise`, `--ink`, `--akari`, `--shu`, `--line`):**
   - **Paper surface in Dark mode:** Warm off-white paper (`#f8f6f1`) on a dark drafting desk in Dark mode, with a 1-tap **"Dim paper"** toggle (`#e6e2d8`, ~85% warm paper, session/UI preference — never changes exported PDF/PNG paper white) so ink colors always match export without blinding at night.
   - **Classic Japanese *Name* 4-ink palette:** Sumi black (`#1b1a18`), non-photo cyan-blue (`#3b82c4`), soft graphite gray (`#8a867e`), editorial vermilion red (`#c44536`, echoing Kalem's `--shu`).
   - **Board & Read thumbnails:** Clean paper thumbnail matching external rough cards (guides hidden on thumbnails), with a subtle tiny pen-icon indicator denoting an editable sketch.
3. **Toolset ("Classic Name Pad" — ruthlessly bounded):**
   - **Pen:** 4 fixed inks (`black`, `blue`, `gray`, `red`), 3 fixed stroke widths (`fine`, `med`, `bold`), pressure-sensitive variable-width ink ribbon.
   - **Stroke Eraser:** Spatial hit-test removing whole strokes or frames (records tombstones for Sync combine; Undo re-mints fresh IDs — see §3.3).
   - **Panel Box & Gutter Knife:** Drag-to-place vector panel rectangles (snapped to trim/safe margins and nearby edges) plus a straight-line **Gutter Knife** that splits crossed panel boxes horizontally or vertically with a standard manga/comic gutter gap.
   - **2 Fixed Layers:** `rough` (defaulting to blue ink, dimmable opacity & visibility toggle) and `ink` (defaulting to black ink, visibility toggle).
   - **Guides:** Optional faint trim / safe-margin / 2-up spread center-gutter guide (not exported by default, hidden on Board/Read thumbnails).
   - **Undo / Redo:** Per-session command stack (stroke add, frame add/split, erase, layer toggle/clear).
4. **Storage & external rough coexistence:**
   - Canonical strict JSON stroke file under `_assets/roughs/sk-<12 lowercase hex>.ksketch.json`, referenced via the **exact existing Markdown syntax** `![rough](../_assets/roughs/sk-<id12>.ksketch.json)`.
   - Stable mutable filename updated atomically via `Disk::write` (never dirties the chapter `.md` on every autosave; serialized one stroke/frame/tombstone per line for clean Git diffs & delta compression; keeps Sync to one compact 10–30 KB file per page).
   - **Trace over underlay:** Clicking **Sketch** on a page that already has an external `.jpg` rough prompts: **Trace over locked reference underlay** (writes `![rough underlay](../_assets/roughs/<leaf>.jpg)` in the chapter block header AND records validated `<leaf>.jpg` in `sketch.underlay` at 25% opacity with eye toggle + Clear underlay) or **Start blank sketch** (replaces link and removes any stale `![rough underlay](...)`; old `.jpg` recoverable via Undo/History). Keeping `![rough underlay](...)` in Markdown protects the traced `.jpg` even on older `0.2.0` peers while actively attached (once Refresh or Merge moves the sketch to `![prior rough]` and clears `![rough underlay]`, `0.2.x`'s transitive JSON scan protects it; on a mixed `0.2.0` peer, prune moves it safely to `.kalem/kept/` or History).
   - **Refresh roughs safety:** When M2's **Refresh roughs** imports an inked external image onto a folio whose current `![rough]` is a `.ksketch.json`, Kalem preserves the replaced sketch in `![prior rough (leading)]` (and clears any stale `![rough underlay](...)` on the block). If `prior_rough_leading` is already occupied, `RefreshRoughsDialog.svelte` surfaces a confirmation / skip toggle **before** invoking pure `buildRefreshTransaction` (and `refreshAlreadyApplied` at `mutations.ts:357-374` checks compatibility).
   - **"Export roughs to folder" (Desktop-only in v1):** Uses a Rust-owned native folder picker (`tauri_plugin_dialog::DialogExt::blocking_pick_folder()`, matching [`commands/storyboard.rs:105,113`](../src-tauri/src/commands/storyboard.rs#L105-L113) — no free-text path from webview) validated by `safe_io::validate_linked_folder`, and always writes into a **new timestamped subfolder** (`kalem-roughs-YYYYMMDD-HHMMSS/`) — never overwriting existing inked art. `.ksketch.json` renders to numbered 1600px PNGs (`p01.png` / `p02-03.png`); `.jpg` roughs copy cleanly as `p01.jpg` / `p02-03.jpg`. Hidden on Android/mobile in v1.
5. **Spread merge magic:** Merging two pages where at least one is a `.ksketch.json` and neither is a `.jpg` creates a 2-up spread `.ksketch.json` **first**, then applies `buildMergeSpreadSpec` in **one atomic CM6 transaction** (preserving single-step `Ctrl+Z`), placing leading & trailing sketches in their RTL/LTR halves while keeping both originals in `![prior rough (leading)]` / `![prior rough (trailing)]`. When a `.jpg` half is involved, existing M3 merge behavior applies without hiding the `.jpg`.
6. **Sync engine untouched:** Zero edits to `crates/kalem-sync-engine/` or `crates/kalem-sync-crypto/`. Per-stroke/frame IDs + `tombstones[]` power 1-click **"Combine both sketches"** (or Keep mine / Keep theirs) for both `.kalem/conflicts/` copies and live `expected_hash` races.

### 1.2 Explicit Non-Goals
1. **Not a drawing/inking studio:** No custom brush engines, blending modes, raster pixel painting, screentones, liquify, 3D models, custom layer stacks, or CMYK/print-DPI export.
2. **No lasso/transform or speech-bubble stamps in v1** (can be revisited later without breaking schema v1).
3. **No untrusted SVG storage or browser-based PDF rasterization:** `.ksketch.json` is the sole canonical format; Rust renders deterministic SVG directly for Typst PDF and pure-Rust PNGs via already-in-graph `tiny-skia = "=0.12.0"` (`Pixmap::encode_png()`).
4. **No changes to prose `_assets/`:** Regular prose image assets (`assets::is_image_path`) remain strictly raster-only. Comic chapters carry `compile: false`; if a `.ksketch.json` link is manually pasted into a prose chapter, prose compile (`ir.rs:720-723`) intentionally ignores it as non-raster and falls back safely to alt text.

---

## 2. Canonical `.ksketch.json` Format, Serialization & Hard Limits

### 2.1 File Naming, Identity & Single Canonical Format
- Directory: `_assets/roughs/` (same folder as M2 `.jpg` roughs).
- **Exact canonical filename pattern (both Rust & TS):** `^sk-[0-9a-f]{12}\.ksketch\.json$` (strictly lowercase hex — prevents case-fold twin collisions on Windows/macOS).
- **Atomic non-overwriting create through `Disk`:** Un-gate the existing `install_new` / `no_replace` / `rename_new_once` / `link_new_once` path from `#[cfg(feature = "sync")]` across [`src-tauri/src/core/fs.rs:73-125,219-263,276-300,590-680,754-782,1151-1165,1243-1250`](../src-tauri/src/core/fs.rs#L73-L125) (`path_is_free`, `unique_tmp`, OS helpers, `StdFs`, `FaultFs`, `NoSyncFs`) and [`src-tauri/src/core/volatile_fs.rs:1060-1099`](../src-tauri/src/core/volatile_fs.rs#L1060-L1099) (`VolatileFs`), expose `ProjectFs::write_new_atomic(&self, path, data)` as a **provided default method** (unique temp file + `install_new`, so all 16 `impl ProjectFs` test doubles keep compiling with zero TOCTOU race in non-`sync` builds), and add `Disk::write_new(&mut self, rel, bytes)` calling `self.record_write(rel, p, bytes)` so every new sketch goes cleanly through `Disk` (`SelfWrites`, Sync hooks, and `VolatileFs` crash tests). `storyboard_sketch_create` retries random `sk-<12hex>` IDs on `AlreadyExists`.
- Validation predicates in [`src-tauri/src/core/storyboard/roughs.rs:39-49`](../src-tauri/src/core/storyboard/roughs.rs#L39-L49) (mirrored identically in `src/lib/storyboard/sketch.ts`):
  - `is_valid_rough_rel_path(rel)` — existing `.jpg` check (`roughs.rs:39-49`, name preserved!).
  - `is_valid_sketch_rel_path(rel)` — exact `_assets/roughs/sk-<12 lowercase hex>.ksketch.json`.
  - `is_valid_rough_asset_rel_path(rel)` — `is_valid_rough_rel_path(rel) || is_valid_sketch_rel_path(rel)`.
- Top-level `"id"` MUST equal the filename stem (`"sk-<12 lowercase hex>"`), enforced on read, save, clone, History restore, and conflict resolution.

### 2.2 Schema (`v: 1`) & Line-Per-Item Serialization
Serialized deterministically with **one stroke, one frame, and one tombstone per line** (pretty-compact JSON) so Git diffs and delta compression track individual added/erased strokes cleanly instead of churning one monolithic line:
```json
{
  "v": 1,
  "id": "sk-9f3a1c2b8e04",
  "kind": "page",
  "aspect": "manga_b5",
  "vb": [1000, 1414],
  "underlay": "p01-a1b2c3d4e5f6.jpg",
  "underlay_opacity": 25,
  "underlay_visible": true,
  "underlay_rev": 1,
  "layers": {
    "rough": { "visible": true, "opacity": 70 },
    "ink": { "visible": true, "opacity": 100 }
  },
  "strokes": [
    {"id":"s-0194f1a2b3007f4c9a12e8d1","layer":"rough","color":"blue","size":"med","pts":[[120,240,140],[128,252,185]]}
  ],
  "frames": [
    {"id":"f-0194f1a2b3019b8e4c11a0f2","layer":"ink","x":80,"y":90,"w":840,"h":410}
  ],
  "tombstones": [
    "s-0194f1a2b2f0112233445566"
  ]
}
```
(`underlay_rev: u32`, default `0`, increments whenever `underlay` is attached or cleared so `merge_sketches` picks the higher `underlay_rev` instead of blindly resurrecting a cleared underlay.)

### 2.3 Coordinate Space, Quantization & Consistent Derived Hard Caps
- **Normalized integer coordinate space — exact `(kind, aspect) → vb` mapping (enforced on read & save):**
  - `("page", "manga_b5")` → `[1000, 1414]`
  - `("page", "comic_us")` → `[1000, 1500]`
  - `("spread", "manga_b5")` → `[2000, 1414]`
  - `("spread", "comic_us")` → `[2000, 1500]`
  - Any other `vb` (e.g. `[0, 0]` or `[10_000_000, 10_000_000]`) is rejected immediately.
- **Points:** `[x, y, p]` integer triples with `x ∈ [-200, vb[0]+200]`, `y ∈ [-200, vb[1]+200]`, `p ∈ [1, 255]` (`128` for non-pressure mouse/touch). Ramer–Douglas–Peucker decimation (`ε = 1.5` viewBox units) runs on pointer-up before committing.
- **Tightened ID format & derived consistent caps (enforced on BOTH read and save in Rust `core/storyboard/sketch.rs` AND pre-checked in TS before committing new strokes/frames):**
  - **Stroke / Frame / Tombstone IDs:** `^[sf]-[a-zA-Z0-9_-]{8,32}$` (max 32 chars). Newly generated IDs use **12-hex 48-bit epoch ms + 12-hex random = 26 chars** (`s-<12hex_ms><12hex_rand>` / `f-<12hex_ms><12hex_rand>`, pinned in `contract/sketch.json`, holding full millisecond timestamps past year 10,000) so lexicographical order strictly matches chronological age!
  - `MAX_STROKES = 4_000`
  - `MAX_POINTS_PER_STROKE = 2_000` (minimum `1` point; empty `pts: []` is rejected)
  - `MAX_TOTAL_POINTS = 50_000`
  - `MAX_FRAMES = 128`
  - `MAX_TOMBSTONES = 8_000`
  - `MAX_SKETCH_BYTES = 2_097_152` (**2 MiB** — still 10× below Sync's 20 MiB cap). Worst-case valid sketch with 32-char IDs: 50,000 points (`[-200,-200,255],` = 16 B → 800 KB) + 4,000 stroke headers (~108 B → 432 KB) + 8,000 tombstones (38 B → 304 KB) + 128 frames (~14 KB) ≈ **1.55 MiB < 2.00 MiB**, guaranteeing logical stroke/point caps **always** fire cleanly before the byte cap!
- **Cap UX & consistent tombstone pruning (zero silent save failures):**
  - Before committing a new stroke or frame in `<SketchCanvas>`, check `MAX_STROKES`, `MAX_TOTAL_POINTS`, and `MAX_FRAMES`. If full, block new additions with a clear banner message while keeping **Erase**, **Undo**, and **Save** fully functional.
  - **Identical tombstone cap rule on BOTH save and merge:** `tombstones` is always stored sorted & deduplicated lexicographically (`Vec<String>`). If `tombstones.len() > MAX_TOMBSTONES`, drop the lexicographically **smallest** entries down to `MAX_TOMBSTONES` (which are the oldest timestamp-prefixed IDs). Save and merge use the exact same deterministic rule, and tombstones never lock saves.
- **Strict parsing & security invariants:**
  1. Check raw byte length `<= MAX_SKETCH_BYTES` via `open_regular_no_follow` before reading.
  2. Two-stage parse: first scan top-level `"v"` (rejecting duplicate JSON keys and nesting depth > 8 via custom visitor); if `v > 1`, fail closed with `Error::UnsupportedVersion(String)` (added to [`src-tauri/src/core/error.rs:7-55`](../src-tauri/src/core/error.rs#L7-L55) with `ErrorKind::UnsupportedVersion` in C1 — never silently stripping future fields on save!).
  3. For `v == 1`, deserialize strictly (`deny_unknown_fields`, reject duplicate keys, reject NaN/Inf/floats for integer fields).
  4. `id` matches target filename stem; stroke/frame/tombstone IDs match `^[sf]-[a-zA-Z0-9_-]{8,32}$`, unique within `strokes[]`, `frames[]`, and `tombstones[]`.
  5. `underlay_opacity` and `layers.{rough,ink}.opacity` ∈ `0..=100`; `underlay`: if `Some(leaf)`, `leaf.len() <= 128`, printable ASCII (no control chars), and `is_valid_rough_rel_path(&format!("_assets/roughs/{leaf}"))`.
  6. `frames[]`: `w >= 20`, `h >= 20`, integer bounds within `[-200, vb[0]+200] × [-200, vb[1]+200]`.

---

## 3. Storage, Shared-Ref Safety, Prune, History, Sync & Conflicts

### 3.1 Underlay Protection, Asset Refs, Prune & Scene History Restore
1. **Markdown-backed underlay (`![rough underlay](...)`) & full mutation lifecycle:**
   - When the user chooses **Trace over underlay**, the chapter block stores:
     ```markdown
     ![rough](../_assets/roughs/sk-9f3a1c2b8e04.ksketch.json)
     ![rough underlay](../_assets/roughs/p01-a1b2c3d4e5f6.jpg)
     ```
   - Extend `PageBlock` (`rough_underlay`) and parsers/mutators in `src-tauri/src/core/storyboard/ast.rs` (including `strip_for_ai` at `ast.rs:520`), `src/lib/storyboard/ast.ts`, `src/lib/storyboard/mutationsBlock.ts`, `src-tauri/src/core/export/pdf/comic.rs`, `src/lib/editor/extensions/comic.ts:11` (`ROUGH_DIRECTIVE_RE`, matching exact lowercase alts aligned with the AST parsers), and `src/lib/editor/extensions/comicMode.ts:56-60` (`isRoughImageSpot`) so Script mode renders a clean subtle underlay chip instead of unstyled raw text.
   - **Backward-compatible protection (mixed-version note):** While actively attached, even an older `0.2.0` peer syncing the same project sees `![rough underlay](...)` via `doc_assets()` (`project/assets.rs:16-22`) and will not prune the traced `.jpg`. After Refresh or Merge clears `![rough underlay](...)` and moves the sketch to `![prior rough]`, `0.2.x`'s transitive JSON scan protects it; an older `0.2.0` peer pruning in that state moves it to `.kalem/kept/` or History (recoverable).
   - **Explicit `underlayPath` transition table in `mutationsBlock.ts` / `mutations.ts`:**
     - **Trace over underlay:** sets `roughPath: sk-...` and `underlayPath: p01-...jpg`.
     - **Clear underlay (in `<SketchSheet>`):** sets `sketch.underlay = null` (`underlay_rev += 1`) AND sets `underlayPath: null` in the chapter block.
     - **Remove rough (`buildSetRoughSpec(..., null)`), Start blank sketch, or Replace rough with `.jpg`:** sets `underlayPath: null` (never leaves an orphaned `![rough underlay]` line in Markdown).
     - **Refresh roughs (`buildRefreshTransaction`):** sets `underlayPath: null` on the refreshed block (if the replaced `.ksketch.json` is preserved in `![prior rough (leading)]`, our transitive underlay scan below still protects its `.jpg` underlay!).
     - **Spread merge (`buildMergeSpreadSpec`):** a 2-up seeded spread sketch has `underlay: null`, so the merged spread block sets `underlayPath: null` (each half-page sketch moves to `![prior rough (leading/trailing)]`, and our transitive underlay scan protects their `.jpg` underlays while referenced).
     - **Spread split (`buildSplitSpreadSpec`):** remains pure/synchronous — `StoryboardInspector.svelte::splitSpread()` asynchronously reads any restored prior sketch's `underlay` beforehand and passes optional `{ p1Underlay, p2Underlay }` into `buildSplitSpreadSpec` (defaulting both to `null` so no stale underlay lines leak onto split pages).
2. **Switch ALL FOUR rough ref-scan call sites to `doc_rough_assets` (zero accidental pruning of linked sketches!):**
   - Add `doc_rough_assets(doc_path, body) -> BTreeSet<String>` AND `doc_rough_asset_occurrences(doc_path, body) -> Vec<String>` in `core/project/assets.rs` matching `is_valid_rough_asset_rel_path` (`.jpg` and `.ksketch.json`), leaving `is_image_path` / prose `doc_assets` strictly raster-only.
   - Switch **all four** storyboard call sites explicitly from `doc_assets` / `asset_refs` to `doc_rough_assets`:
     1. **`all_rough_refs()`** ([`prune.rs:188-199`](../src-tauri/src/core/project/storyboard/prune.rs#L188-L199)) — scans all `store.nodes` (manuscript + trash) and templates using `doc_rough_assets`.
     2. **`scan_markdown_dir_refs()`** ([`prune.rs:172-186`](../src-tauri/src/core/project/storyboard/prune.rs#L172-L186)) — scans research, `.kalem/conflicts/*.md`, and `.kalem/recovery/*.md` using `doc_rough_assets`.
     3. **`restore_missing_roughs()`** ([`prune.rs:433-443`](../src-tauri/src/core/project/storyboard/prune.rs#L433-L443)) — extracts both `.jpg` and `.ksketch.json` links from the restored scene version using `doc_rough_assets` and widens its `is_valid_rough_rel_path` filter (`prune.rs:443`) to `is_valid_rough_asset_rel_path`.
     4. **`Inner::storyboard_roughs_list()`** ([`storyboard/mod.rs:736-756`](../src-tauri/src/core/project/storyboard/mod.rs#L736-L756)) — counts refs via `doc_rough_assets` + transitive underlays, and for `.ksketch.json` returns `width: vb[0]`, `height: vb[1]`, `format: "ksketch"` without calling raster `assets::probe()`.
   - Also update [`ensure_rough_leaf_not_link`](../src-tauri/src/core/project/storyboard/prune.rs#L136-L138), `storyboard_unused_roughs` (`prune.rs:245`), `storyboard_prune_unused_roughs` (`prune.rs:363`), and **`storyboard_scan_snapshot`** ([`storyboard/mod.rs:322-333`](../src-tauri/src/core/project/storyboard/mod.rs#L322-L333)) to accept `is_valid_rough_asset_rel_path`.
   - Note: `pinnedRoughsField` already lives at [`src/lib/editor/extensions/comicMode.ts:32-52`](../src/lib/editor/extensions/comicMode.ts#L32-L52) and already pins all `_assets/roughs/` links regardless of extension (add a unit test verifying `.ksketch.json` pinning).
   - **Defense-in-depth transitive underlay scan (zero fragile filename globs!):** In `storyboard_unused_roughs` / `storyboard_prune_unused_roughs`, after unioning `all_rough_refs(&g) ∪ exclude ∪ pending`:
     - For every `.ksketch.json` in that union, read its bounded top-level `"underlay"` (cached by `(size, mtime)`).
     - Scan **ALL regular non-symlink `.json` files** under `.kalem/conflicts/` and `.kalem/recovery/` (bounded by `MAX_SKETCH_BYTES`, using a streaming visitor that reads only top-level `"underlay"`) — automatically covering `theirs.json`, `theirs-2.json` collision suffixes (`resolve.rs:478-488`), `previous-*`, and `live-sk-*.ksketch.json` backups!
3. **Copy-on-first-write for shared sketches (counting occurrences, not deduplicated docs!):**
   - Because `.ksketch.json` is edited in place, two pages in the **same chapter** OR two chapters/templates could share one `sk-x`.
   - `storyboard_sketch_read` computes `ref_count` by summing **total link occurrences** (`doc_rough_asset_occurrences`) across all manuscript docs, templates, research notes, and trashed docs (`store.nodes.values()` includes `in_trash`).
   - Define ONE shared Rust helper `clone_sketch_with_fresh_id(raw_bytes, fresh_id) -> Result<Vec<u8>>` that strictly parses the sketch, rewrites top-level `"id"` to `fresh_id` (`sk-<new12>`), re-validates, and serializes line-per-item JSON.
   - If `ref_count > 1`, `<SketchSheet>` enters **copy-on-first-write** mode: on first committed stroke/frame (before saving), it calls `storyboard_sketch_create(clone_from: rel_path)` (which uses `clone_sketch_with_fresh_id` + `Disk::write_new`), and relinks ONLY the current page's `![rough](...)` using an `expectedRough`-guarded atomic CM6 edit!
4. **Scene-level & project-wide History restore of mutable `.ksketch.json` ([`prune.rs:411-479`](../src-tauri/src/core/project/storyboard/prune.rs#L411-L479), [`history.rs:940-1126`](../src-tauri/src/core/project/history.rs#L940-L1126)):**
   - **Restore sketches BEFORE `write_body` (single write, true `DocChange` hash):**
     - In `restore_scene_with_roughs`, extract roughs from the historical scene body via `doc_rough_assets` **before** calling `write_body(doc_id, &final_body)`:
       - `.jpg` roughs: existing skip-if-exists behavior.
       - `.ksketch.json` roughs: read blob from commit `v`. If missing on disk, restore it via `disk.write`. If it **already exists on disk with different bytes**:
         - If no other live document/template references that `sk-*.ksketch.json`, overwrite it via `disk.write` (`history_restore_now` already took `CheckpointReason::BeforeRestore` at `history.rs:958`).
         - If another live document/template references that `sk-*.ksketch.json`, clone the historical blob to a fresh `sk-<fresh12>.ksketch.json` via `clone_sketch_with_fresh_id` + `disk.write_new` and rewrite that link in `final_body` **before** `write_body(doc_id, &final_body)` runs once!
       - Also restore any missing `underlay` `.jpg` referenced by the restored sketch or `![rough underlay](...)` from commit `v`.
   - **Lock-safe event emission for BOTH scene and project restores:** Return `restored_sketches: Vec<SketchSavedEvent>` from both `restore_scene_with_roughs` AND `restore_project` (`history.rs:984-1126`), and emit `CoreEvent::Assets` + `CoreEvent::SketchSaved` in `history_restore()` (`history.rs:942`, alongside `self.emit_codex()`) **AFTER** `slot` is dropped!
   - Document in Help/UI: scene-scoped History (`history_list(Some(doc_id))`) lists commits touching the chapter `.md`; sketch-only edits appear in project-wide History.

### 3.2 Atomic Save, Dedicated Event & Optimistic Concurrency (`expected_hash`)
- **Dedicated `SKETCH_SAVED` event (`kalem://sketch-saved`):**
  - Add `SKETCH_SAVED` in `src-tauri/src/core/events.rs`, `CoreEvent::SketchSaved(SketchSavedEvent { path, rev_hash })` in `src-tauri/src/core/watch.rs`, forwarding in [`src-tauri/src/commands/project.rs:405-423`](../src-tauri/src/commands/project.rs#L405-L423) (`emit()`), and TS listener `onSketchSaved`.
  - All sketch writes go through `Disk::write` / `Disk::write_new` (so Sync hooks recognize them as Kalem's own writes — never triggering `REP_HELD_AT` — and `SelfWrites` suppresses the OS watcher's full `ASSETS_CHANGED` storm).
  - `storyboard_sketch_save` emits only `CoreEvent::SketchSaved { path, rev_hash }` (updating ONLY that sketch's thumbnail cache + notifying `comicPlugin` via a CM6 `StateEffect` without bumping global `roughsVersion`!). `storyboard_sketch_create` emits both `CoreEvent::Assets` (new file in list) and `CoreEvent::SketchSaved`.
  - On external/remote Sync apply (receiving device), the watcher emits `ASSETS_CHANGED`, which unconditionally invalidates cached sketch thumbnails (covering even same-byte-length remote edits, since `AssetInfo` has no hash/mtime) and triggers silent reload on any clean open `<SketchSheet>`.
- **IPC commands** (registered in `src-tauri/src/commands/storyboard.rs`, `src/lib/ipc/contract.md`, `src/dev/mock-backend.ts` + `NO_MENTIONS`):
  - `storyboard_sketch_read(rel_path: String) -> SketchReadOutcome` (`Loaded { sketch, rev_hash, ref_count, conflict_copies, recovery_copies }` | `Missing` — structured missing state when a Sync C0 chapter link arrives ahead of its C2 `.ksketch.json` file or the file was deleted externally; `recovery_copies` lists any `.kalem/recovery/live-<stem>-*.ksketch.json` backups so `<SketchSheet>` can offer **"Combine with recovered"**!)
  - `storyboard_sketch_create(kind, aspect, underlay: Option<String>, seed_from: Option<SpreadSeed>, clone_from: Option<String>) -> SketchCreated { rel_path, rev_hash, sketch }` (uses `Disk::write_new` + `PendingRoughTokens::pin_attach`)
  - `storyboard_sketch_save(rel_path, sketch, expected_hash: String) -> SketchSaveResult { rev_hash, bytes }`
    - Validates `ensure_roughs_dir_not_link` + `ensure_rough_leaf_not_link` + full schema & stem-ID check.
    - Reads current on-disk BLAKE3 hash via `open_regular_no_follow` under the project lock; if it differs from `expected_hash`, returns `Error::Conflict("sketch changed on disk")` without touching disk.
    - Writes canonical line-per-item JSON via `disk.write` and emits `CoreEvent::SketchSaved`.
  - `storyboard_sketch_keep_recovery(rel_path: String, local_sketch: SketchDoc) -> String` (widens existing non-`sync` `keep_recovery` at [`resolve.rs:473-500`](../src-tauri/src/core/project/conflicts/resolve.rs#L473-L500) to `pub(crate)` returning `Result<String>`, updating its two call sites at `resolve.rs:928,934`; persists `local_sketch` to `.kalem/recovery/live-<stem>-<secs>.ksketch.json` — called automatically on conflict/failed save when `#recoveredHash` differs so Android kills or desktop crashes can never drop unsaved strokes!).
  - `storyboard_sketch_combine(rel_path, conflict_id: String, revision: Option<String>, mode: CombineMode, local_sketch: Option<SketchDoc>) -> SketchReadResult` (for `.kalem/conflicts/` copies — uses guarded `conflict_compare` / `conflict_choose` revision flow so `guarded_conflicts` at `resolve.rs:711,834-836` never locks out; emits `CoreEvent::Assets` + `CoreEvent::SketchSaved` + `CoreEvent::Conflicts` **after** `drop(slot)` so the History → Conflicts badge clears immediately!):
    - When `local_sketch` is `Some(s)` and `mode == KeepMine`: resolves via `Resolution::Merged { text: serialize_canonical(s) }` (passing `Resolution::Mine` only when `local_sketch` is `None`) so unsaved in-memory strokes are atomically written to disk!
    - When `local_sketch` is `Some(s)` and `mode == KeepTheirs` (and `serialize_canonical(s)` differs from on-disk `sides.mine`): persists `s` via `keep_recovery` (`live-<stem>-<secs>.ksketch.json`) **before** applying `Resolution::Theirs`!
    - When `mode == Combine`: merges `local_sketch.unwrap_or(sides.mine)` with `sides.theirs` via `merge_sketches` and writes via `Resolution::Merged`.
  - `storyboard_sketch_resolve_live(rel_path, local_sketch: SketchDoc, disk_hash: String, mode: CombineMode) -> SketchReadResult` (for live in-memory `expected_hash` conflicts where Sync fast-forwarded disk without creating a `.kalem/conflicts/` copy):
    - On `Combine` or `KeepMine`: takes `BeforeResolve` checkpoint (when History is on), verifies disk hash == `disk_hash`, writes result via `disk.write`, and emits `CoreEvent::SketchSaved`.
    - On `KeepTheirs`: **ALWAYS** persists unsaved in-memory `local_sketch` into `.kalem/recovery/` using `keep_recovery` (`live-<stem>-<secs>.ksketch.json`) BEFORE returning disk's `theirs` — regardless of Sync or History state!
  - `storyboard_export_roughs_folder(doc_id, include_underlay: bool) -> ExportRoughsResult { folder_path, written, skipped }` (Desktop-only; Rust owns `tauri_plugin_dialog::DialogExt::blocking_pick_folder()`, returning `unavailable` on mobile).

### 3.3 Deterministic Stroke-Level Combine & Sync Conflict Integration
- `crates/kalem-sync-engine/` needs **zero changes** (`_assets/roughs/sk-*.ksketch.json` is already `Class::C2`, passes `portable_path`, stages under 20 MiB, creates `.kalem/conflicts/` copies via `put_copy`, and is captured in E6 Synced History).
- **Conflict detection, diff skip & validation (`core/conflicts.rs`, `core/project/conflicts.rs`, `core/project/conflicts/resolve.rs`, `ConflictsTab.svelte`):**
  1. Add `ConflictFileKind::Sketch` in `src-tauri/src/core/conflicts.rs:74-84` (matching `_assets/roughs/sk-*.ksketch.json`) AND extend `needs_same_id` (`core/conflicts.rs:53-57`) to include `.ksketch.json`. In [`eligibility.rs:114`](../src-tauri/src/sync/history_capture/eligibility.rs#L114), compute `let pair_id_needed = needs_same_id(name) || onedrive_candidates(name).iter().any(|c| c.ends_with(".ksketch.json"));` (scoped strictly to `.ksketch.json` candidates so existing E6 capture behavior for `_folder-DESKTOP.yaml` / `kalem-DESKTOP.yaml` stays unchanged while OneDrive `sk-….ksketch-DESKTOP.json` copies are cleanly excluded by `onedrive_copy()`!).
  2. In `src-tauri/src/core/project/conflicts.rs:60-70` (`bytes_id`), dispatch on `name.ends_with(".json")` (covering both `.ksketch.json` AND OneDrive `sk-….ksketch-DESKTOP.json`!) using a **bounded streaming JSON visitor** (cap `MAX_SKETCH_BYTES`, extract top-level `"id"` while skipping `strokes`/`frames`/`tombstones` via `IgnoredAny` — zero `serde_json::Value` DOM or YAML parsing). Update `hasId`, `fileKind`, and `idInText` in [`src/dev/mock-conflicts.ts:21,66-80`](../src/dev/mock-conflicts.ts#L21-L80) for `.ksketch.json` parity.
  3. In `Sides::detail` ([`resolve.rs:347-363`](../src-tauri/src/core/project/conflicts/resolve.rs#L347-L363)), **skip `diff::diff`** for `ConflictFileKind::Sketch` (return `Diff::default()` and omit/summarize raw JSON — never run Myers diff on 1.5–2 MiB JSON!).
  4. In `Sides::replacement` ([`resolve.rs:399-437`](../src-tauri/src/core/project/conflicts/resolve.rs#L399-L437)), add a `ConflictFileKind::Sketch` arm that strictly validates `SketchDoc` and confirms `sketch.id` matches the target filename stem. In `resolve_conflict` ([`resolve.rs:967`](../src-tauri/src/core/project/conflicts/resolve.rs#L967), **after** `drop(slot)` alongside `self.emit_codex()`), emit `CoreEvent::Assets` + `CoreEvent::SketchSaved` when resolving a `Sketch`.
  5. In [`ConflictsTab.svelte:425,454,489`](../src/lib/components/history/ConflictsTab.svelte#L425-L458), add `const sketch = $derived(detail?.info.kind === 'sketch');` alongside `folder` to suppress the word-diff `"These two versions are identical"` banner (`same` on empty `diff.ops`), hide raw `<textarea>` "Merge by hand" and the empty text-diff table, and render a sketch comparison/preview card with **Combine both sketches** / **Keep mine** / **Keep theirs** / **Open in Sketch**.
- **Pure deterministic commutative `merge_sketches(mine, theirs) -> Result<SketchDoc>` (`core/storyboard/sketch_merge.rs`):**
  1. Require `mine.v == 1 && theirs.v == 1`, same `kind` and `vb` (otherwise refuse auto-combine and offer Mine / Theirs only).
  2. `tombstones = sorted_unique(mine.tombstones ∪ theirs.tombstones)`, capped at `MAX_TOMBSTONES` by dropping the lexicographically smallest (oldest) entries (identical to save cap rule).
  3. `strokes`: union of `mine.strokes` and `theirs.strokes` excluding any `id ∈ tombstones`. If the same `id` exists in both with identical payload, keep once; if payloads differ, **keep both commutatively**: keep the copy with the **lexicographically lower `blake3(canonical_payload)`** under the original ID, and assign `"s-" + orig_ts12 + blake3(id || other_payload)[..12]` (preserving the 12-hex timestamp prefix if present else `000000000000`, 26 chars ≤ 32, preserving chronological tombstone eviction order!) to the other! Ordering: sorted deterministically by ID (so `merge(A, B) == merge(B, A)` holds **exact-byte-for-byte**, not just as sets!).
  4. `frames`: identical union + commutative differing-payload preservation rule (`"f-" + ...`), excluding `tombstones`.
  5. `underlay`: pick the side with higher `underlay_rev`; on a tie, break **commutatively** by comparing `Option<String>` leaf names (`a.underlay.cmp(&b.underlay)`, keeping the greater/non-`None` value). `layers`: keep `mine.layers` (UI display preference only; algebraic commutativity tests assert exact equality on `strokes`, `frames`, `tombstones`, `underlay`, `underlay_rev`).
  6. Re-validate `MAX_STROKES`, `MAX_TOTAL_POINTS`, `MAX_FRAMES`, `MAX_SKETCH_BYTES`; if combined sketch exceeds caps, return a clear refusal error rather than silently truncating strokes.
  7. **Algebraic properties (unit-tested):** Commutative, associative, idempotent (`merge(A, A) == A`), delete-wins via tombstones.
- **Undo of Erase / Gutter Knife vs Tombstones (crucial invariant):**
  - Erasing a stroke/frame appends its ID to `tombstones[]`.
  - **Undoing** an erase or Gutter Knife split **NEVER removes a tombstone**; instead it re-inserts the restored stroke(s)/frame(s) with **freshly minted monotonic IDs**! That guarantees a previously synced tombstone on another device can never silently re-delete an undone stroke during a later Combine.

---

## 4. Pure-Rust SVG Renderer, Typst Comic PDF & CSP PNG Handoff

### 4.1 Deterministic Variable-Width Stroke Ribbon & Shared `underlay_rect`
- Both the TypeScript `<canvas>` renderer (`src/lib/storyboard/sketchRender.ts`) and the Rust renderer (`src-tauri/src/core/storyboard/sketch_render.rs`) share the **exact same ribbon math, fill rule, palette, and `underlay_rect` geometry**, pinned by `src-tauri/tests/fixtures/contract/sketch.json`:
  - **Fill rule (pinned everywhere):** `nonzero` — `ctx.fill('nonzero')` in Canvas 2D, `fill-rule="nonzero"` in SVG, and `tiny_skia::FillRule::Winding` in Rust PNG (tested on sharp self-intersecting zig-zag strokes!).
  - Base stroke radius by `size`: `fine = 2.0`, `med = 4.5`, `bold = 9.0` (in 1000-wide viewBox units).
  - Effective half-width at `[x, y, p]`: `r = base * (0.35 + 0.95 * (p / 255.0))`.
  - **Classic Japanese *Name* sRGB palette:** `black: #1b1a18`, `blue: #3b82c4`, `gray: #8a867e`, `red: #c44536`.
  - Single-point tap renders a clean filled circle of radius `r`; multi-point stroke computes smoothed perpendicular normals with round caps/joins into a closed polygon outline (one function `stroke_ribbon_polygon` shared by SVG and `tiny-skia` PNG!).
  - Panel `frames[]` render as crisp `3.5`-unit stroked rectangles (`#1b1a18`) on their assigned layer.
  - **Shared `underlay_rect(vb_w, vb_h, img_w, img_h) -> { x, y, w, h }`:** Pure centered `contain` fit of `(img_w, img_h)` inside `(vb_w, vb_h)`. Used identically in `<SketchCanvas>`, Typst `comic.typ`, and `tiny-skia` PNG export so traced strokes never drift against an underlay regardless of JPG aspect ratio!

### 4.2 Typst Comic PDF Integration (`comic.rs` + `comic.typ`)
- In [`src-tauri/src/core/export/pdf/comic.rs:426-442`](../src-tauri/src/core/export/pdf/comic.rs#L426-L442):
  - `.jpg` → existing `load_valid_rough` → `/roughs/rough-{i}.jpg`.
  - `.ksketch.json` → `load_valid_sketch` (`open_regular_no_follow`, `MAX_SKETCH_BYTES`, strict parse) → `render_sketch_svg(&sketch, /*include_guides*/ false)` → `/roughs/rough-{i}.svg`.
  - **SVG coordinate precision:** Quantize SVG path coordinates to 1 decimal place (`0.1` viewBox unit = sub-pixel at 1600px) so a 40-page densely sketched chapter stays compact (~1–3 MB total, never >100 MB in `BookWorld::images`).
  - **Aligned underlay layering & opacity parity:** Pass `vb_w`, `vb_h`, and `underlay_opacity` in slot JSON. Mount `/roughs/underlay-{i}.jpg` ONLY when `options.include_sketch_underlay && sketch.underlay_visible && sketch.underlay_opacity > 0` and `sketch.underlay` is `Some(leaf)`; skip `"underlay_file"` in `collect_rendered_strings` (`comic.rs:184`). In `comic.typ`, use `layout(avail => ...)` to fit one shared `vb_w / vb_h`-aspect container inside `(avail.width, 112mm)` (across both 1-col and 2-col grids), placing `underlay_file` (centered `fit: "contain"` veiled by `luma(255).transparentize(slot.underlay_opacity * 1%)`) directly behind `rough_file` — matching PNG export's `underlay_opacity / 100.0`!
- **Security:** Generated SVG emits **only** `<svg viewBox="...">`, `<rect>`, `<g opacity="...">`, `<circle>`, and `<path d="..." fill="..." fill-rule="nonzero"/>` from validated numeric coordinates and fixed enum hex colors. Zero user strings, zero `<script>`, zero external URIs.

### 4.3 "Export roughs to folder" (Desktop-Only CSP / Procreate Handoff)
- Command `storyboard_export_roughs_folder(doc_id, include_underlay)`:
  - **Desktop-only in v1** (`unavailable` on Android/mobile; button hidden on mobile).
  - Rust opens the native folder picker (`tauri_plugin_dialog::DialogExt::blocking_pick_folder()`, matching [`commands/storyboard.rs:105,113`](../src-tauri/src/commands/storyboard.rs#L105-L113) — no free-text `dest_dir` from webview), validates the chosen parent directory with [`safe_io::validate_linked_folder(&parent_dir, &project_root)`](../src-tauri/src/core/storyboard/safe_io.rs#L390-L425) (rejecting symlinks/junctions, non-directories, `/`, `$HOME`, `project_root`, and every descendant of `project_root`).
  - **Never overwrites artist files:** Creates a brand-new timestamped subfolder `kalem-roughs-YYYYMMDD-HHMMSS` (with `-2`..`-99` fallback via `create_dir` — failing if already present) inside the validated parent.
  - For each non-blank block in folio order with a rough:
    - Verifies `!is_unsafe_link_or_junction(&out_path)` and writes with `create_new` (atomic).
    - If `.ksketch.json`: renders via `tiny-skia = "=0.12.0"` (`Pixmap` at 1600px long edge, `#FFFFFF` paper white, optional `underlay` `.jpg` composited when `include_underlay && sketch.underlay_visible && sketch.underlay_opacity > 0` at `underlay_rect` with `underlay_opacity / 100.0`, `rough` layer at layer opacity, `ink` layer, crisp frames, `FillRule::Winding`) and encodes PNG via `pixmap.encode_png()` → `p01.png` / `p02-03.png`.
    - If `.jpg`: validates via `load_valid_rough` and writes validated JPEG bytes as `p01.jpg` / `p02-03.jpg` (never JPEG bytes with a `.png` extension).

---

## 5. Canvas Engine, Cross-Device Coordinate Invariants & Responsive UI

### 5.1 Lazy Loading, Bundle Budget & All 5 Preview Surfaces
- `<SketchSheet>` and `src/lib/storyboard/sketch*.ts` are **dynamically imported** using destructuring (so `scripts/check-dead-code.sh:11-19` passes):
  `const { default: SketchSheet } = await import('./SketchSheet.svelte');`
- **Prevent Rollup tree-shaking of `SketchSheet.svelte` in C2:** Gate only the Sketch launch buttons behind `isEnabled('storyboardCanvas')`, while `StoryboardWorkbench.svelte` dynamically imports `SketchSheet.svelte` whenever `storyboardStore.sketchTarget !== null`. That ensures Rollup emits the lazy chunk, `SKETCH_MARKER` passes both `LAZY_VIEWS` and `LAZY` (`scripts/check-bundle.ts:22-34,194-207`) in **C2**, startup bundle stays **0 B** larger, and the UI remains unreachable until C4 removes the flag!
- **All 5 rough preview surfaces (zero `kalem-asset://` 403s):**
  - `core/assets.rs:363-372, 593-598` rightly refuses `.ksketch.json` over `kalem-asset://`.
  - Split `storyboardStore.roughSrc()` into raster-only `roughImageSrc()` (returns `null` for `.ksketch.json`), `isSketchPath()`, and a cached `<SketchThumb>` / SVG data-URI preview helper backed by per-path `sketchVersions: Map<string, string>` updated across **all 5 surfaces**:
    1. `StoryboardBoard.svelte` (clean paper thumbnail + subtle tiny pen icon, guides hidden)
    2. `StoryboardInspector.svelte`
    3. `StoryboardRead.svelte`
    4. `ScriptCompanion.svelte`
    5. `src/lib/editor/extensions/comic.ts` (`RoughChipWidget` — `comicPlugin` subscribes to a `storyboardStore` sketch-version listener on construction, unsubscribing in `destroy()`, dispatches a CM6 `StateEffect` mirroring `imageRefresh` in [`src/lib/editor/extensions/images.ts:205`](../src/lib/editor/extensions/images.ts#L205), and includes `sketchVersion` in `RoughChipWidget.eq()` at `comic.ts:23` so inline rough chips redraw immediately on `SKETCH_SAVED` while CM6 is idle without bumping global `roughsVersion`!)

### 5.2 Canvas Rendering, Latency & Cross-Device Coordinate Invariants (`SketchCanvas.svelte`)
- **Two stacked standard 2D `<canvas>` elements** (NO `desynchronized: true` — avoids Android Mali/Adreno and WebKitGTK alpha/black flicker while a single live stroke redraws in `< 0.2 ms`):
  1. **Base canvas (cached):** Redrawn on stroke commit, undo/redo, erase, layer/dim-paper/guides toggle, or zoom settle. Draws warm paper (`#f8f6f1` or `#e6e2d8` when Dim paper is active), optional underlay image inside the canvas at `underlay_rect`, optional faint guides, `rough` layer, `ink` layer, and `frames[]`.
  2. **Live stroke canvas:** Clears & redraws only the active in-progress stroke (or Panel Box / Gutter Knife preview) per `requestAnimationFrame`.
- **6 Cross-Device Stroke-Offset Invariants (Desktop `1.25×` / Tablet `2×` / Phone `2.75×`):**
  1. **Single `clientToViewBox` mapping (never `offsetX`/`offsetY`):** Always compute `x = (e.clientX - rect.left) / rect.width * vb[0]` and `y = (e.clientY - rect.top) / rect.height * vb[1]` from `paperCanvas.getBoundingClientRect()`. Automatically absorbs CSS pan/zoom transforms, Android safe-area insets, and scroll offsets identically on Windows, Linux, tablet, and phone.
  2. **Direct viewBox→backing-store transform:** Lock the paper canvas container to exact `aspect-ratio: vb[0] / vb[1]`, size the backing store to `Math.round(cssW * dpr) × Math.round(cssH * dpr)`, and call `ctx.setTransform(canvas.width / vb[0], 0, 0, canvas.height / vb[1], 0, 0)` directly (never chaining `ctx.scale(dpr, dpr)` + CSS scaling — eliminates fractional DPR drift).
  3. **Underlay drawn inside base `<canvas>` at shared `underlay_rect`:** Never mount the underlay as a separate CSS `<img>` behind the canvas; draw it directly onto the base `<canvas>` via `ctx.drawImage(img, r.x, r.y, r.w, r.h)` using the exact same `underlay_rect(vb[0], vb[1], img.naturalWidth, img.naturalHeight)` used by Typst `comic.typ` and Rust `tiny-skia` PNG export.
  4. **Mid-stroke layout-shift guard:** Commit/finish any active stroke immediately if `ResizeObserver` or `window.visualViewport` resize fires (phone rotation, keyboard, or opening the Script bottom sheet) so coordinates can never jump mid-stroke.
  5. **`getCoalescedEvents()` sanity guard:** Read `const raw = e.getCoalescedEvents?.(); const samples = raw?.length ? raw : [e];` and discard bogus `(0, 0)` or out-of-viewport coalesced points emitted by quirky stylus/WebView drivers, falling back to `[e]`.
  6. **Pan & Zoom (`z ∈ [0.5, 4.0]`):** CSS `transform: translate(tx, ty) scale(z)` during active pinch/pan (or Space+drag / middle-mouse / Ctrl+wheel on desktop), re-rasterizing the base canvas at settled zoom (`Math.min(dpr * z, 4)` capped for GPU memory) while `getBoundingClientRect()` keeps `clientToViewBox` exact at every zoom level.
- **Sketch geometry authority:** `<SketchCanvas>` and `<SketchThumb>` always render and edit a `.ksketch.json` using the file's own validated `sketch.kind` and `sketch.vb` (never assuming `block.kind === sketch.kind`), so even manually moved or restored spread/page links render cleanly without distortion.

### 5.3 Input, Stylus & Palm Rejection State Table
Canvas sets `touch-action: none; user-select: none; -webkit-user-select: none;`, calls `setPointerCapture(e.pointerId)` on `pointerdown`, ignores hover `pointermove` (`e.buttons === 0`), clamps zero-pressure `pointerup` samples to the previous point's pressure, and cleanly cancels/commits active state on `pointercancel`.

| Input Mode | 1-finger Touch | 2-finger Touch | Stylus (`pointerType === 'pen'`) | Mouse |
|---|---|---|---|---|
| **Touch mode (default on touch devices until pen seen)** | Draws active tool (with 25ms / 2nd-finger cancel-to-pinch grace window so starting a pinch never leaves a stray dot) | Pinch-zoom + pan (cancels any `< 40ms` tentative 1-finger stroke) | Auto-switches session to **Pen mode** and draws with pressure | Draws active tool (`Space`+drag or middle button pans; wheel zooms) |
| **Pen mode (auto-enabled on first `pen` event; toggleable in `⋯` menu)** | **Ignored** (palm rejection — zero stray dots) | Pinch-zoom + pan | Draws with pressure; eraser end `(e.buttons & 32) !== 0` OR barrel button `(e.buttons & 2) !== 0` temporarily switches to Stroke Eraser | Draws active tool |

### 5.4 Panel Box & Gutter Knife Geometry (`sketchFrames.ts`, pure TS + unit tested)
- **Panel Box tool:** Drag draws a rectangle in viewBox coords; snaps edges within 16 units to the safe-margin box and to existing frame edges; rejects accidental taps (`w < 40 || h < 40`).
- **Gutter Knife tool:** Drag draws a straight cut line snapping to horizontal (`|dy| < |dx| * 0.35`) or vertical (`|dx| < |dy| * 0.35`). For every crossed `frame` whose two resulting halves both have width/height `≥ 60` units: replaces the frame with two new frames separated by standard gutter (`H_GUTTER = 24`, `V_GUTTER = 18`), records the original frame's ID in `tombstones[]`, and adds the two new frame IDs in one atomic Undo step (Undoing re-mints a fresh ID for the original frame and tombstones the two split frames).

### 5.5 Atomic Spread Merge, Prior-Rough Preservation & `resolveSplitRoughs` Fix
- In `StoryboardInspector.svelte::mergeSpread()`:
  - **Prior-rough preservation guard (zero silent orphaning):** If either page being merged already carries a preserved `prior_rough_leading` or `prior_rough_trailing` that differs from `a.rough`/`b.rough` (e.g. a sketch preserved by Refresh), warn and require explicit user confirmation (or cancel) before `buildMergeSpreadSpec` replaces prior-rough slots — never silently drop a preserved sketch link!
  - **Only auto-seed a 2-up spread sketch** when at least one half is `.ksketch.json` and **neither** half is `.jpg` (if either half is `.jpg`, keep existing M3 spread merge behavior so the `.jpg` isn't hidden).
  - Extend `buildMergeSpreadSpec(state, firstIndex, opts?)` ([`mutations.ts:200`](../src/lib/storyboard/mutations.ts#L200)) with an optional `{ roughPath?, expectedLeadRough?, expectedTrailRough? }` parameter and guard. Call `storyboard_sketch_create(seed_from: ...)` **BEFORE** calling `buildMergeSpreadSpec(state, idx, { roughPath, expectedLeadRough, expectedTrailRough })` so the entire merge commits in **one atomic CM6 transaction** (preserving single-step `Ctrl+Z` and preventing index-shift races!).
  - Leading/trailing placement respects RTL manga (`leading` → right half `[1000..2000]`, `trailing` → left half `[0..1000]`) vs LTR comic (`leading` → `[0..1000]`, `trailing` → `[1000..2000]`). Both original page sketches stay preserved in `![prior rough (leading)]` / `![prior rough (trailing)]`.
- **Fix [`resolveSplitRoughs`](../src/lib/storyboard/mutationsBlock.ts#L172-L193):**
  - When `hasPriorTrail && !hasPriorLead`: set `p1Rough = null`, `p1PreservedSpreadRough = spreadRough`, `p2Rough = block.prior_rough_trailing.path`.
  - When `!hasPriorLead && !hasPriorTrail` AND `isSketchPath(spreadRough)` (a 2-up spread sketch drawn directly on a spread): set `p1Rough = null`, `p1PreservedSpreadRough = spreadRough`, `p2Rough = null` so splitting never assigns a 2000-wide spread sketch directly as Page 1's active rough while keeping it preserved!

### 5.6 Responsive Layout, Keyboard Isolation & Android Back
- **Top-level mounting & key isolation:** Mount `<SketchSheet>` as a top-level sibling in `StoryboardWorkbench.svelte` (top priority in `StoryboardWorkbench.svelte:76-81`, outside `StoryboardBoard` and outside `StoryboardRead`'s swipe handler). While open, `<SketchSheet>` traps/stops propagation on `keydown` (`Ctrl+Z` / `Ctrl+Shift+Z` / `Ctrl+Y` run canvas Undo/Redo, never CM6 undo; `p`, `b`, etc. never trigger Board shortcuts!).
- **Desktop & Tablet (`≥ 720px`):**
  - Top bar: `Done`, folio heading + `Prev`/`Next`, `Undo`/`Redo`, Layer pills (`Rough` / `Ink` + eye/opacity), `Guides` toggle, `Dim paper` toggle (Dark mode), `Script` toggle, `Underlay` controls (when present), `Export PNGs` (desktop-only) / `⋯`.
  - Left floating tool rail: `Pen` (4 Classic Name swatches + 3 sizes), `Eraser`, `Panel Box`, `Gutter Knife`, `Zoom Fit`.
  - Right collapsible **Script strip** (~300px, read-only formatted panels + dialogue/SFX + quick "Edit script" jump).
- **Phone (`< 720px`):**
  - Full-viewport canvas (`100dvh`, respecting Android safe-area insets).
  - Slim top bar: `Back/Done`, folio label (`Prev`/`Next` chevrons), `Undo`/`Redo`, `Script` drawer toggle, `⋯` overflow (`Guides`, `Dim paper`, `Underlay`, `Palm-reject toggle`, `Clear layer` — no desktop folder export on Android!).
  - Slim bottom pill: Tool icons (`Pen`, `Eraser`, `Box`, `Knife`), active ink dot, size dot, `Rough | Ink` pill.
  - **Script drawer:** Slide-up bottom sheet (`max-height: 42dvh`) showing the page's panels & dialogue.
- **Android Hardware Back (`src/lib/mobile/back.ts`):** Register an async `requestClose()` handler (coalescing repeated Back presses while a flush is in flight) so pressing Back awaits `sketchSession.flush()` before unmounting (if flush hits a conflict, `<SketchSheet>` stays open showing the Combine banner instead of silently unmounting!).

### 5.7 Single-Flight Sketch Session State Machine (`sketchSession.svelte.ts`)
- **Single-flight save serialization:** Maintains a single `#inflight: Promise<void> | null` queue (mirroring `editorSession.flush`):
  - Only ONE `create`, `save`, `combine`, or `resolve_live` IPC runs at a time; newer edits bump `editGen` and coalesce into one follow-up run once `#inflight` resolves.
  - `expectedHash` is always read **when the save starts**, never captured when scheduled — eliminating self-conflicts on slow Android disks or during Sync applies!
  - Re-opening `<SketchSheet>` awaits any still-finishing closing flush before reading disk.
- **Named timer (`ARCHITECTURE.md` §14 #58):** Autosave debounce (1200ms) uses `later('storyboard.sketchAutosave', 1200, ...)` registered in `src/lib/timers.ts` (`TIMER_DEFAULTS`: running in mock builds, holdable in tests).
- **Non-throwing app-wide flush hook + crash recovery across ALL lifecycle paths (zero dropped strokes, zero import cycles, exact prose `#isSafe` / `#discardUntil` semantics):**
  - Put `registerSketchFlush(fn: (opts?: SketchFlushOptions) => Promise<boolean>)` and `flushSketch(opts?)` in a zero-import leaf module `src/lib/stores/sketchFlush.ts` (`SketchFlushOptions = { closing?: boolean; allowDiscard?: boolean; onCloseRefused?: (message: string) => void }`, defaulting to `closing = false, allowDiscard = false` so `blur` and `installHideFlush` never arm `#discardUntil` or show close-refused discard copy!).
  - **`sketchSession.svelte.ts` flush/recovery state table (matching [`editorSessionExtra.ts:90-110`](../src/lib/stores/editorSessionExtra.ts#L90-L110) & [`editorSession.svelte.ts:257-289`](../src/lib/stores/editorSession.svelte.ts#L257-L289)):** Track `#recoveredHash: string | null` (BLAKE3/FNV hash of last recovery-backed canonical sketch):

    | Outcome of `flushSketch(opts)` | Recovery write? | Returns | `#discardUntil` / Toast |
    |---|---|---|---|
    | Clean or save succeeds | No (clears `#recoveredHash`) | `true` | Cleared |
    | Save fails / conflicts, and `currentHash === #recoveredHash` | Skipped (deduplicated!) | `true` (safe on disk) | None — close/restart succeeds cleanly |
    | Save fails / conflicts, `storyboard_sketch_keep_recovery` succeeds | Yes → sets `#recoveredHash = currentHash` | `true` (safe on disk) | Surfaces conflict/recovery notice; close/restart succeeds cleanly |
    | Save fails AND `storyboard_sketch_keep_recovery` also fails (e.g. disk full) | Failed | `false` (unless `closing && allowDiscard` within `#discardUntil`) | If `closing && allowDiscard`: arms `#discardUntil` & notifies `onCloseRefused`; if `closing && !allowDiscard` (`update.restart`): refuses with `t('update.restartRefused')`; if `!closing` (`blur`/`hide`): no `#discardUntil`, never throws |

  - `flushDrafts(opts?)` ([`backend.ts:37`](../src/lib/stores/backend.ts#L37)) returns `Promise<boolean>`, calling `flushSketch(opts)` ONCE inside its own `try/catch` **before** blurring/settling meta so a sketch error NEVER throws out of `installHideFlush`'s `try` block and NEVER skips `editorSession.flushAll()` (`installHideFlush` at [`lifecycle.ts:21`](../src/lib/mobile/lifecycle.ts#L21) calls `await flushDrafts()` with default `{ closing: false, allowDiscard: false }` and does NOT call `flushSketch()` a second time!).
  - **All 5 close/switch paths (zero `backend.ts` ↔ `project.svelte.ts` import cycle!):**
    1. `handleCloseRequest()` ([`backend.ts:56`](../src/lib/stores/backend.ts#L56)) → `if (!(await flushDrafts({ closing: true, allowDiscard: true }))) return;`
    2. `update.restart()` ([`src/lib/update/update.svelte.ts:118`](../src/lib/update/update.svelte.ts#L118)) → `if (!(await flushDrafts({ closing: true, allowDiscard: false }))) return;` (shows `t('update.restartRefused')`)
    3. `project.close()` ([`src/lib/stores/project.svelte.ts:285`](../src/lib/stores/project.svelte.ts#L285)) → calls `flushSketch({ closing: true, allowDiscard: true })` **directly from `./sketchFlush`** (never importing `backend.ts`!)
    4. `project.#load()` ([`src/lib/stores/project.svelte.ts:329`](../src/lib/stores/project.svelte.ts#L329), covering `open`, `create`, `openGuide`) → calls `flushSketch({ closing: true, allowDiscard: opts?.allowDiscard ?? true, onCloseRefused: opts?.onCloseRefused })` **directly from `./sketchFlush`**
    5. `project.importProject()` ([`src/lib/stores/project.svelte.ts:123`](../src/lib/stores/project.svelte.ts#L123)) → calls `flushSketch({ closing: true, allowDiscard: true })` **directly from `./sketchFlush`**
  - Also call `void flushSketch()` (defaults `{ closing: false, allowDiscard: false }`) in `backend.ts:71` (`blur`).
- **Lazy create, `expectedRough` relink guard & missing-sketch state:**
  - Expose public `storyboardStore.checkAttachAllowed(docId, blockIndex)` (wrapping `#checkAttachAllowed` at `store.svelte.ts:195-215`) and add an `expectedRough: string | null` guard to `buildSetRoughSpec` (alongside the new guard option on `buildMergeSpreadSpec`).
  - **Missing linked sketch (Sync C0 ahead of C2, or externally deleted):** When a block links `![rough](...sk-x.ksketch.json)` whose file is missing on disk (`SketchReadOutcome::Missing`), `<SketchSheet>` NEVER silently lazy-creates over the existing link:
    - If Sync is active/pending: displays a read-only **"Waiting for Sync — sketch file not yet downloaded"** banner.
    - If Sync is off or idle with nothing pending: displays **"Sketch file missing"** with explicit **Remove link** and **Start new sketch** escape actions so the user is never stuck in a dead end!
  - On first committed stroke/frame of a blank page (or copy-on-first-write of a shared sketch):
    1. Run `storyboardStore.checkAttachAllowed(docId, blockIndex)` before `storyboard_sketch_create`.
    2. Relink via `buildSetRoughSpec(..., { expectedRough })` and verify `await editorSession.edit(...) === true`; if Sync shifted pages or `edit` returns `false`, surface an explicit error and keep strokes in memory rather than silently overwriting another page or detaching. Flush chapter `.md` on Done/close/hide.
    3. Opening Sketch on a blank page and hitting Esc/Done with zero strokes leaves zero files and zero chapter edits.
- **Clean external reload & live conflicts:** Listen for `ASSETS_CHANGED` and `CONFLICT_ARRIVAL` while `<SketchSheet>` is open: if `!dirty && !inflight`, silently re-read `relPath` to refresh `expectedHash`, strokes, and `conflict_copies`. If dirty and save hits `Error::Conflict`, immediately persist a recovery backup via `storyboard_sketch_keep_recovery`, keep in-memory strokes intact, and display **Combine both sketches** · **Keep mine** · **Keep theirs**.

---

## 6. Phased Milestones & Gate Strategy

Ship behind temporary feature flag `storyboardCanvas` in [`src/lib/flags.ts`](../src/lib/flags.ts) (`default: false`, `removeBy: 'v0.2.x release'`, removed in C4 — never set `default: true` because `flags.test.ts:11` asserts `false`).

- **C1 — Canonical Format, Safe I/O, Prune/History/Conflict Plumbing, Rust SVG & PNG Renderer, Typst Comic PDF:**
  - Record [`docs/ARCHITECTURE.md`](ARCHITECTURE.md) §14 #71 + [`SPEC.md`](../SPEC.md) addendum.
  - Add `Error::UnsupportedVersion` + `ErrorKind::UnsupportedVersion` (`core/error.rs:7-55`), un-gate `install_new` / `no_replace` across `core/fs.rs:73-125,219-263,276-300,590-680,754-782,1151-1165,1243-1250` & `core/volatile_fs.rs:1060-1099` with default `ProjectFs::write_new_atomic` & `Disk::write_new`, and widen `keep_recovery` (`conflicts/resolve.rs:473`) to `pub(crate)` returning `Result<String>` for `storyboard_sketch_keep_recovery`.
  - `src-tauri/src/core/storyboard/{sketch.rs, sketch_merge.rs, sketch_render.rs}` + shared contract fixture `src-tauri/tests/fixtures/contract/sketch.json` (pinning 12-hex ms + 12-hex rand 26-char IDs and ribbon math).
  - Add `tiny-skia = "=0.12.0"` directly to `src-tauri/Cargo.toml` (already in `Cargo.lock` with `png-format`, zero new crates).
  - Extend `roughs.rs`, `ast.rs` (`![rough underlay]`, `strip_for_ai`), `project/assets.rs` (`doc_rough_assets`, `doc_rough_asset_occurrences`), `project/storyboard/{mod.rs, prune.rs}` (switching all 4 ref-scan call sites including `restore_missing_roughs` filter at `prune.rs:443`, `ensure_rough_leaf_not_link`, `storyboard_scan_snapshot`, `storyboard_roughs_list`, `.json` underlay scan in `.kalem/conflicts/` & `.kalem/recovery/`, scene & project History restore with `clone_sketch_with_fresh_id` + lock-safe event emission), `events.rs` & `watch.rs` & `commands/project.rs:405-423` (`SKETCH_SAVED`), `conflicts.rs` (`ConflictFileKind::Sketch`, `needs_same_id`), `eligibility.rs:114` (OneDrive `.ksketch.json` `pair_id_needed`), `project/conflicts.rs` (streaming `bytes_id` on `.json`), `conflicts/resolve.rs` (`Sides::detail` diff skip, `Sides::replacement` validation, post-`drop(slot)` emit including `CoreEvent::Conflicts`), `export/pdf/{comic.rs, comic.typ}` (`layout` fitted `vb` container + `underlay_opacity`), and `commands/storyboard.rs` (`tauri_plugin_dialog` folder picker, `storyboard_sketch_keep_recovery`, `storyboard_sketch_combine` `local_sketch` KeepMine/KeepTheirs handling, `recovery_copies` listing) + `ts-rs` bindings + `contract.md` + `mock-backend.ts` (`NO_MENTIONS`, `mock-conflicts.ts` `hasId`/`fileKind`/`idInText`).
- **C2 — Canvas Engine, Tools, 5 Preview Surfaces & `<SketchSheet>` (Desktop + Tablet + Phone):**
  - `src/lib/storyboard/{sketch.ts, sketchRender.ts, sketchFrames.ts, sketchSession.svelte.ts}` + `ast.ts` / `mutationsBlock.ts` / `mutations.ts` (`![rough underlay]` full transition table, `expectedRough` guard on `buildSetRoughSpec`, options `{ roughPath?, expectedLeadRough?, expectedTrailRough? }` + guard on `buildMergeSpreadSpec`, `{ p1Underlay?, p2Underlay? }` on `buildSplitSpreadSpec`, prior-rough merge guard, `resolveSplitRoughs` fix) + `timers.ts` (`storyboard.sketchAutosave`) + `stores/sketchFlush.ts` / `backend.ts` / `lifecycle.ts` / `update.svelte.ts` / `project.svelte.ts` (`registerSketchFlush` / `flushDrafts(): Promise<boolean>` + `#discardUntil`).
  - `src/lib/components/storyboard/{SketchSheet.svelte, SketchCanvas.svelte, SketchThumb.svelte}` (destructured dynamic import routed via `sketchTarget !== null` so Rollup emits the lazy chunk; add `SKETCH_MARKER` to `LAZY_VIEWS` **and** `LAZY` in `scripts/check-bundle.ts` in C2!).
  - Wire all 5 preview surfaces (`StoryboardBoard`, `StoryboardInspector`, `StoryboardRead`, `ScriptCompanion`, `comic.ts` `RoughChipWidget` with CM6 `StateEffect` refresh + `comicMode.ts` `rough underlay`), `ConflictsTab.svelte` (`sketch` branch suppressing `"identical"` / raw JSON merge), `RefreshRoughsDialog.svelte` (occupied `prior_rough_leading` confirmation), top-level mount + key isolation, Underlay trace prompt, atomic Spread merge 2-up seeding, Missing-sketch state (Waiting for Sync vs Remove/Start new), and coalesced async Android Back.
  - Add named targeted E2E check in `.claude/skills/kalem-verify/SKILL.md`:
    `KALEM_E2E_DEV_SERVER=1 VITE_KALEM_FLAG_STORYBOARDCANVAS=1 bun run e2e --project=chromium --project=phone --project=tablet e2e/app/storyboard-canvas.spec.ts e2e/phone/storyboard-canvas.spec.ts e2e/tablet/storyboard-canvas.spec.ts`
    (with `test.skip(process.env.VITE_KALEM_FLAG_STORYBOARDCANVAS !== '1' || process.env.KALEM_E2E_DEV_SERVER !== '1', ...)` guard until C4 removes the flag, matching `storyboard-plan.md` §2).
- **C3 — Hardening, Manual Hardware Check & Two-Model Review:**
  - Run the §7.2 hardware scribble checklist on drawing tablet (Linux WebKitGTK / Windows WebView2) + Android device.
  - Run two-model adversarial review (`gemini-4-neon` high + `claude-opus-5-5` high, `zero blockers, ≥ 8.5/10`) on C1–C2; fix all findings.
- **C4 — Help, Guide, Flag Removal, Visual Baselines & Final Gate:**
  - Update bilingual EN/ID Help entries & Guide scenes (`15-storyboard*.md`, bump `BASE_GUIDE_VERSION` and `ANDROID_GUIDE_VERSION`), remove `storyboardCanvas` flag and E2E skip guards, update visual baselines (new immutable R2 tarball in `scripts/fetch-baselines.sh`), run full `scripts/gate.sh` + `pre-public-audit.py --strict-size`.

---

## 7. Reliable Testing Strategy (No Drawing Skill Required)

### 7.1 Automated Verification (~90% of risk, 100% deterministic)
1. **Rust unit & integration tests (`cargo test`):**
   - **Schema & security:** exact `(kind, aspect) → vb` validation (reject `[0,0]` and huge `vb`), empty `pts: []` rejection, `opacity` bounds, duplicate JSON keys, nesting depth > 8, `v: 2` → `Error::UnsupportedVersion`, uppercase filename rejection, bad `underlay` traversal/control chars, stem-ID mismatch, derived cap ordering (`MAX_TOTAL_POINTS` fires before `MAX_SKETCH_BYTES = 2 MiB` even with 32-char IDs), identical lexicographic-smallest tombstone eviction on save and merge.
   - **Merge & undo algebra:** `merge_sketches` exact commutativity (`merge(A,B) == merge(B,A)` including differing same-ID payloads and tied `underlay_rev`), associativity, idempotence, tombstone delete-wins, Undo-of-Erase fresh-ID survival across combine, `underlay_rev` Clear-underlay survival across combine, over-cap combine refusal.
   - **Renderer & PDF:** `contract/sketch.json` ribbon geometry parity, `nonzero` fill rule on sharp zig-zag self-intersections, SVG 1-decimal quantization, zero `<script>`/external refs, 40-page dense-sketch Typst Comic PDF memory/size test (underlay off and on, aligned inside `vb` box with `underlay_opacity` parity), `tiny-skia` PNG pixel parity check against golden synthetic 4-panel manga & 2-up RTL spread fixtures.
   - **Real `Project` & Sync/History integration:** `Disk::write_new` collision retry, copy-on-first-write when `ref_count > 1` (including **two pages in the same chapter** sharing `sk-x`!) with rewritten JSON `"id"`, `SketchReadOutcome::Missing` for absent C2 file, single-flight `expected_hash` conflict refusal, `storyboard_sketch_keep_recovery` + `storyboard_sketch_resolve_live` (`KeepTheirs` writes `live-sk-*.ksketch.json` via `keep_recovery` with Sync off AND History off!), `storyboard_sketch_combine` with unsaved `local_sketch` (writing on `KeepMine` via `Resolution::Merged`, backing up via `keep_recovery` on `KeepTheirs`), real `kalem-sync` `put_copy` → `.kalem/conflicts/` + `guarded_conflicts` + `Sides::detail` diff-skip + `Sides::replacement` invalid-JSON rejection + post-`drop(slot)` emit + E6 History `eligibility.rs` streaming `bytes_id` on `.ksketch.json` AND OneDrive `.ksketch-DESKTOP.json`, scene-level & project-wide History restore of an **in-place modified** `.ksketch.json` (both sole-ref and shared-ref with fresh-ID rewrite BEFORE `write_body` returning true `DocChange` hash!), linked sketch >24h NEVER pruned (including when referenced only in `.kalem/conflicts/*.md`), Undo-pinned (`exclude`) + `.kalem/conflicts/*.json` + `.kalem/recovery/*.json` (including `-2.json` collision & `live-sk-*.json`) + `![rough underlay]` prune protection, `validate_linked_folder` rejection of `project_root` / `project_root/exports` / `/` / `$HOME` + timestamped non-overwriting export + pre-planted output symlink rejection, and `SKETCH_SAVED` event without spurious `ASSETS_CHANGED`.
2. **TypeScript Vitest tests (`bun run test`):**
   - Cross-language parity against `src-tauri/tests/fixtures/contract/sketch.json` + `underlay_rect` parity + `pinnedRoughsField` `.ksketch.json` pinning.
   - `sketchFrames.ts`: Panel Box snapping, Gutter Knife horizontal/vertical splits, minimum frame size guard, Undo-of-Gutter-Knife fresh-ID tombstoning.
   - `sketchSession.svelte.ts` & lifecycle: single-flight save serialization (zero self-conflicts), `storyboard.sketchAutosave` timer integration, non-throwing `flushSketch()` / `flushDrafts(): Promise<boolean>` writing a recovery copy on failed save/conflict/hide-flush + `#discardUntil` second-close escape (blocked when `allowDiscard: false` in `update.restart`), guarding `handleCloseRequest`, `update.restart`, `project.close`, `project.#load`, `project.importProject`, AND `installHideFlush` still flushing `editorSession.flushAll` when `flushSketch` returns `false` without double-flushing! Clean external reload, `Error::Conflict` → Combine / Keep Mine / Keep Theirs, `SketchReadOutcome::Missing` (Sync pending vs Sync off escape actions), lazy-create `expectedRough` guard + rollback on failed `editorSession.edit`, full `![rough underlay]` transition table (trace/clear/remove/replace/refresh/merge/split), Refresh preserving replaced sketch + occupied-prior confirmation, Spread merge options/prior-rough guard + atomic single-step Undo, `resolveSplitRoughs` (`hasPriorTrail && !hasPriorLead` AND `!hasPriorLead && !hasPriorTrail` on 2-up spread sketch), and `comicPlugin` `StateEffect` refreshing `RoughChipWidget` on `SKETCH_SAVED`.
3. **Playwright E2E + Visual Regression (`chromium`, `tablet`, `phone`):**
   - **Cross-device crosshair alignment test:** Synthetic underlay JPG with known corner crosshairs tested on **Desktop (`1.25×` DPR)**, **Tablet (`2×` DPR)**, and **Phone (`2.75×` DPR)** at both `1×` fit and `2.5×` zoomed+panned, asserting saved `.ksketch.json` points land within **±1 viewBox unit** of each crosshair and align in exported PNG!
   - **Synthetic `PointerEvent` streams:** Pen pressure ramp, S-Pen hover (`buttons === 0` ignored), barrel (`buttons & 2`) & eraser (`buttons & 32` / `33`), `pointercancel` mid-stroke, 1-finger draw vs 2-finger pinch-cancel, palm rejection while pen active.
   - **Key & swipe isolation:** `Ctrl+Z`, `p`, `b` inside `<SketchSheet>` never mutate Board/CM6; canvas drag on Android Read never triggers page swipe.
   - **All 5 surfaces & lifecycle:** Sketch → Board / Inspector / Read / `ScriptCompanion` / CM6 `RoughChipWidget` render cleanly with **zero `kalem-asset://` 403 network errors** (and `SKETCH_SAVED` refreshes `RoughChipWidget` without reloading unrelated rough images), Comic PDF export, desktop PNG folder export, Trace-over-underlay + Clear underlay, Spread merge 2-up + Split, Conflict Combine banner, Android hardware Back coalesced async flush (including staying open on conflict), layout & theme snapshots (Warm paper + Dim paper in Dark mode) + `axe()` (0 violations).

### 7.2 5-Minute Manual Hardware Scribble Checklist (Drawing Tablet & Android)
No art skill needed — mechanical input/OS checks headless browsers cannot sense:
1. **Desktop pen pressure (both WebView engines):** Test separately on **Linux WebKitGTK** and **Windows WebView2** — fast loops/zigzags + light→heavy→light pressure ramp (smooth taper, no kinks, no blobs, low lag).
2. **Android palm rest, two-finger zoom & OS edge gestures:** Rest palm flat while drawing with stylus (zero stray dots, smooth pinch/pan); draw near left/right screen edges to confirm Android edge-swipe Back doesn't drop work, and pull down the top status bar mid-session.
3. **App-switch / lock flush within 1.2 s:** Draw one bold stroke and immediately switch apps / lock Android phone (or Alt+F4 on desktop) within 1.2 s → reopen and confirm the stroke persisted cleanly.
4. **Stick-figure 4-panel *name* smoke test:** Panel Box + Gutter Knife into 4 panels + Rough/Ink strokes + Dim paper toggle + Erase + Undo/Redo + Done → check Board thumbnail, Read mode, Comic PDF, and exported timestamped PNG folder.
5. **Underlay trace test:** Attach JPG → open Sketch → **Trace over underlay** → verify stroke lands directly on traced feature → toggle eye → Clear underlay → confirm clean state.
