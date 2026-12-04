# M1b design review (Utsuwa)

Method: `.claude/skills/kalem-design-review/SKILL.md` (Huashu critique rubric), against `design-demos/direction-approved.md`, `design-demos/3-designer.html` and the baselines. Scope is what M1b ships (ARCHITECTURE §12): live styling, focus mode, statuses and labels, counts and targets, the light theme, bundled fonts, the icon sprite, the frameless title bar and Settings. Margin notes, the corkboard, the Codex and the names generator are not built yet and are not judged.

## Screenshots reviewed

All were opened and read, not inferred from code.

- **Key views** (mock, 1440×900): `test-results/design-review/01-welcome.png` … `14-id-binder.png`. Regenerate them with `bun run e2e --project=review`; `scripts/check-m1.sh` also leaves them in place now.
- **Frame strips:** `test-results/app-visual-motion-focus-mode-enter-exit-frame-strips-chromium/focus-{enter,exit}.png` and `test-results/app-visual-motion-Contents-sheet-fold-unfold-frame-strips-chromium/contents-{close,open}.png`.
- **Baselines** (committed): `e2e/__screenshots__/app/visual.spec.ts/` with `welcome`, `editor`, `binder-open`, `editor-live`, `focus`, `binder-status`, `settings`, `editor-light` and `binder-light`.
- **Real exe** (WebView2, Windows in light mode): `test-results/real-smoke/smoke.png`, `smoke-live.png` and `smoke-focus.png`.

## Score

**Total: 7.9 / 10** (good)

| Dimension | Score | Why |
|---|---|---|
| Concept | 8 | A book spine that unfolds into Contents, and a desk that empties into one lit column: the vessel holds the prose. |
| Philosophy alignment | 8 | The chrome is quiet and type-led. Status and label are carried by ink tints rather than badges, and focus mode removes everything but the paragraph you're in. |
| Visual hierarchy | 8 | The serif prose comes first and UI type steps back. The kicker, title and body form a clear scale. The meters whisper in `--ink-3` at 12 px. |
| Craft quality | 7.5 | Radii, hairlines and tints are consistent and the light washi set holds its contrast. The motion is now one-directional. A few small items are still open (below). |
| Functionality | 8 | Saved, Not saved and conflict states read at a glance. Status is set from two places, and every flow works by keyboard (Ctrl+., Esc, Ctrl+,). |
| Originality | 7 | The spine and the lantern focus are distinctive. The Settings sheet and the menus are competent but conventional. |

The concept gate passes (8 > 5), so the total is not capped.

## Keep

- The spine (rail of tinted icon tiles plus the vertical title and total) unfolding into the Contents sheet, as in the demo.
- Status as ink: the tile tint, the row dot and the kicker chip all use the status's own dye (nezumi, ai, fuji, koke). No badges.
- Live styling: off the caret line the markup is simply gone. On it, the marks come back in `--ink-3`. The scene break `⁂` is centred.
- Focus mode: one 640 px column of 20 px Literata under the lantern glow, other paragraphs dimmed but still ≥ 4.5:1, and the "216 of 1,000 today" whisper with a 1 px line.
- The light washi theme: sumi ink, re-tuned dyes, and the same hierarchy as dark.
- Indonesian UI: "Daftar Isi", "kata", 1.000 grouping, with no layout breakage.

## Fix

### Fixed in this review

1. **Focus exit (and enter) layout jump** ⚡ important. *Fixed.*
   - **Current:** on exit, the text column snapped from x≈400 to x≈240, then slid back to x≈418. Enter did the reverse (418 → 540 → 400). The first exit frame showed all the text dimmed with no chrome.
   - **Problem:** the sheet width switched instantly (964 → 640 px) while the window grid animated, so the centred column moved both ways.
   - **Fix:** the sheet now centres a registered, transitioned `--sheet-span` (`@property`, 0.45 s, the same ease as the grid). The column's left edge moves in a straight line, 400 ↔ 418 px. While settling, the text column keeps its final width (one rewrap) and the margin tracks give way. The settle animation dips only to opacity 0.85 (was 0.55). The dim now fades out as the chrome fades in.
   - **Evidence:** `focus-exit.png` shows 9 distinct frames with the column at 414–418 px throughout. `focus-enter.png` shows 4 distinct frames in one direction.
2. **Settings sheet cut through the prose with no visible scrim** ⚡ important. *Fixed.*
   - **Current:** a 28 % black scrim, invisible on the dark ground. Words were cut mid-word at the sheet edge.
   - **Fix:** the scrim is now `color-mix(in oklch, var(--bg) 60%, transparent)` in both themes, so the prose recedes behind the sheet.
   - **Evidence:** `09-settings.png`, `13-light-settings.png`, `settings.png` baseline.
3. **Light-theme glow banding** ⚡ important. *Fixed; found in the real exe.*
   - **Current:** `--glow*` in light was a darker, saturated tint (`oklch(0.85 0.09 75 / 0.08–0.11)`). In WebView2 it showed as a stain with concentric rings, because each sRGB channel stepped at a different radius.
   - **Fix:** light glows are now a brighter, near-neutral pool, `oklch(0.99 0.02 85 / 0.5–0.7)`: lantern light on paper. The dark glows are unchanged and still match the demo.
   - **Evidence:** `12-light-focus.png`, `11-light-binder.png`, baselines `editor-light.png` and `binder-light.png`.
4. **`~~` marks drawn struck through** 💡 polish. *Fixed.*
   - **Current:** the marks inherited the line-through and read as "−−".
   - **Fix:** `highlight.ts` now strikes only the words between the marks. A new Vitest in `setup.test.ts` covers it.
   - **Evidence:** `06-editor-live.png`.
5. **Spine progress fill was a 1 px hairline** 💡 polish. *Fixed.* It is now a 2 px lantern fill on the 1 px rule, matching the margin meter (`binder-status.png`).

### Listed for M2 (with reasons)

6. **`##` shows when a scene opens** 💡.
   - **Why it happens:** the caret starts on line 1, which counts as active, so the markup shows. That is correct per DoD #1.
   - **Option for M2:** show markup only while the editor has focus. That changes the live-styling contract and its tests (`live.test.ts`, `live.spec.ts`), so it is a product decision rather than a fix.
7. **Settings Targets order** 💡.
   - **Current order:** show, session, then unit, project target and session target.
   - **Reason to keep it:** the controls are grouped by where each setting is saved, with the hints "Saved on this device" and "Saved in the project". The DoD's list order isn't a layout requirement.
   - **For M2:** revisit if user testing finds it confusing.
8. **The `⁂` scene break reads small** 💡. Try 1.25 em with `--ink-3` in M2, once real manuscripts show how often it appears.
9. **A toast covers the margin meter** 💡 (`05-conflict-toast-unsaved.png`). Toasts are transient. In M2, lift the toast stack above the meter's 64 px foot.

No ⚠️ fatal items.

## Quick wins (if there were five more minutes)

- [ ] Scene break glyph at 1.25 em.
- [ ] Toast stack `bottom: 72px` while the margin meter is shown.
- [ ] Try "markup only while the editor is focused" behind a flag and dogfood it.

## Verdict

M1b's exit bar is met: there are no ⚠️ fatal items. The three ⚡ important items (the focus motion jump, the Settings scrim and the light-glow banding) are fixed. The 💡 items are fixed or listed above for M2 with a reason. Still open: the user dogfoods the Windows exe (#27, manual).
