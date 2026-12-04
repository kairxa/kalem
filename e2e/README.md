# Kalem verification harness

ARCHITECTURE §11 "Verification loop", layers 3 and 4. Owner: harness.

## Run

```bash
bun run e2e                                  # whole mocked-UI suite (Chromium, starts its own Vite on :5174, never reuses one)
bun run e2e --project=chromium --project=review   # what check-m1 runs; perf then runs alone:
bun run e2e --project=perf --workers=1       # keystroke latency and the 200-card corkboard, alone (clean numbers)
bun run e2e e2e/app/flows.spec.ts            # one file (test.only fails the run; PW_ALLOW_ONLY=1 to focus)
bun run e2e --project=review                 # key-view screenshots → test-results/design-review/
bun run e2e e2e/app/visual.spec.ts --update-snapshots   # re-baseline screenshots, on purpose only
bun x playwright show-report                 # HTML report (traces, videos, IPC logs)
bun run dev:mock                             # the same mocked UI by hand: http://127.0.0.1:5173/?seed=perf (or board, contract)
scripts/gate.sh [--fast]                     # every [auto] gate step with a PASS/FAIL summary
bun scripts/lint-i18n.ts                     # i18n lint: hard-coded UI text / emoji in .svelte files
KALEM_E2E_PORT=5181 KALEM_E2E_OUT=/tmp/pw bun run e2e   # a second run side by side (own port + output dir)
```

The AI flavour (M9a): its own Vite (`KALEM_AI=1`, port + 1) and Playwright project `ai`; the plain and the AI flavour run side by side:

```bash
bun run e2e --project=ai                     # e2e/ai/: Settings › AI, ChatGPT, memory sheet, keep-fresh, a11y, baselines
bun run e2e --project=ai e2e/ai/visual.spec.ts --update-snapshots   # AI baselines, on purpose only (e2e/__screenshots__/ai/)
KALEM_MUTATE=ai-consent-bypass bun run e2e --project=ai e2e/ai/memory.spec.ts -g consent   # a mutant (see below)
```

Real app on Windows (layer 4):

```bash
scripts/build-win.sh
scripts/run-win.sh release --cdp             # copies to C:\Users\<you>\kalem-dev, starts with CDP on 9222, waits for it
e2e/real/run-smoke.sh                        # Windows node.exe + playwright-core connectOverCDP
e2e/real/run-smoke.sh --probe                # only check that CDP answers
e2e/real/run-smoke.sh --no-close             # leave the app running (the last step closes it by default)
e2e/real/update-smoke.sh                     # M10: Kalem Update Test .1 → .2 over a local update server (~1 h; see kalem-verify)
scripts/run-win.sh --stop                    # stop the dev copy
```

## Layout

