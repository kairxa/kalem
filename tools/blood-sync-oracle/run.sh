#!/usr/bin/env bash
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)

check_trace=""
if [ "$#" -eq 0 ]; then
  :
elif [ "$#" -eq 2 ] && [ "$1" = "--check" ]; then
  if [ -z "$2" ] || [ ! -f "$2" ]; then
    echo "blood-sync-oracle: --check requires an existing JSONL trace file" >&2
    exit 1
  fi
  check_trace=$(realpath -- "$2")
else
  echo "usage: run.sh [--check <trace.jsonl>]" >&2
  exit 1
fi

resolve_blood() {
  if [ "${KALEM_BLOOD_BIN+x}" = "x" ] && [ -n "$KALEM_BLOOD_BIN" ]; then
    if [ -f "$KALEM_BLOOD_BIN" ] && [ -x "$KALEM_BLOOD_BIN" ]; then
      realpath -- "$KALEM_BLOOD_BIN"
      return 0
    fi
    echo "blood-sync-oracle: advisory skip (KALEM_BLOOD_BIN='$KALEM_BLOOD_BIN' is not an executable file; exit 2)" >&2
    return 1
  fi
  if [ -n "${HOME:-}" ] && [ -f "${HOME}/.blood/bin/blood" ] && [ -x "${HOME}/.blood/bin/blood" ]; then
    printf '%s\n' "${HOME}/.blood/bin/blood"
    return 0
  fi
  if command -v blood >/dev/null 2>&1; then
    command -v blood
    return 0
  fi
  echo "blood-sync-oracle: advisory skip (blood toolchain not found; exit 2)" >&2
  return 1
}

if ! BLOOD=$(resolve_blood); then
  exit 2
fi

if ! blood_ver=$("$BLOOD" --version 2>&1); then
  echo "blood-sync-oracle: advisory skip (blood --version failed; exit 2)" >&2
  exit 2
fi
if [ -n "$check_trace" ]; then
  echo "blood-sync-oracle: $blood_ver" >&2
else
  echo "blood-sync-oracle: $blood_ver"
fi

active_ver=$(awk 'NR==1 { print $2 }' <<<"$blood_ver")
if [ -n "${HOME:-}" ] && [ -d "${HOME}/.blood/toolchains" ]; then
  newest_ver=$(ls -1 "${HOME}/.blood/toolchains" 2>/dev/null | sed 's/^v//' | sort -V | tail -n 1 || true)
  if [ -n "$newest_ver" ] && [ -n "$active_ver" ] && [ "$newest_ver" != "$active_ver" ]; then
    higher=$(printf '%s\n%s\n' "$active_ver" "$newest_ver" | sort -V | tail -n 1)
    if [ "$higher" = "$newest_ver" ]; then
      echo "blood-sync-oracle: note: newer Blood toolchain $newest_ver installed (active $active_ver; run 'blood toolchain default $newest_ver')" >&2
    fi
  fi
fi

cd "$here"

if [ -n "$check_trace" ]; then
  "$BLOOD" build blood_sync_oracle.main -o "$here/blood-sync-oracle" >/dev/null || exit 1
  rc=0
  "$here/blood-sync-oracle" "$check_trace" || rc=$?
  if [ "$rc" -ne 0 ]; then
    exit 1
  fi
  exit 0
fi

"$BLOOD" check || exit 1
"$BLOOD" lint || exit 1

test_out=$(BLOOD_NO_VERDICT_CACHE=1 "$BLOOD" test 2>&1) || {
  printf '%s\n' "$test_out" >&2
  exit 1
}
printf '%s\n' "$test_out"
executed=$(sed -n 's/.*executed=\([0-9][0-9]*\).*/\1/p' <<<"$test_out" | tail -n 1)
passed=$(sed -n 's/.*passed=\([0-9][0-9]*\).*/\1/p' <<<"$test_out" | tail -n 1)
failed=$(sed -n 's/.*failed=\([0-9][0-9]*\).*/\1/p' <<<"$test_out" | tail -n 1)
skipped=$(sed -n 's/.*skipped=\([0-9][0-9]*\).*/\1/p' <<<"$test_out" | tail -n 1)
refused=$(sed -n 's/.*refused=\([0-9][0-9]*\).*/\1/p' <<<"$test_out" | tail -n 1)
if [ -z "$executed" ] || [ "$executed" -le 0 ] || [ "$passed" != "$executed" ] || [ "${failed:-1}" != 0 ] || [ "${skipped:-1}" != 0 ] || [ "${refused:-1}" != 0 ]; then
  echo "blood-sync-oracle: FAIL — unexpected Blood test counts (executed=${executed:-?} passed=${passed:-?} failed=${failed:-?} skipped=${skipped:-?} refused=${refused:-?})" >&2
  exit 1
fi

"$BLOOD" build blood_sync_oracle.main -o "$here/blood-sync-oracle" || exit 1

clean_count=0
for clean_path in "$here"/fixtures/clean-*.jsonl; do
  clean_base=$(basename "$clean_path")
  clean_out=$("$here/blood-sync-oracle" "$clean_path" 2>&1) || {
    echo "blood-sync-oracle: FAIL — $clean_base was rejected:" >&2
    printf '%s\n' "$clean_out" >&2
    exit 1
  }
  clean_count=$((clean_count + 1))
  echo "ok   $clean_base ($clean_out)"
