#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../.."

node_exe='/mnt/c/Program Files/nodejs/node.exe'
build=src-tauri/target/flavours/staging/windows
for required in "$node_exe" "$build/kalem.exe" "$build/run-staging-a.cmd" "$build/run-staging-b.cmd" node_modules/playwright-core/index.mjs; do
  if [[ ! -f "$required" ]]; then
    echo "Missing $required. Install the repo dependencies and run scripts/build-staging.sh windows." >&2
    exit 1
  fi
done
scripts/build-staging.sh --verify-windows

local_app_data=$(cmd.exe /d /c 'echo %LOCALAPPDATA%' < /dev/null 2>/dev/null | tr -d '\r')
local_app_data=$(wslpath -u "$local_app_data")
mkdir -p /tmp/kalem-scratch/7a
shots=$(mktemp -d /tmp/kalem-scratch/7a/run.XXXXXXXX)
workspace=$(mktemp -d "$local_app_data/kalem-staging-e2e.XXXXXXXX")
run_id=${workspace##*.}
trap 'cp -- "$workspace"/kalem-*.log "$shots"/ 2>/dev/null; rm -rf -- "$workspace"' EXIT
cp "$build"/{kalem.exe,run-staging-a.cmd,run-staging-b.cmd} "$workspace/"
for side in a b; do
  sed -i 's|^start "" /wait "%~dp0kalem.exe"|"%~dp0kalem.exe" 2>>"%~dp0kalem-%~2.log"|' "$workspace/run-staging-$side.cmd"
  grep -q 'kalem-%~2.log' "$workspace/run-staging-$side.cmd" || { echo "Could not add the log to run-staging-$side.cmd" >&2; exit 1; }
done
script=$(wslpath -w "$PWD/e2e/real/staging-two-profile.mjs")
playwright=$(wslpath -w "$PWD/node_modules/playwright-core/index.mjs")
echo "Screenshots and report: $shots"
cd "$workspace"
"$node_exe" "$script" "$playwright" "$(wslpath -w "$shots")" "$run_id" < /dev/null
