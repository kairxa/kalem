---
name: Kalem
description: Warm charcoal-and-paper writing studio built around plain stationery, crisp index cards, and readable book typography.
colors:
  lantern-amber: "oklch(0.8 0.125 68)"
  red-pencil: "oklch(0.71 0.13 32)"
  persimmon-ink: "oklch(0.77 0.09 52)"
  moss-ink: "oklch(0.76 0.075 140)"
  draft-indigo: "oklch(0.73 0.075 240)"
  wisteria-ink: "oklch(0.77 0.07 310)"
  ochre-folder: "oklch(0.77 0.07 85)"
  celadon-ink: "oklch(0.76 0.06 190)"
  slate-neutral: "oklch(0.67 0.01 75)"
  charcoal-rail: "oklch(0.138 0.005 70)"
  charcoal-ground: "oklch(0.158 0.006 70)"
  charcoal-drawer: "oklch(0.18 0.007 72)"
  charcoal-raised: "oklch(0.212 0.008 74)"
  charcoal-hover: "oklch(0.24 0.009 74)"
  hairline-soft: "oklch(0.228 0.007 72)"
  hairline: "oklch(0.285 0.008 72)"
  paper-ink: "oklch(0.91 0.016 82)"
  secondary-ink: "oklch(0.77 0.012 78)"
  muted-ink: "oklch(0.64 0.01 75)"
  receded-ink: "oklch(0.625 0.008 72)"
typography:
  room-title:
    fontFamily: "'Literata Variable', 'Literata', 'Noto Serif', Georgia, 'Times New Roman', serif"
    fontSize: "38px"
    fontWeight: 400
    lineHeight: 1.12
    letterSpacing: "-0.012em"
    fontVariation: "'opsz' 60"
  sheet-title:
    fontFamily: "'Literata Variable', 'Literata', 'Noto Serif', Georgia, 'Times New Roman', serif"
    fontSize: "21px"
    fontWeight: 400
    lineHeight: 1.3
    letterSpacing: "-0.005em"
  prose:
    fontFamily: "'Literata Variable', 'Literata', 'Noto Serif', Georgia, 'Times New Roman', serif"
    fontSize: "18px"
    fontWeight: 400
    lineHeight: 1.66
    fontVariation: "'opsz' 18"
  ui-body:
    fontFamily: "'IBM Plex Sans', 'Segoe UI', system-ui, -apple-system, 'Noto Sans', sans-serif"
    fontSize: "14px"
    fontWeight: 400
    lineHeight: 1.45
  ui-control:
    fontFamily: "'IBM Plex Sans', 'Segoe UI', system-ui, -apple-system, 'Noto Sans', sans-serif"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: 1.4
  label-caps:
    fontFamily: "'IBM Plex Sans', 'Segoe UI', system-ui, -apple-system, 'Noto Sans', sans-serif"
    fontSize: "12px"
    fontWeight: 400
    lineHeight: 1.4
    letterSpacing: "0.09em"
rounded:
  card: "3px"
  sm: "4px"
  btn: "6px"
  lg: "8px"
  sheet-float: "14px"
  sheet: "16px"
  pill: "999px"
spacing:
  room-top: "44px"
  room-x: "60px"
  room-x-end: "64px"
  margin-gap: "48px"
  sheet-pad: "16px 22px 32px"
  card-pad: "14px 16px"
components:
  button-action:
    backgroundColor: "transparent"
    textColor: "{colors.lantern-amber}"
    typography: "{typography.ui-control}"
    rounded: "{rounded.btn}"
    padding: "5px 14px"
  button-action-hover:
    backgroundColor: "color-mix(in oklch, oklch(0.8 0.125 68) 12%, transparent)"
    textColor: "{colors.paper-ink}"
  button-danger:
    backgroundColor: "transparent"
    textColor: "{colors.red-pencil}"
    typography: "{typography.ui-control}"
    rounded: "{rounded.btn}"
    padding: "5px 14px"
  button-cancel:
    backgroundColor: "transparent"
    textColor: "{colors.secondary-ink}"
    typography: "{typography.ui-control}"
    rounded: "{rounded.btn}"
    padding: "5px 10px"
  button-cancel-hover:
    backgroundColor: "{colors.charcoal-raised}"
    textColor: "{colors.paper-ink}"
  room-switch:
    backgroundColor: "transparent"
    textColor: "{colors.muted-ink}"
    typography: "{typography.ui-control}"
    padding: "2px 0"
  room-switch-active:
    textColor: "{colors.paper-ink}"
  card-index:
    backgroundColor: "{colors.charcoal-drawer}"
    textColor: "{colors.paper-ink}"
    rounded: "{rounded.card}"
    padding: "{spacing.card-pad}"
  input-inline:
    backgroundColor: "{colors.charcoal-ground}"
    textColor: "{colors.paper-ink}"
    typography: "{typography.ui-body}"
    rounded: "{rounded.sm}"
    padding: "4px 8px"
  toast:
    backgroundColor: "{colors.charcoal-raised}"
    textColor: "{colors.paper-ink}"
    typography: "{typography.ui-control}"
    rounded: "{rounded.lg}"
    padding: "11px 10px 11px 14px"
