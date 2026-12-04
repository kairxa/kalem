# Kalem Sync E3: the hosted client

Status: design, revised 2026-11-11 after Fable's re-check (READY:
fixes 1–6 and thirteen of the fourteen smaller ones applied; fix 18's
optional reshape left to the builder) and kalem-sync's answers of the
same day (§9: serve.ts built, the contract answers agreed for v0.9).
E2 (the sans-IO engine, the stepped driver, `DirRemote`, tier 2) is
done on `main` (S §5). E3 is the app's client for kalem-sync, the
hosted service: the hosted codec, the exit door, the live channel,
accounts and auth, quota, parts, and the governor's E3 rules. No code
was written for this design. No UI: every screen is E4's.

**Sources:**
- S = `sync.md`.
- E2 = `sync-e2.md` (§§1–3 the seams, R12 the E3/E5/E6 list,
  §9 the commits).
- K = `sync-e2-known-issues.md`.
- C = `../kalem-sync/docs/CONTRACT.md`, draft v0.10 (2026-11-12).
- D = `../kalem-sync/docs/DECISIONS.md`.
- P = `../kalem-sync/docs/PLAN.md`.
- F = the Fable review (findings 1–27; kept outside the repo with the E3 review notes).
- R = the Fable re-check (fixes 1–20; kept the same way).
- gate = `../scripts/check-m1.sh`.

Where they differ, D wins over P, and C wins over S (S §6). Kalem code
citations name line numbers as of cedd05d. This design
reconciles two rows that drifted: S §5's E3 row is shorter than P
§11.2's, and S §2's hosted fetch is older than C §5; §8 names the
winner in each case.

**Summary**
1. **What this is.** The hosted client has four new pieces and no new
   crate. The engine gains a `hosted/` codec (requests and responses as
   data, envelope sealing it already has, strict parsing, the
   governor's E3 rules), and the driver gains `http.rs` (the exit door
   and the one gate), `hosted.rs` (the `RemoteExec`), `live.rs` (the
   socket), and `keys.rs` (the secrets). Everything runs blocking on
   the caller's thread with no new runtime. E3 adds a split driver
   entry, so remote IO runs outside the project lock, and one governor
   per account, shared by every driver and the exit door. The sans-IO
   gate needs no change, and `drive()` stays for the sim and tier 2.
2. **The wire rules.** Every `RemoteOp` maps to one C §4 endpoint, with
   the contract's conditions, ETags, cursors, and error order. Uploads,
   ranges, quota stops, budget scopes, sticky stops, the edge rule, and
   the 410 pacing arrive as new variants of the same enums, as R12
   promised, except the spool, which is cut (§8 names it).
3. **Auth without UI.** Challenge, params with the floor and pinning,
   sign-up, sign-in, recovery, password change, devices, the recovery
   kit, and the token store all land as data and seams. E4 adds the
   screens, the thread, and the state files.
4. **The proof** is `remote_contract` and `remote_contract_faults` run
   against the hosted remote over kalem-sync's local fake served on
   loopback, plus Rust-native hosted tests for auth, uploads, quota,
   and the stops, a coverage floor that maps every C §3.3 and §4.3 row
   and every C §6 code to a named test (appendix B), negative controls,
   a traffic canary, a hosted twin of the two-driver smoke, and an
   opt-in staging test whose live part is a hard close for E3. Tier 2
   stays on `DirRemote`: the seam is identical, so HTTP under it would
   add runtime, not coverage.
5. **Thirteen commits on `main`** (0, 1, 2, 3a, 3s, 3b, 3c, 3d, G, 4,
   5, 6, 7), each through the gate. The E2 rider batch (T10, T8's
   rest, T7) lands before the first engine-behaviour commit with a
   fresh grid baseline. The gate commit (G) reruns every step once.
   Only the socket commit touches a build path (the `tungstenite`
   machete line), so only it pays the Windows build and the no-AI
   gate.
6. **Decided items and one open** are in §9: the user decided U-E3-3
   and U-new-1–U-new-3; kalem-sync built K-E3-1 and agreed K-E3-3,
   K-E3-4, and K-new-1–K-new-5 (text lands in v0.9); U-E3-2, T-E3-1,
   and T-E3-3 are decided in this design, T-E3-2 is moot (the spool
   is cut), U-E3-1 moves to E4's list, and K-E3-2 is answered. Only
   T-E3-4 (the builder's Android check) stays OPEN, and it blocks
   nothing; U-new-3 (the order) gates the first engine-behaviour
   commit.

## 0. Gate facts and decision index

**Gate facts** (re-checked on this checkout for this design):
- **Build paths.** `BUILD_PATHS` (gate:121) holds both `Cargo.toml`
  files, `src-tauri/src/lib.rs`, and the build scripts. E2's commit 7
  already added `mod sync` to `lib.rs`, so new files under
  `src-tauri/src/sync/` touch no build path. The engine's `Cargo.toml`
  needs no E3 change (§2, D2.1), so the only E3 build-path edit is one
  machete line in `src-tauri/Cargo.toml` (D2.4).
- **`cargo test (sync)`** shares `cargo test`'s inputs (gate:233-239):
  `src-tauri`, `crates/kalem-sync-engine`, and the generated types. New
  engine and driver files rerun it; nothing else does. After the gate
  commit (G), its reuse key also holds the sibling's content hash:
  `(cd "$sibling" && tree_hash fake contract package.json bun.lock)`,
  or `none` when absent, appended as the burn-in appends its base, so
  a contract bump re-runs it (F11). The sibling is `KALEM_SYNC_DIR`,
  else `<repo>/../kalem-sync`. The step reads the hash again after it
  runs and fails ("sibling changed") when it differs.
  `KALEM_SYNC_STAGING_SECRET_FILE`, `KALEM_SYNC_SEEN_FILE`, and
  `KALEM_SYNC_REQUIRE_FAKE` join `env_id`'s exclusion list, so a set
  path never reruns a step.
- **The sans-IO bans stay.** The graph check bans `reqwest`, `hyper`,
  `tungstenite`, `ureq`, `tokio`, `mio`, `async-std`, `surf`, `isahc`,
  and `curl` from the engine's graph on host and Windows, and the
  source grep bans `std::net`, `tokio`, `reqwest`, the IO, time, and
  print APIs, and crate names in comments (gate:562, gate:1789-1817).
  The codec names none of them, not even in comments.
- **No-sync and no-AI stay.** `tungstenite` must stay out of the default
  and `ai` graphs on host and Windows, and no shipped build or Tauri
  config may enable `sync` (gate:1821-1872). E3 adds no shipped edge.
- **No openssl stays.** No `openssl-sys`, `openssl-src`, `aws-lc-sys`,
  or `native-tls` in shipped graphs, already checked for `sync` and
  `sync,ai` on both targets (gate:1741-1762). E3's TLS is rustls
  with `ring`, as web clips already ship.
- **Windows clippy gains `sync` in the gate commit.** Today it runs no
  `sync` (gate:1708-1709, "the shipped builds never enable it"), so
  E3's keyring, socket, and file code would compile for Windows only
  in the one build-path commit. After commit G it runs `sync` and
  `sync,ai` too (F17).
- **Timing tests run src-tauri's ignored tests without `sync`**
  (gate:1945-1959). An `#[ignore]`d test under `cfg(feature =
  "sync")` never runs in the gate, so the staging test is safe there
  by construction (§6, D6.4).
- **Loopback is the tests' network.** Web-clip tests serve 127.0.0.1
  (`net.rs:1-3`). E3's fake-backed tests do the same; no gate step
  needs the outside network.
- **The fake is required in the gate.** The gate sets
  `KALEM_SYNC_REQUIRE_FAKE=1` for `cargo test (sync)` (commit G); with
  it, a missing fake fails, and the step enforces the floor over the
  harness's seen file (D6.1). Without it (a public
  contributor), the tests skip with a loud line (F10).

**Decisions** (each with its reason; OPEN items name who decides):
D1.1–D1.9 place every part (§1), D2.1–D2.5 pin the crates (§2),
D3.1–D3.9 settle auth (§3), D4.1–D4.14 map the dialect (§4), D5.1–D5.7
the live channel (§5), D6.1–D6.5 testing (§6), and §7 the commits. §8
says what E3 leaves out, §9 holds the open questions and risks, and
appendix A specs the fake's serve wrapper while appendix B holds the
coverage floor.

## 1. Where each part lives

The engine stays sans-IO. It builds requests, parses responses, seals,
opens, paces, and stops. The driver sends bytes, holds the socket, and
keeps secrets. The thread, the state files, and every screen are E4's.

- **D1.1. The codec lives in the engine, as data.** New
  `crates/kalem-sync-engine/src/hosted/`: `mod.rs` (the `Request` and
  `Response` types, the `Kalem-Client` string, version and ETag
  quoting, the status-to-`Fault` map), `objects.rs` (list, changes,
  get, put, ranges, uploads, part slicing and hashes), `auth.rs`
  (challenge, params, sign-up, sign-in, recovery, password, devices,
  redeem, sign-out, account delete, vault delete; the KDF pin check;
  the recovery kit), and `account.rs` (`/meta`, `/account`, notices,
  and the live ticket: parsing only). Each file maps to its CONTRACT
  sections, as E2's files map to theirs. A `pub mod hosted;` line in
  `lib.rs` is the only change to an existing engine file outside the
  enum extensions, so `i18n lint` reruns once. The codec reads only
  `serde_json`, `sha2`, `blake3`, and its own base64url, all already
  engine deps, so the engine's `Cargo.toml` does not change.
- **D1.2. The driver sends, behind four files.** `src-tauri/src/sync/`
  gains `http.rs`, `hosted.rs`, `live.rs`, and `keys.rs`, beside
  `dir.rs` and `local.rs`:
  - `http.rs` is the exit door, and the only sync module that imports
    `reqwest` (S §2). It takes a codec `Request`, sends it with the
    blocking client, and returns a codec `Response`. It calls
    `install_crypto_provider()` once (`net.rs:20-25`), so the `ring`
    provider is installed whatever ran first. Its rules (F19):
    redirects off (`Policy::none()`: the contract has none, and a
    followed redirect would send a sealed body elsewhere); HTTPS only
    outside tests, with the base URL compiled in and any override
    test-only; no proxy for loopback in tests (a direct client beside
    the OS-proxy one, as `core/ai/http.rs:143-170` does); stall
    timeouts, not one total timeout (a 16 MiB part on a slow uplink
    takes minutes); a cancel flag, checked between chunked reads, so
    quit, sign-out, and a 401 stop do not wait for a request to end;
    partial reads kept, so a cut-off GET can resume (D4.6). The flag
    is E4's need, but it shapes `Http::send`, so it is decided now.
  - `http.rs` is also the one gate (F4, P §9.1.11, S §6): every
    driver-level call passes `Http::call`, which admits it through the
    shared governor, sends it, and reports the outcome. `HostedRemote`
    calls the raw send instead: its ops are admitted and reported
    through the drive path, so nothing counts twice.
    Driver-level calls are a third class, `Account`, beside `Reads`
    and `Writes` (D1.6).
  - `hosted.rs` holds `HostedRemote`, the third `RemoteExec` (after
    `MemRemote` and `DirRemote`). It binds the base URL, the vault,
    the token, and the keys, holds the caller's clock (for
    `budget.until`, D1.5), and translates each `RemoteOp` through
    the codec and `http.rs`.
  - `live.rs` holds the WebSocket client (§5). It is a steppable state
    machine with no thread of its own; E4's thread steps it.
  - `keys.rs` holds secrets behind a `SecretStore` trait with a
    `keyring` impl and a memory impl, mirroring `core/ai/secrets.rs`
    (`secrets.rs:62-119`) as a second copy: `core::ai` is compiled
    only with `ai` (`core/mod.rs:4`), so it cannot be reused. The
    token, the account key, and bucket credentials go there, never in
    the state file (S §1).
