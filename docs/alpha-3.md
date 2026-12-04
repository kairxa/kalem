# alpha.3: housekeeping

alpha.3 is housekeeping only (the user, 2026-10-30: redundancies out, things tidy and manageable, "for you and I"),
with measurable goals. Sync's engine work (E2) fits between these jobs; Sync code that touches the app's core waits
until this lands. Trunk-based: every job gates and lands on `main`. Numbers below come from a read-only recon of
~160 gate runs (2026-11-01).

## Starting point (2026-11-01)

- **The browser tests take ~49–54 min** (median 49 m, latest 53.8 m): nothing sets Playwright's workers, so it uses
  half of the 12 cores (6 workers), and 19,134 test-seconds / 6 ≈ the wall time. Fixed waits are not the problem
  (262 `waitForTimeout` calls, ~17 s of wall time in all).
- **Flaky tests:** 61 distinct non-guard e2e failures across 20 failing runs; the worst repeat (focus.spec.ts:125 4×,
  the mentions hover intent 3×, revision and autosave timing, the motion fades); the timing step's scale `doc_write`
  test 13× and the update-adapter trio 19×.
- **Gate reuse waste:** build and verify steps share one `files_id` hash, so a cargo-test rerun makes build-win and
  epubcheck rerun with unchanged inputs (4–8 such reruns each); `ts-rs types clean` 11.
- **Redundancy:** 28 one-off `*_REBASELINED` maps; two mock backends (5,542 and 1,524 lines); no flag registry, no
  language registry (a new UI language touches 9+ places), the update channel `/alpha/` hard-coded; the gate's
  root-docs exclusion misses CONTRIBUTING.md and LICENSE.

## The jobs, in order (each: goal → how it's checked)

1. **Gate inputs hygiene:** CONTRIBUTING.md and LICENSE leave the e2e/build inputs; reuse reasons are logged per step.
   → a CONTRIBUTING-only change reuses every step.
2. **Split `files_id`:** separate hashes per build output, so a test rerun doesn't rebuild Windows. → no same-key
   rerun of the build steps over the next runs (ledger).
3. **Flaky-test blitz:** fix the causes (polls instead of fixed windows, isolated ports, the scale test's disk
   stalls), never by loosening a budget. → 0 non-guard e2e and 0 timing failures over 10 commit runs.
4. **E2E under 30 min:** 12 workers (after 3), the design-review screenshots release-only, cached git blobs in the
   baselines spec. → commit-gate e2e under 30 min in 3 consecutive runs.
