# Design Polish (2/4): Corkboard, Outliner, and Collections Review Record (#32)

**Scope:** Corkboard view (scope header, bands, scene cards, folder cards, inline synopsis edit, empty states), Outliner view (ledger header/columns, inline editing, column chooser, new field form), and Collections & Smart collection editor (manual & smart boards, filter chips, regex validation, live count preview, Mentions picker, responsive short-viewport & tablet sheets) across Dark (Sumi), Light (Washi), High Contrast, English & Indonesian, Desktop (1440×900, narrow 1000×700), and Tablet (portrait 825×1318 & landscape 1318×825).
**Target bar:** ≥ 9.5 / 10 independently across all three visual review models (**Neon** `gemini-4-neon` high, **Sol** `gpt-6.2-sol` high, **Opus** `claude-opus-5-5` high) with 0 Fatal and 0 blocking Important findings, followed by an independent adversarial code review (`kalem-review`).

---

## Multi-Round Score Progression

| Round | Neon (`gemini-4-neon`) | Sol (`gpt-6.2-sol`) | Opus (`claude-opus-5-5`) | Key Milestones & Fixes |
|---:|---:|---:|---:|---|
| 1 | 8.6 | 8.5 | 8.6 | Initial audit across 29 captures (`e2e/review/polish-32.spec.ts`). Initial pass unified `BoardHeader` `.extra` slot, added `@container` breakpoints for Corkboard and Outliner (0 horizontal overflow at 1000×700), lifted Washi Light cards, added card footer label accents, elevated card menus, separated unfocused vs. focused Outliner states, and converted `SmartEditor` to a 3-part pinned header/body/footer sheet. |
| 2 | **9.6** ✅ | 9.4 | 9.4 | Neon graduated at 9.6 / 10. Converted Outliner synopsis editor to autosizing wrapping `<textarea>`; flush-right `WORDS` header (`flex-direction: row-reverse`), wider narrow-mode `SYNOPSIS`, disabled empty `Add field`, separated tablet open-row rule from `:focus-visible`; truthful `Part`/`Chapter` eyebrows + solid stacked-folio `FolderCard` + device-neutral `"Open corkboard"` / `"Buka papan"`; moved desktop `.card .more` inside card header (preserving unbroken 2 px HC focus ring), elevated `RowMenu`, ≥ 12 px label floor, aligned tablet `.card .more`/`.top` & compact header pills with `::after` 44 px hit areas, and gated Android drag grips on `sortable` (0 grips on Smart Collections); hid legend at 0 scenes, dropped duplicate counts, added Smart rule summary, Manual hint, empty folder prompt, and empty smart recovery; moved regex error directly under `Text` (`aria-describedby`, no left border), added bespoke Utsuwa checkboxes, HC selected-chip checkmarks, square status swatches, reactive overflow scroll cue + footer field-filter count, and Indonesian `Isian` disambiguation. |
| 3 | *(9.6 held)* | **9.6** ✅ | **9.6** ✅ | Eliminated remaining 3 px Outliner synopsis edit row shift (`padding/margin/border: 0` + layout-neutral `outline`, verified ≤ 1 px via Playwright assertion and pixel diff); enforced ≥ 44 px Android touch targets with zero overlap across every interactive `SmartEditor` control (`polish-32-smart-editor-tablet-land.png` at 1318×825 with automated geometry & axe audit); added `text-wrap: balance` on scene/folder titles, snugger `FolderCard` `min-height: 168px`, single in-body `Edit search` recovery on empty smart collections, stronger 28 px scroll fade + upward footer shadow, two-line manual collection hint, `Scene text` / `Isi adegan` chip + Keywords placeholder, and capture hover hygiene. |

---

## Final Verdicts (All ≥ 9.5 / 10)

- **Neon (`gemini-4-neon`, high):** **9.6 / 10** (graduated R2) — 0 Fatal, 0 Important, 2 non-blocking Polish (both resolved in R3: two-line manual hint & stronger narrow SmartEditor bottom scroll scrim).
- **Sol (`gpt-6.2-sol`, high):** **9.6 / 10** (R3) — 0 Fatal, 0 Important, 1 non-blocking Polish (optional visible scrollbar thumb in 1318×825 SmartEditor when content extends below the fold).
- **Opus (`claude-opus-5-5`, high):** **9.6 / 10** (R3) — 0 Fatal, 0 Important, non-blocking Polish notes (subtle tablet SmartEditor scroll cue, optional sidebar scroll-snap, optional `"Find text"` label).

---

## Verification Evidence

- Repeatable review & axe/geometry capture spec: `e2e/review/polish-32.spec.ts` (32 states across Dark, Light, High Contrast, Indonesian, narrow 1000×700, tablet portrait 825×1318, and tablet landscape 1318×825, including ≤ 1 px Outliner synopsis edit stability and ≥ 44 px tablet SmartEditor hit-area assertions).
