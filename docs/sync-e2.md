# Kalem Sync E2: the engine's design (planner, scheduler, Mem and Dir remotes, folder Local, bulk guard)

Status: agreed 2026-11-04 after seven review rounds; E2's plan of record. Keying files by their Kalem node id is
OPEN K8, agreed in principle with kalem-sync (CONTRACT v0.6, before E3). Commit 1 has landed (44c8de3, b0062cf).
The decision is ARCHITECTURE §14 #62; the E-steps are in `docs/sync.md`. Line references to Kalem's code are as of
4d565aa and drift; the summary keeps the review history.

**Summary**
1. **What this is.** Round 5's design, revised for its 16 open findings (2 major, 14 minor). All 16 are fixed. Two proposals were corrected against the code, and four needed more than their text; the changelog says how.
   - **The keying (round 4, unchanged).** A file that carries a Kalem node id lives at `f/<iid>`, a key derived from that id. Every other file lives at `f/<oid>`, the key derived from the folded path. A rename, a trash, a restore, a cross-folder move or a folder move is one If-Match write of `meta.path` at one key, which is the only atomic step the contract offers (C §4.4). Every tombstone is a delete, and final. There are no waiting tombstones, no `Moving` or `Homed` holds, no homes table and no `movedFrom`/`movedTo`.
   - **The server changes one constant.** Keys are opaque to it; `CONTRACT_VERSION` and its `/meta` case go to "0.6". CONTRACT gains `identKey`, `iid`, two meta fields (`ident`, `rule`), and a key id in History manifests (OPEN K8, v0.6, as sent).
2. **What changed in rounds 6 and 7:**
   - **Round 7** (verified review findings):
     - placement records clear on `Place`, equal adopt, replacement, or a writer move off their states (A-F3);
     - the opaque set derives from the entries plus `applying`, never stored (B-F1);
     - bulk and first-sync Asks return once per engine, and again after a reload (B-F2);
     - every Apply with a `Write`, `Rename`, or `Remove` records `applying`, new files included (B-F8).
   - **Round 6:**
     - **Files without a usable id sync** (major, ruling A).
       - A file with no readable `id:` line, whose frontmatter won't parse, whose body isn't UTF-8, or whose adoption keeps failing, syncs as plain bytes at `f/oid(path)` with `ident: null`, once it sits at no entry's path. It is an *opaque* file.
       - A broken file whose id line reads X, with no live entry for X, syncs at `f/iid(X)`.
       - A receiver keeps an opaque file plain: reconcile doesn't adopt it while its bytes are the ones received. So PLAN:118 holds as written. The one exception left is a copy of a synced file that reconcile can't re-ID (§10).
     - **Record before applying** (major, ruling C). `applying` is persisted before an Apply or a placement changes a tracked file. After a crash, a local state the engine made never reads as a writer's change. P1 and P3 count writer ops only.
     - **The receive check doesn't read the frontmatter parser** (ruling B). It checks the binding, the scope, and the lenient `id:` line. A key depends only on the scope and that line, so a parser change only moves files between held and syncing. A pinned corpus test catches any change in `ident_of`.
     - **Smaller fixes:**
       - a placement never beats a writer's move or delete;
       - a kept file reports the id reconcile kept;
       - every key change freezes its old key while the new file is held;
       - `sync_apply` keeps reconcile's previous scan in step with its renames and removes;
       - strays are persisted across restarts;
       - a rescan follows only a new candidate;
       - claims waiting behind held files are traced;
       - every push from a case-insensitive disk takes the vault's folder spelling;
       - two trashed folders with one name split instead of merging;
       - the hosted grace makes no extra call;
       - the new gate step gets `cargo test`'s inputs;
       - the vectors follow-up re-copies all ten files.
3. **Conditional mode only.** The `base` fallback and its liar fake stay out (E5), and so does the 410 pacing (E3).
   - The seams stay: `Caps.conditions`, `Stored { version: Option }` and `Current::Unknown`.
   - `Engine::new` refuses `Conditions::Ignored`.
   - E5 must redo the rules §6 R8 lists, because they treat a 2xx as proof that a write landed.
4. **The engine is a step machine.** `plan()` is pure. Apply is one ordered batch under the project lock, in `apply_now`'s order, recorded first, and no prefix of it leaves two live files with one ident.
5. **The proof** is a `sim` module:
   - 3 devices, two conditional dialects, faults, crashes and lost state;
   - an oracle for I1–I4, L1 and L2, four progress checks (P1–P4), and scans at cadence;
   - named scenarios crashed at every step;
   - the idle, hostile, loop, churn and shared-governor scenarios;
   - then tier 2 over real `Project`s.
6. **Seven commits on `main`**, each through the gate.
   - K8 is agreed in principle before commit 1, which adds `identKey`, `iid` and the meta fields.
   - The engine's `Cargo.toml` doesn't change. The only build path is `src-tauri/src/lib.rs`'s `mod sync`, in commit 7.
   - Commit 6 adds a commit-only gate step for the sync-feature tests, with `cargo test`'s inputs.
7. **Open items** are in §10: U1–U10 for the user, K1–K6 and K8 for kalem-sync, and T1–T4 for the builder. K8 is the contract change, given in full with its vectors, which must land before E3.