done
if [ "$clean_count" -le 0 ]; then
  echo "blood-sync-oracle: FAIL — no clean-*.jsonl fixtures found" >&2
  exit 1
fi

declare -A seen_mutants=()
mutant_count=0

check_mutant() {
  local file=$1 want_code=$2 out="" rc=0 got_codes=""
  out=$("$here/blood-sync-oracle" "$here/fixtures/$file" 2>&1) || rc=$?
  if [ "$rc" -ne 1 ]; then
    echo "blood-sync-oracle: FAIL — mutant $file exited $rc (expected 1)" >&2
    printf '%s\n' "$out" >&2
    exit 1
  fi
  if ! grep -Eq "^FAIL ${want_code} line=[0-9]+: " <<<"$out"; then
    echo "blood-sync-oracle: FAIL — mutant $file did not report anchored invariant $want_code" >&2
    printf '%s\n' "$out" >&2
    exit 1
  fi
  got_codes=$(awk '/^FAIL / { print $2 }' <<<"$out" | sort -u)
  if [ "$got_codes" != "$want_code" ]; then
    echo "blood-sync-oracle: FAIL — mutant $file reported unexpected invariant set [$got_codes] (expected only [$want_code])" >&2
    printf '%s\n' "$out" >&2
    exit 1
  fi
  seen_mutants["$file"]=1
  mutant_count=$((mutant_count + 1))
  echo "ok   mutant $file -> rejected with $want_code"
}

check_mutant mutant-l44-retire.jsonl L44_INCOMPLETE_REMOVE_RETIRE
check_mutant mutant-l44-tomb.jsonl L44_INCOMPLETE_TOMB_ADOPT
check_mutant mutant-l44-outbound-send.jsonl L44_INCOMPLETE_REMOVE_RETIRE
check_mutant mutant-l44-resend-after-delete.jsonl L44_INCOMPLETE_REMOVE_RETIRE
check_mutant mutant-l45-unflushed.jsonl L45_UNFLUSHED_OUTBOUND
check_mutant mutant-l45-resend-unflushed.jsonl L45_UNFLUSHED_OUTBOUND
check_mutant mutant-l45-stale-flush.jsonl L45_UNFLUSHED_OUTBOUND
check_mutant mutant-l45-refused.jsonl L45_REFUSED_LEAK
check_mutant mutant-l45-not-now.jsonl L45_REFUSED_LEAK
check_mutant mutant-l45-not-now-reopen.jsonl L45_REFUSED_LEAK
check_mutant mutant-l45-settle-refused.jsonl L45_REFUSED_LEAK
check_mutant mutant-l46-bind.jsonl L46_PRE_SETTLE_ACTIVATE_OR_BIND
check_mutant mutant-l46-discover-unsettled.jsonl L46_PRE_SETTLE_ACTIVATE_OR_BIND
check_mutant mutant-l46-parent-unpinned.jsonl L46_PRE_SETTLE_ACTIVATE_OR_BIND
check_mutant mutant-l46-ancestor-unsynced.jsonl L46_PRE_SETTLE_ACTIVATE_OR_BIND
check_mutant mutant-l47-keep.jsonl L47_UNPINNED_KEEP_DIR
check_mutant mutant-l47-parent-order.jsonl L47_UNPINNED_KEEP_DIR
check_mutant mutant-l47-sync-before-create.jsonl L47_UNPINNED_KEEP_DIR
check_mutant mutant-l47-stale-durable.jsonl L47_UNPINNED_KEEP_DIR
check_mutant mutant-l47-recreate-ancestor.jsonl L47_UNPINNED_KEEP_DIR
check_mutant mutant-l47-recreate-crash.jsonl L47_UNPINNED_KEEP_DIR
check_mutant mutant-l47-crash-unsynced-ancestor.jsonl L47_UNPINNED_KEEP_DIR
check_mutant mutant-lost-edit.jsonl NO_LOST_EDIT
check_mutant mutant-lost-edit-eof.jsonl NO_LOST_EDIT
check_mutant mutant-lost-edit-clobbered-resave.jsonl NO_LOST_EDIT
check_mutant mutant-empty.jsonl TRACE_PARSE_ERROR
check_mutant mutant-unknown-event.jsonl TRACE_PARSE_ERROR
check_mutant mutant-truncated.jsonl TRACE_PARSE_ERROR
check_mutant mutant-duplicate-key.jsonl TRACE_PARSE_ERROR
check_mutant mutant-unknown-field.jsonl TRACE_PARSE_ERROR
check_mutant mutant-nested-scan.jsonl TRACE_PARSE_ERROR
check_mutant mutant-tab-injection.jsonl TRACE_PARSE_ERROR

for path in "$here"/fixtures/mutant-*.jsonl; do
  base=$(basename "$path")
  if [ -z "${seen_mutants[$base]:-}" ]; then
    echo "blood-sync-oracle: FAIL — unregistered mutant fixture $base in fixtures/" >&2
    exit 1
  fi
done

echo "blood-sync-oracle: PASS (tests=$executed, clean=$clean_count, mutants=${mutant_count}/${mutant_count} caught)"
