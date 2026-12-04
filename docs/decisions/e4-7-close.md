# Sync E4 desktop staging results

The desktop close is recorded on 2026-11-23 at `501629f`. The hand runs took place on 2026-11-21 and 2026-11-22 under the standing staging go. Dates are local (UTC+07). Exact OS version numbers were not recorded.

## Automated staging

Windows used two Windows staging apps driven through WebView2. Linux used two WSLg staging apps driven through WebKitGTK, with an unlocked GNOME Keyring on a private D-Bus session. The shared checklist used disposable profiles named `staging-e2e-<run>-a` and `staging-e2e-<run>-b`. [Shared checklist](../../e2e/real/staging-checklist.mjs).

- Windows `sUfa9Tvb` used the `afff935` app build and `308af27` cleanup retry.
- Windows `XYCeihaR` reran the shared checklist for the `f0e7a3b` refactor. The run artifacts identify the runner revision through the change record. They do not record the staging executable's exact SHA.
- Linux `YVDWvH73` used the rebuilt app with the `96c982d` watcher fix and the WebKitGTK binder fix that landed in `f0e7a3b`.

| Check | Windows `sUfa9Tvb` | Windows `XYCeihaR` | Linux `YVDWvH73` |
|---|---:|---:|---:|
| Launch both staging apps and verify staging access | Pass, 2.8 s | Pass, 2.9 s | Pass, 4.0 s |
| Sign up and save the kit on A | Pass, 7.1 s | Pass, 9.1 s | Pass, 8.0 s |
| Turn on Sync for book 1 on A | Pass, 10.5 s | Pass, 11.3 s | Pass, 9.2 s |
| Sign in on B | Pass, 4.5 s | Pass, 5.1 s | Pass, 4.0 s |
| Join B beside its copy and keep both | Pass, 16.9 s | Pass, 20.9 s | Pass, 17.7 s |
| Download book 2 on B with no local copy | Pass, 19.0 s | Pass, 20.4 s | Pass, 19.0 s |
| Converge edits in both directions | Pass, 50.2 s | Pass, 51.2 s | Pass, 28.5 s |
| Force a clash and take theirs | Pass, 16.0 s | Pass, 16.6 s | Pass, 15.1 s |
| Trash on A and restore on B | Pass, 38.0 s | Pass, 37.0 s | Pass, 16.1 s |
| Delete permanently and propagate | Pass, 25.5 s | Pass, 26.7 s | Pass, 26.1 s |
| Sign out on B | Pass, 2.3 s | Pass, 3.1 s | Pass, 1.8 s |
| Delete the staging account on A | Pass, 2.0 s | Pass, 2.1 s | Pass, 1.7 s |
| Remove staging profiles and credentials | Pass, 0.3 s | Pass, 0.3 s | Pass, 0.1 s |
| **Total** | **13/13, 195.5 s** | **13/13, 206.9 s** | **13/13, 151.5 s** |

The earlier Windows cleanup run passed 12/13 in 189.0 s. WebView2 still held the second profile after exit. `308af27` added a removal retry. `f0e7a3b` switched credential cleanup to Unicode `CredDeleteW` because the command-line tool treated slash-prefixed credential targets as switches.

The first Linux run uploaded the book but failed to reach Synced. The watcher treated reads from the scan as file changes, which triggered more scans. `96c982d` filters the Linux access events. The next run passed first upload in 10.8 s, then failed the restore UI check. A diagnostic rerun reproduced the failure after both files had arrived. WebKitGTK had laid out the restored Binder rows but failed to paint them or make them clickable. `f0e7a3b` keeps Binder chunks visible on WebKitGTK. Before that fix, the diagnostic run passed 10/13 in 189.5 s, with the restore row failing at 67.7 s and permanent deletion and sign-out blocked.

## Windows hand runs