- **D1.3. The driver stays blocking, with a split entry; there is no
  new runtime.** `RemoteExec::exec` is synchronous (`remote.rs:257-264`),
  and `drive()` runs one op at a time with no op id
  (`engine.rs:5792-5801`). But `drive()` runs up to 100,000 effects in
  one call, and the `Driver` owns the `Project` (`mod.rs:80-93`,
  `local.rs:124-126`), so whatever lock E4 puts around the driver
  (P §9.1.11: one engine per profile, behind a profile lock) would be
  held across every HTTP call of a round: minutes on a first sync or
  one 64 MiB PUT, in which autosave waits (F1). So E3 adds the split
  entry, because E3 is what makes the remote slow: `Driver::next(now)`
  runs local and persist effects inline and hands the remote op out
  (`Next::{Remote(op), Wait, Ask}`); the caller runs `remote.exec(&op)`
  with no project lock held, then `Driver::finish(now, result)`
  reports to the governor and finishes. In the split path the caller
  owns the remote and passes its `caps` at open; `step()` keeps the
  owned remote for tier 2. The governor's lock is never held across a
  send, in `finish` or in `Http::call`. The engine already has this
  shape (`poll`/`finish` are public, `engine.rs:1105`, `:2338`).
  `drive()` stays for the sim and tier 2. The sim's generator gains
  one op for the split path: a few effects, then a hook poll, hint,
  or `ObjectMaxChanged`, then drive on (commit 3s). `drive_bounded`
  is not the
  tool: past its bound it aborts the round (`engine.rs:5827-5830`).
  No `tokio` enters the engine (the gate bans it), and the app needs
  no runtime of its own: reqwest's blocking client already ships in
  the default graph through web clips, and `tungstenite`'s blocking
  client needs none. E4's worker thread calls `next`/`finish`, as
  S §2 decided ("blocking, in a worker thread"). E3 adds no thread.
- **D1.4. New `RemoteOp`s for uploads and ranges; nothing else new on
  the object seam.** `RemoteOp` gains `UploadCreate { key, cond, size,
  parts, hash }`, `UploadPart { upload, n, body }`, `UploadComplete {
  upload }`, `UploadAbort { upload }`, and `GetRange { key, start,
  end }`. `Reply` gains `UploadCreated { upload, part_size }`,
  `PartStored { n }`, `Range { version, total, parts, hash, body }`,
  and `Aborted` (the abort's 204 carries no version, so it answers
  neither `Stored` nor nothing: commit 3c adds the fourth variant).
  The new variants land with the engine code that sends and handles
  them, plus both test remotes, in one commit each (F14, D-7), never
  in the codec-core commit: new variants break exhaustive matches the
  same day (`drive()`'s fault map with no wildcard,
  `engine.rs:5846-5861`; `DirRemote::exec`, `dir.rs:550-558`;
  `MemRemote`). The upload ops join `Lane::Writes` beside `Put`
  (`engine.rs:5840`). `DirRemote` and `MemRemote` answer the new ops
  as their dialects do (single-part objects: `GetRange` clips,
  uploads complete at once), so E2's suites keep passing.
  `RemoteOp::Delete` is E6's (thinning owns the only caller); vault
  and account deletes are driver-level calls whose builders land in
  E3 (D1.7). `Body` stays `Inline` only: the spool is cut (D4.9).
  The engine reads `single_put_max` and `part_size` from `Caps`:
  `HostedRemote` returns the constants compiled in from
  `schema.ts:33-34` (`caps()` cannot do IO), and a different `/meta`
  value means "Update Kalem" (F25). `MemRemote`'s setters shrink both,
  so the upload machine runs over every crash point on small objects.
