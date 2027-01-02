# Kalem features

Everything agreed for Kalem so far, grouped by where it stands. The requirements are in [`SPEC.md`](SPEC.md). The design decisions, and each milestone's definition of done, are in [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) (§12 and §14). Each milestone's results are in `docs/reviews/`.

- **Built:** in the app and covered by tests.
- **Planned:** scheduled milestones.
- **Backlog:** agreed, but deliberately left for later.
- **Product ideas:** business notes only. Nothing is built for them before the app has been dogfooded.
- **Left out:** decided against.

## Built

### Project and files
- A project is a plain folder: one Markdown file per scene, metadata in YAML frontmatter, and each folder's order in its `_folder.yaml`. Other tools can read it.
- File names are set once from the title (any script) and renamed only by an explicit action.
- Autosave. External edits and Dropbox, Syncthing, and OneDrive conflict copies are detected.
- Prebuilt Windows exe/installer (cross-built from WSL), Linux `.deb`, and Android phone & tablet builds; macOS (Apple Silicon / Universal) builds from source via `scripts/build-mac.sh` (ad-hoc signed, not notarised yet).
- UI in English and Indonesian, with every string translatable.

### Binder and editor
- Binder as a book spine that unfolds into the Contents sheet: chapters and scenes, drag-and-drop reordering, also by keyboard. Trash with restore.
- **Delete permanently** and **Empty trash**, behind a confirmation. A History checkpoint is saved first, so deleted items can be brought back.
- Markdown with live styling: marks show only on the line being edited.
- A **"Never show marks"** setting, for writing without seeing Markdown at all.
- **Writing without Markdown:**
  - shortcuts (Ctrl+B, Ctrl+I, Ctrl+K, headings, quote, strikethrough);
  - a selection bubble, the right-click menu, and a Format menu;
  - the bubble by keyboard: Tab or Alt+F10 reaches it, arrows move, one letter applies (B, I, H, Q, L, E, C, F), Esc goes back to the text;
  - with marks hidden, Home and End go past them, so what you type next is plain text;
  - a one-time hint for new writers.
- **Smart dashes:** `--` becomes an em dash (—). Ctrl+Z gives `--` back, and Markdown's own dashes are left alone. It can be turned off.
- **Paragraphs:** Enter makes a new paragraph. Two styles: spaced, or book (first-line indent, no gap).
- **Typography settings:** bundled fonts (Literata, IBM Plex Sans, IBM Plex Mono, Atkinson Hyperlegible) or any installed font; base Cyrillic bundled for Literata and IBM Plex; text size, line spacing, and column width.
- Labels and status (To Do · Draft · Revised · Done, editable per project).
- Word targets for the project and the session. Words or characters, and "session" means since opening or since midnight.
- Focus mode, Focus Veil (line, paragraph, or full), Typewriter scrolling, quiet Writing sprints, and Quote Card PNG export.
- Quick Switcher (`Ctrl+P` / `Ctrl+Shift+P`), Binder/Outliner batch editing, and Android `.zip` project backup.
- **Split & Merge scenes, Cuttings drawer, Chapter Flow, and desktop offline Read-Aloud:** atomic footnote-safe Split at cursor & Merge scenes with History checkpoints (when History is on) and 8-second Undo; plain-Markdown `cuttings/` drawer (separate from scene History, synced via Kalem Sync); read-only continuous Chapter Flow overlay; desktop-only local-voice Read-Aloud with pause-on-edit.
- IME-safe editing: decorations wait while text is being composed.

### The Write view's margin
- A margin-notes layer like the Utsuwa mockup: the synopsis next to the title, and notes level with the line they belong to. Each note is joined to its line by a hairline leader.
- Hovering a note or its line highlights both. Notes push down so they never overlap.
- Scene metadata sits behind a quiet "Details" toggle.
- Spine marks: the lantern shows which section the Contents sheet is on, and a bookmark tick shows where the open scene sits in the manuscript.
- The spine's section tiles ("Go to Codex" …) jump to their section in Contents and briefly light up its heading, so a click always shows where you landed.