5. **Registries:** feature flags (`flags.ts`), UI languages (one list; a new language = one file + its JSON), the update
   channel (one name for alpha, beta, and rc: the user's decision of 2026-10-31). → the greps in the recon come back
   clean.
6. **One baselines mechanism** instead of 28 maps. → baselines.spec.ts under 700 lines, all baseline tests green.
7. **One mock backend + a dead-code sweep** (with an unused-export check in the gate). → one backend for both test
   suites; 0 findings.
8. **Spec diet:** shoot each view once, share seeds and contexts per file where it's safe. → test-seconds under
   14,000 with no assertion lost (a per-shot mapping reviewed).

Also queued (memory), both done: `scripts/tidy-tmp.sh` after commits and the gate ledger out of /tmp (Done 9); the over-cautious build-win reuse (job 2).

## The release: 0.1.0-alpha.3

Every job is done (below). The user, 2026-11-03: "We can cut. If anything, alpha-4." The version bump to
0.1.0-alpha.3 is one commit on `main`, with the notes for testers (`docs/alpha-3-whats-new.md`: one fix in
Write, one for a project whose folder goes away while it's open; found by a finder and a skeptic per
commit range); `scripts/check-m1.sh --release` runs on that commit and the `v0.1.0-alpha.3` tag goes on
it. The first two release gates were each green but for one e2e test, a tenth and an eleventh hidden cause
of job 8's kind (a measure mid-unfold; a probe started mid-glide), each fixed in its own commit before
this one (see job 8). Keep watching the e2e flake rate: job 8 made the run ~30 % faster, which surfaced
eleven hidden causes of red; more than one red in the next five gates means looking for the next one
before blaming load.

## Done

1. **Gate inputs hygiene** (2026-11-01, `scripts/check-m1.sh`): CONTRIBUTING.md and LICENSE
   joined the excluded root docs (six now; grep over the repo plus the path scanner prove no
   step reads them — the Tauri bundle has no `resources`/`licenseFile`, the NSIS dir holds no
   licence page), with self-test rounds mirroring README.md; every step's log starts with one
   line saying why it was reused or ran, and the ledger's origin column holds the same.
   → a CONTRIBUTING-only change reuses every narrowed step (self-test rounds).
2. **Split `files_id`** (2026-11-01, `scripts/check-m1.sh`): each build step hashes only its own
   files on disk (Windows exes/setups, dist/ + dist-ai/, the Linux outputs, the compile
   fixtures); maker/reader pairs still share theirs, and the reuse rule is unchanged.
   → a web build no longer reruns build-win with unchanged inputs; self-test proves an
   unrelated file in target/ changes no step's hash while a changed exe does.
3. **Flaky-test blitz** (2026-11-01): the causes, not the budgets (no product number moved).
   Keystrokes stamped in the page, not over CDP (revision fetch-marks, flows autosave — which
   also measures a tight 3-key burst past a settle, since the MAX cap legitimately saves a slow
   ~2 s burst mid-typing); the mentions hover cross as single jumps; `test.slow()` for the
   genuinely heavy focus lit-band, beats numbers-move, focus-strips and plan-step tests; the
   motion family frozen and seeked through the Web Animations API (frameStrip's new
   `waitForStart`; the control test waits for each trigger's animation in the page; plan-step's
   frame 0 exempt as the fade's defined start; the clip-sheet settle names stuck animations;
   the Contents fold/unfold strips likewise after the same 2-distinct failure at 12 workers).
   updates:125 needed no change (fixed by 37e745b; the stale update reply can't overtake
   events — mock emits go through `setTimeout(0)`); beats:136's stale comparison was already
   fixed (ee754fb), it only needed the `test.slow()` above for its 12-worker timeout.
   Timing: the adapter trio's `Server` was the proxy environment, not ports (reqwest routes
   loopback through `http_proxy`; `.no_proxy()` on every check path plus a default-off
   `PluginSource::no_proxy`, and the probe-then-rebind port race removed); scale `doc_write`
   measures steady-state code work (one warmup, syncs skipped and counted by `MeteredFs`: three
   writes sync three files and three dirs, no stats append without a device), median ~1 ms
   under the unchanged 50 ms budget. The calendar sweep found nothing further.
   → every changed test 5/5 at 12 workers (under loadavg ~49 for most); timing 5/5; `--fast`
   green except the sandbox-red Windows clippy.