---

# Design System: Kalem

## Overview

**Creative North Star: "The Bookmaker's Table"**

Kalem is designed like an uncluttered writing and bookmaking table: warm paper and dark charcoal surfaces, plain hairline stationery, crisp index cards, and readable book type that hold long-form novels and manga storyboards without competing with the draft. Controls sit quietly at the edges until called upon, then step back as soon as the writer returns to typing.

Every visual decision serves sustained reading and drafting rather than dashboard spectacle. Kalem explicitly rejects filled blue SaaS call-to-action buttons, neon status pills, thick decorative sidebars on rounded cards, developer/IDE chrome, and gratuitous animations. Light and dark appearances share one calibrated warm neutral ladder (charcoal ink on dark, warm paper on light) so switching themes changes the lighting on the table without changing its layout or voice.

**Key Characteristics:**
- Warm OKLCH neutral ladder (`hue 70–82`) across both default dark charcoal and warm paper light themes.
- Strict color discipline: Lantern Amber marks only where you are, while muted editorial inks classify story statuses, codex kinds, and revision rounds.
- Optical-sized book serif (`Literata Variable`) for manuscript prose and room titles paired with clean `IBM Plex Sans` for quiet UI chrome.
- Unified spatial grammar: one 68 px left Spine for rooms, one consistent room header offset (`44 px` desktop, `32 px` narrow), and tonal layering with hairlines instead of heavy drop shadows.

## Colors

Kalem uses a warm neutral foundation paired with nine restrained editorial inks calibrated in OKLCH so every ink reads at ≥ 4.5:1 contrast on its ground in both dark and light themes (`src/lib/styles/tokens.css`, `src/lib/themes/builtin/`).

### Primary

- **Lantern Amber** (`oklch(0.8 0.125 68)` dark / `oklch(0.51 0.115 60)` light; `--akari`): Marks location and active focus only — the editor caret, active Spine bar, open scene marker, session progress filament, active focus ring (`85%` mix, `2px` wide), text selection wash (`26%` mix), and hairline primary sheet actions.

### Secondary

- **Red Pencil** (`oklch(0.71 0.13 32)` dark / `oklch(0.54 0.15 32)` light; `--shu`): Inline comments, urgent error dots, unsaved-warning states, and destructive confirmation actions.
- **Persimmon Ink** (`oklch(0.77 0.09 52)` dark / `oklch(0.535 0.105 50)` light; `--kaki`): Character entries, Codex cast accents, and fourth revision round marks.
- **Moss Ink** (`oklch(0.76 0.075 140)` dark / `oklch(0.515 0.09 140)` light; `--koke`): Places, `Done` scene status, and inserted text highlights in History diffs (`16%` tint wash with solid underline).
- **Draft Indigo** (`oklch(0.73 0.075 240)` dark / `oklch(0.505 0.09 245)` light; `--ai`): `Draft` status, Research notes, comic/script file icons, and first revision round marks.
- **Wisteria Ink** (`oklch(0.77 0.07 310)` dark / `oklch(0.515 0.09 310)` light; `--fuji`): `Revised` status, Lore entries, Collections, and second revision round marks.
- **Ochre Folder** (`oklch(0.77 0.07 85)` dark / `oklch(0.525 0.08 80)` light; `--kuchiba`): Binder folders, Plot column hover highlights, and third revision round marks.
- **Celadon Ink** (`oklch(0.76 0.06 190)` dark / `oklch(0.5 0.07 195)` light; `--seiji`): Codex items and props (kept distinct from Lantern Amber so items never compete with location cues).
- **Slate Neutral** (`oklch(0.67 0.01 75)` dark / `oklch(0.52 0.01 75)` light; `--nezumi`): `To Do` status, Trash items, and struck-through deletions in History diffs.

