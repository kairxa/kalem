# Platform inventory (2026-10-27): what assumes Windows

## keys

KEYBOARD area, read-only map. Nothing edited or built. The good news: every editor shortcut goes through CodeMirror's `Mod-` syntax (formatKeys.ts, App.svelte:120 `Mod-Shift-e`), and CodeMirror maps Mod to Cmd on macOS by itself. The app-level handlers test `e.ctrlKey || e.metaKey`, so Cmd already works on macOS. What is Windows-only:
(1) The "never show marks" editor keymap (marks.ts:495-502) binds `Mod-ArrowLeft/Right` and `Mod-Backspace/Delete` as word moves. On macOS that turns Cmd+←/→ into word steps and Cmd+⌫ into a word delete. Word moves there are Option+arrow.
(2) Every visible shortcut label is a hard-coded "Ctrl …" string. That is 19 `*Key` strings plus 6 titles in each of en.json and id.json, plus the AI `askKey`. Every `aria-keyshortcuts` is a literal `Control+…`.
(3) Tauri's default macOS menu (lib.rs sets none) owns ⌘Q/⌘W/⌘H/⌘M/⌃⌘F and the Edit items. ⌘Q may quit without going through the page's close-flush (backend.ts:99). The Edit menu must stay, or ⌘C/⌘V stop working in WKWebView.
(4) Delete-to-trash, Shift+F10/ContextMenu, F2, Alt+F10 and Ctrl+Home/End assume a PC keyboard. Alt+F10 also collides with GNOME's maximize.
Tests: 361 `Control+` lines in 64 e2e files and 46 in e2e/real/smoke.mjs; 56 `ctrlKey: true` lines in 6 vitest files. `ControlOrMeta+` is already used in margin, dates and flows specs.

PROPOSED PLATFORM LAYER: new `src/lib/platform/keys.ts` (+ `keys.test.ts`), synchronous, no IPC:
- `os: 'mac'|'win'|'linux'`. Read from `navigator.platform`, the same source CodeMirror uses for Mod, so the two always agree. Overridable by `?os=mac` in mock/dev and `window.__KALEM_OS` in tests, so Linux CI can render mac labels.
- `KEYS`: one table of combos in CodeMirror syntax, e.g. `{ write:'Mod-1' … plot:'Mod-5', contents:'Mod-\\', focus:'Mod-.', settings:'Mod-,', save:'Mod-s', snapshot:'Mod-Shift-s', search:'Mod-Shift-f', codexCreate:'Mod-Shift-e', aiAsk:'Mod-Shift-a', bold:'Mod-b', italic:'Mod-i', strike:'Mod-Shift-x', link:'Mod-k', h1..h3:'Mod-Alt-1..3', quote:'Mod-Shift-.', comment:'Mod-Alt-m', footnote:'Mod-Alt-f', menu:'Shift-F10', toolbar:'Alt-F10', openRow:'Mod-Enter', trash: mac?'Mod-Backspace':'Delete', first/last: mac?'Mod-ArrowUp/Down':'Mod-Home/End' }`.
- `matches(e, combo)`: exact modifiers, Mod = metaKey on macOS and ctrlKey elsewhere. Key matched by e.key (case-insensitive) or e.code (the layout fallback viewKey does now). False while composing (isImeKey).
- `primary(e)`: replaces `e.ctrlKey || e.metaKey`.
- `bare(e)`: true when no Ctrl/Meta/Alt is held. Replaces the `e.altKey || e.ctrlKey || e.metaKey` guards.
- `keyLabel(combo)`: macOS gives glyphs in ⌃⌥⇧⌘ order ('⇧⌘S', '⌥⌘1', '⌘\\'); Windows/Linux give the current 'Ctrl Shift S' form.
- `ariaKeys(combo)`: 'Meta+Shift+S' on macOS, 'Control+Shift+S' elsewhere.

What moves into it:
- The handlers: App.svelte onkeydown/viewKey, stores/shortcuts.ts isAppShortcut, ai/items.ts ASK_KEY/isAskKey, notes/editing.ts, Outliner/SmartEditor Mod+Enter, the PlotGrid nav, the trash keys, and formatItems isBubbleEntryKey.
- The keymaps: formatKeys.ts and App.svelte:120 read their strings from KEYS (CodeMirror already handles Mod).
- The labels: every `*Key` i18n string and `(Ctrl+…)` title becomes `keyLabel(KEYS.x)` or a `{keys}` placeholder.
- aria: every aria-keyshortcuts becomes `ariaKeys(KEYS.x)`.
Linux needs almost nothing beyond Windows: the same Ctrl labels. Gaps there: Super is counted as Mod by the lenient checks, GNOME takes Alt+F10, and IBus may take Ctrl+Shift+E (verify).

### must (4)
- **src/lib/editor/extensions/marks.ts:495-502 (neverKeys, the 'never show marks' keymap)**: Windows/PC text navigation: Mod-ArrowLeft/Right = word step, Mod-Backspace/Mod-Delete = delete a word. These override CodeMirror's defaults with mark-aware commands.
  - mac: Mod is Cmd, so Cmd+←/→ becomes a word step (macOS means line start/end) and Cmd+⌫ deletes a word (macOS means delete to line start). Option+←/→ and Option+⌫ (the real word keys) fall through to CodeMirror's defaults, which don't know about hidden marks. Cmd+← therefore skips no hidden marks and can land inside a hidden prefix.
  - linux: Same as Windows (Ctrl): no change.
  - change: Use CodeMirror's per-platform `mac:` field, as standardKeymap does: `{ key:'Mod-ArrowRight', mac:'Alt-ArrowRight', run: wordStep(true,false), shift: wordStep(true,true) }` (same for Left), `{ mac:'Cmd-ArrowRight', run: lineEdge(true,false), shift: lineEdge(true,true) }` (same for Left), `{ key:'Mod-Backspace', mac:'Alt-Backspace', run: deleteChar(false,true) }`, `{ key:'Mod-Delete', mac:'Alt-Delete', run: deleteChar(true,true) }`. For mac Cmd-Backspace, add a mark-aware delete-to-line-edge or leave CodeMirror's deleteLineBoundaryBackward. Add a vitest that runs the keymap with the platform faked as mac.
- **src/lib/i18n/en.json:13,94,100,166,175-177,302,304,305,372,395,536,630-637,639,641,980 and the same lines in src/lib/i18n/id.json; src/lib/ai/i18n/en.json:166 + id.json:166**: Labels hard-code 'Ctrl …' (e.g. "format.boldKey": "Ctrl B", "binder.toggle": "Contents (Ctrl+\\)", "search.open": "Search the project (Ctrl+Shift+F)", "ai.item.askKey": "Ctrl Shift A").
  - mac: The labels must show glyphs: ⌘B, ⇧⌘S, ⌥⌘1, ⌘\, ⌘, (order ⌃⌥⇧⌘). Today every tooltip, kbd hint, menu shortcut column and tab hint says Ctrl.
  - linux: 'Ctrl …' is correct; nothing changes.
  - change: Delete the 19 `*Key` strings (view.*Key, format.*Key, snapshot.key, codex.createKey, binder.shortcut, ai.item.askKey) from en/id/ai en/id. Their users (Titlebar tabs, formatItems `keys`, Binder.svelte:272 kbd, SnapshotSheet.svelte:113 kbd, ai/items.ts:46) call `keyLabel(KEYS.x)` instead. Titles with a shortcut in brackets (binder.toggle, focus.toggle, settings.open, history.open, history.openWithConflicts, search.open) become e.g. "Contents ({keys})" with `{ keys: keyLabel(KEYS.contents) }` (Spine.svelte:71,134,152; Titlebar.svelte:202,215). Update the i18n lint if it checks the key set.
- **src-tauri/src/lib.rs:26 (tauri::Builder::default(), no menu set) + src/lib/stores/backend.ts:99 (onCloseRequested flush)**: Windows has no app menu: closing goes only through the window close, which the page intercepts to flush dirty docs.
  - mac: Tauri 2 installs its default macOS menu, which binds ⌘Q (Quit via NSApp terminate:), ⌘W, ⌘H, ⌥⌘H, ⌘M, ⌃⌘F and Edit (⌘Z/⇧⌘Z/⌘X/⌘C/⌘V/⌘A). ⌘Q may quit without CloseRequested, so the last ≤2 s of typing would never be flushed (verify). WKWebView's ⌘C/⌘V/⌘X/⌘A only work through that Edit menu, so it must stay. ⌃⌘F toggles native fullscreen behind the back of focus mode, which uses setFullscreen.
  - linux: No menu; Ctrl+Q/Ctrl+W do nothing. No change.
  - change: On macOS, build an explicit menu in lib.rs (cfg(target_os="macos")): the predefined Edit items plus Hide/Minimize, with Quit as a custom item. Quit, like RunEvent::ExitRequested handled with api.prevent_exit(), emits an event that the page answers with the same flush it runs on onCloseRequested before exiting. Add a mac smoke check: type, then ⌘Q within 1 s, then reopen: text present.
