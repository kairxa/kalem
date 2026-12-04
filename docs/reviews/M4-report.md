# M4 report: Codex, auto-linking, templates, name generator v1

Integration and review-fix round, 2026-10-22. The gates and the smoke results below were run
after every fix in this report was in place.

- `scripts/check-m1.sh` (full): **RESULT: PASS**, 15/15 steps. cargo test 368 passed;
  Vitest 927 passed in 60 files; Playwright chromium + review 503 passed (the 5
  `e2e/meta/guard.spec.ts` ✘ lines are its expected failures); perf passed; build-win,
  exe + setup and xbuild-spike passed.
- Real app: `e2e/real/run-smoke.sh --launch`, which runs `scripts/run-win.sh release --cdp`
  with `KALEM_CHECKPOINT_IDLE_SECS=3`. **RESULT: PASS (38/38 steps)**. The app was closed by
  the smoke's last step, and `scripts/run-win.sh --stop` confirmed it.

## DoD table (ARCHITECTURE §12, "M4: definition of done")

| # | Item | Status | Evidence |
|---|---|---|---|
| 1 | Entry files: first use, golden, create cases, lenient reading | PASS | Rust `core/tests/codex.rs` `contract_create_cases` / `contract_read_cases` / `contract_list_patterns_and_trash`; the mock Vitest `mock-codex.test.ts` runs the same `codex.json`. New case: `template: ""` gives a blank entry. |
| 2 | Entries are docs, handled safely | PASS | `codex.rs`: `trash_and_restore_an_entry`, `entries_are_adopted_like_scenes`, `a_sync_copy_of_an_entry_is_never_an_entry`, `a_scripted_sequence_never_writes_a_folder_file_under_codex`, `search_and_collections_skip_entries`, `writing_an_entry_is_not_writing_the_book`; `safety.rs`. Smoke step "M4 #2". |
| 3 | One-line edits | PASS | `codex.json` set cases, `an_entry_field_is_one_line`; Playwright `codex.spec.ts` reads the mock disk after each edit and finds one changed line. |
| 4 | Watcher: CODEX_CHANGED, no tree_changed, none for our own codex writes | PASS | `tests/watch.rs`; `codex.spec.ts` "an alias added on disk…". The rule is now "any change but a codex command" (see fix 3). |
| 5 | EXIT: mentions.json in Rust and JS | PASS | `core/tests/mentions.rs`, `src/lib/codex/matcher.test.ts`, mock `codex_patterns` in `mock-codex.test.ts`. |
| 6 | Mentions index, MENTIONS_UPDATED, smart filter, scale | PASS | `contract_sequence` (now per event, plus CODEX_CHANGED), `contract_mentions_cases`, `collections.json` › mentions; `scale.rs` (min of 3 runs, budgets 200 / 50 ms). |
| 7 | Mentions are derived, never written | PASS | `mentions.spec.ts` "derived, never written". Entries are now created and renamed through the UI and the desk is scrolled for real; only the typed scene changes, with no `doc_set_meta`. |
| 8 | Marks | PASS | `codex.test.ts` (a real EditorView against `mentions.json`); `mentions.spec.ts` "marks". |
| 9 | imeSafeDecorations + the composition Vitest with codex on | PASS (auto part) | `src/lib/editor/ime.test.ts` and `codex.test.ts`. The CDP IME test and the IME checklist stay deferred (§14 #7). |
| 10 | Speed | PASS / MANUAL-PENDING | Perf: write p95 9.0 / 8.6 ms, focus 6.4 / 6.6 ms (book / spaced), switching to the scene p95 30 ms. Real WebView2 60 KB with mentions: p95 12.0 ms (budget < 33). WebKitGTK is judged by hand and still pending. |
| 11 | Hover card | PASS | `mentions.spec.ts` "the hover card"; it now also hides on typing and on a caret move. |
| 12 | Margin card | PASS | `mentions.spec.ts` "the margin card". The floor, the per-frame probe with Details unfolded, the scene switch and the meter lift are now asserted without conditions. |
| 13 | Motion | PASS | `visual.spec.ts` › motion: `codex-card.png` (fade ≤ 200 ms), `codex-card-move.png` (`top` ≤ 300 ms), reduced motion. The limits are now checked per animation. |
| 14 | Contents Codex section, spine-codex, lantern-mark rules | PASS | `codex.spec.ts` "Contents › Codex and the spine", `spine.spec.ts`, `spine.test.ts`. |
| 15 | Entry desk | PASS | `codex.spec.ts` "the Entry desk"; review fixes below (fields, aliases, narrow width). |
| 16 | EXIT: Ctrl+Shift+E create entry | PASS | `codex.spec.ts` exit test (marks within 300 ms of Enter; the double-click is now a real one); Rust `create_entry_links_at_once_and_writes_no_scene`; smoke "M4 #16": file plus 2 marks 115 ms after Enter. |
| 17 | Template rules | PASS | `codex.json` templates cases in Rust and in the mock. |
| 18 | Template picker | PASS | `templates.spec.ts`. In pick mode, "No template" now comes first. |
| 19 | Dataset | PASS (one deviation) | New Rust tests on the embedded bytes: `the_dataset_has_every_culture_at_its_minimum_size` (< 2 MB, the 9 cultures, the minimums, open licences) and `japanese_is_hepburn_with_macrons` (the checked list, no `ou`/`uu`/`oo` outside `LONG_VOWEL_EXCEPTIONS` = [Inoue]). `docs/NAMES-SOURCES.md` written this round. `tools/names/README.md` gives the one rebuild command. The file is 240 KB. **Deviation:** Japanese given names carry their kana reading as the native form, not kanji (the source gives readings), so 優子, 翔太 and 雄一 are checked as ゆうこ, しょうた and ゆういち. |
| 20 | Generation (names.json + real-data checks) | PASS | `every_names_json_case_holds` and the new `real_generation_keeps_each_cultures_rules` (20 ja names with seed 1 have a macron and are distinct; zh, ko and ja put the family name first; jv and su give single names; es gives two different family names; an id and ja mix gives `id+ja`). Smoke "M4 #20": 6 of 20 with macrons. |
| 21 | Names view | PASS | `names.spec.ts`. Smoke "M4 #21": the shortlist file has two lines, which come back after a reopen. ★ is now `names_shortlist_toggle` (see fix 5). |
| 22 | A name becomes an entry | PASS | `names.spec.ts` "Satō Yūki → …"; `codex.json` `codex_from_name` cases. |
| 23 | Settings › About › Sources | PASS | `visual.spec.ts` `settings-about.png` and axe in both themes. |
| 24 | Smart editor Mentions filter | PASS | `collections.spec.ts`; `collections.json` › mentions in Rust and the mock. |
| 25 | en/id strings | PASS | i18n lint, `i18n.test.ts`. New keys: `codex.aliasBackspace`, `codex.fieldInFile`, `template.noneHint` (en + id). |
| 26 | axe on every new surface; keyboard | PASS | `visual.spec.ts` "accessibility (axe, M4)" in dark and light, plus per-spec axe. Fixed this round: in the light theme the hover card's kind header and codex-create's heading were 4.3:1 on `--bg-raise`. Tab now reaches the exact testids in Names. |
| 27 | Baselines and review shots | PASS | All 11 M4 baselines are present and pass. Review shots 44–54 and the strips `codex-card.png` and `codex-card-move.png` are in `test-results/design-review/`. No re-baseline was needed this round. |
| 28 | Gates + real smoke | PASS | check-m1 full PASS (including the `--fast` names dataset step); smoke 38/38. |
| 29 | Design review + dogfood | MANUAL-PENDING | `docs/reviews/M4-design-review.md` does not exist yet. Run `kalem-design-review` on the fresh shots. Dogfooding is the user's. |

## What was fixed (the 23 confirmed findings)

1. **Entry fields corrupted multi-line values on blur.** A field is now written only after the
   user types in it (a per-field `typed` set). Values an `<input>` can't hold (text with line
   breaks, maps, lists of maps or of comma-holding texts) are shown read-only in a textarea,
   with "edit it in the entry's file". Code: `components/codex/fields.ts` `entryFieldText`.
   Tests: `fields.test.ts` and `codex.spec.ts` "tabbing through fields writes nothing…".