| Path | What |
|---|---|
| `../playwright.config.ts` | Chromium only, 1440×900 dark, prebuilt static mock bundles (`vite.e2e-build.config.ts` + `vite preview`; `KALEM_E2E_DEV_SERVER=1` or `--project=perf` for dev servers), `video: 'off'`, `trace: 'off'`, `screenshot: 'only-on-failure'` (`KALEM_E2E_DEBUG=1` for trace + video on failure) |
| `fixtures.ts` | `test`/`expect` with the console guard, IPC-log attachment, and the `mockConfig` option. **Always import from here.** |
| `helpers/ui.ts` | Every selector (data-testids from `src/`, the M2 testid contract in ARCHITECTURE §12) and small actions: `openSample`, `openScene`, `createScene`, `pointerDrag`, `childTitles`; M2: `showView`, `openBoard`, `cardTitles`, `cardDrag`, `openCardMenu` |
| `helpers/ipc.ts` | `waitForIpc` (successful calls only, unless `allowError`), `ipcMark`, `ipcCalls`, `appCalls` (no plugin calls), `callsSince`, `diffLines` (LCS line diff), `nodeIn`, `mock.*` (busy, busyRead, conflictNext, failNext, dialog, externalEdit, externalMetaEdit, externalCollectionsEdit, externalRemove, externalProjectChange, disk, tree, projectId, advanceClock, window, windowCalls, setWindow, store) |
| `helpers/frameStrip.ts` | Captures N frames during a transition and tiles them into one PNG under `test-results/` |
| `meta/` | Proves the harness: the guard fails on console.error, pageerror, unhandled rejection, failed request and a handled IPC rejection; `forbidOnly` and no server reuse are on; the mock implements every command and event |
| `app/flows.spec.ts` | Open, create a project, create a scene, type, autosave timing, scene switching, external edits, drag and Alt+↑/↓ reorder, trash/restore, rename, Ctrl+\\, Busy → "Not saved", Conflict toast, error toast |
| `app/{live,focus,status,targets,settings,fonts}.spec.ts` | M1b: live styling, focus mode, status/label, counts and targets, Settings (theme, language, keyboard, axe), bundled fonts. See the kalem-verify skill for the DoD mapping |
| `app/{corkboard,outliner,inspector,collections,views}.spec.ts` | M2: the corkboard (incl. the exit test: a corkboard reorder = the binder reorder), the outliner, the Inspector, collections and view switching. See the kalem-verify skill for the DoD mapping |
| `app/visual.spec.ts` | `toHaveScreenshot` baselines (M1 views; M2 corkboard dark/light, outliner, inspector, collections, collection editor), axe on every view in both themes, frame strips (Contents fold/unfold, focus enter/exit, card settle, view switch) and reduced motion |
| `review/shots.spec.ts` | Key views 01–22 (M1 views; M2 corkboard dark/light/Indonesian, outliner, inspector, collections, smart editor, card menu) as PNGs for the `kalem-design-review` skill. Own project, `--project=review` |
| `perf/keystroke.spec.ts` | keydown → frame on the 60 KB EN+ID scene (p50 and slow-key rates, ARCHITECTURE §14 #24), through the app's own probe (`src/lib/editor/perf.ts`) |
| `perf/board.spec.ts` | M2: Ctrl+2 → all 200 cards of a part visible within 500 ms (seed `board`) |
| `app/{revision,research,clips}.spec.ts` | M6b: revision marks in the page (colours = tokens, the mention rule, local colouring, focus mode), when marks are fetched, the margin header and the revision menu; the Research section, adding files, the pdf.js viewer, pictures, notes and clip notes; the clip sheet (every failure, the offline fallback, paste and drop of an address). Seeds `revised`, `research`, `perf-revised`; fixtures in `fixtures/research/` (`scripts/make-test-pdfs.ts`, `scripts/make-test-images.ts`) |
| `app/{plan,plan-walk,family}.spec.ts` | M7b: the Plan view (opening and moving, steps 1-7, the progress table written out by hand, the Snowflake exit test `plan-walk` with its IPC oracle and the no-new-key disk check), the family panel (from a name, culture rules, from an entry, relations stay true), each also in Indonesian and under axe. Seeds `plan`, `plan-empty`, `mockup`; helpers `helpers/plan.ts`, `helpers/family.ts` |
| `app/{codex,mentions}.spec.ts` (M7b blocks) | Lore: Contents group and filter, the lore desk, linking on and off (`link: false`), create from a selection as Lore. Seed `lore` (aliases "paper lanterns" linked, "last ferry" unlinked), `helpers/resources.ts` reads the shipped sheets |
| `ai/{settings-ai,chatgpt,memory,keep-fresh,a11y,visual,shots,flavour}.spec.ts` + `app/noai.spec.ts` | M9a: the AI flavour (project `ai`, seed `ai-memory`; mock in `src/dev/mock-ai.ts`, controls in `helpers/ai.ts`, screens in `helpers/aiViews.ts`) and the plain flavour's proof that it has none |
| `ai/{quiet,panel,running,continuity,feedback,edit,synopsis,ask,codex-suggest,undo,compile-ai,failures-m9b}.spec.ts` | M9b: the assist tasks (model chosen before start-up: `helpers/aiTasks.ts` › `openWithModel`; `ai(page).hold('task')`; the panel's views in `helpers/aiViews.ts` › `showPanelView`; rules ported from Rust in `src/dev/mock-ai-{tasks,run,context}.ts`); `app/noai.spec.ts` + seed `tagged`: AI marks are plain comments in the plain flavour |
| `perf/{plan,keystroke}.spec.ts` (M7b blocks) | the Plan at scale on `plot-series` (step 7 first paint, step 6 scroll, typing) and the 60 KB scene with 100 lore entries (`perf-lore`) |
| `real/` | Plain-JS smoke for Windows `node.exe` over CDP, plus `run-smoke.sh`, which installs `C:\Users\<you>\kalem-dev\e2e-runner` |
| `__screenshots__/` | Baselines. They're rendered with WSL's Linux fonts, so re-baseline after a UI change or on another machine |

## The console guard

Every test fails on `console.error`, `pageerror`, an unhandled rejection, a failed request, an HTTP status ≥ 400 (`/favicon.ico` is ignored), **any IPC command that rejected** in `window.__kalemIpcLog` (the app catches those and only warns + toasts) and **any error toast** still visible at the end.
- `guard.allow(/regex/)` accepts a known one inside one test by its text, for example a failure the test injects on purpose.
- A `console.warn` alone is not checked; the rejected command behind it is.

On any failure the fixture:
- attaches `ipc-log.json` (the full `window.__kalemIpcLog`);
- prints the last 15 IPC entries;
- keeps the video and the trace.

## The mock backend (`src/dev/`)

`mock-backend.ts` is a pure in-memory implementation of every command in `src/lib/ipc/contract.md` (M1a, M1b, M2 collections and fields). `mock-yaml.ts` (a YAML subset), `mock-fields.ts` and `mock-collections.ts` hold the M2 reading, writing and smart-matching rules; Vitest runs every case of `src-tauri/tests/fixtures/contract/collections.json` against them, as Rust does. It has the same error kinds, blake3-like body hashes (FNV-1a stand-in), filename rules and trash semantics. `mock-ipc.ts` installs it with `mockIPC` and stubs the plugin commands (dialog, store, window, window-state). It is covered by Vitest (`mock-backend.test.ts`) and by `e2e/meta/mock-ipc.spec.ts`.

The seed sample project is "Kapal Lentera · The Lantern Ferry", in English and Indonesian. Its ids are deterministic. Choose the seed in either of two ways:
- per spec: `test.use({ mockConfig: { seed: 'empty' | 'sample' | 'perf' | 'board' | 'contract', latencyMs } })`;
- by URL: `?seed=perf&latency=50`.

`board` adds a part of 10 chapters × 20 scenes to the sample; `contract` puts the `collections.json` fixture project first in Recent. The M2 sample has synopses, POVs, keywords, a VN scene ("Kai Returns"), plotlines, the fields `mood`/`tension`/`revised_on`, and two collections (manual "Needs revision", smart "Scenes with Kai").

Controls on `window.__kalemMock`:

| Call | Effect |
|---|---|
| `busy(n)` | the next n `doc_write` calls return `busy` |
| `conflictNext()` | the next `doc_write` returns `conflict` and saves theirs under `.kalem/conflicts/` |
| `failNext(cmd, kind, msg)` | the next call of `cmd` rejects with that `IpcError` |
| `latency(ms)` | delays every command |
| `dialog(path\|null)` | sets the result of the next folder dialog (`null` = cancelled) |
| `confirm(bool)` | answers ask/confirm dialogs |
| `externalEdit(id, body)` | changes a file "on disk" and emits `doc_modified` |
| `externalMetaEdit(id, patch)` | frontmatter only (title, status, label, synopsis, keywords, target, type, meta): `doc_modified`, then `tree_changed` when a tree value changed |
| `externalCollectionsEdit(list \| yaml \| null)` | `collections.yaml` changed on disk (unreadable text lists `[]`; null deletes it): emits `COLLECTIONS_CHANGED` |
| `externalRemove(id)` | emits `doc_removed` + `tree_changed` |
| `externalAdd(parent, title)` | emits `tree_changed` |
| `backend.externalProjectChange(patch)` | emits `PROJECT_RELOADED` |
| `disk()` | the open project as `{ path: file text }`, with frontmatter, `_folder.yaml` and conflicts |
| `findId(title)` | looks up a node id by title |
| `reset(config)` | starts over |
| `revisions()` · `externalRound(n, baselines\|null, started?)` | M6b: the rounds on the mock disk; another device put round `n` on disk (or removed it): `REVISIONS_CHANGED` after 300 ms |
| `revisionMarksCalls()` · `holdRevisionMarks()` / `releaseRevisionMarks()` | every `revision_marks` call (`{id, body, at}`); hold their answers (computed from the body sent) until released |
| `research()` · `externalResearch(path, {b64\|text\|bytes}\|null)` | the listing; another program added/changed/removed `research/<path>` (`bytes`: a stand-in of that size, e.g. 21 MB) → `RESEARCH_CHANGED` |
| `hostResearchFile(absPath, {b64\|text\|bytes\|dir})` | a file on the host for `research_import` (the Add files… dialog's pick; `dialog([paths])` answers a multiple dialog) |
| `webPage(url, page)` · `webClips()` · `holdClip()` / `releaseClip()` | the table `web_clip` answers from (an address not in it is `offline`); every call; hold the answers (`web_clip_cancel` ends a held one at once) |

### Mutation switches (`e2e/vite.e2e.config.ts`)

`KALEM_MUTATE=<name> bun run e2e <spec> -g <test>` adds one deliberate bug to the served app, so a spec can be seen to fail without editing `src/`: `static-pdfjs` (Write.svelte imports pdf.js: research.spec "is lazy"), `spine-no-research` (the Contents tracker forgets the Research heading: spine.spec "Research tile is marked"), `clip-cancel-noop` (the clip store never calls `web_clip_cancel`: clips.spec "Cancel sends"). Without the variable nothing changes. M9a (the AI flavour, `--project=ai`): `ai-key-echo` (settings-ai "a typed key goes to ai_key_set once…"), `ai-failure-generic` (settings-ai "every failure kind shows its own sentence"), `ai-consent-bypass` (memory "consent"), `ai-progress-stuck` (memory "runs 0 → 1 → done", visual "fills in steps"), `ai-fresh-no-reset` (keep-fresh "a key press 30 s in…" and "never while the writer is typing").

## Keystroke latency

The `perf` project runs Chromium with `--disable-gpu-vsync --disable-frame-rate-limit`. With vsync on, headless Chromium holds rAF to a 60 Hz tick, so keydown → next frame measures up to 16.7 ms of waiting rather than work, and p95 lands at about 16 ms whatever the editor does. With vsync off the number is the real input → paint cost, which typically comes out at p95 3–5 ms on this machine, so the `< 16 ms` assertion is meaningful and stable.

The probe stops its clock in the first task after the next rAF (a `MessageChannel` message), because rAF callbacks run before style, layout and paint. The real smoke measures WebView2 the same way. WebKitGTK still needs the manual overlay reading (Ctrl+Alt+P) for M1a #11.

## Real-app smoke (`real/smoke.mjs`)

1. Connects to `http://127.0.0.1:9222` from Windows.
2. Creates a temp project in `%TEMP%` through raw IPC, because the native folder dialog can't be driven over CDP.
3. Reloads the page, opens the project from Recent, clicks "New scene" and types.
4. Checks the `.md` file **on disk**: the text arrives, and the frontmatter bytes are unchanged.
5. Checks that the IPC log has a `doc_write`.
6. Real backend checks:
   - an external edit to the clean doc reloads it (real watcher);
   - Alt+↑ changes exactly one line of `_folder.yaml`;
   - trash and restore move the file;
   - a file held open by PowerShell with `FileShare.None` shows "Not saved", every `doc_write` returns `busy` and none rejects, and it saves once released;
   - keydown → frame on a 60 KB scene in WebView2 (vsync on: p95 must stay under two frames);
   - M2: a corkboard drag changes one `order:` line of `_folder.yaml`, and the binder's Alt+↓ / Alt+↑ give back the original / the dragged bytes exactly; a synopsis typed on a card adds or changes one `synopsis:` line only; a smart collection "status: draft" writes one `collections.yaml` line and its board lists exactly the draft scenes (`smoke-corkboard.png`).
7. Checks that there are no console errors, no `[kalem]` warnings, no rejected IPC command and no error toast.
8. Types, then closes the window at once: the text must reach the disk (flush on close) and `kalem.exe` must exit. Skip this with `--no-close`.

In release builds, `window.__kalemIpcLog` is off. The smoke rebuilds the IPC log from the `http://ipc.localhost/<cmd>` requests instead, and it fails on Tauri's "IPC custom protocol failed" fallback warning, which usually means CSP.

Artifacts (`report.json`, the screenshot) are copied to `test-results/real-smoke/`, which is emptied first. A CDP connect failure still writes `report.json` with `"ok": false`.

The dev copy runs with `KALEM_PROFILE=dev` (set by `scripts/run-win.sh`): its own Recent list, window state and WebView2 data, and no single-instance hand-off, so an installed Kalem neither swallows it nor collects smoke projects in its Recent list.