### Neutral

- **Charcoal Rail** (`oklch(0.138 0.005 70)` dark / `oklch(0.93 0.014 80)` light; `--bg-rail`): Recessed leftmost 68 px Spine and subtle table header bands.
- **Charcoal Ground** (`oklch(0.158 0.006 70)` dark / `oklch(0.96 0.012 82)` light; `--bg`): Primary desk canvas behind prose, boards, and grids.
- **Charcoal Drawer** (`oklch(0.18 0.007 72)` dark / `oklch(0.945 0.013 80)` light; `--bg-drawer`): Contents drawer, sliding sheets (Settings, Compile, Confirm), and resting index card ground.
- **Charcoal Raised** (`oklch(0.212 0.008 74)` dark / `oklch(0.935 0.013 79)` light; `--bg-raise`): Interactive controls, menus, popovers, toasts, and elevated card surfaces.
- **Charcoal Hover** (`oklch(0.24 0.009 74)` dark / `oklch(0.92 0.014 78)` light; `--bg-hover`): Subtle pointer hover state on buttons, rows, and list items.
- **Hairline Soft** (`oklch(0.228 0.007 72)` dark / `oklch(0.895 0.012 80)` light; `--line-soft`) and **Hairline** (`oklch(0.285 0.008 72)` dark / `oklch(0.85 0.013 78)` light; `--line`): 1 px structural dividers, sheet edges, and resting control borders.
- **Paper Ink** (`oklch(0.91 0.016 82)` dark / `oklch(0.25 0.012 70)` light; `--ink`): Primary prose and headings.
- **Secondary Ink** (`oklch(0.77 0.012 78)` dark / `oklch(0.38 0.012 72)` light; `--ink-2`): Supporting body text, synopses, and inactive control copy.
- **Muted Ink** (`oklch(0.64 0.01 75)` dark / `oklch(0.475 0.012 75)` light; `--ink-3`): Uppercase labels, kickers, metadata, and word counts (always ≥ 4.5:1 on `--bg`).
- **Receded Ink** (`oklch(0.625 0.008 72)` dark / `oklch(0.515 0.01 75)` light; `--ink-dim`): Reserved solely for dimmed non-active paragraphs in Focus mode.

### Named Rules

**The One-Location Rule.** Reserve Lantern Amber strictly for "where you are" (active room bar, open scene, editor caret, focus ring, progress filament, and primary hairline sheet confirmations). Never use Lantern Amber for decorative icons, secondary categories, or general marketing badges.

**The Hairline-Over-Fill Rule.** Primary actions use a 1 px tinted hairline (`55%` Lantern Amber or Red Pencil border on a transparent fill) that washes gently to `12%` with full Paper Ink text on hover/focus (`≥ 4.5:1` across every built-in theme). Never ship solid bright-blue or saturated filled buttons.

**The Instant Theme Rule.** Switching themes (`:root[data-theme-switching]`) disables transitions for two frames so colors snap cleanly without muddy cross-fades across neutrals.

**The No-Curly-Inset Rule.** Never apply a one-sided colored inset shadow (`box-shadow: inset ...` on left, right, top, or bottom) or thick curved side/bottom border to any rounded element (`border-radius ≥ 2px`), nor a thick top border (`≥ 2px`) on elements with `border-radius ≥ 4px` (flat `2px` plotline-dye top edges are permitted only on crisp `≤ 3px` index slips). Mechanically enforced by [uiInvariants.test.ts](src/lib/themes/uiInvariants.test.ts) and [wide-desktop.spec.ts](e2e/app/wide-desktop.spec.ts).

**The Left-Anchored Room Header Rule.** Every multi-view room places its `RoomSwitch` directly beside `.room-kicker` on the left at `--room-x`, keeping sub-view tabs locked to the same `(x, y)` with zero jump and keeping primary room actions/toolbars left-anchored near the heading rather than stranded across `1920px+` screens via `justify-content: space-between`. Switching Spine rooms automatically closes Search so two primary navigation contexts never appear active at once. Mechanically enforced by [uiInvariants.test.ts](src/lib/themes/uiInvariants.test.ts) and [wide-desktop.spec.ts](e2e/app/wide-desktop.spec.ts).

## Typography

