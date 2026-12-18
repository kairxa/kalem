#!/usr/bin/env bash
set -euo pipefail

mode=${1:-}
shift || true

fixtures=""
cap_out=""
seen_out=""
sync_dir=""
no_fake=0

resolve_opt_path() {
  local raw=$1
  if [ -z "$raw" ]; then
    printf '%s' ""
  else
    realpath -m "$raw"
  fi
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --fixtures) fixtures=$(resolve_opt_path "$2"); shift 2 ;;
    --cap-out) cap_out=$(resolve_opt_path "$2"); shift 2 ;;
    --seen-out) seen_out=$(resolve_opt_path "$2"); shift 2 ;;
    --sync-dir) sync_dir=$(resolve_opt_path "$2"); shift 2 ;;
    --no-fake) no_fake=1; shift ;;
    *) echo "unknown arg: $1" >&2; exit 2 ;;
  esac
done

cd "$(dirname "$0")/../src-tauri"

run_checked() {
  local label=$1 required_patterns=$2
  shift 2
  local tmp rc=0 passed pat count
  tmp=$(mktemp)
  "$@" 2>&1 | tee "$tmp" || rc=$?
  passed=$(awk '/^test result: ok\. [0-9]+ passed;/ { sum += $4 } END { print sum + 0 }' "$tmp")
  if [ "$rc" != 0 ]; then
    rm -f "$tmp"
    return "$rc"
  fi
  if [ "${passed:-0}" -le 0 ]; then
    rm -f "$tmp"
    echo "$label: matched 0 tests (fail closed)" >&2
    return 1
  fi
  if [ -n "$required_patterns" ]; then
    local -a pats=()
    IFS='|' read -r -a pats <<<"$required_patterns"
    for pat in "${pats[@]}"; do
      count=$(grep -cE "$pat" "$tmp" 2>/dev/null || true)
      count=${count:-0}
      if [ "$count" -le 0 ]; then
        rm -f "$tmp"
        echo "$label: required test pattern '$pat' matched 0 passing tests (fail closed)" >&2
        return 1
      fi
    done
  fi
  rm -f "$tmp"
}

case "$mode" in
  plain)
    run_checked "cargo test (kalem-core)" '^test .*export_bindings_.* ok$|^test events::tests::.* ok$' cargo test -p kalem-core
    run_checked "cargo test (kalem)" '^test commands::.* ok$' cargo test -p kalem
    run_checked "cargo test (kalem offline guide)" '^test core::guide::tests::.* ok$' cargo test -p kalem --no-default-features --lib -- core::guide::tests::
    run_checked "cargo test (kalem-installer)" '' cargo test -p kalem-installer
    ;;
  ai)
    run_checked "cargo test (kalem-ai)" '^test .*export_bindings_.* ok$|^test ai::events::tests::.* ok$' cargo test -p kalem-ai
    if [ -n "$fixtures" ]; then
      run_checked "cargo test (kalem ai)" '^test commands::.* ok$' env KALEM_COMPILE_FIXTURES_OUT="$fixtures" cargo test -p kalem --features ai
    else
      run_checked "cargo test (kalem ai)" '^test commands::.* ok$' cargo test -p kalem --features ai
    fi
    run_checked "cargo test (kalem-installer ai)" '' cargo test -p kalem-installer --no-default-features --features ai
    ;;
  sync)
    core_sync_filters=(fs:: project::syncapply project::tests_external tests::disk_hook tests::log_capture tests::conflicts)
    core_sync_pats=""
    for sel in "${core_sync_filters[@]}"; do
      core_sync_pats="${core_sync_pats:+${core_sync_pats}|}^test ${sel}.* ok$"
    done
    run_checked "cargo test (sync: kalem-core)" "$core_sync_pats" cargo test -p kalem-core --features sync --lib -- "${core_sync_filters[@]}"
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
    kalem_sync_filters=(core::guide core::tests::guide commands::project commands::sync sync::command_timing_tests)
    kalem_sync_pats=""
    for sel in "${kalem_sync_filters[@]}"; do
      kalem_sync_pats="${kalem_sync_pats:+${kalem_sync_pats}|}^test ${sel}.* ok$"
    done
    run_checked "cargo test (sync: kalem)" "$kalem_sync_pats" cargo test -p kalem --no-default-features --features sync-test-hooks --lib -- "${kalem_sync_filters[@]}"
    ;;
  *)
    echo "usage: $0 <plain|ai|sync> [options]" >&2
    exit 2
    ;;
esac
