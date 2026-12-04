# Settings, Report a Problem, and Support Polish Design Review Record (#14)

**Scope:** Uniform desktop/tablet Settings docking & pinned chrome (Option A), Sync/Billing/AI/Help/About polish, cross-platform Report a problem (desktop + Android phone/tablet), opt-in sanitized Rust panic crash log, sanitized Sync state bridge, unexpected-error toast `"Report this"`, Titlebar narrow/Staging breakpoints, and bilingual Help & bundled guide updates (EN + ID).  
**Target bar:** ≥ 9.5 / 10 independently across all three review models (**Neon** `gemini-4-neon`, **Sol** `gpt-6.2-sol`, **Opus** `claude-opus-5-5`) with 0 Fatal and 0 blocking Important findings, plus a fresh adversarial code review (`kalem-review`).

---

## Multi-Round Score Progression

| Round | Neon (`gemini-4-neon`) | Sol (`gpt-6.2-sol`) | Opus (`claude-opus-5-5`) | Key Milestones & Fixes |
|---:|---:|---:|---:|---|
| 1 | 8.9 | 8.4 | 8.4 | Initial audit of all 5 approved #14 directions across 70 desktop/phone/tablet dark/light EN/ID captures. Fixed sticky Settings scroll trap (`overflow: clip`, `position: relative`), warm `color-mix` scrims, collapsed `<details>` focus-trap filtering, closed-category panic classification, localized Billing status/dates, Android 44 px hit areas, and natural Indonesian copy. |
| 2 | **9.6** ✅ | 9.0 | 9.1 | Fixed Report focus retention while sending (`aria-disabled`/`aria-busy`), short-viewport scrollable Report flow + aligned 560 px phone-landscape header, Android 44 px toast action `::after`, Titlebar crumb/Sync breakpoints, bundled guide Report paragraph + `BASE_GUIDE_VERSION` 6, Billing primary `Subscribe` emphasis, raw Android OS release version, readable crash timestamps, and flush Android Settings tabs. |
| 3 | **9.7** ✅ | 9.2 | 9.3 | Unified single-scroll `ReportSheet` with sticky header + `scroll-padding-top`, `readonly`/guarded fields during in-flight send, `Ctrl+Enter` disclosure guard, Titlebar narrow Revision-pill breakpoints (`940 px`/`880 px`), accurate guide privacy copy (`Kalem tidak pernah menyertakan isi bukumu secara otomatis.`), equalized Billing button heights, flush Android active tab underline (`left/right: 12px`), 44×44 Android toast dismiss, and all 38 intentional visual baselines recorded in `e2e/meta/rebaselines.ts` (`SETTINGS_POLISH`). |
| 4 | **9.9** ✅ | 9.1 | **9.6** ✅ | Moved AI disclosure & opt-out into `<footer class="sheet-foot">` directly above `Cancel / Send report` with unified top+bottom `disclosureVisible()` guard for click and `Ctrl+Enter`; added `shotPreparing`/`shotSeq` screenshot decode race guard; raised Titlebar breakpoints (`1012 px`/`1100 px`); fixed all 9 Adversarial Code Review findings (`ReportSheet` z-index `46/47`, unseen background outcome preservation, `intlTag()`, `CRASH_LOG_ATTACH_MAX = 4_000`, Glass `.chrome` transparency, panic hook lock & re-entrancy guard, `Object.hasOwn`, `ui.reset()`). |
| 5 | *(9.9 held)* | 9.4 | *(9.6 held)* | Resolved Staging + Alpha + Revision narrow titlebar collisions (`≤ 1320 px` hides `strong, .sep`, `≤ 980 px` hides `Alpha`, `≤ 840 px` hides `Staging`, `≤ 760 px` tightens tab padding by 1 px → 0 overlaps, 0 orphan separators, exact 8 px gap across 720–1440 px EN & ID) and preserved sticky-header `Close` focus during background failure. |
| 6 | **9.9** ✅ | **9.7** ✅ | **9.6** ✅ | Final Sol verification passed all 20 Staging titlebar widths (8 px gap, 0 orphans) and Report failure focus paths. |

---

## Final Verdicts (All ≥ 9.5 / 10)

- **Neon (`gemini-4-neon`, high):** **9.9 / 10** — 0 Fatal, 0 Important, 0 Polish. Approved across desktop, phone (412 px, 360 px, landscape), and tablet (portrait & landscape) dark/light EN/ID captures and live probes.
- **Sol (`gpt-6.2-sol`, high):** **9.7 / 10** — 0 Fatal, 0 Important, 1 non-blocking Polish (720 px Indonesian scene title truncates to part of its first letter while keeping `Saved`, Sync dot, and all 5 view tabs unobstructed).
- **Opus (`claude-opus-5-5`, high):** **9.6 / 10** — 0 Fatal, 0 Important, non-blocking Polish notes folded into R4/R5 (`1012 px`/`1100 px` breakpoints, `scroll-padding-top: 78px`, E2E assertions).
- **Adversarial Code Review (`gemini-4-neon`, high):** **Land now** — 0 Critical/Blocker, 0 High, 0 Medium remaining (all 9 Round 4 findings verified fixed, privacy & Sync boundaries verified clean).

---

## Non-Blocking Future Recommendations & External Dependencies

- **Worker deployment (`kairxa/kalem#27`):** Update and deploy sibling `../kalem-reports` Cloudflare Worker to accept `os: "android"`, `details.syncStates`, and opt-in `details.crashLog`, then run one live staging/production smoke test.
- **Container-query titlebar crumb:** Consider refactoring `.crumb` from viewport media queries to a CSS container query so future pills never require new width breakpoints.
- **Long-tenure Billing history disclosure:** Once subscribers accumulate 12+ billing periods, collapse older `Ended`/`Refunded` rows behind a quiet disclosure.
- **Physical Android device spot-check:** Verify live Android WebView keyboard-open Report scrolling on a physical phone in landscape before public Android launch.
