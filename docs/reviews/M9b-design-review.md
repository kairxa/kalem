# M9b design review: the AI task panel

**Total: 7.8 / 10 (7.6 before the quick wins were fixed). No ⚠️ fatal items.**

Two ⚡ items were found and fixed during the review: the panel covered the text, and the Codex snippets were cut mid-word. Three of the four 💡 items (3–5) were fixed right after; item 6 is listed for later.

**Screenshots read** (1440×900, mock mode, after the fixes):
- `test-results/design-review/ai-panel-{estimate,running,notes,edits,synopsis,answer,codex}{,-light}.png`
- `test-results/design-review/ai-write-notes{,-light}.png`
- The same views as baselines in `e2e/__screenshots__/ai/visual.spec.ts/`.
- **Before the panel fix:** the first `ai-panel-notes.png` and `ai-panel-answer.png` baselines, where the panel ran over the right edge of the text column and the whole margin.

**Concept:** the assistant is a second reader in the margin. It leaves proofreader's notes and tracked suggestions, never prose of its own. The panel says exactly what it will read before anything goes. Concept 8/10, so the cap doesn't apply.

| Dimension | Score | Why |
|---|---|---|
| Philosophy alignment | 8 | One quiet drawer in the vessel's own surface. AI notes use the comment ink with a small-caps "AI NOTE" header, so they sit in the margin like any other note and never shout "AI". |
| Visual hierarchy | 8 | The serif title, then one serif result line ("3 notes added."), then quiet detail (restore point, tokens). Prose stays first because the page narrows instead of hiding under the panel. |
| Craft quality | 8 | Hairlines, radii and the 22 px gutter match the memory sheet. Fixed here: the panel overlapped the text, snippets broke inside words, every result row repeated "Placed", and edits hid their proposal. (7 before these fixes.) |
| Functionality | 8 | Estimate, Send, Stop and the result read at a glance. Consent asks only for missing kinds. Elapsed seconds show during a run. Esc returns to the editor. The result is announced once. "Ask the model…" is weak as an affordance. |
| Originality | 7 | The margin notes and the "what would be read" list are the vessel's ideas. The drawer itself is a familiar side panel. |

## Keep
- **What would be read, listed** ("Scene titles · This scene, 229 words · Synopses and story memory · Codex: 7 entries · Comments left out") with tokens and "Free, runs on this computer". It is the clearest consent surface in the app.
- **AI notes look like the writer's own notes**: the same margin card, the same leader and dot, the same vermilion, told apart only by the small-caps header.
- **Synopsis Now / Proposed**: two small-caps labels and two serif paragraphs, with Use as the only outlined button.
- **The running state**: one serif line ("Reading “Lanterns on the Water”…"), a quiet seconds counter, and Stop where Send was.
- **The page narrows when the panel opens**: the text column and margin re-flow, at the panel's 0.24 s ease.

## Fix
1. ⚡ **Fixed: the panel covered the page.**
   - *Before:* a fixed 360 px drawer over the desk. At 1440 px it clipped the right edge of the text column and hid the whole margin, AI notes included.
   - *Fix:* a plain, generic `--aside-w` root variable, which `.main` keeps free as `padding-right` (0.24 s). The panel sets it while open.
   - *After:* `ai-panel-notes.png` shows the text column whole and the AI notes in the margin beside the panel.
2. ⚡ **Fixed: Codex snippets cut mid-word** ("ght. Paper lanterns…", "…back f").
   - *Fix:* `codex_suggest::snippet` (and the mock's copy) now cuts between words and marks each cut with "…". The name itself is never cut.
3. 💡 **Fixed: Edit results list only the old text.**
   - *Current:* "close enough · Placed".
   - *Problem:* you can't see the proposal without finding it in the page.
   - *Fix:* `close enough → near enough` in the serif, with the arrow in `--ink-3`.
4. 💡 **Fixed: "Placed" under every item.**
   - *Current:* the outcome repeats on every row even when all were placed.
   - *Fix:* show the outcome only when it isn't `placed` (stale, ambiguous…). The header line already says how many were added.
5. 💡 **Fixed: "Ask the model…" reads as text.**
   - *Current:* a borderless label under the candidates.
   - *Fix:* give it the quiet button's hairline (`1px solid var(--line)`, radius 6 px), like Create.
6. 💡 **The caret paragraph shows long raw AI markup** (`{==…==}{>>@ai: …<<}`). This is M6a's active-line mode working as designed, but AI notes are longer than most human comments.
   - *Fix:* consider letting a note's text stay hidden on the active line when it has a margin card. This is a dialect/editor change for a later milestone, not M9b.

## Quick wins
All three were done in this run: `placed` outcomes hidden (item 4), `old → new` for edits (item 3), a hairline on "Ask the model…" (item 5). Re-baselined: `ai-panel-{edits,notes,codex}{,-light}.png`.

## Verdict
**Passes the milestone bar.** There are no fatal items, and both important items are fixed in this run. Item 6 is listed for the next milestone that touches the editor's active-line marks.
