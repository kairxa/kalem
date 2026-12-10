# ADR: Storyboard Drawing-App Export, Round-Trip Detection & Android Share

- **Status:** Accepted
- **Date:** 2026-12-11
- **Issue:** #23

## Context

Comic artists thumbnail chapters inside Kalem's Storyboard Canvas and then move to dedicated drawing apps (Clip Studio Paint, Krita, Photoshop, ibisPaint X, Procreate) to ink, tone, and letter. Exporting only flat 1600px opaque PNGs forces manual canvas resizing, loses draft/ink/frame/guide separation, lacks print DPI metadata, creates timestamped folder clutter on repeated exports, and offers no direct hand-off from Android tablets.

## Decision

### 1. Pure-Rust Layered PSD Writer (`sketch_psd.rs`, Zero New Crates)

Kalem writes standard PSD v1 (`8BPS`) RGB 8-bit files directly without adding Cargo dependencies:

- **Dimensions & DPI:** `Print300` outputs `2150×3040` / `4300×3040` (Manga B5, scale `2.15`) and `2000×3000` / `4000×3000` (US Comic, scale `2.00`), keeping spread widths exact `2×` page widths so the center gutter falls on an integer pixel. `Screen1600` matches the 1600px long-edge ratio at 72 DPI. Pixel dimensions are capped at `30_000 × 30_000` and `20_000_000` total pixels.
- **Image Resources (Section 3):** Always writes `0x03ED` (ResolutionInfo at 300 or 72 DPI). When guides are enabled, writes `0x0408` (Grid & Guides) with each viewbox guide coordinate scaled to output pixels and multiplied by 32 (`(coord_vb * scale * 32.0).round() as i32`), padding odd-length resource payloads (9 spread guides = 61 bytes) with a single `0x00` byte.
- **Layer Stack (Section 4, bottom-to-top):** `Paper` (optional, streamed O(`width`) constant `0xFF` PackBits rows with zero `Pixmap` allocation), `Underlay` (included when requested even if hidden in Kalem, preserving hidden state via `flags` bit 1 = `0x02` inverted visibility), `Draft` (`mul `, non-photo blue `#2b7fff` luminance ramp when enabled, or external JPEG rough, or empty fallback layer so `layer_count` is never 0), `Lines` (`mul `), `Panel Frames` (`mul `, opaque `#1b1a18`, visible if any owning layer is visible), and `Guides` (`mul `, PSD opacity `56` ≈ 22%, rasterized at full alpha `255` so opacity is not double-applied).
- **Tight Exclusive Rects & Channel Lengths:** Each rasterized layer computes its tight exclusive bounding box `[top, left, bottom = max_y + 1, right = max_x + 1]` (or `[0, 0, 0, 0]` if empty), demultiplies straight RGBA via `tiny_skia::PremultipliedColorU8::demultiply()`, and encodes planar channels `[-1 (A), 0 (R), 1 (G), 2 (B)]`. Empty rects record `channel_data_len = 2` (raw compression header `0u16`); non-empty rects record `2 + 2 * rect_h + compressed.len()`. Layer Info payload is padded to a 4-byte multiple.
- **Merged Composite (Section 5):** `WhitePaper` uses `num_channels = 3` and positive `layer_count`; `Transparent` uses `num_channels = 4`, negative `layer_count`, and white-matted composite RGB (`premultiplied + (255 - a)`) so `a == 0` encodes `[255, 255, 255, 0]` and anti-aliased edges have no dark halos in previewers. Hidden underlays and zero-opacity layers are skipped in Section 5 compositing.
- **Peak RAM Budget:** Layers are rasterized one at a time, compressed, composited onto a single surface, and dropped before the next layer allocates.

### 2. Transparent Rough Overlay PNG (`sketch_render.rs`)

- Supports `Transparent` (with white paper un-matting for external JPEG roughs when blue pencil is off, and a paper levels floor at luma 230 when blue pencil is on) and `WhitePaper`, at `Print300` or `Screen1600`.
- Immediately after validating the 33-byte PNG signature + `IHDR` chunk length and type (`[0, 0, 0, 13, b'I', b'H', b'D', b'R']`), injects IEEE-CRC32-checksummed `pHYs` (`11811` px/m for 300 DPI; `2835` px/m for 72 DPI) and `tEXt` (`Software\0Kalem rough export`) chunks before `IDAT`.

### 3. Marker-Only Collision-Free Round-Trip & 1-Level Subfolder Scan (`scan.rs`)

- `.psd` files are ignored by `is_supported_rough_ext`.
- `scan_one_candidate` skips untouched Kalem rough PNGs strictly by reading pre-`IDAT` PNG chunks for `tEXt` payload `Software\0Kalem rough export`, marking them `Rejected("kalem_export")` (displayed neutrally in UI, never counted toward duplicate conflicts). Filename-based rejection is intentionally avoided so an artist who inks over `p01-rough.png` and saves (stripping Kalem's `tEXt` chunk) imports cleanly.
- `scan_linked_folder` scans top-level entries plus 1 level inside safe non-symlink child directories ending with `- PSDs`, `- Roughs`, or `- Draf` (with optional ` (2)`..` (99)` copy suffix). `prepare_refresh_item` revalidates the 1-level subfolder against symlinks/junctions before opening via `open_regular_no_follow` and passes only the leaf filename to `prepare_rough`.

### 4. Studio-Native Smart Re-Export Packaging (`project/storyboard/export.rs`)

- Whole-chapter export creates one clean studio-native chapter folder (`<Title> - PSDs`, `<Title> - Roughs`, or `<Title> - Draf` in Indonesian) with dynamic folio zero-padding (`pad >= 2`).
- Default mode (`AddMissing`) reuses an existing safe folder and writes only missing page files via `create_new(true)`, never overwriting artist work. `FreshCopy` atomically allocates ` (2)`..` (99)`. Newly created folders with zero written files are removed immediately.
- Single-page desktop export validates the target parent via `validate_linked_folder`, derives `canon_parent.join(file_name)`, and verifies both `export::check_target` and `!is_unsafe_link_or_junction`.

### 5. `sync`-Independent Android Single-Page Share (`mobile/jni_bridge.rs` + `KalemBridge.kt`)

- `jni_bridge.rs` splits `KalemBridge` class caching and `with_android_context` out from `#[cfg(feature = "sync")]` so `KalemBridge.shareFile` compiles and works with default features (`sync` OFF), while `KalemKeystore` remains `sync`-gated.
- Share writes exclusively to `<app_cache_dir>/share/<8hex>/<file_name>` (bounded to 64 MiB per file, sweeping stale entries > 1 hour / > 8 entries / > 128 MiB total; clamping spreads with active underlays at 300 DPI to `Screen1600`), never mutating project data.
- `KalemBridge.shareFile` (`@JvmStatic`) validates MIME allowlist (`image/vnd.adobe.photoshop`, `image/png`) and canonical containment under `cacheDir/share`, builds a `FileProvider` URI, and sets an explicit-MIME `ClipData` alongside `FLAG_GRANT_READ_URI_PERMISSION`.

### 6. Chapter Sheet `Balloons` Mode (`sheet.rs` + `sheet.ts`)

- `SheetMode::Balloons` emits lettering-ready dialogue and caption paragraphs (with optional SFX) separated by `\n\n` with no chapter title, `PAGE`, or `PANEL` headings, kept byte-identical between Rust and TypeScript via contract fixtures.