Run 1 used build `0534069` at 15:58 on 2026-11-21. The offline pair was `e4-win-e` and `e4-win-f`. The notes do not name the sign-up profile. Run 2 used build `14fcbb8` and server contract v0.11 on 2026-11-22, with `e4-win-g` (A) and `e4-win-h` (B).

| Run | Check | Result | Observation |
|---|---|---|---|
| 1 | Real-browser sign-up | Pass | The browser challenge took about 1 s or less with staging's always-pass challenge. |
| 1 | Kit Save, cancel, Print, and typed group | Pass | Save cancellation kept the kit open. The saved file and kit-only print preview were checked. The typed group and Enter completed sign-up. The Trial, Trial until, and kit date lines appeared. The same run found a separate way to finish without having kept the credentials or kit. |
| 1 | Keychain across quit and relaunch | Pass | Sign-in persisted. |
| 1 | Offline save and reconnect | Fail | The save briefly showed Synced. Offline appeared about 15 s after disconnect. One window took about 1 min to go from Offline to Syncing and under 10 s more to show Synced. The other needed focus. One profile then remained at Syncing for about 7 min after reconnect. |
| 1 | Offline clash and access to both edits | Fail | The reviewer looked on the receiving profile and missed the conflict. The other profile held the conflict copy and sidecar. Both texts survived. |
| 1 | Merge by hand, mass-delete pause, wrong book, and cloud-folder warning | Blocked | The run stopped at the offline check. |
| 2 | Merge by hand | Pass | The writer entered the merged text and saved. The other profile received it after retry. |
| 2 | Offline status and reconnect | Fail | Offline appeared late. After a roughly 2.5-minute repeat outage, A logged a write wait of 1,012,449 ms (about 17 min). B logged read and write waits of about 79 s and 53 s, respectively. The other profile reported that it could not reach Sync and initially did not receive the saved merge. |
| 2 | Mass-delete pause | Pass | Keep them restored A's folder to Trash. When A later chose Delete them, B asked about the same batch of eight scenes and one folder. The user kept the per-device questions. |
| 2 | Wrong book in a synced folder | Pass | A got the different-book question. The replacement gained its own Books entry and B retained the original. |
| 2 | OneDrive warning | Pass | The warning appeared at Turn on and the toast appeared after reopening. |

Run 1 fixes landed in `0004abe` (discover an existing book before offering upload, and download from the row), `7015565` (username Enter, dashed kit format, spacing, and new-scene focus), and `967a455` (legal lines, Copy buttons, browser wording, and typed kit confirmation). `c114bfe` fixed keys typed while a scene loads. `cbcf0c8` made the runner wait for the scene before typing. `212d550` and `97ba845` fixed misleading status and recovery feedback and made important conflict notices persist. `7773866` passed the live read timeout to the Windows socket. Contract v0.11 (`14fcbb8`, B2) allows one early network-error retry when the OS reports the connection restored.

Run 2 showed that failed account and live-ticket calls could multiply the vault write wait. `0897a3d` (G1) publishes Offline on the OS down edge and adds timing lines. `ddf7770` (G2, v0.12) doubles only the failing class's wait. `1b5864d` (H, L28) rescans when local changes invalidate a pre-scan during a read wait. The mixed-loss worker replay uploads the saved edit within 3 s of the OS up edge. `317dfd8` hardened the replay to follow the current write deadline.

The user approved copy batch 7 on 2026-11-22. `afff935` added Books refresh on open and focus, fixed titlebar alignment and actions, added the Binder context menu and default filename-following setting, made Sync questions persist as a toast, clarified retry waits, counted scenes and folders in the bulk question, and shortened the wrong-book and cloud warning labels. `3dbc78a` queues a directory move's descendant paths together. A fetch between PUTs can still show a temporary synthetic folder, recorded as L31. [Known issues](../sync-e2-known-issues.md#accepted-limits-and-owed-checks-on-record-2026-11-10).

## Linux hand run

