# kalem: a lean, modern Scrivener for every OS

Status: requirements (Q&A 2026-10-21, decisions 2026-10-22). Architecture: `docs/ARCHITECTURE.md`. Design: Utsuwa (`design-demos/3-designer.html`).

## Why
Scrivener has no Linux build, looks dated, and has too many features. Kalem keeps the parts a novelist uses, adds a few modern ideas, and runs on Linux, Windows, and macOS.

## Audience and scope
- A personal tool for now. Polish, i18n, and installers can wait.
- Desktop first: Linux, Windows, macOS. Android phones and tablets are planned to ship with Kalem Sync (`docs/mobile.md`, pending its first-APK check); iOS later.
- Sync: put the project folder in Dropbox or Syncthing, or push it to a git remote. No servers.

## Tech
- Tauri 2. Rust backend for file I/O, git, search, and export.
- Svelte frontend.
- Look: the **Utsuwa** direction (Kenya Hara–inspired, dark by default): minimal and typographic, binder as a book spine that unfolds, notes in a true margin.
- Test on Linux (WebKitGTK) early. It's the quirkiest webview.

## Writing
- Mainly fiction and novels, in English and Indonesian. Japanese-language prose (IME, furigana, vertical text) is not a day-one goal.
- ~~Visual novel scripts in the same project as prose, sharing the same Codex.~~ *(Retired — see item 9 below; prose and manga/comic storyboards are the active formats.)*

## Feature list

### Core
- **Binder:** project tree with chapters and scenes, reordered by drag and drop.
- **Editor:** Markdown with live styling (Obsidian / Typora style).
- **Autosave.**
- **Labels and status** per document.
- **Word targets:** per project and per session.
- **Focus mode:** distraction-free, full-screen.

### Planning and organizing
- **Corkboard:** index cards showing synopses.
- **Outliner:** a table of scenes with their metadata.
- **Keywords and custom metadata:** POV, in-story date, location, and so on.
- **Collections:** saved searches and hand-picked groups.
- **Templates:** character sheets, location sheets.
- **Timeline / plot grid.**

### Story knowledge
- **Codex (story wiki):** characters, places, items. Their names in scenes get auto-linked and tracked.
- **Research folder:** PDFs, images, web clips, and notes kept inside the project.
- **Name generator:** names from many cultures (English, Indonesian, Japanese, and more), filtered by culture and gender. Generates a list to pick from, with a ★ shortlist. Romanisation uses macrons where they apply (Satō, Yūki). One click creates a Codex entry from any name.

### Editing
- **Comments and footnotes** that compile properly.
- **Revision mode:** edits coloured per revision round.
- **Project-wide search and replace,** with regex.

### History and safety
- **Snapshots and history:** git under the hood, invisible in the UI. Optional remote push/pull for advanced use.
- **Writing history:** daily word stats and charts.

### Output (compile)
- **Novel:** DOCX (manuscript format), PDF, EPUB, Markdown/HTML.
- **Manga / Comic:** layered PSD, transparent rough overlay PNG, lettering/balloons sheet, Typst Artist Script & Rough Storyboard PDF.
- ~~**Visual novel:** Ink.~~ *(Retired.)*