2. **Field type coercion.** `entryFieldValue` keeps the stored type: a list stays a list (split
   on commas), a number stays a number, true/false stays a boolean, and other text stays text.
   Tests: same as fix 1 (`traits` and `boats` lines).
3. **CODEX_CHANGED was swallowed.** Rust's `seen` is now "the list the frontend has": only
   `codex_create`, `codex_from_name` and `codex_set` update it silently. Every other path
   (watcher, `node_*`, `doc_*`, `history_restore`, `conflict_resolve`, `replace_apply`, a
   rescan that came across a synced entry) announces a list that differs. The parameter was
   renamed `announce` in `core/project/{codex,mod,history}.rs`. The mock mirrors it
   (`codexSeen`, `CODEX_QUIET`). `codex.json` sequence steps gained `codex_changed`, and both
   implementations now assert it per event. Rust test: `an_entry_found_by_a_node_command_is_announced`.
   Mock: restore announces. Contract § Codex updated.
4. **dropGone closed open entries.** History restore and search Undo now run `codex.refresh()`
   and keep `binder.find(id) || codex.isEntry(id)`. Tests: `history.svelte.test.ts` (entry
   stays open, no `recovery_save`) and `codex.spec.ts` "Replace all + Undo keep an open entry
   open…".
5. **Shortlist lost updates.** New command `names_shortlist_toggle(name, on)`: a
   read-modify-write under the project lock that keeps every line that isn't a name byte for
   byte. `names_shortlist_set` also keeps such lines. The store queues toggles and takes the
   file's list from the reply. Tests: Rust `a_star_keeps_what_another_device_and_the_user_wrote`,
   mock Vitest, `names.svelte.test.ts`, `names.spec.ts` "★ keeps a star another device synced in".
6. **Orphaned entry never revived.** `codex.#setEntries` and `replace` call
   `editorSession.revive` for open entries. An identical CODEX_CHANGED list re-decorates
   nothing. Test: `codex.svelte.test.ts`.
