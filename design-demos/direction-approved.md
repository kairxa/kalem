# Approved design direction

**Date:** 2026-10-22
**Chosen:** Direction 3, **Utsuwa** (the empty vessel), designed in the spirit of Kenya Hara / Nippon Design Center.
**File:** `design-demos/3-designer.html`
**Screenshots:**
- `shots/3-designer-editor.png`
- `shots/3-designer-focus.png`
- `shots/3-designer-corkboard.png`

## What was shown
1. **Sumi Ledger:** seconds roulette → web style #11 Dark Editorial.
   - File: `1-roulette-dark-editorial.html`, screenshots `shots/1-roulette-dark-editorial-*.png`.
2. **Craft, for novelists:** benchmark migration from Craft (craft.do).
   - File: `2-reference-craft.html`, screenshots `shots/2-reference-craft-*.png`.
3. **Utsuwa:** best-designer logic, Kenya Hara.
   - File: `3-designer.html`, screenshots `shots/3-designer-*.png`.

## User's words
> "My programmer mind likes Sumi Ledger but my vibe says I would like Utsuwa better in the long run, and seems like it's gonna appeal to many more people as well."

## Carry into the app (M1b theme)
- **Binder as a book spine.** A 60px rail with coloured icon tiles that unfolds into a "Contents" sheet.
- **Notes in a real margin.** Notes sit in the right margin, aligned to their lines and joined to them by hairline leaders. Comments use vermilion, like a proofreader's red pencil.
- **Tokens:** the dark "vessel" palette, the serif manuscript type and the quiet UI type. Copy them from the `:root` tokens in `3-designer.html` into `src/lib/styles/tokens.css` and `typography.css`.
- **Corkboard & cards:** index cards with crisp `3px` corners, a full `1px` perimeter border (warm `--akari` perimeter border + `OPEN` corner tag when active), subtle paper shadow, and a horizontal status/category rule under the title. Never use a thick left-border highlight (`border-left` / `inset 2px 0 0`) on cards or rounded card-like containers. Chapters are labelled in the left column.
- **Focus mode:** one lit column. Inactive paragraphs are dimmed, but must stay readable (≥4.5:1).

These came out of the QA pass and are optional later ideas, not commitments:
- Sumi Ledger's linked note keys (c1/fn1/r2) could be a "show note keys" toggle for power users.
