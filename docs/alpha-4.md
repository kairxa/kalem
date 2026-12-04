# alpha.4: steady

A small alpha (the user, 2026-11-03: "should be on the smaller side, this time"): two things a writer sees, and the
end of flaky browser tests as a class, not one test at a time ("Can we find a way to not have flaky test? Caching is
not the answer btw."). Retries stay at 0 and no budget or timeout moves. Sync's engine work continues in kalem-sync
and never holds this up. Trunk-based: every job gates and lands on `main`.

## Starting point (2026-11-03, after 0.1.0-alpha.3)

- **Updates work end to end:** alpha.1 → alpha.2 (by hand) and alpha.2 → alpha.3 (on its own, 60 s after launch),
  on the user's Windows machine. The automatic check is silent until the update is downloaded (then the toast and the
  gear's dot), so the first minute after launch shows nothing.
- **The gear opens a menu first** (alpha.2): General, AI, Check for updates (with its answer: a status line, the
  download's bar, Restart), Help, About. The Settings sheet has the same pages as tabs, so opening Settings takes two
  clicks and there are two ways to every page.
- **Flaky tests:** alpha.3 fixed ~25 causes one at a time (jobs 3, 3b, 6, 8 and both release gates). About half
  measured, screenshotted or ran axe while something animated (the app has 137 transitions and animations), ~5 raced
  an app timer (autosave's 1 s debounce and 2 s cap, the mock's save, the stats refresh; 39 named `*_MS` timers),
  ~3 read before a frame was drawn, a few were load timeouts, one a Chromium quirk. Each speed-up (job 4b's build,
  job 8's leaner recording) surfaced a wave of them. The suite has 293 `waitForTimeout` calls in 57 files.
- **Release reruns rebuild Windows for nothing:** in a full `--release` run, build-linux runs after build-win and
  cargo test and changes files they hash, so the next release run rebuilt Windows (1,148 s) and reran both cargo
  tests (433 s) with no Rust change.

## The jobs, in order (each: goal → how it's checked)

1. **The first update check 10 s after launch** (was 60 s; the user, 2026-11-03: "10s ok"). The check and the
   download run on a blocking thread, so nothing waits for them but another update call. At 10 s the scheduler
   would fire inside ordinary tests (a screenshot's "Never checked", a test's own manual check), so the tests hold
   it: the first of job 3's holds. → `updates.spec.ts` pins one `update_check(false)` at 10 s and none at 9 s, then
   hourly; a held scheduler makes no automatic check; ARCHITECTURE's M10 text says 10 s.
2. **Motion off by default in e2e.** The shared fixture makes every finite transition and animation (CSS and
   `Element.animate`, which Svelte's transitions use) end before the next paint; the infinite ones (the caret's blink)
   keep running; no app change. The tests that check motion (frame strips, per-frame probes, the "within N frames"
   contracts, the reduced-motion tests) are tagged `@motion` (a test or its describe) and keep their frozen-and-seeked
   control; `frameStrip` refuses to run without motion, so a motion test that isn't tagged fails instead of passing on
   a still page. First a measurement: flip it, run the whole suite once, and sort
   every red into "a motion test: opt in" or "a bug in the reduced path: fix the app". → full e2e green with motion
   off; the opt-in list in the fixture's comment, each with why; test-seconds before and after.
3. **Timers the test holds.** In the mock build a test can hold and release autosave, the stats refresh and the mock's
   save; every test that counts or orders backend calls holds them. → those tests 0 red in 48 repeats at 6 workers.
4. **The gate: burn-in and leaner release reruns** (one `check-m1.sh` change, one full gate). New and changed tests
   run `--repeat-each=10` at 6 workers before they can land; a release run no longer makes the next one rebuild
   Windows or rerun cargo test. → a planted flaky test is refused (negative control); a self-test round: a
   build-linux run leaves build-win's and cargo test's hashes unchanged.
5. **The gear opens Settings.** The gear opens the sheet on the last tab; Check for updates and its answer move to
   the About tab, beside the version; with an update ready the gear keeps its dot and opens About. The menu goes. Help
   and the Learn Kalem guide in both languages (and `GUIDE_VERSION`), the Show-me walk, the menu's tests and the
   baselines it changes move with it. → one click to Settings; the update answer and Restart tested on About; the
   re-made baselines in one `REBASELINES` record.

**The release:** 10 e2e runs in a row with no red: this alpha's commit gates count, and runs of the e2e step on the
last tree make up the rest. Then the version bump, `scripts/check-m1.sh --release`, and the tag, as in alpha.3.

Later, not this alpha: the release shake-up (the whole e2e with the CPU slowed and random IPC delays), replacing the
fixed waits, sharing pages per spec file, the baselines guard as its own step, the setup stub (with code signing),
going public, Mac.

## The release: 0.1.0-alpha.4

Every job is done (below). The version bump to 0.1.0-alpha.4 is one commit on `main`, with the notes for testers
(`docs/alpha-4-whats-new.md`: Settings in one click and Ctrl+, on the tab used last, the sooner first update check,
the plot grid's clicks after a width change, and Help and the guide saying "go to General", with a fresh copy of the
guide). The notes were checked by a finder and a skeptic per commit range and a checker of every sentence: it caught
"at most once a day" (it tries again hourly while it can't reach the server), a "Check for updates" button that is
"Check now", "the page you used last" (General after a restart), and the plot fix's reach (any width change, Contents
and the AI panel included, any click in the grid). The 10-run bar took four streaks: 7 then a red (the caret read,
9e3ac78), 4 then a red (`stopProbe`, 8019f1d), 9 then a red in the first release gate on this bump (a click inside
Details while it unfolded, c00f6dc), then c00f6dc's gate and 8 e2e-only runs on this commit; this commit's
`scripts/check-m1.sh --release` is the tenth. Two stale comments about the gear's menu
(SettingsSheet.svelte, update/line.ts) are fixed in the same commit. The `v0.1.0-alpha.4` tag waits for the
maintainer's go.

Found while checking the notes, for later: the guide's version check runs only through Open the guide
(`guide_open` → `open_or_create`, src-tauri/src/core/guide.rs); opening the guide from Recent or as the last
project at start goes through `project_open`, so a practised old copy keeps its old text until Open the guide is
pressed (the notes say so). Fixed for alpha.5: `project_open` knows the guide's own folder
(`guide::guide_lang_at`) and opens it through `open_or_create`, so every way in runs the check.

## Done

1. **The first update check 10 s after launch** (2026-11-03, `src/lib/update/update.svelte.ts`, `src/lib/timers.ts`).
   `FIRST_CHECK_MS` 60 s → 10 s. At 10 s the automatic check would fire inside ordinary tests (it turns "Never
   checked" into "Last checked …" on a screenshot, and finds a test's queued update before the test's own manual
   check), so job 3's mechanism came first, for this one timer: app code arms a timer that fires on its own with
   `later(name, ms, fn)`, and in a mock build the mock holds every name before the app starts unless the test's
   config runs it (`timers: { run: ['update.scheduler'] }`); `window.__kalemMock.timers.release` runs what fired
   meanwhile. A shipped build compiles the hold out (the production bundle's `later` is `setTimeout` and the delay
   `1e4`). The scheduler's own tests run it and drive `page.clock`; the tests that need one automatic check already
   call `update_check(false)` themselves. ARCHITECTURE §14 #58, the M10 text and the kalem-verify skill updated.
   → `updates.spec.ts`: one automatic check at 10 s (none at 9 s), then hourly; new: held, 3 h of clock make no
   automatic check and release runs one (negative control: without the hold the same test is red: it saw the automatic checks);
   `src/lib/timers.test.ts` (held waits, a cancel while held stays cancelled, any other build ignores holds). The
   updates, report and alpha2 specs 60 passed; the M10 screenshots 12 passed; e2e typecheck, svelte-check and dead
   code clean.

2. **Motion off by default in e2e** (2026-11-03, `e2e/fixtures.ts` › `motionOff`, `e2e/meta/motion.spec.ts`; ARCHITECTURE
   §14 #59). Every finite transition and animation ends before the next paint; no app change for the mechanism. CSS:
   an adopted stylesheet sets transition and animation durations and delays to 0 (!important), except the three
   infinite animations (the caret's blink, the Opening… bar, the AI sign-in pulse). `Element.animate` (Svelte's
   transitions, playFlip): duration 0, finished in a microtask with its `onfinish` run at once, so Svelte's two
   chained animations per transition end in the same task (an incoming view is whole in its first frame). Chosen over
   finishing each animation on its start event, which a read-only map (a workflow: one inventory of the app's motion,
   seven classifiers over 89 spec files, a critic) showed leaves a frame painted at the start. The tests of motion itself
   are tagged `@motion` on the test or its describe (41 places: 66 tests in chromium, 5 in ai, 10 in review) and keep
   their frozen-and-seeked control; every perf spec runs with motion; `frameStrip` refuses to run without it (it caught
   one strip the map missed). No test title changed (the full list compared before and after).
   → the self-test: each part and its control with motion on, 35 of 35 over 5 repeats. The commit e2e 19.5 → 15.1 /
   15.7 min (1,922 + 1 skipped). The two full runs found five more causes of red that motion had hidden, each fixed
   at its cause and checked by repeats at 6–10 workers:
   - a frame strip not tagged (ai/visual.spec's running panel): the guard threw, as meant;
   - notes #11 at 1,181 px: the Codex card comes back a few hundred ms after the margin (the 450 ms `.settling` grid,
     then a re-layout); the glides had outlasted that. The spec sets no bound ("they come back laid out"), so the
     test waits for the card, then checks every place (12 of 12 red before, 12 of 12 green);
   - an app bug: the plot grid took the pointer from its sheet for 120 ms after every opening and resize (its
     columns-and-width effect called the scroll handler, which marks a scroll), so a click right then fell through.
     `PlotGrid.svelte` now updates only the visible window there; a new plot.spec test is red without the fix (right
     after opening and after a resize) and still sees a real scroll take the pointer;
   - plot tests that clicked or measured inside a real scroll's 120 ms (a focus or a menu brings the card into view):
     Playwright retried the click with scrolls of its own (the grid shifted 40 px; job 1's gate flake) and
     `elementFromPoint` found only the scroll box (the drag ghost landed elsewhere). `gridIdle()` (helpers/plot.ts)
     waits for the grid first, in `dragCard` and the card-menu shot: card-menu 1–5 red in 8 → 16 of 16 green;
   - `caretAfter` left the pointer on the text it clicked: focus mode re-centred the column, a mention came under the
     pointer, its hover card opened and took the next Esc (23 of 60 at 10 workers). It moves the pointer away now
     (60 of 60; every spec using it green).

3. **Timers the test controls** (2026-11-04, `src/lib/timers.ts`; ARCHITECTURE §14 #58). Job 1's hold grew into the
   way every self-firing app timer meets a test. A read-only map (a workflow: one inventory of the app's timers, six
   classifiers over 90 spec files, a critic) found ~20 such timers and 72 tests near one, 14 of them at real risk;
   the critic cut the plan's "hold autosave in every exact write list" (most of those type nothing: no race) to the
   ones that race. Now 11 named timers, each `hold` or `run` by default in a mock build (TIMER_DEFAULTS; `mockConfig:
   { timers: { run, hold } }` overrides): held, the update scheduler, the stats refresh (300 ms after a save: a
   `session_status` inside "no IPC" checks), the mentions refetch and the blur checkpoint (no test needs them firing on
   their own); running, autosave and its retries (~130 places wait for its save), the search, AI-prompt and
   smart-collection debounces, and Welcome's "Opening…" and synced-folder timers. A test also flushes a name (runs its
   armed callbacks now) and reads `pending` (0: nothing more is coming) through `timers` in helpers/ipc.ts, so a
   negative needs no sleep: a held debounce re-armed per key collapses to one run, so hold, type, flush is exact.
   The conversions, each fixing a race the map named: the counted debounces (the smart-collection preview, the AI
   prompt's estimates, the search, its invalid-regex negative) hold and flush; the flush-first orders (the AI menu
   click, Replace all, Restart to update, AI continuity's run and place, Empty trash) hold autosave so the edit is
   still unsaved when the action must write it; a typed line saved whole (targets, the research note), a removal
   inside the debounce (flows), Ctrl+B then Ctrl+Z (format: no 1.5 s wait); the quick open's "never shows" checks
   that the finished open cancelled "Opening…" (alpha2), and the synced-folder word is flushed, not waited 3 s for. Two
   workarounds went: the waits for the stats refresh's `session_status` in `sceneWith` and `marginScene`. Not timers
   but the same race: help.spec's ring checks record the ring with an observer (it lasts 1.3 s), and job 2's plot
   pointer test records the 120 ms `scrolling` class the same way (a 10 ms poll could miss it under load).
   → each converted test 24 of 24 at 6 workers (the trash pair 48, the Help rings 48 at 8, the plot pointer 40 at
   10); the specs using `sceneWith` 285 passed; `src/lib/timers.test.ts` (holds, flush, pending, a re-armed debounce
   collapsing to one run, any other build ignoring holds); vitest 3,555 + 8 skipped. A full run with the new defaults: 1,923 passed + 1 skipped, none red (16.0 min); the review shots 176 passed.

4. **The gate: a burn-in, and release reruns that don't rebuild** (2026-11-04, `e2e/burn-in.ts`, `scripts/check-m1.sh`,
   `scripts/disk-guard.sh`; ARCHITECTURE §14 #31). The commit gate's new `playwright burn-in` step, after the e2e step
   and with its inputs, runs every new or changed test (the change since the upstream branch: committed, staged,
   unstaged, untracked; a test is changed when a changed line falls between its `test(` and the next test's) 10 times
   over at the same 6 workers, at most 400 runs. Seconds when no spec changed. The release-rerun waste was the disk
   guard: over 15 GB, `src-tauri/target` got `cargo clean`, which also took the build outputs and the compile
   fixtures (so the next release gate rebuilt Windows and reran cargo test, ~25 min, with nothing changed) and
   `target/release-out/` (the signed release folders: alpha.2's and alpha.3's local copies went this way, both
   already uploaded). It now clears only the build cache and keeps `flavours*`, `compile-fixtures`, `release-out` and
   `update-test`. → the burn-in on job 3's tests (`KALEM_BURN_IN_BASE=46e2daa`): 22 tests × 10, 220 passed in 2.4 min;
   a planted test that passes 6 in 10 turned it red; with no spec changed it says so and passes. `disk-guard.test.ts`
   (a throwaway target: cleaned to the kept folders; left alone under the limit), red with `flavours` dropped from the
   keep list. `--self-test-inputs` ok (the burn-in shares the e2e step's inputs); dead code clean.

5. **The gear opens Settings** (2026-11-04, `Titlebar.svelte`, `App.svelte`, `UpdatesSection.svelte`; ARCHITECTURE §14 #60).
   A read-only map first (the app side; Help and the guide; the tests and baselines: three readers): About already
   had everything the menu's answer showed (status, Check now, the bar, the notes, Restart), and nothing remembered
   the last tab. Now the gear opens the sheet on the tab used last, or on About while an update is ready (its dot);
   an open sheet closes; Ctrl+, opens the tab used last too. The menu, RowMenu's menu-only `keepOpen` and `detail`,
   the AI label's seam for it and two strings went; About's status line says updates are off when there is no status
   at all. Help (`hide-marks`, `set-word-goal`) and the guide (scenes 03 and 09, both languages) now say "go to
   General", since Settings no longer always opens there; `GUIDE_VERSION` 2 → 3. Tests: the menu's (updates, alpha2,
   settings, help, noai, settings-ai, the Titlebar unit test) now test the direct gear, the tab used last, Esc's focus
   back to the gear, the scrim, About on a ready update; `openSettings` clicks its tab unless it already shows. The
   menu's two baselines went with their tests: the re-baseline ledger's records gained `removed`. → the specs it
   touches 331 + 80 (ai) passed, the visual specs included, no other baseline moved; baselines.spec 12 passed;
   Titlebar and RowMenu units green.

**The 10-run bar, first try** (2026-11-04). Five green e2e runs in a row (the job 2–5 gates and job 3's full run),
then four e2e-only runs on 5ae4451: green, green, then one red, which resets the count. images.spec's "a click back on
the caret's own place" read the drawn caret right after setting it; CodeMirror draws it in its next measure frame,
so a fast read clicked the old caret at the scene's start and Backspace there deleted nothing (1 in ~100 at 10
workers: diagnostics on 300 runs caught the caret at 0 in the one red). It now waits until the drawn caret stands at
the selection's coordinates (`coordsAtPos`), then measures. → 300 of 300 at 10 workers. The only test that measures
the drawn caret this way. The count starts again from this fix.

**The 10-run bar, second try** (2026-11-04). 9e3ac78's gate, then three e2e-only runs green, then one red at 4 in a
row. visual.spec's "control: without reduced motion the bubble does animate" read no animation on the bubble: the
trace shows the probe stopped 25 ms after the mouse-up that starts the bubble's 0.14 s fade, and on a loaded machine
no frame came in between, so every sample was from before the bubble. The cause was the helper, not the test:
`stopProbe` stopped at once, so any of its 93 uses could miss the last thing the test did. It now waits for the
next animation frame (the probe's own sample of that frame comes first) and fails clearly if none comes in 5 s.
e2e/meta/probe.spec.ts stops the probe right after a change, 20 times: the old helper missed 1 to 3 of the 20 in
each of 5 runs; the new one 20 of 20, 10 times over. → every spec using the probe green (476 passed, 1 skipped in
chromium + ai; the 4 review strips that use it); the bubble control 40 of 40. The count starts again.

**The 10-run bar, third try** (2026-11-04). 8019f1d's gate and 8 e2e-only runs on it green, then the release gate's
e2e red at 9 in a row: notes.spec's "the block above the text grows" (a motion test) timed out in `openDetails`,
whose "Add a field" got the focus but never opened. A recorder of the pointer events showed why: the press came
while Details was still unfolding (220 ms, its box clipped by `overflow: hidden` as its height grows), so Playwright
scrolled that clipped box to reach the button; the growing box then scrolled back, and the button slid 13 px from
under the pointer before the release, which landed on the field above (the click went to their common parent). The
box was scrolled at the press in 41 of 60 runs, the button moved before the release in 6, and missed in 1 (the
test: 3 red in 210). Not an app bug: a writer can't click what the box still hides. `openDetails` and `showField`
now wait until Details has finished unfolding (at once with motion off). → 0 of 60 presses with the box scrolled or
unfolding; the test 120 of 120; every spec using either helper green (493 in chromium + ai, the 3 review shots that
open Details). The context stack also unfolds clipped, but its tests type into it by `focus()`, with no press and
release. The count starts again.