### Planning and organising
- Corkboard with synopsis cards.
- Outliner: a table of scenes and their metadata, editable in place.
- Keywords and custom metadata (POV, in-story date, location…).
- Collections: hand-picked groups, and smart ones from saved searches.
- Templates for character and location sheets, and scenes from a template.

### Codex (story wiki)
- Characters, places, items, and lore, with aliases and a summary.
- **Your own kinds:** Creatures, Factions, Spells, or anything your book needs, each with a name and a colour you pick; rename, recolour, or remove one any time (its entries move to another kind first).
- Names are linked in the text automatically, with an underline in the entry's colour. The entry's card shows in the margin.
- "Appears in" lists the scenes that mention an entry.
- Create an entry from selected text.
- **Name generator:**
  - many cultures, filtered by gender and commonness;
  - a list to pick from, with a ★ shortlist;
  - name order follows each culture, with macrons in romanisation (Satō, Yūki);
  - one click turns a name into a Codex entry.

### History and safety
- Snapshots and automatic checkpoints, using git underneath but never git words in the UI. History is kept per device, outside the synced folder.
- Compare versions and restore a scene or the whole project.
- Writing history: daily word stats and a chart.
- Project-wide search and replace, with regex. Replace-all saves a checkpoint first.
- Sync conflicts open in a compare and merge view.

### Pictures
- Pictures in scenes: insert from the menus, paste, or drop.
- Pictures are copied into the project's `_assets/` folder, deduplicated, and scaled down when large (never up).
- A caption you can edit, and a quiet placeholder when a file is missing.
- Pictures are served only from inside the open project.

### Compile
- Markdown, HTML, DOCX (manuscript format, with optional hidden scene anchors for editorial round-trip), EPUB 3 (passes epubcheck with 0 errors and 0 warnings; includes a cover picker and optional series/description details in Compile, landmarks, `<guide>`, and semantic `epub:type`), and PDF (Typst, with hyphenation for English and Indonesian).
- **Book Interior Studio (PDF):** live two-page spread preview, 9 print trims (A5, A4, Letter, Trade 6×9, KDP 5×8 / 5.25×8 / 5.5×8.5, Indonesian 13×19 / 14×20 cm), 5 presets, mirrored margins with KDP gutter guidance, running headers, page numbers, recto chapter starts, scene-break ornaments, and raised initials.
- **DOCX Editorial Round-Trip:** inspect an editor's returned `.docx` with 3-way diffing, tracked changes, untracked edits, paragraph splits/merges, cross-scene moves, chapter renames, and threaded comments; apply safely per scene as Suggestions or direct edits after an automatic checkpoint.
- **Author's Notes & Copy for Web:** per-scene before/after chapter author's notes (excluded from word counts) and one-click rich HTML, clean HTML, and Markdown clipboard copy for AO3, Royal Road, and Wattpad on desktop and Android.
- One preset per format, saved in `kalem.yaml`. Each scene can be left out of compile.
- Pictures come through in all five formats.

### Import
- Scrivener 3 projects (Mac and Windows): the binder, text (RTF), synopses, notes, labels (with RGB→Ink colours), status, keywords, project & session targets, arbitrary collections, custom metadata fields, bounded snapshots (as Cuttings versions), and pictures.
- Word documents (`.docx`): chapters split on Heading 1, formatting, footnotes/endnotes, images, tracked changes as Suggestions, and open comments as margin notes.
- A folder of Markdown files, such as an Obsidian vault.
- Import always makes a new project and never touches the source. A report of what came across is shown and saved in the project.

### Themes
- Utsuwa Dark (the default) and Utsuwa Light, plus Paper (sepia), High contrast, and Glass.
  - Glass uses Mica on Windows 11, with frosted chrome while the writing page stays solid.
- Follow the system's light/dark setting, with a theme chosen for each.
- Add your own theme files. A theme can only set colours and a few sizes, so it can't break the app.
- Accessible dropdowns throughout, with full keyboard support.

