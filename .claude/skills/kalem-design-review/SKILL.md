---
name: kalem-design-review
description: Review Kalem's visual design against Utsuwa. Capture the affected views in mock mode, compare them with the approved direction and screenshot baselines, and score them with the Huashu critique method.
---

# Kalem design review

## Capture the views

Use the [Playwright setup and disk guard](../kalem-verify/SKILL.md#mocked-ui-in-chromium). From the root, take fresh shots:

```bash
bun run e2e --project=review --project=review-ai
bun run e2e e2e/app/visual.spec.ts -g motion
```

Run the motion command when motion is in scope. Keep the review PNGs before another run clears the output directory.

- Review shots go to `test-results/design-review/` by default, or to `design-review/` inside `KALEM_E2E_OUT`. Both projects start at 1440 × 900. Individual tests may resize the viewport or change the scene, language, or theme.
- Find the view and PNG name in the [plain shot spec](../../../e2e/review/shots.spec.ts) or [AI shot spec](../../../e2e/ai/shots.spec.ts). The [shot helper](../../../e2e/review/shot.ts) gives the output rule. Add an affected view to its shot spec if it needs a repeatable capture.
- For motion, use the [frame strip recipe](../kalem-verify/SKILL.md#motion-and-frame-strips). Open every PNG that supports a finding.

## Compare with the approved design

- Start with the [approved Utsuwa direction](../../../design-demos/direction-approved.md) and the [interactive demo](../../../design-demos/3-designer.html). Use the [demo shots](../../../design-demos/shots/) for Write, Focus, and the corkboard.
- For **Android phone and tablet** views, also compare against the [approved mobile direction](../../../design/mobile/direction-mobile-approved.md) (Direction A "Spine at the thumb" + optional Direction C "Notes under the line" toggle in both the Margin sheet header and Settings › General) and [a-spine-at-the-thumb.html](../../../design/mobile/a-spine-at-the-thumb.html). Check:
  - **Phone portrait (412×839, floor 360×800):** 56 px bottom spine with Saved/Sync/progress visible even while adding comments; selection turns spine into format bar without overlapping Android's selection bar; half-height Margin sheet with vermilion reserved for comments; Codex card at the thumb; Focus mode touch exit ("Return to the desk") bottom-left; desktop-only views show "Open this on your computer"; 44 px touch hit areas and always-visible "⋯".
  - **Phone landscape (1067×493):** 72 px left spine rail, 560 px reading column, right-thumb Saved/progress/Margin cluster; sheets unfold from their side.
  - **Tablet portrait (825×1318):** 64 px bottom spine holding tablet views (Write, Corkboard, Names, Plan, History); floating Contents/Margin sheets; Codex card under the tapped line; touch drag handles on scenes/cards.
  - **Tablet landscape (1318×825):** near-desktop layout with standing spine, full right margin with proof leaders, no window buttons, 44 px touch hit areas, and seamless DeX resize transitions.
- Check the manuscript first, then the spine, margin leaders, sheets, and controls. Check type, spacing, and colour against the [tokens](../../../src/lib/styles/tokens.css) and [typography](../../../src/lib/styles/typography.css). Check focus contrast and the languages and themes affected by the change.
- **Card & rounded-control border rule (mandatory):** Never use a thick/curved one-sided accent highlight (`border-left: 2px–4px solid ...` or one-sided `box-shadow: inset ...` on left, right, top, or bottom) on cards, buttons, or any rounded container (`border-radius ≥ 2px` — banned as a Fatal/Important design defect and mechanically checked by `src/lib/themes/uiInvariants.test.ts`). Cards must follow Corkboard's Utsuwa card language ([Card.svelte](../../../src/lib/components/board/Card.svelte)): crisp `3px` corners, full `1px` perimeter border (`var(--line-soft)` resting, `color-mix(in oklch, var(--akari) 55%, transparent)` when open/active), grounded subtle paper shadow, optional `OPEN` corner tag on the top border, and horizontal internal hairlines or ink dots for category/status.
- **Wide-desktop (`1920×1080`) & empty-book check (mandatory):** Always verify changed rooms on both a wide monitor (`1920×1080`) and an empty new project, not only `1440×900` on the sample book. Every multi-view `RoomSwitch` must stay left-anchored beside `.room-kicker` with zero `(x, y)` jump across sub-views, and no primary room action or toolbar may be stranded on the far right edge (`e2e/app/wide-desktop.spec.ts`).
- Compare with [plain baselines](../../../e2e/__screenshots__/app/visual.spec.ts/) and [AI baselines](../../../e2e/__screenshots__/ai/visual.spec.ts/). For intended changes, follow the [baseline ledger recipe](../kalem-verify/SKILL.md#screenshots-and-baselines).
- Review the agreed scope in [ARCHITECTURE.md §12](../../../docs/ARCHITECTURE.md). Record deferred features separately from defects in the delivered views.

## Score and report

Read `~/.agents/skills/huashu-design/references/critique-guide.md` when that skill is installed. State the concept in one sentence and score it from 0–10. A concept score of 5 or less caps the total at 6.0. Give one sentence and a 0–10 score for each execution dimension.

1. Philosophy alignment with Utsuwa.
2. Visual hierarchy and the place of the prose.
3. Craft, including alignment, contrast, and spacing.
4. Functionality, including state, affordances, and keyboard use.
5. Originality of the spine, sheet, and margin treatment.

Start with the score and the screenshot paths. Then give **Keep**, **Fix**, and **Quick Wins**. Rank fixes ⚠️ fatal, ⚡ important, or 💡 polish. Give the current state, the problem, and the fix with a concrete token or measurement. Include up to three short wins.

For a milestone review, resolve all fatal items. Fix important items or give a reason for carrying them forward. When a target score bar is set for a multi-reviewer panel, every reviewer on the panel must reach or exceed that bar before moving to the commit gate; once a reviewer meets the bar, they do not need to be included in subsequent rounds. Save the review as `docs/reviews/<milestone>-design-review.md` with a verdict and the open items. See the [review archive](../../../docs/reviews/). Keep edits separate from the review. When asked to fix an issue, capture and cite the before and after views.