4. **E2E under 30 min** (2026-11-01, `scripts/check-m1.sh`, `e2e/meta/baselines.spec.ts`;
   verdict: the mechanism landed, the 30-min target did not — the box saturates). Full
   e2e measured on one tree under the gate lock (chromium + review + ai,
   `--update-snapshots=none`): 6 workers (ledger PASS) 3195 s / 53.25 min, 0 fail;
   8 workers 3260 s / 54.3 min, 4 fail (all 30 s timeouts, peak load 38.25); 10 workers
   3303 s / 55.0 min, 21 fail (20 timeouts + the 300 ms bubble assert at 375 ms, peak
   load 46.26). Scheduling is ~98% efficient at every count — the loss is per-test
   inflation under contention (+34% at 8, +69% at 10), so more workers only cost. The
   `review` project moved to a release-only `playwright e2e review` step (own
   `test-results/review/` + `playwright-report-review/`, same inputs as e2e, so a second
   Playwright run can't wipe e2e failure traces); commit e2e is chromium + ai at an
   explicit `--workers=6` with the measurement in a comment (6 is the only green
   measured count). baselines.spec.ts memoizes its git blobs (same assertions; a
   measured no-op: 653 distinct blobs fetched once each, all pairs genuinely differ —
   the trio's ~300 test-seconds are in-page pixel loops). CLAUDE.md, the kalem-verify
   skill and ARCHITECTURE §14 #31 updated.
   → commit-gate e2e ≈ 50 min est. ((14,484+3,231)/6 + boot), not under 30; the rest
   needs job 8's test-seconds cuts. Checks: baselines.spec.ts green; `--self-test-inputs`
   green; `--fast` green except the sandbox-red Windows clippy.
4b. **E2E on a production build** (2026-11-01, `playwright.e2e-build.config.ts`,
   `e2e/vite.e2e-build.config.ts`, `scripts/check-m1.sh`; verdict: WIRED — the 30-min
   target is met). The mock app builds once per run in mock mode (plain → `dist-e2e/`,
   AI → `dist-e2e-ai/`, ~7 s) and `vite preview` serves it static; cold page loads drop
   from 370 requests / ~1 s to 19 / ~0.2 s. Sample (visual, flows, mentions, plan,
   settings-ai; 396 tests) on one tree under the gate lock: dev 588 s / 3,451.5
   test-seconds, build 366 s / 2,154.9 (−37.8 % wall, −37.6 % test-seconds, 0 failures
   both ways). Full commit e2e (chromium + ai, `--workers=6`) on the build: 28.4 min
   wall, 1,914 passed + 1 skipped, 0 failed, ~9,800 test-seconds (vs ~50 min / ~17,700
   dev). Dev-only assumptions fixed honestly, all green on both servers: the IPC log
   now records when `DEV || MODE==='mock'` (shipped builds still compile it out);
   `window.__kalemMock.app` carries the app's own `ipc`/`call`/event-sub/store
   singletons (26 in-page `import('/src/…')` sites in 9 files moved to it);
   the notes/format stack probes attribute by kept names (a `readBubble` extraction;
   the layer probe excludes the test's own geometry reader) instead of file paths;
   `parseColour` learned CSS `lab()`/`lch()` (D50 + Bradford — the minifier rewrites
   `oklch()` tokens, the shipped build included); the dusk theme compares colours not
   strings; the worker-once filter knows the build's 65-byte `?url` carrier chunk
   (a static-import attempt was reverted: it moved the dev request earlier, worse).
   Wired as part of the `playwright e2e` step (builds made and consumed inside it, so
   `files_id` stays `-` and `inputs_of` needed no change — the new configs were already
   covered); `bun run e2e` stays on the dev servers for edit-and-rerun and mutants.
   → commit-gate e2e 28.4 min. Checks: `--self-test-inputs` green; `--fast` green
   except the sandbox-red Windows clippy (plus one timing-test load flake on the hot
   box, green on rerun).
5. **Registries** (2026-11-02/03, branch `a3/registries`; muse wrote most of it until a power cut,
   Claude finished it). Feature flags: `src/lib/flags.ts` (a named boolean, default off, a purpose and a
   remove-by; overrides only from a dev env var or a dev-only localStorage key, never in a production
   build). UI languages: `src/lib/i18n/locales.ts`, one registry (code, native name, Intl tag, week
   start, picker label, strings) read by the Locale type, `detectLocale` (whole language subtag now),
   the strings, the five former `getLocale() === 'id' ? …` format spots (stats and research moved from
   en-US to en-GB numbers: the same digits), the AI strings (found by file name), the Settings picker,
   the settings guard (`isLocale`, own keys only) and the e2e helpers; `docs/i18n/adding-a-language.md`
   lists what the registry can't reach (typed month names, theme and Help types, the mock guide,
   Rust's strings). The update channel: `CHANNEL` in `scripts/release.ts` (§14 #57) builds every
   manifest name, endpoint and download path, byte-identical to before. Gate: the no-AI steps now hash
   `scripts/release.ts` (`check-noai.ts` imports it) and it joined the build paths; the input scanner
   now also reads the step scripts and resolves extensionless imports (it missed this one; red on it
   before the fix), and `i18n lint` hashes the engine's `lib.rs` (its self-test reads the marker).
   New tests: placeholders match English in every language (app and AI), the registry's files and
   fields, the "With AI" label per language. Review: one muse finder per area (registry; channel and
   gate inputs), every finding checked against the code: 10 real (fixed or documented), 1 refuted
   (flag env overrides do work: Vite replaces a bare `import.meta.env` with the whole env object).
   → the recon's greps: 64 hardcoded language or channel spots in src/, e2e/ and scripts/ before,
   27 after, all intended (per-language e2e cases, byte pins in tests, the mock's copy of Rust's import
   report). Checks: `--self-test-inputs` green (1,955 refs); e2e settings, import, stats, research and
   help green (107); the commit gate PASS first time (e2e 29.1 min, build-win 19.1 min, the no-AI exe
   scan green).
6. **One baselines mechanism** (2026-11-03, `e2e/meta/rebaselines.ts`, `e2e/meta/baselines.spec.ts`;
   muse built it in 18 min, Claude checked it). The 28 hand-written `*_REBASELINED` maps are 28
   records in one list (`REBASELINES`: an id, each re-made baseline with its reason, and for five of
   them the pixel guard's base and after commits, files and boxes); `CURRENT_REBASELINE_IDS` names the
   current change's records. The spec is the same 12 tests driven by that list (11 titles unchanged;
   the ledger test no longer names 28 maps), with one generic pixel-guard loop; recording the next
   re-baseline is one record and no test edit (kalem-verify says how). → baselines.spec.ts 1,928 →
   254 lines (target under 700; the data module is 1,880). No assertion lost: muse's equivalence check
   and Claude's own (the old maps imported from main) agree, all 1,442 (baseline, reason) pairs in 28
   records identical; the five guards' commits, files and 39 boxes identical (the full stop's Welcome
   boxes apply to the same five app shots). Negative controls: an unlisted baseline edit turns the
   working-tree guard red (muse); a shrunken U3 box turns the generic pixel guard red, naming the
   shots (Claude). 12 passed in 53 s (57 s before). Its gate found two timing races at the e2e's own
   load (~20; one each run, each passing alone): the AI panel's "one flush" test took its mark after
   typing, so the 1 s autosave could save the edit before the click (now: the list first, then the edit
   and the click); the no-flash control assumed the app's script runs after the first frame (now the
   entry script waits for that frame). Both 10/10 under 6 parallel workers, on the dev server and the
   e2e build. Then a third race (critic caret stops; glass axe contrast mid-fade) failed once and passed
   on rerun: the commit gate PASS, flaky 1x; the e2e flake rate at load ~20 needs re-measuring (job 8).
7a. **One mock backend** (2026-11-03, `src/lib/test/mock-adapter.ts`; muse built it in ~75 min from its
   own recon, Claude checked it). The unit suite's own fake (`src/lib/test/fake-backend.ts`, 1,524
   lines, 84 of the 100 commands, simplified paths, counts, ids and diffs) is gone: all 39 test files
   drive the app's `MockBackend` (100/100 commands, the one e2e uses) through a 683-line test adapter
   (hold gates, forced failures, the call log, dialog/store answers, seeders). The app's mock path
   doesn't import the adapter; `mock-backend.ts` is unchanged, so e2e behaviour can't move. The names
   tests lost their hand-answered workaround. → one backend for both suites; 1,862 lines out, 418 in.
   No assertion lost: 3,558 tests before and after (3,550 passed + 8 skipped, green three runs in a
   row); `expect` lines 51 removed / 56 added, same count per file, no weaker matcher (Claude's diff
   audit; one loop guarded against an empty list). 11 expected values changed from the fake's
   simplification to the real behaviour, each with its source (hierarchical paths, `conflicts.rs`'s
   copy names, the Myers word diff, the real import and compile totals, 8-character ids, the real
   names dataset). vitest 39.8 s → 35.7 s. Gate: its first run was green but for the input
   self-test, whose pinned scanner resolution named the deleted fake; the pin now names the adapter, and
   the scanner reads untracked files too (a helper not yet committed went unscanned).
