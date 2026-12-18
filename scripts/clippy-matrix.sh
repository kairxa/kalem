#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/../src-tauri"

case "${1:-}" in
  linux)
    cargo clippy --lib -p kalem-core -p kalem-ai -p kalem-net -p kalem-publish -p kalem -- -D warnings
    cargo clippy --lib -p kalem-core --features sync -- -D warnings
    cargo clippy --lib -p kalem-sync-shell -- -D warnings
    cargo clippy --all-targets -p kalem-core -- -D warnings
    cargo clippy --all-targets -p kalem-core --features sync -- -D warnings
    cargo clippy --all-targets -p kalem-ai -p kalem-net -p kalem-publish -p kalem-publish-client -p kalem-installer -- -D warnings
    cargo clippy --all-targets -p kalem-sync-shell -p kalem-sync-engine -p kalem-sync-crypto -- -D warnings
    cargo clippy --all-targets -p kalem -- -D warnings
    cargo clippy --all-targets -p kalem --no-default-features -- -D warnings
    cargo clippy --all-targets -p kalem-installer --no-default-features --features ai -- -D warnings
    cargo clippy --all-targets -p kalem-sync-engine -p kalem-sync-crypto --features kalem-sync-engine/vectors -- -D warnings
    cargo clippy --all-targets -p kalem --no-default-features --features ai -- -D warnings
    cargo clippy --all-targets -p kalem --no-default-features --features sync -- -D warnings
    cargo clippy --all-targets -p kalem --no-default-features --features publish -- -D warnings
    cargo clippy --all-targets -p kalem --no-default-features --features sync,ai -- -D warnings
    cargo clippy --all-targets -p kalem --no-default-features --features ai,publish -- -D warnings
    cargo clippy --all-targets -p kalem --features sync-test-hooks -- -D warnings
    cargo clippy --all-targets -p kalem --features ai -- -D warnings
    ;;
  windows)
    cargo xwin clippy --target x86_64-pc-windows-msvc --lib -p kalem-core -p kalem-ai -p kalem-net -p kalem-publish -p kalem -- -D warnings
    cargo xwin clippy --target x86_64-pc-windows-msvc --lib -p kalem-core --features sync -- -D warnings
    cargo xwin clippy --target x86_64-pc-windows-msvc --lib -p kalem-sync-shell -- -D warnings
    cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets -p kalem-core -- -D warnings
    cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets -p kalem-core --features sync -- -D warnings
    cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets -p kalem-ai -p kalem-net -p kalem-publish -p kalem-publish-client -p kalem-installer -- -D warnings
    cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets -p kalem-sync-shell -p kalem-sync-engine -p kalem-sync-crypto -- -D warnings
    cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets -p kalem -- -D warnings
    cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets -p kalem --no-default-features -- -D warnings
    cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets -p kalem-installer --no-default-features --features ai -- -D warnings
    cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets -p kalem --no-default-features --features ai -- -D warnings
    cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets -p kalem --no-default-features --features sync -- -D warnings
    cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets -p kalem --no-default-features --features publish -- -D warnings
    cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets -p kalem --no-default-features --features sync,ai -- -D warnings
    cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets -p kalem --no-default-features --features ai,publish -- -D warnings
    cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets -p kalem --features sync-test-hooks -- -D warnings
    cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets -p kalem --features ai -- -D warnings
    ;;
  *)
    echo "usage: $0 <linux|windows>" >&2
    exit 2
    ;;
esac
