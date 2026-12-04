# Decision record: desktop platform, OS, and format quirks

## Context

Extracted during the `#36` comment-ban audit across `src-tauri/src/{core,commands,lib.rs}` and `crates/kalem-sync-crypto/src/unicode_tables.rs`. These entries capture non-obvious operating-system, WebView, file-format, and third-party constraints that unit tests alone cannot explain.

## Desktop windowing, WebView2, macOS, and Explorer

- **Windows Mica and `wry` background reset** (`src-tauri/src/lib.rs`, `src-tauri/src/commands/window.rs`): Windows Mica requires building the window with `transparent(true)` (otherwise the client area paints solid black). Because `wry` starts a transparent window's webview transparent, `set_background_color(OPAQUE_BG)` must run immediately after `build()` to avoid a transparent flash. WebView2 only supports alpha `0` or `255`, and Acrylic requires a faint tint to stay readable.
- **macOS WKWebView menu bar and Quit** (`src-tauri/src/lib.rs`): WKWebView needs native Edit menu items for `⌘C`/`⌘V`, must omit native Undo/Redo menu items so CodeMirror keeps `⌘Z`/`⇧⌘Z`, and uses a custom Quit item that closes the main window so pending edits flush before exit instead of terminating immediately.
- **Windows `explorer.exe` launch hardening** (`src-tauri/src/commands/research.rs`, `src-tauri/src/core/project/research.rs`): `explorer.exe` must be launched via its `%SystemRoot%` full path (a bare name searches beside `kalem.exe`, a user-writable folder). Arguments must use `raw_arg` for `/select,"path"` and quoted paths (Rust's default quoting hides paths from Explorer, and Explorer splits unquoted paths on commas) and pass the non-canonical path because Windows' `\\?\` verbatim prefix confuses Explorer.
- **Updater exit hook** (`src-tauri/src/commands/update.rs`, `src-tauri/src/update_source.rs`): Windows installer exit calls `std::process::exit`, bypassing `RunEvent::Exit`. Window state persistence and project close therefore run inside the updater plugin's exit hook; past that hook windows are already gone, so install errors must call `app.request_restart()`.

## Filesystem, watchers, and security

- **Per-OS background I/O priority** (`src-tauri/src/core/fs.rs`): Win32 `FILE_IO_PRIORITY_HINT_INFO` requires 8-byte alignment (`#[repr(C, align(8))]`). Because `libgit2` opens its own file handles, Windows uses thread-level `THREAD_MODE_BACKGROUND_BEGIN` rather than per-handle hints. On Linux and Android64, `ioprio_set` only lowers default or best-effort classes (`0 | 2`) because restoring a real-time class on drop can require elevated privilege.
- **Linux inotify feedback loop** (`src-tauri/src/core/fs.rs`): Linux inotify emits `AccessKind::Open` and `Read` events for Kalem's own scans; filtering them out prevents an infinite Sync rescan loop.
- **macOS FSEvents canonical paths** (`src-tauri/src/core/watch.rs`, `src-tauri/src/core/project/mod.rs`): FSEvents reports canonical paths (such as `/private/var/...`) that do not share a string prefix with symlinked or `/var/...` project roots, so `under_root` remaps against canonical roots.
- **Secret atomic writes** (`src-tauri/src/core/fs.rs`): Atomic secret writes use `create_new` with Unix mode `0600`, check `symlink_metadata` before removing a stale regular temporary file, and verify `file.metadata().is_file()` after opening. This avoids blocking on a planted FIFO or following symlinks without a stat-then-open race.
- **Windows symlinks, junctions, renames, casing, and 8.3 names** (`src-tauri/src/core/fs.rs`, `src-tauri/src/core/guide.rs`, `src-tauri/src/core/assets.rs`, `src-tauri/src/core/project/research.rs`, `src-tauri/src/core/research/mod.rs`):
  - `is_symlink` covers Windows junctions; unlinking a Windows directory symlink or junction requires `remove_dir` (which unlinks without recursing).
  - Windows refuses to rename a directory over even an empty directory, so empty target directories must be removed first.
  - `Path::starts_with` is case-sensitive against canonicalized Windows casing.
  - Windows strips trailing dots and spaces, resolves 8.3 short names (such as `SETUP~1.EXE`), and Unicode lowercasing folds Kelvin sign `U+212A` to `"k"`; "Open in its app" therefore uses an ASCII-only extension allowlist and exact on-disk filename comparison.
- **Windows OneDrive registry discovery** (`src-tauri/src/commands/history.rs`, `src-tauri/src/core/project/syncroot.rs`): `%OneDrive%` environment variables go stale when OneDrive moves to another drive, so discovery also reads `HKCU\Software\SyncEngines\Providers\OneDrive` (`MountPoint`) and `HKCU\Software\Microsoft\OneDrive\Accounts` (`UserFolder`). Canonical Windows paths retain `\\?\` for marker reads but strip it when comparing against OS cloud roots.
- **Racy-clean mtime handling** (`src-tauri/src/core/project/syncapply/scan.rs`): The 2-second racy window accounts for FAT/exFAT timestamp granularity; `checked_add` avoids panicking on corrupt end-of-time timestamps; Windows can round subsecond mtimes to zero.

## Export, import, web clips, Git, and AI providers

- **EPUB 3 endnotes** (`src-tauri/src/core/export/html.rs`): DPUB-ARIA 1.1 deprecates `role="doc-endnote"` (triggering `epubcheck` `RSC-017`), so footnote items emit `epub:type="endnote"` only, and `U+FE0E` forces text presentation on `↩` rather than emoji.
- **Web clip `html5ever` depth guard** (`src-tauri/src/core/research/clip.rs`): `html5ever`'s scope checks scale linearly with nesting depth, so 100,000 nested `<div>` elements stall for minutes or overflow the stack; clipping pre-scans with `MAX_DEPTH = 2_000` and runs on a 256 MiB worker stack.
- **Reverse-engineered Scrivener 3 `.scriv` and RTF format** (`src-tauri/src/core/import/scrivener.rs`, `src-tauri/src/core/import/rtf.rs`): Literature & Latte publishes no formal `.scriv` specification. Scrivener 3 stores metadata in `.scrivx` and scene content under `Files/Data/<UUID>/content.rtf` (with `synopsis.txt` and `notes.rtf`). Mac and Windows Scrivener RTF emit underscore control words such as `\Scrv_annot` and `\text=...`; the RTF parser uses an explicit group stack rather than recursion to survive 100,000 nested groups.
- **`libgit2` `core.worktree` pre-open update** (`src-tauri/src/core/git.rs`): `core.worktree` in `git_dir/config` must be updated before calling `Repository::open` because `libgit2` refuses to open a repository whose recorded worktree moved.
- **Stats CSV rotation** (`src-tauri/src/core/stats.rs`): Rotating device CSV files prevents quadratic Git history growth because every checkpoint commits the active CSV.
- **AI provider and keychain constraints** (`src-tauri/src/core/ai/endpoint.rs`, `src-tauri/src/core/ai/reasoning.rs`, `src-tauri/src/core/ai/openrouter_auth.rs`):
  - The 2,560-byte UTF-16 API key cap matches Windows Credential Manager's `CRED_MAX_CREDENTIAL_BLOB_SIZE`.
  - Gemini `MINIMAL` reasoning is refused by some models and is never sent; Ollama `gpt-oss` ignores `"think": false` reliably and uses `"low"` as its minimum; sending `think` to non-thinking Ollama models triggers HTTP 400.
  - OpenRouter can omit `state` on OAuth callbacks, so only a mismatched `state` is rejected.

## Unicode 15.1 UCD provenance

`crates/kalem-sync-crypto/src/unicode_tables.rs` is generated by `crates/kalem-sync-crypto/gen_unicode_tables.py` from `kalem-sync`'s `contract/unicode/tables.ts` for Unicode `15.1.0`:

- `https://www.unicode.org/Public/15.1.0/ucd/CaseFolding.txt` (`sha256 4e55acfdc32825a22e87670e9056a3bf94ad7c5400065778e9e10f8314372bcf`)
- `https://www.unicode.org/Public/15.1.0/ucd/extracted/DerivedGeneralCategory.txt` (`sha256 760720ac34f96b630a3055879a744e0907184e8aa811e89ba34583a7a487e85`)
- `https://www.unicode.org/Public/security/15.1.0/confusables.txt` (`sha256 8289f833e4cf78fde56b2080dc0e42934ef5182c9c3f4dd1fbdf2bced69fd5ed`)
- Plus `White_Space` (25 code points) and `Default_Ignorable_Code_Point` from `contract/unicode/props.ts`, asserted equal at generation time.
