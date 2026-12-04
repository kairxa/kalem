# Approved Plot Grid & Plan direction

**Date:** 2026-12-03
**Issue:** #49 (Plot Grid & Plan Overhaul — Utsuwa sibling to Timeline #30)
**Chosen:** **Utsuwa Bookmaker's Loom** — synthesized across two parallel multi-model design rounds plus one canonical blend, forming a twin-vessel companion to `design/timeline/timeline-approved.html`.
**File:** `design/plot/plot-approved.html` (self-contained interactive reference; verified at 728 px Dark Sumi & Light Washi, 1280 px Desktop, and 800 px Tablet Portrait with zero console errors)

## Core design rules

- **Anti-corporate Utsuwa craft:** Uses the exact OKLCH tokens from `src/lib/styles/tokens.css` (Dark Sumi + Light Washi), Literata display/card titles, and tabular IBM Plex Sans figures. Zero capsule pill bars, zero native `<select>` dropdowns, zero raw `title=""` attributes, and zero heavy drop shadows.
- **Twin-to-Timeline vessel:** Shares the 5-tab top titlebar (`Write · Corkboard · Outliner · History · Plot`), 60 px Left Spine on desktop (`灯`, live word count, vertical book title), and 64 px bottom spine with 44 px touch targets and no desktop window chrome on Tablet Portrait.
- **Zero pill soup:** Inline underlined Utsuwa controls (`Order: Manuscript · Story`, `Structure: Save the Cat ▾` opening `StructureSheet`, `Synopses`, `+ Plotline`, `+ Chapter` → `Open in Timeline →` in Story order, quiet `Grid · Plan 4/7` room switch, and `?` Guide).

## Visual & UX grammar to carry into the build

- **Two-row diagonal-tension Pacing Ruler (~36 px, hidden when `Structure: None`):**
  - Displays hollow expected-% rings on top for **both placed and unplaced beats**, pulled diagonally down to filled plotline-dyed actual diamonds on the 0%–100% axis.
  - Expected-range highlight bands appear softly on hover, focus, or when arming a beat.
  - Chapter word-share segments run along the foot of the ruler and **bidirectionally cross-highlight** with their matching chapter column headers (`--kuchiba` rule + subtle tint).
- **Woven Plotline Threads & Named Utsuwa Ink Dyes:**
  - Optional `color:` on `kalem.yaml` `plotlines` entries chosen from Kalem's 7 theme-safe dyes (`ai`, `fuji`, `koke`, `kaki`, `kuchiba`, `seiji`, `nezumi`; auto-rotated when unset). `--akari` stays reserved strictly for active focus/selection/armed states and `--shu` for warnings/comments.
  - Roman-numeraled plotlines (`I · II · III`) with click-to-rename and an inline 7-dye ink popover; subtle horizontal loom thread running through cells with discoverable `+` loom knots on empty cells (click/Enter opens an inline stub creator with Undo).
  - Two-tier `PART` + `CHAPTER` word-count headers, double vertical Part rule, 135° diagonal hatching on planned chapters, compact `↳` echo slips with twin cross-highlighting for multi-plotline scenes, and smooth CSS-grid `Synopses` expansion preserving the 2,000-scene `plot-series` perf budget.
- **Dual-Purpose Margin (right column at ≥ 1120 px; stacked 2-column ledger at narrow/tablet widths):**
  - *At rest (no card selected):* Side-by-side `Pacing & beats` header + dynamic italic editorial pacing note above a narrative-order 2-column beat ledger with honest expected percentage ranges (`0–1%`, `1–10%`, `10–20%`, `20–50%`, `50–75%`, `75–80%`, `80–99%`, `99–100%`) and range-aware delta math (`on` in `--koke` when inside the span). Supports both HTML5 drag-and-drop and click-to-arm beat placement with **live hover/drag drift preview** (e.g. `"Would land at 37% against 10–20%: +17 points late · replaces Catalyst"`). Shows a calm book/plotline overview when `Structure: None` is set.
  - *When a card is selected:* Editable **Scene Inspector** (Synopsis, Status, Beat, Plotlines with `Make primary`, POV, When date, word count/target, `Open in Write →`, `Overview ×`).
- **Companion Plan (`Grid · Plan 4/7`) & Story Order:**
  - Live-synced Snowflake Steps 1–7 sharing plotline ink dots, beat tags, optional `When` dates, and editable notes. Clicking `+ Add a scene` on a planned chapter in Plan Step 6 switches cleanly to the Plot Grid in Manuscript order with the inline stub input already open and focused in that chapter.
  - Story order hides `+ Chapter`, notes that pacing measures manuscript reading order, and surfaces a quiet **`Open in Timeline →`** jump into `#30`.
- **Wayfinding, Keyboard & `?` Guide:**
  - Custom viewport-clamped Utsuwa tooltips on hover and `:focus-visible`.
  - Full roving keyboard navigation (`←/→/↑/↓`, `Enter`, `S`, `M`, `P`, `Cmd/Ctrl+Z`, `?`, layered `Esc` dismissal stack), plain-language `?` Guide & Shortcuts sheet covering all 7 loom symbols, and complete Undo stack with `aria-live="polite"` announcements.
