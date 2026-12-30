# E6 L6: Synced History Launch Enablement

## Context

- **Base commits:** `kalem` `ebacfd7f` (`main`) and sibling `kalem-sync` `ce4dfc0` (`main`, contract `v0.15`, deployed to staging `sync-staging.kalem.ink`, Version ID `96990361-600f-45a9-bf17-534d53ccfdaf`).
- **Closed prerequisites:** E6 L5 release proof (`#1`, `4ec5f30f`), damaged-History keep-syncing and same-book restart (`#2`, `779eec6e`), durable `pub_id` deduplication (`#3`, `e2359351`), multi-device `ArchiveMarker` revalidation (`#4`, `bde9a8e8`), pre-launch Sync backlog items (`#5`, `ae18b378`), forward-only production recovery (`#6`, `kalem-sync` `0339f5f`), post-L5 audit (`#9`, `9d18359f`), blinded project claim (`#17`, `kalem-sync` `ce4dfc0` + `kalem` `14c6445a`), `HistoryClock` findings (`#18`, `9d5229d2`), and History late-commit fault plus independent `HP-unique` check (`#19`, `ebacfd7f`).
- **Goal (Issue `#7`):** Record the measured storage, object-count, and meter envelope from fresh post-Job-B proof runs; verify staged rollout and recovery runbook behavior; and confirm the gated Synced History (A-minus) path is enabled for launch while keeping the production deployment boundary tracked in `#22`.

## What was decided

### 1. Gated Synced History path (A-minus)

- **Enabled inside `--features sync` with no separate History kill switch:** All E6 A-minus capabilities are active unconditionally whenever Kalem is built with `feature = "sync"` (`src-tauri/Cargo.toml`) and the app identifier matches the build mode (`identity_available` / `runtime_available` in `src-tauri/src/sync/mod.rs`). Online History is opt-in per book via Settings › Sync › Books (`OnlineHistory.svelte`, `sync_history_consent`, `sync_restart_history` in `SYNC_COMMANDS`).
- **Scope boundary:** Hosted encrypted checkpoints (`h/<device>/<counter>`) and archive blobs (`b/<bid>`), per-key rollback witness floors, Settings › Sync › Storage hosted figures, near-cap reserves, and damaged-History recovery ship in M11 (`kalem-sync/docs/CONTRACT.md` §8.4). Client-side read-only online History browsing, comparison, and scene-scoped restore (`History › Online`, zero server changes) ship in `0.2.0` Batch 2; Thin stays deferred post-launch.
- **Shipped-build and production boundary (tracked in `#22`, awaits user approval):** `feature = "sync"` remains **off by default** in shipped desktop builds (`scripts/build-win.sh`, `scripts/build-linux.sh`, `scripts/build-mac.sh`, `scripts/build-android.sh`, `scripts/release.ts`, enforced by `scripts/gate.sh` `no-sync deps` and `scripts/check-noai.ts`). Android Sync and History remain gated until P8 (`#11`, `docs/mobile.md`). Provisioning and deploying production `kalem-sync` (`sync.kalem.ink`), post-deploy production verification, amending the stale Thin sentence in `kalem-sync/docs/DECISIONS.md`, and enabling `feature = "sync"` in shipped builds are tracked in `#22` (blocked on `#11`–`#13` and explicit maintainer approval).

### 2. Measured storage, object-count, and meter envelope

Measured on `kalem` `ebacfd7f` against the committed sibling fake `kalem-sync` `ce4dfc0` (2026-12-01, post-Job-B `#4` and `#3` `pub_id`), priced with `kalem-sync/scripts/cost-model.ts` (Cloudflare pricing as of `2026-10-30`) and cross-checked against `kalem-sync/scripts/load.ts` (`costOf`).

#### Contract and service ceilings and reserves

