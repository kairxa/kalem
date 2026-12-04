# Android Mobile & Tablet UI Design Review Record (#25, P5–P7)

**Scope:** Android phone (portrait 412 × 839, 360 × 800 floor, landscape 1067 × 493) and tablet (portrait 825 × 1318, landscape 1318 × 825 / DeX) UI shell, touch/IME base, proof-leader Margin sheets, Direction C opt-in inline notes, Help & Guide Android variants, and multi-draft anchor safety.  
**Approved direction:** Direction A (*Spine at the thumb*) + opt-in Direction C (*Notes under the line* toggle in Margin sheet header and Settings › General), per `design/mobile/direction-mobile-approved.md`.  
**Target bar:** ≥ 9.5 / 10 independently across all three review models (**Neon** `gemini-4-neon`, **Sol** `gpt-6.2-sol`, **Opus** `claude-opus-5-5`) with 0 Fatal and 0 Important findings.

---

## Multi-Round Score Progression

| Round | Neon (`gemini-4-neon`) | Sol (`gpt-6.2-sol`) | Opus (`claude-opus-5-5`) | Key Milestones & Fixes |
|---:|---:|---:|---:|---|
| 1 | 6.8 | — | — | Initial visual audit of P5–P7 mobile shell & views. |
| 2 | 7.8 | 7.5 | 6.8 | Proof-leader alignment, 360 px Bahasa Indonesia floor, 44 px touch targets, Focus exit, tablet layouts. |
| 3 | 8.8 | 8.3 | 7.2 | Fixed post-Add caret corruption, sticky >160-char inline slips, collapsed slip width containment, touch swipe on Codex mentions. |
| 4 | 9.2 | 9.0 | 7.9 | Fixed real `.tap()` Codex persistence, per-draft `draftId` isolation + `localStorage` persistence, Codex single-line row alignment, stepped landscape leaders, tablet footer dedupe. |
| 5 | 9.1 | 9.3 | 8.5 | Codex persistence exposed desktop `codexHover` collision; tightened Settings sticky header, Plan pill, Names icons, RowMenu 360 px clipping. |
| 6 | **9.6** ✅ | 9.4 | 8.9 | Suppressed desktop `codexHover` on touch/compact Android; modal initial focus & Shift+Tab trap; 3 full prose lines above keyboard-open Margin; named `Comment draft` / `Footnote draft` rows; tablet-landscape 44 px below-selection `FormatBubble`; 0 px Sync hairline shift; flush Binder/Codex `⋯` alignment (`x = 382`); `RowMenu` flip above acted-on row; History `Writing` tab 49 px. |
| 7 | **9.8** ✅ | 9.4 | 9.2 | Full quote storage + word-boundary display ellipsis; visible `mobile-reanchor-bar` with Cancel; horizontal desk clamp & hint removal on `FormatBubble`; true 44–45 px `elementFromPoint` hit areas across all Margin controls, Sync pill, Resume/Add pills, and tablet-landscape Details; baseline-aligned `Saved · Synced`. |
| 8 | *(9.8 held)* | 9.4 | 9.3 | Neighbor-character `hasValidEdges` (accepting part-word & CJK selections while blocking `"ferryboat"`/`"ferryman"`); Focus clears re-anchor mode; restored Margin `SYNOPSIS` breathing room (`8 px` top, `4 px` gap, `32 px` textarea). |
| 9 | **9.8** ✅ | **9.5** ✅ | **9.5** ✅ | Outer-range `[lo, hi]` mapping (`-1`/`+1`) + both-sides `prefix`/`suffix` verification (60,000-run fuzz verified: 30,083 undos with 0 lost and 0 wrong-word landings; full-line Backspace before/after Undo and repeated-opener safety verified live); `ResizeObserver` on Margin sheet + body children; CJK-exempt `WORD_CHAR`; live `commentComposer` position remapping. |

---

## Final Verdicts (All ≥ 9.5 / 10)

- **Neon (`gemini-4-neon`, high):** **9.8 / 10** — 0 Fatal, 0 Important, 0 Polish. Approved across all 48 dark/light/360 px/landscape/tablet captures.
- **Sol (`gpt-6.2-sol`, high):** **9.5 / 10** — 0 Fatal, 0 Important, 1 non-blocking Polish (copy phrasing if surrounding text changed before delete+undo; manual re-selection preserves draft cleanly). Verified live on `dist-e2e` and 23/23 mobile Playwright tests.
- **Opus (`claude-opus-5-5`, high):** **9.5 / 10** — 0 Fatal, 0 Important, 2 non-blocking Polish items (landscape leader `ResizeObserver` on `bodyEl` children and remapping open `commentComposer` — both folded in before final gate). Verified via live `.tap()`/CDP/`elementFromPoint` probes, 23/23 mobile Playwright tests, and a 60,000-run randomized CodeMirror history fuzz suite.

---

## Verification Scope & Pre-Launch Physical-Device Follow-Up

- **Verified in Chromium + Android builds:** 48-capture multi-posture dark/light/EN/ID visual set, 23 mobile Playwright tests (`phone`, `tablet`, `tablet-landscape`), 28 desktop Help/Platform Playwright tests, Android Clippy/Gradle/debug APK build, and full `scripts/gate.sh`.
- **Deferred to maintainer physical-device pass before public Android launch:** Real Android WebView IME / native selection handle choreography and Samsung DeX windowing on Xiaomi 15T Pro and Galaxy Tab S8+ (tracked on `#25` closing comment; T3 Device panel unavailable in this environment due to unset `ANDROID_HOME`).
