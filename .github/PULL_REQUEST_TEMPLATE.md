## Summary

- What changed and why:
- Related issue (`Refs #N` or `Closes #N`):

## Checklist

- [ ] Commits are signed off with DCO (`git commit -s`), certifying contribution under `GPL-3.0-or-later` + `LICENSE-EXCEPTION-APPSTORE.md`
- [ ] Local checks pass (`cargo fmt --check`, `cargo clippy`, `cargo test`, `bun run check`, `bun run test`, `bun x knip`, `python3 scripts/check-comments.py`)
- [ ] If user-facing behaviour changed, EN + ID copy, Help (`src/lib/help/entries.json`), and guide scenes (`src-tauri/resources/guide/`) were updated together
- [ ] No AI features, providers, or dependencies were introduced into the plain (`default`) build
