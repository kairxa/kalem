# Sync (M11): app plan

M11 Sync syncs a Kalem project folder between a writer's devices.
It is end-to-end encrypted, and local-first on desktop and mobile.
The same engine syncs to own WebDAV or S3 storage (free), or to the hosted service (paid).
The server stores ciphertext only, and keys never leave the devices.
A project stays a plain folder, and Dropbox, Syncthing, and OneDrive keep working.

DECISIONS in kalem-sync wins; this doc is the app's working plan.
Sources: [DECISIONS](../kalem-sync/docs/DECISIONS.md),
[PLAN](../kalem-sync/docs/PLAN.md) (its "Moves to kalem" sections moved here 2026-10-31, after alpha-2's release gate passed, with the user's go of 2026-10-30),
[CONTRACT](../kalem-sync/docs/CONTRACT.md) (draft v0.15, 2026-12-01; moves to kalem at H9),
[How your book is locked](how-your-book-is-locked.md),
[Sync privacy & fuzz audit](sync-privacy-audit.md).
Section numbers below say where each part came from in PLAN.

## 1. Encryption design (PLAN §4)

Rests on DECISIONS §§M11 scope, Product, and Clients (decided 2026-10-30).

Crates (pure Rust, all build for wasm32; pinned at E1).
`chacha20poly1305` 0.11.0 with `zeroize`, `argon2` 0.6.0 with
`alloc` + `zeroize` and no defaults, `blake3`, `zeroize`,
`getrandom` with `wasm_js`, `zxcvbn` 3.1.1, `miniz_oxide`, `serde_json`
1.0.154 (E1: the envelope's meta check, CONTRACT §8.3; same version the app
ships) with `serde` for its visitor. `hmac` lives only in the S3 module,
for SigV4; `sha2` also hashes multipart objects (E1, CONTRACT §4.2).
STREAM is about 50 lines of ours, not `aead-stream`.
No libsodium (C), and no `ring` for XChaCha (it has none).
Kalem already has `blake3 =1.8.7` and `unicode-normalization =0.1.26` as direct
deps in `src-tauri/Cargo.toml`; reuse them.

Derivations (exact strings in CONTRACT §8).
`fold(login)` follows CONTRACT §3.1, pinned to Unicode 15.1.
The salt is BLAKE3 of `fold(login)` and the server's salt.
`master = Argon2id(NFC(password), salt, m = 64 MiB, t = 3, p = 4)`.
`authKey` and `unlockKey` come from `master`.
Only `authKey` leaves the device.
The server stores `HMAC-SHA256(AUTH_PEPPER, authKey)`.

The KDF floor: the client refuses `m < 64 MiB`, `t < 3`, `p != 4`,
or a salt that is not 16 bytes.
The KDF ceiling (CONTRACT §3.2, v0.4):
the client refuses `m > 256 MiB`, `t > 10`, or anything that isn't
`argon2id` v19 as invalid, without attempting them and without pinning
(the driver keeps the last good pin).
It pins the last settings per login, and never accepts a decrease.
The Worker answers `400 kdf_too_weak` below the floor.

Timing: under 1 s on desktop, and 3 s on a 3 GB Android.
If it is slower, accept it, and never lower the settings.

Keys.
The account key (AK) is 32 random bytes, sealed by `unlockKey` and by the
recovery key. Each device keeps it in the OS keychain.
The recovery key (R) is 128 random bits plus a 10-bit check, as 28 Crockford
base32 characters. It skips Argon2.
The project key (PK) is 32 random bytes per project, sealed by AK in `k/project`.
The seal also holds `kalem.yaml`'s `id` and the title.
Content, name, ident, and blob subkeys come from PK.
Device labels are sealed by AK, and set after sign-in.
Sign-in sends only the platform.
New code: `crates/kalem-sync-engine` (crypto module), and
`src-tauri/src/sync/keys.rs` (driver, `keyring`).

