# M6b design review: revision mode, the margin header, Research, web clips

Integration pass, 2026-10-24. Method: `.claude/skills/kalem-design-review` (Huashu critique), against `design-demos/direction-approved.md` (Utsuwa) and the mockup `design-demos/3-designer.html` (`.rev`, `.mtop`, the Research section of Contents). Every PNG below was opened and read. The review judges only what M6b ships; revision notes in the margin and VN are later (not defects).

## Screenshots read

Review shots (1440×900, mock), first from the integration's first full Playwright run (before the fixes below), then again from the final gate run (after them):

- `test-results/design-review/120-revision-marks.png`, `121-revision-marks-light.png`, `124-paper-revision.png`, `125-high-contrast-revision.png`, `138-revised-id.png`
- `test-results/design-review/122-revision-menu.png`, `123-revision-compare.png`, `126-margin-header-none.png`
- `test-results/design-review/127-research-contents.png`
- `test-results/design-review/128-research-pdf.png`, `129-research-pdf-light.png`, `130-research-pdf-zoom.png`
- `test-results/design-review/131-research-image.png`, `132-research-other.png`
- `test-results/design-review/133-research-note.png`, `134-research-clip-note.png`
- `test-results/design-review/135-clip-sheet.png`, `136-clip-progress.png`, `137-clip-fallback.png`
- the frame strip `test-results/design-review/clip-sheet.png` (the sheet's entrance)
- baselines `e2e/__screenshots__/app/visual.spec.ts/research-pdf-zoom.png`, `revision-marks.png`, `research-contents.png`, `spine-*.png`
- the real app (WebView2, Utsuwa Light): `test-results/real-smoke/smoke-revision.png`, `smoke-research-image.png`, `smoke-research-pdf.png`, `smoke-clip.png`
- WebKitGTK 2.52.6 with the mocked UI (`scripts/webkitgtk-probe.py`, Utsuwa Light): `wk-revision.png`, `wk-pdf.png`, `wk-image.png` (written to the probe's output folder; this pass used its scratch folder): the same marks, picture and PDF page as Chromium

## Score: 8.1 / 10

Concept (gate): 8. One sentence: *the vessel keeps its papers: revisions are ink of another colour on the same page, and the research lies beside the manuscript in the same Contents, read on the same quiet desk.* Not capped.

| Dimension | Score | Why |
|---|---|---|
| Philosophy alignment | 8.5 | Revised text is coloured ink with a hairline underline, nothing more (`120`): no gutter bars, no badges. The margin header is the mockup's `.mtop`: a quiet "Margin" label and one small pill. Research is a fourth section of Contents, not a new panel. |
| Visual hierarchy | 8 | The prose still leads: ai and fuji sit at text weight, the underline at 45 %; in Paper and High contrast (`124`, `125`) they stay legible without shouting. The clip sheet, the compare sheet and the PDF toolbar recede. A fit-width PDF page is the brightest thing on a dark desk (see 💡5). |
| Craft | 8 | The pill, menu and Research rows reuse the existing RowMenu, IconTile and tag styles; the research desk titles share the scene's serif and kicker. Fixed in this pass: the zoomed PDF jumping left of the column (⚡2). |
| Functionality | 8 | Every state reads: "Revision" (dim, outlined square) vs "Revision 2" (fuji square); the menu's checkbox item; the empty Research hint says how to add; the clip sheet's progress, Cancel, failure sentence and fallback. Fixed: two identical magnifiers in the spine (⚡1) and raw transport errors in the clip sheet (⚡3). |
| Originality | 8 | Revision colours per round on the same page (the mockup's `.rev`), the research desk as another room of the vessel, and the clip's address living in the margin like a note. |

## Keep

- The marks (`120`, `121`): "like it owed him money" in fuji (round 2), the round-1 sentence in ai, each with a 1 px underline of its own colour at 45 % offset 5 px; the moved paragraph 4 plain; inside "Kisaragi Stationery" the Codex mention keeps its dotted line and the revision span adds none.
- The margin header (`120`, `126`): "Margin" in ink-3 small sans, the pill to the right with a 7 px square in the round's colour; "Revision" dim with an outlined square when not revising. It never touches the synopsis note.
- The revision menu (`122`): Show revision colours (a check), then the round actions, then Finish revising… in its own group, the RowMenu's chrome exactly.
- Research in Contents (`127`): tiles in ai, the clip's link glyph, quiet PDF / DOCX / PNG tags, the count in the heading; the empty hint "Drop PDFs, pictures and notes here, or add them with +." (`126`).
- The PDF desk (`128`): kicker, serif title, "PDF · 6 KB", a single toolbar line aligned with the title (Page 1 of 3, −, 122 %, +, Fit width), pages with a hairline edge. No chrome around the paper.
- The research note and clip note (`133`, `134`): the Entry desk's pattern; the clip's SOURCE, address, fetch date and "Copy the address" sit in the margin as a note would.
- The clip sheet (`135`–`137`, the strip): a sibling of Import and Compile (from the right, scrim, the same fields and footer buttons), a short fade (≤ 200 ms, asserted by the strip test) with no slide; nothing else moves.

## Fix (ranked)

No ⚠️ fatal item.

1. ⚡ **Two identical magnifiers in the spine.** The Research tile used the `research` glyph, which is the mockup's `i-search`, and the M3 Search tile below it is the same magnifier (`120`: tiles 3 and 6). In a seven-tile rail that reads as two searches. **Fixed:** a `paperclip` glyph for the Research tile only (the `research` magnifier stays where smart collections use it); `icons.test.ts` asserts the seven spine glyphs differ (fails with the old glyph). Every spine baseline was re-made (listed in `M6B_REBASELINED` already for the tile).
2. ⚡ **A zoomed PDF jumped left of the column.** Fitted, the page starts at the title's left edge (418 px); zoomed past the desk's width (`130`, 200 %) it started at the scroller's 24 px gutter (384 px), so the page slid 34 px left as it grew. **Fixed:** an overflowing column keeps the fitted column's left edge and scrolls sideways (`PdfViewer.svelte` `lead`); `research.spec` › zoom asserts page 5 at 300 % starts within 1 px of the fitted column and the title (fails without the fix: "page 5 starts at 384, the fitted column at 418").
3. ⚡ **Raw transport errors in the clip sheet** (real app, `smoke-clip.png` before the fix): under "Couldn't reach the page. Are you offline?" the sheet printed reqwest's error chain in English ("error sending request for url (…): client error (Connect): tcp connect error: … (os error 10061)"). The mock never sends such a detail, so the specs couldn't see it. **Fixed:** the sheet shows `detail` only for `http` (the code) and `unsupported` (the type) (contract § Web clips); `clips.spec` runs five failures with realistic details (offline, tls, timeout hidden; 404 and `application/zip` shown; the mutation that shows every detail fails three).
4. 💡 The round-1 underline runs on under the space after "Stationery." (`120`): the inserted text includes that space. Trimming whitespace at a mark's ends would change the marks algorithm (Rust, mock, `revision.json`); listed for later.
5. 💡 A fit-width page is a 964 px white sheet on the dark desk (`128`). It is the document's own paper, and the light theme (`129`) is calm; a "dim pages in dark themes" option could come with the PDF text layer. Listed.
6. 💡 "Compare with the start of revision 2" (`123`) shows the moved paragraph as inserted: the compare is the M3 diff of this scene's baseline (DoD #3), while the marks apply the moved rule across scenes. Correct by the DoD, but the two views disagree on that paragraph; a note in the compare header ("moved text shows as new here") could help. Listed.
7. 💡 With Contents scrolled as far as it goes at 900 px in a short project (`127`), the spine's lantern stays on Codex: Research never reaches the P1 reading line. A click on the Research tile pins it correctly (`spine.spec`). P1's rule, not M6b's; listed.

## Quick wins

1. (done) The paperclip glyph for the Research tile.
2. (done) The zoomed PDF keeps the column's left edge.
3. (done) Transport error text stays out of the clip sheet.

## Verdict

No ⚠️ fatal items; the three ⚡ items found in this review are fixed with regression tests (each mutation-checked). M6b passes the design bar. Open for later: 💡4–7 above, and DoD #27 (WebKitGTK by eye, the user's dogfood on the Windows exe).
