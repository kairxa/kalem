# P2 design review (Utsuwa)

Method: `.claude/skills/kalem-design-review/SKILL.md` (the Huashu critique rubric), checked against `design-demos/direction-approved.md`, `design-demos/3-designer.html` and the baselines.

The scope is what P2 ships (ARCHITECTURE §12 P2):
- themes: the five built-ins (Utsuwa Dark, Utsuwa Light, Paper, High contrast, Glass), community theme files, and Settings › Appearance (the picker, follow-the-system with two Selects, notes, Add theme…);
- Glass on a Mica window and its solid fallback;
- the custom Select that replaces every native `<select>`;
- the import report's `unsupported` row.

Not defects here: an in-app theme editor, sharing, per-project themes, themeable fonts or layout, Glass variants and Linux blur (all deferred by the DoD).

## Screenshots reviewed

I opened and read every image below on 2026-10-23, at 1440×900 in mock mode.

- **Review project** (the integration gate's e2e step), `test-results/design-review/`:
  - `84-paper-write.png` … `88-paper-settings-appearance.png`;
  - `89-high-contrast-write.png` … `93-high-contrast-settings-appearance.png`;
  - `94-glass-write.png` … `98-glass-settings-appearance.png` (mock Mica over the fake wallpaper);
  - `99-glass-solid-write.png` … `103-glass-solid-settings-appearance.png` (Glass on a window without the material).
- **Baselines** in `e2e/__screenshots__/app/visual.spec.ts/`: `theme-{paper,high-contrast,glass,glass-solid}-{write,corkboard,compile,settings}.png`, `settings-themes.png`, `settings-themes-light.png`, `settings-themes-follow.png`, `settings-themes-community.png`, `select-open.png`, `select-open-light.png` and `import-report.png`.
- **After the fixes:** `settings-themes-community.png` (the cell layout, the `-actual` read before accepting it) and `theme-glass-compile.png` (the footer measured: sheet (26,23,20), footer (28,24,21); before, the footer was a solid (20,17,14) band).
- **Real app** (the final smoke, WebView2): `test-results/real-smoke/smoke-theme-paper.png`, `smoke-theme-hc.png`, `smoke-glass.png`.

## Score

**Total: 7.7 / 10** (good)

| Dimension | Score | Why |
|---|---|---|
| Concept (gate) | 8 | "One vessel, other glazes." A theme recolours the same vessel and never reshapes it: it is data for a fixed token list, so Paper, High contrast and Glass are the Utsuwa layout in another clay. The swatch is a tiny page of that vessel (rail, three ink lines, the lantern caret, a vermilion note dot), not a colour chip. |
| Philosophy alignment | 8 | Paper keeps the warm sepia ground and brown-black ink, with no added ornament (`84`). High contrast turns the hairlines into visible rules and keeps the akari lantern as its only warm accent (`89`, `90`). Glass leaves the page solid and frosts only the chrome around it (`94`). Settings › Appearance is one quiet grid with no previews in a modal. |
| Visual hierarchy | 8 | Prose comes first in every theme. The chosen card reads by the lantern hairline round its swatch plus the raised ground. Notes are a dotted "Notes (3)" link, and an unusable file says why in ink-3 (`settings-themes-community.png`). |
| Craft quality | 7 (before) → 7.5 | Before the fixes, the Glass Compile sheet had a solid band at its foot, the Select's list could open 3 px off its trigger, and a community card nested buttons inside a radio. All three are fixed. Two 💡 items remain (dark swatches on a dark sheet). |
| Functionality | 8 | The switch is instant, with no fade (transitions are off for two frames) and no reload. The first frame after a reload is already the theme (boot cache). Keyboard: the grid is one radio group with roving focus, and the Select has the full WAI-ARIA keyboard. Glass falls back to solid with a one-line note that says why. |
| Originality | 6.5 | Theme pickers are a known pattern, and the Select is a well-made standard. The miniature-page swatch and "glass for the chrome, never the page" are the original parts. |

## Keep

- **Paper** (`84`–`88`). The ground is `oklch(0.935 0.026 82)` and the ink `oklch(0.27 0.028 55)`. The status and Codex inks are deepened to L 0.46–0.50, so they still pass 4.5:1, and the dotted Codex marks still read as quiet proof marks. Contents, the margin notes and the meter look like Utsuwa Light printed on warmer stock.
- **High contrast** (`89`–`93`). Ink is 15.7:1 at its weakest. Rules are visible (`line` 4.3:1 against `bg-raise`), the corkboard cards get a real border, and the status rule under each title stays. The 2 px opaque akari ring is the one loud thing, which is right for keyboard users.
- **Glass** (`94`–`98`). `main[data-page]` stays solid `--bg` in every view, so the prose never sits on the desktop. The title bar, spine, Contents, sheets and menus carry the frost and a 0.14-ink edge. Without the material (`99`–`103`) it is plain Utsuwa Dark plus the note.
- **The picker.** It is a two-column grid of miniature pages, each painted in its own theme whatever the page's theme is. Built-ins come first, then "Added on this computer" in ink-3. The chosen card has the lantern hairline. "Add theme…" and the folder path are plain text below the grid.
- **Follow the system.** Two rows, "When the system is light" and "When the system is dark", each a Select whose options carry four ink dots (`settings-themes-follow.png`).
- **The Select** (`select-open.png`, `87`, `92`, `97`). It has a hairline box and a check on the chosen option. Group headings use the same small-caps ink-3 as section kickers, and depth is shown by indent only. It opens with no animation, never clips, and flips above when there is no room below.
- **The import row** "Custom metadata" under "Not supported in Kalem" names the feature, not the project (`import-report.png`, M5b 💡4 done).

## Fix

### ⚠️ fatal

None, in any theme.

### ⚡ important (all fixed in this pass)

1. **The Glass Compile sheet had a solid band at its foot.**
   - **Current:** the sticky footer (`.foot`, the Compile… button) paints `--bg-drawer` so the controls can scroll under it. On glass the sheet itself is `--glass-bg-raise` over the blurred desktop, so the footer showed as a darker 336×68 box: sheet (26,23,20) against footer (20,17,14) in `97`.
   - **Problem:** a seam in the one surface that should read as a single pane of frosted glass.
   - **Fix (done):** `glass.css`: `:root[data-glass='on'] [data-chrome='sheet'] footer { background: transparent; backdrop-filter: blur(var(--glass-blur)) }`, so the footer is the sheet's own glass and still blurs what scrolls under it. The footer now measures (28,24,21). `glass.spec.ts` › "the Settings sheet and the Compile sheet are frosted" asserts a transparent footer ground and a blur (audit A14: fails with the old solid ground). `theme-glass-compile.png` was re-shot.
2. **The Select's list could open a few px off its trigger.**
   - **Current:** the list is placed once when it opens (top layer, fixed coordinates), and again on scroll and resize. If it opens while the Compile sheet is still sliding in, it keeps the trigger's position from mid-slide. A flaky `theme-glass-compile` run showed it 2.7 px right of the trigger, with sheet controls peeking out at its left edge.
   - **Problem:** a misaligned popup, and a flaky baseline.
   - **Fix (done):** `Select.svelte` also re-places the list on `transitionend` and `animationend` (capture) while it is open. A new `select.spec.ts` test opens the Select with focus + Enter during the slide (a `click()` waits for the trigger to stop moving, so it can't reproduce this) and checks the list ends within ±1 px under the trigger. Without the listeners it fails 3/3 ("listbox x 1085.66 vs trigger x 1083"); with them it passes 5/5.
3. **A community card nested buttons inside a `role=radio`.**
   - **Current:** "Notes (n)", the × Remove button and the notes list sat inside the radio, whose children are presentational. axe `nested-interactive`; the themes track flagged it, and the per-theme axe runs had no community files, so they never saw it.
   - **Fix (done):** each card is now a `theme-cell` that holds the radio (`theme-card`, unchanged attributes) and, beside it, the tools and notes. Hover and the chosen state paint the cell, so built-in cards look exactly as before, and `settings-themes.png` didn't change. `themes.spec.ts` has a new test: axe on Appearance with community cards and Dusk's notes open, and no `button` inside any `theme-card`. `SettingsSheet.test.ts` checks the same. `settings-themes-community.png` was re-shot (the notes list moves 2 px).

### 💡 polish

1. **The editor's image ring, caption focus and caption selection** were the last hard-coded akari mixes (`images.ts`). Fixed: they now use `--focus-ring`, `--focus-ring-width` and `--selection`, so High contrast's 2 px opaque ring reaches a selected image too (themes track open item 3).
2. **A dark theme's swatch nearly vanishes on a dark sheet** (the Utsuwa Dark card on the High contrast or Glass sheet, `93`, `98`). The swatch's ring is the swatch theme's own `--line-soft`. Better: an outer 1 px ring in the page's `--line`. Listed, not changed: it would re-shoot all four Appearance baselines for a small gain.
3. **The Select's swatch dots:** Utsuwa Dark's first dot (its `bg`) is invisible on a dark trigger (`settings-themes-follow.png`). The fix is the same as 💡2 (a 1 px `--line` ring per dot). Listed.
4. **Glass is subtle.** DoD #5's Glass rule (ink, ink-2, ink-3 and akari ≥ 4.5:1 with the glass grounds composited over pure white) forces alphas 0.90 / 0.93 / 0.96, so on a bright wallpaper the frost is a tint rather than a pane. That is the right trade for text, and stronger glass is the deferred "Glass variants". Listed.
5. **Card focus borders** (`Card.svelte`, `FolderCard.svelte`, the date picker's chosen day) still mix akari at 70 % instead of `--focus-ring` (75 % on light). They are not `:focus-visible` rings of the global kind (DoD #1), and changing them would move the corkboard-light baseline, which P2 must not change. Listed.

## Quick wins

1. The glass sheet footer (done).
2. The Select re-placed after the sheet's slide (done).
3. Card tools beside the radio (done).

## Gates after the fixes

- `themes.spec.ts`, `glass.spec.ts`, `select.spec.ts`, `settings.spec.ts`, `meta/` and `visual.spec.ts`: 269 passed before the community re-shoot, then the targeted runs above.
- The full `scripts/check-m1.sh` and the real smoke ran afterwards (see `docs/reviews/P2-report.md`).

## Verdict

**There are no ⚠️ fatal items in any theme.** The three ⚡ important items are fixed, one 💡 is fixed, and four 💡 items are listed with their reasons. P2 meets the design exit bar (DoD #21), pending the human's dogfooding (#22).