| Resource | Trial | Paid | Source of truth |
| --- | --- | --- | --- |
| Total storage | `100,000,000 B` (100 MB) | `5,000,000,000 B` (5 GB) | `kalem-sync/src/plans.ts` (`SCHEDULE`) |
| History byte reserve (`storageReserve`) | `5,000,000 B` (5 MB) | `250,000,000 B` (250 MB) | `kalem-sync/contract/history.ts` (`max(5 MB, floor(storage / 20))`) |
| History storage ceiling | `95,000,000 B` (95 MB) | `4,750,000,000 B` (4.75 GB) | `storage - storageReserve(storage)` |
| Held-bytes cap (History / hard `503 busy`) | `195 MB` / `200 MB` | `9.75 GB` / `10 GB` | `kalem-sync/src/do/history.ts` (`capacityFailure`) |
| Total object slots | `20,000` | `200,000` | `kalem-sync/src/guards.ts` (`GUARDS`) |
| History slot reserve (`objectReserve`) | `1,000` | `10,000` | `kalem-sync/contract/history.ts` (`max(1,000, ceil(objects / 20))`) |
| History object-slot ceiling | `19,000` | `190,000` | `objects - objectReserve(objects)` |
| Concurrent uncommitted History reservations | `64` | `64` | `kalem-sync/src/do/history.ts` (`MAX_RESERVATIONS`) |
| Per-file History plaintext cap | `5,000,000 B` (trial `fileMax`) | `20 MiB` (`20,971,520 B`) | Writer: `src-tauri/src/sync/history_capture/eligibility.rs` (`core::git::MAX_FILE`); reader: `crates/kalem-sync-engine/src/hist/codec.rs` (`HISTORY_FILE_MAX`); plan `fileMax` in `plans.ts` |
| Single-object sealed max (`objectMax`) | `5,066,813 B` | `200,114,413 B` | `kalem-sync/src/plans.ts` |
| Manifest inflated / row caps | `64 MiB` / `200,000` archive / `200,000` witness | `64 MiB` / `200,000` archive / `200,000` witness | `HISTORY_INFLATED_MAX`, `HISTORY_ROW_MAX` |
| Manifest sealed cap (`objectWriteMax`) | `4,000,000 B` | `16 MiB` (`16,777,216 B`) | `HISTORY_TRIAL_SEALED_MAX`, `HISTORY_PAID_SEALED_MAX` |
| Launch writer 95% sealed allowance | `3,800,000 B` | `15,938,355 B` | `writer_sealed_allowance` (clamped to `SINGLE_PUT_MAX`, reserving 5% for future Thin full rewrites) |
| Archive marker meta overhead cap | `100 B` (`+97 B/cp` measured) | `100 B` (`+97 B/cp` measured) | `ARCHIVE_MARKER_META_MAX` |
| Write meter hold / daily refill | `250,000 µ$` / `15,000 µ$/day` | `1,000,000 µ$` / `100,000 µ$/day` | `kalem-sync/src/guards.ts` (`GUARDS.meters`) |
| History write-meter reserve floor | `30,000 µ$` (2 days refill) | `100,000 µ$` (1 day refill) | `kalem-sync/src/do/history.ts` (`historyFunds`) |
| Read meter hold / daily refill | `50,000 µ$` / `5,000 µ$/day` | `500,000 µ$` / `50,000 µ$/day` | `kalem-sync/src/guards.ts` (`GUARDS.meters`) |
| History multipart upload expiry | `30 min` | `30 min` | `kalem-sync/contract/history.ts` (`HISTORY_UPLOAD_MS`) |
| Steady-state daily-refill cost ceiling | **$0.610 / month** | **$4.637 / month** | Both daily refills emptied every day + storage at History ceiling ($0.0750 at full 5 GB; first-month initial holds add up to $0.30 trial / $1.50 paid) |

#### Measured per-checkpoint growth and multi-device costs (`growth.rs` + `multi_device.rs`)

