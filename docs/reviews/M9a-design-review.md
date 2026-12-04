# M9a design review: Settings › AI, the consent sheet, the memory sheet

**Total: 7.6 / 10. No ⚠️ fatal items.** One ⚡ important item was found and fixed in the integration pass. The rest is 💡 polish, listed for M9b.

Reviewed 2026-10-25 (integration pass), at 1440×900 against the mock (`bun run e2e --project=ai e2e/ai/shots.spec.ts`; also written by the full `check-m1.sh` run). Each PNG was opened and looked at:

- `test-results/design-review/ai-settings-nothing.png`, `ai-settings-connected.png`, `ai-settings-light.png`, `ai-settings-key-form.png`
- `test-results/design-review/ai-settings-chatgpt-waiting.png`, `ai-settings-signed-in.png`, `ai-settings-plan-off.png`, `ai-settings-unavailable.png`, `ai-settings-test-failed.png`
- `test-results/design-review/ai-settings-memory.png`, `ai-settings-mcp.png`
- `test-results/design-review/ai-consent.png`
- `test-results/design-review/ai-memory-estimate.png`, `ai-memory-running.png`, `ai-memory-done.png`, `ai-memory-partial.png`
- frame strip: `test-results/design-review/ai-memory-progress-strip.png`
- baselines: `e2e/__screenshots__/ai/visual.spec.ts/` (16 PNGs; the theme ones are Paper, High contrast and Glass)

**What the milestone ships (§12 M9a):** in the AI flavour only, a lazy Settings › AI section, the consent sheet and the memory sheet. Nothing else in the app changes, and the plain flavour shows none of it.

**Concept (dimension 0): 8.** The idea: "AI as a quiet utility that asks first." It is one more Settings section in the vessel's voice, with no AI chrome anywhere else. Consent is a sheet that names the project and lists exactly what is sent. The memory sheet shows the cost before anything runs. The Utsuwa restraint (an empty sheet until there is something to say) matches what the feature promises.

| Dimension | Score | Why |
|---|---|---|
| Philosophy alignment | 8 | It uses the Settings sheet's own grammar: serif section titles, quiet sans rows, hairline separators and text-link actions. The ChatGPT button is the only loud object, and OpenAI's brand format requires it. |
| Visual hierarchy | 8 | Each provider row puts its name on the left and its state on the right, with actions beneath. The sheets lead with a serif headline (the question, or "2 scenes to read"), then the details in sans, then one outlined primary action. |
| Craft quality | 7 | The rhythm and left edges are consistent. Small slips: a text-only Close sits 10 px in from the content edge in the result phase, the snippet's long lines clip at the right, and the Ollama row's name and state repeat each other. |
| Functionality | 8 | The states read at a glance: Not set up, Key saved, Signed in, Plan usage off, Not available yet, the waiting dot with Cancel. Failures are sentences in shu with the status code. Keyboard order and focus return are covered by tests. |
| Originality | 7 | It is mostly a well-made settings list. The "What is sent" list, shared by both sheets, and the estimate's "Free, runs on this computer" / "Too big for one request" lines are the parts that feel like Kalem. |

## Keep
- **One primary per view, outlined in akari**: Build story memory…, Test connection, Allow for this project, Build, Stop, Copy. Secondary actions are quiet underlined text (Add key, Forget story memory, Not now, Close).
- **The consent sheet is a question, not a form.** The serif title is the question itself ("Send text from "Kapal Lentera · The Lantern Ferry" to Anthropic?"), followed by the small-caps WHAT IS SENT list, the provider's terms in serif, and the revoke hint in ink-3.
- **The estimate is honest and complete before anything runs**: scenes to read and scenes already remembered, tokens in and out, the cost kind (free / your plan / USD) and whether the book fits the model.
- **The progress bar** is a 2 px akari rule on the hairline. The strip (`ai-memory-progress-strip.png`) only grows, with ≥ 3 distinct frames and no blank frame, and ends on the stable "Remembered 5 scenes".
- **The ChatGPT button** follows OpenAI's format (white logo on a dark pill in dark themes, the black logo on a light pill in light themes). It is the only filled button in the section, so it reads as a brand mark rather than as Kalem's own emphasis.

## Fix
1. ⚡ **(fixed)** *plan-off showed the plan-usage disclosure.* **Current:** after a sign-in without plan usage, the row said "ChatGPT plan usage isn't enabled" and, directly under it, "Eligible usage in this app uses your ChatGPT plan…". **Problem:** the two lines contradict each other. **Fix:** the disclosure is shown only when the sign-in result has `plan_usage: true`, which means after **Enable plan usage** when the first sign-in had none (`src/lib/ai/store.svelte.ts`). This is now asserted in `e2e/ai/chatgpt.spec.ts` (no disclosure on plan-off, then visible after Enable) and in `src/lib/ai/store.test.ts`.
2. 💡 *The Ollama row repeats itself.* **Current:** "Ollama (on this computer)" on the left and "On this computer" as the state on the right. **Fix:** let the state say something new, such as the address's reachability after a list or test ("Answering" / "Not answering"), or keep the name as just "Ollama". This changes `ai.provider.ollama` and 5 baselines, so it moves to M9b.
3. 💡 *Close is misaligned in the memory sheet's result phase.* **Current:** the only action is the text-button Close, and its text starts 10 px right of the content edge (x 1093 vs 1083). **Fix:** in `data-phase="result"`, give Close the outlined primary style (it is the one thing left to do), or set `margin-left: -10px` on a lone text button.
4. 💡 *The kalem-mcp snippet clips at the right edge.* **Current:** `pre` with `overflow: auto` cuts `"C:\\Program Files\\kalem\\vi…`. It scrolls and is keyboard-reachable (`tabindex=0`), and Copy is the main path. **Fix:** a soft right-edge fade on the `pre` when it overflows, or `white-space: pre-wrap` with `overflow-wrap: anywhere` for the path lines.
5. 💡 *The running phase is very empty*: a bar and "Scene 2 of 2". **Fix:** add the title of the scene being read in ink-3 under the label (the progress event already carries its `id`).
6. 💡 *"Too big for one request" on a tiny book* in the estimate shot: this is the contract's rule (`book + 8,000 ≤ context`) applied to the mock's 8,192-token llama3.2, so it is correct. A real Ollama model's catalogue context is 131,072.

## Quick wins
1. Make Close the outlined action in the result phase (one class).
2. Add the scene title to the running label (data already there).
3. Drop "(on this computer)" from the Ollama row's name, or give its state a real meaning.

## Verdict
**No ⚠️ fatal items: M9a's design exit bar (DoD #34) is met.** The one ⚡ item is fixed; the 💡 items are listed for M9b, which will touch these views again.