**Display & Manuscript Font:** `Literata Variable` (bundled; fallback `'Literata', 'Noto Serif', Georgia, 'Times New Roman', serif`) sets all room titles, scene headings, card titles, and manuscript prose with optical sizing enabled.
**UI Chrome Font:** `IBM Plex Sans` (bundled; fallback `'Segoe UI', system-ui, -apple-system, 'Noto Sans', sans-serif`) handles navigation, labels, tables, controls, and numeric readouts with `font-variant-numeric: tabular-nums` and `font-synthesis: none`.
**Keyboard & Code Font:** `IBM Plex Mono` (fallback `ui-monospace, monospace`) sets `<kbd>` shortcut badges and monospace references.

### Hierarchy

- **Room Title** (400, `38px`, line-height `1.12`, tracking `-0.012em`, `'opsz' 60`): Primary `<h1>` across Write, Board, Plot, Codex, Names, History, and Plan — positioned `14px` beneath the `22px` room kicker so switching rooms never shifts header height.
- **Sheet Title** (400, `21px`, line-height `1.3`, tracking `-0.005em`): Dialog and drawer headings (`ConfirmSheet`, `SettingsSheet`, `CompileSheet`) in Literata serif.
- **Manuscript Prose** (400, `18px` default user-adjustable, line-height `1.66`, `'opsz' 18`, measure `680px` desk / `640px` Focus): Long-form drafting body supporting both book-indented and spaced paragraph styles (plus bundled Atkinson Hyperlegible option).
- **UI Body** (400, `14px`, line-height `1.45`): Tree rows, settings descriptions, dialog copy, and table cells.
- **UI Control** (400, `13px`, line-height `1.4`): Buttons, `RoomSwitch` options, menus, and toast notifications.
- **Label Caps** (400, `12px`, line-height `1.4`, tracking `0.09em`, uppercase, Muted Ink): Section heads, room kickers, and Inspector field labels.
- **Mobile Touch Steps:** Compact mobile layouts add a `11px` floor for bottom-bar labels and section kickers (never shrinking below `11px` even at `320px`), `15px` for touch form rows and sheet body copy, and responsive `19px–36px` Literata headings.

## Layout

Kalem's desktop shell is a strict multi-column workspace locked to full viewport height (`overflow: hidden` on `html, body`) with independent room scrolling:

- **Title bar:** `36px` tall (`--titlebar-h`), holding the wordmark, `Book Title ▾` dropdown, room-aware breadcrumb, save/retry status, Revision pill, compact tools (`Format`, `Compile`, `Focus`, `?` Help, `Settings`), and window controls.
- **Spine:** `68px` wide (`--spine-w`; narrows to `54px` below `520px` on desktop), housing the Contents toggle, the five room tiles (`Write`, `Board`, `Plot`, `Codex`, `History`), Search, and the vertical book-spine progress filament.
- **Contents drawer:** `300px` wide (`--sheet-w`), docked beside the desk at `≥ 900px` and promoted to a transient overlay drawer with a scrim (`inert` desk) below `900px` without mutating the writer's saved desktop preference.
- **Write desk & margin:** Centered `680px` prose column (`--text-w`, tightening to `640px` in Focus mode via animated `@property --sheet-span`) plus a `48px` gap (`--margin-gap`) and a `236px` right margin (`--margin-w`) holding Synopsis, Inspector, Codex cards, and margin comments; below `1180px` the right margin folds cleanly so prose keeps full measure.
- **Room inset grammar:** Every room starts `44px` below the title bar (`--room-top`) with `60px` left / `64px` right padding (`--room-x`, `--room-x-end`), tightening uniformly to `32px` top / `24px` horizontal inset at `≤ 900px`.
- **Responsive breakpoints:** `1740px` (AI panel docks beside full desk), `1180px` (desktop Write right margin folds; Android/iPad `tablet-land` desktop shell activates at `≥ 1180px` in landscape with docked right Margin and Comic Studio), `1060px` (Plot Pacing margin stacks below grid and defaults closed), `900px` (Contents becomes transient overlay; room insets tighten), `760px` (Titlebar collapses secondary tools into `⋯` overflow), `520px` (narrow desktop Spine), and compact Android phone/tablet layouts (`data-platform="android"`) with `≥ 44px` touch targets and docked landscape tablet Margin (`≥ 820px` landscape).

## Elevation & Depth

