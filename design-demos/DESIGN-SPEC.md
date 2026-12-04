# kalem: mockup design spec (shared brief for all three directions)

## 1. What we're designing (restated)

Kalem is a desktop writing app for one person: a novelist who loves what Scrivener can do but is tired of its 2008-era look and its endless menus. They write fiction with Japanese-flavoured characters and settings, and sometimes visual-novel scripts. They will spend hours a day in this window, mostly at night, so the default theme is **dark**. The app is not a productivity dashboard. It is a quiet room with a very good desk.

They named **Craft.do** as the look they like most, and **Ulysses** second. Both are polished and calm, with a soft hierarchy and real typographic care. They specifically like Craft's **sidebar items with small coloured icons**. That is the one piece of "colour as wayfinding" they asked for, and every direction must include it. Otherwise colour stays restrained: it carries meaning (status, labels, Codex mentions), never decoration.

What they haven't said, but clearly want:
- It should feel modern without feeling like a SaaS tool, and be calm without being empty.
- The manuscript text is the hero, and the UI should step back when they type.
- Planning tools (corkboard, metadata) should feel tactile and pleasant, not like a spreadsheet.
- Japanese names in romaji (Kisaragi, Asano) should look good in the chosen typefaces.
- It should feel like a native desktop app (Windows first), not a web page.

## 2. Output format (mandatory, identical for all three)

- **File:** one self-contained HTML file per direction: plain HTML/CSS/vanilla JS, no build step, Google Fonts allowed.
- **Canvas:** desktop app window at **1440 × 900** CSS px. The whole viewport is the app window.
- **Title bar:** a custom, frameless title bar (Tauri style). Windows-style minimise/maximise/close controls on the right. They are drawn simply and kept subtle.
- **Three views in the same file,** switchable via in-app controls and keyboard, and selectable by URL hash so they can be screenshotted:
  - `#editor`: binder + editor main screen
  - `#focus`: focus mode
  - `#corkboard`: corkboard of a chapter