7. **Alias stale base and race.** EntryFields keeps an optimistic local `aliases` list and
   serialises `codex_set` calls, each built on the previous list. Test: `codex.spec.ts`
   "alias edits on a slow disk…" at `latency(120)`.
8. **Alias Backspace wipe.** A held key (`e.repeat`) is ignored. The first Backspace marks the
   last chip (`armed`, with a status line read by screen readers) and the second removes it.
   Any other key, Esc or blur clears the mark. KeywordsInput ignores key repeat too. Tests:
   `codex.spec.ts`.
9. **Card over Details after a scene switch.** CodexCard looks up the current Inspector on
   every layout and re-observes it. Test: `mentions.spec.ts` "after switching scenes…".
10. **Entry fields hidden below 1,181 px.** At that width they render under the title in the
    text column (`wideDesk`), and are hidden in focus mode. Test: `codex.spec.ts` at 1093×680
    (visible, under the title, axe clean, back in the margin when wide).
11. **Hover card stuck while typing.** It now uses
    `hideOn: tr => tr.docChanged || !!tr.selection`. Test: `mentions.spec.ts`.
12. **Names filters inert.** A filter change generates a new list after 250 ms. "New list"
    cancels a pending one, only the newest reply shows, and `open()` doesn't add a second
    first list. Tests: `names.svelte.test.ts` and `names.spec.ts`.
13. **Names Tab flood.** In-row buttons (list and shortlist) are tab stops only on the active
    row. Tab from "New list" now reaches the shortlist within 12 stops (it took about 120).
14. **Create popover above the modal; no "No template".** The popover is `inert` and below the
    scrim while the picker is open. The picker's pick mode offers "No template" first, and
    `codex_create(…, "")` makes a blank entry (Rust, the mock, contract, a `codex.json` case).
    Tests: `templates.spec.ts`.
15. **Names dataset unguarded.** See DoD 19 and 20 above.
16. **Clash test clicked the wrong button.** It now clicks the same row's button, checks its
    accessible name, and asserts that `args.name.display` is the target.
17. **Margin floor untested.** The floor case now runs at 1440×900 with Details unfolded and
    asserts without conditions. The unfolded per-frame probe runs at 1440×900 and asserts the
    card shows.
18. **Scroll no-op.** Tests now scroll `[data-testid="write-view"] .scroller` and assert that
    it moved. The bottom case brings the line near the window's foot and checks the leader.
19. **Double-click fallback.** A real `page.mouse.dblclick` at `pointOfText('Hiro', 2)`, with
    no fallback and an exact selection.
20. **Derived test bypassed the UI.** Create and rename now go through the UI (see DoD 7).
21. **Mock sequence flattened.** The check is now per event, and CODEX_CHANGED is asserted.
22. **Weak assertions.** (1) Exact testids for Tab reach. (2) `namesFilter` is in no project
    file and is present in `settings.json`. (3) Fade ≤ 200 ms, `top` ≤ 300 ms and transform
    ≤ 250 ms, checked per animation. (4) The licence regex in `check-names.ts` is anchored to
    whole ids, with a self-test ("not public domain" now fails).
23. Also found and fixed: light-theme axe contrast on the hover card and codex-create headers
    (kaki on `--bg-raise`, 4.3:1, now mixed 14 % toward `--ink`, light theme only).

## Deviations

- New IPC command `names_shortlist_toggle` (ts-rs `commands.ts`, contract table and § Names,
  mock, fake backend). DoD #21's wording was updated from "`names_shortlist_set` on each
  change" to one toggle per ★.
- `codex_create` accepts `template: ""` to mean "no template" (contract updated).
- CODEX_CHANGED now also follows `node_rename`, `node_trash` and `node_restore` of an entry,
  `doc_set_meta` of an entry field, restore, resolve and replace. Only the three codex
  commands that return the list or the entry stay silent. DoD #4 wording updated.
- No new dependencies.

## Known issues / follow-ups

- **Dataset quality**, carried over from `M4-rust-core-report.md` and not addressed here:
  pinyin validation for zh, the Indonesian family-name block, and Western-looking names in
  the ko block. Japanese given names have kana, not kanji, natives.
- Multi-line and map meta values are read-only on the Entry desk; they are edited in the file.
  A number field given non-numeric text stores text (deliberate).
- Changing a Names filter regenerates the list and drops part locks.
- Hand-written shortlist lines that aren't names are kept on disk but not shown in the panel.
- The hover card may still open 300 ms after a click that leaves the pointer on a mark; it
  then hides on the first key or caret move.

## Manual steps for the human

1. Run `kalem-design-review` on `test-results/design-review/` (shots 44–54 and the two strips)
   and write `docs/reviews/M4-design-review.md` (DoD #29).
2. Dogfood the Windows exe with a real cast: create entries from selections, edit aliases,
   star names on two devices synced by Syncthing or Dropbox.
3. WebKitGTK: judge the marks and the margin card by eye, and check typing perf with the debug
   overlay (DoD #10, manual).
4. The IME checklist and the CDP IME test stay deferred (§14 #7).