On 2026-11-22, Windows A paired with Linux B in WSLg. The Linux executable was built at 00:04 local time before `7773866`, G1, and G2. The notes use the profile labels A and Linux B and do not give either executable's exact SHA for this run.

| Check | Result | Observation |
|---|---|---|
| Reach GNOME Keyring and sign in | Pass | Settings offered Sign up and Sign in with Secret Service running. |
| Quit and relaunch | Pass | Sign-in persisted. |
| Converge with Windows A | Pass | Both books converged slowly. Timing was not recorded. The later automated run exposed the Linux watcher loop and passed after its fix. |
| Fresh trial with a real browser and system Save dialog on Linux | Blocked | The hand notes record sign-in. The automated Linux runner covers sign-up and kit export through the harness. |

## Account cleanup

All three passing automated reports confirm trial deletion and removal of their profiles and credentials. The Windows 12/13 run deleted its account before the profile cleanup failed. The partial Linux trials that created accounts deleted them. The Linux keyring preflight and the HTTP 503 sign-up refusal created no trial. Two earlier Windows runs stopped at sign-up and recorded no confirmed account deletion. Their reports do not establish server-side account state.

The maintainer confirmed deleting the Windows hand-run 2 trial used by G and H. One empty trial from hand run 1 was left to expire after lockout. Its expiry was not checked. The maintainer deleted the Linux hand run's trial from Settings › Sync on 2026-11-22, and Claude then removed both hand-run profiles, the four Windows Credential Manager items left on profile A, and the test keyring entry. The run records include screenshots, but a full screenshot skim was not recorded.

## Canary and exit door

At `501629f` the native canaries passed against the pinned v0.12 fake. The full Sync suite passed 1,031 tests in 397.13 s, with 18 ignored and none failed. Its coverage floor was 102/102 fake-backed tests and 69/69 required method, route, and status rows. The exit-door tests covered worker and account admission, the download GET, and the URL-free opener commands. The IPC suite passed 113 tests and the focused mock Chromium run passed 68. All 38 negative controls failed at the intended assertion (21 native, 17 IPC).

The canary exercises clash, checkpoint, and each Sync question. It checks HTTP requests and built checkout and challenge URLs, WebSocket upgrades and frames in both directions, Rust logs and timing lines, panic output, keychain names, generated Report details, and the dev/mock IPC diagnostics. The uploaded stats file includes the device slug inside its seal. Local toasts and rows may show the writer's names under the 2026-11-22 ruling. [Coverage and IPC exception](../sync-e4-audit.md#3-d53-privacy-canary).

## Still open

- Recheck offline and reconnect by hand on a post-G2 Windows build. The worker replay passed. The user decides whether that proof suffices.
- Q-U23 is the user's review of commit 6's Help and guide copy in English and Indonesian.
- H8c owns the checkout hand check when the staging sandbox is available.
- Q-U2 revisits Linux desktops without a working Secret Service before Sync ships on Linux.
- Tablet install and launch checks belong to mobile P8. Close-run scratch tidy-up is due after the close commit.

## Windows disk (L4)

On 2026-11-23, all 12 L4 invocations passed on case-folding NTFS. Across the filters, the harness reported 117 distinct apply and scan passes, 22 store passes, and two bind and worker passes. Two case-sensitive tests returned early and are included in the apply count. The harness ignored 12 timing tests.

The folder-case test expected the directory to change its spelling on NTFS. The engine's folding-disk model keeps the existing spelling. The test now checks that the store uses the disk's directory spelling after the closing rescan, with the new leaf spelling when the leaf is renamed. The maximum-mtime test had stalled when Windows rounded a subsecond increment to zero. It now uses a bounded whole-second search and checks that adding the scan window would overflow. Both exact tests passed. [Engine path comparison](../../crates/kalem-sync-engine/src/plan.rs) · [On-demand WSL runner](../../scripts/test-windows-disk.py).