Kalem relies primarily on **tonal layering** (`Charcoal Rail` → `Charcoal Ground` → `Charcoal Drawer` → `Charcoal Raised`) separated by `1px` hairlines (`--line-soft`, `--line`), plus a barely perceptible warm radial lamp pool behind the prose column (`--glow`, `--glow-focus`, `--glow-welcome`) that softens dark charcoal without creating rings or glare.

Drop shadows are strictly reserved for floating layers that cross above content or physically lift on hover:

**Shadow Vocabulary:**
- **Drawer & Sheet Edge Shadow** (`12px 0 32px -24px var(--shadow)` for left overlay Contents; `-12px 0 32px -24px var(--shadow)` for right sliding sheets `ConfirmSheet`, `SettingsSheet`, `CompileSheet`): Anchors transient panels over dimmed scrims (`60%` `--bg`).
- **Floating Popover & Toast Shadow** (`0 14px 30px -18px var(--shadow)`): Used on `Toasts`, `Select` popups, and `RowMenu` context menus so small overlays separate cleanly from dense lists.
- **Index Card Hover Lift** (`transform: translateY(-3px)` with soft ambient shadow): Reserved for Corkboard cards on hover/drag to echo physical index cards on a desk.

**The No-Glow-Halo Rule.** Focus visibility uses crisp `2px` outlines (`--focus-ring-width: 2px solid var(--focus-ring)`) with `1px–4px` offset rather than blurry neon drop shadows.

## Shapes

Corner radii follow a deliberate six-step hierarchy matching each element's physical metaphor (`src/lib/styles/tokens.css`):

- **Crisp Index Cards (`3px`, `--radius-card`):** Corkboard cards, Plot cards, Codex cards, and Family Tree cards keep sharp stationery corners with a thin `1px` status/ink top rule — never pillowy rounded tiles or thick left accent bars.
- **Compact Inline Controls (`4px`, `--radius-sm`):** Keyboard badges (`<kbd>`), inline rename inputs, small icon buttons, and close buttons.
- **Quiet Buttons (`6px`, `--radius-btn`):** Sheet actions (`.btn-action`, `.btn-cancel`), form controls, and standard interactive triggers.
- **Popovers, Toasts & Touch Surfaces (`8px`, `--radius-lg`):** Floating `Toasts`, `Select` dropdowns, mobile navigation pills, and modal cards.
- **Mobile Floating & Docked Sheets (`14px`, `--radius-sheet-float`; `16px`, `--radius-sheet`):** Bottom-anchored phone sheets (`Contents`, `Margin`, `Rooms`, `CodexCard`, `CommentComposer`) use `--radius-sheet` on top corners; floating landscape/tablet popovers and detached cards use `--radius-sheet-float`.
- **Hairline Pills (`999px`, `--radius-pill`):** Status dots, Revision pills, and keyword chips.

## Components

### Buttons (`.btn-action`, `.btn-action.danger`, `.btn-cancel`)
Quiet hairline triggers that never shout above the prose.
- **Shape & spacing:** `6px` radius (`--radius-btn`); primary action uses `5px 14px` padding with a `1px` `55%` Lantern Amber hairline (`Red Pencil` for `.danger`); Cancel sits first on the left of right-aligned `.sheet-actions` (`8px` gap) with `5px 10px` padding and no border.
- **States:** Hover/focus washes primary buttons with `12%` accent tint and flips text to full Paper Ink; Cancel hovers to `Charcoal Raised`; disabled drops to `0.45` opacity with default cursor; `:focus-visible` shows a `2px` Lantern Amber ring (`1px` offset).

### Navigation (`Spine`, `RoomSwitch`, `Titlebar`)
One calm vertical rail for rooms plus inline dot-separated sub-switches inside rooms.
- **Spine (`68px`):** Recessed `Charcoal Rail` ground with labeled icon tiles (`10px`–`11px` labels), a vertical `2px` Lantern Amber active edge indicator strictly on the active room, and a vertical book-spine title + progress bar at the base.
- **RoomSwitch:** Inline `role="group"` bar (`Corkboard · Outliner`, `Grid · Plan · Timeline`, `Cast & world · Family tree · Pin-board · Names`) using `13px` UI control text, Muted Ink at rest, Paper Ink with a crisp Lantern Amber underline on `aria-current="page"`, and full Left/Right/Home/End roving keyboard support.

