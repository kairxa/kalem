# ADR #73 — Kalem Publish Connection

**Status:** Accepted (`0.2.x`, Issue #24; enabled in desktop defaults for launch via `default = ["sync", "publish"]`, gated off on Android pending mobile auth)
**Companion Contract:** `kalem-publish` Contract `0.12` (`kairxa/kalem-publish#8`)

## Context

Writers in Kalem want one-click prose publishing and calm weekly chapter drops to `*.kalem.page`, while keeping finished manga/comic page hosting, themes, custom domains, homepage CMS, and BYOM gating strictly in Kalem Publish Studio (`studio.kalem.ink`). Public web publishing is fundamentally unencrypted and public-facing, so it must stay cleanly separated from Kalem Sync's private end-to-end encrypted vault, add zero new external Cargo/npm dependencies, and impose `< 1 KB` startup overhead when `capabilities.publish` is off.

## Decisions

1. **Contract `0.12` Snapshot Hydration & No `GET /v1/slugs/:slug`:**
   - Kalem requires `kalem-publish` Contract `0.12` (`GET /v1/sites/:siteId/snapshot`) returning whole-body canonical SHA-256 `ETag` (invalidated on `siteGeneration`, `state`, `customDomain`, `metadata`, `nodes`, or `assets` changes), stripped of internal `r2Key`/`pagesIndexR2Key` fields, and budget-exempt.
   - Kalem fails closed (`ContractMismatch`) against any server reporting `< 0.12` or `404` on `/snapshot` rather than guessing state or falling back to `mode: "full"`.
   - No pre-submit `GET /v1/slugs/:slug` endpoint is added (avoids draft/takedown enumeration oracles and per-keystroke DO wakes). Wizard Step 1 validates `NewSiteSlugSchema` locally; `POST /v1/sites` `409 slug_taken` is authoritative (after lost-`201` draft-site adoption checks).

2. **Cargo Feature & Sans-IO Isolation (`crates/kalem-publish-client/`):**
   - `publish` is a Cargo feature orthogonal to `ai` and `sync` (enabled in `default = ["sync", "publish"]` for launch while remaining independently compilable via `--no-default-features --features publish`), with zero new external Cargo or npm dependencies.
   - `crates/kalem-publish-client/` is sans-IO (no network, no filesystem, no Sync crypto, no OpenSSL; compiles to `wasm32-unknown-unknown`) and owns Contract `0.12` wire types, 56 typed error codes, `RESERVED_SLUGS` + slug/URL validators, canonical HTML5 pre-checker, manifest ops, and the 5-guard rebase analyzer.
   - Shared OS-root PQ TLS (`src-tauri/src/net/tls.rs`), keychain store (`net/secret_store.rs`, using `zeroize::Zeroizing` and parameterized service prefixes), and strict `https://` browser opener (`net/browser.rs`) are extracted for `#[cfg(any(feature = "sync", feature = "publish"))]` without pulling `kalem-sync-engine` into Publish-only builds.

3. **2-Path Auth & Studio Handoff Hardening:**
   - Path A (`cfg!(feature = "sync")` signed in) requests a short-lived Publish assertion through Sync's account door; Path B (Publish-only or Sync signed out) uses browser-mediated PKCE loopback (`127.0.0.1:<ephemeral>`, single-use `state` + `Zeroizing<String>` `code_verifier`) with zero `argon2`, `chacha20poly1305`, or Sync vault device slots.
   - `kp1_` tokens, PKCE verifiers, assertions, and single-use Studio `?code=` URLs are held in `Zeroizing<String>`, never placed on the OS clipboard, never logged, and never persisted to project files. `Copy Studio URL` copies bare `https://studio.kalem.ink`.
   - `publish_sign_out` fails closed: best-effort server revocation followed by unconditional local keychain + account metadata deletion even offline.

4. **Metadata Ownership, Two-Tier State & Fail-Safe Patch/Rebase:**
   - Kalem owns `SiteMetadata` for Kalem-authored sites via `kalem.yaml` (`publish:` key + shared top-level `title`/`author`), written through `Project`'s `Disk::write` (`SelfWrites` suppresses watcher storms).
   - Volatile snapshot cache and crash-safe idempotency journal live in device-local `.kalem/local/publish-{state,pending}.json` (excluded from Git and Sync), written atomically inside `src-tauri/src/publish/`.
   - `mode: "full"` is allowed ONLY on initial publish (`activeReleaseId == null`) and forbidden on live sites to protect Studio `cms`/`cover` assets. Server-side `readingOptions` and unmodified `coverAssetHash` are preserved across `mode: "patch"`.
   - Offline sites (`unpublished` / `taken_down`) abort publish unless explicitly confirmed (`unpublished` only; `taken_down` is non-retryable).
   - `409 stale_base` auto-rebases silently only when all 5 guards hold (online state match, hydrated local base, structural disjointness including ancestors and deleted subtrees, unchanged metadata, and clean local dry-run with zero slug/Studio/`sortOrder` conflict).

5. **Canonical HTML5 Compiler & EXIF-Stripping Raster Pipeline:**
   - `core/export/publish_html.rs` walks `BinderNode` directly (`compile == true`, excluding trash, `comic`, and `vn`, forcing `Accept` suggestions and `Drop` comments), preserves `nodeId`/hierarchy, hoists footnotes out of links, caps heading IDs to `k-h-<1..60>`, and is verified against real `parse5` (`../kalem-publish/contract/sanitizer.ts`) across fixtures plus a 500-document seeded random-IR corpus.
   - `core/export/publish_assets.rs` sniffs and rejects animated GIF/APNG/WebP and unsupported formats pre-decode, applies EXIF orientation before stripping all EXIF/GPS/XMP metadata, and preserves opaque PNG line art without forced JPEG conversion.