### Comments, footnotes, and suggestions
- **Comments:**
  - select text → Comment (bubble, menus, Ctrl+Alt+M), and the note opens in the margin with its leader;
  - type in the note to edit; Resolve removes the comment and keeps the text;
  - stored as plain CriticMarkup, with no author or date;
  - Compile drops comments by default; DOCX can keep them as real Word comments.
- **Footnotes:**
  - Insert footnote (Ctrl+Alt+F) puts the caret into a new note in the margin;
  - numbers follow reading order without renaming anything on disk, and deleting the last reference removes the footnote;
  - a superscript number when marks are hidden;
  - compiled in every format.
- **Suggestions** (insert, delete, replace), from hand-typed CriticMarkup or imports:
  - Accept or Reject one at a time, or all at once for the scene;
  - in Compile: accept all, reject all, or show them marked (tracked changes in DOCX).
- Word counts and Codex links ignore comments and deleted text. Search still finds them.

### Revision mode
- **Start a revision round** from the Revision pill at the top of the margin (in the title bar when the window is too narrow for the margin). Each round saves every scene's starting text as plain files in `.kalem/revisions/`, so it works with any sync. Starting a further round asks first.
- **New text is coloured by round** as you type: ai, fuji, kuchiba, kaki for rounds 1–4, then the colours repeat, with a hairline underline and "Added in revision n" on hover.
  - Only the newest four rounds count; only additions are coloured.
  - Paragraphs moved from elsewhere stay plain; comments are never coloured.
  - Colours can be hidden per device (Show revision colours).
- **Compare with the start of the round** (the History compare view), and **Finish revising…** removes the rounds after a History checkpoint.

### Research
- **A Research section in Contents** (and its spine tile): PDFs, pictures, notes, and other files kept in the project's `research/` folder, byte for byte.
- **Add files…** (several at once) or drop them on the section. Files over 20 MB are kept but not in History; over 100 MB are refused.
- **A quiet PDF reader:** fit width, zoom 50–300 %, page keys; pages are drawn only near where you read. Come back to a PDF and it is where you left it.
- **Pictures** fitted on the desk; other kinds are listed with their size.
- **Research notes** open on the Write desk like a scene, but they stay out of counts, targets, search, collections, and Compile.
- **Remove** asks first; History keeps a copy.

### Web clips
- **Clip a web page…**, or paste / drop a link on the Research section: Kalem saves the readable article as a research note with its address, the date, and its pictures.
- A link to a PDF or a picture is saved as a research file.
- When the page can't be reached (offline, an error, a page that needs JavaScript), you can paste the text instead and keep the address with it, or try again. Closing the sheet keeps the text you pasted.
- Fetches are limited (http/https only, no redirects into your local network, size and time caps) and can be cancelled.

### Plot grid and story beats
- **The Plot view** (a tab after Outliner, Ctrl+5): the whole manuscript as a grid. Rows are plotlines (plus "No plotline" while a scene has none), columns are chapters in manuscript order, with the part as a small-caps kicker. A switch shows story order instead: one column per story sort key (`S2` before `S10`), then Unsorted. The switch is kept per device for each project.
- **Cards** show the title, status, count in the current unit, and beat. A scene in two plotlines has a card in both rows.
- **Grid-first planning:**
  - add plotlines and placeholder chapters ("Chapter 3") before any scene exists; rename, reorder, and remove them from their menus;
  - type in an empty cell to make a stub scene (status "Idea", "Not written yet") in that chapter and plotline; typing into a placeholder makes its chapter folder first;
  - write the stub later and the same card fills in.
