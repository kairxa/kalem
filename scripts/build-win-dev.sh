#!/bin/bash
set -euo pipefail
source "$HOME/.cargo/env"
cd "$(dirname "$0")/../src-tauri"
export XWIN_CACHE_DIR="${XWIN_CACHE_DIR:-$HOME/.cache/xwin}"
cargo xwin build --target x86_64-pc-windows-msvc
cd .. && scripts/run-win.sh debug --start