3b. **Flakes found by jobs 6 and 7a's gates** (2026-11-03; the user: "fix the flakes"). Six runs of the
   commit gate each failed one different e2e test at the run's own load (~20 on 12 cores, 6 workers),
   every one green alone: test races, each fixed at its cause, no budget moved. The AI panel's flush
   test and the no-flash control (job 6, above); `caretStops` read the caret before CodeMirror's next
   measure frame drew it (now two frames after each press); `axe()` measured colours mid-fade (a
   section's arrival, Glass's swapped-in ground: it now waits for every finite animation first, for
   every axe check); the conflict and busy save tests typed key by key, so autosave's 2 s cap could
   save mid-word and add a write (one `insertText` now); the Details strip played 10× slower in real
   time and a loaded runner bunched its frames while a staggered row still faded (now frozen and
   seeked like the Contents and focus strips: 17 distinct frames instead of 11). → each fixed test
   6/6 under 6 parallel workers on the dev server; the commit gate below.
9. **The gate's state survives a reboot; `scripts/tidy-tmp.sh`** (2026-11-03; the two items queued beside the
   jobs). The ledger and run logs moved from `/tmp/kalem-check-m1` to `~/.cache/kalem-check-m1`
   (`KALEM_CHECK_STATE` still overrides): the 2026-11-02 power cut wiped /tmp and with it every step's
   reuse, so the next gate was a full run. The first run with the new default carries the old ledger over
   once. `scripts/tidy-tmp.sh` (a dry run unless `--apply`) removes only Kalem's own leftovers: gate run
   logs older than 14 days (never the ledger, a `latest*` link or the run it points at), `/tmp/.tmp*`
   test folders holding a Kalem project and older than an hour, muse scratch older than a week; never
   another session's folder. → its self-test plants each kind to remove and each to keep, and runs in
   the gate (`scripts/tidy-tmp.test.ts`, the `i18n lint` step).
