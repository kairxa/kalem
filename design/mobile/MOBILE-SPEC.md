# Kalem on phone and tablet: the brief for three directions (P1)

Approved 2026-11-04. The plan is `docs/mobile.md` (§5 the design, §5.6 this process); this file is its P1 step. The
user's answers: draw all three directions, design the phone in landscape too, give the tablet in landscape the
desktop layout, and show the directions as private claude.ai pages. P2 makes the three directions from it, and the
user picks one on the phone and the tablet.

## 1. What we're designing

The same writer as on the desktop (`design-demos/DESIGN-SPEC.md` §1), now away from the desk: on a train, in bed, in
a café, with a book open on another device through Kalem Sync. Two devices, one APK:
- **The phone** (Xiaomi 15T Pro, on-screen keyboard) is for writing a scene, reading it back, leaving a comment,
  checking a name in the Codex, and moving between scenes. Planning is light: a status, a rename, a new scene.
- **The tablet** (Samsung Galaxy Tab S8+, with its keyboard cover) is the desk in a bag. In landscape with its keys
  it is close to today's desktop; in portrait it is a large phone plus the Corkboard.

What the writer wants, though they haven't said it:
- The prose is the hero, more so than on the desktop: a phone has room for the text or for chrome, rarely both.
- The keyboard takes almost half the phone. With it up, the line being typed stays in view, and so do Saved and
  the way out.
- Nothing is lost by tapping the wrong thing. Every sheet has an obvious way back; Back always does the expected
  thing.
- It is still Utsuwa: the empty vessel, the spine as the way around, notes as a proofreader's margin. It is not
  a different app that shares a name.

## 2. Output format (mandatory, identical for all three)

- **Files:** one self-contained HTML file per direction in `design/mobile/`: `a-spine-at-the-thumb.html`,
  `b-edge-drawers.html`, `c-marginalia-under-the-line.html`. Plain HTML, CSS, and vanilla JS; no build step; Google
  Fonts allowed. Screenshots go in `design/mobile/shots/` as `<a|b|c>-<canvas>-<state>[-<theme|lang>].png`.
- **Viewing:** each direction is published as a private claude.ai page. A link passes only a plain `#state` (no
  query string), so canvas, theme, and language are chosen by a small switcher on the page: a corner button, outside
  the design, hidden when the query string holds `shot=1`. The query string (`?canvas=…&theme=…&lang=…&shot=1`) is
  read only for the screenshot script, `design/mobile/shoot.ts`. With no canvas chosen, a touch screen gets `fit`:
  the canvas is the real viewport, with no frame. Fonts load from Google Fonts (Literata, IBM Plex Sans); nothing
  else loads from outside, and nothing is stored. claude.ai reserves `#settings` and `#comment-*` as hashes, hence
  the state names below.