- **Moves:** drag a card (or Alt+arrows) to another chapter (the same file move as the binder), another plotline (replaced; Shift adds), or another story position. Alt+PageUp/PageDown move it within its chapter. The grid is fully keyboard driven, with one tab stop and a menu per card.
- **Story beats:** pick a structure (Three-Act, Save the Cat, Hero's Journey, 7-Point, or a custom one in the structure sheet). The grid's beats row and ruler, and ticks on the spine, show where each beat really lands by count against where the template expects it ("Midpoint · 38 %, expected 50 %"). Choosing or clearing a structure never touches a scene.
- **The beat field:** Details and the outliner offer a Beat choice (by name) while a structure is set; collections can filter by it.
- **In the Write view:** a beat chip after the status chip (click to change the beat), and a context stack inside the synopsis note: folded, "Book › Part One › Chapter 1"; unfolded, the book's logline (read-only) and the part's and chapter's synopses, editable in place — Enter saves, Esc puts it back, blurring saves, and clearing hides the level once the clear is saved. Nothing shows when a project uses no structure, logline, or folder synopses.
- Plotlines, placeholder columns, and the structure live in `kalem.yaml`; a scene's plotlines, story sort, and beat live in its own front matter. No new file kind.

### The Plan (Snowflake path)
- **Plan** (the Plot toolbar's last button, or "Or start with one sentence" in an empty grid) opens a quiet seven-step room: one sentence → one paragraph → characters → one page → character charts → scene list → scene notes. Ctrl+5 or "Back to the grid" returns.
- A rail shows each step's progress ("3 of 4", worked out from the project, nothing stored); the view opens on the first step not done. Skip anything: Next never asks.
- Every field saves on Enter or when you leave it; Esc puts it back. The steps write what Kalem already keeps: the book's logline and synopsis in `kalem.yaml`, character summaries and chart fields, part and chapter synopses, scenes (new ones are "Idea" stubs, with a POV), and scene synopses. No new file kind.
- "Add a character", "Add a chapter", and "Add a scene" make the real thing at once; the grid, Contents, and the Write view's context stack show it.

### Families in the name generator
- **Family…** on a generated name, a shortlisted name, a character's Entry desk, or the Plan's character step opens a family panel around that person.
- Add a father, mother, siblings, a spouse, children, and grandparents (each side); each slot offers five names that follow the culture's rules, with locks, Reroll, and ★.
- Rules per culture: shared surnames (English, Japanese; "keep own surname" for a spouse), Spanish double surnames, Korean and Chinese generation names, Japanese shared readings and birth-order names, Arabic nasab (bin / binti, ibn / bint), Indonesian, Javanese, and Sundanese father's-name or clan lines. Mixed families choose which culture the children follow. A quiet note says when a rule can't be followed.
- **Create all** writes one character entry per person, each with a `family:` line linking them both ways; the Entry desk lists the relations ("Mara Kisaragi's mother") as links.

### Lore in the Codex
- A fourth kind next to characters, places, and items, for facts, rules, and events, with its own sheet (Category, Applies to) in `codex/lore/`.
- Lore marks, cards, and "Appears in" work like the others, in the fuji ink. **Underline mentions** can be switched off per entry (`link: false`) for facts that have no name.
- Each Codex group heading in Contents is a filter ("Show only Lore"), until "Show all".

### Optional AI, the foundation (M9a: the AI flavour only)
- **Two flavours from one commit:** `kalem_<v>_x64-setup.exe` (no AI) and `kalem-ai_<v>_x64-setup.exe` (AI), the same version, product name, and identifier. The no-AI flavour has every AI part stripped at build time; a gate scans its exe and web files for AI command names, hosts, strings, and brand names, and fails on any.
- **Settings › AI** (between Targets and About): your own API key for Anthropic, OpenAI, Gemini, or OpenRouter, kept in the OS keychain (Windows Credential Manager), never in a file or in the page; **Continue with ChatGPT** (your ChatGPT plan, OpenAI's sign-in for open-source local apps; hidden for now until the repository is public, see `docs/reviews/M9a-report.md`); **OpenRouter sign-in**; a local **Ollama** at an address you choose; **your own endpoint**: an OpenAI- or Anthropic-compatible server (LM Studio, llama.cpp, vLLM, a gateway) with an optional key. A model picker (the provider's own list, a bundled catalogue when the list can't be fetched, and custom model ids), **Test connection**, and per-project consents you can revoke.
- **Consent:** nothing goes to a cloud provider without a click; the first build per project asks, and the sheet lists exactly what is sent. A local Ollama, or your own endpoint on this computer, never asks.
- **Story memory:** a summary and the key facts (who, where, when, what changes) of each scene, kept in `.kalem/ai/scenes/` (synced with the project, rebuildable, never in History). The sheet shows an estimate first (scenes, tokens, cost or "your plan" or "local", whether the whole book fits the model), then the progress, Stop, and which scenes failed. Only changed scenes are sent again; a second device sees the memory as built. **Refresh after I edit** rebuilds stale scenes a minute after you stop writing.
- **Kalem's own engine in Rust** (Anthropic Messages with prompt caching, OpenAI Responses, ChatGPT, Gemini, OpenRouter, Ollama, and your own endpoint in either format), streamed, cancellable, behind one small interface; a retrieval index and a context helper (the whole book when it fits, the relevant scenes otherwise) ready for M9b.
- **kalem-mcp:** a small read-only MCP server (`kalem-mcp.exe`, installed next to Kalem by the AI setup) with 8 tools: list and read scenes, search, the Codex and Lore, story memory, the outline and stats. Settings shows the snippet for Claude Desktop, Claude Code, or Codex, with Copy.

### The AI assistant (M9b: the AI flavour only)
- **Six tasks** from the Format menu, the editor menu (Shift+F10), and the format bubble, shown only once a model is chosen in Settings › AI: **Suggest edits**, **Feedback**, **Check continuity** (against the Codex and Lore, and what earlier scenes established), **Synopsis** (a scene, a chapter, or a part), **Ask your manuscript** (Ctrl+Shift+A), and **Codex suggestions** (missing entries and aliases, found in the story memory). Plus **Remove AI notes**.
- **A panel beside the page** (the page narrows to make room): what would be sent (titles, the scene's words, synopses, Codex and Lore entries; comments are never sent), the tokens and the cost or "free, runs on this computer", whether it fits the model; then Send, with progress and Stop, then the result. Each new kind of text asks for consent once per project.
- **Notes and edits go into the text** as comments marked "AI note" in the margin and as tracked suggestions you accept or reject. They're placed by finding the quoted text, so typing while the model works is safe. Placing them is one Undo step and one History version ("Applied changes") with a restore point before it.
- **Ask** answers from your manuscript with numbered links to the passages it quotes; a link selects the passage as it is now.
- **Synopses** show the current synopsis beside the proposal; Use, Use all, Discard, and Undo from the toast. A scene with a fresh story memory can take its summary for free.
- **Your words stay yours:** placing, accepting, and rejecting AI text never counts in your writing stats. History marks versions that came from AI, and Compile warns about AI suggestions you haven't reviewed.
- **The no-AI flavour** shows AI notes in a shared project as ordinary comments, and stays free of AI code (the gate checks it).

### Timeline
- Chronological view alongside Plot and Outliner, supporting Gregorian, Japanese eras, Hijri, Chinese, Hebrew, Buddhist, Persian, and custom story calendars.

### Optional offline writer's packs
- Optional offline downloads stored outside the base installer: English dictionary/thesaurus (Open English WordNet) and sandboxed WASM grammar checker, plus Indonesian thesaurus and EYD V prose checker.

### Manga & comic storyboard (`0.2.x`)
- Document-level `type: comic` mode (excluded from prose Compile) with a Manga/Comic starter project template, side-by-side desktop and landscape Android tablet Comic Studio, facing-spread pagination, `[reveal]` page-turn timing, live editable panel cards, and phone Script/Read/Sketch support.
- Built-in **Name Pad** rough stroke canvas (vector `.ksketch.json` sketches, 4-ink pen, stroke eraser, diagonal gutter knife, panel boxes, locked underlay roughs, deterministic stroke-level conflict combine).
- **Drawing-app transfer & production export:** pure-Rust 300 DPI layered `.psd` and transparent rough overlay `.png` export (with blue-pencil draft option, smart non-overwriting chapter re-export, and Android single-page Share sheet), markup-stripped Chapter Sheet (`Lettering | Balloons | Full`), `Refresh roughs` folder sync, and Typst Artist Script / Rough Storyboard PDFs.

### Updates (M10: both editions)
- **A signed updater:** Kalem checks for a new version about once a day (only after its first-launch note, and never while it's off in Settings › Updates), downloads it in the background, and installs it in one click after saving your work, then opens your project again. Check now checks any time. Each update is a full ~17 MB setup, signed and checked before it installs; the AI edition only ever takes the AI setup, and the plain one the plain setup. A setup that fails its check is never installed, and Kalem says so once.
- **Pre-release builds say so:** a channel pill by the name, a one-time note on the Welcome screen, and the version and channel in Settings › About.
- Update files are served from kalem.ink (Cloudflare R2) with a dedicated minisign signing key separate from Windows code signing.

## Planned

### Optional hosted services (opt-in, enabled in both editions for launch)
- **Kalem Sync (`sync`):** one writer, several devices, end-to-end encrypted (file contents and file names encrypted client-side; clashes open in the conflict view; hosted encrypted History). Client and Android parity ship compiled in behind opt-in account sign-in (never required for local writing).
- **Kalem Publish (`publish`):** one-click prose publishing and incremental weekly chapter drops to `*.kalem.page`, with comic hosting/themes/custom domains/BYOM/reader gating in Publish Studio (`studio.kalem.ink`). Hosted non-E2EE web publishing (zero-knowledge E2EE stays strictly in Kalem Sync).
- **Site & release polish:** landing page, store listings (Google Play), and signed public releases.

## Backlog

- **Pictures:**
  - roles (full page, colour plates before chapter 1; cover parity for PDF/HTML — EPUB has a built-in cover picker in Compile);
  - pictures inside a paragraph;
  - a "Fix image paths" action;
  - removing unused pictures.
- **Comments:**
  - author and date;
  - threads and replies;
  - comments in HTML, EPUB, and PDF output;
  - comment text where the margin is hidden (focus mode, narrow windows);
  - importing comments and tracked changes from DOCX;
  - copying a footnote between scenes.
- **Compile:**
  - several presets per format;
  - custom CSS or templates;
  - a PDF preview in the app;
  - a language setting per scene;
  - Pandoc export.
- **History:**
  - pushing and pulling to a git remote;
  - "Compact";
  - Ctrl+F inside a scene.
- **Codex:**
  - an "ignore here" list per entry;
  - a board for browsing all entries;
  - typed template fields.
- **Themes:**
  - a theme editor in the app;
  - sharing themes or a theme gallery;
  - themes per project;
  - themeable fonts and layout;
  - more Glass variants.
- **Import:** Scrivener 2, and Scrivener's saved-search collections and document bookmarks.
- **Revision mode:**
  - revision notes in the margin;
  - colouring deletions;
  - ending one round, or removing marks from a selection;
  - finding a moved paragraph that was edited afterwards (today it is coloured whole).
- **Research:**
  - selecting and searching PDF text, links, and annotations; CJK fonts for PDFs;
  - renaming or moving research files, subfolders as groups in Contents;
  - research in project search;
  - opening a file in another app;
  - clipping pages that need JavaScript or a login.
- **Plot grid (left out of M7a):**
  - dragging whole columns, or reordering real chapters from the grid (the binder does it);
  - placeholder columns in story order;
  - plotline colours;
  - a timeline with real dates or durations;
  - several cards per scene in one row;
  - beats on corkboard cards;
  - undo of grid moves beyond the editor's own (History restores).
- **Plan and families (left out of M7b):**
  - a family-tree view, and editing relations by hand on the Entry desk (only Create all writes them);
  - cousins sharing generation names; Japanese siblings sharing a first kanji (the name lists hold readings only); birth-order names for daughters;
  - a person's own patronym taken from a father chosen in the panel;
  - undoing a Create all (History restores);
  - typed lore fields, and an AI continuity check against lore (M9).
- **AI (left out of M9a):**
  - embeddings for story memory (the index is keyword search today);
  - a signed, hosted model catalogue (with M10's hosting; today the catalogue is bundled);
  - several ChatGPT accounts; an AI usage view;
  - kalem-mcp over HTTP (stdio only today);
  - building memory from unsaved text while typing (only saved text is used);
  - Pi's agent loop and a general "send this text" command.
- **AI (left out of M9b):** streaming answers and follow-up questions in Ask; one-click passes over the whole book (today a part at a time); an AI colour in revision mode; the model's name in History; the book's logline and synopsis as AI tasks; write tools in kalem-mcp; placing into unsaved text; writing prose for you (parked until users ask).
- **Mobile apps:** Android phones and tablets ship with Kalem Sync (`docs/mobile.md`): projects kept inside the app, Kalem Sync carrying them across devices, Android 11 and later, distributed via Google Play (AAB) and signed APK. Still in the backlog:
  - iOS and iPad: a Mac to build, and the $99/year Apple membership;
  - shared folders on Android (Syncthing, the Files app), only if people ask;
  - the stores: Google Play ($25 once, closed test then public rollout — primary Android distribution so Indonesian and regional writers aren't blocked by Android's sideload developer-verification wall) and F-Droid later;
  - no external payment links inside Android Play builds; payment stays on the website (`kalem.ink`), with in-app prepaid code redemption.
- **Japanese/CJK writing:** inline ruby / furigana (`{base|reading}`) shipped in `0.2.0` (editor, counts, Codex, search, HTML/EPUB/DOCX/PDF/Web Copy/Publish; editorial DOCX review treats ruby paragraphs as advisory-only); vertical text, a bundled CJK font, and the full IME test suite remain in the backlog.
- **Series Universe (`0.2.0`):** device-local series registry linking independent book folders on this device (each book syncs and backs up separately; closed books are never modified), Series Codex comparison with explicit one-time per-field Copy/Update (guarded by automatic History checkpoints), Series Timeline across books, and staged New Book in Series creation with optional Codex/calendar seeding.
- **Keyboard:**
  - a Vim mode setting.
- **Other:**
  - a Details panel when the window is too narrow for the margin;
  - collapsible section headings in Contents.

## Product ideas (later, notes only)

- **Release groundwork:**
  - the name: done (2026-10-26), Kalem; see SPEC.md;
  - code signing: unsigned at launch with GPG-signed checksums (Certum's €25 open-source certificate as an option), SignPath once the project has releases and users; macOS unsigned at first, then the $99/year Apple Developer membership; Flathub for Linux later.
- **Business model (leaning, 2026-10-24):**
  - the app is free, as a gift to the writing community, with an optional payment ("pay what you want", like itch.io);
  - published on itch.io and on its own site with a link to pay;
  - open source (GPL), which also qualifies it for SignPath signing;
  - income later from the optional services (Sync, Publish, the AI token plan).
- **Kalem Sync:** paid, end-to-end-encrypted sync, where the server only sees ciphertext.
- **Collaboration on Sync:** review links where beta readers comment in the browser, and their notes land in the margin; co-authors.
- **Web app:** a browser client of Kalem Sync, plus a free demo.
- **Kalem Publish:** one-click hosting of a book or serial as a hosted reader site (`*.kalem.page`), with a free tier and paid author hosting.
  - Non-E2EE hosted boundary: both public pages and Studio reader-gated pages are hosted and moderated server-side (zero-knowledge E2EE stays strictly in Kalem Sync).
  - Reader payments and a marketplace only later.
  - Publishing to existing platforms first: Gumroad, itch.io, Draft2Digital, Royal Road, Wattpad, KaryaKarsa.
- **A paid AI token plan** in the AI flavour, next to bring-your-own-key and local models.
- **A "human-written" badge** backed by the writing history.
- **Content principle:** the app is neutral, and the hosted services have rules. Legal review is needed before launch.

## Left out

- Editable Scrivenings, split editor (Chapter Flow is read-only).
- Dictation, linguistic focus.
- Deadline-based targets, text statistics, automatic zip backups (history covers most of this).
- Scapple integration.
- Live co-editing (Google Docs style), wikis, and workspaces.
- A "suggest while typing" mode.
- **Visual novel engine / Ink scripting (old M8):** retired from the app roadmap (a full playable VN runtime is a separate product; defensive `type: vn` compile exclusions remain only for backward compatibility with older project files).
