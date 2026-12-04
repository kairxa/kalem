# Design Polish (3/4): History, Revision Compare, Conflicts, and Search Review Record (#33)

**Scope:** History view (Versions, Project History, Writing stats, Snapshot sheet), Revision mode & Revision Compare sheet, Conflicts tab (scene diff, manual YAML/text merge, folder order conflicts, third-party & Kalem Sync labels), and Project Search & Replace across Dark (Sumi), Light (Washi), High Contrast, English & Indonesian, Desktop (1440×900, narrow 1000×700), and Tablet (portrait 825×1318 & landscape 1318×825).
**Target bar:** ≥ 9.5 / 10 independently across all three visual review models (**Neon** `gemini-4-neon` high, **Sol** `gpt-6.2-sol` high, **Opus** `claude-opus-5-5` high) with 0 Fatal and 0 blocking Important findings, followed by an independent adversarial code review (`kalem-review`).

---

## Multi-Round Score Progression

| Round | Neon (`gemini-4-neon`) | Sol (`gpt-6.2-sol`) | Opus (`claude-opus-5-5`) | Key Milestones & Fixes |
|---:|---:|---:|---:|---|
| 1 | 8.8 | 8.5 | 8.3 | Initial audit across 38 desktop/narrow/tablet dark/light/HC/EN/ID captures (`e2e/review/polish-33.spec.ts`). Initial pass added `@container history` narrow breakpoints, `12px` `.compare-col` akari bar gutter, `12px` Conflicts count pill floor, quiet `DiffText` / `CompareView` / `ConflictsTab` / `SearchPanel` polish, and tablet History touch ergonomics. |
| 2 | 9.4 | 9.4 | **9.5** ✅ | Resolved all R1 findings across 40 captures (added `history-diff-delete-dark` and `revision-compare-chars-dark`): split `DiffText` insert/delete runs around newlines (eliminating stray vertical green `|` bars); added lossless `cleanDiffOps` coalescing and aligned `paragraphRows` side-by-side rows; styled `.plus` with `--ins-bg` diff-legend wash and replaced lone `Characters` pill with `Words | Letters` (`Kata | Huruf`); moved signed conflict delta into sticky `.chead` with arrival clearance, lowered History toasts to `bottom: 20px`, monospace `.code` YAML merge view, `.moved` folder highlights, consistent `Cancel → Primary` action order, ochre conflict dots, and `Mine / Theirs (<source>)` third-party labels; suppressed `FormatBubble` on Search jump, cleared stale search selection on invalid regex/empty query, added persistent active-hit highlight, `--akari` wash checkboxes, Literata `Search` heading, `54px` `.where` gutter, and clean regex errors; scoped Android `.quiet` rules to `button.quiet`, gated `tablet-history-readonly` to Versions tab, added italic empty Writing stats copy, switched revision marks to dashed underlines with no double underline over Codex mentions, and added active round colour swatch on `"Show revision colours"`. **Opus graduated at 9.5 / 10.** |
| 3 | **9.6** ✅ | **9.6** ✅ | *(graduated R2)* | Converted `Words | Letters` in `CompareView.svelte` into a true two-option `role="radiogroup"` with direct `role="radio"` buttons, arrow-key navigation, roving `tabindex`, neutral `"Compare by"` (`"Bandingkan menurut"`) group label, and idempotent selection (plus a mid-word edit `harbour` → `harbor` / `light` → `lights` in `polish-33-revision-compare-chars-dark.png`); framed `.theirs.code` YAML in `.theirs-frame` (`border: 1px solid var(--line-soft)`, `background: var(--bg-drawer)`, thin horizontal scrollbar, and conditional `20px` right-edge overflow fade); unified `.col ol li` padding so `1.`/`2.`/`3.` folder markers stay rail-aligned on `.moved` rows; gated `.colheads::after` fade on `scrollTop > 0`; measured real DOM toast overlap for identical dark/light conflict arrival framing; and paired `.minus` symmetrically with `.plus`. |

---

## Final Verdicts (All ≥ 9.5 / 10)

- **Neon (`gemini-4-neon`, high):** **9.6 / 10** — 0 Fatal, 0 Important (roving `tabindex` Polish item also applied before merge).
- **Sol (`gpt-6.2-sol`, high):** **9.6 / 10** — 0 Fatal, 0 Important (roving `tabindex` and `"Compare by"` group name Polish item also applied before merge).
- **Opus (`claude-opus-5-5`, high):** **9.5 / 10** — 0 Fatal, 0 Important (graduated Round 2; scroll-gated fade, DOM toast overlap check, symmetric `.minus` pill, and mid-word Letters capture also applied in Round 3).

---

## Verification Evidence

- Repeatable review & axe/geometry capture spec: `e2e/review/polish-33.spec.ts` (40 states across Dark, Light, High Contrast, Indonesian, narrow 1000×700, tablet portrait 825×1318, and tablet landscape 1318×825).
- Diff & granularity unit tests: `src/lib/stores/history.test.ts` (`cleanDiffOps` lossless coalescing and `paragraphRows` alignment) and `src/views/History.test.ts` (direct `Words | Letters` radio idempotency).