### Index Cards (`Card`, `Codex` cards)
Tactile stationery rectangles that echo physical scene and character cards.
- **Shape & color:** `3px` radius (`--radius-card`) on `Charcoal Drawer` ground with a `1px` `--line-soft` border and a `1px` horizontal status or dye rule under the card header; subtle fractal paper grain on Corkboard.
- **States:** Open scenes carry a quiet Lantern Amber hairline frame and `OPEN` tag; inline rename swaps the interactive button wrapper to a non-interactive container so `<input>` never nests inside `<button>`.

### Inputs & Selects (`Select`, `Inspector`, `DateInput`)
Understated hairline fields that stay invisible until focused or hovered.
- **Shape & spacing:** `4px`–`6px` radius, transparent or `Charcoal Ground` fill, `1px` `--line` border, `13px`–`14px` text.
- **States:** Focus rings always render at `2px` `--focus-ring` (`2px–4px` offset) with zero `outline: none` suppression; text selection uses the `26%` Lantern Amber `--selection` wash rather than browser default blue.

### Floating Sheets & Confirmations (`ConfirmSheet`, `SettingsSheet`, `CompileSheet`)
Right-docked drawers (`min(380px, 100vw)`) anchored cleanly beneath the `36px` title bar.
- **Behavior:** Dimmed `60%` scrim, `inert` background desk, focus trap, `Esc` dismissal returning focus to the opener, and `Cancel` focused by default on every destructive confirmation with affected items listed explicitly.

### Toasts & Live Regions (`Toasts`)
Non-intrusive bottom-right notifications (`max-width: 420px`) that respect timing and assistive tech.
- **Anatomy:** `8px` radius on `Charcoal Raised` with a `1px` `--line` border, `0 14px 30px -18px var(--shadow)`, a `6px` semantic dot (Muted Ink info, Lantern Amber warning, Red Pencil error), plain-language copy, and optional inline `Undo` or `Report` action.
- **Accessibility:** Two permanently mounted containers — polite (`role="status" aria-live="polite"`) for info/warnings and assertive (`aria-live="assertive"` with `role="alert"` on error items) for errors; timed toasts pause automatically on pointer hover or keyboard focus, and transient errors are capped at 3 while critical save/disk-full notices persist.

### Signature Component: Margin Notes & Prose Leaders (`MarginNotes`, `TargetMeter`)
Curved SVG leader lines connect manuscript lines directly to contextual synopsis, Inspector, Codex, and comment cards in the `236px` right margin.
- **Behavior:** Typing automatically folds open Inspector details so drafting stays undisturbed; expanding `Advanced` scrolls controls cleanly above the bottom-right `TargetMeter`, which sits behind a soft `Charcoal Ground` gradient fade so scrolled text never collides visually with word counts.

## Do's and Don'ts

### Do:
- **Do** reserve Lantern Amber (`--akari`) strictly for location, focus, caret, progress, and primary hairline sheet actions.
- **Do** use Kalem's OKLCH tokens (`tokens.css`) for every color, keeping all inks ≥ 4.5:1 on `--bg` and `--bg-drawer` across both dark and light themes (`tokens.test.ts` enforces this automatically).
- **Do** keep every room aligned to the shared `.room-head` / `.room-kicker` (`22px`) / `.room-title` (`38px` Literata, `14px` below kicker) and `--room-top` (`44px` desktop, `32px` narrow) offsets.
- **Do** keep `2px` `--focus-ring` visible on every focusable control, honor `prefers-reduced-motion` with instant state switches, and ensure touch targets reach `≥ 44px` on Android.
- **Do** pause timed recovery toasts on hover and keyboard focus, default destructive `ConfirmSheet` focus to `Cancel`, and keep `main.desk` `inert` behind modal sheets and narrow overlay drawers.
- **Do** use plain, calm writer language in both English and Indonesian with zero git or raw backend error jargon in visible chrome.

### Don't:
- **Don't** introduce filled bright-blue buttons, neon badges, thick left accent bars on rounded cards, or hardcoded hex/rgb colors outside `tokens.css`.
- **Don't** suppress `:focus-visible` with bare `outline: none` without an explicit `2px` `--focus-ring` replacement.
- **Don't** nest interactive inputs or buttons inside `<button>` elements (swap to a non-interactive container during inline editing).
- **Don't** let narrow desktop (`< 900px`) transient drawer toggles overwrite the user's saved desktop `settings.contentsOpen` preference.
- **Don't** re-introduce horizontal top-bar view tabs or split room navigation across multiple bars.
- **Don't** animate color transitions during theme switches (`data-theme-switching` snaps instantaneously).