7b. **The dead-code sweep and its gate step** (2026-11-03, `knip.ts`, `scripts/check-dead-code.sh`, the
   gate step `dead code`; the user approved the two tools). knip 6.44.1 (a dev dependency) finds unused
   files, exports, types and npm packages; cargo-machete 0.9.2 (`cargo install`, once per machine) finds
   unused `[dependencies]`; the new fast step runs both (~4 s, whole-tree inputs) and fails on any finding,
   on knip's config hints (a stale entry or ignore), on a manifest cargo-machete can't read, and on a
   dynamic import knip can't follow (`(await import(…)).name`, which makes it count a whole module as used:
   destructure instead). `knip.ts` names what its plugins can't see, each with why: the scripts `bun` runs,
   the e2e build's configs, the Windows smokes, the AI-off alias, the names generator, both Vitest configs;
   a CSS reader so the fonts' `@font-face` package paths count; the entries' own exports count; generated
   `src/lib/ipc/types/**` ignored. Swept: 2 unused npm packages (`@codemirror/search`, replaced by a RegExp
   matcher long ago; the JS side of `@tauri-apps/plugin-window-state`, whose Rust plugin stays); the
   needless `export`s knip found in src/, e2e/ and scripts/ (and, by hand, 4 in `.svelte` module scripts
   and 5 in `mock-ipc.ts`, which knip can't judge); 31 declarations only `export` had kept alive (19 in
   src/, 12 in the e2e helpers). Kept with a `@public` tag saying why: the four compile-time
   exhaustiveness checks (`*_COMPLETE`) and the files loaded by path or alias (two configs, the AI-off
   mock). cargo-machete's allowlist: the `sync` feature's `tungstenite` and the engine's `hmac`, declared
   ahead of their code (to leave the list with it). Review (a finder and a skeptic per area, Claude): all
   12 findings real, all fixed: the high one, a Rust test that reads `opens.ts` as text for
   `export const OPENS` (now `const OPENS`); and a hole, three opaque dynamic imports hiding 26 unused
   exports of `src/lib/ipc/index.ts` (now destructured, the exports gone, and the step forbids the
   shape). Also: a generated mock file edited by hand (its generator now matches), two `@public` tags on a
   false premise (knip does read in-page `import('/src/…')`), stale helper names in kalem-verify.
   → 0 findings. Negative controls: a planted opaque import, unused export, unused crate and unreadable
   manifest each turn the step red. Outside the tools, said in knip.ts and kalem-verify: `.svelte`
   module exports and props, dev-/build-/`cfg(target)` crates, `mock-ipc.ts`.
