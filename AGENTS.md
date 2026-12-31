# Kalem agent notes

Read [SPEC.md](SPEC.md) for requirements and [ARCHITECTURE.md](docs/ARCHITECTURE.md) for decisions. Section 14 takes precedence. The [engine map](docs/sync-engine-map.md), [glossary](docs/sync-glossary.md), [decisions](docs/decisions/), and [oracle exceptions](docs/sync-oracle-excuses.md) explain Sync.

- Use [kalem-verify](.claude/skills/kalem-verify/SKILL.md) for gates, targeted checks, and app testing. Do one commit-gate run per finished tree. Leave the checkout alone while its gate runs.
- Link Sync build briefs to [kalem-legibility](.claude/skills/kalem-legibility/SKILL.md) and review briefs to [kalem-review](.claude/skills/kalem-review/SKILL.md). Use [kalem-design-review](.claude/skills/kalem-design-review/SKILL.md) for the tiered S/M/L UI change workflow and visual critique, and [kalem-council](.claude/skills/kalem-council/SKILL.md) for tri-model (Opus + Neon + Astra) design/plan grills and pre-gate code reviews.
- Before gating or landing changes touching `crates/kalem-sync-crypto/`, Sync wire/storage/auth invariants, TLS/network trust, keychain/OAuth/AI credentials, updater/pack signature verification, or destructive filesystem/Git/History paths, run a read-only [kalem-skeptic](.claude/skills/kalem-skeptic/SKILL.md) adversarial review in a fresh independent reviewer context (preferring a second frontier model when available).
- Track open work and release blockers in GitHub Issues (`#N`) rather than separate scratchpad backlogs. Reference or close issues in commit messages (`Refs #N` / `Closes #N`).
- Keep machine-local or personal workflow notes in a gitignored `AGENTS.local.md` or `CLAUDE.local.md`, never in tracked files.

## Branches and releases

Gated work lands on `main`. Merge short-lived feature branches back within a day or two. Ship unfinished features off. Use a Cargo feature for excluded code (`ai` stays off in the plain build; `sync` and `publish` ship enabled via `default = ["sync", "publish"]` on desktop, with `publish` gated off on Android until mobile auth lands, and offline-only testable via `--no-default-features`), or a runtime flag for unfinished UI. Phone and tablet UI uses `data-platform="android"` until launch. See [mobile.md](docs/mobile.md) and ARCHITECTURE §14 #61.

When stabilizing a release line while forward work continues on `main`, cut at most one active `release/<major>.<minor>` branch for that line's fixes, version bumps, and tags, cherry-pick fixes between `main` and the active release branch, and retire it once the next line ships. Bump the release version on the target release branch (or `main` when releasing directly from `main`) with `bun scripts/bump-version.ts <version>`, run the release gate on that commit, prompt the maintainer with [hand-qa-smoke.md](docs/release/hand-qa-smoke.md) before upload, and have the maintainer publish from tag `v<version>`. The maintainer signs release builds and APKs at a terminal. Keep the updater's `alpha` channel URL, manifests, and download paths stable across alpha, beta, and rc. Follow the [DCO and licence](CONTRIBUTING.md).

## Help and the guide

For a changed feature, update the matching Help entry and the bundled guide scene in both languages in the same change. Call out the copy updates in the summary. Bump `GUIDE_VERSION` when a guide scene changes. Follow the [Help and guide checks](.claude/skills/kalem-verify/SKILL.md#help-and-guide-copy) for copy and Show me targets.

## Disk space

Before a heavy build or test, run `scripts/disk-guard.sh` (on WSL, the disk image lives on Windows `C:`, so the guard checks both `/` and `/mnt/c` when present). Before Android builds, use `scripts/disk-guard.sh --android` and the [Android disk](docs/mobile.md#62-toolchain-and-disk). Stop and report a failed guard. The defaults are 25 GB free per checked desktop mount, 10 GB free on the Android disk, and a 45 GB desktop target cap. The guard trims incremental caches first, then evicts non-debug caches before debug caches in LRU order, and re-checks free space after trimming. It preserves packaged and fixture outputs and records trims in `~/.cache/kalem-check-m1/disk-guard.tsv`. Never run `cargo clean` while an unpublished release is in `release-out/`.

Never copy the repo, a crate, or `node_modules` for an experiment. Use a test in the repository or a scratch crate with `CARGO_TARGET_DIR=$PWD/src-tauri/target`. Clean up your own scratch artifacts when done. `scripts/tidy-tmp.sh` previews old artifacts, and `--apply` clears them while preserving the gate ledger.

## Android devices

Follow [the device access rules](docs/mobile.md#44-agents-and-the-users-own-devices-the-adb-rule). Never uninstall `ink.kalem` on a user-owned device without explicit approval in the current session. Keep logs scoped to Kalem, print only the match count for a canary, and end wireless pairing when done.

## Name data

Generate and check name data with scripts. Report counts and at most about ten examples. Keep long lists of real names out of messages and tool inputs.
