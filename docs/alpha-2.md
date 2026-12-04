# alpha.2: the running list

Ideas and changes for `0.1.0-alpha.2`, on the `alpha-2` branch (rebased onto `main` when licence work or bug
fixes land there). Each item says where it stands. Decisions go to ARCHITECTURE §14; this file is the list.

For the release: `docs/alpha-2-whats-new.md` (the notes for testers, plain words; the user edits them) and
`docs/alpha-2-smoke.md` (the Windows smoke checklist, about 30 minutes).

## Done on the branch

1. **Reopen the last project at start** (user, 2026-10-29). People rarely jump between projects, so Kalem opens
   the one that was open when it quit. Close project, then quit, starts on Welcome. Settings › General ›
   "Reopen the last project" (on by default) turns it off. No Welcome flash before the project; a crash or hang
   while reopening shows Welcome next time instead of looping; a missing folder says so. ARCHITECTURE §14 #41,
   contract § Reopening at start.
2. **The gear opens a menu first** (user, 2026-10-29): General, AI (AI edition only), Check for updates,
   About. A page opens the Settings sheet on that page; the sheet has the pages as tabs. Ctrl+, still opens
   General directly. ARCHITECTURE §14 #41.
3. **Check for updates answers in the menu** (user, 2026-10-29): it runs at once and shows the result as a
   small section right below the item, with Restart to update when an update is ready. No second screen.
