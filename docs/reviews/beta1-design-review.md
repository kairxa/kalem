# Kalem 0.1.0-beta.1 — Multi-Reviewer Visual Design Review

**Verdict: UNANIMOUS GRADUATE (>= 9.5 / 10 across all three independent reviewers)**
- **Reviewer 1 (Claude Opus 5.5):** `8.4` → `9.2` → **`9.5 / 10`** (0 Fatal, 0 Important, 4 non-blocking Polish)
- **Reviewer 2 (Gemini 4 Neon):** `9.2` → **`9.6 / 10`** (Graduated in Round 2; 0 Fatal, 0 Important, 3 non-blocking Polish)
- **Reviewer 3 (Codex `gpt-6.2-astra`):** `9.1` → `9.4` → **`9.5 / 10`** (0 Fatal, 0 Important, 0 Polish)

## Method

Three frontier models from distinct model families independently reviewed Kalem 0.1.0-beta.1 against [kalem-design-review](../../.claude/skills/kalem-design-review/SKILL.md) (Utsuwa philosophy + Huashu dimensions) using fresh full-suite Playwright captures (570–572 PNGs per round across desktop dark/light/Paper/High Contrast/Glass, English & Indonesian, AI panel & settings, and Android phone portrait, 360 px floor, phone landscape, and tablet portrait/landscape).

Each reviewer ran in a fresh context per round and graduated at `>= 9.5 / 10`. Every code fix pass between rounds passed an independent read-only adversarial code review by Codex (`APPROVE`) and static/token gates (`tokens.test.ts`, `svelte-check`, `check-comments.py`, `lint-i18n.ts`).

## Score Progression

| Reviewer | Model | Round 1 | Round 2 | Round 3 | Final Verdict |
| --- | --- | :---: | :---: | :---: | --- |
| Reviewer 1 | Claude Opus 5.5 | 8.4 / 10 (6 Imp, 9 Pol) | 9.2 / 10 (1 Imp, 8 Pol) | **9.5 / 10** (0 Imp, 4 Pol) | **GRADUATE** |
| Reviewer 2 | Gemini 4 Neon | 9.2 / 10 (6 Imp, 6 Pol) | **9.6 / 10** (0 Imp, 3 Pol) | — (graduated R2) | **GRADUATE** |
| Reviewer 3 | Codex `gpt-6.2-astra` | 9.1 / 10 (3 Imp, 1 Pol) | 9.4 / 10 (1 Imp, 0 Pol) | **9.5 / 10** (0 Imp, 0 Pol) | **GRADUATE** |

## Fixes Landed and Verified in Rendered Pixels

### Round 1 → Round 2
1. **Shared U17 room rail (`--room-x`, `--room-x-end`, `--room-top`):** Aligned BoardHeader (Corkboard/Outliner, hanging `‹` chevron at `-22px` desktop / `-6px` phone), Codex (all 3 tabs + 38 px `.room-title` Cast heading), Names, and Timeline (38 px title, `-23px` hung kicker icon).
2. **Indonesian titlebar breadcrumbs:** Replaced magic `-330px` crumb math in `Titlebar.svelte` with a 3-column grid (`minmax(0,1fr) auto minmax(max-content,1fr)`) and `--wc-room` so long Indonesian crumbs render untruncated while keeping center navigation tabs centered.
3. **Timeline toolbar & empty state:** Tightened toolbar spacing so both English and Indonesian toolbars stay on one single row at 1440 px, kept the first populated lane above the fold, and verified `timeline-30-empty-dark.png`.
4. **Card design rule across all rooms:** Replaced detached 2 px left-edge accent ticks on History (`VersionList`), Plan (`Plan`, `StepScenes`), Family Tree, and Pin-board with 3 px corners and a full `1px solid color-mix(in oklch, var(--akari) 55%, transparent)` perimeter; unified `+ Add a scene` in Plan Step 6.
5. **Empty & populated Plot grid:** Hid empty header row and ARIA grid role in `PlotGrid.svelte` when the board has no plotlines or rows (`140-plot-empty.png`) and raised minimum column width to 210 px.
6. **AI Panel, AI Settings & CTA harmony:** Right-aligned `.sheet-actions` with `.btn-action` pills, omitted redundant bottom-left Close when no primary action exists, applied `.label-caps` section kickers in `AiSettings`, and unified primary CTAs on Welcome and empty Write.
7. **Android phone landscape, 360 px floor & Thesaurus:** Fixed duplicated 72 px phone-landscape room inset in `mobile.css`, consolidated the phone-landscape Family Tree toolbar into one scrollable 44 px row with inset focus rings, scaled Pin-board relationship labels & `GEN I/II/III` captions on mobile/zoomed-out canvases, added dynamic bottom scroll-fade (using `var(--ink)` alpha mask) to portrait phone Thesaurus, positioned phone-landscape Thesaurus cleanly below the active line, and added a bottom fade to `PhoneRail`.

### Round 2 → Round 3
1. **Names single-row header & filter bars (EN & ID):** Moved `New list` / `Daftar baru` into a right-aligned `.head-row` beside `Names` / `Nama`, hung the `‹ CODEX` / `‹ KODEKS` chevron at `-16px` desktop (`-6px` phone), and tightened `.cultures`, `.opt`, and `.sep` so all 10 culture tabs and the Gender/Commonness/Mix filters sit on two crisp single lines in both languages with no orphans and no dangling `|`.
2. **Phone-landscape Family Tree Fit clearance & Codex header breathing room:** Reserved 64 px bottom clearance with floor-snapped `minZoom = 0.55` in `FamilyTreeView.svelte` (covering both initial load and `togglePhoneFit()`) so all 11 Kisaragi cards (including Sora Kisaragi) sit clearly above the bottom-right `Fit` pill, and kept `.board-head` at 48 px so `+ New entry` has top/bottom clearance.
3. **Codex canvas toolbar alignment & tablet Pin-board edge labels:** Aligned `.ft-bar`, `.pb-bar`, and focus/connect chips to `--room-x`/`--room-x-end` on desktop (and matching responsive phone insets in `mobile.css`), calibrated proportional `charW` and `maxChars` in `PinBoardView.svelte` so tablet labels (`"signed the 1998 waiver"`, `"auditing missing pages"`) display without premature ellipsis, and standardized `"Shiomi Harbour Web"`.
4. **Final shape & tick consistency:** Unified Welcome secondary buttons and AI Settings `.act` buttons as pills, and replaced Outliner's last 2 px left-edge tick with a quiet 7% `--akari` full-row wash.

## Non-Blocking Post-Beta.1 Polish Notes
- `19-phone-360-family-dark.png`: center root couple or fit-to-width on first load when wider than 360 px.
- Pin-board `Kin` chip: add a small `--paper` halo or shift along the edge (`t ≈ 0.35`) where another edge crosses it.
- `21-phone-land-family-dark.png`: optional minimum on-screen floor or hide threshold for relation captions below `0.65` zoom.
- `22-tablet-land-pinboard-dark.png`: shorten vertical spine title to book title only on tablet landscape.