- **NEW src/lib/platform/keys.ts (+ keys.test.ts): the one platform layer**: (proposal)
  - mac: `os` from navigator.platform (same source as CodeMirror's Mod); Mod = metaKey; labels as glyphs in ⌃⌥⇧⌘ order; aria uses Meta.
  - linux: Mod = ctrlKey with Super excluded; labels 'Ctrl Shift S'; aria Control.
  - change: Exports: `os`, `KEYS` (every shortcut as a CodeMirror combo, platform-specific where needed: trash, first/last, toolbar), `matches(e, combo)` (exact modifiers, e.key or e.code, false while composing), `primary(e)`, `bare(e)`, `keyLabel(combo)`, `ariaKeys(combo)`, plus a test override (`?os=` in mock/dev, `window.__KALEM_OS`). It replaces the modifier logic in App.svelte, stores/shortcuts.ts, ai/items.ts, notes/editing.ts, Outliner, SmartEditor, PlotGrid nav, Binder/Codex/Research trash and formatItems.isBubbleEntryKey. formatKeys.ts and App.svelte:120 import their combo strings from KEYS. All `*Key` i18n strings and aria-keyshortcuts literals are generated from it.

### should (8)
- **aria-keyshortcuts literals: src/lib/components/titlebar/Titlebar.svelte:43-48; src/lib/components/binder/Spine.svelte:136,154; src/views/History.svelte:139; src/lib/editor/formatItems.ts:84-86,91-93,99,108-113; src/lib/ai/items.ts:19 (ASK_KEY.aria)**: 'Control+…' is the shortcut on every platform.
  - mac: VoiceOver would announce Control+B for a key that is ⌘B; it should be 'Meta+B', 'Meta+Shift+S' and so on.
  - linux: Correct as is.
  - change: Replace each literal with `ariaKeys(KEYS.x)`. In formatItems, store the combo (e.g. `combo: KEYS.bold`) instead of the `keys` message key plus the `aria` string, and derive both label and aria from it. ASK_KEY becomes `KEYS.aiAsk`.
- **src/App.svelte:276-283,326,335-338 (onkeydown, viewKey); src/lib/stores/shortcuts.ts:9-11 (isAppShortcut); src/lib/ai/items.ts:54-56 (isAskKey); src/lib/components/notes/editing.ts:141-148; src/views/Outliner.svelte:207; src/lib/components/collections/SmartEditor.svelte:239**: `mod = e.ctrlKey || e.metaKey`: lenient, so either key counts. Notes undo/redo also treat Mod+Y as redo (Windows).
  - mac: It works today (Cmd accepted), but physical Ctrl also fires ⌃1…⌃5, ⌃S, ⌃. and so on. ⌃1-⌃9 are also macOS 'Switch to Desktop' when enabled. CodeMirror treats only Cmd as Mod, so app and editor disagree, and isAppShortcut lets ⌃-keys out of inline editors that CodeMirror would keep. ⌘Y redo is non-standard but harmless; ⇧⌘Z is already handled.
  - linux: Super is metaKey in WebKitGTK, so Super+S/Super+digit/Super+, trigger app actions whenever the desktop doesn't grab them (KDE, tiling WMs).
  - change: Replace every `e.ctrlKey || e.metaKey` with `primary(e)` and the per-shortcut tests with `matches(e, KEYS.x)`. viewKey keeps its e.code fallback, inside matches. isAppShortcut becomes `Object.values(APP_KEYS).some(c => matches(e, c))`, so the list lives once in KEYS. editing.ts: redo = `matches(e,'Mod-Shift-z') || (os!=='mac' && matches(e,'Mod-y'))`.
- **src/lib/components/binder/Binder.svelte:237; src/lib/components/codex/CodexSection.svelte:129; src/lib/components/research/ResearchSection.svelte:80 (case 'Delete' moves to trash/removes)**: A forward Delete key exists (PC keyboards). The handlers also bail on any modifier (Binder.svelte:207).
  - mac: MacBook keyboards have no forward Delete (Fn+⌫ only). Finder's convention is ⌘⌫ = Move to Trash, which today is ignored (metaKey bails).
  - linux: Delete exists; no change.
  - change: Handle `matches(e, KEYS.trash)` (mac 'Mod-Backspace', else 'Delete') before the modifier bail. Optionally accept plain Delete on mac too (Fn+⌫ / external keyboards).
- **src/lib/components/plot/grid/PlotGrid.svelte:461-466 (nav: Ctrl+Home/End = first/last, metaKey rejected)**: Ctrl+Home/End exist and are the 'first/last' keys.
  - mac: Laptops have no Home/End (Fn+←/→). The macOS idiom is ⌘↑/⌘↓ (and ⌘←/⌘→ for row ends), but `nav` returns false on metaKey, so they do nothing.
  - linux: Same as Windows.
  - change: In nav(): `if (matches(e, KEYS.first)) key='first'; else if (matches(e, KEYS.last)) key='last'` with mac KEYS.first='Mod-ArrowUp'/'Mod-Home'. Accept Mod-ArrowLeft/Right as home/end on mac. Keep Ctrl+Home/End on Windows/Linux.
- **src/lib/editor/formatItems.ts:163-164 (isBubbleEntryKey: Tab or Alt+F10) + i18n en.json/id.json:618 "format.bubbleKeys": "Tab or Alt+F10 reaches this bar…"**: Alt+F10 (the Windows 'go to toolbar' key) reaches the page.
  - mac: ⌥F10 needs Fn on laptops (F-keys are media keys by default), and the label should read ⌥F10.
  - linux: GNOME/mutter binds Alt+F10 to toggle-maximize by default, so the page never sees it and the window maximizes instead.
  - change: Keep Tab (it works everywhere). Put 'Alt-F10' in KEYS.toolbar and build the sentence from `keyLabel`, with "{keys}" in the string. On Linux, drop Alt+F10 from the hint (the binding can stay, it is harmless).
- **Shift+F10 / ContextMenu handlers: src/lib/editor/formatKeys.ts:32-33; src/lib/components/binder/Binder.svelte:196; src/views/Corkboard.svelte:179; src/lib/components/plot/grid/PlotGrid.svelte:393,408,476; src/lib/components/codex/CodexSection.svelte:127; src/lib/components/research/ResearchSection.svelte:78; src/lib/components/collections/CollectionsSection.svelte:64; label en.json/id.json:645 "format.hint": "…Right-click or Shift+F10 for more."**: A PC keyboard with a Menu key and usable F-keys.
  - mac: No ContextMenu key; ⇧F10 needs Fn. The mac idiom is Control-click/two-finger click. The hint should say "Control-click or ⇧F10" (or omit the key).
  - linux: Same as Windows (Shift+F10 is the GTK popup key too).
  - change: Keep the bindings. Make format.hint take "{click}"/"{keys}" params filled from the platform layer (`menuClickLabel()`, `keyLabel(KEYS.menu)`), so macOS shows the Control-click wording. No other label advertises Shift+F10.
- **src/lib/editor/extensions/marks.ts:492-503 (only the keys listed are made mark-aware)**: The only cursor/delete keys are arrows, Home/End and Backspace/Delete (with Ctrl).
  - mac: CodeMirror's standardKeymap also binds the Emacs keys on mac (⌃A/⌃E line start/end, ⌃F/⌃B, ⌃D/⌃H delete, ⌃K kill to line end) and ⌘↑/⌘↓ doc start/end. In never-marks mode those bypass the hidden-mark logic and can land the caret in, or delete, hidden syntax.
  - linux: Not bound; no change.
  - change: Add `mac:` entries in neverKeys mapping ⌃A/⌃E to lineEdge, ⌃F/⌃B to charStep, ⌃D/⌃H to deleteChar, and ⌃K to a mark-aware delete-to-line-end (or `run: () => true` to swallow it). Test with the platform faked as mac.
- **e2e/**/*.spec.ts (361 lines with `Control+` in 64 files) + e2e/real/smoke.mjs (46 lines); src/**/*.test.ts (56 lines `ctrlKey: true` in 6 files: App.test.ts, formatKeys.test.ts, formatItems.test.ts, typingFormat.test.ts, ui.svelte.test.ts, Inspector.test.ts)**: The primary modifier is Control.
  - mac: Playwright on a mac host (WebKit or a mac Chromium run) needs Meta. Word moves (Control+Backspace, Control+ArrowX) and PlotGrid first/last (Control+Home) need Alt/Meta variants. vitest uses jsdom with an empty navigator.platform, so it only ever tests the non-mac path.
  - linux: Unchanged on Linux Chromium. A future WebKitGTK project works as is (Ctrl).
  - change: Mechanical: `Control+` becomes `ControlOrMeta+` (Playwright 1.59 supports it; already used in margin/dates/flows.spec.ts), except word/line keys, which get a helper in e2e/helpers/ui.ts: `wordKey('Backspace')` → mac 'Alt+Backspace' else 'Control+Backspace', and `firstKey()/lastKey()`. smoke.mjs gets a `MOD` constant. Add `src/lib/platform/keys.test.ts` covering matches/keyLabel/ariaKeys for both OSes via the override, and one Playwright spec with `?os=mac` that screenshots the tab hints, the format menu and the snapshot hint, so the glyph labels are seen on Linux CI.

### later (6)
- **src/lib/editor/formatKeys.ts:30 (Mod-Alt-m comment) under Tauri's default macOS menu**: Ctrl+Alt+M is free (Word's key).
  - mac: ⌥⌘M is macOS 'Minimize All' (the Option alternate of ⌘M in the Window menu Tauri installs). CodeMirror calls preventDefault, which in WKWebView should stop the menu's key equivalent, but this is unverified. ⌥⌘F/⌥⌘1-3/⇧⌘E/⇧⌘A/⇧⌘S/⇧⌘F/⇧⌘X/⌘K/⌘\/⌘,/⌘. clash with no system key (⌘, is the native Settings key: good).
  - linux: Ctrl+Alt+M/F/1-3 are free on GNOME/KDE.
  - change: In the mac real smoke, assert that ⌥⌘M in a scene inserts a comment and the window stays visible. If the menu wins, omit Minimize All by building the explicit menu from the lib.rs finding, or move the comment to ⇧⌘M on mac via KEYS.
- **src/App.svelte:120 (Mod-Shift-e Create Codex entry) and App.svelte:279 (Mod-. focus mode)**: No input method grabs Ctrl+Shift+E or Ctrl+.
  - mac: Free (⌘. is the macOS 'cancel' idiom in dialogs, but it is not grabbed).
  - linux: Older IBus defaults bind Ctrl+Shift+E to emoji annotation (newer ones use Super+.), and Chinese IMs in fcitx5/ibus bind Ctrl+. to full-width punctuation. Either can swallow the key in WebKitGTK. (Windows MS Pinyin has the same Ctrl+. issue today.)
  - change: Check on Ubuntu LTS + Fedora with IBus and fcitx5 (the repo already has scripts/fcitx5). If grabbed, document it and keep the toolbar/menu paths (Create entry is in the bubble, focus mode in the title bar). No code change unless confirmed.
- **Focus traps that cycle Tab between first/last focusable: src/lib/components/settings/SettingsSheet.svelte:112-115, ui/ConfirmSheet.svelte:62, history/SnapshotSheet.svelte:72, compile/CompileSheet.svelte:122, import/ImportSheet.svelte:135, research/ClipSheet.svelte:98, plot/StructureSheet.svelte:168, collections/SmartEditor.svelte:250, revision/RevisionCompareSheet.svelte:47, family/FamilyPanel.svelte:443, ai/components/sheet.ts:42**: Native Tab visits every button and link (WebView2/Chromium behaviour).
  - mac: WKWebView follows the system 'Keyboard navigation' setting, off by default: Tab then visits only text fields and lists and skips buttons, so between first and last the trap's native Tab skips buttons and keyboard-only flows that Tab to a button break. Users who turned on Full Keyboard Access are fine.
  - linux: WebKitGTK tabs to everything; no change.
  - change: Verify in the mac build first. If so, either accept it (macOS users expect it; Option+Tab reaches buttons) and note it in the docs, or have the traps move focus themselves on every Tab (they already gather the focusables list). Keep e2e Tab-path tests on Chromium/WebKitGTK only.
- **F2 rename: Binder.svelte:234, Corkboard.svelte:200, PlotGrid.svelte:387,402,498, Outliner.svelte:236, CodexSection.svelte:128, ResearchSection.svelte:79; Home/End list jumps: Binder.svelte:216-221, Corkboard KEYS (:177), Outliner.svelte:230-235, Plan.svelte:87-88, stores/history.ts:132-133, ui/Select.svelte (Home/End), research/PdfViewer.svelte:238-243 (PageUp/Down/Home/End)**: Full PC keyboard: F-keys, Home/End and PageUp/PageDown keys exist.
  - mac: Laptops reach them only with Fn (Fn+F2, Fn+←/→, Fn+↑/↓). The mac idioms are ⌘↑/⌘↓ for first/last or top/bottom and Space/⇧Space for paging a document. No label advertises these keys, so this is ergonomics only.
  - linux: Same as Windows.
  - change: Through the layer: accept `KEYS.first/last` (mac ⌘↑/⌘↓) next to Home/End in these handlers, and Space/Shift+Space in PdfViewer. Leave F2 as is (Return already opens, and Fn+F2 works).
- **src/App.svelte:329 (DEBUG perf overlay `e.ctrlKey && e.altKey` + P); src/lib/actions/gridDrag.ts:151,204,286 (Shift-drag = add to another plotline)**: Ctrl+Alt+P (Windows debug key); Shift as the drag 'copy/add' modifier.
  - mac: ⌃⌥P works (physical Ctrl) but differs from the rest; macOS's copy-drag modifier is Option.
  - linux: Fine.
  - change: Debug key: `matches(e,'Mod-Alt-p')` (⌥⌘P on mac). Drag: optionally accept Alt as well as Shift for 'add' on mac (`dropMode(e.shiftKey || (os==='mac' && e.altKey))`), shown in the drop indicator.
- **docs/ARCHITECTURE.md:648,673-677,698,714,779-783,831,843-844,866,967,993,1072 and SPEC.md shortcut mentions**: Shortcuts are written as Ctrl+…
  - mac: The docs should say the shortcuts are Mod (⌘ on macOS, Ctrl elsewhere) and that labels come from src/lib/platform/keys.ts.
  - linux: Ctrl, same as Windows.
  - change: Add one line to §14 or the M5 shortcuts paragraph (:1072): "Shortcuts are written Ctrl; on macOS they are ⌘ (Option for Alt), from `lib/platform/keys.ts` KEYS; word moves are ⌥←/→ there." Note the new word/line-edge mac bindings from marks.ts.

## window

WINDOW AND CHROME, read-only map (nothing edited, built or run). The window and title bar are built for Windows only: `decorations:false` on every OS, Windows-style min/max/close buttons drawn on the right, and the brand mark sitting at x 0–60. On macOS that collides with the traffic lights, which only exist with decorations on, using `titleBarStyle: Overlay` and a hidden title.

The frontend has no platform detection at all. The engine sniff in glass.svelte.ts is the only one, so a small `platform.ts` plus `<html data-platform>` set in public/theme-boot.js is the first change. It unlocks the title bar, the shortcut labels and the per-OS strings.

There is no native menu. On macOS, Tauri 2.12.5 adds its default menu (tauri-2.12.5/src/app.rs:2410, menu/menu.rs:142), so Copy/Paste and Cmd+Q do work. But that Quit is `[NSApp terminate:]`, and tao 0.37.1 only implements applicationWillTerminate (app_delegate.rs:130). So Cmd+Q skips `onCloseRequested` (backend.ts:99) and drops unsaved buffers. Kalem needs its own menu, with a custom Quit that goes through `window.close()`.

Glass: the private WKWebView APIs are always on since Tauri 2.12.1, so no `macOSPrivateApi` flag is needed. The `dark` tint is ignored on macOS, Reduce Transparency isn't read there, and the main window is created transparent only under `cfg(windows)`.

Other gaps:
- The window-state plugin restores FULLSCREEN and DECORATIONS, which fights focus mode and a per-OS decorations choice.
- bundle.targets is `["nsis"]`, and there is no macOS/Linux bundle config: no minimumSystemVersion, ad-hoc signing, category or copyright.
- icon.icns exists with the full ic07–ic14 set including 1024, but it is full-bleed, not on Apple's icon grid.
- Scrollbar styling relies on `scrollbar-color`, which WebKit ignores, and nothing adds CSS prefixes for WebKit.

Linux mostly works as is: frameless is right there, Glass already falls back to solid, and no menu is needed. The Linux items are the look and order of the window buttons (gtk-decoration-layout), the window edge and resize checks, and the scrollbars.

