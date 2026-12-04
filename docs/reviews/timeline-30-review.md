# Dated Story Timeline Review Record (#30)

**Scope:** Standalone Dated Story Timeline room on the Left Spine (`Timeline.svelte`, `Horizon`, `TimelineMap`, `TimelineMargin`, `CalendarSheet`, `GuideSheet`, `PhoneRail`, `UnscheduledTray`, `EventSheet`), pure-Rust ICU4X (`icu_calendar`) + custom fantasy/sci-fi/relative calendar engine (`src-tauri/src/core/calendar/`), sync-safe `kalem.yaml` / `timeline.yaml` / frontmatter `meta.when` / Codex `born`/`died`/`date` persistence, bilingual EN/ID Help & bundled guide scene `14-timeline.md`, across Dark (Sumi), Light (Washi), English & Indonesian, Desktop (1440×900, 1280×800), narrow desktop (900×760, 728×900), Android Tablet Portrait (825×1318), and Android Phone (390×844).
**Target bar:** ≥ 9.5 / 10 independently across all three visual review models (**Neon** `gemini-4-neon` high, **Sol** `gpt-6.2-sol` high, **Opus** `claude-opus-5-5` high) with 0 Fatal and 0 Important findings, followed by an independent adversarial code review (`kalem-review`).

---

## Multi-Round Score Progression

| Round | Neon (`gemini-4-neon`) | Sol (`gpt-6.2-sol`) | Opus (`claude-opus-5-5`) | Key Milestones & Fixes |
|---:|---:|---:|---:|---|
| 1 | 8.1 | 8.5 | 7.9 | Initial 13-shot audit (`e2e/review/timeline-30.spec.ts`). Flagged Guide `Ctrl Shift T` key column overlap, `ROW_H = 66` vertical slip overlap, detached Android 44 px rules/underlines, trailing slip right-edge/fold straddling, Dual Ruler `‖ 21:00` placement & seam-centered labels, Calendar Sheet hidden Close/Second calendar/footer, raw ISO `WHEN` field, header height & wrapped title, narrow/tablet Margin visibility & opening scroll, phone header height & 78vh sheet, Indonesian month formatting (`Aug` → `Agu`), lifespan truncation, and mauve Light Washi fold tints. |
| 2 | 9.3 | 9.2 | 9.3 | Resolved all 12 Round 1 fix groups and expanded to 16 captures (adding `dual-selected-dark`, `narrow-selected-dark`, `tablet-margin-dark`): split Guide key track to `max-content`, raised `ROW_H = 92` + 2-line title clamp, decoupled 44 px Android hit boxes from inner text underlines & centered `::before` proof rules, extended right segment padding (`SEG_PAD_R`) & chart track width, fixed fold-before-segment bug and switched Light Washi neutral tints to `oklab`, added `× Close Esc` + top `Second calendar` + pinned footer + bottom-ruled Custom Calendar builder, added `timeline_compose` structured primary-calendar `WHEN`/`ENDS` fields, localized dates by UI locale (`14 Agu`, `//9 thn`, non-breaking spaces), compacted phone header (`y ≈ 263`) & half-height sheet, added lane folding chevrons & compact lifespan years, and added narrow slide-over & tablet Margin sheets. Zero Fatal across all 3 models. |
| 3 | **9.6** ✅ | **9.6** ✅ | **9.5** ✅ | Sealed sticky gutter bottom borders directly on `.row-lab`/`.chart` (eliminating scrolled fold-stitch bleed); moved `‖ 21:00` plumb tag cleanly below `.lives-row` in upright tabular sans; made Android Tablet Margin float 12 px inset with 370 px trailing scroll room so `Shinjuku Station` + `Kai †` ring remain fully visible beside the sheet; anchored Phone Ledger sheet above the 56 px bottom spine (`55dvh`) keeping both the selected slip above and spine below visible; container-sized `.room-head` headline (`clamp(24px, 3.2cqi, 38px)`) with clean ` · ` breaks; stacked Calendar Sheet footer preview full-width (`1908-01-20 → 21 Lanternmoon 2282 AR` uncut); removed duplicate `DATE LEDGER` heading & untouched ISO repeat, unified `—` on empty `ENDS`, added Sumi's Horizon thread, centered Guide sheet, and balanced tablet toolbar dots. **All 3 reviewers graduated ≥ 9.5 / 10 with 0 Fatal and 0 Important.** |

---

## Final Verdicts (All ≥ 9.5 / 10)

- **Neon (`gemini-4-neon`, high):** **9.6 / 10** — 0 Fatal, 0 Important (graduated Round 3).
- **Sol (`gpt-6.2-sol`, high):** **9.6 / 10** — 0 Fatal, 0 Important (graduated Round 3).
- **Opus (`claude-opus-5-5`, high):** **9.5 / 10** — 0 Fatal, 0 Important (graduated Round 3).

---

## Non-Blocking Polish Notes Carried Forward

- Localize fold badge horizontal padding to `width: max-content; padding-inline: 7px` for longer localized units (`//9 thn`).
- Keep desktop toolbar height steady when `Undo` appears and add a subtle left shadow on narrow slide-over Margin drawer.
- Show subtle scrollbar hint in Calendar Sheet custom builder when overflowed and align empty `ENDS` Month select placeholder tone with inputs.

---

## Verification Evidence

- Repeatable review, interaction, 44 px touch-target, and `axe()` spec: `e2e/review/timeline-30.spec.ts` (12 tests, 16 states across Dark, Light, Indonesian, 1440×900, 1280×800, 900×760, 728×900, Tablet Portrait 825×1318, and Android Phone 390×844).
- Rust calendar & timeline tests: `src-tauri/src/core/calendar/` and `src-tauri/src/core/tests/timeline.rs`.
- Frontend unit tests: `src/lib/timeline/layout.test.ts` and `src/dev/mock-timeline.test.ts`.
