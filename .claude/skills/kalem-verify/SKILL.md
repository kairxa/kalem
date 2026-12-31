---
name: kalem-verify
description: Choose and run Kalem's gates, targeted tests, mocked UI, and real app smoke checks. Report the result with logs or screenshots.
---

# Verify Kalem

Run commands from the repo root unless shown otherwise. Load Cargo with `source "$HOME/.cargo/env"`. Follow the [disk rules](../../../AGENTS.md#disk-space) before builds and heavy tests. Check for a running gate or builder before starting a timing or performance test.

## Gates

| Need | Command | Scope |
| --- | --- | --- |
| Check a change while working | `scripts/gate.sh --fast` | Quick checks, Rust checks and tests, frontend checks, and serial timing tests. Includes Windows cross-Clippy. |
| Certify the finished tree | `scripts/gate.sh` | Fast checks plus Sync tests against the committed sibling fake, Android Gradle when applicable, EPUB checks, Playwright and burn-in, and web bundle checks. Windows packaging runs when the change matches `BUILD_PATHS`. |
| Certify a release | `scripts/gate.sh --release` | Adds Windows and Linux packaging, both review projects, perf, historical pixel guards, real-disk timing, the staging build-order check, and the xbuild spike. See the [macOS build guide](../../../docs/build/macos.md) for the separate Mac build. |
| Pre-release hardening soak (Tier 3) | `scripts/qa-release.sh` | Runs the dual PSD oracle (`ag-psd` + `psd-tools`, skipped when receipt BLAKE3 pins match unless `--force-psd`), `qa_torture` (150k-word 5-format compile + `epubcheck` + `pdfjs-dist` + 40-page 300 DPI PSD peak RSS), 500-doc Rust↔TS storyboard parity, Publish HTML conformance, and 5-seed `--project=qa` monkeys. See [docs/qa-hardening.md](../../../docs/qa-hardening.md). |

- Add `--plan` for a read-only list of the mode, packaging and Android decisions, and each step's reuse inputs. Use `--help` for flags and [the ledger](#logs-and-reuse) for recent timings.
- The first seven steps run before the builds: inputs self-test, fmt, Sync legibility, update config, i18n lint, names dataset, and dead code. The rest skips on a red quick step unless you pass `--keep-going`. To check the input mapping alone, use `scripts/gate.sh --self-test-inputs`.
- Android-path changes and `--android` make Android checks required. Fast runs Clippy. Commit and release also check offline Gradle and backup exclusion. Other changes use advisory Android checks. See [how the gate evaluates Android](../../../docs/mobile.md#66-how-the-gate-sees-android-code-and-the-phone-and-tablet-layouts).
- The gate uses a lock in Git's common directory, including across linked worktrees. A busy run exits 75. `--wait[=SECONDS]` queues behind it, with a default wait of 4,500 seconds. Keep the lock file in place.
- Keep the gate's assertions active. The gate refuses `PW_ALLOW_ONLY`, `INSTA_FORCE_PASS`, `INSTA_FORCE_UPDATE`, and `KALEM_TIMING`, and requires an integer of at least 3 if `KALEM_PERF_SAMPLES` is set. The [hook recipes](../../hooks/README.md) are opt-in.

### Logs and reuse

The gate prints the run directory and a ledger summary. The default state directory is `${XDG_CACHE_HOME:-$HOME/.cache}/kalem-check-m1`. `KALEM_CHECK_STATE` and the older `KALEM_CHECK_LOGS` override it. Look in `runs/<run>/<step>.log`, or use `latest-fast`, `latest-commit`, and `latest-release`. The step log starts with the reason it ran or reused a result. `history.tsv` records the step, mode, key, outcome, seconds, output identity, and origin.

Read the failing step's log first. For a code failure, reproduce and check the fix with that step's command, then run the gate once on the finished tree. For an unchanged-tree flake, repeat the same gate command and let the reuse ledger select work. If a step has failed twice on the same inputs, isolate and fix or report the test instead of retrying it again.

Reuse is automatic by step inputs, environment, mode, and relevant output files. Step file inputs include tracked and untracked files within the selected paths. File content matters more than commit identity or timestamps. The input self-test checks statically discoverable reads and tests the mapping with a planted omission. `--resume` is accepted for existing callers. Use `--full` to force every step or after changing unkeyed tools or inputs, such as installed browser binaries. `--full` also enables the historical pixel guards.

The plain test's fixture EPUBs are keyed for `epubcheck`. The web bundle checks use `dist/` and `dist-ai/`, and the Windows checks use the packaged flavour outputs. The IPC type check compares the type files before and after both app test variants. Treat a release summary's SKIP or WARN as a check still requiring evidence.

### One check at a time

| Need | Command or source |
| --- | --- |
| Plain app tests | `(cd src-tauri && cargo test)` |
| AI app tests | `(cd src-tauri && cargo test --features ai)`. The gate sets `KALEM_COMPILE_FIXTURES_OUT` for this run to keep the plain EPUBs intact. |
| Sync app tests | `(cd src-tauri && cargo test -p kalem --features sync --lib sync::)`. For the committed sibling fake, all filters, and the coverage floor, see `cargo_test_sync` in [the gate](../../../scripts/gate.sh). |
| Sync source guard | `python3 scripts/check-sync-legibility.py`. Use the [legibility skill](../kalem-legibility/SKILL.md) for registry changes and planted failures. |
| Comment ratchet | `python3 scripts/check-comments.py --self-test && python3 scripts/check-comments.py`. Use the [delete-comment skill](../delete-comment/SKILL.md) to remove comments and lower ceilings. |
| Windows Rust | `(cd src-tauri && cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets -- -D warnings)`. Match the failing step’s features. |
| Dependency rules | Use the `cargo tree -i` commands in [the gate](../../../scripts/gate.sh) with the failing package, target, and features. |
| Frontend | `bun run check`, `bun run test`, and `bun x tsc -p e2e/tsconfig.json`. |
| i18n and script tests | `bun scripts/lint-i18n.ts` and `bun x vitest run --config scripts/vitest.config.ts`. |
| Names dataset | `bun scripts/check-names.ts`. Its [tests](../../../scripts/check-names.test.ts) use the script Vitest config. |
| Dead code | `scripts/check-dead-code.sh`. See its commands and [knip config](../../../knip.ts) for scope. |
| EPUB | `scripts/epubcheck.sh --self-test`, `scripts/epubcheck.sh <file.epub>`, or `scripts/epubcheck.sh` for the fixtures in `src-tauri/target/compile-fixtures/`. |
| Bundle | `bun scripts/check-bundle.ts --self-test`, then `bun scripts/check-bundle.ts dist --ai dist-ai` after the web build. Read the [checker](../../../scripts/check-bundle.ts) for startup growth, AI slack, and lazy chunk rules. |
| No-AI and no-Sync artifacts | `bun scripts/check-noai.ts --self-test`, `bun scripts/check-noai.ts --dist-only`, `bun scripts/check-noai.ts` for the Windows build, or `bun scripts/check-noai.ts --linux` for Linux packages. The [checker](../../../scripts/check-noai.ts) owns marker and size limits. |
| Update config | `bun scripts/check-update-config.ts --self-test`, then `bun scripts/check-update-config.ts`. |
| Android | `scripts/check-android.sh clippy` or `scripts/check-android.sh gradle` after the Android disk check. |

The EPUB fixture check needs `en.epub`, `id.epub`, `en-marked.epub`, and `id-marked.epub`. Exit 0 means clean. Exit 1 includes missing fixtures and validation errors. Exit 3 means the tools were unavailable. See [epubcheck.sh](../../../scripts/epubcheck.sh) for pinned tools and the cache. Install the pinned Cargo checker with `cargo install cargo-machete --version 0.9.2 --locked` if it is missing. To remove dead code, use `bun x knip --treat-config-hints-as-errors` and `cargo machete`. If using `bun x knip --fix --fix-type exports,types`, inspect the diff and check callers before accepting it. Follow the [dead-code script](../../../scripts/check-dead-code.sh) for dynamic imports. Change a generated file through its generator.

### Sync engine

Run both feature suites when changing the engine:

```bash
cargo test -p kalem-sync-engine --features sim
cargo test -p kalem-sync-engine --features vectors
```

The gate runs engine and crypto with `kalem-sync-engine/vectors`. The production History vector test is compiled under `vectors`, separate from the coverage exercised by the `sim` command. See the [engine features](../../../crates/kalem-sync-engine/Cargo.toml) and [History vector test](../../../crates/kalem-sync-engine/src/engine/history_read/tests.rs).

### Help and guide copy

After changing guide or Help copy, run:

```bash
bunx vitest run src/lib/help/sync.test.ts
(cd src-tauri && cargo test -p kalem --features sync --lib core::guide::tests::)
```

The [test](../../../src/lib/help/sync.test.ts) pins digests of the approved English and Indonesian Sync guide passages and checks Sync Help. When approved copy changes, update the matching digest deliberately. The base entries are in [entries.json](../../../src/lib/help/entries.json), the bundled scenes in [the guide resources](../../../src-tauri/resources/guide/), and the version in [guide.rs](../../../src-tauri/src/core/guide.rs). When Show me targets change, use `bun run e2e e2e/app/help.spec.ts` and check [show.ts](../../../src/lib/help/show.ts).

### Timing and performance

Put wall-clock Rust checks behind `#[ignore = "timing: …"]` and use `timing()` from [the Vitest helper](../../../src/lib/testing/timing.ts). Run timings alone.

```bash
(cd src-tauri && cargo test --tests -- --ignored --test-threads=1)
(cd src-tauri && cargo test --tests --features ai -- --ignored --test-threads=1)
mapfile -t timing_files < <(rg -l 'testing/timing' src -g '*.test.ts')
KALEM_TIMING=1 bun x vitest run --no-file-parallelism -t 'timing: ' "${timing_files[@]}"
(cd src-tauri && cargo test -p kalem --features sync --lib -- --ignored --test-threads=1 --nocapture timing_tests::simulated::)
scripts/gate.sh --real-disk-timing
bun run e2e --project=perf --workers=1
```

The timing step runs modeled Sync autosave with a 100 ms budget. Release adds real-disk timing. The real-disk command uses the same idle checks as release, including a 1-minute load at or below 1.50 and the I/O pressure check. A deferred run exits 75. The real-disk scenes judge save p99 on the median of three runs at a 30 ms cap and check the flush counts. See [command timing](../../../src-tauri/src/sync/command_timing_tests.rs) and [History timing](../../../src-tauri/src/sync/history_capture/timing_tests.rs).

Read the failing scene, measured budget, and load in the perf log. Check a loaded failure alone on an idle machine. Keep the assertions in [the perf specs](../../../e2e/perf/) and the timing tests intact.

## Mocked UI in Chromium

The [Playwright config](../../../playwright.config.ts) builds fresh static mock bundles (`dist-e2e` / `dist-e2e-ai`, keyed by `KALEM_E2E_PORT`) and serves them via `vite preview` on 5174 for plain and 5175 for AI by default (`KALEM_E2E_DEV_SERVER=1` switches to live `vite --mode mock` dev servers, which `--project=perf` enables automatically). Use `bun run dev:mock` and open `http://127.0.0.1:5173/?seed=sample` for hands-on checks. The mock controls are on `window.__kalemMock`, and `__kalemMock.reset()` starts over. See [mockConfig](../../../e2e/fixtures.ts) and the [mock backend](../../../src/dev/mock-backend.ts) for seeds and options.

```bash
bun run e2e e2e/app/flows.spec.ts
bun run e2e e2e/app/flows.spec.ts -g autosave
bun run e2e --project=chromium e2e/app/flows.spec.ts -g autosave --repeat-each=5
bun run e2e --project=chromium e2e/app/storyboard.spec.ts
bun run e2e --project=chromium --project=phone --project=tablet e2e/app/storyboard-canvas.spec.ts e2e/phone/storyboard-canvas.spec.ts e2e/tablet/storyboard-canvas.spec.ts
bun run e2e --project=ai e2e/ai/memory.spec.ts --workers=3
KALEM_E2E_DEBUG=1 bun run e2e e2e/app/flows.spec.ts -g autosave
bun e2e/burn-in.ts
KALEM_BURN_IN_BASE=HEAD^ bun e2e/burn-in.ts
```

The gate uses [e2e/gate.ts](../../../e2e/gate.ts) with [e2e/affected-specs.ts](../../../e2e/affected-specs.ts) active on `commit` gates: it runs changed tests first, then mapped affected specs (plus sentinels and `meta/*`), and falls back to the full suite on `--release`, `--full`, `KALEM_E2E_FULL=1`, or any unmapped/shared path. It writes `e2e-shadow.json` and appends to the state directory's `e2e-shadow.tsv`. A `remote-e2e.conf` in the state directory can select a runner with `runner=<path>`. The gate keys on its fingerprint and falls back to local for an unavailable runner. Burn-in repeats new and changed tests up to ten times at five workers, subject to its budget.

- Focus by file or `-g`. `PW_ALLOW_ONLY=1` is available for an intentional local focus. For side-by-side runs set distinct `KALEM_E2E_PORT`, `KALEM_E2E_AI_PORT`, `KALEM_E2E_OUT`, and `KALEM_E2E_REPORT`. Playwright empties its selected output directory at the start. Stop only a server you own if its port is still in use.
- For a dev-server 504 on an optimized dependency, check `optimizeDeps.include` and the separate plain and AI Vite caches. See [Vite config](../../../vite.config.ts) and [the e2e Vite config](../../../e2e/vite.e2e.config.ts).
- Import `test` and `expect` from [fixtures.ts](../../../e2e/fixtures.ts). Browse [app specs](../../../e2e/app/), [AI specs](../../../e2e/ai/), and [helpers](../../../e2e/helpers/) for a matching example. Use `ui(page)` from `helpers/ui.ts` for selectors, `mock` and the IPC helpers from `helpers/ipc.ts` for backend controls, and `ai(page)` from `helpers/ai.ts` for AI.
- Use the console guard to catch rejected calls, console errors, page errors, HTTP failures, and error toasts. Use `guard.allow()` for an expected error. Filter IPC reads with `ipcMark`, `callsSince`, `waitForIpc`, and `appCalls`. Use the whole log only when needed. On failure, open `ipc-log.json` and `console-guard.txt` under the run's artifacts.
- Name app timers in [timers.ts](../../../src/lib/timers.ts). Set `mockConfig.timers.run` or `.hold`, or use `timers.hold/release/flush/pending` from `helpers/ipc.ts` for ordered assertions. For an action that must flush a dirty edit, hold autosave while typing, then let the action write. Use observable conditions for waits.
- Use `axe()` for accessibility and `axeOnGlass()` for the frosted theme on solid light and dark grounds. For mock-only fault plants, see `KALEM_MUTATE` in [the e2e Vite config](../../../e2e/vite.e2e.config.ts).
- Regenerate image fixtures with `bun scripts/make-test-images.ts` and PDF fixtures with `bun scripts/make-test-pdfs.ts`. Change generated mock source through its generator.

### Screenshots and baselines

Use [the design-review skill](../kalem-design-review/SKILL.md#capture-the-views) for review captures. Default reports are in `playwright-report/`. Open a report with `bun x playwright show-report`. Release uses separate review and perf output folders. Local runs default to `video: 'off'`, `trace: 'off'`, and `screenshot: 'only-on-failure'` (plus `ipc-log.json` and `console-guard.txt` on failure); gate and burn-in runs (`playwright.e2e-build.config.ts`) also keep the zero-cost action/console/network timeline trace on failure. Pass `KALEM_E2E_DEBUG=1` (or `KALEM_E2E_TRACE=1|timeline`, `KALEM_E2E_VIDEO=1`) when debugging a failure.

For an approved snapshot change, regenerate visual baselines on Ubuntu 24.04 (`kalem-grid-e2` under `FONTCONFIG_FILE="$HOME/e2e-fonts.conf"` — never on Arch/macOS, whose FreeType rasterization differs), upload the new `baselines-<sha16>.tar.gz` to `dl.kalem.ink/dev/baselines/`, update `scripts/fetch-baselines.sh`, commit, gate, push, and then prune superseded R2 baseline archives with `bun run baselines:prune` (fetches `origin` `main` + `release/*`, keeps those plus working-tree pins; run `bun run baselines:prune:dry` to preview). List intended changes in [the baseline ledger](../../../e2e/meta/rebaselines.ts), append the record to `REBASELINES`, and update `CURRENT_REBASELINE_IDS` and `CURRENT_CHANGE_LABEL`. Use a bar or box guard for a localized change. Follow the [baseline spec](../../../e2e/meta/baselines.spec.ts) and its base-commit cases to keep unaffected pixels from the approved image. Use `settle(page)` before screenshots so both `scrollTop` and `scrollLeft` reset after inspector or drawer layout shifts (note: in Plot, resetting scroll triggers `.scrolling` for 250 ms, so await `gridIdle(page)` before clicking a plot card after `settle`).

### Motion and frame strips

Motion is off by default. Use `--grep @motion` for motion checks, and tag new ones or set `test.use({ motion: 'on' })`. For a transition, capture `frameStrip(page, testInfo, name, trigger, options)` from [the frame helper](../../../e2e/helpers/frameStrip.ts). For mounted bars, popovers, or sheets, use `seekAnimation(page, { selector, seekSelector, scope })` with `region: () => paddedBox(page, selector)` (using `seekSelector` for sibling `.scrim` on clipped sheet strips, or `scope: 'document'` for full-page strips) so animations freeze before the trigger and seek deterministically without wall-clock races; for already-mounted elements whose CSS transitions start on toggle, keep an explicit running-animation `waitForStart` predicate. Use `startProbe` and `stopProbe` to measure the part that moves. Read the tiled PNG in order. Check that the motion has intermediate frames and a stable final frame, with no blank frame, flash, or unrelated layout jump. See the [visual spec](../../../e2e/app/visual.spec.ts) for motion and reduced-motion examples. In Vitest, pre-warm or extend timeouts for cold dynamic `.svelte` chunk imports (with `signal.throwIfAborted()` before DOM mutation) and synchronize on explicit promises rather than fixed `Promise.resolve()` microtask counts.

## Windows app and packages

From WSL, build both flavours with `scripts/build-win.sh --flavour both`, or choose `plain` or `ai`. Run the smoke on the flavour you built:

```bash
e2e/real/run-smoke.sh --launch --flavour plain
e2e/real/run-smoke.sh --launch --flavour ai
```

With `--launch`, the [smoke script](../../../e2e/real/run-smoke.sh) starts the dev copy with CDP and defaults `KALEM_CHECKPOINT_IDLE_SECS` to 3. The Windows Node process connects over CDP. Use `scripts/run-win.sh release --cdp` for a manual launch. For a plain smoke against a manually launched app, set the same short checkpoint timer at launch. `run-win.sh` also supports `--flavour`, `--start`, and `--port N`. Stop the dev copy with `scripts/run-win.sh --stop` if left running.

The smoke supports `--setup-only`, `--probe`, `--keep`, and `--no-close`. Plain runs the general smoke and no-AI checks. AI runs the AI-only checks. Read the final `RESULT:` line, including the EPUB outcome where reported. The default output is `test-results/real-smoke/`, with `report.json`, screenshots, and the IPC summary. Treat a MANUAL item as evidence still to be collected. The [smoke spec](../../../e2e/real/smoke.mjs) owns the checks, artifact names, and platform exceptions. Use `node --check e2e/real/smoke.mjs` for syntax alone.

For Windows hot reload, run `bun run dev` in one shell and `scripts/build-win-dev.sh` in another. To build and launch separately:

```bash
(cd src-tauri && cargo xwin build --target x86_64-pc-windows-msvc)
KALEM_CHECKPOINT_IDLE_SECS=3 scripts/run-win.sh debug --cdp
e2e/real/run-smoke.sh
```

For the standalone git2 and Typst smoke, run `(cd crates/xbuild-spike && cargo xwin build --release --target x86_64-pc-windows-msvc)`. Copy `crates/xbuild-spike/target/x86_64-pc-windows-msvc/release/xbuild-spike.exe` to a Windows-local folder. Run it with a disposable repository path and check for `committed <oid>`.

### Signed updater

- Mock the updater with `?update=on` or `mockConfig.update`. See [the update helpers](../../../e2e/helpers/update.ts) and [the update spec](../../../e2e/app/updates.spec.ts) for scheduling, mock time, and error cases. Rust checks live in [core tests](../../../src-tauri/src/core/tests/update.rs) and [plugin integration](../../../src-tauri/tests/update_plugin.rs).
- Run `e2e/real/update-smoke.sh [--flavour plain|ai|both] [--skip-build]` for the throwaway signed update. The fixture build uses `bun scripts/release.ts --version <version> --test-key --overlay test`. The `--real-key` check belongs to the user.
- Follow the [release policy](../../../AGENTS.md#branches-and-releases) and [release script](../../../scripts/release.ts). For the signed Windows release, use `bun scripts/release.ts --version <version> --key ~/.config/kalem/updater.key` from a clean tree with the user signing at the terminal. Check `src-tauri/target/release-out/` for releases and `src-tauri/target/update-test/` for test builds. `bun scripts/release-upload.ts <folder>` previews the upload. Use `--go` only with explicit user approval.

## Sync staging and NTFS

- Run `python3 scripts/test-windows-disk.py` from WSL for the case-folding NTFS checks.
- Run `scripts/build-staging.sh windows`, `scripts/build-staging.sh linux`, or `scripts/build-staging.sh both` (the default). Use the launchers under `src-tauri/target/flavours/staging/{windows,linux}/` from a local folder. They keep the two profiles separate and use `KALEM_SYNC_STAGING_SECRET_FILE` for the header file. Check the app's staging label before signing in.
- Run `e2e/real/run-staging-two-profile.sh` for Windows and `e2e/real/run-staging-two-profile-linux.sh` for Linux. Both verify staging build markers first. The Linux runner needs WebKitWebDriver, tauri-driver, and a private keyring session. The shared [checklist](../../../e2e/real/staging-checklist.mjs) owns the disposable account and History checks. Windows logs and screenshots go under `/tmp/kalem-scratch/7a/`.
- Run `bun e2e/real/staging-http-probe.mjs <header-file> <out-dir> [--traces-only]` for the staging version and History reserve checks. Use `--traces-only` to omit the reserve leg. The redacted evidence is `probe.json`.
- Run `scripts/build-staging.sh --order-test` for Cargo's staging-to-production invalidation. It builds both Windows controls with Sync, the same target, and the same test identifier, then checks each binary's markers. See [staging policy](../../../docs/sync-e4.md) and [the script](../../../scripts/build-staging.sh) for expected markers and verification options.

## Linux app and packages

Use `scripts/dev-wslg.sh` to start the real WebKitGTK app from WSL. Confirm the window with `xwininfo -root -tree | grep -i Kalem`. Use `GDK_BACKEND=x11` for a packaged app that needs WSLg X11. Verify UI interactions in the window and stop the session you started with Ctrl+C.

For the offscreen WebKitGTK mock probe, start `bun run dev:mock`, then run `WEBKIT_DISABLE_COMPOSITING_MODE=1 python3 -I scripts/webkitgtk-probe.py <out-dir>`. It writes `wk-*.png` screenshots. The probe covers the frontend in WebKitGTK.

Build `.deb` packages with `scripts/build-linux.sh --flavour both`, then `bun scripts/check-noai.ts --linux`. See [the Linux package checklist](../../../docs/build/linux.md).

## Report evidence

Give the command, result, and output or artifact for each check. Record manual, skipped, and unchecked items by name. Open each screenshot before citing it. On failure, include the first failing assertion, the log, and the IPC or screenshot evidence when present. Close the app and servers you started.
