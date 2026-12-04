# Sync E4 staging checklist

Run this during the staging window agreed with the Kalem Sync maintainer. Use only disposable staging trials and synthetic books. A trial lasts 14 days and allows three devices.

Machine A is Windows. Machine B is Linux in WSL on the same PC, using WSLg. For a Linux browser sign-up, use a fresh trial and swap roles once Linux has a working keychain. A Linux laptop or live USB can also run that pass. Mac is outside this run.

## Before you start

In WSL, replace the example path with the path to the supplied private header file. Run this once to check the staging brake. It shows only the HTTP status.

```sh
curl --silent --show-error --output /dev/null --write-out '%{http_code}\n' \
  -H '@/path/to/private/staging-header' -X POST https://sync-staging.kalem.ink/v1/challenge
```

Expect **201**. A **503** with error **unavailable** blocks the run. Give the maintainer the status and ask them to check the staging brake and reset it if needed. Stop on any other result and report the status. Keep the header file private. Never print the header or use curl verbose or trace output. [Kalem Sync ops runbook, §2 Resetting a brake](https://github.com/kairxa/kalem-sync/blob/main/docs/runbooks/ops.md#2-resetting-a-brake).

Record the build commit. Use the unsigned staging apps. If the apps need building, run `scripts/build-staging.sh both` from the checkout. Use `windows` or `linux` in place of `both` to build one platform. [Local Sync staging](../CLAUDE.md#local-sync-staging).

| Folder under `src-tauri/target/flavours/staging/` | App | Launchers |
| --- | --- | --- |
| `windows/` | `kalem.exe` | `run-staging-a.cmd`, `run-staging-b.cmd` |
| `linux/` | `kalem` | `run-staging.sh` |

The launchers set the profile and the path to the header file. If the supplied file lives elsewhere, set `KALEM_SYNC_STAGING_SECRET_FILE` to its path in the local launcher copy. Use a Windows-readable path in the Windows launchers and a WSL path in the Linux launcher. For the automated runs, use the generated launchers beside their staging executables.

For hand checks, use fresh profiles. In Windows Command Prompt, run `run-staging-a.cmd "" e4-win-a` from the Windows output folder. The empty first argument leaves browser debugging off. Use `run-staging-b.cmd "" e4-win-b` if you need a second Windows window. In WSL, run `KALEM_PROFILE=e4-wsl-b ./run-staging.sh` from the Linux output folder. The launcher selects X11 and disables WebKit's DMA-BUF renderer under WSLg. Quit Kalem normally. If the WSL app is stuck, `pkill -x kalem` stops all Kalem processes in that WSL session. Use the same profile for a relaunch and fresh names for a new trial.

Set the app language to English. Look for **STAGING** beside **ALPHA**. Open the gear and choose **Sync**. Check for the staging notice. If you see “Staging needs its header file, so Sync stays off.”, quit the app, correct the header file path, and relaunch.

## Automated run

From WSL, run `e2e/real/run-staging-two-profile.sh` from the checkout. It needs the Windows staging build, Windows Node.js, and the repo dependencies. It opens two Windows profiles and creates its own disposable trial. The terminal prints the report folder under `/tmp/kalem-scratch/7a/run.*/`. It contains `report.json` and screenshots. The runner attempts account deletion in cleanup, even if an earlier step fails. Check the cleanup row as well as the final result. [Runner](../e2e/real/run-staging-two-profile.sh) · [Checklist code](../e2e/real/staging-checklist.mjs).

For two Linux apps, build with `scripts/build-staging.sh linux` and run `e2e/real/run-staging-two-profile-linux.sh` from the checkout. It needs a working display, Node.js, `tauri-driver` (default `~/.cargo/bin/tauri-driver`), `WebKitWebDriver`, `dbus-run-session`, `gdbus`, and `gnome-keyring-daemon`. Both apps use an unlocked keyring on a private D-Bus session. The run removes that keyring and its two profiles and writes the same report and screenshots under `/tmp/kalem-scratch/7a/linux.*/`. If staging refuses sign-up because of the daily cap, stop and report the refusal. [Linux runner](../e2e/real/run-staging-two-profile-linux.sh) · [Shared checklist](../e2e/real/staging-checklist.mjs).

| Checklist step | What the runner checks |
| --- | --- |
| 0. Launch | Both profiles show **STAGING** and **Sign up**. |
| 1. Sign up and save the kit | Creates a trial with the automated staging challenge. Gives the app a path in place of the system Save dialog, checks that a kit file was written, and confirms by typing the requested key group and pressing Enter. |
| 2. First upload | Chooses **Turn on**, then **Start**. The Sync pill reaches **Synced · …**. |
| 3. Sign in on B | Signs in with the trial and checks that **Devices** shows two entries, including **This device**. |
| 4. Join beside B's copy | Chooses **Join**, then **Keep both**. B gets A's text and new scene. B's earlier text is in **History** › **Conflicts**. |
| 5. Download book 2 | Uses **Choose a folder…** on the **Not on this device** row. The expected scene opens on B. |
| 6. Edit both ways | Checks that a saved edit reaches the other profile in each direction. |
| 7. Clash and resolution | Makes edits with both books closed, then reopens A before B. **Conflicts** shows both edits. **Take theirs** clears the entry and both copies have A's text. |
| 8. Trash and restore | Uses **Move to trash** on A and **Restore** on B. The original text returns on both. |
| 9. Permanent deletion | Uses **Delete permanently**, checks “Deleted permanently. History keeps a copy.”, and checks that the scene is gone from the manuscript and **Trash** on both. |
| 10. Sign out on B | Confirms **Sign out** and checks that **Devices** on A drops to one entry. |
| 11. Account deletion | Verifies deletion on A in cleanup if an account was created. |
| 12. Local cleanup | Removes both run profiles and their credentials. Linux also removes its private keyring. |

Windows and Linux passed all 13 checks on the shared checklist. Offline and reconnect is a separate hand check. [Run report](decisions/e4-7-close.md#automated-staging).

Skim the screenshots after the run. Check that they are readable and match the report. Share only screenshots with safe test data. Keep any image with credentials, a kit, a device name, or a private path out of the report.

## Hand checks

### Real browser sign-up, Save, and Print

On Windows, open **Settings** › **Sync** › **Sign up**. Read **Before you start**, then choose **Continue**. At **How do you want to sign in?**, choose **A number Kalem makes for you** or **A username**. Use a disposable username. Keep the login and password private. Continue through **Password**. At **One quick check**, choose **Continue in your browser**.

Complete the check at `sync-staging.kalem.ink` in your browser and return to Kalem. If the browser did not open, choose **Open it again**. Record the time from **Continue in your browser** to **Your recovery kit**.

In **Your recovery kit**, select **Save…** and cancel the system dialog once. The kit should stay on screen. Select **Save…** again and save to a private local folder. Look for “Kit saved to {name}.” and check that the file exists. On Windows, choose **Print…** and check that the preview shows only the kit. Cancel printing. On Linux, check that **Print…** is absent. Keep the kit and the print preview out of screenshots.

Open the saved file, type the requested group of the recovery key, and press Enter. Groups are the blocks between the dashes. Check for **Trial**, **Trial until**, and **Recovery kit saved on** on the Sync page. If WSL has a working keychain, repeat the browser and Save checks on Linux with a fresh trial and record its result separately.

### Keychain prompts and WSLg

On Windows, record any OS keychain prompt during sign-up, sign-in, and one full quit and relaunch while signed in. Use the OS prompt if it appears. Check **Settings** › **Sync** › **Keys** for **System keychain** and verify that the account is still signed in after relaunch. If the OS is silent, record “No prompt” and whether sign-in persisted.

WSL has no Secret Service by default, and Kalem doesn't yet ask for the password at each start there: the user deferred that prompt (Q-U2) to the Linux keyring revisit, so Sync stays off on such a desktop. Expect “Sync can't start on this device, because Kalem can't reach the system keychain.” on the Settings › Sync page, with no Sign up or Sign in, and record it as the expected result. To run the Linux Sync steps themselves, install and start a Secret Service in WSL first (for example `gnome-keyring`, with your own sudo), then relaunch; otherwise mark the Linux Sync steps **Not run (no keyring)**.

For the optional Linux keychain pass, install with `sudo apt install gnome-keyring` and start and unlock its Secret Service in the WSLg session. Relaunch and repeat the keychain checks. Record **Blocked** if the service is still unavailable.

### Offline and reconnect

Use a synced synthetic book open in both apps. On A, create the book and enable Sync with **Settings** › **Sync** › **Books** › **Turn on**, then **Start**. On B, choose **Sign in** under **Settings** › **Sync** and enter the same trial's **Login** and **Password**. On the book's **Not on this device** row, use **Choose a folder…** to put it in a separate local folder. If WSL cannot sign in, use the second Windows launcher and record which profiles you used. Wait for both Sync pills to show **Synced · …**.

Pick a second scene and check that it has the same text on both sides. Disconnect the PC from the network. Windows and WSL share the connection, so both apps go offline. On B, add a short test line to the first scene and wait for **Saved**. Check that the line has not reached A. Watch for **Offline** and “Offline. Your writing is saved here and syncs when you're back online.” Sync may also report “Kalem's sync service isn't answering. Kalem keeps trying; your writing is saved here.”

While still offline, add a different line on each side of the second scene and wait for **Saved** on both. Reconnect the PC once with both apps still open. Check that B's first edit reaches A. For the clash, open **Compare** if offered, or open **History** › **Conflicts**. Check that the comparison shows both lines. Choose **Merge by hand**, keep both lines, and choose **Save**. Check that both copies have the merged text and the resolved row clears where you resolved it. Record how long **Offline** took to appear, how long the queued edit took to arrive, and whether you used **Retry sync**.

### Cloud-folder warning

Pause Dropbox or OneDrive and create a separate synthetic project inside its local folder. In **Settings** › **Sync** › **Books**, choose **Turn on**. Look for **This folder already syncs with Dropbox.** or **This folder already syncs with OneDrive.** Choose **Turn on anyway** and complete the first upload. Close and reopen the project. Look for “This folder also syncs with Dropbox.” or “This folder also syncs with OneDrive.” and **Don't warn again**. If the toast already appeared, quit and relaunch before reopening. Use **Turn off** and remove the disposable folder before resuming the cloud app. Mark **Blocked** if you have no detected cloud folder.

### Mass-delete pause

Use a separate synced synthetic book. Put 51 small scenes in one folder and leave another scene outside it. Wait until both copies have the folder. The guard counts more than 50 files in one Sync batch, or at least 5 if they are more than 20% of the live files.

On A, choose **Move to trash** for the folder and wait for it to appear in B's **Trash**. In A's **Trash**, choose **Delete permanently** for the folder and confirm. Click **Sync has a question** when it appears and read the deletion count. Choose **Keep them** and check that the folder returns to A's **Trash**. Repeat the delete and choose **Delete them** on A. B asks about the same batch before applying it. Record both questions, the count, and the outcome on each device. Hand run 2 reached both guards with eight scenes and one folder. The user kept both questions. [Run report](decisions/e4-7-close.md#windows-hand-runs).

### Wrong book in a synced folder

Use a separate synced synthetic book. Check that the original opens on both apps. Quit Kalem on A and move A's whole book folder aside. Put a different, previously unsynced project at exactly the old path, with its own `kalem.yaml`. Relaunch A with the same profile and use **Open project** for that path.

Click **Sync has a question** and look for **This is a different book**. Check that B still has the original. On A, choose **Sync it as a separate book**. Check that the replacement has its own entry in **Books** and that both books still have their own text. Keep the moved folder until you finish checking.

## Report and cleanup

Record the build commit, date and timezone, OS versions, and which profile ran each hand check. Mark each check **Pass**, **Fail**, or **Blocked**. For a failure, record the last visible Sync pill, Sync page text, and what you saw in **History** if relevant. Include the automated report result and account cleanup result, and note whether the screenshot skim passed.

For each hand trial, open **Settings** › **Sync** › **Delete account…** on a signed-in profile. At **Delete your Sync account?**, enter the trial password and choose **Delete account**. Look for “Account deleted. The books on this device are untouched.” Record each deletion. If a trial may still exist, tell the maintainer and keep its login private until cleanup is confirmed. After confirmation, remove the temporary credentials, kits, and disposable books once you are done checking them.

Share only test labels, timings, results, and safe screenshots. Leave out login details, passwords, recovery keys, header values, browser challenge links, device names, personal paths, and private writing.

Record these companion results from the maintainer in the same report.

- **Windows disk (L4).** On 2026-11-23, all 12 invocations passed on case-folding NTFS, with 117 distinct apply and scan passes, 22 store passes, and two bind and worker passes. The folder-case test now expects the existing directory spelling under the engine's folding-disk model, and the maximum-mtime test uses a bounded whole-second search. Record store renames, the case-only apply branch, the `Straße.md` and `Straẞe.md` pair, and Windows path containment. The apply test `a_rename_onto_an_occupied_target_fails` drives the case-only branch on a disk that folds case. [Apply tests](../src-tauri/src/core/project/syncapply/apply_tests.rs) · [L4](sync-e2-known-issues.md#accepted-limits-and-owed-checks-on-record-2026-11-10).
- **Privacy canary (D5.3).** From the repo root, run `KALEM_SYNC_REQUIRE_FAKE=1 cargo test -p kalem --features sync --lib -- canary no_secret_reaches_the_log_in_an_account_flow --test-threads=1` against the pinned `kalem-sync` fake. Set `KALEM_SYNC_DIR` if the sibling checkout is on a different revision. Run `bun run test src/lib/ipc/index.test.ts` for the dev/mock IPC log and console and `bun run e2e e2e/app/sync-pill.spec.ts e2e/app/sync-report.spec.ts --project=chromium` for the UI checks. Record the build and results. [E4 results](decisions/e4-7-close.md#canary-and-exit-door) · [Canary audit](sync-e4-audit.md#3-d53-privacy-canary).
- **Tablet follow-up.** Mobile P8 owns the tablet staging install and launch checks. [Mobile plan](mobile.md#6-engineering-steps).
