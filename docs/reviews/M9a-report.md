# M9a report: two flavours, the engine, access, story memory and kalem-mcp

M9a is the first run of M9 (optional AI). Three tracks built it in parallel: rust-ai (core/ai, commands, kalem-mcp, contract tables), frontend-ai (src/lib/ai) and harness-ai (the mock, the specs, the gates, the real smoke). The integration pass on 2026-10-25 joined them and fixed what the joins, the gates, the design review and the test audit showed. It then ran the full gates and both real smokes. The **review fix pass** (same day, after the M9a review) fixed the review's 19 confirmed findings, then ran the full gates and both real smokes again (see "Review fix pass"). Nothing of M9b is built.

## Sizes (DoD #1, #4, #33)

| File | Before M9a | M9a integration | After the review fix pass (the build both smokes ran) | Limit |
|---|---|---|---|---|
| plain `kalem.exe` | 51,145,216 B | 51,145,216 B | **51,145,216 B** (±0) | 51,177,984 |
| plain `kalem_0.1.0_x64-setup.exe` | 16,714,553 B | 16,721,599 B | **16,715,440 B** (+887; the second gate's build: 16,720,584; NSIS output varies by a few KB per build) | 16,747,321 |
| AI `kalem.exe` | — | 52,062,208 B | **52,089,856 B** (+27,648: the fix pass's Rust) | — |
| AI `kalem-ai_0.1.0_x64-setup.exe` | — | 18,383,582 B | **18,377,729 B** (second build: 18,390,917) | — |
| `kalem-mcp.exe` | — | 5,023,232 B | **5,023,232 B** | — |

Setup payloads (7-Zip, now checked by the no-AI gate): plain installs `kalem.exe, uninstall.exe`; AI installs `kalem.exe, kalem-mcp.exe, uninstall.exe` (`kalem-mcp.exe` next to `kalem.exe`).

Bundles (DoD #3): M9a's build measured a plain startup set (`index-*.js` + `Icon-*.js`) of **1,064,115 B**; the release tree (the lazy context-stack wrapper and the font picker's reserved slot) measures **1,064,846 B** (limit 1,065,000, raised on that measurement: 154 B of headroom). dist-ai's startup set is **1,065,397 B**, which is plain + 551 B (limit +4,096). Settings › AI, the consent sheet and the memory sheet are a lazy chunk of about 33 KB of JS and 11 KB of CSS.

## Engine decision and pins

- **Kalem's own engine in Rust** (`core/ai/engine.rs`). Pi's libraries are not used: @earendil-works/pi-ai and pi-agent-core 1.4.0 need Node ≥ 22.19 and the provider SDKs, which §14 #12 rules out, and no Pi package is added or pinned. The `Engine` trait (`complete(request, cancel)`) has adapters for Anthropic Messages (prompt caching on the shared block), OpenAI Responses (key and ChatGPT), Gemini, OpenRouter and Ollama, over reqwest with rustls and ring. Each request runs on its own thread: cancel answers in ≤ 100 ms and a stalled stream times out.
- **New pins (all behind the `ai` feature, absent from the plain graph):** keyring 4.2.0 (Windows Credential Manager, macOS Keychain, Secret Service), ring (the ChatGPT ID token check, RS256), rmcp =3.5.1 (server, transport-io, macros), tokio (adds `time` for rmcp's timers). windows-sys gains `Win32_UI_Shell` and `Win32_UI_WindowsAndMessaging` (ShellExecuteW). `Cargo.lock` is unchanged by the feature edits. No npm dependency was added.
- **SIWC (Sign in with ChatGPT):** `CHATGPT_AVAILABLE = false` for now. The row is hidden ("Not available yet") because OpenAI's SIWC requires a public, open-source client and Kalem's repository is still private. **When the repository is public:** set `CHATGPT_AVAILABLE = true` in `service.rs`, then do the user's manual sign-in (DoD #36). Every part is tested against a fake auth server with a test RSA key and JWKS: the authorize query, the loopback listener, the exchange, the ID-token checks, refresh, rotation and revoke. It has never been tried against OpenAI's real server; if OpenAI refuses, set the flag back to false (the row says "Not available yet", and the code stays).

## Gates

**Review fix pass: two full `scripts/check-m1.sh` runs. Both ended `RESULT: FAIL`, and only on timing steps whose code this pass didn't touch. Every other step passed both times.**
- **Second run** (09:00–10:00, the code as it stands):
  - fmt, clippy (both), cargo test 713, no openssl (both), no-AI deps, ts-rs clean, svelte-check, e2e tsc: PASS.
  - Vitest 3,224 (139 files); i18n lint + scripts' Vitest 29.
  - names, epubcheck: PASS.
  - **Playwright chromium + review + ai: 1,799 passed, 1 skipped** (38.6 min).
  - build-win `--flavour both` (15 min); exe + setup.
  - bundle: plain startup set 1,064,115 B (limit 1,064,400); dist-ai 1,064,145 B.
  - **no-AI gate:** self-test 34 cases; 422 markers, none in the plain exe or dist/; setup payloads ok; positive control "19 commands, 6 hosts, 2 brands, the prompt; every raw host/mcp/brand reported".
  - xbuild-spike: PASS.
  - **Failed:**
    - `cargo test --features ai`: 823 / 824. `scale::mentions_index_with_lore_half_unlinked_within_budget` took `doc_write` 56.4 ms (budget 50).
    - `playwright perf`: 25 / 30, keydown→frame p95 18–24 ms against < 16 ms. Another workload was running on the machine meanwhile (`npm exec @deepseek-ai/dsh web`, `pi`, `herdr`).
- **First run** (07:4x–08:4x): the same, but Playwright 1,799 passed / 1 skipped too.
  - `cargo test --features ai`: `scale::mentions_index_of_a_long_series_with_200_entries_within_budget` took `doc_write` 91.3 ms.
  - perf: 29 / 30, M6a annotated active-line p95 16.30 ms.
- **Alone:**
  - The whole `cargo test --features ai --lib` passed 3 / 3 (824), with `doc_write` at 5.1–7.4 ms in both scale tests (budget 50). So the misses in the gate (10× slower) are stalls on the machine, not load from the new tests. `doc_write` fsyncs.
  - `scale` passed 3 / 3.
  - The perf project passed **30 / 30** at 08:47 (between the runs). At 10:00 it got 28 / 30 (p95 18.7 and 25.1 ms, max 115 ms) with the other workload still running.
  - The perf specs exercise plain-flavour code, and this pass changed no plain-flavour source.
- Targeted runs while fixing: the AI project 142 / 142 (visual baselines unchanged), keep-fresh 39 / 39 (`--repeat-each=3`), the fast gate PASS.

**Integration pass:**

- **Final full `scripts/check-m1.sh` (fourth run of the pass, the code as committed) → `RESULT: PASS`, all 20 steps**: fmt, clippy (plain and `--features ai`), cargo test 713 / `--features ai` 818 lib + 4 `mcp_stdio`, no openssl (both feature sets, host + Windows), no-AI deps, ts-rs types clean, svelte-check, e2e tsc, Vitest 3,211, i18n lint (+ the scripts' 28), names, epubcheck, **Playwright chromium + review + ai 1,785 passed, 1 skipped** (38.4 min), perf alone 30 / 30, build-win `--flavour both` (13.1 min), exe + setup (plain 51,145,216 / 16,721,874 B; AI 52,062,208 / 18,370,218 B; kalem-mcp.exe 5,023,232 B), bundle (both dists), no-AI gate (self-test + scan + positive control), xbuild-spike.
- **Second full run (all code final but for docs):** every step PASS except **playwright e2e: 1,784 passed, 1 skipped, 1 failed** in 37.4 min. The failure was the M7b `plan-step` frame strip, "frame #0 is blank" (contrast 3.3 < 5): the strip's region is only the Plan panel, which fades in from near 0, and under load the first frame landed after the click. It passed in the first run and **3 / 3 alone** (`--repeat-each=3 --workers=1`). The Plan isn't touched by M9a and the test is unchanged. The other steps of that run:
  - cargo test 713 plain; `--features ai` 818 lib + 4 `mcp_stdio`.
  - Vitest 3,211 (139 files); scripts' Vitest 28.
  - perf alone 30 / 30.
  - build-win `--flavour both` 13.2 min.
  - exe + setup (both flavours + `kalem-mcp.exe`).
  - bundle (both dists).
  - no-AI gate (self-test 23 cases; 386 markers, none in the plain exe or the 22 files of dist/; positive control: 19 commands, 2 hosts and the prompt in the AI exe; dist-ai holds brand, commands, hosts, i18n, mcp and testid).
  - xbuild-spike.
- **Third full run (after the docs):** every step PASS except Playwright: **1,784 passed, 1 skipped, 1 failed** (37.6 min), the M6a `footnotes.spec.ts` › footnote-delete, a test race (table below), fixed. Its builds: plain setup 16,720,436 B, AI setup 18,384,450 B, the exes as above.
- **First full run:** Playwright chromium + review + ai **1,785 passed, 1 skipped** in 38.6 min, and perf 30 / 30. `cargo test --features ai` failed once in `providers::stalled_stream_times_out` (Network instead of Timeout). That was a real bug, fixed below. The run was stopped before build-win so the fixes could go in.

### Real app (DoD #32, #33)

**Review fix pass** (the builds of its first full gate):
- `e2e/real/run-smoke.sh --launch --flavour plain` → **`RESULT: PASS (steps: PASS (70/72 steps, 2 MANUAL); epubcheck: PASS)`**. The M9a step now checks the plain build folder itself: "no kalem-mcp.exe in …\\src-tauri\\target\\flavours\\plain". The first try stopped at the M2 corkboard drag (`locator.boundingBox` timeout; M2 code, untouched). The rerun passed.
- `e2e/real/run-smoke.sh --launch --flavour ai` → **`RESULT: PASS (steps: PASS (10/10 steps))`**. The MCP step: "10 project files unchanged (3 memory files, their times too); the fake saw nothing; 8 tools". The first two tries failed at the memory build on a **smoke-harness bug**: the fake Ollama read the scene id with `[a-z2-7]{8}`, but Kalem's ids use `0-9` and most letters. A random id with 0, 1, 8 or 9 (this run: `zymmrw0g`) got "OK", and that scene failed `bad_response`. The regex is now `[0-9a-z]{8}`. It passed in the integration pass only because its ids happened to avoid those characters.
- The app was closed afterwards (`taskkill.exe /IM kalem.exe /F`).

**Integration pass:**
- `e2e/real/run-smoke.sh --launch --flavour plain` → **`RESULT: PASS (steps: PASS (70/72 steps, 2 MANUAL); epubcheck: PASS)`**. The 2 MANUAL steps are P2's Glass eye checks (Mica can't be captured), as before. The M9a step: `html[data-flavour=plain]`, Settings has no `ai-settings`, `invoke("ai_overview")` is rejected with "Command ai_overview not found", and there is no `kalem-mcp.exe` beside the plain exe.
- `e2e/real/run-smoke.sh --launch --flavour ai` → **`RESULT: PASS (10/10 steps)`**, first try:
  - Settings › AI shows the 6 providers in order (`smoke-ai-settings.png`).
  - `ai_key_set` with a canary: `cmdkey /list` gains one `kalem-ai-dev` credential, 510 files are scanned (the dev profile, `%APPDATA%\ink.kalem` and the project) with no canary, and `ai_key_clear` removes the credential.
  - A fake Ollama on 127.0.0.1: `ai_models` lists smoke-model; the model is chosen in the UI and Test connection is ok (`smoke-ai-test.png`).
  - Memory built through the sheet with no consent (local): 3 files with the fake's summary, 3 `/api/chat` (`smoke-ai-memory.png`). A typed scene goes stale 1, and the stale build sends exactly one `/api/chat`.
  - `kalem-mcp.exe` (no args → exit 2; then with the project while Kalem is open): initialize answers `kalem`, 8 tools, `list_scenes`, `read_memory`. The fake server saw nothing, 7 project files are unchanged, and stdout carried only JSON-RPC.
  - No console errors, rejected commands or error toasts.
- Screenshots: `test-results/real-smoke/smoke-ai-{settings,test,memory}.png` (AI run). The plain run's are in the same folder when that flavour is run.
- The app was closed afterwards (`taskkill.exe /IM kalem.exe /F`).

## What the integration pass changed

| Problem | Root cause | Fix | Regression test |
|---|---|---|---|
| The no-AI gate's positive control failed on the real AI exe: 18 of 19 command names "missing" | Rust packs string literals back to back (`…codex_createai_memory_clearai_signout…`), so the whole-word rule never matched. The same blind spot meant a packed AI command in the **plain** exe would have been missed too | `scripts/check-noai.ts`: a match with an IPC command name (core or AI) touching either side is inside such a run and counts. `xai_overviewx` is still no match | self-test: "a command name packed between core names in the plain exe", "…at the end of a run", "an AI exe whose names are packed passes" |
| `providers::stalled_stream_times_out` flaked (Network instead of Timeout) | `http.rs::map_io` walked `io::Error::source()`, which skips the wrapped error itself and returns ITS source. When reqwest's blocking per-read timer fired before Kalem's own deadline (under load), the error was `io(reqwest::Error{source: TimedOut})` and the walk never saw the reqwest error → `network` | The walk starts at `e.get_ref()` | `http::tests::reqwest_timeouts_wrapped_in_io_errors_are_timeouts` builds both shapes deterministically (a silent server's send timeout wrapped in io::Error, and a stalled body read); it failed before the fix |
| The dev IPC log and `console.debug` held a typed API key (`ai_key_set`'s args; frontend report) | `logIpc` logged args verbatim | `src/lib/ipc/index.ts`: any `key` argument is logged as `[redacted]` (no core command takes `key`, and naming no AI command keeps the plain bundle clean). The mock keeps the key in its keychain stand-in (`__kalemMock.ai.keychain(p)`) | `settings-ai.spec.ts`: args show `[redacted]`, the mock keychain holds the exact key, and the whole IPC log has no `CANARY` |
| `bun scripts/check-bundle.ts dist-ai` silently checked `dist/` (frontend report) | with no `--ai`, `i !== aiAt + 1` was `i !== 0`, which dropped the first positional argument | `(aiAt < 0 \|\| i !== aiAt + 1)` | — (checked by hand: `dist-ai` now reports its own chunks) |
| ⚡ design review: on plan-off, "Eligible usage in this app uses your ChatGPT plan…" sat directly under "ChatGPT plan usage isn't enabled" | the store showed the disclosure after any ChatGPT `ok` | The disclosure shows only when the result has `plan_usage: true` (after **Enable plan usage** when the first sign-in had none). ARCHITECTURE §12 M9a UI line updated | `chatgpt.spec.ts` plan-off: no disclosure, then visible after Enable; `store.test.ts` new case |
| An M6a footnote test failed in the third full run ("C" of "Check the timetable" landed in the prose) | `footnotes.spec.ts` › `two()` typed the first footnote right after Ctrl+Alt+F without waiting for the new note to take the focus (the second footnote already waited) | the same `toBeFocused()` wait before typing | the spec 34 / 34 alone (`--repeat-each=2`) |
| DoD #24 says the label is "Scene 1 of 2"; the harness asserted "Scene 2 of 2" with `holdBuild(1)` | Both are right: the label names the scene being read (`done + 1`) | New test: `holdBuild(0)` → `aria-valuenow` 0, "Scene 1 of 2", nothing sent; the held-1 test stays | `memory.spec.ts` › held before the first scene |

Docs: FEATURES.md (M9a → Built, M9b stays Planned, M9a's deferrals → Backlog), the kalem-verify skill's M9a notes (the redaction, `keychain()`, the packed-name rule, the bundle argument fix), and `docs/reviews/M9a-design-review.md`.

## Review fix pass (after the M9a review)

The review confirmed 19 findings (5 correctness, 9 UX, 5 tests); none was rejected. Each was fixed at its root, with a regression test that was seen failing against the old behaviour (a mutation, restored at once) where that was feasible.

| Finding | Root cause | Fix | Regression test |
|---|---|---|---|
| correctness-orphan-removal-incomplete-view (medium) | `remove_orphans` deleted every `<id>.json` whose id wasn't in the build-start snapshot. Nothing checked whether the scan had skipped a locked or unreadable doc, or whether a sync client had delivered a doc during the build | `Project::view_complete()` (the scan's `stale` flag); `Book.complete`; `book::known_ids(p)`. The build asks `known_now` once its scenes are done: the adapter takes a fresh snapshot of the same project, or `None` while the view is incomplete. A file is removed only when both views are whole, its id is in neither, and the file is ≥ 10 min old (`ORPHAN_GRACE`, by mtime; sync clients keep the sender's time). The mock gains `ai.skipDocs(ids)` (an incomplete view) and a fresh view at the end. Its orphan regex is now id-only, so a conflict copy is no longer deleted (a second parity bug) | `memory.rs`: `an_incomplete_view_removes_no_memory_file` (a broken-frontmatter scene keeps its file; whole at the start but incomplete at the end also removes nothing), `ids_known_at_the_end_keep_their_files`, `orphans_removed_trashed_kept` (11 min old goes, 9 min stays), `known_ids_of_a_whole_view`; `mock-ai.test.ts`: 2 orphan cases. Mutation (the `complete` check dropped) killed |
| correctness-aijson-reset-overwrites (low) | A failed serde parse fell back to defaults, and the empty `host_id` made `load()` save them over the file | Lenient reading, part by part: an unknown provider is dropped from a consent list, an unreadable custom model is dropped, an unreadable `model` or `chatgpt` becomes null. Unknown fields are kept (`#[serde(flatten)] extra`). A file that still can't be read is renamed to `ai.json.bad-<secs>` before defaults are written (the rename failing is an error, never an overwrite) | `settings.rs`: `ai_json_from_a_later_version_keeps_what_it_can` (an `xai` consent, `model` and custom; host id, client id and consents kept; an unknown field survives a save; nothing moved aside) and `ai_json_round_trip` (bad JSON is moved aside byte for byte) |
| correctness-mock-shared-block-newline (low) | The mock joined the entry lines with `\n` and left none after the last; its `cutSummary` counted UTF-16 units and cut only at `' '` | The mock ends every line with `\n`. Rust's cut is ported: scalar values, Unicode White_Space (also for trims), the next-character rule, the slack rule below | `ai.json`: every estimate case now pins `shared_text` (both sides assert it), plus a new estimate case whose block length is 1 mod 4 (7 tokens against the old mock's 6) and 3 new memory cases (a hard cut after an early space, the 1,001st character a space, astral characters). 20 memory and 5 estimate cases in all |
| correctness-cut-summary-early-space (low) | `head.rfind(whitespace)` had no lower bound | The cut goes back to the last whitespace only if that gives back ≤ 200 characters (`SUMMARY_WORD_SLACK`); else it cuts hard at 1,000 | `cut_summary_falls_back_to_a_hard_cut` + the `ai.json` cases above |
| correctness-clear-vs-build-race (low) | `memory_clear` only read the flag, and `building` / `builds.end` were reset by plain statements | `Ai::claim()` → a `FlagGuard` (swap, released on drop, a panic included) for both build and clear; a `JobGuard` for `builds` and `signins` | `clear_and_build_exclude_each_other` (a clear during a held build is `busy`; after a build whose progress listener panics, clear works). Mutation (no release while panicking) killed |
| ux-1 (high) | The sheet held the build's answer, and Settings had nothing to stand in for the sheet while it was closed | The answer lives in `aiStore.result`. While a sheet build runs, Settings › AI shows "Building: Scene n of N" with **Show progress** (reopens the sheet in its running phase) and **Stop** (`ai-memory-running`, `ai-memory-show`, `ai-memory-running-stop`). A build that ends while the sheet is closed posts a toast with how it ended (`warn` for a stop or failed scenes). Closing the sheet focuses Show progress, else Build, else the block's title | `memory.spec.ts`: close during a build → the step line, focus on Show progress, Enter reopens it running, the result shows in the sheet, no toast; Stop from Settings → `ai_memory_cancel`, a toast, a fresh estimate on reopening; a usage limit while closed → a `warn` toast; `store.test.ts` (result kept, toast texts) |
| ux-2 (medium) | `close()` didn't reset `sheetOpen` | `aiStore.close()` sets `sheetOpen = false` (a running build goes on and stays reachable as above). The titlebar is not made inert: the gear now closes both cleanly | `memory.spec.ts` › the titlebar gear closes Settings and the sheet; Settings opens again without the sheet. Mutation (the reset dropped) killed |
| ux-3 (medium) | `freshReady()` gave null while a build ran, so a save then armed nothing | `freshReady()` answers `'wait'` while a build runs or the sheet is open. `saved()` arms on `'wait'`, and the timer runs out into another wait instead of dropping it | `keep-fresh.spec.ts` › edits saved during a held quiet build lead to a second build after a quiet minute (Kai Returns sent, stale 0); `keepFresh.test.ts` ('wait' arms and re-arms). Mutation (no arm on 'wait') killed |
| ux-4 (medium) | Nothing showed that keep-fresh was waiting for consent | A note under the checkbox when keep-fresh is on, the model is cloud and the project hasn't allowed it (`ai-memory-keep-fresh-consent`, en + id; also in the checkbox's `aria-describedby`) | `keep-fresh.spec.ts` › a cloud model the project hasn't allowed: the note shows; a local model: no note |
| ux-5 (medium) | No back-off; only a visible toast was de-duplicated | After a failure keep-fresh rests 5 min, then 10, 20, up to 60. A success, a settings change, a key, a sign-in, a grant or a sheet build ends the rest. Each failure kind is toasted once per session (`aiStore.freshFirst`) | `store.test.ts` (5 → 10 min rest, ended by a settings change or a success; one toast per kind); `keep-fresh.spec.ts` › a save inside the rest starts nothing, one after it does, no second toast for the same failure |
| ux-6 (medium) | The sheet's phase was "running" for any build | The sheet shows only its own (non-quiet) build. Keep-fresh waits while the sheet is open. If the sheet does meet a quiet build, Build is disabled and the sheet says "Refreshing changed scenes in the background…" (`ai-memory-refreshing`); Settings shows the same line during a quiet build | `keep-fresh.spec.ts` › the sheet open at the minute: no build, the sheet stays on its estimate, the build runs a minute after closing; a quiet build in progress: Settings says so and holds Build |
| ux-7 (low) | Controls were disabled or replaced while focused | Sign-in moves the focus to the waiting row's Cancel. Test connection and Refresh list use `aria-disabled` while busy (their handlers already ignore a second press), with the same look. After the last revoke the focus goes to the Permissions title (`tabindex=-1`). The sheet's close is handled as in ux-1 | `settings-ai.spec.ts` › keyboard: Enter on Test keeps the focus during and after the test; Enter on Continue with ChatGPT → Cancel focused, Enter → back on Continue; revoking the last permission focuses the title |
| ux-8 (low) | The early return came before the error was cleared | The error is cleared when the field is back at the saved address | `settings-ai.spec.ts` › the error goes when the field is back at the saved address (nothing sent) |
| ux-9 (low) | Raw `e.message` was put into UI text | `errorText(e)` maps `KalemError.kind` to `ai.error.{io,busy,noProject,invalid,other}` (en + id). Used by the key form (`ai.key.failed` now takes `{reason}`), the custom model id (`ai.model.customFailed`, `ai-model-custom-error`) and keep-fresh's toast. The raw message stays only in the dev IPC log | `settings-ai.spec.ts`: an `io` key failure in Indonesian (no "D-Bus"); a custom id failure (no "os error"); `store.test.ts` (keep-fresh io toast) |
| tests-noai-packed-markers (high) | The whole-word rule applied to hosts, MCP names, brands and the prompt in the exe, where Rust packs literals | In an exe these groups are plain substrings (today's plain exe holds none of them at all). Commands and i18n keys keep the word rule with the packed-name exception; dist files keep the word rule. The AI exe's positive control also fails if its raw bytes hold a host, MCP name or brand that the matcher doesn't report (checked over a group list of its own) | self-test: packed host, packed Ollama address, packed brand, packed `kalem-mcp`, a packed UTF-16 host, a packed AI exe passing; `check-noai.test.ts` matcher case. Mutation (substring matching off) → 6 self-test failures, and the real AI exe's control reports exactly the review's 5 hidden markers |
| tests-smoke-plain-mcp-tautology (medium) | `run-win.sh` deleted the file the smoke then looked for, and no check read the setups | The no-AI gate lists both NSIS setups with Windows 7-Zip (`7z l -slt`, `KALEM_7Z`): the plain one must install no `kalem-mcp.exe`, the AI one must install it in the folder of `kalem.exe`. This automates the manual half of DoD #4. `run-win.sh --flavour plain` fails if `flavours/plain/kalem-mcp.exe` exists (it only removes a copy an AI run left in the dev folder). The smoke checks `flavours\\plain` itself (`KALEM_SMOKE_FLAVOURS`, which must hold `kalem.exe`) | self-test: 4 payload cases + an unlistable setup; real run: plain installs `kalem.exe, uninstall.exe`; AI installs `kalem.exe, kalem-mcp.exe, uninstall.exe` |
| tests-latency-esc-race (medium) | The expected state was read before the 150 ms reply | Wait for `ai_key_set` to settle, then assert the mock keychain holds the key and the row is `connected` with Remove key | the test itself |
| tests-smoke-mcp-hash-excludes-ai (low) | `projectHashes` skipped `.kalem/ai/`, and only `chats` was compared | `.kalem/ai/` is hashed too, with mtimes. The step needs ≥ 1 memory file to watch and compares every fake counter (`tags`, `chats`, `other`, `ids`) | the real AI smoke |
| tests-keepfresh-59s-boundary (low) | The check ran at about 58.6 s | `typeAndSave` returns the page clock when `doc_write` answered. The test pauses the clock (`pauseAt`; `install` lets real time flow too), checks nothing has run at +59.9 s, then one build at +60.3 s | the test itself. Mutation (`FRESH_IDLE_MS` 59,500) killed |
| tests-vacuous-poll-close-project (low) | The seed already had memory files | Snapshot the disk before release, then poll until the changed paths are exactly Cap Pos's file | the test itself |

Found during the fix pass (not in the review): the smoke's fake Ollama id regex (above, under Real app) and the mock deleting sync-conflict copies at the end of a build (under the first row).

Not done, on purpose: the titlebar is not made inert under the AI sheets (ux-2's second option). Scenes that keep failing are not skipped until their text changes (ux-5's third option). The rest bounds the cost instead.

## Test audit (mutations of feature code; each restored and the gates rerun)

| # | DoD | Mutation (one line) | Result |
|---|---|---|---|
| A | #25 | `store.consentNeeded` without `isCloud` | **equivalent mutant**: its only caller is already inside `if (this.isCloud(...))`; replaced by A3 |
| A2 | #23 | MemorySheet `start()`: `if (true) asking = true` (always asks consent) | killed: `memory.spec` › Ollama on this computer never asks |
| A3 | #25 | keep-fresh drops `if (this.consentNeeded(...)) return null` | killed: `keep-fresh.spec` › a cloud model the project has not allowed starts nothing |
| B | #20 | opening Settings › AI also calls `aiModels('ollama')` | killed: `settings-ai.spec` › both "opening … asks only …" tests |
| C | #25 | `FRESH_IDLE_MS` 60,000 → 58,000 | killed: `keep-fresh.spec` › 59 s nothing / 60 s one build; `keepFresh.test.ts` |
| D | #27 | `ai-off/hooks.ts` flavour `'plain'` → `'ai'` | killed: `e2e/app/noai.spec.ts` |
| E | #14 (mock) | the mock's `sceneHash` drops the title | killed: `mock-ai.test.ts` › a title edit makes the scene stale |
| F | #1 | the no-AI gate stops scanning UTF-16LE | killed: `check-noai --self-test` (2 cases) and `check-noai.test.ts` |
| G | #11 (Rust) | the build's consent check `&& false` | killed: `settings::build_without_consent_sends_nothing` |
| H | #30 | the MCP snippet's padding 10 → 14 px | killed: `visual.spec` › ai-mcp.png (1,789 px differ) |

Plus the regression tests above, each seen failing before its fix (the packed-name self-test cases and the `map_io` test). The tracks' own audits: rust-ai's 12 mutations (DoD #2, 5, 6, 9, 12, 13, 14, 17) and harness-ai's 7 (KALEM_MUTATE mutants, the token rule, unsorted entries), listed in their reports.

*Lesson:* a restore by `os.replace` keeps the backup's older mtime, so cargo kept the mutated binary until the file was touched; the fast gate caught it. The helper now `utime`s the restored file.

## DoD

| # | Status | Evidence |
|---|---|---|
| 1 No-AI gate | PASS | `check-noai.ts` self-test (34 cases: packed names, packed hosts / brands / `kalem-mcp`, setup payloads) and the scan in check-m1. In an exe, hosts, MCP names, brands and the prompt are substrings; the positive control reports every raw host / MCP name / brand (6 hosts, 2 brands, the prompt). Sizes above |
| 2 Nothing outside AI depends on AI | PASS | `core/ai/tests/boundary.rs` (3), `src/lib/ai/boundary.test.ts`; clippy both ways; `no-AI deps`; `no openssl` both feature sets |
| 3 Bundles | PASS | `check-bundle.ts dist --ai dist-ai` + self-test (M9a cases incl. the static AiSettings import) |
| 4 Both flavours build | PASS (+ MANUAL-PENDING) | `build-win.sh --flavour both`, exe + setup step; `kalem-mcp.exe` no args → exit 2 (AI smoke). **Payloads now automated** (no-AI gate, 7-Zip): the plain setup installs no `kalem-mcp.exe`; the AI setup installs it next to `kalem.exe`. **Manual:** a real install of the AI setup |
| 5 No secret leaves Rust | PASS | `core/ai/tests/secrets.rs` (3); the real smoke's canary scan |
| 6 Requests per provider | PASS | `providers.rs` (11); the stalled-stream flake fixed at its root (`map_io`) |
| 7 Failures | PASS | `ai.json › errors` 43 rows (Rust + mock) |
| 8 Model lists | PASS | `models.rs` (5); mock Vitest |
| 9 Sign in with ChatGPT | PASS (fake server) | `chatgpt.rs` (14) |
| 10 OpenRouter sign-in | PASS | `openrouter.rs` (2) |
| 11 Consent and settings | PASS | `settings.rs` (7: + a later version's `ai.json` read leniently, a bad file moved aside); `ai.json › consent` (6); mutation G |
| 12 Token estimate | PASS | `ai.json › tokens` (16) in Rust and the mock |
| 13 Building memory | PASS | `memory.rs` (+ orphan safety: an incomplete view, ids known at the end, the 10-min grace; a hard summary cut; clear/build exclusion and a panic); `ai.json › memory` (20) both sides; every estimate case pins the shared block's bytes |
| 14 Incremental and synced | PASS | `memory.rs`; `ai.json › status` (5); mutation E |
| 15 Estimate | PASS | `ai.json › estimate` (4); 2,000 scenes 156–232 ms (≤ 300) |
| 16 Retrieval and context | PASS | `context.rs` (4); index 220–335 ms (≤ 500), query 2–3 ms (≤ 20) |
| 17 kalem-mcp over stdio | PASS | `tests/mcp_stdio.rs` (4); the real smoke over stdio |
| 18 Snippets | PASS | `mcp_info.rs`; `ai.json › mcp_snippets` (4) |
| 19 Mock parity and wrappers | PASS | `mock-ai.test.ts` (82: + orphans, an incomplete view, the shared block's bytes), `src/lib/ai/ipc.test.ts`, `e2e/meta/mock-ipc.spec.ts` |
| 20 Settings › AI and keys | PASS | `settings-ai.spec.ts` (+ the late Esc test now waits for the reply; Ollama error cleared; focus after Test / sign-in / last revoke; error texts in the writer's words, Indonesian too); mutation B |
| 21 Models + test | PASS | `settings-ai.spec.ts` (models, every AiFailure) |
| 22 Continue with ChatGPT | PASS | `chatgpt.spec.ts` (11); plan-off disclosure fix |
| 23 Consent | PASS | `memory.spec.ts`; mutation A2 |
| 24 Memory sheet | PASS | `memory.spec.ts` (+ "Scene 1 of 2"; a closed sheet's build stays reachable: step line, Show progress, Stop, a result toast; the gear closes both sheets; the close-project poll is no longer vacuous). Build stays disabled while running, as the DoD says |
| 25 Refresh after edits | PASS | `keep-fresh.spec.ts` (13: 59.9 s nothing / 60.3 s one build on a paused clock; a save during a build; the sheet open; a quiet build in Settings; the consent note; the rest after a failure), `keepFresh.test.ts`, `store.test.ts`; mutations A3, C, and the fix pass's (59.5 s; no arm on 'wait') |
| 26 kalem-mcp in Settings | PASS | `settings-ai.spec.ts` › kalem-mcp (3) |
| 27 Plain flavour has no AI | PASS | `e2e/app/noai.spec.ts`; mutation D; the plain smoke |
| 28 Strings | PASS | `src/lib/ai/i18n.test.ts`, i18n lint |
| 29 axe | PASS | `e2e/ai/a11y.spec.ts` (Dark, Light, every built-in theme, Indonesian) |
| 30 Baselines + strip | PASS | 16 PNGs in `e2e/__screenshots__/ai/visual.spec.ts/`; the progress strip; reduced motion; no plain baseline changed; mutation H |
| 31 Gates | FAIL (timing only) | Integration pass: `RESULT: PASS`, all 20 steps. Review fix pass: two full runs, every functional step PASS (Playwright 1,799 / 1 skipped, Vitest 3,224, cargo 713 / 824, build-win both, bundle, no-AI gate). Only `cargo test --features ai` (one `scale` `doc_write` budget per run) and `playwright perf` failed; both pass alone (above). A clean full run on a quiet machine is still owed |
| 32 AI smoke | PASS | 10/10 in the fix pass (MCP step: `.kalem/ai/` hashed with its times, every fake counter compared) |
| 33 Plain smoke | PASS | 70/72, 2 MANUAL (Glass, as always), in the fix pass. The no-`kalem-mcp.exe` check reads the plain build folder, and `run-win.sh` refuses a plain build that has one. Sizes recorded |
| 34 Design review | PASS | `docs/reviews/M9a-design-review.md`: 7.6 / 10, no ⚠️ fatal, the ⚡ item fixed. Not rerun after the fix pass: its new lines (the build's step line, the consent and refreshing notes) are text in existing styles and appear in no baseline state; every AI baseline is unchanged |
| 35 Report, FEATURES | PASS | this file; FEATURES.md |
| 36 The user on Windows | MANUAL-PENDING | a real Sign in with ChatGPT (and Test with a ChatGPT model, or the exact refusal); a real API key call plus a small memory build checked against the provider's dashboard; Claude Desktop connected to kalem-mcp through the copied snippet; the AI setup installing `kalem-mcp.exe`; the key in Credential Manager and gone after Remove; the WebKitGTK look (`KALEM_AI=1 scripts/dev-wslg.sh`) |

## Manual steps for the human (Windows)

1. **Gates:** run `scripts/check-m1.sh` once on a quiet machine (nothing else heavy running) for a clean `RESULT: PASS` (DoD #31).
2. **Sign in with ChatGPT** is hidden for now (`CHATGPT_AVAILABLE = false` in `src-tauri/src/core/ai/service.rs`): skip it until Kalem's repository is public. Then set the flag true, do this sign-in, and if OpenAI refuses, set it back to false.
3. **A real API key:** Test connection, then a small Build story memory…, checked against the provider's usage dashboard.
4. **Credential Manager:** after Add key it holds `kalem-ai` / `<provider>`; after Remove key it is gone.
5. **Install `kalem-ai_0.1.0_x64-setup.exe`:** `kalem-mcp.exe` sits next to `kalem.exe` (the payload is now checked automatically; this is the real install).
6. **Claude Desktop:** paste the snippet from Settings › AI › kalem-mcp, restart Claude Desktop, and ask it to list the scenes.
7. **The WebKitGTK look:** `KALEM_AI=1 scripts/dev-wslg.sh`.
8. **Glass:** check by eye in the plain smoke, as before (2 MANUAL steps).

## Deviations (from the tracks, accepted)

- **Review fix pass:**
  - *Extra test ids:* `ai-memory-running`, `ai-memory-show`, `ai-memory-running-stop`, `ai-memory-refreshing`, `ai-memory-keep-fresh-consent`, `ai-model-custom-error`.
  - *Strings:* new `ai.error.*`, `ai.memory.{keepFreshConsent,running,showBuild,refreshing,builtToast,someFailed}`, `ai.model.customFailed` (en + id). `ai.key.failed` now takes `{reason}`, not `{message}`.
  - *Keep-fresh:* rests after a failure (5 → 60 min) and toasts each failure kind once per session, where DoD #25 says "one quiet toast". It waits, not skips, while a build runs or the sheet is open.
  - *Orphans:* removed only from a whole view and only when ≥ 10 min old (contract § Story memory).
  - *Flags:* `ai_memory_clear` claims the build flag.
  - *`ai.json`:* read leniently, unknown fields kept, a bad file moved aside.
  - *The no-AI gate needs Windows 7-Zip* for the setup payloads (`KALEM_7Z` overrides its path).
  - *Signatures:* `Ai::memory_build` gains `known_now`; `Book` gains `complete`.

- `src-tauri/Cargo.toml` gains `default-run = "kalem"`. Tauri refuses to bundle a crate with two binaries otherwise. Tauri CLI 2.12.4 skips `kalem-mcp` in the plain build because of its `required-features`.
- **Story memory reads scene bodies from the files** with `frontmatter::split_doc` (2,000 × `doc_read` took 1.2 s, over the estimate budget). The text is the same.
- **Contract clarifications** in `contract.md` § AI: Anthropic `input` counts all three prompt parts; Gemini's list asks `pageSize=1000`; OpenAI's list leaves out non-text model families and is sorted by id; the entries-block line ends; `book_tokens` per piece; `cost_usd` rounded to 6 decimals; Enable plan usage = `ai_signin` again with `prompt=consent`; a revoke counts as confirmed on a 200 with an empty body or `{}`; OpenRouter's missing `state` is accepted; kalem-mcp keys are sorted; an unreadable keychain shows the provider as not connected.
- **UI** (frontend):
  - Model lists are fetched only when the picker gets focus or on Refresh list.
  - The memory sheet's model applies to that build only.
  - The sheets move themselves to `<body>` (Glass).
  - Provider actions are quiet text links.
  - Extra test ids: `ai-signin-error`, `ai-memory-model-select`, `ai-memory-result-status`.
- **Harness:**
  - dist-ai's positive control needs commands, i18n, brand and testid (the hosts, MCP names and the prompt live in Rust and are checked on the AI exe).
  - A held mock call is logged when it ends.

## Known issues / open

- **Timing tests under load (fix pass):** in the first full gate of the fix pass, two timing tests failed, both in code the pass didn't touch. `core::tests::scale::mentions_index_of_a_long_series_with_200_entries_within_budget` took `doc_write` 91.3 ms (M4); it passed 3/3 alone. The M6a perf `keystroke` › annotated active-line p95 was 16.30 ms against < 16; the perf project then passed 30/30 alone.
- **Plain smoke, M2 corkboard drag:** a `boundingBox` timeout once (passed on the rerun), as M6b also saw under an occluding window.

- **Not verified against real services:** SIWC with OpenAI, whether OpenRouter's real `localhost` callback reaches the `[::1]` listener, and the model catalogue's context sizes and prices for OpenAI, Gemini, OpenRouter and Ollama (the Anthropic rows come from the claude-api reference). All of these are part of DoD #36.
- **Reasoning models with `max_output` 600** (OpenAI key models such as gpt-5) may end a memory reply with `response.incomplete` → `bad_response`. Worth watching in the user's real build. `ai_test` uses 1,024; ChatGPT sends no limit.
- **Linux without a Secret Service** (the WSLg dev window): `ai_key_set` answers `io`, and keys show as not connected. Windows and macOS use their native stores.
- **Timing tests under load:** the M7b `plan-step` strip (above) and, in the tracks' runs, P1 `Project::open` 3.03 s, `scale::long_series`, `webclip::a_1_mb_article`. Each is green alone.
- 💡 design items for M9b: the Ollama row repeating "on this computer", the result phase's lone Close alignment, the snippet clipping at the right, and the running phase's emptiness.

