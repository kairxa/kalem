# Decision record: frontend, Playwright, and build-tooling quirks

## Context

Extracted during the `#36` comment-ban audit across `src/`, `e2e/`, `scripts/`, and root build/test configs. These notes preserve non-obvious browser-engine, Svelte 5, CodeMirror 6, Tauri, Playwright, and CI gate traps.

## Browser, WebKitGTK, and DOM quirks

- **WebKitGTK textarea autosizing** (`src/lib/actions/autosize.ts`, `src/lib/components/plan/PlanField.svelte`): WebKitGTK lacks CSS `field-sizing: content`. `autosize` observes width-only `ResizeObserver` changes and defers refitting to the next `requestAnimationFrame` (mutating height inside the observer causes a `ResizeObserver` loop) so textareas fitted while narrow shrink cleanly when unfolded.
- **WebKitGTK `content-visibility` painting bug** (`src/lib/components/binder/Binder.svelte`): `html[data-platform='linux'][data-engine='webkit'] .chunk` forces `content-visibility: visible` because WebKitGTK can stop painting and hit-testing visible `content-visibility: auto` chunks after a tree update.
- **WebKit `performance.measure` options** (`src/lib/editor/perf.ts`): Older WebKit builds throw on the options-object overload of `performance.measure`, so calls stay wrapped in `try/catch`.
- **Chromium `FormatBubble` selection collapse** (`src/lib/components/format/FormatBubble.svelte`): Keyboard-triggered format commands call `document.getSelection()?.removeAllRanges()` before running the command and restoring editor focus; otherwise Chrome fires a late `selectionchange` on the redrawn line and collapses the selection to a bare caret.
- **Glass `backdrop-filter` sheet portal** (`src/lib/components/ui/sheet.ts`): Sheets opened from inside Settings must portal to `<body>` because Settings' Glass `backdrop-filter` creates a containing block that traps and scrolls `position: fixed` children.
- **Margin `ResizeObserver` and `ContextSynopsis` unfold** (`src/lib/components/margin/MarginNotes.svelte`, `src/lib/components/plot/ContextSynopsis.svelte`): Margin `min-height` updates defer to `requestAnimationFrame` to avoid `ResizeObserver` loop errors. `ContextSynopsis` runs `fitNow` synchronously on mount ahead of `use:autosize`'s rAF because the unfold transition measures initial height at mount.
- **Popover top-layer fallback** (`src/lib/components/ui/Select.svelte`, `src/lib/components/settings/FontPicker.svelte`): `showPopover()` stays wrapped in `try/catch` to fall back to `position: fixed` when the Popover API is unavailable.
- **Office vs browser clipboard paste** (`src/lib/editor/insertImage.ts`): Office suites (Excel, OneNote, LibreOffice, and some Word builds) place a bitmap screenshot alongside `text/plain` when copying text, so plain text wins unless the clipboard contains only an image or browser HTML containing only an `<img>` ("Copy image").

## Svelte 5, CodeMirror 6, and Tauri web quirks

- **Svelte 5 lifecycle constraints**:
  - `src/lib/components/binder/chunks.ts`: Sticky row groups keep rows in their existing `{#each}` bucket because moving a keyed row between two `{#each}` blocks destroys and recreates it, dropping active rename focus.
  - `src/lib/components/codex/CodexCard.svelte`: Caches the last non-null `{ entry, mention }` because Svelte 5 can re-read deriveds once more while tearing down a hiding `{#if}` branch.
  - `src/lib/components/margin/MarginNote.svelte`: `focusout` defers `hot(false, 'focus')` via `queueMicrotask` because removing a focused note fires `focusout` synchronously during Svelte effect teardown, where reactive writes throw.
  - `src/lib/components/settings/SettingsSheet.svelte`: Lazy-chunk failures toast from `$effect` rather than `{:catch}` to avoid Svelte 5 `state_unsafe_mutation` during render.
- **CodeMirror 6 invariants**:
  - `src/views/Write.svelte`: `.scroller` sets `overflow-anchor: none` so browser scroll anchoring does not fight CodeMirror's own scroll anchor.
  - `src/lib/editor/extensions/live.ts`: ViewPlugin `Decoration.replace` throws if a range crosses a line break, so `hide()` requires `lineOf(from) === lineOf(to)`.
  - `src/lib/editor/extensions/paragraphs.ts`: `crossVertically` re-aims `ArrowDown`/`ArrowUp` across atomic paragraph separators because CM6 probes half a line past the caret and snaps to column 0 in the gap.
  - `src/lib/editor/extensions/images.ts`: Custom vertical arrow handling is needed because CM6 skips block widgets in active-line mode; `.cm-content .cm-image-input:focus::selection` overrides CM6's forced system `Highlight` blue; a `mousedown` listener deselects an image when clicking text at the existing caret position because CM6 emits no transaction for a same-position click.
  - `src/lib/editor/dialect/state.ts`: `dialectFull` falls back to a full `proseParser.parse` when CM6's incremental parser is incomplete (it stops ~100,000 chars past the viewport, missing end-of-scene footnote definitions).
  - `src/lib/components/margin/MarginNotes.svelte`: `MutationObserver` (`relight`) re-applies `.hot` on lit anchors because CM6 resets mark attributes on later updates and Svelte resets element classes.
  - `src/lib/components/notes/editing.ts` and `src/lib/components/format/SuggestionBar.svelte`: Never dispatch to CM6 synchronously inside a `ViewUpdate` listener (defer with `queueMicrotask`), and read DOM coordinates only inside `requestMeasure`, never inside a Svelte `$effect`.
  - `src/lib/editor/setup.ts`: Pure CRLF documents configure `EditorState.lineSeparator.of('\r\n')` and must be read back with `state.sliceDoc()`, never `doc.toString()`, which always joins with `\n` and turns the first edit into a whole-file diff.
  - `src/lib/test/resize-observer.ts`: The jsdom `ResizeObserver` stub is intentionally kept out of `src/lib/test/dom.ts` because CodeMirror changes its viewport measurement strategy whenever `ResizeObserver` exists.
