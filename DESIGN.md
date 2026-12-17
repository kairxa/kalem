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

<!-- impeccable:design-map -->
Name: Kalem
Colors: primary: lantern-amber oklch(0.8 0.125 68); secondary: red-pencil oklch(0.71 0.13 32); neutral: charcoal-rail oklch(0.138 0.005 70); secondary: persimmon-ink oklch(0.77 0.09 52) (+16 more in the sidecar)
Fonts: Literata Variable (room-title, sheet-title, prose); IBM Plex Sans (ui-body, ui-control, label-caps)
Type sizes: room-title 38px, sheet-title 21px, prose 18px, ui-body 14px, ui-control 13px, label-caps 12px
Spacing: room-top 44px, room-x 60px, room-x-end 64px, margin-gap 48px, sheet-pad 16px 22px 32px, card-pad 14px 16px
Radius: card 3px, sm 4px, btn 6px, lg 8px, sheet-float 14px, sheet 16px, pill 999px
North Star: "The Bookmaker's Table"
Rules:
- The One-Location Rule. Reserve Lantern Amber strictly for "where you are" (active room bar, open scene, editor caret, focus ring, progress filament, and primary hairline sheet confirmations).
- The Hairline-Over-Fill Rule. Primary actions use a 1 px tinted hairline (`55%` Lantern Amber or Red Pencil border on a transparent fill) that washes gently to `12%` with full Paper Ink text on hover/focus (`≥ 4.5:1` across every built-in theme).
- The Instant Theme Rule. Switching themes (`:root[data-theme-switching]`) disables transitions for two frames so colors snap cleanly without muddy cross-fades across neutrals.
- (+3 more)
Elevation:
- Drawer & Sheet Edge Shadow: 12px 0 32px -24px var(--shadow)
- Floating Popover & Toast Shadow: 0 14px 30px -18px var(--shadow)
- Index Card Hover Lift: transform: translateY(-3px)
Don't:
- Don't introduce filled bright-blue buttons, neon badges, thick left accent bars on rounded cards, or hardcoded hex/rgb colors outside `tokens.css`.
- Don't suppress `:focus-visible` with bare `outline: none` without an explicit `2px` `--focus-ring` replacement.
- Don't nest interactive inputs or buttons inside `<button>` elements (swap to a non-interactive container during inline editing).
- Don't let narrow desktop (`< 900px`) transient drawer toggles overwrite the user's saved desktop `settings.contentsOpen` preference.
- Don't re-introduce horizontal top-bar view tabs or split room navigation across multiple bars.
- Don't animate color transitions during theme switches (`data-theme-switching` snaps instantaneously).
Components (7): Action Button, Danger Action Button, Cancel Button, Room Switch, Index Card, Inline Input, Toast Notification
Map: src/lib/styles/tokens.css
Map: src/lib/themes/builtin/
Map: src/lib/themes/uiInvariants.test.ts
Map: e2e/app/wide-desktop.spec.ts
Full: .impeccable/design-full.md (read a section when you need its detail)
