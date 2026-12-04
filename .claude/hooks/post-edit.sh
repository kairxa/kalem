#!/bin/bash
set -uo pipefail
source "$HOME/.cargo/env" 2>/dev/null || true

root=$(cd "$(dirname "$0")/../.." && pwd)
budget=${KALEM_HOOK_BUDGET:-20}
start=$SECONDS
left() { echo $((budget - (SECONDS - start))); }

file=$(python3 -c '
import json, sys
try:
    d = json.load(sys.stdin)
except Exception:
    sys.exit(0)
ti = d.get("tool_input") or {}
print(ti.get("file_path") or ti.get("notebook_path") or "")
' 2>/dev/null)
[ -n "$file" ] || exit 0
case "$file" in /*) ;; *) file="$root/$file" ;; esac
rel=${file#"$root"/}
[ "$rel" != "$file" ] || exit 0
[ -f "$file" ] || exit 0

fail() {
  printf 'post-edit check FAILED for %s:\n%s\n' "$rel" "$1" >&2
  exit 2
}
run() {
  local t; t=$(left)
  [ "$t" -gt 1 ] || return 124
  out=$(timeout "$t" "$@" 2>&1)
}

case "$rel" in
  src/lib/ipc/types/*) exit 0 ;;
  src-tauri/*.rs)
    cd "$root/src-tauri" || exit 0
    run cargo check --all-targets --message-format short -q; rc=$?
    [ $rc = 124 ] && { echo "post-edit: cargo check over ${budget}s budget, skipped" >&2; exit 0; }
    [ $rc = 0 ] || fail "$(grep -E 'error|warning' <<<"$out" | head -40)"
    # Tests of the edited side. The core's behaviour tests live in core::tests::*, apart
    # from the modules they cover, so any core file runs all of core:: (fast once built).
    [[ "$rel" == src-tauri/src/* ]] || exit 0
    case "$rel" in
      src-tauri/src/core/*) filter=core:: ;;
      src-tauri/src/commands/*) filter=commands:: ;;
      src-tauri/src/main.rs) exit 0 ;;
      *) filter="" ;;                      # lib.rs and anything new: every lib test
    esac
    mod=${filter:-all}
    run cargo test --lib -q $filter; rc=$?
    [ $rc = 124 ] && { echo "post-edit: tests for $mod skipped (over budget)" >&2; exit 0; }
    [ $rc = 0 ] || fail "$(grep -E 'panicked|FAILED|failed|error|assert|left:|right:' <<<"$out" | head -40)"
    ;;
  crates/xbuild-spike/*.rs)
    cd "$root/crates/xbuild-spike" || exit 0
    run cargo check -q --message-format short; rc=$?
    [ $rc = 0 ] || [ $rc = 124 ] || fail "$(head -40 <<<"$out")"
    ;;
  e2e/real/*) exit 0 ;;                    # plain JS for Windows node.exe
  e2e/*.ts|playwright.config.ts)
    cd "$root" || exit 0
    run bun x tsc -p e2e/tsconfig.json; rc=$?
    [ $rc = 0 ] || [ $rc = 124 ] || fail "$(head -40 <<<"$out")"
    ;;
  src/*.ts|src/*.svelte)
    cd "$root" || exit 0
    run bun x svelte-check --tsconfig ./tsconfig.json --output machine --fail-on-warnings; rc=$?
    [ $rc = 124 ] && { echo "post-edit: svelte-check over ${budget}s budget, skipped" >&2; exit 0; }
    if [ $rc != 0 ]; then
      # machine format: <ts> ERROR|WARNING "<file>" <line>:<col> "<msg>"
      problems=$(grep -E '^[0-9]+ (ERROR|WARNING) ' <<<"$out" | cut -d' ' -f2-)
      mine=$(grep -F "\"$rel\"" <<<"$problems")
      others=$(grep -vF "\"$rel\"" <<<"$problems" | grep -c . )
      msg=""
      [ -n "$mine" ] && msg+="$(head -30 <<<"$mine")"$'\n'
      [ "$others" -gt 0 ] && msg+="…plus $others problem(s) in other files:"$'\n'"$(grep -vF "\"$rel\"" <<<"$problems" | head -10)"
      [ -n "$problems" ] || msg=$(tail -20 <<<"$out")
      fail "$msg"
    fi
    # The edited test, or the edited module's sibling test.
    test=""
    case "$rel" in
      *.test.ts) test=$rel ;;
      # foo.svelte.ts -> foo.svelte.test.ts (the repo's name), else foo.test.ts
      *.svelte.ts) for t in "${rel%.ts}.test.ts" "${rel%.svelte.ts}.test.ts"; do [ -f "$t" ] && { test=$t; break; }; done ;;
      *.svelte) [ -f "${rel%.svelte}.test.ts" ] && test=${rel%.svelte}.test.ts ;;
      *.ts) [ -f "${rel%.ts}.test.ts" ] && test=${rel%.ts}.test.ts ;;
    esac
    if [ -n "$test" ]; then
      run bun x vitest run "$test"; rc=$?
      [ $rc = 0 ] || [ $rc = 124 ] || fail "$(grep -vE '^\s*$' <<<"$out" | tail -40)"
    fi
    ;;
  *.sh)
    out=$(bash -n "$file" 2>&1) || fail "$out"
    ;;
esac
exit 0
