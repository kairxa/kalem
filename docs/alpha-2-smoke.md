# alpha.2 smoke on Windows (about 30 minutes)

Before: install alpha.1 if it isn't there, and make one small project in it (a chapter, two scenes, a Codex
character). Keep it; step 2 opens it in alpha.2.

## 1. Update from alpha.1
- [ ] In alpha.1: gear › Check for updates finds alpha.2, downloads, and Restart to update works.
- [ ] alpha.2 starts and reopens the project you had open.

## 2. An alpha.1 project in alpha.2
- [ ] It opens without a warning; scenes, Codex, and History are all there.
- [ ] Type a sentence, wait for "Saved", close Kalem, reopen: the sentence is there.

## 3. Google Drive (the reason for this run)
- [ ] Install Google Drive for desktop and note: **stream or mirror** mode, and the **drive letter or folder** it uses.
- [ ] Create a project inside My Drive. Kalem should treat it as a synced folder: History works, and there is **no
      `.git` folder inside the project** (show hidden files in Explorer to check).
- [ ] Close and reopen it; first open in stream mode may show "Getting the project's files…", then it opens.
- [ ] If you can: edit the same scene from a second device or the Drive web page to make Google Drive make a conflict
      copy. **Send me the conflict copy's exact file name** (Kalem doesn't recognise Drive's naming yet).

## 4. Open in its app (Research)
- [ ] Put a .docx and an .mp3 in the project's `research` folder in Explorer. In Research, each shows
      "Open in its app" and "Show in folder"; both work (Word opens the .docx; Explorer opens with the file selected).

## 5. Help and the guide
- [ ] Gear › Help: search "bold", open the answer, click Show me: it closes Settings and rings the right button.
- [ ] Open the guide: "Learn Kalem" opens on "Start here". Close Kalem, reopen the guide: your edits in it are kept.
- [ ] Switch Kalem to Bahasa Indonesia (Settings › General › Language) and open the guide: "Belajar Kalem".

## 6. Startup time
- [ ] Run the real smoke (`e2e/real/run-smoke.sh`): it prints the launch-to-first-screen time and adds a line to
      `startup-trend.csv`. Tell me the number and whether the [CHECK] items in its output look right.

## Tell me
Stream or mirror, the drive letter or path, the conflict copy's name, the startup number, and anything that felt wrong.
