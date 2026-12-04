# Sync E4 commit 2b: the call audit and the log worklist

Commit 2b's report, kept in the tree (`docs/sync-e4.md` D5.5, D5.3, row 2b's done-when: "every driver-level call named with its class; the shared log lines each masked or moved"). Commit 7's end-to-end canary closes what this leaves owed.

## 1. Every driver-level call the worker sends (D5.5)

Classes: the vault ops' lanes (`Lane::Reads`, `Lane::Writes`, `remote.rs` `RemoteOp::lane`) and the account calls' shapes (`AccountCall`: `Token`, `Poll`, `VaultCreate`, `Meta` (3a-0's hourly 426 recheck only); `Open` is 2c's sign-in flows, which the worker never sends). "Admitted and reported" names the governor calls that count the request once (D1.2: nothing counts twice).

| Call | Where (worker side) | Class | Admitted and reported by |
|---|---|---|---|
| `List`, `Changes`, `Get`, `GetRange` | `Worker::turn` → `VaultRemote::exec_at` → `HostedRemote::exec` (raw `Http::send`) | `Lane::Reads` | `Driver::next` (the engine's poll on the governor's snapshot), then `Driver::finish` (`gov.report_remote`) |
| `Put`, `UploadCreate`, `UploadPart`, `UploadComplete`, `UploadAbort` | the same | `Lane::Writes` | the same; quota through `Governor::quota_admits` in the engine |
| the download's `kalem.yaml` GET (D1.14) | `Worker::fetch_book` → `hand_get` → `VaultRemote::exec_at` | `Lane::Reads` | by hand in `hand_get`: `gov.admits(now, Lane::Reads)`, then `gov.report_remote` (M8) |
| `GET /vaults/{v}/o/k/project` (the keys, the join's title) | `HostedDoors::vault_keys` → `hosted::read_kproject`. Enrollment and Books share `KProjectScan` and `ProjectReader::lookup` → `hosted::read_kproject`, each at fresh `http.completion(now)`. Recovery checks the project seal with `hosted::read_kproject` | `AccountCall::Token` | `Http::call` |
| `GET /vaults?limit=1000` (discovery and recovery ownership) | `hosted::vaults_list`, one request. `parse_vaults` requires valid, strictly increasing IDs, up to 1,000 rows and explicit null `next` | `AccountCall::Token` | `Http::call` |
| `PUT /vaults/{v}` (vault create) | `HostedDoors::mint` → `BookAccess::create` → `vault_create_once`. Recovery replay calls `vault_create_once` with its saved ID | `AccountCall::VaultCreate` | `Http::call` |
| `PUT /vaults/{v}/o/k/project` (`If-None-Match: *`) | `BookAccess::seal` → `put_kproject`, with the enrollment seal or recovery’s saved seal | `AccountCall::Token` | `Http::call` |
| `GET /vaults?limit=1000` background poll, including the first one without an ETag | `Worker::poll_vaults_when_due` → `hosted::vaults_poll` (one complete inventory validated by `parse_vaults` under `I-vault-inventory`, covering the 1,000-vault account ceiling) | `AccountCall::Poll` | `Http::call` |
| `GET /v1/account` (the hourly recheck under a 402 or held stop, 3a-0 R1) | `Worker::recheck_when_due` → `hosted::account_stamped` | `AccountCall::Token` | `Http::call_at` |
| `GET /v1/meta` (the hourly recheck under a 426 stop, 3a-0 R1) | `Worker::recheck_when_due` → `hosted::meta` | `AccountCall::Meta` | `Http::call` |
| `POST /live/ticket` | `Live::step` / `Live::note_focus` → `hosted::ticket` | `AccountCall::Token` | `Http::call` |
| the WebSocket upgrade and its frames | `Live::step` (tungstenite over the shared TLS config) | not an HTTP request: the ticket above is the admitted call | the live machine's backoff; frames are reads only |

A connectivity-restored hint can advance one existing poll during an outage. Scheduled and advanced polls share a rolling 60-second slot in the worker. A missing reservation or governor refusal sends zero requests.

Nothing in the worker or the binding builds a request or sends raw. The source check `sync::bind_tests::every_worker_request_passes_an_admitting_door` pins this table's shape: `exec_at` is called in exactly the turn (between `next` and `finish`) and `hand_get` (between `admits` and `report_remote`), and every `hosted::` function the worker calls passes `Http::call`. `sync::bind_tests::the_download_get_is_admitted_and_reported_by_hand` checks the hand GET's behaviour: a refusing lane sends nothing, an admitted GET counts once.

## 1b. Every driver-level call the account lane sends (commit 2c-1, D5.5; 2c-2 and 2c-3 extend it)

Same classes. Every call runs on the lane's own door (`Http::new`, never a `for_vault` clone of the worker's) and the account's shared governor from the registry (M10), through `Http::call` — the pre-identity flows on the lane's lobby governor, which a success adopts. The one exception stays `Notices::fetch` (below).

| Call | Where (lane side) | Class | Admitted and reported by |
|---|---|---|---|
| `POST /v1/auth/sign-out` | `Signout`, `KeysRetry` (discard, and the same-account discard's sign-out half), the hold's reaping, and the same-account adopt's stale-token revoke → `hosted::signout` (skipped under a 401 or 426 stop; one retry on a short `Refused`) | `AccountCall::Token` | `Http::call` |
| `POST /v1/challenge` | `SignupStart` → `hosted::challenge` | `AccountCall::Open` | `Http::call` |
| `GET /v1/challenge/{id}` | `ChallengePoll` → `hosted::challenge_poll` | `AccountCall::Open` | `Http::call` |
| `POST /v1/auth/params` | `Signin`, `PasswordChange`, `RecoveryRotate`, `AccountDelete` → `hosted::params` | `AccountCall::Open` | `Http::call` |
| `POST /v1/auth/sign-up` | `SignupFinish` → `hosted::signup` | `AccountCall::Open` | `Http::call` |
| `POST /v1/auth/sign-in` | `Signin`, `SigninReplace` → `hosted::signin` | `AccountCall::Open` | `Http::call` |
| `POST /v1/auth/recover/begin` | `RecoverBegin` → `hosted::recover_begin` | `AccountCall::Open` | `Http::call` |
| `POST /v1/auth/recover/finish` | `RecoverFinish` → `hosted::recover_finish` | `AccountCall::Open` | `Http::call` |
| `POST /v1/auth/password` | `PasswordChange` → `hosted::password` | `AccountCall::Token` | `Http::call` |
| `POST /v1/auth/recovery` | `RecoveryRotate` → `hosted::recovery` | `AccountCall::Token` | `Http::call` |
| `POST /v1/account/delete` | `AccountDelete` → `hosted::account_delete` | `AccountCall::Token` | `Http::call` |
| `GET /v1/meta` (the KDF floor) | `SignupFinish`, `RecoverFinish` → `hosted::meta` | `AccountCall::Meta` | `Http::call` |
| `GET /v1/account` | `Account`, `Redeem` → `hosted::account_stamped`, `hosted::redeem_stamped` | `AccountCall::Token` | `Http::call_at` |
| `GET /v1/meta` (the checkout flag, once per account) | `Account`, `Redeem` → `hosted::meta` | `AccountCall::Meta` | `Http::call` |
| `GET /v1/devices` | `Devices`, `DeviceRemove` (this-device check) → `hosted::devices` | `AccountCall::Token` | `Http::call` |
| `PATCH /v1/devices/{id}` (the label sealed in Rust) | `DeviceLabel` → `hosted::device_patch` | `AccountCall::Token` | `Http::call` |
| `DELETE /v1/devices/{id}` | `DeviceRemove` → `hosted::device_delete` | `AccountCall::Token` | `Http::call` |
| `POST /v1/redeem {code}` | `Redeem` → `hosted::redeem_stamped` | `AccountCall::Token` | `Http::call_at` |
| `GET /v1/billing` | `Billing` → `hosted::billing` | `AccountCall::Token` | `Http::call` |
| `GET /v1/vaults` (the books listing) | `Books` → `KProjectScan::list` → `hosted::vaults_list` (one validated inventory) | `AccountCall::Token` | `Http::call` |
| `GET /v1/vaults/{v}/o/k/project` (the books' titles) | `Books` → `ProjectReader::lookup` → `hosted::read_kproject` (fresh `door.completion(now)`) | `AccountCall::Token` | `Http::call` |
| `POST /v1/vaults/{v}/delete {authKey}` | `BookRemove` → `hosted::params`, then `hosted::vault_delete` | `AccountCall::Open`, then `AccountCall::Token` | `Http::call` |
| `GET /v1/meta` (the notices rev, the checkout page) | `Notices`, `CheckoutOpen` → `hosted::meta` | `AccountCall::Meta` | `Http::call` |
| `POST /v1/billing/portal` | `PortalOpen` → `hosted::portal` | `AccountCall::Token` | `Http::call` |
| `GET /v1/notices.json` | `Notices` → `Notices::fetch` (the audit's one exception: its own hourly limiter, never reported to a backoff; the lane enforces the hour from its thread-owned instant, #83: within the hour the cache — or the held error with nothing cached — answers with no request, and signed out the memory-only copy does) | not an `Http::call`: the raw `send_notices` | never admitted or reported, by design |

Nothing in the lane builds a request or sends raw. The source check `sync::bind_tests::every_account_request_passes_an_admitting_door` pins this table's shape: no `Request::new`, no raw `send`, no `for_vault`, every `hosted::` function the lane calls passes `Http::call` or `Http::call_at`, and `Notices::` is only named to build the fetcher and fetch through it. Ownership beside it (M1): `sync::bind_tests::the_lane_never_unbinds_retires_or_removes` (the lane never names `store::unbind`, `retire_vault`, `remove_dir`, or `remove_file`), and `sync::bind_tests::the_lane_takes_no_app_history_or_project_lock` (S13).

The four no-URL openers (`sync_challenge_open`, `sync_portal_open`, `sync_checkout_open`, `sync_notice_open`, D1.7) are covered: the challenge checks its held reply and the notice its cached file's link, while the portal and the checkout fetch fresh per call (`sync/open.rs`, host-pinned except the portal); the checkout appends `#account=..&codeUntil=..` and re-checks the result (`check_final`), so it never opens as given. `account_tests::the_openers_take_no_url` plus the S7 `sync-args.json` check pin that no opener takes a URL.

Owed, named as D5.5 asks:

- **The staging header hook** (D3.3): `Http::for_staging_test` and `set_extra_header` are `#[cfg(test)]`; commit 5 widens the cfg for the staging build and adds the gate's shipped-build check.

Live `Action::NoticesRev` fans out through `SyncSnapshot.notices_rev` so the frontend refreshes notices via the account lane's `sync_notices` without the worker ever calling `send_notices`. Live `Action::Off` (WebSocket Close 1003) sets `SyncSnapshot.live_off` (and `SyncReportContext.live_off`), surfacing the redacted `live:off_1003` token in user-initiated problem reports (`ARCHITECTURE.md` §14 #34 forbids background telemetry).

## 2. The shared log lines (T3, D5.3)

Rule: Sync's own lines log fixed words, counts, and kinds; a path shows only as its shape (`core::shown::path`: Kalem's own top folders and file names, `…` for every other segment, the extension, and an 8-hex tag, keyed by a random value drawn once a process, so two lines about one file match within one log but nobody can confirm a guessed name from it), an error only as its kind (`core::shown::error` / `io`: never a core error's text, which holds an absolute path). The core lines a sync scan or batch reaches mask in a book that syncs through Kalem (`Disk::shown`, `shown_id`, `shown_err`, on `kalem_sync`), and read as before in any other book. Every bound open sets `kalem_sync` (2b-4's `bind::open` always opens through the synced open), and so does the worker when a driver opens.

| Line (file) | Can print | Outcome | Evidence |
|---|---|---|---|
| `sync http: {METHOD} {route} failed ({class})` (`http.rs` `log_fail`) | an id in the path, a URL in reqwest's text | OK by construction: `route_of` maps every id-bearing route to its name and anything else to `other`; the detail is `without_url()` text (its one site, `map_send_error`), an io kind, or a fixed word | `a_failure_line_names_the_route_never_its_ids` (plants vault, key, cursor, upload, device, and challenge ids), `failure_lines_carry_no_url` |
| `sync timing +{ms}ms: {event}` (`sync/mod.rs`, callers in `http.rs`, `live.rs`, `connectivity.rs`, `worker/books.rs`, and `worker/doors.rs`) | fixed routes, event and lane labels, status codes, counts, and durations | The canary requires captured HTTP timing lines and scans every timing line the run emits. A planted timing marker fails the scan. | worker canary and its negative control, §3 |
| `sync hosted: {flow} …` (`hosted.rs` `log_failure`) | — | OK by construction: flow name, `StopKind`, status, fixed words | `no_token_key_id_or_login_reaches_the_log` (E3) |
| `sync live: …` (`live.rs`) | — | OK by construction: close cause word, connect fail word, close code | reviewed |
| `sync local: drained {n} hook events` / hook death (`local.rs`) | — | OK: a count, fixed words | the worker canary (its edits drain events on marker paths) |
| `OpenError`'s `Display` (`sync/mod.rs`) | a path inside a core error | **Masked**: `Display` names the failure only, as `Debug` already did; no log site prints either | `an_open_error_shows_no_path` |
| the worker's, the binding's, and the store's lines (`worker.rs`, `bind.rs`, `store.rs`) | — | OK by construction: fixed words; formatted ones carry an io kind, an `ErrorKind`, or the engine's fixed `Refused` text | reviewed, the worker canary |
| `sync apply: …`, `sync read: …` (`core/project/syncapply/apply.rs`, 20 lines: link refusals, cannot write/create/rename/remove/keep/stat, landed-after-error, kept-as) | paths, core errors' paths | **Masked** always (Sync's own code): `shown::path`, `shown::err` | `a_write_through_a_link_is_refused` (counts the lines by the shape, asserts no folder name) |
| `sync conflict copy of {original} kept as {to}` (`conflicts.rs` `put_copy`, sync's only caller) | two paths | **Masked** always | the probe prints the masked line |
| `sync conflict copy {rel} moved to {to}`, `conflict copy {rel} not moved: {e}` (`conflicts.rs` sweep) | paths, an error | **Masked** in a synced book | — |
| `adopted {path} as {id}` ×2, `{path} not adopted yet: {e}`, `skipped {path} for now: {e}`, `{path}: {e}; keeping the last good version`, `{file}: {err}; keeping …` / `using the folder name …`, `{path}: not a Codex entry, ignored`, the two Codex-folder lines, `removed orphan {path}`, `orphan {path} not removed: {e}` (`reconcile.rs`) | paths, ids, errors, parse messages | **Masked** in a synced book (the id hidden as `…`, a parse message as `does not parse`) | `a_synced_book_s_adoption_line_shows_no_name_or_id` (and the plain control) |
| `rescan failed …: {e}`, `{path}: frontmatter re-serialised`, `{file} re-serialised`, `wrote the missing {path}` (`project/mod.rs`, the reload a batch runs) | paths, an error | **Masked** in a synced book | `a_synced_book_s_reload_lines_show_no_name` (the rescan line) |
| `kalem.yaml not reloaded: {e}`, `assets not listed: {e}`, `research not listed: {e}`, `collections.yaml: {e}` (`project/mod.rs`, the reload a batch runs, `EventSource::SyncApply`); `collections.yaml unreadable: {m}` (`collections.rs`, the parse message quotes the file); `{dir} not listed: {e}` (`research.rs`, a subfolder); `revisions not listed: {e}` (`revision.rs`) | absolute paths in core errors, parse messages, folder names | **Masked** in a synced book (a parse message as `does not parse`) | `a_synced_book_s_reload_lines_show_no_name` drives `kalem.yaml not reloaded`, `collections.yaml unreadable`, the research subfolder's `not listed`, and `revisions not listed`; `assets not listed`, the top-level `research not listed`, and the outer `collections.yaml: {e}` are reviewed only (no test makes those listings fail) |
| `collections.yaml: `{id}` has unknown kind {value}, skipped` (`collections.rs`) | a collection id, a raw value | **Masked** in a synced book: `an entry of an unknown kind was skipped` | `a_synced_book_s_collections_stats_and_history_lines_show_no_name` |
| `stats rows not written to {path} (kept for later): {e}` (`project/mod.rs`, the `before_sync` checkpoint's flush and the close's) | a path, a core error's absolute path | **Masked** in a synced book | `a_synced_book_s_collections_stats_and_history_lines_show_no_name` |
| the Codex reading warnings (`codex.rs` `read_codex`: `{path}: kind … ignored`, `unknown tint ignored`, `family item skipped: {item}`, `alias skipped: {item}`) | the entry's file (a character's name), raw values, node ids | **Masked** in a synced book: one line with the count | `a_synced_book_s_reload_lines_show_no_name` |
| `{p} is over 20 MB: not kept in history` (`git.rs`, the `before_sync` checkpoint every batch runs) | a path | **Masked** in a synced book (the store learns it at each commit) | `a_synced_book_s_big_file_line_shows_no_name` |
| `history store: {msg}`, `history store not packed: {msg}`, `history move mark not cleared: {msg}`, `history stays in the project folder for now: {msg}`, `history status unknown: {e}`, `history not available: {e}` (`history.rs`, `git.rs`; the last three at every open) | git's text, which can name a file | **Moved** out of the log in every book: the line carries git's class and code only (`git::kind_of`) | `history not available` in `a_synced_book_s_collections_stats_and_history_lines_show_no_name`; the rest reviewed |
| `sync scan: cannot list {dir}` (`syncapply/scan.rs`, Sync's own) | a folder's names | **Masked** always | `a_failed_listing_clears_complete` |
| `{rel} isn't in History: kept as {to}` (`trash.rs`, `research.rs`), `trash delete stopped at {path}: {e}` (`trash.rs`) | paths, an error | **Masked** in a synced book (reached by the writer's trash/research delete, not by the engine) | `a_synced_book_s_trash_and_research_keep_lines_show_no_name` (`kept as` lines); `trash delete stopped` reviewed |
| the other core lines with a path (the watcher, saves, imports, stats: `project/mod.rs` `conflict on {path}: …`, `unsaved text of {id} …`, `{n} stats rows …`, and the like) | paths | **Not reached by the engine**: a command or the watcher writes them, as before Sync. Left as they are; `report.rs` masking for every line is E7's (S §5) | — |

## 3. D5.3 privacy canary

The [worker canary](../src-tauri/src/sync/hosted_fake/two_profile.rs) marks bodies, scene and binder names, the book title and its folder, a Codex alias, a research note, and the hostname and its device slug. It drives the real workers over the pinned hosted fake, with a loopback WebSocket peer. The [account canary](../src-tauri/src/sync/hosted_fake/account_lane.rs) drives signup, signin, password change, recovery rotation and begin, and device relabelling through the real lane. Both use the same Rust spellings for UTF-8, UTF-16 LE/BE, NFD, lowercase, percent encoding, both hex cases, and base64 at three offsets in both alphabets. The [IPC canary](../src/lib/ipc/index.test.ts) consumes the Rust spelling fixture.

| D5.3 surface or action | Evidence |
|---|---|
| HTTP URLs, header names and values, request bodies | Worker and account door taps. The loopback canaries inspect the built headers, including the synthetic bearer. The workers' object PUTs open under their vault keys and both `k/project` titles open under the account key. The fake admits typed JSON on control routes. The account test checks the allowed `login` fields and scans all remaining JSON fields. |
| WebSocket upgrade and frames | The worker gets a ticket from the fake. The loopback peer records the upgrade target and headers, sends `hello` and `changed`, and records client frames through disconnect. The worker scans frame payloads in both directions. |
| App logs including `sync timing` | Both runs scan the core log capture. The worker requires timing activity and scans it along with the other lines. |
| Panic output | A chained Rust test hook captures formatted panic messages, including those from worker threads, and preserves the harness hook. The canaries scan the captured messages. |
| Keychain item names | Both runs inspect the names recorded by their memory keychain. |
| Edit, rename, delete and clash | The worker exercises both devices, asserts convergence, and opens the conflict in Compare with both marked edits and a marked local sidecar. |
| History checkpoint and snapshot | The worker checks a `before_sync` checkpoint and creates a marked History snapshot. History stays in the local repository. |
| Sync questions and different book | Worker replies are accepted for join, a divergent first sync, bulk delete with titles, and reupload of a named missing object. Replacing a bound folder pauses it as a different book, then enabling gives the replacement a new binding. Mock IPC covers the corresponding question snapshots and answers. |
| Device hostname | The worker derives the device slug, closes the project to flush its stats CSV, and reopens it. B receives the CSV. The test finds the marked slug inside the sealed upload and scans the wire for the hostname and slug. |
| Account replies and local Sync store | The account canary scans the replies and store for account markers. The kit reply and opened device labels go to the page by design. Local app data can hold this device's paths, titles, and operational state. |
| Checkout and challenge URLs | The real account lane opens both through a recorder with a marked login, device label and book title present. |
| Dev/mock IPC log and console | Vitest drives command replies, status and conflict events, and answer submissions. It scans both diagnostic sinks and checks that the caller still receives the full UI payload. |
| Status pill, toasts, and Report | [The pill spec](../e2e/app/sync-pill.spec.ts) checks that the pill omits file names. The writer's toasts and rows may name local work. Those names stay out of traffic, logs, the dev/mock IPC log, and generated Report details (user, 2026-11-22). The account canary scans the Rust Report context, the worker checks the payload builder, and the [Report spec](../e2e/app/sync-report.spec.ts) checks the draft and send payload. |

Commit `501629f` finished D5.3. All 38 planted controls failed at the intended marker assertion (21 native and 17 IPC). [Run report](decisions/e4-7-close.md#canary-and-exit-door).

The dev/mock IPC log and its `console.debug` copy deliberately keep full payloads on non-Sync commands for debugging. Generic project, History, and conflict views use that rule. Sync commands and Sync-origin conflict events mask private fields in both diagnostic sinks. Shipped builds compile out the IPC diagnostics. The app still delivers the original payload to the caller. [IPC wrappers](../src/lib/ipc/index.ts) · [IPC canary](../src/lib/ipc/index.test.ts).

## 4. App-side secret buffer zeroization (2c-2 review #8, landed in #38)

Completed in `#38`: app-side device tokens (`HostedRemote`, `Live`, `AccountCtx`, `Doors::token`, `Credentials`, `PrevItems`, `staging`), `SecretStore::get` / Android `keystore_get` reads, `keys::encode_account_key` / `keys::decode_account_key` (and its intermediate base64url decode buffer), `AccountKey::from_bytes` (tightened to accept `Zeroizing<[u8; 32]>` only), the HTTP `Authorization` header builder (`http/wire.rs`, plus zero-copy `Http::tap_body`), the WebSocket upgrade request credentials (`live/socket.rs`, with `set_sensitive(true)` on both `Authorization` and `Sec-WebSocket-Protocol`), engine token/ticket JSON parsers (`hosted/auth.rs`, `hosted/account.rs`), and the account lane's inbound `Req` secret fields (`password`, `current_password`, `new_password`, `recovery_key`, `code`, plus `sync_strength`) are all wrapped in `kalem_sync_engine::crypto::secret::Zeroizing` so they wipe on drop and redact on `Debug`.

This narrows the in-memory secret window on the Rust side; Tauri's serde IPC buffers still hold transient copies of page-sent inputs. The canary (`no_secret_reaches_the_log_in_an_account_flow`) continues to enforce that no secret reaches logs, non-kit replies, snapshots, stores, or unintended request bodies.
