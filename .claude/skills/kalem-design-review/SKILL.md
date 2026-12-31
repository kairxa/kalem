---
name: kalem-design-review
description: Review Kalem's visual design against Utsuwa. Capture the affected views in mock mode, compare them with the approved direction and screenshot baselines, and score them with the Huashu critique method.
---

# Kalem design review

## UI change workflow (tier first)

> **Core invariant:** Every changed action must be reachable when allowed, harmless when forbidden, recoverable after interruption, and proven by a check that would have caught the original failure. Done means the surface's main job is visible on open, Help matches the screen in both languages, and someone has inspected the final rendered pixels.

Pick a tier by risk before editing:

| Tier | Scope | Path |
|---|---|---|
| **S** | Local copy, spacing, icon, single-component visual bug (no new overlay, shortcut, or entry point) | `2 → 3` (affected states only) `→ 5` |
| **M** | New control, moved/renamed entry point, changed menu, local stateful behavior | `1 → 2 → 3 → 4` (user shots) `→ 5` |
| **L** | New surface/mode, shared chrome/navigation, overlay/stacking, shortcut, or async/persistence UI | Full `1 → 2 → 3 → 4` (Council + chaos monkeys + user shots) `→ 5` |

Moving or renaming an entry point is always at least **M**.

1. **Frame the contract (1 page max — `M`/`L`).**
   - State the surface's **main job** (and confirm it stays visible on open; treat menu chunking `≤ 4` as a heuristic, not a rigid law) and what gets demoted.
   - Write an **Entry-Point & State-Guard Matrix**: Desktop (`1440` + `1920`), Narrow (measured `<808px` desk width), Phone Portrait (`360`/`412`), Phone Landscape (`844×390`), Tablet (when touching shell/rooms/sheets), Quick Switcher (`Ctrl+P`/`>`), Shortcuts (macOS + Win/Linux), Help (`en`/`id`), plus **allowed outcomes, forbidden states, and recovery** (Focus, Chapter Flow, non-prose/Comic, empty book, modal open, close/reopen, session/book switch).
   - For any overlay/popover/sheet/drawer, lock its **Overlay & Focus Contract**: portal/stacking layer (`@attach portal` if inside `z-index`/`transform`/`overflow` chrome), `inert` never wraps the overlay, Escape (`navigation.ts`) + Android Back (`src/lib/mobile/back.ts`) single-layer unwind parity, focus-restore target, and `LAZY_VIEWS` marker for `scripts/check-bundle.ts`.
   - For **L**, run a [kalem-council](../kalem-council/SKILL.md) Design/Plan Grill (≥ 8.5/10) before building.

2. **Reproduce, build, and guard (same pass).**
   - For behavioral bugs, write a **failing regression test first**; test both the forbidden action and the nearest permitted action.
   - Implement behavior + EN/ID i18n + Help & bundled guide copy (`GUIDE_VERSION`) + `LAZY_VIEWS` marker together. When moving or renaming a control, **grep both languages and all platform variants (`android`, `androidTopBar`, `entries-sync.json`) for its old name and location**.
   - Keep Svelte 5 & async hygiene (`$derived` over `$effect`, `untrack()` on side-effect writes, promise-identity or generation guards on async ops & lazy hosts).
   - Run cheap mechanical checks **before** visual polish so layout/bundle refactors don't invalidate screenshots:
     ```bash
     bun run check && bun run lint:oxlint && bun run test
     bun scripts/lint-i18n.ts && bun run build && bun scripts/check-bundle.ts dist
     ```

3. **Look, break, and polish (pixels + live interaction — max 2 polish rounds before rethinking).**
   - Render the **default and most crowded states** (e.g., Focus with Veil on, long book titles, large counts, phone IME open via `__kalemOnImeInset`) across `1440×900`, `1920×1080` + `?seed=empty`, tightest phone `360×800` in **Indonesian**, `844×390` landscape, and any changed breakpoint edge (`edge` & `edge + 1px`), covering Dark, Light, and Glass (`axeOnGlass()`) once each (don't multiply every combination). Run `scripts/webkitgtk-probe.py` when introducing non-trivial CSS (`:has()`, `backdrop-filter`, `@property`, `dvh/svh`).
   - Run `impeccable` / visual critique on rendered pixels + source: main job visible on open, `scrollWidth <= clientWidth` on key labels (not only the document), one icon per meaning and one term per feature across surfaces, `≥ 44px` touch targets on mobile, uniform `1px` Utsuwa borders.
   - Exercise real transitions: reach from every entry point, test `!el.closest('[inert]')` and `elementFromPoint` on interactive controls, close/reopen, switch scene/book, resize/rotate across breakpoints while open, and unwind via Escape + Android Back. Fix → **recapture**.

4. **Challenge, Council sign-off, and user pixel check (pre-gate).**
   - Turn every discovered bug into a deterministic regression. For **L** or shared-chrome edits, run the shared sentinel E2E specs (`spine.spec.ts`, `modal-isolation.spec.ts`, `quick-switcher.spec.ts`, `responsive-narrow.spec.ts`, `wide-desktop.spec.ts`, `e2e/phone/mobile-ux-invariants.spec.ts`), `bun e2e/burn-in.ts` on new/changed specs, and Desktop + Phone chaos monkeys across `≥ 3` seeds (`KALEM_MONKEY_SEED`).
   - Complete [kalem-council](../kalem-council/SKILL.md) pre-gate code review (`land now`) for **L** / risky diffs, and show the user 3–6 before/after screenshots (including the most crowded state) **before** running the final commit gate so taste or review changes don't force a second gate.

5. **Freeze, gate once, and land.**
   - Freeze the tree and run **one** commit gate via [kalem-verify](../kalem-verify/SKILL.md) (`scripts/disk-guard.sh && scripts/gate.sh`), inspecting executed specs/skips/results (`e2e-shadow.json`). When visual baselines intentionally change, regenerate them on Ubuntu 24.04 (`kalem-grid-e2`), update `e2e/meta/rebaselines.ts` and `scripts/fetch-baselines.sh`, commit with `git commit -s` (DCO), gate, push, and then run `bun run baselines:prune` so R2 keeps only `main` + `release/*`. Any later visual or behavioral edit loops back to Step 3/4 before committing.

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