The envelope is one format for everything sealed.
It is STREAM over XChaCha20-Poly1305, in 64 KiB chunks.
The header holds only magic, version, chunk size, and a random 19-byte prefix.
Kind, path, and flags sit inside the seal.
The AAD binds purpose, project, and object key.

Object IDs are a keyed hash of the node id (`iid`) for files with one, and of the folded path (`oid`) for the rest (CONTRACT §8.2).
Two devices creating one file hit one object, so `If-None-Match: *` catches it.
A rename of a scene is one conditional write of `meta.path` at its key.

Passwords need zxcvbn score 4, with the login as typed, `fold(login)`
when it differs, "kalem", and common Indonesian words as extra inputs
(the first three per kalem-sync's ruling 2026-10-31;
the word list is still open: client-only, kalem's choice). Only the first
256 characters are scored. The default offer is a 5-word passphrase (EFF long list).
A password change swaps salt and wrap in one D1 statement; AK stays.
Recovery (login plus R) sets a new password, signs out other devices,
and offers a new kit.
A lost device keeps AK until "Change keys" exists (later, M13);
see the wording check in §6.

The keychain holds the token, AK, and bucket credentials.
It never falls back to a file.
On Linux without a working Secret Service, Sync stays off and Settings › Sync shows a keychain hint (Q-U2).

## 2. Remote layout and engine (PLAN §5)

Rests on DECISIONS §§M11 scope, Synced History, Clients, Limits, and Repos
(decided 2026-10-30).

The layout is the same on every backend (CONTRACT §7).
One vault per project holds `k/project`, `f/<oid>` or `f/<iid>`, `b/<bid>`,
`h/<device>/<counter>`, and `lock/gc`.

The engine crate (`crates/kalem-sync-engine`) is sans-IO.
It plans, seals, opens, and builds requests.
SigV4 and WebDAV XML are pure code.
It has no Tauri code, no async runtime, and no network dep.
A gate fails if `cargo tree -p kalem-sync-engine` lists `reqwest`, `hyper`,
or `tungstenite`. The wasm32 check (the engine builds for
wasm32-unknown-unknown; the vectors run natively only) runs in the fast gate.
It builds into `src-tauri/target` (E0 picks a root workspace or `target-dir`).
Note: `crates/` today holds only `xbuild-spike`, with its own lockfile and
target; do not copy that pattern.

The driver (`src-tauri/src/sync/`) sends what the engine plans.
`http.rs` is the exit door, and the only sync module that imports `reqwest`
(blocking, in a worker thread). `live.rs` uses `tungstenite`,
`keys.rs` uses `keyring`, and `local.rs` adapts `ProjectFs`.

The scheduler sits apart from autosave (1 s after typing stops, at most
every 2 s). A file uploads 10 s after its last change, 30 s after its first
unsent change, or at once on a hint (scene switch, window hidden, close).
It is read at send time, so only the newest version goes.
Text goes before pictures.
Retries back off from 2 s to 1 h, and honour `Retry-After`, in one governor per remote.
When a request gets no response, only its class advances its doubling
schedule. A read or write failure shares its nominal pause with the other
vault class. An account failure gives both vault classes the 2 s minimum.
These pauses have jitter, contribute at most the first doubling step for
the receiving class, and preserve longer waits.
When the OS reports that connectivity returned, a vault class waiting
after a network error may send one early request per minute, subject to
server waits, pace limits, and sticky stops.
Every change has an origin: `Kalem` (a command's write), `Other` (the watcher, a reacting write, or a scan-found change under `.kalem/`), or `Unknown` (a scan-found change elsewhere).
The repetition detector holds a file on its third `Other` change in a row, per file, until a Kalem edit of it or Retry; there is no time release.
A rescan runs on open, and every 10 minutes.

A round has three steps.
Fetch: hosted uses `/changes` on a ping, or every 60 s without one;
own storage lists `f/` about once a minute.
Apply: under the project lock, with no network inside.
A remote change goes through `ProjectFs::write_atomic`
(`src-tauri/src/core/fs.rs`), only if the local blake3 still equals the base.
Moves become renames, and deletes go through the trash code.
Then the rescan diff runs, and the engine emits `CoreEvent::Conflicts` itself
(`src-tauri/src/core/events.rs`), because the watcher ignores `.kalem/`.
Push: the queue goes out with conditions.

Sync state lives in `<app data>/sync/<account>/<rpid>.json`, never in the
project. It holds per-key path, base blake3, version, stamp, and ident, plus the
cursor, the Lamport counter and lease (saved before each upload), `pending`
with its hold kinds, `applying`, the strays, the parks by key and lane, and the
pause. A device file beside it holds the device floor. There is no moved-away
set and no saved queue.
Kalem already keeps per-object hashes out of the project this way in spirit:
`.kalem/local/` would sync, so it must not hold base hashes.

What syncs: everything but the never-sync list (CONTRACT §7).
`.kalem/ai/` syncs, so a second device reuses scene memory.
Files Kalem can't read as scenes sync as plain bytes at their path key, and a receiver never adopts one unchanged.
Of two paths that differ only in case, only the first syncs, with a notice.
Each folder has one spelling in the vault.

Clashes, in order.
First, check for a lost response: if the current hash equals what we sent,
adopt it. A retry resends the exact sealed bytes; over 8 MiB, they spool to
`<app data>/sync/spool/` until confirmed.
Second, check for a crash after upload: if theirs holds our blake3, adopt it.
Third, keep ours: write theirs to
`.kalem/conflicts/<stem>.kalem-sync.<secs>.theirs<ext>` with a sidecar, then
upload ours with `If-Match` on theirs.
A dirty open buffer takes the existing `doc_write` to `conflict` path.
`ConflictSource` gains `KalemSync` (`src-tauri/src/core/model.rs`),
`stored_name` gains a `"kalem-sync"` arm
(`src-tauri/src/core/conflicts.rs`), and the `Kalem` to `Doc` arm in
`src-tauri/src/core/project/conflicts.rs` must not swallow the new source.
The change also touches `src/lib/ipc/contract.md`, the ts-rs type, `en.json`,
and `id.json`, outside the feature, so generated TypeScript matches in all
flavours.

Deletes: trashing is a rename into `trash/`.
"Delete permanently" writes a sealed tombstone with `If-Match`.
A remote tombstone applies after a checkpoint, only to an unchanged file,
through the trash code. An edited file beats a tombstone, and uploads again,
with a notice. The bulk guard pauses sync and asks when more than 50 files,
or 20%, would go in one round.
A missing object without a tombstone is never a delete.
Files with an ident live at `f/<iid>`, and a rename is one If-Match write of `meta.path`.
Other files are created at the new key, then tombstoned.
There is no moved-away set and no saved queue.

Large files (1 MiB or more) become a blob plus a pointer.
Hosted ciphertext over 64 MiB goes up in 16 MiB parts, and down in ranges.
S3 uses its own multipart; WebDAV uses one PUT.

First sync beside an existing copy: `kalem.yaml`'s `id` must match the sealed
one. Take a checkpoint, copy one-sided files, and record equal ones as base.
For the rest, the writer picks once: Keep both (default), Use the synced copy,
or Use this copy.

Own storage starts with the four-part probe (CONTRACT §9).
All pass means conditional mode. Any fail means the `base` fallback, where a
device whose write was replaced writes a conflict copy one round later.

In the app: a status line, and Settings › Sync with account, recovery kit, own
storage, devices, sizes, Thin old versions, and Delete account.
`syncroot::detect` (`src-tauri/src/core/project/syncroot.rs`) warns when sync
is turned on, and whenever such a project opens.
Google Drive on Windows is already detected there, so that part of PLAN is done.
A Kalem Sync project outside a synced folder keeps `.git` in the project;
`.git` never syncs.

## 3. Synced History (PLAN §6)

Rests on DECISIONS §Synced History and §Limits (decided 2026-10-30).

Each local checkpoint also uploads: the changed files as `b/<bid>` with
`If-None-Match: *`, and a manifest `h/<device>/<counter>` with reason, title,
time, parent, and the path map.
Every 50th manifest is a full list, and the rest are deltas.
A file over 20 MB keeps only its current version.
Checkpoint triggers already exist (`src-tauri/src/core/project/history.rs`,
`src-tauri/src/core/git.rs`); E6 hooks "each local checkpoint also uploads".
The 20 MB rule mirrors `core/git.rs`, but is its own check, not shared code.

Manifests double as heads. The newest manifests give a floor per key, from each entry's `kid`.
An object older than the floor is refused.
A key a manifest lists with no object at all means the storage hides a file:
the app warns, and deletes nothing.

Thinning runs only when the writer asks.
Take `lock/gc` (expires after 1 h), keep named snapshots plus the last 30 days
plus one checkpoint a day before that, rewrite broken delta chains as full
lists, re-read manifests written since the lock, then delete dropped manifests
and unreferenced blobs older than 24 h.
In fallback mode, ask the writer to close Kalem on other devices first.

Desktop git stays the offline History, and the only one shown until M13.
Synced History keeps its own format.
The client works out Book and History sizes; the server enforces only the total.

## 4. Kalem-side testing (PLAN §10)

A `Dir` remote and a two-profile end-to-end test (`KALEM_PROFILE`) cover daily
use. A manual `scripts/sync-backends.sh` runs MinIO, Garage, SeaweedFS, and
SabreDAV one container at a time, after `disk-guard.sh`, and removes each
image after. Kalem has no CI, only local gates.

The client canary (CONTRACT §11) plants markers in content, titles, names,
`kalem.yaml`, and the device name. They must never appear, in any encoding, in
HTTP traffic, WebSocket frames, logs, panics, keychain item names, the checkout
URL, or the report payload (`src-tauri/src/core/report.rs`).

## 5. Milestones E0 to E7 (PLAN §11.2)

| Step | Scope | Done when |
|---|---|---|
| E0 Groundwork ✓ (done 2026-10-31: commit gate green, incl. the Windows build and the no-AI/no-sync scans of the shipped installers) | `KalemSync` where needed, crate skeleton in `src-tauri/target`, `sync` feature with every optional dep in one step (`keyring` shared with `ai`), `Disk` hook | Gates green (`--fast`, the no-AI gate, the sans-IO and no-sync guards); generated TypeScript identical in all flavours |
| E1 Crypto ✓ (done 2026-10-31: commit gate green; contract v0.4 vectors re-copied 2026-11-01; K8's vectors re-copied at v0.6, v0.7, v0.8, v0.9, and v0.10) | Envelope, derivations, IDs, strength check | Verified: all vectors pass natively (14 suites: fold 40, skeleton 16, salt 8, argon2id 17, derive 9, recovery 27, ids 58, seal 21, open-fail 40, multipart 7, Wycheproof 315); the engine builds for wasm32 (a fast-gate check; the vectors run natively only — no wasm runner without new downloads); Argon2id 199 ms on desktop (debug build; budget 1 s, no rayon needed); the crypto skeptic's fixes landed the same day (zeroize, secret wiping, the client KDF ceiling, seal's own prefix, the shared meta check), then kalem-sync's rulings (CONTRACT v0.4: ceiling `m ≤ 256 MiB` / `t ≤ 10`, sealed meta is I-JSON with a strict reader, `v` the token `1` exactly, the top object at depth 1, `hist.parent` null-or-integer with the full rule, `hist.reason` an open set; plus the zxcvbn inputs login + `fold(login)` + "kalem" with a 256-character cap, per the 2026-10-31 ruling). Still open: the low-end-phone timing (needs hardware; mobile P4 records the Xiaomi 15T Pro's figure as a flagship one, `docs/mobile.md`). The Indonesian word list (10,000 common words from OpenSubtitles 2024 via OPUS / `@zxcvbn-ts/language-id` under ODC-BY-1.0, checked by `scripts/check-wordlist.ts`, documented in `docs/WORDLIST-SOURCES.md`, and credited in About › Sources, #39) is bundled in `crates/kalem-sync-crypto` |
| E2 Engine ✓ (done 2026-11-11: 66 commits; the gate's `cargo test (sync)` ~2 min) | Planner, scheduler, in-memory and `Dir` remotes, folder `Local`, bulk guard. Design: `docs/sync-e2.md` (files with a node id keyed by it, ARCHITECTURE §14 #62) | 3-device property test: every version survives somewhere; devices converge; no delete without a tombstone. Proven: 1177 engine tests; 139 sync-step tests; tier 1's full grid 2176 cells (1499 clean, 0 unconverged); tier 2 runs 16 seeds × 80 ops over real projects, alternating dialects. Still open: the known-issues fix list (`docs/sync-e2-known-issues.md`), owed before Sync ships |
| E3 Hosted client ✓ (done 2026-11-12: commits 0–7 and G plus the 3s–3d fix job; the gate's `cargo test (sync)` ~2 min; staging smoke green by hand on 2026-11-12, 8 of 8 steps in 14 requests, live included; the first run found the live upgrade's missing bearer token, fixed in commit 7) | Codec, exit door, live channel, accounts and auth, quota, parts. Design: `docs/sync-e3.md` | Proven: 551 sync-step tests; `remote_contract` and `remote_contract_faults` over the fake; the coverage floor 69/69 tests and 69/69 rows; the traffic canary; the ignored staging smoke (meta pin, object round trip, live connect + `changed` + 4002 + reconnect, self-cleaning). Still open: T-E3-4 (the Android compile check at P8); the load-side `AccountKey` bridge is E4's; the streaming job before P8 (`docs/mobile.md` §4.2) |
| E4 Desktop ✓ (2026-11-23). Commits 0, P, 1a–1c, 2a–2c, 3a–3b, 4a–4b, 5–7, plus the owed batches, L15, the hand-run fixes, and the v0.11–v0.12 pickups (B2, G1, G2, H). The span since 2026-11-13 covers 114 commits, including Android and other work. | Settings › Sync, status pill, conflict copies, sync-root warning, and one keychain seam for desktop and P8. [Design](sync-e4.md) · [Hand checklist](sync-e4-manual.md) | Proven: 1,031 Sync suite tests passed in 397 s, with the fake floor at 102/102 tests and 69/69 rows. In-process on Linux, B converges with no local folder, ask, or upload. The self-cleaning staging runs passed 13/13 on Windows in 195.5 s (206.9 s on the shared runner) and on Linux in 151.5 s. They covered sign-up, Keep both, download with no local copy, edits both ways, a clash, trash and restore, permanent deletion, sign-out, and cleanup. Windows hand checks covered browser sign-up, kit Save and Print, keychain relaunch, Merge by hand, the mass-delete pause, a different book, and the OneDrive warning. The WSLg hand run reached GNOME Keyring and kept sign-in on relaunch. The exit-door tests and D5.3 canary passed, with 38 canary negative controls. All 12 L4 invocations passed on case-folding NTFS. [Audit](sync-e4-audit.md) · [Run report](decisions/e4-7-close.md). Still open: the post-G2 offline and reconnect hand recheck (the worker replay passes, and the user decides if it suffices), Q-U23 (commit 6 Help and guide copy), H8c checkout by hand, and Q-U2 for Linux desktops without Secret Service. Background vaults, E7 Report log masking, the known-issues ship bar, T6 and exam 5, and streaming before P8 are also owed (app-side `zeroize` wrapping landed in `#38`). |
| E5 Own storage (DEFERRED 2026-11-20 until after launch, built only if writers ask: kalem-sync DECISIONS; the free path is the folder in Dropbox, OneDrive, or Syncthing) | S3, WebDAV, probe, fallback, backend script | Probe table filled in; fallback passes against a fake that ignores conditions |
| E6 Synced History ✓ (2026-12-01, L1–L6; `#1`–`#7`, `#9`, `#17`–`#19`). A-minus enabled unconditionally under `--features sync` (per-book opt-in); Thin deferred post-launch. | Hosted checkpoint uploads (`h/`, `b/`), manifests as heads, rollback witness floors, ArchiveMarker revalidation, durable `pub_id`, near-cap reserves, damaged-History keep-syncing + restart, Settings storage figures, and blinded project claim (`v0.15`). [Enablement & measured envelope](decisions/e6-l6-enablement.md) | Proven: L5 close (`4ec5f30f`: 976-cell VM grids 72/72 byte-identical, 512-case `HistoryProof` 0 findings, Windows NTFS 236/236, Staging Run 7 Win 22/22 & Linux 22/22, full `--release` gate 40/40) plus post-L5 blockers (`#2`–`#6`, `#9`, `#17`–`#19`), fresh post-Job-B cost/cap measurements ($0.0386/$0.0508/$0.0568 per month for 1/2/3 typical devices vs $0.18 fleet budget; 101.7–115.9 y bytes / 12.8–12.9 y slots on paid; 0 blob GETs on restart and second-device first full), and live staging HTTP probe on `sync-staging.kalem.ink` (`ce4dfc0`, v0.15: `426 client_too_old`, `426 update_required`, `429 history_reserve (bytes)` with foreground `201`/`200`). Production deploy and flipping `feature = "sync"` on in shipped builds are tracked in `#22` (awaiting `#11`–`#13` and user approval). |
| E7 Beta | Report masking, privacy strings, an alpha release | The user dogfoods it on two machines and the phone for a week (the phone from mobile P8) |

Mobile's P-steps fit between these (`docs/mobile.md` §6.1); none of E0–E7 waits on them.

E0's Cargo.toml change triggers the Windows and no-AI gates (about 15
minutes), so every dependency goes in at once.
The `sync` feature is temporary: off until launch, then on in both editions
(DECISIONS §Repos, refined 2026-10-30). There is never a third edition.
E3 needs H2 to H5, or at least the fake.

## 6. Before the network (E3)

**Decided 2026-10-31:** the user accepted every recommendation of both proposals (kalem-sync DECISIONS, "Cost guards
(2026-10-31)" and "Legal details (2026-10-31)"). The client's rules now live in CONTRACT v0.4: §6 "How clients handle
errors" is the governor's rulebook (one backoff per remote with ±20% jitter, reset per class; 8 requests a second, 4 of
them writes, bursts of at most 300, 20,000 per device per UTC day; sticky stops on 426, 401, and 402; no resend after
400, 411, 413, 416, or 428), §5 the live channel, §3.7 notices, and §3.6 the Account. DECISIONS (Clients) adds that on
desktop the projects that aren't open catch up in the background at low priority while Kalem runs. The two proposal
summaries below are kept as the reasons; where they differ from CONTRACT v0.4, the contract wins.

Cost guards (billing safety). If adopted, Kalem gets a governor at the exit
door from its first release: one gate for `http.rs` and `live.rs`, with one
backoff state per remote; sticky stops on 426, 401, and 402; no resend after
400, 411, 413, 416, or 428; at most 8 requests a second (4 writes), in bursts
of at most 300, and at most 20,000 requests per device per UTC day; one engine
per profile behind a lock; uploads only when blake3 differs from base; a
repetition detector that holds a file changing 3 rounds in a row with no
editor edit; an idle gate (0 requests after convergence, tested CRLF vs LF);
and staged rollouts (10% for a day). Decide before E3. Decides: the user.
E2 ✓ (2026-11-11): the governor backs off to 1 h with ±20% jitter, the repetition detector holds per file with no time release, and the idle pair makes 0 object ops (`docs/sync-e2.md` §§7–8).

Legal promises (notices, refunds, backups). The app fetches
`notices.json` (E3) and shows it (E4): signed-in hosted apps fetch on start,
every 24 hours, and on a new `rev`, through `http.rs`, with no token, version,
or cookie; banners for `change`, every-start display for `urgent`, a list in
Settings › Sync › Notices with both days; sign-up screens show current notices
first; checkout carries `codeUntil` in the fragment; the app renders `read_only`,
`held`, refund dates, and account notices from `/account` only. E4 ✓: E3
fetches the notices, and E4 shows them in the three notice lanes (3a-4, `28eec91`).

Other open checks, one line each:

- Device removal wording must say token access ends and the stolen disk keeps its files. E4 ✓: U-E4-1 decided 2026-11-12 and built in 3a.
- Partial refunds keep paid time, so the client renders dates from `/account` only: kalem-sync lead confirms.
- No sync error path may log a title, ID, or body through `core/report.rs`: kalem builder verifies. E2 ✓ (2026-11-11): the engine's own code holds to it (no `Debug` on secret types, counts-only logs, redacted sim reports, and tier 2 asserts no marker reaches the log: `docs/sync-e2.md` §§3, 5, 8.6). E4 ✓: the D5.3 canary covers the shared lines Sync reaches and its generated Report details ([audit](sync-e4-audit.md#3-d53-privacy-canary)). Full `report.rs` masking is E7.
- ARCH §12 M11 row ("server history out") is stale; DECISIONS Synced History wins: kalem builder fixes. E0 ✓ (2026-10-31): fixed — the row now follows DECISIONS (uploads from M11, display at M13) and points at this doc.
- PLAN's "Google Drive once alpha-2 adds it" is done; E0 only verifies `syncroot.rs`: kalem builder verifies. E0 ✓ (2026-10-31): verified — root markers, the streamed drive (`My Drive`, `Shared drives`, `Other computers`), the mirror names, and the alpha.2 regression test are all in `syncroot.rs`.
- Crate versions (`argon2`, `chacha20poly1305`, `zxcvbn`, `tungstenite` flags, `getrandom` major) need re-pinning at E1: kalem builder decides. E0 ✓ (2026-10-31): verified the plan's pins exist and pinned every E0 dependency exactly (`crates/kalem-sync-engine/Cargo.toml`, `src-tauri/Cargo.toml` › `sync`; see ARCHITECTURE §14 #51). E1 ✓ (2026-10-31): re-verified — every pin is still the latest on crates.io (`argon2` 0.6.0, `chacha20poly1305` 0.11.0, `zxcvbn` 3.1.1, `getrandom` 0.4.3, and the rest), so all stand. One new pin: `serde_json =1.0.154` for the envelope's meta check (same version the app ships; see ARCHITECTURE §14 #52). E1-fix (2026-10-31): the skeptic's review enables `zeroize` on `argon2` (no-default `alloc` + `zeroize`) and `chacha20poly1305`, and adds `serde` for the meta visitor (the app's own 1.0.229; see ARCHITECTURE §14 #53). E2 ✓ (2026-11-11): no new dependency (only the test-only `tomb-proof-for-tests` feature, in 6e).
- `.kalem/ai/` syncs, while `.kalem/recovery/` and `.kalem/kept/` stay excluded on both sides: kalem builder verifies. E2 ✓ (2026-11-11): the never-sync table applies to push and receive, with a table test against the contract's text (`docs/sync-e2.md` §6 R0).
- `_folder.yaml` clashes stay conflict-copy plus compare view for beta. E2's engine half ✓ (2026-11-11): a losing `_folder.yaml` is copied aside, then the winner is written over it (`docs/sync-e2.md` §6 R4). E4 ✓: U-E4-2 confirmed, and commit 4 added the compare view.
- Sync state under `<app data>/sync/` must be profile-aware like `KALEM_PROFILE`: kalem builder decides. E2 ✓ (2026-11-11): decided, `<app local data>/[profiles/<p>/]sync/<account>/<rpid>.json`, built at E4 (`docs/sync-e2.md` §3).
- Two profiles on one machine need two device tokens, with one engine per profile: kalem builder decides. E2's half ✓ (2026-11-11): one engine per vault, and one device ID per profile and account (`docs/sync-e2.md` §§2–3, R22); the tokens are E3's.
- Linux without Secret Service. E4 ✓: Q-U2 superseded the password prompt. Sync stays off with a keychain hint (`0534069`). Revisit before Sync ships on Linux.
- Text-first ordering near the cap (scenes, Codex, and project files first) lives in the E2 scheduler: kalem builder confirms. E2 ✓ (2026-11-11): the scheduler orders pushes by class (`docs/sync-e2.md` §7); the exact list is still open (T1), and the near-cap rule is E3's.
- A new trial starts empty with a new kit and a fresh upload. E4 ✓: U-E4-4 follows DECISIONS. Commit 3b added the re-bind sheet.

## 7. First milestone

Smallest useful slice: E0, E1, and the planner with in-memory and `Dir` remotes (steps 1–3). No network, no
Worker, no cloud, and no UI beyond test hooks. Steps 4–6 talk to a server (the local fake) and were held for the
user's calls on the two proposals in §6; those were decided on 2026-10-31, so they follow E2, with the governor of
CONTRACT v0.4 §6 built into the exit door (`http.rs`) from the start. E1 is done (2026-10-31); contract v0.4 (2026-11-01)
re-copied the vectors the same day.

1. E0 groundwork. Add the `sync` feature (default off), the engine skeleton,
`ConflictSource::KalemSync` with its stored-name arm and strings, ts-rs regen,
and the `Disk` hook. Check: `scripts/check-m1.sh --fast` green, the no-AI gate
green, `cargo tree` sans-IO gate green, and generated TS identical in all
flavours.
2. E1 crypto vs vectors. Build fold, skeleton, foldPath, salt, Argon2id,
derives, recovery key, oid, bid, envelope seal and open with all must-fail
cases, and multipart hashes. Check: all `contract/vectors/*.json` pass natively,
the engine builds for wasm32 (the vectors run natively only — no wasm runner
without new downloads), and Argon2id is timed (desktop under 1 s).
3. Planner plus in-memory and `Dir` remotes. Build `plan()`, the scheduler,
tombstones, stamps, the bulk guard, and the never-sync list behind the `Local`
trait. Check: the E2 3-device property test passes, and the idle pair (CRLF vs
LF) makes 0 requests.
4. Hosted auth vs fake. Build challenge, params (floor plus pinning), sign-up,
sign-in, devices, password, recover, `Kalem-Client` plus the 426 path, and
recovery kit data. Check: `contract/cases/auth/*` and `misc/*` replay green
from the Rust client against `fake/`.
5. Single-file roundtrip vs fake. Build put and get with conditions,
lost-response adoption (spool), 412 to conflict copy to re-put, tombstone
delete, `/changes` with cursor plus 410 relist, and quota, 402, and
download-budget surfacing. Check: `contract/cases/objects/*` and `plans/*`
green from Rust, with canary markers absent from traffic.
6. Desktop seam (thin). Build the `src-tauri/src/sync/` driver, status-line
data, one Settings › Sync placeholder, and the sync-root warning call. Check:
two-profile (`KALEM_PROFILE`) local test through `fake/`; an edit on A appears
on B, a clash opens the compare view, and `.kalem/conflicts/` sidecars are
correct.

Out of the slice: live socket plus reconnect, multipart ranges, own-storage
S3 and WebDAV plus probe (E5), synced-history upload and thin (E6),
notices and billing UI, and beta dogfood (E7).