- **Canvases,** chosen by the switcher or `?canvas=` (default `pixel7` on a desktop browser). The page draws the canvas at its CSS size, centred, with
  the device's system bars:

  | `canvas` | Size (CSS px) | What it is |
  |---|---|---|
  | `floor` | 360 × 800 | the narrowest phone Kalem supports |
  | `pixel7` | 412 × 839 | the e2e phone (Playwright's Pixel 7) |
  | `phone` | 493 × 1067 (measured, §6) | the Xiaomi 15T Pro, portrait |
  | `phone-land` | 1067 × 493 (measured) | the 15T Pro, landscape |
  | `tab` | 825 × 1318 (measured) | the Tab S8+, portrait |
  | `tab-land` | 1318 × 825 (measured) | the Tab S8+, landscape, with its keys |

  "Phones" below means `floor`, `pixel7`, `phone`, and `phone-land`.
- **System bars:** a 32 px status bar at the top and a 20 px gesture bar at the bottom (estimates; P4 records the
  real insets). Kalem draws edge to edge (Android enforces it for new apps): the background runs under the bars,
  and no control sits inside them.
- **The keyboard:** a flat block labelled "Keyboard", 300 px tall in portrait (suggestion strip included) and
  200 px in landscape (estimates). It is never shown on `tab-land`, where the keys are real.
- **States,** chosen by the URL hash, and reachable in the page by tapping:

  | `#state` | Canvases | What it shows |
  |---|---|---|
  | `write` | all | scene 1.3 at rest, keyboard down |
  | `write-kb` | phones, `tab` | typing mid-paragraph ("the way you know a song…"), keyboard up, caret visible |
  | `select` | phones | "a colour that was not quite orange" selected: the direction's formatting answer, drawn beside Android's own selection bar (Cut, Copy, Paste, Select all) |
  | `contents` | all but `tab-land` | Contents open: the binder tree of DESIGN-SPEC §3, 1.3 selected |
  | `row-menu` | phones | a long-press on 2.2 "Kai Returns": its menu (Rename, New scene, Move to trash, and the scene's status, since the phone has no inspector) |
  | `notes` | all | the open scene's notes: the comment, the footnote, and the synopsis, without the desktop margin (with it on `tab-land`, which is above 1180 px) |
  | `add-comment` | phones | adding a comment to a selection, keyboard up |
  | `codex` | phones, `tab` | the Codex card for Kai Asano, opened by a tap on "Kai" in the text |
  | `focus` | all | focus mode with its touch exit visible |
  | `focus-kb` | phones | focus mode while typing |
  | `board` | `tab`, `tab-land` | the Corkboard of Chapters 1 and 2 (six cards) |
  | `phone-settings` | phones | the phone's Settings: theme, text size, Help, About, Report, and (later) Sync |
  | `not-yet` | phones | a view that isn't on the phone yet (the Outliner): one line, "Open this on your computer" |

  Default: `#write`.
- **Back:** the Escape key stands in for Android's Back in the mockup, and does exactly what Back will do. Each
  file starts with a short comment listing its Back order for every state (§4.6).
- **Themes and languages:** `?theme=light` for `write` on `phone`; `?lang=id` for `contents` and `phone-settings` on
  `floor` (the narrowest canvas with the longest words). Strings come from `src/lib/i18n/en.json` and `id.json`,
  never invented, except new ones, which each direction lists at the end of its file in both languages.
- **Readability floor:** the manuscript ≥ 17 px on phones; body UI text ≥ 15 px; labels ≥ 12 px; contrast ≥ 4.5:1
  (focus mode's dimmed paragraphs included).
- **Touch floor:** every control has a hit area of at least 44 × 44 px (by padding where the drawn glyph is
  smaller); every "⋯" is always visible; nothing is reachable only by hover, double-tap, or right-click.
- **Icons:** the app's own glyphs (`src/lib/components/ui/icons.ts`), drawn as on the desktop. No emoji.
- **Avoid:** everything DESIGN-SPEC §2 avoids, plus a floating action button, a hamburger menu as the only way
  around, bottom tabs that change with the view, and toasts that cover the keyboard's top row.

## 3. Content

The project, binder, Codex, metadata, editor text, synopses, comment, and footnote of `design-demos/DESIGN-SPEC.md`
§3, exactly. In addition:
- **Saved state:** "Saved" at rest; "Edited" in `write-kb` (it turns to Saved a moment after typing stops).
- **Sync state** (a slot only; built at P8): "Synced", with a second variant drawn once per direction as "Offline:
  changes stay on this phone". Wording isn't final; the slot's place and size are what P2 decides.
- **Session progress:** 640 / 1,000 words, somewhere it can be seen without opening anything.
- **The Codex card:** Kai Asano, a Character: "Mara's childhood friend; left Shiomi in 1978." With its one action,
  Open entry.

## 4. What each direction must answer

Each answer is visible in the states of §2; a note at the top of the file says where.
1. **Getting around.** The spine is the desktop's wayfinding: a 60 px rail of coloured tiles that unfolds into
   Contents. Where is it on a phone, and how does the writer reach Contents, the views, and Settings?
2. **Notes without the margin.** On the desktop, comments and footnotes sit in the right margin beside their
   lines. A phone has no margin. Where do they go, how does a note show which words it belongs to, and how is the
   vermilion kept?
3. **Formatting on touch.** Android draws its own selection bar near the selection. Kalem's format bubble sits
   below it on the desktop (FormatBubble.svelte:10). Does the direction keep a bubble, add a strip above the
   keyboard, or both? Either way, the two never overlap.
4. **The keyboard.** With it up: what stays (the line being typed, Saved, a way out of the scene) and what goes.
   The caret is never under the keyboard or the strip.
5. **Focus mode.** One lit column, as on the desktop, with an exit a thumb finds without a key (Esc and Ctrl+. are
   the only exits today). Focus mode's top padding allows for the keyboard.
6. **Back.** The listener exists only while a layer is open (docs/mobile.md §5.3). Back closes the top layer
   (a menu, a card, a sheet), then leaves focus mode. With nothing open, Back sends the app to the background: Kalem
   never asks "Exit?".
7. **A phone on its side.** The 15T Pro in landscape is 1067 px wide, wider than the tablet in portrait, but only
   493 px tall, and about 290 px with the keyboard up. A device is a phone or a tablet by its shorter side (Android's
   own smallest-width rule: under 600 px is a phone), never by its width, so this stays the phone set. What does the
   phone set do with the width: a reading-width column with the chrome at the sides instead of the top and bottom?
8. **The tablet.** Portrait (825 px wide): the phone set plus the Corkboard, Names, Plan, and a read-only History,
   with Notes as a sheet. Landscape with the keys (1318 px, above 1180): the desktop layout, margin included, with
   touch-sized controls and no window buttons. What changes between the two when the cover is folded back?

## 5. Constraints

- **Utsuwa, unchanged:** the tokens of `src/lib/styles/tokens.css` and `typography.css` (the live ones, not
  the demo's), the serif prose, vermilion comments, the spine as wayfinding, and coloured icon tiles
  (`design-demos/direction-approved.md`). Dark by default; the light theme must work too.
- **Edge swipes belong to Android.** With gesture navigation, a swipe in from either side edge is Back on both
  devices. No Kalem gesture starts at a screen edge: drawers open from a visible control (a swipe that starts
  inside an open drawer may close it). B, "Edge drawers", especially.
- **Long-press opens menus;** the editor keeps Android's own selection handles and menu.
- **Drag needs a handle.** A list or card reorders by a drag handle (or a long-press lift), never by a plain drag,
  which scrolls.
- **No hover.** The tablet's cover may have a trackpad, but no answer may need it.
- **Copy voice:** Kalem's words, not new ones where Kalem has one. No "quiet" or "calm" (serene or private
  instead); Indonesian is santai-rapi.
- **Built by platform, not by flags:** everything here is switched on by `data-platform="android"` (CLAUDE.md), so
  a direction may restyle anything on Android, but nothing on the desktop changes.
- **The platform's words.** On Android, Help and the guide say "tap", name the controls the direction draws, and
  don't mention keys the phone lacks. That needs a platform text mechanism (docs/mobile.md §5.7), which P6
  builds:
  - **Help:** an entry's language block may hold an `android` object with only the fields that differ
    (`a`, `where`, `keys`); `q` stays shared, so search finds the same question everywhere. When one language has
    an `android` block, the other must too (an i18n lint check). `show` keeps its slug, and `show.ts` resolves it
    to the Android place.
  - **The guide:** a scene may have an Android variant beside it (`NN-name.android.md`), chosen at build time.
    `GUIDE_VERSION` becomes per platform, so Android wording never rebuilds a desktop copy (P6 decides the form).
  - **The mockups:** each direction writes the Android wording for the hints it shows (the focus exit, Back,
    "Open this on your computer") in both languages, at the end of its file.

## 6. The devices' sizes (measured 2026-11-04)

The user measured both devices in Chrome (whatismyviewport.com) at the display and font size they use day to day.
The page shows two sizes: Chrome's viewport, and the screen in brackets. The app draws edge to edge, so its canvas
is the screen's size, with the system bars over it (§2); P4 confirms it, including the camera cutout's side on the
phone in landscape (Chrome's landscape viewport is 60 px narrower than the screen) and whether One UI's taskbar
takes the tablet's bottom edge.

| Device | Portrait (w × h) | Landscape (w × h) | Display size setting |
|---|---|---|---|
| Xiaomi 15T Pro | 493 × 1067 (Chrome: 492 × 935) | 1067 × 493 (Chrome: 1007 × 361) | the user's usual (about ×2.6: 1280 / 493) |
| Galaxy Tab S8+ | 825 × 1318 (Chrome: 824 × 1143) | 1318 × 825 (Chrome: 1317 × 650) | the user's usual (about ×2.12: 2800 / 1318) |

## 7. After the pick

The pick goes into `design/mobile/direction-mobile-approved.md` (as `design-demos/direction-approved.md` did), with
the user's words. P5–P7 build it; `kalem-design-review` gains phone and tablet rows that read that file. The bar is
nothing fatal (docs/mobile.md §5.6).
