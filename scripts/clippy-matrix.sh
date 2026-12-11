#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/../src-tauri"

case "${1:-}" in
  linux)
    cargo clippy --all-targets -p kalem -p kalem-sync-engine -p kalem-sync-crypto -p kalem-publish-client -p kalem-installer -- -D warnings
    cargo clippy --all-targets -p kalem-installer --no-default-features --features ai -- -D warnings
    cargo clippy --all-targets -p kalem-sync-engine -p kalem-sync-crypto --features kalem-sync-engine/vectors -- -D warnings
    cargo clippy --all-targets --features ai -- -D warnings
    cargo clippy --all-targets --features sync -- -D warnings
    cargo clippy --all-targets --features sync,ai -- -D warnings
    cargo clippy --all-targets --features publish -- -D warnings
    cargo clippy --all-targets --features sync,publish -- -D warnings
    cargo clippy --all-targets --features ai,publish -- -D warnings
    cargo clippy --all-targets --features sync,ai,publish -- -D warnings
    ;;
  windows)
    cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets -p kalem -p kalem-sync-engine -p kalem-sync-crypto -p kalem-publish-client -p kalem-installer -- -D warnings
    cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets -p kalem-installer --no-default-features --features ai -- -D warnings
    cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets --features ai -- -D warnings
    cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets --features sync -- -D warnings
    cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets --features sync,ai -- -D warnings
    cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets --features publish -- -D warnings
    cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets --features sync,publish -- -D warnings
    ;;
  *)
    echo "usage: $0 <linux|windows>" >&2
    exit 2
    ;;
esac
