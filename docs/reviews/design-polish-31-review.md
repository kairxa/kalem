# Design Polish (1/4): Welcome, Write Desk, Margin, and Focus Mode Review Record (#31)

**Scope:** Welcome view, Title bar & window chrome, Contents drawer & Book Spine, Write desk, Margin & proof leaders, inline popovers (`FormatBubble`, `LinkPopover`, `SuggestionBar`, `RowMenu`), and Focus mode across Dark (Sumi), Light (Washi), High Contrast, English & Indonesian, Desktop (1440×900, narrow 1000×700), and Tablet (portrait 825×1318 & landscape 1318×825).
**Target bar:** ≥ 9.5 / 10 independently across all three visual review models (**Neon** `gemini-4-neon` high, **Sol** `gpt-6.2-sol` high, **Opus** `claude-opus-5-5` high) with 0 Fatal and 0 blocking Important findings, followed by an independent adversarial code review (`kalem-review`).

---

## Multi-Round Score Progression

| Round | Neon (`gemini-4-neon`) | Sol (`gpt-6.2-sol`) | Opus (`claude-opus-5-5`) | Key Milestones & Fixes |
|---:|---:|---:|---:|---|
| 1 | 8.9 | 9.0 | 8.8 | Initial audit across 31 desktop/narrow/tablet dark/light/HC/EN/ID captures (`e2e/review/polish-31.spec.ts`). Initial pass fixed narrow `TargetMeter` bottom veil, empty-book CTA/guide affordances, Android/tablet binder indentation & Margin note touch hit alignment, vertical spine title/word-count separation, empty-book Spine highlight, slow-open state race, Indonesian `file` wording, and HC focus rings. |
| 2 | 9.4 | 9.4 | 9.3 | Resolved all R1 findings: removed Focus opacity fade mask over reading area & dimmed off-caret footnotes; added breakable `SubGapWidget` between CriticMarkup substitution halves; replaced collapsed `Close project` `×` with distinct `leave` door+arrow glyph, reordered `Close project`/`Compile` breakpoints, and added 16 px desktop `.mark` gutter; hid `FormatBubble` when `LinkPopover` opens; raised `SuggestionBar` to 32 px/28 px with prose-avoiding placement; anchored scene-title proof leader to `SYNOPSIS` below `<ContextStack>`, routed steep leaders clear of `> DETAILS`, and bumped `METER_GAP` to 24 px; suppressed overlapping spine ticks with a 2 px `--bg-rail` knockout halo; opened margin `DateInput` cleanly left of `.margin` with 2 px `--bg` halo; removed coloured left borders on tablet Margin cards and aligned elbow entry; fixed Welcome Recent 20 px right-edge alignment; added `RowMenu` separator before `Move to trash`, neutral `.row.menu-open` highlight, non-breaking `<kbd>` Codex shortcut, interactive empty-desk CTA, wider tablet landscape Contents titles, and unified `"Return to the desk"` casing. |
| 3 | **9.6** ✅ | **9.6** ✅ | **9.5** ✅ | Raised Utsuwa Dark & Glass `--ink-dim` (`oklch(0.59 → 0.625 0.008 72)`, verified **4.97:1** over brightest composited Focus glow and **5.46:1** over base); eliminated tablet-landscape Focus bottom mid-glyph clip (`@media (max-height: 860px)` top-padding relaxation + tight 14 px bottom lip mask, verified **5.09:1** on bottom complete line with zero sliced glyphs); switched `SubGapWidget` to zero-width `<wbr>` + `:has()` inline gap for flush left wraps; bumped `SpineBeats` `MIN_GAP` to 6 px; softened tablet Margin vertical elbow opacity (`34% → 22%`). |

---

## Final Verdicts (All ≥ 9.5 / 10)

- **Neon (`gemini-4-neon`, high):** **9.6 / 10** — 0 Fatal, 0 Important, 1 non-blocking Polish (subtle bottom scroll lip on overflowing tablet-landscape Write desk).
- **Sol (`gpt-6.2-sol`, high):** **9.6 / 10** — 0 Fatal, 0 Important, 1 non-blocking Polish (nearly invisible 1.07:1 two-pixel trace at y = 755–756 of tablet-landscape Focus mask edge).
- **Opus (`claude-opus-5-5`, high):** **9.5 / 10** — 0 Fatal, 0 Important, 3 non-blocking Polish notes (trailing-space strikethrough in `{--loose --}`, spine tick adjacency near marker, optional shorter portrait Margin elbow).

---

## Verification Evidence

- Repeatable review & axe/geometry capture spec: `e2e/review/polish-31.spec.ts` (31 states across Dark, Light, High Contrast, Indonesian, narrow 1000×700, tablet portrait 825×1318, and tablet landscape 1318×825).
- Contrast regression guard: `src/lib/styles/tokens.test.ts` pins Utsuwa Dark `--ink-dim` ≥ 4.5:1 against both `--bg` and composited `--glow-focus`.
