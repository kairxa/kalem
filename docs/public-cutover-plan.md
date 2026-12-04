# Public v0.1 Root-Commit Cutover Plan (Option A)

**Status:** Approved non-public runbook (execute manually only when ready to publish).
**Goal:** Publish `kairxa/kalem` as a clean, small (~15–25 MB) open-source GitHub repository starting from a single verified v0.1 root commit, while keeping the complete internal development history intact in a private archive repository.

> **Safety rule:** Never run `git filter-repo` or `git push --force` on the internal `main` branch. Treat internal `main` as immutable archive history and build the public repository from a fresh orphan export checkout.

---

## 1. Why a clean root commit

- The internal repository's `.git` directory is ~850 MB, driven primarily by repeated historical updates to Playwright visual baseline PNGs (`e2e/__screenshots__/`).
- Starting the public repository from a single signed-off root commit (`v0.1.0-alpha.N` or `v0.1.0`) gives external contributors a fast ~15–25 MB clone while keeping full commit archaeology available to the maintainer in a private archive repository (e.g. `kairxa/kalem-archive`).

---

## 2. Visual baselines plan (`e2e/__screenshots__/`)

Playwright visual baselines currently total ~100 MB in `HEAD` and are only needed for visual regression runs (`e2e/app/visual.spec.ts`, `e2e/phone/`, `e2e/tablet/`). Before pushing the public root commit, choose one of the two baseline delivery options so PNG binaries do not bloat public git history:

1. **Recommended — External R2 baseline archive (zero Git LFS bandwidth fees):**
   - Upload a versioned tarball `baselines-<sha256>.tar.zst` to Cloudflare R2 (e.g. `dl.kalem.ink/dev/baselines/`).
   - Add `e2e/__screenshots__/` to `.gitignore` in the public export tree and provide a small fetch helper (`scripts/fetch-baselines.sh`) that downloads and verifies the pinned SHA-256 archive when running visual specs locally or in release CI.
2. **Alternative — Git LFS for `e2e/__screenshots__/**/*.png`:**
   - Track `e2e/__screenshots__/**/*.png` via `.gitattributes` + Git LFS before creating the public root commit (note GitHub Free LFS bandwidth/storage caps).

---

## 3. Pre-cutover verification (on internal `main`)

Run these checks on the exact tagged commit intended for public launch:

```bash
# 1. Confirm clean tree (remember docs/launch/ private notes stay untracked and excluded)
git status

# 2. Run the reproducible pre-public audit (secrets, personal paths, required OSS files)
python3 scripts/pre-public-audit.py --self-test
python3 scripts/pre-public-audit.py

# 3. Run the release gate on the exact candidate commit
scripts/disk-guard.sh
scripts/gate.sh --release
```

---

## 4. Exact cutover steps (manual — maintainer only)

### Step A — Preserve full internal history privately

1. On GitHub, rename the existing private repository `kairxa/kalem` -> `kairxa/kalem-archive` (keep it **private**), OR push a full mirror to a new private repository `kairxa/kalem-archive`:
   ```bash
   git push --mirror git@github.com:kairxa/kalem-archive.git
   ```
2. Verify all branches, tags, and commit history are present in `kairxa/kalem-archive`.

### Step B — Build the clean public root-commit repository in a temporary directory

> Do this in a fresh scratch export outside the working tree—never rewrite the internal checkout.

```bash
export PUB_DIR="/tmp/kalem-public-cutover"
rm -rf "$PUB_DIR"
mkdir -p "$PUB_DIR"

# Export ONLY tracked files from the verified release commit (automatically excludes
# untracked docs/launch/ notes, .git/, build artifacts, and local caches).
git archive --format=tar HEAD | tar -x -C "$PUB_DIR"

cd "$PUB_DIR"

# Optional (per §2 above): remove e2e/__screenshots__/ from public git history
# after uploading the verified baseline archive to R2 and adding it to .gitignore.
# rm -rf e2e/__screenshots__
# printf '\ne2e/__screenshots__/\n' >> .gitignore

git init -b main
git add .

# Re-run the audit on the exact staged public export tree (--strict-size enforces
# that visual baselines were moved out before creating the public root commit).
python3 scripts/pre-public-audit.py --strict-size

# Create the single DCO-signed (and optionally GPG-signed) root commit
git commit -s -m "Kalem v0.1 public release"

# Verify repository size before pushing
du -sh .git
git log --stat -n 1 | tail -n 10
```

### Step C — Create and push the public repository

1. Create a new **public** GitHub repository `kairxa/kalem` (empty, no README/license initialized by GitHub).
2. Push the verified root commit and tag:
   ```bash
   git remote add origin git@github.com:kairxa/kalem.git
   git push -u origin main
   git tag -a v0.1.0-alpha.5 -m "Kalem v0.1.0-alpha.5"
   git push origin v0.1.0-alpha.5
   ```
3. Configure GitHub repository settings on `kairxa/kalem`:
   - Enable branch protection on `main` requiring CI (`DCO sign-off`, `Frontend, scripts & hygiene`, `Rust fmt, clippy & tests`).
   - Enable **Private vulnerability reporting** under **Settings -> Code security -> Private vulnerability reporting**.
   - Confirm `LICENSE` (`GPL-3.0-or-later`), `LICENSE-EXCEPTION-APPSTORE.md`, `TRADEMARKS.md`, `SECURITY.md`, `CONTRIBUTING.md`, and `CHANGELOG.md` render cleanly on GitHub.
4. Remove the temporary cutover directory once verified:
   ```bash
   rm -rf "$PUB_DIR"
   ```

---

## 5. Parallel public-launch manual holds

Keep these strictly manual and ordered after the repository cutover:

- [ ] Flip / publish `kairxa/kalem-sync` (`AGPL-3.0-or-later`) after verifying `kalem-sync/scripts/check.sh` and clean config/no-secrets audit.
- [ ] Review and deploy `kalem-site` (`kalem.ink`) once download URLs and legal `[check: ...]` gates (including the 30-day backup drill) are resolved.
- [ ] Apply to **SignPath Foundation** for free open-source Windows code signing once `kairxa/kalem` is public with a signed release pipeline.
- [ ] Complete **Paddle** Merchant of Record / KYC / Indonesian tax & DJKI trademark registration before enabling paid Sync checkout.
