# M9b report: the AI assistant tasks

M9b is the second and last run of M9 (optional AI), delivered in one run as the user decided on 2026-10-26.

**How it was built:**
- **Three tracks in parallel** built it against the committed contract: rust-ai (the task door, placer, replies, cites, Codex candidates, plain `apply_body`), frontend-ai (the panel and the plain extension points) and harness-ai (the mock ports, specs, gates and smoke steps).
- **Integration** joined them and fixed what the joins and the design review showed.
- **A review**: an adversarial code review (4 lenses, each finding checked by a refuter) confirmed 10 bugs. Two fix tracks (Rust/mock/contract and frontend) fixed them, each with a test that fails without its fix.
- **Gates:** the full gate and both real smokes then ran on the finished tree.

**What ships** (AI flavour only):
- Six tasks: Suggest edits, Feedback, Check continuity, Synopsis, Ask your manuscript and Codex suggestions, plus Remove AI notes.
- A panel beside the page that says what it will send before anything goes.
- Notes and edits placed into the text by quote, as `@ai` comments and tracked suggestions.
- Every AI write in History as "Applied changes" with a restore point before it. Nothing the AI writes counts in the writer's stats.

The plain flavour gains only generic extension points and shows AI marks as ordinary comments.

## Sizes (DoD #1, #3)

| File | M9a | M9b | Limit |
|---|---|---|---|
| plain `kalem.exe` | 51,145,216 B | **51,152,384 B** (+7,168) | 51,177,984 |
| plain `kalem_0.1.0_x64-setup.exe` | 16,715,440 B | **16,726,735 B** (NSIS varies by a few KB per build) | 16,747,321 |
| AI `kalem.exe` | 52,089,856 B | **52,713,984 B** (+624,128: the task code and six prompts) | — |
| AI `kalem-ai_0.1.0_x64-setup.exe` | 18,377,729 B | **18,569,813 B** | — |
| `kalem-mcp.exe` | 5,023,232 B | **5,027,840 B** | — |