- **Default view:** `#editor` when there's no hash.
- **Interactivity:** binder items are clickable (selection state), view switching works, and corkboard cards show a hover state. No other wiring needed.
- **Readability floor:** body text ≥ 14px (the manuscript itself should be larger, ~17–20px), labels ≥ 12px, text contrast ≥ 4.5:1.
- **No emoji as icons.** Icons are simple inline SVG glyphs (document, folder, person, map-pin, book, bookmark, trash, etc.), drawn consistently. The coloured icons must look like a deliberate, harmonious icon set: a tinted glyph, or a glyph on a tinted rounded tile.
- **Avoid:** the "GitHub-dark" combo (uniform navy #0D1117-ish + neon cyan/purple glow), purple gradients, rounded cards with a coloured left-border accent, decorative stats.

## 3. Content (use exactly this; no Lorem)

**Project:** *The Lantern Ferry*, a novel. Target 90,000 words; current total 23,480. Session target 1,000; written today 640.

**Binder tree** (status shown per scene; word counts are in parentheses):

- **Manuscript**
  - **Part One: Low Tide**
    - **Chapter 1: The Last Ferry**
      - 1.1 Platform at Dusk: *Done*, POV Mara (1,840)
      - 1.2 Kisaragi Stationery: *Revised*, POV Mara (2,210)
      - 1.3 Lanterns on the Water: *Draft*, POV Mara (412). **Selected / open in editor.**
    - **Chapter 2: Salt Letters**
      - 2.1 The Postmark: *Draft*, POV Kai (1,320)
      - 2.2 Kai Returns: *To Do*, POV Kai (0)
      - 2.3 Rooftop: *Draft*, VN script (640). Type is a visual-novel scene, so give it a different icon.
  - **Part Two: Undertow** (collapsed)
- **Codex**
  - Characters: Mara Kisaragi, Kai Asano, Sumi Kisaragi, Tokio (the ferryman)
  - Places: Shiomi Harbour, Kisaragi Stationery
  - Items: The Brass Lantern
- **Research:** Shiomi map (image), Ferry timetable 1989 (PDF), Lantern festival notes
- **Collections:** Needs Revision · Scenes with Kai
- **Trash**

**Status labels:** To Do · Draft · Revised · Done. Each gets a meaningful colour, desaturated and used consistently.
**Metadata of the open scene:**
- POV: Mara
- In-story date: 14 Aug 1989, night
- Location: Shiomi Harbour
- Keywords: lanterns, reunion, omen
- Synopsis: "At the Obon lantern festival Mara waits for a ferry that stopped running years ago. Kai finds her. One lantern refuses to drift."

**Editor text** (scene 1.3, "Lanterns on the Water"):

> The ferry was late, which in Shiomi meant it was coming. Mara Kisaragi stood at the end of the pier with her grandmother's brass lantern hanging from two fingers, the way Sumi had always carried it, as if it weighed nothing and might at any moment be asked to weigh a great deal more.
>
> Below her, the harbour was filling with light. Paper lanterns, hundreds of them, drifted out from the shrine steps in loose constellations, each one a name, each name a summer someone hadn't come back from.
>
> "You're holding it wrong," said a voice behind her.
>
> She didn't turn. She knew the voice the way you know a song you stopped listening to on purpose. "Hello, Kai."
>
> Kai Asano came to stand beside her, close enough that their shadows touched on the planks. He smelled of diesel and the cheap mint gum they used to buy from the machine outside Kisaragi Stationery. Eleven years, and he still chewed it like it owed him money.
>
> "Tokio says the last ferry stopped running in eighty-nine," he said.
>
> "Tokio says a lot of things."
>
> Out on the water, one lantern had stopped drifting. It sat perfectly still against the tide, its flame burning a colour that was not quite orange and not quite anything else.
>
> Mara lifted Sumi's lantern. Its wick, which had not been lit since the funeral, caught.

Show these editor features, subtly:
1. **Codex mentions:** "Mara Kisaragi", "Sumi", "Kai Asano", "Kai", "Tokio", "Kisaragi Stationery" and "Shiomi" have a quiet underline or tint. Hovering one may show a small card, e.g. Kai Asano: "Mara's childhood friend; left Shiomi in 1978."
2. **A comment** anchored on "a colour that was not quite orange", with the text "Decide the colour; echo it in ch. 4?"
3. **A footnote marker** after "eighty-nine". Footnote: "Check against the 1989 ferry timetable in Research."
4. **Revision marks** (revision mode): "like it owed him money" is shown as text added in Revision 2, coloured subtly.
5. It's live-styled Markdown: the heading is shown as styled, and markup characters are hidden.
6. A word count and session progress (640 / 1,000) are visible somewhere unobtrusive.

**Focus mode:** only the text, centred. The current paragraph is at full contrast and the others are dimmed (the "the way you know a song…" paragraph is the active one). There's a caret, and a whisper-quiet indicator of session progress. No binder, no toolbar. Maybe a tiny hint for how to exit (Esc).

**Corkboard:** Chapter 1 and Chapter 2 scenes as index cards (six cards), grouped by chapter.
- Each card has its title, its synopsis (write them, one or two sentences each, consistent with the story), its status colour, POV and word count.
- 2.3 Rooftop is marked as a VN scene.
- One card is in a hover/selected state.
- The cards should feel tactile (they are index cards), but not skeuomorphic kitsch.

Synopses for the other cards:
- **1.1:** "Mara arrives in Shiomi on the evening train for her grandmother's funeral; the station master still knows her name."
- **1.2:** "Sorting Sumi's shop, Mara finds a drawer of unsent letters, all addressed to the ferry office."
- **2.1:** "Kai's mother hands him a letter postmarked eleven years in the future."
- **2.2:** "Kai comes back to Shiomi and goes straight to the harbour."
- **2.3:** "On the school rooftop, Mara and Kai finally talk. Choices: hug her / stay silent."

## 4. Tone and keywords

- **Keywords:** night harbour, paper lanterns, ink on washi, quiet, warm-in-the-dark, literary, precise.
- **Emotional temperature:** calm, intimate, slightly melancholic, never gloomy.
- **Visual motif hypothesis:** the open manuscript is a lit page in a dark room, like a single lantern on night water. Light is where the words are, and everything else recedes. Directions may interpret or reject this.

## 5. Constraints

- **Default dark theme.** A light theme isn't needed in the mockups.
- **Coloured sidebar icons are mandatory** (user request, Craft-like).
- **No real logos are needed.** The app name (then "vibel", now "Kalem") can appear as a small wordmark if useful.
- **No images are required.** The research items are just list entries.
- **Desktop-native feel:** sensible density, hover states, and a hairline separator system.
