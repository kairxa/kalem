# Security Policy

Kalem is a local-first writing app with optional end-to-end encrypted sync
(Kalem Sync). Security and writer privacy are foundational to the project.

## Reporting a vulnerability

**Please do not report security vulnerabilities in public GitHub issues.**

- **GitHub Security Advisories:** Once the repository is public, use GitHub's
  private vulnerability reporting (**Security -> Advisories -> Report a
  vulnerability**).
- **Email:** Write to [hello@kalem.ink](mailto:hello@kalem.ink) with the subject
  prefix `[SECURITY]` and include reproduction steps, affected version/platform,
  and impact.

We aim to acknowledge reports within **72 hours** and provide a remediation
timeline once the issue is reproduced. Please give us reasonable time to release
a fix before public disclosure.

## Scope

The following areas are in scope:

- **End-to-end encryption & key handling** (`crates/kalem-sync-crypto`,
  `crates/kalem-sync-engine`, OS keychain / Android Keystore sealing, recovery
  kit handling, password wrapping).
- **Plaintext & metadata leakage** (accidental transmission of manuscript
  prose, titles, file names, or keys in network payloads, logs, crash files, or
  the no-AI edition).
- **Signed updater & binary integrity** (Minisign verification, version/channel
  downgrade checks, installer handling).
- **Desktop/mobile sandbox & IPC boundaries** (Tauri capabilities, path
  traversal in project/import/export/research/web-clip paths, XSS in rendered
  previews or Markdown/HTML export).
- **Sync server security** (see `kalem-sync`'s `SECURITY.md` for hosted API,
  auth, and billing-safety guards).

## Security architecture & threat model

- Plain-language security explainer: [`docs/how-your-book-is-locked.md`](docs/how-your-book-is-locked.md)
- Privacy & network surface audit: [`docs/sync-privacy-audit.md`](docs/sync-privacy-audit.md)
- Sync engine invariants & architecture: [`docs/sync.md`](docs/sync.md), [`docs/sync-engine-map.md`](docs/sync-engine-map.md)

### Out of scope

- Compromised local devices (if an attacker already controls your unlocked
  device or OS account, they can read your local project files on disk).
- Losing both your Sync password and your Recovery Kit (by design, neither the
  server nor the maintainer can recover encrypted data).
- Social engineering, phishing, or third-party AI provider policies when using
  the optional AI edition.

## Supported versions

During the `0.1.x` alpha/beta cycle, security fixes are applied to the latest
release on `main`.
