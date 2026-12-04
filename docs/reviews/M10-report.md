# M10 report: the signed updater

M10 adds a signed updater to both flavours, following the user's decisions of 2026-10-26. It was built overnight under the user's instruction "plan and build, publish nothing".

- **Nothing was uploaded or published.** No release was built with the real key.
- **The real key was never used.** Every signed file here comes from the throwaway test key in `src-tauri/tests/fixtures/update/`.

**How it was built:**
- **Plan and definition of done** in `docs/ARCHITECTURE.md` (§12 M10, `### M10: definition of done`).
- **Build, solo.** Each piece was tested as it landed, against a local update server.
- **Design review** (`M10-design-review.md`, 8.0/10).
- **Adversarial code review.** Three lenses ran: security, data and tests. Each finding was checked by a refuter. 17 of the 27 findings were confirmed, and all 17 were fixed, each with a test that fails without its fix.
- **Final runs on the finished tree:** the full gate, the real update smoke and the real smokes.

**What ships:**
- **Checking.** Kalem checks `updates.kalem.ink` about once a day: only after the first-launch note was seen, and only while "Check for updates automatically" is on. "Check now" checks any time.
- **Downloading and verifying.** Kalem downloads the setup for its own edition, verifies its minisign signature against the key built into it, and offers **Restart to update**.
- **Restart to update.** Kalem saves every open scene and closes the project. The NSIS installer then runs passively, per user, and relaunches Kalem, which reopens the project.
- **Labelling.** A quiet Alpha pill sits by the wordmark and in About, and a one-time note appears on Welcome (English and Indonesian).
- **Release tooling.** `scripts/release.ts` builds, signs and writes the manifests, `SHA256SUMS` and the notes. `scripts/release-upload.ts` does nothing without `--go` and the version typed at a prompt.

## Sizes (DoD #4)

**The plugin's own cost.** This was measured at build step 2, with the plugin and its config registered and no Kalem update code yet: two builds each, the larger kept, approved by the user.

| File | M9b | + plugin (step 2) | Shift |
|---|---|---|---|
| plain `kalem.exe` | 51,152,384 B | 51,487,744 B (both builds) | `UPDATER_EXE_SHIFT` = 335,360 B (~327 KiB) |
| plain setup | 16,757,181 B | 16,855,716 / 16,853,640 B | `UPDATER_SETUP_SHIFT` = 98,535 B |
| AI `kalem.exe` | 52,713,984 B | 53,048,832 B | +334,848 B |