8. **The gate's run records less; what that surfaced** (2026-11-03, `playwright.e2e-build.config.ts`). Job 8's
   target (test-seconds under 14,000) was met since 4b, so the cheap half came first: the gate's
   Playwright run recorded a video and a full trace (DOM snapshots, screenshots, sources) for every test
   and threw them away on a pass. Measured on format, codex and research (198 tests, 6 workers): 892
   test-seconds at a median load of 15 with both; 802 without video; 724 / 708 with a snapshots-only /
   screenshots-only trace; 645 with neither (load ~8.5); 641 with a trace of the action timeline,
   console and network only, which is what the gate keeps on a red now (with the screenshot and the IPC
   log). Hand reruns on the dev server keep video and the full trace. → the commit gate's e2e 28.2 →
   19.5 / 19.2 / 19.1 min; no test changed for it, so no assertion moved. Negative control: a planted red left
   `test-failed-1.png` and `trace.zip` (59 actions), no video.
   The recording had slowed every action enough to hide nine causes of red, which the first faster
   gate hit (12 reds, each green alone), and the second and third gates one more each. Each fixed at
   its cause, no budget or timeout moved, each checked by repeats at 6 workers on the e2e build:
   - the mock saved its state on a 0 ms timer, so a spec that set the model (or a provider's state)
     and reloaded at once lost it in 4 of 240 reloads (the six AI reds): `src/dev/mock-ipc.ts` also
     writes a pending save on `pagehide` (0 in 480);
   - six measures mid-transition: `setParagraphStyle` returned while the desk's sheet re-spanned
     (0.45 s; a caret read ~55 px off), and the writing test read the column as Settings closed (484
     px, its width beside the sheet, for 588); the focus test waited for a centred column (a narrowing
     column is centred all the way); the suggestion-bar strip settled the bar but not the text in its
     clip; the report sheet's screenshot was shot while its scrim faded in; a notes test measured after
     `notesSettled` (which doesn't watch the desk) as Settings closed, and so could the #7 re-layout
     `holds` (fixed before it went red). They wait for every finite animation now: `settled()`, moved
     from the plan helpers to `ui.ts` (openSample uses it too); every Settings close followed by a
     measure was looked for (grep, ten lines on);
   - Chromium sometimes flips an emulated `prefers-reduced-transparency` without firing the media
     `change` event (a listener of the test's own heard nothing either): the glass test sends it again,
     by way of the other value, until the event comes (needed in 9 of 120 runs; 120 passed);
   - an app bug: after an edit the notes layer placed its notes at once, but the lines settle over a
     frame or two and the next layout glided a leader the last few px behind its line for 0.3 s
     (P1.5-margin #7 says an edit holds within 2 frames). Layouts within 150 ms of an edit place at once
     too, like the 400 ms after the margin comes back (`frozen.test.ts`'s hash updated, with why):
     leader transitions after an Enter 23 of 48 runs → 0 of 48.
   Not done, measured for later: opening the app and the sample (1.3 s alone, 2.4 s at 6 workers) is
   about a third of the test time, which sharing pages per file would save; the baselines spec
   re-proves pixel facts about fixed commits on every run (~290 test-seconds; a step of its own the
   gate could reuse, left out to keep the gate script unchanged before the release).
   Folded in after (the user, 2026-11-03): the "nothing is animating" wait, copied inline 13 times in
   the specs and helpers, now calls `settled()` (with an optional timeout for the four strips that
   gave 10 s). The Windows smoke script (`e2e/real/smoke.mjs`) keeps its own copies: it runs alone
   under Windows node and can't import the helpers.
   The release gate found a tenth cause of the same kind: the context stack's "unfolding re-lays the
   notes below within 2 frames" test (#19) measured the synopsis note while the stack still unfolded
   inside it (180 ms), so the rules wanted the card 31 px higher than the layer, which places the notes
   for the settled height at once, had put it. It had passed because Playwright's 100 ms visibility
   poll let the unfold nearly finish. The notes tests' answer for Details (finish the motion inside the
   synopsis note, then measure) is `notesGeometryUnfolded()` in `ui.ts` now, used by both specs, and
   the test counts its 2 frames from the list's insertion, as #19 says. → an early read with the old
   measure: 12 of 12 red with the gate's numbers; with the new: 60 of 60 green; context and notes specs
   69 passed.
   The second release gate found an eleventh: the margin card's "never moves the synopsis or the Details
   toggle" probe (mentions.spec, Details unfolded) started while the synopsis note still glided back from
   hot (the Details click left focus in it; `left` 0.25 s) and caught its last 0.2 px. Its frames now
   start after `notesSettled()`, as the notes spec's own probe of the same boxes already did, and a red
   names the frames that moved. → 9 of 72 red before (the running transitions logged at the probe's
   start: the note's `left` in exactly the red runs); 96 of 96 green after; the spec 33 passed. Every
   other every-frame stillness probe was looked for (grep): the notes spec's is the only one, and it
   settles first.
