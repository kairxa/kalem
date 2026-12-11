#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/../src-tauri"

run_nonzero() {
  local label=$1 require_ts=$2
  shift 2
  local tmp rc=0 passed ts_passed
  tmp=$(mktemp)
  "$@" 2>&1 | tee "$tmp" || rc=$?
  passed=$(awk '/^test result: ok\. [0-9]+ passed;/ { sum += $4 } END { print sum + 0 }' "$tmp")
  ts_passed=$(grep -c '^test .*export_bindings_.* ok$' "$tmp" 2>/dev/null || true)
  ts_passed=${ts_passed:-0}
  rm -f "$tmp"
  [ "$rc" = 0 ] || return "$rc"
  if [ "${passed:-0}" -le 0 ]; then
    echo "$label: matched 0 tests (fail closed)" >&2
    return 1
  fi
  if [ "$require_ts" = 1 ] && [ "${ts_passed:-0}" -le 0 ]; then
    echo "$label: matched 0 export_bindings_ tests (fail closed)" >&2
    return 1
  fi
}

mode=${1:-}
shift || true

fixtures=""
cap_out=""
seen_out=""
sync_dir=""
no_fake=0

while [ "$#" -gt 0 ]; do
  case "$1" in
    --fixtures) fixtures=$2; shift 2 ;;
    --cap-out) cap_out=$2; shift 2 ;;
    --seen-out) seen_out=$2; shift 2 ;;
    --sync-dir) sync_dir=$2; shift 2 ;;
    --no-fake) no_fake=1; shift ;;
    *) echo "unknown arg: $1" >&2; exit 2 ;;
  esac
done

case "$mode" in
  plain)
    run_nonzero "cargo test (kalem-core)" 1 cargo test -p kalem-core
    run_nonzero "cargo test (kalem)" 0 cargo test -p kalem
    run_nonzero "cargo test (kalem-installer)" 0 cargo test -p kalem-installer
    ;;
  ai)
    run_nonzero "cargo test (kalem-ai)" 1 cargo test -p kalem-ai
    if [ -n "$fixtures" ]; then
      run_nonzero "cargo test (kalem ai)" 0 env KALEM_COMPILE_FIXTURES_OUT="$fixtures" cargo test -p kalem --features ai
    else
      run_nonzero "cargo test (kalem ai)" 0 cargo test -p kalem --features ai
    fi
    run_nonzero "cargo test (kalem-installer ai)" 0 cargo test -p kalem-installer --no-default-features --features ai
    ;;
  sync)
    run_nonzero "cargo test (sync: kalem-core)" 0 cargo test -p kalem-core --features sync --lib -- fs:: project::syncapply project::tests_external tests::disk_hook tests::log_capture tests::conflicts
    shell_tmp=${cap_out:-$(mktemp)}
    rc=0
    if [ "$no_fake" = 1 ]; then
      env -u KALEM_SYNC_REQUIRE_FAKE -u KALEM_SYNC_SEEN_FILE cargo test -p kalem-sync-shell --lib 2>&1 | tee "$shell_tmp" || rc=$?
    else
      cmd=(env KALEM_SYNC_REQUIRE_FAKE=1)
      [ -z "$sync_dir" ] || cmd+=(KALEM_SYNC_DIR="$sync_dir")
      [ -z "$seen_out" ] || cmd+=(KALEM_SYNC_SEEN_FILE="$seen_out")
      cmd+=(cargo test -p kalem-sync-shell --lib)
      "${cmd[@]}" 2>&1 | tee "$shell_tmp" || rc=$?
    fi
    passed=$(awk '/^test result: ok\. [0-9]+ passed;/ { sum += $4 } END { print sum + 0 }' "$shell_tmp")
    [ -n "$cap_out" ] || rm -f "$shell_tmp"
    [ "$rc" = 0 ] || exit "$rc"
    if [ "${passed:-0}" -le 0 ]; then
      echo "cargo test (sync: kalem-sync-shell): matched 0 tests (fail closed)" >&2
      exit 1
    fi
    run_nonzero "cargo test (sync: kalem)" 0 cargo test -p kalem --features sync-test-hooks --lib -- core::guide core::tests::guide commands::project commands::sync sync::command_timing_tests
    ;;
  *)
    echo "usage: $0 <plain|ai|sync> [options]" >&2
    exit 2
    ;;
esac