Verified as fine, no change: the drag regions (Tauri's drag.js is cross-platform, with macOS double-click on mouseup), `engineOf` (WKWebView and WebKitGTK both read as webkit), `app_origin`/convertFileSrc on tauri://localhost, `pointer_show` (already a no-op off Windows), and the bundled Literata/Plex fonts.

### must (6)
- **src-tauri/tauri.conf.json:24 ("decorations": false) + src-tauri/src/lib.rs:91-105 (main window built from config)**: A frameless window with a home-drawn caption is right on every OS (the Windows look).
  - mac: A borderless NSWindow has no traffic lights, no standard rounded corners or shadow, and odd Cmd+M, zoom and fullscreen behaviour. macOS needs decorations on with titleBarStyle Overlay, hiddenTitle true and trafficLightPosition, so the web title bar draws under real traffic lights.
  - linux: Keep it frameless. A decorated GTK window would add a second title bar above the 36 px app bar.
  - change: In lib.rs setup, before window.build(), add `#[cfg(target_os = "macos")] { window = window.decorations(true).title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true).traffic_light_position(tauri::LogicalPosition::new(16.0, 18.0)); }`, then tune x/y on hardware so the 12 px buttons sit centred in --titlebar-h (36 px). Do this in Rust, not in tauri.macos.conf.json: a platform config merge replaces the whole app.windows array (RFC 7396), so label, create:false and dragDropEnabled:false would all have to be repeated, and lib.rs's the_main_window_leaves_file_drops_to_the_webview test only reads tauri.conf.json.
- **src (no platform module): src/lib/components/titlebar/window.ts, public/theme-boot.js, index.html**: There is one OS, so nothing in the frontend asks which one. glass.svelte.ts:27 engineOf is the only sniff, and it tells engines apart, not OSes.
  - mac: The title bar, shortcut labels and Glass strings all need to know it is macOS, and before first paint, or the layout jumps.
  - linux: Same: the window-button layout and strings need it.
  - change: Add src/lib/platform.ts: `export type Platform = 'macos'|'windows'|'linux'; export function platformOf(ua: string): Platform` (/Macintosh|Mac OS X/ gives macos, /Windows NT/ gives windows, otherwise linux). Set `document.documentElement.dataset.platform` in public/theme-boot.js, the first classic script, so CSS is right on the first frame. Read it back from the dataset in Svelte. Let the mock override it (e.g. `?platform=macos`) for tests.
- **src/lib/components/titlebar/Titlebar.svelte:225-241 (.wc buttons) and :455-481 (46 px buttons, red close hover)**: Windows caption buttons: minimise, maximise, close on the right, drawn by the page.
  - mac: Hide them: the traffic lights do this job, and a second set on the right looks foreign. Also hide them in focus mode; the lights already disappear in native fullscreen.
  - linux: Keep custom buttons, since the window is frameless. Their Windows look and order is a separate Linux finding.
  - change: `{#if win && platform !== 'macos'}` around `<div class="wc">`. On macOS, give `.tools` `padding-right: 12px`, because it now ends the bar. Leave the `[data-focus='true'] .wc` rules as they are; they simply won't apply.
- **src/lib/components/titlebar/Titlebar.svelte:101-104, 267-277 (.mark is width var(--spine-w) = 60 px at x 0); :316 and :508 (.crumb max-width calc)**: The top-left 60 px of the window belongs to the brand mark, centred over the spine.
  - mac: The traffic lights take about 70–78 px at the left of the bar and would sit on top of 'Kalem.'.
  - linux: No change: buttons stay on the right unless gtk-decoration-layout puts them left (see the Linux finding).
  - change: Add `:global([data-platform='macos']) .lead { padding-left: 78px }` (a `--traffic-w` token in tokens.css). Either hide `.mark` on macOS, or let it flow after the lights at natural width instead of var(--spine-w). Subtract var(--traffic-w, 0px) in both .crumb max-width calcs. Check the 1180 px and 820 px breakpoints still fit five tabs.
- **src-tauri/src/lib.rs:41-111 (no .menu(); Tauri's enable_macos_default_menu defaults to true); src/lib/stores/backend.ts:99-103 (onCloseRequested)**: There is no app menu (fine on Windows), and every way out passes through the window's close-requested, which runs flushDrafts and closeAll.
  - mac: Tauri's default menu (tauri-2.12.5/src/menu/menu.rs:142) does supply Edit (Undo, Redo, Cut, Copy, Paste, Select All), which WKWebView needs for Cmd+C/V/X/A. But its Quit (Cmd+Q) is PredefinedMenuItem::quit, that is `[NSApp terminate:]`. tao 0.37.1 implements only applicationWillTerminate (platform_impl/macos/app_delegate.rs:130), so there is no CloseRequested: unsaved editor buffers and drafts since the last autosave are lost. RunEvent::Exit only closes the project on the Rust side. The menu is also English-only, and its View › Enter Full Screen bypasses focus mode.
  - linux: Nothing: Tauri builds no default menu on Linux, and WebKitGTK handles Ctrl+C/V natively.
  - change: Under `#[cfg(target_os = "macos")]`, build the menu in setup with `app.set_menu(...)`, an `on_menu_event`, and `.enable_macos_default_menu(false)`:
- App submenu: custom 'About Kalem'; custom 'Settings…' (Cmd+,), which emits `menu` with 'settings'; predefined Services, Hide, Hide Others, Show All; custom 'Quit Kalem' (Cmd+Q), which calls `app.get_webview_window("main").close()` so onCloseRequested runs.
- Edit: keep the predefined items.
- View: a custom 'Focus Mode' (Ctrl+Cmd+F) that emits to ui.setFocus, instead of predefined fullscreen.
- Window: minimize, maximize (zoom), close_window.

The Dock's Quit and logout still terminate without CloseRequested, because tao has no applicationShouldTerminate. Note that in ARCHITECTURE and rely on autosave. Check on hardware that Cmd+Z in CodeMirror gives one CodeMirror undo, not a WebKit one too.
- **src-tauri/tauri.conf.json:34-50 (bundle: targets ["nsis"], windows.webviewInstallMode only; no category, copyright, publisher, descriptions, macOS or linux blocks)**: The only bundle is the Windows NSIS installer.
  - mac: Needs targets app and dmg. Set bundle.macOS.minimumSystemVersion deliberately: WKWebView is the installed Safari, and relative `oklch(from …)` (board/Card.svelte:340, plot/grid/Card.svelte:209) needs Safari 18, which Ventura 13.5+ can have. Set signingIdentity "-" for an ad-hoc signature, which Apple Silicon needs to launch an unnotarised app. Set category (LSApplicationCategoryType) and copyright, which also fill the native About. Also, SPEC.md:162 'right-click › Open' no longer bypasses Gatekeeper on macOS 15; it is now System Settings › Privacy & Security › Open Anyway.
  - linux: Needs targets deb and appimage (rpm optional). category maps to the .desktop Categories (Office;WordProcessor). shortDescription and longDescription feed the deb and AppStream metadata. bundle.linux.deb.depends must cover WebKitGTK 4.1, which Tauri adds itself; check for extras such as enchant/hunspell for spellcheck.
  - change: Add src-tauri/tauri.macos.conf.json: `{"bundle":{"targets":["app","dmg"],"macOS":{"minimumSystemVersion":"13.5","signingIdentity":"-"}}}`. Add src-tauri/tauri.linux.conf.json: `{"bundle":{"targets":["deb","appimage"]}}`. Tauri merges both automatically after tauri.conf.json, and only objects and targets are touched, so the windows array is safe. In tauri.conf.json add `"category": "Productivity"`, `"copyright": "© 2026 Kalem"`, `"publisher"`, `"shortDescription"` and `"longDescription"`.

### should (11)
- **src/lib/stores/ui.svelte.ts:156-161 (setFocus → setFullscreen), src/lib/components/titlebar/window.ts:15-21, Titlebar.svelte:78-96 (onResized only syncs maximized)**: Only focus mode makes the window fullscreen, and only focus mode ends it (Esc or Ctrl+.).
  - mac: The green traffic light, Ctrl+Cmd+F and the menu enter or leave native fullscreen on their own, so ui.focus drifts from the window. Leaving focus mode also exits a fullscreen the user chose. Native fullscreen also opens a new Space (about 0.7 s), against the 0.45 s CSS transition.
  - linux: Less likely (no green button), but the same desync can happen with a WM fullscreen key.
  - change: In window.ts, remember `wasFullscreen = await win.isFullscreen()` before entering focus mode, and on leaving only `setFullscreen(false)` if wasFullscreen was false. In the Titlebar onResized `sync`, also read `isFullscreen()`: if it went false while ui.focus is on, set ui.focus=false without calling setFullscreen again (add a `ui.leaveFocusFromWindow()`). Later, consider a macOS-only Rust command using `set_simple_fullscreen` for an instant, in-place focus mode.
- **src-tauri/src/lib.rs:36-40 (tauri_plugin_window_state::Builder::new(): default StateFlags::all()) and src-tauri/src/commands/update.rs:154-156 (save_window_state(StateFlags::all()))**: Restoring every saved flag is harmless.
  - mac: Quitting while in focus mode reopens the app in fullscreen (its own Space) with ui.focus false, so Esc doesn't leave it. Restoring DECORATIONS calls set_decorations(saved), which can undo the Overlay title bar setup.
  - linux: Same fullscreen problem. A saved `decorated` value would override any later per-OS choice.
  - change: Define `const FLAGS: StateFlags = StateFlags::all().difference(StateFlags::FULLSCREEN.union(StateFlags::DECORATIONS));`. Use `.with_state_flags(FLAGS)` on both Builder arms and `save_window_state(FLAGS)` in update.rs.
- **src-tauri/src/commands/window.rs:110-155 (apply: `dark` used only for Mica and Acrylic; apply_vibrancy uses NSVisualEffectMaterial::Sidebar with appearance None)**: The material's tint follows the `dark` flag, as Mica's does.
  - mac: NSVisualEffectView follows the window's NSAppearance, which is the system's. On a Mac in light mode, the dark Glass theme gets light frosted material under 0.9-alpha dark rails, which looks muddy.
  - linux: Not applicable: Glass is refused as unsupported and shows solid.
  - change: In the macOS ApplyVibrancy arm, call `window.set_theme(Some(if dark { tauri::Theme::Dark } else { tauri::Theme::Light }))` before `apply_vibrancy`. In clear_effects on macOS, also call `window.set_theme(None)`. Note: set_theme also changes WKWebView's prefers-color-scheme, which is fine while an explicit Glass theme is applied. Pass `dark` into apply_vibrancy so the material can differ by base later.
- **src-tauri/src/lib.rs:96-107 (`#[cfg(windows)] window.transparent(true)`, then the opaque background)**: Only Windows needs a transparent window for the material to show.
  - mac: Tauri 2.12.1+ always enables the private WKWebView API (drawsBackground; tauri-2.12.5/src/lib.rs:40), so set_background_color(CLEAR_BG) works without macOSPrivateApi. A behind-window NSVisualEffectView usually shows in an opaque window too, but that is unverified.
  - linux: Keep it opaque. There is no effect, and a transparent GTK window needs a compositor and costs repaint.
  - change: Check on hardware first. If the vibrancy doesn't show, widen the cfg to `any(windows, target_os = "macos")`. Update the comment at lines 96-99, which only talks about Mica.
- **src-tauri/src/commands/window.rs:168-198 (transparency_on() is true off Windows); src/lib/themes/glass.svelte.ts:22 (prefers-reduced-transparency); src/lib/i18n/en.json:869 ('Transparency effects are off in Windows')**: The OS transparency switch is Windows' registry value, and the webview reports a reduced-transparency setting.
  - mac: WebKit doesn't support `prefers-reduced-transparency`, so System Settings › Accessibility › Reduce transparency is ignored and the frosted CSS chrome stays on. The message text also names Windows.
  - linux: Nothing to change: the 'unsupported' path and glass.unsupported text already fit.
  - change: Add `#[cfg(target_os = "macos")]` in transparency_on: `!NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency()`. objc2-app-kit is already in the graph via tao and wry; add it as a direct macOS-only dependency pinned to Cargo.lock's version. Add the key `glass.transparency_off_mac` ('Reduce transparency is on in macOS settings, so Glass shows solid.') in en.json and id.json, chosen by platform in Settings' glass-note.
- **src-tauri/icons/icon.icns (ic07–ic14 incl. ic10 1024 px, made in M1a) from src-tauri/icons/source.svg (full-bleed 1024 rect, rx 224)**: One full-bleed square icon serves every OS (fine for .ico and the PNGs).
  - mac: Big Sur and later expect the 824×824 rounded body centred on a 1024 canvas, with about 100 px transparent margin and a soft shadow. A full-bleed icon looks oversized in the Dock and Launchpad, and macOS 26 puts icons that don't follow the grid on a grey plate.
  - linux: The 32, 64, 128, 256 (128@2x) and 512 PNGs are enough for hicolor. No change.
  - change: Add icons/source-macos.svg with the rect at x=y=100, width and height 824, rx ≈ 185, plus a subtle drop shadow, and the artwork scaled by 0.805 about the centre. Run `bun tauri icon icons/source-macos.svg -o <scratch dir>` and copy only icon.icns back, keeping .ico and the PNGs.
- **src/lib/components/titlebar/Titlebar.svelte:42-49 (aria-keyshortcuts 'Control+N'), :137 and :141 (kbd and title from view.*Key); src/lib/i18n/en.json:94 (focus.toggle 'Ctrl+.'), :100 (settings.open 'Ctrl+,'), :175-177, :302 and :980 ('Ctrl 1'…'Ctrl 5')**: The modifier is Ctrl. App.svelte:276 already accepts metaKey, so only the labels are wrong.
  - mac: The tooltips and kbd hints should say ⌘1 and ⌘., and aria-keyshortcuts should say 'Meta+1'. Cmd+. is also AppKit's cancel key equivalent, so check that it reaches keydown in WKWebView. This overlaps the keyboard area; listed here only for the title bar's own labels.
  - linux: Ctrl is correct. No change.
  - change: Add `modLabel()` (⌘ or Ctrl) and `modAria()` (Meta or Control) to platform.ts. Put a `{mod}` placeholder in the *Key, focus.toggle and settings.open strings (en.json and id.json), and build the TABS aria strings from modAria().
- **src/views/Write.svelte:446-447, Corkboard.svelte:322, Outliner.svelte:390, History.svelte:447, Plan.svelte:196, Names.svelte:213, Research.svelte:124, plot/grid/PlotGrid.svelte:829, settings/SettingsSheet.svelte:258 and others (scrollbar-width: thin; scrollbar-color)**: Chromium's standard scrollbar properties style every scrollbar.
  - mac: WebKit ignores scrollbar-color, and older versions also ignore scrollbar-width. Overlay scrollbars are the default, so it mostly looks fine. With 'Show scroll bars: Always' you get wide classic bars; color-scheme (tokens.css:7, apply.ts:94) at least makes them dark.
  - linux: WebKitGTK draws GTK/Adwaita scrollbars, often wide and light on the dark themes. This is the main visible gap.
  - change: Add one global rule to a shared stylesheet (e.g. typography.css): `:root[data-engine='webkit'] ::-webkit-scrollbar { width: 8px; height: 8px; } :root[data-engine='webkit'] ::-webkit-scrollbar-thumb { background: var(--line); border-radius: 4px; border: 2px solid transparent; background-clip: content-box; } :root[data-engine='webkit'] ::-webkit-scrollbar-track { background: transparent; }`. The existing `::-webkit-scrollbar { display: none }` rules (App.svelte:534, Write.svelte:550) still win, because they are more specific.
- **vite.config.ts build.target 'es2022' (no build.cssTarget); unprefixed `user-select: none` at Titlebar.svelte:252, binder/Binder.svelte:595 and :816**: Chromium (WebView2) is the only engine, so no -webkit- prefixes are needed. glass.css already hand-writes -webkit-backdrop-filter.
  - mac: Recent Safari has unprefixed user-select, but older WKWebView builds, which the minimumSystemVersion floor allows, only honour -webkit-user-select. Bar and binder text can then get selected on a double-click.
  - linux: Same, depending on the distro's WebKitGTK version.
  - change: Set `build: { cssTarget: ['chrome120', 'safari16'] }` in vite.config.ts, so esbuild's CSS minify adds -webkit- prefixes (user-select, backdrop-filter, mask, etc.). For dev mode, also hand-add `-webkit-user-select: none` next to the title bar's user-select.
- **Titlebar.svelte:455-481 (.wc styles) and button order minimise, maximise, close on the right**: The Windows 10/11 caption look: 46 px flat buttons with a red close hover.
  - mac: Not applicable: hidden on macOS.
  - linux: GNOME's default gtk-decoration-layout is 'appmenu:close' (close only, no min/max). elementary puts close on the left, and KDE varies. Windows-style buttons look foreign there.
  - change: Add a Rust command `window_buttons()`, Linux only: read `gtk::Settings::default().gtk_decoration_layout()` (gtk is already in the graph through tao on Linux) and parse it into {left: [...], right: [...]}. On other OSes return a fixed Windows layout. Render the .wc buttons from that list on the given side. Add `:global([data-platform='linux']) .wc button { width: 28px; height: 28px; border-radius: 50%; margin: auto 4px }` and a neutral close hover.
- **src/lib/components/titlebar/Titlebar.test.ts:56-90 and :132; e2e/app/focus.spec.ts; e2e/helpers/ui.ts; e2e/real/smoke.mjs; e2e/__screenshots__ title bar baselines**: The window-min, window-max and window-close test ids always exist, and the bar always has the Windows layout.
  - mac: With .wc hidden and the lead padded, nothing covers the macOS layout today.
  - linux: Same, for any Linux-specific button layout.
  - change: Make platform.ts overridable in tests and the mock (a `?platform=` query read by theme-boot.js). Add Vitest cases: on macos no window-* buttons and `.lead` gets a padding-left; on linux the buttons follow a given layout. Add one Playwright visual baseline of the macOS title bar (dark and light). Leave the Windows baselines unchanged.

### later (5)
- **Titlebar.svelte:5-7 (comment: native undecorated resize on WebKitGTK); docs/ARCHITECTURE.md:692 (6 px Linux resize handles 'if native undecorated resize is missing')**: A frameless window on Linux has an edge you can see and resize from, as Windows' DWM gives.
  - mac: Not applicable once macOS is decorated (Overlay).
  - linux: An undecorated GTK window has no compositor shadow or border on GNOME Wayland or X11. The window edge disappears against dark desktops. Resize depends on tauri-runtime-wry's gtk undecorated_resizing, which has not been tested on a real desktop.
  - change: Test resizing at all 8 edges on GNOME Wayland and KDE X11. If it works, close ARCHITECTURE:692. Add `:root[data-platform='linux'] body { box-shadow: inset 0 0 0 1px var(--line-soft); }`, dropped while maximized or fullscreen (a `data-maximized` attribute set from the Titlebar's existing sync).
- **Default macOS About (PredefinedMenuItem::about built from package_info and bundle.copyright/publisher, tauri menu.rs:144-151); src/lib/components/settings/AboutSources.svelte (the in-app About)**: About lives in Settings; there is no native About.
  - mac: The app menu's 'About Kalem' shows only name and version, with no copyright, website or credits, and in English. Mac users expect it to match Settings › About.
  - linux: Not applicable: no menu.
  - change: In the custom macOS menu, make 'About Kalem' a custom item that emits an event, opening Settings at the About section (reuse openSettings plus a section id). Alternatively, pass AboutMetadata { copyright, website: "https://kalem.ink", credits }. Translate the menu labels: add a Rust command `menu_set_locale(locale)` that the settings store calls on load and on every locale change, rebuilding the menu from a small en/id table.
- **src/lib/styles/typography.css:5 and src/lib/editor/typography.ts:15 ('Segoe UI' before system-ui); typography.ts:21, editor/setup.ts:99 and extensions/images.ts:793 ('Cascadia Mono'); typography.css:34 (-webkit-font-smoothing: antialiased)**: Windows system faces back up the bundled Plex, Literata and Atkinson.
  - mac: Only glyph fallback is affected (the main faces are bundled): Segoe UI is skipped and system-ui gives SF. ui-monospace works in WebKit on Apple platforms. -webkit-font-smoothing: antialiased only takes effect on macOS (thinner grayscale text); check it in the light themes.
  - linux: system-ui gives Cantarell or Noto. ui-monospace is Apple-only in WebKit, so the plex-mono stack (typography.ts:21) falls to generic monospace; setup.ts and images.ts already list DejaVu Sans Mono.
  - change: Reorder to `system-ui, -apple-system, 'Segoe UI', 'Noto Sans', sans-serif`. Add `'DejaVu Sans Mono'` before `monospace` in the typography.ts plex-mono stack. Check light themes on a Mac before keeping `antialiased` for every theme.
- **src-tauri/src/commands/window.rs:33-89 (pointer_show, SendInput); src/lib/ipc/dialog.ts:5-15 (called before every native dialog)**: Windows' 'Hide pointer while typing' leaves the pointer hidden over a modal dialog.
  - mac: Nothing needed: AppKit's hide-until-mouse-moves unhides over panels. The command is already a no-op off Windows (cfg(not(windows)), with a test).
  - linux: Nothing needed: already a no-op.
  - change: Optional: in dialog.ts, skip the `ipc.pointerShow()` round trip when platform !== 'windows'. No Rust change.
- **Tauri drag.js (via data-tauri-drag-region="deep" at Titlebar.svelte:101, 102 and 110)**: Double-clicking the bar maximises, as on Windows.
  - mac: Tauri toggles maximise (zoom) on mouseup, ignoring the user's System Settings › Desktop & Dock › 'Double-click a window's title bar to' choice (Minimize, Fill or Zoom, stored as AppleActionOnDoubleClick). Dragging and the Overlay bar otherwise work.
  - linux: Fine. GNOME's right-click window menu on the bar is missing (frameless), which is minor.
  - change: Later: on macOS, add `data-tauri-drag-region` handling of our own for dblclick. A Rust command reads NSUserDefaults `AppleActionOnDoubleClick` and calls minimize or toggle_maximize to match.

## rust

The build, release, gate and test tooling only knows Windows. Builds go through cargo-xwin with the NSIS bundle. Release manifests carry only the windows-x86_64(-nsis) keys and every file name is the setup .exe. Upload marks every non-.exe file as text/plain. The no-AI gate reads setups with Windows 7-Zip through wslpath, and its size ceilings are sized for the Windows exe. The real-app smoke and the update smoke need WebView2 CDP, Windows node.exe and PowerShell.

The Rust side resolves cleanly for macOS: `cargo tree --locked --offline --target aarch64-apple-darwin --features ai` works on WSL and shows security-framework/keyring and no OpenSSL. So the dependency-graph gate steps can cover darwin cheaply.

Suggested order:
1. Platform config files (tauri.macos.conf.json with ad-hoc signing; tauri.linux.conf.json) and scripts/build-mac.sh (runs on the Mac; it writes BUILD.txt and unsigned artifacts into src-tauri/target/flavours-darwin/). This is the user's "draft, untested" mac commit.
2. Generalise release.ts and release-upload.ts with one ARTIFACTS table per platform: manifest keys, file names, Content-Type, SHA256SUMS over everything. Signing stays on WSL, so the key never leaves ~/.config/kalem. Mac artifacts are imported only when BUILD.txt names HEAD and a clean tree.
3. scripts/build-linux.sh on WSL (deb + AppImage; APPIMAGE_EXTRACT_AND_RUN=1 because WSL has no FUSE). Add a Linux real-app smoke through tauri-driver + WebKitWebDriver.

No WebDriver exists for WKWebView in an app, so the macOS smoke stays manual for now.

Cross-area dependency, flagged but not owned here: core/update.rs hardcodes TARGET=windows-x86_64-nsis and turns updates off when not on Windows. Its 64 MiB DOWNLOAD_CAP would refuse an AppImage. The manifest keys proposed here must match whatever the app asks for.

Site, release notes, SPEC (the mac "right-click › Open" advice is out of date for macOS 15+), ARCHITECTURE §11 and the verify skill all need macOS/Linux sections. The site should change only when the files exist, or its links 404.

### must (10)
- **src-tauri/tauri.conf.json:32 (bundle.targets ["nsis"]) and :42 (bundle.windows)**: The only bundle is NSIS. Nothing sets macOS signing or a minimum OS, and nothing names Linux packages.
  - mac: Bundles app + dmg. Unsigned arm64 .app bundles downloaded from the web show 'is damaged and can't be opened', so the app needs at least ad-hoc signing (signingIdentity "-").
  - linux: Bundles deb + appimage (rpm can wait).
  - change: Add src-tauri/tauri.macos.conf.json {"bundle":{"targets":["app","dmg"],"macOS":{"signingIdentity":"-","minimumSystemVersion":"<pick, see the WKWebView finding>"}}} and src-tauri/tauri.linux.conf.json {"bundle":{"targets":["deb","appimage"]}}. Tauri v2 merges tauri.<platform>.conf.json on its own, and arrays replace, so Windows is untouched. Build scripts may also pass --bundles explicitly as belt and braces.
- **NEW scripts/build-mac.sh (mirror of scripts/build-win.sh:19-71)**: Today only build-win.sh exists (cargo-xwin, x86_64-pc-windows-msvc, NSIS output paths).
  - mac: Runs ON the Mac. Prerequisites: `xcode-select --install`; rustup with toolchain >= 1.99 (Cargo.toml rust-version); `rustup target add aarch64-apple-darwin x86_64-apple-darwin`; bun; `bun install --frozen-lockfile`. Builds a universal binary: one artifact serves both darwin keys.
  - linux: n/a
  - change: Use set -euo pipefail. Refuse unless `uname -s` is Darwin. Source ~/.cargo/env only if it exists. Same flags as build-win (--flavour plain|ai|both, ai first then plain; --version; --config; --ai-config).
Per flavour:
- Build with `CI=true bun tauri build --target universal-apple-darwin --bundles app,dmg [--config src-tauri/tauri.ai.conf.json]`. CI=true skips the Finder AppleScript step of the dmg, which hangs or fails over SSH; else make the dmg with `hdiutil create -format UDZO -srcfolder Kalem.app`.
- Set app=src-tauri/target/universal-apple-darwin/release/bundle/macos/Kalem.app.
- Assert `lipo -archs $app/Contents/MacOS/kalem` reports 'x86_64 arm64'. For ai, assert Contents/MacOS/kalem-mcp exists and is universal too (I haven't confirmed that tauri lipos the second [[bin]]). For plain, assert it is absent.
- Run `codesign --verify --deep --strict $app`.
- Check that `/usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' $app/Contents/Info.plist` equals the version.
- Copy to src-tauri/target/flavours-darwin/<plain|ai>/: kalem (the raw Mach-O, for check-noai), kalem-mcp (ai), <kalem|kalem-ai>_<v>_universal.dmg, and <kalem|kalem-ai>_<v>_universal.app.tar.gz made with `COPYFILE_DISABLE=1 tar --no-mac-metadata -czf … -C …/bundle/macos Kalem.app`. The tar is made on the Mac to keep modes and drop xattrs. The flavour prefix is needed because core::update checks the kalem_/kalem-ai_ prefix.
- Write flavours-darwin/BUILD.txt with the commit (git rev-parse HEAD), clean true|false, version, `rustc -V`, `sw_vers -productVersion`, uname -m.
No signing on the Mac: copy flavours-darwin/ (only it, never the repo) to WSL, and release.ts signs there.
- **NEW scripts/build-linux.sh (WSL)**: Nothing builds Linux packages. Only `bun tauri dev` under WSLg (scripts/dev-wslg.sh) and cargo test run on Linux.
  - mac: n/a
  - linux: WSL Ubuntu 24.04 already has libwebkit2gtk-4.1-dev 2.52.6, librsvg2-dev, libayatana-appindicator3-dev and `file`. Missing: libfuse2, so linuxdeploy (an AppImage itself) can't mount.
  - change: Same shape as build-win.sh: source ~/.cargo/env and run scripts/disk-guard.sh first. Set `export APPIMAGE_EXTRACT_AND_RUN=1` (no FUSE in WSL); if linuxdeploy's bundled strip fails on Ubuntu 24.04's ELF (.relr.dyn), also set NO_STRIP=true.
Per flavour, run `bun tauri build --bundles deb,appimage [--config src-tauri/tauri.ai.conf.json]`, then copy from src-tauri/target/release{,/bundle/deb,/bundle/appimage} into src-tauri/target/flavours-linux/<f>/: kalem, kalem-mcp (ai), <kalem|kalem-ai>_<v>_amd64.deb and <kalem|kalem-ai>_<v>_amd64.AppImage.
Asserts:
- `dpkg-deb -c` lists usr/bin/kalem-mcp only in the ai deb.
- `dpkg-deb -f <deb> Version` is the version.
- The AppDir's usr/bin matches the deb.
The first AppImage build downloads linuxdeploy and its GTK plugin into ~/.cache/tauri (network once). This adds a third target dir (target/release, several GB): see the disk-guard finding.
- **scripts/release.ts:30-31 (setupName/manifestName), :73-84 (manifest platforms: windows-x86_64-nsis + windows-x86_64 only)**: One artifact per flavour (the x64 NSIS setup) and only Windows keys in alpha.json / alpha-ai.json.
  - mac: The updater artifact is the .app.tar.gz under the keys darwin-aarch64-app, darwin-aarch64, darwin-x86_64-app and darwin-x86_64 (one universal url for all four). The .dmg is download-only.
  - linux: AppImage under linux-x86_64-appimage + linux-x86_64; the plugin 2.13.3 accepts a raw AppImage or a tar.gz. The .deb can also be an updater entry under linux-x86_64-deb: plugin 2.13.3 installs it with `pkexec dpkg -i`.
  - change: Smallest change: one table, and manifest() takes the entries present.
export type Platform = 'windows'|'darwin'|'linux';
export const ARTIFACTS = {
  windows: { updater: (p, v) => `${p}_${v}_x64-setup.exe`, keys: ['windows-x86_64-nsis', 'windows-x86_64'], extra: () => [] },
  darwin: { updater: (p, v) => `${p}_${v}_universal.app.tar.gz`, keys: ['darwin-aarch64-app', 'darwin-aarch64', 'darwin-x86_64-app', 'darwin-x86_64'], extra: (p, v) => [`${p}_${v}_universal.dmg`] },
  linux: { updater: (p, v) => `${p}_${v}_amd64.AppImage`, keys: ['linux-x86_64-appimage', 'linux-x86_64'], extra: (p, v) => [`${p}_${v}_amd64.deb`] },
} (p = 'kalem' | 'kalem-ai').
manifest({flavour, version, base, notes, pubDate, entries: [{platform, signature}]}) builds platforms by spreading each entry over its keys. Keep setupName = windows' updater name so existing imports and tests keep working. Extend release.test.ts: a manifest with darwin entries holds all four darwin keys, each with the same url and signature.
- **scripts/release.ts:164-229 (main): :190 run build-win.sh, :193 check-noai on the .exe only, :195-203 productVersionIn (PE UTF-16LE resource), :208-222 signs only the setups, :223 SHA256SUMS over the setups only, :226 RELEASE.txt**: Everything is built here, from WSL, as Windows PE files.
  - mac: Can't be built on WSL. The Mac's unsigned artifacts must be imported, tied to the same commit and checked: version from Info.plist, pubkey and endpoint inside Contents/MacOS/kalem.
  - linux: Can be built here: scripts/build-linux.sh. Version from `dpkg-deb -f Version`; pubkey and endpoint inside the ELF kalem.
  - change: Add `--platforms windows,darwin,linux` (default `windows`, so today's behaviour is unchanged) and `--darwin-from <dir>` (default src-tauri/target/flavours-darwin). Refuse darwin unless its BUILD.txt says `clean true` and its commit equals `git rev-parse HEAD`.
Per platform:
- Run the version check on the right file: productVersionIn for PE; Info.plist CFBundleShortVersionString for darwin; dpkg-deb Version for linux.
- Run the existing pubkey / endpoint / TEST_IDENTIFIER byte checks on the raw binary (they work on Mach-O and ELF as they are).
- Sign every updater artifact plus the .deb, verify each .sig with verifyMinisign, and check its trusted `file:`.
- Copy the extra files.
SHA256SUMS lists every artifact (updater and extra). RELEASE.txt gets a `platforms …` line and one size line per file. No new key handling: signing stays here.
- **scripts/release-upload.ts:42-55 (check: loops setupName per flavour; every manifest platform url must equal …/<setup .exe>)**: Each manifest's platforms all point at the one Windows setup.
  - mac: The darwin keys point at the .app.tar.gz, so today's check refuses any release that has them.
  - linux: Same for the linux keys (.AppImage / .deb).
  - change: Read `platforms` from RELEASE.txt. For each platform and flavour, verify ARTIFACTS[p].updater(...).sig against the real pubkey with the signed file and version. Check that each key in ARTIFACTS[p].keys exists in the manifest and has url ${BASE}/alpha/<v>/<that file> and that signature. Refuse a manifest key not in the table. Check that every extra file is listed in SHA256SUMS. Add release-upload.test.ts cases: a darwin url pointing at the .exe is refused; a missing extra file is refused.
- **scripts/release-upload.ts:63 (Content-Type: '.exe' → octet-stream, everything else → 'text/plain; charset=utf-8')**: The only binaries are .exe files.
  - mac: .dmg and .app.tar.gz would be served as text/plain, so browsers show them inline or mangle them.
  - linux: .AppImage and .deb would be served as text/plain too.
  - change: Use a map: .exe/.AppImage → application/octet-stream; .dmg → application/x-apple-diskimage; .tar.gz → application/gzip; .deb → application/vnd.debian.binary-package; .sig, SHA256SUMS, .txt, .md → text/plain; charset=utf-8. Refuse an unknown extension instead of defaulting. Test each one in release-upload.test.ts.
- **src-tauri/src/core/update.rs:28 (TARGET = "windows-x86_64-nsis" on every OS), :300-317 (disabled_reason: !windows → Platform), :33 (DOWNLOAD_CAP 64 MiB) (app area; listed because the manifest keys depend on it)**: The updater only runs on Windows, and a download is at most 64 MiB.
  - mac: The app must ask for darwin-<arch>-app, which the release finding above emits.
  - linux: The app must ask for linux-x86_64-appimage or -deb (by bundle type). An AppImage that bundles WebKitGTK is probably over 64 MiB, so the cap would refuse it.
  - change: Owner: the app/updater area. Agree on the key names with the ARTIFACTS table. Make TARGET a cfg-based fn ("{os}-{arch}-{bundle}", as the plugin's own default does). Make the cap per platform, or raise it to fit the AppImage. Until then the Platform-disabled state is correct: leave it, and ship mac/linux without in-app updates.
- **scripts/check-noai.ts:5-6 (default paths flavours/plain/kalem.exe, kalem_*_x64-setup.exe), :44-56 (PLAIN_EXE_CEILING 75 MB, PLAIN_SETUP_CEILING 25 MB, LAST_MILESTONE M10 = the Windows exe)**: One platform's binary and installer, with Windows sizes.
  - mac: The universal Mach-O is roughly twice the per-arch size, likely over 75 MB. The universal dmg is likely over 25 MB.
  - linux: The ELF is probably near the Windows size and the deb small. The AppImage bundles WebKitGTK, likely far over 25 MB.
  - change: Add `--platform windows|darwin|linux` (default windows). It sets defaults to src-tauri/target/flavours{,-darwin,-linux}/<f>/{kalem.exe|kalem} and the installer (setup.exe | universal.dmg | amd64.deb). Make SIZE_LIMITS a record per platform, each with its own LAST_MILESTONE, seeded from the first build and recorded in its report. Don't apply a ceiling to the AppImage; record its size. The marker scan itself works on Mach-O and ELF unchanged.
- **scripts/check-noai.ts:221-229 (SEVEN_ZIP = /mnt/c/Program Files/7-Zip/7z.exe; list7z uses wslpath)**: Windows 7-Zip, reached through WSL interop, lists the NSIS payload.
  - mac: Payload = `ls Kalem.app/Contents/MacOS` (on the Mac), or the file list of the .app.tar.gz (tar -tzf; works on WSL too).
  - linux: Payload = `dpkg-deb -c <deb>` paths under usr/bin, plus the AppDir's usr/bin (target/release/bundle/appimage/Kalem.AppDir).
  - change: Make list() per platform: list7z for windows, tar -tzf for the darwin .app.tar.gz, dpkg-deb -c for linux. Then apply the same rule: kalem-mcp only in ai, next to kalem. setupPayload's parsing stays 7z-only. Add self-test fake listings for tar and dpkg output.

### should (16)
- **scripts/release-upload.ts:23,45 (TEST_MARKERS scanned in the setup's raw bytes)**: The NSIS setup's bytes show the markers. (Even that is partial: NSIS compresses its payload.)
  - mac: The .dmg and .app.tar.gz are compressed, so a byte scan finds nothing.
  - linux: AppImage is squashfs and the .deb is data.tar.zst, so a byte scan finds nothing.
  - change: Gunzip the .app.tar.gz in-process (node:zlib) and scan that. For dmg, deb and AppImage, rely on release.ts's scan of the raw binaries. Have release.ts record `scanned <file> ok` lines in RELEASE.txt, and refuse an upload whose updater artifact has no such line.
- **scripts/check-update-config.ts:62 (createUpdaterArtifacts), :76 (shipped = tauri.conf.json + tauri.ai.conf.json), :159 (COPY list)**: Only two shipped config files exist.
  - mac: tauri.macos.conf.json becomes a shipped config. It must not override plugins.updater, identifier or createUpdaterArtifacts. That last one also needs TAURI_SIGNING_* at build time, which the key policy forbids, hence manual tar + sign.
  - linux: tauri.linux.conf.json: the same rules.
  - change: Glob src-tauri/tauri.{macos,linux,windows}.conf.json into `shipped` and COPY. New row 'platform configs change only bundle': each may hold only bundle.targets, bundle.macOS.{signingIdentity:"-",minimumSystemVersion} and bundle.linux.*. Fail on plugins, identifier, version, app.security or createUpdaterArtifacts. Add self-test mutations: an updater endpoint in tauri.macos.conf.json; createUpdaterArtifacts true in tauri.linux.conf.json.
- **scripts/check-m1.sh:376, :398, :420 (`for target in host x86_64-pc-windows-msvc` in no_openssl, no_ai_deps, updater_deps)**: Only the Linux host graph and the Windows graph matter.
  - mac: The darwin graph differs: keyring → security-framework, window-vibrancy's macOS path. `cargo tree --locked --offline --target aarch64-apple-darwin --features ai` already resolves on WSL (checked: keyring 4.2.0, security-framework 3.7.0, updater 2.13.3, no openssl), with no Apple SDK needed.
  - linux: Already covered as `host` (x86_64-unknown-linux-gnu: zbus, webkit2gtk, no openssl).
  - change: Add aarch64-apple-darwin and x86_64-apple-darwin to the three target loops. It is cargo tree only: seconds, no build, no disk. Note in the header comment that `host` is linux-gnu.
- **scripts/check-m1.sh:267,559 (/proc/loadavg), :107-147 (sha256sum), :208 (flock); scripts/disk-guard.sh:10,22 (df -BG --output, du --block-size)**: GNU userland on WSL.
  - mac: The gate can't run on a Mac. disk-guard's GNU flags fail there, gb() returns empty, and the guard silently passes.
  - linux: Fine (this is Linux).
  - change: Don't port check-m1. Add a small scripts/check-mac.sh for the Mac: cargo fmt, clippy (both feature sets), cargo test (both), bun run test, svelte-check, scripts/build-mac.sh --flavour both, then `bun scripts/check-noai.ts --platform darwin`. No Playwright: the baselines are Linux-rendered. Make disk-guard portable: `df -Pk` and `du -sk` with arithmetic, so it really checks on macOS.
- **e2e/real/run-smoke.sh:36-42,64,74-92,121-127 and e2e/real/smoke.mjs:584 (chromium.connectOverCDP), :270-284 (PowerShell FileShare.None lock), :650/:1146 (Segoe UI), :2055-2095 (Mica via PowerShell CopyFromScreen), :3187-3208 (cmdkey.exe), :3325-3331 (PowerShell zlib)**: WebView2 + CDP, Windows node.exe, PowerShell, C:\ paths and WSLENV. The IPC log in release builds is rebuilt from WebView2's http://ipc.localhost requests. The smoke uses Playwright's API throughout: 365 locator(), 149 keyboard, 144 click.
  - mac: WKWebView has no CDP and there is no WebDriver for an app's WKWebView (safaridriver drives Safari only; tauri-driver doesn't support macOS). Nothing of this smoke runs: see the next finding.
  - linux: WebKitGTK has no CDP, but tauri-driver + WebKitWebDriver work. Setup: `cargo install tauri-driver --locked` and `sudo apt install webkit2gtk-driver`; runs under WSLg or xvfb-run. Playwright can't attach, so it is WebDriver (WebdriverIO or selenium-webdriver).
  - change: Add e2e/real/smoke-linux.mjs (WebdriverIO, pinned in e2e/real/package.json) and e2e/real/run-smoke-linux.sh. Start tauri-driver; capabilities {'tauri:options':{application:'src-tauri/target/release/kalem'}}; KALEM_PROFILE=dev; KALEM_CHECKPOINT_IDLE_SECS=3; fixtures read in place (no C: copy).
Port the backend-heavy steps that are judged on disk: create/open project, type → .md changed, external edit reload, Alt+Up reorder, trash/restore, idle checkpoint + restore, Syncthing conflict, compile to 5 formats (+ epubcheck), the kalem-asset scheme, imports, themes switch, close-flushes.
Linux analogues:
- 'Not saved': chmod 0444 the file instead of the FileShare.None lock.
- Fonts: DejaVu instead of Segoe UI.
- Glass: expect window_vibrancy none/unsupported instead of Mica.
- AI key: `secret-tool search` instead of cmdkey (needs a Secret Service, e.g. gnome-keyring, in WSL).
- Node's zlib instead of PowerShell.
Don't rely on the IPC log in release builds (no network events over WebDriver). Assert disk effects.
- **playwright.config.ts:44-75 (projects: chromium, review, ai, perf: all Desktop Chrome)**: The mocked UI is only ever exercised in Chromium.
  - mac: WKWebView is WebKit. Playwright's WebKit build is the closest automated proxy runnable on WSL.
  - linux: The same proxy for WebKitGTK; today only scripts/webkitgtk-probe.py covers it, and narrowly.
  - change: Add a `webkit` project: devices['Desktop Safari'], the same testIgnore as chromium, and skip the screenshot specs (Linux-Chromium baselines). Run it on demand, not in the gate at first; promote the specs that pass. Needs `bunx playwright install webkit` (~100 MB; host deps may need sudo `install-deps`). Run disk-guard first.
- **NEW scripts/run-linux.sh (analogue of scripts/run-win.sh)**: Only the Windows exe has a launch helper (copy to C:, KALEM_PROFILE=dev, refuse update-test builds).
  - mac: Not needed (open Kalem.app).
  - linux: A release binary needs the same guard rails to be checked by eye under WSLg.
  - change: Small script: source .env.wslg and start dbus if needed (like dev-wslg.sh); refuse a binary containing ink.kalem.updatetest; KALEM_PROFILE=${KALEM_PROFILE-dev}; pass through KALEM_CHECKPOINT_*; exec src-tauri/target/flavours-linux/<f>/kalem (or target/release/kalem) in the background. Print the pid; `--stop` kills that pid.
- **Linux build host: WSL Ubuntu 24.04, glibc 2.39**: (implicit) Whatever WSL builds runs everywhere.
  - mac: n/a
  - linux: The deb and AppImage need glibc >= 2.39 (Ubuntu 24.04+, Debian 13, Fedora 40+), so they won't start on Ubuntu 22.04 or Debian 12. The AppImage's appeal is exactly older distros.
  - change: Alpha: state the floor on the site and in the notes ("Ubuntu 24.04 or newer, or equivalent"). Later: build in an Ubuntu 22.04 container (distrobox/docker; mind the C: disk rule: one target dir, CARGO_TARGET_DIR inside the repo).
- **AI flavour packaging: kalem-mcp next to kalem (Cargo.toml [[bin]] kalem-mcp; src-tauri/nsis/ai-hooks.nsh)**: Windows installs to a fixed folder, so the kalem-mcp path an AI app is given stays valid.
  - mac: Inside Kalem.app/Contents/MacOS/kalem-mcp it is stable once in /Applications. When launched quarantined from Downloads, App Translocation runs it from a random read-only path, and a path handed out then breaks.
  - linux: Fine for the deb (/usr/bin/kalem-mcp). For the AppImage, kalem-mcp lives under /tmp/.mount_* only while the app runs, so no stable path exists.
  - change: Ship the Linux AI flavour as deb only (build-linux.sh skips the AppImage for ai; the ARTIFACTS linux entry for ai uses the deb under linux-x86_64-deb). Add a notes and site line for mac: 'move Kalem to Applications before connecting an AI app'. The app's own handling of translocation is app-area.
- **macOS minimumSystemVersion vs the frontend's JS needs (verify skill :251: pdf.js 6 needs Map.prototype.getOrInsertComputed, Math.sumPrecise, Uint8Array.prototype.toBase64, Promise.try)**: The webview is evergreen (WebView2) or a recent WebKitGTK (2.52).
  - mac: WKWebView is the system WebKit, tied to the installed Safari. Older macOS / Safari versions may lack these APIs, which would break the Research PDF viewer. Tauri's default minimumSystemVersion is 10.13.
  - linux: Distro WebKitGTK versions vary. Same risk on older distros (overlaps the glibc floor).
  - change: In tauri.macos.conf.json set minimumSystemVersion to the oldest macOS whose Safari has all four (verify with a probe page on the Mac; I haven't confirmed the exact versions). Or load pdf.js's legacy build when a feature check fails. Record the floor in the site copy.
- **../kalem-site/site.config.json:4-6, ../kalem-site/build.mjs:21-24 (dl.plain/dl.ai), :130 (JSON-LD operatingSystem 'Windows 10, Windows 11')**: Two downloads, both Windows setups.
  - mac: Needs links to kalem_<v>_universal.dmg and kalem-ai_<v>_universal.dmg.
  - linux: Needs links to kalem_<v>_amd64.deb, kalem_<v>_amd64.AppImage and kalem-ai_<v>_amd64.deb.
  - change: Make site.config `files`: { windows: {plain, ai}, macos: {plain, ai}, linux: {deb, appimage, aiDeb} }, using the same names as release.ts ARTIFACTS. Template placeholders {{dl.<os>.<kind>}}. A small inline script picks the primary button by navigator.userAgentData?.platform / UA, and an 'Other platforms' line lists the rest (no-JS: all listed). Make operatingSystem list what ships. Add `bun build.mjs --release <out>/<v>`, which fails if a linked file name isn't in that release's SHA256SUMS. Change the site only when the files are uploaded, so no link 404s.
- **../kalem-site/src/i18n/en.json:16-18 (cta 'Download for Windows', cta_note 'Windows 10 and 11 · 17 MB', later 'Linux and macOS builds are planned.'), :70-71 (withai_note), :83-88 (warn_q/a SmartScreen, platforms_q/a); same keys in id.json**: Windows-only copy.
  - mac: Needs cta_mac and a size note, and a Gatekeeper FAQ: unsigned/ad-hoc → on macOS 15+ the user opens System Settings › Privacy & Security › Open Anyway; the old right-click › Open bypass is gone.
  - linux: Needs cta_linux (deb vs AppImage: which one) and the glibc/distro floor.
  - change: Add keys hero.cta_mac, hero.cta_linux, hero.cta_note_mac, hero.cta_note_linux, ai.withai_note_mac, ai.withai_note_linux, faq.mac_warn_q/a and faq.linux_which_q/a in BOTH en.json and id.json (build.mjs stops on a missing key). Rewrite platforms_a, and drop hero.later once both ship. Sizes come from RELEASE.txt, not guesses.
- **docs/release/notes-template.md (whole file: setup.exe names, SmartScreen, Get-FileHash/certutil, 'Settings › Apps')**: Windows-only release notes.
  - mac: Needs a 'Which file' line for the .dmg per edition, the Gatekeeper 'Open Anyway' steps, `shasum -a 256 <file>`, and 'drag to Applications; replacing switches edition' (same bundle id).
  - linux: Needs deb vs AppImage per edition (AI: deb only), `sha256sum -c SHA256SUMS --ignore-missing`, `sudo apt install ./kalem_<v>_amd64.deb`, chmod +x for the AppImage, and the distro floor.
  - change: Add a '## macOS' and a '## Linux' section in both languages, each with Which file / first open / check your download. Keep {version} placeholders. Have release.ts drop the sections of platforms not in --platforms (marker comments <!-- platform:darwin --> … <!-- /platform -->).
- **SPEC.md:162-163 (signing: 'macOS: unsigned at first (users right-click › Open)'; 'The M10 updater is Windows-only for now')**: The pre-Sequoia Gatekeeper bypass, and an unsigned mac app that runs.
  - mac: On macOS 15+ the Control-click › Open bypass was removed (System Settings › Privacy & Security › Open Anyway). Unsigned arm64 bundles from the web report 'damaged', so ad-hoc signing (signingIdentity "-") is the minimum.
  - linux: Line 163 is fine. Add the glibc floor, and that the AI flavour is deb-only.
  - change: Edit the macOS bullet: ad-hoc signed alpha; Open Anyway in Privacy & Security on 15+; notarisation later with the $99 membership. Add the per-platform artifact list (dmg + app.tar.gz; deb + AppImage) and where signing happens (WSL only; the Mac never holds the key).
- **docs/ARCHITECTURE.md §11 :487-556 ('One-time setup (WSL2)', 'Windows .exe (primary target)', 'Linux dev loop'), :2196 ('Linux and macOS updaters' deferred), §14**: Windows is the only build target.
  - mac: Needs a '### macOS build (on a Mac)' section: prerequisites, build-mac.sh, the flavours-darwin layout, BUILD.txt, the transfer to WSL, ad-hoc signing, the dmg CI=true note.
  - linux: Needs a '### Linux packages (WSL)' section: build-linux.sh, APPIMAGE_EXTRACT_AND_RUN, the glibc floor, tauri-driver setup for the smoke.
  - change: Add both subsections after 'Windows .exe'. Add a §14 decision row: the artifact names and manifest keys (the ARTIFACTS table), universal mac, AI-on-Linux deb only, signing only on WSL, and that a release lists its platforms in RELEASE.txt. §14 overrides the rest, so this is where the contract lives. Update the §3 repository layout (:105) with the new scripts.
- **.claude/skills/kalem-verify/SKILL.md:3 (description), §3 :306 (real app on Windows only), §4 :404-412 ('No WebDriver automation… tauri-driver/WebKitWebDriver aren't installed')**: The real-app verification path is Windows; Linux is by eye.
  - mac: Needs a '§3c macOS' block: check-mac.sh, build-mac.sh, the manual checklist (docs/smoke-mac.md), and what counts as evidence (screenshots from the user, BUILD.txt).
  - linux: Needs a '§3b Linux release app': build-linux.sh, run-linux.sh, run-smoke-linux.sh with tauri-driver. Once installed, update §4's 'not installed' line and the sudo prerequisites.
  - change: Extend the description to name macOS and Linux. Add the two sections. In §1, say which steps cover darwin (cargo tree targets) and that Linux/mac release builds are outside check-m1. Add the CLAUDE.md disk note: a third target dir means checking KALEM_MAX_TARGET_GB.

### later (4)
- **scripts/check-m1.sh:495-538 (full run: build-win, exe + setup exist, bundle, no-AI gate, xbuild-spike), :143-147 files_id; scripts/disk-guard.sh (KALEM_MAX_TARGET_GB 15)**: The only release build in the gate is Windows.
  - mac: Can't be in the WSL gate; it goes in check-mac.sh.
  - linux: A Linux release build (LTO, codegen-units=1) is another ~10-15 min and another multi-GB target/release. With three target dirs, the 15 GB cleanup threshold will fire often and force full rebuilds.
  - change: Keep the Linux build out of check-m1 for now: run build-linux.sh plus `check-noai --platform linux` from release.ts. If it joins later: a `build-linux` step (deb only, --bundles deb) and a `no-AI gate (linux)` step after build-win, a files_id entry for flavours-linux, and KALEM_MAX_TARGET_GB raised after checking free space on C:.
- **e2e/real (no macOS path); .claude/skills/kalem-verify/SKILL.md §3 (:306)**: A scripted real-app smoke exists for every shipped platform.
  - mac: No free automation for WKWebView in an app. Options: (a) a written manual checklist, docs/smoke-mac.md, run by the user on the Mac: open, type, file on disk, compile, import, Glass/vibrancy, AI keychain via `security find-generic-password`, kalem-mcp over stdio from Terminal; (b) CrabNebula's commercial macOS WebDriver (needs their plugin and an API key; I haven't verified the current terms); (c) Safari › Develop for inspecting debug builds by hand.
  - linux: Covered by the tauri-driver finding.
  - change: For the first mac draft: write docs/smoke-mac.md as a numbered checklist that mirrors smoke.mjs's step titles, each MANUAL with what to look at. Have the report use MANUAL-PENDING / PASS (by eye). Revisit automation after the Linux WebDriver smoke exists: its adapter could target another driver.
- **e2e/real/update-smoke.sh:244-328 + update-smoke.mjs (NSIS passive install, Windows 7-Zip extract, CDP relaunch on :9333)**: Windows-only end-to-end update test.
  - mac: Not automatable now: no CDP or WebDriver. Manual: install N, serve N+1's manifest on 127.0.0.1 with the test overlay, check that Kalem.app is replaced and relaunches.
  - linux: Possible later with tauri-driver: AppImage replace-in-place (simplest: no root) and deb via pkexec (needs a polkit agent, so manual).
  - change: Defer until the app enables updates on these platforms. Then add --platform linux to update-smoke.sh: an AppImage built with --overlay test, served by update-server.mjs (already plain Node), and checked by file hash + relaunch through tauri-driver. Note that tauri.update-test.conf.json's additionalBrowserArgs is WebView2-only and ignored elsewhere.
- **Linux deb version field (bundler output for 0.1.0-alpha.1); deb Package name shared by both flavours**: Semver prerelease strings carry over everywhere.
  - mac: n/a
  - linux: If the deb Version is written as 0.1.0-alpha.1, dpkg reads 'alpha.1' as the Debian revision and sorts 0.1.0-alpha.1 above 0.1.0. apt/dpkg would then call the final release a downgrade; the in-app updater still works (dpkg -i allows it with a warning). Both flavours are package `kalem` (productName), so installing one replaces the other, the same as on Windows.
  - change: After the first build, check `dpkg-deb -f … Version` and `dpkg --compare-versions 0.1.0-alpha.1 lt 0.1.0`. If wrong, write ~ for the prerelease dash in the deb only, e.g. by repacking (dpkg-deb -R / -b) in build-linux.sh. Document the shared package name in the notes.

## tooling

This covers Rust and platform code only, read-only. Nothing was built or edited. Rust already compiles and its tests already run on Linux with and without `--features ai`, so the gaps are about behaviour and packaging, not compile errors. Every `cfg(windows)` site I checked (window.rs, ai/mod.rs `SystemBrowser`, history.rs registry, fs.rs `is_busy`/`sync_dir`, `compile_reveal`, `ai_mcp_info`) already has a mac or Linux branch or a harmless no-op.

**Already done:**
- **Keyring:** `keyring = "=4.2.0"` takes the default `v1` feature. That already turns on `apple-native-keyring-store/keychain` on macOS and `zbus-secret-service-keyring-store` (rust crypto, zbus async-io) on Linux, and both are in Cargo.lock. No Cargo change is needed.
- **TLS and proxy:** `rustls-platform-verifier` and `system-configuration` are in the lockfile.
- **File watcher:** notify brings in FSEvents and inotify.
- **History store:** `core.precomposeUnicode` is set and `naming::unique_name` folds case and NFC.
- **Asset URLs:** they go through `convertFileSrc`, and `app_origin` already allows `tauri://localhost`.
- **Icons:** `icon.icns` and the PNGs are already listed.

**The real blockers:**
1. **Updater:** it is Windows-only in four places: `TARGET` is fixed to `windows-x86_64-nsis`, `disabled_here` turns updates off on any other OS, a successful install never restarts off Windows, and the 64 MiB download cap is too small for an AppImage.
2. **Config files:** there is no `tauri.macos.conf.json` or `tauri.linux.conf.json`, and the base `bundle.targets` is `["nsis"]` only.
3. **Sync-folder detection:** it knows only Dropbox, Syncthing and OneDrive (Windows registry). On a Mac, a project in iCloud Drive or `~/Library/CloudStorage` would keep its history `.git` inside a synced folder.
4. **kalem-mcp on Linux:** inside an AppImage, its path is a temporary mount that disappears when Kalem exits, so the Claude Desktop/Code snippet points nowhere.
5. **Watcher on macOS:** FSEvents reports real paths, and `watch::is_ignored` drops every event when the opened root's spelling differs from that (temp dirs under `/var`, symlinks, other letter case). The macOS test suite will hit this.

**Smaller items:**
- Glass needs `macos-private-api`.
- Case folding is Windows-only, but APFS is case-insensitive too.
- MCP snippet quoting and the config-file hint should differ per OS.
- Linux `xdg-open` inherits the AppImage's environment.
- Linux reveal opens the folder without selecting the file.
- The Code font list has no Mac fonts.
- A `.scriv` package is hard to pick on a Mac with Scrivener installed.
- Profiles' webview data folder is ignored on macOS.
- Polling every `/mnt/` folder is a WSL guess.

Some points are from memory or library docs and need checking on a real Mac. Each finding below says which.

### must (9)
- **src-tauri/src/core/update.rs:28 (TARGET) + src-tauri/src/update_source.rs:42 (.target(TARGET))**: Every OS looks up the manifest key `windows-x86_64-nsis` (the plugin's own os-arch-installer search is bypassed).
  - mac: Must look up `darwin-aarch64` / `darwin-x86_64` (or `-app` suffixed). For a universal .app, both keys point at the same .app.tar.gz.
  - linux: `linux-x86_64-appimage` (AppImage). Also `linux-x86_64-deb`: plugin 2.13.3 has install_deb via pkexec/dpkg, but a deb install is better left to the package manager and disabled.
  - change: Make TARGET cfg-dependent: `#[cfg(windows)] "windows-x86_64-nsis"`, `#[cfg(all(target_os="macos",target_arch="aarch64"))] "darwin-aarch64-app"`, `#[cfg(all(target_os="macos",target_arch="x86_64"))] "darwin-x86_64-app"`, `#[cfg(target_os="linux")] "linux-x86_64-appimage"`. scripts/release.ts:81 `platforms` gains those keys. tests/update_plugin.rs keeps using TARGET, so it follows automatically.
- **src-tauri/src/core/update.rs:299-318 (disabled_reason / disabled_here passes cfg!(windows))**: Updates exist only on Windows; anything else is UpdateDisabled::Platform.
  - mac: Enable updates. Disable them (new reason, e.g. `NotInstalled`) when current_exe is under `/Volumes/` (running from the DMG) or contains `/AppTranslocation/` (quarantined, not moved to /Applications): the in-place .app swap would fail or update a temporary copy.
  - linux: Enable only when running as an AppImage (`std::env::var_os("APPIMAGE").is_some()`). A deb/rpm install keeps Platform (updates come from the package).
  - change: Replace the `windows: bool` input with a small `Installed { Windows, MacApp, MacNotInstalled, AppImage, Other }` fact computed in disabled_here() with cfg + env/exe checks. Keep disabled_reason pure and table-tested as now. Add the new UpdateDisabled variant to the TS types and the i18n text (frontend).
- **src-tauri/src/commands/update.rs:141 (InstallOutcome::Started arm) + src-tauri/src/update_source.rs:53-61 (on_before_exit)**: `Update::install` never returns on success because the NSIS installer exits the process ("Windows exits inside install; not reached there").
  - mac: Plugin 2.13.3 swaps the .app bundle in place and returns Ok. on_before_exit does not run and nothing exits, so the project is closed and the window is left with state Installing.
  - linux: The AppImage is rewritten in place and the call returns Ok. Same dead state.
  - change: In the `Started` arm, `#[cfg(not(windows))] app.restart();` (or `request_restart()`). Tauri's restart resolves the binary via tauri-utils' current_exe, which honours $APPIMAGE (verify), so it relaunches the new AppImage, not the dead /tmp/.mount path. Before restarting, set EXITING (or call cleanup_before_exit) so the one-shot reopen works as on Windows.
- **src-tauri/src/core/update.rs:34 (DOWNLOAD_CAP = 64 MiB)**: An update is a ~17 MB NSIS setup.
  - mac: An aarch64 .app.tar.gz is ~10–20 MB (universal ~2×): fits.
  - linux: A Tauri AppImage bundles WebKitGTK/GTK and is typically 70–100+ MB, so every Linux update would be refused as `download`.
  - change: Make the cap per OS: `#[cfg(target_os="linux")] pub const DOWNLOAD_CAP: u64 = 192 * 1024 * 1024;` and keep 64 MiB elsewhere. Have release.ts assert the artifact size is under the cap.
- **src-tauri/src/core/update.rs:122 (setup_prefix) / :350-355 (name_ok) + the minisign trusted comment `file:` check**: The download's file name is `kalem_…` / `kalem-ai_…` (NSIS setups renamed by release.ts). bundle.createUpdaterArtifacts must stay false (check-update-config.ts:7).
  - mac: Tauri's own artifact is `Kalem.app.tar.gz`. release.ts must tar the signed and notarized (stapled) `Kalem.app` itself as `kalem[-ai]_<v>_<arch>.app.tar.gz` (`COPYFILE_DISABLE=1 tar -C bundle/macos -czf … Kalem.app`, so symlinks and exec bits survive) and sign it with the same trusted comment, because requireSignedVersion needs the version in it.
  - linux: Rename the AppImage to `kalem[-ai]_<v>_amd64.AppImage` and sign it the same way (the plugin accepts a raw AppImage or .AppImage.tar.gz).
  - change: No Rust change if the release names keep the prefix. Document the per-OS artifact names next to setup_prefix, and keep createUpdaterArtifacts false in the mac/linux config files too, so check-update-config.ts's rule holds for every platform file.
- **src-tauri/tauri.conf.json:32-34 (bundle.targets ["nsis"]), :22 (decorations false), :38-44; no tauri.macos.conf.json / tauri.linux.conf.json exist**: The only bundle is NSIS; a frameless window with the app drawing Windows-style caption buttons.
  - mac: Add src-tauri/tauri.macos.conf.json (auto-merged by RFC 7396; arrays are replaced whole, so repeat the full `main` window entry like tauri.update-test.conf.json does): `{"bundle":{"targets":["app","dmg"],"category":"Productivity","copyright":"…","macOS":{"minimumSystemVersion":"13.0","hardenedRuntime":true,"signingIdentity":null,"dmg":{}}},"app":{"macOSPrivateApi":true,"windows":[{…main as base…,"decorations":true,"titleBarStyle":"Overlay","hiddenTitle":true,"trafficLightPosition":{"x":14,"y":18}}]}}`. 13.0 because the UI uses color-mix() in 68 files (Safari 16.2+) and WKWebView follows the system Safari. With decorations:false a Mac window has no traffic lights or native rounded corners/shadow (the frontend must hide its own caption buttons on mac). Signing: APPLE_SIGNING_IDENTITY / notarization env (APPLE_ID, APPLE_PASSWORD, APPLE_TEAM_ID) at build time, never in the file. icon.icns is already listed.
  - linux: Add src-tauri/tauri.linux.conf.json: `{"bundle":{"targets":["appimage","deb"],"category":"Office","linux":{"appimage":{"bundleMediaFramework":false},"deb":{"section":"editors"}}}}`. The PNG icons already listed are enough. decorations:false stays (GTK frameless works; resize permission already granted).
  - change: Create the two files as above. Extend scripts/check-update-config.ts so it also loads them and keeps the same updater and window invariants (pubkey/endpoints untouched; no remote-debugging args). Also set `bundle.publisher`/`copyright`/`shortDescription` in the base config: they feed Info.plist and the .desktop/deb control file.
- **src-tauri/src/core/project/syncroot.rs:17 (MARKERS) + src-tauri/src/commands/history.rs:88-104 (onedrive_registry_roots: empty off Windows)**: Sync folders are Dropbox/Syncthing (marker files) or OneDrive (Windows env vars + registry). Everything else keeps History's .git inside the project.
  - mac: iCloud Drive (`~/Library/Mobile Documents/com~apple~CloudDocs`, and ~/Desktop + ~/Documents when "Desktop & Documents Folders" is on, often the default) and File Provider clouds under `~/Library/CloudStorage/` (OneDrive-*, Dropbox, GoogleDrive-*, Box) are not detected. A project there syncs its .git store between Macs (corruption risk) and its conflict copies are not looked for.
  - linux: Nextcloud/ownCloud (`.sync_*.db`, `.owncloudsync.log` in the root), pCloud, Insync are not detected. Dropbox and Syncthing markers already work.
  - change: In history.rs, give onedrive_registry_roots a `#[cfg(target_os="macos")]` branch returning the dirs under `~/Library/CloudStorage/*` plus `~/Library/Mobile Documents` (feeds set_registry_roots unchanged). Also check the project folder with NSURL `NSURLIsUbiquitousItemKey` via objc2-foundation (already in the lockfile on mac) to catch iCloud Desktop & Documents. In syncroot add prefix markers for Linux (`.sync_` + `.db`, `.owncloudsync.log`). Rename `registry_roots` to `os_sync_roots`.
- **src-tauri/src/core/watch.rs:85-87 (is_ignored: `path.strip_prefix(root)` else ignored) + src-tauri/src/core/fs.rs:258-283 (watch_std)**: The watcher reports paths with the same spelling as the root Kalem opened (true for ReadDirectoryChangesW/inotify, which echo the watched path).
  - mac: FSEvents reports canonical real paths (`/private/var/…` for `/var/…`, symlinks resolved, on-disk letter case). When the root was opened through a symlink or another spelling, strip_prefix fails and every external change is silently ignored. tempfile dirs on mac are under /var/folders, so watcher tests fail.
  - linux: Fine (inotify echoes the watched path).
  - change: Canonicalise the root once when a project opens (`std::fs::canonicalize`, falling back to the given path) and use that for both watch() and is_ignored. Or, minimally in watch_std's handler: `#[cfg(target_os="macos")]` map each event path back by stripping `canonical(root)` and re-joining onto root before calling on_change.
- **src-tauri/src/commands/ai/mod.rs:463-484 (ai_mcp_info: current_exe().parent()/kalem-mcp) + Cargo.toml [[bin]] kalem-mcp**: kalem-mcp(.exe) sits next to the installed, stable kalem.exe path, and an AI app can start it from there.
  - mac: The bundler should place the second [[bin]] in Kalem.app/Contents/MacOS/kalem-mcp and sign it (verify in the built .app). Two failures to handle: (1) when Kalem runs translocated or from the DMG, the path (`…/AppTranslocation/…`, `/Volumes/…`) is temporary, so the snippet breaks later; (2) without Developer ID signing and notarization, Gatekeeper blocks kalem-mcp when Claude Desktop launches it.
  - linux: deb: /usr/bin/kalem-mcp works. AppImage: current_exe is `/tmp/.mount_XXXX/usr/bin/kalem`, a mount that vanishes when Kalem exits, so the snippet always points nowhere.
  - change: (1) Linux AppImage: under feature `ai`, in main.rs before `kalem_lib::run()`, dispatch `if args[1]=="--mcp" { return kalem_lib::mcp::run(rest) }`. In ai_mcp_info, when `$APPIMAGE` is set, emit `command: $APPIMAGE, args: ["--mcp", project]` (mcp_info::info gains a `pre_args: &[&str]`). On Windows main.rs stays GUI-subsystem, so kalem-mcp.exe remains there. (2) mac: in ai_mcp_info set a new `AiMcpInfo.unstable: bool` when the exe path contains `/AppTranslocation/` or starts with `/Volumes/`; the UI says "move Kalem to Applications first".

### should (7)
- **src-tauri/src/core/ai/mcp_info.rs:31-34 (claude_code snippet quoting) and AiMcpInfo (no config path)**: Double-quoted args (cmd/PowerShell style). The UI says only "paste into claude_desktop_config.json", with no location.
  - mac: In zsh/bash, double quotes still expand `$`, backticks and `!` (history expansion), so a project folder named e.g. `Hujan!` breaks the command. Claude Desktop's file is `~/Library/Application Support/Claude/claude_desktop_config.json`.
  - linux: Same quoting problem. There is no official Claude Desktop for Linux, so hide that snippet or label it unofficial (`~/.config/Claude/claude_desktop_config.json`).
  - change: `#[cfg(unix)]` quote with single quotes: `format!("'{}'", s.replace('\'', "'\\''"))`. Add `AiMcpInfo.desktop_config: Option<String>` filled per OS (Windows `%APPDATA%\Claude\claude_desktop_config.json`, macOS the path above, Linux None) and show it in Settings.
- **src-tauri/Cargo.toml:33 (tauri features = []) + src-tauri/src/lib.rs:97-105 (transparent(true) only #[cfg(windows)]) + src-tauri/src/commands/window.rs:17-19,123-128**: Glass = Mica/Acrylic behind a transparent WebView2. Only Windows creates the window transparent.
  - mac: apply_vibrancy (NSVisualEffectMaterial::Sidebar) only shows through a transparent window and a WKWebView that doesn't draw its background. That needs tauri feature `macos-private-api` + `app.macOSPrivateApi: true` + `transparent(true)`. Without it, Glass reports `vibrancy` applied but looks solid. Private API rules out the Mac App Store, which is fine for direct download.
  - linux: Os::Other already refuses with `unsupported` and the solid fallback; no change.
  - change: Cargo.toml: `tauri = { version = "=2.12.5", features = ["macos-private-api"] }` (no effect off macOS). lib.rs: `#[cfg(any(windows, target_os = "macos"))] { window = window.transparent(true); }`. macOSPrivateApi goes in tauri.macos.conf.json (see the config finding).
- **src-tauri/src/core/project/research.rs:602 (starts_with_folded(..., cfg!(windows))) + src-tauri/src/core/git.rs:902-911 (norm_path lowercases only on Windows)**: Only Windows has a case-insensitive file system.
  - mac: APFS/HFS+ are case-insensitive by default. A hand-made `Research` folder is reported as `Research`, so research_changes misses it. norm_path treats `/Users/x/novel` vs `/Users/x/Novel` as different folders, so device_dir forks a second history store.
  - linux: Case-sensitive; current behaviour is right.
  - change: Use `cfg!(any(windows, target_os = "macos"))` at both sites. In norm_path also apply `.nfc()` on macOS (names can come back NFD from HFS+ / Finder).
- **src-tauri/src/commands/ai/mod.rs:63-78 (SystemBrowser: xdg-open) + src-tauri/src/commands/compile.rs:84-96 (reveal)**: A spawned helper inherits a clean environment. Revealing on Linux = opening the parent folder.
  - mac: `open` / `open -R` are right. Children are never waited on, which leaves a zombie per call until exit (harmless).
  - linux: (1) Inside an AppImage the AppRun sets LD_LIBRARY_PATH, GDK_PIXBUF_MODULE_FILE, GIO_MODULE_DIR, GTK_PATH, GSETTINGS_SCHEMA_DIR and so on. xdg-open passes them to the browser or file manager, which then crashes or misrenders (known Tauri AppImage issue), so the OAuth sign-in and Show in folder can fail. (2) xdg-open on the parent doesn't select the file.
  - change: Add a small `core::os::spawn_detached(cmd)`: on Linux with $APPIMAGE set, `env_remove` those variables (and restore any `APPIMAGE_ORIGINAL_*` if present); spawn a thread to `wait()` the child. For Linux reveal, try D-Bus `org.freedesktop.FileManager1.ShowItems([file://…], "")` via zbus (already in the Linux graph through single-instance/secret-service) and fall back to xdg-open on the parent.
- **src-tauri/src/core/ai/secrets.rs:49-53,99-137 (KeyringStore; keychain_err → Error::Io)**: An OS keychain is always present and silent (Windows Credential Manager).
  - mac: The backend is already compiled (keyring v1 → apple-native-keyring-store/keychain, login keychain). Keychain item access is tied to the code signature: an ad-hoc or unsigned build asks for a "Kalem wants to use…" password prompt after every update. A Developer ID–signed app with the same Team ID keeps access.
  - linux: The backend is already compiled (zbus Secret Service, rust crypto, no OpenSSL). With no Secret Service running (minimal WMs, some KDE setups without KWallet's Secret Service API) Entry::new fails with NoDefaultStore, which surfaces as a generic io error.
  - change: Map `keyring::Error::NoDefaultStore` / `PlatformFailure` to a distinct error (e.g. `Error::Unavailable("keychain")`), so the AI settings can say "install or unlock gnome-keyring/KWallet". No Cargo change for backends. Make mac release builds Developer-ID signed (also needed for notarization).
- **src-tauri/src/lib.rs:25-35 (single-instance), :24-115 (no menu set; window created in setup); Tauri's default macOS menu**: Windows behaviour: no app menu; closing the window quits; keyboard shortcuts are handled by the page.
  - mac: Tauri 2 installs its default macOS menu (enable_macos_default_menu), so Cmd+C/V/X/A work. But its native Undo/Redo items may compete with the editor's own undo (verify Cmd+Z / Shift+Cmd+Z in the editor on a Mac). There is no Settings… (Cmd+,) or About. Closing the last window quits, which is un-Mac-like for a writing app (optional).
  - linux: No change (no global menu).
  - change: Add `#[cfg(target_os = "macos")] builder = builder.menu(|app| …)` with App (About, Settings… Cmd+, emitting an event, Hide, Quit) and Edit (predefined Cut/Copy/Paste/Select All; leave out native Undo/Redo, or route them to the page) and Window menus. Later: handle `RunEvent::Reopen` to re-show the main window.
- **src-tauri/src/core/import/scrivener.rs:49-66 (find_scrivx expects a folder) + src-tauri/src/commands/import.rs:21-24**: The `.scriv` project is an ordinary folder chosen with a directory picker.
  - mac: With Scrivener installed, `.scriv` is a registered package. NSOpenPanel in directory mode shows it as a file, and it can't be chosen or entered, so Mac users can't pick their project.
  - linux: No change (plain folder).
  - change: Accept a file source too: in find_scrivx, if `source` is a file ending in `.scrivx` use it (and its parent as the project); if it is a `.scriv` path, keep the current logic. The frontend then opens the dialog on macOS with `directory: false, filters: [{extensions: ['scriv','scrivx']}]` (frontend area).

### later (6)
- **src-tauri/src/core/export/pdf/mod.rs:49-56 (MONO list for code in PDFs)**: Code fonts are the Windows ones (Cascadia Mono, Consolas) with DejaVu/Liberation for Linux, and Courier New as last system pick.
  - mac: Neither Cascadia nor Consolas is installed. It falls to Courier New (in /System/Library/Fonts/Supplemental), which looks dated next to Menlo/Monaco.
  - linux: DejaVu Sans Mono / Liberation Mono usually present; Noto Sans Mono is common on newer distros.
  - change: Insert `"Menlo", "Monaco"` and `"Noto Sans Mono"` before `"Courier New"` (the array grows to 9). fonts_list (commands/fonts.rs) and typst_kit::fonts::system() need no change: fontdb scans /System/Library/Fonts, /Library/Fonts and ~/Library/Fonts on mac and reads fontconfig on Linux, and `.SF…` hidden families are already filtered.
- **src-tauri/src/commands/window.rs:168-199 (transparency_on: true off Windows)**: Only Windows has a "transparency effects" switch.
  - mac: System Settings › Accessibility › Display › Reduce transparency should refuse Glass (`transparency_off`), as on Windows.
  - linux: n/a (Glass unsupported).
  - change: `#[cfg(target_os = "macos")]` read `NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceTransparency` via objc2-app-kit (already in the lockfile on mac) and return its negation.
- **src-tauri/src/lib.rs:91-95 (profile webview data_directory)**: A KALEM_PROFILE copy gets its own webview data via data_directory (WebView2 user data folder).
  - mac: wry ignores data_directory on WKWebView (it needs data_store_identifier, macOS 14+). A dev or smoke profile would share localStorage/IndexedDB with the installed Kalem (verify).
  - linux: WebKitGTK honours it; fine.
  - change: `#[cfg(target_os = "macos")]` set `data_store_identifier` from a hash of the profile name (16 bytes) on macOS 14+, and log that profiles share webview data on older macOS. Dev-only, so later.
- **src-tauri/src/core/fs.rs:269-270 (`cfg!(target_os="linux") && root.starts_with("/mnt/")` → PollWatcher)**: Linux = WSL, and /mnt/ = drvfs/9p where inotify is silent.
  - mac: Network volumes (/Volumes/ SMB/AFP) don't report remote changes via FSEvents.
  - linux: On native Linux, /mnt/ is often a normal ext4/btrfs disk where inotify works; 1 s polling of a large project wastes CPU. NFS/CIFS mounts elsewhere do need polling.
  - change: Decide by file-system type, not path. On Linux use `statfs` f_type (v9fs 0x01021997, cifs 0xFF534D42, smb2 0xFE534D42, nfs 0x6969, fuse 0x65735546). On mac use `statfs` f_fstypename `smbfs`/`afpfs`/`nfs`/`webdav`, or the WSL check `/proc/sys/kernel/osrelease` contains `microsoft` + /mnt/. Poll only then.
- **src-tauri/src/lib.rs:66-80 + src-tauri/src/core/update.rs:790-815 (prune_temp of `<app>-*-updater-*` in %TEMP%)**: Plugin 2.13.3's Windows make_temp_dir naming; its leftover folders exist only there.
  - mac: The .app swap uses its own temp dir and cleans up; nothing matches. Harmless scan of $TMPDIR at each launch.
  - linux: Same (AppImage install uses a temp next to the file or in /tmp).
  - change: Wrap the setup-time prune in `#[cfg(windows)]` to skip a useless temp-dir scan; no behaviour change.
- **src-tauri/tauri.update-test.conf.json:15 (additionalBrowserArgs --remote-debugging-port=9333 …ms* flags) + tauri.update-test-ai.conf.json**: The real update smoke drives WebView2 over CDP.
  - mac: WKWebView ignores additionalBrowserArgs and has no CDP, so the update smoke needs another driver (e.g. checks only through the IPC log or the Rust mock-runtime test tests/update_plugin.rs).
  - linux: WebKitGTK ignores them too (WebDriver via tauri-driver/WebKitWebDriver is possible).
  - change: Keep the overlays Windows-only. For mac/Linux, extend tests/update_plugin.rs (already OS-neutral on Tauri's mock runtime) with the per-OS TARGET and the restart-after-install path. Add a manual checklist step for the real .app swap / AppImage rewrite until a driver exists.