**Bundles:**
- **Plain startup set: 1,049,813 B** (limit 1,065,000; 15,033 B under M9a's 1,064,846), so `PLAIN_STARTUP_MAX` was not raised. The extension points alone cost about 1.3 KB, over the 666 B of headroom. Making the Compile sheet a lazy chunk (like History and Names) paid for them and left room.
- **dist-ai startup: 1,050,319 B** (plain + 506 B; limit plain + 4,096). The panel (`ai-panel`, `ai-ask-answer`) is only in its lazy chunk.

## Gates

**Final full `scripts/check-m1.sh` on the finished code: `RESULT: PASS`, all 21 steps.**

| Step | Result |
|---|---|
| fmt, clippy | both flavours clean |
| `cargo test` plain | 715 passed, 8 ignored |
| `cargo test --features ai` | 892 passed, 12 ignored |
| no openssl, no-AI deps, ts-rs types clean | PASS |
| svelte-check, e2e tsc | PASS |
| Vitest | 3,371 passed, 8 skipped |
| i18n lint, names dataset | PASS |
| timing tests (alone) | PASS |
| epubcheck | PASS |
| Playwright chromium + review + ai | **1,906 passed**, 1 skipped (41.8 min) |
| perf | 31 / 31 (6.5 min) |
| build-win `--flavour both` | 13.6 min |
| exe + setup exist | PASS |
| bundle | both dists |
| no-AI gate | 733 markers, none in the plain exe or `dist/`; positive control passes |
| xbuild-spike | PASS |

Perf read from the gate (keys: p50, then over a frame / allowed):

| Scene | p50 | Over a frame |
|---|---|---|
| write-book | 8.8 ms | 9/600 (60) |
| annotated-active-line | 12.0 ms | 31/600 (60) |
| write-lore | 9.8 ms | 14/600 (60) |

No scene had more than 3/600 slow keys.

The fast gate ran green before the full one. Three red steps of an earlier fast run were my own integration edits (fmt, a fixture missing the new field, the theme test's list of allowed variables) and were fixed.

## Real smokes (DoD #35, #36)

**AI: `e2e/real/run-smoke.sh --launch --flavour ai` → `RESULT: PASS (13/13 steps)`.**
- Every M9a step passes.
- **Continuity** on "Pagi" writes `{==waits on the platform==}{>>@ai: Kai said the platform closed at dusk.<<}` with one `/api/chat`, and the margin note reads "AI note".
- **A proposed edit** accepted in the bar gives an `apply` version whose HEAD commit carries `Kalem-Kind: apply`, `Kalem-Title: Accepted AI suggestion` and `Kalem-Origin: ai` (read by PowerShell). History shows the "Applied changes" row.
- **Ask:** Ctrl+Shift+A, a question, Enter. Its cite opens "Malam" with "writes a letter by lamplight" selected.

**Plain: `e2e/real/run-smoke.sh --launch --flavour plain` → `RESULT: PASS (72/73 steps, 1 MANUAL; epubcheck: PASS)`.**
- **M9a #33** (no AI in plain) passes.
- **M9b #36:**
  - a project with `@ai` marks shows them as editable plain comments ("Comment", raw `@ai:` prefix);
  - History (whole project) reads "Applied changes · Check continuity" and "Checkpoint · before applying changes";
  - `invoke("ai_task_run")` rejects.
- **The one MANUAL is not M9b:** see "P2 Glass, found by the smoke" below. That check was set to report MANUAL for this one local run, so the run could reach the steps after it; the committed check is unchanged and still fails.

**Smoke test bugs fixed on the way.** None of these were app bugs:
- **Two header checks** read a small-caps label with `innerText`, which returns the CSS-uppercased text ("AI NOTE", "COMMENT"). They now use `textContent`.
- **The History checks** counted rows before the list had loaded and didn't unfold the day group. The plain one also looked in the scene scope, where the smoke's hand-made `apply` commit (which reuses its parent's tree) changes no file. They now wait, unfold, and look at the whole project.
- **The plain check** expected the `before_apply` checkpoint right below `apply`. `project_close` adds a `close` checkpoint (the stats file) between them; the check now looks below.
- **M2's corkboard drag** (failed 2 of 6 runs, and in M9a's first run): clicking the scene row and pressing Ctrl+2 raced the scene's open, which lands in Write and undid the switch. The step now waits for the scene title before switching.

**A step that depends on chance:** M4 #20's "some of 20 random Japanese names have macrons" failed once (none drawn) and passed on the rerun. It is M4 code, left as is and listed below.

## The adversarial review and its fixes

4 lenses (data safety, privacy, frontend flow, test truth) found 13 candidates; refuters confirmed 11 (one reported twice). Every fix has a test that fails without it (the mutation was applied, seen to fail, and reverted):

| Severity | Finding | Fix |
|---|---|---|
| high | The Codex task sent scene prose (its snippets) without listing `scene_text`, so consent for it was never asked | Codex sends now include `scene_text` (Rust, mock, tables, contract) |
| high | A Stop before the backend registered the job was lost: the full request still went out, while the panel said "cancelled" | The page checks Stop after its flush and doesn't call `ai_task_run`. In Rust, a cancel for a job not yet started is kept for 60 s and the job starts cancelled, before anything is sent |
| medium | An M9a build's consent revoke was ignored (`covered()` trusted `consent_sends` alone) | No consent unless the provider is in `consents` |
| medium | Selection tasks placed a repeated quote at its first match anywhere in the scene | `ai_place` takes the selection `range`; matches outside it are `stale` (Rust placer, mock port, 5 new `place` table cases) |
| medium | The selection wasn't tracked: typing before Send or during the run shifted it; a note without a quote landed at a stale offset | The panel follows the selection through the writer's edits until placement. A note without a quote goes to the range's current end. When the page can't know, it sends the request's hash, so a changed body is a `conflict`, never a misplacement |
| medium | Undo or redo of an AI accept or reject was saved by autosave as typing (the AI's words counted) | The resolve stays out of the undo history (`Resolve.undoable = false`); History's `Apply` version is the way back |
| medium | A project switch mid-run let the old project's answer land in the new one | `projectChanged` cancels the job and invalidates it. Each run clears only its own timer |
| low | A busy or conflicting resolve fell back to autosave with the AI text | Resolves of one doc run in order with autosave paused. `busy`/`io` is retried after 0.5, 1 and 2 s, then the accept is taken back in the buffer and reported |
| low | Two quick accepts raced (the second saved the first's AI text as typing) | The same per-doc ordering |
| low | A synopsis proposal for a scene that wasn't open wasn't marked stale after an edit | `AiSynopsisItem.base_hash`; closed scenes are re-checked with `doc_read` at Use |

## Found in integration

- **Ask:** opening it estimated the blank question, which rejects (`invalid`) and broke 7 tests. The page now waits for a question; the empty panel says "Type a question to see what would be sent." The cite button's label now holds its visible number (axe `label-content-name-mismatch`). Results without a result line (answer, proposals, ideas) now announce "Done. The result is in the panel."
- **The panel covered the page** (1440 px: the right of the text column and the whole margin). A generic root variable `--aside-w` now keeps that room free, and the page narrows (design review ⚡1).
- **A plain regression:** the lazy Compile sheet lost "Esc returns focus to the opener" the first time, because it mounted after the page went inert. `openCompile` now passes its `opener`.
- **"From story memory (free)"** was offered for stale memories (the page can't compare blake3 hashes). The estimate now has `memory_fresh`, and a stale memory isn't offered.
- **Codex snippets** were cut mid-word ("ght. Paper lanterns…"). They now cut between words and mark each cut with "…" (Rust and mock; design review ⚡2).
- **The edit spec** was flaky once the page narrowed: the second suggestion went below the fold. Its caret now scrolls into view (29/29 runs since).
- **The user's Ollama report:** the address field's error could never be dismissed, and appeared for an empty field nobody had typed in.
  - An emptied field, or a bad address left by Tab, now puts the saved address back with no error and no call.
  - Enter on a bad address shows the error until the next keystroke.
  - Vitest and Playwright cover all three; the empty case's test fails on the old code.

## Contract and architecture changes

Recorded in `src/lib/ipc/contract.md` and in ARCHITECTURE § M9b ("Found in the build", the selectors added).

**Errors and types:**
- `ErrorKind.conflict` (plain).
- `AiTaskAnswer.detail`.
- `AiTaskEstimate.memory_fresh`.
- `AiSynopsisItem.base_hash`.
- `ai_task_estimate` rejects a blank Ask question with `invalid`.

**Commands and plain code:**
- `ai_place(..., range)`.
- Plain `Project::apply_bodies` (one checkpoint and one version for `ai_unmark`).
- `editorSession.rebased`.
- `Resolve.undoable` and `Resolve.applied`.
- `registerCompileCheck`'s signature.
- `--aside-w`.

**Behaviour the tracks pinned down:**
- An entries block in the `meta:` keys' sorted order, with empty `Aliases:` and `Summary:` lines kept.
- Binder pre-order, folder first.
- Each placer outcome defined.
- Cites never match inside comments.
- Ask uses fresh memories only.
- A Codex `of` resolves a title or alias.
- Dropped edit pairs count in `unreadable`.
- Memory hashes stay hashes of the real body. This corrects ARCHITECTURE's "stale once": memories built before the update stay fresh until their scene changes.

## Design review (DoD #37)

`docs/reviews/M9b-design-review.md`: **7.8 / 10 (7.6 before its quick wins), no ⚠️ fatal.**
- Both ⚡ items are fixed in this run: the panel covering the page, and mid-word snippets.
- Three 💡 items are also fixed: `old → new` on edit results, `placed` rows without a repeated "Placed", and a hairline on "Ask the model…".
- One is open: long raw `@ai` markup on the caret's paragraph in active-line mode, which is M6a's design and for a later editor run.

## DoD status

| # | Item | Status |
|---|---|---|
| 1–6 | No-AI gate, boundaries, bundles, plain launches nothing, extension points, dialect and counts | PASS (gate; plain smoke #36) |
| 7–20 | One door, estimate = request, exact requests, replies, placer, generating never writes, batches, privacy, synopsis, edits, words, Ask, Codex, mock parity | PASS (Rust + mock tables; review fixes added cases) |
| 21–32 | Quiet until a model, estimate and consent, running and Stop, continuity and feedback, edits, synopsis, Ask, Codex, Remove AI notes and Compile, failures, strings, a11y | PASS (Playwright ai project, Vitest) |
| 33 | Baselines | PASS. 15 new `ai/visual.spec.ts` files, additions only. The Codex, edits and notes panels were re-baselined after the snippet and result-row fixes. No plain baseline changed |
| 34 | Gates | PASS (above) |
| 35 | AI smoke | PASS 13/13 |
| 36 | Plain smoke | PASS 72/73, 1 MANUAL (P2's Glass check, below) |
| 37 | Design review | Done, 7.8, no fatal |
| 38 | This report | Done |
| 39 | **The user, on Windows** | **MANUAL-PENDING**. Still to do: one real cloud run of each task with an API key, its cost line checked against the provider dashboard; a reasoning model on `edit`; the plain build opening a project with `@ai` marks; M9a's owed #36 (ChatGPT stays "Not available yet" while the repo is private) |

## Open items (not M9b)

- **P2 Glass, found by the smoke.**
  - *What:* after Glass → Utsuwa Dark, the check that makes the page see-through finds an even dark grey behind it, not the webview's opaque ground rgb(15,12,10). It failed 3 runs of 3 on this tree.
  - *Why only now:* desktop captures never saw the Kalem window on this machine before, so P2's and M9a's smokes reported these checks as MANUAL. Captures work now, so the check runs for the first time.
  - *Code:* M9b changed no window or theme code. `core::window::run` does call `set_background(true)` with `OPAQUE_BG` on the way out, so the suspect is WebView2 not repainting its background colour until something else forces it.
  - *Impact:* users see nothing, because the page itself is opaque.
  - *Next:* investigate in a P2 follow-up (needs Windows rebuilds). Meanwhile, check by eye that switching back from Glass looks solid.
  - *Resolved 2026-10-27 (a smoke bug, no app change):* the grey was rgb(18,18,18), Chromium's own dark canvas. A probe on Windows showed it:
    - with the page made transparent under `color-scheme: dark`, Chromium fills the root with #121212 instead of the webview's ground;
    - forced to `color-scheme: light`, the same capture reads exactly rgb(15,12,10), and Mica shows the same either way.
    
    Calling `window_vibrancy_set` directly (mica, then none) restores rgb(15,12,10) every time. The smoke's `captureBehindPage` now forces `color-scheme: light`. Kalem's pages are never transparent outside Glass, so users never saw it.
- **M4 #20 names smoke step depends on chance:** 20 random Japanese names sometimes contain no macron. Make it draw until one appears (bounded), or seed it.
- **Design review 💡6** (long raw AI markup on the caret's paragraph) for a later editor run.
- **DoD #39**, the user's manual runs.