**The limits during the build.** `PLAIN_EXE_LIMIT` = 51,152,384 + 335,360 + 32,768 B, and `PLAIN_SETUP_LIMIT` = 16,757,181 + 98,535 + 32,768 B. That was the usual slack for M10's own code, and the plugin shift is well under the 600 KiB stop rule. At M10's close the user replaced these limits with ceilings (§14 #26; see Gates).

**The finished build's sizes** are in the Gates section, from the full gate's `build-win` and `no-AI gate` steps.

**What pulled the size:**
- `tauri-plugin-updater 2.13.3` is built with `default-features = false, features = ["rustls-tls"]`, so OpenSSL stays out. The `no openssl` and `updater deps` steps guard that.
- `minisign-verify 0.3.0`, `semver` and `url` are pinned exactly.

## Gates

Written after the full gate on the finished tree (run `20261026T224156Z-224759`, 2026-10-27). **RESULT: FAIL**, on three items: one fixed test, one load flake and one size decision for the user.

**What passed.** Every step but two:
- cargo test: 762 passed (AI flavour 939), plus the adapter tests (16, and 3 timing tests in the timing step);
- vitest: 3,382 passed; timing tests: 8 passed;
- playwright e2e: 1,941 passed, 2 failed (below);
- playwright perf, build-win, bundle;
- `update config`, `updater deps`, `no openssl`.

**e2e: 2 failed.**
- **`plan-walk.spec.ts` › Snowflake from nothing.** This is a test bug that M10 caused. Opening a project now marks the alpha note seen (`update_settings_set {note_seen: true}`, M10 #20), and the test's list of expected calls doesn't include it. That list holds the Plan's project changes, so the test now leaves out the updater's app settings (`update_*`). Checked alone: 2/2 pass.
- **`visual.spec.ts` › clip-sheet.png strip.** A flake under load: its wait for every animation to settle timed out at 5 s while the machine's load average was about 7. Nothing was edited. The same sheet's strip passed in the review project in the same run, and the test passed 5/5 alone (`--repeat-each=5`).

**no-AI gate: 2 failed, both sizes.** M10's own code grew the plain build past the 32,768 B slack:

| File | Plugin only (step 2) | Finished M10 | M10's own code | Limit | Over by |
|---|---|---|---|---|---|
| plain `kalem.exe` | 51,487,744 B | 51,723,264 B | +235,520 B | 51,520,512 B | 202,752 B |
| plain setup | 16,855,716 B | 16,926,323 B | +70,607 B | 16,888,484 B | 37,839 B |
| AI `kalem.exe` | 53,048,832 B | 53,283,840 B | +235,008 B | (no limit) | n/a |

The AI setup is 18,760,164 B, and `kalem-mcp.exe` is 5,027,840 B.

- **Likely cause** (not measured further): the step-2 shift only registered the plugin. The finished app calls its check, download, verify and install, so the linker now keeps that code; Kalem's own update engine is the smaller part. The plugin already has the fewest features (no `zip`, no `system-proxy`), so there's nothing left to switch off.
- **Decided (user, 2026-10-27): ceilings instead of a re-base** (`docs/ARCHITECTURE.md` §14 #26). The 32 KiB slack would have needed the user at every milestone that adds code. The gate now checks:
  - the plain setup ≤ 25 MB and the plain exe ≤ 75 MB;
  - the plain exe grows at most 1 MiB past the last milestone (`LAST_MILESTONE` = M10's sizes above);
  - the AI exe stays at least 1,000,000 B larger than the plain one (an AI leak closes that gap; M10: 1,560,576 B).
  
  The self-test runs each rule at 1/1000 scale on sparse files, and removing any one rule fails it. On these builds all three pass: +0 B since M10, and a gap of 1,560,576 B.
- **Everything else in the no-AI gate passed:**
  - no AI marker in the plain exe or dist;
  - the payloads (the plain setup installs no `kalem-mcp.exe`; the AI setup installs it);
  - each flavour's own update endpoint.

**The confirming full gate: RESULT: PASS** (run `20261027T000955Z-387360`, 2026-10-27, on the tree with the plan-walk fix, the smoke fix and the size rules; this report's last lines were written after it). Every step is green:
- playwright e2e 1,943 passed (clip-sheet included, no flake);
- cargo test 762 (AI flavour 939); vitest 3,382; perf; build-win;
- no-AI gate, sizes:
  - plain exe 51,723,264 B (+0 since M10);
  - plain setup 16,923,012 B (−3,311 B; LZMA varies by a few KB between builds);
  - AI − plain 1,560,576 B.

## Real update smoke (DoD #27, #28)

**`e2e/real/update-smoke.sh --flavour both` on the finished code: `RESULT: PASS`.** Plain passed 8/8 and AI 9/9, on Windows 11 against `e2e/real/update-server.mjs` on 127.0.0.1:47613. The test builds were `0.0.1-updatetest.1` → `.2`, the test key, and Kalem Update Test (`ink.kalem.updatetest`).

| Step | Plain | AI |
|---|---|---|
| install `.1` silently (per user) | PASS | PASS |
| launch over CDP (the overlay's port) | PASS: `0.0.1-updatetest.1, alpha, plain` | PASS: `…, ai` |
| the alpha note: untick, Got it | PASS | PASS |
| off sends nothing: 90 s, a restart, 90 s more | PASS: 0 requests in 180 s | PASS: 0 |
| positive control: auto on, restart: nothing at 55 s, exactly one GET by 70 s | PASS: `GET /alpha.json`, User-Agent `kalem-update`, no query, no other headers | PASS: `GET /alpha-ai.json` |
| tampered setup → `bad_signature`; the install and %TEMP% unchanged | PASS | PASS |
| cross (the other edition's setup) → `wrong_flavour` with no setup GET | PASS | PASS |
| the good update: type, Check now, Restart to update → `.2` | PASS: **the installer relaunched Kalem**; Restart flushed the last line (typed inside autosave's delay, absent from disk at the click, on disk after); project reopened | PASS: the same; `kalem-mcp.exe`, kept running through the install, was replaced and the new one answers `initialize`; About: "Alpha channel · With AI" |
| the user's `kalem-ai` keychain entries unchanged | — | PASS (0 before, 0 after; no test entries) |

The test app was uninstalled afterwards, with its data and temp folders. The user's own Kalem (`ink.kalem`) wasn't touched; the smoke compares its exe before and after.

**Earlier runs (before the review fixes):**
- Plain passed 8/8.
- AI hit two smoke bugs:
  - **The runner died during the install.** The `kalem-mcp` it started shared its console, so Restart Manager closed both. The smoke now spawns it detached.
  - **"With AI" was read before it loaded.** The AI chunk's strings arrive asynchronously, so the check now waits for them.
- Neither was an app bug.

## Real smokes (DoD #29)

Run on the full gate's Windows builds (2026-10-27): `e2e/real/run-smoke.sh --launch --flavour plain`, then `--flavour ai`.

| Flavour | Result | M10 #29 step |
|---|---|---|
| plain | **PASS** 73/74, 1 MANUAL | 0.1.0-alpha.1 (alpha); updates disabled (profile); `plugin:updater\|check` refused by the ACL |
| AI | **PASS** 14/14 | 0.1.0-alpha.1, ai; updates disabled (profile) |

- **The one MANUAL is P2's, not M10's.** It is the Glass → Utsuwa Dark check from `M9b-report.md` ("P2 Glass, found by the smoke"): this run found 81/81 samples off the opaque ground. As in M9b, that check reported MANUAL for this one local run only, and the committed check is unchanged.
- **The first plain run failed 69/71 on a smoke bug, now fixed.** The new M10 step calls `plugin:updater|check` from the page to prove the ACL refuses it. The refusal came as intended, but the step didn't register it as expected, so the final "no rejected commands" step counted it. The step now registers it in `expectedIpcErrors`, as the `ai_overview` probe does. It also fails if the call is refused for any reason other than the ACL.

## The adversarial review and its fixes

Three lenses (security, data, tests) found 27 candidates. A skeptic was told to refute each one: 10 were refuted and 17 confirmed. All 17 are fixed:

| # | Finding (severity) | Fix | Test (mutation-checked) |
|---|---|---|---|
| 1 | Unticking "automatically" during the manifest step still let the automatic download run (medium) | `check()` re-checks `manual \|\| (auto && note_seen)` before downloading; otherwise idle | `auto_turned_off_during_the_manifest_step_downloads_nothing_but_check_now_does` |
| 2 | A release that kept failing after download was re-downloaded every hour, silently (medium) | a failed download, and a post-download `wrong_flavour`, forget `last_found`, so the daily gate applies | `a_failed_download_waits_for_the_daily_check_not_every_hour` |
| 3, 4 | `install_failed` left `failed`, so Restart could never be retried, despite its doc (low) | it now stays `ready` with `failure: install`, and the bytes are kept; the page, mock and contract follow | the engine's install test; `mock-update.test.ts`; e2e #18 |
| 5 | Kalem's `on_before_exit` replaced the plugin's own hook, so `cleanup_before_exit()` no longer ran before the installer (low) | the hook now calls it | the real update smoke |
| 6 | `update_install` (#12) had no test: there were no runner or restart seams | `core::update::install_sequence(engine, reopen, busy, steps)`, with the command as a thin adapter | four tests: refusals (not ready, busy); the order one-shot → close → save → run; failure before / after the hook |
| 7 | `update_plugin.rs` tested its own re-implementation, not `PluginSource`; the #9 rows were missing | the adapter moved to `src/update_source.rs`, generic over the runtime; the tests drive it through the engine | valid, tampered, short body; timing rows: over 64 MiB announced (stops at the first chunk), an endless body (aborted under 100 MiB), a stall (`offline` with a 2 s read timeout); the `v0.1.0-alpha.2` row pinned (accepted) |
| 8 | #17 "auto off" / "note not seen" asserted nothing (`>= 0`) | asserts ≥ 25 automatic asks in 25 h, and zero requests | a gate ignoring `note_seen` fails it |
| 9 | `settings-updates-light.png` was missing | generated, viewed, and passing | — |
| 10 | #18 "installer fails" checked a tree that never went away | asserts one more `project_open`, the state still `ready` and Restart shown | — |
| 11 | The release canary couldn't catch the key file being echoed | a real CLI run with a canary key file and a canary password; checks stdout and stderr; the key format is checked before the dirty-tree check | an error that echoes the file fails it |
| 12 | Real smoke: the typed line was proved by autosave, not by Restart's flush; the new kalem-mcp was never started | a second line typed and Restart clicked inside autosave's delay, checked absent from disk at the click; the new `kalem-mcp.exe` must answer `initialize`; the keychain names are compared before and after | the real update smoke |
| 13 | `check-update-config` passed an overlay with no identifier; there were no window or CSP checks | the base overlay must have its own identifier and the shipped `main` window (apart from the CDP args); the CSP is pinned by sha256; the update commands must be in `COMMANDS`, never `AI_COMMANDS` | four new self-test cases |
| 14 | The mock's "busy" assertion was vacuous | asserts `kind: 'busy'` | — |
| 15 | Many DoD UI items had no test | added: the pill at 900 px and its focus-mode fade; Settings makes no update call on open; progress stepping; tab order; the toast waiting for focus mode; Settings scrolling to Updates; the `bad_signature` warn toast, once per version; the note without its checkbox while disabled; creating a project marks the note seen; axe in both themes; "With AI" in the AI mock; `src/lib/update/failures.ts` (exhaustive by type) with `i18n.test.ts`; `m10-*` design-review shots | the focus-mode wait (removing `ui.focus` fails it) |
| 16 | `run-win.sh` / `run-smoke.sh` didn't refuse update-test builds | both refuse an exe holding `ink.kalem.updatetest` | — |
| 17 | `check-noai` dropped AI strings equal to app strings silently | it prints them (4, all from M9a/M9b); the DoD wording says what is checked | — |

**Two more, found by the new tests:**
- A log line printed a window-state error. That error can name the state file's path, so the line no longer prints it.
- A log line printed an emit error. A source scan (`no_update_log_line_formats_a_url_a_signature_or_a_path`) now keeps every updater log line free of URLs, signatures, paths and raw errors.

**Refuted (not changed):**
- busy check-then-act races (the window is milliseconds, and the page holds the editor);
- a manual download with no total timeout (the read timeout covers a stall);
- manifest body errors read as `download`;
- recovery-only buffers;
- a doc opened during `secure()`;
- an error after `close_project` (the page's catch reopens);
- a panic in the check;
- History's `Shared` handles;
- `update_install` answering `invalid` while disabled;
- the M4 #20 macron retry.

## Found in the build

These are recorded in ARCHITECTURE's "Found in the build":
- **The plain About line** shows only the channel. "Without AI" would put an AI word into the app-wide strings, which M9b #31 forbids.
- **`requireSignedVersion`** guards only signatures that carry no version. A replay is refused either way.
- **Errors by phase** are told apart in `failure_of` and `download_failure_of`.
- **`core::busy`** is the long-job counter.
- **The History fix** is an `alive` re-check under the store lock.
- **A successful install never answers**, because the process exits.
- **The relaunch:** the installer relaunches Kalem itself (the NSIS `/R` path). This was seen in the real smoke.
- **The NSIS hook:** the AI setup closes a running `kalem-mcp.exe` through the bundler's own `CheckIfAppIsRunning`, matched by path. This was seen in the real AI smoke.
- **The bundler patch:** the bundler patches the bundle type into the exe it packs, so the installed `kalem.exe` differs from the raw build by 3 bytes. The smoke compares it with the exe extracted from the setup (Windows 7-Zip).

## Deviations from the plan

- **#4:** the "update commands in `COMMANDS` only" check lives in `check-update-config.ts`, so it runs in `--fast` too. The "no shared strings" rule is now "printed, not markers": four pre-M10 collisions exist.
- **#9:** the plugin accepts a `v`-prefixed manifest version (pinned). The four transfer rows run on Kalem's adapter, not on a bare plugin.
- **#16:** opening Settings makes no update call at all; the section reads the store, which events keep current.
- **#22:** the axe checks live in `updates.spec.ts`, not in a new `a11y.spec.ts`.

## DoD status

| # | Item | Status |
|---|---|---|
| 1–3 | config, one version, dependencies | PASS (`update config`, `updater deps`, `no openssl`) |
| 4–6 | the no-AI gate and sizes, bundles, prerelease builds | PASS on these builds under the §14 #26 size rules (Gates) |
| 7–14 | Rust and mock | PASS (`cargo test` both flavours, vitest, timing tests) |
| 15–23 | UI, strings, axe, baselines | PASS (`updates.spec.ts` 25 tests, `visual.spec.ts` M10 9, the AI flavour spec, the baseline guard); in the gate's e2e step too |
| 24, 25 | release tooling | PASS (vitest, self-tests) |
| 26 | gates | PASS: the confirming full gate (the first run's two test bugs fixed, its size limit replaced by §14 #26) (Gates) |
| 27, 28 | the real update smoke | see Real update smoke |
| 29 | the existing smokes | PASS: plain 73/74 + 1 MANUAL (P2 Glass), AI 14/14 (Real smokes) |
| 30 | docs | done (ARCHITECTURE, contract, SPEC, FEATURES, the verify skill, e2e README, the release notes template) |
| 31 | design review | done, 8.0/10 |
| 32 | report | this file |
| 33 | the user, on Windows | **open**: needs the user (below) |

## Open: for the user (DoD #33)

1. **The real-key smoke** (`e2e/real/update-smoke.sh --real-key`). It signs the test builds with `~/.config/kalem/updater.key`, and you type the password at the prompt. It proves that the shipped public key matches your private key. The signed test files are shredded afterwards.
2. **SmartScreen.** Download a setup in a browser from your own `dl.kalem.ink` link (after the first upload), and check the "unrecognised app" steps that the notes template describes.
3. **The first upload, only when you say so:** `bun scripts/release.ts --version 0.1.0-alpha.1 --key ~/.config/kalem/updater.key`, then `bun scripts/release-upload.ts --version 0.1.0-alpha.1` (a dry run), then the same with `--go` and the typed version.
4. **Back up `updater.key` and its password.** If the key is lost, installed copies can never be updated again.
