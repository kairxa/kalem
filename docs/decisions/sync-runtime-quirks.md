# Decision record: Sync runtime, network, and engine invariants

## Context

Extracted during the `#36` comment-ban audit across `src-tauri/src/sync/`, `crates/kalem-sync-engine/`, and `crates/kalem-sync-crypto/`. These invariants supplement the E4/E6 commit records and `docs/sync-engine-map.md` with subtle runtime, drop-order, OS, and serialization constraints.

## App-side Sync runtime (`src-tauri/src/sync/`)

- **Compile-time `log` cap for `tungstenite`** (`src-tauri/src/sync/live.rs`): `use log as _;` intentionally links the `log` crate's compile-time `max_level_*` feature cap so `tungstenite` cannot emit verbose or secret-bearing WebSocket logs. Do not remove it as an unused import.
- **HTTP client TCP keepalive** (`src-tauri/src/sync/http.rs`): `build_client` sets no total request timeout so large uploads can run under stall timeouts. TCP keepalive probes must stay enabled on the blocking HTTP client so a silently dead mid-request connection tears down its blocked reader thread after cancellation instead of leaking the thread indefinitely.
- **Dynamic Win32 connectivity registration** (`src-tauri/src/sync/connectivity.rs`): `iphlpapi.dll` is loaded via `LoadLibraryExW(..., LOAD_LIBRARY_SEARCH_SYSTEM32)` and `GetProcAddress` rather than static FFI because `NotifyNetworkConnectivityHintChange` is absent on older Windows 10 builds; a static import would stop Kalem from launching there.
- **Windows `tungstenite` handshake `TimedOut` vs `WouldBlock`** (`src-tauri/src/sync/live/socket.rs`): `tungstenite` only resumes handshakes on `WouldBlock`, whereas Windows returns `TimedOut` on read-timeout slices. A stalled Windows handshake therefore drops out to full-connect backoff rather than resuming inline.
- **System browser opener defence-in-depth** (`src-tauri/src/sync/open.rs`): `open_in_browser` re-enforces `https://` with no spaces or control characters even after caller host checks because `ShellExecuteW("open", ...)` launches arbitrary executables or files and `xdg-open` parses a leading `-` as a flag. `ShellExecuteW` returns an `HINSTANCE` where values `> 32` indicate success.
- **Rust struct drop order** (`src-tauri/src/sync/worker/drive.rs`, `src-tauri/src/sync/tests/rig.rs`):
  - `Worker::lock_file` (`LockGuard`) must remain the last field on `Worker` so Rust's declaration-order drop releases the profile lock only after every driver and `DeviceOwner` has flushed and dropped.
  - On the test `Rig`, `lock_guard` must drop before `tmp` (restoring read-only lock-dir permissions before `TempDir` cleanup), `tmp` after drivers and books (books outlive close-checkpointing drivers), and `seed_guard` last.
- **Staging keyring isolation** (`src-tauri/src/sync/keys.rs`): Under `#[cfg(kalem_staging)]`, `KeyringStore::entry` prefixes the keyring user with `/staging/` so a staging build sharing a profile or service suffix never collides with or wipes production OS keychain entries.
- **Governor generation before keychain token** (`src-tauri/src/sync/worker/books.rs`): `ensure_ctx` must fetch `self.govs.get_or(...)` before `self.doors.token(account)` so a token read prior to credential rotation can never be paired with a newer governor generation.
- **Authoritative usage on `POST /redeem`** (`src-tauri/src/sync/hosted/account_calls.rs`): `redeem` calls `note_account_grant` rather than `note_account` because ordinary redeem replies carry synthetic usage and the wire shape does not distinguish the fallback reply carrying authoritative usage; calling `note_account` would overwrite real usage.
- **Staging sign-up teardown order** (`src-tauri/src/sync/staging.rs`): Deleting the account wipes the Cloudflare Account DO before returning `202` (causing a subsequent device delete to fail `unauthorized`), whereas deleting the device first revokes the token needed to delete the account. Sign-up teardown therefore deletes the account without a separate device delete.

## Sync engine and crypto crates (`crates/kalem-sync-*`)

- **`parse_pins` skips floor and ceiling checks** (`crates/kalem-sync-engine/src/hosted/auth.rs`): `parse_pins` intentionally accepts stored KDF parameters outside the current `KDF_FLOOR` or ceiling so raising `KDF_FLOOR` never nukes an existing user's pins file; `checked_params` enforces the active bounds at use time.
- **`HostedError` omits `Debug` and `std::error::Error` in production** (`crates/kalem-sync-engine/src/hosted/errors.rs`): `HostedError` is a mapped protocol outcome, not a `std::error::Error`, and only derives `Debug` under `#[cfg_attr(test, derive(Debug))]`. Implementing `std::error::Error` would require `Debug`, which is forbidden in production so keys and response bodies cannot leak into logs. Translators match arms explicitly and logs use `Display`.
- **`decode_payload` raw-length pre-allocation guard** (`crates/kalem-sync-engine/src/state/history_intent.rs`): The encoder never emits JSON escape sequences for base64url characters, so `decode_payload` rejects `raw.len() > ENCODED_MAX + 2` before calling `strict::string_raw` to bound allocation against oversized inputs.
- **Envelope key hashing** (`crates/kalem-sync-crypto/src/envelope.rs`): `JsonMode::Meta` uses FNV-1a because envelope metadata objects hold tiny fixed key sets, whereas `JsonMode::History` uses a 128-bit BLAKE3 fingerprint for large user-controlled path maps (pinned by `history_json_uses_blake3_for_decoded_keys`).
