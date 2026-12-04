---
name: kalem-design-explore
description: Run a multi-model interactive HTML design exploration (parallel prototypes + synthesis rounds + canonical blend) before implementing a major new Kalem view or overhaul.
---

# Kalem multi-model design exploration

Use this workflow **before writing production code** for any major new Kalem room or UI overhaul (for example Timeline `#30` or Plot/Plan `#49`).

## 1. Align on constraints first

Before generating mockups, align with the maintainer on:
- Core user workflows and data invariants (on-disk schema, zero-chrome defaults, Sync/No-AI rules).
- Target viewports (Desktop ≥ 1280 px, narrow desktop ~728–900 px, Tablet portrait/landscape, and Android phone 390 px when applicable).
- Existing Utsuwa tokens (`src/lib/styles/tokens.css`: Dark Sumi + Light Washi), typography (Literata + IBM Plex Sans/Mono), and sibling views (`design-demos/direction-approved.md`, `design/timeline/direction-timeline-approved.md`, `design/plot/direction-plot-approved.md`, `design/mobile/direction-mobile-approved.md`).

## 2. Parallel multi-model prototype rounds

Run **2–3 independent frontier models in parallel** to produce self-contained interactive HTML prototypes in scratch space (never modifying tracked repo files during exploration):

- **Self-contained HTML constraints:**
  - Zero external URLs, zero base64 fonts, zero `title=""` tooltips (use custom viewport-clamped Utsuwa tooltips).
  - Never use `vh`, `dvb`, or `height: 100%` on `html` or `body` (incompatible with inline preview framing).
  - Exact OKLCH tokens from `src/lib/styles/tokens.css`, honoring both Dark Sumi and Light Washi with a quiet specimen toggle.
  - Include real interactive state (selection, Margin inspector, keyboard shortcuts, Undo, drawers/sheets, and responsive/mobile mode toggle where applicable).
- **Verify every prototype with `html_preview` before showing it:**
  - Check Desktop (1280 px), narrow (728 px Dark + Light), and Tablet/Phone viewports.
  - Confirm `0` console errors, no horizontal overflow, and no clipped titles or labels.
- **Render inline with `html_render`** so the maintainer can inspect and interact with the candidates directly.

## 3. Synthesize & converge (Rounds 2–3 → Canonical Blend)

- Collect maintainer feedback and cross-pollinate the strongest micro-UX and visual details across candidates into a follow-up round.
- Converge on one **canonical blend**: pick the strongest structural base and cherry-pick verified micro-UX gems from the other candidates without bloating chrome.
- Re-verify the final canonical HTML across all required viewports and color schemes (`0` console errors).

## 4. Archive & hand off to implementation

Once the maintainer approves the canonical prototype:
1. Archive the self-contained HTML and a concise direction record in `design/<surface>/`:
   - `design/<surface>/<surface>-approved.html`
   - `design/<surface>/direction-<surface>-approved.md`
2. Record the locked design summary on the tracking GitHub issue (`#N`).
3. Gate and commit the archive before implementation starts; implementation workers treat the archived HTML + direction record as the visual source of truth alongside [kalem-design-review](../kalem-design-review/SKILL.md).
