# Apple Platforms (macOS, iOS, iPadOS & Folding Duo) Design Review Record (#43)

**Scope:** macOS desktop (`TitleBarStyle::Overlay` traffic-light clearance at 1440 px & 1350 px, optical tab centring, Glass vibrancy main-thread dispatch, Edit/Window menus, `⌘` shortcuts), iPhone (402 × 874 portrait & 874 × 402 landscape, Dynamic Island/home-indicator safe areas, Format bar, Sync 2-row spine, landscape keyboard rail), folding iPhone Duo (folded 466 × 678 / 678 × 466 and unfolded 669 × 951 / 951 × 669, keyboard-open Margin & docked side-by-side nonmodal Margin, Contents, Focus, Format, Sync), and iPad (mini 744 × 1133, Pro 11" 834 × 1210 / 1210 × 834, Pro 13" 1376 × 1032) across Dark Sumi, Light Washi, English, and Bahasa Indonesia.  
**Approved direction:** Utsuwa (*empty vessel*, `docs/design/kalem-design-direction.md`) + Direction A (*Spine at the thumb*, `design/mobile/direction-mobile-approved.md`).  
**Target bar:** ≥ 9.5 / 10 independently across all three review models (**Neon** `gemini-4-neon`, **Opus** `claude-opus-5-5`, **Sol** `gpt-6.2-sol`) with 0 Fatal and 0 blocking Important findings.

---

## Multi-Round Score Progression