Sustained averages cover checkpoints 2–51 per device (including each device's periodic full at checkpoint 50). Paid byte-cap lifetimes below account for initial vault usage plus both sustained History bytes and net live bytes per checkpoint (`~285 B/cp` in `text-novel`, `~643 B/cp` in `session-churn`). Route prices (µ$): `put 15.124`, `putReplace 20.126`, `get 2.818`, `changesEmpty 0.458`, `early412 0.450`, `historyAdmission 2.474`; stored History PUT `20.072`, refused History create `5.398` (conservative upper bound charging both admission stages); R2 storage `$0.015 / GB-month`.

| Scenario (60-scene book) | Devices | First full (bytes / slots) | Sustained History bytes / cp | Sustained live bytes / cp | Sustained slots / cp (H+live) | Refused creates & verify GETs / cp | Meter units verified (total) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `text-novel` | 1 | `223,285 B` / `62` | `4,557 B` | `285 B` | `2.00` | `0` | `435` (51 cps) |
| `session-churn` | 1 | `223,285 B` / `62` | `6,843 B` | `643 B` | `2.68` | `0` | `522` (51 cps) |
| `modest-images` (four 4.8 MB PNGs, 1 replaced every 10 cps) | 1 | `19,435,204 B` / `66` | `487,145 B` | `643 B` | `2.78` | `0` | `540` (51 cps) |
| `multi-2` (`session-churn`) | 2 | dev A `223,285 B` / `62`; dev B `8,716 B` / `2` | `7,391 B` | `644 B` | `2.70` | `1.60` (`6,544 B`) | `1,090` (102 cps) |
| `multi-3` (`session-churn`) | 3 | dev A `223,285 B` / `62`; dev B `8,716 B` / `2`; dev C `8,698 B` / `2` | `7,885 B` | `644 B` | `2.71` | `1.59` (`6,844 B`) | `1,518` (153 cps; down from `1,816` pre-Job-B) |

| Writer profile | Devices | µ$ / cp (H + live + reads) | Write refill / day (trial / paid) | Read refill / day (trial / paid) | Total $/month (yr-1 end) | Paid years to cap (bytes / slots) |
| --- | ---: | ---: | --- | --- | ---: | --- |
| Light (5 cps/day, `text-novel`) | 1 | `60.3` (`40.1 + 20.1 + 0`) | `2.0%` / `0.3%` | `0%` / `0%` | **$0.0093** | `537.6 y` / `52.0 y` |
| Typical (15 cps/day, `session-churn`) | 1 | `83.1` (`51.8 + 31.3 + 0`) | `8.3%` / `1.3%` | `0%` / `0%` | **$0.0386** | `115.9 y` / `12.9 y` |
| Typical (15 cps/day, `session-churn`) | 2 | `109.8` (`60.8 + 31.7 + 17.3`) | `9.3%` / `1.4%` | `5.2%` / `0.5%` | **$0.0508** | `107.9 y` / `12.8 y` |
| Typical (15 cps/day, `session-churn`) | 3 | `122.8` (`60.9 + 31.8 + 30.1`) | `9.3%` / `1.4%` | `9.0%` / `0.9%` | **$0.0568** | `101.7 y` / `12.8 y` |
| Heavy (30 cps/day, `session-churn`) | 1 | `83.1` | `16.6%` / `2.5%` | `0%` / `0%` | **$0.0771** | `57.9 y` / `6.5 y` |
| Heavy (30 cps/day, `session-churn`) | 3 | `122.8` | `18.6%` / `2.8%` | `18.0%` / `1.8%` | **$0.1136** | `50.9 y` / `6.4 y` |
| Heavy (30 cps/day, `modest-images`) | 1 | `85.1` | `17.0%` / `2.6%` | `0%` / `0%` | **$0.1581** (~$0.149 capped at 4.75 GB) | **`0.89 y`** / `6.2 y` |

Every typical and heavy text writer sits well below the `$0.18 / account-month` fleet model input (`FLEET.perAccountMonthUsd`), and paid typical writers sit at `101.7–115.9` years for bytes and `12.8–12.9` years for slots. Keep `200,000` paid slots and `100 MB` trial storage unchanged, and keep Thin deferred after launch with heavy daily image churn (`0.89 y`) as its first target.

#### Measured revalidation (`revalidation.rs`, 60-scene book, post-Job-B)

| Case | Blob full GETs | Blob bytes | Manifest GETs | Listings | History meter | Retry taps |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `after-epoch-change` (own proofs) | `0` | `0 B` | `0` | `2` | `4` | `1` |
| `delta-after-epoch` | `0` | `0 B` | `0` | `0` | `4` | `0` |
| `after-restart` (saved head marker + anchor listing) | `0` (was `60`) | `0 B` | `0` | `2` | `4` (was `64`) | `0` |
| `second-device-first-full` (A's head marker vouches) | `0` (was `60`) | `0 B` | `0` | `0` | `4` (was `64`) | `0` |
| `second-device-after-epoch-change` (B5 epoch isolation) | `59` | `212,289 B` | `0` | `2` | `63` | `1` |

### 3. Rollout and recovery runbook verification

1. **Staged rollout and client compatibility:**
   - **Live staging HTTP probe** (`bun e2e/real/staging-http-probe.mjs ~/.config/kalem-staging/staging-header …` against `sync-staging.kalem.ink`, `ce4dfc0`, contract `0.15`, `minClient: "0.1.0-alpha.5"`): **PASS in `10.2 s`**. Verified `200 GET /v1/meta`, `426 client_too_old` for `kalem/0.1.0-alpha.4`, `426 update_required` for an unfenced write with no `Kalem-Vault-Epoch`, `201`/`200` fenced live round-trip, `201` roomy History write, `18 × 5,066,813 B` fills leading to `429 history_reserve (bytes)` on a History write while a `5,066,813 B` foreground live write succeeded (`201`/`200` on device B), and clean `202` account deletion.
   - **Staging-to-production isolation:** `bun scripts/release.ts --staging-self-test` passed (`release staging refusal self-test: ok`), confirming releases refuse `KALEM_SYNC_STAGING` in both environment and `.cargo/config.toml`; `scripts/build-staging.sh --order-test` passed in the L5 `--release` gate (`20261130T063953Z-403225`), and `kalem-sync` `bun scripts/deploy-check.ts` passed (`deploy check: OK`).
   - **Emergency rollout controls (`kalem-sync/docs/runbooks/ops.md` §§1, 2, 5, 7):** Operator brakes (`bun scripts/config.ts set mode read_only|off --remote`, `alarms defer`, `blockedClients <ver>`) apply to the whole service (there is no operator-side History-only pause switch; per-account meters bound History spend automatically). Worker code rollback (`wrangler rollback`) restarts Durable Objects without rewinding D1/DO state, within a compatible DO schema version (the DO fails closed on unknown future schema versions in `kalem-sync/src/do/account.ts`).
2. **Recovery behavior:**
   - **Production incident recovery is forward-only (`kalem#6` Option A; `kalem-sync/docs/runbooks/ops.md` §9):** Per-account DO `restore` is refused unconditionally everywhere, and D1 rollback `reconcile` plus staging `drill` are hard-refused outside staging (`ADMIN_DRILL` / `DO_RESTORE_DRILL`; verified by `kalem-sync` `test/worker/admin/restore.test.ts` 20/20 + `test/do-restore.test.ts` 13/13 PASS).
   - **Damaged online History recovery (`kalem#2`):** When a book's online History is damaged, live syncing continues, older or mismatched versions go to Conflicts, and Settings › Sync offers "Start History again from this device" (`sync_restart_history`) in the same vault (`sync::hosted_fake::recovery` 27/27 PASS; `kalem-sync` `test/worker/e6-history.test.ts` 25/25 PASS). `fresh_binding` remains IPC-only in Rust (`docs/sync-engine-map.md`, `bookJobs.svelte.ts`) for wrong-book create/claim paths and tests.
   - **Near-cap reserves vs heavy-use triage:** `429 history_reserve` (`bytes`, `objects`, `writes`) pauses History cleanly without raising global account quota/meter stops while foreground text continues (`sync::hosted_fake::history::publication_grid::capacity` 10/10 PASS; live staging byte-reserve probe PASS). Account-level `heavy_use` alerts remain an independent operational triage path (`ops.md` §3).
3. **Production launch gate (tracked in `#22`, awaits explicit user approval):**
   - Follow `kalem-sync/docs/runbooks/h8b-setup.md` §9 verbatim as the single source of truth (production D1/KV/R2 provisioning, secrets, D1 migrations, `secrets.ts push production main --first-deploy` which runs `deploy-check.ts`, `prod-*` git tag, admin Worker push, `secrets.ts check`, `/health`, and `signupCap 30`).
   - Run post-deploy production verification (`GET https://sync.kalem.ink/v1/meta` confirming `contract: "0.15"` and `minClient: "0.1.0-alpha.5"`, plus a self-cleaning probe once sign-ups open; `staging-http-probe.mjs` intentionally refuses non-staging hosts).
   - Amend `kalem-sync/docs/DECISIONS.md` ("Near the cap, the app suggests thinning") to match the shipped `429 history_reserve` pause and post-launch Thin deferral, complete `#11`–`#13`, and enable `feature = "sync"` in shipped builds.

## Alternatives rejected

- **Enabling `feature = "sync"` in shipped desktop builds during L6:** Rejected because production `sync.kalem.ink` is not yet provisioned or deployed, Android P8 (`#11`), Security (`#12`), and Public launch (`#13`) remain open, and shipping a build pointing at unprovisioned production would violate `AGENTS.md` ("Ship unfinished features off") and fail `no-sync deps` / `check-noai.ts`.
- **Adding a separate runtime or Cargo kill switch for Synced History inside `feature = "sync"`:** Rejected because Synced History is already per-book opt-in (`OnlineHistory.svelte`), proven through L5 + `#2`–`#6` + `#17`–`#19`, and required at M11 launch; on the server side, operators retain whole-service `mode read_only|off` and `blockedClients`, while per-account meters bound History spend without a separate History-only operator switch.
- **Shipping Thin before launch or raising plan caps:** Rejected on the fresh post-Job-B numbers (`101.7–115.9` years to paid byte ceiling and `12.8–12.9` years to paid slot ceiling for typical writers; `$0.0568/mo` on 3 devices vs `$0.18/account-month` fleet budget).
- **Enabling production D1/DO rollback before launch:** Rejected per `#6` Option A (deferred post-launch to `#21` only if production rollback is ever needed).

## User calls

- **A-minus launch scope and near-cap reserves (2026-11-21 / 2026-11-27, tracked in `kalem-sync/docs/CONTRACT.md` §8.4 and `#1`):** Ship hosted checkpoint uploads, manifests as heads, witness floors, hosted storage reporting, and the `v0.13`+ epoch fence at M11; pause History via `429 history_reserve` near caps while foreground manuscript writes continue; keep `200,000` paid slots and `100 MB` trial storage; defer Thin post-launch. *(See Unchecked note below regarding the unamended `kalem-sync/docs/DECISIONS.md` line tracked in `#22`.)*
- **Save-durability budget and Android P8 boundary (2026-11-27, `docs/ARCHITECTURE.md` §14 #66–#67, `docs/mobile.md`, `#11`):** Keep the 100 ms save-durability budget (`I-capture` scoped to syncing books); gate Android Sync and History behind P8 (`#11`).
- **Option A on `#6` (2026-11-30, `kalem-sync` `0339f5f`):** Production D1 rollback and DO restore stay disabled and hard-refused; incident recovery is forward-only; full credential interlock and payment-evidence replay deferred to `#21`.
- **Option A on `#17` (2026-11-30, `kalem-sync` `ce4dfc0` + `kalem` `14c6445a`):** Blinded per-account `Kalem-Project-Claim` on vault create (contract `v0.15`), converging concurrent first-enables into one vault.

## Invariants and pins

- **Envelope limits:** `hist::tests::launch_history_envelope_limits_hold` (`crates/kalem-sync-engine/src/hist.rs`), `sync::history_capture::preflight_tests::*`, and `engine::history_write::tests::preflight::*`.
- **Gated command and build surface:** `commands::sync::tests::the_sync_command_set_is_listed` (`sync_history_consent`, `sync_restart_history`), `sync::staging_identity_and_copy`, `scripts/release.ts --staging-self-test`, `src/lib/help/sync.test.ts` (13/13), `scripts/check-sync-legibility.py`, and `scripts/gate.sh` (`no-sync deps`).
- **Measured growth, multi-device, revalidation, and reserves:** `sync::hosted_fake::history::publication_grid::growth::*`, `multi_device::*`, `revalidation::*`, `capacity::*` (10/10), `sync::hosted_fake::recovery::*` (27/27), `kalem-sync-engine` `--features sim` (2,288 passed) and `--features vectors` (2,290 + 37 vectors passed).
- **Server rollout, load, E6 admission, and forward-only recovery:** `kalem-sync` `test/worker/load.test.ts` (6/6), `test/worker/e6-history.test.ts` (25/25), `test/worker/admin/restore.test.ts` (20/20), `test/do-restore.test.ts` (13/13), `bun scripts/deploy-check.ts`, and `e2e/real/staging-http-probe.mjs` against `sync-staging.kalem.ink` (`ce4dfc0`).

## Unchecked and modeling notes

- Early E6 scope and cap-retention calls (A-minus without Thin, keeping `200,000` paid slots and `100 MB` trial storage) were recorded in local E6 planning notes and implemented in `kalem-sync/docs/CONTRACT.md` §8.4 and `#1`; `kalem-sync/docs/DECISIONS.md` still contains an older "Near the cap, the app suggests thinning" line, which `#22` tracks for amendment before Sync launch.
- A refused History create (`412`) is priced conservatively as `early412 + 2 × historyAdmission` (`5.398 µ$`); if a refusal skips admission, multi-device write costs drop by up to ~`16 µ$/cp` on 3 devices.
- Multi-device image churn was not separately measured; deduplication prevents storing duplicate copies on additional devices, while an unvouched second device would pay verify GETs only after an epoch change.
- Cloudflare alarm wake-ups, idle traffic, and live-socket tickets sit outside the per-checkpoint route model; an earlier staging live soak (2026-11-28, unarchived in-repo) observed 10 idle hibernated sockets billing `0 GB-s` in the 15-minute idle window.
- Production `sync.kalem.ink` provisioning, first production deploy, post-deploy production verification, and enabling `feature = "sync"` in shipped installers remain intentionally unexecuted and tracked in `#22`.