- **Tauri, accessibility, and bundling**:
  - `src/lib/stores/backend.ts`: Window close calls `win.destroy()`, never `win.close()`, because `close()` re-fires `onCloseRequested` in a loop.
  - `src/lib/help/highlight.ts`: `waitForGone` waits for the closing Settings sheet to unmount before focusing the "Show me" target so the sheet's focus restoration does not overwrite the highlight focus.
  - `src/lib/stores/project.svelte.ts`: Welcome's slow-open `aria-live` region mounts empty and populates after `ANNOUNCE_AFTER_MS` because screen readers ignore live regions that mount already populated.
  - `src/lib/platform-mac.ts`: Must keep zero imports so Vite keeps `platform.ts` in the entry chunk rather than splitting it into a shared chunk.

## Build, gate, and Playwright tooling quirks

- **Windows Rust `--lib` test manifest** (`scripts/test-windows-disk.py`): Cargo's `--lib` test binary does not inherit Tauri's application manifest, causing `0xC0000139` on `TaskDialogIndirect` unless a side-by-side Common Controls v6 `.exe.manifest` sits beside the test executable.
- **macOS bash 3.2 `set -u` empty arrays** (`scripts/build-mac.sh`): Stock macOS `/bin/bash` 3.2 treats `"${empty[@]}"` as unbound under `set -u`, requiring `${arr[@]+"${arr[@]}"}`.
- **Vite dual-server `optimizeDeps` cache** (`e2e/vite.e2e.config.ts`, `vite.config.ts`): Plain and `KALEM_AI=1` Vite dev servers must use separate `cacheDir` paths or they invalidate each other's pre-bundled deps mid-run (504 `"Outdated Optimize Dep"`). `pdfjs-dist` is listed in `optimizeDeps.include` so dynamic imports do not trigger mid-session 504s.
- **Playwright `/dev/shm` and trace I/O** (`playwright.config.ts`, `e2e/meta/shm.spec.ts`, `e2e/meta/baselines.spec.ts`): Do not pass `--disable-dev-shm-usage`, which moves Chromium shared memory onto ext4 `/tmp` where disk stalls freeze all workers. `baselines.spec.ts` sets file-scoped `trace: 'off'` because base64 PNG transfers write ~120 MB per guard into traces and stall sibling workers.
- **Playwright `PlotGrid` pointer-event window** (`e2e/helpers/plot.ts`): After programmatic scroll or focus, `PlotGrid` sets `.scrolling` and blocks pointer events for 120 ms; under `motion: 'off'`, helpers wait for `.scrolling` to clear so clicks do not retry-scroll the grid.
- **Gate invariants** (`scripts/gate.sh`, `scripts/check-android.sh`, `scripts/check-bundle.ts`, `scripts/check-noai.ts`, `e2e/real/staging-profile-cleanup.mjs`):
  - `cargo test (sync)` in `scripts/gate.sh` stays module-filtered because an unfiltered `--features sync` run triggers `ts-rs` export tests and rewrites `src/lib/ipc/types/` outside the types-check window.
  - The gate `flock` lives in `--git-common-dir` so linked git worktrees serialize rather than racing on `target/` or skewing timing budgets.
  - Parallel remote GCP e2e is off in `--release` so `scp`/`tar`/`gcloud` cannot trip `real_disk_timing`'s load (`<= 1.50`) and PSI I/O (`<= 0.25%`) guards.
  - `scripts/check-android.sh` invokes the cached Gradle binary directly rather than `./gradlew` so offline gates never hit the network.
  - `scripts/check-bundle.ts` keeps the closing `>` in `history-view">` because `App.svelte`'s focus selector `[data-testid="history-view"]` lives in the entry chunk.
  - `scripts/check-noai.ts` uses `EXE_SUBSTRING` and an 8-byte `TEXT_RUN` pointer-data rule because the Linux linker packs adjacent Rust string literals tightly in `.rodata`.
  - `e2e/real/staging-profile-cleanup.mjs` deletes Windows keyring generic targets formatted as `<user>.<service>` and retries directory removal on `EBUSY`/`EPERM` while WebView2 helper processes finish exiting.
