# M5b design review (Utsuwa)

Method: `.claude/skills/kalem-design-review/SKILL.md` (the Huashu critique rubric), checked against `design-demos/direction-approved.md`, `design-demos/3-designer.html` and the baselines.

The scope is what M5b ships (ARCHITECTURE §12 M5b #5–#9, #14, #22, #23–#26, #29):
- the image as a plate in the column, with its caption, in active-line and never mode;
- the missing-image placeholder and the caption input;
- the Import sheet: form, progress and report;
- the confirm sheet for Delete permanently / Empty trash;
- the trash row menu;
- the M5a polish items: the "not installed" mark, the hint under the selection, the opaque bubble, and the Compile sheet fitting at 900 px.

Not defects here: image roles (full page, plates, cover), images inside a paragraph, comments as margin notes (M6), the Compile sheet's native selects (M5a 💡2, P2).

## Screenshots reviewed

I opened and read every image below on 2026-10-23, at 1440×900 in mock mode.

- **Before** (the review project of the integration gate, 818 passed): `test-results/design-review/72-editor-image.png`, `73-editor-image-active.png`, `74-editor-image-never.png`, `75-editor-image-missing.png`, `76-editor-image-caption.png`, `77-import-sheet.png`, `78-import-progress.png`, `79-import-report.png`, `80-confirm-empty-trash.png`, `81-binder-trash-menu.png`, `82-light-editor-image.png`, `83-light-confirm-empty-trash.png`, and the strip `confirm-sheet.png` (8 frames, 25 ms, slowed 4×).
- **After the fixes**, as new baselines whose `-actual` images I read before accepting them:
  - `e2e/__screenshots__/app/visual.spec.ts/editor-image.png` (and `-active`, `-never`, `-missing`, `-light`): no indent after the plate;
  - `editor-image-caption.png`: the warm selection wash;
  - `import-report.png`: the real issue items;
  - `binder-trash-menu.png`: the menu opens upwards at 1440×900;
  - `confirm-empty-trash(-light).png`: "get it back" for one scene.

  I also read the fresh review shots `79` and `81` at the same paths.
- **Real app:** `test-results/real-smoke/smoke-image.png` (a pasted image in WebView2) and `smoke-trash-confirm.png` (the confirm sheet over the real binder), from the final smoke.

## Score

**Total: 7.6 / 10** (good)

| Dimension | Score | Why |
|---|---|---|
| Concept (gate) | 8 | "The book holds its pictures the way it holds its prose." The image is a plate in the text column, with no toolbar or handles, and a small serif italic caption under it. Import and delete are two more sheets of the same vessel. |
| Philosophy alignment | 8 | Hairline edges (`--line-soft`), no chrome on the plate, ink-3 for absence ("Image not found", "Add a caption"). The destructive action is the one shu-outlined button; nothing shouts. |
| Visual hierarchy | 8 | The prose stays first. The plate is as wide as the column, so it reads as part of the page. The import report leads with one serif line of counts, then quiet small-caps groups. |
| Craft quality | 7 (before) → 7.5 | Before the fixes, the trash menu ran off the window, the text after a plate was indented like a continued paragraph, and the caption input used the system blue. All three are fixed. |
| Functionality | 8 | Focus lands on Cancel in the confirm sheet, and the note says whether History keeps a copy. Progress is the akari line plus one sentence, and the report says where it was saved. The image states (loaded, missing, selected, editing) read at a glance. |
| Originality | 6.5 | The plate and the caption are bookish rather than new, and the sheets reuse the Settings/Compile pattern. The idea is carried more than invented. |

## Keep

- **The plate.** It is as wide as the column (680 px; the 1600×900 PNG fills it to ±1 px), with a 1 px `--line-soft` ring and a 2 px radius. It has no shadow and no hover chrome. The caption is centred, serif italic at 0.78 em in ink-2, close under the image (`72`, `82`).
- **Active-line mode** shows the source as one dim monospace line above the plate and leaves the plate where it was (`73`). The markup appears only where the caret is, which is the M1b rule.
- **Never mode selection** is one 2 px akari ring at 3 px offset, the same accent as every focus (`74`).
- **Missing** is a quiet hairline box with "Image not found" and the file name in ink-3, so the gap in the book is visible but not alarming (`75`).
- **The Import sheet** is a sibling of Settings and Compile. It enters from the right over a scrim, with a serif title and a one-sentence promise ("Kalem makes a new project from it and never changes the original."). The two kinds are radios, each with a one-line note, and the title field is pre-filled from the source (`77`). While it runs, the form dims and locks, and progress is the 2 px akari line plus "Reading 2 of 12…" (`78`).
- **The report** puts "7 scenes · 5 folders · 1 image · 1 in the trash" in the serif, then "What didn't come across as it was" in small caps, with each kind and its items on a hairline rule (`79`). The new project is already open behind the sheet.
- **The confirm sheet** lists what goes, each item with its kind's icon, and says plainly that History keeps it. The shu-outlined "Empty trash" sits next to a plain Cancel, and focus starts on Cancel (`80`, `83`). The strip shows a 0.18 s opacity rise with no slide and no flash.

## Fix

### ⚠️ fatal

None.

### ⚡ important (all fixed in this pass)

1. **The trash row menu ran off the window.**
   - **Current:** the last trash row sits about 60 px from the bottom at 1440×900, and its menu opened downwards. "Delete permanently" ended at y≈920. The harness parked its test as `test.fixme` and shot the baseline at 1440×1000.
   - **Problem:** the destructive item, the one this milestone adds, couldn't be reached with the mouse.
   - **Fix (done):** `RowMenu.svelte` measures itself on mount. When it would pass the bottom of the window or of its scroll area, and there is more room above the anchor, it opens upwards (`bottom: calc(100% + 2px)`). The test runs again (`trash.spec.ts` › "the open row menu stays inside the window"; it fails without the flip), and `binder-trash-menu.png` is shot at 1440×900 again (`81` after).
2. **The text after a plate was indented, and the plate sat in a 1 px paragraph gap.**
   - **Current:** in book style an image paragraph counted as a Paragraph, so "“You're holding it wrong,” said a voice" was indented as if it continued the paragraph before the image. The gap around the plate was the near-zero book gap.
   - **Problem:** the plate read as a line of the paragraph, not as a figure set off on the page. Book typography sets off figures like scene breaks and quotes.
   - **Fix (done):** `paragraphs.ts` treats a paragraph that is only an image as a block, which is the frontend track's suggestion. Its separators get `data-gap="block"` (the spaced height), and the paragraph after it isn't indented. An image inside a paragraph stays a paragraph. Vitest `paragraphs.test.ts` › "an image on its own line is a block" tests it. The six `editor-image*` baselines were re-shot.
3. **The import report showed "…" for every issue in the mock.**
   - **Current:** the mock answered each issue kind with `item: '…'`, so `79` and the `import-report` baseline showed two empty-looking rules.
   - **Problem:** the review couldn't judge the report as the writer will see it, and the mock didn't match Rust.
   - **Fix (done):** `contract/import.json` now lists the fixtures' exact `issues`. Rust asserts them (`core/tests/import.rs`), and the mock returns them. The mock's `import-report.md` is now Rust's `report::render` text, and Vitest compares it with Rust's insta snapshots. `import.spec.ts` checks each row's item and detail. Rows read "Pelabuhan" and "Bintang · custom metadata" (`79` after).

### 💡 polish

1. **The caption input used the system blue for its selection.** Fixed: CodeMirror forces `Highlight` on a focused element inside the content. The caption input now takes the editor's own wash (`color-mix(akari 26%)`), like every other input (`editor-image-caption.png`).
2. **"You can still get them back from History" for a single scene.** Fixed: a new key `confirm.noteHistory1` ("…get it back…") is used for one scene or entry (en + id; Indonesian "mengembalikannya" fits both). Vitest covers one, several and a folder.
3. **The source line in active-line mode is monospace, while other marks show in the prose face** (`73`). This is kept on purpose: the path is long, and one small dim line keeps the plate from moving by more than one text line (DoD #5). Listed, not changed.
4. **The `unsupported` issue names the project as its item** ("Bintang", detail "custom metadata"). The feature is the news here. Better: show the detail as the row and drop the project name. This is the contract's item rule (Rust), so it is listed for the next import pass.
5. **A missing image still offers "Add a caption"** (`75`). Kept: the caption is part of the reference and comes back with the file. A "Fix image paths" action is deferred (DoD Decisions).

## Quick wins

1. The upward trash menu (done).
2. Image paragraphs as blocks in book style (done).
3. The warm selection in the caption input (done).

## Gates after the fixes

- `images.spec.ts`, `paragraphs.spec.ts` (66 passed), `trash.spec.ts` (20 passed, no fixme left) and `import.spec.ts` (13 passed).
- `visual.spec.ts`: the re-baselines above were made on purpose. I also re-baselined `settings-about.png`, where the smart-dashes row added in Settings › Writing (commit 74492cd) shifts About by a subpixel.
- The full `scripts/check-m1.sh` and the real smoke ran afterwards (see `docs/reviews/M5b-report.md`).

## Verdict

**There are no ⚠️ fatal items.** All three ⚡ important items are fixed, two 💡 items are fixed, and three 💡 items are listed with their reasons. M5b meets the design exit bar (DoD #31), pending the human's dogfooding (#32).
