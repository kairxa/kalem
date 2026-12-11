# Kalem QA & Functional Hardening Suite

This document records Kalem's tiered QA architecture, durability invariants, external format oracles, and measured pre-release baselines (Issue #25).

## 1. Execution Tiers & Cadence

| Tier | Cadence | Entrypoint | Target Runtime | Coverage |
| --- | --- | --- | --- | --- |
| **Tier 0** | Inner dev loop | `bun run check`, targeted `vitest` / `cargo test` | Seconds | Focused unit and type checks |
| **Tier 1** | Daily dev / pre-commit | `scripts/gate.sh --fast` | `< 3s` added | `FaultFs`/`VolatileFs` durability & publish tests, TS storyboard mutation properties (`mutations.prop.test.ts`), expanded shared `storyboard.json` vectors, `proptest` (`storyboard_prop.rs`, `rebase_prop.rs`), PSD Tier 1 BLAKE3 byte-hash pin (`psd-oracle-receipt.json`), `v0.1.0-beta.1` migration fixture, and `cargo clippy --all-targets` compile-checking all Tier 3 `examples/` |
| **Tier 2** | Every PR / finished tree | `scripts/gate.sh` | `0s` added | Full commit gate unchanged |
| **Tier 3** | Pre-release / encoder or compiler changes | `scripts/qa-release.sh` | ~10–20 min | Dual PSD oracle (`ag-psd` + `psd-tools` + `--self-test`, skipped if Tier 1 pin matches unless `--force-psd`), `qa_torture` (150k-word 5-format compile + `epubcheck` + `pdfjs-dist` + 40-page 300 DPI layered PSD peak RSS), 500-doc Rust↔TS storyboard differential parity sweep, Publish HTML conformance, and 5-seed Playwright `--project=qa` monkeys |
| **Tier 4** | Before Android APK / Play release | `kalem-qa-hunt` Charter 9 (`agent-device`) | ~10 min | Real Android Phone + Tablet Emulator: landscape Comic Studio + Gboard IME, live orientation rotation mid-panel-edit, Sketch canvas palm rejection + `FileProvider` `ACTION_SEND` share (`0` `SecurityException` / `FileUriExposedException` in `logcat`) |

## 2. Workstream Notes & Error-Handling Policy

### Workstream #1 — `ProjectFs` Consolidation & Atomic Durability
- **Mid-write `.kalem-tmp` cleanup (`src-tauri/src/core/fs.rs`, `src-tauri/src/core/export/mod.rs`):** `write_fresh_tmp` unlinks the temp file on write/sync failure *only after* our own `open_fresh_tmp` (`create_new(true)`) succeeded, never unlinking a refused pre-existing symlink or another writer's temp file. `export::write_output` uses `unique_tmp` and cleans up non-link temp files on failure.
- **`FaultFs` mid-write injection (`src-tauri/src/core/fs_fault.rs`):** `FaultFs.fail_mid_write_full` creates a real partial temp file via `write_fresh_tmp` and returns `ErrorKind::StorageFull`, proving zero `.kalem-tmp` residue under disk-full conditions.
- **Publish persistence (`src-tauri/src/publish/state.rs`, `engine.rs`, `rebase.rs`, `commands/publish.rs`):**
  - `ProjectFs::write_atomic_unique` is enabled for `#[cfg(any(feature = "sync", feature = "publish"))]` and used by `publish/state.rs` with durable parent directory flushes (`ensure_durable_dir`) verified by `VolatileFs::materialise_lost`.
  - `read_state`, `read_pending`, and `read_account` return `Ok(None)` only on `ErrorKind::NotFound`; corrupt or truncated JSON returns `Err(Error::Invalid(_))`. `run_publish_snapshot` fails closed with `corrupt_state` if `publish-pending.json` is unreadable.
  - **Audit of the 7 `state::write_*` sites:**
    - **Propagated (critical state/journal transitions):** `engine.rs` post-preflight `write_pending` (aborts uncommitted release and returns `PublishRunOutcome::Error`), `rebase.rs` snapshot `write_state` and rebased `write_pending` (returns `StaleBaseDecision::Done(PublishRunOutcome::Error)`).
    - **Logged best-effort cache refreshes:** `engine.rs` `refresh_snapshot` (3 sites after successful remote GET/304), `engine.rs` `finish_publish_state` (post-commit cache enrichment, after remote commit has already succeeded so we never misreport a committed release as failed), and `commands/publish.rs` `publish_account` (cached account snapshot refresh). All log failures via `crate::core::log` instead of silently discarding them.
- **Drawing export & Android share (`src-tauri/src/core/project/storyboard/sketch.rs`, `export.rs`):** `write_export_file_new`, `storyboard_export_drawing_to_parent`, `storyboard_export_drawing_page`, and `prepare_android_share_file` (which removes empty `slot_dir` on write failure) route through `&dyn ProjectFs` without adding direct `rename`/`sync_dir` calls inside `BARRIER_SOURCES`.