4. **A project in a streamed cloud folder opens much faster** (user's Mac report, 2026-10-29): Kalem reads its files
   16 at a time first instead of downloading them one by one, and Welcome says "Getting the project's files: n of
   N…" while it does. Windows has the same streamed folders (Google Drive, OneDrive). ARCHITECTURE §14 #42.
5. **Corkboard and Plot drags no longer shake on macOS** (user's Mac report, 2026-10-29): Safari's engine no longer
   starts its own text selection or drag under the card. ARCHITECTURE §14 #42.
6. **No fixed ceiling on the startup bundle** (user, 2026-10-29): the per-change jump alert and the lazy-view rules
   stay. ARCHITECTURE §14 #29.
7. **A slow open says so from the start** (user, 2026-10-29): "Opening…" with a moving hairline after 0.2 s, the file
   count while a cloud folder downloads, and after 3 s "In a synced folder? The first open takes a while. Your project
   is safe." with the tip to keep the folder on the device ("Available offline"). A slow reopen at start shows it too.
   ARCHITECTURE §14 #43.
8. **The UI/UX batch** (picked by the user, 2026-10-29; review items, ARCHITECTURE §14 #43):
   - **U1 Conflicts you can act on:** the conflict's title and Keep mine / Take theirs / Merge stay in sight while
     the copies scroll; Merge by hand starts at the top; the save-conflict toast says what happened in plain words,
     with Compare (opens both in History) and the copy's path on the pointer; toasts sit above the desk's bottom row.
   - **U2 An empty book that invites you in:** a new project's Write view says "An empty book. Where would you like
     to begin?" with Write the first scene (caret in it) and Plan it first; an empty text says "Begin here."; the
     empty Codex says how an entry is made.
   - **U7 No machine words:** story-order keys read as dates ("15 Aug 1989, 06:00") in the Plot columns (Details
     keeps the key: it is what you edit); the menus show review rows only where there is something to review;
     "Rename file to match title" only when they differ.
   - **U8 Compile errors in the writer's words:** "Couldn't save the PDF file:" and, for a file open elsewhere, a
     full disk or a folder Kalem can't write to, what to do.
9. **Custom Codex kinds** (user, 2026-10-29): + › Custom… (and the create popover's Custom…) asks a name and a
   colour from the preset inks; the kind gets its own group in Contents, its colour on marks and cards, and a ⋯ menu
   to rename, recolour, or delete it (its entries move to another kind first). As many kinds as you like; an entry
   switches between any two. Stored as `codex/custom/<id>/` plus a `kalem.yaml` line. ARCHITECTURE §14 #44.
10. **The second UI/UX batch** (picked by the user, 2026-10-29; review items, ARCHITECTURE §14 #45):
    - **U3, the half that fits the gear-menu spec:** Compile says its name beside its icon (its icon only under
      1,320 px, where the centred tabs need the room); the gear menu's update line keeps to one line.
    - **U4 History counts that agree:** the compare reads "Since then: +16 words", so it no longer looks like it
      contradicts the version's own "+11 words"; a side with nothing in it is left out ("−0 words").
    - **U5 The bubble and the suggestion bar sit on the line grid:** both are 28 px tall and centred on the line
      above the text, 6–12 px from it, instead of across two lines; the suggestion bar says "Accept · Reject" in
      words.

11. **The writing desk batch** (the user, 2026-10-30: "all good", the rest of the review list, prioritised by Claude;
    ARCHITECTURE §14 #46):
    - **U11 Curly quotes as you type:** " and ' become “ ” ‘ ’ (Settings › Writing, on by default); Ctrl+Z right after
      gives the straight one back; code, HTML, and addresses keep theirs.
    - **U12 Search marks its matches in the scene:** an akari wash on each match while the panel is open, the opened
      one underlined; a regex marks what the search itself found.
    - **U10 Only the markup the caret touches:** a bold word, a link, or a suggestion shows its marks only while the
      caret is at it, so entering a paragraph no longer reflows it; a link's address reads "(…)" until the caret is in
      it; a comment's text stays in the margin. The setting now reads "Show marks where I'm editing".
    - **U6 Mentions in the margin:** with the margin shown, the pointer on a name lights its margin card ("Appears in
      N scenes") instead of a second card over the text; in Focus the names have no underline until pointed at.
    - **U14 Notes stay by their lines:** Details lists only the fields with a value ("Add a field" for the rest), and
      the first keystroke in the prose folds Details and Context. (The review's scrolling Details was tried and
      dropped: it clipped the date picker.)
12. **Google Drive on Windows counts as a synced folder** (a note relayed by the user, 2026-10-30): a project there
    was a plain folder, so History's `.git` stayed inside it and Google Drive synced it between two writers (which
    corrupts it). Kalem now knows Google Drive by its own marker folders (any drive letter, any language) and by its
    default places (`G:\My Drive`, `Shared drives`, `Other computers`; `My Drive` and `Google Drive` in the user
    folder), and also iCloud for Windows, Box, Nextcloud, and ownCloud. A project already there heals on its next
    open: its `.git` moves to the per-device store. Not yet: Google Drive's own conflict copies (their naming needs a
    real sample).
13. **The look batch** (the review list, prioritised by Claude; ARCHITECTURE §14 #47):
    - **U13 Items get their own colour:** celadon (seiji), so gold means only "where you are" again.
    - **U9 Settings › General shows the prose it changes:** no dimming, and the text moves left of the sheet when
      there's room (the margin steps aside meanwhile).
    - **U17 One room header and one rule for sheet buttons:** switching rooms with Ctrl+1–5 no longer moves the
      title; every sheet ends with Cancel as text and the action as a gold hairline at the right (no more blue Save).
14. **The rooms batch** (the review list, prioritised by Claude; ARCHITECTURE §14 #48):
    - **U18 Open in its app:** a research file Kalem can't show gets "Open in its app" and "Show in folder" (only
      files listed in Research, checked to stay in its folder; two small commands of Kalem's own instead of the
      opener plugin the user approved: an even smaller permission).
    - **U15 Grid · Plan:** one switch at Plot's top right, "Grid · Plan 3/7", in both rooms; no "×" that reads as
      "discard".
    - **U19 A smaller Plot band:** the beats not placed yet fold into "11 beats not placed ›"; an empty grid shows
      only Add plotline.
    - **U16 Recent first on Welcome** when there are recent projects.
    - The AI flavour's consent and memory sheets take the sheet-button rule (U17).
15. **Small fixes before the release** (three items from "Ideas, not started", 2026-10-30; ARCHITECTURE §14 #50):
    - **The flaky `concurrent_writer`, fixed:** a listing no longer fails whole when a save lands mid-scan, and the
      MCP reader waits out a save instead of calling the scene missing.
    - **The Revision pill under the tabs, fixed:** while the pill is in the title bar the tabs join the row, at any
      width, so they never run under it.
    - **Startup time in the real-app smoke:** launch to Welcome (or the reopened project) visible, as a trend with a
      loose warn-only budget, instead of guarding startup by bytes.

16. **Help and the "Learn Kalem" guide** (user, 2026-10-30, after their friend, a casual writer coming from Google
    Docs, found every feature a "WHAT!"; ARCHITECTURE §14 #49): a guide project of 12 short scenes in 4 chapters that
    teaches by doing (English and Indonesian, bundled, built on demand and reopened after; a version stamp rebuilds an
    outdated copy), and Help in the gear menu before About: 30 searchable "How do I…?" answers, 26 with "Show me" that
    takes the writer to the place. "New to Kalem? Open the guide" on Welcome and in an empty book. From now on every
    feature change updates its Help entry and guide scene (CLAUDE.md).

## Ideas, not started

From the UI/UX review (`docs/reviews/alpha2-uiux-review.md`, 2026-10-29; U-numbers are its items). All
nineteen are done above (U3's other half, moving Close project into the gear menu and renaming General, goes against
today's menu spec).

From the user:
- **Windows' download mark on research files: not needed** (raised by the U18 review, 2026-10-30; dropped by the
  user the same day). The review assumed Add files copies Office files; it takes only PDFs, pictures, and notes
  (`check()` in `core/research/mod.rs`), so Word, Excel, and RTF files reach `research/` only through an Explorer
  copy, which keeps the mark itself. Office's Protected View is unaffected.
- **CI after Kalem goes public** (2026-10-30): the release gate on GitHub Actions, and an agent dispatched on a
  red step (retry once first; it only opens a pull request; no secrets; a turn cap). The plan:
  `docs/ci-after-public.md`. Not built until the repository is public.
- **Mac as a release target** (2026-10-29): parked by the user ("no need to support Mac in alpha builds"):
  rebindable shortcuts (Cmd+1–5), updates, Gatekeeper signing, and the title bar: the crumb's save state runs under
  the centred tabs at 1,181–~1,480 px, since its width rule doesn't count the 72 px kept for the traffic lights (found
  by the U3 review, 2026-10-29).
- **Stop a slow open** (2026-10-29): a way back to Welcome while a cloud folder downloads. Not built: a blocked read
  can't be cancelled; the reassurance line (Done 7) covers the worry for now.

(add new ones here)
