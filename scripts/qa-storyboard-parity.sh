#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

count="${1:-500}"
tmp_dir="$(mktemp -d)"
trap 'rm -rf "$tmp_dir"' EXIT
cases_json="$tmp_dir/storyboard-parity.json"

(cd src-tauri && cargo run --quiet --example storyboard_diff_gen -- "$count" "$cases_json")
bun scripts/qa-storyboard-parity.ts "$cases_json"
