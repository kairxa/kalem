# How your book is locked

Kalem Sync keeps your books in step across your computers and Android devices. Kalem's server stores your synced copy, but it cannot read it. This page explains what is encrypted, how the keys work, where they live, and what the server can and cannot see.

## What is encrypted before it leaves your device

Every synced file is sealed on your device before anything is sent over the network.

- **Sealed inside encryption:** manuscript scenes, Codex entries, notes, research files, synced History versions and their version titles, book titles, file names, folder paths, device names, and your encryption keys.
- **Opaque storage addresses:** the server does not store files under their real paths or names. Each synced file is stored under a keyed fingerprint derived from its path or internal ID, so the server never sees your folder layout or scene titles.
- **Never uploaded at all:** your local `.git` history folder, local conflict copies, and temporary files stay on your device.
- **Plain files on your device:** on desktop computers, your book stays an ordinary folder of Markdown and YAML files that you can open, back up, or move at any time. On Android, Kalem keeps synced books in its own app folder.

## How the keys and locks work

Kalem uses standard, widely reviewed cryptographic primitives: **XChaCha20-Poly1305** in 64 KiB authenticated chunks, **Argon2id** (64 MiB memory, 3 passes, 4 lanes) for passwords, and **SHA-256** from the RustCrypto ecosystem, alongside the official **BLAKE3** crate. These dependencies are pinned, XChaCha20-Poly1305 is tested against 315 Wycheproof test vectors, and the full derivation and envelope suite is verified against Kalem's contract test vectors. Kalem's own code is the composition around them — the envelope layout, key derivations, context binding, and recovery kit — which has been reviewed internally and fuzz-tested with `cargo-fuzz`. No independent third-party cryptographic audit has been commissioned yet.

1. **Your password never leaves your device.** Argon2id turns your password and login salt into two separate keys locally. Only a sign-in proof key is sent to the server, which stores a peppered hash of it. That proof key checks your sign-in, but it cannot unlock any book or key.
2. **One Account Key, one Project Key per book.** Your second password-derived key unlocks your random 32-byte Account Key on your device. Each synced book gets its own random 32-byte Project Key, sealed by your Account Key. From each Project Key, Kalem derives separate subkeys for file contents, file names, file IDs, and large attachments.
3. **Every piece is bound to its place.** Each encrypted envelope binds its exact book, purpose, and storage slot into the authentication tag. A tampered server cannot move a file into another slot, swap data between books, or silently alter a chunk without the app rejecting it.
4. **Your Recovery Kit is the only backup key.** At sign-up, Kalem generates a 28-character Recovery Key (128 random bits plus a 10-bit typo check) that also unlocks your Account Key. Because Kalem never holds your password or keys, Kalem cannot reset your password. If you lose both your password and your Recovery Kit, nobody — including Kalem — can unlock the synced copy. Local copies on your devices remain untouched.

## Where your keys live

Kalem stores your Account Key and session token in your operating system's credential store — Windows Credential Manager, macOS Keychain, Linux Secret Service (such as GNOME Keyring or KWallet), or Android Keystore (hardware-backed where the device supports it). Keys are never written to a plain file on disk.

If a device is lost or stolen, removing it in **Settings › Sync › Devices** revokes its server access immediately. Files already saved on that device remain there, and the Account Key cached in its keychain still unlocks your synced copy (even though that device can no longer fetch new changes from Kalem's server) until key rotation ("Change keys") ships in a later milestone.

## What the server can and cannot see

**What Kalem's server cannot read:** your manuscript text, Codex, notes, research, synced History drafts or version titles, book titles, file names, folder names, device names, password, or encryption keys.

**What Kalem's server can see (metadata required to run Sync):**

- A keyed fingerprint of your login (never your typed username or random account number).
- Your salt, password and recovery-key check values, and your locked key bundles.
- How many books and files you have, their rough encrypted sizes, whether each item is a file, a large attachment, or a History record, and the day each book was added.
- When sync uploads happen, which reflects when you were active.
- Your devices: how many you have, which operating system each runs, the days each was added and last seen, and a fingerprint of each sign-in token.
- Your daily download total (kept for 2 days in live storage) and running fair-use meter balances (plus the last day an account stayed near its ceiling, if ever).
- Your IP address for rate limiting (held in edge memory for 60 seconds, and at sign-up as a daily-keyed fingerprint kept for 26 hours) and at Cloudflare's network edge to deliver requests and stop attacks.
- Your Kalem version and operating system on Sync requests, checked to turn away versions too old to sync safely and folded into anonymous aggregate counts with no account IDs.
- Billing records: Paddle customer and subscription IDs (when you subscribe through Paddle), subscription status, account creation day, and trial or paid end dates. Redeem codes store only a hash, batch name, created/expiry days, and whether the code was used — never who bought or redeemed it.

## Backups and forward-only recovery

- **Automatic provider restore points:** Cloudflare automatically keeps 30-day restore points of our databases (D1 Time Travel and Durable Object point-in-time recovery) for platform recovery. They hold database records (never encrypted book files), including records of recently deleted accounts until each restore point expires after 30 days, after which they can no longer be restored *(to be confirmed by the 30-day staging drill before Sync launch; if the drill fails, this wording changes)*.
- **No production rollback:** Kalem does not use those restore points to roll back accounts or databases in production, and incident recovery is forward-only. Transparently, "does not roll back" is Kalem's operational policy backed by admin-Worker hard stops in code (both `restore` and production `reconcile` are hard-refused), while Cloudflare's automatic 30-day platform restore points still exist at the provider layer.
- **Deleting your data:** deleting your account in **Settings › Sync** revokes all devices, cancels any Paddle subscription, and erases live database records at once (except that if a Paddle cancellation is still in flight, Kalem keeps only the subscription ID — with no account ID — for at most 7 days until Paddle confirms it); encrypted book files in object storage (which has no versioning) are purged in the background, usually within a day.

For the full legal notice — including the website, problem reports, update checks, and the AI edition — see Kalem's [Privacy Policy](https://kalem.ink/privacy).