### ~~Visual novel mode~~ *(Retired — not built)*
- ~~Script blocks in light Markdown, plus a branch graph view, compiled to Ink.~~ *(See Build order #9 below.)*

### AI (optional, off by default)
- For example: scene to synopsis, continuity check against the Codex.
- Bring your own API key, use a local model, or connect your own OpenAI- or Anthropic-compatible endpoint.

## Ready-for-release groundwork (cheap now, valuable later)
- **UI in English and Indonesian:** every UI string lives in translation files from the start (`en`, `id`). No hard-coded text in components.
- **Import:**
  - from **Scrivener (`.scriv`)**, keeping the binder structure, text, synopses, labels/status, and notes;
  - from a **Markdown folder** (e.g. an Obsidian vault).
  Planned alongside Compile (Milestone 5 in the architecture numbering).
- **Product name: Kalem** (chosen 2026-10-26, replacing the codename "vibel").
  - Turkish *kalem* = pen (from Arabic *qalam*, Greek *kálamos*, the reed pen); Indonesian *kalem* = calm. The domain kalem.ink reads aloud as "calming".
  - Written "Kalem" wherever people read it; `kalem` for code, files, and IDs (`.kalem/`, `kalem.yaml`, `kalem-mcp`, app ID `ink.kalem`).
  - Checked (a first screen, not legal advice): no writer or public figure by that name; no live KALEM software mark in the US or Indonesia (DJKI, classes 9/41/42); domain kalem.ink.
  - Why "vibel" was dropped: "vibe" reads as AI ("vibe coding"), it rhymes with "libel", and its pronunciation is unclear.
  - **Criteria it met:** no AI connotation; easy to say in English and Indonesian; fits Utsuwa (quiet, crafted).
- **Possible later:** code signing (Windows SmartScreen, macOS notarization), an update mechanism, and one-time pricing.
- **Product ideas (way later, after dogfooding):**
  - **Kalem Sync:** our own end-to-end-encrypted storage/sync service, as a paid subscription. The server only ever sees ciphertext.
  - **A no-AI build:** a separate build with every gen-AI feature removed at compile time, for writers and publishers who want proof the tool has no AI in it.
  - The architecture keeps both cheap: AI stays behind a build flag from M9 on, and sync stays folder-based with generic conflict handling (ARCHITECTURE §14, items 12–13).
  - **Paid AI token plan:** in the AI build, as an alternative to bring-your-own-key and local models (both stay free).
  - **Publishing (agreed order, 2026-10-22):**
    1. **Publish to existing platforms:** EPUB for Gumroad, itch.io, and Draft2Digital, plus chapter-ready output for Royal Road, Wattpad, and KaryaKarsa. Builds on Compile (M5).
    2. **Kalem Publish, hosting only (agreed first version):**
       - **Who pays what:** the author pays Kalem for hosting. Kalem never touches reader money, so there are no payouts, author identity checks, or marketplace tax.
       - **Plans:** monthly and yearly. Lifetime (around $60, one site, a fair storage cap) only as a limited early-supporter offer, because hosting is an ongoing cost.
       - **Pricing approach:** price on the author's value ("my novel has a proper home"), not on hosting cost. Consider regional pricing (IDR) and a free tier (see the pricing notes).
       - **How authors earn:** their own way, through support links on the page (Patreon, Ko-fi, Trakteer, KaryaKarsa, Gumroad…).
       - **Pages:** one click publishes from Kalem to a static site on Cloudflare: a book or serial, a chapter list, Utsuwa reading typography, light/dark, and RSS for new chapters. A custom domain is optional.
       - **Private pages:** encrypted in the app, unlocked by a password the author shares or sells elsewhere. The server can't read them (same technology as Kalem Sync). This is the riskiest Publish feature: an audience the host can't see. Guards:
         - **text only:** no images inside encrypted pages, so image scanning isn't needed; the cover stays public and scanned;
         - **paid, identifiable accounts only;**
         - **strong keys:** a generated passphrase or a key in the link, never a weak human password (attackers can guess offline against the encrypted page);
         - visitor-count monitoring, with review when a page goes viral;
         - takedown by link, then an account ban, and a transparency report;
         - a report that includes the password lets us verify only that page.
         **Needs legal review (Indonesian PSE rules) before launch;** it may need adjusting or limiting by region.
       - **Public pages** are not end-to-end encrypted (anyone can read them), so they are moderated like any host: Cloudflare's CSAM scanning for images, plus fast report handling.
       - **Storage and abuse guards:**
         - storage quotas per plan, with paid add-ons beyond them; lifetime has a fixed cap;
         - hotlinking blocked, so images load only on the author's pages;
         - publishing only from the Kalem app (no plain upload), which makes bulk piracy dumps tedious;
         - watching for bandwidth spikes.
         On cost: R2 storage is about $0.015 per GB per month with free egress, so storage cost is minor. Scanlation and piracy are the real risk.
       - **Rules:** illegal content is banned by the terms, with a report button and takedown by link. How to treat adult content, especially under Indonesian law, **needs legal advice before launch**.
       - **Pricing notes (proposal, not decided):**
         - **Free tier:** one public book on a Kalem subdomain, with a small "written in Kalem" footer. This is the growth engine, since every published book advertises Kalem.
         - **Paid tier**, around $4/month or $36/year: custom domain, private pages, several books, no footer.
         - **Regional prices**, e.g. IDR, set on purchasing power rather than the exchange rate.
         - The real competition is free platforms that come with readers (Royal Road, Wattpad, Substack). Compete on ownership, looks, no ads, and one click from the editor, not on undercutting Obsidian.
    2b. **Later: reader payments.**
       - The reader's checkout email becomes their account (magic-link login, a purchase library).
       - What authors can sell: a whole book, or a subscription with early-access chapters.
       - Skip per-chapter coins at first: card fees, and Bank Indonesia's e-money rules.
       - Needs a split-payment provider (e.g. Xendit) that handles payouts to authors.
       - Public paid pages follow card-network rules, so no explicit content there.
    3. **A full marketplace** (discovery, rankings, reader app, coins per chapter) only if Publish has traction. Lesson from Kindle Vella's shutdown: readers are the hard side.
    - **Possible differentiator:** a "human-written" badge backed by the writing history (stats and snapshots). It pairs with the no-AI build, and is evidence rather than proof.
- **Content policy principle:** *the app is neutral, the services have rules.*
  - The desktop app never scans, filters, or reports anything; what people write and export on their own computer is their own business.
  - Every hosted service (Publish public and private, review links, Sync sharing) has terms that ban illegal content and **sexual content involving minors, including fictional, drawn, or written**, with takedown on report and account bans.
  - Adult content in general awaits legal advice.
- **Collaboration (part of Kalem Sync, end-to-end encrypted):**
  - **Review links:** share a scene, chapter, or book; beta readers and editors comment and suggest in the browser with no install and no account; their notes land in the author's margin (M6 format). The key stays in the link fragment (`#…`), which browsers never send to the server.
    - **Not a free Publish:**
      - paid Sync users only;
      - links expire (30 days by default, extendable) and take a handful of named reviewers (around 10);
      - hidden from search engines, no custom domain, no RSS;
      - a review-first layout ("Draft for review", comments, line references);
      - a traffic spike pauses the link and suggests Publish.
      The server enforces this from metadata (visitor counts, bandwidth, link age) without reading the content.
  - **Co-authors:** a shared Sync project, with the project key wrapped per person and a new key when someone is removed; clashes go to the existing conflict view.
  - A recovery code at setup, since lost keys can't be recovered by us.
- **Web app (later, after Kalem Sync):**
  - **What it is:** a browser client of Kalem Sync. The Rust core runs in WebAssembly, the files are end-to-end encrypted, and the server never sees readable manuscripts.
  - **Free:** a try-it demo with the sample project, stored in the browser and clearly labelled temporary. Browsers can wipe that storage (Safari after about 7 days), so a manuscript must never live only in a browser.
  - **Paid:** web access is part of the Kalem Sync subscription.
  - **Needs:** a history engine that runs in the browser (libgit2 doesn't), and storage in the browser (OPFS, or a real folder on Chromium).
- **Business model, updated leaning (user, 2026-10-24; replaces the paid-installer path below):**
  - **The app binary is free,** as a way to give back to the writing community (it was built with an idle Claude Code subscription), with an **optional payment**, pay-what-you-want style.
  - **Where:** itch.io (its optional-payment model fits exactly) plus the app's own site with a link to pay.
  - **Signing (corrected 2026-10-24):** SignPath Foundation is not available on day one: it signs only a project that is already released, and its form asks about reputation (users, downloads).
    - **Windows at launch:** an unsigned exe, with a short "Why does Windows warn me?" note on the download page. Next to each release: `SHA256SUMS` with a GPG signature, plus GitHub artifact attestations when releases are built on Actions.
    - **Optional stopgap:** Certum's open-source code-signing certificate (about €49/year in the cloud, checked 2026-10-31; it is revoked if the software is "distributed commercially": ask Certum whether optional donations count; it shows the developer's own name; the key lives in Certum's SimplySign cloud). An unsigned exe's SmartScreen reputation is per file and resets every release; a certificate carries it across releases.
    - **Later:** apply to SignPath once the repository is public and the project has releases and users.
    - **macOS:** unsigned at first (users right-click › Open), then the $99/year Apple Developer membership for notarisation.
    - **Linux:** no certificate needed; the same GPG-signed checksums, and Flathub later (it signs builds itself and updates them). The M10 updater is Windows-only for now (Linux and macOS updaters come with those releases).
  - **Updates:** a signed Tauri updater (M10), from a Cloudflare R2 bucket behind kalem.ink (`updates.kalem.ink`, `dl.kalem.ink`) while the code repo is private; an alpha channel (`0.1.0-alpha.N`) first (ARCHITECTURE §14 #25).
  - Income, if any, comes later from the optional services (Sync, Publish, the AI token plan). The notes below stay as background.
- **Business model (decided 2026-10-31): the app is free, with optional donations (itch.io-style, no minimum price); income comes from the optional services (Sync first). The 2026-10-22 leaning below is kept as history:**
  - Open-source app plus paid convenience: **$20 signed installers**, while anyone can still build it themselves (Ardour-style). Revenue also comes from Kalem Sync and the AI token plan.
  - **Licence:** **GPL** is preferred. It qualifies for free code signing (SignPath Foundation; check its terms on selling binaries first). It makes "no AI inside" verifiable. It builds trust ("your novel is plain Markdown").
  - **Fallback:** if free redistribution of builds hurts sales, move later versions to source-available (Aseprite-style). That isn't OSI, so signing would then be paid.
  - **Path (leaning):**
    - **At launch, Aseprite-style:** a paid installer, a free self-build, regional prices, and the free web demo to try it.
    - **Early buyers become "Founders":** a badge plus perks or discounts on Sync and Publish later.
    - **Once Sync and Publish bring recurring income:** consider making the app free (Obsidian-style), with Founders keeping their perks.
    - Paid → free later is easy; free → paid angers users.
  - **The price is not decided.** $20 is a placeholder; research pricing before launch (Scrivener, Ulysses, Atticus, Novelcrafter, regional purchasing power). Features first.
  - Keep the repo private until dogfooding is done. Licence (decided 2026-10-31): GPL-3.0-or-later; the app is free to download (optional donations), and outside contributions come under a DCO sign-off (`CONTRIBUTING.md`), not a CLA: no commercial dual licence, which also keeps free open-source code signing (SignPath) possible.

## Deliberately left out (for now)
- Scrivenings, split editor, typewriter scrolling.
- Dictation, linguistic focus.
- Deadline-based targets, text statistics, automatic zip backups (git covers most of this).
- Scapple integration.
- **Live co-editing** (Google Docs style), comments as threads beyond review, wikis, and workspaces. Kalem stays a writing tool, not Notion or Confluence.

## Build order (draft)
1. **Scaffold:** Tauri 2 + Svelte, project format on disk.
2. **Core:** binder, live-Markdown editor, autosave, labels/status, targets, focus mode, base theme.
3. **Corkboard and outliner,** with synopsis, keywords, metadata, and collections.
4. **History:** snapshots (git), writing stats, search and replace.
5. **Codex, templates, and name generator** (Japanese romaji first).
6. **Compile:** Markdown/HTML, DOCX, EPUB, PDF.
7. **Research folder,** comments and footnotes, revision mode.
8. **Timeline / plot grid.**
9. ~~**Visual novel mode:** script blocks, branch graph, Ink export.~~ **Retired (deferred 2026-10-22; dropped from roadmap 2026-12-11):** out of scope for the writing app.
10. **Optional AI.**
11. **Manga & Comic Storyboard (`0.2.0`, Issue #18, `docs/storyboard-plan.md`, ARCHITECTURE §14 #70):** document-level `type: comic` mode (`compile: false` on disk, optional `kalem.yaml` `storyboard:` defaults, Manga/Comic starter project template) with unified `Script | Storyboard | Read` views, facing-spread pagination & `[reveal]` turn timing, normalized pure-Rust JPEG q78 roughs under `_assets/roughs/` (tracked in Git & Synced History), device-local `Refresh roughs`, markup-stripped `Chapter sheet` (`.txt`/clipboard), Typst Artist Script / Rough Storyboard PDF, and Android `Script` + `Read` preview. Finished manga hosting/CBZ distribution stays in Kalem Publish Studio.
12. **Storyboard Minimal Stroke Canvas ("Name Pad", `0.2.x`, `docs/storyboard-canvas-plan.md`, ARCHITECTURE §14 #71) & Drawing-App Export (Issue #23, ARCHITECTURE §14 #72):** bounded rough *name* stroke pad (4-ink pen, stroke eraser, panel box & diagonal gutter knife, 2 fixed layers `rough`/`ink`, optional locked `.jpg` underlay via `![rough underlay](...)`) stored as canonical strict line-per-item JSON under `_assets/roughs/sk-<12hex>.ksketch.json`, with pure-Rust SVG rendering for Typst Comic PDF, pure-Rust 300 DPI layered `.psd` and transparent rough overlay `.png` export (desktop chapter/page + Android single-page Share), `Balloons` lettering sheet, optimistic `expected_hash` saves with `SKETCH_SAVED`, recovery backups, and deterministic stroke-level conflict combine.

## Open design questions (for the architecture phase)
- **Editor engine:** CodeMirror 6 or ProseMirror-based (Milkdown/TipTap) for live Markdown. Which behaves best on WebKitGTK?
- **On-disk format:** where scene order lives. Filename prefixes are readable but cause git churn on reorder; order in a project JSON is stable. Where metadata lives: YAML frontmatter or a sidecar file.
- **Comments and revision marks in plain Markdown:** CriticMarkup? Sidecar files?
- **Export pipeline:** bundle Pandoc, or native Rust? Typst for PDF?
- **Git:** git2 (libgit2) or gitoxide. Snapshot granularity and auto-commit policy.
- ~~**Ink compile:** inklecate binary or ink JS/Rust port. How to validate branches.~~ *(Retired with visual novel mode.)*
- **Codex auto-linking:** name and alias matching without slowing the editor.
- **Name generator data:** a bundled list of Japanese names with romaji, kanji, and gender, under a usable licence (e.g. from the ENAMDICT/JMnedict family). Pure random picks or weighted by popularity?
