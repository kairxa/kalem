# Plot Grid & Plan Overhaul Review Record (#49)

**Scope:** Utsuwa Bookmaker's Loom overhaul of Plot Grid (`Plot.svelte`, `PlotGrid.svelte`, `PacingRuler.svelte`, `Toolbar.svelte`, `RowHeader.svelte`, `ColumnHeader.svelte`, `Card.svelte`, `Margin.svelte`, `Inspector.svelte`, `GuideSheet.svelte`, `PlotTip.svelte`, `StructureSheet.svelte`), companion Snowflake Plan Steps 1–7 (`Plan.svelte`, `StepScenes.svelte`, `StepCharts.svelte`, `PlanSwitch.svelte`), optional `plotlines[].color` named Utsuwa ink dyes (`ai`, `fuji`, `koke`, `kaki`, `kuchiba`, `seiji`, `nezumi`) in `kalem.yaml` & `plot.json` contract, bilingual EN/ID Help & bundled guide `08-plotting.md`, across Dark (Sumi), Light (Washi), English & Indonesian, Desktop (1440×900, 1280×800), narrow desktop (900×760, 728×900, 640 px overflow), and Android Tablet Portrait (800×1200, 825×1318), preserving the 2,000-scene `plot-series` perf budget.
**Target bar:** ≥ 9.5 / 10 independently across all three visual review models (**Neon** `gemini-4-neon` high, **Sol** `gpt-6.2-sol` high, **Opus** `claude-opus-5-5` high) with 0 Fatal and 0 Important findings, followed by an independent adversarial code review (`kalem-review`).

---

## Multi-Round Score Progression

| Round | Neon (`gemini-4-neon`) | Sol (`gpt-6.2-sol`) | Opus (`claude-opus-5-5`) | Key Milestones & Fixes |
|---:|---:|---:|---:|---|
| 1 | 8.6 | 8.5 | 7.9 | Initial 14-shot audit (`e2e/review/plot-49.spec.ts`). Flagged Beat Ledger `.cue` baseline wrap & Android Tablet `EXP ACT Δ` header misalignment, oversized plotline gutter (`296`/`212 px`) clipping Chapter 3 & Unsorted, nested `≤ 1059 px` scroll trap clipping `Catalyst` onto the Tablet spine, overlapping expected rings (`Catalyst`/`Debate` at 10%) & Guide tension-line copy, missing Tablet touch path for the Pacing Ruler, Plan Step 6 repeated `PART ONE` & static `--akari` beat diamonds, Book Overview echo count mismatch, realistic `WHEN` placeholder, mixed date formats, 2 px thread seam, and triple-repeated Story-order note. |
| 2 | 9.3 | 9.4 | 9.2 | Resolved all 9 Round 1 fix groups and expanded to 21 captures (adding `ruler-cluster-dark`, `tablet-browse-dark/light`, `tablet-ledger-dark/light`, `728-ledger-dark`, `640-fade-dark`): hid inactive `.cue` from flow & aligned Android `.lkey` `48px` right padding; tightened `labelW` (`196`/`144 px`) & responsive column fit with real Margin split; switched `≤ 1059 px` stacked layout to single-document scroll clearing the 64 px bottom spine; moved ranged rings to midpoints with shared 12 px cluster popover, armed ghost `--akari` diamond & zero-jump arming banner, plus 44 px Tablet `Browse pacing marks`; deduplicated Plan `PART` headers & dyed beat diamonds with plotline ink; synced Book Overview echo counts & hollow `No plotline` ring; unified human date formatter, italic `WHEN` placeholder, ` · ` spacing, 22 px thread alignment, and Story-order note deduplication. Zero Fatal across all 3 models. |
| 3 | **9.7** ✅ | **9.6** ✅ | **9.5** ✅ | Built true spanning `PART` header tier across chapter columns & stretched fitting desktop grids flush with the Pacing Ruler (eliminating truncation on `PART TWO: UNDERTOW`, `BAGIAN SATU: AIR SURUT`, `BAGIAN DUA: ARUS BAWAH` and the 177 px desktop gap while keeping virtualized 2,000-scene perf intact); placed `.card.echo .more` (`···`) in normal flex flow with centered dots & 2 px italic overhang padding (zero collision on Tablet); stacked armed `.cue` (`pick a card…`) onto its own full-width line & enabled 2-line beat names; corrected Guide EN/ID range-edge drift copy + solid 1.1 px `--kaki` swatch matching ruler; gated 22 px gutter on viewport `≤ 900 px` for 1280 px Inspector alignment; widened Indonesian `TARGET / NYATA` columns + matched `Target · Nyata` ruler legend; restyled Tablet `Browse pacing marks` as an inline underlined Utsuwa control with `BEATS · 15` + 16 px bottom fade; upgraded 640 px pan cue to 16 px `--ink-2` over a 24 px gradient overlay (removing CSS scroll mask); added `story_sort` date fallback, 2 px-gapped chapter share bars, Book Overview scene counts + status dots, and symmetric Tablet separators. **All 3 reviewers graduated ≥ 9.5 / 10 with 0 Fatal and 0 Important.** |

---

## Final Verdicts (All ≥ 9.5 / 10)

- **Neon (`gemini-4-neon`, high):** **9.7 / 10** — 0 Fatal, 0 Important (graduated Round 3).
- **Sol (`gpt-6.2-sol`, high):** **9.6 / 10** — 0 Fatal, 0 Important (graduated Round 3).
- **Opus (`claude-opus-5-5`, high):** **9.5 / 10** — 0 Fatal, 0 Important (graduated Round 3).

---

## Non-Blocking Polish Notes Carried Forward

- Widen Plan Step 6 `.marks.grid` date track from `104px` to `128px` so `HH:MM` timestamps (`14 Aug 1989, 21:00`) render uncut (flagged by all 3 reviewers in R3 — trivial 1-line polish to include while reconciling merge!).
- Lower the 640 px `.pan-cue` arrow slightly onto the chapter-header row with `4px` right inset so it doesn't sit on the Part word-count baseline.

---

## Verification Evidence

- Repeatable review, interaction, 44 px touch-target, and `axe()` spec: `e2e/review/plot-49.spec.ts` (18 tests, 21 states across Dark, Light, Indonesian, 1440×900, 1280×800, 900×760, 728×900, 640 px overflow, and Android Tablet Portrait 800×1200 / 825×1318).
- 2,000-scene performance verification: `e2e/perf/plot.spec.ts` (6/6 passed: Open 728 ms ≤ 1,000 ms, Scroll p50 1.30 ms, 7/376 slow frames ≤ 8, 0 long tasks, Move 166 ms, Stub 170 ms, Order switch 68 ms, Typing p50 10.4 ms).
- Rust & contract tests: `src-tauri/src/core/tests/plot.rs`, `src-tauri/tests/fixtures/contract/plot.json`.
- Frontend unit tests: `src/lib/plot/{dyes,pacing}.test.ts`, `src/lib/plan/steps.test.ts`, `src/lib/stores/plot.svelte.test.ts`.
