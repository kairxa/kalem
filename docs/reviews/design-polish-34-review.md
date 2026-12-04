# Design Polish (4/4): Research, Names, Compile, Import, and Templates Review Record (#34)

**Scope:** Research desk (notes, images, PDFs, unsupported files, Web clips & Clip sheet fallback), Name generator & Family panel, Compile sheet (all 5 formats, warnings, progress, error), Import sheet (Scrivener 3 & Markdown folders, progress, report, errors), Template picker (scene & Codex flows), and tablet desktop-only `MobileNotYet` notice across Dark (Sumi), Light (Washi), High Contrast, English & Indonesian, Desktop (1440×900, narrow 1000×700), and Tablet (portrait 825×1318 & landscape 1318×825).
**Target bar:** ≥ 9.5 / 10 independently across all three visual review models (**Neon** `gemini-4-neon` high, **Sol** `gpt-6.2-sol` high, **Opus** `claude-opus-5-5` high) with 0 Fatal and 0 blocking Important findings, followed by an independent adversarial code review (`kalem-review`).

---

## Multi-Round Score Progression

| Round | Neon (`gemini-4-neon`) | Sol (`gpt-6.2-sol`) | Opus (`claude-opus-5-5`) | Key Milestones & Fixes |
|---:|---:|---:|---:|---|
| 1 | 8.9 | 8.4 | 8.8 | Initial audit across 52 desktop/narrow/tablet dark/light/HC/EN/ID captures (`e2e/review/polish-34.spec.ts`). Initial pass refined Research desk & PDF toolbar framing, Web Clip margin-to-inline `SOURCE` layout, Name slip perforation & touch actions, Family panel, Compile/Import/Template sheets, and tablet `MobileNotYet` notice. |
| 2 | **9.6** ✅ | 9.3 | **9.5** ✅ | Resolved all R1 findings and expanded to 56 captures (adding `compile-warning-dark`, `import-markdown-dark`, `names-focus-dark`, `names-codex-handoff-dark`): synced `Titlebar` breadcrumb to `ui.view === 'research'` without false `"Saved"` on binary files; added Names `Gender` / `How common` (`Gender` / `Kelaziman`) group labels, full-width `.meta-line` eliminating narrow `CHINE…` clipping, resting dotted part underlines, flush-left wrapped name spacing, `::before` touch targets without 44 px line-height inflation, tighter tablet culture chips, and `@container names (max-width: 940px)` Shortlist collapse; aligned Family `NAMING RULES` eyebrow, unlocked part grammar, and subgrid kana columns; removed opaque 28 px `.body-wrap.more-below::after` fades across all 5 sheets, sized `ClipSheet` fallback cleanly for 700 px height, hid empty-desk text behind sheets; hid `"Save the pictures"` in Clip paste mode while preserving state for Retry, marked URL optional, removed competing red URL border, and added `"Back to web address"`; anchored zoomed PDFs left without clipping + dark 1 px framing; raised Compile input/select borders to **3.46:1** dark / **3.16:1** light, locked controls during compile/import with indeterminate writing bar, added `LAYOUT` eyebrow, Author placeholder, writer-priority format order, and zero-shift radio labels; placed Import field errors inline with collapsed `Details` and unbroken `<code>` report path; hid inert `CodexCreate` behind `TemplatePicker` with synced selection, localized `Scene title` pill preview, dropped redundant `SCENE` tag, widened sheet for Indonesian heading; and added explanatory sentence to `MobileNotYet`. **Opus graduated at 9.5 / 10 and Neon graduated at 9.6 / 10.** |
| 3 | *(graduated R2)* | 9.4 | *(graduated R2)* | Replaced desktop Names' pointer-transparent resting `⋯` with a real clickable `name-more` (`RowMenu`) button anchored left of `☆`/`★` (hover quick-actions reveal to the left so targets never shift), raising resting glyph contrast to **4.15:1** dark / **4.02:1** light; preserved Compile `activeJob` & `progress` across dismiss/reopen with omitted `aria-valuenow`/`aria-valuemax` and static 42 % reduced-motion indeterminate bar; routed Import `nested` destination overlaps to footer beside `Import…`; added PDF uninstalled-font Libertinus Serif fallback note & `2px --akari` warning accent; tightened narrow Names culture strip onto one row. |
| 4 | *(graduated R2)* | 9.4 | *(graduated R2)* | Captured launch-time `scopeLabel` in `CompileStore.activeJob`, skipped `activeJob.format` inside `fixScopes()` while running, synthesized the frozen scope option in `CompileSheet`, and put the specific translated overlap sentence directly inside Import's footer `role="alert"`. |
| 5 | *(graduated R2)* | **9.6** ✅ | *(graduated R2)* | Gated `CompileSheet` preflight checks on `open && !compile.running`, switched to `Promise.allSettled`, guarded `#evalScope()` against deleted collections, and kept launch-time `activeJob.scopeLabel` authoritative across mid-export renames as well as deletions, with full unit-test coverage in `CompileSheet.test.ts` and `compile.svelte.test.ts`. |

---

## Final Verdicts (All ≥ 9.5 / 10)

- **Neon (`gemini-4-neon`, high):** **9.6 / 10** — 0 Fatal, 0 Important (graduated Round 2).
- **Opus (`claude-opus-5-5`, high):** **9.5 / 10** — 0 Fatal, 0 Important (graduated Round 2).
- **Sol (`gpt-6.2-sol`, high):** **9.6 / 10** — 0 Fatal, 0 Important (verified across Rounds 3–5).

---

## Verification Evidence

- Repeatable review & axe/geometry capture spec: `e2e/review/polish-34.spec.ts` (56 states across Dark, Light, High Contrast, Indonesian, narrow 1000×700, tablet portrait 825×1318, and tablet landscape 1318×825).
- Unit test guards: `src/lib/stores/compile.svelte.test.ts`, `src/lib/components/compile/CompileSheet.test.ts`, and `src/lib/components/import/ImportSheet.test.ts`.
