# Approved Timeline direction

**Date:** 2026-12-03
**Issue:** #30 (Dated Story Timeline)
**Chosen:** **Utsuwa Bookmaker's Chronology** — synthesized across three parallel design rounds (Opus, Sol, Neon), using **Neon v3** as the canonical base with wayfinding micro-features from **Opus v3**, breathing-room discipline from **Sol v3**, and Kalem's zero-chrome **Calendar Sheet** pattern.
**File:** `design/timeline/timeline-approved.html` (self-contained interactive reference; verified at 728 px Dark Sumi & Light Washi, 1280 px Desktop, and 390 px Android Phone)

## Core design rules

- **Anti-corporate Utsuwa craft:** Warm sumi/washi editorial bookmaker's instrument using the exact OKLCH tokens from `src/lib/styles/tokens.css`, Literata display/card titles, and tabular IBM Plex Sans dates. No sterile SaaS pill bars, no native `<select>` dropdowns, no heavy drop shadows.
- **Navigation:** Standalone **Timeline** room on the Left Spine (60 px rail on desktop with vertical book title; 56 px *"Spine at the thumb"* bottom bar on Android Phone 390 px), plus a quiet *"Open in Timeline"* jump from Plot's Story-order view. The top titlebar stays lean at 5 tabs.
- **Zero-chrome default + `Calendar Sheet`:** Mirrors Plot's `StructureSheet` (*"nothing shows when not used"*):
  - At rest on a Gregorian-only book: only one quiet underlined control (`Gregorian ▾`) in the header—no 4-calendar bar, no Dual Ruler toggle, and no multi-calendar block in the Margin.
  - Clicking `Gregorian ▾` opens the **Calendar Sheet**: choose primary calendar (`Gregorian`, ICU4X real-world calendars such as Japanese Era / Hijri / Chinese / Hebrew / Buddhist / Persian, `Relative (Day N)`, or `Custom Fantasy / Sci-Fi…` with an inline era/month/leap builder and presets), plus an optional **second calendar** (default `None`).
  - Only when a second calendar is enabled do the **Dual Ruler** and the companion **Second calendar** line in the Margin Date Ledger appear.
  - All dates are stored once in canonical form (`ISO` / canonical `(day, minute, precision)` coordinate); switching calendars only changes how they read.

## Visual & UX grammar to carry into the build

- **Horizon Era-Ribbon:** Whole-story span at the top with `--akari` brass lantern focus brackets, woven `--kaki` character lifespan threads, clickable era clusters, and hoverable pins that cross-highlight slips below.
- **Compressed-gap stitched map folds:** Silent multi-year stretches appear as shaded paper folds with cross-stitch seams piercing the lifespan tracks. Hovering previews the hidden span and interior milestones (e.g. a character birth inside the fold); clicking unfolds the stretch to scale; editing or adding dates dynamically rebuilds segments and splits folds.
- **Swimlanes & slips:** Inline underlined controls (*Arranged by* `Plotline · POV · Type · One lane`, `Lifespans`), Roman-numeraled lanes (`I–IV`), hairline diamond anchor stems, duration brackets, vertical `--akari` dotted simultaneous plumb-lines (`‖ 21:00`), compact `↳` echo slips (cross-highlighting primary slips on hover), computed `↩ Ch.II·1` manuscript flashback cues, fading dashed `circa` bands, and soft month bands.
- **Proofreader's red pencil (`--shu`):** Reserved strictly for continuity breaks — corner dog-ear, hand-drawn vermilion circle around post-death/pre-birth age tags, dotted `--shu` ghost tail extending past a character's death cap (`†`), and single-line wavy proofreader underline in the `qy.` Margin note with live **Mark as memory / Shift date** and **Undo**.
- **Wayfinding ("never feel lost"):**
  - **Resting Margin Overview:** When no slip is selected, shows **Continuity** alerts alongside **"Where the dates live"** counts (`Scene frontmatter`, `timeline.yaml`, `Codex`, `Unscheduled`).
  - **Orientation bar + 1-click escape hatches:** Appears whenever zoomed, filtered, or unfolded with immediate **Show whole story / Clear filter / Fold empty years** controls.
  - **Writer workflow drawers:** Collapsible **Unscheduled** tray (with live fold-split placement preview), quiet inline **Filter**, quick **`+ Add event`** (`timeline.yaml`), and plain-language **`?` Guide & Shortcuts** sheet.
  - **Custom viewport-clamped Utsuwa tooltips** (zero raw `title=""` attributes), interactive **lifespan scrubbing** (live cursor age + scene spotlighting), full keyboard navigation (`←/→/↑/↓`, `Enter`, `[/]`, `/`, `U`, `N`, `Cmd/Ctrl+Z`, `?`, `Esc`), and **swipe-down-to-close** + 44 px touch targets on Android Phone.

## Phased build plan (locked on #30)

- **Phase 1:** Canonical `(day, minute, precision)` coordinate + `icu_calendar` (real-world calendars) + custom fantasy engine in `kalem.yaml`; scene `meta.when`/`when_end` (auto-syncing `story_date`/`story_sort`), Codex `born`/`died`/`date`, and `timeline.yaml`; standalone Timeline room with compressed-gap horizontal swimlanes (desktop/tablet), vertical rail (phone), switchable lanes, character lifespan bars + auto-ages + continuity badges, form-based Date Ledger, and Calendar Sheet.
- **Phase 2:** Canvas direct manipulation (drag-to-reschedule and drag-edge span resizing), simultaneous Dual Calendar Ruler (when a second calendar is opted in), and Story-vs-Manuscript jump/flashback cross-links.

## Copy amendment (2026-12-14, Utsuwa UX refinement F10/F22)

- Writer-facing copy replaces internal file and frontmatter syntax in the Margin Overview, Event drawer, and slip badges: `Scene frontmatter when:` → **From scenes**, `timeline.yaml` / `yaml` → **Story events** / **Event**, and `qy.` carries an accessible `Continuity query` tooltip (`<abbr>` + `use:tip`) without duplicating `"Continuity"`. The Horizon summary singularizes `1 era` vs `{n} eras`.
