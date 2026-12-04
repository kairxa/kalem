# M10 design review: the updater's surfaces

**Total: 8.0 / 10. No ⚠️ fatal items, no ⚡ items.**

**Screenshots read** (1440×900, mock mode, the new baselines in `e2e/__screenshots__/app/visual.spec.ts/`):
- `titlebar-alpha.png`: the bar of an alpha build with a project open;
- `welcome-alpha-note.png` and `welcome-alpha-note-id.png`: the first-launch note, English and Indonesian;
- `settings-updates.png`: an update ready, with its notes open;
- `settings-updates-failed.png`: a refused update;
- `settings-about-alpha.png` and the re-made `settings-about.png`: About with the version line;
- `settings-updates-light.png`: Utsuwa Light (re-made after this review: its first take was dark; see Fix 1);
- the AI flavour's `ai-mcp.png`: Updates and About under Settings › AI.

**Concept:** an update is a quiet fact, never an interruption. The app says what it will do and what it sends ("no ID and nothing from your projects"), and nothing appears over the writing while it downloads. The only interruption is the writer's own click on Restart to update. Concept 8/10, so the cap doesn't apply.

| Dimension | Score | Why |
|---|---|---|
| Philosophy alignment | 8 | Every surface is a few lines of type. The note has no card, colour bar or motion. The pill is a hairline label in `--ink-3`. The update's only colour is the akari dot on the gear and the 2 px progress line. |
| Visual hierarchy | 8 | One state line per state ("Kalem 0.1.0-alpha.4 is ready to install."), then at most one button. The release notes are the only serif in the group: they are prose, so they read first once opened. |
| Craft quality | 8 | The pill matches the Revision pill's hairline language; the buttons match "Ask the model…" and Create (1 px `--line`, radius 6 px). About's version line uses the serif at 15 px, a step above the 14 px list titles below it. |
| Functionality | 8 | Each failure has its own plain line. The checkbox, Check now and Restart follow a natural tab order. The gear's dot and its tooltip ("Settings (an update is ready)") lead to the Updates group, which scrolls into view. The note's choice is the same switch as the setting. |
| Originality | 8 | The privacy sentence beside the switch, and the note that offers the switch before any request, are this app's ideas. The rest is a familiar settings pattern done quietly. |

## Keep
- **"It sends no ID and nothing from your projects. While this is off, Kalem never goes online for updates."** A plain promise next to the switch, and the tests hold the app to it.
- **The note before any request:** the first-launch note carries the switch, so the writer can say no before anything goes out.
- **Notes as prose:** a ready update's notes open in the manuscript serif, as plain text (no links, no markup).
- **No modal, ever:** the download shows only in Settings; the ready toast waits while focus mode or a sheet is up.

## Fix
1. 💡 **Fixed: the light shot was dark.** The first `settings-updates-light.png` used `theme: 'light'` without `colorScheme: 'light'`, so it rendered Utsuwa Dark. The test now sets both, as the other light shots do, and the baseline was re-made.
2. 💡 **The automatic-check hint runs to four lines** at the sheet's width. It could lose "About once a day," (the schedule is the least important clause), but each sentence is a promise the tests check. Left as is.
3. 💡 **The title-bar pill moves the crumb right** by the pill's width on alpha builds. Acceptable while alpha; a stable build has no pill.

## Verdict
**Passes the milestone bar.** Nothing fatal, nothing important open.