- **D1.5. New `Fault`s beside the codec that produces them, as E2 §4
  promised.** `Fault` gains `Budget { scope, until }`, `Edge`,
  `Stop(StopKind)`, `HashMismatch`, `Quota(QuotaKind)`, and
  `UploadExpired`. `StopKind` is `Unauthorized | ClientTooOld |
  ReadOnly | Held` (E2 §4 named the first three; `Held` joins because
  the writer must see the difference between "pay" and "write to
  support", while both stop writes the same way). `Budget`'s file
  scope carries no key: `Fault` derives `Debug` in production
  (`remote.rs:203`) while `Key` does not (`model.rs:69-71`), and the
  engine knows which key it just sent (F20). `until` is device-local,
  converted from server time with the response's `Date` (C §6);
  `RemoteExec::exec` takes no time (`remote.rs:263`), so
  `HostedRemote` holds the caller's clock and `http.rs` parses `Date`
  (the engine may not name a time API; the app has `chrono`). With no
  usable `Date`, it falls back to `Retry-After`, which every 429
  carries (C §6). `drive()`'s `Fault`-to-`Outcome` map
  (`engine.rs:5846-5862`) gains one arm per variant (§4, D4.13).
- **D1.6. One governor per account, shared by every driver and the exit
  door.** `Driver::open_with_fs` builds its own `Governor::new()`
  (`mod.rs:157`), but with two synced books each would get its own 8
  requests a second, its own 20,000 a day, and its own stop state,
  while one profile holds one device token (S §6) and D (Clients,
  2026-10-31) makes several engines per account the normal case (F3).
  So `Driver::open` takes the account's governor (a shared handle;
  `step` borrows it), and E4 owns one per (profile, account). The
  governor holds the stop state, the pace buckets, the budget
  scopes except `File` (D4.13), the edge schedule, and the quota pause
  (§4, D4.12–D4.14), plus an
  account-level admit and report (a call class beside the two lanes)
  for driver-level calls: `/account`, `/meta`, `GET /vaults`, the
  ticket, devices, vault create, and auth calls all pass it through
  `Http::call` (F4). Driver-level calls are a third class, `Account`,
  beside `Reads` and `Writes`. It has its own backoff: a JSON error on
  an account call pauses only it, and an edge answer or a network error
  pauses all three. Each call takes one token from the total pace bucket
  and counts toward the day counter. Budget scopes, quota holds, and the
  reads and writes backoffs bind only `RemoteOp`s. The day-budget pause
  holds `RemoteOp`s and the polls; calls the writer starts still go. Stops
  bind account calls by this table:

  | Stop | Refused | Still sent |
  |---|---|---|
  | 426 `ClientTooOld` | everything | `GET /meta`, once an hour |
  | 401 `Unauthorized` | every call that carries the token | calls with no token (`/meta`, challenge, params, sign-in, sign-up, recover begin and finish) and the kept token once per launch. A sign-in or `recover/finish` that returns a token clears the stop |
  | 402 `ReadOnly`, 403 `Held` | object PUTs, uploads, `PUT /vaults/{v}` (C §3.5's list) | everything else: reads, redeem, billing, the portal, devices, password, sign-out, account and vault delete, the ticket, the hourly `GET /account` |

  The notices fetch uses the raw send with its own limiter (C §3.7's
  schedule). Its outcome is never reported to a backoff, since "a failed
  fetch never blocks sync" and a static 404 has no JSON body; it is not
  sent under a 426 stop. The day counter
  is persisted as a reserved bound `{utc_day, reserved}` in the
  device file, which E4's store writes (F24, D-5): the governor sends
  only below `reserved`, and the store raises it in blocks of 200
  before the block is used, so a restart counts from `reserved`.
  Memory-only would reset the 20,000 on every launch, which is exactly
  the "bad client release" D's billing gate names. The stops
  stay memory-only: a restart retries once and
  re-stops on the same answer, which is exactly C §6's "try it once
  at each launch" for 401, with no E4 store change. The sealed size,
  the day counter, and the hosted device ID read as absent from an
  older file. Refused requests
  cost only the request (D, billing safety). The governor takes its
  policy at construction (hosted, or E2's); the grid keeps E2's, and
  the pace gets its own tests (F16, D-8).
- **D1.7. Account, meta, notices, vault-list, ticket, `k/project`, and
  vault-discovery calls are driver-level, never `RemoteOp`s.** The
  engine learns their results through two new `Event`s,
  `Account(AccountView)` and `Meta(MetaView)`, and reports what it
  knows through `Status` (`engine.rs:185-201` gains `stopped` and the
  notice code). `RemoteOp` stays object-only, so E5's S3 and WebDAV
  codecs reuse it unchanged, and `k/project` at bind time stays the
  driver's job, as E2 §2 set it. The fetch schedule (F5): the Account
  arrives with sign-in, `hello`, and `account` messages; `GET
  /account` goes only hourly during a 402 or held stop, once after
  a 507, and once at start (K-new-4, agreed for v0.9: kalem-sync,
  2026-11-11); `GET /meta` goes only hourly during a 426 stop, and
  once at start. The client never sends a request in reply
  to an `account` message (C §5, §6), and an idle client's only
  requests are §5's polls (C §6), so there is no hourly fetch outside
  a stop. `Key` is `f/<26>` or `b/<26>` only (`model.rs:66-71`), so
  `RemoteOp::Get` and `Put` cannot carry `k/project`: the driver gets
  its own codec calls to seal and write it (PK, project id, title
  under the account key), read it on a second device to get PK, run
  the binding check that fills `Binding.remote_project_id`, and find
  which vault holds a book (`GET /vaults`, then `k/project` of each);
  they land in the `hosted.rs` commit, and E4 owns the open/join UX
  that invokes them (F9). The builders for sign-out, account delete,
  and vault delete land here too (F25). Notices follow C §3.7's
  who-fetches rule: never on own storage, never with no hosted
  account (F25).
- **D1.8. E4 owns the thread, the store, the schedule, and the lock.**
  `store.rs`, the engine thread, the hooks wiring, the commands, and
  every screen stay E4's, as E2 §1 listed, plus what the split driver
  adds: the profile lock around `next`/`finish` pairs, the shared
  governor's owner, the cancel flag's wiring, and the state fields E3
  defines (the day counter, the pins file, the hosted device ID) (F,
  scope). E3's driver pieces are steppable and callable with no
  globals: `HostedRemote::exec`, `Live::step`, `Http::send`, and the
  `keys.rs` store. The 401 rule ("stop syncing and ask the writer to
  sign in", C §6) keeps local files working: the driver stops stepping
  the remote, and the project, the hooks, and the commands never
  notice.
- **D1.9. One remote op per clock reading on a hosted remote.**
  `drive()` takes one `now` for every `poll`, `gov.report`, and
  `finish` (`engine.rs:5825`, `:5862-5863`), so a round that has run
  60 s and then gets `429` with `Retry-After: 30` sets `until = start
  + 30 s`, which is already past, and the next step resends at once
  (F2). With the split entry, `finish` re-reads the clock for every
  report and finish: one remote op per clock reading. State it as a
  rule, and test it: a `Retry-After` received late in a round still
  holds the next op.

## 2. Crates

- **D2.1. No new crate, no new pin.** E3 builds on what E0 pinned:
  `reqwest =0.13.5` (`rustls-no-provider`, `blocking`,
  `system-proxy`; `src-tauri/Cargo.toml:104`), `rustls =0.23.46`
  (`ring`, `std`, `tls12`, `logging`; `:105`), `tungstenite =0.30.0`
  (`handshake`, `rustls-tls-webpki-roots`; `:145`), and `keyring
  =4.2.0` (`:124`). The workspace lock holds exactly one `rustls`
  (0.23.46), one `reqwest`, one `tungstenite`, one `tokio` (1.54.0,
  through reqwest's blocking client), and one `keyring`, so the graph
  gains edges, not crates.
- **D2.2. TLS is rustls with `ring`, but the two channels trust
  different roots.** Reqwest 0.13.5 verifies against the OS store
  (`rustls-platform-verifier`, `Cargo.lock:5014-5036`), while
  tungstenite uses bundled `webpki-roots` (`Cargo.lock:6992-7005`)
  (F18). Both run over the installed `ring` provider
  (`install_crypto_provider()`, `net.rs:20-25`). Behind a
  TLS-inspecting proxy, HTTP works and the socket never does, and
  tungstenite has no proxy support at all (verified: no proxy in its
  0.30 sources) while reqwest follows the OS proxy. Both cases end in
  the one-a-minute poll, which is safe, and `Status` never calls the
  fallback an error. The `no openssl` step is unaffected, and already
  covers `sync` and `sync,ai` on both targets (gate:1741-1762).
- **D2.3. Windows impact: none new, and proven by clippy.** Reqwest
  with rustls and `ring` already ships on Windows through web clips,
  and the tungstenite TLS client is pure Rust over the same provider.
  After the gate commit (G), every commit's Windows clippy compiles
  the sync driver (F17); the one build-path commit (§7, commit 6)
  additionally runs the Windows build.
- **D2.4. The only manifest edit is one machete line.** `tungstenite`
  leaves `ignored` in `src-tauri/Cargo.toml:18-21` in the commit that
  first uses it, as that comment orders. That edit touches a build
  path (gate:121), so that commit pays the Windows build and the
  full no-AI gate (~15 min), once. The engine's machete `ignored =
  ["hmac"]` stays: SigV4 is E5's. Nothing else in either manifest
  changes, and no Tauri config or build script does, so the no-sync
  greps stay green by construction.
- **D2.5. Android: the seam carries what the crates cannot promise
  yet.** The HTTP, socket, and crypto stack is pure Rust and rustls,
  so no NDK-only dependency enters. `keys.rs` hides `keyring` behind
  the `SecretStore` trait (D1.2), so mobile P8 plugs in Android's
  store without touching callers, as S §5's E4 row plans. Whether the
  Android build compiles `tungstenite`, and the platform verifier's
  own init there, is T-E3-4 (the builder checks with the mobile
  toolchain at P8; no network here can prove it) (F18).

## 3. Accounts and auth

Auth is data and seams in E3. Every screen, the browser open, and the
keychain wiring are E4's. The engine computes every value the crypto
already defines (E1); the driver sends; `keys.rs` keeps.

- **D3.1. Challenge: the app opens `url` as given and never builds
  it.** The codec builds `POST /challenge` (no body) and parses `201
  {id, url}` (C §3.3, v0.8: `url` is on the host the request went
  to). A `Challenge { id, url }` struct crosses into the driver. E4
  opens `url` in the system browser and polls `GET /challenge/{id}`
  until `{passed: true}`; on Android it polls on resume (P §11.4). A
  `409 login_taken` keeps the challenge for the retry (C §3.4); an
  expired, unknown, unsolved, or used one answers `403 challenge`,
  and the driver starts over. The app checks what it opens: `url` is
  `https` and on the host the request went to (C §3.3 says it is), a
  notice `link` starts `https://kalem.ink/` (C §3.7), and the portal
  `url` is `https` (our own check; C §3.3 names the shape only)
  (F25). E3 builds the requests, the responses, and a poll helper; E4
  owns the open and the wait UI.
- **D3.2. Params with the floor, the ceiling, and pinning.** The codec
  builds `POST /auth/params {login}` and parses `{salt, kdf}` (C
  §3.3). The login goes as typed, except 16 ASCII digits (stripped of
  spaces and hyphens), which go as an account number (C §3.1). The
  engine refuses a `kdf` below the floor (`m < 65536 KiB`, `t < 3`, `p
  != 4`, a salt that is not 16 bytes), above the ceiling (`m >
  262144`, `t > 10`, not `argon2id` v19: never attempted, never
  pinned), and any decrease from the pinned settings for that login
  (C §3.2, S §1). The pin is `{m, t, p}` per login in one pins file
  per profile, keyed by a hash of `fold(login)`, never the login in
  the clear (for a number login, that is half the credentials); the
  device file sits under `<account>/`, but the pin is needed before
  the account ID is known (F20). E3 defines the format and the pure
  check, E4's store reads and writes the file. The pin is written
  only after the server accepts the `authKey` (sign-in, sign-up,
  recovery's finish, password change), never on a `params` answer,
  which is fake for unknown logins (C §3.4). `params` answers `200`
  for unknown logins too (C §3.4, no probing), so a fake-looking salt
  is normal, not an error.
- **D3.3. Sign-up and sign-in are driver flows over codec bodies.**
  The codec builds `POST /auth/sign-up` (challenge, login kind and
  value, salt, kdf, `authKey`, `recoveryAuth`, both wraps, and
  `{platform}` only) and parses `{accountId, deviceId, token,
  account}`; and `POST /auth/sign-in` (login, `authKey`, `{platform}`,
  optional `replaceDevice`) with `{..., wrap: {pw}, account}` (C
  §3.3). Sign-up starts the 14-day trial (C §3.4). At the device
  limit, sign-in answers `409 device_limit {devices}` (C §3.4); the
  driver surfaces the list, and E4 asks which device to replace. A
  `replaceDevice` naming no device is ignored, so the driver retries
  only with a fresh list. `platform` is one of the six contract
  words (C §3.3); the login text never comes back.
- **D3.4. Recovery and password change swap in one statement each.**
  The codec covers `recover/begin` (`{login, recoveryAuth}` →
  `{accountId, ticket, wrap: {rec}}`), `recover/finish` (ticket, new
  salt, kdf, `authKey`, `wrap.pw`, and optionally a new recovery
  pair), and `POST /auth/password` (current `authKey`, new salt, kdf,
  `newAuthKey`, `wrap.pw`, `signOutOthers`) (C §3.3). Tickets are
  single-use, 10-minute, and voided by a password change; `finish`
  revokes every other device (C §3.4). The account key never changes
  here (C §3.4). E3 builds the bodies and the parsers; E4 builds the
  "I lost my password" screens and the sign-out-others confirm.
- **D3.5. The recovery kit is data in E3, paper in E4.** The codec
  produces `RecoveryKit { login_display, recovery_key }`, where the
  key is R as 7 groups of 4 upper-case Crockford characters with its
  10-bit check (C §8.1; the parse rules are E1's). E4 renders, saves,
  and prints it, and offers a new one after recovery (S §1). The kit
  is the only way back after a lost password (D, Accounts).
- **D3.6. Tokens, the account key, and wraps live in `keys.rs`.**
  Sign-in and recovery store the device token and the unwrapped
  account key, keyed by profile and account ID: as drafted ("under
  the login"), profile B's sign-in would overwrite profile A's token,
  and the server's one-socket rule would ping-pong 4002 (F20; S §6:
  two profiles need two device tokens). The service name follows
  `service_for`'s profile shape (`secrets.rs:15-27`). Sign-out and
  device delete remove the token. Wraps cross the codec as envelopes
  and are opened only in the engine. The account key crosses as bytes
  into the engine's secret type, which wipes the source; the app
  holds no `zeroize` (`mod.rs:234-236`), so it never names the
  wrapper. The keychain never falls back to a file, and on Linux
  without Secret Service the app asks for the password at each start
  (S §1). Without a keychain each start would mint a new device and
  burn the trial's three by the fourth start, so the hosted device ID
  (no secret) lives in the device file and goes as `replaceDevice`
  (F20, D-6). E3 builds the store and the memory impl; E4 wires the
  prompts, and P8 the Android store (D2.5). Nothing secret is logged:
  no `Debug` outside tests on `Request`, `Response`, `Challenge`,
  `RecoveryKit`, and `AccountView`; reqwest's error text carries the
  URL, so errors log with `without_url()` and as counts; a test over
  the fake-backed suite asserts the captured log
  (`core/mod.rs:49-57`) holds no token, key, ID, or login (F20).
- **D3.7. Devices: labels sealed, the default label decided.** The
  codec builds `GET /devices`, `PATCH /devices/{id}` (a `device`
  envelope of at most 1,024 bytes), and `DELETE /devices/{id}` (C
  §3.3). Labels are sealed by the account key (S §1, C §8.3). A
  deleted device's token ends, and its socket closes with 4001 (C
  §3.3, §5). The default label for a new device is "{Platform} device"
  with a short random suffix, never the hostname (hostnames never
  identify devices, C §7, and the canary plants the hostname, C §11);
  it is sealed, editable data, and E4 reviews the wording (U-E3-2,
  decided). The removal wording ("token access ends, but the stolen
  disk keeps its files") is U-E3-1, moved to E4's list: it is an E4
  screen, and blocks nothing in E3.
- **D3.8. Redeem, billing, and the portal are builders plus
  read-only views.** The codec builds `POST /redeem {code}` and
  parses `{account}` (`code_unknown`, `code_used`, `not_applicable`;
  C §3.3), and parses `GET /billing` (`{status, until, endedAt}`
  rows) and `POST /billing/portal` (`{url}` or `no_customer`). The
  app renders dates from `/account` only (S §6), passes `codeUntil`
  to the checkout (which warns while code time remains: D, Accounts;
  C §3.6), and
  hides Subscribe while `/meta` says `checkout: false` (C §1). All
  three screens are E4's; the checkout page itself is W2's.
- **D3.9. Sticky stops are seams now, screens at E4.** 426, 401, 402, and
  held stop as C §6 says (§4, D4.14). E3 builds the stop states, the
  hourly rechecks (`GET /meta` on 426, `GET /account` on 402 and held,
  and only then: D1.7), the `Status` surface, and the "try the kept token once
  per launch" path (free from memory-only stops, D1.6). E4 adds the
  "Update Kalem", "Sign in again", and "Payment needed" screens, and
  the sign-in form the 401 stop points to.

## 4. The hosted dialect over the wire

Every row maps an engine op to its CONTRACT section. Versions are
opaque (decimal on hosted) and double as strong ETags, quoted
(`"1043"`; C §4.2). Every request sends `Kalem-Client:
kalem/<semver> (<platform>)`, and the same string as `User-Agent` (C
§1); the notices fetch is the one exception (D4.11). A missing header
is not version-checked (the challenge page runs in a browser); a
malformed one gets `400 invalid ["Kalem-Client"]`.

- **D4.1. List and changes.** `List { prefix, after }` is `GET
  /vaults/{v}/objects?prefix=&after=&limit=1000` (key order, `after`
  exclusive, `limit` 1–1,000; C §4.3–§4.4). `{items, next, cursor}`
  becomes `Reply::Listed`, with the first page's cursor kept for the
  feed (C §4.5). `Changes { since, prefix }` is `GET
  /vaults/{v}/changes?since=&prefix=&limit=` (oldest first, each key
  once at its newest state; C §4.3, §4.5). `{changes, cursor, more}`
  becomes `Reply::Changes`; `{gone: true}` becomes `Change::Gone`.
  Pages may be short, even empty while `more` is true (C §4.5); the
  engine already loops until `more == false` (E2 §3). An empty
  `since` means from the beginning.
- **D4.2. Get.** `Get { key }` is `GET /vaults/{v}/o/{key}` (C §4.3).
  The codec reads `ETag`, `Kalem-Hash`, and `Kalem-Parts`.
  `Reply::Object` carries the version, the part count, and the sealed
  bytes. The engine never sends `If-None-Match` here: a listing that
  shows a cached version makes no GET at all (E2 §3), so 304 has no
  caller on objects. `404` is `Fault::NotFound`. A `200` or `206`
  charges the read budget before sending (C §4.4); a cut-off read is
  resumed with `Range: bytes=a-` from the kept bytes (D4.6), never
  refunded, never restarted.
- **D4.3. Put with conditions, and the hash.** `Put { key, cond, body
  }` is `PUT /vaults/{v}/o/{key}` with `If-Match: "<ver>"` or
  `If-None-Match: *`, `Content-Length`, and `Kalem-Hash: <hex>` of
  the sealed SHA-256 (`Sealed::sha256`; C §4.3). `201` (created) and
  `200` (replaced) with `{object}` become `Stored { Some(version) }`.
  Both conditions at once get `400`, and no condition gets `428`
  (C §4.4); well-typed callers never see either (`Cond` has no
  unconditional variant, `remote.rs:14-24`). A body over
  `singlePutMax` (67,108,864; `schema.ts:33`) never goes as a PUT:
  the engine sends uploads instead (D4.5). A body whose SHA-256
  differs from `Kalem-Hash` gets `400 hash_mismatch` and stores
  nothing (D4.7).
- **D4.4. 412 through the clash path, never a plain retry.** `412
  {current}` becomes `Precondition { Known(...) }` (C §4.4), and the
  engine's 412 path (E2 §6, R25) runs unchanged: adopt our write when
  `current.hash` equals the sent hash (the seal's nonce is fresh, so
  the exact bytes are kept until confirmed, C §4.4); else GET the key
  and re-plan it. A crash that lost the sealed bytes resolves by one
  GET: our stamp means adopt, a later version built on ours is a
  clash (C §4.4, K2). `PUT /vaults/{v}`'s 412 carries no `current`
  (C §4.3); vault creation is driver-level (D1.7), and the driver
  regenerates the random `rpid` once, then fails loud (a second clash
  is an attack or a bug; with 128-bit IDs a clash only happens on
  purpose, C §4.4).
- **D4.5. Parts: uploads over 64 MiB, ranges down.** A sealed object
  over `singlePutMax` goes multipart (C §4.4). `UploadCreate` is
  `POST /vaults/{v}/uploads {key, ifMatch? | ifNoneMatch?: "*",
  size, parts, hash}`, where `ifMatch` is the bare version (`"1043"`,
  not the quoted ETag: C §4.3), `parts = ceil(size / partSize)`, at
  least 2, and `hash` is the multipart hash (SHA-256 of the parts'
  raw digests concatenated; C §4.2). The engine slices the sealed
  bytes at `part_size` from `Caps` (16,777,216 on hosted;
  `schema.ts:34`) and
  hashes each part, so the app sends only bytes. `UploadPart` is
  `PUT .../uploads/{u}/{n}` (`n` from 1, `Content-Length = partSize`
  except the last, `Kalem-Hash` of the part). `UploadComplete` is
  `POST .../uploads/{u}/complete`, answered as a PUT (Stored or 412).
  `UploadAbort` is `DELETE .../uploads/{u}`. The upload id lives in
  engine memory per key, like the resend; a crash loses it, and the
  re-create aborts the older same-key upload by the server's rule (C
  §4.4), so no orphan needs tracking. A repeated `complete` after a
  lost response answers `412 {current}` (C §4.4): adopt on a hash
  match, as for a lost PUT. An upload idle 24 h expires
  (`UploadExpired`, D1.5): the engine re-creates that key's upload
  from scratch, at most once per round (a second expiry waits for the
  next round). A device holds 2 open uploads; a third aborts the
  oldest (C §4.4). A part's `Lost` (no answer) re-PUTs the same `n`
  under the normal backoff: re-PUT is allowed (insert-or-replace, so
  a lost response replays safely), though each landing part is
  charged. A part's `hash_mismatch` re-reads the part from the sealed
  object and re-PUTs it once; a second mismatch aborts the upload
  (`DELETE` it: its bytes may sit in R2 until then), and then the
  object rule applies: seal again once, then park and report (D4.7).
  Past 10 part-hash failures a device a UTC day, the server answers
  `429 budget {scope: "large"}` (F22; K-new-3, agreed for v0.9:
  kalem-sync, 2026-11-11).
- **D4.6. Ranges, one part at a time.** Multipart objects take the
  range path; single-part objects take one GET. Part-stepped reads
  send `Range: bytes=a-b` with `b = a + partSize - 1` (C §4.4 allows
  it); `bytes=a-` only resumes a cut-off read (F6). An open-ended
  range answers the whole remainder and charges it before sending (C
  §4.4), so stepping with it would charge the remainder every part: a
  12-part object would cost 78 parts of budget, not 12.
  `GetRange { key, start, end }` answers `Reply::Range { version,
  total, parts, hash, body }`: the 206's ETag, the total from
  `Content-Range`, `Kalem-Parts`, `Kalem-Hash`, and that range's
  bytes (the fake sends all four on a 206). The engine keeps the
  parts in its own memory, as it keeps whole objects (D4.9), so
  `HostedRemote` holds nothing between ops and the sim can crash
  the machine at every part. Which GETs take the range path: rows
  whose listing says `parts > 1` range at once. Blobs take one
  `Get` first — the reader never guesses from the pointer's
  plaintext size, since the writer decides by the real sealed size
  and only the server knows it — and range only when the GET
  answers multipart. A blob stored by one PUT is fetched whole.
  The first range reply teaches `total` and `parts`; every later
  part must carry the first part's version, and the assembled bytes
  verify by the envelope's part count — the plain SHA-256 for one
  part, the multipart hash for more, with the count matching the
  total sliced at the part size. A different version, or a hash
  that differs from `hash`, drops the kept parts and re-plans
  the key, at most once per round. For a cut-off single GET, `http.rs`
  keeps the partial bytes with their ETag, for one key at a time,
  dropped when another key is fetched or the vault closes. The resume
  sends `bytes=a-`; a 206 with a different ETag drops the partial
  and sends a fresh GET. Only these two range forms go out; anything else
  would get `416 range` with `Content-Range: bytes */<size>` (C §4.4),
  which the codec maps to `NoResend { 416 }` (a client bug: park the
  key and file the report, C §6). Downloads and uploads both hold
  whole objects in memory (D4.9 says why, and names the follow-up).
- **D4.7. Hash mismatch: re-seal once, then park and report.** `400
  hash_mismatch` is `Fault::HashMismatch` (C §4.4, §6). For a whole
  object, the engine seals the file again once; a second consecutive
  mismatch on the key parks it as `NoResend { 400 }` (R21) and raises
  the problem report (the report itself is E7's; E3 logs counts only
  and sets the `Status` notice). Parts follow D4.5's rule instead.
  No other `400` is ever resent for that object (C §6).
- **D4.8. Blobs: content-addressed, `If-None-Match: *`, no GET on
  412.** A blob upload is a PUT of `b/<bid>` with `If-None-Match:
  *`; a 412 means the blob is already there, with no GET (C §7, E2
  §6 R25). Blob downloads run through the same `GetRange` path.
  `bid` keys the plaintext content (C §8.2), so identical files share
  one blob.
- **D4.9. No spool in E3; whole objects in memory, desktop only.**
  The engine opens whole objects from a slice (`vault.rs:375`,
  `open_blob(.., object: &[u8])`), seals from a slice (`vault.rs:152`,
  `:195`), and applies whole bodies (`local.rs:138-145`,
  `ApplyOp::Write { bytes: Body }`); `Body::bytes()` returns `&[u8]`
  (`remote.rs:45-49`), which a spooled variant cannot answer (F7). So
  a spool would change nothing about peak memory: a spooled 200 MB
  download is read back whole to open, then held whole again as
  plaintext. Bodies stay `Inline`; parts and ranges run over memory;
  the limit is stated plainly: desktop only, about 0.5 GB peak at the
  paid `objectMax` (U-new-2, decided). One later job builds streaming
  seal, streaming open, a streaming apply, and the spool together,
  owed before mobile P8, because D (Limits) promises a 200 MB file
  never sits whole in memory on phones; commit 7 names it in
  `mobile.md`. S §2's "over 8 MiB, they spool" is superseded
  (§8), and T-E3-2 is moot with it.
- **D4.10. Quota: stops, not retries, with text-first near the cap.**
  `507 quota_storage` is `Quota(Storage)`: the engine sends only
  writes that add no bytes, until an `/account` refresh or Retry.
  "Adds no bytes" is decided per key from the sealed size kept from
  `Stored` replies, adopts (from the row, else the fetched bytes),
  and listings, in a new `Entry` field (format 1
  ignores unknown fields: `state.rs:2-4`); an unknown sealed size
  falls back to plaintext — the push's size against the entry's at
  the condition's version — and unknown plaintext still counts as
  "adds bytes" (F8, as fixed). A push that uploads a new blob adds
  its sealed size, whatever the pointer's size; a held blob holds
  its pointer.
  `507 quota_objects` is `Quota(Objects)`: creates
  (null-`base` pushes) wait; edits and tombstones go. Deletes and
  writes that add nothing always go (C §6). Near the cap, classes 1–2
  hold their growing writes first, class 0 (E2 §7's list, T-E3-1)
  goes until its own 507, then growing writes wait for an Account
  showing room, Retry, or a confirmed local delete, re-holding on the
  next 507; "near" is `usage.bytes >= storage - max(5 MB, 5%)`. This
  reconciles C §6 ("stops writes that add bytes"), E2's K6(d) ("only
  class 0 continues"), and D (Limits): K-new-2, agreed for v0.9 §6
  as written (kalem-sync, 2026-11-11). `507 quota_vaults` answers vault creation
  (driver-level): E4 surfaces "too many projects". The governor adopts
  `{scope, until}` pauses from the Account's `paused` list (C §3.6),
  so a restart does not need a 429 to learn of one. `Event::Account`
  feeds `Config.object_max` from the account's own
  `limits.objectMax` (E2 §2 promised E3 fills it) and raises
  `Event::ObjectMaxChanged`; E2's R21 already implements C §6's 413
  park and its three releases, and E3 feeds it.
- **D4.11. Notices, meta, vaults, and ticket calls.** The driver
  fetches `GET /v1/notices.json` on start, every 24 h, and on a new
  `rev`, at most once per announced `rev` and once an hour, through
  the exit door, with exactly `Accept: application/json`,
  `User-Agent: kalem`, and `If-None-Match` once an ETag is held: no
  token, no `Kalem-Client`, no cookie (C §3.7). Only the new-`rev`
  fetch bypasses the cache; a failed fetch retries the next day and
  never blocks sync. Who fetches: a client signed in to a hosted
  account, whatever its sync setting, and one signing up; never on
  own storage, with no hosted account, or on a screen that only
  offers the choice (C §3.7). `GET /meta` (no auth, never 426; C §1)
  feeds the 426 recheck and the `contract` pin the tests assert; its
  `singlePutMax` and `partSize` are `z.literal`s (`schema.ts:258-259`),
  so any other value means "Update Kalem". `GET /vaults`
  with `If-None-Match` is the poll (§5, D5.6); equal cursors mean
  nothing changed (C §4.3). `POST /live/ticket` feeds the socket
  (§5). All four parse in the codec and run in the driver (D1.7).
- **D4.12. 410 pacing.** `410 cursor_expired` is `CursorExpired`
  (C §4.5); the engine relists the vault and never treats an absence
  as a delete (C §4.5, P §5). E3 adds the pacing: at most one relist
  per vault per hour, kept in engine memory and counted when its rows
  land — an interrupted relist never counts, so the next 410 relists
  again instead of pausing; a second 410 within the hour of a
  completed relist pauses the vault's sync and offers a
  problem report (the offer is E4 UI over a `Status` flag; the report
  is E7's). The pause lifts on Retry, an app update, or the next
  launch; it is no sticky stop (K-new-3, agreed for v0.9: kalem-sync,
  2026-11-11). The once-an-hour relist cap still holds. A restart
  resets the
  bound: one relist per process start is cheap, and cursors live 90
  days (C §4.5).
- **D4.13. Budgets, the pace, and the edge.** `429 rate` and `503
  busy` are `Busy { retry_after }` (existing). `429 download_budget`
  and `429 budget {scope, until}` are `Budget { scope, until }`,
  where `scope` is `Writes | Reads | File | Large` (C §6):
  reads-scopes pause reads, writes-scopes pause writes, `File`
  pauses the key just sent, and `Large` pauses uploads over 2 MiB,
  each until its `until`. `File` is a timed, memory-only hold on that
  key in the engine (the governor is per account and derives `Debug`;
  a key is per vault and has none); `Reads`, `Writes`, and `Large`
  live in the governor, and `admits` learns whether the op is a large
  upload. The pace lives in the `Governor`: token
  buckets of 8 requests a second (4 writes), capacity 300, refilled
  by `Millis`, plus a 20,000-per-device-per-UTC-day counter (UTC
  midnight is pure date math) with +3 per planned object +1,000 for a
  first sync, a 410 relist, thinning, or an import (the engine sets
  the allowance when bulk work starts; C §6). `admits` only peeks,
  since `poll` calls it many times per op; the drive path and
  `Http::call` take the token when an op is handed out. An empty
  bucket is a wait with a wake time, never a backoff. A write takes
  one token from each bucket. Past the day budget,
  sync pauses until 00:00 UTC or Retry, and the app offers a problem
  report (E4 UI, E7 report). The pace is a hosted rule: the governor
  takes its policy at construction, the grid keeps E2's, and the pace
  gets its own tests (F16, D-8). An answer with no JSON body, of any
  status, pauses both lanes (C §6's first rule; an edge answer
  on an account call pauses all three, D1.6); a `403`, `429`, or
  `503` without one follows the edge schedule on top (1 min doubling
  to 30 min, ±20% jitter — not the 2 s schedule, so a struggling edge
  is never hammered), and `Status` says "Sync paused" (F23).
  `503 unavailable` (the global guard, with JSON) is `Busy`; deletes
  still go (C §6).
- **D4.14. Unknown codes fall back to their HTTP class.** Unknown JSON
  fields, message types, and error codes fall back to their HTTP class
  (C §1). A status with no rule backs off like a 5xx (C §6; E2's
  `Refused` keeps that seat). 401 on sign-in or recovery is
  `bad_credentials` (a driver-flow answer, not a stop); 401 `ticket`
  on `recover/finish` is a flow answer too (start recovery again), not
  a stop; 401 `unauthorized` on a vault or object call, and close 4001, are
  `Stop(Unauthorized)`. `403 held` is `Stop(Held)`, a sticky stop
  like 402 (K-new-3, agreed for v0.9: kalem-sync, 2026-11-11): send
  no writes until an `account` message or the hourly `GET /account`
  shows `notice` other than `held`; only the admin's release clears
  it, and Retry never does (F23).

## 5. The live channel

The channel only says "look" (C §5). E3 builds the socket and its
state machine; E4 steps it on the worker thread and shows its state.

- **D5.1. Connect with a ticket, one socket per device.** `POST
  /live/ticket` (bearer auth, every state) returns `{ticket}` (C §5);
  the driver opens `GET /v1/live` with `Sec-WebSocket-Protocol:
  kalem-live.1, kt.<ticket>` over `tungstenite`, plus `Authorization:
  Bearer <device token>` — the route is `auth: true` in
  `contract/schema.ts`, so the Worker answers a token 401 without it
  (C §5's text names only the ticket: a contract-text gap for
  kalem-sync — C §5 should say "bearer auth" for `GET /v1/live` as it
  does for the ticket). The ticket is single-use, 30 s, and never
  goes in the URL (C §5, §11). A 401 `ticket` at the upgrade takes a
  new ticket under the backoff; any other 401 stops as 401 does
  (C §6). Each device keeps one socket; a newer one closes the older
  with 4002. Past ~30 opens an hour or 200 a UTC day the ticket
  answers `429 rate` (C §5): the driver polls meanwhile (D5.6).
- **D5.2. `live.rs` is stepped, not threaded, and owns its TCP.**
  `Live::step(now) -> LiveAction` runs on E4's worker thread beside
  the split driver's `next`/`finish`, so a long HTTP round never
  starves the 45–55 s pings: the socket is stepped between remote ops
  (F26). DNS and TCP connect are blocking calls with no short
  timeout, so `live.rs` connects its own `TcpStream` (with a connect
  deadline), sets read timeouts on it, and passes it to
  `client_tls_with_config(request, stream, None, None)`, which wraps
  it with tungstenite's own bundled roots and takes a plain stream for
  `ws://` in the loopback test (that answers T-E3-3, read from
  tungstenite 0.30's own sources; the loopback test proves it). A read
  that times out is `WouldBlock` on Linux and `TimedOut` on Windows;
  both mean "no message yet", and mid-handshake both resume until the
  deadline. A stalled connect
  counts as a drop. The pure machine (states, backoff, close-code
  rules) is unit-tested with scripted events; the thin IO is tested
  against a loopback tungstenite server in the same test (§6, D6.2).
  E3 adds no thread (D1.3).
- **D5.3. Messages in: hello, changed, account, revoked, bye.**
  `hello {vaults: {id: cursor}, account, notices: rev}` arrives after
  open; the driver compares each cursor with the stored one and sends
  `Event::RemoteMoved` only to the vaults that moved (C §5). `changed
  {vault, cursor, by}` starts one `/changes` call for that vault at
  least 1.2 s after the message arrived, whatever its `by` and
  `cursor`; one call answers every message that arrived at least
  1.2 s before it started (C §5; the 1.2 s rule already lives in
  `sched`, E2 §7). Commits inside the same second send no extra
  message (C §5). `account {account}` carries the whole Account: the
  codec parses it into `AccountView`, the driver feeds
  `Event::Account`, and the client sends no request in reply (C §5,
  §6). `revoked` precedes close 4001. `bye {reason}` is `deploy`,
  `replaced`, or `deleting`. Unknown `t` values are ignored (C §1,
  §5).
- **D5.4. Messages out: pings only.** WebSocket protocol Ping frames
  every 45–55 s, the first at least 30 s after open (C §5). The text
  `ping` is answered with `pong`, but the client sends frames, not
  text. Anything else would close the socket with 1003; the client
  never sends it. A Ping means nothing to the engine; `changed` is
  the hint (D5.3).
- **D5.5. Drops, closes, and the reconnect backoff.** A drop retries
  after 1, 2, 4 … 60 s with ±20% jitter, resetting only after a
  socket has stayed open 60 s (C §5: this backoff is the socket's
  own, not the governor's 2 s one). Close 4001 stops as 401 does
  (`Stop(Unauthorized)`; §4, D4.14). Close 4002, or `bye: replaced`,
  waits for window focus or 5 minutes (E4 owns focus; the 5-minute
  arm is in the machine). Close 1003 keeps live off until the app
  restarts (a client bug; file the report). `bye: deploy` and `bye:
  deleting` reconnect under the backoff; a reconnect plus catch-up
  misses nothing (C §11).
- **D5.6. Polling covers the gaps.** While the channel is down, the
  driver sends one `GET /vaults` with `If-None-Match` a minute, then
  `/changes` only for vaults whose cursor moved. While it is up, the
  same runs every 15 minutes, and on wake or focus (C §5). An idle
  client on hosted sends 0 object and 0 engine requests; only these
  polls run (C §6). This replaces S §2's "every 60 s" `/changes`
  (§8 names C the winner).
- **D5.7. The live budget.** Ticket POSTs go through `Http::call` as `Account`, so
  they count toward the pace through the one gate (D1.2, D1.6, F4).
  Socket opens follow the server's ~30/hour and 200/day settings
  through the 429 path, not a client counter (C §5). Pings cost no
  budget; they never wake the Durable Object (C §5).

## 6. Testing

- **D6.1. Conformance is `remote_contract` and `remote_contract_faults`
  against the hosted remote over the local fake.** The engine's
  `remote_contract(&mut dyn RemoteExec)` (`sim/contract.rs:405-411`)
  and `remote_contract_faults(&mut dyn ContractControl)`
  (`:624-630`) run against `HostedRemote` over HTTP on loopback, with
  the fake behind it. The harness starts one fake per test:
  `bun <kalem-sync>/fake/serve.ts --port 0` (appendix A; built as
  kalem-sync 5847176), one fake per process on 127.0.0.1, printing
  its bound port, sending `Date` from the fake's clock (cut down to
  the second), exiting 0 when its stdin closes (so the harness keeps
  stdin a pipe), serving one request at a time, with a serve-only
  control door (reset, advance, mintCode, subscription,
  schedule, guard, hold, warn) and `GET /test/seen`. Setup runs the
  real flow: challenge (never opened: on loopback its `url` names
  production), solve with the dummy token (`XXXX.DUMMY.TOKEN.XXXX`),
  sign-up (trial), vault create. Bun 1.3.14 sits at
  `~/.bun/bin/bun`, and kalem-sync's `node_modules` are installed,
  so nothing needs downloading. If `bun` is missing the test fails
  (bun is a gate prerequisite: the timing step runs vitest through
  it, gate:1945-1959). If the sibling checkout or serve.ts is absent,
  the test fails when `KALEM_SYNC_REQUIRE_FAKE=1` (which the gate
  sets) and skips with a loud line otherwise (F10); a passing test's
  output is hidden by cargo, so a silent skip would be a green gate
  with no hosted conformance at all.
  Every fake-backed test lives under `sync::hosted_fake::`. The
  harness, when it drops its fake, appends that fake's `/test/seen`
  rows to the file `KALEM_SYNC_SEEN_FILE` names, when set. The gate
  step sets it to a fresh file in the run's log folder. After `cargo
  test` passes, the step does two checks in bash: it counts the `test
  sync::hosted_fake::… ok` lines against the number in
  `src-tauri/src/sync/hosted_fake/floor-count`, and it fails when any
  row of `src-tauri/src/sync/hosted_fake/floor.tsv` (appendix B's `F`
  rows as method, route, status, code) is missing from the seen file.
  Both files are tracked and inside the step's inputs; a missing file
  means a floor of zero. With `KALEM_SYNC_REQUIRE_FAKE=1` a missing
  fake fails each test, so `ok` means it ran. G writes this once;
  commit 5 adds the two files. If the fake starts
  but a case fails, it fails: a red fake is a real failure. No JSON
  case replay in E3: the 105 files under `contract/cases/` already
  run against the fake on kalem-sync's every push, and replaying them
  from Rust would test the fake again, not the client; appendix B's
  coverage floor replaces it (K-new-1, agreed for E3: kalem-sync,
  2026-11-11), and §8 records the superseded rows. `HostedRemote`
  implements `ContractControl` through the fake and the door:
  `control_page_len` caps the `limit` it sends, `control_expire`
  writes a scratch key, deletes it on the server (a `gone` marker
  newer than every issued cursor), then advances past the small
  `goneDays`, so the sweep drops the marker and raises the floor, and
  `control_server_delete` issues a real
  DELETE with `If-Match`, which leaves a `gone` marker
  (`fake/objects.ts`, `del`).
- **D6.2. Rust-native hosted tests cover what the seam cannot.**
  Auth (params pinning, sign-up trial, device limit plus replace,
  recovery revoking others, password change voiding tickets, wraps
  gated), uploads (full round trip, wrong part size, bad part hash,
  condition changed at `complete`, abort, expiry via `advance`,
  repeat `complete`), quota (507 kinds, replace freeing bytes, small
  `limits` at reset), budgets (download budget 429, file loop 429 via
  `fileLoopFlips`, writes pause while reads go on, `meters`), 410
  plus the pacing, 412 with `current`, lost responses, ranges and
  416, the ticket endpoint (429 via small `socketOpens`), notices
  headers byte-for-byte, 426 via `minClient`, 402 via the trial's end
  (`advance`), 403 held via `hold`, short pages via `changesScanMax`,
  redeem via `mintCode`, guard via `guard`, and every sticky stop's
  set and clear path (F12: each names the control or setting it
  needs). `http.rs` and the codec's error map are unit-tested against
  a std-only loopback stub in the web-clip tests' style
  (`net.rs:1-3`). The negative controls run there too, as E2 has for
  `MemRemote` (`sim/contract.rs:674-754`): the stub serves an unquoted
  ETag, a 412 with no body, a wrong `Kalem-Hash`, a short body, and a
  JSON-less 429, and each must fail or map as the edge (F13).
  `live.rs`'s machine is tested with scripted events, and its IO
  against a loopback tungstenite server (the test uses tungstenite
  itself as the server; no new dep). The fake models no live channel
  and no crashes (`fake/index.ts`, header), so the socket proves out
  on loopback plus the staging smoke (D6.4), which is the hard close
  for the live half (U-new-1, decided; K-new-5, agreed: loopback plus
  the staging smoke is E3's proof). A traffic canary runs in the
  fake-backed commit: a test tap on `Http` records every request, and
  no marker, path, title, or login appears in any URL, no marker,
  path, or title in any body, a login only in the `/auth` bodies that
  take it, and every object body opens as a `Sealed` under the test
  keys (F13). One end-to-end smoke over the fake is the hosted twin
  of `smoke(dialect)` (`mod.rs:483-531`): two drivers, a scene from A
  reaches B, driven through `next`/`finish`; it is cheap, and the only
  test where the real engine
  meets the real codec. The floor over the `F` rows is enforced by
  the gate step over the harness's seen file, not by a test (D6.1).
- **D6.3. Tier 2 stays on `DirRemote`.** Tier 2 proves reconcile, the
  watcher, and the engine over the `RemoteExec` seam; the transport
  under an identical seam adds runtime and flake surface, not
  coverage. The hosted dialect over real HTTP is covered by D6.1 and
  D6.2 instead. Revisit only if a hosted-only apply path appears;
  none does in this design. (F: right, plus the one two-driver smoke
  over the fake, which D6.2 adds.)
- **D6.4. Staging is opt-in, ignored, and self-cleaning.** A
  `#[ignore]` test under `cfg(feature = "sync")` runs the smoke
  against staging: `/meta` (the `contract` pin matches), one object
  round trip, live connect plus a `changed` catch-up, then its own
  device deleted (and in sign-up mode its account too, via `POST
  /account/delete`, since each run makes an account).
  The default mode signs in to a standing staging
  account (login and password in the same secret file) and makes no
  account; a second mode signs up, automated: staging runs Turnstile's
  always-pass key (user, 2026-11-11), so the test sends the solve
  call itself with the dummy token and no person at a browser is
  needed. It reads the staging secret header from a file whose path
  comes from `KALEM_SYNC_STAGING_SECRET_FILE`: the file holds the
  whole header line, so neither the name nor the value is in kalem's
  source. The extra-header hook on `Http` and on the socket request
  exists only in test builds (every staging request needs the
  header, `/health` included, except the challenge page's files and
  its solve call: without it the WAF answers 403 before the Worker
  runs). The test refuses any host but staging's.
  Without the variable, or with an unreadable file, it returns early
  with a loud line. It never runs in the gate: the timing step runs
  ignored tests without `--features sync` (gate:1947-1948), and
  `cargo test (sync)` runs only unignored tests. It respects the
  staging limits (at most 20 accounts in total, P §9.1.10; 5 sign-ups
  a day, P §10; teardown after the campaign), and it always deletes
  its device (and its account in sign-up mode), even on failure.
  Running it has the user's standing go (U-E3-3, decided): staging
  host only, never in the gate, a standing test account, a few
  sign-ups a day at most, inside the rate limits, a report after each
  run; ask first only for production, staging settings, or many
  accounts. After the first smoke, kalem-sync reads the trial meter
  and the account's usage once (K-E3-4, agreed): send them the smoke's
  time and the account id (an id, never a login). The staging live part (connect, `hello`,
  `changed`, `4002`, reconnect) is a hard done-when for E3's close,
  not optional (U-new-1, decided).
  - **Not taken (F21, in part):** "sign-up needs a real Turnstile pass
    in a browser" no longer holds: staging runs Turnstile's
    always-pass key (user, 2026-11-11), so the sign-up mode is
    automated. And "5 sign-ups a UTC day" was never miscited: P §10
    (Testing) says "5 sign-ups a day", beside P §9.1.10's "at most 20
    accounts in total"; this design keeps both numbers with these exact
    cites (dropping "UTC", which neither says).
- **D6.5. Gate cost.** The fake-backed and stub tests join `cargo
  test (sync)` (commit-only, ~2 min today): + seconds for the bun
  spawns and loopback HTTP, no new step, no new binary, no new
  feature. The gate commit (G) reruns every step once (the script is
  an input of all of them), so findings 10, 11, and 17's edits land
  in that one commit. The floor number and rows live in tracked files
  inside the step's inputs, not in the script, so commit 5's floor
  raise reruns only that step. Engine-only commits cost the cargo-side steps
  plus `epubcheck` and `no-AI dist`, as in E2 §9. The `lib.rs` edit
  (commit 1) reruns `i18n lint`, and the machete-line edit (§7,
  commit 6) pays the Windows build and the full no-AI gate (~15
  min). e2e, burn-in, web build, and bundle stay REUSED throughout:
  no web file changes, and e2e reads no Rust. Planner changes need
  the whole-grid measure before offering (K, the S671 lesson); E3's
  engine work adds no `plan()` rule, but every engine-behaviour
  commit still gets a full-grid baseline comparison by hand, against
  the post-rider baseline (§7).

## 7. The commits

Each commit is one Muse job and one commit-gate run on `main`, with
`disk-guard.sh` first. The E2 rider batch (T10, then T8's rest,
then T7, as one batch with one baseline) landed first as 13f8527
(U-new-3, decided; the post-rider grid baseline is 2176 cells, 1519
clean, 0 unconverged); E3's
pure commits (0, 1, 2, 3a) may land any time, and every
engine-behaviour commit takes its grid comparison against the
post-rider baseline. K-E3-1 (serve.ts) is built on kalem-sync
main (5847176), so commit 5 is unblocked. Help and the guide do not change in any
commit: `sync` stays off and there is no UI, so each summary says so
(CLAUDE.md, A #49).

| # | Content | Gate cost | Done when | Blocked by |
|---|---|---|---|---|
| 0 | **The doc.** This design as `docs/sync-e3.md`, with the superseded S rows recorded in §8. | docs-only (seconds) | the doc lands; S rows marked where they live | — |
| 1 | **Engine codec core.** `hosted/mod.rs` (Request, Response, Kalem-Client, quoting, the status map) with a codec-local error. No seam change. Unit tests for every map arm, incl. unknown codes by class and the bare-vs-quoted version gotcha. | engine-only, + `i18n lint` (`lib.rs`) | every status in C §6 maps to its Fault; every 2xx parses to its Reply; the sans-IO and wasm32 steps pass; E2's suites green, untouched | — |
| 2 | **Engine auth and account codec.** `hosted/auth.rs` (challenge, params, sign-up, sign-in, recovery, password, devices, redeem, sign-out, account delete; the KDF floor, ceiling, and pin check; `RecoveryKit`) and `hosted/account.rs` (meta, account, notices, ticket). The pins-file format. Unit tests against the contract text, incl. every KDF edge (floor, ceiling, `p != 4`, decrease). Pure: no callers yet. | engine-only | params refuse below the floor and above the ceiling without attempting or pinning; recovery and password bodies round-trip; `AccountView` parses every state, notice code, pause, and limit row | — |
| 3a | **Engine objects codec, pure.** `hosted/objects.rs` (list, changes, get, put, ranges, uploads, part slicing and hashes) onto the existing seam. Canned-response negative controls (unquoted ETag, bodyless 412, wrong hash). | engine-only | every §4 row builds its request and parses its 2xx; the negatives fail or map as the edge | — |
| 3s | **E3 seams, no behaviour change.** Governor policy at construction (E2's stays the default); the shared-handle plumbing; `Driver::open` takes the account's governor; the `next`/`finish` split with the caller owning the remote (caps at open); the governor's account-level admit and report (engine side; `Http::call` uses it in commit 4); one op per clock reading; a generator op feeding events mid-round (R9); `remote.rs:27`'s spool promise updated to the cut (D4.9). Tier 2 updated mechanically (sim devices are separate devices, so each keeps its own governor). | engine-only + cargo-side (driver sources rerun `cargo test (sync)`) | the two-driver backoff test green (a backoff set through one holds the other); a sim op that runs a few effects, delivers events, and drives on (R9) green over 128 seeds on both dialects; the full grid byte-identical to the post-rider baseline | the rider batch + baseline |
| 3b | **Governor E3 rules, Faults, and drive arms.** The `Fault` variants (D1.5) with the drive map arms; upload ops join `Writes`; the pace buckets; the persisted day-counter field; stops; the edge schedule; budget scopes; `Status` and the `Account`/`Meta` events; paused adoption; the `object_max` feed. | engine-only | the pace admits and refuses on schedule; a stop clears only by its own event, never Retry; every stop's set and clear green; the two-driver stop test green (a stop set through one refuses the other); no grid cell moves | the rider batch + baseline |
| 3c | **Engine uploads, ranges, and seam variants.** The `RemoteOp`/`Reply` upload and range variants with the upload machine and `bytes=a-b` stepping, plus both test remotes answering the new ops, the `Caps` reads, and `MemRemote`'s shrinking setters. Re-pin `park_413_crash` and `two_files_one_bid_crash` on `objectMax` (an object over `single_put_max` goes multipart now, so the old pins change meaning; E2 §4 said E3 would never reverse a pinned behaviour, and here it does: §8 says so). | engine-only | the upload state machine green; ranges step and hash-check; E2's suites green as re-pinned; no other grid cell moves | the rider batch + baseline |
| 3d | **Quota, text-first, and 410 pacing.** The sealed-size field; quota holds; the near-cap rule (K-new-2, agreed); the 410 pacing (K-new-3, agreed); the held stop (K-new-3, agreed). | engine-only | classes 1–2 hold first, a class-0 507 holds growing writes, shrinking writes and tombstones always go; the 410 pause lifts by its rule | the rider batch + baseline |
| G | **The gate commit.** Lands right after commit 0. `KALEM_SYNC_REQUIRE_FAKE` for `cargo test (sync)` with the seen-file floor checks; the sibling's content hash in the step's reuse key (re-read after the step); the three `KALEM_SYNC_*` paths out of `env_id`; `sync` and `sync,ai` in the Windows clippy. | reruns every step once | the self-test shows a changed sibling changes the `cargo test (sync)` key and nothing else; `--plan` prints the sibling id; Windows clippy compiles `sync` and `sync,ai`, with any Windows lint in E2's driver fixed here | — |
| 4 | **App exit door, hosted remote, and secrets.** `http.rs` (the D1.2 rules, `Date` parsing, the canary tap), `hosted.rs` (`HostedRemote`, bind-time vault create with one rpid retry, `k/project` seal/write/read, the binding check, vault discovery, the `ContractControl` impl), `keys.rs` (`SecretStore`, keyring and memory impls, profile-and-account keying). Unit tests against a std-only loopback stub: headers byte-for-byte, every error map, stub negatives, the log-capture test. | cargo-side (sync sources rerun `cargo test (sync)`); no build path | stub script replays every endpoint row of §4; no token, key, ID, or login reaches the log; `no-sync deps` green; under each stop, each builder is refused or sent as D1.6's table says | — |
| 5 | **Fake-backed conformance.** The bun-spawn harness, `remote_contract` and `remote_contract_faults` over the fake, the Rust-native hosted tests of D6.2, the floor files (`floor-count`, `floor.tsv`), the traffic canary, and the hosted smoke twin. serve.ts is built (kalem-sync 5847176, K-E3-1 done). | cargo-side; + seconds of bun and loopback | `remote_contract` green over HTTP; auth, uploads, quota, budgets, 410, 412, ranges, ticket, and notices cases green; the step's floor checks pass (count and every `floor.tsv` row present); the fake-backed tests fail loud with the var set and no fake; loud skip without the sibling only when the var is unset; red on a broken fake | — |
| 6 | **The socket.** `live.rs` (the machine plus owned-TCP tungstenite IO). Machine tests with scripted events; IO tests against a loopback tungstenite server, proving the connect deadline and the read timeouts; `tungstenite` out of machete `ignored`. | cargo-side **+ Windows build and no-AI gate (~15 min)** for the manifest line | connect, hello compare, changed, account, revoked, bye, 4001/4002/1003, ticket 429, and the reconnect backoff all proven | — |
| 7 | **Staging smoke and docs.** The ignored staging test (D6.4), S §5's E3 row marked done with numbers, the ARCH entry, the streaming job named in `mobile.md`, and the E4 handoff (thread, store, schedule, screens, plus the lock, the governor owner, the cancel wiring, and the state fields). Tidy-up (`scripts/tidy-tmp.sh`). | cargo-side | staging smoke green by hand under the standing go, the live part included (U-E3-3, U-new-1); docs true; no Help or guide change, stated in the summary | — |

## 8. What E3 leaves out

**E4 (Desktop)** takes the thread, `store.rs`, the hooks wiring, the
commands, the status line, Settings › Sync (account, recovery kit,
devices, sizes, Thin old versions, Delete account), the conflict
copies and compare view, the sync-root warning call, the keychain
prompts (Linux included), the notice banner and Notices list, the
sign-up terms screen, the checkout `codeUntil` handoff, the
challenge-browser open, the sign-in form, the device-removal wording
(U-E3-1), the `k/project` open/join UX over E3's calls, the canary
end-to-end, the profile lock around the split driver, the shared
governor's owner, the cancel flag's wiring, the state fields E3
defines (the day counter, the pins file, the hosted device ID), and
the two-profile test on Windows and Linux. **E5 (Own storage)** takes
S3, WebDAV, the probe, the fallback, the liar fake, and the backend
script. **E6 (Synced History)** takes uploads of manifests, manifests
as heads, the rollback floor, sizes, Thin, `RemoteOp::Delete`, and
`lock/gc`. **E7 (Beta)** takes report masking, privacy strings, the
problem-report filing E3's parks point to, and the alpha release.
The streaming job (streaming seal, streaming open, a streaming apply,
and the spool together) is owed before mobile P8, and named in
`mobile.md` at commit 7.

**E4 handoff (written at commit 7, from the commit reports).** The worker
thread steps one `Live` per account between remote ops
(`Live::new(http, gov, token, seed, now)`: `seed` random per process,
`http` any vault's door since tickets are account-level, `gov` the shared
account governor) and drives each vault's split driver through `next`
(running each handed-out op with no project lock held) and `finish` at a
fresh clock reading. The profile lock wraps `next`/`finish` pairs; the
governor's lock is never held across a send. E4 owns one governor per
(profile, account), the cancel flag's wiring (quit, sign-out, and the 401
stop end the in-flight request at once; quit during a stalled handshake
waits out one 10 s slice at most), and the state fields E3 defines: the
persisted day counter (`{utc_day, reserved}`, raised in blocks of 200
before use, via `set_reserved` and `resume_day`), the pins file (one per
profile, keyed by a hash of `fold(login)`, written only after an accepted
`authKey`), and the hosted device ID in the device file (sent as
`replaceDevice` when there is no keychain). Per action: `RemoteMoved`
feeds that vault's `engine.event(RemoteMoved)` (unknown vaults dropped);
`Account` feeds every driver's `engine.event(Account)` with no second
`note_account` (the socket's fan-out already ran — the fix-job order, as
after every Account-returning flow, where `note_account` runs before
`engine.event`); `NoticesRev` feeds the rev/24 h notices schedule;
`Up`/`Down` (or `is_up()`) pick the 15 min / 1 min vault polls;
`Stopped` shows the stop's screen; `Off` needs nothing (the polls
continue). After every `/changes` lands, `set_vault_cursor` (and
`remove_vault` on vault delete); `note_focus` on window focus; Retry fans
to `gov.retry` plus `Engine::apply_retry` but never clears a stop and
never touches `Live`. Stops are memory-only, so a launch rebuilds `Live`
and tries the kept token once; a 401 stop points at the sign-in form.
Under a 401 stop, sign-out goes locally (the gate refuses the token
call). The store reloads tokens as `String` (pass `&str`, works today)
and account keys as base64url (`decode_account_key`), but rebuilding
`AccountKey` from plain bytes needs an engine constructor or a new app
dep — E4's brief settles this load-side bridge first (commit 4). Two
one-line follow-ups with owners, not defects (commit 6): same-roots TLS
(the socket trusts tungstenite's bundled roots while HTTP verifies
against the OS store — unifying them needs a `rustls-platform-verifier`
dep or tungstenite's `rustls-tls-native-roots`) and TCP keepalive (needs
`socket2`; silent death is already caught by the 150 s pong grace).
Schedules E4 owns: the hourly rechecks (`GET /meta` on 426, `GET
/account` on 402/held, only then), the notices rev/24 h fetch with its
held ETag, and the day-counter writes. `HostedRemote::set_now` runs
before every `exec`; `exec` never refuses (admission is the drive
path's). Screens E4 owns: "Update Kalem", "Sign in again" (Retry never
clears any stop, and held clears only by the admin's release, so the UI
says what clears each), "Payment needed", the sign-in form, the
`replaceDevice` ask, the sign-out-others confirm, the recovery-kit paper,
Settings › Sync (account, recovery kit, devices, sizes, Thin old
versions, Delete account), the conflict copies and compare view, the
sync-root warning, the keychain prompts (Linux included), the notice
banner and Notices list, the sign-up terms screen, and the `k/project`
open/join UX over E3's calls. The browser opens the challenge `url` as
given after checking it is `https` on the request's host, and the portal
`url` after checking `https`; the checkout takes `codeUntil`, hidden
while `/meta` says `checkout: false`. Device labels cross as the opaque
envelope bytes E4 seals (no engine helper exists; the server stores up
to 1,024 bytes as sent).

**Known-issues rows owed before E4** (K): fix-list row 9 (the U10
steal at reopen: seed open with the vault's ident-to-path map), T5
(the folder id from the folded path), T6 (the bursts job: bursts of 2
or 3 ops on different devices before one settle), and the rider batch
T10 (the same-bytes id-less twin: adoption first, plus plan tests),
T8's rest (the three shapes that still end at `-2`), and T7 (the
same-name relive oracle gap; the generator gives fresh names
meanwhile, pinned). Row 9, T5, and T6 can land any time before E4;
the rider batch (T10 first) lands as one batch with one baseline
before E3's first engine-behaviour commit (§7). **None blocks E3's
pure commits.** Row 9 and T5 are core `reconcile.rs` work; T6 is a
tier-2 coverage job; T7 is the checker's oracle.

**S rows this design supersedes, with winners:** S §2's "hosted uses
`/changes` ... every 60 s without [a ping]" loses to C §5's
`/vaults` ETag poll (D5.6). S §5's short E3 row loses to P §11.2's
fuller one: governor, notices fetch, checkout `codeUntil`, account
notices, and "401 keeps local files" are in E3 (this design scatters
them where they belong). S §2's `<app data>/sync/` state path loses
to E2 §3's profile-aware paths (E4 builds them). S §7's step 6
("one Settings › Sync placeholder") is not built: UI is E4's, and
the thin seam (`Driver`) already exists (E2 §2, `sync/mod.rs`).
S §2's "over 8 MiB, they spool" loses to no spool in E3 (D4.9). S §7's
steps 4–5 (the JSON case replay from Rust, with canary markers absent
from traffic) and P §11.2's "Conformance passes against the Worker"
lose to the coverage floor plus the staging live smoke (K-new-1,
agreed: kalem-sync, 2026-11-11). E2 §4's "E3 would never reverse a
pinned behaviour" bends once: `park_413_crash` and
`two_files_one_bid_crash` are re-pinned on `objectMax` in commit 3c,
because an object over `single_put_max` goes multipart now. E2 R12's
spool row bends the same way (D4.9).

## 9. Open questions, decided items, and risks

**Decided (user, 2026-11-11):**
- **U-E3-3 Staging campaigns.** Standing go: staging host only, never
  in the gate, a standing test account, a few sign-ups a day at most,
  inside the rate limits, a report after each run; ask first only for
  production, staging settings, or many accounts. Standing staging
  account by default (sign-in only); the sign-up mode is automated
  (staging runs Turnstile's always-pass key). Blocks commit 7's close.
- **U-new-1 E3's done-when.** The fake plus the coverage floor for the
  HTTP half; the staging live smoke is E3's hard close. Blocks E3's
  close.
- **U-new-2 Whole objects in memory on desktop.** Accepted for E3
  (about 0.5 GB peak at the paid cap), with the streaming job owed
  before mobile P8 and named in `mobile.md`. Blocks E3's close
  (the naming).
- **U-new-3 The order of the E2 riders and E3.** The grid-touching
  riders (T10, T8's rest, T7) land as one batch first, then E3's
  engine-behaviour commits. The batch landed as 13f8527. It gated commits
  3s and later.
- **U-E3-1 Device-removal wording** moves to E4's list: it is an E4
  screen, and blocks nothing in E3.
- **U-E3-2 The default device label** is decided: "{Platform} device"
  with a short random suffix, never the hostname (D3.7).

**Agreed (kalem-sync session, 2026-11-11):**
- **K-E3-1 `fake/serve.ts` is built** on kalem-sync main (5847176) to
  the full spec in appendix A (kalem-sync, 2026-11-11). Commit 5
  unblocked.
- **K-E3-3 No contract break mid-E3.** Agreed: no contract change
  until after our commit 5; v0.9 batches the rest, with a warning
  first (kalem-sync, 2026-11-11; text lands in v0.9).
- **K-E3-4 Trial-meter read after the first smoke.** Agreed: kalem-sync
  reads the trial meter and the account's usage once; send them the
  smoke's time and the account id (an id, never a login). The read
  goes through the user-held admin key, so it waits for a moment the
  user is around (kalem-sync, 2026-11-11).
- **K-new-1 Drop the JSON case replay from the Rust client.**
  Agreed for E3: the coverage floor over the fake replaces it (the
  cases already run against the fake and the Worker kalem-sync-side);
  revisit at H9 (kalem-sync, 2026-11-11; text lands in v0.9).
- **K-new-2 "Near the cap" and class 0 after a `507`.** Agreed for
  v0.9 §6 as written (kalem-sync, 2026-11-11; text lands in v0.9);
  v0.9 words it without kalem's class names ("text-first writes").
- **K-new-3 `403 held`, the `410` pause, and part retries.**
  Agreed for v0.9 (kalem-sync, 2026-11-11; text lands in v0.9):
  held is a sticky stop like 402; the 410 pause ends on Retry, an
  update, or the next launch; a part re-PUT of the same `n` is
  allowed; after a `hash_mismatch`, re-PUT once, then abort, then the
  object rule (past 10 a day, `429 budget {large}`).
- **K-new-4 One `GET /meta` and one `GET /account` per launch.**
  Agreed for v0.9 §6 Idle, never hourly outside a stop (kalem-sync,
  2026-11-11; text lands in v0.9).
- **K-new-5 Loopback plus the staging smoke is E3's proof.**
  Agreed (kalem-sync, 2026-11-11; text lands in v0.9): their live
  suite proves the server side; a local Worker recipe waits for a gap
  the smoke finds.
- **K-E3-2 The staging secret header's name** is answered: it is in
  kalem-sync's `docs/runbooks/h8b-setup.md` (the WAF rule names it;
  the value travels by hand into the secret file, never through chat
  or commits).

**OPEN (builder):**
- **T-E3-4 The Android compile of `tungstenite` and the seam, plus the
  platform verifier's init.** Recommendation: check with the mobile
  toolchain at P8; the `SecretStore` seam already isolates the one
  known platform split. Blocks nothing in E3.
- **T-E3-1 The exact class-0 list for text-first** is decided: E2 §7's
  Class 0 (D4.10).
- **T-E3-2 The spool's fsync discipline** is moot: the spool is cut
  (D4.9).
- **T-E3-3 Tungstenite's read-timeout shape** is decided: `live.rs`
  owns its `TcpStream` (connect deadline, read timeouts) and passes it
  to tungstenite's `client_tls_with_config` (D5.2); commit 6's loopback test proves
  it.

**Decided in this design (F's "decide now," all taken):** D-1 the split
driver entry with one op per clock reading (D1.3, D1.9); D-2 one
governor per account, shared by every driver and the exit door (D1.6);
D-3 the spool cut, one streaming job later (D4.9); D-4 keychain items
by profile and account ID, pins per profile keyed by a hash and
written only after an accepted `authKey` (D3.2, D3.6); D-5 the
persisted day counter, E3 defining the field (D1.6); D-6 the hosted
device ID in the device file, sent as `replaceDevice` (D3.6); D-7 the
seam's new variants landing with their engine code and both test
remotes (D1.4, §7); D-8 the governor policy at construction, the grid
keeping E2's (D1.6, D4.13); D-9 the one gate commit, right after
commit 0 (commit G).

**Risks:**
- **A tombstone lifts the objects hold without freeing a slot.**
  The server counts objects on `row === null` only, and a tombstone
  is an object, so a confirmed delete frees bytes but no slot —
  yet it lifts both holds. Kept on purpose (Fable E3 finding 12):
  the next create costs one refused PUT and re-holds, which is
  bounded and self-correcting, while lifting only the storage hold
  would strand the objects hold past the only event that evidences
  room. Revisit if the refused PUT per delete ever shows in the
  trial meter.
- **Each release re-seals every held edit.** A blob-sized edit is
  known to add bytes before sealing, yet it is read, deflated, and
  sealed, then dropped, on every Retry, Account, or delete (Fable E3
  finding 13). Not fixed: the seal mints the write's stamp, so
  holding before it would perturb stamp sequences across releases,
  with no seam to pin the saving. Revisit with a seal counter if
  profiling shows the re-seals matter.
- **First-sync uploads fund no allowance.** Every page of the first
  listing counts its rows toward the day budget (Fable E3 finding 11,
  fixed), but a first upload of a large project adds nothing per
  planned push: the driver never sees the engine's planned count,
  and the engine borrows the governor read-only. A big first upload
  waits at the day budget until midnight or Retry. Owed: an
  engine-to-driver planned-count channel, or the top-up on the
  first push round.
- **`Sending` is deep-cloned per upload step.** The plaintext (up
  to 200 MB) is copied several times for each part, under the
  project lock (Fable E3 finding 18). Not fixed: a borrow-checker
  rework of the send paths for a CPU-only win, with no behavior
  bug and no seam to pin it. Revisit with the streaming job (§8),
  which reshapes these paths anyway.
- **Live has no fake.** The fake models no WebSocket and no crashes,
  so the socket proves out on loopback plus the staging smoke, whose
  live part is E3's hard close (U-new-1). K-new-5 is agreed: loopback
  plus the staging smoke is E3's proof.
- **Serve.ts tracks the fake kalem-sync-side** (K-E3-1, built as
  5847176). The residual risk is drift: a fake change without a serve
  update breaks commit 5's harness. The mitigation is ownership:
  kalem-sync owns both, and the `/meta` pin test fails loud on
  contract drift.
- **A mid-E3 contract break re-opens the codec.** K-E3-3 is
  agreed (no break before our commit 5, warn first); the `/meta` pin
  test still guards, and every map arm is one unit test, so a
  re-verify is mechanical.
- **Stops that never clear, or clients that hammer.** The 426, 401,
  and 402 paths each clear by one event only, and Retry never clears
  one (C §6). The mitigation is a test per set and clear path (D6.2)
  plus the two-driver stop test (commit 3b) and the staging soak.
- **Whole objects in memory.** E3 holds up to about 0.5 GB at the
  paid cap, desktop only (U-new-2). The streaming job is defined and
  owed before mobile P8, not left to hope.
- **Multipart orphans.** A crash loses the upload id and strands parts
  until the 24 h expiry, and a resumed download re-spends budget. The
  same-key abort rule and once-per-round re-creates bound the waste;
  the staging trial meter (K-E3-4, agreed: one read after the first smoke) proves it.

## Appendix A. The fake's serve wrapper (spec sent to kalem-sync; built as 5847176)

Built on kalem-sync main (5847176) to this spec (kalem-sync,
2026-11-11); commit 5 is unblocked. Confirmed in the build: requests
run one at a time, in arrival order; every response carries `Date`
from the fake's clock (T0 2054-11-02 before any reset, then the
reset's `now`, moved by each `advance`, cut down to the second); the
child exits 0 when stdin closes, so the harness keeps stdin a pipe
(`Stdio::piped()`: `Stdio::null()` would kill it at once); controls
answer `204` (`mint-code` answers `200 {code}`, `seen` answers `200`
with the array); a bad body or unknown field answers `400
{error: "invalid"}` (settings checked field by field, so a typo keeps
nothing quiet); an unknown `/test/...` path answers `404` and a wrong
method answers `405` with `Allow`; `route` is null for a 404 on an
unknown path and for a 405; the challenge `url` on loopback names
production, so tests never open it and solve with the dummy token
instead; the fake has no live socket; `HEAD` answers `405`.

> Hi — kalem's Sync E3 (the hosted client) runs its conformance
> against your fake over real HTTP on loopback, and needs a small
> serve wrapper that only you can own well, since it must track the
> fake. Could you add `fake/serve.ts` to this spec? Our commit 5 waits
> on it; everything before that (the codec, the stub tests, the
> machine tests) builds meanwhile. The full ask:
>
> - **Run:** `bun fake/serve.ts --port <n>`. `--port 0` picks an
>   ephemeral port; the first stdout line is `port=<n>` and nothing
>   else is printed before serving, so our harness can parse it.
> - **Bind 127.0.0.1 only.** Refuse any other interface. This file
>   never deploys: it is a test process on the builder's machine.
> - **One fake per process.** Route every `/v1` request to one
>   `createFake()`'s `fetch`. Our harness starts one process per Rust
>   test and kills it on drop (cargo runs tests in parallel, so one
>   shared fake with a global reset cannot serve them).
> - **`Date` from the fake's clock.** Every response carries `Date`
>   worked out from the fake's `now`, not Bun's wall clock (which
>   stands ~28 years earlier). Our client converts `budget.until`
>   with `Date` (C §6), so wall-clock dates would pause every budget
>   test for 28 years and still pass. If Bun won't let a response
>   override `Date`, tell us and we'll rethink that test.
> - **Exit when stdin closes** (code 0), so a killed test leaves no
>   orphan. Our harness also kills on drop as a backstop.
> - **A serve-only control door** (never on a deployment; the fake's
>   own "controls never go through HTTP" rule is about deployments,
>   and this file never is one). Our hosted tests need every one of
>   these, since the fake's clock stands still and its budgets are
>   settings-driven:
>   - `POST /test/reset {now, settings?}` — `Target.reset` semantics
>     (wipe everything, set the clock, apply `Settings`).
>   - `POST /test/advance {ms}` — `controls.advance`.
>   - `POST /test/mint-code {grant, expiresDay?}` → `{code}`.
>   - `POST /test/subscription {accountId, sub}`.
>   - `POST /test/schedule {rows}`.
>   - `POST /test/guard {mode}`.
>   - `POST /test/hold {accountId}`.
>   - `POST /test/warn {accountId, notice?}`.
>   - `GET /test/seen` → the requests this process served since reset,
>     each `{method, route, status, code}` (`route` is the name in
>     `ROUTES`, `code` the error code or null). Reset clears the list,
>     and requests to `/test/*` are never recorded. Our harness reads
>     it back to prove the suite touched every endpoint row and error
>     code.
>   - A bad control answers `400`; an unknown test route answers
>     `404`.
> - **No new fake control is needed for server deletes:** our harness
>   issues a real `DELETE` with `If-Match`, which already leaves a
>   `gone` marker. Cursor expiry goes through a scratch key our harness
>   writes and
>   deletes on the server (a `gone` marker newer than every issued
>   cursor), then `advance` past a small `goneDays` it sets at reset,
>   so the sweep drops the marker and raises the floor; the trial
>   outlives the wait.
> - **Acceptance:** `bun fake/serve.ts --port 0`, then reset, advance,
>   and a challenge → solve (dummy token) → sign-up round trip from
>   curl, with `Date` on every response near the fake's `now`.
>
> Two smaller asks ride with it: no contract break mid-E3 (batch into
> v0.9 after our commit 5, or warn first: K-E3-3), and the v0.9 rules
> in K-new-2 and K-new-3 when you have them. Thanks!

## Appendix B. The coverage floor

Every C §3.3 and §4.3 row and every C §6 code maps to a named Rust
test. `F` runs against the fake (commit 5), `S` against the loopback
stub (commit 4), `U` is a pure codec unit (commits 1–3). The gate
step enforces the floor (D6.1): the `F` rows below become `floor.tsv`
(method, route, status, code), and the `F` count becomes
`floor-count`.

| Contract row | Test | Via |
|---|---|---|
| `POST /challenge` | `hosted_challenge_round_trip` | F |
| `POST /challenge/{id}/solve` | harness-only (dummy token at setup) | F |
| `GET /challenge/{id}` | `hosted_challenge_poll_until_passed` | F |
| `POST /auth/params` | `hosted_params_shape_known_and_unknown` | F |
| `POST /auth/sign-up` | `hosted_signup_starts_trial` | F |
| `POST /auth/sign-in` | `hosted_signin_device_limit_and_replace` | F |
| `POST /auth/recover/begin` | `hosted_recover_begin_ticket` | F |
| `POST /auth/recover/finish` | `hosted_recover_finish_revokes_others` | F |
| `POST /auth/password` | `hosted_password_voids_tickets` | F |
| `POST /auth/sign-out` | `hosted_signout_ends_token` | F |
| `GET /account` | `hosted_account_parses_every_state` | F |
| `POST /account/delete` | `hosted_account_delete_ends_tokens` | F |
| `GET /devices` | `hosted_devices_list` | F |
| `PATCH /devices/{id}` | `hosted_device_label_sealed_round_trip` | F |
| `DELETE /devices/{id}` | `hosted_device_delete_ends_token` | F |
| `POST /redeem` | `hosted_redeem_minted_code` (via `mintCode`) | F |
| `GET /billing` | `hosted_billing_parses_rows` | F |
| `POST /billing/portal` | `hosted_portal_url_or_no_customer` | F |
| `GET /vaults` | `hosted_vaults_etag_poll` | F |
| `PUT /vaults/{v}` | `hosted_vault_create_one_rpid_retry` | F |
| `POST /vaults/{v}/delete` | `hosted_vault_delete_purges` | F |
| `GET .../objects` | `remote_contract` (order, prefix, paging cursor) | F |
| `GET .../changes` | `remote_contract` + `remote_contract_faults` | F |
| `GET .../o/{key}` | `remote_contract` + `hosted_get_charges_and_resumes` | F |
| `PUT .../o/{key}` | `remote_contract` + `hosted_put_conditions_and_hash` | F |
| `DELETE .../o/{key}` | `remote_contract_faults` (`gone_markers`) | F |
| `POST .../uploads` | `hosted_upload_full_round_trip` | F |
| `PUT .../uploads/{u}/{n}` | `hosted_upload_part_size_and_hash` | F |
| `POST .../uploads/{u}/complete` | `hosted_upload_complete_changed_cond` | F |
| `DELETE .../uploads/{u}` | `hosted_upload_abort` | F |
| `POST /live/ticket` | `hosted_ticket_and_429` (small `socketOpens`) | F |
| `GET /v1/notices.json` | `hosted_notices_headers_byte_for_byte` | F |
| `GET /meta` | `hosted_meta_pin_and_426_recheck` | F |
| 400 `invalid` | `codec_400_invalid_fields_never_resend` | U |
| 400 `login_invalid` | `hosted_login_invalid_shapes` | F |
| 400 `kdf_too_weak` | `hosted_signup_below_floor` | F |
| 400 `hash_mismatch` | `hosted_hash_mismatch_reseal_once_then_park` | F |
| 401 `unauthorized` | `hosted_401_stops_until_signin` | F |
| 401 `bad_credentials` | `hosted_bad_credentials_no_stop` | F |
| 401 `ticket` | `live_ticket_401_takes_new_ticket` | S |
| 401 `ticket` (recover/finish) | `hosted_recover_ticket_single_use` | F |
| 402 `payment_required` | `hosted_402_hourly_account_recheck` (trial end via `advance`) | F |
| 403 `turnstile` | `hosted_turnstile_rejected_token` | F |
| 403 `challenge` | `hosted_challenge_bad_id_restarts` | F |
| 403 `held` | `hosted_held_stops_writes` (via `hold`) | F |
| 403 `closing` | `hosted_closing_refuses_signup` (schedule + `advance`) | F |
| 404 `not_found` | `remote_contract` (GET misses) | F |
| 404 `code_unknown` | `hosted_redeem_unknown_code` | F |
| 404 `upload_expired` | `hosted_upload_expiry_recreates_once` (via `advance`) | F |
| 404 `no_customer` | `hosted_portal_url_or_no_customer` | F |
| 405 `method` | `codec_405_backs_off_like_5xx` | S |
| 409 `login_taken` | `hosted_signup_login_taken_keeps_challenge` | F |
| 409 `device_limit` | `hosted_signin_device_limit_and_replace` | F |
| 409 `code_used` | `hosted_redeem_used_code` (via `mintCode`) | F |
| 409 `not_applicable` | `hosted_redeem_not_applicable` | F |
| 410 `cursor_expired` | `hosted_410_relists_and_paces` | F |
| 411 `length_required` | `codec_411_parks_key` | U |
| 412 `precondition_failed` | `remote_contract` (exactly-one-wins, `current`) | F |
| 413 `too_large` | `hosted_413_parks_per_key_and_direction` (PUT at the fake; GET and List on the stub) | F |
| 416 `range` | `hosted_range_416_parks_key` | F |
| 426 `client_too_old` | `hosted_426_meta_only_hourly` (via `minClient`) | F |
| 428 `precondition_required` | `codec_428_parks_key` | U |
| 429 `rate` | `hosted_429_rate_backs_off_class` (via `vaultCreatesPerDay`; the class is `Account`) | F |
| 429 `download_budget` | `hosted_download_budget_pauses_reads` | F |
| 429 `budget` (writes) | `hosted_budget_writes_pause_writes` (via `meters`) | F |
| 429 `budget` (reads) | `hosted_budget_reads_pause_reads` (via `meters`) | F |
| 429 `budget` (file) | `hosted_budget_file_pauses_key` (via `fileLoopFlips`) | F |
| 429 `budget` (large) | `hosted_budget_large_pauses_big_uploads` (past 10 part-hash failures a day) | S |
| 500 `internal` | `codec_500_backs_off_like_5xx` | S |
| 503 `busy` | `hosted_503_busy_backs_off` (via a small `signupCap`) | F |
| 503 `unavailable` | `hosted_guard_deletes_still_go` (via `guard`) | F |
| 507 `quota_storage` | `hosted_quota_storage_stops_growing` (small `limits`) | F |
| 507 `quota_objects` | `hosted_quota_objects_stops_creates` (small `limits`) | F |
| 507 `quota_vaults` | `hosted_quota_vaults_surfaces` (small `limits`) | F |
| bodyless 403/429/503 | `stub_edge_answer_pauses_both_lanes` | S |
| bodyless, any other status | `stub_bodyless_pauses_both_lanes` | S |