| Round | Neon (`gemini-4-neon`) | Opus (`claude-opus-5-5`) | Sol (`gpt-6.2-sol`) | Key Milestones & Fixes |
|---:|---:|---:|---:|---|
| 1 | 7.9 | 7.2 | 8.0 | Initial 18-state Apple audit: fixed folded-Duo keyboard dead band (`--safe-bottom-eff: 0` when keyboard open), clipped `History` tab on unfolded Duo portrait, `1350px` macOS titlebar breadcrumb squeeze, and sticky hover on WKWebView. |
| 2 | **9.6** ✅ | 8.9 | 9.1 | Expanded to 25 states (Dark/Light, EN/ID, Contents, Focus, Format): unified 7-view strip on phone & tablet, 44 × 44 compact tablet view tabs, 2-row compact tablet spine (`<= 780px`), 98 px exposed prose above folded keyboard Margin, scroll-aware fades, `tablet-land` `--sheet-w` clamp (8/8 untruncated rows on 11" iPad). Neon graduated at **9.6 / 10**. |
| 3 | *(9.6 held)* | 9.2 | 9.3 | Fixed docked Margin (`14`) nonmodal semantics (`role="complementary"`, zero scrim, `main.desk` non-`inert`, Shift+Tab/Tab escape), moved `.scroller` scroll cushion onto `.sheet` so bottom fade renders above spine (`13`), collapsed `.m-inline-row` into a 44 × 44 header toggle when keyboard open, synced stepped vermilion leader after transition. |
| 4 | *(9.6 held)* | **9.5** ✅ | 9.4 | Added Sync states (`25`–`27`) with `elementFromPoint` boundary probes, scroll-aware `.m-vrow` fades, forward + backward Tab exit on docked Margin. Opus graduated at **9.5 / 10**. |
| 5 | *(9.6 held)* | *(9.5 held)* | 9.3 | Fixed compact Sync 44 px dedicated row (`25`–`27`); Sol's live WebKit tap probes surfaced Sync-into-Focus bleed on 402 px iPhone & 834 px iPad Pro portrait, Format clipping Bold/More on 402 px iPhone, and Indonesian `Menyinkron…` truncation. |
| 6 | *(9.6 held)* | *(9.5 held)* | 9.4 | Generalized dedicated 44 px Sync status row (`--mobile-spine-h: 88px`, `::after { inset: 0 }`) across all `phone` and `tablet` bottom spines + `.m-rcluster`; replaced `<= 400px` Format threshold with `ResizeObserver` inner-width calculation; Sol's WebKit tap check surfaced docked Margin toggle blurring `.cm-content` before `⌘B`, 10 px landscape Sync dot offset, and 1 px Sync spine border overhang. |
| 7 | *(9.6 held)* | *(9.5 held)* | 9.4 | Guarded `onpointerdown`/`onmousedown` on `mobile-margin-toggle` when docked with keyboard open (live WebKit tap + `⌘B` verified), centered landscape Sync dot (`0px` diff), switched `.m-spine`/`.m-mid` hairlines to inset `box-shadow` (`y=840.0`, `0px` overhang); Sol's WebKit probe surfaced 874 × 402 iPhone landscape keyboard rail clipping and folded Contents `History` overflow. |
| 8 | *(9.6 held)* | *(9.5 held)* | **9.5** ✅ | Updated keyboard-open `.m-rail` to `justify-content: safe center`, `gap: 2px`, `2px` vertical padding, hidden `.m-rule` (all four 44 × 44 controls fit unclipped in 187 px at 215 px keyboard and scroll cleanly at 230 px); tightened `.m-vrow`/`.m-vchip` inline padding (plus 4 px / 6 px Quick Win at `<= 430px`); raised neutral Sync dot contrast (`4.20:1` dark / `4.18:1` light). Sol graduated at **9.5 / 10**. |

---

## Final Verdicts (All ≥ 9.5 / 10)

### 33-State Apple Suite (macOS, iPhone, Folded/Unfolded Duo, iPad)
- **Neon (`gemini-4-neon`, high):** **9.6 / 10** — 0 Fatal, 0 Important, 4 Polish (Round 2).
- **Opus (`claude-opus-5-5`, high):** **9.5 / 10** — 0 Fatal, 0 Important, 4 Polish (Round 4).
- **Sol (`gpt-6.2-sol`, high):** **9.5 / 10** — 0 Fatal, 0 Important, 1 Polish (Round 8 — 402 px Contents `.m-vrow` 4 px / 6 px padding Quick Win folded in immediately afterward). Confirmed 345/345 Chromium `review` + `review-ai` tests and independent Playwright WebKit probes.

### Option A: iPhone Duo Cover Vertical Spine (`data-duo-rail="trailing" | "leading"`)

| Round | Neon (`gemini-4-neon`) | Opus (`claude-opus-5-5`) | Sol (`gpt-6.2-sol`) | Key Milestones & Fixes |
|---:|---:|---:|---:|---|
| 1 | 9.3 | 8.9 | 9.2 | Initial 8-state WebKit + native iPhone Duo `WKWebView` review: grounded sheets & rail hairline to `bottom: var(--kb)`, added sibling 44 pt `.m-duo-kb-bar` typing strip outside `nav.m-spine` (avoiding iOS 27.2 `overflow-y: auto` fixed-child clip), raised rail status typography to 11 px, split `.m-sess-num` / `.m-sess-when`, centered full-width Format bar, added `leading` captures and live keyboard capture. |
| 2 | **9.6** ✅ | 9.3 | 9.4 | Verified `leading` mirror parity (`cx = 48 pt` vs `418 pt`), 12-state WebKit + 4 live iOS 27.2 `iPhone Duo` shots. Surfaced Indonesian `Belum tersimpan` 1-line clip and tight-keyboard (~370 pt with iOS 27.2 `^ v ✓` pill) hiding Codex/Focus. |
| 3 | **9.7** ✅ | 9.4 | 9.4 | Stacked vermilion dot centered above balanced 2-line `Belum tersimpan` (`overflowX: 0`), moved 44 × 44 `Codex` + `Focus` into `.m-duo-kb-bar` during tight keyboard (~370 pt, verified live on `iPhone Duo`), wrapped busy Indonesian Sync (`Menyinkron` / `kan…`) with zero lost letters, balanced Contents tab padding (`vrowOverflow: 0`), symmetric `Saved · Synced` dot spacing. |
| 4 | *(9.7 held)* | **9.5** ✅ | **9.6** ✅ | Preserved full localized session progress (`0 of 1,000 this session` / `500 dari 1.000 sesi ini`) on a 2-line left cluster inside `.m-duo-kb-bar.tight` (verified in EN, worst-case ID `Belum tersimpan` + `Tersinkron`, and live `iPhone Duo`), extended bottom prose fade (`calc(100% - 56px) -> transparent calc(100% - 14px)`) clearing all 370 pt ascenders, aligned rail `Margin` with bar `Codex`/`Focus` on `y = 286 pt`, and matched iOS `SyncPill` to Android's compact `Synced` / `Tersinkron` label (zero dangling middot). |

- **Neon (`gemini-4-neon`, high):** **9.7 / 10** — 0 Fatal, 0 Important, 2 Polish (Round 3).
- **Sol (`gpt-6.2-sol`, high):** **9.6 / 10** — 0 Fatal, 0 Important, 2 Polish (Round 4).
- **Opus (`claude-opus-5-5`, high):** **9.5 / 10** — 0 Fatal, 0 blocking Important, 1 non-blocking Important (unhyphenated `Menyinkron` / `kan…` in ID busy state, constrained by M11 `src/lib/sync/i18n/id.json` pin), 3 Polish (Round 4).

### Skeptic Adversarial Review
- **Skeptic adversarial review (`claude-opus-5-5`, read-only):** 0 blocking / data-loss findings; all 4 findings (`scripts/disk-guard.sh` Darwin `stat`/`mkdir`-lock/Bash 3.2, `scripts/build-mac.sh` `ditto` + `codesign` + subshell `EXIT` trap, `git.rs` APFS `EILSEQ` runtime skip) fixed and verified on macOS hardware.

---

## Verification Scope & Open Interactive Checks

- **Verified on Apple Silicon macOS + Xcode iOS 27.0 / 27.2 Simulators:**
  - `scripts/build-mac.sh --flavour plain` and `--flavour ai`: signed `Kalem.app` (`codesign --verify --deep --strict` valid, including `Contents/MacOS/kalem-mcp` in `ai`), valid `.dmg` (`hdiutil verify`) and `.app.zip`.
  - **iPhone 18 Pro (iOS 27.0)** live Mobile Safari: verified portrait (Welcome, Write, Contents with all 7 tabs untruncated, Scene, live iOS 27 keyboard, Margin) and landscape + live landscape keyboard. Caught & fixed `.m-rail-title` chopping mid-word at Safari landscape height (`max-height: 420px`) and the extreme landscape keyboard sliver pushing `.m-mid` off-screen (`max-height: 380px` with `data-kb="open"`), then re-verified live.
  - **iPad Pro 11-inch (M5) (iOS 27.0)** & **iPad mini (A20 Pro) (iOS 27.2)** live Mobile Safari: verified portrait, landscape, Contents, Scene, and live keyboards. Caught & fixed the real iOS 27 Safari root-scroll bug in `src/lib/mobile/ime.ts` (snapping `window.scrollTo(0, 0)` on `visualViewport` resize/scroll and computing `--kb` from `h - vv.height` so `<header class="titlebar">` never shifts behind Safari's floating top bar), hid the `"Kap ..."` vertical-title stump in `tablet-land` at `max-height: 780px`, and re-verified live.
  - **iPhone Duo (iOS 27.2 `24B91016s`)** live Mobile Safari & native `WKWebView` harness (`arm64-apple-ios27.2-simulator`):
    - Verified folded cover display (`1398 × 2034` @3x = `466 × 678` pt) in Mobile Safari across Contents, Scene, and live iOS 27.2 keyboard, and tightened `.m-vrow`/`.m-vchip` at `max-width: 395px`.
    - Verified real public iOS 27.1+ UIKit APIs (`UITraitCollection.verticalBarEdge`, `UIView.reservedRegions(kind: .occlusion)`, `UIViewController.preferredVerticalBarBehavior`) in a native `WKWebView` harness on the live `iPhone Duo` simulator: measured exact `.trailing` safe-area inset (`84 pt`) and vertical status-bar occlusion (`382, 0, 84×174`), and implemented **Option A (Utsuwa vertical spine docked inside Duo's vertical rail)** via `data-duo-rail="trailing" | "leading"` + `--duo-rail-w` / `--duo-rail-top` in `src/lib/mobile/mobile.css`, `src/lib/mobile/MobileSpine.svelte`, and `src/lib/mobile/MobileContentsSheet.svelte`. Verified live on `iPhone Duo` across Scene, Contents, Margin, and live keyboard states, and locked in via permanent Playwright test in `e2e/app/apple-layouts.spec.ts`.
    - Unfolding to the inner `LCD-1` display (`2007 × 2853` @3x = `669 × 951` / `951 × 669` pt) has no Xcode 27.2 `simctl` CLI verb and requires an unlocked desktop click on Device Hub's **Open** pose control; that inner geometry was verified in Playwright WebKit + Chromium.
  - 33-state Chromium + 4-probe Playwright WebKit Apple suite, permanent `e2e/app/apple-layouts.spec.ts`, `e2e/app/platform.spec.ts`, `e2e/app/titlebar.spec.ts`, `phone`/`tablet`/`tablet-landscape` Playwright suites, `scripts/disk-guard.test.ts` (15/15 on macOS), and full Rust/TypeScript/Svelte gates.
- **Deferred to interactive human macOS / Device Hub check (see `docs/build/macos.md`):**
  - First-launch Gatekeeper prompt, live AppKit window traffic-light eye-check & full-screen round-trip, live WKWebView `⌘C`/`⌘V`/`⌘Q` save-on-quit, Glass vibrancy visual frost, TextEdit external-edit watch, Keychain `kalem-ai` save, Claude Desktop `kalem-mcp` snippet, iCloud Drive History isolation, and 1-click Device Hub **Open** unfold eye-check on `iPhone Duo` (`LCD-1`).
