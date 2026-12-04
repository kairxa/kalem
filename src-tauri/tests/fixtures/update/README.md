# Updater test fixtures (M10): throwaway keys, never a release key

- `test.key` / `test.key.pub` and `foreign.key` / `foreign.key.pub` are **test-only** minisign keys
  (empty password), made with `tauri signer generate --ci -p "" -w`. They sign nothing that ships.
  The shipped `tauri.conf.json` must never hold either public key (`scripts/check-update-config.ts`).
- `blobs/<case>/<setup name>` are 4 KiB stand-ins for a setup, each signed once with the CLI and
  committed with its `.sig`, so `cargo test` never runs bun or the Tauri CLI:

| case | signed by | `--app-version` | file name in the signed comment |
|---|---|---|---|
| `plain-a2` | test | 0.1.0-alpha.2 | `kalem_0.1.0-alpha.2_x64-setup.exe` |
| `ai-a2` | test | 0.1.0-alpha.2 | `kalem-ai_0.1.0-alpha.2_x64-setup.exe` |
| `plain-a1` | test | 0.1.0-alpha.1 | `kalem_0.1.0-alpha.1_x64-setup.exe` (the replay case) |
| `foreign-a2` | foreign | 0.1.0-alpha.2 | `kalem_0.1.0-alpha.2_x64-setup.exe` |
| `nover-a2` | test | none | `kalem_0.1.0-alpha.2_x64-setup.exe` |

To remake one (only if a test needs a new case), from the repo root, in bash:
`TAURI_SIGNING_PRIVATE_KEY_PASSWORD="" node_modules/.bin/tauri signer sign -f src-tauri/tests/fixtures/update/test.key --app-version <v> <file>`
(`bun tauri …` drops an empty `-p ""`, so use the binary and the env var.)