**Sources:**
- S = `kalem/docs/sync.md`.
- P = `kalem-sync/docs/PLAN.md`.
- C = `kalem-sync/docs/CONTRACT.md`, draft v0.10 (2026-11-12). v0.5 added `/meta`'s `checkout`; v0.6 the ident keys and the K answers (K8); v0.7 only the trial's third device (§6); v0.8 only the challenge link: POST /v1/challenge answers `url` on the host the request went to (staging's link names staging), and the app opens `url` as given and never builds it; v0.9 the hosted-client batch: quota refuses only a write that grows its key, a refused part voids its slot, `download_budget` carries `until`, `budget` carries `key` only with `file`, minted ids and cursors pin their charsets, the live upgrade takes bearer auth, and the §6 client rules land; v0.10 the signed-in recovery-kit remake (`POST /auth/recovery`) and `/meta`'s `checkoutUrl`. Every section cited here reads as in v0.6, except §6's trial device count, the challenge's `url`, and §4.4's quota and part rules.
- D = `kalem-sync/docs/DECISIONS.md`.
- A = `kalem/docs/ARCHITECTURE.md` §14.
- gate = `kalem/scripts/check-m1.sh`.

Where they differ, D wins over P, and C wins over S (S §6).

## 0. Invariants, gate facts, and rulings

| Invariant | How it holds by construction | How §8 checks it |
|---|---|---|
| **I1. Every version survives** | Local writes go only through `Write { expect }`, which is refused when the file isn't the base. `Cond` has no unconditional variant (C §4.4). Theirs becomes a copy, in a batch that runs before ours is pushed. A held file (repeating, unparseable or write-parked) never wins a clash, and it loses to a tombstone only after a copy. Placement only renames, and a fold merge copies the loser first. A file without an ident leaves its old key only after its new key's create is confirmed | Every marker a writer saved is found on some device, except the exact bytes a recorded writer act dropped (§8.3). P2 limits when a copy is enough |
| **I2. Convergence** | The rules are deterministic in (entries, `pending`, `applying`, strays, local view, remote view), plus the grace's clock. Stamps only rise per key. `layout()` is pure, so equal views give equal names and folder spellings. A clash ends in one write that descends from both sides, and a 412 is planned by the same rules. Every hold names a cause that ends (a grace ends by itself), or is a permanent hold with a notice. A fetched object stays in `pending` until it is adopted | After quiescence: devices and remote are equal, no two live objects share a name (L1), each folder has one spelling (L2), every hold traces to an injected cause, and nothing waits. P1–P4 check that the right side won |
| **I3. No delete without a tombstone** | `ApplyOp::Remove` needs a `TombProof` that only `plan()` builds, from an opened tombstone. Every tombstone is a delete. A file is replaced by a new file only when a null-`base` create follows a tomb in the key's chain. An outgoing vanish needs its file absent from two successive complete scans (R23) | The local op log is checked against the remote's write log by ancestry, and every tombstone traces to a writer act (§8.3) |
| **I4. One file per ident** | One key per ident: R1 refuses an object at the wrong key. One ident is one file: an untracked local holder of a synced ident joins that key (R5). A batch vacates a path before it enters any path of the same fold, and stashes a cycle. A crash's stash is restored by the next scan | Every Apply prefix, on every device, has at most one live file per ident. Open-time re-IDs by reconcile's own rule are U10 |
| **Idle** | A file uploads only if the (path, blake3) it would send differs at send time from what the remote holds (P §9.1.11). It downloads only if its version differs from the entry's and from the index's. Bytes pass through verbatim, and meta holds no clock | The idle pair counts every op (tier 1; tier 2 with a real CRLF project against an LF one) |

**Correctness rests on these, all persisted together or before they are needed:**
- the entries, `pending` (with each held object's kind), `applying`, the strays, and the cursor, in one state file. Entries keep their idents, and a tombstone entry keeps only the ident it ended;
- the stamp lease and the device floor;
- the parks and the pause;
- a complete local scan, meaning every listing in it succeeded;
- a complete remote view. That is a listing, or on hosted the entries, overlaid by `pending`, overlaid by the feed since the cursor.

All of these can be rebuilt:
- the dirty set and the timers;
- the resend, the holds and the doubts;
- the collision sightings that time the grace;
- the scan in which each unknown-ident file first appeared (the persisted strays date the ones seen before a restart);
- the remote index;
- the repetition counts and the vanish candidates;
- the scan cache;
- the opaque set (derived from the entries and `applying`, §5).

Crash safety comes down to one check: reload, re-GET `pending`, rescan, discount what `applying` recorded, and the same rules apply.

**Gate facts** (verified for round 3, and line numbers re-checked on `4d565aa`):
- **Build paths.** `BUILD_PATHS` (gate:118) holds `crates/kalem-sync-engine/Cargo.toml` and `src-tauri/src/lib.rs`. Changing either adds the Windows build and the no-AI gate (~15 min).
- **e2e reads no Rust.** The `playwright e2e` inputs say "No Rust runs" (gate:259).
- **What an engine change reruns** besides the cargo-side steps:
  - `no-AI dist` (commit-only) lists `crates/kalem-sync-engine` (gate:271-277).
  - `i18n lint` reads the engine's `src/lib.rs` (gate:233-238), so a new `pub mod` line reruns it.
  - `epubcheck` (commit-only) reads the compile fixtures that `cargo test` rewrites (gate:475-478). The EPUBs carry a timestamp, so it reruns with every `cargo test`.
  - e2e, burn-in, web build and bundle are REUSED.
- **`check-m1.sh` is in every step's inputs** (`$SELF`). Editing it reruns the whole gate once (~25 min).
- **What `cargo test` runs.** It is `cargo test`, then the engine with `--features vectors` (gate:1478-1485). `--features sync` is only clippied (gate:1465).
- **Ignored tests.** `timing tests` runs every `#[ignore]`d engine test (gate:1703). So a soak is switched on by an environment variable, never by `#[ignore]`.
- **Environment variables.** The gate refuses `PW_ALLOW_ONLY`, `KALEM_TIMING` and `INSTA_FORCE_*` (gate:327-339). `env_id` keys `KALEM_*` but refuses none of them (gate:419), so a sim variable must never narrow what the gate checks (§8.5).
- **The `sans-IO sync` grep** is `grep -rnE 'std::net|tokio|reqwest'` over the engine's `src/`, comments included (gate:1564).
  - Today the engine names none of `std::fs`, `std::thread`, `std::time`, `std::path`, `Instant`, `SystemTime`, `std::{`, `std::*`, `use std as`, `std::env`, the std streams or the print macros.
  - Its only hash collection is `envelope.rs:23`'s `HashSet`.
- **No new test files.** `autotests = false`, and the one `[[test]]` target is the vectors. So the property test lives in `src/`.
- **Step lists.** `--fast` runs `cargo test` (FAST_STEPS, gate:299). `COMMIT_ONLY_STEPS` is gate:303. The `--plan` lines name the commit and release steps by hand (gate:314-315).
- **Step inputs.** `inputs_of` gives an unknown step `.`, the whole tree (gate:152, :291), so it reruns on every docs-only change. `cargo test`'s arm is gate:179-184. The self-test's `st_same` lines and its "every known step maps to a proven set" check are gate:1204-1232. A step with no outputs hashes `-` (`files_id`, gate:489).

**App facts the rules rest on:**
- **Reconcile's completeness.** `reconcile::scan` marks a scan incomplete when:
  - a doc can't be read or parsed (`load_doc`, `reconcile.rs:394-426`, including "body is not valid UTF-8" at :431);
  - a `_folder.yaml` won't parse;
  - an adoption fails (:542).

  A failed directory listing fails the whole scan.
- **Reconcile keeps the last good version by path** (`reconcile.rs:401-411`).
  - After a rename, it skips a broken file.
  - An unparseable doc with no previous version at its path is skipped and never adopted (:400-404).
  - A kept doc keeps the front of its last good version, so its id is the one those bytes carried. It isn't adopted (:538).
- **Reconcile on open.** `Project::open` scans with no previous store (`project/mod.rs:393`). So `settle_ids` ranks the holders of a duplicated id by (held it in the previous scan, `path_key`), and gives the id to the first (`reconcile.rs:497-519`).
- **Reconcile in a session.**
  - A rescan passes the current store as the previous scan (`project/mod.rs:733`).
  - An id-less file at a path the previous scan held gets that id back (`reconcile.rs:529-536`).
  - A failed adoption leaves the node an in-memory id the file never gets (:538-543).
  - Binder ops relocate the store node before their rescan (`binder.rs:195`, `:241`; `trash.rs:64`, `:116`). `trash_remove` deletes the files, then rescans (`trash.rs:317-324`).
- **Ids.**
  - `ids::is_valid` accepts 1 to 64 of `[A-Za-z0-9_-]` (`project/ids.rs:33-43`).
  - New ids are 8 Crockford characters, starting with a letter (`:1-23`).
  - `settle_ids` keeps ids unique over everything reconcile walks: manuscript, trash, Codex and research.
  - A folder's id lives in its `_folder.yaml`.
  - `frontmatter::parse` is serde_saphyr over `Front` (`frontmatter.rs:29-39`, `format.rs:54-57`). So an `id:` can be spelled in YAML forms a line scan doesn't read: anchored, tagged, block, flow, or with escapes. `has_id_key` reads `id:`, `"id":`, and `'id':` line starts (`frontmatter.rs:110-114`).
  - Core already depends on blake3 (`src-tauri/Cargo.toml:55`).
- **Moves.**
  - `node_trash` and `node_restore` rename the file and edit `trashed_from` in one command, then rewrite the parent's `_folder.yaml` (`trash.rs:62-69`, `:113-121`).
  - A cross-folder move is one file move plus two `_folder.yaml` writes (`ARCHITECTURE.md:628`).
  - A title change renames nothing (`ARCHITECTURE.md:273`).
- **Names.** `unique_name` adds `-<n>`, and it compares names in NFC lower case against local siblings only (`naming.rs:65-79`). So `node_trash` picks a name unique in this device's `trash/` only (`trash.rs:53`).
- **Orders.** Reconcile appends a folder's unlisted files to its order, in memory (`ARCHITECTURE.md:268`). So a merged `_folder.yaml` drops no child.
- **`.kalem/`.** The watcher ignores it (`watch.rs:98-112`), and Kalem's own writes there notify the Kalem hook (`Disk::append`, `project/mod.rs:229-234`).
- **Directory case.**
  - A file rename is one `std::fs::rename` (`fs.rs:160`). On a case-insensitive disk it keeps an existing directory's spelling.
  - "Rename file to match title" compares names exactly (`binder.rs:226-238`), so on such a disk a case-only title change of a folder renames the directory itself.
- **The watcher runs reconcile.** `handle_project_events` sweeps conflict copies and rescans (`project/mod.rs:1280-1340`). `Inner::rescan` (:732) also runs after every binder mutation.
- **A dead hook can come back.** `Disk::subscribe` revives a hook that a panic dropped (`project/mod.rs:105-108`).

**Rulings** (§n is where each is applied):

| # | Question | Ruling | Why |
|---|---|---|---|
| R1 | Where the sim lives | `pub mod sim` with `#[doc(hidden)]`. Tier-1 tests live in `src/sim/tests.rs` under `#[cfg(test)]` (§8) | Tier 2 reuses the world and the oracle. A dev-dependency with a feature would put the engine in the graph that `no-sync deps` reads |
| R2 | serde derive or hand JSON | Hand JSON over `serde_json::Value` (§3) | No engine `Cargo.toml` change, so commits 1–5 pay no build steps |
| R3 | Local seam shape | One ordered data `ApplyBatch`, with a `TombProof` inside each `Remove` (§5) | It follows `apply_now` (`project/apply.rs:81`), works for async browser storage, and makes every step boundary a crash point |
| R4 | Hook shape | Two subscribers of today's `DiskHook` type: Kalem's own, and under `cfg(sync)` an external one. A write Kalem makes while reacting (R26) goes to the external one. The engine gets `Changed { path, by: Kalem \| Other }`. `sync_apply`'s own writes call neither (§5) | The repetition detector must tell a command's write from another program's (P §9.1.11) |
| R5 | Events after Apply | `Inner::external_changed` is `handle_fs_events`' body, revisions included, with three differences: no canonicalisation, the SelfWrites filter off, and sync's own paths never fed to the external subscriber (§5) | `handle_fs_events` calls `revision_events` outside `handle_project_events` (`project/mod.rs:1265-1278`), and `.kalem/revisions/` syncs |
| R6 | Persisted in-flight record | No for writes. A write whose reply was lost keeps its sealed bytes, stamp and blake3 in memory (the *resend*). After a crash, our write is recognised by its stamp or its hash (§6, the 412 path).<br>Local applies are recorded: `applying` is persisted before each (§6 R2) | C §9; S §2's clash step 2. OPEN K2. A local state the engine made must never read as a writer's change after a crash |
| R7 | Fallback | **E5.** `Engine::new` refuses `Conditions::Ignored` | S §5's E5 row |
| R8 | Descent | R descends from S when R.stamp > S.stamp and `base` is null or ≥ S.stamp. This proves descent only while the backend honours conditions. Anything else is a *doubt* (§6 R1) | Chains are linear (C §4.4). A lying backend is E5's and E6's |
| R9 | A stamp older than the entry's | A doubt: no apply and no push. If a fetch ≥ 60 s later still shows it (on hosted, one GET armed at +60 s), it is treated as a write concurrent with our entry. A doubt a 412 proved stale never escalates | It keeps every version on any storage, and a known-stale read never costs a PUT |
| R10 | **Keys** | A file whose `ident_of` gives `Id(X)` or `Unparseable { ident: Some(X) }` lives at `f/iid(X)`. Every other file lives at `f/oid(path)`. That includes an in-scope file with no usable id at no entry's path: it syncs as plain bytes with `ident: null` (an *opaque* file, R5). A copy holding an ident another file holds has no key (R0).<br>A file at `f/iid` keeps its key across renames, while one at `f/oid` changes key whenever its fold changes.<br>A rename of a file with an ident is one If-Match write of `meta.path`. A rename of a file without one is a create at the new key, then a vanish (R4). Names and folder spellings across keys are settled by `layout()` (R4) | Each key keeps only its newest object (C §4.5), so a move across keys has no atomic step, while a write at one key has one (C §4.4). Keys are opaque to the server (C §4.1). OPEN K8. Everything but the never-sync list syncs (`PLAN.md:118`, S:143) |
| R11 | Backoff in E2 | C §6's backoff only: one per remote, shared by its engines, reads and writes separate, max(Retry-After, 2 s) doubling to **1 h**, ±20%. A write fault with no rule of its own backs off writes. The per-class split and Retry's reset are provisional (K6) | C §6; P §5 |
| R12 | E3/E5/E6 in E2 | None of these is in E2: `Upload*`, ranges, `Delete`, the spool, the runner, the pace, the edge rule, sticky stops, budget scopes, hash mismatch, quota stops, text-first near a 507, 410 pacing, the fallback, or the liar fake. They arrive later, as new variants of the same enums | P §11.2 puts the governor in E3, and S §7 builds it into `http.rs` |
| R13 | Engine thread, state file I/O, profile lock | E4. E2 owns the JSON formats and decides the paths (§3) | E2's scope (S §5) has no driver loop |
| R14 | Checkpoint reason | Reuse `before_apply` (`model.rs:570`, C §8.4) | No ts-rs or i18n change. OPEN U5 |
| R15 | ARCH entry | **#62** | #61 is the Android plan (2026-11-04, `ARCHITECTURE.md:2462`). Re-checked at commit 7: #62 is right |
| R16 | Idents | One pure function in core, beside reconcile: `ident_of(path, bytes) -> IdentOf`, where `IdentOf` is `Out \| Id(Ident) \| NoId \| Unparseable { ident: Option<Ident> }`, plus `in_scope(path)` and `id_line(bytes)`, the lenient scan of the `id:` line. The scope is reconcile's: its walks, extensions and skips. `ident_of` returns:<br>- `Id(X)` when reconcile would accept the file with id X and `id_line` reads X;<br>- `NoId` when reconcile reads it and neither gives an id;<br>- `Unparseable { ident: id_line }` where reconcile's read fails, or where the parsed id isn't what `id_line` reads;<br>- `Out` outside the scope.<br>So a key depends only on `in_scope` and `id_line`. The parser decides only whether a file at an `f/iid` key is held.<br>They are passed as `Config.ident`, `Config.scope`, and `Config.id_line`, with the rule's version `Config.rule` (1).<br>A core test asserts that `ident_of` matches the DocStore after every scan. A pinned corpus test fails on any change to what it returns (§5).<br>A change to `in_scope` or `id_line` bumps `rule` (T4). Both bind every Kalem client, so they use no core-only code and can move into the engine before a web client | A broken file must keep its key, so that its rename can't read as a delete. A receiver on another parser version reads the same key, and differs only in what it holds (ruling B) |
| R17 | Repetition detector | Per file. The third change in a row to a file whose origins are only `Other` is held instead of pushed. A command's write or Retry releases it; nothing else does (§7). OPEN U3 | P §9.1.11 (`PLAN.md:1057`): "is held". A time release restarted a permanent normaliser's bounce every hour |
| R18 | `base` convention | `base` is null for every create, including a create over a tombstone. An edit (of bytes or path) or a tombstone carries the stamp it replaced. An edit that beats a tombstone, and a tombstone over a tombstone, carry that tombstone's stamp | C §8.4: "null for a new file". OPEN K4 |
| R19 | Names | One portable `path_ok()`, used on push and on receive (§6 R0). A local file that fails it, or is shadowed, freezes its key | A name no receiver can place would be held for ever on every receiver. A rename to one sends nothing. OPEN U8 |
| R20 | Not adopted yet | `pending` (key → version, plus `NeedsUpdate { app }` or `Unopenable` for a held object, or `Frozen` for a version a frozen key can't take while its held name stands, R19, or `Unparseable` for a version owed to a key held `Unparseable`, S472) is persisted with the cursor. The in-memory index holds the opened objects. After a restart, each pending key is fetched again by GET before planning. The exceptions:<br>- read-parked keys;<br>- `NeedsUpdate` keys under the same app version;<br>- `Unopenable` keys until Retry or a new version | The feed never resends what its cursor passed (C §4.5). A held object must not be downloaded at every launch |
| R21 | Parks | `parked` ((key, lane) → `Park { status, max, app }`), for `f/` and `b/` keys, is persisted.<br>**A write park** blocks every PUT of that key, whatever the bytes. A pointer whose blob key is write-parked waits under the blob's notice. The park releases for one try:<br>- when the key's next sealed object fits `max` (413);<br>- when `Config.object_max` rises above the park's stored `max`;<br>- when `Config.app_version` changes (400, 411, 428).<br>A `b/` key always has one size, so its 413 releases only by the last two.<br>**A read park** blocks every GET until the app version changes.<br>**A refused `List` or `Changes`** pauses the vault's reads (`Pause::NoResend`) until an update.<br>Retry never clears a park, and `LoseState` is the one allowed resend. Each park raises a problem-report notice. The release rules are provisional (K6(g)).<br>**Over the known max.** A push whose sealed object (the `b/` blob for a blob-form file, else the sealed `f/` object) is larger than a known `Config.object_max` parks as that 413 would, with no PUT: same park, notice and releases. Raw length never decides it, since a file can seal smaller. A claim cycle seals and size-checks every member before its first claim goes, and one member over the max holds the whole cycle (Q7) | C §6: "never sent again for that object". The refused object is the blob, not the file. A value that isn't above the refused `max` can't make the object fit |
| R22 | Stamps after lost state | A device file per (profile, account) holds `{device, floor}`, with floor ≥ every vault's lease. A new or lost vault state starts counting above the floor | C §7 has one device ID per install and account |
| R23 | Vanish | A vanish needs the file absent from two successive scans whose listings all succeeded (except a proven self-adoption, R4: reconcile adopted the old entry's own file in place, so it tombs at once): no local file of that key (for an oid key, no out-of-scope or opaque file at its fold). R4's waits and freezes for key changes, and R5's bounded deferral for unknown idents, both apply. A file that can't be read or parsed counts as present | A walk under brief locks isn't atomic against a move, and one broken file must not block every delete |
| R24 | First sync's "Keep both" | The synced copy stays live, and stays deleted where the vault deleted it. This copy's differing files become conflict copies (OPEN U9) | It never rolls the vault back after lost state, deletes included |
| R25 | A 412 | **On an `f/` key**, a 412 is a fetch of that key. Adopt our write if it landed. Otherwise GET the key (unless the 412's current is our entry), open it, put it in the remote view, and plan the key again.<br>The GET is *stale* only when it shows the version our If-Match named, or doesn't descend from the base we rebased on. Then it is a doubt and sends no PUT.<br>One 412 re-plan per key per fetch.<br>**On a `b/` key**, a 412 means the blob is already there (C §7), so there is no GET | Judging staleness by version inequality stalled a key behind a newer write. A blob GET costs at least 1 MiB of the read budget |
| R26 | Origins | `Kalem`: a write a command makes.<br>`Other`: a path the watcher reports, every write Kalem makes while reacting, and a scan-found change under a path the watcher ignores (`.kalem/`), except in the catch-up scan after a HookDead.<br>`Unknown`: any other change only a scan found (§5) | An automatic write in reaction to another program inherits its cause. Kalem's own `.kalem/` writes notify the Kalem hook, so a change there that no hook reported comes from another program |
| R27 | Newer formats | Each of these is held as `NeedsUpdate` ("Update Kalem"):<br>- an envelope version byte above 1 (byte 4 of the plaintext header, read before opening);<br>- a meta `v` that is a digits-only integer above 1 (the envelope refuses it as `MetaV` with `newer` set, C §8.4 v0.6);<br>- an unknown `kind`;<br>- a `rule` above `Config.rule`.<br>It is never applied or overwritten, and is read again after an app update. Any other refusal, byte 0 and a bad `meta.v` included, is `Unopenable`. Unknown meta fields are ignored | C §1: "One above the reader's means 'Update Kalem'; 0, or any other unknown value that isn't above it, is refused as damaged" (K4, answered in v0.6). C §11 item 9 lists the `meta.v` spellings among the strict-meta refusals. A higher `rule` is a later Kalem's ident scope, not damage |

## 1. Module layout

`crates/kalem-sync-engine/src/`:

```
model.rs      DeviceId (5 bytes; 8 b32 chars), Stamp, Key (f/<26> | b/<26>), Version, Cursor, B3, Millis, Ident, IdentOf, Origin, Class, Lane
paths.rs      never-sync table (C §7), path_ok(), fold groups (fold_path), folder spellings, free_name(), Class
meta.rs       file / tomb / blob / project: builders + strict per-kind readers (C §8.3–8.4), the ident and rule binding; Refusal::{Invalid, Newer}
vault.rs      VaultKeys {rpid, content, name, blob, ident}; key_of(path, &IdentOf); seal/open per purpose; Sealed (private ctor)
state.rs      SyncState and DeviceState, hand-written JSON format 1 (unknown format refused; unknown fields ignored)
remote.rs     RemoteOp, Cond, Listed, Current, Reply, Body, Fault, Caps, trait RemoteExec
remote/mem.rs VaultModel (reference semantics) + MemRemote (2 dialects, fault knobs, write log)
local.rs      LocalOp/LocalReply, LocalView, ApplyBatch/ApplyOp, Expect, TombProof, LocalEvent, Hint
plan.rs       plan(): pure rules (§6): the remote view, layout() with spellings, the grace and placement, two-field R5, sender order, the 412 path, batch order, unstashing, bulk guard, first sync
engine.rs     Engine: the round as a step machine, read and write lanes, the resend, parks, persist points, drive()
sched.rs      push timers, hints (C §5's 1.2 s rule), classes, per-file repetition by origin, next_wake
gov.rs        Governor: one per remote; reads/writes backoff (C §6). E3 adds scopes, stops, edge, pace
sim/          pub, #[doc(hidden)]: SplitMix64, MemLocal, World, Op, Oracle, shrinker, redacting reports; tests.rs #[cfg(test)]
```

**Changes to existing files:**
- **`crypto/derive.rs`** gains `ident_key(pk)`, beside `name_key` (:122-126).
- **`crypto/secret.rs`** gains `IdentKey`, through its `secret!` macro.
- **`crypto/ids.rs`** gains `iid(&IdentKey, &str)`, beside `oid` (:14-17). It hashes the ident's UTF-8 bytes with no folding.
- **`crypto/envelope.rs`**: its two `HashSet`s become `BTreeSet`s (:23, used at :483 and :603 only to find duplicate meta keys).
- **`crypto/encoding.rs`** gains base64url without padding, for meta's `blake3`.
- **`tests/contract_vectors.rs`** follows K8's vectors when they land (§9).
- **`hist.rs`** is unchanged. It checks only `parent`/`full` and `reason`; the manifest payload is E6's.
- **The stub doc in `remote.rs`** says that `Dir` lives in the driver.

**Rules for engine sources** (commit 6's grep enforces them, §9):
- No `std::fs`, `std::thread`, `std::net`, `std::time`, `std::process` or `std::path`.
- No `std::io::{stdin, stdout, stderr}`, and none of `print!`, `println!`, `eprint!`, `eprintln!` or `dbg!`. Engine paths are `String`s, and nothing may print a path or content.
- No `Instant`, `SystemTime` or `UNIX_EPOCH`.
- No `HashMap`, `HashSet` or `RandomState`. Only `BTreeMap` and `BTreeSet`.
- No `std::{…}` brace imports, no glob and no alias. `std::env` is allowed only under `src/sim/`, for the seed variables.
- Time arrives as `Millis`, and jitter comes from an injected RNG.
- No crate names in comments.

**The app side:**
- `src-tauri/src/core/project/`:
  - **Outside the feature:** the `Inner::external_changed` split, as a pure refactor. The existing watcher tests prove no behaviour change.
  - **Under `cfg(sync)`:**
    - `Disk::subscribe_external`, a quiet flag for `sync_apply`'s batch, and a `reacting` depth (§5);
    - `syncapply.rs`, with core-native types only (the driver maps engine types to them):
      - `ident_of` with `in_scope` and the lenient id-line scan (`id_line`), and the pinned corpus;
      - `sync_scan`, with kept ids and the stash listing;
      - `sync_read`, `sync_apply` (with store relocation) and `disk_subscribe`;
      - the opaque set in `Inner`, the adoption hold in `settle_ids`, and `Project::open_seeded`'s seed for it (§5);
      - `conflicts::put_copy` and the generalised `Keep`;
      - the pruning of emptied directories.
  - **`core::log`** gains a `cfg(test)` capture buffer.
- `src-tauri/src/sync/` (cfg `sync`): `mod.rs`, `local.rs` (`FolderLocal`), `dir.rs` (`DirRemote`, which uses `std::fs`) and `tests.rs` (tier 2).
- **Not in E2:** `http.rs`, `live.rs`, `keys.rs`, `store.rs`, the engine thread, commands and UI.

## 2. The sans-IO shape

`plan()` is pure and property-tested. A round still needs follow-ups that a pure function can't express:
- paging;
- a GET after a 412;
- the blob behind a pointer;
- re-opening `pending`;
- persisting `applying` before an Apply, and persisting before a push;
- a claim sent after the pushes it waits on;
- an ident-less vanish sent after its create;
- the grace's re-check.

`Engine` sequences them, one effect at a time:

```rust
impl Engine {
    pub fn new(state: SyncState, floor: u64, keys: VaultKeys, bind: Binding, caps: Caps, cfg: Config)
        -> Result<Engine, Refused>;                          // Refused::ConditionsIgnored until E5
    pub fn event(&mut self, now: Millis, ev: Event);         // Local(LocalEvent) | Hint(Hint) | RemoteMoved | Answer(AskId, Choice)
    pub fn poll(&mut self, now: Millis, gov: &Governor, rng: &mut dyn FnMut() -> u64) -> Step; // only work gov admits now
    pub fn finish(&mut self, now: Millis, done: Done);     // answers the one effect poll returned
    pub fn state(&self) -> &SyncState;  pub fn status(&self) -> Status;
}
pub enum Step { Io(Io), Persist { state: Vec<u8>, floor: u64 }, Ask(Ask), Wait(Option<Millis>) }
pub enum Io   { Local(LocalOp), Remote(RemoteOp) }
pub enum Done { Local(Result<LocalReply, LocalError>), Remote(Result<Reply, Fault>), Persisted(Result<(), PersistFailed>) }
pub fn drive(e: &mut Engine, now: Millis, l: &mut dyn Local, r: &mut dyn RemoteExec, gov: &mut Governor,
             persist: &mut dyn FnMut(&[u8], u64) -> Result<(), PersistFailed>,
             rng: &mut dyn FnMut() -> u64) -> Step;        // runs to Wait or Ask
```

`Config` holds:
- `ident`, `scope`, `id_line`, and `rule` (R16);
- the blob threshold (1 MiB; lower in the sim);
- the bulk limits;
- `app_version`;
- `object_max: Option<u64>`.
  - E3 fills it from `/account`'s `limits.objectMax` and from each live `account` message. That is the account's own row (C §3.6), not one of `/meta`'s two.
  - Own storage leaves it `None`.

**How a round runs:**
- **Two lanes, no held slot.**
  - Remote work sits in a reads lane (`List`, `Changes`, `Get`) and a writes lane (`Put`).
  - `poll` asks `gov.admits(now, &op)` and returns the next effect of a lane the governor admits now. If none is admitted, it returns local work, or `Wait(the earliest time a lane opens)`.
  - An op the governor refuses is never returned, so it holds nothing.
- **One effect at a time, with no op id.**
- **Every reply or fault goes to the governor** through `gov.report`, then to `finish`.
- **A relist stays owed until a complete view commits.** An expired cursor sends a List with a Changes overlay. An incomplete or failed attempt keeps the obligation. History gaps and inventory overflow can also request a complete inventory.
- **An epoch hold invalidates cached object and blob proofs and stops the active History walk.** Retry reconciles the new epoch with a full view. A known stale multipart upload stays queued for abort. Hosted History schedules a sweep of unreferenced segments at launch.
- **The server door (I-server-door, E6 L5).** A version the service sends is built by `Version::from_wire` (1 to 64 visible ASCII characters other than `"`) at every ingress: a GET's and a range's ETag (a 304 is unusable), listing and feed rows, gone entries, write receipts and a 412's `current`. Anything else is refused like a missing field, and a bad `current` reads as unknown. The saved image reads versions with no bound, so it is never stricter than the door. A write receipt counts only when it states the write that was sent: `Reply::Stored` carries the receipt's key, hash, size and part count, and `judge_write_receipt` compares them with the outstanding write before any completion reads them, for live writes and both History creates. A receipt that names another key or other bytes, or is not the shape, is an unusable response: the write's outcome is unknown, so live sync resends the same bytes (the 412 adopts the landed version by its hash) and History reads the key. It is never `Refused`, which History holds as a conflict. The reply is judged once, before the governor hears it (I-judge-once, E6 L5 A7 commit 4): every drive path reports the judged result and lands the same one, so a lying receipt reaches the governor as the failure it is, and the read-back and the free same-tip resend after it wait out the failure's backoff (at least 1.6 s with jitter); before, the governor heard the raw `Stored` as a success, cleared the backoff, and both went again at the 250 ms pace. A cancelled request stays neutral: the caller stopped it on purpose.
- **A blob is proven by computation, never by a stored flag (I-blob-proof, E6 L5).** `blob_proven(bid, use)` holds while the server states a tuple (version and sealed hash) for the blob now, in this session and epoch, and this device's own bytes proved exactly that tuple. The bytes are the ledger: a `ByteProof` from a read that opened the bytes the request expected, or from a write whose receipt states exactly the sent bytes, or whose 412 descriptor echoes them after a send of that exact seal got no usable reply (every seal starts with a random nonce, so an echo of a first send is only a direct statement, and one GET reads it), kept across an epoch change. The statements follow B2's rules: a hashless row says nothing and takes no part in a comparison; before the session's first complete listing a row can only dispute; every reply that names a blob is observed the moment it arrives, before any routing (rule 3′, E6 L5 A5): what removes or disputes applies then (a gone entry, a 404, any hashed row or body whose tuple differs from the held statement, from this device's bytes when none is held, or from an earlier row of the same fetch), and only what adds waits for the fetch's end, so a gone entry or a dispute survives a fetch that later restarts or is abandoned, and a GET at another version than the listing still states its tuple; a gone entry removes the statement and the bytes; a complete listing drops what it did not show; a second, different hashed tuple, or two different hashed rows for one blob in one fetch, disputes the blob until bytes settle it, whether or not a statement is held (with none, the other tuple is this device's bytes); a direct read is a statement too, whatever its version: a blob GET's 404 is a gone entry, a whole body states its version and the hash it hashes to, and a range its version and stated hash, whether or not the bytes then open. History's dependency scan, the archive row size, the live pointer push, the live 412 shortcut and the blob cache all ask it. Since E6 L5 A7 commit 5 all of this evidence (a page's rows, second rows and gone entries, a GET's answer, a refused create's descriptor) is taken at one door, first, for every reply the engine lands (I-blob-door), so a reply that a completion then rejects or returns early from still states what it states: a first listing page from the hosted service with no cursor, which the fetch rejects and asks again, used to state nothing. What adds a statement, moves the cursor or sets the anchor still waits for the page to be valid.
- **The History proof promise (E6 L5, ruling (a) on H1).** No checkpoint names a blob unless this vault's device, within the last 30 days, opened those sealed bytes under the vault key or sent them and was told they were stored, and the server's current statement of the blob agrees with that proof's (version, hash). The version is the server's label: it is checked against every later statement, never authenticated. Stated limits: a server that swaps or drops bytes after a proof, or that acknowledges a write it did not keep, while stating the same tuple (bounded by 30 days: an aged proof is read again, and a 404 re-creates); the writer's own clock skew.
- **The sim publishes (E6 L5 §4).** The hosted-only `HistoryProof` mix checkpoints every device's own files under the proof faults (a misstated hash, a replayed row, a silent delete with or without a replay, swapped bytes, one blob twice in a feed page, a lying receipt, a contradicting 412, 64-character versions), with crashes, lost state, retries, epoch changes, lost replies, and whole days (a receipt for a write the remote then dropped, and a restore of the vault to a snapshot, are parked until triaged: pinned, not drawn). Its oracle reads only the world's own truth ledger: at every stored append, each blob the whole materialized cut names has either the writer's own bytes from an event of that session or a vouched chain through an earlier matching archive marker in the same epoch back to true bytes of the tuple the remote last stated to the writer in that session and epoch, under 30 days old plus skew slack (HP-promise; an undecodable append or a missing base is a finding); every non-empty append in a proof epoch carries an archive marker whose independently computed BLAKE3 digest matches the stated tuples and whose `proved_at` is no younger than the writer's wall or any named blob's true proof (HP-marker); every vouched blob has a complete inventory view finished in that session and epoch before the append (HP-anchor); two different tuples in the session and epoch need the writer's own bytes of the named tuple after the later one (HP-dispute); every saved image writes back the same bytes (HP-image); no blob read is conditional and a session lists at most once per epoch (HP-request); restart with a marked own head and peer marker vouching publish with zero blob requests (HP-cost); and at quiescence with the faults cleared no device holds History for a proof reason, and History on or off leaves the same live outcome record: convergence, every device's live files, the remote's live files and the live checks (HP-live, in the exam too). True bytes are only those the sim's own decoder opens, at the protocol hash, whole, uploaded or assembled from ranges. A Conflict hold that follows swapped bytes of the blob History reads is the stated limit and is counted apart; an uncovered cut is no excuse since the L5 stall fix (a cut the floors outgrew is restaged), so a hold that also left the cut uncovered is HP-live, and so is an uncovered cut with no hold or any hold but `Capacity`, `Reserve` or `ClosedInterval` (the L5 A4 job). An echoed 412 after the device's own lost send is the stated limit (S725); a receipt's version lie is inside the promise, since the version is a label (S726, counted).
- **A version saved during a live write still publishes (E6 L5 stall).** A cut's witnesses are the floors at staging, so any later floor rise (an own write's receipt, a received write, another device's History head) leaves the staged cut uncovered. That is never a hold: the same checkpoint is staged again under a new key above the tip and the staged key, with today's floors as its witnesses, keeping its OID, name, time, reason and archived bytes (the text the writer saw, not newer live text). When this session never sent the old append it restages at once with no request; otherwise the exact key is read first, and a landed copy is recorded instead. An uncovered cut with the same tip spends no CAS retry, so a writer who keeps typing never runs out. On staging, 4 of 9 named versions had stalled here for the whole session. The restage keeps the plan the version was staged under: since E6 L5 A5 (Astra M3) it is saved in the intent, so a restart restages under it too; an intent saved before that guesses from the coverage's plaintext file limit, which is exact for both contract plans. Pinned since E6 L5 A7 commit 7: a paid full whose seal is between the trial and paid allowances restages after a restart and publishes with no Preflight hold (the old guess held it).
- **A pending version moves as soon as its next step can run (E6 L5 A7 commit 0, staging r3).** The worker's History replay stages a version, supplies its dependencies' bytes and confirms it; the engine sends the requests. Staging r3's second book sat at one pending upload for four minutes on an honest server: each History create moved the vault's cursor, the live channel said `changed`, and its hint was pending when the replay asked for the next dependency, so the replay slept its 60 s probe while the engine, waiting on the worker, armed no wake of its own; the confirmation then waited for another probe. Now one decision (`next_publish`) says what a publish turn does, and the worker reads it every loop: the moment it turns from nothing to something the replay runs (I-History-wake). The probe is only the fallback for a turn that had work and could not do it. History requests now log their start and reply status, never a key or title; since E6 L5 A8 commit 5 (Opus L5, Astra L2) the line is written after the engine's own checks, so it also names the fault the engine took (a reply with no epoch header is unusable, whatever its status said), and an answer cut off in transit says "response incomplete", not "no reply". Since A8 fix 4 (Astra L1, Opus F3) it is written after the engine's judgment too: a `201` whose receipt names other bytes, or a `507 quota_vaults` on a History request, logs the unusable response the engine took, not the bare status. A version the engine already confirmed leaves the queue with no signing key (E6 L5 A7 fix 2, Astra M1): after a restart with the keychain unavailable it used to stay queued, showing a pending upload, because the publish turn asked for the key before it looked at the confirmation. Nor does it wait for live sync to go quiet: a writer typing continuously never sees a pending upload that is already online (A8 commit 4, pinned since A8 fix 6 with live work held due for ten minutes). It needs no account view or quiet live sync either (E6 L5 A8 commit 4, Astra M1 of the A7 fix round): after a cold restart before any account refresh, or while live work kept coming, a version the engine had already confirmed stayed queued; now one decision says whether a publish turn can run, the confirmation needs only the opened book, and only staging waits for the account's limits and a quiet moment. A version restaged because a dependency could not be created whole stages on the next turn instead of after the 60 s probe, and a dependency whose bytes cannot be read is tried again at the probe, not at every live round (Opus L3, L4). A dependency whose bytes could not be read is tried again one probe later, never at every edge (A8 commit 4), and that probe follows no clock that can jump (A8 fix 3, Opus F2): a clock that goes back (an NTP correction, or a user fixing a clock that ran ahead) ends the wait instead of stretching it by the step, and a new local checkpoint ends it too. Both are pinned in the two-profile world since A8 fix 2 commit 4 (Astra's fix-3 ruling), by counting the replay's reads of the repository: a live edit inside the probe reads nothing again, a later checkpoint does at once, and a version restaged because a dependency grew past the account's object max publishes before the probe.
- **A read that does not prove makes the version wait, never hold (E6 L5 A3, the ruling on the second hold class).** When a History dependency's GET answers bytes that do not open under the vault key, or are not the content the cut row expects, B2 rule 6 records the served tuple as the server's statement, and the version waits: that key is not read again until a live round settles after the failed read (an edit's push, a hint's fetch, or the 10-minute scan), then one GET reads it. "After" is a count of settled rounds, never a clock reading (E6 L5 A5, Astra M2), so a device clock that goes back or stands still cannot extend the wait. With an honest server the bytes then open and the version publishes on its own; while a server keeps serving bytes that do not open, the cost is one read per settled round, and the version never publishes (nothing is named without proof). Live sync never waits on it. It was a sticky Conflict for the whole session (the exam: 63 sets, HP-live in 28 of 128 seeds once the uncovered-cut excuse was gone, every one a seed with swapped bytes). Replacing the server's copy from this device's own bytes was not chosen: it needs a new History write class (an If-Match overwrite of a blob live sync shares) and a held content source; holding with a notice was not chosen: it sticks for the session after the server is honest again.
- **A late first append is recognized, not published twice (E6 L5 A5, Astra M1 and Opus L3).** An append whose reply was lost may still be in flight on the server when its exact read answers 404. If a floor rose meanwhile, the same checkpoint is restaged under a new key and transaction; the replacement now remembers the superseded key and transaction in the saved intent (only while it is restaged at the same tip, at most eight, oldest first). When the old append commits after all, the replacement fails on its tip, and the own tip is then that superseded key: its authenticated manifest carries the remembered transaction, so it is recorded as this version's publication and nothing is sent again, across a restart too. An intent saved before the list existed decodes with none. The second route to the same duplicate (Opus L2) is closed too: while a lost append's exact key is unresolved, History asks the worker for no dependency's bytes and takes none, so no restage can drop an outbox whose append may have landed. The list survives M7's drop too (E6 L5 A7 commit 6): when a dependency is gone and its create cannot fit a single PUT, the intent goes and the checkpoint stages again, and the superseded keys and transactions are saved with the drop and taken by that staging, so a crash between the two saves loses none; if one of them landed meanwhile and is the own tip, the staging goes at the tip they were sent at and its read-back recognizes the landed append, with no append sent. A saved list longer than eight (a later build's) decodes to its newest eight instead of making the state unreadable. The send itself is remembered whenever it may have gone out, not only while its exact read says absent (E6 L5 A7 fix 1, Astra H1): with the tip and floors unchanged, an absent answer is followed by a free retry that makes the append ready again, and if a dependency then forced M7's drop before the resend, the drop used to forget the sent append, so a late commit could publish the version twice. A resumed outbox counts as possibly sent. A saved carry or plan this build cannot read (malformed, or a later build's shape) reads as absent instead of making the book's state unreadable (A7 fix 4, Opus L2): at worst one checkpoint is published twice, and no version is lost. The same holds since E6 L5 A8 commit 7 for the saved version's own list of superseded sends (unreadable, or naming another device's key or a key above its own) and for a carry naming another device's sends, which used to pass its own check, be taken by the next staging, and leave a saved version no restart could read (Astra M2 and L1 of the A7 fix round). Since A8 fix 2 (Astra M2, Opus F6) one such entry drops alone: a genuine earlier send of this device beside it is kept, in the saved version and in the carry, so its late commit is still recognized and the version is published once. A carry is trimmed to its newest eight only after its owner filter (A8 fix 2 commit 3, Astra 1): eight valid sends of another device after this device's own no longer push it out, so its late commit is still this version's publication. A restaged trial version keeps the trial allowance: when the restage's newer witnesses push it past that allowance it holds on Preflight, pinned since A8 commit 7 so a restage that always took the paid allowance fails.
- **A clock correction changes no wait, and dates follow the calendar (E6 L5 T).** Every wait Sync keeps now runs on one clock that only moves forward and counts while the device sleeps: a pause, the edit debounce, the pace limit, the retries, the polls, the History probe, Live's reconnects and the account lane's holds. An NTP correction or a user fixing a clock that ran ahead or behind used to stretch a pause to hours, end it at once, stop every request for hours while the pace refilled from the stepped reading, or leave an edit unpublished for hours behind its debounce after a budget pause ended (A8 fix 2 review finding 5). The wall clock is read only where a date is needed, and there it is read directly: the device's daily request allowance counts the UTC day and waits until its midnight on the elapsed clock (a day a correction left ahead is looked at again within two days), the Most Synced list counts transfers on the UTC day they finished, the recovery kit and checkout use today's date, a conflict copy and a retired state file are named by the real date, and every date the status line shows is the wall date of its deadline. A restart after a correction keeps the saved request day and the activity history. Every reply is timed from its own completion (commit 3): an account call's report uses the reading after its reply, not the one before it was sent, so a slow reply cannot spend its own pause; thinning and History-reserve pauses arrive as durations like budget pauses; and before the server has sent its first dated reply, an undated account view is read against the device's own date, so a one-second pause is never mistaken for one that lasts decades. A device that sleeps counts the sleep (commit 4): a pause it slept past has ended when it wakes, and Sync looks again at once instead of waiting up to a minute, sending what the pause held on its first turn; a byte proof that aged 30 days in the sleep is proved again. Missed timers are not replayed. History keeps a server's file pause for its full length on the request it named, a second or two hours alike, for the segment reader too (it used to be clamped to between two seconds and an hour, and the reader dropped it), and History's wake asks about the very request it would send, so a big body held by a large pause no longer wakes the engine on every poll; a request the push stage is waiting on with its own lane refused no longer lets an unrelated edit wake the engine over and over (commit 5).
- **A transient fault never holds History (E6 L5 A5, both final reviews' H1 and M4).** History's own work meets the same honest faults live sync does, and none of them holds the version for the session: an append answered `Busy` (an ordinary 429, or a 503 an edge may send after forwarding the request) has its exact key read, as after a lost reply; a budget pause on an append or a dependency's create stored nothing, so the same request goes again; a dependency's or the exact key's GET whose body was cut off after its headers is read again; a dependency body that failed its `Kalem-Hash` waits for a settled round like bytes that do not prove; a 404 for a key the cut no longer names holds nothing. Each retry waits out the governor's backoff for that lane. Only a refused CAS (a 412, `StaleTip` or `StaleParent`), a competing append at the exact key, or a moved tip spends one of the three CAS retries; an append with no answer that the exact read finds absent at the same tip lost no CAS and is sent again for free (four lost replies in a row used to hold it). A refusal stands until the next send (E6 L5 A8 commit 2, Astra L3): an exact read that contradicts the listing (the listing names the key, the GET says 404) is read again but no longer forgets the refusal, so a server alternating that answer with a consistent absent one cannot win a free append after each real refusal. Since E6 L5 A7 commit 1 one classifier decides every such fault for all four History requests (the append, a dependency's create, its read, and the exact read): a server `500 internal` (an uncaught exception, a Durable Object reset during a deploy among them) or any other 5xx, a 429 whose detail did not parse, an edge answer and a cancelled request retry like the rest, rechecking a write that may have landed and resending what stored nothing or only reads, and a 200 the codec refused on the exact read is read again. A budget pause for a scope no governor lane pause covers for that request (`large` pauses only uploads, `file` only live sync's own key hold, or the other lane's scope) is History's own wait for the request's key, until the server's `until` (at least 2 s, at most an hour), at emission, at wake and at the worker's handoff: A5 resent such a request at once, 4 a second, which could spend the device's day and pause live sync with it (A7 commit 2). A stop (a 402 at a trial's end, a 403 held, a 401 or a 426) or a quota stop (507) on a History request no longer holds History for the session: History sends nothing, not even a read, while the governor holds any stop or quota hold, and goes on when its own event clears it (an Account that can write, a notice other than held, a sign-in, a fresh `/meta`, an Account showing room, Retry, a confirmed delete), where live sync resumes (A7 commit 3). A stop nobody records is not a stop (A7 fix 3, Opus L1 and Astra M3): `507 quota_vaults`, vault creation's answer, sets no governor hold, so on a History object request it is judged an unusable response and backs off like one, instead of being resent at the pace limit for as long as the server says it. A budget pause always lasts (E6 L5 A8 commit 1, Opus L7 and Astra M2), for live sync and History alike: a 429 budget whose `until` is missing, past or now (a server that sends no `Date` and no `Retry-After` and an `until` at its own clock, or a `download_budget` with no `until`) used to pause nothing, so the request went again at the pace limit, 4 a second, until the day's allowance ran out and live sync paused with it; now the request's lane backs off as for a refused request, from 2 s and doubling on each repeat, and History's classifier asks the governor which lane a scope pauses (I-budget-pause). The fallback stays in its scope, and an honest slow reply never reads as past (A8 fix 1, Astra M1, Opus F1 and F5): a pause converts at the reading its reply arrived at, not the one before the send, so a two-second upload refused with one second left at the server holds for that second; with no usable `until` a lane-wide scope backs off its own lane, `large` pauses only uploads over 2 MiB, and `file` holds only its key (2 s, doubling per key until a reply succeeds), so another book's edit and a small PUT go on. The budget rule closes the last gaps (A8 fix 2, Astra 2 and 3): one choke point decides whether any request may go now against a budget, on every send and wake path, so a `large` pause now holds an ordinary 3 MiB PUT, a resend and a History body as it held multipart steps (a single PUT used to go again at the writes pace for the whole pause), and a pause is a duration from the reply's completion on a clock that never steps (since E6 L5 T the one elapsed clock every wait reads), so a wall clock stepped back three hours while a one-second pause is outstanding no longer stretches it to three hours, a step forward no longer ends it at once, and a short usable wait is never taken for none (I-budget-rule). A held send's wake follows the request that actually waited (A8 fix 2 commit 2, Astra 4): a blob held by its file budget no longer wakes the engine at once on every poll through the hold because another path's edit or the scan is due, since the held round can do neither until the hold ends; the hold's end and the timers that can still act wake it. A body the server's hash check refused (`400 hash_mismatch`: an HTTPS-inspecting proxy that corrupted one upload, with an honest server) is sent again once per key and holds only if the same key is refused again, as live sync seals a file again once and then parks it; it used to hold History for every version until restart (E6 L5 A8 commit 3, Opus L6). The once is per episode (A8 fix 5, Astra M3): a confirmed blob or a confirmed version retires its key's mark, so the same blob created again later in the session gets its own resend, while a lost reply between two refusals keeps it and the second still holds. The checkpoint's own mark is retired by its completed append, pinned since A8 fix 2 commit 4 (Astra 5). `NoResend` and other refusals keep their Conflict hold (I-history-transient). The source guards behind these rules now close the gaps the A7 reviews named (E6 L5 A8 commit 6, Opus L8 and Astra L1): only the classifier may name any fault that is not an answer, one selector chooses History's next request for both the send and the wake, the blob door lists every request kind, a raw remote reply is built only on the judged paths, and each essential check is counted, so deleting one fails like adding a stray one.
- **Own proofs age for History (E6 L5 B3).** History names a blob only while this device's own bytes of it are under 30 days old; live sync reads no age. The age is read only when History asks, never when a reply lands, so a reply that crosses the boundary is no hold. An aged blob is read once (its bytes renew the proof); it is not created again, since a create seals the bytes anew and its refusal would only restate the old seal. A read that finds no object leaves the create. The cost is one read per named blob per 30 days of its own bytes. An aged proof still states no seal size for the archive row (M7): the blob is proven apart from its age (`blob_proven(bid, Live)`), so a multipart live blob over the single-PUT limit stays in History and is read once at day 30, not dropped as too large. When that read finds no object and a create of the blob would not fit a single PUT, the intent goes and the queued checkpoint stages again (`restage_history`): its row then states the seal's size and the limit omits the file.
- **No conditional blob read (E6 L5 B3).** A 304 states a version and no hash, so it is no evidence, and the engine never asks for one; a 304 the service sends anyway is an unusable response. A refused create's descriptor is the server's direct statement about that blob: when it states the tuple this device's own bytes proved, the blob is proven with no read; otherwise one plain GET reads the bytes. After an epoch change a listing that leaves a blob's row out costs one refused create and no read (it was one conditional read). A resumed History outbox reads its dependency first only when this device holds no bytes of it.
- **A refused write** (`Busy`, `Lost`, `Refused`) goes back to the push queue.
- **A `NoResend`** parks the (key, lane), or for a `List` or `Changes` pauses the vault's reads (R21).
- **A lost write** keeps its sealed bytes, stamp and blake3 in the engine's resend. It is the first write sent once writes are admitted (C §4.4).
  - A fetch that shows the write landed (our stamp, or our hash) drops the resend.
  - A fetch that shows another version at that key drops the bytes but keeps the stamp and hashes, for R7.1.
- **A 412** goes through the 412 path (§6, R25), never a plain retry.
- **A failed `Persist`** stops the engine: no Apply and no push until a `Persist` succeeds. The persist is retried at 2 s, doubling to 10 min, and `Status::StateNotSaved` says so.
- **The device floor.** When the floor rose, the driver writes the device file first, then the vault's state file.
- **History evidence before PUT.** Live stamp floors and cursor advances learned from reads owe a save before a later PUT. Acknowledgements covered by the existing device lease can update their own floors without adding a separate save barrier.
- **The order:**
  1. Fetch: `List { prefix: f/ }`, or `Changes { prefix: f/ }` until `more == false`.
  2. GET and open what changed. After a restart, GET the pending keys R20 allows.
  3. Scan the touched paths, or all of them.
  4. `plan()`.
  5. `Persist` with `applying` when the batch has crash receipts (§6 R2).
  6. `Apply`, as one batch.
  7. `Persist`.
  8. Push in sender order (§6 R4): read at send time, check, seal, PUT, outcome.
- **No network inside Apply.** This holds by type.
- **One engine per vault.** The driver chooses among engines by `Wait` (D Clients, 2026-10-31). Every engine on one remote shares its `Governor`.
- **Every backend is an executor:** `trait RemoteExec { fn caps(&self) -> Caps; fn exec(&mut self, op: &RemoteOp) -> Result<Reply, Fault>; }`.
  - `MemRemote` lives in the engine, and `DirRemote` in the driver.
  - E3 adds the hosted codec, and E5 adds the S3 and WebDAV codecs.
- **What the engine fetches:**
  - `f/` only;
  - `b/` only through a pointer it is opening;
  - `k/project` at bind time, by the driver (E2's tests seed it);
  - it ignores `h/` and `lock/` until E6.

## 3. Core types and state

```rust
pub struct Stamp { pub counter: u64, pub device: DeviceId }   // Ord: counter, then device by the bytes of its 8-char base32 spelling
pub struct Version(String);                                   // opaque; equality only (C §4.2)
pub struct Ident(String);                                     // 1–64 of [A-Za-z0-9_-]; byte for byte, no folding
pub enum IdentOf { Out, Id(Ident), NoId, Unparseable { ident: Option<Ident> } }   // R16
pub struct Key(String);                                       // "f/<26>" (an oid or an iid) or "b/<26>"
pub enum Origin { Kalem, Other }                              // from the hooks; Unknown exists only inside the engine
pub enum Lane { Writes, Reads }
pub struct SyncState {                                        // hand-written JSON, format 1; one file per vault
    pub device: DeviceId,
    pub lamport: u64, pub lease: u64,                         // every stamp used ≤ lease; +64 when reached
    pub cursor: Option<Cursor>,
    pub entries: BTreeMap<Key, Entry>,                        // f/ keys
    pub pending: BTreeMap<Key, Pending>,                      // Pending { version, hold: None | NeedsUpdate { app } | Unopenable } (R20)
    pub applying: BTreeMap<Key, Applying>,                    // Applying { version, stamp, states: Vec<(String, Option<B3>)>, place: bool } (§6 R2)
    pub strays: BTreeMap<String, u64>,                        // files that can defer a vanish, at no entry's path: path → size (§6 R5)
    pub parked: BTreeMap<(Key, Lane), Park>,                  // f/ and b/ keys; Park { status: u16, max: Option<u64>, app: String } (R21)
    pub pause: Option<Pause>,                                 // BulkDelete{keys} | FirstSync{n} | DifferentBook | NoResend{status, app}
    pub bulk_keep: BTreeSet<Key>,                             // bulk keys kept with "Keep them", until each resolves
    pub opaque_hold: BTreeSet<Key>,                           // id-less keys held opaque whatever their stamp (§5, S511)
}
pub struct Entry { pub path: String, pub version: Version, pub stamp: Stamp,
                   pub base: Base /* Live { blake3: B3, size: u64 } | Tomb */,
                   pub ident: Option<Ident> /* a tombstone keeps the ident it ended */ }
pub struct DeviceState { pub device: DeviceId, pub floor: u64 }   // one per (profile, account) (R22)
```

- **A local file's key** is `vault::key_of(path, ident)`:
  - `Id(X)` or `Unparseable { ident: Some(X) }` gives `f/iid(X)`;
  - `Out`, `NoId` and `Unparseable { ident: None }` give `f/oid(path)`. An in-scope file there is opaque: plain bytes, `ident: null`.

  R0 and R5 say which key's file an in-scope file is when it sits at an entry's path or copies another file's ident.
- **The remote view.**
  - On list-only, the latest complete listing.
  - On hosted, the entries, overlaid by `pending`, overlaid by this fetch.
  - An absence in the feed means nothing. Pages may be short, so the engine keeps calling until `more == false` (C §4.5).
- **`pending`** holds each fetched key whose version differs from its entry and that isn't adopted yet:
  - a doubt;
  - a tombstone behind a bulk pause;
  - an `Unopenable` or `NeedsUpdate` object, with that kind;
  - an `Unplaced` object (R4, R6).

  A key leaves `pending` when it is adopted or superseded. It is written in the same state file as the cursor, so the persisted cursor never passes an object that the persisted state forgot.
- **The index** (in memory) holds the opened meta and inline bytes of each pending key, by (key, version). A listing that shows a cached version makes no GET.
- **Only in memory**, rebuilt after a restart:
  - the holds: `Repeating`, `Unopenable`, `NeedsUpdate`, `Shadowed`, `UnsafeName`, `Unparseable`, `Unplaced`, `Deferred` and `Frozen`;
  - doubts, and the first sightings of collisions (R4's grace);
  - the scan in which each unknown-ident file first appeared (R5; `strays` dates those seen before a restart);
  - the index;
  - repetition counts and origin marks;
  - vanish candidates;
  - the scan cache and Stale counts;
  - the resend.
- **The Lamport lease and the floor** meet "saved before uploading" (C §8.4):
  - `Persist` runs before any push that would pass `lease`. That holds against the lease last persisted, whichever seal raised it: a push dropped after its seal, or a staged cycle member that seals first, leaves the persist owed by the next stamp above it (S350).
  - The device file's `floor` is ≥ every vault's `lease`.
  - A vault state that is new or was lost starts at `lamport = floor`.
  - `lamport` absorbs every stamp the engine opens.
- **Stamp order is pinned.** Devices compare by the bytes of their written spelling: `'2'..'7'` sort before `'a'..'z'`. A reader refuses a stamp whose device isn't exactly 8 lowercase base32 characters (OPEN K4).
- **Lost state.**
  - **The vault file is gone and the device file kept:** counting starts above the floor, and a complete listing runs before the first upload.
  - **A state file that is unreadable, or in a newer format,** is set aside, and the device redoes first sync (§6 R9).
  - **Both files lost:** the device gets a new device ID. E4 keeps the two files together.
- **Sealed meta** (C §8.4 as amended by K8):
  - `file`: `{v:1, kind, path, stamp:[counter, device], base, size, blake3, deflate, blob: null|{id,size}, ident, rule}`;
  - `tomb`: `{…, path, stamp, base, ident, rule}`;
  - `blob`: `{size, deflate}`;
  - `project`: `{pk, projectId, title}`.

  The rules for these fields:
  - Integers are digits-only, 0..2^53−1, checked on the `RawValue` (A #56).
  - `blake3` is base64url.
  - `ident` is null, or 1 to 64 of `[A-Za-z0-9_-]`, and it binds the key (R1).
  - `rule` is a digits-only integer ≥ 1 (Kalem's is 1). A higher one is `Refusal::Newer` (R27).
  - Unknown fields are ignored for every kind.
  - An unknown `kind` is `Refusal::Newer`. Every other refusal is `Refusal::Invalid`.
  - `size` counts plaintext bytes, and `base` follows R18.
- **The state's JSON** ignores unknown fields within format 1, so E3 can add fields to a `Park` without a format change. An unknown format is refused.
- **Kept only locally:** version, base, ident, lease, floor, cursor, `pending`, `applying`, strays, parks, and the pause. Never content, keys, or titles.
- **The paths are decided now and built at E4:**
  - `<app local data>/[profiles/<p>/]sync/<account>/<rpid>.json` and `…/<account>/device.json` (as `repos_root`, `commands/project.rs:226`);
  - one device ID per (profile, account);
  - own storage uses `<account>` = `own-<b32(blake3(endpoint ‖ prefix))[..16]>`.
- **No `Debug` in production** on types that hold paths, content or idents (S §6). They get `#[cfg_attr(test, derive(Debug))]` only. The sim, the oracle and tier 2 print only redacted reports and plain projections.

## 4. The Remote seam

```rust
pub enum Cond { IfMatch(Version), IfNoneMatchAny }             // no unconditional write (C §4.4: 428)
pub struct Sealed { bytes: Arc<[u8]>, sha256: [u8; 32] }       // only vault.rs builds one
pub enum Body { Inline(Zeroizing<Vec<u8>>) }                  // E3 adds Spooled
pub enum RemoteOp { List { prefix: Prefix, after: Option<Key> }, Changes { since: Option<Cursor>, prefix: Prefix },
                    Get { key: Key }, Put { key: Key, cond: Cond, body: Sealed } }
pub struct Listed { pub key: Key, pub version: Version, pub size: u64, pub hash: Option<[u8; 32]>, pub parts: u32 }
pub enum Current { Known(Option<Listed>), Unknown }            // Unknown: a 412 with no body → GET
pub enum Reply { Listed { items: Vec<Listed>, next: Option<Key>, cursor: Option<Cursor> },
                 Changes { items: Vec<Change>, cursor: Cursor, more: bool },   // Change = Now(Listed) | Gone(Key)
                 Object { version: Version, parts: u32, body: Body },
                 Stored { version: Option<Version> },          // None only from E5's fallback backends
                 Precondition { current: Current } }
pub enum Fault { Lost, NotFound, CursorExpired, Busy { retry_after: Option<u64> },
                 NoResend { status: u16, max: Option<u64> },   // 400, 411, 413 (max from too_large), 416, 428 (R21)
                 Refused(u16) }                                // any other refusal: backs off its class until E3 gives it a rule
pub struct Caps { pub changes: bool, pub current_on_412: bool, pub hash_in_listing: bool,
                  pub conditions: Conditions /* Honoured | Ignored */, pub single_put_max: u64 }
```

**E3 adds** these, beside the codec that produces them:
- `Budget { scope, until }`, with a device-local `until` (C §2);
- `Edge`;
- `Stop(Unauthorized | ClientTooOld | ReadOnly)`, each cleared only by its own event;
- `HashMismatch`;
- `Quota(kind)` (K6).

Until E3 lands, each of these arrives as `Refused(code)`. E2's tests use only `Refused(404)` on a PUT, so E3 never has to reverse a pinned behaviour — except once: `park_413_crash` and `two_files_one_bid_crash` are re-pinned on `objectMax` in commit 3c, and `docs/sync-e3.md` §8 says why.

- **Fetch** builds the remote view of §3. A `CursorExpired` relists (pacing that is E3's).
- **Two failed pages in a row** (`Lost`, `Busy`, `Refused`, or a failed relist) end the fetch. The round plans on its cached view, and the next round fetches fresh. A single failed page retries when the read lane admits. A 404 that ends a fetch before the first epoch proof sets a timed retry. Fetch and relist obligations stay until a view commits. Pushes still go If-Match, and their 412s go to the 412 path (S93).
- **A lost response** backs off writes (≥ 2 s, doubling). The engine then resends the same bytes, and the 412 path recognises our write by `current.hash`, or on list-only by GET and our stamp.
- **`VaultModel`** is the reference semantics:
  - linearised writes per key, with the If-Match / If-None-Match checks;
  - a 412 that carries `current`;
  - a changes log, oldest first, each key once at its newest state, filtered by `prefix`;
  - a first listing page that carries the cursor from before the listing;
  - 410 after an injected expiry.
- **`MemRemote`** is `VaultModel`, plus a dialect, fault knobs and an append-only write log for the checker. The engine never reads the log.

| Dialect | Caps | Purpose |
|---|---|---|
| Hosted-like | `changes`, `current_on_412`, `hash_in_listing`; Honoured; decimal versions; `gone` markers | E3's paths |
| List-only | list only; 412 with no body (`Current::Unknown`); opaque ETags (a per-key counter plus a per-remote salt); `hash: None`; Honoured | E5's conditional own storage seam; no S3 or WebDAV semantics claimed |

**Fault knobs:**
- `LoseReply`, `DropRequest`, `DelayWrite(k)`;
- `ListLag`, `Hide(key)`, `Gone(key)`, `ServeOld(key)`;
- `Corrupt(key)` and `CorruptAtRest(key)`;
- `Newer(key)`, which serves an envelope version byte of 2, an unknown `kind`, or `rule: 2`;
- short pages, `Busy{retry_after}`, `Refused(code)`, `CursorExpired`, partition;
- `objectMax` → `413 {max}`;
- `NoResend(code, key | List | Changes)`.

A backend that ignores conditions is E5's liar fake.

- **`DirRemote`** (driver; test and dev only):
  - the C §7 layout `<root>/kalem-sync/v1/p/<rpid>/<key>`;
  - its index at `<root>/.dir-remote/index.json`;
  - each op takes an `O_EXCL` lock at `<root>/.dir-remote/lock` holding the owner's pid, broken only when that pid isn't running, and otherwise answers `Busy`;
  - each op loads, executes, writes tmp + rename, and unlocks;
  - its dialect is a constructor argument.
- **One conformance suite**, `sim::remote_contract(&mut dyn RemoteExec)`, mirrors C §11's object cases on both dialects and on `DirRemote` (two handles on one folder):
  - two `If-Match` writes give exactly one 2xx;
  - `If-None-Match: *` on an existing key gives 412;
  - a lost response is detected by hash or by GET;
  - `/changes` lists each key once, oldest first, with short pages and `prefix`;
  - the cursor covers writes made while paging;
  - 410.

## 5. The Local seam

```rust
pub enum LocalOp { Scan { scope: Scope /* All | Touched(BTreeSet<String>) */, opaque: Opaque }, Read(Vec<String>), Apply(ApplyBatch) }
pub type Opaque = BTreeMap<String, BTreeSet<B3>>;  // received opaque files: path → the blake3s it may hold
pub struct LocalView { pub files: BTreeMap<String, LocalEntry>, pub stashes: BTreeMap<Key, B3>,
                       pub project_id: Option<String>, pub complete: bool, pub case_insensitive: bool }
pub struct LocalEntry { pub size: u64, pub blake3: Option<B3> /* None: present, unreadable now */,
                        pub ident: IdentOf }                                   // = Config.ident(path, bytes), or a kept file's kept id
pub enum Expect { Absent, Is(B3) }
pub struct ApplyBatch { pub checkpoint: bool, pub ops: Vec<ApplyOp>, pub opaque: Opaque }   // in plan()'s order (§6 R6); opaque: the set after it
pub enum ApplyOp {
    Copy   { original: String, bytes: Body, secs: u64 },         // .kalem/conflicts/<stem>.kalem-sync.<secs>.theirs<ext> + sidecar
    Rename { from: String, to: String, expect: B3 },               // `to` absent, or vacated earlier in this batch
    Remove { path: String, expect: B3, proof: TombProof },         // TombProof: private fields, only plan() builds it
    Write  { path: String, bytes: Body, expect: Expect },
}
pub enum Outcome { Done(Option<B3>), Stale(Option<B3>), Failed(LocalFail) }
pub enum LocalEvent { Changed { path: String, by: Origin }, HookDead }
pub enum Hint { SceneSwitch(String), Hidden, Close, Open, Retry }
```

**`FolderLocal`** adapts `Shared` and runs in the driver.

- **Scan.**
  - `sync_scan` runs reconcile first, so an id-less or duplicate-id `.md` is adopted *before* it is ever uploaded. A received opaque file is the exception (the opaque hold, below).
  - A `Scan` with `Touched` is read as `All`: the engine sends only `All`.
  - It then walks through `Disk` under brief locks. There is no `(size, mtime)` cache yet: every readable file is hashed on every scan. The cache is later work, in the scan path, and the `Stale` rule below is written for it.
  - `complete` starts true, and is cleared only by a failed listing. A broken file leaves it true. Reconcile's `incomplete` flag is not used.
  - `files` holds every file but `never_sync` paths and OneDrive copies (`conflicts::detect`). The plan judges every reported path, and `path_ok` refuses never-sync ones, so reporting them would hold them as unsafe names.
  - A file that can't be read now is present with `blake3: None`. Outside the id scope, its ident is `Out`.
  - A file reconcile kept is `Unparseable { ident }` with its kept version's own front id, which is the DocStore's, never the lenient one. That is `None` when those bytes carried none.
  - Every other file's ident is `ident_of(path, bytes)` (R16).
  - It lists `.kalem/kept/stash/` into `stashes`: a missing stash dir is an empty list. Nothing else under `kept/` is read.
  - Its reconcile announces its changes, as the watcher's does, so a change the scan found first still reaches the editor.
  - `project_id` comes from the config, and `case_insensitive` from a no-write probe: the project file under a case-flipped name.
  - A `Stale` path's cache entry is dropped, and the path is rehashed before the next plan. Two `Stale`s in a row force a full rescan, with a notice. The round that starts consumes the trigger (the streak drops back to one), so a path no later batch touches doesn't rescan every round (S591).
- **`ident_of` and `in_scope`** (core, `cfg(sync)`) are one pure table of reconcile's scope:
  - `manuscript/**` `.md` files and `_folder.yaml`;
  - `trash/**`, the same;
  - `codex/<built-in kind>/**` `.md`;
  - `codex/custom/<id-shaped dir>/**` `.md`;
  - `research/**` `.md` and `.markdown`.

  Each walk's skips apply: a segment starting with `.`, a segment starting with `~` outside `research/`, and conflict-copy names. In scope, `ident_of` returns:
  - `Id(X)` when reconcile would accept the file with id X and `id_line` reads X;
  - `NoId` when reconcile reads it and neither gives an id;
  - `Unparseable { ident: id_line }` where reconcile's read fails, or where the parsed id isn't what `id_line` reads. The first covers frontmatter `frontmatter::parse` refuses, a body that isn't UTF-8, and a `_folder.yaml` that won't parse. The second covers an `id:` in a YAML form the line scan doesn't read.

  **`id_line`, the lenient scan.** Inside the leading frontmatter block (or a `_folder.yaml`), exactly one top-level line whose key is `id`, `"id"`, or `'id'` (as `has_id_key` reads them) gives `Some(id)`, when its value is a valid id once a trailing ` #` comment and one pair of matching quotes are taken off. Anything else gives `None`. It never calls the YAML parser.

  **The opaque hold** (ruling A). A receiver keeps an opaque file plain, as the sender has it. Otherwise each receiver's reconcile would adopt an id-less one under its own random id, and one file would become two scenes.
  - `Inner.opaque` keeps the set the open, or the last `Scan` or batch (`Project::set_opaque`), gave it. It is derived from the state, never stored itself. `plan::opaque_set(&SyncState, &VaultKeys)` gives each in-scope path the blake3s a received opaque file there may hold:
    - the base of each live entry with `ident: null` whose stamp is another device's, or that `opaque_hold` flags;
    - every hashed state of each `applying` record at an oid key (k = `key_of(path, NoId)`) whose stamp is another device's, or whose key is flagged;
    - each of those paths at the layout's folder spelling too, and, on a case-insensitive disk, at the disk's own folder spelling: a receiver writes the file under those (S511);
    - any local file at a held path's fold whose bytes hash to a held hash, on any disk: an oid key's file is the id-less file at its fold (R10; S553).
    The scan after a batch also carries the plan's `opaque_after`, the set over the batch's own writes, which can stand at a spelling the entries don't give yet (S551). Every scan also holds each live id-less vault version whose key has no entry, at its path and at a local fold twin with exactly its bytes (`opaque::unentried_on_disk`, S670): after a lost state, or at a first sync beside a copied folder, the state has nothing to derive it from, and reconcile would mint an id into the received file, so one scene would become two. A first scan that runs before the fetch lands, or one on a first sync's cached view, still misses it (DQ-A36: 3 x 1, listed; fixed with U10's seed in commit 6).
  - `opaque_hold` flags an id-less key whose stamp can be this device's while its bytes still aren't the writer's (S511): a received id-less version sets it, our own pure move of the same bytes keeps it, and a batch rename of the unchanged file from out of scope into scope (the engine's placement, no writer's act) sets it. A byte change, an id, or a tomb clears it. A writer's own Kalem move keeps it while the bytes are the received ones; the first edit adopts.
    The engine sends it with every `Scan` and batch.
  - `settle_ids` doesn't adopt a doc or `_folder.yaml` at such a path while its bytes hash to one of them (one condition on the adoption gate in `settle_ids`). The match is fold-aware (DQ-A21 (c), E25b's core half): the file names are equal and the directories equal after `fold_path`, with the hash required either way, on every disk. The node keeps an in-memory id, as after a failed adoption, but silently: it logs nothing and never sets `incomplete`.
  - So a writer's change on any device (an edit, a conversion to UTF-8) lets that device's reconcile adopt the file, and it changes key once (§6 R4).
  - `Project::open_seeded` takes the set as a `cfg(sync)` seed, so open's scan holds it too. E4 derives it from the persisted vault state with `opaque_set`. The sim's `Crash` and tier 2's reopen derive it the same way, from the state they reload, never from memory.

  A core test, and tier 2 after every scan, assert:
  - `ident_of` equals the DocStore id for every parseable file whose adoption didn't fail and wasn't held, and whose `id:` line `id_line` reads;
  - it is `Unparseable` exactly where reconcile kept or skipped a file, or where the parsed id isn't `id_line`'s;
  - `sync_scan` reports a kept file's kept id;
  - `id_line` equals the file's well-formed `id:` line;
  - it is `Out` exactly outside reconcile's walks.

  **The pinned corpus** (ruling B). A table test runs `ident_of` and `id_line` over a fixed corpus and compares them with a checked-in list. The corpus holds Kalem-written files, hand-written `id:` forms (quoted, commented, anchored, tagged, block, flow, repeated, `"id":`), destroyed fences, non-UTF-8 bodies, `_folder.yaml`s, and each scope edge. Any change in what they return fails it.
  - A change to `in_scope` or `id_line` bumps `rule` (T4). No client that syncs has shipped, so no reader can disagree; T4's bump applies from the first release that ships sync.
  - A parser change that only moves files between `Id`, `NoId`, and `Unparseable` needs no bump, because the receive check doesn't read the parser (§6 R1). Its commit updates the list and says so.
- **Apply** is `Shared::sync_apply`, in `apply_now`'s order:
  1. **History lock first.** When the batch flag is set and any non-`Copy` op is in the batch, it takes the `before_apply` checkpoint, never under the project lock (`history.rs:4-8`). A failed checkpoint runs nothing.
  2. **Project lock.** The history lock is held through the ops, as `apply_now` does, and both locks are let go before the sink.
     - Set `Disk`'s quiet flag.
     - Paths that leave the project (`..`, absolute, backslash) are refused, on apply and on read.
     - Run the ops in order, with a fresh-read `expect` per op, immediately before it runs, never the cache. A mismatch is `Stale`.
       - `Write`: `Disk::write`, creating missing parent directories.
       - `Rename`: `Disk::rename`, creating missing parent directories.
         - A rename with `to == from` is `Done`.
         - A rename onto an occupied target is `Failed(TargetOccupied)`, after a fresh stat (core's rename overwrites on Unix), except a case-only respell on a folding disk.
         - A cycle's stash is `.kalem/kept/stash/<id>`, where `<id>` is the 26-character id of the file's key.
         - A stash is never synced. The watcher and reconcile ignore it, and the next scan reports it.
       - `Remove`: a generalised `Keep` (`Held::{All, These, Nothing}`); trash's "History off deletes" is unchanged.
         - A remove deletes only when this batch's own checkpoint holds the path with exactly the file's bytes (history's blobs are byte-exact), within 20,000,000 bytes (the sim's limit), on a path that syncs.
         - Anything else moves to `.kalem/kept/<time>/<path>`: files over the limit, paths that don't sync, and, with no checkpoint for the batch or History off, every file (OPEN U4). With no checkpoint for the batch, nothing is held: stricter than the sim, which consults an older checkpoint, since a file changed after that checkpoint must never be deleted on the strength of other bytes.
         - Nothing is ever deleted unheld.
       - `Copy`: `conflicts::put_copy(disk, original, KalemSync, bytes, now)`, with `move_aside`'s naming and its sidecar. It is idempotent by (original, bytes) through the existing sidecars.
       - Any I/O error with the target unchanged is `Failed(Locked)`, and the batch goes on.
     - Prune the directories this batch emptied, deepest first. Never `trash/`, the manuscript root, or a directory holding anything.
     - **Keep the store in step.** For each `Rename`, relocate its store node (`store.relocate`, as `node_move` does at `binder.rs:195`). For each `Remove`, drop the node at that path and those below it. Set the batch's opaque set. So the rescan below ranks holders and keeps last good versions by the paths now on disk.
     - Clear the quiet flag.
  3. **Then `Inner::external_changed(&paths)`** (R5). The editor hears remote changes as it hears another program. Reconcile's writes here are reacting writes (`Other`).
  4. **Last, when the batch wrote a copy, `CoreEvent::Conflicts`.**
- **Logging.** Sync's own new code logs counts only. The shared lines it reaches are E4's canary worklist (T3).
- **A dirty open buffer** needs no seam: its next `doc_write` takes the `conflict` path (S §2).

**Hook changes and origins (R26):**
- **Outside the feature:** only the pure `external_changed` split. `handle_project_events` takes its source (`Watcher | SyncApply`).
- **Under `#[cfg(feature = "sync")]`:**
  - `Disk::subscribe_external(hook)`.
  - When the source is `Watcher`, each relevant path goes to the external hook. `external_changed` passes none of sync's own paths.
  - **Reacting writes.** `Inner::rescan` and `handle_project_events` raise `Disk`'s `reacting` depth. While it is raised, `Disk::notify` sends to the external hook.
  - `FolderLocal` tags Kalem's hook `Origin::Kalem` and the external one `Origin::Other`.
  - **What the engine counts:**
    - A change only a scan found is `Unknown`, except under a path the watcher ignores (`.kalem/`), where it is `Other`.
    - In the catch-up scan after a HookDead, every change is `Unknown`.
  - **`HookDead`.** `FolderLocal` re-subscribes both hooks at once, with a fresh queue, and requests a catch-up scan.
- The lock order is history, then project, then the hooks' leaf `Mutex`.
- `core/tests/disk_hook.rs` gains `sync_watcher_paths`, `sync_apply_is_quiet`, `sync_reacting_is_other`, `sync_kalem_dir_writes_are_kalem` and `sync_hook_dead_resubscribes`.

## 6. The planner's rules

**The inputs per key k** (`f/<iid>` or `f/<oid>`):
- **S**, the entry: none, live or tomb.
- **L**, k's local file:
  - For `f/iid(X)`, the file that holds X (R0). Or, when S is live and the file at S.path has an unknown ident (R5), that file.
  - For `f/oid(p)`, the file at p's fold that has no ident: an out-of-scope file, or an opaque one that isn't a live iid entry's file (R5). Of several, its group's winner (R0).
  - L is *same*, *moved* (its path differs from S.path), *changed* (its blake3 differs from S's base), gone, new, or held. *Touched* means moved or changed.
  - **A recorded state can explain the path.** A match with one of k's `applying` states explains a move. To settle L as unchanged, the bytes must also match the entry's live base (R2).
- **Case-insensitive disks.**
  - **Comparing paths.** On a case-insensitive Local, L.path and S.path compare with the directory segments folded and the file name exact. Such a disk keeps an existing directory's spelling (`fs.rs:160`), so that difference is never a move, and no Rename is planned for it. R.path and S.path compare the same way, so another device's case-only respell of a directory is no remote move either (S121).
  - **Sending paths.** Every push spells each directory segment the way `layout()` spells that folded directory, where the view has it, and as the disk does otherwise (R4). That holds for an unmoved file, a rename within its directory, a case-only file rename, and a claim alike.

    So a case-only folder rename made on such a disk doesn't sync (U8).
- **Case-sensitive disks.** A push sends the disk's own path, folder spelling included, and R4's folder spellings then pick the vault's. A file whose folder spelling loses to the layout's is placed after the grace (R4 Placing), never at once, and P4 excuses it.
- **R**, the remote object at k from the remote view: same version, newer (opened and descending, R8), doubtful, absent from a complete view, unopenable, or `NeedsUpdate`.
- **O**, the origin of the change that made each path's current bytes (R26): `Kalem`, `Other` or `Unknown`, from `PlanCtx.origins`. The engine records each hook change's cause, and gives scan-found changes the origin §5 counts. Each entry lives until that path's change is planned through. A restart drops it, and that path then reads `Unknown`.

`plan()` returns `Plan { apply: ApplyBatch, applying: Vec<(Key, Applying)>, push: Vec<Push>, adopt: Vec<(Key, Entry)>, pending: Vec<(Key, Pending)>, hold: Vec<(Key, Hold)>, ask: Option<Ask>, notices }`. The engine keeps the latest posted plan's keyed notices in `Status.key_notices`, in plan order, deduped by key and text, and replaced by each new plan, so a notice goes when its hold does; `Status.notices` keeps the engine's round notices (S510).

**Evaluation order:**
1. R0, R1 and R2.
2. Unstashing (R6).
3. R4's layout.
4. R5, per key, with R7's clashes.
5. R3, R9, R10 and R11.
6. R4's sender order and placement.
7. R6 builds the batch.

Every fetched key that isn't adopted goes into `pending`. A 412 feeds its key back through the same order.

**Pushes:**
- **Reasons.** Every `Push` carries one: `Edit` (bytes or path), `Create`, `Delete` (a vanish or a delete-for-good), `Reupload`, `KeepThem`, `Clash`, `Doubt`, `Repair`, `Place` (a layout placement) or `Merge` (a fold merge's tomb).
- **Rebase first.** Every push first rebases its entry on what the remote holds at that key: none when missing, the tombstone, or R after a clash.
- **Send-time checks.** At send time the file is read, and the push is dropped unless all of these still hold:
  - its ident still gives k (the key's ident, or none for an oid key);
  - no other local file holds that ident;
  - its bytes pass R1's client check: under a string ident, `id_line` reads that ident; under a null ident on an in-scope path, `id_line` reads none. Only a kept file, or a copy at an opaque file's path, can fail this. It is held (`Unparseable`) until it passes or goes;
  - the (path, blake3) it sends still differs from the rebased base.

  A tombstone waits while the key's own file is back at its path. A fold merge's tomb goes past the winner's file there, never past the loser's own (an edit made the merge's `Write` go Stale): the next round redoes the merge (S355).

  An ident mismatch also requests a scan, once per (path, blake3), so reconcile adopts first. So designed re-pushes are never dropped, and a no-op upload never happens. The same (path, blake3) comparison is used at plan time and in the Idle rule.
- **What is never pushed:**
  - a broken edit: an `Unparseable` file, or one with an unknown ident, held as a live entry's file (R5);
  - a non-holder (R0);
  - a file without a usable id until a second scan shows it so (R5);
  - a file that fails the client check above;
  - an unreadable one;
  - a `Frozen` key;
  - a write-parked key, and a pointer whose blob key is write-parked;
  - a claim still waiting in sender order (R4).

**The rules:**

- **R0 Scope.**
  - **The never-sync table.** C §7's table applies to both sides, with a table test against the contract's text. `.kalem/ai/`, `.kalem/stats/`, `.kalem/revisions/` and `trash/` sync.
  - **`path_ok()`** is one portable predicate, used on push and on receive. It requires:
    - NFC; no leading `/`, `..`, `\`, NUL, control character, or any of `< > : " | ? *` (Windows refuses them in a name, and `b:c.md` would be an NTFS stream of `b`), so no drive letter either;
    - no Windows-reserved stem, and no trailing dot or space;
    - a path that isn't on the never-sync list.

    A local file that fails it is held (`UnsafeName`) with one notice. A fetched object that fails it is held unopened (OPEN U8).
  - **Local fold groups.** These are local paths with one fold, such as case twins on a case-sensitive disk. The path in an entry wins, otherwise the smallest by bytes. The others are *shadowed*: never pushed, written or removed, with one notice (S §2, `PLAN.md:118`). A shadow's key freezes (R19) even with no entry and no vault object behind it (S473). At an oid key, a shadow promoted because its group's winner went is pushed only as a create (null `base`) after that key's tombstone.
  - **A held file freezes its key** (R19). A local file held as `UnsafeName` or `Shadowed` freezes its key (`Frozen`): no push, apply, rename or removal for that key, with the hold's notice.
    - So a rename to such a name sends nothing, the old path stays live everywhere, and the file syncs again once it has a safe name.
    - A held file without an ident freezes the key it came from (R4, files without an ident).
  - **Two local files holding one ident** means an adoption failed, or a copy can't be parsed.
    - **The holder** is the file at a placement's recorded destination if its ident and bytes still match the rename (R2). Otherwise it is the file at the entry's path, then the first by reconcile's order (path segments, without `.md`, parseable files first, `reconcile.rs:497-528`).
    - **A non-holder** has no key. It is never pushed, defers nothing and requests nothing. Reconcile's next scheduled scan re-IDs it if it can. One it can't re-ID (broken, or locked) stays held, with the `Unparseable` notice naming it as a copy, until it parses, unlocks, or goes, or its holder goes. It is the one in-scope file that doesn't sync while it lasts (§10).
    - **At a live entry's path,** a non-holder is that entry's file (R5), so a pasted id that reconcile can't undo removes nothing.
- **R1 Verify** each fetched object.
  - **A newer format comes first.** An envelope version byte above 1 is held as `NeedsUpdate` before opening, and byte 0 is `Unopenable` (R27).
  - **Open** with `("file", rpid, key)`, or `("blob", rpid, "b/<bid>")`.
  - **Meta.** Read meta strictly by kind; unknown fields are ignored. An unknown `kind`, or a `rule` above `Config.rule`, is `NeedsUpdate`. `path_ok(meta.path)` must hold.
  - **The binding, contract part** (K8).
    - The key must be `f/iid(meta.ident)` when `ident` is a string of 1 to 64 `[A-Za-z0-9_-]`, and `f/oid(meta.path)` when it is null.
    - Any other `ident` is refused, and so is a `rule` that isn't a digits-only integer ≥ 1.
  - **The binding, client part** (for an object at `Config.rule`). It reads only `Config.scope` and `Config.id_line`, never the frontmatter parser (ruling B). Refused:
    - a string `ident` on a path outside `Config.scope`;
    - a live file under a string `ident` whose `id_line(content)` isn't that ident;
    - a live file under a null `ident` on an in-scope path whose `id_line(content)` reads an id.

    For a pointer, the content checks run once its blob is verified. A receiver whose parser reads a file differently keys it the same, and only holds it (R5): parser drift never makes an object `Unopenable`.
  - **Content.** Inflate is capped at `meta.size`. Check blake3 and size; for a blob, also `bid(blobKey, content)`.
  - **`NeedsUpdate`:** never applied or overwritten, and its key is frozen on this device. It is read again once after `Config.app_version` changes.
  - **Any other failure** is `Unopenable` (keyed by version), with a notice: never applied or overwritten, and never a delete. Retry, or a new version, GETs it again.
  - **A GET answered `NoResend`** read-parks the key (R21).
  - **Descent (R8):** R descends from S when R.stamp > S.stamp and its `base` is null or ≥ S.stamp. The same stamp and blake3 under a new version: adopt the version silently.
  - **A doubt** is anything else.
    - It is recorded in memory and in `pending`, with a notice ("The storage served an old copy"). Neither apply nor push.
    - On hosted, a doubt arms one GET of its key at +60 s. On list-only, the next listing re-checks it.
    - A doubt a 412 proved stale never escalates. It waits until a fetch serves another version.
    - Otherwise, if a fetch ≥ 60 s later still shows that version, it is treated as a write concurrent with our entry:
      - ours live, theirs live: R7.3, tagged `Doubt`;
      - ours a tomb, theirs live: write theirs;
      - ours live, theirs a tomb: push ours If-Match (`Doubt`);
      - both tombs: adopt.
  - `lamport = max(lamport, counter)`.
- **R2 Adopt without IO.**
  - **Record before applying** (ruling C).
    - The planner names each operation's owner and, where another key loses its file at the source, the displaced key. A Copy names every key that planned to copy its original. Adopts for those keys wait for the operation's successful outcome, including Copy-only batches. Pending versions for linked adopts remain available across a crash.
    - Before Apply, Persist records the ordered before and after states for affected keys whose version will adopt. The adopt supplies the version and stamp. A placement rename records the entry's version with `place: true`. An owned rename with a queued push and a fetched File or Tomb records only its rename pairs at the fetched version when there is no adopt. Other operations need no receipt.
    - Receipt files mark current records with `own: true`. A load discards untagged records from older builds. Such a restart can repeat consent, preserve a remote edit as a conflict copy, duplicate a received opaque file, or resurrect a delete once.
    - The post-Apply persist clears a received version's record. A stale outcome keeps its record for retry. A failed key keeps its record if a local operation it owns already ran and can explain the disk state. If a Copy fails or the batch cannot run it, the round drops every queued push of its owners, leaves their linked adopts pending, and replans them on retry. The post-Apply rescan follows operation outcomes, including a receiptless folder merge that needs to refresh the file's ident before sending the losing key's tomb.
    - A placement's record stays until the first of these, and the next persist drops it:
      - its `Place` is confirmed, or a confirmed push leaves a newer entry with the recorded rename destination and bytes, using the disk's directory case rules. Confirmation retires the receipt before the next plan;
      - a foreign adopt changes the entry's version. An own-write adopt uses the same confirmation check as a push;
      - a received version is applied at k, or k is placed again. Its new record replaces the placement's;
      - a complete scan finds no file matching a recorded rename path and hash. A writer move, edit or deletion can clear the receipt. An unreadable file at a recorded path keeps it.
    - **After a reload,** a received version can settle against the last state of its record. A rename carrying an unconfirmed edit adopts only when the fetched version confirms its bytes. A receipt cannot adopt live bytes at the entry's tomb version. A match with another recorded state settles only the path. Bytes compare to the entry's live base, including edited bytes carried by a rename or waiting for a write. An unmatched local state is planned as a writer change. A recorded absence matches only on a complete scan: an incomplete one (a directory that could not be listed, or a held scan) can omit a file whose removal is not yet durable, so its absence settles no receipt (L44).
  - **Equal (path, blake3) on both sides → adopt as base.** This covers:
    - a crash mid-apply (when R hasn't moved on), and a crash after upload;
    - identical edits and moves;
    - first sync's equal files;
    - identical placements by two devices.

    Equal bytes at another path go to R5, as a rename.
  - **Our own landed write → adopt as base, apply nothing.** That is an R whose stamp is the resend's stamp, or whose device is ours with a counter in (S.stamp.counter, lease]. It covers our tombstones too (C §9).
- **R3 Missing is never a delete** (S §2, C §4.5).
  - It applies when S is known and R is absent from two complete listings at least 60 s apart. On hosted, that means a `gone` marker, or absence from a relist confirmed by a `NotFound` GET ≥ 60 s later. Then:
    - L touched: push `IfNoneMatchAny` (`Reupload`).
    - L unchanged: hold and `Ask(RemoteMissing)`, defaulting to "upload again".
  - A hidden object never removes a local file.
- **R4 Layout and sender order.** These rules settle names and folder spellings across keys; content is settled per key (R5).
  - **`layout(V)`** is pure. V is the remote view's live objects (entries ⊕ `pending` ⊕ this fetch; doubts excluded).
    1. **Folder spellings.** Each folded directory in V gets one spelling, the first of these that applies:
       - the directory of the `_folder.yaml` with an ident and the smallest key at that fold;
       - the spelling of the smallest key whose object has an ident;
       - the spelling most objects there use, ties to the smallest by bytes.

       Every object's directory segments are spelled that way. Any two spellings of one folder that both hold objects with an ident are both in the ident scope, so respelling never moves such an object out of it. It can move a file without an ident into the scope: that is a scope crossing (below).
    2. **Names.** Group the objects by the fold of their respelled path. In a group of two or more, an oid object keeps the name. Equal folds give equal oids, so there is at most one. Otherwise the smallest key keeps it, by the bytes of its 26-character id.
    3. Each loser, in key order, is placed:
       - a `_folder.yaml` is marked `Merge`, except under `trash/` (below);
       - any other file gets `<dir>/<stem>-<n><ext>`, with the smallest n ≥ 2 whose fold no live object holds and no earlier loser got. That is `paths::free_name` over folds, with `unique_name`'s `-<n>` pattern.
    4. Every other object keeps its respelled `meta.path`.

    `layout(V)` never removes, overwrites or changes bytes, and it reads no clock, so equal views give equal layouts.
  - **The grace.** A *collision* is a fold that two live keys claim, or a folded directory that V spells two ways.
    - It is first seen at t0. It is settled once a fetch started at or after t0 + 60 s still shows it, whatever versions its keys have by then. A fetch that shows it gone ends it.
      - On list-only, that fetch is the next listing.
      - On hosted, at t0 + 60 s the current view is that fetch when no hint and no cursor move is pending, since the feed is complete up to the last cursor. No call is made. A pending one is answered by its own `Changes` call, which is then that fetch.
      - A round on the cached view plans at the round time only on hosted with no hint pending. Otherwise it plans at the start of the last fetch whose view completed, so no grace settles and no doubt escalates on a view older than its 60 s (S358).
    - A settled collision arms nothing more, even while its placement waits behind a held file.
    - A restart restarts the grace. A swap or a folder rename in flight changes its paths within seconds, so it ends its collision before the grace does.
    - During the grace:
      - a local loser stays at its entry path;
      - a new loser waits in `pending` (`Unplaced`);
      - a winner whose path a local loser occupies waits too (`Unplaced`).
  - **Placing.** Every device places after the grace. It renames the local file to `layout[k]` (recorded in `applying` first, R2), or writes a new one there. The ordinary push then sends `layout[k]` If-Match (`Place`), since that differs from the entry's path.
    - On a case-insensitive Local, a respelling renames nothing locally, and the push still goes.
    - Identical placements by several devices collapse: the second gets a 412, and R2 adopts.
    - A placement waits (`Unplaced`) when its target is another key's live entry path: that row owns the path, and landing there strands both keys (S146). A tomb entry blocks nothing.
    - A placement never moves a file across the scope boundary into a different key: out of scope a file keys by path, in scope by its id line, so the move would orphan the entry. It waits (`Unplaced`) instead (S147).
    - **A placement never beats a writer.**
      - Each planned placement (k → path) is kept, as its `applying` record, until R2's clearing rule ends it.
      - **Against a newer tomb,** L at our pending placement with bytes equal to base is same: `Remove` it and push nothing. So is L with bytes equal to the base at a path that fold-equals the entry's: a placing write leaves no `applying` record, so a writer's same-bytes case-only respell, to `layout`'s spelling or any other, reads the same (U7's exception; the mirror of :801's case-only R). A pure line-ending flip of the base (every CRLF turned to LF, or every lone LF to CRLF) is same too, at the entry's path, a recorded placement whose bytes are L's up to line endings, or a case-only respelling of either (fold-equal: NFC and simple case folding; U7 widened, user 2026-11-27, 791). The placement's record outlives such a respell or flip: a complete scan, read with its bytes, keeps it while L sits at a fold-equal spelling of one of its states with that state's bytes up to line endings and the entry is still at the record's version (`placement_cleared_by_writer`).
      - **Against a writer's move,** an R that differs from S only by a placement loses. That is R.blake3 = S.blake3, with R.path `layout`'s name for k in the view with S at k. L's path is pushed If-Match R.version, and layout runs again.
      - **Our own placement against a writer's move** stays out, whatever R is, when it would take the file out of L.path's fold: the per-key row pushes L's path, and layout runs again (S122). A placement that only respells L.path's directories (fold-equal to L.path) still runs, or the stale spelling would be pushed over R next round (S123).
  - **A `_folder.yaml` loser outside `trash/` is never renamed.** A `_folder-2.yaml` is no folder file, and it would leave the ident scope. After the grace, every device merges it:
    1. `Copy` the loser's bytes, from its local file or from the index;
    2. if this device holds the loser's file, rename it to the winner's path when the spelling differs, then `Write` the winner over it `{expect: loser}`;
    3. push a tomb at the loser's key If-Match its version, with base = its stamp (`Merge`, not counted). A second device's tomb gets a 412 and adopts.

    Receivers apply the tomb (R5), and the winner, which was waiting, is written in the same batch. Reconcile then appends the loser's children to the winner's order, in memory, so no child is lost.
  - **A trashed folder loser is split, not merged.** Trash names are unique per device only (`trash.rs:53`), so two devices can trash two different folders under one name, and a merge would restore both under one parent.
    - So a losing `_folder.yaml` under `trash/` is placed as a directory. It and every descendant its order lists, recursively, move to `trash/<name>-<n>/`, with n as above over the directory's fold. Layout applies the split before step 2, so the moved files are grouped at their new paths.
    - The `_folder.yaml` goes first, then one write per descendant.
    - An unlisted child stays with the winner, as a merge leaves it.
  - **Sender order.** A *claim* is a push that gives key k a fold its entry doesn't have: a create, or a path change to another fold. A case-only rename is not a claim.
    - **(a) Vacate before claim.** A claim of fold F waits until each of our pushes that moves another key off F, or tombs a key at F, is confirmed.
      - If such a push can't be sent, the claim waits under that hold's notice for as long as the hold stays. That covers a `Frozen` or write-parked key, and a file held as `Unparseable`, `NeedsUpdate`, or `Unopenable`. A key a failed apply parked sends nothing, so a claim on its fold waits (`Unplaced`) while the park stands; the parked key itself stays silent (S374).
      - A cycle among our own claims is sent in key order, and only when every member's push can be sent. Otherwise every claim in it waits under the blocking hold's notice.
      - A probed cycle continues only behind a member that landed or is being resent. Any other miss (refused, busy, a 412) holds every member for the round, and the next round plans the cycle as one (S356).
      - In a folder move, a directory's `_folder.yaml` goes before its other files.
    - **(b) No claim on a taken name.** A claim never takes a fold that another key holds in the remote view, in this batch, or as a layout loser's name. The exceptions are a fold that (a) frees, and a fold held by a member of our own cycle.
      - Our file is renamed first, to `free_name` beside it (free locally, in the view and among layout names), and the claim goes at the new name. A write this batch makes to that file (`expect: Is`) follows it to the new name, since renames run before writes (S117).
      - A `_folder.yaml` claim on a taken fold merges instead: `Copy(ours)`, then `Write` theirs `{expect: ours}`. Our folder id's create never goes.
      - A fold that only another key's synced entry holds, with no view showing it, makes the claim wait a round (`Unplaced`) instead. The entry may be stale, and a dodge on stale information sends the file away for good (S185). The next round goes direct once the holder vacates, or dodges once the view shows the hold.
    - **After a crash,** both are recomputed from the entries, the local view and the remote view. Sender order persists nothing.
  - **Files without an ident, and other key changes.**
    - **A file at `f/oid(p)` is renamed** by a create at its new key, then a vanish of the old key. That vanish waits while an untracked local file holds the old base's blake3 and its create isn't confirmed.
    - **A blocked key change freezes the old key.** If the new key's file can't be pushed, the old key is `Frozen` with that hold's notice: no tomb, and R11 counts nothing. This covers every key change here: an ident-less rename, a scope crossing, a hand-edited id, a new id from reconcile, and an opaque file that gains an ident. The new file can't be pushed when:
      - it is held (`UnsafeName`, `Shadowed`, `Repeating`, `Unparseable`);
      - it is write-parked;
      - its key holds an `Unopenable` or `NeedsUpdate` object.
    - **An unreadable file defers.** An untracked out-of-scope file with `blake3: None` defers the ident-less vanishes seen within one scan of its appearance, as R5 does for unknown idents.
    - **A scope crossing** (`research/x.md` → `x.txt`, `templates/` → `manuscript/`, or a respelling into the scope) follows the same rule when the new file holds the old base's bytes.
    - **A hand-edited id, or a new id from reconcile.** The old iid key vanishes by R23 and is counted. When the new path folds equal to the old one, the new key's claim waits for that tomb (a).
    - **An opaque file that gains an ident** (it parses and holds an id, or reconcile adopts it after a writer's change) moves from `f/oid(path)` to `f/iid(X)`. The old key vanishes by R23 and isn't counted, since no ident ends.
    - **A self-adoption** (the device adopts its own id-less file in place: reconcile reports the adoption — the path, the id, and the bytes before — and the view's file there carries the reported id) tombs at once, without R23's second scan: the report proves the old file never left, whatever else changed with the adoption. The new key creates at the name, and nothing renames. Without a report (an id the device never adopted), the bytes must be exactly the base plus the insertion. The engine remembers each report across scans until it is acted on (one per path in the persisted state, retired once no live oid entry stands at the path or the file no longer carries the id), so an unfinished round, a crash, or a restart loses nothing; on an incomplete scan a proven claim waits for its tomb instead of dodging (T12).
    - **When both rules apply** (the old and new key share a fold), (a) wins: the tomb goes first, and only once the new key's create can follow.
    - **Receivers.** R6's reuse turns a create and a tomb with equal blake3 into a Rename.
  - **What this covers:**
    - trashing and restoring: one write each, plus the parent's `_folder.yaml`;
    - folder renames and moves: one write per descendant;
    - multi-hop renames: the push reads the path at send time;
    - a rename onto a trashed file's name, and a new file at a moved file's old path, both ordered by (a);
    - swaps, ordered by (a)'s key order, with the transient collision under the grace;
    - two devices creating one name, or one folder in two cases, and two trashes with one name (two folders split), all settled by layout;
    - a rename to a held name, which sends nothing.
- **R5 Per key** (conditional mode; "newer" means descending, R8):

| S | L | R | Action |
|---|---|---|---|
| live | same | same | nothing (the idle path) |
| live | touched | same | push If-Match S.version, with the sent path (§6 inputs) and L's bytes (`Edit`). A case-only rename is one such write |
| live | gone | same | *vanish*: once R23 agrees, push a tomb If-Match S.version (`Delete`); counted (R11) |
| live | same | newer file | apply R: `Rename(L → layout[k])` when the path differs, and `Write { expect: Is(L) }` when the bytes differ. Counted at an oid key when R's `base` is null; never at an iid key |
| live | same | newer tomb | `Remove { expect: base, proof }`; counted unless its bytes land elsewhere in this batch (R11) |
| live | touched | newer file | **merge the two fields** (below) |
| live | touched | newer tomb | **an edit beats a tombstone**, and a move counts as an edit: push If-Match tomb.version, base = tomb.stamp, with a notice (`Clash`). **A held L loses instead**: `Copy(ours)`, then `Remove { expect: Is(L), proof }`. An unreadable L waits. **A pure line-ending rewrite loses**: the base is L's bytes with every CRLF turned to LF, or every lone LF to CRLF, at the entry's path, a recorded placement whose bytes are L's up to line endings, or a case-only respelling of either (fold-equal: NFC and simple case folding; U7 widened, user 2026-11-27, 791), and L is same: `Remove { expect: Is(L), proof }`, adopt the tomb, push nothing, copy nothing (no word differs). Without L's bytes in hand the Clash stands. On a case-sensitive disk a move between two real folders that differ only by case counts as a respell too (U7, standing since 2026-11-14). For a base with mixed endings the engine reads the base's two forms from a map of every mixed file it has held, keyed by those bytes' hash; the state keeps the forms of every base that names them (`eolForms`), so a restart keeps the test (235h) |
| live | gone | newer file | an edit beats a tombstone: `Write { expect: Absent }` at layout[k], with a notice. Our vanish's 412 lands here. **An R that differs from S only by a placement, or only by its line endings, loses to a writer's delete**: R.path is S.path, a case-only respelling of it (fold-equal: NFC and simple case folding; a same-bytes case-only respell reads as Kalem's own placement, U7), or `layout`'s name for k in the view with S at k; and R's bytes are S's at another path, or S's with every CRLF turned to LF, or every lone LF to CRLF, or unchanged, at any of those paths (U7 widened, user 2026-11-27, 791 and its mirror: a normaliser's rewrite or a changeless re-push carries no word; a mixed S's forms come from the tomb row's map, which the state keeps), with no key change (no adoption, no file holding the base's bytes under another key) and no local file at S's path (a rewrite or another key's file there is no delete), unless the key first went absent with S's path empty and the file there now is another live entry's own file at that path (a download onto it; the engine keeps that first-scan fact in memory, `vanish_bare`, and a restart rebuilds it from the next scan, erring toward the write-back). Once two scans confirm the vanish (until then nothing is written or adopted; a deferral still defers), the tomb goes If-Match R.version, base R.stamp, at R's path, with no notice. The S17, S430, S471, and rewrite branches run first, as before |
| live | gone | newer tomb | adopt. A missing file adopts a newer tomb only on a complete scan: an incomplete one (a directory that could not be listed, or a held scan) can omit a file whose removal is not yet durable, so its absence proves no delete and the tomb waits, like a vanish (L44) |
| none / tomb | new | absent / same tomb | push `IfNoneMatchAny` / If-Match tomb.version, base null (`Create`) |
| none / tomb | absent | file | `Write { expect: Absent }` at layout[k] |
| tomb | new | newer file | R7.3 (keep ours, copy theirs) |
| none | new | file | iid key: **one ident is one file** (below). oid key: R7.3 |
| none / tomb | absent | tomb | adopt |

  - **A held file behind a taken name** (S270). S is live, L is held (R5's broken edit) with the same bytes, and R is a newer file at a path whose fold another local file holds. The rename is skipped and R is adopted: the broken file stays where it is, and the entry tracks R. Waiting would loop, since the other file never moves. A healthy L waits instead (one held only as `Repeating` or write-parked too, S339), because adopting without the move would push a move back against the layout. The skip holds only for a pure move, R's bytes equal to the base: an edited R waits in occupancy, since its write would meet the occupied path every round (S373). The rename's own from-path never counts as taken.
  - **An external id rewrite** (S17). S is live at an ident key, the file at S.path now parses as another key's id, and O at S.path is not `Kalem`. Then no tomb goes at the old key and no claim goes at the new one: both hold `Unparseable`, with the notice "another program rewrote the id line" (§8.4 Key changes). An `Unknown` origin holds too: a hold loses nothing, and a tomb deletes the scene elsewhere. A `Kalem` rewrite is the key change above: the old key tombs, and the new key claims. Gaining a first id is not a rewrite: an opaque or out-of-scope file that now parses as an id moves keys, whatever its origin. A different file on S.path is not a rewrite either: when putting S's id back into it doesn't reproduce S's synced bytes, the file is a claim on a taken name, and R4 (b) dodges it (S65 (b)). The hold stands whatever the old key's vault version: a newer version is never written over the rewrite at the entry's path, or at a fold twin of it on a case-sensitive disk (S630), so the held vanish parks (S430). A newer version another device placed elsewhere still lands there.

    **A fresh id minted beside the entry's** (S471, DQ-A15 (c')). Another program broke the frontmatter while Kalem was closed, so reconcile minted a new id into the entry's own file. When the new id names nothing (no entry, no vault object, no other local file), O is not `Kalem`, the bytes still carry the entry's id outside the minted value, and the bytes with the new id swapped back read the entry's id, the file is the entry's: a Write of the swapped bytes (Expect the current hash), with no tomb and no claim. The key's own pass then pushes the edit. A new id that names a known key stays S17's hold.
  - **Merging the two fields** (S live, L touched, R a newer file):
    - **Path:**
      - if only L moved, L's sent path;
      - if only R moved, `layout[k]`;
      - if both moved, `layout[k]`, since the first write to the key wins. When R's move was only a placement, L's path wins instead (R4).
    - **Bytes:** if only L changed, L's; if only R changed, R's; if both changed, R7.
    - **A held L** takes R's path and bytes (R7.3). When R's path isn't L's, L is renamed there first, so the write's expectation names the file it replaces (a write that expected L at R's path could never apply; S590).
    - **Then:**
      1. `Rename` and `Write` L to the merged state (expect L);
      2. adopt R;
      3. push the merged (path, bytes) If-Match R.version, base = R.stamp, when it differs from R's. The push is `Clash` if R7.3 kept ours, otherwise `Edit`.

    So an edit that meets a move takes R's path, with no copy. A move that meets an edit writes theirs and pushes our path, with no copy. Two moves end at R's path.
  - **One ident is one file.** This applies when there is no entry here, a local file holds X, and the view has a live `f/iid(X)`:
    - rename ours to `layout[k]`;
    - equal bytes: adopt;
    - differing bytes: `Copy(ours)`, then `Write` theirs `{expect: ours}`, with a notice (R24).

    A 412 on our `IfNoneMatchAny` create at an iid key lands here. In first sync, differing bytes go to the Ask (R9).
  - **Unknown idents.** An in-scope file has an *unknown* ident when it is `NoId` once reconcile has run, `Unparseable { ident: None }`, `blake3: None`, or a non-holder of the ident it carries (R0).
    - **At a live iid entry's path,** such a file is that entry's file. It is present and held: no push and no vanish. Only R7.3's repair and the held-against-tombstone row apply.
    - **At a live oid entry's path,** it is that entry's opaque file, pushed like any file once it can be read and passes the send-time check.
    - **Elsewhere,** a `NoId` or `Unparseable { ident: None }` file is a new opaque file at `f/oid(path)` once two successive scans show it so (the second scan's reconcile has had its turn). It is pushed as plain bytes with `ident: null`. A non-holder elsewhere has no key, and an unreadable file waits.
    - **The bounded deferral.** A `NoId`, `Unparseable { ident: None }`, or unreadable file at no entry's path defers only the in-scope vanishes first seen in the scan where it first appeared, or in the scan just before or after it. A move looks like that: one disappearance and one appearance, and a walk isn't atomic.
      - Each such vanish waits (`Deferred`, with a notice naming the unknown file) until that file's ident is known, or the file is gone. An opaque file is pushed meanwhile; once it holds the vanished key's ident, that key moves to its path (R4).
      - A vanish first seen in any other scan is not deferred, so a stray broken or locked file blocks no later delete.
      - **Strays across restarts.** Each persist records those files as (path, size) (`strays`). After a restart, a listed file with the same size hasn't appeared, and defers nothing. An unlisted or resized one first appears in the first scan.
    - **An `Unparseable { ident: Some(X) }` file** that holds X (R0) is `f/iid(X)`'s file.
      - **With a live entry,** it is held, never pushed or vanished: a broken edit stays local, and the other devices keep the last synced version.
      - **With none,** it is pushed at `f/iid(X)` as plain bytes, once its `id:` line reads X (the send-time check). That keeps its key when it parses, and every receiver's `id_line` gives the same X. A receiver's reconcile skips it, as the sender's does. Once it parses, it is the scene X everywhere.

  A held local file (`Repeating`, `Unparseable`, write-parked) is never pushed. Against a newer file it loses (R7.3), and against a tombstone it loses after a copy. While its bytes equal the base it is same, and takes R with no copy.

- **R6 Building the batch.**
  - **Unstashing comes first.** Each stash `.kalem/kept/stash/<id>` is renamed back to:
    1. its key's entry path;
    2. otherwise, the `meta.path` of the opened remote object at that key;
    3. otherwise, `free_name` beside either, when that path is taken.

    With neither an entry nor a remote object, it moves to `.kalem/kept/<time>/stash/<id>`, with a notice. A stash is never pushed or counted.
    Outside first sync, an unstash is never stripped: it runs past the failed-apply park (by path and by key) and the occupancy wait, landing at a free name beside a taken target. Outside first sync, a stashed key is mid-move, not deleted: its row plans nothing but the unstash, with a notice. A batch that strands its stash parks neither the stash path nor the victim's path, and the next round starts at once; a retry stashes a source that failed locked first, so a standing lock fails the first hop and strands nothing (E31).
  - **Order:** copies, renames, removes, then writes. A rename's target is entered only after it is vacated (topological order). A cycle stashes one member and renames it in last.
  - **An occupied target waits** (`Unplaced`). An op waits when its target's fold is held by a local file that this batch doesn't vacate, on any disk. So a batch never makes a local case twin.
    - This happens during a collision's grace, or behind a held local file.
    - Behind a held file it is a permanent hold while that file stays.
    - A rename that waits behind a staying file vacates nothing: an op into its source waits too, instead of meeting that file (S336). A rename that loses its target to another key's op still counts its source as vacated.
    - A key that waits takes its `Copy` ops out of the batch with its other ops, so a lone copy doesn't run every round (S554).
    - A blocker that never moves on its own makes the wait permanent with a reason: it names `Frozen`, like a frozen key (S104). That covers a shadowed or unsafe name (R0, R19), a broken non-holder copy (an `Unparseable` file whose lenient id another file holds, which the engine never pushes, writes, or removes; S301), and the file at a live entry's path whose R object R1 holds as `Unopenable` or `NeedsUpdate` (S302). A wait behind the file of a key that waits `Frozen` this round names `Frozen` too (S376).
  - **Reuse:** an incoming file whose blake3 equals a file this batch removes is applied as a `Rename`, with no blob download. The rename takes the remove's place: the batch never also removes its source path (S632). Debug builds assert one op per source path in every batch, first sync's included (`batch::one_op_per_source`, DQ-A35). Reuse never forms a cycle; it is skipped instead.
  - So no prefix of the batch leaves two live files with one ident (I4).
- **R7 Clashes** (S §2): both sides changed the bytes, from R5's merge or after a 412 re-plan.
  1. **They built on our landed write.** R.base equals the resend's stamp.
     - If L's blake3 still equals the resend's blake3, fast-forward: `Write R { expect: L }`.
     - Otherwise go to step 3 with base = R.
  2. **Same bytes:** `R.blake3 == L` → adopt. The path merge still applies: ours moves to the merged path, and a merged path off R's is pushed If-Match R, as when neither side changed (S230).
  3. **Keep ours:** `Copy(theirs)` in an Apply batch, Persist, then push ours If-Match R.version, base = R.stamp (`Clash`).
     - **A held file never wins** (`Repeating`, `Unparseable`, write-parked). Instead, `Copy(ours)`, then `Write theirs { expect: L }`. The hold stays.

  Two unrelated files at one name have two keys (R4), so no unrelated file ever becomes the next version in another file's chain (U6).
- **The 412 path (R25).** A 412 on a PUT of `f/` key k is a fetch of k:
  1. `Known(Some(c))` and `c.hash` equals the resend's sha256: our write landed. Adopt it, with no GET.
  2. `Known(Some(c))` and `c.version` equals our entry's version: our If-Match named a stale version (a doubt's push). Drop the doubt and plan k again with R = S, with no GET.
  3. `Known(None)`: R3.
  4. Otherwise GET k.
     - **The GET is stale** when its version equals the one our If-Match named, or its object doesn't descend (R8) from the base we rebased on. That is a doubt the 412 proved stale, and no PUT goes out until a fetch serves another version.
     - **A GET answering `NotFound` is stale too:** the 412 proved the key exists, so this is not R3's missing (which needs two listings). The key is a doubt the 412 proved stale until a fetch shows a version of it, including the entry's own (S70, S371). Without an entry it is held (`Frozen`) in a normal round only: in first sync, R9's rules for one-sided files decide it, so a refused first claim may still take R4 (b)'s free name (S723). With an entry it isn't frozen (a freeze kept list-only devices from the listing that revives it): the push's paths idle until a change, so the PUT, 412 and GET don't repeat at once (S357), and the claims that push was vacating for idle with it (S375).
     - **Otherwise** open it (R1), put it in the remote view, and plan k again (R2, R4, R5, R7). A newer write that landed between the 412 and the GET is planned normally.

  At most one 412 re-plan per key per fetch. The results follow from R5:
  - an edit that meets a move takes R's path, with no copy;
  - a move that meets an edit writes theirs and pushes our path, with no copy;
  - of two moves, R's path wins;
  - a move or edit that meets a delete brings the file back;
  - a vanish that meets an edit or a move writes theirs.

  A 412 on `b/<bid>` means the blob is there: no GET, and the pointer goes next (C §7).
- **R8 The `base` fallback: E5.** Notes for E5:
  - In fallback, a doubt goes to the author's repair, and an author that finds its entry replaced re-runs R5 with ours as L.
  - **A 2xx proves nothing there** (C §9). So each rule that waits for a confirmed write must wait instead for a later fetch that shows our stamp at that key. These rules are:
    - an ident-less rename's vanish, and a scope crossing's;
    - a hand-edited id's claim;
    - a fold merge's tomb;
    - a placement's `applying` record, cleared when its `Place` is confirmed;
    - R4 (a)'s vacate-before-claim and (b)'s taken-name check.
  - The liar cases are E5's fake and E6's floor (OPEN K3).
- **R9 First sync beside an existing copy** (S §2).
  - `kalem.yaml`'s `id` must equal `k/project`'s `projectId`; otherwise pause ("This is a different book").
  - Take a checkpoint. Keys are computed locally, so files map without downloads.
  - Copy one-sided files both ways, and record equal (path, blake3) ones (R2). A one-sided push carries the ident a normal push would: the file's id, or the lenient one of a broken file whose `id:` line reads (S145).
  - At a shared key, the vault's path wins: rename ours. That holds for every answer, "Use this copy" included: it pushes our bytes at the vault's path, so a pairing never moves a key, and P4 has no pairing exception (S56).
  - An answer's rename waits (`Unplaced`) when the same batch already lands a file at that fold, by a rename or a new file's write: a batch never lands two keys at one fold (R6, S303).
  - **A same-name pair** is a local file and a vault object at one fold whose keys differ, while neither key is on the other side.
    - It is one file to the writer: each copy's reconcile gave it its own id (`reconcile.rs:497-549`). So it counts as a differing file.
    - Our key is never pushed unless the writer picks "Use this copy". (Commit 5's `apply_first_answer` still pushes ours at a free name under Keep both, so the pair becomes two scenes with nothing lost; commit 6 brings it to this rule: DQ-A38.)
  - Differing files, same-name pairs, and local files the vault tombstoned go into one `Ask(FirstSync{n})`:
    - **Keep both** (the default, R24):
      - `Copy(ours)`, then `Write theirs { expect: ours }`;
      - for a file the vault tombstoned, `Copy(ours)`, then `Remove { expect: ours, proof }`.
      - Against a newer tomb, **a pure line-ending rewrite loses** when the device holds the live base. The base is L's bytes with every CRLF turned to LF, or every lone LF to CRLF, at the entry's path, a recorded placement whose bytes are L's up to line endings, or a case-only respelling of either (fold-equal: NFC and simple case folding). Mixed-base forms come from `eolForms`. L is same: `Remove { expect: Is(L), proof }`, adopt the tomb, push nothing, copy nothing. A move out of the fold, other byte changes, held and unreadable files, and a missing base follow the existing first-sync rules. A missing base means the device keeps no entry for the key (a lost state): the tomb names the base's stamp, not its bytes, so the flip can't be proven the same, and Keep both keeps the file (user 2026-11-27, Shifted 326).
    - **Use the synced copy:** the same without the copies, after the checkpoint.
    - **Use this copy:**
      - push ours If-Match;
      - for a pair, push a tomb at theirs' key If-Match, then create ours (R4 a);
      - for a tombstoned file, a create over the tomb.
  - A move that never landed is lost with the state. The vault's path wins, with a notice.
  - Other name clashes follow R4 (b), a one-sided copy with the smaller key included: it goes at `free_name`, never onto the taken fold (S49). The bulk guard doesn't apply here. Joining an empty folder writes `kalem.yaml` first.
- **R10 Large files** (1 MiB or more; a `Config` value, so the sim can lower it).
  - **Upload.**
    - Push `b/<bid>` with `IfNoneMatchAny` first, unless an entry's pointer or an opened pointer already names that bid. A 412 means it is already there.
    - Before the pointer, check the blob key's write park. A parked blob holds the pointer under its notice.
    - Moves send no blob. E6 adds P §6's rule for rewriting a reused blob.
  - **Download** is pointer, then blob, then verify. A missing blob means retry later: its pending row stays until a fetch opens or supersedes that version, through cached rounds too, so each later fetch reads it again (S351).
  - Deflate only when it shrinks the content. E2 holds whole files in memory.
- **R11 The bulk guard**, last, over the whole plan.
  - **It counts:**
    - each local file the batch removes or replaces whose ident (or, without one, blake3) doesn't land at another path in this batch or already locally;
    - each outgoing vanish tombstone, except an ident-less vanish whose base blake3 a local file holds at another key, an opaque file's old key once it gained an ident (R4), and a fold merge's tomb.
  - Moves are renames and never counted. So trash-then-empty while offline counts, and a double rename doesn't.
  - It trips at n > 50, or at n > 20% of live entries with n ≥ 5 (OPEN U2).
  - **When it trips,** the round applies and pushes nothing. The project stays paused (`BulkDelete{keys}`, persisted) until the writer answers. The trip returns `Ask(BulkDelete { n })` beside the pause. `poll` returns it once per engine, then `Wait`. A reload that finds `Pause::BulkDelete` raises it again from the persisted keys before any other step. `Pause::FirstSync` does the same for R9's `Ask(FirstSync { n })`. `Answer` applies the choice to exactly the persisted keys and clears the pause. After a restart, the tombs are re-opened from `pending` first.
  - **The answers:**
    - **"Keep them"** (the default) re-downloads the vanished files and pushes ours over incoming tombstones (`KeepThem`).
      - **A key change at one path** is the exception: a vanished iid key whose S.path now holds a new key's file, as after reconcile's open-time re-ID (U10) or a restore that reassigned ids. Keep them then puts the old id back: `Write` theirs `{expect: ours}` over that file, after `Copy(ours)` unless the two differ only in their `id:` line. The new key's create never goes, so no `-2` duplicate is made.
    - **"Delete them"** approves exactly that key set.

**Persist points:**
- before an Apply that writes, renames, or removes a file (new files included), and before a placement, with `applying` (R2);
- after each Apply, clearing a received version's `applying`;
- before any push that would pass the lease;
- at the end of a round, if anything changed, the strays included.

A crash in any gap costs at most a GET of each pending key, or a copy whose theirs descends from a write we lost track of (§10 risks). It never costs a version, and a local state the engine made never reads as a writer's change.

## 7. The scheduler (`sched.rs`) and the governor (`gov.rs`)

Both are pure, with `Millis` and an injected RNG.

| What | Rule | Source |
|---|---|---|
| Push due | `min(last change + 10 s, first unsent + 30 s)`.<br>`SceneSwitch(p)` makes p due now; `Hidden` and `Close` make everything due now.<br>A file is read, checked and hashed at send time.<br>A claim is due once the pushes it waits on are confirmed (R4 a), and an ident-less vanish once its create is | S §2; D Clients |
| Push order | By (class, due, path). A cycle of claims goes in key order, once every member can go, and a directory's `_folder.yaml` before its other files.<br>**Class 0:** scenes, Codex and `trash/` `.md`, `_folder.yaml`, `kalem.yaml`, `collections.yaml`.<br>**Class 1:** research notes, `.kalem/stats/`, `.kalem/revisions/`.<br>**Class 2:** `_assets/`, research binaries, `.kalem/ai/`, blobs.<br>"Near a 507, only class 0" is E3's | D Limits (exact list OPEN T1) |
| Fetch | **Own storage (list-only):** a `List f/` every 60 s.<br>**Hosted:** each `RemoteMoved` hint arms a `Changes` call at its arrival + 1.2 s. A call that starts at s answers every hint that arrived by s − 1.2 s.<br>Plus one GET per doubt not proven stale at +60 s.<br>A collision's grace settles at +60 s on the current view with no call, unless a hint or a cursor move is pending (R4) | C §5, §9 |
| Rescan | Local only:<br>- on open (hash all);<br>- every 10 min;<br>- on `HookDead` (after re-subscribing);<br>- after two `Stale`s on one path;<br>- once more right after a scan that found a *new* vanish candidate (absent in this scan, present in the previous one) or a new file without a usable id (R23, R5).<br>A standing candidate triggers nothing more: a `Deferred` vanish, a `Frozen` old key, a vanish waiting for its create, or one behind a bulk pause.<br>**A failed apply** (`Failed`, a locked file among them) rescans nothing at once. Its paths park, with the notice "a file is locked or can't be written; sync retries when it changes", and retry on a change at the path, on Retry, or at the 10-min rescan. It is a standing hold, so Idle holds (S37) | S §2; A #51 |
| Repetition detector | **Per file** (R17).<br>**Origins.** A change is `Kalem`, `Other` (the watcher, a reacting write, or a scan-found change under `.kalem/` outside a HookDead catch-up) or `Unknown`.<br>**Counting.** When a file is due, any `Kalem` change since its last confirmed state resets the count to 0. Otherwise any `Other` adds 1, and `Unknown` alone leaves it as it is. Applies don't reset it.<br>**Holding.** The third `Other` change in a row is held instead of pushed (`Repeating`). The hold blocks pushes only, and the held file never wins a clash.<br>**Release.** A `Kalem` write to that file, or Retry. There is no time release | P §9.1.11, `PLAN.md:1057`: "is held" (OPEN U3) |
| Governor: backoff | One per remote, shared by every engine on it. Reads and writes keep separate states.<br>`Busy`, `Lost` or `Refused` pauses its class for `max(Retry-After, 2 s)`, doubling to **1 h**, ±20% jitter. A success resets only its own class.<br>`NoResend` backs off nothing: it parks (R21). The per-class split is provisional (K6(a)) | C §6 (R11) |
| Governor: E3 | Budget scopes, the edge rule, sticky stops, hash mismatch, quota and the pace join the same `Governor` | C §6; P §11.2 |
| Retry | Releases `Repeating` and `Unopenable` holds, and resets the backoff (provisional, K6(b)). It never clears a park, `Pause::NoResend` or `NeedsUpdate` | C §6 |
| App update | A changed `Config.app_version` allows one try for each park whose release is the app version, lifts `Pause::NoResend`, and re-reads `NeedsUpdate` objects once, including one a 412's GET found (S354).<br>A reload under another `app_version` releases every park made under the other app, as the update would have, and restarts the cursor: a crash between the update and its persist loses nothing (S352) | C §6; C §1 |

**Idle:** after convergence, nothing is dirty, `pending` and `applying` are empty and no collision stands. `poll` returns `Wait(next fetch)`. Own storage makes only its scheduled `List` calls, a hosted-dialect engine makes 0 ops, and scans run at cadence. That holds with a standing hold too.

## 8. The property test

**8.1 Tools.** A seeded SplitMix64 and a greedy chunk-then-single-op shrinker, both in `sim/`. There is no proptest, for three reasons: it would change `Cargo.toml`, the stateful world needs its own shrinking anyway, and tier 2 needs the same generator.

**8.2 The world.** 3 devices, one `MemRemote` (hosted-like or list-only, by seed), one clock and one oracle.
- **Determinism.** The world derives from the seed:
  - the PK, and so every `VaultKey` (`identKey` included);
  - the `rpid`;
  - every `DeviceId`;
  - the list-only ETag salt.

  Only the driver makes production keys. Seal prefixes stay random, and decisions never read sealed bytes.
- **Each device** has an `Engine`, its own `Governor`, its last persisted state and device files, an app version, and a `MemLocal`:
  - files, `trash/`, `.kalem/conflicts/`, `.kalem/kept/` and `.kalem/kept/stash/`;
  - checkpoint snapshots;
  - content with an `id: <ident>` first line, and the sim's `ident_of`, `in_scope`, and `id_line`. These have the same scope shape as reconcile's, including `.md` files outside the scope (`templates/`), `.markdown` research notes, `Unparseable` with its lenient id, and an `id:` spelled so the parser reads it and `id_line` doesn't;
  - **a reconcile model:**
    - id-less and duplicate-id adoption within the scope;
    - "the holder from the previous scan keeps it, else the first by `path_key`", with the previous scan's paths relocated by sync's applied renames and dropped by its removes, as `sync_apply` does;
    - no previous scan on open (U10), but the opaque seed;
    - adoption fails on a locked file;
    - no adoption at a received opaque path while its bytes are the base;
    - an unparseable file with no previous version is skipped, never adopted, and a kept one reports its kept id;
    - its adoption writes are reacting writes;
  - **a hook model:**
    - a command's writes reach it at once as `Kalem`;
    - other programs' changes reach it through the watcher as `Other`, 300 ms late and sometimes dropped, except under `.kalem/`, which only a scan sees;
    - `HookDead` drops the hook until the engine re-subscribes;
  - Kalem's side writes: a stats row per simulated minute of editing, and `_folder.yaml` rewrites on binder ops;
  - a line-ending style (CRLF on D0, LF on D1, mixed on D2);
  - **D0 is case-insensitive.** It keeps an existing directory's spelling when a file moves into it. A case-only folder rename on D0 renames the directory itself. D0's `Rename` and `CaseRename` also run inside a folder whose vault spelling differs from D0's disk.
- **Per seed:** a dialect, and History off on 1 device in 8.
- **Hosted delivery** (C §5):
  - after each committed write, a `RemoteMoved` goes at once to every device, unless one went out for that vault in the last second;
  - a `DropPing` fault loses some;
  - a minute poll compares cursors.
- **Interleaving:** each tick advances one device by one `Step`.
- **Ops**, picked by index so a shrunk list stays valid:
  - **writer actions:**
    - `Edit`, `Create`, `Rename` and `CaseRename`;
    - `FolderRename` (a case-only one too, on any device) and `FolderMove`;
    - `Swap`: renames forming a cycle in one push window;
    - `Trash`, `Restore` and `DeleteForGood`;
    - `EditId`: the writer hand-edits a scene's id line (only in a scene Kalem can read: a file whose frontmatter doesn't close is skipped, S490);
  - **other programs:**
    - `ExtEdit` (one variant strips the `id:` line);
    - `ExtBreak`, including variants that destroy the frontmatter fence or the `id:` line, and one that also rewrites the `id:` line, to a new id or to another scene's id;
    - `ExtNew`: an id-less `.md`, a broken `.md` (with no `id:` line, or with a fresh one), or a non-UTF-8 note with no frontmatter dropped into `research/`;
    - `ExtLock` and `ExtUnlock`: a read-only file, whose adoption keeps failing;
    - `ExtDelete`;
    - `ExtRename`, including across the scope (`research/x.md` ↔ `x.txt`, `templates/` → `manuscript/`) and into a folder spelled in another case;
    - `ExtCopy`;
    - `Normalize`;
    - `ExtLoop`, which also rewrites a `.kalem/stats/*.csv`;
  - `BigFile` (including two files with one bid, and an A→B→A revert), `ConcurrentEdit(2–3 devices)`, `Tick(100 ms..15 min)`, and hints;
  - the faults of §4, plus `DropPing`, `TornScan` and `HookDead`;
  - `Crash(d)` at any step boundary of any device, including between a commit and `finish()`, after k of n Apply ops, between an Apply and its Persist, and between a placement and its `Place`; and `LoseState(d)`;
  - `Answer`, `Join`, `Resolve`, and `Update(d)`.
- **Sequences the generator favours**, each with a receiver offline across it or fetching midway:
  - Trash then DeleteForGood;
  - Rename twice;
  - Rename, then Create at the old path;
  - Trash then Restore;
  - Trash T, then Rename P→T;
  - Swap, including one with a held or write-parked member;
  - two devices moving one file while partitioned;
  - DeleteForGood on one device while another moves the file;
  - an edit while another device moves the file;
  - two devices creating one name, or trashing two files, or two folders, with one name;
  - one new folder created on two devices, in one case or in two;
  - a folder case rename on D1, then a new scene in it on D0;
  - `ExtBreak` then `ExtRename` or `Rename`;
  - `ExtBreak` of Y at q (id line kept), `ExtRename` q→r, then `Rename` of X p→q on the same device;
  - an `ExtNew` of a broken file next to a DeleteForGood, and a stray made before a `Crash`;
  - a file with no usable id (`ExtNew`, `ExtLock`), synced, then fixed or edited on another device;
  - a crash between Apply and Persist while another device edits, moves or deletes that key for good;
  - a placement racing a DeleteForGood or a writer rename of its loser;
  - an ident-less rename, renamed again before its create;
  - `EditId`, and a scope crossing;
  - a rename of a scene, a research PDF or an `_assets` image onto a shadowed, reserved or NFD name.
- **Content:** each edit appends a unique synthetic marker line `m:<dev>.<n>` in the device's line-ending style. No names (CLAUDE.md, the content filter).

**8.3 Invariants.**
- **I1.** Edits only append, so W descends from V exactly when `markers(V) ⊆ markers(W)`.
  - Every marker a writer ever saved must be in some device's live file, `trash/`, a conflict copy or `kept/`. A marker found only in `kept/` must also be in the write log, or come from a logged exempt act.
  - **The one exemption** is the exact marker set of the bytes a recorded writer act dropped:
    - a delete-for-good or `ExtDelete`: the bytes that device had;
    - "Delete them": the bytes at approval;
    - "Use the synced copy": the overwritten or removed local bytes;
    - "Use this copy": the displaced remote bytes;
    - a resolution: the discarded side.
  - **I1b:** every exempted drop that a receiver applied is in that receiver's checkpoint, or in its `kept/`.
  - **I1c:** a batch that replaces or removes a local side whose bytes are neither its base nor a version of the file's own key (the key its id line names, or a key whose entry or record stands at that path, followed back through the batch's renames; S411, S412) has a `Copy` of exactly those bytes on that device at or before it: a conflict copy the writer can see, not only `kept/` or the checkpoint (S398). A line-ending-only side owes no copy: the dropped bytes are the base with every CRLF turned to LF, or every lone LF to CRLF (the tomb row's line-ending rule), read either way: from the dropped bytes, or, for a mixed-ending base, from the base version's own plaintext. The base is the entry's at the dropped path or, when none stands there, that of the one entry at a case-only respelling of it (fold-equal), and only when that entry is the dropped file's own key (U7 widened, user 2026-11-27, 791). An id-only put-back owes no copy: the batch wrote the dropped bytes back with only the id value changed, from an id no version or entry holds (one reconcile minted) to the ident of the key whose entry stands at the path (S530, for S471).
- **I2.**
  - **At the start of quiescence**, every hold on every device must trace to a cause in the op and fault log:
    - `Repeating`: 3 changes in a row to that file whose origins were only `Other`, with no command write between;
    - `Unopenable`: an object the world corrupted;
    - `NeedsUpdate`: where the `Newer` knob fired;
    - `UnsafeName`: a generated unsafe name;
    - `Shadowed`: a device that holds two local paths of one fold;
    - `Frozen`: a key whose local file is held as `UnsafeName` or `Shadowed`, or an old key whose new key's file can't be pushed (any key change, R4);
    - a waiting claim (R4 a): behind a `Frozen` or write-parked key, or a key whose file is held `Unparseable`, `NeedsUpdate`, or `Unopenable`, while that hold stays;
    - `Unparseable`: a file `ExtBreak` or `ExtNew` broke, or a copy that `ExtBreak` or `ExtLock` left a non-holder;
    - `Deferred`: a vanish first seen within one scan of an unknown-ident file's appearance, dated from the op that created or broke that file, while it stays unknown;
    - a park or `Pause::NoResend`: the `objectMax` or `NoResend` knob;
    - a doubt: while `ServeOld` or `ListLag` was active on that key;
    - `Unplaced`: within a collision's grace, under a stale-read fault on one of its keys, or behind a held local file.
  - **Quiescence:**
    - heal the faults (except `CorruptAtRest` and `Newer`) and restart crashed devices; a `DropWithReceipt` still armed is disarmed, since the dropped blob comes back only in this one heal (E6 L5 open triage);
    - answer every ask with its default;
    - tap `Retry`, and tap it again on a device that shows the pause later: the first tap goes out before a device has heard of an epoch change the last op made, and the hold that follows lifts only on Retry (`I-epoch`; the HistoryProof mix's I2, E6 L5);
    - `Update` each device once;
    - leave unsafe names, shadows, broken files, and locked files as they are;
    - run passes of 61 s until 3 in a row make no object op, no local write and no scan beyond cadence. More than 50 passes means "did not converge".
  - **Then:**
    - **Equal maps.** The synced maps (path → bytes) are equal on all devices and equal the remote's opened live objects, by `meta.path`. On D0, directory segments compare by fold. Excluded, each with its reason:
      - never-sync paths;
      - the permanent holds:
        - `UnsafeName` and `Shadowed`, with the keys they freeze;
        - a broken edit held as a live entry's file (`Unparseable`, or an unknown ident at the entry's path), while it stays: the others keep the last synced version. An opaque file, and a broken file with no live entry, sync and aren't excluded;
        - a non-holder copy reconcile can't re-ID (broken or locked), while it stays;
        - a file that fails the send-time client check (a kept file whose `id:` line doesn't read its kept id), while it stays;
        - `Deferred`, while its unknown file stays;
        - `Unopenable`, while the object is `CorruptAtRest`;
        - `NeedsUpdate`, while the newer object stays;
        - an old key `Frozen` behind a new key's file whose hold is permanent (any key change, R4);
        - a claim waiting behind a key whose file is held `Unparseable`, `NeedsUpdate`, or `Unopenable`, while that hold stays;
        - `Unplaced` behind a held local file;
        - an entry whose apply keeps failing on a file the world keeps locked, while it stays locked (S37). A failed apply's parked path arms no push round of its own; it waits for a change there, Retry, or the cadence's rescan (S592). In first sync, a stripped rename's key waits as a whole, its write, copy, and adopt at the target too (S594). Each such key carries the park's notice in `Status.key_notices` while its path stays parked (S552), and so do the entry and the local file standing at a failed op's paths when the op has no applying record (an R4 (b) dodge; S631), and a key whose own file (R0) is still locked at the end is excused from I2 and the waits (S571), only with that notice. A `Frozen` or occupied-target wait is excused only with the key's notice too (R19's or R6's; S617).
    - **L1:** no two live remote objects share a fold.
    - **L2:** for each folded directory, every live remote path spells it one way. A split whose placement waits (`Unplaced`, "a target is occupied") behind a shadowed case twin whose key carries R19's notice is excused (S570, E14). So is a split whose every straggler is held on every holder: R16's broken notice with the key's broken file on the device (at the entry's fold, or where that device's own rename put it), or R19's frozen notice with two files reading the key's id (124h; E4 1b's L2-A). And so is a hosted split owed its heal: every straggler is held live somewhere and quiet everywhere (not pending, parked, or noticed), and no holder has scanned since the directory grace could settle; collisions arm no wake, so the 10-minute rescan places it (E4 1b's L2-C, pinned by a heal run).
    - Every entry's base matches its bytes.
    - **Nothing is left waiting:** no pause, doubt, park, stash, or `applying` record, no non-permanent `Unplaced` or `Deferred`, and nothing in `pending` except the permanent holds' objects. A failed apply's park on a file still locked counts as permanent.
    - **Scans at cadence.** From the start of quiescence, each device scans only on open, every 10 min, on `HookDead`, after two `Stale`s, and once per new candidate or new file, and `poll` returns `Wait`. On hosted, the last loud pass may scan once, or three times on a device that read a History head there: the fetch that heard it, its confirmation fetch and the release round each scan (E6 L5 open triage). The idle pair checks the same with a `Deferred` vanish and a bulk pause standing (§8.4).
- **I3.**
  - **Every engine `Remove`** cites a tombstone in the write log at that key whose key log descends from the removed version's stamp.
    - The removed bytes equal the entry's base, are the base up to line endings at a recorded engine placement or its fold-equal respelling (S721), or were copied by the same batch (a held file losing to a tombstone, or first sync's Keep both, or R5's file at the fold of an entry whose file reads an ident no key of the device knows; S613).
    - A checkpoint holds them, or they moved to `kept/`.
    - A fetch during `ServeOld` that found a real, descending tomb is fine.
  - Every overwrite of an unchanged file by a null-`base` file has a tombstone between the two in that key's log.
  - **Every engine `Rename`** is one of:
    - a move to `layout[k]` (R's path, a loser's `-n` name, a trashed folder loser's directory, or a folder's layout spelling), placed after the grace as judged from that device's fetch history, or at once when it applies a newer R: R's version is newer than the entry, the device has no entry for the key and R's version came from another device (R6's reuse delivering a key it never held; S695), or a key the batch's applying record ties to the source, which no path-found source named, applies R's same-op remote move there — a tomb and a live entry sharing the source, a key change applied as a rename, or an id-keyed file with no entry at the source — with the device holding no entry for the key, or its entry stamp older than R's latest, or the grace settled, and the source file carrying the key's id or a live version's bytes (S698);
    - a fold merge's rename to the winner's spelling;
    - a cycle's stashing or an unstashing;
    - a reuse rename (equal bytes of an ident-less create and tomb);
    - a collision rename (R4 b);
    - an exile's move back (job 4): on a case-sensitive disk, the key's file at the entry's path with a directory spelled in another case, out of the id scope, with the base's bytes, alone in its fold, moved back to the entry's path, after the grace when the view spells a prefix two ways.
  - **Every tombstone in the log** traces, by stamp, to one of these on its writer:
    - a writer delete; for a tomb over another device's placement-only version R (R5's :798 rule), at S's path — R's base, with R's bytes — and the act names the tomb's key;
    - an external delete confirmed by two scans;
    - an ident-less or scope-crossing vanish, sent after its create landed; an unpaired crossing (an edited file moved out of the id scope, which R4 can't pair) in either order, its create carrying every marker of the replaced version (S653);
    - a key change's old key (a hand-edited id, a new id from reconcile, an opaque file that gained an ident), sent only once its new key's file could be pushed; for a tomb over another device's placement-only R, the change sits at S's path;
    - a fold merge;
    - first sync's "Use this copy" on a same-name pair;
    - a re-key dedupe on a case-insensitive disk: an `oid` key whose bytes are a byte copy of an earlier version of a key with an ident (another device's move out of the id scope made it) retires when this disk folds its path back into scope (S393), or, on a case-sensitive disk, when this device's own batch placed the file at an in-scope spelling of its fold, as the layout's one folder spelling does (S452).

    On a case-insensitive device a writer act at the tomb's fold counts as at its path when it names the tomb's key (S391, S392).

    An external delete may follow a move by anyone: a move that keeps the `id:` line keeps the key, and the clobber is what deletes (S450). A whole-file replacement's tomb and the replacer's adoption-create land in either order; a create that lands after the tomb carries every marker of the version the tomb replaced (S451), at the broken file's move target or its R4 (b) dodge, at any spelling of the fold (S611). Another program's rename onto a file's path while the file stood there is an external delete of that file, however it came there (S610). A key change into a key the vault already holds, joined with the old key's bytes in a standing conflict copy, is the old key's key change (S612), in either order, and after a move to another key (S650). Another program's rename of a broken scene onto another scene's file deletes that scene: the file is the key its lenient id names (R0), and its bytes are held and copied there (S651). Another program's copy over a moved file is an external delete too (S655). An opaque key's file that gains an ident by reconcile's adoption is a key change when the new create carries every replaced marker (S654). Another program's rewrite or break of a file, dodged by this device's batch in the same op (an op's poll follows its act), is a key change when the create at the dodge target carries every marker the act added and every marker of the version the tomb replaced (S690). A scope crossing dodged more than once, each rename starting where the last ended, is sent after its create landed at the chain's end (S691). Another program's strip or break of a scene, then its rename onto another scene's file, deletes the first scene when this device pushes the second scene's version from the moved path with every replaced marker, in either order (S692). On a case-insensitive disk the sim records another program's overwrite where the disk lands it, at the disk's folder spelling (S693).

    A `TornScan` never produces one, nor does a rename to a held name, nor an `ExtBreak`, whatever it does to the `id:` line.
  - **A fold merge's `Write`** has the loser's bytes in a copy on that device.
  - `Hide`, `Gone`, `ServeOld` and `ListLag` never cause a removal without a real, descending tombstone.
- **I4.**
  - No Apply prefix on any device has two live files with one ident. This is checked at every op, and after every crash inside a batch. A twin another program makes in a locked file (it pastes another scene's id) stays held until the file unlocks (R0's stay-held); an engine write that landed at a twin path after the twin formed still fails, and a write over a file that already read the twins' ident (the holder's own version) doesn't count (S694, S696).
  - No reconcile adoption during a session re-IDs a synced file. On open, a re-ID is accepted only by reconcile's own rule (OPEN U10).
  - No device adopts an opaque file it received while the file is unchanged. A received write counts as adopted when the device's final file at that path (by fold on an insensitive disk) reads an id and, with reconcile's inserted id line taken out, gives back exactly the written bytes, at any spelling of the write's fold (S656). The sim records each reconcile adoption (the path and the bytes before the id went in), so an adoption of a received write counts at any op, not only at quiescence (S534, replacing S499's undo test).
  - The remote holds one key per ident by construction. The check is the extra "every object at `f/iid(X)` carries X".
- **Progress** (these make "converged" mean the right side won):
  - **P1 No needless displacement.** Along each key's write log, every live object W that doesn't descend from the live object V before it needs one of four causes:
    - W's writer made a writer op on that file (from the op log) that V's writer hadn't adopted when it wrote V, and holds a copy with markers(V). Bytes or paths an engine Apply or placement left never count;
    - W is a recorded exempt act. Another program's strip of a file's markers, or its break and re-create of the file, is one: the markers it removed are that program's change, as `ExtDelete` is under P3 (S65);
    - W's writer crashed holding an unconfirmed write of that key that V descends from (K2).
    - W is a first sync's "Use this copy" push of that key (R9): the writer chose this copy over the vault's. "Keep both" and "Use the synced copy" never push ours over the vault's, so a displacement in their round is a bug (S55).

    Pushes tagged `Doubt` count as descending when V's stamp is older than W's base.

    A displacement with no cause whose dropped markers are all live on the vault in another key's file is `P1-kept`: the words survive, only the history is wrong (S492; the annoying kind).
  - **P2 Copies need a cause.** A non-exempt marker found only in copies or `kept/` must trace to one of:
    - a P1 displacement;
    - a Keep-both answer, or Keep them on a key change at one path (R11);
    - one ident is one file;
    - a held file losing to a newer file or a tombstone;
    - a fold merge;
    - the K2 crash case.

    On a held file, copies per hold are at most the remote edits of that file during the hold.
  - **P3 Deletes stick.** A writer delete of a file leaves it absent from every live tree at quiescence.
    - It covers DeleteForGood, `ExtDelete` (U1) and "Delete them".
    - It doesn't hold in these cases:
      - a writer op on another device changed the file's markers or path before that device adopted the delete (engine applies and placements never count); the op names the file by its key, wherever that device keeps it, and its new marker is in a version of the key stored at or after the delete (S697);
      - a later act touched the file no later than its return (its first stored live version at or after the delete, and after the key's first stored tomb there when one landed: a version a tomb then went over brought nothing back; with no such version any later act counts);
      - the writer answered "Keep them";
      - its vanish is `Deferred` behind an unknown file left in place;
      - a copy holding its id, which reconcile couldn't re-ID (broken or locked), stayed and took the id over;
      - its remove waits behind another program's lock: some joined device still holds the path, and on every device holding it the path is locked at the end, the key still waits, and the remove was tried (S37's park; S453);
      - its device lost its vault state before any tomb of the key went from it (S495);
      - its device lost its sync state before the delete and got no answer from the vault between (a list or feed call answered `Lost` is no answer), so first sync downloads the live file back (S699; accepted limit L7);
      - another device's newer version landed before any tomb from the deleting device, which wrote those bytes back: an edit beats a delete, and the newer version must carry a writer's change — a marker the deleter lacked, or a writer's rename that moved the file there out of its fold (a case-only respell is no move, U7; `rename_leaves_fold`) (S496);
      - another device's version carrying a writer's change (a marker, or a move out of the fold) landed before the delete, which the deleting device never adopted, so the newer file won it back (S701);
      - a later act on the deleting device brought the key back at another path (the act's key, R0; S497);
      - a writer's rename on another device moved the scene's file out of its fold before that device adopted the delete, and its push landed over the tomb — the deleter wrote the push's bytes back, or a version descended from that push: a move counts as an edit, and a case-only respell is no move (S700; U7);
      - the deleted file was a later-born same-id twin of the key's file, which stood elsewhere on the device from before the twin appeared until after the delete (S702);
      - the key's return — its first stored live version at or after the delete — came from another device's writer act on the key whose change it carries (an act names the key by its id, or, as another program's id strip that leaves an id-less file, by the key's id read at its path just before it, which reconcile gives back; s95l): a marker the deleter lacked, or a rename out of the fold to the pushed path, exact or dodged, that the sender never sent before and no tomb undid after (S703; S497's sibling for another device);
      - the deleted file was a stale copy: the vault's latest live version sits at another path, and the ident still reads there on a joined device right after the delete, backed by a stored live version. A version stored at or after the delete must carry the surviving base's exact bytes at a fold-equal respelling of its path (S704);
      - the delete reached the vault (the key's latest version is its tomb), but the tomb rotted at rest: every joined device still holding a live entry for the key has it pending as unopenable, with the notice "the object cannot be opened" (S705);
      - a writer act on the deleting device made a same-id copy of the file elsewhere before the delete (another program's copy carries the scene's id), the copy read the id there from then until after the delete, and the key's first return is that device's push from the copy's path: of two files carrying the scene the writer deleted one, and the other stays (S706, S702's mirror);
      - the delete reached the vault, but every joined device still holding a live entry for the key keeps it frozen behind its own held name (R19): pending frozen with the notice, behind a shadowed or unsafe file carrying the key's id at a fold where a writer acted, and nothing of the key was stored at or after the delete (S708);
      - another program's same-id copy took the key on another device after a crash: that device's writer had moved the original (unsent; a move beats the delete, U7), the crash left reconcile no previous scan and no file at the seeded path, so U10's holder rule gave the id to the copy, and the moved file lives on under a new key; the return is the copy's unchanged bytes from its path (S709).

      A rewrite that changes no marker (a normaliser) doesn't count.
  - **P4 Names stick.** A rename or a create of a file onto a name leaves it there on every device at quiescence. The exceptions:
    - another device's writer path change at that file's key landed first. An engine placement doesn't count, unless the new name was that placement's name. It still counts when the layout later placed that name elsewhere, or when this device's later pushes at the key built on it (S454; a move racing a move only). Landed first means stored, in the write log's order, before this device's first stored push of the key at or after the act (or that push never stored), and the key's create is never a rival (S531, S573);
    - a later act moved or deleted it. A later act on another device counts by key (R0): a create, a rename, or an edit that gave its path the key's id, made after this act's name landed, whose push of the key at that path landed (S533). When the devices split on the name (the act's device holds the act's file there, another device holds another key's file, and the vault's object there is not the act's key), another key's later rename onto the name doesn't count (S574);
    - a case-only respell with the base's bytes, or with only their line endings flipped, lost to a delete (U7's exception, widened 2026-11-27): the key's latest version is a tomb another device stored, and no joined device holds the key live (S707);
    - its device lost its vault state before its write landed;
    - the vault had tombed its key before that device's first-sync answer, and the answer's batch ("Keep both" or "Use the synced copy") removed its file citing the key: no stored live version follows and no joined device holds the key live (R24; S710);
    - the new name is held (`UnsafeName`, `Shadowed`); then it must stay at its old path on every other device;
    - it lost a collision to an oid object or a smaller key, or its folder's spelling lost to the layout's;
    - R5's join copied its never-synced file aside, and that conflict copy, with the act's bytes, still stands in the writer's tree (§10: the name belonged to the copy; S493);
    - it is a case-only folder rename made on D0 (U8);
    - its key is `Frozen` or write-parked, or its claim waits behind a key held `Unparseable`, `NeedsUpdate`, or `Unopenable`;
    - its own file was held `Unparseable` when R's newer version took R7.3's held arm, and the held bytes stand in a conflict copy on that device (S572);
    - a later act's push of the key landed at R4 (b)'s free name (the act's stem plus `-N`) because another key's version held the fold (S614);
    - it lost to a recreation of the key on the device that deleted it, under R7.3's `tomb | new | newer file` row (S615);
    - it was made while its device had no entry and held the key `Unopenable` or `NeedsUpdate`: the join's "one ident is one file" puts the vault's path back (S616);
    - a stale-read fault was on one of the collision's keys;
    - another program rewrote its file's `id:` line to a live scene's id before the name landed, and the dodge and the key change's tomb both landed: the file became that scene (S24).
- **Extras:**
  - `(device, counter)` pairs are unique per vault across crashes and lost state.
  - Along each key's log:
    - stamps strictly increase;
    - an edit's or tombstone's `base` is the previous object's stamp, and a create's `base` is null;
    - every object at `f/iid(X)` carries `ident: X`;
    - every object at `f/oid(p)` carries `ident: null`, and its `meta.path` folds to p's fold.
  - No PUT's plaintext (its `meta.path` and content) equals what the remote held at that key when it was sent. The exceptions are pushes tagged `Doubt` and resends of the same sealed bytes (C §4.4).
  - **Parks, by key (`f/` and `b/`).** No request repeats for a parked (key, lane) until its release event, across `Crash` too. While `Pause::NoResend` holds, no `List` or `Changes` goes out. `LoseState` is the one allowed resend.
  - No push for a `Frozen` key.
  - No claim is sent before the pushes it waits on are confirmed, and no member of a cycle is sent while another member can't be.
  - No push from D0 carries a folder spelling that only D0's disk has, whatever kind of push it is.
  - No push's bytes fail R1's client check on another device.
  - No ident-less vanish is sent before its create is confirmed.
  - No conflict copy's theirs descends from a write of the holder that was unconfirmed at copy time, unless the holder crashed with that write unconfirmed.

**8.4 Scripted scenarios** (deterministic). Each named scenario is crashed after step i of device d for every (d, i), then reloaded, quiesced and checked.
- **Writes:** lost, dropped and delayed writes; keep ours; an edit beating a delete tombstone.
- **Crash between Apply and Persist** (ruling C). Each device crashes after its Apply, before its Persist, while another device acts on that key:
  - D1 renames X, D2 applies it and crashes, then D0 deletes X for good: X stays deleted;
  - D1 edits X, D2 applies it and crashes, then D0 edits on top: D0's edit stays live, with no copy;
  - the same with another device moving X instead;
  - a fold merge crashed between its rename and its `Write` while the loser is tombed: the `_folder.yaml` doesn't come back;
  - an unstash to the path it was being applied to while the key is tombed: the file doesn't come back;
  - a received id-less `.md` written as a new file, crashed before its Persist, then reopened: no adoption, one file, and the reload adopts its entry from `applying`;
  - D1 adds a research PDF, D2 writes it as a new file and crashes, then D0 edits it: D0's edit stays live, with no copy and no PUT from D2;
  - the same with a new scene (an iid key): no copy.
- **Moves** (each asserts one PUT per moved file and no copy):
  - two devices moving one file while partitioned: R's path wins, and the other device follows;
  - an edit racing a move, in both landing orders;
  - a move beating a DeleteForGood, in both landing orders;
  - a swap with a concurrent edit at one member;
  - a swap with a held member, and a swap with a 413-parked member: neither member is sent until both can be;
  - a swap crashed between its writes, once with a receiver past the grace and once without;
  - Rename, then Create at the old path, with a writes backoff after the first push (vacate before claim);
  - Trash T, then Rename P→T;
  - P→T→U while offline;
  - a case rename: one key, one PUT, no tombstone;
  - a rename to a shadowed name and to a reserved name: nothing is sent, and the other devices keep the old path;
  - a torn scan during a folder move: no tombstone.
- **Names:**
  - two devices creating one name;
  - a move onto a name taken at the same moment;
  - two trashes with one name, as two files and as two folders: the folders split, and restoring each puts it back under its own parent;
  - a placement racing a DeleteForGood of its loser (the delete sticks) and a writer rename of its loser (the rename sticks);
  - a placement whose loser the writer renames to a reserved name before its `Place`: no `applying` record at quiescence;
  - a collision whose loser's writer edits it every 15 s for 10 minutes: every receiver places it by t0 + 60 s plus one fetch;
  - one new folder on two devices: a fold merge, with every child listed. It runs once with the loser's holder partitioned until the other two have merged it;
  - a folder swap in flight, seen by the old writer of one `_folder.yaml` (no merge).
- **Folder spelling:**
  - a folder case rename on D1 (Ch1 → CH1), received on D0; then a `node_create` and a binder op in it on D0. One directory everywhere, and D0 pushes `CH1/…`;
  - a case-only "Rename file to match title" of a folder on D0: nothing syncs, and D0's next edit there keeps the old spelling;
  - one new folder made as `Notes/` on D0 and as `notes/` on D1: one spelling and one folder id everywhere, and no second file with the winner's id;
  - a D0 title rename within its directory, and a case-only file rename, inside a folder the vault spells otherwise: each push sends the vault's spelling.
- **Key changes:**
  - a hand-edited id: tomb, then create, counted once;
  - a scope crossing out of the scope (`research/x.md` → `x.txt`) and into it (`templates/` → `manuscript/`);
  - an ident-less rename with a backoff and a crash between its create and its vanish, and renamed again (a→b→c) before the create;
  - a research PDF and an `_assets` image renamed to reserved, NFD and shadowed names: no tombstone;
  - an ident-less rename onto a key holding a `CorruptAtRest` object: the old key stays `Frozen`;
  - a hand-edited id onto a shadowed name: the old key stays `Frozen`, with no tombstone;
  - an `ExtBreak` that rewrites the `id:` line, to a new id and to another scene's id: no tombstone, and the scene stays at its path elsewhere;
  - **files with no usable id** (ruling A): a non-UTF-8 note, a broken `.md` with no `id:` line, a locked id-less `.md`, and a broken `.md` with a fresh `id:` line. Each reaches every device, and no device adopts one it received. Fixing or editing one on another device makes it a scene everywhere: the opaque ones by one key change, the last at its own key.
- **Deletes:**
  - a DeleteForGood racing an edit elsewhere: the vanish's 412 writes theirs;
  - the bulk guard's ask and answer, with a restart while paused;
  - a missing object.
- **First sync and lost state:**
  - the three first-sync choices;
  - a same-name pair with different ids, under each answer;
  - `LoseState` on D1 after D0's DeleteForGood landed: Keep both leaves the file deleted everywhere, with a copy on D1;
  - `LoseState` after a move landed (no special rule), and during a swap with a stash;
  - `LoseState` under `ListLag` (no counter reused).
- **Stale and refused reads:**
  - a doubt under `ServeOld` on both dialects, with at most 2 PUTs per key per fetch interval;
  - **hosted: a third write lands between a 412 and its GET**, and is planned, not held;
  - a 400 on a GET, and a 400 on a `Changes` call;
  - a `NeedsUpdate` object (each of envelope byte 2, an unknown kind and `rule: 2`): never applied or overwritten, and exactly one GET per app version across all the crash runs.
- **Refused writes and blobs:**
  - a 413 park: 10 oversized edits (0 PUTs), a restart (no resend), then a shrink under `max` (one PUT);
  - **two files with one oversized bid:** one refused PUT in total;
  - **an image reverted A→B→A:** 0 blob GETs.
- **Local problems:**
  - a broken-frontmatter scene and a non-UTF-8 research note, while another file is deleted for good;
  - **a stray broken `.md` and a non-UTF-8 note with no frontmatter appear, then a DeleteForGood in a later scan:** the delete and both files reach every device;
  - **a stray cp1252 note made before a `Crash`, then a DeleteForGood whose second scan falls after the restart:** the delete reaches every device;
  - **`ExtBreak` (fence destroyed) then `ExtRename`:** the old key's vanish is `Deferred`, the broken file arrives elsewhere as plain bytes, and nothing is removed until it parses or goes. Once it parses, the scene moves to its path by one key change;
  - **`ExtBreak` of Y at q (id line kept), `ExtRename` q→r, then `Rename` of X p→q on the same device:** X waits under Y's notice. Fix the broken file, and X lands at q;
  - **`ExtBreak` (id line kept) then `ExtRename`, and `ExtBreak` then `Rename`:** no tombstone, and the scene stays at its old path elsewhere until it parses;
  - **two local holders of one id:** `ExtBreak`, then `ExtRename` P→P2, then the good file restored at P. P holds the key, and there is no scan loop;
  - `HookDead`.
- **Delivery:** hosted pings only, with the minute poll off, including C §5's commits at 0, 1.05 and 1.5 s.
- **Idle pair:**
  - D0 writes 20 files with CRLF and D1 writes 20 with LF, plus one mixed file.
  - After convergence: 1 simulated hour with rescans, each device restarted at 30 min.
  - Required: **0 object ops**; list polls at cadence (60 ± 2 per device on list-only, 0 ops on hosted); 0 local writes; 0 copies; scans at cadence.
  - A second run keeps a `Deferred` vanish and a bulk pause standing through the hour: scans stay at cadence, and `poll` returns `Wait`.
- **Hostile pair:** each device's normaliser rewrites incoming text, and its `.kalem/stats/*.csv`, to its own line endings, permanently. A second run uses an id-stripping normaliser. Both runs are on both dialects, for **3 simulated hours**.
  - Per file, one device holds it on its third `Other` change. After that, each hour makes 0 PUTs of it.
  - After one Kalem edit, each device makes at most 2 `Other` PUTs of it, and then it is held again.
  - **DeleteForGood on D0 while D1 holds the file:** the delete sticks, and D1 keeps a copy.
  - I1, I3, I4 and P1 hold throughout. Then the normalisers go, the world quiesces, and I2 and P2–P4 hold.
- **Loop:** `ExtLoop` (both variants) on one device for 3 simulated hours. The file is held on its third push-due change, then 0 PUTs per hour. A newer remote edit lands live, with the looped bytes as a copy.
- **Churn:** 10 simulated minutes of `Edit` and binder moves on list-only. No `Repeating` hold.
- **Shared governor:** two engines on one device.
  - A `Busy` on vault A delays vault B's next op of that class.
  - Under a writes backoff, both engines still fetch, apply and scan.
  - A `Refused(404)` makes at most one PUT per backoff window.
  - These tests are named `provisional_k6_*`.
- **Mutation check, by hand.** Dropping or reversing any of these must turn the test red; record it in commit 5's message:
  - the `expect` re-check;
  - R7.1;
  - the 412 re-plan (replace it with keep-ours on every 412);
  - the doubt rule;
  - a vanish that ignores the key's ident held elsewhere (judging "gone" by path);
  - "keep ours on every newer file";
  - a held file that beats a tombstone;
  - the bulk count of trash-then-empty;
  - the pending index;
  - R23's second scan;
  - unstashing;
  - "the held file never wins";
  - the held-name freeze;
  - per-file repetition counting (replace it with global rounds);
  - a layout tiebreak that differs per device;
  - placement before the grace ends;
  - the grace judged by versions;
  - no vacate-before-claim;
  - a cycle sent while one member can't be;
  - the path merge reversed (ours wins when both moved);
  - an ident-less vanish sent before its create;
  - a deferral with no scan window;
  - a D0 push that sends the disk's folder spelling;
  - the `applying` record;
  - a placement treated as a writer's move;
  - a rescan after every scan that has a candidate;
  - the opaque adoption hold;
  - a trashed folder loser merged.

**8.5 Seeds and repro.**
- **In the gate:** seeds 0..128 (both dialects), ≤ 250 ops each, kept under ~30 s in debug (measured at commit 5). Change the seed count, never the checks. There is no wall-clock assertion.
- **The held-out exam:** a range of seeds no fix was traced on, plus a second op mix (`Mix::Shifted`: fewer edits; more external ops, moves, crashes, and faults), run by hand before a commit closes and before a release. Lost work there means a fix was tuned to its seed: trace the class, then hold out a fresh range.
- **Commit 5's close (sweep 30, 2026-11-09).** Its sweep ends at the first exam with no never-settling cell and at most 1% lost-work cells after triage (a flag proven to lose no word, with its gap closed, doesn't count), and in any case after exam 5. Exams on held-out seeds: exam 1 (standard 192-319) 13 lost-work or never-settling cells of 256; exam 2 (standard 320-447, shifted 0-127) 13 of 512; exam 3 (standard 448-575, shifted 128-255) 1 never-settling cell and 19 lost-work flags of 512; exam 4 (standard 576-703, shifted 256-383) 0 never-settling and 10 lost-work flags, of which none lost a word and at most one (690h, an edit kept only on one disk) counts. Each exam's cells then became training cells. What is left is scored by severity x likelihood (likelihood for real writers); anything above 10, and every lost-work or never-settling row, is the fix list that commits 6 and 7 carry and that must be empty before Sync ships: `docs/sync-e2-known-issues.md`.
- **By hand:**
  - `KALEM_SYNC_SIM_SEEDS=a..b` adds seeds **to** 0..128 and never replaces them.
  - `KALEM_SYNC_SIM_SEED=n` drives a separate `sim_repro` test, which does nothing when the variable is unset.
  - Never `#[ignore]`.
- **A failure prints:**
  - the seed, the config and the op index;
  - the broken invariant (redacted);
  - the shrunk op list as a Rust literal for `sim::regressions`;
  - the rerun command.
- **Determinism:** every key and ID comes from the seed (§8.2), decisions compare hashes only for equality, versions are counters, and every map is a `BTreeMap`. A tier-1 test runs one seed twice in one process, with fresh worlds, and compares the redacted traces.

**Development acceptance for a timing-sensitive engine change (E4 4a-1).** Freeze the 80-op lists, device identities, faults, and answer rules. Use standard seeds 0–703 and shifted seeds 0–383 in both dialects (2,176 cells per run). Keep exam 5 held out. In the simulator’s [answer-delay exam runner](../crates/kalem-sync-engine/examples/answer_delay_exam.rs) only, `TMP_DELAY_MS` advances the clock and settles once after the last op and before normal quiescence. At zero, the runner does neither. Quiescence still uses its usual cutoff and default answers. For a single slice, run `TMP_LO=128 TMP_HI=144 TMP_MIX=standard TMP_HOSTED=true TMP_DELAY_MS=61000 cargo run -p kalem-sync-engine --release --example answer_delay_exam`. The runner prints a verdict and request counts per cell.

1. Reproduce the baseline at zero. Measure its timing floor at 1, 61 and 122 seconds. Count cells gaining each of I3-rename, P4, X-* and scans against zero. Take the maximum of the three runs for each class and for the total. Compare the candidate at zero with the baseline at zero. Report the same counts for the other matching delays. Count a cell once per class and report how many distinct cells gain any of those classes. Improvements cannot offset new findings.
2. Inspect every unconverged, I1-family or P3-family cell individually. Trace each gain in P1 (including P1-kept), I2 (including base and wait), I3-tomb, L2, or any class absent from the baseline. Include changed details in an already affected harm class. Run the candidate at the same delays. A gained finding present at all four delays needs a rule or a fix. List findings that vary with the delay.
3. Compare PUTs, GETs and scans per cell and device at matching delays. Flag counts greater than twice baseline with an increase of at least 20. Flag a key with over 10 PUTs at a single instant if that device never did so on that key in the matching baseline.
4. For the late sample, replay the chosen cells through the official cutoff, then advance and settle 12 more times at 61 seconds per pass. Keep the official verdict. Report what healed and why, and what remained at the later sample.

Measured on the `aaf8835` engine. The zero-delay verdicts match the earlier
2,176-cell baseline exactly (1,596 clean, all converged). Each number below
counts gains against zero delay. Unlisted X-* classes gained zero cells.

| Finding class | +1 s | +61 s | +122 s | Floor |
|---|---:|---:|---:|---:|
| I3-rename | 0 | 62 | 62 | 62 |
| P4 | 0 | 8 | 8 | 8 |
| X-frozen | 0 | 1 | 1 | 1 |
| X-order | 1 | 7 | 7 | 7 |
| X-spell | 0 | 7 | 7 | 7 |
| scans | 0 | 14 | 14 | 14 |
| sum of floor classes | 1 | 99 | 99 | 99 |
| any floor class | 1 | 93 | 93 | 93 |

Re-measured on the E4 H engine (2026-11-22, after B1's scan guard, B2 and G1, all byte-identical to the B1-fix grid
before H): floor 56 I3-rename, **9 P4**, 1 X-frozen, 5 X-order, 8 X-spell, **15 scans** (90 distinct cells). H's
fresher scan adds one cell each: standard 698 hosted gains P4 (a move that followed the rival's path per "of two
moves, R's path wins", then met a delete-for-good; the baseline already shows the same act and undo in standard 698
list-only) and standard 416 hosted gains the scan finding (the old cadence repeat, L29). Accepted on Fable's ruling;
follow-ups L29 and L30.

The release ship bar still requires every finding to be fixed or traced and accepted, narrow oracle excuses with pinned guards, and the untouched release exam.

**8.6 Tier 2** (`src-tauri/src/sync/tests.rs`, `--features sync`). This is where P §11.2's "reconcile and watcher inside" is real.
- **Setup:**
  - three real `Project`s in temp dirs, over a no-fsync `ProjectFs` wrapper (A #55), with History on;
  - a wrapper that keeps a file's mtime and size across a write;
  - `FolderLocal` over `DirRemote` (dialect by seed), and the stepped `drive()` with no threads.
- **Ops:**
  - `doc_write`, some with a stale `base_hash`;
  - `node_create`, `node_move` (including across folders, and whole folders), `node_rename_file`, `node_trash`/`node_restore` and `trash_delete`;
  - external ops through `std::fs`, then `Project::handle_fs_events`:
    - an id-less `.md`, an id-stripped scene, and a copied scene;
    - a hand-edited id;
    - a `.md` under `templates/`;
    - a `.markdown` note renamed to `.txt`;
    - broken frontmatter, and a non-UTF-8 note;
    - a read-only id-less `.md`;
  - an `ExtCopy` made while the project is closed, then a reopen;
  - a reopen with the opaque seed;
  - a forced `HookDead`.
- **Checks:** the same oracle (through projections), plus:
  - after every scan, `ident_of` equals the DocStore id for every parseable file whose adoption didn't fail and wasn't held, as in §5;
  - no device adopts an opaque file it received, before or after a reopen;
  - after a synced rename or removal, the rescan re-IDs no synced file;
  - no two live files share a scene id at any time;
  - a synced scene's id never changes during a session;
  - after the closed-copy reopen, the project converges with nothing lost (U10);
  - a cross-folder `node_move`, a `node_trash` and a `node_restore` each cost one PUT of the scene, plus the `_folder.yaml` writes;
  - id-stripping writes and reconcile's restores reach the engine as `Other`, and Kalem's commands as `Kalem`;
  - binder trees are equal across devices at quiescence, and no empty directories are left;
  - every `kalem-sync` copy is listed by `conflicts_list`;
  - a stale-`base_hash` `doc_write` keeps both texts;
  - an applied `.kalem/revisions/` file emits `Revisions`;
  - Kalem's own writes cause no `Repeating` hold;
  - a broken file that was already there blocks no later delete elsewhere;
  - no content marker ever shows in the captured log.
- **Idle pair:**
  - One project is seeded with `std::fs` as a Windows editor would write it (CRLF throughout), then edited through Kalem ops. The other is made through Kalem ops (LF).
  - Before the idle hour, assert the seeded files are still CRLF.
  - Then, across a `Project::open` reopen and a `hook_dead` rescan: 0 `DirRemote` object ops and 0 local writes.
- **Scale:** 16 seeds × 80 ops. Temp dirs are removed on drop.

## 9. Commits

Each commit goes through `scripts/check-m1.sh` on `main`, and `disk-guard.sh` runs first. K8 is agreed in principle (one message to kalem-sync) before commit 1.

**Gate cost of an engine-only commit (1–5):**
- the cargo-side steps: fmt, clippy (both), both `cargo test`s, ts-rs, timing tests, sans-IO, wasm32, the dep-tree steps, and no-sync deps;
- plus `epubcheck` and `no-AI dist`;
- plus `i18n lint` when `src/lib.rs` changes (commits 1, 2 and 4).

e2e, burn-in, web build and bundle are REUSED, and nothing builds.

| # | Content | Gate cost | Done when |
|---|---|---|---|
| 1 | **`crypto`:** `identKey` and `iid` (`derive.rs`, `secret.rs`, `ids.rs`); envelope.rs's two `HashSet`s become `BTreeSet`s.<br>**`model`:** Key, Ident, IdentOf, Origin, Lane; stamp order pinned.<br>**`paths`:** never-sync, `path_ok`, fold groups, folder spellings, `free_name`.<br>**`meta`:** base64url; the `ident` and `rule` fields and their binding; R18; `Refusal::{Invalid, Newer}`.<br>**`vault`:** `VaultKeys` with `ident`, `key_of`, and the version-byte check.<br>**`state`:** `SyncState` with `pending` and its hold kinds, `applying`, `strays`, `parked` by (key, lane), `Pause::NoResend`, and tombstone entries keeping their ident; `DeviceState`.<br>**Vectors:** re-copy the v0.6 vectors if K8 has landed | engine-only, + i18n lint | **iid:**<br>- no folding (`ABC` ≠ `abc`);<br>- iid ≠ oid on equal bytes (`k7f3q2xd` as an ident and as a path);<br>- every iid matches `^[a-z2-7]{25}[aeimquy4]$`.<br>**Meta:** round trips.<br>**Refusals:** `1.0`, `01`, `-0`, 2^53, a bad path, inflate past `size`, a bad stamp device spelling.<br>**Binding refusals:**<br>- an iid key with `ident: null`;<br>- an oid key with a string ident;<br>- an iid of another ident;<br>- idents `""`, 65 characters, `ch1/scene`, `7`;<br>- `rule` 0, `"1"`, `1.0`.<br>**Accepted:** unknown fields are ignored for file, tomb, blob and project meta.<br>**Newer:**<br>- an unknown kind and `rule: 2` refuse as `Newer`;<br>- envelope version byte 2 is `NeedsUpdate`, and byte 0 is `Invalid` (C §1);<br>- `meta.v = 2` is `Newer` (an integer above 1, C §8.4 v0.6), while `1.5`, `"2"`, `-2`, and 2^53 are `Invalid`.<br>**Tables:** never-sync equals C §7; `path_ok`; stamp order; folder spellings.<br>**Crypto:** seal → open per purpose; the vectors pass (derive 9 and ids 58 once re-copied).<br>**State:** round trips, `applying` and `strays` included; an unknown format is refused; an unknown field is ignored |
| 2 | **`remote` and `local` types.**<br>**`VaultModel`/`MemRemote`:** 2 dialects, the knobs of §4, and the write log.<br>**`MemLocal`:**<br>- the ident scope with `Unparseable`, `id_line`, and an `id:` the parser reads and `id_line` doesn't;<br>- reconcile with no previous scan on open, failing adoptions, skipped broken files, kept ids, the opaque hold from open on, and the previous scan kept in step with sync's renames and removes;<br>- the hook with origins (`.kalem/` scan-only), reacting writes and `HookDead`;<br>- Kalem's side writes;<br>- stashes;<br>- `TornScan` and `ExtLock`;<br>- D0's directory spelling and its case-only folder rename.<br>**Also:** C §5's ping timing, `remote_contract`, and `pub mod sim` | engine-only, + i18n lint | the conformance suite passes on both dialects |
| 3 | **`plan()`:**<br>- R0–R11, with R4's layout, folder spellings, the grace, placement, fold merge and sender order;<br>- two-field R5, with one ident is one file and the bounded deferral;<br>- files without an ident;<br>- R6's order (occupancy by fold) and unstashing;<br>- R7;<br>- the 412 path (`f/` only);<br>- parks by key;<br>- R23;<br>- R9's same-name pairs;<br>- opaque files, the oid key's L and the send-time client check;<br>- R1's client check over the scope and `id_line`;<br>- `applying` after a reload;<br>- placements against writers and tombs, and the trash folder split;<br>- every key change's freeze;<br>- Keep them after an open-time re-ID | engine-only | **Table cases:**<br>- at least one per R5 row and per merge case;<br>- `layout()` cases: an oid object keeps the name; the smallest key keeps it; `-n` skips taken folds; a `_folder.yaml` is marked `Merge`; each folder-spelling rank;<br>- each sender-order case, a blocked cycle included.<br>**Moves:**<br>- one PUT per move; R's path wins;<br>- no copy when an edit races a move; a move beats a delete;<br>- equal layouts for one view;<br>- no placement inside the grace, while an edited loser is placed after it;<br>- a `_folder.yaml` loser is merged by any device, never renamed; under `trash/` it moves as a directory;<br>- every D0 push takes the view's folder spelling;<br>- a placement loses to a writer's move and to a newer tomb.<br>**Key changes:**<br>- a hand-edited id: tomb, then create;<br>- an ident-less rename: create, then vanish, and `Frozen` behind a held target;<br>- a hand-edited id onto a held name: `Frozen`, no tomb;<br>- a scope crossing;<br>- an opaque file that gains an ident: one key change, not counted.<br>**Files with no usable id:**<br>- one at no entry's path is pushed at `f/oid(path)` with `ident: null` after two scans, and one at a live iid entry's path is held;<br>- an `Unparseable { ident: Some(X) }` file is pushed at `f/iid(X)` with no live entry, and held with one;<br>- a kept file whose `id:` line doesn't read its kept id is held.<br>**R1:** a lenient id other than `meta.ident`, and a lenient id under an in-scope null ident, are refused, with no call to the parser.<br>**Crash records:** L at an `applying` state is same; at a received version's last state, that version is adopted; a new file's `Write` is recorded, and after a reload L at its state adopts that version; a placement record clears on its `Place`, on an equal adopt, when a received tomb or move replaces it (listing its states), and on a writer move off its states, a held name included; a crash between the replacing record and its `Remove` leaves the tomb applied.<br>**Bulk edges:** 50/51, 20%, the floor; trash-then-empty counted; a double rename and an ident-less rename not.<br>**Other cases:**<br>- the doubt rule;<br>- a 412-proved stale GET sends no PUT;<br>- a newer write between a 412 and its GET is planned;<br>- one 412 re-plan per key per fetch;<br>- a 412 on `b/` makes no GET;<br>- a held file loses to a tomb after a copy;<br>- an unknown-ident file at an entry's path blocks its vanish, and one elsewhere defers only vanishes within one scan of it;<br>- a non-holder of an ident requests no scan, and one at a live entry's path is that entry's file;<br>- a listed stray defers nothing after a restart;<br>- Keep them after an open-time re-ID puts the old id back, with no `-2`.<br>**Guarantees:**<br>- Keep both never rolls back, deletes included;<br>- no designed push is dropped at send time;<br>- every batch prefix has one file per ident |
| 4 | **`engine`:** lanes, the resend, parks and their release events, `Pause::NoResend`, persist failure, floor; `applying` persisted before an Apply or a placement, and the strays at each persist.<br>**`sched`:** C §5's hint rule; per-file repetition by origin with no time release; the grace's re-check, with no call on hosted; rescans only on new candidates.<br>**`gov`:** E2 scope.<br>**`drive()`** | engine-only, + i18n lint | **Scenarios:** the §8.4 named scenarios pass with a crash at every step.<br>**Clock tests:**<br>- 10 s, 30 s and 1.2 s; C §5's sequence;<br>- 2 s doubling to 1 h within ±20%; `Retry-After`;<br>- `Lost` resends the same bytes no sooner than 2 s;<br>- a collision is placed only after 60 s and a later fetch, even while its loser is edited every 15 s;<br>- on hosted, the grace makes no `Changes` call when no hint is pending, and a settled collision held behind a file arms nothing;<br>- scans stay at cadence with a `Deferred` vanish and a bulk pause standing.<br>**Repetition:**<br>- a hold on the third `Other` change, counted across applies and devices;<br>- a command write releases it;<br>- reconcile's reacting write, a `.kalem/` scan change, and 3 hours without a push don't.<br>**`provisional_k6_*` tests:** the per-class split (a JSON error pauses only its class, while an edge answer or a network error pauses both), Retry's reset (one request per class per tap, at most one tap a minute, and a class resets only when its request succeeds), the `Refused(404)` backoff, the park releases (an `object_max` at or below a park's `max` releases nothing).<br>**Parks:**<br>- a 413 park makes 0 PUTs over 10 oversized edits, and one try under `max`;<br>- a `b/` park holds every pointer naming it;<br>- a read park sends no GET until `Update`;<br>- parks and `pending` hold kinds survive a restart.<br>**Persist:** a failed persist stops pushes; `applying` is written before every Apply with a `Write`, `Rename`, or `Remove`, and cleared after; strays survive a restart |
| 5 | **`sim`:** the world, the oracle (I1–I4, L1, L2, P1–P4, scans at cadence), the shrinker; tier 1; the idle, hostile, loop, churn and shared-governor scenarios | engine-only | 128 seeds green on both dialects. The idle pair makes 0 object ops. The hostile pair and the loop meet §8.4 over 3 hours. One seed run twice gives the same trace. The mutation check is recorded |
| 6 | **Core. Done** (58e1c17, b348ff2, cd46a53, 8bc7a0c, 0be4965, 57b579d).<br>**Outside the feature:** the `external_changed` split.<br>**Under `cfg(sync)`:**<br>- `Disk::subscribe_external`, the quiet flag, and the `reacting` depth;<br>- `syncapply.rs`: `ident_of` and `in_scope` with `IdentOf`, `id_line`, and the pinned corpus; `sync_scan` with per-listing completeness, kept ids, and the stash listing; `sync_apply` with the store kept in step; `put_copy`; the generalised `Keep`; pruning; `disk_subscribe` with `HookDead` re-subscription;<br>- the opaque set in `Inner`, the adoption hold in `settle_ids`, and `Project::open`'s seed;<br>- `core::log`'s `cfg(test)` capture.<br>**Gate:**<br>- a new commit-only step, `cargo test (sync)`: `cargo test --features sync --lib` filtered to the sync modules, skipping the ts-rs export tests and the compile-fixture tests, so its `files_id` stays `-` and the types window isn't touched. It joins `cargo test`'s arm of `inputs_of` (gate:179), gets `st_same "cargo test (sync)" "cargo test"` in the self-test (gate:1204-1220), and is added to `COMMIT_ONLY_STEPS` (gate:303) and the `--plan` lines (gate:314-315);<br>- the extended sans-IO grep, with its self-test lines;<br>- the burn-in's base fallback and reuse key, and e2e at 5 workers.<br>**Moved to commit 7 or later:** the `HookDead` driver half goes with commit 7 (`FolderLocal` re-subscribes both hooks and requests the catch-up scan; §5); the `(size, mtime)` cache is later work, in the scan path. Everything else the row named landed | `check-m1.sh` changed, so the whole gate reruns once (~25 min); no build path | **Tests:** `disk_hook` with its five new tests, and all watcher and conflict tests, pass.<br>**`ident_of`** equals the DocStore over a generated project, its lenient id equals the `id:` line of broken files, and the corpus test passes.<br>**`sync_scan`:**<br>- a broken file leaves the scan `complete`, and a failed listing doesn't;<br>- a kept file reports its kept id;<br>- an id-less `.md` at a received opaque path isn't adopted while unchanged, and is once changed, also across a seeded reopen.<br>**`sync_apply`:**<br>- a `Rename` relocates the store node, and a `Remove` drops it, before the rescan;<br>- a changed `expect` is `Stale`;<br>- the checkpoint comes before removes;<br>- `kept/` receives unheld files;<br>- events fire once;<br>- copies are listed;<br>- emptied dirs are pruned;<br>- missing parents are created;<br>- no content marker shows in the log.<br>**The grep** catches each pattern in its self-test.<br>**The step:** the self-test passes, and `--plan` on a docs-only change reruns only the self-test, update config and dead code.<br>**Clippy** is clean on all four feature sets |
| 7 | **Done** (9512875 7a, 4a5489f 7b, aecdfd1 7c, 7d). `#[cfg(feature = "sync")] mod sync;` in lib.rs; `sync/{mod,local,dir,tests}.rs`; tier 2; docs. **Moved later:** known-issues rows 9 and T5, both "before E4" | lib.rs is a build path: + Windows build and no-AI gate (~15 min); e2e REUSED | `remote_contract(DirRemote)` passes with two handles. §8.6 is green in `cargo test (sync)`. `no-sync deps` is green. The no-AI marker scan still finds no engine in shipped builds |

- **The `cargo test (sync)` step** is commit-only. Commit 6 measured it: ~0.5 min, ~3 GB of build cache once (CLAUDE.md's gate line). Commit 7c measured it again: ~2 min (120 s, the tier-2 seeds); build cache unchanged.
- **The sans-IO grep (landed in commit 6)** is one `grep -rnE` over the engine's `src/`, banning:
  - `std::net`, `tokio` and `reqwest`;
  - `std::(fs|thread|time|process|path)`;
  - `std::io::(stdin|stdout|stderr)`;
  - `\b(e?print(ln)?|dbg)!`;
  - `\b(Instant|SystemTime|UNIX_EPOCH)\b` and `\b(HashMap|HashSet|RandomState)\b`;
  - `std::\{`, `std::\*` and `use std as|extern crate std`.

  A second grep bans `std::env` outside `src/sim/`. The self-test feeds every banned pattern (26 samples), a clean sample, and an `std::env` decoy.
- **The burn-in and e2e (commit 6).** The burn-in compares with the upstream branch, else the merge-base with `origin/main`, else `main`, else a loud SKIP, and its reuse key includes that base. e2e and the burn-in run at 5 workers.
- **The vectors.** Done: K8 landed after commit 1, and the follow-up re-copied all ten vector files and the README (`third_party/` unchanged). One `CONTRACT` constant feeds every set, so every file says "0.6".
  - It set the contract pin and its test name to 0.6 (`contract_vectors.rs:23-45`).
  - It set the runner's counts: derive 9 (:286) and ids 58 (:380), with seal 21 and open-fail 40 unchanged.
  - It added the `iid` match arm.
- **Docs (commit 7):**
  - **S §1–§2:**
    - :58: "Content, name, ident, and blob subkeys come from PK";
    - :70-73, the object IDs: a keyed hash of the node id (`iid`) for files with one, of the folded path (`oid`) for the rest, and a rename of a scene is one conditional write;
    - :96, the layout: `f/<oid>` or `f/<iid>`;
    - :139 and :171-173, the renames and the moved-away set, become: "Files with an ident live at `f/<iid>`, and a rename is one If-Match write of `meta.path`. Other files are created at the new key, then tombstoned. There is no moved-away set and no saved queue";
    - the backoff goes to 1 h, in one governor per remote;
    - the state's contents (`pending` with hold kinds, `applying`, strays, parks by key and lane, idents, the device floor);
    - files Kalem can't read as scenes sync as plain bytes (no change to :143's "everything but the never-sync list");
    - the three origins, and the per-file repetition detector with no time release;
    - one spelling per folder.
  - **S §3** (:209-212): the floor and the hiding check are per key, from the manifests' `kid`.
  - **S §5:** the E2 row, with numbers, and E1's vector counts once K8's vectors land.
  - **S §6:** the answers.
  - **ARCH §14 #62**, the engine stub docs, and CLAUDE.md's gate line.
- **Build paths.** Only commit 7 touches one.
- **Help and the guide.** E2 changes nothing a writer can see: `sync` is off and there is no UI. So no Help entry or guide scene changes, and each commit summary says so (CLAUDE.md, A #49).
- **Tidy-up.** Run `scripts/tidy-tmp.sh` after each commit.

## 10. Open questions and risks

**OPEN (user):**
- **U1 External deletes.** A file that vanishes outside Kalem becomes a tombstone after two complete scans, under the bulk guard, and receivers checkpoint first. The alternative is to re-download it, or to ask every time.
- **U2 The bulk guard on small projects.** The proposed floor is n ≥ 5 on the 20% rule. Should Kalem's own confirmed deletes skip the count on the sending device? E4 could do that from the hook's origin.
- **U3 The repetition detector.** E2 builds P §9.1.11's rule per file, with no time release.
  - **Releases.** A held file stays held until a Kalem edit of it or Retry.
  - **Steady cost.** Under a permanent normaliser, the cost is 0 PUTs per hour for that file, plus one conflict copy on the holding device per remote edit of it.
  - **The questions:**
    - **External editors.** It holds a writer who saves one file from another editor in 3 push windows in a row. A narrower rule would still catch the loops: count only bytes that come back from our own apply, or that return to a recent version. But it would cost one PUT per push window for a program that writes new bytes every few seconds. Which do you want?
    - **Copies on a held file.** Keep one copy per remote edit (every version kept; the default), or skip a copy whose bytes equal the base after line-ending normalisation?
    - **A held file never wins a clash, and loses to a tombstone after a copy.** Please confirm.
- **U4 History off on a receiving device.** Files a remote tombstone removes go to `.kalem/kept/` instead of being deleted.
- **U5 Checkpoint reason.** Reuse `before_apply`, or add `before_sync` (ts-rs types, `en.json`/`id.json`, `contract.md`)?
- **U6 Two files claiming one name.** Examples: two offline "untitled.md" scenes, a move onto a name taken at the same moment, or two trashes with one name.
  - Both stay live at two keys. An oid object, or else the smaller key, keeps the name, and the other gets `-2` on every device, 60 s plus one fetch after the collision is first seen.
  - A device fetches before it pushes, and R4 (b) renames a claim on a name its view shows taken. So this needs two claims within one round (seconds), or a stale read. Then key order, not landing order, picks the file that keeps the name. The binder still shows both titles.
  - Please confirm. The alternative, landing order, isn't visible in a listing.
- **U7 Edits and moves.** The first write to a file's key wins:
  - an edit and a move combine with no copy;
  - of two concurrent moves, the landed one decides the path, and the other device's file follows;
  - a move or an edit beats a delete-for-good elsewhere, except a case-only respell (fold-equal: NFC and simple case folding) with the base's bytes, or with the base's bytes and only their line endings flipped (every CRLF turned to LF, or every lone LF to CRLF; U7 widened, user 2026-11-27, 791), at the entry's path or at a recorded placement: the engine can't tell the respell from its own placement, and the flip changes no word, so it loses to the delete. On a case-sensitive disk a move between two real folders that differ only by case counts as such a respell (standing since 2026-11-14). That holds against a newer tomb (R5's tomb row, :800; first for the layout's spelling, user 2026-11-13 on Fable's recommendation) and against a writer's unpushed delete (R5's :801 row; s207's ping-pong between two spellings), for any case-only respell (user, 2026-11-14: "a writer's case-only rename to the other spelling would also lose to a delete").

  Please confirm (the exception is approved; the rest of U7 still waits).
- **U8 Names that can't sync everywhere** (NFD, `\`, Windows-reserved, trailing dot or space, and case twins).
  - They are held on the device that has them, with a notice, and never uploaded. A rename to such a name freezes that file's key on that device until it is renamed again.
  - **Folder spelling.** Each folder has one spelling in the vault (R4).
    - A case-only *folder* rename made on a case-insensitive disk doesn't sync: that disk sends the vault's spelling. E4 may detect it from the watcher's rename events.
    - A folder made by hand on a case-sensitive disk, beside one that differs only in case, is merged into the vault's spelling after the grace, which moves those files on that disk.
    - A file another program moves, bytes unchanged, under a case variant of a directory of its path that leaves the id scope (`Manuscript/` for `manuscript/` on a case-sensitive disk) is still its entry's file (an *exile*): it syncs as unchanged, no key is made for its new path, and it moves back to the entry's path, at once unless the view spells a prefix two ways (then after the grace). Against a delete it loses, as U7's case-only respell does (69h, 69l). With an edit, or under another folder or name, it is a key change as before.

    Please confirm.
- **U9 First sync's "Keep both"** keeps the synced copy live, and the vault's deletes stay deleted. This copy's differing files, and its files the vault deleted, become conflict copies. Please confirm.
  - A project copied to two machines before Kalem first opened it gets its ids from each machine's reconcile. So every such file is a same-name pair at first sync, and Keep both makes a copy of each, while "Use the synced copy" makes none.
- **U10 Reconcile on open.** With no previous scan, reconcile gives a duplicated id to the copy that sorts first by `path_key`. So an Explorer copy made while Kalem is closed can take a synced scene's id, and a tool that strips ids while Kalem is closed gives every stripped file a new one. Answered for synced books (fix-list row 9, 2026-11-12): a synced open is seeded with the vault's ident-to-path map, so the synced holder of an id ranks first and a closed copy is re-IDed instead; a plain open (no sync) keeps the `path_key` rule.
  - In a session this can't happen: `sync_apply` keeps reconcile's previous scan on the paths now on disk (§5).
  - E2 carries an open-time copy as a move of that key plus a new file: nothing is lost, and each id keeps one file. An open-time strip that trips the bulk guard has its old ids put back by "Keep them" (R11). Below the guard it syncs as a re-ID of each file, with nothing lost.
  - The proposal: E4 seeds `Project::open`'s previous scan from the vault entries (path → ident), beside the opaque seed E2 builds. Then an id-less file at an entry's path gets that id back, as in a session (`reconcile.rs:529-536`). Should it?

**OPEN (kalem-sync):**
- **K1 What "0 requests idle" means** (P §9.1.11). Proposal: 0 object ops, polls at cadence, and 0 engine ops on hosted. **Answered (v0.6):** hosted idle is 0 object and 0 engine requests; only C §5's polls run.
- **K2 Adoption after a crash.** **Answered (v0.6):** confirmed. One GET per pending key settles it: our stamp means adopt, and a later version built on ours is a clash (keep ours, theirs as a copy).
  - Confirm that a crash which lost the sealed bytes may be resolved by GET, open and our sealed stamp, given C §4.4's "must keep the sealed bytes".
  - After such a crash, a later version built on our unconfirmed write is a clash: keep ours, with theirs as a copy.
  - After a restart, each pending key costs one GET.
- **K3 Fallback wording:** asked at E5.
- **K4 C §8.4 types and conventions:** **Answered (v0.6):** as proposed. An integer `meta.v` above 1 means "Update Kalem" (built: `OpenError.newer`), and so does an envelope byte above 1; byte 0 is damage.
  - `size` and `blob.size` are plaintext bytes;
  - `base` follows R18: null for every create, including over a tomb;
  - a tombstone over a tombstone carries the replaced tombstone's stamp;
  - stamps compare devices by the bytes of the 8-character spelling, and a reader refuses any other spelling;
  - should a `meta.v` that is an integer above 1 also say "Update Kalem"? E2 holds only a newer envelope version byte, an unknown kind or a higher `rule` as `NeedsUpdate`. C §1 says that from v1 the contract changes only by addition;
  - Yes: C §1 now reads "One above the reader's means 'Update Kalem'; 0, or any other unknown value that isn't above it, is refused as damaged". Byte 0 is damage, and only a byte above 1 means "Update Kalem". The commit-1 test is flipped.
- **K5 PLAN §5's sidecar** says `source: "kalem_sync"`; the wire name is `"kalem-sync"`. Fix PLAN. **Answered (v0.6):** the sidecar is `"kalem-sync"`.
- **K6 C §6 gaps the governor fills.** E2 builds (a)–(c) and (g) as provisional tests (`provisional_k6_*`), with a minimal persisted `Park { status, max, app }` that E3 can extend without a state-format change. **Answered in v0.6,** before E3: (a) and (b) as rewritten below; (c) yes; (d) yes, and deletes and writes that add nothing go on; (e) with the response's `Date` header; (f) yes; and (g) the three park releases as written. E3 builds (d)–(f).
  - (a) A JSON error pauses only its class, while an edge answer or a network error pauses both.
  - (b) Retry is one request per class per tap, at most one tap a minute, and a class resets only when its request succeeds.
  - (c) A write fault with no rule (e.g. `404` on a PUT) backs off writes like a 5xx.
  - (d) 507: `quota_storage` stops writes that add bytes; `quota_objects` stops creates; only class 0 continues.
  - (e) `budget.until` is server time; the client converts it with `Date`.
  - (f) Sticky stops never clear on Retry.
  - (g) "Never sent again for that object" is read per key (blobs included) and per direction. What releases a park:
    - after a refused PUT, no PUT of that key until its sealed object fits `too_large.max`, the account's `objectMax` rises above that `max`, or the app updates;
    - after a refused GET, no GET until an update;
    - after a refused `List` or `Changes`, no read of the vault until an update.

    Please say in C §6 what releases a park.
- **K7** (round 3's tombstone-first moves) is withdrawn; K8 replaces it.
- **K8 Ident keys: CONTRACT v0.6** (a pre-v1 draft). Landed in v0.6. The vectors were re-copied at v0.7 (2026-11-08), v0.8 (2026-11-10), v0.9 (2026-11-12), and v0.10 (2026-11-12; each time only each file's `contract` field changed).
  - **Also in v0.6:** C §8.2 carries the client path rule now: Kalem refuses `< > : " | ? *` anywhere in a path.
  - **Why.** Each key keeps only its newest state (C §4.5), so a move from one path key to another has no atomic step. Three design rounds each fixed one interleaving and exposed another. A file keyed by its client ident makes a rename, a trash, a restore, a cross-folder move or a folder move one If-Match write at one key (C §4.4).
  - **Other gains:**
    - a folder move is N writes, not 2N;
    - no tombstone stays behind for every path a file ever had (the object quota, D Limits);
    - a rename loop stays on one key, where the per-key loop brake sees it;
    - the server learns less about moves.
  - **What the server needs: one constant and one case, no logic.** `CONTRACT_VERSION` becomes "0.6" (served by `/meta` after a deploy), and `contract/cases/misc/meta` expects it.
    - Keys stay opaque (C §4.1). The Worker checks only the key regex (`contract/schema.ts:54-57`, used at `src/routes/objects.ts:388`, `:454` and `:642`).
    - `src/` and `fake/` hold no oid, foldPath or nameKey code. The one `oid` there is a `DurableObjectId` variable in `src/admin/actions.ts:111`.
    - The conformance cases use opaque keys.
  - **Proposed text:**
    - **Header and §1:** "draft v0.6"; `/meta` returns `contract: "0.6"`, and `contract/cases/misc/meta` expects it.
    - **§7, the `f/` row:** `f/<oid>` or `f/<iid>` | One per file: content inline (under 1 MiB), a blob pointer (1 MiB or more), or a tombstone | `oid` and `iid` from §8.2; on WebDAV `f/` is one flat folder.
    - **§8.1 row:** `contentKey`, `nameKey`, `blobKey`, `identKey` | `derive("kalem-sync/v1 content" / "… name" / "… blob" / "… ident", PK)`.
    - **§8.2, after `oid`, three bullets:**
      - "`iid = base32lower(BLAKE3_keyed(identKey, utf8(ident))[0..16])`, 26 characters. `ident` is a client node id: 1 to 64 of `[A-Za-z0-9_-]`, hashed byte for byte, with no NFC and no case folding, so `Ab` and `ab` are two idents."
      - "**Which key.** A file the client gives an ident lives at `f/<iid>`; every other file at `f/<oid>`. Which files carry an ident is the client's rule (Kalem: the node id of a scene, Codex entry, research note or folder file). The contract's binding check doesn't depend on which files carry one; a client may refuse objects that break its own rule. `iid` and `oid` use different keys, so they never share a derivation, even for equal input bytes. A file at `f/<iid>` keeps its key across renames, and changes key only when it loses or changes its ident. A file at `f/<oid>` changes key whenever `foldPath(path)` changes, or when it gains an ident."
      - "**Renames.** A file at `f/<iid>` is renamed by a new version at the same key with the new `path` (If-Match, like an edit). A file at `f/<oid>` is renamed by a `file` at the new key (`If-None-Match: *`, or If-Match a tomb there), then a `tomb` at the old key, sent only once the new key's write is confirmed. A file that changes key is a `file` at the new key and a `tomb` at the old one; when the two paths fold equal, the tomb goes first."
    - **§8.3 purpose table, `file` row:** key string `f/<oid>` or `f/<iid>`.
    - **§8.4 rows:**
      - `file`: `path, stamp, base, size, blake3, deflate, blob: null | {id, size}, ident, rule`;
      - `tomb`: `path, stamp, base, ident, rule`;
      - `hist` payload: JSON `{files: {path: [bid, size, stamp, kid]}, removed: [path]}`, raw-deflated if `deflate`.

      `movedFrom` and `movedTo` are removed.
    - **§8.4, new bullets:**
      - "**`ident`** is the ident an `f/<iid>` key was derived from, or `null` at an `f/<oid>` key. A reader refuses a `file` or `tomb` whose `ident` is neither `null` nor a string of 1 to 64 `[A-Za-z0-9_-]`, or whose key isn't `f/<iid(ident)>` (a string) or `f/<oid(path)>` (`null`)."
      - "**`rule`** is the version of the client's ident rule (which files carry an ident), a digits-only integer, at least 1; Kalem's is 1. A reader refuses any other spelling. A reader that knows only a lower rule holds the object with "Update Kalem", never as damaged."
      - "**`kid`**, in a History manifest entry, is the 26-character id of that file's `f/` key (its `iid` or `oid`). A manifest names keys, not only paths, so the floor and the hiding check are per key. `removed` stays a list of paths: a reader rebuilds the full map from the last full list, which gives each removed path its `kid`. A delta applies `removed` by path first, then `files`; a `kid` listed in `files` is live at that path (a renamed file keeps its `kid` under its new path)."
    - **§11:**
      - item 7: "**`foldPath`, `oid`, `iid`, and `bid`,** including case-only collisions and NFD input for `oid`, idents that differ only in case, and one string used as an ident and as a path, whose `iid` and `oid` differ";
      - item 8 adds a file at an `iid` key, a file at an `oid` key, a tomb at an `iid` key, and a manifest whose entries carry `kid`;
      - optional item 12: kind-level meta refusals for `ident` and `rule`.
    - **§12, the v0.6 entry:** "identKey and iid: a file with a client ident lives at `f/<iid>`, so a rename, trash, restore or folder move is one conditional write at one key. `ident` and `rule` join file and tomb meta, and `movedFrom` and `movedTo` go. Each History manifest entry gains `kid`, so the rollback floor and the hiding check are per key. The server changes only its contract constant."
  - **PLAN updates:**
    - **:80:** "Content, name, ident, and blob subkeys come from PK."
    - **:85 Object IDs:** "A file with a Kalem node id is keyed by a keyed hash of that id (`iid`), other files by the folded path (`oid`). A move of a scene is one conditional write. Two devices claiming one name get two keys, and the client places one at Kalem's `-2` name. A new device still maps its files without downloading, because every key is computed locally."
    - **:93 Layout:** "`f/<oid>` or `f/<iid>` (one per file: inline content, a blob pointer, or a tombstone)".
    - **:116:** "per object the path, base blake3, version, stamp, and ident; then the cursor, the Lamport lease, pending and parks (the push queue is recomputed; the spool is E3's)".
    - **:136 Renames:** "A file with an id is rewritten at its own key with its new path (If-Match). A file without one is created at its new key, then tombstoned at the old one. No moved-away set, no saved queue."
    - **§6 (:154) Manifests double as heads:** "The newest manifests give a floor, the highest stamp seen per key (each entry names its key, `kid`). An object older than the floor is refused ("The storage served an old copy"). A key a manifest lists with no object at all means the storage is hiding a file: the app warns and deletes nothing."
  - **DECISIONS** needs no edit: it decides nothing about path keys.
  - **Vectors** (`contract/vectors/gen`):
    - **`gen/fixtures.ts`:** `CONTRACT = '0.6'`, and `IDENT_KEY = derive(CTX.ident, PK)` beside `NAME_KEY` (seal.ts's `fileKey` uses it). Every vector file then says contract "0.6".
    - **`gen/derive.ts`:** `CTX.ident = 'kalem-sync/v1 ident'`. `iid(identKey, ident)` is the keyed BLAKE3 of `utf8(ident)`, first 16 bytes, `toB32`, with no `foldPath`.
    - **`gen/sets/keys.ts`:** `row('identKey', CTX.ident, 'PK', PK)` after `blobKey`, so `derive.json` has 9 rows from the same PK.
    - **`gen/sets/text.ts` → `ids.json`:** `iid` joins the `about` type list; a new type `iid` `{name, identKey (hex), ident, iid}`, with 7 cases:
      1. `k7f3q2xd` (8 Crockford characters, starting with a letter, as `project/ids.rs` makes them);
      2. `a`;
      3. `ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_` (64 characters);
      4. `Scene_01`;
      5. `a-b`;
      6. `ABC`;
      7. `abc`.

      Plus one `foldPath` case and one `oid` case for the path `k7f3q2xd`. `ids.json` goes from 49 to 58 cases.
    - **`gen/sets/seal.ts`:**
      - `fileKey(path, ident)` is `f/${iid(IDENT_KEY, ident)}` when `ident` is set, else `f/${oid(NAME_KEY, path)}`.
      - `fileMeta` drops `movedFrom` and gains `ident` and `rule: 1`. The tomb meta drops `movedTo` and gains `ident` and `rule: 1`.
      - `manifest()` gives each entry its `kid`: an iid for the scenes, from fixed idents. Its delta gains a renamed scene: the same `kid` under a new path in `files`, its old path in `removed`, so the vector pins the order rule.

      Regenerate `seal.json`:
      - `file-inline`: `ident: "k7f3q2xd"`;
      - `file-one-byte`: `ident: null`;
      - `file-deflate`: `ident: "Scene_01"`;
      - `tomb`: `ident: "a-b"`, at its iid key;
      - `file-blob-pointer`: `ident: null`;
      - `hist`: the payload with `kid`.

      The `p-65535`/`p-65536`/`p-65537` and `blob-200000` cases are blob objects (`b/` keys, blob meta), so they don't change. `seal.json` keeps 21 cases.
    - **`open-fail.json` regenerates 33 of its 40 cases**, with the same reasons:
      - 13 are edits of `file-inline`;
      - 20 are fresh seals under `file-inline`'s key string (`buildFail`).

      `wrong-key-string` opens with `fileKey('Chapter 1/Scene 2.md', null)`. The paths in these vectors need not follow Kalem's scope; the scope check is client-only and never runs on vectors.
    - **Optional `meta-fail.json`** (kind reader, client-only):
      - an ident naming another key;
      - `ident: null` at an iid key;
      - `ident: "ch1/scene"`;
      - a 65-character ident;
      - `ident: ""`;
      - `ident: 7`;
      - `rule: 0`, `rule: "1"` and `rule: 1.0`.
    - **README:**
      - a `derive.json` row for `identKey`;
      - an `ids.json` row: "`iid` | `identKey`, `ident`, `iid` | `base32lower(BLAKE3_keyed(identKey, utf8(ident))[0..16])`, 26 characters, no folding";
      - a note: "`ABC` ≠ `abc`; `k7f3q2xd` as an ident and as a path give different keys";
      - the `seal.json` notes for `rule` and `kid`.
    - **`test/vectors.test.ts`:**
      - :115's row list gains `identKey` (9 rows);
      - beside :103-110, a new test asserts `iid('ABC') ≠ iid('abc')`, `iid('k7f3q2xd') ≠ oid('k7f3q2xd')`, and that every iid matches `/^[a-z2-7]{25}[aeimquy4]$/`.
  - **Kalem side** (E2 commit 1, or the follow-up re-copy):
    - `derive.rs` gains `ident_key(pk)` (beside :122-126);
    - `secret.rs` gains `IdentKey`;
    - `ids.rs` gains `iid` (beside :14-17);
    - `tests/contract_vectors.rs`: all ten vector files re-copied (third_party unchanged), the contract pin and its test name 0.4 → 0.6, derive 8 → 9 (:286), ids 49 → 58 (:370), and a new `iid` match arm;
    - `meta.rs` gets the binding refusals and the `rule` check.

    Until K8 lands, commit 1 relies on its own unit tests. E2 makes no network call, and builds nothing of the manifest (E6).
  - **If K8 is refused,** E2 goes back to round 3's path keys plus their open fixes: a much larger planner, with a vault-wide wait behind any unfinished move. Asking before commit 1 means no commit has to be redone.

**OPEN (kalem builder):**
- **T1** The exact class list for text first.
- **T2** Hand-written JSON (chosen), or serde `derive`, which would make the engine's manifest a build path.
- **T3 Path logs reached from sync** (E4's canary worklist):
  - `reconcile.rs:405`, `:408`, `:541`, `:563`, `:580` and `:670-671`;
  - `project/mod.rs:806`, `:844`, `:890`, `:1226` and `:1244`;
  - `trash.rs:199`;
  - `conflicts.rs:142` and `:156`;
  - every `Error` whose `Display` carries an absolute path.
- **T4 The ident scope decides keys.** A key depends on `in_scope` and `id_line` only (R16). A Kalem that changes either (a new Codex layout, notes in another folder, another `id:` spelling read) bumps `rule`.
  - Older readers then hold its objects as `NeedsUpdate` ("Update Kalem"), never as damaged.
  - The newer reader needs a migration rule for older objects before it ships, for example by keeping the older scope table for rule-1 objects.
  - A change to what `frontmatter::parse` accepts doesn't bump `rule`. The receive check doesn't read the parser, so devices on two versions key every file alike and differ only in what they hold. The pinned corpus test fails on it, so the change is reviewed and recorded.
  - At one rule, R1 fails closed: a mismatched object is `Unopenable`, nothing is deleted, and that file doesn't converge.
  - `in_scope` and `id_line` bind every Kalem client. They use no core-only code, so they can move into the engine, or a crate that builds for WebAssembly, before a web client (D Clients).

**Risks:**
- **K8 is refused:** see K8.
- **An external writer races `Write`.** A program writing between the re-check and the rename is overwritten. The window is about one rename.
- **A copied app-data folder** gives two machines one device ID. State lives in local app data, and E4 binds the device ID to the machine.
- **The grace.**
  - Receivers keep a collision's loser, or a folder's second spelling, as it was for about 60 s plus one fetch.
  - A device that crashes mid-swap and stays down past the grace ends with one file at a `-n` name: a P4 exception, with nothing lost.
  - A stale listing past the grace can rename a file that no longer collides; nothing is lost.
- **Every device places after the grace,** so a placed key can cost up to 3 PUTs, two of them answered 412.
- **The fold merge.** When one directory gets two folder ids, one wins. The other's order list becomes a conflict copy on each device that merges it (up to 3), and reconcile appends its children.
- **Folder spelling.** A folder made by hand in another case beside an existing one, on a case-sensitive disk, is merged into the vault's spelling after the grace, which moves those files on that disk. A case-only folder rename made on a case-insensitive disk doesn't sync (U8).
- **The bounded deferral.** A stray file that can't be read or adopted, appearing within one scan of a delete, holds that delete with a notice naming it until it is fixed or removed. After a restart, a stray seen before it (the persisted strays) defers nothing, and an opaque file with an entry was never a stray.
- **Two different files with one id** (a random 8-character collision, about 2^-40 per pair, or a file copied between projects outside sync) are treated as one file. The vault's version stays live, ours becomes a conflict copy, and a notice shows. Re-ID is deferred (U10).
- **A hand-edited valid id, or a git or History restore of files whose ids were reassigned,** counts as a delete plus a create in the bulk guard.
- **Scope crossings and renames of files without an ident** still pair a create with a vanish by blake3. That code is rarely exercised, so the generator favours it.
- **Trashing clashes with a concurrent body edit,** because `trashed_from` changes the content: a conflict copy.
- **Folders.** Two devices moving one folder at once can split it per key. A receiver can see a folder move half-way. If a binder change there writes a new `_folder.yaml` first, it ends in a fold merge.
- **Vacate-before-claim** makes a new file wait behind a frozen, held or write-parked key that is moving off its name, and a swap wait behind a blocked member; the hold's notice says so.
- **E6's floor and hiding check** are per key, from the manifests' `kid` (K8). No manifest without `kid` exists, since E6 isn't built.
- **E1's finished vectors reopen.** derive goes to 9 rows and ids to 58 cases. seal.json's file, tomb and hist bytes change, and so do 33 open-fail cases. The engine's crypto gains `identKey` and `iid`.
- **A crash after a landed write that another device built on.** The holder keeps ours and takes theirs as a copy. This is rare, and the oracle exempts only this cause (K2).
- **A storage that keeps serving an old copy past 60 s** leads to a spurious copy, or brings back a deleted file. Never a loss.
- **A backend that ignores conditions** is outside E2. E5's probe and fallback, and E6's manifest floor, cover it, with R8's list.
- **A Kalem-versus-Kalem bounce** is Kalem-origin on both sides. P §9.1.11's release-candidate idle test (E4) and the server's per-key loop brake cover it.
- **External editors trip the repetition detector** after 3 push windows of saves, and stay held until Retry or a Kalem edit (U3).
- **A broken edit of a synced file stays local.** The other devices keep the last synced version until it parses, and a remote edit repairs it (the broken bytes become a copy).
- **Files with no usable id sync as plain bytes** (ruling A). They show outside the binder where they can't be read, as on the device that made them. A receiver never adopts one unchanged. A writer's fix on one device makes it a scene everywhere by one key change; two devices fixing one at once each give it an id, and the second takes `-2` (R4 b), with nothing lost.
- **A scene broken by another program before its first sync uploads broken.** From then on every device holds it ("a broken edit stays local"), so its edits and moves stay local until its frontmatter is repaired, and another file's download can wait behind it (sweep 26, SS8a, DQ-A24: 4 x 3 = 12, on the fix list; decided with commit 6, when the app's handling of a broken scene is wired).
- **A download planned before a same-id file appears elsewhere** (only a hand-made copy, made in the seconds between plan and apply) lands beside it. Reconcile re-IDs the download, and the next round reads the copy as the scene moved and edited: both texts reach the vault, one of them under the scene's key with a history it never had (sweep 24, DQ-A14; severity 4 x likelihood 1: listed, not fixed).
- **A copy of a synced file that reconcile can't re-ID** (broken or locked) has no key, and is the one in-scope file that doesn't sync while it lasts. Its original is synced. If the original is deleted for good, the copy takes its id over and syncs (a P3 exception).
- **Record before applying** adds one state write before each Apply that writes, renames, or removes a file (new files included), and before each placement.
- **A trashed folder that lost its name** keeps its listed children. An unlisted child stays with the winner.
- **The two-scan vanish** delays an outgoing delete by one extra scan.
- **`_folder.yaml` clashes** are frequent when two devices add scenes to one chapter. Each ends as a conflict copy (a union merge later).
- **Folder renames cost N writes,** about 15 s per 60 scenes at 4 writes a second (C §6). Blobs aren't re-sent.
- **Whole files sit in memory in E2.** The spool is E3's.
- **Reconcile's adoption IDs are random.** An id-less file waits a second scan for reconcile's adoption before it goes as opaque, the opaque hold keeps receivers from adopting one, and first sync's same-name pairs catch ids that differ between two copies.
- **`ident_of` can drift from reconcile.** The core test, tier 2's per-scan assertion, and the pinned corpus catch it. A parser change moves files only between held and syncing, since R1 never reads the parser. A scope or `id_line` change bumps `rule`, and R1 fails closed (`Unopenable` or `Frozen`, never a deletion).
- **Sim fidelity.**
  - `MemLocal` has no mtime (tier 2 has the mtime-keeping wrapper), and it models a case-insensitive disk only on D0.
  - Tier 2 runs on Linux only. So Windows case and reserved names wait for E4's two-profile test, which also renames a directory's case through a temp name on Windows receivers.
- **Disk.** `cargo test (sync)` adds a third build of the kalem test binary. `disk-guard.sh` runs first, and commits 6 and 7 measure the cost.
- **Test runtime.** Tier 1 is capped by seed count (≤ ~30 s in debug), tier 2 is 16 seeds in a commit-only step, and soaks run by hand. The hostile and loop scenarios run 3 simulated hours; commit 4 measures them under the same cap.