### Workstream #2 — Property Tests & Rust↔TS Storyboard Parity
- `src/lib/storyboard/mutations.prop.test.ts`: Seeded Mulberry32 over 100 chapters exercising all 9 CodeMirror mutation builders (`mutations.ts` / `mutationsPanel.ts`).
- `src-tauri/tests/fixtures/contract/storyboard.json` + `src-tauri/examples/storyboard_diff_gen.rs` + `scripts/qa-storyboard-parity.sh`: Tier 1 shared contract vectors plus a Tier 3 500-doc Rust↔TS differential sweep (`500/500` exact match across AST, layout, and all 4 sheet modes).
- `src-tauri/src/core/tests/storyboard_prop.rs`: `proptest` (`with_cases(64)`) verifying `merge_sketches` commutativity, no silent loss, tombstone dominance, and `validate_sketch` closure, plus dedicated over-limit rejection, `MAX_TOMBSTONES = 8_000` cap resurrection behavior, and randomized `prune_unused_roughs` safety (including NFD/NFC filenames, trashed docs, and shared transitive underlays).
- `crates/kalem-publish-client/tests/rebase_prop.rs`: `proptest` (`with_cases(128)`) verifying the semantic post-condition of `analyze_stale_base_rebase`.

### Workstream #3 — Dual PSD Oracle, BLAKE3 Pin & `pdfjs-dist` Oracle
- `src-tauri/examples/psd_oracle_gen.rs` generates 7 locked PSD fixtures (`MangaB5` 300 DPI & 72 DPI, spreads with hidden/visible JPEG underlays, empty transparent fallback `[0,0,0,0]`, `ComicUs` 300 DPI external JPEG spread, and a 200-stroke / 12-polygon stress page).
- `tools/qa-psd-oracle/` holds pinned `ag-psd` (`34.2.5`) and `psd-tools` (`1.27.0`) + `pillow` (`13.0.0`) manifests. Dependencies are installed strictly under `${XDG_CACHE_HOME:-$HOME/.cache}/kalem-qa/psd-oracle/` (never inside the repository). Both parsers support `--self-test` to prove they reject corrupted headers and truncated payloads.
- `src-tauri/tests/psd-oracle-receipt.json` pins Tier 1 BLAKE3 byte digests verified by `sketch_psd::tests::psd_oracle_blake3_byte_pin_matches_receipt`. Whenever `sketch_psd.rs` intentionally changes PSD output bytes:
  1. Run `scripts/qa-psd-oracle.sh --write-receipt /tmp/kalem-psd-review`.
  2. Open the generated PSDs once in Krita and Clip Studio Paint and record the manual acceptance date in `src-tauri/tests/psd-oracle-receipt.json`.
  3. Commit the updated receipt alongside the encoder change.
- `scripts/qa-pdf-oracle.mjs` validates generated PDFs with the root `pdfjs-dist` dependency (page count, zero warnings, expected extractable text).

### Workstream #4 — Authentic `v0.1.0-beta.1` Migration Fixture
- Generated directly by tag `v0.1.0-beta.1` (`4cf6faed`), scrubbed of `.git/` and `.kalem/local/`, and committed under `src-tauri/tests/migrations/v0.1.0-beta.1/`.
- Tested by `src-tauri/src/core/tests/migrations.rs` (copy to temp dir → open → in-place `compile_config_set` & `doc_set_meta` → HTML compile → edit/reopen), verifying unknown YAML keys and comments survive byte-for-byte.

### Workstream #5 — Pre-Release Backend Torture Soak (`src-tauri/examples/qa_torture.rs`)
Standalone release binary measuring the two unmeasured scale gaps in a clean process for `VmHWM` peak RSS.

#### Initial Measured Baselines (Linux x86_64, release build)
- **Dual PSD Oracle (`scripts/qa-psd-oracle.sh`):** 10/10 PSDs (7 locked fixtures + 3 extra Tier 1 pin PSDs) passed `ag-psd@34.2.5` + `psd-tools@1.27.0` + `--self-test`; Section 4 vs Section 5 cross-composite agreement `max_diff <= 3` (`0` on empty fallback, `1` on 300 DPI paper/underlay/stress pages, `2` on transparent 72 DPI & external JPEG spreads, `3` on the transparent spread + underlay + hidden layer pin). Receipt pins both `tier1_pins` BLAKE3 digests and `encoder_source_sha256`.
- **Prose 162,600-word / 300-scene / 200-Codex / 300-footnote compile (`qa_torture`):**
  - MD: `996,496 B` in `49 ms`
  - HTML: `1,058,987 B` in `47 ms`
  - DOCX: `1,718,498 B` in `106 ms`
  - EPUB: `38,937 B` in `47 ms` (`epubcheck`: `0` fatal, `0` errors, `0` warnings)
  - Typst PDF: `1,946,557 B` (`481` pages) in `1,235 ms`
  - Publish HTML batch (`--features publish`): `30` chapters, `1,043,920 B` in `48 ms`
  - Peak `VmHWM` after prose phase: `357,256 KiB` (~349 MiB)
- **40-page 300 DPI layered PSD batch (`qa_torture`):**
  - `40` PSDs (`1,108 MiB` / `1,162,200,317 B` total) in `133,891 ms` (~3.35 s/page)
  - Peak `VmHWM`: `476,508 KiB` (~465 MiB)

### Workstream #6 — Android Storyboard + Sketch Share Charter
Recorded as Charter 9 in `.claude/skills/kalem-qa-hunt/SKILL.md` for Tier 4 pre-release execution via T3 `agent-device`.
