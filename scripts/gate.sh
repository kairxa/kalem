#!/bin/bash
set -uo pipefail
for v in $(compgen -e | grep '^LC_'); do unset "$v"; done
export LANG=C.UTF-8 LC_ALL=C.UTF-8 LC_CTYPE=C.UTF-8
source "$HOME/.cargo/env"
cd "$(dirname "$0")/.."
caller_xwin_cache_dir=${XWIN_CACHE_DIR:-}
export XWIN_CACHE_DIR="${XWIN_CACHE_DIR:-$HOME/.cache/xwin}"
export CARGO_TERM_COLOR=never NO_COLOR=1

fast=0 release=0 plan=0 verbose=0 full=0 selftest_only=0 real_disk_only=0 force_android=0 wait=0 keep_going=0
sync_require_fake_env=${KALEM_SYNC_REQUIRE_FAKE:-}
for arg in "$@"; do
  case "$arg" in
    --fast) fast=1 ;;
    --release) release=1 ;;
    --android) force_android=1 ;;
    --real-disk-timing) real_disk_only=1 ;;
    --plan) plan=1 ;;
    --verbose) verbose=1 ;;
    --full) full=1 ;;
    --resume) ;;
    --keep-going) keep_going=1 ;;
    --self-test-inputs) selftest_only=1 ;;
    --wait) wait=4500 ;;
    --wait=*)
      wait=${arg#--wait=}
      [[ "$wait" =~ ^[0-9]+$ ]] || { echo "--wait takes whole seconds: $arg" >&2; exit 2; } ;;
    -h|--help) sed -n '/^# Usage:/,/^#   KALEM_CHECK_STATE/p' "$0"; exit 0 ;;
    *) echo "unknown argument: $arg" >&2; exit 2 ;;
  esac
done

[ "$fast" = 1 ] && [ "$release" = 1 ] && { echo "check-m1: --fast and --release exclude each other" >&2; exit 2; }
if [ "$real_disk_only" = 1 ] && (( fast || release || plan || full || selftest_only || force_android )); then
  echo "check-m1: --real-disk-timing runs on its own" >&2; exit 2
fi

require_idle_for_real_disk_timing() {
  local load="" pressure=""
  local limit=1.50 pressure_limit=0.25
  if [ -r /proc/loadavg ]; then
    read -r load _ </proc/loadavg
  fi
  if ! LC_ALL=C awk -v avg="$load" -v limit="$limit" '
      BEGIN { exit !(avg ~ /^[0-9]+[.][0-9]+$/ && avg + 0 <= limit + 0) }
    '; then
    echo "Real-disk timing tests deferred: wait for an idle machine (1-minute load ${load:-unavailable}; limit $limit)."
    return 75
  fi
  if [ -r /proc/pressure/io ]; then
    pressure=$(LC_ALL=C awk '$1 == "full" {
      for (i = 2; i <= NF; i++) if ($i ~ /^avg10=/) { print substr($i, 7); exit }
    }' /proc/pressure/io)
    if ! LC_ALL=C awk -v avg="$pressure" -v limit="$pressure_limit" '
        BEGIN { exit !(avg ~ /^[0-9]+[.][0-9]+$/ && avg + 0 <= limit + 0) }
      '; then
      echo "Real-disk timing tests deferred: wait for an idle disk (I/O full avg10 ${pressure:-unavailable}; limit $pressure_limit%)."
      return 75
    fi
  fi
  pressure=${pressure:+$pressure%}
  echo "Real-disk timing tests: 1-minute load $load (limit $limit), I/O full avg10 ${pressure:-unavailable} (limit $pressure_limit%)."
}

run_cargo_test_nonzero() {
  local label=$1; shift
  local out rc=0 passed
  out=$(cd src-tauri && "$@" 2>&1) || rc=$?
  printf '%s\n' "$out"
  [ "$rc" = 0 ] || return "$rc"
  passed=$(awk '/^test result: ok\. [0-9]+ passed;/ { sum += $4 } END { print sum + 0 }' <<<"$out")
  if [ "${passed:-0}" -le 0 ]; then
    echo "$label: matched 0 tests (fail closed)" >&2
    return 1
  fi
}

real_disk_timing() {
  require_idle_for_real_disk_timing || return $?
  run_cargo_test_nonzero "real-disk timing (kalem-core)" cargo test -p kalem-core --features sync --lib -- --ignored --test-threads=1 --nocapture timing_tests::real_disk:: || return $?
  run_cargo_test_nonzero "real-disk timing (kalem)" cargo test -p kalem --no-default-features --features sync-test-hooks --lib -- --ignored --test-threads=1 --nocapture timing_tests::real_disk::
}

BUILD_PATHS='^((Cargo|src-tauri/Cargo)\.(toml|lock)|crates/kalem-(core|net|publish|sync-shell|sync-engine|sync-crypto)/(Cargo\.toml|build\.rs)|crates/kalem-(ai|installer)/|\.cargo/config\.toml|src-tauri/(build\.rs|tauri[^/]*\.json|nsis/|capabilities/|resources/ai/|src/lib\.rs|src/(commands/ai|bin)/)|src/lib/(ai/|ipc/types/ai-commands\.ts)|packaging/arch/|scripts/(arch-version\.ts|build-win\.sh|build-stub-win\.sh|build-linux\.sh|build-arch\.sh|build-staging\.sh|build-receipt\.ts|web-build\.ts|check-noai(\.test)?\.ts|release\.ts)|vite\.config|package\.json|bun\.lock)'
ANDROID_PATHS='^(src-tauri/(gen/android/|src/mobile/|tauri\.android\.conf\.json$)|crates/kalem-core/src/platform\.rs$|crates/kalem-net/|crates/kalem-sync-shell/src/(connectivity|staging_file)\.rs$|scripts/(android-[^/]+|web-build\.ts|build-android\.sh|sign-android\.sh|check-android[^/]+)$)'
android_paths_changed() {
  local changed
  changed=$({ git diff --name-only --no-renames HEAD -- . && git ls-files -o --exclude-standard; }) || return 0
  if [ -z "$changed" ]; then
    changed=$(git diff-tree --root -r --no-commit-id --name-only --no-renames -m HEAD) || return 0
  fi
  grep -qE "$ANDROID_PATHS" <<<"$changed"
}
# changed_files_base: ref for BUILD_PATHS: @{upstream}, else merge-base with origin/main (the published baseline).
# Prints "<label>\t<sha>" and returns 0, or returns 1 with neither (fail closed -> builds run).
changed_files_base() {
  local base
  if base=$(git rev-parse -q --verify '@{upstream}' 2>/dev/null) && [ -n "$base" ]; then
    printf 'upstream\t%s\n' "$base"
    return 0
  fi
  if base=$(git merge-base HEAD origin/main 2>/dev/null) && [ -n "$base" ]; then
    printf 'origin/main\t%s\n' "$base"
    return 0
  fi
  return 1
}
# changed_files: what differs from the base (committed, staged, unstaged, untracked); "no-upstream" without one
changed_files() {
  local info base diff_out untracked_out
  info=$(changed_files_base) || { echo no-upstream; return; }
  base=${info#*$'\t'}
  [ -n "$base" ] || { echo no-upstream; return; }
  diff_out=$(git -c core.quotepath=false diff --name-only --no-renames "$base" -- . 2>/dev/null) || { echo no-upstream; return; }
  untracked_out=$(git -c core.quotepath=false ls-files -o --exclude-standard 2>/dev/null) || { echo no-upstream; return; }
  {
    [ -z "$diff_out" ] || printf '%s\n' "$diff_out"
    [ -z "$untracked_out" ] || printf '%s\n' "$untracked_out"
  } | LC_ALL=C sort -u
}
# burn_in_base: what the burn-in compares the tree with: the upstream branch, else the
# merge-base with origin/main, else the merge-base with main. Fails when there is no base
# at all. (The builds decision above falls back only to origin/main, never local main.)
burn_in_base() {
  local base
  base=$(git rev-parse -q --verify '@{upstream}' 2>/dev/null) && [ -n "$base" ] && { printf '%s\n' "$base"; return 0; }
  base=$(git merge-base HEAD origin/main 2>/dev/null) && [ -n "$base" ] && { printf '%s\n' "$base"; return 0; }
  base=$(git merge-base HEAD main 2>/dev/null) && [ -n "$base" ] && { printf '%s\n' "$base"; return 0; }
  return 1
}
# io_full: the IO "full" stall total from /proc/pressure/io (microseconds since boot), or
# nothing when the kernel doesn't report it (non-Linux). The e2e, burn-in and timing-tests
# steps print it before and after, so a red reads as "the disk stood still for N s" from the log alone.
io_full() {
  [ -r /proc/pressure/io ] || return 1
  awk '/^full/ { for (i = 1; i <= NF; i++) if ($i ~ /^total=/) { sub(/^total=/, "", $i); print $i; exit } }' /proc/pressure/io
}
# keep_e2e_artifacts <out-dir> <label> <step>: after a Playwright step (pass or fail),
# copy every failing test's folder (one holding a trace.zip or test-failed-*.png; only
# failing tests leave those: traces are kept on failure only) from that step's output
# dir into the run's own log folder, capped at 200 MB per step. The next Playwright run
# empties its output dir, so without this a red's trace is gone by the next run. Never
# changes the step's result: every failure inside is swallowed (call it with `|| true`).
# Defined up here (like burn_in_base): the inputs self-test below calls it and exits
# before the step functions are defined.
keep_e2e_artifacts() {
  local out=$1 label=$2 step=$3
  shift 3
  local dest log d size kept=0 bytes=0 skipped=0 line
  [ -n "${ran[$step]:-}" ] || return 0
  dest=$logs/e2e-artifacts/$label
  log=$logs/${step//[^a-zA-Z0-9_-]/_}.log
  for out in "$out" "$@"; do
    [ -d "$out" ] || continue
    for d in "$out"/*/; do
      [ -d "$d" ] || continue
      # e2e/meta/guard.spec.ts fails on purpose (it proves the console guard): never a red's evidence
      case $(basename "$d") in meta-guard-*) continue ;; esac
      find "$d" -maxdepth 2 \( -name 'trace.zip' -o -name 'test-failed-*.png' \) -print -quit 2>/dev/null | grep -q . || continue
      size=$(du -sb "$d" 2>/dev/null | cut -f1) || size=0
      case $size in ''|*[!0-9]*) size=0 ;; esac
      if [ $((bytes + size)) -gt 209715200 ]; then skipped=$((skipped + 1)); continue; fi
      mkdir -p "$dest" 2>/dev/null || return 0
      cp -r "${d%/}" "$dest/" 2>/dev/null || continue
      kept=$((kept + 1)); bytes=$((bytes + size))
    done
  done
  if [ "$kept" -gt 0 ]; then
    line="e2e artifacts: kept $kept failing-test folder(s) in $dest"
    echo "$line"; printf '%s\n' "$line" >>"$log" 2>/dev/null || true
  fi
  if [ "$skipped" -gt 0 ]; then
    line="e2e artifacts: skipped $skipped folder(s) over the 200 MB cap ($dest)"
    echo "$line"; printf '%s\n' "$line" >>"$log" 2>/dev/null || true
  fi
  return 0
}
# ---- Opt-in remote Playwright e2e runner (outside the repo) ----
# Reads an optional $state/remote-e2e.conf (default ~/.cache/kalem-check-m1/remote-e2e.conf):
#   runner=/abs/path/to/executable
# Blank lines and `#` comments are ignored; a leading `~/` expands to $HOME/.
# Without the file, `playwright e2e` runs locally unchanged. No env var switches it on.
# When configured, the runner provides `fingerprint` (VM image, Bun/Playwright versions and font
# set hash, hashed into `playwright e2e`'s reuse key only) and `run` (returns 0=PASS, 1=test FAIL,
# 75=host unavailable/preempted -> fall back to local under the local key).
remote_e2e_conf() {
  local s=${state:-${KALEM_CHECK_STATE:-${KALEM_CHECK_LOGS:-${XDG_CACHE_HOME:-$HOME/.cache}/kalem-check-m1}}}
  printf '%s/remote-e2e.conf\n' "$s"
}
# remote_e2e_runner [conf]: prints the executable path (rc 0), rc 1 if conf is absent,
# rc 2 with reason on stderr if conf is invalid or the runner is not executable.
remote_e2e_runner() {
  local conf=${1:-$(remote_e2e_conf)}
  [ -e "$conf" ] || return 1
  if [ ! -f "$conf" ] || [ ! -r "$conf" ]; then
    echo "cannot read $conf" >&2
    return 2
  fi
  local line key val runner=""
  while IFS= read -r line || [ -n "$line" ]; do
    line=${line%$'\r'}
    line=$(sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//' <<<"$line")
    [ -z "$line" ] && continue
    case "$line" in '#'* ) continue ;; esac
    case "$line" in
      *=*)
        key=$(sed -e 's/[[:space:]]*$//' <<<"${line%%=*}")
        val=$(sed -e 's/^[[:space:]]*//' <<<"${line#*=}")
        case "$key" in
          runner) runner=$val ;;
          *) echo "unknown key '$key' in $conf" >&2; return 2 ;;
        esac ;;
      *) echo "invalid line in $conf (expected runner=<path>)" >&2; return 2 ;;
    esac
  done <"$conf"
  if [ -z "$runner" ]; then
    echo "no 'runner=<path>' entry in $conf" >&2
    return 2
  fi
  case "$runner" in
    '~/'*) runner="$HOME/${runner#\~/}" ;;
    */*) ;;
    *)
      echo "runner '$runner' from $conf must be an explicit path (not a bare command name)" >&2
      return 2 ;;
  esac
  local real
  real=$(realpath -- "$runner" 2>/dev/null) || {
    echo "runner '$runner' from $conf cannot be resolved" >&2
    return 2
  }
  if [ ! -f "$real" ] || [ ! -x "$real" ]; then
    echo "runner '$runner' from $conf is missing or not executable" >&2
    return 2
  fi
  printf '%s\n' "$real"
  return 0
}
remote_e2e_file_id() {
  local real
  real=$(realpath -- "$1" 2>/dev/null) || { echo missing; return; }
  sha256sum -- "$real" 2>/dev/null | cut -c1-16
}
remote_e2e_hash_text() {
  printf '%s\n' "$1" | sha256sum | cut -c1-16
}
# remote_e2e_step_key <local-key> <conf> <run-id>: prints the reuse key for `playwright e2e`.
# Returns 1 when conf is absent (local key unchanged), 0 when remote is configured, 2 if conf is invalid.
remote_e2e_step_key() {
  local local_key=$1 conf=$2 run_id=$3 runner rc=0 file_id fp_text fp_hash
  runner=$(remote_e2e_runner "$conf" 2>/dev/null); rc=$?
  if [ "$rc" = 1 ]; then
    printf '%s\n' "$local_key"
    return 1
  fi
  if [ "$rc" != 0 ]; then
    printf '%s-remote-invalid-%s\n' "$local_key" "$run_id"
    return 2
  fi
  file_id=$(remote_e2e_file_id "$runner")
  if fp_text=$("$runner" fingerprint 2>/dev/null) && [ -n "$fp_text" ]; then
    fp_hash=$(remote_e2e_hash_text "$fp_text")
    printf '%s-remote-%s-%s\n' "$local_key" "$file_id" "$fp_hash"
  else
    printf '%s-remote-%s-unmeasured-%s\n' "$local_key" "$file_id" "$run_id"
  fi
  return 0
}
remote_e2e_supports() {
  local runner=$1 cap=$2 caps
  caps=$("$runner" capabilities 2>/dev/null) || return 1
  grep -qxF -- "$cap" <<<"$caps"
}
# remote_e2e_clear_partial: remove partial remote outputs before falling back to local.
remote_e2e_clear_partial() {
  rm -f "$logs"/e2e-inventory.json "$logs"/e2e-changed.json "$logs"/e2e-affected.json "$logs"/e2e-rest.json \
    "$logs"/e2e-shadow.json "$logs"/*-pattern.txt "$logs"/changed-output "$logs"/affected-output \
    "$logs"/main-output "$logs/remote-e2e-fingerprint.txt"
  rm -rf "$logs/.remote-artifacts"
}
# remote_e2e_run_only <runner> <tree-hash> <local-env> <scope...>:
# Runs only the configured remote runner (no local fallback) and returns its exit code.
# Used both by remote_e2e_dispatch (sequential) and by the parallel remote e2e background job.
remote_e2e_run_only() {
  local runner=$1 tree_h=$2 local_env=$3
  shift 3
  local file_id base_env fp_out
  local -a extra=()
  file_id=$(remote_e2e_file_id "$runner")
  base_env="${local_env}-remote-${file_id}"
  fp_out="$logs/remote-e2e-fingerprint.txt"
  rm -f "$fp_out"
  if [ -n "${run:-}" ] && remote_e2e_supports "$runner" session; then
    extra+=(--session "$run")
    : >"$logs/.remote-e2e-session"
  fi
  echo "remote e2e: running via $runner"
  "$runner" run \
    --repo "$PWD" \
    --logs "$logs" \
    --state "$state" \
    --run "$run" \
    --mode "$mode" \
    --tree-hash "$tree_h" \
    --base-env "$base_env" \
    --burn-base "$burn_base" \
    --historical "$historical" \
    --fp-out "$fp_out" \
    "${extra[@]}" \
    -- "$@"
}
# remote_e2e_finalize_or_fallback <runner> <rc> <local-fn> <tree-hash> <local-env> <local-key> <scope...>:
# Evaluates a completed remote runner exit code: writes live fingerprint override on PASS/FAIL,
# or clears partial outputs and falls back to <local-fn> on exit 75 or missing PASS evidence.
remote_e2e_finalize_or_fallback() {
  local runner=$1 rc=$2 local_fn=$3 tree_h=$4 local_env=$5 local_key=$6
  shift 6
  local file_id base_env fp_out live_fp_hash
  file_id=$(remote_e2e_file_id "$runner")
  base_env="${local_env}-remote-${file_id}"
  fp_out="$logs/remote-e2e-fingerprint.txt"
  if [ "$rc" = 75 ]; then
    echo "remote e2e: runner unavailable or preempted (exit 75); falling back to local"
    remote_e2e_clear_partial
    printf '%s\n' "$local_key" >"$logs/.e2e-key-override"
    "$local_fn" "$local_key" "$local_env" "$@"
    return $?
  fi
  if [ "$rc" = 0 ] && { [ ! -s "$fp_out" ] || [ ! -s "$logs/e2e-shadow.json" ]; }; then
    echo "remote e2e: runner exited 0 without fingerprint or e2e-shadow.json; refusing fake PASS and falling back to local"
    remote_e2e_clear_partial
    printf '%s\n' "$local_key" >"$logs/.e2e-key-override"
    "$local_fn" "$local_key" "$local_env" "$@"
    return $?
  fi
  if [ "$rc" = 0 ] && { [ "${mode:-}" != "commit" ] || [ "${historical:-0}" = "1" ] || [ "${KALEM_E2E_FULL:-}" = "1" ]; } && grep -Eq '"filtered"[[:space:]]*:[[:space:]]*true' "$logs/e2e-shadow.json"; then
    echo "remote e2e: full suite was required but runner returned a filtered run; refusing fake PASS and falling back to local"
    remote_e2e_clear_partial
    printf '%s\n' "$local_key" >"$logs/.e2e-key-override"
    "$local_fn" "$local_key" "$local_env" "$@"
    return $?
  fi
  if [ -s "$fp_out" ]; then
    live_fp_hash=$(remote_e2e_hash_text "$(cat "$fp_out")")
    printf '%s\n' "${tree_h}-${base_env}-${live_fp_hash}" >"$logs/.e2e-key-override"
  fi
  return "$rc"
}
# remote_e2e_dispatch <conf> <local-fn> <tree-hash> <local-env> <local-key> <scope...>:
# Runs `playwright e2e` via the configured remote runner, falling back to <local-fn> on exit 75
# (unavailable, unreachable, or preempted) or broken remote config/output, never faking PASS/FAIL.
remote_e2e_dispatch() {
  local conf=$1 local_fn=$2 tree_h=$3 local_env=$4 local_key=$5
  shift 5
  local runner err rc=0
  err=$(remote_e2e_runner "$conf" 2>&1 >/dev/null); rc=$?
  if [ "$rc" = 1 ]; then
    "$local_fn" "$local_key" "$local_env" "$@"
    return $?
  fi
  if [ "$rc" != 0 ]; then
    echo "remote e2e: falling back to local ($err)"
    printf '%s\n' "$local_key" >"$logs/.e2e-key-override"
    "$local_fn" "$local_key" "$local_env" "$@"
    return $?
  fi
  runner=$(remote_e2e_runner "$conf")
  remote_e2e_run_only "$runner" "$tree_h" "$local_env" "$@"
  rc=$?
  remote_e2e_finalize_or_fallback "$runner" "$rc" "$local_fn" "$tree_h" "$local_env" "$local_key" "$@"
}
remote_e2e_review_dispatch() {
  local conf=$1 local_fn=$2 tree_h=$3 local_env=$4 local_key=$5
  shift 5
  local runner err rc=0 file_id fp_out live_fp_hash
  local -a extra=()
  err=$(remote_e2e_runner "$conf" 2>&1 >/dev/null); rc=$?
  if [ "$rc" = 1 ]; then
    "$local_fn"
    return $?
  fi
  if [ "$rc" != 0 ]; then
    echo "remote e2e review: falling back to local ($err)"
    printf '%s\n' "$local_key" >"$logs/.e2e-review-key-override"
    "$local_fn"
    return $?
  fi
  runner=$(remote_e2e_runner "$conf")
  if ! remote_e2e_supports "$runner" playwright-e2e-review; then
    "$local_fn"
    return $?
  fi
  file_id=$(remote_e2e_file_id "$runner")
  fp_out="$logs/remote-e2e-review-fingerprint.txt"
  rm -f "$fp_out" "$logs/review-output" "$logs/.e2e-review-key-override"
  rm -rf "$logs/.remote-review-artifacts"
  if [ -n "${run:-}" ] && remote_e2e_supports "$runner" session; then
    extra+=(--session "$run")
    : >"$logs/.remote-e2e-session"
  fi
  echo "remote e2e review: running via $runner"
  "$runner" run-review \
    --repo "$PWD" \
    --logs "$logs" \
    --run "$run" \
    --fp-out "$fp_out" \
    "${extra[@]}" \
    -- "$@"; rc=$?
  if [ "$rc" = 75 ]; then
    echo "remote e2e review: runner unavailable or preempted (exit 75); falling back to local"
    rm -f "$fp_out" "$logs/review-output"
    rm -rf "$logs/.remote-review-artifacts"
    printf '%s\n' "$local_key" >"$logs/.e2e-review-key-override"
    "$local_fn"
    return $?
  fi
  if [ "$rc" = 0 ] && [ ! -s "$fp_out" ]; then
    echo "remote e2e review: runner exited 0 without fingerprint; refusing fake PASS and falling back to local"
    rm -f "$fp_out" "$logs/review-output"
    rm -rf "$logs/.remote-review-artifacts"
    printf '%s\n' "$local_key" >"$logs/.e2e-review-key-override"
    "$local_fn"
    return $?
  fi
  if [ -s "$fp_out" ]; then
    live_fp_hash=$(remote_e2e_hash_text "$(cat "$fp_out")")
    printf '%s\n' "${tree_h}-${local_env}-remote-${file_id}-${live_fp_hash}" >"$logs/.e2e-review-key-override"
  fi
  return "$rc"
}
# ---- Opt-in remote build runner (outside the repo) ----
# Reads an optional $state/remote-build.conf in the remote-e2e.conf format (runner=<path>,
# blank lines, `#` comments, a leading `~/`). Without the file, the build and Rust steps
# run locally unchanged. When configured, the runner's `fingerprint` output is hashed into
# the supported steps' reuse keys, and `run --step <id> --repo <path>` must leave the step's
# artifacts in this checkout's target/ (remote_build_verify lists them) and return 0=PASS,
# 75=unavailable, busy or preempted (falls back to local under the local key), anything else=FAIL.
declare -A REMOTE_BUILD_ID=(
  ["build-win"]=build-win
  ["build-linux"]=build-linux
  ["staging build order"]=staging-build-order
  ["cargo clippy"]=cargo-clippy
  ["cargo clippy (Windows)"]=cargo-clippy-windows
  ["cargo test (engine)"]=cargo-test-engine
  ["cargo test"]=cargo-test
  ["cargo test --features ai"]=cargo-test-ai
  ["cargo test (sync)"]=cargo-test-sync
  ["xbuild-spike"]=xbuild-spike
)
declare -A REMOTE_BUILD_CAPS=()
REMOTE_BUILD_STATE="" REMOTE_BUILD_RUNNER="" REMOTE_BUILD_FILE_ID="" REMOTE_BUILD_FP_TEXT="" REMOTE_BUILD_ERR="" REMOTE_BUILD_SUFFIX=""
remote_build_conf() {
  local s=${state:-${KALEM_CHECK_STATE:-${KALEM_CHECK_LOGS:-${XDG_CACHE_HOME:-$HOME/.cache}/kalem-check-m1}}}
  printf '%s/remote-build.conf\n' "$s"
}
remote_build_runner() { remote_e2e_runner "${1:-$(remote_build_conf)}"; }
gate_env_vars() {
  env | LC_ALL=C sort |
    grep -E '^(PW_|PWTEST_|PLAYWRIGHT_|KALEM_|TAURI_|VITE_|RUST|CARGO_|XWIN_|NODE_|INSTA_|PROPTEST_|TS_RS_|CI=|TF_BUILD=|TZ=|LANG=|LC_)' |
    grep -vE '^(KALEM_CHECK_STATE|KALEM_CHECK_LOGS|KALEM_ANDROID_ROOT|KALEM_ANDROID_MIN_FREE_GB|KALEM_E2E_OUT|KALEM_E2E_REPORT|KALEM_E2E_PORT|KALEM_E2E_AI_PORT|KALEM_MIN_FREE_GB|KALEM_MAX_TARGET_GB|KALEM_HOOK_BUDGET|KALEM_STOP_MAX_BLOCKS|KALEM_SYNC_''STAGING_SECRET_FILE|KALEM_SYNC_SEEN_FILE|KALEM_SYNC_REQUIRE_FAKE|CARGO_TERM_COLOR|INSTA_UPDATE)=' || true
}
remote_build_env_overrides() {
  local vars env_file
  vars=$(gate_env_vars |
    grep -vE '^(PW_|PWTEST_|PLAYWRIGHT_|KALEM_SYNC_DIR=)' |
    grep -vE '^(LANG|LC_ALL|LC_CTYPE)=C\.UTF-8$' || true)
  if [ "${in_selftest:-0}" = 1 ]; then
    vars=$(printf '%s\n' "$vars" | grep -vE '^(KALEM_FLAVOURS_DIR|KALEM_FLAVOURS_LINUX_DIR|KALEM_FLAVOURS_ARCH_DIR)=' || true)
  fi
  if [ -z "${caller_xwin_cache_dir:-}" ] && [ "${XWIN_CACHE_DIR:-}" = "$HOME/.cache/xwin" ]; then
    vars=$(printf '%s\n' "$vars" | grep -vE '^XWIN_CACHE_DIR=' || true)
  fi
  for env_file in .env.local .env.*.local; do
    if [ -e "$env_file" ]; then
      vars="${vars:+$vars$'\n'}ENV_FILE=$env_file"
    fi
  done
  printf '%s' "$vars"
}
remote_build_supports() {
  case $1 in
    cargo-test|cargo-test-ai|cargo-test-sync)
      [ "${REMOTE_BUILD_CAPS[$1]:-0}" = 1 ] && [ "${REMOTE_BUILD_CAPS[workspace-test-script]:-0}" = 1 ] ;;
    *)
      [ "${REMOTE_BUILD_CAPS[$1]:-0}" = 1 ] ;;
  esac
}
remote_build_init() {
  local conf=$1 run_id=$2 runner err rc=0 fp_hash caps cap env_overrides
  REMOTE_BUILD_STATE="absent" REMOTE_BUILD_RUNNER="" REMOTE_BUILD_FILE_ID="" REMOTE_BUILD_FP_TEXT="" REMOTE_BUILD_ERR="" REMOTE_BUILD_SUFFIX=""
  REMOTE_BUILD_CAPS=()
  err=$(remote_build_runner "$conf" 2>&1 >/dev/null); rc=$?
  if [ "$rc" = 1 ]; then
    return 1
  fi
  if [ "$rc" != 0 ]; then
    REMOTE_BUILD_STATE="invalid"
    REMOTE_BUILD_ERR=$err
    REMOTE_BUILD_SUFFIX="-remote-invalid-$run_id"
    return 2
  fi
  runner=$(remote_build_runner "$conf")
  REMOTE_BUILD_STATE="ok"
  REMOTE_BUILD_RUNNER=$runner
  REMOTE_BUILD_FILE_ID=$(remote_e2e_file_id "$runner")
  if caps=$("$runner" capabilities 2>/dev/null) && [ -n "$caps" ]; then
    while IFS= read -r cap; do
      [ -n "$cap" ] && REMOTE_BUILD_CAPS[$cap]=1
    done <<<"$caps"
  else
    REMOTE_BUILD_CAPS[build-win]=1
    REMOTE_BUILD_CAPS[build-linux]=1
    REMOTE_BUILD_CAPS[staging-build-order]=1
  fi
  env_overrides=$(remote_build_env_overrides)
  if [ -n "$env_overrides" ]; then
    REMOTE_BUILD_CAPS=()
  fi
  if REMOTE_BUILD_FP_TEXT=$("$runner" fingerprint 2>/dev/null) && [ -n "$REMOTE_BUILD_FP_TEXT" ]; then
    fp_hash=$(remote_e2e_hash_text "$REMOTE_BUILD_FP_TEXT")
    REMOTE_BUILD_SUFFIX="-remote-$REMOTE_BUILD_FILE_ID-$fp_hash"
  else
    REMOTE_BUILD_FP_TEXT=""
    REMOTE_BUILD_SUFFIX="-remote-$REMOTE_BUILD_FILE_ID-unmeasured-$run_id"
  fi
  return 0
}
remote_session_end() {
  local build_runner="" e2e_runner=""
  if [ -n "${logs:-}" ] && [ -f "$logs/.remote-build-session" ]; then
    build_runner=${REMOTE_BUILD_RUNNER:-}
    [ -n "$build_runner" ] || build_runner=$(remote_build_runner "$(remote_build_conf)" 2>/dev/null || true)
    if [ -n "$build_runner" ] && [ -n "${run:-}" ]; then
      "$build_runner" end-session --session "$run" >/dev/null 2>&1 || true
    fi
    rm -f "$logs/.remote-build-session"
  fi
  if [ -z "${e2e_bg_pid:-}" ] && [ -n "${logs:-}" ] && [ -f "$logs/.remote-e2e-session" ]; then
    if [ -n "${run:-}" ] && e2e_runner=$(remote_e2e_runner "$(remote_e2e_conf)" 2>/dev/null); then
      "$e2e_runner" end-session --session "$run" >/dev/null 2>&1 || true
    fi
    rm -f "$logs/.remote-e2e-session"
  fi
}
repo_version() { sed -n 's/^  "version": "\(.*\)",$/\1/p' src-tauri/tauri.conf.json; }
# remote_build_clear <id>: empties the step's output folders before the runner fills them, so
# a file found afterwards came from the runner (or the local build), never from an older tree.
# Fails closed if cleanup cannot remove existing files.
remote_build_safe_dir() {
  local root=$1 rel=$2 cur=$1 part
  [ ! -L "$root" ] || { echo "remote build: output root '$root' is a symlink" >&2; return 1; }
  local IFS='/'
  for part in $rel; do
    [ -n "$part" ] || continue
    cur="$cur/$part"
    if [ -L "$cur" ]; then
      echo "remote build: output path '$cur' is a symlink" >&2
      return 1
    fi
  done
  return 0
}
remote_build_clear() {
  local f=${KALEM_FLAVOURS_DIR:-src-tauri/target/flavours} fl=${KALEM_FLAVOURS_LINUX_DIR:-src-tauri/target/flavours-linux}
  local fx=${fixtures:-${KALEM_COMPILE_FIXTURES_OUT:-src-tauri/target/compile-fixtures}}
  local root rel d leftover
  local -a rels=()
  case $1 in
    build-win) root=$f; rels=(plain ai stub) ;;
    build-linux) root=$fl; rels=(plain ai) ;;
    staging-build-order) root=$f; rels=(staging/order) ;;
    cargo-test)
      [ ! -L "$fx" ] || { echo "remote build: compile-fixtures path '$fx' is a symlink" >&2; return 1; }
      rm -rf -- "$fx"
      return 0 ;;
    cargo-test-sync)
      rm -f "$logs/cargo-test-sync.out" "$logs/sync-seen.tsv"
      : >"$logs/sync-seen.tsv"
      return 0 ;;
    cargo-clippy|cargo-clippy-windows|cargo-test-engine|cargo-test-ai|xbuild-spike)
      return 0 ;;
    *) echo "remote build: unknown step id '$1'" >&2; return 1 ;;
  esac
  if [ -z "${KALEM_FLAVOURS_DIR:-}" ] && [ -z "${KALEM_FLAVOURS_LINUX_DIR:-}" ]; then
    local target_real root_real
    target_real=$(realpath -m -- "$PWD/src-tauri/target")
    root_real=$(realpath -m -- "$root")
    case "$root_real" in
      "$target_real"/*) ;;
      *) echo "remote build: output root '$root' escapes src-tauri/target" >&2; return 1 ;;
    esac
  fi
  for rel in "${rels[@]}"; do
    remote_build_safe_dir "$root" "$rel" || return 1
    d="$root/$rel"
    [ -d "$d" ] || continue
    find "$d" -mindepth 1 -maxdepth 1 -exec rm -rf -- {} + || return 1
    leftover=$(find "$d" -mindepth 1 -maxdepth 1 -print -quit) || return 1
    [ -z "$leftover" ] || return 1
  done
}
# remote_build_missing <id>: prints the first expected output that is missing, empty, or a symlink.
remote_build_missing() {
  local f=${KALEM_FLAVOURS_DIR:-src-tauri/target/flavours} fl=${KALEM_FLAVOURS_LINUX_DIR:-src-tauri/target/flavours-linux}
  local fx=${fixtures:-${KALEM_COMPILE_FIXTURES_OUT:-src-tauri/target/compile-fixtures}}
  local v p
  v=$(repo_version)
  local -a want=()
  case $1 in
    build-win) want=("$f/plain/kalem.exe" "$f/plain/kalem_${v}_x64-setup.exe" "$f/plain/build-receipt.json"
      "$f/ai/kalem.exe" "$f/ai/kalem-mcp.exe" "$f/ai/kalem-ai_${v}_x64-setup.exe" "$f/ai/build-receipt.json"
      "$f/stub/kalem-installer.exe" "$f/stub/kalem-ai-installer.exe" "$f/stub/build-receipt.json") ;;
    build-linux) want=("$fl/plain/kalem" "$fl/plain/kalem_${v}_amd64.deb" "$fl/plain/build-receipt.json"
      "$fl/ai/kalem" "$fl/ai/kalem-mcp" "$fl/ai/kalem-ai_${v}_amd64.deb" "$fl/ai/build-receipt.json") ;;
    staging-build-order) want=("$f/staging/order/kalem.exe" "$f/staging/order/plain-control.exe" "$f/staging/order/build-receipt.json") ;;
    cargo-test)
      [ -d "$fx" ] && [ ! -L "$fx" ] && [ -n "$(find "$fx" -type f -name '*.epub' -size +0c -print -quit 2>/dev/null)" ] && return 1
      printf '%s/*.epub\n' "$fx"; return 0 ;;
    cargo-test-sync)
      want=("$logs/cargo-test-sync.out") ;;
    cargo-clippy|cargo-clippy-windows|cargo-test-engine|cargo-test-ai|xbuild-spike)
      return 1 ;;
    *) printf 'an unknown step id %s\n' "$1"; return 0 ;;
  esac
  for p in "${want[@]}"; do
    [ -f "$p" ] && [ ! -L "$p" ] && [ -s "$p" ] || { printf '%s\n' "$p"; return 0; }
  done
  return 1
}
# remote_build_verify_receipts <id>: verifies that every returned artifact matches a build receipt
# bound to the current checkout's source digest and version.
remote_build_verify_receipts() {
  local f=${KALEM_FLAVOURS_DIR:-src-tauri/target/flavours} fl=${KALEM_FLAVOURS_LINUX_DIR:-src-tauri/target/flavours-linux}
  local v
  v=$(repo_version)
  case $1 in
    build-win)
      bun scripts/build-receipt.ts verify --dest "$f/plain" --kind win-plain --version "$v" \
        kalem.exe "kalem_${v}_x64-setup.exe" &&
      bun scripts/build-receipt.ts verify --dest "$f/ai" --kind win-ai --version "$v" \
        kalem.exe kalem-mcp.exe "kalem-ai_${v}_x64-setup.exe" &&
      bun scripts/build-receipt.ts verify --dest "$f/stub" --kind win-stub --version "$v" \
        kalem-installer.exe kalem-ai-installer.exe ;;
    build-linux)
      bun scripts/build-receipt.ts verify --dest "$fl/plain" --kind linux-plain --version "$v" \
        kalem "kalem_${v}_amd64.deb" &&
      bun scripts/build-receipt.ts verify --dest "$fl/ai" --kind linux-ai --version "$v" \
        kalem kalem-mcp "kalem-ai_${v}_amd64.deb" ;;
    staging-build-order)
      bun scripts/build-receipt.ts verify --dest "$f/staging/order" --kind staging-order --version "$v" \
        plain-control.exe kalem.exe ;;
    cargo-clippy|cargo-clippy-windows|cargo-test-engine|cargo-test|cargo-test-ai|cargo-test-sync|xbuild-spike)
      return 0 ;;
    *) return 1 ;;
  esac
}
# remote_build_check <id>: re-runs, on this machine, the checks the local build makes inside
# its own script (the stubs' purity scan, the staging order scan, sync floor); the later gate steps
# (exe + setup exist, both no-AI gates, epubcheck, ts-rs types clean) re-check the rest.
remote_build_check() {
  local f=${KALEM_FLAVOURS_DIR:-src-tauri/target/flavours}
  case $1 in
    build-win) scripts/build-stub-win.sh --verify --dest "$f/stub" ;;
    staging-build-order) bun scripts/check-noai.ts --staging-order "$f/staging/order/plain-control.exe" "$f/staging/order/kalem.exe" ;;
    cargo-test-sync) check_sync_floor "$logs/cargo-test-sync.out" "$logs/sync-seen.tsv" ;;
  esac
}
# remote_build_dispatch <step-name> <local-key> <local command...>: runs the step on the
# configured runner, or the local command when the runner is absent, unsupported, invalid, answers 75,
# drifts in fingerprint, or returns 0 without valid receipt-bound artifacts (then the step
# files under <local-key>, never the remote one).
remote_build_run_only() {
  local name=$1
  local id=${REMOTE_BUILD_ID[$name]:-} runner fp_out
  local -a run_args=()
  [ -n "$id" ] || { echo "remote build: gate bug: '$name' has no runner step id"; return 2; }
  runner=$REMOTE_BUILD_RUNNER
  if ! remote_build_clear "$id"; then
    echo "remote build: cannot clear $id output folders; refusing stale artifacts" >&2
    return 1
  fi
  run_args=(run --step "$id" --repo "$PWD")
  case "$id" in
    build-win|build-linux|staging-build-order)
      run_args+=(--flavour both) ;;
    cargo-test-sync)
      run_args+=(--sync-repo "${REMOTE_SYNC_REPO:-}" --sync-head "${REMOTE_SYNC_HEAD:-}" --cap-out "$logs/cargo-test-sync.out" --seen-out "$logs/sync-seen.tsv") ;;
  esac
  if [ -n "${run:-}" ] && remote_build_supports session; then
    run_args+=(--session "$run")
    : >"$logs/.remote-build-session"
  fi
  if remote_build_supports live-fingerprint; then
    fp_out="$logs/remote-build-fp-$id.txt"
    rm -f "$fp_out"
    run_args+=(--fp-out "$fp_out")
  fi
  echo "remote build: running $id via $runner"
  "$runner" "${run_args[@]}"
}
remote_build_finalize_or_fallback() {
  local name=$1 local_key=$2 rc=$3
  shift 3
  local id=${REMOTE_BUILD_ID[$name]:-} runner file_id fp_text missing override
  local post_file_id post_fp_text fp_out live_fp_text live_fp_hash
  [ -n "$id" ] || { echo "remote build: gate bug: '$name' has no runner step id"; return 2; }
  override="$logs/.remote-build-key-$id"
  fp_out="$logs/remote-build-fp-$id.txt"
  rm -f "$override"
  runner=$REMOTE_BUILD_RUNNER
  file_id=$REMOTE_BUILD_FILE_ID
  fp_text=$REMOTE_BUILD_FP_TEXT
  if [ "$rc" = 0 ]; then
    local post_fp_rc=0
    post_file_id=$(remote_e2e_file_id "$runner")
    if remote_build_supports live-fingerprint; then
      if [ "$post_file_id" != "$file_id" ] || [ ! -s "$fp_out" ]; then
        echo "remote build: runner binary changed or exited 0 without live fingerprint during $id; refusing fake PASS and falling back to local"
      elif missing=$(remote_build_missing "$id"); then
        echo "remote build: runner exited 0 without $missing; refusing fake PASS and falling back to local"
      elif ! remote_build_verify_receipts "$id"; then
        echo "remote build: runner exited 0 with stale or invalid build receipts for $id; refusing fake PASS and falling back to local"
      else
        remote_build_check "$id" || { echo "remote build: $id artifacts from the runner fail the local check"; return 1; }
        live_fp_text=$(cat "$fp_out")
        live_fp_hash=$(remote_e2e_hash_text "$live_fp_text")
        printf '%s-remote-%s-%s\n' "$local_key" "$file_id" "$live_fp_hash" >"$override"
        if [ "$live_fp_text" != "$fp_text" ]; then
          printf '%s\n' "$live_fp_text" >"$logs/.remote-build-live-fp"
          remote_build_apply_live_fp "$live_fp_text"
        fi
        echo "remote build: $id passed on the runner; receipts and artifacts verified here"
        return 0
      fi
    else
      post_fp_text=$("$runner" fingerprint 2>/dev/null) || post_fp_rc=$?
      if [ "$post_fp_rc" != 0 ] || [ "$post_file_id" != "$file_id" ] || [ -z "$fp_text" ] || [ "$post_fp_text" != "$fp_text" ]; then
        echo "remote build: runner binary or fingerprint changed during $id; refusing fake PASS and falling back to local"
      elif missing=$(remote_build_missing "$id"); then
        echo "remote build: runner exited 0 without $missing; refusing fake PASS and falling back to local"
      elif ! remote_build_verify_receipts "$id"; then
        echo "remote build: runner exited 0 with stale or invalid build receipts for $id; refusing fake PASS and falling back to local"
      else
        remote_build_check "$id" || { echo "remote build: $id artifacts from the runner fail the local check"; return 1; }
        echo "remote build: $id passed on the runner; receipts and artifacts verified here"
        return 0
      fi
    fi
  elif [ "$rc" = 75 ]; then
    if remote_build_supports live-fingerprint && [ -s "$fp_out" ]; then
      live_fp_text=$(cat "$fp_out")
      if [ "$live_fp_text" != "$fp_text" ]; then
        printf '%s\n' "$live_fp_text" >"$logs/.remote-build-live-fp"
        remote_build_apply_live_fp "$live_fp_text"
      fi
    fi
    echo "remote build: runner unavailable, busy or preempted (exit 75); falling back to local"
  else
    if remote_build_supports live-fingerprint && [ -s "$fp_out" ]; then
      live_fp_text=$(cat "$fp_out")
      live_fp_hash=$(remote_e2e_hash_text "$live_fp_text")
      printf '%s-remote-%s-%s\n' "$local_key" "$file_id" "$live_fp_hash" >"$override"
      if [ "$live_fp_text" != "$fp_text" ]; then
        printf '%s\n' "$live_fp_text" >"$logs/.remote-build-live-fp"
        remote_build_apply_live_fp "$live_fp_text"
      fi
    fi
    echo "remote build: $id failed on the runner (exit $rc)"
    return "$rc"
  fi
  if remote_build_supports live-fingerprint && [ -s "$fp_out" ]; then
    live_fp_text=$(cat "$fp_out")
    if [ "$live_fp_text" != "$fp_text" ]; then
      printf '%s\n' "$live_fp_text" >"$logs/.remote-build-live-fp"
      remote_build_apply_live_fp "$live_fp_text"
    fi
  fi
  if ! remote_build_clear "$id"; then
    echo "remote build: cannot clear partial $id outputs before local fallback" >&2
    return 1
  fi
  printf '%s\n' "$local_key" >"$override"
  win_a_target_join_wait
  timing_prebuild_join
  "$@"
}
remote_build_apply_live_fp() {
  local live_fp=$1 live_h s prev_fp=${REMOTE_BUILD_FP_TEXT:-}
  [ -n "$live_fp" ] || return 0
  [ "$live_fp" != "$prev_fp" ] || return 0
  live_h=$(remote_e2e_hash_text "$live_fp")
  REMOTE_BUILD_FP_TEXT=$live_fp
  REMOTE_BUILD_SUFFIX="-remote-${REMOTE_BUILD_FILE_ID}-${live_h}"
  for s in "${!REMOTE_BUILD_ID[@]}"; do
    if [ -n "${step_local_key[$s]:-}" ] && [ -z "${ran[$s]:-}" ]; then
      stepkey0[$s]="${step_local_key[$s]}${REMOTE_BUILD_SUFFIX}"
    fi
  done
  if [ -n "$prev_fp" ] && [ "${#reused_remote_build_steps[@]}" -gt 0 ]; then
    REMOTE_BUILD_DRIFT_MSG="   !! remote build fingerprint drifted mid-run after reusing: ${reused_remote_build_steps[*]} (re-run now that the live fingerprint cache is refreshed)"
    echo "$REMOTE_BUILD_DRIFT_MSG"
    failed=1
  fi
}
remote_build_sync_live_fp() {
  if [ -n "${logs:-}" ] && [ -s "$logs/.remote-build-live-fp" ] && [ "${tree_changed:-0}" = 0 ]; then
    remote_build_apply_live_fp "$(cat "$logs/.remote-build-live-fp")"
  fi
  if [ -n "${REMOTE_BUILD_DRIFT_MSG:-}" ]; then
    echo "$REMOTE_BUILD_DRIFT_MSG"
    REMOTE_BUILD_DRIFT_MSG=""
  fi
}
remote_build_dispatch() {
  local name=$1 local_key=$2
  shift 2
  local id=${REMOTE_BUILD_ID[$name]:-} conf rc=0 override
  [ -n "$id" ] || { echo "remote build: gate bug: '$name' has no runner step id"; return 2; }
  override="$logs/.remote-build-key-$id"
  rm -f "$override"
  if [ -z "$REMOTE_BUILD_STATE" ]; then
    conf=$(remote_build_conf)
    remote_build_init "$conf" "${run:-dispatch}" || true
  fi
  if [ "$REMOTE_BUILD_STATE" = "absent" ]; then
    win_a_target_join_wait
    timing_prebuild_join
    "$@"
    return $?
  fi
  if [ "$REMOTE_BUILD_STATE" = "ok" ] && ! remote_build_supports "$id"; then
    win_a_target_join_wait
    timing_prebuild_join
    "$@"
    return $?
  fi
  if [ "$REMOTE_BUILD_STATE" != "ok" ]; then
    echo "remote build: falling back to local ($REMOTE_BUILD_ERR)"
    printf '%s\n' "$local_key" >"$override"
    win_a_target_join_wait
    timing_prebuild_join
    "$@"
    return $?
  fi
  remote_build_run_only "$name"; rc=$?
  remote_build_finalize_or_fallback "$name" "$local_key" "$rc" "$@"
}
win_a_target_join_wait() {
  if [ -n "${win_a_target_pid:-}" ]; then
    wait "$win_a_target_pid" 2>/dev/null || true
    win_a_target_pid=""
  fi
}
timing_prebuild_join() {
  if [ -n "${timing_prebuild_pid:-}" ]; then
    wait "$timing_prebuild_pid" 2>/dev/null || true
    timing_prebuild_pid=""
    timing_prebuild_done=1
  fi
}
# ---- The sibling checkout (kalem-sync) beside this repo: the gate tests its HEAD ----
# The sync tests run against the sibling's fake, so `cargo test (sync)` materialises the
# sibling's committed HEAD as a detached worktree and points the harness at it
# (KALEM_SYNC_DIR), then removes the worktree: uncommitted sibling edits never reach what
# runs, and the step's reuse key is that HEAD (a contract bump re-runs it).
# KALEM_SYNC_DIR points elsewhere; the default is the checkout beside this repo. A dirty
# sibling prints one loud line, never a failure. Defined up here (like burn_in_base):
# --plan and the inputs self-test call them and exit before the steps are defined.
sync_sibling() {
  if [ -n "${KALEM_SYNC_DIR:-}" ]; then
    printf '%s\n' "$KALEM_SYNC_DIR"
    return
  fi
  local direct common alt
  direct=$(realpath -m "$PWD/../kalem-sync")
  if [ -e "$direct" ] || [ -L "$direct" ]; then
    printf '%s\n' "$direct"
    return
  fi
  common=$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null || true)
  if [ -n "$common" ]; then
    alt=$(realpath -m "$(dirname "$common")/../kalem-sync")
    if [ -e "$alt" ] || [ -L "$alt" ]; then
      printf '%s\n' "$alt"
      return
    fi
  fi
  printf '%s\n' "$direct"
}
# sibling_head: the sibling's HEAD sha, or nothing when there is no commit to test
# (absent, not a repo, or no commit yet).
sibling_head() {
  local sib
  sib=$(sync_sibling)
  [ -d "$sib" ] || return 1
  git -C "$sib" rev-parse HEAD 2>/dev/null || return 1
}
# sibling_dirty: the sibling's tree holds staged, unstaged or untracked (non-ignored)
# changes. Only meaningful with a HEAD (the step and --plan check that first).
sibling_dirty() {
  [ -n "$(git -C "$(sync_sibling)" status --porcelain 2>/dev/null)" ]
}
# sibling_hash: the HEAD sha plus the content of the listed sibling paths at that commit
# (the fake, the contract, the manifests it resolves: ls-tree blob ids, exactly what the
# worktree below materialises), `none` when the sibling is absent, `nogit-<run>` when it
# holds no commit to test (never reused: as tree_hash without git).
sibling_hash() {
  local sib head
  sib=$(sync_sibling)
  [ -d "$sib" ] || { echo none; return; }
  head=$(git -C "$sib" rev-parse HEAD 2>/dev/null) || { printf 'nogit-%s\n' "${run:-plan}"; return; }
  printf '%s-%s\n' "$head" "$(git -C "$sib" ls-tree -r "$head" -- fake contract package.json bun.lock 2>/dev/null | sha256sum | cut -d' ' -f1)"
}
# sync_fake_mode: `strict` whenever the sibling path exists (directory, file, or symlink),
# in --release, when KALEM_SYNC_SERVE_PATH is set, or when the caller explicitly passed
# KALEM_SYNC_REQUIRE_FAKE=1; `no-sibling` only for non-release contributor runs when absent.
sync_fake_mode() {
  local sib
  sib=$(sync_sibling)
  if [ -e "$sib" ] || [ -L "$sib" ] || [ "${release:-0}" = 1 ] || [ "${sync_require_fake_env:-}" = 1 ] || [ -n "${KALEM_SYNC_SERVE_PATH:-}" ]; then
    echo strict
  else
    echo no-sibling
  fi
}
# sync_step_suffix: combines fake mode and sibling hash for `cargo test (sync)`'s reuse key so
# a contributor no-sibling PASS (`no-sibling-none`) can never be reused under --release or
# explicit KALEM_SYNC_REQUIRE_FAKE=1 (`strict-none`), or once a sibling checkout is added.
sync_step_suffix() {
  printf '%s-%s\n' "$(sync_fake_mode)" "$(sibling_hash)"
}
# sync_head_prepare <sib>: materialise the sibling's HEAD as a detached worktree and print
# its path. The worktree lives in the sibling's git dir (kalem-gate-head under
# --git-common-dir): inside .git, so it never dirties the sibling's status (kalem-sync's
# .gitignore covers no scratch dir of ours), while bun still resolves <sib>/node_modules
# walking up from it (the fake imports only zod, @noble/hashes and node builtins beside
# its relative files). A stale worktree of ours from a killed run is removed first (our
# path only). Touches neither the sibling's working tree, index nor branches. Fails when
# there is no HEAD or the worktree disagrees with it.
sync_head_prepare() {
  local sib=$1 head wt got
  head=${2:-$(git -C "$sib" rev-parse HEAD 2>/dev/null)} || return 1
  [ -n "$head" ] || return 1
  wt=$(git -C "$sib" rev-parse --path-format=absolute --git-common-dir 2>/dev/null)/kalem-gate-head || return 1
  git -C "$sib" worktree remove --force "$wt" >/dev/null 2>&1 || true
  git -C "$sib" worktree prune >/dev/null 2>&1 || true
  git -C "$sib" worktree add --detach "$wt" "$head" >&2 || return 1
  got=$(git -C "$wt" rev-parse HEAD 2>/dev/null) || { sync_head_cleanup "$sib" "$wt"; return 1; }
  [ "$got" = "$head" ] || { echo "sync_head_prepare: $wt is at ${got:-<none>}, want $head" >&2; sync_head_cleanup "$sib" "$wt"; return 1; }
  printf '%s\n' "$wt"
}
# sync_head_cleanup <sib> <worktree>: remove our worktree and prune it. Never fails.
sync_head_cleanup() {
  git -C "$1" worktree remove --force "$2" >/dev/null 2>&1 || true
  git -C "$1" worktree prune >/dev/null 2>&1 || true
}
publish_sibling() {
  if [ -n "${KALEM_PUBLISH_DIR:-}" ]; then
    printf '%s\n' "$KALEM_PUBLISH_DIR"
    return
  fi
  local direct common alt
  direct=$(realpath -m "$PWD/../kalem-publish")
  if [ -e "$direct" ] || [ -L "$direct" ]; then
    printf '%s\n' "$direct"
    return
  fi
  common=$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null || true)
  if [ -n "$common" ]; then
    alt=$(realpath -m "$(dirname "$common")/../kalem-publish")
    if [ -e "$alt" ] || [ -L "$alt" ]; then
      printf '%s\n' "$alt"
      return
    fi
  fi
  printf '%s\n' "$direct"
}
publish_sibling_head() {
  local sib
  sib=$(publish_sibling)
  [ -d "$sib" ] || return 1
  git -C "$sib" rev-parse HEAD 2>/dev/null || return 1
}
publish_sibling_dirty() {
  [ -n "$(git -C "$(publish_sibling)" status --porcelain 2>/dev/null)" ]
}
publish_sibling_hash() {
  local sib head
  sib=$(publish_sibling)
  [ -d "$sib" ] || { echo none; return; }
  head=$(git -C "$sib" rev-parse HEAD 2>/dev/null) || { printf 'nogit-%s\n' "${run:-plan}"; return; }
  printf '%s-%s\n' "$head" "$(git -C "$sib" ls-tree -r "$head" -- fake contract wrangler.api.jsonc package.json bun.lock 2>/dev/null | sha256sum | cut -d' ' -f1)"
}
publish_step_suffix() {
  printf '%s\n' "$(publish_sibling_hash)"
}
# check_sync_floor <cargo-output> <seen-file> [floor-dir]: the fake-backed floor
# over a passed `cargo test (sync)` (docs/sync-e3.md D6.1), run by the step itself
# and reading tracked files: never one cargo test, never a number in this script.
# <cargo-output> holds cargo's output (the `test … ok` lines); <seen-file> is the
# file KALEM_SYNC_SEEN_FILE named (each fake-backed test's harness appends its
# fake's /test/seen rows there as `method<TAB>route<TAB>status[<TAB>code]`, the
# code left out when null). [floor-dir] (default crates/kalem-sync-shell/src/hosted_fake)
# holds the tracked floor: `floor-count` (the number of
# `test hosted_fake::… ok` lines) and `floor.tsv` (appendix B's F rows as
# method, route, status, code, one per line, an optional `method…` header first).
# A missing floor file means a floor of zero. Before commit 5 neither file exists
# and no fake-backed test runs: that prints `floor: none yet (E3 commit 5)` and
# passes, loudly. Anything else short of the floor fails naming the gap. Trailing
# whitespace is ignored on both sides (a code-less row may or may not keep its
# trailing tab); blank lines are skipped.
check_sync_floor() {
  local cap=$1 seen=$2 dir=${3:-crates/kalem-sync-shell/src/hosted_fake}
  local have=0 want row norm total=0 bad=0 seen_norm
  if [ ! -d "$dir" ]; then
    echo "floor: directory $dir missing (fail closed)"
    return 1
  fi
  have=$(grep -c '^test hosted_fake::.* ok$' "$cap" 2>/dev/null || true)
  have=${have:-0}
  if [ ! -f "$dir/floor-count" ] && [ ! -f "$dir/floor.tsv" ] && [ "$have" = 0 ]; then
    if [ "${KALEM_SYNC_REQUIRE_FAKE:-0}" = 1 ] || [ "$dir" = "crates/kalem-sync-shell/src/hosted_fake" ]; then
      echo "floor: floor-count and floor.tsv missing in $dir (fail closed)"
      return 1
    fi
    echo "floor: none yet (E3 commit 5)"
    return 0
  fi
  if [ -f "$dir/floor-count" ]; then
    want=$(sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//' "$dir/floor-count")
    case $want in ''|*[!0-9]*)
      echo "floor: $dir/floor-count holds '${want:-<empty>}', not a number"; return 1 ;;
    esac
  else
    echo "floor: $dir/floor-count missing (fail closed)"
    return 1
  fi
  if [ "$want" -le 0 ]; then
    echo "floor: $dir/floor-count must be positive (got $want)"
    return 1
  fi
  if [ "$have" != "$want" ]; then
    echo "floor: $have hosted_fake tests ok, floor-count says $want"
    return 1
  fi
  echo "floor: $have/$want hosted_fake tests ok"
  if [ ! -r "$dir/floor.tsv" ]; then
    echo "floor: $dir/floor.tsv missing or unreadable (fail closed)"
    return 1
  fi
  if ! seen_norm=$(sed -e 's/[[:space:]]*$//' "$seen" 2>/dev/null); then
    echo "floor: $seen unreadable (fail closed)"
    return 1
  fi
  while IFS= read -r row || [ -n "$row" ]; do
    norm=$(sed -e 's/[[:space:]]*$//' <<<"$row")
    [ -z "$norm" ] && continue
    case $norm in method*) continue ;; esac
    total=$((total + 1))
    grep -qxF -- "$norm" <<<"$seen_norm" || { echo "floor: row not seen: $norm"; bad=1; }
  done <"$dir/floor.tsv"
  if [ "$total" -le 0 ]; then
    echo "floor: $dir/floor.tsv has 0 required rows (fail closed)"
    return 1
  fi
  [ "$bad" = 0 ] && echo "floor: $total/$total floor.tsv rows seen"
  return "$bad"
}
check_banned_test_features() {
  local text=$1 rc=0
  grep -qE '\[([^]]*,)?(test-hooks|sync-test-hooks|tomb-proof-for-tests|sim)(,[^]]*)?\]' <<<"$text" || rc=$?
  [ "$rc" = 1 ]
}
# tree_hash [pathspec...]: the content of every tracked file (index blob ids plus unstaged changes,
# binary included; never HEAD's id) and every untracked file that is not ignored, within the pathspecs (the whole tree without any:
# positive pathspecs narrow, a lone `:!` excludes from everything). Without git it is unique
# per run, so reuse never trusts anything. Untracked names go through NUL (`-z`, `sort -z`,
# `xargs -0`): with the default quotepath a non-ASCII name (the repo has café.md-style fixtures)
# comes out quoted, hash-object fails on it, and every later file is hashed by name only.
# Defined up here (Sync E3 commit G moved it): the step keys below and the self-test need
# it before the run state exists.
tree_hash() {
  git rev-parse --git-dir >/dev/null 2>&1 || { printf 'nogit-%s\n' "$run"; return; }
  tree_manifest "$@" | sha256sum | cut -d' ' -f1
}

# Shared with the shadow comparison, which verifies the exact manifest against the gate key.
tree_manifest() {
  local -a scope=(.)
  [ "$#" = 0 ] || scope=("$@")
  # Content, never the commit id: every tracked file as "path<TAB>mode blob", where the blob is the
  # index's for a file the work tree leaves alone and `git hash-object` of the work tree's file
  # (with the same filters `git add` applies) where it differs; a deleted file is left out, as
  # after staging the deletion; then untracked files. So the same content hashes the same whether
  # it is unstaged, staged, or committed, and a commit that changes nothing a step reads keeps
  # its key (a key that held HEAD's id voided every reuse at every commit, 2026-10-31).
  local mods f
  # raw names (-z), never git's quoted form: a quoted name would fail the existence test below
  mods=$(git diff --name-only -z -- "${scope[@]}" 2>/dev/null |
    while IFS= read -r -d '' f; do
      if [ -e "$f" ] || [ -L "$f" ]; then
        printf '%s\t%s %s\n' "$f" "$( { [ -x "$f" ] && [ ! -L "$f" ]; } && echo 100755 || { [ -L "$f" ] && echo 120000 || echo 100644; })" \
          "$(git hash-object -- "$f" 2>/dev/null || echo unreadable)"
      else
        printf '%s\tdeleted\n' "$f"
      fi
    done)
  # Untracked files are listed exactly like tracked ones ("path<TAB>mode blob", the blob from
  # `git hash-object`), so a new file keys the same untracked, staged, and committed (hashing it
  # with sha256sum made every first commit of a new file void the reuse of each step that reads it).
  local untracked
  untracked=$(git ls-files -z -o --exclude-standard -- "${scope[@]}" 2>/dev/null |
    while IFS= read -r -d '' f; do
      [ -e "$f" ] || [ -L "$f" ] || continue
      printf '%s\t%s %s\n' "$f" "$( { [ -x "$f" ] && [ ! -L "$f" ]; } && echo 100755 || { [ -L "$f" ] && echo 120000 || echo 100644; })" \
        "$(git hash-object -- "$f" 2>/dev/null || echo unreadable)"
    done)
  {
    {
      git ls-files -s -z -- "${scope[@]}" 2>/dev/null | tr '\0' '\n' |
        awk -v mods="$mods" '
          BEGIN { n = split(mods, L, "\n"); for (i = 1; i <= n; i++) { if (L[i] == "") continue; t = index(L[i], "\t"); M[substr(L[i], 1, t - 1)] = substr(L[i], t + 1) } }
          { t = index($0, "\t"); split(substr($0, 1, t - 1), a, " "); p = substr($0, t + 1)
            if (p in M) { if (M[p] != "deleted") print p "\t" M[p] } else print p "\t" a[1] " " a[2] }'
      [ -z "$untracked" ] || printf '%s\n' "$untracked"
    } | LC_ALL=C sort
  }
}
builds=0 builds_why=
if [ "$fast" = 1 ]; then builds_why="--fast"
elif [ "$release" = 1 ]; then builds=1 builds_why="--release"
else
  changed_base_info=$(changed_files_base 2>/dev/null || true)
  changed_base_label=${changed_base_info%%$'\t'*}
  changed=$(changed_files)
  if [ "$changed" = no-upstream ]; then builds=1 builds_why="no upstream branch or origin/main to compare with"
  else
    hits=$(grep -E "$BUILD_PATHS" <<<"$changed" || true)
    if [ -n "$hits" ]; then
      builds=1 builds_why="the change touches $(wc -l <<<"$hits") build path(s) since ${changed_base_label:-upstream}: $(head -5 <<<"$hits" | paste -sd' ')$([ "$(wc -l <<<"$hits")" -gt 5 ] && echo ' ...')"
    else
      changed_count=$(printf '%s\n' "$changed" | grep -c . || true)
      builds_why="no build path in the change ($changed_count file(s) since ${changed_base_label:-upstream})"
    fi
  fi
fi
mode=$([ "$fast" = 1 ] && echo fast || { [ "$release" = 1 ] && echo release || echo commit; })

android_policy=skip
if [ "$force_android" = 1 ] || [ "$fast" = 0 ] || android_paths_changed; then
  android_policy=required
fi

# ---- per-step inputs: a PASS stands for the files its step reads, not the whole tree ----
# (user, 2026-10-31: a one-line fix must not cost a full gate). inputs_of <step> prints the
# git pathspecs of the files that step reads, one per line, derived from its command, the
# scripts it calls and the files those read (see each arm's reason). A step's PASS is reused
# while THOSE files are byte-identical, with the same env, mode and maker/reader files as
# before. When in doubt a path is included; scripts/check-m1.sh is in every set, because each
# step's command lives here. `update config` scans every tracked file for a secret key, and the
# self-test scans the tree for paths the steps read (below), and `dead code` reads every source file
# and manifest, so all three keep the whole tree (`.`). The narrowed sets list the docs they
# read: docs/themes.md for Vitest and timing, and docs/sync-engine-map.md for sync legibility.
# An unknown step gets `.`.
# Fail-safe defaults (2026-10-31: hand-written allowlists fail open): every set other than `.`
# also holds all root files (`:(glob)*`: Cargo-adjacent configs, package files, vite/ts/svelte
# configs, index.html, .gitattributes), both cargo config dirs (a `[patch]` or `rustflags` there
# changes what `cargo tree` and the builds see) and the Vite env files (`:(glob).env*`), minus the
# seven root docs by name (AGENTS, CLAUDE, CONTRIBUTING, FEATURES, LICENSE, README, SPEC: no step reads
# them, proven by grep and the scanner; a new root *.md stays covered by the glob and reruns:
# fail closed).
# A new root file, cargo config or .env then reruns every narrowed step instead of none. Docs stay
# excluded per step. Vitest and timing tests list docs/themes.md for tokens.test.ts.
# Sync legibility lists docs/sync-engine-map.md. Keep every narrowed set multi-positive: git empties a lone directory
# positive combined with any exclude (measured 2026-10-31: `src-tauri/resources` + one exclude
# lists nothing); the self-test asserts every set lists its files.
SELF=scripts/gate.sh
inputs_of() {
  case $1 in
    "update config"|"step inputs self-test"|"dead code"|"comment ratchet")
      # the secret scan reads every tracked file; the self-test's path scanner reads the tests
      # and the Rust sources; knip and cargo-machete read every source file and manifest (job 7b):
      # all three must rerun on any tree change (dead code takes ~4 s)
      printf '%s\n' .; return ;;
    "sync legibility")
      printf '%s\n' scripts/check-sync-legibility.py scripts/oracle-excuses.json \
        crates/kalem-sync-engine/src crates/kalem-sync-crypto/src crates/kalem-core/src crates/kalem-ai/src/ai \
        crates/kalem-sync-shell/src src-tauri/src/commands \
        docs/sync-engine-map.md docs/sync-oracle-excuses.md clippy.toml "$SELF" ;;
    "cargo fmt --check")
      printf '%s\n' src-tauri crates/kalem-core crates/kalem-ai crates/kalem-net crates/kalem-publish crates/kalem-sync-shell crates/kalem-sync-engine crates/kalem-sync-crypto crates/kalem-publish-client crates/kalem-installer package.json src/lib/ipc/sync-args.json "$SELF" ':(glob)crates/*' ':(exclude)src-tauri/gen/android' ;;
    "cargo clippy"|"cargo clippy (Windows)")
      printf '%s\n' src-tauri crates/kalem-core crates/kalem-ai crates/kalem-net crates/kalem-publish crates/kalem-sync-shell crates/kalem-sync-engine crates/kalem-sync-crypto crates/kalem-publish-client crates/kalem-installer package.json src/lib/ipc/sync-args.json scripts/clippy-matrix.sh "$SELF" ':(glob)crates/*' ':(exclude)src-tauri/gen/android' ;;
    "cargo clippy (Android)")
      printf '%s\n' src-tauri crates/kalem-core crates/kalem-net crates/kalem-sync-shell crates/kalem-sync-engine crates/kalem-sync-crypto crates/kalem-publish crates/kalem-publish-client src/lib/ipc/sync-args.json scripts/check-android.sh \
        scripts/android-env.sh scripts/disk-guard.sh "$SELF" ':(glob)crates/*' ':(exclude)src-tauri/gen/android' \
        ':(exclude)crates/kalem-sync-engine/src/sim' ;;
    "android gradle")
      printf '%s\n' src-tauri crates/kalem-core crates/kalem-net crates/kalem-sync-shell crates/kalem-sync-engine crates/kalem-sync-crypto crates/kalem-publish crates/kalem-publish-client scripts/check-android.sh scripts/android-env.sh \
        scripts/disk-guard.sh scripts/check-android-backup.py scripts/check-android-config.ts scripts/android-version.ts "$SELF" \
        ':(exclude)crates/kalem-sync-engine/src/sim' ;;
    "cargo test"|"cargo test --features ai"|"ts-rs types clean")
      printf '%s\n' src-tauri crates/kalem-core crates/kalem-ai crates/kalem-net crates/kalem-publish crates/kalem-publish-client \
        crates/kalem-sync-shell crates/kalem-sync-engine crates/kalem-sync-crypto crates/kalem-installer src/lib/ipc/types package.json \
        src/lib/research/opens.ts src/lib/ipc/sync-args.json src/dev/sync-fixtures.json src/dev/sync-strength.json \
        e2e/fixtures/images scripts/test-workspace.sh "$SELF" ':(exclude)src-tauri/gen/android' \
        ':(exclude)crates/kalem-sync-engine/src/sim' ;;
    "cargo test (publish)")
      printf '%s\n' src-tauri crates/kalem-core crates/kalem-net crates/kalem-publish crates/kalem-publish-client src/lib/ipc/types package.json \
        src/lib/research/opens.ts e2e/fixtures/images "$SELF" ':(exclude)src-tauri/gen/android' \
        ':(exclude)src-tauri/src/sync' ':(exclude)src-tauri/src/commands/sync.rs' ;;
    "cargo test (engine)")
      printf '%s\n' crates/kalem-sync-engine crates/kalem-sync-crypto src-tauri/Cargo.toml "$SELF" ;;
    "cargo test (sync)")
      printf '%s\n' src-tauri crates/kalem-core crates/kalem-net crates/kalem-sync-shell crates/kalem-sync-engine crates/kalem-sync-crypto src/lib/ipc/types package.json \
        src/lib/research/opens.ts src/lib/ipc/sync-args.json src/dev/sync-fixtures.json \
        src/dev/sync-state-fixtures.json src/dev/sync-transcripts src/dev/sync-strength.json e2e/fixtures/images scripts/test-workspace.sh "$SELF" ':(exclude)src-tauri/gen/android' ;;
    "no openssl"|"updater deps")
      printf '%s\n' src-tauri/Cargo.toml Cargo.lock crates/kalem-core crates/kalem-ai crates/kalem-net crates/kalem-publish crates/kalem-sync-shell crates/kalem-sync-engine crates/kalem-sync-crypto crates/kalem-publish-client crates/kalem-installer \
        .cargo/config.toml "$SELF" ':(exclude)crates/kalem-sync-engine/src/sim' ;;
    "no-AI deps")
      printf '%s\n' src-tauri/Cargo.toml Cargo.lock crates/kalem-core crates/kalem-ai crates/kalem-net crates/kalem-publish crates/kalem-sync-shell crates/kalem-sync-engine crates/kalem-sync-crypto crates/kalem-publish-client \
        src-tauri/src/sync src-tauri/src/commands/sync.rs src-tauri/src/commands/publish.rs \
        .cargo/config.toml "$SELF" ':(exclude)crates/kalem-sync-engine/src/sim' ;;
    "sans-IO sync")
      printf '%s\n' crates/kalem-sync-engine crates/kalem-sync-crypto src-tauri/Cargo.toml "$SELF" ;;
    "sync wasm32")
      printf '%s\n' crates/kalem-sync-engine crates/kalem-sync-crypto src-tauri/Cargo.toml "$SELF" \
        ':(exclude)crates/kalem-sync-engine/src/sim' ;;
    "no-sync deps")
      printf '%s\n' crates/kalem-core crates/kalem-ai crates/kalem-net crates/kalem-publish crates/kalem-sync-shell crates/kalem-sync-engine crates/kalem-sync-crypto crates/kalem-publish-client src-tauri/Cargo.toml scripts/build-win.sh scripts/build-stub-win.sh \
        scripts/build-linux.sh scripts/build-arch.sh scripts/build-mac.sh scripts/build-android.sh scripts/release.ts \
        ':(glob)src-tauri/[tT]auri*' "$SELF" ':(exclude)crates/kalem-sync-engine/src/sim' ;;
    "svelte-check")
      # tsconfig's set (src/**, the vite and svelte configs), whose static imports reach the
      # src-tauri jsons; the preprocess reads the vite config; resolution reads the package files
      printf '%s\n' src src-tauri/resources src-tauri/tests/fixtures tsconfig.json vite.config.ts \
        svelte.config.js package.json bun.lock "$SELF" ;;
    "e2e typecheck")
      # e2e/tsconfig (e2e/**, the playwright configs, mock-ipc) over the root tsconfig, following
      # static imports into src/ and the src-tauri jsons; tsc executes nothing, so no
      # runtime-read files (design-demos, tauri.conf.json, public/, index.html)
      printf '%s\n' e2e src src-tauri/resources src-tauri/tests/fixtures tsconfig.json e2e/tsconfig.json \
        playwright.config.ts playwright.e2e-build.config.ts vite.config.ts e2e/vite.e2e.config.ts svelte.config.js package.json bun.lock "$SELF" ;;
    "vitest"|"timing tests (JS)")
      # src/**/*.test.ts, whose static imports and readFileSyncs reach the src-tauri jsons,
      # public/theme-boot.js and design-demos/3-designer.html; the mock globs the templates;
      # tokens.test.ts checks docs/themes.md, index.test.ts reads guide.rs, mock-import.test.ts the
      # import insta snapshots, the theme tests e2e/fixtures/themes, boot.test.ts index.html
      printf '%s\n' src public src-tauri/resources src-tauri/tests/fixtures docs/themes.md \
        src-tauri/src/core/guide.rs crates/kalem-core/src/tests/snapshots e2e/fixtures index.html \
        crates/kalem-publish-client/tests/fixtures/slugs.json \
        tools/packs/id-grammar-rules.json design-demos/3-designer.html vite.config.ts \
        svelte.config.js tsconfig.json package.json bun.lock "$SELF" ;;
    "i18n lint")
      printf '%s\n' scripts src src-tauri/src crates/kalem-core/src crates/kalem-ai/src crates/kalem-net/src crates/kalem-publish/src crates/kalem-sync-shell/src src-tauri/resources src-tauri/tests/fixtures src-tauri/tauri.conf.json src-tauri/gen/android/gradle/wrapper \
        e2e/real/startup.js e2e/affected-specs.ts e2e/risk-order.ts e2e/shadow-result.ts \
        crates/kalem-sync-engine/src/lib.rs crates/kalem-sync-crypto .oxlintrc.json tsconfig.json package.json bun.lock "$SELF" ;;
    "names dataset")
      printf '%s\n' scripts/check-names.ts src-tauri/resources/names.v1.json "$SELF" ;;
    "timing tests (Rust: core)")
      printf '%s\n' src-tauri crates/kalem-core crates/kalem-ai crates/kalem-net crates/kalem-publish crates/kalem-publish-client \
        crates/kalem-sync-shell crates/kalem-sync-engine crates/kalem-sync-crypto src/lib/ipc/types package.json \
        src/lib/research/opens.ts src/lib/ipc/sync-args.json src/dev/sync-fixtures.json e2e/fixtures/images "$SELF" \
        ':(exclude)src-tauri/gen/android' ;;
    "timing tests (Rust: sync)")
      printf '%s\n' src-tauri crates/kalem-core crates/kalem-net crates/kalem-sync-shell crates/kalem-sync-engine crates/kalem-sync-crypto src/lib/ipc/types package.json \
        src/lib/research/opens.ts src/lib/ipc/sync-args.json src/dev/sync-fixtures.json \
        src/dev/sync-state-fixtures.json src/dev/sync-transcripts src/dev/sync-strength.json e2e/fixtures/images "$SELF" \
        ':(exclude)src-tauri/gen/android' ':(exclude)src-tauri/src/commands/publish.rs' ;;
    "exe + setup exist")
      # the ls of the flavour outputs is inline here (it judges build outputs through files_id,
      # not the tree, but keeps the fail-safe defaults like every narrowed set)
      printf '%s\n' "$SELF" ;;
    "epubcheck")
      # the script (self-test, then the jar) over the fixture EPUBs (files_id)
      printf '%s\n' scripts/epubcheck.sh "$SELF" ;;
    "playwright e2e"|"playwright burn-in"|"playwright e2e review"|"playwright perf")
      # the mock Vite servers serve src/, public/ and index.html; the mock globs the templates and
      # imports the src-tauri jsons; helpers read the fixtures, beats and tauri.conf.json (CSP);
      # fidelity.spec reads the design-demos mockup; baselines live under e2e/. No Rust runs.
      printf '%s\n' e2e src public index.html src-tauri/resources src-tauri/tests/fixtures \
        src-tauri/tauri.conf.json design-demos vite.config.ts e2e/vite.e2e.config.ts svelte.config.js \
        tsconfig.json e2e/tsconfig.json playwright.config.ts playwright.e2e-build.config.ts package.json bun.lock scripts/fetch-baselines.sh "$SELF" ;;
    "web build")
      # vite bundles index.html and the src/ graph (whose static imports reach the src-tauri
      # resources; the dead mock-ipc branch still parses the fixture jsons) and copies public/
      printf '%s\n' src public index.html src-tauri/resources src-tauri/tests/fixtures vite.config.ts \
        svelte.config.js tsconfig.json package.json bun.lock scripts/web-build.ts "$SELF" ;;
    "bundle")
      # the script over the dist outputs (files_id), reading the AI command names for the startup-set check
      printf '%s\n' scripts/check-bundle.ts src/lib/ipc/types/ai-commands.ts "$SELF" ;;
    "no-AI dist"|"no-AI gate"|"no-AI gate (Linux)"|"no-AI gate (Arch)")
      # the script over the build outputs (files_id), reading the marker sources: the command lists,
      # the AI and app-wide strings, the AI prompts and the test-key pubs, and importing release.ts
      # (the update endpoints, job 5); the engine joins fail closed (its strings ship in the binary
      # it is compiled into), excluding src/sim/ which is never compiled into shipped binaries
      printf '%s\n' scripts/check-noai.ts scripts/release.ts scripts/arch-version.ts scripts/build-receipt.ts src-tauri/tauri.conf.json src/lib/ipc/types src/lib/ai/i18n src/lib/i18n src/lib/sync/i18n src/lib/publish/i18n \
        src-tauri/resources/ai src-tauri/tests/fixtures/update crates/kalem-sync-engine crates/kalem-sync-crypto crates/kalem-publish-client "$SELF" \
        ':(exclude)crates/kalem-sync-engine/src/sim' ;;
    "staging build order")
      printf '%s\n' scripts/build-staging.sh scripts/build-receipt.ts scripts/disk-guard.sh scripts/check-noai.ts scripts/release.ts scripts/arch-version.ts \
        src-tauri crates/kalem-core crates/kalem-net crates/kalem-publish crates/kalem-sync-shell crates/kalem-sync-engine crates/kalem-sync-crypto crates/kalem-publish-client src/lib/ipc/sync-args.json "$SELF" \
        ':(exclude)src-tauri/gen/android' ':(exclude)crates/kalem-sync-engine/src/sim' ;;
    "build-win")
      printf '%s\n' scripts/build-win.sh scripts/build-stub-win.sh scripts/build-receipt.ts scripts/web-build.ts crates/kalem-installer \
        src public index.html src-tauri crates/kalem-core crates/kalem-ai crates/kalem-net crates/kalem-publish crates/kalem-sync-shell crates/kalem-sync-engine crates/kalem-sync-crypto crates/kalem-publish-client vite.config.ts \
        svelte.config.js tsconfig.json package.json bun.lock "$SELF" ':(exclude)src-tauri/gen/android' \
        ':(exclude)crates/kalem-sync-engine/src/sim' ;;
    "build-linux")
      printf '%s\n' src public index.html src-tauri crates/kalem-core crates/kalem-ai crates/kalem-net crates/kalem-publish crates/kalem-sync-shell crates/kalem-sync-engine crates/kalem-sync-crypto crates/kalem-publish-client vite.config.ts \
        svelte.config.js tsconfig.json package.json bun.lock scripts/build-linux.sh scripts/build-receipt.ts scripts/web-build.ts \
        scripts/disk-guard.sh "$SELF" ':(exclude)src-tauri/gen/android' \
        ':(exclude)crates/kalem-sync-engine/src/sim' ;;
    "build-arch")
      printf '%s\n' src public index.html src-tauri crates/kalem-core crates/kalem-ai crates/kalem-net crates/kalem-publish crates/kalem-sync-shell crates/kalem-sync-engine crates/kalem-sync-crypto crates/kalem-publish-client vite.config.ts \
        svelte.config.js tsconfig.json package.json bun.lock scripts/arch-version.ts scripts/build-arch.sh scripts/build-receipt.ts scripts/web-build.ts \
        scripts/disk-guard.sh packaging/arch "$SELF" ':(exclude)src-tauri/gen/android' \
        ':(exclude)crates/kalem-sync-engine/src/sim' ;;
    "xbuild-spike")
      printf '%s\n' crates/xbuild-spike crates/kalem-core/src/project/gitattributes.txt "$SELF" ;;
    *) printf '%s\n' .; return ;;
  esac
  printf '%s\n' ':(glob)*' ':(exclude)AGENTS.md' ':(exclude)CLAUDE.md' ':(exclude)CONTRIBUTING.md' ':(exclude)FEATURES.md' \
    ':(exclude)LICENSE' ':(exclude)README.md' ':(exclude)SPEC.md' .cargo ':(glob).env*'
}

# every step the gate can run, in run order (the start-of-run keys, --plan, the self-test)
FAST_STEPS=("step inputs self-test" "cargo fmt --check" "sync legibility" "comment ratchet" "update config" "i18n lint" "names dataset" "dead code"
  "cargo clippy" "cargo clippy (Windows)" "cargo clippy (Android)"
  "cargo test (engine)" "cargo test (publish)" "cargo test" "cargo test --features ai" "no openssl" "no-AI deps" "sans-IO sync" "sync wasm32" "no-sync deps"
  "updater deps"
  "ts-rs types clean" "svelte-check" "e2e typecheck" "vitest" "timing tests (Rust: core)" "timing tests (Rust: sync)" "timing tests (JS)")
# The first seven steps are quick checks. A red one stops the run unless --keep-going.
COMMIT_ONLY_STEPS=("android gradle" "cargo test (sync)" "epubcheck" "playwright e2e" "playwright burn-in" "web build" "bundle" "no-AI dist")
BUILD_STEPS=("build-win" "exe + setup exist" "no-AI gate")
RELEASE_ONLY_STEPS=("playwright e2e review" "playwright perf" "build-linux" "no-AI gate (Linux)" "build-arch" "no-AI gate (Arch)" "xbuild-spike" "staging build order")
ALL_STEPS=("${FAST_STEPS[@]}" "${COMMIT_ONLY_STEPS[@]}" "${BUILD_STEPS[@]}" "${RELEASE_ONLY_STEPS[@]}")
declare -A stepkey0=()
declare -A step_local_key=()

if [ "$plan" = 1 ]; then
  echo "mode:   $mode"
  echo "android: $android_policy (clippy$([ "$fast" = 1 ] || echo ' and Gradle'))"
  echo "builds: $([ "$builds" = 1 ] && echo yes || echo no) ($builds_why)"
  case $mode in
    fast) echo "steps:  the fast steps (the inputs self-test, Rust incl. clippy for Windows, frontend, timing)" ;;
    commit) echo "steps:  the fast steps, cargo test (sync), epubcheck, playwright e2e, playwright burn-in, web build, bundle, no-AI dist$([ "$builds" = 1 ] && echo ', build-win, exe + setup exist, no-AI gate')" ;;
    release) echo "steps:  the fast steps, cargo test (sync), epubcheck, playwright e2e, playwright burn-in, playwright e2e review, playwright perf, web build, bundle, no-AI dist, build-win, exe + setup exist, no-AI gate, build-linux, no-AI gate (Linux), build-arch, no-AI gate (Arch), xbuild-spike, staging build order" ;;
  esac
  if [ "$release" = 1 ]; then
    echo "timing: simulated and real-disk Sync autosave tests (real disk needs 1-minute load at or below 1.50)"
  else
    echo "timing: simulated Sync autosave tests"
  fi
  echo "reuse:  the default: a step whose inputs (below) are unchanged since its last PASS is reused; --full forces every step"
  sib_path=$(sync_sibling) sib_head=$(sibling_head 2>/dev/null || true)
  if [ -z "$sib_head" ]; then
    if [ -d "$sib_path" ]; then
      echo "sibling: $sib_path (no HEAD to test: 'cargo test (sync)' runs the live tree and always re-runs)"
    else
      if [ "$(sync_fake_mode)" = strict ]; then
        echo "sibling: $sib_path (absent: strict mode requires kalem-sync; set KALEM_SYNC_DIR to point at kalem-sync)"
      else
        echo "sibling: $sib_path (absent: contributor fallback runs non-fake Sync tests with a WARN and skips hosted-fake conformance; set KALEM_SYNC_DIR to point at kalem-sync or KALEM_SYNC_REQUIRE_FAKE=1 to fail closed)"
      fi
    fi
  elif sibling_dirty; then
    echo "sibling: $sib_path (HEAD $sib_head; tree dirty; keys 'cargo test (sync)' only)"
  else
    echo "sibling: $sib_path (HEAD $sib_head; tree clean; keys 'cargo test (sync)' only)"
  fi
  remote_conf=$(remote_e2e_conf)
  if remote_runner=$(remote_e2e_runner "$remote_conf" 2>/dev/null); then
    e2e_caps="playwright e2e"
    remote_e2e_supports "$remote_runner" playwright-e2e-review && e2e_caps="$e2e_caps, playwright e2e review"
    echo "remote e2e: $remote_runner (from $remote_conf; keys $e2e_caps, falls back to local)"
  elif [ -e "$remote_conf" ]; then
    echo "remote e2e: invalid config at $remote_conf (will fall back to local)"
  else
    echo "remote e2e: off (no $remote_conf)"
  fi
  remote_conf=$(remote_build_conf)
  if remote_build_init "$remote_conf" plan >/dev/null 2>&1; then
    build_caps=$(printf '%s\n' "${!REMOTE_BUILD_CAPS[@]}" | LC_ALL=C sort | paste -sd, - | sed 's/,/, /g')
    [ -n "$build_caps" ] || build_caps="none (host env overrides active: running locally)"
    echo "remote build: $REMOTE_BUILD_RUNNER (from $remote_conf; capabilities: $build_caps; falls back to local)"
  elif [ -e "$remote_conf" ]; then
    echo "remote build: invalid config at $remote_conf (will fall back to local)"
  else
    echo "remote build: off (no $remote_conf)"
  fi
  echo "inputs: (each step's PASS stands for these paths being byte-identical)"
  plan_list=("${FAST_STEPS[@]}")
  [ "$mode" = fast ] || plan_list+=("${COMMIT_ONLY_STEPS[@]}")
  { { [ "$mode" = commit ] && [ "$builds" = 1 ]; } || [ "$mode" = release ]; } && plan_list+=("${BUILD_STEPS[@]}")
  [ "$mode" = release ] && plan_list+=("${RELEASE_ONLY_STEPS[@]}")
  for s in "${plan_list[@]}"; do printf '  %-24s %s\n' "$s" "$(inputs_of "$s" | paste -sd' ' -)"; done
  exit 0
fi

# The gate never runs with its own guards off: a focused test, a single perf sample or a forced
# snapshot pass checks less than the gate claims, and the ledger would record it as a PASS.
if [ -n "${PW_ALLOW_ONLY:-}" ]; then
  echo "check-m1: unset PW_ALLOW_ONLY: the gate must fail on a focused test (.only)" >&2; exit 2
fi
if [ -n "${KALEM_PERF_SAMPLES:-}" ] && ! { [[ "$KALEM_PERF_SAMPLES" =~ ^[0-9]+$ ]] && [ "$KALEM_PERF_SAMPLES" -ge 3 ]; }; then
  echo "check-m1: KALEM_PERF_SAMPLES must be a whole number >= 3 (got '$KALEM_PERF_SAMPLES')" >&2; exit 2
fi
# The wall-clock budget tests run alone, in their own step; with KALEM_TIMING set, vitest would also
# run them in its parallel run, where they fail on load, not on the code.
if [ -n "${KALEM_TIMING:-}" ]; then
  echo "check-m1: unset KALEM_TIMING: the timing tests run alone in their own step" >&2; exit 2
fi
for v in INSTA_FORCE_PASS INSTA_FORCE_UPDATE; do
  case "${!v:-}" in ''|0|false) ;; *) echo "check-m1: unset $v: snapshot mismatches must fail" >&2; exit 2 ;; esac
done
# The sync fixtures are compared, never written, by the gate (S11): with the
# write var set, `cargo test` would rewrite them and skip the comparison.
if [ -n "${KALEM_SYNC_FIXTURES_WRITE:-}" ]; then
  echo "check-m1: unset KALEM_SYNC_FIXTURES_WRITE: the gate compares the sync fixtures, never writes them" >&2; exit 2
fi
# insta must not write .snap.new files into the tree (a mismatch fails either way); Playwright
# gets --update-snapshots=none below for the same reason.
export INSTA_UPDATE=no

# ---- run state: one owner, one run dir, an append-only ledger ----
# Every step's result is appended to the ledger as it finishes, so a run that is killed, or
# that went red on a flake, keeps its evidence; a re-run then reuses the rest and re-runs only what is still red.
state=${KALEM_CHECK_STATE:-${KALEM_CHECK_LOGS:-${XDG_CACHE_HOME:-$HOME/.cache}/kalem-check-m1}}
# alpha-3: the default moved out of /tmp (a reboot wiped it, and with it every step's reuse). The first
# run with the new default carries the old ledger over, once; the old run logs stay where they were.
if [ -z "${KALEM_CHECK_STATE:-}${KALEM_CHECK_LOGS:-}" ] && [ ! -e "$state/history.tsv" ] &&
  [ -s "${TMPDIR:-/tmp}/kalem-check-m1/history.tsv" ]; then
  mkdir -p "$state" && cp "${TMPDIR:-/tmp}/kalem-check-m1/history.tsv" "$state/history.tsv" &&
    echo "check-m1: carried the ledger over from ${TMPDIR:-/tmp}/kalem-check-m1 to $state" >&2
fi
# the self-test's stand-in folders are never honoured from the environment in a real run (the self-test
# sets them inline for its own subshells only)
unset KALEM_FLAVOURS_DIR KALEM_FLAVOURS_LINUX_DIR KALEM_DIST_DIR KALEM_DIST_AI_DIR
# Only the e2e runner sets a phase filter or reuses the builds it just made.
unset KALEM_E2E_PREVIEW_ONLY KALEM_E2E_PHASE_PATTERN

# (tree_hash lives with the early helpers above: --plan prints the sibling id through it.)
# src_id: the same without the generated IPC types, which cargo test rewrites while the gate
# runs. types_id covers those; check_tree compares both, the types outside cargo test's window.
src_id() { tree_hash ':!src/lib/ipc/types'; }
types_id() { find src/lib/ipc/types -type f -print0 2>/dev/null | LC_ALL=C sort -z | xargs -0 -r sha256sum | sha256sum | cut -c1-16; }

# env_id: what changes a step's verdict without changing the tree: the toolchains, the installed
# packages, ignored env files Vite reads, and the variables the steps read. The state dir, the
# Playwright output dirs and ports, the disk-guard / hook knobs, and (Sync E3 commit G) the
# three KALEM_SYNC_* paths the sync step sets for its own run are left out, so a set path
# never reruns a step. Not covered:
# the xwin SDK cache and the Playwright browsers beyond the @playwright/test version.
env_id() {
  {
    rustc -Vv 2>&1; cargo -V 2>&1; (cd src-tauri && cargo clippy -V 2>&1); bun -v 2>&1; node -v 2>&1
    cargo machete --version 2>&1 # the dead code step's Rust half (knip is in node_modules, below)
    command -v java 2>&1; ls "${KALEM_TOOLS:-$HOME/.cache/kalem-tools}" 2>&1
    ls -l --time-style=+%s node_modules/.bin 2>&1
    cat node_modules/*/package.json node_modules/@*/*/package.json 2>/dev/null | sha256sum
    cat .env.local .env.*.local 2>/dev/null | sha256sum
    gate_env_vars
  } | sha256sum | cut -c1-16
}

# Only steps that use a tool inherit its resolved path and current bytes.
tool_inputs() {
  local -a requested
  local path
  case $1 in
    "no-AI gate")
      if [ -n "${KALEM_7Z:-}" ]; then requested=("$KALEM_7Z")
      elif command -v 7z >/dev/null 2>&1; then requested=(7z)
      elif command -v 7zz >/dev/null 2>&1; then requested=(7zz)
      else requested=('/mnt/c/Program Files/7-Zip/7z.exe')
      fi ;;
    "no-AI gate (Linux)") requested=(dpkg-deb tar) ;;
    "no-AI gate (Arch)") requested=(bsdtar tar) ;;
    "build-arch") requested=(makepkg bsdtar) ;;
    "no-AI dist") requested=(dpkg-deb tar) ;;
    "staging build order"|"build-win"|"cargo clippy (Windows)") requested=cargo-xwin ;;
    "sync legibility"|"comment ratchet") requested=python3 ;;
    "update config") requested=(dpkg-deb tar bsdtar) ;;
    *) return 0 ;;
  esac
  local tool
  for tool in "${requested[@]}"; do
    if path=$(command -v -- "$tool") && [[ -f $path ]]; then
      printf '%s\n' "$path"
      sha256sum -- "$(realpath -- "$path")"
    else
      printf 'missing: %s\n' "$tool"
    fi
  done
}

with_tool_key() {
  local key=$2 identity
  identity=$(tool_inputs "$1")
  if [[ -n $identity ]]; then
    key+=-$(sha256sum <<<"$identity" | cut -c1-16)
  fi
  printf '%s\n' "$key"
}

# files_id <step>: a hash of the files on disk a step made for later steps, or read from an
# earlier one, "-" for the rest. A PASS is reused only while its files are the same bytes, so a
# reader re-checks exactly what its maker's PASS made, and after disk-guard's cargo clean or a
# build in between, the maker re-runs (and with it, through the hash, each reader).
# Each step hashes only its OWN files (alpha.3 job 2: the old whole-dir hash coupled unrelated
# steps, so a web build reran build-win with unchanged inputs): the exe/setup paths for the
# Windows build steps, dist/ + dist-ai/ for the web steps, the compile fixtures for cargo test
# and epubcheck, the Linux outputs for the Linux steps. A maker and its reader still share
# their files (cargo test + epubcheck, build-win + exe + setup exist), so the reader still
# reruns when the maker rewrote them; the maker/reader rule in can_reuse is unchanged.
fixtures=${KALEM_COMPILE_FIXTURES_OUT:-src-tauri/target/compile-fixtures}
# _win_exe_input: presence and content of the five Windows flavour outputs (build-win.sh:
# plain/{kalem.exe, setup}, ai/{kalem.exe, kalem-mcp.exe, setup}). A glob matching nothing
# stays literal, so sha256sum's error records the absence. KALEM_FLAVOURS_DIR stands in for
# the real dir in the self-test only (it is a KALEM_* var, so env_id keys it: a set var can
# never silently reuse another tree's PASS).
_win_exe_input() {
  local f=${KALEM_FLAVOURS_DIR:-src-tauri/target/flavours}
  # the five expected outputs' presence, then every file in both flavour folders (build-win.sh
  # empties them before copying, so they hold exactly its outputs: a new artifact, say an MSI,
  # is covered without editing this list: fails closed)
  ls -d "$f"/plain/kalem.exe "$f"/plain/kalem_*_x64-setup.exe \
    "$f"/ai/kalem.exe "$f"/ai/kalem-mcp.exe "$f"/ai/kalem-ai_*_x64-setup.exe \
    "$f"/stub/kalem-installer.exe "$f"/stub/kalem-ai-installer.exe 2>&1
  find "$f/plain" "$f/ai" "$f/stub" -type f -print0 2>/dev/null | LC_ALL=C sort -z | xargs -0 -r sha256sum
}
# _linux_exe_input: the same for build-linux.sh's five outputs (plain/{kalem, .deb},
# ai/{kalem, kalem-mcp, .deb}).
_linux_exe_input() {
  local f=${KALEM_FLAVOURS_LINUX_DIR:-src-tauri/target/flavours-linux}
  ls -d "$f"/plain/kalem "$f"/plain/kalem_*_amd64.deb \
    "$f"/ai/kalem "$f"/ai/kalem-mcp "$f"/ai/kalem-ai_*_amd64.deb 2>&1
  find "$f/plain" "$f/ai" -type f -print0 2>/dev/null | LC_ALL=C sort -z | xargs -0 -r sha256sum
}
_arch_exe_input() {
  local f=${KALEM_FLAVOURS_ARCH_DIR:-src-tauri/target/flavours-arch}
  ls -d "$f"/plain/kalem "$f"/plain/kalem_*_x86_64.pkg.tar.zst \
    "$f"/ai/kalem "$f"/ai/kalem-mcp "$f"/ai/kalem-ai_*_x86_64.pkg.tar.zst 2>&1
  find "$f/plain" "$f/ai" -type f -print0 2>/dev/null | LC_ALL=C sort -z | xargs -0 -r sha256sum
}
# _dist_input: presence and content of every file under dist/ and dist-ai/ (`web build`
# makes them; `bundle`, `no-AI dist` and both full no-AI gates read them).
_dist_input() {
  local d=${KALEM_DIST_DIR:-dist} da=${KALEM_DIST_AI_DIR:-dist-ai}
  ls -d "$d" "$da" 2>&1
  find "$d" "$da" -type f -print0 2>/dev/null | LC_ALL=C sort -z | xargs -0 -r sha256sum
}
_staging_order_input() {
  local f=${KALEM_FLAVOURS_DIR:-src-tauri/target/flavours}
  ls -d "$f"/staging/order/plain-control.exe "$f"/staging/order/kalem.exe "$f"/staging/order/build-receipt.json 2>&1
  find "$f/staging/order" -type f -print0 2>/dev/null | LC_ALL=C sort -z | xargs -0 -r sha256sum
}
files_id() {
  case $1 in
    "cargo test"|"epubcheck")
      [ "$fast" = 1 ] && { echo -; return; }   # epubcheck, the only reader of the fixtures, is not a --fast step
      { find "$fixtures" -type f -print0 2>/dev/null | LC_ALL=C sort -z | xargs -0 -r sha256sum; echo end; } |
        sha256sum | cut -c1-16 ;;
    "build-win"|"exe + setup exist")
      _win_exe_input | sha256sum | cut -c1-16 ;;
    "web build"|"bundle"|"no-AI dist")
      _dist_input | sha256sum | cut -c1-16 ;;
    "no-AI gate")
      { _win_exe_input; _dist_input; } | sha256sum | cut -c1-16 ;;
    "build-linux")
      _linux_exe_input | sha256sum | cut -c1-16 ;;
    "build-arch")
      _arch_exe_input | sha256sum | cut -c1-16 ;;
    "staging build order")
      _staging_order_input | sha256sum | cut -c1-16 ;;
    "android gradle")
      local project=src-tauri/gen/android
      local app=$project/build/gate/app
      {
        sha256sum "$project/tauri.settings.gradle" "$project/app/tauri.build.gradle.kts" \
          "$project/app/proguard-tauri.pro" \
          "$app/intermediates/merged_manifest/universalDebug/processUniversalDebugMainManifest/AndroidManifest.xml" \
          "$app/outputs/apk/universal/debug/app-universal-debug.apk"
        find "$project/app/src/main/java/ink/kalem/generated" -type f -name '*.kt' -print0 |
          LC_ALL=C sort -z | xargs -0 -r sha256sum
      } 2>&1 | sha256sum | cut -c1-16 ;;
    "no-AI gate (Linux)")
      { _linux_exe_input; _dist_input; } | sha256sum | cut -c1-16 ;;
    "no-AI gate (Arch)")
      { _arch_exe_input; _dist_input; } | sha256sum | cut -c1-16 ;;
    *) echo - ;;
  esac
}
# ts-rs types clean compares the types before and after the two cargo tests regenerate them, so it
# leaves no files to hash: it is reused only together with both of them.
readers_of() {
  case $1 in "cargo test"|"cargo test --features ai") echo "ts-rs types clean" ;; esac
}
makers_of() {
  case $1 in "ts-rs types clean") printf '%s\n' "cargo test" "cargo test --features ai" ;; esac
}
# ---- Sync E2 commit 6: the sans-IO source bans (docs/sync-e2.md §9, the rules for engine sources) ----
# One grep over the engine's sources bans IO, time, print and nondeterminism-shaped APIs; a
# second bans std::env outside src/sim/ (the seed variables). The patterns live here so the
# step and the self-test run the same greps: they cannot drift apart.
SANS_IO_SRC_GREP='std::net|tokio|reqwest|std::(fs|thread|time|process|path)|std::io::(stdin|stdout|stderr)|\b(e?print(ln)?|dbg)!|\b(Instant|SystemTime|UNIX_EPOCH)\b|\b(HashMap|HashSet|RandomState)\b|std::\{|std::\*|use std as|extern crate std'
sans_io_src_hits() { # <dir>: the banned-API hits under it, if any
  grep -rnE -- "$SANS_IO_SRC_GREP" "$1"
}
sans_io_env_hits() { # <dir>: the std::env hits outside src/sim/, if any (the exclusion
  # is anchored to the path part: a same-line mention of src/sim/ hides nothing)
  grep -rnE -- 'std::env' "$1" | grep -v '^[^:]*src/sim/'
}

# ledger_add <step> <result> <seconds> [files] [origin]: filed under the step's own key
# (stepkey0: its inputs id plus the env); after a mid-run tree change, under a key no tree
# matches. A step this run never keyed (a gate bug: not in ALL_STEPS) files under the
# whole-tree key instead, and is never reused.
ledger_add() {
  local k
  if [ "$tree_changed" = 1 ]; then k="changed-$run"; else k="${stepkey0[$1]:-$key0}"; fi
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$k" "$mode" "$run" "$1" "$2" "$3" "${4:--}" "${5:--}" >>"$history"
}

# latest_pass <step>: "<run>\t<files>" when the latest row that ran this step for this step's
# key and mode is a PASS (REUSED rows only point back at one, and a SKIP judged nothing, as
# when a quick check went red first, so neither can shadow a PASS on the same inputs).
latest_pass() {
  [ -s "$history" ] || return 1
  local k=${stepkey0[$1]:-$key0}
  local lk=${step_local_key[$1]:-}
  local base_lk=${lk:-$k}
  awk -F'\t' -v k="$k" -v lk="$lk" -v rpfx="${base_lk}-remote-" -v m="$mode" -v s="$1" '
    $2 == m && $4 == s && $5 != "REUSED" && $5 != "SKIP" {
      if ($1 == k || (lk != "" && $1 == lk)) {
        r = $5; id = $3; o = ($7 == "" ? "-" : $7)
      } else if ($5 == "FAIL" && index($1, rpfx) == 1) {
        r = "FAIL"; id = $3; o = "-"
      }
    }
    END { if (r == "PASS") { print id "\t" o; ok = 1 } exit !ok }' "$history"
}

# fails_on_key <step>: how many times the step went red on this step's key and mode
fails_on_key() {
  [ -s "$history" ] || { echo 0; return; }
  local k=${stepkey0[$1]:-$key0}
  local lk=${step_local_key[$1]:-}
  local base_lk=${lk:-$k}
  awk -F'\t' -v k="$k" -v lk="$lk" -v rpfx="${base_lk}-remote-" -v m="$mode" -v s="$1" '
    ($1 == k || (lk != "" && $1 == lk) || index($1, rpfx) == 1) && $2 == m && $4 == s && $5 == "FAIL" { n++ }
    END { print n + 0 }' "$history"
}

# can_reuse <step>: exit 0 and print the run that passed it when that PASS can stand for this
# run; otherwise exit 1 and print why not (nothing when there is simply no PASS to reuse)
declare -A ran=()
can_reuse() {
  [ "$full" = 0 ] && [ "$tree_changed" = 0 ] || return 1
  [ -n "${stepkey0[$1]:-}" ] || { echo "gate bug: no inputs listed for '$1' (runs, never reuses)"; return 1; }
  local row origin files m mrow r
  row=$(latest_pass "$1") || return 1
  origin=${row%%$'\t'*} files=${row#*$'\t'}
  [ "$files" = "$(files_id "$1")" ] || { echo "its files on disk changed since $origin (target/ cleaned or rebuilt)"; return 1; }
  # every maker either re-ran in this run (so this reader must too) or will be reused
  while IFS= read -r m; do
    [ -n "$m" ] || continue
    [ -z "${ran[$m]:-}" ] || { echo "'$m' re-ran in this run"; return 1; }
    mrow=$(latest_pass "$m") && [ "${mrow#*$'\t'}" = "$(files_id "$m")" ] || { echo "'$m' must re-run"; return 1; }
  done < <(makers_of "$1")
  # and a maker is reused only when every reader can be
  while IFS= read -r r; do
    [ -z "$r" ] || can_reuse "$r" >/dev/null || { echo "'$r', which judges what it regenerates, must re-run"; return 1; }
  done < <(readers_of "$1")
  printf '%s\n' "$origin"
}

# ---- the inputs self-test: prove the keys do what inputs_of claims ----
# `scripts/check-m1.sh --self-test-inputs`, and the gate's first fast step. Four parts, none of
# which writes to the real tree (2026-10-31: the old test appended to tracked files mid-run):
# (1) a path scanner over the live tree (read-only): every literal path it can resolve (the
# quoted literals, template prefixes and Rust includes scan_refs lists) must lie inside the
# inputs of the step that runs it, else FAIL naming the file; what it can't resolve (split
# join args, Rust file lists far from CARGO_MANIFEST_DIR, cwd-relative Rust reads) stays on
# the hand-written lists in inputs_of; (2) key rounds in a tiny throwaway git repo under
# $TMPDIR (a few dozen one-line files mirroring the pathspec shapes, not a repo copy):
# changing one file changes its set's key while other sets stand still, the root-*.md
# exclude holds, and an untracked non-ASCII name (src/café.md) is hashed by content;
# (3) files rounds in a throwaway outputs dir (the KALEM_* overrides stand in, never the
# real target/): each step's files_id changes on its own outputs and on nothing else, an
# unrelated file in target/ changes none, and a missing output hashes unlike a present one;
# (4) mapping checks: shared sets, every called step listed, unknown steps fail safe.
# The file scan runs once; the negative control and the restore check re-judge its rows.
# A trap removes the temp dir on Ctrl-C and stops the gate (130/143), as before.
selftest_inputs() {
  # Run in a subshell so its INT/TERM/HUP traps never erase check-m1.sh's parent signal traps.
  (
    local tmp fails in_selftest=1
    REMOTE_BUILD_STATE="" REMOTE_BUILD_RUNNER="" REMOTE_BUILD_FILE_ID="" REMOTE_BUILD_FP_TEXT="" REMOTE_BUILD_ERR="" REMOTE_BUILD_SUFFIX=""
    REMOTE_BUILD_CAPS=()
    tmp=$(mktemp -d "${TMPDIR:-/tmp}/kalem-inputs-selftest-XXXXXX") || { echo "self-test: cannot make a temp dir"; exit 1; }
    trap 'rm -rf "$tmp"; exit 130' INT HUP
    trap 'rm -rf "$tmp"; exit 143' TERM
    selftest_main "$tmp"; fails=$?
    trap - INT TERM HUP
    rm -rf "$tmp"
    exit "$fails"
  )
}

# covered_in <repo-path> <pathspec...>: the scanner's coverage check. A plain pathspec covers
# the path itself and everything under it; `:(glob)*` covers root files; `:(glob).env*` covers
# root .env files; `:(glob)crates/*` covers files directly under crates/; the
# `:(glob)src-tauri/[tT]auri*` glob covers the src-tauri tauri* configs; `.` covers all;
# an exclusion removes the named path and its descendants. Unknown magic covers nothing (fail
# closed: the scanner then reports a gap to fix, in inputs or here).
covered_in() {
  local path=$1 spec pos=0 neg=0 rest
  shift
  for spec in "$@"; do
    case $spec in
      .) return 0 ;;
      ':(exclude)'*) rest=${spec#':(exclude)'}
        case $path in "$rest"|"$rest"/*) neg=1 ;; esac ;;
      ':!'*) ;; # tree_hash-only excludes; inputs_of never prints them
      ':(glob)*')
        case $path in */*) ;; *) pos=1 ;; esac ;;
      ':(glob).env*')
        case $path in .env*) case $path in */*) ;; *) pos=1 ;; esac ;; esac ;;
      ':(glob)crates/*')
        case $path in crates/*) case $path in */*/*) ;; *) pos=1 ;; esac ;; esac ;;
      ':(glob)src-tauri/['tT']auri*')
        case $path in src-tauri/[tT]auri*) case $path in */*/*) ;; *) pos=1 ;; esac ;; esac ;;
      ':('*) ;; # unknown magic: covers nothing
      *) [ "$path" = "$spec" ] && pos=1; case $path in "$spec"/*) pos=1 ;; esac ;;
    esac
  done
  [ "$pos" = 1 ] && [ "$neg" = 0 ]
}
# covered_by <step> <repo-path>: the path lies inside the step's inputs_of set. Each
# step's set is cached: the scanner checks hundreds of refs against a few sets, and
# re-deriving inputs_of per ref cost minutes. Clear _set_cache while inputs_of is
# overridden (the negative control does).
declare -A _set_cache=()
covered_by() {
  if [ -z "${_set_cache[$1]+x}" ]; then _set_cache[$1]=$(inputs_of "$1"); fi
  local -a p
  mapfile -t p <<<"${_set_cache[$1]}"
  covered_in "$2" "${p[@]}"
}
# normpath <outvar> <path>: collapse ./ and dir/.. lexically (no filesystem access), for
# resolving the relative literals the scanner finds against the file that holds them.
# Pure bash, no forks: the scanner resolves thousands of literals.
normpath() {
  local __out=$1 rest=$2 seg
  local -a o=()
  while [ -n "$rest" ]; do
    seg=${rest%%/*}
    case $rest in */*) rest=${rest#*/} ;; *) rest= ;; esac
    case $seg in
      ''|.) ;;
      ..) [ "${#o[@]}" -gt 0 ] && unset "o[$((${#o[@]} - 1))]" ;;
      *) o+=("$seg") ;;
    esac
  done
  local IFS=/
  printf -v "$__out" '%s' "${o[*]}"
}
# try_resolve <outvar> <literal> <from-file>: the literal as an existing repo path (a
# file or a directory), file-relative first (imports, __dirname), then repo-relative
# (vitest runs from the root), never outside the repo
try_resolve() {
  local __out=$1 lit=$2 from=$3 dir cand
  dir=${from%/*}; [ "$dir" = "$from" ] && dir=.
  normpath cand "$dir/$lit"
  case $cand in ''|..|../*) ;; *) [ -e "$cand" ] && { printf -v "$__out" '%s' "$cand"; return 0; } ;; esac
  case $lit in ..|../*) return 1 ;; esac
  normpath cand "$lit"
  [ -e "$cand" ] && { printf -v "$__out" '%s' "$cand"; return 0; }
  return 1
}
# resolve_lit <outvar> <literal> <from-file>: the repo-relative path the literal names,
# or nothing when it names no repo path. A `?query` suffix (Vite `?raw`/`?url` imports)
# is also tried stripped; a template literal whose prefix ends in the middle of a file
# name resolves to its folder when that folder exists. No forks.
resolve_lit() {
  local __out=$1 lit=$2 from=$3 template=0
  case $lit in *'$'*) template=1 ;; esac
  # an extensionless relative import (`from './release'`) names a .ts or .js module
  case $lit in ./*|../*)
    case ${lit##*/} in *.*|*'$'*) ;; *)
      try_resolve "$__out" "$lit.ts" "$from" && return 0
      try_resolve "$__out" "$lit.js" "$from" && return 0 ;;
    esac ;;
  esac
  lit=${lit%%\$\{*}; lit=${lit%%\$*}          # template prefix before ${...}
  lit=${lit#/}; lit=${lit#./}                  # strip leading / and ./
  case $lit in ''|*://*|*:*|/*) return 1 ;; esac   # URL, drive/absolute, absolute
  case $lit in *'$'*|*'*'*|*'\n'*|*'\'*) return 1 ;; esac # variable, glob, multiline, backslash (regex, never a repo path)
  case $lit in */*|*.*) ;; *) return 1 ;; esac      # neither a slash nor a dot: not a path
  try_resolve "$__out" "$lit" "$from" && return 0
  case $lit in *'?'*)
    try_resolve "$__out" "${lit%%\?*}" "$from" && return 0 ;;
  esac
  case $template/$lit in 1/*/*)               # a mid-name cut: the folder, when it names one
    try_resolve "$__out" "${lit%/*}" "$from" && return 0 ;;
  esac
  return 1
}
# scan_refs: collect every literal repo path the tests read, one `from<TAB>ref<TAB>steps`
# row per reference (steps are `|`-separated: step names hold spaces). Scans the TS/JS
# test files (`:(glob)src/**/*.test.ts`, so the top-level ones too), the mock helpers the
# tests load (`src/dev`, `src/lib/test`), `e2e/**`, `scripts/**/*.test.ts` and the scripts
# the no-AI, bundle and names steps run (tracked or new: a helper not yet committed is read too),
# for path literals (imports, extensionless ones
# too; fs reads, join/resolve args, plain repo-relative strings), and the
# Rust sources for include_str!, include_bytes! and the literals within 2 lines of
# CARGO_MANIFEST_DIR. Runs ONCE per self-test; check_refs judges the rows. Read-only.
# Skips URLs, absolute paths and literals that resolve to no repo file or directory.
# What it still can't resolve stays on the hand-written lists in inputs_of (and must stay
# there): paths split across join arguments, Rust file lists more than 2 lines from
# CARGO_MANIFEST_DIR, and Rust reads relative to the working directory.
scan_refs() {
  python3 - <<'PY'
import os, re, subprocess, sys

def normpath(p: str) -> str:
    parts: list[str] = []
    for seg in p.split('/'):
        if seg in ('', '.'):
            continue
        if seg == '..':
            if parts:
                parts.pop()
        else:
            parts.append(seg)
    return '/'.join(parts)

exists_cache: dict[str, bool] = {}
def repo_exists(p: str) -> bool:
    if p not in exists_cache:
        exists_cache[p] = os.path.exists(p)
    return exists_cache[p]

def try_resolve(lit: str, from_file: str) -> str | None:
    d = from_file.rsplit('/', 1)[0] if '/' in from_file else '.'
    cand = normpath(f'{d}/{lit}')
    if cand and cand != '..' and not cand.startswith('../') and repo_exists(cand):
        return cand
    if lit == '..' or lit.startswith('../'):
        return None
    cand = normpath(lit)
    if cand and repo_exists(cand):
        return cand
    return None

def resolve_lit(lit: str, from_file: str) -> str | None:
    template = '$' in lit
    if lit.startswith(('./', '../')):
        base = lit.rsplit('/', 1)[-1]
        if '.' not in base and '$' not in base:
            for ext in ('.ts', '.js'):
                r = try_resolve(lit + ext, from_file)
                if r:
                    return r
    lit = lit.split('${', 1)[0].split('$', 1)[0]
    lit = lit.lstrip('/')
    if lit.startswith('./'):
        lit = lit[2:]
    if not lit or '://' in lit or ':' in lit or lit.startswith('/'):
        return None
    if any(ch in lit for ch in ('$', '*', '\\', '\n')):
        return None
    if '/' not in lit and '.' not in lit:
        return None
    r = try_resolve(lit, from_file)
    if r:
        return r
    if '?' in lit:
        r = try_resolve(lit.split('?', 1)[0], from_file)
        if r:
            return r
    if template and '/' in lit:
        r = try_resolve(lit.rsplit('/', 1)[0], from_file)
        if r:
            return r
    return None

files = sorted(set(subprocess.check_output([
    'git', '-c', 'core.quotepath=false', 'ls-files', '--cached', '--others', '--exclude-standard', '--',
    ':(glob)src/**/*.test.ts', ':(glob)scripts/**/*.test.ts', ':(glob)e2e/**', 'src/dev', 'src/lib/test',
    'scripts/check-noai.ts', 'scripts/check-bundle.ts', 'scripts/check-names.ts',
], text=True, stderr=subprocess.DEVNULL).splitlines()))

lit_re = re.compile(r"'[^'\n]+'|\"[^\"\n]+\"|`[^`\n]*`")
out = sys.stdout.write
for f in files:
    if not f.endswith(('.ts', '.js')) or not os.path.isfile(f):
        continue
    try:
        text = open(f, encoding='utf-8', errors='replace').read()
    except OSError:
        continue
    for line in text.splitlines():
        line = line.split('//', 1)[0]
        for m in lit_re.finditer(line):
            lit = m.group(0)[1:-1]
            if not lit:
                continue
            ref = resolve_lit(lit, f)
            if not ref:
                continue
            if f.startswith('src/'):
                out(f'{f}\t{ref}\tvitest|timing tests (JS)\n')
            elif f in ('scripts/check-noai.ts', 'scripts/check-bundle.ts', 'scripts/check-names.ts'):
                if ref in ('dist', 'dist-ai') or ref.startswith(('dist/', 'dist-ai/')):
                    continue
                if f == 'scripts/check-noai.ts':
                    out(f'{f}\t{ref}\tno-AI dist\n')
                elif f == 'scripts/check-bundle.ts':
                    out(f'{f}\t{ref}\tbundle\n')
                else:
                    out(f'{f}\t{ref}\tnames dataset\n')
            elif f.startswith('scripts/'):
                out(f'{f}\t{ref}\ti18n lint\n')
            elif f.startswith('e2e/'):
                out(f'{f}\t{ref}\tplaywright e2e\n')

inc_re = re.compile(r'include_(?:str|bytes)!\("([^"]+)"')
quote_re = re.compile(r'"([^"]+)"')
rs_files: list[str] = []
for root_dir in ('src-tauri', 'crates'):
    if not os.path.isdir(root_dir):
        continue
    for dp, dns, fns in os.walk(root_dir):
        dns[:] = [d for d in dns if d != 'target']
        for fn in fns:
            if fn.endswith('.rs'):
                rs_files.append(f'{dp}/{fn}')
rs_files.sort()

for f in rs_files:
    try:
        lines = open(f, encoding='utf-8', errors='replace').read().splitlines()
    except OSError:
        continue
    if f.startswith('crates/xbuild-spike/'):
        manifest, inc_steps, md_steps = 'crates/xbuild-spike', 'xbuild-spike', 'xbuild-spike'
    elif f.startswith(('crates/kalem-sync-engine/', 'crates/kalem-sync-crypto/')):
        manifest = 'crates/kalem-sync-engine' if f.startswith('crates/kalem-sync-engine/') else 'crates/kalem-sync-crypto'
        inc_steps = 'cargo test (engine)|cargo test (sync)|timing tests (Rust: core)|timing tests (Rust: sync)|cargo clippy'
        md_steps = 'cargo test (engine)|cargo test (sync)|timing tests (Rust: core)|timing tests (Rust: sync)'
    elif f.startswith('crates/kalem-core/'):
        manifest = 'crates/kalem-core'
        inc_steps = 'cargo test|cargo test (sync)|timing tests (Rust: core)|timing tests (Rust: sync)|cargo clippy'
        md_steps = 'cargo test|cargo test (sync)|timing tests (Rust: core)|timing tests (Rust: sync)'
    elif f.startswith('crates/kalem-ai/'):
        manifest = 'crates/kalem-ai'
        inc_steps = 'cargo test|cargo test --features ai|timing tests (Rust: core)|cargo clippy'
        md_steps = 'cargo test|cargo test --features ai|timing tests (Rust: core)'
    elif f.startswith('crates/kalem-net/'):
        manifest = 'crates/kalem-net'
        inc_steps = 'cargo test (publish)|cargo test (sync)|timing tests (Rust: sync)|cargo clippy'
        md_steps = 'cargo test (publish)|cargo test (sync)|timing tests (Rust: sync)'
    elif f.startswith('crates/kalem-publish/'):
        manifest = 'crates/kalem-publish'
        inc_steps = 'cargo test (publish)|cargo clippy'
        md_steps = 'cargo test (publish)'
    elif f.startswith('crates/kalem-sync-shell/'):
        manifest = 'crates/kalem-sync-shell'
        inc_steps = 'cargo test (sync)|timing tests (Rust: sync)|cargo clippy'
        md_steps = 'cargo test (sync)|timing tests (Rust: sync)'
    elif f.startswith('crates/kalem-publish-client/'):
        manifest = 'crates/kalem-publish-client'
        inc_steps = 'cargo test (publish)|cargo clippy'
        md_steps = 'cargo test (publish)'
    elif f.startswith('crates/kalem-installer/'):
        manifest, inc_steps, md_steps = 'crates/kalem-installer', 'cargo test|cargo clippy', 'cargo test'
    elif f.startswith('src-tauri/src/sync/') or f == 'src-tauri/src/commands/sync.rs':
        manifest = 'src-tauri'
        inc_steps = 'cargo test|cargo test (sync)|timing tests (Rust: sync)|cargo clippy'
        md_steps = 'cargo test|cargo test (sync)|timing tests (Rust: sync)'
    elif f == 'src-tauri/src/commands/publish.rs':
        manifest = 'src-tauri'
        inc_steps = 'cargo test|cargo test (publish)|cargo clippy'
        md_steps = 'cargo test|cargo test (publish)'
    else:
        manifest = 'src-tauri'
        inc_steps = 'cargo test|timing tests (Rust: core)|timing tests (Rust: sync)|cargo clippy'
        md_steps = 'cargo test|timing tests (Rust: core)|timing tests (Rust: sync)'

    md_lits: set[str] = set()
    for i, line in enumerate(lines):
        m = inc_re.search(line)
        if m:
            lit = m.group(1)
            if not any(ch in lit for ch in ('$', '(', ')')):
                ref = resolve_lit(lit, f)
                if ref:
                    out(f'{f}\t{ref}\t{inc_steps}\n')
        if 'CARGO_MANIFEST_DIR' in line:
            for w in lines[i:i + 3]:
                for q in quote_re.finditer(w):
                    md_lits.add(q.group(1))
    for lit in sorted(md_lits):
        lit = lit.lstrip('/')
        if not lit or any(ch in lit for ch in ('$', '(', ')', '*', '\\')) or lit.startswith('target/') or '/target/' in lit:
            continue
        ref = normpath(f'{manifest}/{lit}')
        if ref and repo_exists(ref):
            out(f'{f}\t{ref}\t{md_steps}\n')
PY
}
# check_refs <refs-file>: every collected row's ref must lie inside its running steps'
# inputs. Prints each gap as FAIL naming the referenced path and the file that reads it.
# Calls inputs_of for each referenced step so overrides (negative control) apply identically.
check_refs() {
  local refs=$1 specs_file="${1%/*}/specs" s sp
  for s in "${ALL_STEPS[@]}"; do
    while IFS= read -r sp; do
      [ -n "$sp" ] && printf '%s\t%s\n' "$s" "$sp"
    done < <(inputs_of "$s")
  done >"$specs_file"
  python3 - "$refs" "$specs_file" <<'PY'
import sys
from collections import defaultdict

refs_path, specs_path = sys.argv[1], sys.argv[2]
step_specs: dict[str, list[str]] = defaultdict(list)
for line in open(specs_path, encoding='utf-8', errors='surrogateescape'):
    s, sp = line.rstrip('\n').split('\t', 1)
    step_specs[s].append(sp)

def covered_in(path: str, specs: list[str]) -> bool:
    pos = False
    neg = False
    for sp in specs:
        if sp == '.':
            return True
        if sp.startswith(':(exclude)'):
            rest = sp[len(':(exclude)'):]
            if path == rest or path.startswith(rest + '/'):
                neg = True
        elif sp.startswith(':!'):
            continue
        elif sp == ':(glob)*':
            if '/' not in path:
                pos = True
        elif sp == ':(glob).env*':
            if path.startswith('.env') and '/' not in path:
                pos = True
        elif sp == ':(glob)crates/*':
            if path.startswith('crates/') and path.count('/') == 1:
                pos = True
        elif sp == ':(glob)src-tauri/[tT]auri*':
            if path.startswith(('src-tauri/tauri', 'src-tauri/Tauri')) and path.count('/') == 1:
                pos = True
        elif sp.startswith(':('):
            continue
        else:
            if path == sp or path.startswith(sp + '/'):
                pos = True
    return pos and not neg

fails = 0
checked = 0
for line in open(refs_path, encoding='utf-8', errors='surrogateescape'):
    parts = line.rstrip('\n').split('\t')
    if len(parts) != 3 or not parts[0] or not parts[1]:
        continue
    frm, ref, steps = parts
    if '/target/' in ref or ref.startswith('target/') or '/node_modules/' in ref or ref.startswith('node_modules/') or ref.startswith('.git/'):
        continue
    checked += 1
    for s in steps.split('|'):
        if not covered_in(ref, step_specs.get(s, [])):
            print(f"FAIL scan: {ref} is read by {frm} but outside {s}'s inputs")
            fails += 1
if fails == 0:
    print(f"ok   scan: {checked} path references inside their steps' inputs")
sys.exit(1 if fails else 0)
PY
  local rc=$?
  rm -f "$specs_file"
  return "$rc"
}
selftest_main() {
  local tmp=$1 fails=0
  local s r hit unmapped missing f spec scan_out res_out scan_rc neg_out inputs_saved throw want from ref
  local -a reps p
  ok() { echo "ok   $1"; }
  fail() { echo "FAIL $1${2:+: $2}"; fails=$((fails + 1)); }

  # every step's set, canonicalized, once: the mapping checks below compare pairs
  declare -A _spec_of=()
  for s in "${ALL_STEPS[@]}"; do _spec_of[$s]=$(inputs_of "$s" | LC_ALL=C sort | paste -sd' ' -); done

  # every set holds this script, or the whole tree (which holds it)
  for s in "${ALL_STEPS[@]}"; do
    grep -qx "$SELF" < <(inputs_of "$s") || grep -qx '\.' < <(inputs_of "$s") ||
      { fail "$s" "holds neither $SELF nor the whole tree"; return 1; }
  done
  ok "every set holds $SELF (or the whole tree)"

  # pathspec shapes, read-only on the real tree: every set must list its files (git empties a
  # lone directory positive combined with any exclude, so a future single-positive set would
  # silently reuse across everything); root docs stay out of narrowed sets; nested .md stays in.
  st_member() { # <step>: git must list SELF (or all, for `.`) and never a named root doc
    local -a p
    local listed d whole=0
    mapfile -t p < <(inputs_of "$1")
    listed=$(git -c core.quotepath=false ls-files -- "${p[@]}")
    [ -n "$listed" ] || { fail "$1" "lists no files at all (pathspec-shape bug)"; return; }
    [ "$(inputs_of "$1")" = . ] && whole=1
    for d in AGENTS.md CLAUDE.md CONTRIBUTING.md FEATURES.md LICENSE README.md SPEC.md; do
      if [ "$whole" = 1 ]; then
        grep -qx "$d" <<<"$listed" || { fail "$1" "the whole tree must list $d"; return; }
      else
        grep -qx "$d" <<<"$listed" && { fail "$1" "lists root $d (must be excluded)"; return; }
      fi
    done
    [ "$whole" = 1 ] || grep -qx "$SELF" <<<"$listed" || { fail "$1" "does not list $SELF"; return; }
  }
  declare -A st_seen=()
  for s in "${ALL_STEPS[@]}"; do
    spec=${_spec_of[$s]}
    [ -n "${st_seen[$spec]:-}" ] && continue
    st_seen[$spec]=1
    st_member "$s"
  done
  ok "every distinct set lists its files, without the seven root docs (unless '.')"
  for probe in src-tauri/resources/guide/en/01-start-here.md src-tauri/resources/templates/en/character.md; do
    for s in vitest "timing tests (Rust: core)" "timing tests (Rust: sync)" "timing tests (JS)" "playwright e2e" "build-win" "build-linux" "cargo test"; do
      mapfile -t p < <(inputs_of "$s")
      grep -qx "$probe" < <(git -c core.quotepath=false ls-files -- "${p[@]}") ||
        fail "$s" "lost nested $probe (exclude misfire)"
    done
  done
  mapfile -t p < <(inputs_of "vitest")
  grep -qx docs/themes.md < <(git -c core.quotepath=false ls-files -- "${p[@]}") ||
    fail "vitest" "lost docs/themes.md"
  mapfile -t p < <(inputs_of "timing tests (JS)")
  grep -qx docs/themes.md < <(git -c core.quotepath=false ls-files -- "${p[@]}") ||
    fail "timing tests (JS)" "lost docs/themes.md"
  [ "$fails" = 0 ] && ok "nested .md and docs/themes.md stay inside their sets"

  # the path scanner over the live tree (read-only): the real guard against a missing
  # path. The file scan runs ONCE; the negative control and the restore check re-judge
  # its rows (check_refs: no file scan), so all three prove as much as before.
  if ! scan_refs >"$tmp/refs"; then
    fail "scan_refs" "scanner exited non-zero"
  fi
  scan_out=$(check_refs "$tmp/refs" 2>&1); scan_rc=$?
  printf '%s\n' "$scan_out"
  if [ "$scan_rc" != 0 ]; then
    local nfail
    nfail=$(grep -c '^FAIL' <<<"$scan_out" || true)
    fails=$((fails + (nfail > 0 ? nfail : 1)))
  fi

  # the tricky resolutions stay resolved: a resolver regression would skip these
  # silently (no gap to fail on), so the self-test names them: the `?raw` import, the
  # template-literal folder, the top-level test, the mock helpers the tests load, and an
  # extensionless import in a step script (job 5)
  for want in \
    'src/dev/mock-mockup.test.ts|design-demos/3-designer.html' \
    'src/dev/mock-import.test.ts|crates/kalem-core/src/tests/snapshots' \
    'src/App.test.ts|src/App.svelte' \
    'src/dev/mock-resources.ts|src-tauri/resources/beats.v1.json' \
    'src/lib/test/mock-adapter.ts|src-tauri/tests/fixtures/contract/import.json' \
    'e2e/vite.e2e.config.ts|vite.config.ts' \
    'scripts/check-noai.ts|scripts/release.ts'; do
    from=${want%%|*}; ref=${want##*|}
    grep -qF -- "$from"$'\t'"$ref"$'\t' "$tmp/refs" ||
      fail "scanner resolution" "$from no longer resolves $ref (resolver regression?)"
  done
  [ "$fails" = 0 ] && ok "the scanner still resolves ?query imports, template folders, top-level and helper files, extensionless imports"

  # negative control: without package.json in cargo test's set the check must fail naming it
  inputs_saved=$(declare -f inputs_of)
  eval "${inputs_saved/inputs_of /inputs_of_saved }"
  inputs_of() {
    if [ "$1" = "cargo test" ]; then
      inputs_of_saved "$1" | grep -vx 'package.json' | grep -vx ':(glob)\*'
    else
      inputs_of_saved "$1"
    fi
  }
  _set_cache=()
  if neg_out=$(check_refs "$tmp/refs" 2>&1); then
    fail "scanner negative control" "dropping package.json from cargo test did not fail"
  elif grep -q 'package\.json' <<<"$neg_out"; then
    ok "scanner fails naming package.json when cargo test drops it (negative control)"
  else
    fail "scanner negative control" "failed without naming package.json"
    printf '%s\n' "$neg_out" | head -n 10
  fi
  eval "$inputs_saved"
  _set_cache=()
  [ "$(declare -f inputs_of)" = "$inputs_saved" ] ||
    fail "inputs_of restore" "inputs_of differs after the negative control"
  res_out=$(check_refs "$tmp/refs" 2>&1) || { fail "scanner restore" "still red after restoring inputs_of"; printf '%s\n' "$res_out" | head -n 10; }

  # key rounds in a throwaway git repo under $TMPDIR (never the real tree): a few dozen
  # one-line files mirroring the pathspec shapes inputs_of uses (not a repo copy: disk rule)
  throw=$tmp/throw
  mkdir -p "$throw" || { fail "throwaway" "cannot make $throw"; return 1; }
  ( cd "$throw" || exit 1
    git init -q . || exit 1
    git config user.email selftest@kalem.test
    git config user.name selftest
    while IFS= read -r f; do
      [ -n "$f" ] || continue
      mkdir -p "$(dirname "$f")"
      printf 'x\n' >"$f"
    done <<'FILES'
scripts/gate.sh
scripts/clippy-matrix.sh
scripts/other.sh
scripts/check-names.ts
scripts/epubcheck.sh
scripts/check-bundle.ts
scripts/check-noai.ts
scripts/build-win.sh
scripts/build-linux.sh
scripts/build-arch.sh
scripts/arch-version.ts
packaging/arch/PKGBUILD
scripts/build-staging.sh
scripts/build-receipt.ts
scripts/web-build.ts
scripts/build-mac.sh
scripts/build-android.sh
scripts/release.ts
scripts/disk-guard.sh
Cargo.toml
Cargo.lock
package.json
AGENTS.md
CLAUDE.md
README.md
CONTRIBUTING.md
LICENSE
index.html
.env
vite.config.ts
svelte.config.js
tsconfig.json
bun.lock
playwright.config.ts
playwright.e2e-build.config.ts
e2e/tsconfig.json
e2e/vite.e2e.config.ts
e2e/helpers/h.ts
e2e/real/startup.js
e2e/fixtures/images/i.png
e2e/fixtures/themes/t.json
src/lib/other.ts
src/lib/ipc/types/t.ts
src/lib/ipc/types/ai-commands.ts
src/lib/research/opens.ts
src/lib/i18n/en.json
src/lib/ai/i18n/en.json
public/theme-boot.js
docs/themes.md
docs/sync.md
docs/sync-engine-map.md
design-demos/3-designer.html
src-tauri/src/a.rs
src-tauri/gen/android/app/build.gradle.kts
crates/kalem-sync-shell/src/hosted_fake/floor-count
crates/kalem-publish/src/lib.rs
crates/kalem-net/src/tls.rs
src-tauri/src/core/guide.rs
crates/kalem-core/Cargo.toml
crates/kalem-core/src/lib.rs
crates/kalem-core/src/tests/snapshots/s.snap
crates/kalem-core/src/project/gitattributes.txt
src-tauri/Cargo.toml
src-tauri/tauri.conf.json
src-tauri/tauri.ai.conf.json
src-tauri/tauri.staging.conf.json
src-tauri/tauri.windows.conf.json
src-tauri/resources/names.v1.json
src-tauri/resources/ai/p.txt
src-tauri/tests/fixtures/contract/c.json
src-tauri/tests/fixtures/update/k.key.pub
.cargo/config.toml
crates/xbuild-spike/main.rs
crates/kalem-sync-engine/Cargo.toml
crates/kalem-sync-engine/src/lib.rs
crates/kalem-publish-client/src/lib.rs
crates/kalem-installer/src/main.rs
crates/kalem-sync-engine/src/shared/mod.rs
crates/kalem-sync-crypto/Cargo.toml
crates/kalem-sync-crypto/src/lib.rs
crates/kalem-sync-engine/src/sim/oracle/probe.rs
crates/rustfmt.toml
scripts/check-sync-legibility.py
.oxlintrc.json
FILES
    git add -A || exit 1
    git -c commit.gpgsign=false -c core.hooksPath=/dev/null commit -qm init || exit 1
  ) || { fail "throwaway" "cannot init $throw"; return 1; }
  ok "throwaway repo under \$TMPDIR ($(git -C "$throw" ls-files | wc -l) files, no repo copy)"

  # An unpublished Android commit does not make the following E-style commit
  # require the disk. A dirty tree uses its own paths, including new files.
  if (cd "$throw" &&
      android_paths_changed &&
      printf 'E\n' >>src-tauri/src/a.rs &&
      ! android_paths_changed &&
      git add src-tauri/src/a.rs &&
      git -c commit.gpgsign=false -c core.hooksPath=/dev/null commit -qm E &&
      ! android_paths_changed &&
      mkdir -p src-tauri/src/mobile &&
      touch src-tauri/src/mobile/probe.rs &&
      android_paths_changed &&
      rm src-tauri/src/mobile/probe.rs); then
    ok "Android gate selects the current change, including untracked Android paths, never an older P-step commit"
  else
    fail "Android current-change selection"
  fi

  # content keys: the same content gives the same key unstaged, staged, and committed, and a
  # commit that touches nothing a step reads leaves its key alone (a key that held HEAD's id made
  # every commit void every reuse, 2026-10-31)
  ( cd "$throw" || exit 1
    k_all0=$(tree_hash)
    printf 'probe\n' >>src-tauri/src/a.rs
    k_unstaged=$(tree_hash); git add src-tauri/src/a.rs; k_staged=$(tree_hash)
    git -c commit.gpgsign=false -c core.hooksPath=/dev/null commit -qm probe || exit 3
    k_committed=$(tree_hash)
    [ "$k_unstaged" != "$k_all0" ] || exit 4
    [ "$k_unstaged" = "$k_staged" ] && [ "$k_staged" = "$k_committed" ] || exit 5
    git -c commit.gpgsign=false -c core.hooksPath=/dev/null commit -q --allow-empty -m empty || exit 3
    [ "$(tree_hash)" = "$k_committed" ] || exit 6
    k_src0=$(tree_hash src-tauri)
    printf 'probe\n' >>docs/themes.md
    git -c commit.gpgsign=false -c core.hooksPath=/dev/null commit -qam docs || exit 3
    [ "$(tree_hash src-tauri)" = "$k_src0" ] || exit 7
    printf '\x00\x01' >e2e/fixtures/images/i.png; k_b1=$(tree_hash e2e)
    printf '\x00\x02' >e2e/fixtures/images/i.png; k_b2=$(tree_hash e2e)
    [ "$k_b1" != "$k_b2" ] || exit 8
    git checkout -q -- e2e/fixtures/images/i.png
    # a name git would quote (a quote and a tab in it): edited and new, it still counts
    printf 'q\n' >'src/lib/we"ird\tname.ts'; k_q0=$(tree_hash src)
    [ "$k_q0" != "$(git checkout -q -- . 2>/dev/null; rm -f 'src/lib/we"ird\tname.ts'; tree_hash src)" ] || exit 11
    # a new file: untracked = staged = committed
    k_n0=$(tree_hash src); printf 'new\n' >src/lib/newfile.ts; k_nu=$(tree_hash src)
    [ "$k_nu" != "$k_n0" ] || exit 9
    git add src/lib/newfile.ts; k_ns=$(tree_hash src)
    git -c commit.gpgsign=false -c core.hooksPath=/dev/null commit -qm newfile || exit 3
    k_nc=$(tree_hash src)
    [ "$k_nu" = "$k_ns" ] && [ "$k_ns" = "$k_nc" ] || exit 10
    git -c commit.gpgsign=false -c core.hooksPath=/dev/null reset -q --hard HEAD~4 || exit 3
  ) && ok "content keys: unstaged = staged = committed (edits and new files); an empty or unrelated commit keeps keys; binary edits differ" ||
    fail "content keys" "a key depends on more than content (exit $?)"

  t_key() { # <step>: the step's inputs id inside the throwaway repo
    local -a p
    mapfile -t p < <(inputs_of "$1")
    (cd "$throw" && tree_hash "${p[@]}")
  }
  (
    mkdir -p "$throw/tools"
    export KALEM_7Z="$throw/tools/seven zip"
    export PATH="$throw/tools:$PATH"
    printf '#!/bin/sh\nexit 0\n' >"$KALEM_7Z"
    cp "$KALEM_7Z" "$throw/tools/cargo-xwin"
    chmod +x "$KALEM_7Z" "$throw/tools/cargo-xwin"
    for spec in 'no-AI gate' 'staging build order'; do
      case $spec in 'no-AI gate') path=$KALEM_7Z ;; *) path=$throw/tools/cargo-xwin ;; esac
      before=$(with_tool_key "$spec" fixed)
      printf '# replaced in place\n' >>"$path"
      after=$(with_tool_key "$spec" fixed)
      [[ $before == fixed-* && $before != "$after" ]] || exit 1
    done
    mv "$KALEM_7Z" "$KALEM_7Z moved"
    [[ $(tool_inputs 'no-AI gate') == 'missing: '* ]] &&
      [[ $(with_tool_key 'no-AI gate' fixed) != "$(KALEM_7Z="$KALEM_7Z moved" with_tool_key 'no-AI gate' fixed)" ]]
  ) && ok "release keys detect in-place replacement and missing tools" ||
    fail "release tool keys" "tool replacement or removal did not change the key"
  declare -A _base_tkey=() _base_tkey_spec=()
  for s in "${ALL_STEPS[@]}"; do
    spec=${_spec_of[$s]}
    if [ -z "${_base_tkey_spec[$spec]:-}" ]; then
      _base_tkey_spec[$spec]=$(t_key "$s")
    fi
    _base_tkey[$s]=${_base_tkey_spec[$spec]}
  done
  # t_round <probe> <changed> <unchanged...>: the tracked probe is inside the changed set only
  # (checked via covered_by, the same logic the scanner uses); changing it changes that key
  # and no other; then it is checked out again.
  t_round() {
    local probe=$1 ch=$2 id bad=0
    shift 2
    [ -f "$throw/$probe" ] || { fail "$ch round" "missing throwaway file $probe"; return; }
    covered_by "$ch" "$probe" || { fail "$ch round" "$probe is not in its inputs"; return; }
    for id in "$@"; do
      covered_by "$id" "$probe" && { fail "$ch round" "$probe is also in $id's inputs (bad control)"; return; }
    done
    local k0c k1c k1u
    k0c=${_base_tkey[$ch]}
    printf 'probe\n' >>"$throw/$probe"
    k1c=$(t_key "$ch")
    [ "$k1c" != "$k0c" ] || { fail "$ch key" "unchanged after changing $probe"; bad=1; }
    for id in "$@"; do
      k1u=$(t_key "$id")
      [ "$k1u" = "${_base_tkey[$id]}" ] || { fail "$id key" "changed after changing $probe (outside its inputs)"; bad=1; }
    done
    (cd "$throw" && git checkout -q -- "$probe") || { fail "$probe" "restore failed"; return; }
    [ "$bad" = 0 ] && ok "$ch changes on $probe; $* do not"
  }
  # t_round_changes <probe> <step>: no control (common files are in every narrowed set)
  t_round_changes() {
    local probe=$1 ch=$2 k0c k1c
    [ -f "$throw/$probe" ] || { fail "$ch round" "missing throwaway file $probe"; return; }
    covered_by "$ch" "$probe" || { fail "$ch round" "$probe is not in its inputs"; return; }
    k0c=${_base_tkey[$ch]}
    printf 'probe\n' >>"$throw/$probe"
    k1c=$(t_key "$ch")
    (cd "$throw" && git checkout -q -- "$probe") || { fail "$probe" "restore failed"; return; }
    [ "$k1c" != "$k0c" ] && ok "$ch changes on $probe" || fail "$ch key" "unchanged after changing $probe"
  }
  # t_round_untracked <probe> <changed> <unchanged>: an untracked file behaves the same; for
  # café.md a second content change must change the key again (hashed by content, NUL-safe)
  t_round_untracked() {
    local probe=$1 ch=$2 un=$3 k0c k0u k1c k1u k2c bad=0
    [ -e "$throw/$probe" ] && { fail "$ch round" "$probe already exists"; return; }
    covered_by "$ch" "$probe" || { fail "$ch round" "$probe is not in its inputs"; return; }
    covered_by "$un" "$probe" && { fail "$ch round" "$probe is also in $un's inputs (bad control)"; return; }
    k0c=${_base_tkey[$ch]}; k0u=${_base_tkey[$un]}
    mkdir -p "$(dirname "$throw/$probe")"
    printf 'untracked one\n' >"$throw/$probe"
    k1c=$(t_key "$ch"); k1u=$(t_key "$un")
    [ "$k1c" != "$k0c" ] || { fail "$ch key" "unchanged by untracked $probe"; bad=1; }
    [ "$k1u" = "$k0u" ] || { fail "$un key" "changed by untracked $probe (outside its inputs)"; bad=1; }
    printf 'untracked two\n' >"$throw/$probe"
    k2c=$(t_key "$ch")
    [ "$k2c" != "$k1c" ] || { fail "$ch key" "content change to untracked $probe ignored (name-only hash?)"; bad=1; }
    rm -f "$throw/$probe"
    [ "$bad" = 0 ] && ok "$ch changes on untracked $probe (by content); $un does not"
  }

  t_round src-tauri/src/a.rs "cargo fmt --check" "no openssl"
  t_round src-tauri/src/a.rs "cargo clippy" "no openssl"
  t_round scripts/clippy-matrix.sh "cargo clippy" "cargo fmt --check" "names dataset"
  t_round scripts/clippy-matrix.sh "cargo clippy (Windows)" "cargo fmt --check" "names dataset"
  t_round src-tauri/src/a.rs "cargo clippy (Android)" "no openssl"
  for s in "cargo fmt --check" "cargo clippy (Android)" "cargo test" "timing tests (Rust: core)" "timing tests (Rust: sync)" "timing tests (JS)" "build-win" "build-linux"; do
    t_round src-tauri/gen/android/app/build.gradle.kts "android gradle" "$s"
  done
  t_round scripts/build-android.sh "no-sync deps" "names dataset"
  t_round src-tauri/Cargo.toml "no openssl" "names dataset"
  t_round src-tauri/Cargo.toml "no-sync deps" "names dataset"
  t_round src-tauri/Cargo.toml "sans-IO sync" "names dataset"
  t_round crates/kalem-sync-engine/src/lib.rs "cargo clippy" "names dataset"
  t_round crates/kalem-sync-engine/src/lib.rs "sync legibility" "names dataset"
  t_round docs/sync-engine-map.md "sync legibility" "cargo clippy"
  t_round scripts/check-sync-legibility.py "sync legibility" "names dataset"
  t_round crates/rustfmt.toml "cargo clippy" "names dataset"
  t_round crates/kalem-sync-engine/src/lib.rs "cargo test (engine)" "names dataset"
  t_round crates/kalem-sync-engine/src/lib.rs "cargo test" "names dataset"
  t_round crates/kalem-sync-engine/src/lib.rs "cargo test --features ai" "names dataset"
  t_round crates/kalem-sync-engine/src/lib.rs "i18n lint" "names dataset"
  t_round crates/kalem-sync-engine/Cargo.toml "sans-IO sync" "names dataset"
  t_round crates/kalem-sync-engine/Cargo.toml "no-sync deps" "names dataset"
  t_round crates/kalem-sync-engine/src/sim/oracle/probe.rs "cargo clippy" "cargo clippy (Android)" "android gradle" "no openssl" "no-AI deps" "updater deps" "no-sync deps" "sync wasm32" "no-AI dist" "build-win" "build-linux" "staging build order"
  t_round crates/kalem-sync-engine/src/sim/oracle/probe.rs "sans-IO sync" "sync wasm32" "cargo clippy (Android)" "no-sync deps"
  t_round crates/kalem-sync-engine/src/shared/mod.rs "cargo clippy (Android)" "names dataset"
  t_round crates/kalem-sync-engine/src/shared/mod.rs "sync wasm32" "names dataset"
  t_round crates/kalem-sync-engine/src/shared/mod.rs "build-win" "names dataset"
  for s in "sync legibility" "cargo fmt --check" "cargo clippy" "cargo clippy (Windows)" \
    "cargo clippy (Android)" "android gradle" "cargo test (engine)" \
    "cargo test (sync)" "no openssl" "no-AI deps" "updater deps" \
    "sans-IO sync" "sync wasm32" "no-sync deps" "i18n lint" "timing tests (Rust: core)" "timing tests (Rust: sync)" \
    "no-AI dist" "no-AI gate" "no-AI gate (Linux)" "build-win" "build-linux" "staging build order"; do
    t_round crates/kalem-sync-crypto/src/lib.rs "$s" "names dataset"
  done
  t_round crates/kalem-sync-crypto/src/lib.rs "timing tests (Rust: core)" "timing tests (JS)"
  t_round crates/kalem-sync-crypto/src/lib.rs "timing tests (Rust: sync)" "timing tests (JS)"
  t_round crates/kalem-sync-crypto/src/lib.rs "cargo test (engine)" "names dataset"
  t_round crates/kalem-sync-crypto/Cargo.toml "sans-IO sync" "names dataset"
  t_round crates/kalem-publish-client/src/lib.rs "cargo clippy" "names dataset"
  t_round crates/kalem-publish-client/src/lib.rs "cargo test (publish)" "cargo test (sync)" "timing tests (Rust: sync)" "names dataset"
  t_round crates/kalem-publish-client/src/lib.rs "cargo test" "names dataset"
  t_round crates/kalem-publish/src/lib.rs "cargo test (publish)" "cargo test (sync)" "timing tests (Rust: sync)" "names dataset"
  t_round crates/kalem-publish/src/lib.rs "cargo test" "names dataset"
  t_round crates/kalem-publish/src/lib.rs "cargo clippy (Android)" "names dataset"
  t_round crates/kalem-publish/src/lib.rs "android gradle" "names dataset"
  t_round crates/kalem-installer/src/main.rs "cargo test" "timing tests (Rust: core)" "timing tests (Rust: sync)" "names dataset"
  t_round crates/kalem-net/src/tls.rs "cargo clippy" "names dataset"
  t_round crates/kalem-net/src/tls.rs "cargo test (publish)" "names dataset"
  t_round crates/kalem-net/src/tls.rs "cargo test (sync)" "names dataset"
  t_round crates/kalem-net/src/tls.rs "cargo test" "names dataset"
  t_round scripts/build-win.sh "no-sync deps" "sans-IO sync"
  t_round scripts/build-mac.sh "no-sync deps" "names dataset"
  t_round scripts/release.ts "no-sync deps" "names dataset"
  t_round src-tauri/tauri.ai.conf.json "no-sync deps" "names dataset"
  t_round src-tauri/tauri.windows.conf.json "no-sync deps" "names dataset"
  t_round src/lib/ipc/types/t.ts "cargo test" "cargo clippy"
  t_round src/lib/other.ts "svelte-check" "cargo clippy"
  t_round e2e/helpers/h.ts "e2e typecheck" "svelte-check"
  t_round scripts/other.sh "i18n lint" "svelte-check"
  t_round_changes .oxlintrc.json "i18n lint"
  t_round src-tauri/src/a.rs "i18n lint" "names dataset"
  t_round src-tauri/resources/names.v1.json "names dataset" "no openssl"
  t_round src-tauri/tauri.conf.json "playwright e2e" "svelte-check"
  t_round src-tauri/tests/fixtures/contract/c.json "vitest" "names dataset"
  t_round src-tauri/tests/fixtures/contract/c.json "web build" "names dataset"
  t_round design-demos/3-designer.html "vitest" "svelte-check"
  t_round public/theme-boot.js "vitest" "svelte-check"
  t_round crates/kalem-core/src/lib.rs "cargo clippy" "names dataset"
  t_round crates/kalem-core/src/lib.rs "cargo test" "names dataset"
  t_round crates/kalem-core/src/lib.rs "cargo test (sync)" "names dataset"
  t_round crates/kalem-core/Cargo.toml "no-sync deps" "names dataset"
  while IFS= read -r ws_member; do
    [ -n "$ws_member" ] || continue
    t_round_untracked "$ws_member/src/ws_probe.rs" "cargo clippy" "names dataset"
    t_round_untracked "$ws_member/src/ws_probe.rs" "cargo fmt --check" "names dataset"
    case "$ws_member" in
      src-tauri|crates/kalem-core|crates/kalem-installer)
        t_round_untracked "$ws_member/src/ws_probe.rs" "cargo test" "names dataset" ;;
      crates/kalem-ai)
        t_round_untracked "$ws_member/src/ws_probe.rs" "cargo test --features ai" "names dataset"
        t_round_untracked "$ws_member/src/ws_probe.rs" "timing tests (Rust: core)" "names dataset" ;;
      crates/kalem-net)
        t_round_untracked "$ws_member/src/ws_probe.rs" "cargo test (publish)" "names dataset"
        t_round_untracked "$ws_member/src/ws_probe.rs" "cargo test (sync)" "names dataset" ;;
      crates/kalem-publish|crates/kalem-publish-client)
        t_round_untracked "$ws_member/src/ws_probe.rs" "cargo test (publish)" "names dataset" ;;
      crates/kalem-sync-shell)
        t_round_untracked "$ws_member/src/ws_probe.rs" "cargo test (sync)" "names dataset" ;;
      crates/kalem-sync-engine|crates/kalem-sync-crypto)
        t_round_untracked "$ws_member/src/ws_probe.rs" "cargo test (engine)" "names dataset" ;;
      *)
        fail "workspace member test coverage" "unmapped workspace member: $ws_member" ;;
    esac
  done < <(python3 -c 'import re; text=open("Cargo.toml").read(); m=re.search(r"(?ms)^\[workspace\].*?^members\s*=\s*\[(.*?)\]", text); print("\n".join(re.findall(r"\"([^\"]+)\"", m.group(1)))) if m else None')
  t_round src-tauri/src/core/guide.rs "vitest" "svelte-check"
  t_round crates/kalem-core/src/tests/snapshots/s.snap "vitest" "names dataset"
  t_round e2e/fixtures/themes/t.json "vitest" "svelte-check"
  t_round e2e/fixtures/themes/t.json "timing tests (JS)" "timing tests (Rust: core)" "timing tests (Rust: sync)" "cargo clippy"
  t_round src/lib/other.ts "timing tests (JS)" "timing tests (Rust: core)" "timing tests (Rust: sync)"
  t_round src/lib/research/opens.ts "cargo test" "cargo clippy"
  t_round e2e/fixtures/images/i.png "cargo test" "svelte-check"
  t_round e2e/real/startup.js "i18n lint" "svelte-check"
  t_round scripts/disk-guard.sh "build-linux" "build-win"
  t_round crates/kalem-core/src/project/gitattributes.txt "xbuild-spike" "exe + setup exist"
  t_round crates/xbuild-spike/main.rs "xbuild-spike" "cargo clippy"
  t_round scripts/epubcheck.sh "epubcheck" "names dataset"
  t_round scripts/check-bundle.ts "bundle" "names dataset"
  t_round scripts/check-noai.ts "no-AI dist" "names dataset"
  t_round scripts/release.ts "no-AI dist" "names dataset"
  t_round scripts/build-win.sh "build-win" "build-linux"
  t_round scripts/build-linux.sh "build-linux" "build-arch" "names dataset"
  t_round scripts/build-arch.sh "build-arch" "build-linux" "names dataset"
  t_round packaging/arch/PKGBUILD "build-arch" "build-linux" "names dataset"
  t_round scripts/build-staging.sh "staging build order" "build-win" "build-linux"
  t_round scripts/check-noai.ts "staging build order" "build-win"
  t_round scripts/release.ts "staging build order" "build-win"
  t_round scripts/disk-guard.sh "staging build order" "build-win"
  t_round src-tauri/tauri.staging.conf.json "staging build order" "names dataset"
  t_round src/lib/other.ts "build-win" "staging build order"
  t_round public/theme-boot.js "build-win" "staging build order"
  t_round scripts/web-build.ts "web build" "staging build order" "names dataset"
  t_round scripts/web-build.ts "build-win" "staging build order" "names dataset"
  t_round scripts/web-build.ts "build-linux" "staging build order" "names dataset"
  t_round docs/themes.md "vitest" "cargo clippy"
  t_round docs/themes.md "timing tests (JS)" "timing tests (Rust: core)" "timing tests (Rust: sync)" "cargo clippy"
  t_round docs/sync.md "update config" "cargo clippy" "playwright e2e" "build-win"
  t_round AGENTS.md "update config" "exe + setup exist" "cargo clippy"
  t_round CLAUDE.md "update config" "exe + setup exist" "cargo clippy"
  t_round README.md "update config" "exe + setup exist" "cargo clippy"
  t_round CONTRIBUTING.md "update config" "exe + setup exist" "cargo clippy"
  t_round LICENSE "update config" "exe + setup exist" "cargo clippy"
  t_round_changes index.html "exe + setup exist"
  t_round_changes package.json "cargo test"
  t_round_changes Cargo.toml "sans-IO sync"
  t_round_changes Cargo.lock "no openssl"
  t_round_changes Cargo.lock "no-sync deps"
  t_round_changes .cargo/config.toml "no openssl"
  t_round_changes .cargo/config.toml "exe + setup exist"
  t_round_changes .env "exe + setup exist"
  t_round_changes scripts/gate.sh "cargo clippy"
  t_round_changes scripts/gate.sh "names dataset"
  t_round_untracked src/café.md "vitest" "cargo clippy"
  t_round_untracked docs/probe.md "update config" "cargo clippy"
  t_round_untracked src/probe2.ts "svelte-check" "cargo clippy"
  t_round crates/kalem-sync-shell/src/hosted_fake/floor-count "cargo test (sync)" "names dataset"
  t_round crates/kalem-sync-shell/src/hosted_fake/floor-count "cargo test" "names dataset"
  t_round crates/kalem-sync-shell/src/hosted_fake/floor-count "timing tests (Rust: sync)" "names dataset"
  t_round crates/kalem-sync-shell/src/hosted_fake/floor-count "timing tests (Rust: core)" "names dataset"
  t_round crates/kalem-sync-shell/src/hosted_fake/floor-count "no-AI deps" "names dataset"
  if [ "$(t_key "update config")" = "${_base_tkey["update config"]}" ]; then
    ok "throwaway repo baseline intact after all key rounds"
  else
    fail "throwaway baseline" "throwaway repo dirty after key rounds"
  fi

  # The sync step's sibling key: the HEAD id plus the listed paths' content at that
  # commit. A throwaway kalem-sync-shaped repo under $TMPDIR stands in
  # (KALEM_SYNC_DIR points at it; never the real sibling): an uncommitted edit
  # neither changes the key nor reaches the HEAD worktree the step tests; a new
  # commit changes the key; a commit outside the listed paths does not; a missing
  # sibling hashes as `none`; and the worktree is gone after the step's helpers
  # run. And no repo-side inputs key moves when the sibling changes: the hash
  # joins only the sync step's reuse key (the wiring beside the burn-in's base),
  # never inputs_of.
  local sib_repo sib_h0 sib_h1 k_sync0 k_cargo0 k_names0 sib_wt
  sib_repo=$tmp/sibling
  mkdir -p "$sib_repo" || { fail "sibling" "cannot make $sib_repo"; return 1; }
  ( cd "$sib_repo" || exit 1
    git init -q . || exit 1
    git config user.email selftest@kalem.test
    git config user.name selftest
    mkdir -p fake contract docs
    printf 'fake\n' >fake/fake.ts
    printf 'contract\n' >contract/case.json
    printf 'pkg\n' >package.json
    printf 'lock\n' >bun.lock
    printf 'docs\n' >docs/note.md
    git add -A || exit 1
    git -c commit.gpgsign=false -c core.hooksPath=/dev/null commit -qm init || exit 1
  ) || { fail "sibling" "cannot init $sib_repo"; return 1; }
  s_hash() { KALEM_SYNC_DIR=$sib_repo sibling_hash; }
  s_head() { KALEM_SYNC_DIR=$sib_repo sibling_head; }
  s_commit() { # <file> <msg>: append a probe line and commit it
    printf 'probe\n' >>"$sib_repo/$1"
    (cd "$sib_repo" && git -c commit.gpgsign=false -c core.hooksPath=/dev/null commit -qam "$2") ||
      { fail "$1" "commit failed"; return 1; }
  }
  s_round_dirty() { # <file>: an uncommitted edit to it changes no key; then restore
    local h0 h1
    h0=$(s_hash)
    printf 'probe\n' >>"$sib_repo/$1"
    h1=$(s_hash)
    (cd "$sib_repo" && git checkout -q -- "$1") || { fail "$1" "restore failed"; return; }
    if [ "$h1" = "$h0" ]; then ok "an uncommitted edit to $1 changes no key"; else fail "sibling hash" "changed on an uncommitted edit to $1"; fi
  }
  s_round_dirty fake/fake.ts
  s_round_dirty contract/case.json
  s_round_dirty package.json
  s_round_dirty bun.lock
  # the dirty flag and the HEAD worktree, with an uncommitted edit in place
  printf 'probe-dirty\n' >>"$sib_repo/fake/fake.ts"
  if KALEM_SYNC_DIR=$sib_repo sibling_dirty; then ok "the sibling reads dirty with an uncommitted edit"; else fail "sibling dirty" "clean despite an uncommitted edit"; fi
  sib_wt=$(sync_head_prepare "$sib_repo") || fail "sibling worktree" "prepare failed"
  if [ -n "${sib_wt:-}" ]; then
    if grep -q probe-dirty "$sib_wt/fake/fake.ts" 2>/dev/null; then
      fail "sibling worktree" "the uncommitted edit reaches what runs"
    else
      ok "the uncommitted edit never reaches the HEAD worktree"
    fi
    if [ "$(git -C "$sib_wt" rev-parse HEAD 2>/dev/null)" = "$(s_head)" ]; then
      ok "the worktree is the keyed HEAD"
    else
      fail "sibling worktree" "not at the keyed HEAD"
    fi
    sync_head_cleanup "$sib_repo" "$sib_wt"
    if [ -e "$sib_wt" ] || git -C "$sib_repo" worktree list 2>/dev/null | grep -q kalem-gate-head; then
      fail "sibling worktree" "still there after cleanup"
    else
      ok "the worktree is gone after the step"
    fi
    if git -C "$sib_repo" status --porcelain 2>/dev/null | grep -q kalem-gate-head; then
      fail "sibling worktree" "dirties the sibling's status"
    else
      ok "the worktree never dirties the sibling's status"
    fi
  fi
  (cd "$sib_repo" && git checkout -q -- fake/fake.ts) || fail "fake/fake.ts" "restore failed"
  if KALEM_SYNC_DIR=$sib_repo sibling_dirty; then fail "sibling dirty" "dirty on a clean tree"; else ok "the sibling reads clean on a clean tree"; fi
  # a new commit moves the key; the key is HEAD-keyed, so any commit moves it, even
  # outside the listed paths, while its listed-paths component (after the last `-`)
  # moves only with those paths
  sib_h0=$(s_hash)
  s_commit fake/fake.ts probe-fake || return 1
  sib_h1=$(s_hash)
  if [ "$sib_h1" != "$sib_h0" ]; then ok "the sibling hash changes on a new commit touching fake/fake.ts"; else fail "sibling hash" "unchanged after committing fake/fake.ts"; fi
  if [ "${sib_h1##*-}" != "${sib_h0##*-}" ]; then ok "the listed-paths component changes with fake/fake.ts"; else fail "sibling hash" "listed-paths component unchanged after committing fake/fake.ts"; fi
  sib_h0=$(s_hash)
  s_commit docs/note.md probe-docs || return 1
  sib_h1=$(s_hash)
  if [ "$sib_h1" != "$sib_h0" ]; then ok "any new sibling commit moves the key (HEAD-keyed)"; else fail "sibling hash" "unchanged after a new commit"; fi
  if [ "${sib_h1##*-}" = "${sib_h0##*-}" ]; then ok "the listed-paths component ignores a commit outside its paths (docs/note.md)"; else fail "sibling hash" "listed-paths component changed on docs/note.md"; fi
  if [ "$(KALEM_SYNC_DIR=$tmp/no-such-sibling sibling_hash)" = none ]; then
    ok "a missing sibling hashes as none"
  else
    fail "sibling hash" "a missing sibling is not none"
  fi
  local pub_h0 pub_h1
  pub_h0=$(KALEM_PUBLISH_DIR=$sib_repo publish_sibling_hash)
  printf 'probe-pub-dirty\n' >>"$sib_repo/fake/fake.ts"
  if KALEM_PUBLISH_DIR=$sib_repo publish_sibling_dirty; then ok "publish sibling reads dirty with an uncommitted edit"; else fail "publish sibling dirty" "clean despite an uncommitted edit"; fi
  pub_h1=$(KALEM_PUBLISH_DIR=$sib_repo publish_sibling_hash)
  (cd "$sib_repo" && git checkout -q -- fake/fake.ts) || fail "publish fake/fake.ts" "restore failed"
  if [ "$pub_h1" = "$pub_h0" ]; then ok "publish sibling hash ignores uncommitted edits (HEAD-keyed)"; else fail "publish sibling hash" "changed on an uncommitted edit"; fi
  s_commit fake/fake.ts probe-pub-commit || return 1
  pub_h1=$(KALEM_PUBLISH_DIR=$sib_repo publish_sibling_hash)
  if [ "$pub_h1" != "$pub_h0" ]; then ok "publish sibling hash changes on a new sibling commit"; else fail "publish sibling hash" "unchanged after committing fake/fake.ts"; fi
  if [ "$(KALEM_PUBLISH_DIR=$tmp/no-such-sibling publish_sibling_hash)" = none ]; then
    ok "a missing publish sibling hashes as none"
  else
    fail "publish sibling hash" "a missing publish sibling is not none"
  fi
  local suf_nosib suf_rel suf_req suf_serve suf_present suf_file suf_link
  suf_nosib=$(KALEM_SYNC_DIR=$tmp/no-such-sibling KALEM_SYNC_SERVE_PATH="" release=0 sync_require_fake_env="" sync_step_suffix)
  suf_rel=$(KALEM_SYNC_DIR=$tmp/no-such-sibling KALEM_SYNC_SERVE_PATH="" release=1 sync_require_fake_env="" sync_step_suffix)
  suf_req=$(KALEM_SYNC_DIR=$tmp/no-such-sibling KALEM_SYNC_SERVE_PATH="" release=0 sync_require_fake_env=1 sync_step_suffix)
  suf_serve=$(KALEM_SYNC_DIR=$tmp/no-such-sibling KALEM_SYNC_SERVE_PATH=/tmp/fake.ts release=0 sync_require_fake_env="" sync_step_suffix)
  suf_present=$(KALEM_SYNC_DIR=$sib_repo KALEM_SYNC_SERVE_PATH="" release=0 sync_require_fake_env="" sync_step_suffix)
  : >"$tmp/not-a-dir"
  ln -s "$tmp/dangling-target" "$tmp/dangling-link"
  suf_file=$(KALEM_SYNC_DIR=$tmp/not-a-dir KALEM_SYNC_SERVE_PATH="" release=0 sync_require_fake_env="" sync_step_suffix)
  suf_link=$(KALEM_SYNC_DIR=$tmp/dangling-link KALEM_SYNC_SERVE_PATH="" release=0 sync_require_fake_env="" sync_step_suffix)
  if [ "$suf_nosib" = no-sibling-none ] && [ "$suf_rel" = strict-none ] && [ "$suf_req" = strict-none ] &&
     [ "$suf_serve" = strict-none ] && [ "$suf_file" = strict-none ] && [ "$suf_link" = strict-none ] &&
     [ "$suf_present" = "strict-$(s_hash)" ]; then
    ok "sync_step_suffix isolates contributor no-sibling runs from strict (--release, REQUIRE_FAKE, SERVE_PATH, file/symlink, present sibling)"
  else
    fail "sync_step_suffix" "got nosib=$suf_nosib rel=$suf_rel req=$suf_req serve=$suf_serve file=$suf_file link=$suf_link present=$suf_present"
  fi
  k_sync0=$(t_key "cargo test (sync)"); k_cargo0=$(t_key "cargo test"); k_names0=$(t_key "names dataset")
  s_commit fake/fake.ts probe-again || return 1
  if [ "$(t_key "cargo test (sync)")" = "$k_sync0" ] &&
     [ "$(t_key "cargo test")" = "$k_cargo0" ] &&
     [ "$(t_key "names dataset")" = "$k_names0" ]; then
    ok "a new sibling commit moves no repo-side inputs key"
  else
    fail "sibling key" "a repo-side inputs key moved when the sibling changed"
  fi

  # changed_files() fallback: a local branch without @{upstream} falls back to merge-base
  # with origin/main so non-build commits do not trigger build-win; with neither, it fails closed.
  local cf_repo cf_out
  cf_repo=$tmp/changed-files
  mkdir -p "$cf_repo" || { fail "changed_files" "cannot make $cf_repo"; return 1; }
  ( cd "$cf_repo" || exit 1
    git init -q -b main . || exit 1
    git config user.email selftest@kalem.test
    git config user.name selftest
    printf 'a\n' >note.txt
    git add note.txt || exit 1
    git -c commit.gpgsign=false -c core.hooksPath=/dev/null commit -qm init || exit 1
  ) || { fail "changed_files" "cannot init $cf_repo"; return 1; }
  cf_out=$(cd "$cf_repo" && changed_files)
  if [ "$cf_out" = no-upstream ]; then
    ok "changed_files fails closed with neither @{upstream} nor origin/main"
  else
    fail "changed_files" "expected no-upstream without remote, got: $cf_out"
  fi
  ( cd "$cf_repo" || exit 1
    git update-ref refs/remotes/origin/main HEAD || exit 1
    git checkout -qb local-land || exit 1
    mkdir -p crates/kalem-sync-engine/src
    printf '// sync\n' >crates/kalem-sync-engine/src/probe.rs
    git add crates/kalem-sync-engine/src/probe.rs || exit 1
    git -c commit.gpgsign=false -c core.hooksPath=/dev/null commit -qm sync-change || exit 1
  ) || { fail "changed_files" "cannot setup origin/main branch"; return 1; }
  cf_out=$(cd "$cf_repo" && changed_files)
  if [ "$cf_out" = "crates/kalem-sync-engine/src/probe.rs" ] && ! grep -qE "$BUILD_PATHS" <<<"$cf_out"; then
    ok "changed_files falls back to origin/main on a local branch without @{upstream}"
  else
    fail "changed_files" "unexpected fallback output: $cf_out"
  fi
  printf 'x\n' >"$cf_repo/Cargo.toml"
  cf_out=$(cd "$cf_repo" && changed_files)
  if grep -qE "$BUILD_PATHS" <<<"$cf_out"; then
    ok "changed_files fallback still catches BUILD_PATHS edits"
  else
    fail "changed_files" "fallback missed Cargo.toml in BUILD_PATHS (got: $cf_out)"
  fi

  # Sync E3 commit G: the sync floor check proves itself on fixtures (never the
  # repo): a floor file listing a row that was not seen fails naming it; the
  # count, the pass, and the pre-commit-5 "none yet" state are covered too.
  local fl_repo fl_out
  fl_repo=$tmp/floor
  mkdir -p "$fl_repo" || { fail "floor" "cannot make $fl_repo"; return 1; }
  printf 'test hosted_fake::a ... ok\ntest hosted_fake::b ... ok\ntest core::project::x ... ok\ntest hosted_fake::c ... FAILED\n' >"$fl_repo/cap"
  printf '2\n' >"$fl_repo/floor-count"
  printf 'method\troute\tstatus\tcode\nPOST\t/challenge\t201\t\nGET\t/meta\t200\t\n' >"$fl_repo/floor.tsv"
  printf 'POST\t/challenge\t201\n' >"$fl_repo/seen"
  if fl_out=$(check_sync_floor "$fl_repo/cap" "$fl_repo/seen" "$fl_repo" 2>&1); then
    fail "floor check" "a floor row that was not seen did not fail"
  elif grep -q '/meta' <<<"$fl_out"; then
    ok "the floor check fails naming a floor row that was not seen"
  else
    fail "floor check" "failed without naming the unseen row (got: $fl_out)"
  fi
  printf 'GET\t/meta\t200\n' >>"$fl_repo/seen"
  if fl_out=$(check_sync_floor "$fl_repo/cap" "$fl_repo/seen" "$fl_repo" 2>&1); then
    ok "the floor check passes when every row was seen"
  else
    fail "floor check" "failed with every row seen (got: $fl_out)"
  fi
  printf '3\n' >"$fl_repo/floor-count"
  if fl_out=$(check_sync_floor "$fl_repo/cap" "$fl_repo/seen" "$fl_repo" 2>&1); then
    fail "floor check" "a wrong floor-count did not fail"
  elif grep -q 'floor-count' <<<"$fl_out"; then
    ok "the floor check fails when the count differs from floor-count"
  else
    fail "floor check" "failed without naming floor-count (got: $fl_out)"
  fi
  mkdir -p "$fl_repo/empty"
  printf 'test core::project::x ... ok\n' >"$fl_repo/empty-cap"
  : >"$fl_repo/empty-seen"
  if fl_out=$(KALEM_SYNC_REQUIRE_FAKE=0 check_sync_floor "$fl_repo/empty-cap" "$fl_repo/empty-seen" "$fl_repo/empty" 2>&1); then
    if grep -q 'none yet' <<<"$fl_out"; then
      ok "the floor check prints 'floor: none yet' with no floor files and no fake-backed tests"
    else
      fail "floor check" "the empty floor passed silently (got: $fl_out)"
    fi
  else
    fail "floor check" "the empty floor failed (got: $fl_out)"
  fi
  if fl_out=$(KALEM_SYNC_REQUIRE_FAKE=1 check_sync_floor "$fl_repo/empty-cap" "$fl_repo/empty-seen" "$fl_repo/empty" 2>&1); then
    fail "floor check" "the empty floor did not fail closed under KALEM_SYNC_REQUIRE_FAKE=1"
  else
    ok "the floor check fails closed on an empty floor under KALEM_SYNC_REQUIRE_FAKE=1"
  fi
  if fl_out=$(check_sync_floor "$fl_repo/empty-cap" "$fl_repo/empty-seen" "$fl_repo/does-not-exist" 2>&1); then
    fail "floor check" "a missing floor directory did not fail closed"
  else
    ok "the floor check fails closed when the floor directory is missing"
  fi
  mkdir -p "$fl_repo/no-tsv"
  printf '2\n' >"$fl_repo/no-tsv/floor-count"
  if fl_out=$(check_sync_floor "$fl_repo/cap" "$fl_repo/seen" "$fl_repo/no-tsv" 2>&1); then
    fail "floor check" "a missing floor.tsv with positive floor-count did not fail closed"
  else
    ok "the floor check fails closed when floor.tsv is missing"
  fi
  local tf_bad=0 tf_line
  for tf_line in \
    "kalem-core v0.1 [test-hooks]" \
    "kalem-sync-engine v0.1 [default,sim,vectors]" \
    "kalem v0.1 [default,sync,sync-test-hooks]" \
    "kalem-core v0.1 [test-hooks,sync]" \
    "kalem-sync-engine v0.1 [default,tomb-proof-for-tests]"; do
    check_banned_test_features "$tf_line" >/dev/null 2>&1 && { fail "test-hooks regex" "missed banned feature line: $tf_line"; tf_bad=1; }
  done
  for tf_line in \
    "kalem-core v0.1 [default,sync]" \
    "kalem-sync-engine v0.1 [default,simd,my-sim,not-test-hooks]"; do
    check_banned_test_features "$tf_line" >/dev/null 2>&1 || { fail "test-hooks regex" "false positive on clean line: $tf_line"; tf_bad=1; }
  done
  [ "$tf_bad" = 0 ] && ok "banned test-feature scanner catches start/middle/end tokens and ignores substrings"

  # files_id rounds: each step hashes only its own files on disk (never the real target/:
  # the KALEM_* overrides stand in, so no real PASS is voided; fast=0, because in --fast
  # mode cargo test hashes `-`). Changing one output changes its steps' hashes while the
  # rest stand still; an unrelated file in target/ (a test binary beside the exes, which
  # the old whole-dir hash covered) changes none; a missing output hashes unlike a present
  # one. The maker/reader pairs still share their files (cargo test + epubcheck, build-win
  # + exe + setup exist).
  f_root=$tmp/files
  mkdir -p "$f_root/flavours/plain" "$f_root/flavours/ai" "$f_root/flavours/stub" "$f_root/linux/plain" "$f_root/linux/ai" \
    "$f_root/arch/plain" "$f_root/arch/ai" "$f_root/dist/assets" "$f_root/dist-ai" "$f_root/fixtures" ||
    { fail "files throwaway" "cannot make $f_root"; return 1; }
  printf 'plain-exe\n' >"$f_root/flavours/plain/kalem.exe"
  printf 'plain-setup\n' >"$f_root/flavours/plain/kalem_0.1.0_x64-setup.exe"
  printf 'ai-exe\n' >"$f_root/flavours/ai/kalem.exe"
  printf 'ai-mcp\n' >"$f_root/flavours/ai/kalem-mcp.exe"
  printf 'ai-setup\n' >"$f_root/flavours/ai/kalem-ai_0.1.0_x64-setup.exe"
  printf 'plain-stub\n' >"$f_root/flavours/stub/kalem-installer.exe"
  printf 'ai-stub\n' >"$f_root/flavours/stub/kalem-ai-installer.exe"
  printf 'kalem\n' >"$f_root/linux/plain/kalem"
  printf 'deb\n' >"$f_root/linux/plain/kalem_0.1.0_amd64.deb"
  printf 'kalem\n' >"$f_root/linux/ai/kalem"
  printf 'mcp\n' >"$f_root/linux/ai/kalem-mcp"
  printf 'deb\n' >"$f_root/linux/ai/kalem-ai_0.1.0_amd64.deb"
  printf 'kalem\n' >"$f_root/arch/plain/kalem"
  printf 'zst\n' >"$f_root/arch/plain/kalem_0.1.0_x86_64.pkg.tar.zst"
  printf 'kalem\n' >"$f_root/arch/ai/kalem"
  printf 'mcp\n' >"$f_root/arch/ai/kalem-mcp"
  printf 'zst\n' >"$f_root/arch/ai/kalem-ai_0.1.0_x86_64.pkg.tar.zst"
  printf 'index\n' >"$f_root/dist/index.html"
  printf 'js\n' >"$f_root/dist/assets/app.js"
  printf 'ai-index\n' >"$f_root/dist-ai/index.html"
  printf 'epub\n' >"$f_root/fixtures/book.epub"
  f_id() { # <step>: files_id with the throwaway outputs standing in for the real ones
    ( fast=0 fixtures="$f_root/fixtures" \
      KALEM_FLAVOURS_DIR="$f_root/flavours" KALEM_FLAVOURS_LINUX_DIR="$f_root/linux" \
      KALEM_FLAVOURS_ARCH_DIR="$f_root/arch" \
      KALEM_DIST_DIR="$f_root/dist" KALEM_DIST_AI_DIR="$f_root/dist-ai" \
      files_id "$1" )
  }
  # f_probe <file> <changed...> + <unchanged...>: appending to the file changes the first
  # group's files hashes and none of the second's; then it is truncated back.
  f_probe() {
    local file=$1 bad=0 in_ch=1 id h1
    shift
    local -a ch=() un=()
    for id in "$@"; do
      if [ "$id" = + ]; then in_ch=0; continue; fi
      if [ "$in_ch" = 1 ]; then ch+=("$id"); else un+=("$id"); fi
    done
    [ -f "$f_root/$file" ] || { fail "files round" "missing throwaway file $file"; return; }
    local -A h0=()
    for id in "${ch[@]}" "${un[@]}"; do h0[$id]=$(f_id "$id"); done
    printf 'probe\n' >>"$f_root/$file"
    for id in "${ch[@]}"; do
      h1=$(f_id "$id")
      [ "$h1" != "${h0[$id]}" ] || { fail "$id files" "unchanged after changing $file"; bad=1; }
    done
    for id in "${un[@]}"; do
      h1=$(f_id "$id")
      [ "$h1" = "${h0[$id]}" ] || { fail "$id files" "changed after changing $file (outside its files)"; bad=1; }
    done
    truncate -s -6 "$f_root/$file" || { fail "$file" "restore failed"; return; }
    [ "$bad" = 0 ] && ok "files: $file changes ${ch[*]}; ${un[*]} stand"
  }
  f_probe flavours/plain/kalem.exe "build-win" "exe + setup exist" "no-AI gate" + \
    "web build" "build-linux" "cargo test"
  f_probe flavours/stub/kalem-installer.exe "build-win" "exe + setup exist" "no-AI gate" + \
    "web build" "build-linux" "cargo test"
  f_probe dist/assets/app.js "web build" "bundle" "no-AI dist" "no-AI gate" + \
    "build-win" "build-linux" "cargo test"
  f_probe dist-ai/index.html "web build" "no-AI dist" + "build-win" "cargo test"
  f_probe fixtures/book.epub "cargo test" "epubcheck" + "build-win" "web build"
  f_probe linux/ai/kalem "build-linux" "no-AI gate (Linux)" + "build-win" "build-arch" "web build" "cargo test"
  f_probe arch/ai/kalem "build-arch" "no-AI gate (Arch)" + "build-win" "build-linux" "web build" "cargo test"
  # an unrelated file in target/ (a test binary beside the exes) changes no step's hash
  f_unrelated() {
    local id bad=0
    local -A h0=()
    for id in "build-win" "exe + setup exist" "no-AI gate" "web build" "bundle" "no-AI dist" \
      "build-linux" "no-AI gate (Linux)" "build-arch" "no-AI gate (Arch)" "cargo test" "epubcheck"; do h0[$id]=$(f_id "$id"); done
    mkdir -p "$f_root/flavours/debug"
    printf 'test-binary\n' >"$f_root/flavours/debug/kalem-test-binary"
    for id in "build-win" "exe + setup exist" "no-AI gate" "web build" "bundle" "no-AI dist" \
      "build-linux" "no-AI gate (Linux)" "build-arch" "no-AI gate (Arch)" "cargo test" "epubcheck"; do
      [ "$(f_id "$id")" = "${h0[$id]}" ] || { fail "$id files" "changed by an unrelated file in target/"; bad=1; }
    done
    rm -f "$f_root/flavours/debug/kalem-test-binary"
    [ "$bad" = 0 ] && ok "files: an unrelated file in target/ changes no step's hash"
  }
  f_unrelated
  # a missing output hashes unlike a present one (presence, not just content)
  f_missing() {
    local h0="$1" h1
    mv "$f_root/flavours/ai/kalem-ai_0.1.0_x64-setup.exe" "$f_root/ai-setup.bak" ||
      { fail "build-win files" "cannot move the setup aside"; return; }
    h1=$(f_id "build-win")
    [ "$h1" != "$h0" ] || fail "build-win files" "a missing setup hashes like a present one"
    mv "$f_root/ai-setup.bak" "$f_root/flavours/ai/kalem-ai_0.1.0_x64-setup.exe" ||
      { fail "build-win files" "restore failed"; return; }
    [ "$(f_id "build-win")" = "$h0" ] || { fail "build-win files" "restore changed the hash"; return; }
    ok "files: a missing setup hashes unlike a present one"
  }
  f_missing "$(f_id "build-win")"

  # steps that share one set with a proven representative above
  st_same() {
    [ "${_spec_of[$1]}" = "${_spec_of[$2]}" ] && ok "$1 shares its inputs with $2" ||
      fail "$1 vs $2" "inputs differ"
  }
  st_same "cargo clippy (Windows)" "cargo clippy"
  st_same "cargo test --features ai" "cargo test"
  st_same "cargo test (engine)" "sans-IO sync"
  st_same "ts-rs types clean" "cargo test"
  st_same "updater deps" "no openssl"
  st_same "playwright perf" "playwright e2e"
  st_same "playwright e2e review" "playwright e2e"
  st_same "playwright burn-in" "playwright e2e"
  st_same "no-AI gate" "no-AI dist"
  st_same "no-AI gate (Linux)" "no-AI dist"
  st_same "no-AI gate (Arch)" "no-AI dist"
  st_same "step inputs self-test" "update config"
  st_same "timing tests (JS)" "vitest"

  # the sans-IO greps prove themselves on samples under the self-test's own temp dir
  # (never the repo): every banned pattern hits its one-line sample, a clean sample hits
  # nothing, and std::env hits outside src/sim/ only. The step's own greps run them.
  local sans sans_hits sans_want sans_got sans_clean sans_env
  sans=$tmp/sansio
  mkdir -p "$sans/bad" "$sans/clean" "$sans/env/src/sim" ||
    { fail "sans-IO probes" "cannot make $sans"; return 1; }
  cat >"$sans/bad/engine.rs" <<'SAMPLES'
use std::net::TcpListener;
tokio::spawn(async {});
let _client = reqwest::blocking::get(url);
let _text = std::fs::read_to_string(path);
let _handle = std::thread::spawn(work);
let _wait = std::time::Duration::from_secs(1);
let _child = std::process::Command::new("true");
let _dir = std::path::Path::new("x");
let _in = std::io::stdin().lock();
let _out = std::io::stdout().lock();
let _err = std::io::stderr().lock();
print!("quiet");
println!("loud");
eprint!("err");
eprintln!("err line");
dbg!(value);
let _start = Instant::now();
let _wall = SystemTime::now();
let _epoch = UNIX_EPOCH;
let _map: HashMap<String, String>;
let _set: HashSet<String>;
let _rnd = RandomState::new();
use std::{collections::BTreeMap};
use std::*;
use std as core_std;
extern crate std;
SAMPLES
  cat >"$sans/clean/clean.rs" <<'SAMPLES'
use std::collections::BTreeMap;
use std::collections::BTreeSet;
// a hash map in words, and instant coffee, are fine here
fn lookup(map: &BTreeMap<String, String>) -> Option<&String> { map.get("k") }
SAMPLES
  printf 'let _home = std::env::var("HOME"); // unlike src/sim/seed.rs\n' >"$sans/env/src/engine.rs"
  printf 'let _seed = std::env::var("KALEM_SEED");\n' >"$sans/env/src/sim/seed.rs"
  sans_want=$(wc -l <"$sans/bad/engine.rs")
  if sans_hits=$(sans_io_src_hits "$sans/bad"); then
    sans_got=$(printf '%s\n' "$sans_hits" | wc -l)
    [ "$sans_got" -eq "$sans_want" ] && ok "the sans-IO grep hits each banned-pattern sample ($sans_got/$sans_want)" ||
      fail "sans-IO probes" "hit $sans_got of $sans_want samples: $sans_hits"
  else
    fail "sans-IO probes" "the sans-IO grep hit none of its samples"
  fi
  if sans_clean=$(sans_io_src_hits "$sans/clean" 2>/dev/null); then
    fail "sans-IO probes" "the sans-IO grep hits the clean sample: $sans_clean"
  else
    ok "the sans-IO grep misses the clean sample (BTreeMap, 'hash map' in words)"
  fi
  sans_env=$(sans_io_env_hits "$sans/env" 2>/dev/null || true)
  if [ -n "$sans_env" ] && grep -q 'engine\.rs' <<<"$sans_env" && ! grep -q 'sim/seed\.rs:' <<<"$sans_env"; then
    ok "std::env hits outside src/sim/ only (a same-line mention hides nothing)"
  else
    fail "sans-IO probes" "std::env probe wrong: '$sans_env'"
  fi

  # the burn-in's comparison base resolves the upstream branch first, then the merge-base
  # with origin/main, then main, and fails with no base at all (a throwaway repo: branch
  # `work` one commit past `main`, so each fallback resolves a different sha)
  local base_repo base_a base_b base_got
  base_repo=$tmp/base
  mkdir -p "$base_repo" || { fail "burn-in base" "cannot make $base_repo"; return 1; }
  ( cd "$base_repo" || exit 1
    git init -q . || exit 1
    git config user.email selftest@kalem.test
    git config user.name selftest
    printf 'a\n' >f && git add f || exit 1
    git -c commit.gpgsign=false -c core.hooksPath=/dev/null commit -qm a || exit 1
    git checkout -qb work || exit 1
    printf 'b\n' >>f || exit 1
    git -c commit.gpgsign=false -c core.hooksPath=/dev/null commit -qam b || exit 1
  ) || { fail "burn-in base" "cannot init $base_repo"; return 1; }
  base_a=$(git -C "$base_repo" rev-parse HEAD~1)
  base_b=$(git -C "$base_repo" rev-parse HEAD)
  git -C "$base_repo" branch -D main >/dev/null 2>&1 || true
  base_got=$(cd "$base_repo" && burn_in_base 2>/dev/null) &&
    fail "burn-in base" "resolved '$base_got' with no base to compare with" ||
    ok "the burn-in base fails with no upstream, origin/main or main"
  git -C "$base_repo" branch -f main HEAD~1 >/dev/null
  base_got=$(cd "$base_repo" && burn_in_base 2>/dev/null)
  [ "$base_got" = "$base_a" ] && ok "the burn-in base falls back to the merge-base with main" ||
    fail "burn-in base" "main fallback gave '$base_got', want '$base_a'"
  git -C "$base_repo" update-ref refs/remotes/origin/main HEAD
  base_got=$(cd "$base_repo" && burn_in_base 2>/dev/null)
  [ "$base_got" = "$base_b" ] && ok "the burn-in base prefers origin/main over main" ||
    fail "burn-in base" "origin/main gave '$base_got', want '$base_b'"
  git -C "$base_repo" branch --set-upstream-to=main >/dev/null
  base_got=$(cd "$base_repo" && burn_in_base 2>/dev/null)
  [ "$base_got" = "$base_a" ] && ok "the burn-in base prefers the upstream branch" ||
    fail "burn-in base" "upstream gave '$base_got', want '$base_a'"

  # keep_e2e_artifacts copies a failing test's folder (trace.zip or test-failed-*.png)
  # into the run's log folder and leaves a passing one behind (a fake output dir here;
  # sparse files stand in for the 200 MB cap without costing disk)
  local fake_out logs_saved keep_out
  fake_out=$tmp/fake-e2e-out
  mkdir -p "$fake_out/pass-test-chromium" "$fake_out/fail-trace-chromium" "$fake_out/fail-shot-ai" \
    "$fake_out/big1-chromium" "$fake_out/big2-chromium" "$fake_out/meta-guard-x-chromium" "$tmp/fake-logs" "$tmp/empty-out" ||
    { fail "e2e artifacts" "cannot make $fake_out"; return 1; }
  touch "$fake_out/pass-test-chromium/attachment.txt"
  touch "$fake_out/fail-trace-chromium/trace.zip" "$fake_out/fail-shot-ai/test-failed-1.png" \
    "$fake_out/meta-guard-x-chromium/trace.zip"
  truncate -s 150M "$fake_out/big1-chromium/trace.zip" "$fake_out/big2-chromium/trace.zip" 2>/dev/null ||
    { fail "e2e artifacts" "truncate failed"; return 1; }
  logs_saved=${logs:-}
  logs=$tmp/fake-logs
  ran["playwright e2e"]=1
  keep_out=$(keep_e2e_artifacts "$fake_out" e2e "playwright e2e")
  grep -qF "kept 3 failing-test folder(s) in $tmp/fake-logs/e2e-artifacts/e2e" <<<"$keep_out" ||
    fail "e2e artifacts" "no kept-3 summary line (got: $keep_out)"
  grep -qF "skipped 1 folder(s) over the 200 MB cap" <<<"$keep_out" ||
    fail "e2e artifacts" "no skipped-1 cap line (got: $keep_out)"
  { [ -f "$tmp/fake-logs/e2e-artifacts/e2e/fail-trace-chromium/trace.zip" ] &&
    [ -f "$tmp/fake-logs/e2e-artifacts/e2e/fail-shot-ai/test-failed-1.png" ] &&
    [ -f "$tmp/fake-logs/e2e-artifacts/e2e/big1-chromium/trace.zip" ] &&
    [ ! -e "$tmp/fake-logs/e2e-artifacts/e2e/big2-chromium" ] &&
    [ ! -e "$tmp/fake-logs/e2e-artifacts/e2e/pass-test-chromium" ] &&
    [ ! -e "$tmp/fake-logs/e2e-artifacts/e2e/meta-guard-x-chromium" ]; } ||
    fail "e2e artifacts" "copied $(ls "$tmp/fake-logs/e2e-artifacts/e2e" 2>/dev/null | paste -sd' ' -), want big1 fail-shot fail-trace only"
  grep -qF "kept 3 failing-test folder(s)" "$tmp/fake-logs/playwright_e2e.log" 2>/dev/null ||
    fail "e2e artifacts" "the step log names no folder"
  keep_out=$(keep_e2e_artifacts "$tmp/empty-out" e2e "playwright e2e")
  [ -z "$keep_out" ] || fail "e2e artifacts" "an empty output dir prints '$keep_out'"
  unset 'ran[playwright e2e]'
  keep_out=$(keep_e2e_artifacts "$fake_out" e2e "playwright e2e")
  [ -z "$keep_out" ] || fail "e2e artifacts" "an unrun step prints '$keep_out'"
  logs=$logs_saved; [ -n "$logs" ] || unset logs
  [ "$fails" = 0 ] && ok "keep_e2e_artifacts keeps failing-test folders only, capped, and says where"

  # remote e2e: opt-in conf parsing, honest runner-fingerprint keying (isolated to playwright e2e),
  # live-fingerprint override on pass, no fallback on real failure, and local fallback on exit 75
  # or missing/invalid runner/output. Uses a throwaway conf and fake runner under $tmp.
  local re_dir re_conf re_runner re_logs re_state re_k0 re_k1 re_k2 re_k3 re_k4 re_k_other0 re_out re_rc re_ov
  re_dir=$tmp/remote-e2e
  re_conf=$re_dir/remote-e2e.conf
  re_runner=$re_dir/fake-runner.sh
  re_logs=$re_dir/logs
  re_state=$re_dir/state
  mkdir -p "$re_logs" "$re_state" || { fail "remote e2e" "cannot make $re_dir"; return 1; }
  re_k0=$(remote_e2e_step_key "abc-env0" "$re_conf" "run1" || true)
  [ "$re_k0" = "abc-env0" ] || fail "remote e2e" "absent conf changed local key (got '$re_k0')"
  cat >"$re_runner" <<'RUNNER'
#!/usr/bin/env bash
set -euo pipefail
dir=$(dirname "$0")
case "${1:-}" in
  fingerprint)
    cat "$dir/fp.txt" ;;
  run)
    fp_out="" logs_dir=""
    while [ "$#" -gt 0 ]; do
      case "$1" in
        --fp-out) fp_out=$2; shift 2 ;;
        --logs) logs_dir=$2; shift 2 ;;
        --) break ;;
        *) shift ;;
      esac
    done
    mode=$(cat "$dir/mode.txt")
    case "$mode" in
      pass)
        cat "$dir/live-fp.txt" >"$fp_out"
        printf '{"verdict":"PASS"}\n' >"$logs_dir/e2e-shadow.json"
        exit 0 ;;
      fail)
        cat "$dir/live-fp.txt" >"$fp_out"
        exit 1 ;;
      preempt)
        printf '{"partial":true}\n' >"$logs_dir/e2e-shadow.json"
        exit 75 ;;
      missing-fp)
        exit 0 ;;
    esac ;;
esac
RUNNER
  chmod +x "$re_runner"
  printf 'vm_image=img1\nbun_version=1.3.14\nplaywright_version=1.50\nvm_fonts_hash=f1\n' >"$re_dir/fp.txt"
  printf 'vm_image=img1\nbun_version=1.3.14\nplaywright_version=1.50\nvm_fonts_hash=f1\n' >"$re_dir/live-fp.txt"
  printf '# local remote runner config\n\nrunner = %s\n' "$re_runner" >"$re_conf"
  re_k_other0=$(t_key "cargo test")
  re_k1=$(remote_e2e_step_key "abc-env0" "$re_conf" "run1" || true)
  [ "$re_k1" != "abc-env0" ] || fail "remote e2e" "remote key matched local key"
  printf 'vm_image=img2\nbun_version=1.3.14\nplaywright_version=1.50\nvm_fonts_hash=f1\n' >"$re_dir/fp.txt"
  re_k2=$(remote_e2e_step_key "abc-env0" "$re_conf" "run1" || true)
  [ "$re_k2" != "$re_k1" ] || fail "remote e2e" "VM image change kept the same key"
  printf 'vm_image=img2\nbun_version=1.3.15\nplaywright_version=1.50\nvm_fonts_hash=f1\n' >"$re_dir/fp.txt"
  re_k3=$(remote_e2e_step_key "abc-env0" "$re_conf" "run1" || true)
  [ "$re_k3" != "$re_k2" ] || fail "remote e2e" "Bun version change kept the same key"
  printf '# runner script edit\n' >>"$re_runner"
  re_k4=$(remote_e2e_step_key "abc-env0" "$re_conf" "run1" || true)
  [ "$re_k4" != "$re_k3" ] || fail "remote e2e" "runner script replacement kept the same key"
  [ "$(t_key "cargo test")" = "$re_k_other0" ] || fail "remote e2e" "remote conf moved another step's key"
  re_local_stub() { printf 'LOCAL:%s:%s\n' "$1" "$2" >"$re_dir/local-ran"; return 0; }
  logs_saved=${logs:-}
  local state_saved=${state:-} run_saved=${run:-} mode_saved=${mode:-} burn_saved=${burn_base:-} hist_saved=${historical:-}
  logs=$re_logs state=$re_state run=selftest-run mode=commit burn_base="" historical=0
  # pass: runs remote, writes live fingerprint override, never runs local
  printf 'pass\n' >"$re_dir/mode.txt"
  printf 'vm_image=img-live\nbun_version=1.3.14\nplaywright_version=1.50\nvm_fonts_hash=f2\n' >"$re_dir/live-fp.txt"
  rm -f "$re_dir/local-ran" "$re_logs/.e2e-key-override" "$re_logs/e2e-shadow.json"
  re_out=$(remote_e2e_dispatch "$re_conf" re_local_stub "abc" "env0" "abc-env0" "e2e" 2>&1); re_rc=$?
  re_ov=$(cat "$re_logs/.e2e-key-override" 2>/dev/null || true)
  if [ "$re_rc" != 0 ] || [ -e "$re_dir/local-ran" ] || [ "$re_ov" != "abc-env0-remote-$(remote_e2e_file_id "$re_runner")-$(remote_e2e_hash_text "$(cat "$re_dir/live-fp.txt")")" ]; then
    fail "remote e2e pass" "rc=$re_rc local=$([ -e "$re_dir/local-ran" ] && echo yes || echo no) override='$re_ov'"
  fi
  # real test fail (exit 1): stays red, never falls back to local
  printf 'fail\n' >"$re_dir/mode.txt"
  rm -f "$re_dir/local-ran" "$re_logs/.e2e-key-override"
  re_out=$(remote_e2e_dispatch "$re_conf" re_local_stub "abc" "env0" "abc-env0" "e2e" 2>&1); re_rc=$?
  if [ "$re_rc" != 1 ] || [ -e "$re_dir/local-ran" ]; then
    fail "remote e2e fail" "rc=$re_rc local=$([ -e "$re_dir/local-ran" ] && echo yes || echo no)"
  fi
  # preemption / unreachable (exit 75): clears partial files, logs reason, runs local under local key
  printf 'preempt\n' >"$re_dir/mode.txt"
  rm -f "$re_dir/local-ran" "$re_logs/.e2e-key-override"
  re_out=$(remote_e2e_dispatch "$re_conf" re_local_stub "abc" "env0" "abc-env0" "e2e" 2>&1); re_rc=$?
  re_ov=$(cat "$re_logs/.e2e-key-override" 2>/dev/null || true)
  if [ "$re_rc" != 0 ] || [ "$(cat "$re_dir/local-ran" 2>/dev/null)" != "LOCAL:abc-env0:env0" ] || [ "$re_ov" != "abc-env0" ] || [ -e "$re_logs/e2e-shadow.json" ] || ! grep -q 'falling back to local' <<<"$re_out"; then
    fail "remote e2e fallback" "rc=$re_rc local='$(cat "$re_dir/local-ran" 2>/dev/null)' override='$re_ov'"
  fi
  # exit 0 without fingerprint/shadow: refuses fake PASS and falls back to local
  printf 'missing-fp\n' >"$re_dir/mode.txt"
  rm -f "$re_dir/local-ran" "$re_logs/.e2e-key-override" "$re_logs/e2e-shadow.json"
  re_out=$(remote_e2e_dispatch "$re_conf" re_local_stub "abc" "env0" "abc-env0" "e2e" 2>&1); re_rc=$?
  if [ "$re_rc" != 0 ] || [ "$(cat "$re_dir/local-ran" 2>/dev/null)" != "LOCAL:abc-env0:env0" ] || ! grep -q 'refusing fake PASS' <<<"$re_out"; then
    fail "remote e2e fake-pass guard" "rc=$re_rc out='$re_out'"
  fi
  # missing runner in conf: falls back to local under local key
  printf 'runner=%s/no-such-runner\n' "$re_dir" >"$re_conf"
  rm -f "$re_dir/local-ran" "$re_logs/.e2e-key-override"
  re_out=$(remote_e2e_dispatch "$re_conf" re_local_stub "abc" "env0" "abc-env0" "e2e" 2>&1); re_rc=$?
  if [ "$re_rc" != 0 ] || [ "$(cat "$re_dir/local-ran" 2>/dev/null)" != "LOCAL:abc-env0:env0" ] || [ "$(cat "$re_logs/.e2e-key-override" 2>/dev/null)" != "abc-env0" ]; then
    fail "remote e2e missing runner" "rc=$re_rc out='$re_out'"
  fi
  logs=$logs_saved; [ -n "$logs" ] || unset logs
  state=$state_saved; [ -n "$state" ] || unset state
  run=$run_saved; [ -n "$run" ] || unset run
  mode=$mode_saved; [ -n "$mode" ] || unset mode
  burn_base=$burn_saved; [ -n "$burn_base" ] || unset burn_base
  historical=$hist_saved; [ -n "$historical" ] || unset historical
  [ "$fails" = 0 ] && ok "remote e2e: conf parsing, runner-fingerprint key isolation, live key override, and exit-75 local fallback"

  # ledger reuse: a SKIP row (a quick check went red, so the step never ran) never shadows an
  # earlier PASS on the same inputs; a later FAIL does, and a later PASS replaces it.
  local lp_out lp_hist_saved=${history:-} lp_mode_saved=${mode:-} lp_key_saved=${stepkey0["build-win"]:-}
  history=$tmp/ledger.tsv mode=commit
  stepkey0["build-win"]=k-same
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    k-same commit r1 build-win PASS 9 f1 - \
    k-same commit r2 build-win SKIP - - "a quick check failed" \
    k-other commit r3 build-win FAIL 9 - - >"$history"
  lp_out=$(latest_pass "build-win") || lp_out=none
  [ "$lp_out" = "r1"$'\t'"f1" ] || fail "ledger reuse" "PASS then SKIP on the same inputs gave '$lp_out', want r1's PASS"
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' k-same commit r4 build-win REUSED - f1 r1 >>"$history"
  lp_out=$(latest_pass "build-win") || lp_out=none
  [ "$lp_out" = "r1"$'\t'"f1" ] || fail "ledger reuse" "PASS, SKIP, REUSED gave '$lp_out', want r1's PASS"
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' k-same commit r5 build-win FAIL 9 - - >>"$history"
  lp_out=$(latest_pass "build-win") && fail "ledger reuse" "PASS then FAIL on the same inputs was reused ('$lp_out')"
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' k-same commit r6 build-win SKIP - - - >>"$history"
  lp_out=$(latest_pass "build-win") && fail "ledger reuse" "FAIL then SKIP was reused ('$lp_out')"
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' k-same commit r7 build-win PASS 9 f2 - \
    k-same release r8 build-win FAIL 9 - - >>"$history"
  lp_out=$(latest_pass "build-win") || lp_out=none
  [ "$lp_out" = "r7"$'\t'"f2" ] || fail "ledger reuse" "a newer PASS after a FAIL gave '$lp_out', want r7 (another mode's FAIL must not count)"
  # remote-vs-local reuse: a valid local PASS on identical inputs satisfies reuse when a remote
  # runner is active, while a newer remote FAIL overrides it, a stale remote fingerprint never
  # satisfies a new fingerprint, and a remote PASS never satisfies a local-only run.
  local lp_lk_saved=${step_local_key["build-win"]:-}
  stepkey0["build-win"]=k-local-remote-r1-fp1
  step_local_key["build-win"]=k-local
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    k-local release r10 build-win PASS 9 f10 - >"$history"
  mode=release
  lp_out=$(latest_pass "build-win") || lp_out=none
  [ "$lp_out" = "r10"$'\t'"f10" ] || fail "ledger remote/local reuse" "local PASS not reused under active remote key (got '$lp_out')"
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    k-local-remote-r1-fp1 release r11 build-win FAIL 9 - - >>"$history"
  lp_out=$(latest_pass "build-win") && fail "ledger remote/local reuse" "local PASS reused after newer remote FAIL ('$lp_out')"
  [ "$(fails_on_key "build-win")" = 1 ] || fail "ledger remote/local reuse" "fails_on_key missed remote FAIL"
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    k-local-remote-r1-fp1 release r12 build-win PASS 9 f12 - >"$history"
  stepkey0["build-win"]=k-local-remote-r1-fp2
  step_local_key["build-win"]=k-local
  lp_out=$(latest_pass "build-win") && fail "ledger remote/local reuse" "stale remote fingerprint PASS reused under new fingerprint ('$lp_out')"
  stepkey0["build-win"]=k-local
  unset 'step_local_key[build-win]'
  lp_out=$(latest_pass "build-win") && fail "ledger remote/local reuse" "remote PASS reused under local-only run ('$lp_out')"
  stepkey0["build-win"]=k-local-remote-r1-fp1
  step_local_key["build-win"]=k-local
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    k-local release r13 build-win FAIL 9 - - >>"$history"
  lp_out=$(latest_pass "build-win") && fail "ledger remote/local reuse" "remote PASS reused after newer local fallback FAIL ('$lp_out')"
  # remote FAIL on an older fingerprint shadows an earlier local PASS and still counts in fails_on_key
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    k-local release r14 build-win PASS 9 f14 - \
    k-local-remote-r1-fp1 release r15 build-win FAIL 9 - - >"$history"
  stepkey0["build-win"]=k-local-remote-r1-fp2
  step_local_key["build-win"]=k-local
  lp_out=$(latest_pass "build-win") && fail "ledger remote/local reuse" "local PASS reused after newer FAIL on old remote fingerprint ('$lp_out')"
  [ "$(fails_on_key "build-win")" = 1 ] || fail "ledger remote/local reuse" "fails_on_key missed old remote fingerprint FAIL"
  stepkey0["build-win"]=k-local
  unset 'step_local_key[build-win]'
  lp_out=$(latest_pass "build-win") && fail "ledger remote/local reuse" "local-only run reused local PASS after newer remote FAIL ('$lp_out')"
  [ "$(fails_on_key "build-win")" = 1 ] || fail "ledger remote/local reuse" "local-only fails_on_key missed remote FAIL"
  if [ -n "$lp_lk_saved" ]; then step_local_key["build-win"]=$lp_lk_saved; else unset 'step_local_key[build-win]'; fi
  history=$lp_hist_saved mode=$lp_mode_saved stepkey0["build-win"]=$lp_key_saved
  [ "$fails" = 0 ] && ok "ledger reuse: SKIP never shadows a PASS; FAIL does; local PASS satisfies active remote key while remote isolation holds"

  # remote build: the remote-e2e.conf format for remote-build.conf, the runner's fingerprint in
  # the three build steps' keys only, a PASS that needs its artifacts here, a real FAIL that
  # stays red, and the local fallback (under the local key) on exit 75 or an invalid config.
  local rb_dir rb_conf rb_runner rb_k0 rb_k1 rb_k2 rb_k3 rb_out rb_rc rb_ov rb_fl rb_v
  local rb_state_saved=${state:-} rb_logs_saved=${logs:-}
  rb_dir=$tmp/remote-build rb_runner=$tmp/remote-build/fake-runner.sh rb_fl=$tmp/remote-build/flavours-linux
  mkdir -p "$rb_dir/state" "$rb_dir/logs" "$rb_fl" || { fail "remote build" "cannot make $rb_dir"; return 1; }
  state=$rb_dir/state logs=$rb_dir/logs
  rb_conf=$(remote_build_conf)
  [ "$rb_conf" = "$rb_dir/state/remote-build.conf" ] || fail "remote build" "conf path is '$rb_conf'"
  rb_k0=$(remote_e2e_step_key "lk" "$rb_conf" run1 || true)
  [ "$rb_k0" = lk ] || fail "remote build" "an absent conf changed the local key (got '$rb_k0')"
  cat >"$rb_runner" <<'RUNNER'
#!/usr/bin/env bash
set -euo pipefail
dir=$(dirname "$0")
case "${1:-}" in
  fingerprint) cat "$dir/fp.txt" ;;
  run)
    shift
    [ "$*" = "--step build-linux --repo $PWD --flavour both" ] || { echo "bad args: $*" >&2; exit 9; }
    v=$(sed -n 's/^  "version": "\(.*\)",$/\1/p' src-tauri/tauri.conf.json)
    fl=$KALEM_FLAVOURS_LINUX_DIR
    case $(cat "$dir/mode.txt") in
      pass|missing|stale|drift)
        mkdir -p "$fl/plain" "$fl/ai"
        for p in plain/kalem "plain/kalem_${v}_amd64.deb" ai/kalem ai/kalem-mcp "ai/kalem-ai_${v}_amd64.deb"; do
          printf 'x\n' >"$fl/$p"
        done
        bun scripts/build-receipt.ts write --dest "$fl/plain" --kind linux-plain --version "$v" kalem "kalem_${v}_amd64.deb"
        bun scripts/build-receipt.ts write --dest "$fl/ai" --kind linux-ai --version "$v" kalem kalem-mcp "kalem-ai_${v}_amd64.deb"
        case $(cat "$dir/mode.txt") in
          missing) : >"$fl/ai/kalem-mcp" ;;
          stale) zero=$(printf '0%.0s' {1..64}); sed -i "s/\"source_sha256\": \"[^\"]*\"/\"source_sha256\": \"$zero\"/" "$fl/plain/build-receipt.json" ;;
          drift) printf 'image=drifted\ntoolchain=2\n' >"$dir/fp.txt" ;;
        esac
        exit 0 ;;
      fail) exit 1 ;;
      busy) exit 75 ;;
    esac ;;
esac
RUNNER
  chmod +x "$rb_runner"
  printf 'image=a\ntoolchain=1\n' >"$rb_dir/fp.txt"
  mkdir -p "$rb_dir/home/bin" && cp "$rb_runner" "$rb_dir/home/bin/runner" && cp "$rb_dir/fp.txt" "$rb_dir/home/bin/fp.txt"
  printf '# remote builds\n\n  runner = ~/bin/runner  \n' >"$rb_conf"
  [ "$(HOME=$rb_dir/home remote_build_runner "$rb_conf" 2>&1)" = "$(realpath -- "$rb_dir/home/bin/runner")" ] ||
    fail "remote build" "comments, blanks or ~/ were not parsed"
  printf 'runner=sh\n' >"$rb_conf"
  remote_build_runner "$rb_conf" >/dev/null 2>&1 && fail "remote build" "bare command name without / was accepted"
  printf 'runner=%s\n' "$rb_runner" >"$rb_conf"
  rb_k1=$(remote_e2e_step_key "lk" "$rb_conf" run1 || true)
  [ "$rb_k1" = "lk-remote-$(remote_e2e_file_id "$rb_runner")-$(remote_e2e_hash_text "$(cat "$rb_dir/fp.txt")")" ] ||
    fail "remote build" "the key holds no runner id and fingerprint (got '$rb_k1')"
  printf 'image=b\ntoolchain=1\n' >"$rb_dir/fp.txt"
  rb_k2=$(remote_e2e_step_key "lk" "$rb_conf" run1 || true)
  [ "$rb_k2" != "$rb_k1" ] || fail "remote build" "a fingerprint change kept the same key"
  printf '# edit\n' >>"$rb_runner"
  rb_k3=$(remote_e2e_step_key "lk" "$rb_conf" run1 || true)
  [ "$rb_k3" != "$rb_k2" ] || fail "remote build" "a runner edit kept the same key"
  rb_local() { printf 'LOCAL\n' >"$rb_dir/local-ran"; return 0; }
  rb_try() { # <mode>: runs build-linux's dispatch with the fake runner; sets rb_out, rb_rc, rb_ov
    printf '%s\n' "$1" >"$rb_dir/mode.txt"
    rm -f "$rb_dir/local-ran" "$logs/.remote-build-key-build-linux"
    REMOTE_BUILD_STATE=""
    rb_out=$(KALEM_FLAVOURS_LINUX_DIR=$rb_fl remote_build_dispatch "build-linux" "lk" rb_local 2>&1); rb_rc=$?
    rb_ov=$(cat "$logs/.remote-build-key-build-linux" 2>/dev/null || true)
  }
  rb_ran() { [ -e "$rb_dir/local-ran" ] && echo yes || echo no; }
  rb_try pass
  [ "$rb_rc" = 0 ] && [ "$(rb_ran)" = no ] && [ -z "$rb_ov" ] ||
    fail "remote build pass" "rc=$rb_rc local=$(rb_ran) override='$rb_ov' out='$rb_out'"
  rb_v=$(repo_version)
  printf 'stale\n' >"$rb_fl/plain/old.deb"
  rb_try fail
  [ "$rb_rc" = 1 ] && [ "$(rb_ran)" = no ] && [ -z "$rb_ov" ] && [ ! -e "$rb_fl/plain/old.deb" ] ||
    fail "remote build fail" "a runner FAIL fell back or kept stale outputs: rc=$rb_rc local=$(rb_ran) override='$rb_ov'"
  rb_try busy
  [ "$rb_rc" = 0 ] && [ "$(rb_ran)" = yes ] && [ "$rb_ov" = lk ] && grep -q 'exit 75' <<<"$rb_out" ||
    fail "remote build busy" "exit 75 did not fall back under the local key: rc=$rb_rc local=$(rb_ran) override='$rb_ov'"
  rb_try missing
  [ "$rb_rc" = 0 ] && [ "$(rb_ran)" = yes ] && [ "$rb_ov" = lk ] && grep -q "refusing fake PASS" <<<"$rb_out" &&
    [ ! -e "$rb_fl/ai/kalem-mcp" ] && [ ! -e "$rb_fl/plain/kalem_${rb_v}_amd64.deb" ] ||
    fail "remote build missing" "an empty artifact passed or left outputs behind: rc=$rb_rc local=$(rb_ran) out='$rb_out'"
  rb_try stale
  [ "$rb_rc" = 0 ] && [ "$(rb_ran)" = yes ] && [ "$rb_ov" = lk ] && grep -q "stale or invalid build receipts" <<<"$rb_out" ||
    fail "remote build stale receipt" "a stale source_sha256 receipt passed: rc=$rb_rc local=$(rb_ran) out='$rb_out'"
  rb_try drift
  [ "$rb_rc" = 0 ] && [ "$(rb_ran)" = yes ] && [ "$rb_ov" = lk ] && grep -q "fingerprint changed" <<<"$rb_out" ||
    fail "remote build fingerprint drift" "mid-run fingerprint drift passed: rc=$rb_rc local=$(rb_ran) out='$rb_out'"
  printf 'image=b\ntoolchain=1\n' >"$rb_dir/fp.txt"
  printf 'runner=%s/no-such-runner\n' "$rb_dir" >"$rb_conf"
  rb_k0=$(remote_e2e_step_key "lk" "$rb_conf" run1 || true)
  [ "$rb_k0" = lk-remote-invalid-run1 ] || fail "remote build" "an invalid conf keyed '$rb_k0'"
  rb_try pass
  [ "$rb_rc" = 0 ] && [ "$(rb_ran)" = yes ] && [ "$rb_ov" = lk ] ||
    fail "remote build invalid conf" "rc=$rb_rc local=$(rb_ran) override='$rb_ov'"
  printf 'runner=%s\nhost=x\n' "$rb_runner" >"$rb_conf"
  rb_try pass
  [ "$(rb_ran)" = yes ] && [ "$rb_ov" = lk ] || fail "remote build unknown key" "an unknown conf key did not fail closed to local"
  rm -f "$rb_conf"
  rb_try pass
  [ "$rb_rc" = 0 ] && [ "$(rb_ran)" = yes ] && [ -z "$rb_ov" ] ||
    fail "remote build absent" "no conf must run local with the key untouched: rc=$rb_rc local=$(rb_ran) override='$rb_ov'"
  REMOTE_BUILD_STATE=""
  state=$rb_state_saved logs=$rb_logs_saved
  [ "$fails" = 0 ] && ok "remote build: conf parsing, canonical runner, fingerprint/receipt verification, real FAIL, and local fallback"

  # capability-gated remote offload + session lifecycle + remote e2e review
  local cap_dir cap_bconf cap_econf cap_brun cap_erun cap_out cap_rc
  local cap_state_saved=${state:-} cap_logs_saved=${logs:-} cap_run_saved=${run:-}
  cap_dir=$tmp/remote-caps cap_brun=$tmp/remote-caps/build-runner.sh cap_erun=$tmp/remote-caps/e2e-runner.sh
  mkdir -p "$cap_dir/state" "$cap_dir/logs" || { fail "remote caps" "cannot make $cap_dir"; return 1; }
  state=$cap_dir/state logs=$cap_dir/logs run=cap-run1
  cap_bconf=$(remote_build_conf) cap_econf=$(remote_e2e_conf)
  cat >"$cap_brun" <<'RUNNER'
#!/usr/bin/env bash
set -euo pipefail
dir=$(dirname "$0")
case "${1:-}" in
  capabilities) printf 'cargo-clippy\ncargo-test\nsession\n' ;;
  fingerprint) printf 'img=cap1\n' ;;
  run)
    shift
    printf '%s\n' "$*" >"$dir/last-build-args"
    exit 0 ;;
  end-session)
    shift
    printf '%s\n' "$*" >"$dir/ended-build-session"
    exit 0 ;;
esac
RUNNER
  cat >"$cap_erun" <<'RUNNER'
#!/usr/bin/env bash
set -euo pipefail
dir=$(dirname "$0")
case "${1:-}" in
  capabilities) printf 'playwright-e2e\nplaywright-e2e-review\nsession\n' ;;
  fingerprint) printf 'e2e=cap1\n' ;;
  run-review)
    fp_out=""
    while [ "$#" -gt 0 ]; do
      case "$1" in
        --fp-out) fp_out=$2; shift 2 ;;
        --session) printf '%s\n' "$2" >"$dir/last-e2e-session"; shift 2 ;;
        --) break ;;
        *) shift ;;
      esac
    done
    case "$(cat "$dir/e2e-mode")" in
      pass) printf 'e2e=live1\n' >"$fp_out"; exit 0 ;;
      busy) exit 75 ;;
      fail) printf 'e2e=live1\n' >"$fp_out"; exit 1 ;;
    esac ;;
  end-session)
    shift
    printf '%s\n' "$*" >"$dir/ended-e2e-session"
    exit 0 ;;
esac
RUNNER
  chmod +x "$cap_brun" "$cap_erun"
  printf 'runner=%s\n' "$cap_brun" >"$cap_bconf"
  printf 'runner=%s\n' "$cap_erun" >"$cap_econf"
  cap_local() { printf 'LOCAL\n' >"$cap_dir/local-ran"; return 0; }
  REMOTE_BUILD_STATE=""
  rm -f "$cap_dir/local-ran" "$cap_dir/last-build-args" "$cap_dir/ended-build-session"
  cap_out=$(remote_build_dispatch "cargo clippy" "lk-clippy" cap_local 2>&1); cap_rc=$?
  [ "$cap_rc" = 0 ] && [ ! -e "$cap_dir/local-ran" ] && grep -q -- '--step cargo-clippy' "$cap_dir/last-build-args" &&
    grep -q -- '--session cap-run1' "$cap_dir/last-build-args" && [ -f "$logs/.remote-build-session" ] ||
    fail "remote caps clippy" "rc=$cap_rc out='$cap_out' args='$(cat "$cap_dir/last-build-args" 2>/dev/null)'"
  rm -f "$cap_dir/local-ran"
  cap_out=$(remote_build_dispatch "xbuild-spike" "lk-xbuild" cap_local 2>&1); cap_rc=$?
  [ "$cap_rc" = 0 ] && [ -e "$cap_dir/local-ran" ] && [ ! -e "$logs/.remote-build-key-xbuild-spike" ] ||
    fail "remote caps unsupported" "unsupported step did not run locally cleanly: rc=$cap_rc"
  rm -f "$cap_dir/local-ran"
  cap_out=$(remote_build_dispatch "cargo test" "lk-test" cap_local 2>&1); cap_rc=$?
  [ "$cap_rc" = 0 ] && [ -e "$cap_dir/local-ran" ] && [ ! -e "$logs/.remote-build-key-cargo-test" ] ||
    fail "remote caps pre-split runner" "cargo-test without workspace-test-script did not fall back locally: rc=$cap_rc"
  # host env_id overrides force local execution instead of dropping env vars on remote
  local env_base env_tsrs
  env_base=$(env_id)
  env_tsrs=$(TS_RS_EXPORT_DIR=$tmp/ts-out env_id)
  [ "$env_tsrs" != "$env_base" ] || fail "env_id TS_RS_" "TS_RS_EXPORT_DIR did not change env_id"
  rm -f "$cap_dir/local-ran"
  REMOTE_BUILD_STATE=""
  cap_out=$(PROPTEST_CASES=100000 remote_build_dispatch "cargo clippy" "lk-clippy" cap_local 2>&1); cap_rc=$?
  [ "$cap_rc" = 0 ] && [ -e "$cap_dir/local-ran" ] ||
    fail "remote env override" "PROPTEST_CASES did not force local execution: rc=$cap_rc out='$cap_out'"
  rm -f "$cap_dir/local-ran"
  REMOTE_BUILD_STATE=""
  cap_out=$(TS_RS_EXPORT_DIR=$tmp/ts-out remote_build_dispatch "cargo clippy" "lk-clippy" cap_local 2>&1); cap_rc=$?
  [ "$cap_rc" = 0 ] && [ -e "$cap_dir/local-ran" ] ||
    fail "remote env override" "TS_RS_EXPORT_DIR did not force local execution: rc=$cap_rc out='$cap_out'"
  rm -f "$cap_dir/local-ran"
  REMOTE_BUILD_STATE=""
  cap_out=$(XWIN_CACHE_DIR=$tmp/custom-xwin remote_build_dispatch "cargo clippy" "lk-clippy" cap_local 2>&1); cap_rc=$?
  [ "$cap_rc" = 0 ] && [ -e "$cap_dir/local-ran" ] ||
    fail "remote env override" "custom XWIN_CACHE_DIR did not force local execution: rc=$cap_rc out='$cap_out'"
  rm -f "$cap_dir/local-ran"
  REMOTE_BUILD_STATE=""
  cap_out=$(CARGO_HOME=$tmp/custom-cargo remote_build_dispatch "cargo clippy" "lk-clippy" cap_local 2>&1); cap_rc=$?
  [ "$cap_rc" = 0 ] && [ -e "$cap_dir/local-ran" ] ||
    fail "remote env override" "custom CARGO_HOME did not force local execution: rc=$cap_rc out='$cap_out'"
  printf 'pass\n' >"$cap_dir/e2e-mode"
  rm -f "$cap_dir/local-ran" "$logs/.e2e-review-key-override"
  cap_out=$(remote_e2e_review_dispatch "$cap_econf" cap_local "th" "env0" "th-env0" "e2e" 2>&1); cap_rc=$?
  [ "$cap_rc" = 0 ] && [ ! -e "$cap_dir/local-ran" ] && [ "$(cat "$cap_dir/last-e2e-session" 2>/dev/null)" = "cap-run1" ] &&
    [ -s "$logs/.e2e-review-key-override" ] ||
    fail "remote review pass" "rc=$cap_rc out='$cap_out'"
  printf 'busy\n' >"$cap_dir/e2e-mode"
  rm -f "$cap_dir/local-ran" "$logs/.e2e-review-key-override"
  cap_out=$(remote_e2e_review_dispatch "$cap_econf" cap_local "th" "env0" "th-env0" "e2e" 2>&1); cap_rc=$?
  [ "$cap_rc" = 0 ] && [ -e "$cap_dir/local-ran" ] && [ "$(cat "$logs/.e2e-review-key-override" 2>/dev/null)" = "th-env0" ] ||
    fail "remote review fallback" "rc=$cap_rc out='$cap_out'"
  remote_session_end
  grep -q -- '--session cap-run1' "$cap_dir/ended-build-session" &&
    grep -q -- '--session cap-run1' "$cap_dir/ended-e2e-session" &&
    [ ! -e "$logs/.remote-build-session" ] && [ ! -e "$logs/.remote-e2e-session" ] ||
    fail "remote session end" "end-session did not run for both runners"
  local lfp_brun=$cap_dir/live-fp-runner.sh lfp_ov=""
  cat >"$lfp_brun" <<'RUNNER'
#!/usr/bin/env bash
set -euo pipefail
dir=$(dirname "$0")
case "${1:-}" in
  capabilities) printf 'cargo-clippy\nlive-fingerprint\n' ;;
  fingerprint) exit 1 ;;
  run)
    fp_out=""
    while [ "$#" -gt 0 ]; do
      case "$1" in
        --fp-out) fp_out=$2; shift 2 ;;
        *) shift ;;
      esac
    done
    case "$(cat "$dir/lfp-mode")" in
      pass) printf 'vm_image=img1\nrustc=1.99.1\n' >"$fp_out"; exit 0 ;;
      missing) exit 0 ;;
      fail) printf 'vm_image=img1\nrustc=1.99.1\n' >"$fp_out"; exit 1 ;;
      drift75) printf 'vm_image=img1\nrustc=1.100.0\n' >"$fp_out"; exit 75 ;;
    esac ;;
esac
RUNNER
  chmod +x "$lfp_brun"
  printf 'runner=%s\n' "$lfp_brun" >"$cap_bconf"
  printf 'pass\n' >"$cap_dir/lfp-mode"
  rm -f "$cap_dir/local-ran" "$logs/.remote-build-key-cargo-clippy" "$logs/.remote-build-live-fp"
  REMOTE_BUILD_STATE=""
  cap_out=$(remote_build_dispatch "cargo clippy" "lk-clippy" cap_local 2>&1); cap_rc=$?
  lfp_ov=$(cat "$logs/.remote-build-key-cargo-clippy" 2>/dev/null || true)
  [ "$cap_rc" = 0 ] && [ ! -e "$cap_dir/local-ran" ] &&
    [ "$lfp_ov" = "lk-clippy-remote-$(remote_e2e_file_id "$lfp_brun")-$(remote_e2e_hash_text "$(printf 'vm_image=img1\nrustc=1.99.1\n')")" ] ||
    fail "remote live-fingerprint pass" "rc=$cap_rc local=$([ -e "$cap_dir/local-ran" ] && echo yes || echo no) ov='$lfp_ov' out='$cap_out'"
  printf 'missing\n' >"$cap_dir/lfp-mode"
  rm -f "$cap_dir/local-ran" "$logs/.remote-build-key-cargo-clippy"
  REMOTE_BUILD_STATE=""
  cap_out=$(remote_build_dispatch "cargo clippy" "lk-clippy" cap_local 2>&1); cap_rc=$?
  [ "$cap_rc" = 0 ] && [ -e "$cap_dir/local-ran" ] && [ "$(cat "$logs/.remote-build-key-cargo-clippy" 2>/dev/null)" = "lk-clippy" ] &&
    grep -q 'without live fingerprint' <<<"$cap_out" ||
    fail "remote live-fingerprint missing" "rc=$cap_rc out='$cap_out'"
  printf 'fail\n' >"$cap_dir/lfp-mode"
  rm -f "$cap_dir/local-ran" "$logs/.remote-build-key-cargo-clippy"
  REMOTE_BUILD_STATE=""
  cap_out=$(remote_build_dispatch "cargo clippy" "lk-clippy" cap_local 2>&1); cap_rc=$?
  [ "$cap_rc" = 1 ] && [ ! -e "$cap_dir/local-ran" ] ||
    fail "remote live-fingerprint fail" "rc=$cap_rc out='$cap_out'"
  # drift re-keying updates all pending remote step keys and flags stale earlier reuse
  local lfp_saved_failed=${failed:-0} lfp_saved_k1=${stepkey0["cargo clippy"]:-} lfp_saved_k2=${stepkey0["cargo test (engine)"]:-}
  local lfp_saved_lk1=${step_local_key["cargo clippy"]:-} lfp_saved_lk2=${step_local_key["cargo test (engine)"]:-}
  local lfp_saved_r1=${ran["cargo clippy"]:-} lfp_saved_r2=${ran["cargo test (engine)"]:-}
  REMOTE_BUILD_FILE_ID="fid-drift"
  REMOTE_BUILD_FP_TEXT=$'vm_image=img1\nrustc=1.98.0'
  step_local_key["cargo clippy"]="lk-clippy"
  step_local_key["cargo test (engine)"]="lk-engine"
  stepkey0["cargo clippy"]="lk-clippy-remote-fid-drift-old"
  stepkey0["cargo test (engine)"]="lk-engine-remote-fid-drift-old"
  ran["cargo clippy"]=1
  unset 'ran[cargo test (engine)]'
  reused_remote_build_steps=()
  failed=0
  remote_build_apply_live_fp $'vm_image=img1\nrustc=1.99.1'
  local want_eng_key="lk-engine-remote-fid-drift-$(remote_e2e_hash_text $'vm_image=img1\nrustc=1.99.1')"
  [ "${stepkey0["cargo test (engine)"]}" = "$want_eng_key" ] && [ "$failed" = 0 ] ||
    fail "remote live-fingerprint pending rekey" "got '${stepkey0["cargo test (engine)"]}' want '$want_eng_key' failed=$failed"
  reused_remote_build_steps=("cargo clippy")
  remote_build_apply_live_fp $'vm_image=img1\nrustc=1.100.0' >/dev/null
  [ "$failed" = 1 ] || fail "remote live-fingerprint stale reuse guard" "mid-run drift after earlier remote REUSED did not fail closed"
  # drift observed on remote exit 75 with successful local fallback must still rekey pending steps and fail stale reuse
  printf 'drift75\n' >"$cap_dir/lfp-mode"
  rm -f "$cap_dir/local-ran" "$logs/.remote-build-key-cargo-clippy" "$logs/.remote-build-live-fp"
  REMOTE_BUILD_STATE="ok"
  REMOTE_BUILD_RUNNER=$lfp_brun
  REMOTE_BUILD_FILE_ID=$(remote_e2e_file_id "$lfp_brun")
  REMOTE_BUILD_CAPS=([cargo-clippy]=1 [live-fingerprint]=1)
  REMOTE_BUILD_FP_TEXT=$'vm_image=img1\nrustc=1.99.1'
  step_local_key["cargo test (engine)"]="lk-engine"
  stepkey0["cargo test (engine)"]="lk-engine-remote-${REMOTE_BUILD_FILE_ID}-old"
  unset 'ran[cargo test (engine)]'
  reused_remote_build_steps=("cargo clippy (Windows)")
  REMOTE_BUILD_DRIFT_MSG=""
  failed=0
  remote_build_dispatch "cargo clippy" "lk-clippy" cap_local >/dev/null 2>&1; cap_rc=$?
  local want_fb_key="lk-engine-remote-${REMOTE_BUILD_FILE_ID}-$(remote_e2e_hash_text $'vm_image=img1\nrustc=1.100.0')"
  [ "$cap_rc" = 0 ] && [ -e "$cap_dir/local-ran" ] && [ "$failed" = 1 ] && [ "${stepkey0["cargo test (engine)"]}" = "$want_fb_key" ] ||
    fail "remote live-fingerprint drift on exit 75" "rc=$cap_rc failed=$failed key='${stepkey0["cargo test (engine)"]}' want='$want_fb_key'"
  REMOTE_BUILD_DRIFT_MSG=""
  reused_remote_build_steps=()
  failed=$lfp_saved_failed
  [ -n "$lfp_saved_k1" ] && stepkey0["cargo clippy"]=$lfp_saved_k1 || unset 'stepkey0[cargo clippy]'
  [ -n "$lfp_saved_k2" ] && stepkey0["cargo test (engine)"]=$lfp_saved_k2 || unset 'stepkey0[cargo test (engine)]'
  [ -n "$lfp_saved_lk1" ] && step_local_key["cargo clippy"]=$lfp_saved_lk1 || unset 'step_local_key[cargo clippy]'
  [ -n "$lfp_saved_lk2" ] && step_local_key["cargo test (engine)"]=$lfp_saved_lk2 || unset 'step_local_key[cargo test (engine)]'
  [ -n "$lfp_saved_r1" ] && ran["cargo clippy"]=$lfp_saved_r1 || unset 'ran[cargo clippy]'
  [ -n "$lfp_saved_r2" ] && ran["cargo test (engine)"]=$lfp_saved_r2 || unset 'ran[cargo test (engine)]'
  REMOTE_BUILD_STATE=""
  state=$cap_state_saved logs=$cap_logs_saved run=$cap_run_saved
  [ -n "$state" ] || unset state; [ -n "$logs" ] || unset logs; [ -n "$run" ] || unset run
  [ "$fails" = 0 ] && ok "remote capabilities, review offload, and session lifecycle: verified"

  # io_full reads the kernel's IO stall clock (or nothing where it doesn't exist)
  local io_probe
  if [ -r /proc/pressure/io ]; then
    io_probe=$(io_full)
    case "$io_probe" in ''|*[!0-9]*) fail "io_full" "got '$io_probe', want microseconds" ;; *) ok "io_full reads the IO full total ($io_probe)" ;; esac
  else
    io_probe=$(io_full) || io_probe=""
    [ -z "$io_probe" ] && ok "io_full is empty without /proc/pressure/io" || fail "io_full" "got '$io_probe' without the file"
  fi

  if [ -x scripts/clippy-matrix.sh ] &&
     grep -q 'scripts/clippy-matrix\.sh linux' "$SELF" &&
     grep -q 'scripts/clippy-matrix\.sh windows' "$SELF"; then
    ok "gate.sh invokes executable scripts/clippy-matrix.sh for linux and windows"
  else
    fail "clippy-matrix" "scripts/clippy-matrix.sh missing, non-executable, or not invoked by $SELF"
  fi

  local wt_root wt_got
  wt_root=$tmp/wt-sib
  mkdir -p "$wt_root/kalem" "$wt_root/kalem-sync" "$wt_root/worktrees" || { fail "worktree sibling" "cannot make $wt_root"; return 1; }
  ( cd "$wt_root/kalem" || exit 1
    git init -q . || exit 1
    git config user.email selftest@kalem.test
    git config user.name selftest
    printf 'x\n' >f && git add f || exit 1
    git -c commit.gpgsign=false -c core.hooksPath=/dev/null commit -qm init || exit 1
    git worktree add -q --detach "$wt_root/worktrees/feat" HEAD || exit 1
  ) || { fail "worktree sibling" "cannot init worktree"; return 1; }
  wt_got=$(cd "$wt_root/worktrees/feat" && KALEM_SYNC_DIR="" sync_sibling)
  if [ "$wt_got" = "$(realpath -m "$wt_root/kalem-sync")" ]; then
    ok "sync_sibling resolves ../kalem-sync from a linked worktree via --git-common-dir"
  else
    fail "worktree sibling" "got '$wt_got', want '$(realpath -m "$wt_root/kalem-sync")'"
  fi

  # every known step maps to a proven set, with non-empty inputs
  reps=("sync legibility" "cargo fmt --check" "cargo clippy" "cargo clippy (Android)" "android gradle" "no openssl" "no-AI deps" "cargo test" "cargo test (publish)" "cargo test (sync)" "update config" "svelte-check" "e2e typecheck"
    "vitest" "i18n lint" "names dataset" "timing tests (Rust: core)" "timing tests (Rust: sync)" "exe + setup exist" "epubcheck"
    "playwright e2e" "web build" "bundle" "no-AI dist" "build-win" "build-linux" "build-arch" "xbuild-spike"
    "sans-IO sync" "sync wasm32" "no-sync deps" "staging build order")
  unmapped=0
  for s in "${ALL_STEPS[@]}"; do
    [ -n "$(inputs_of "$s")" ] || { fail "$s" "empty inputs"; unmapped=1; continue; }
    hit=0
    for r in "${reps[@]}"; do [ "${_spec_of[$s]}" = "${_spec_of[$r]}" ] && { hit=1; break; }; done
    [ "$hit" = 1 ] || { fail "$s" "matches no proven set"; unmapped=1; }
  done
  [ "$unmapped" = 0 ] && ok "every step maps to a proven set"

  # an unknown step fails safe (the whole tree), and every called step is known
  [ "$(inputs_of 'no such step')" = . ] && ok "an unknown step gets the whole tree" ||
    fail "unknown step" "must get the whole tree"
  grep -v '^[[:space:]]*#' "$SELF" | grep -oE '\b(step|android_step) "[^$"][^"]+"' | sed -E 's/.* "(.*)"/\1/' |
    LC_ALL=C sort -u >"$tmp/called"
  printf '%s\n' "${ALL_STEPS[@]}" | LC_ALL=C sort -u >"$tmp/listed"
  missing=$(comm -23 "$tmp/called" "$tmp/listed" | paste -sd' ' -)
  [ -z "$missing" ] && ok "every called step lists its inputs" || fail "steps without inputs" "$missing"

  if [ "$(t_key "update config")" = "${_base_tkey["update config"]}" ]; then
    ok "throwaway repo baseline intact at end of self-test"
  else
    fail "throwaway baseline end" "throwaway repo mutated before self-test finished"
  fi

  [ "$fails" = 0 ] && echo "self-test: ok" || echo "self-test: $fails FAILED"
  return "$fails"
}

if [ "$selftest_only" = 1 ]; then
  # never beside a gate run (or another self-test): it reads the tree the run is certifying
  _lock=$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null)/kalem-check-m1.lock
  [ "$_lock" != /kalem-check-m1.lock ] || _lock=${TMPDIR:-/tmp}/kalem-check-m1/lock
  if command -v flock >/dev/null 2>&1; then
    exec 9>>"$_lock" || { echo "self-test: cannot open the lock file $_lock" >&2; exit 2; }
    flock -n 9 || { echo "self-test: a check-m1 run holds the lock; run it alone" >&2; exit 75; }
  fi
  selftest_inputs
  exit $?
fi

mkdir -p "$state/runs"
# The lock belongs to the checkout (its target/), not to the log dir: two state dirs must not
# let two runs in. Two runs at once make every timing test a lie and fight over target/. Git
# worktrees share it (the git common dir): their perf numbers would fight over the CPU too.
lockfile=$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null)/kalem-check-m1.lock
[ "$lockfile" != /kalem-check-m1.lock ] || lockfile=$state/lock
if command -v flock >/dev/null 2>&1; then
  exec 9>>"$lockfile" || { echo "check-m1: cannot open the lock file $lockfile (permissions?)" >&2; exit 2; }
  flock -n 9; rc=$?
  if [ "$rc" = 1 ] && [ "$wait" -gt 0 ]; then
    echo "check-m1: another run holds the lock ($(cat "$lockfile.owner" 2>/dev/null || echo unknown)); waiting up to ${wait}s"
    flock -w "$wait" 9; rc=$?
  fi
  if [ "$rc" = 1 ]; then
    echo "another check-m1 run holds the lock ($lockfile), held by: $(cat "$lockfile.owner" 2>/dev/null || echo unknown)" >&2
    echo "  wait for it (--wait[=SECONDS]); don't delete the file: the lock dies with its holder, and a deleted file lets two runs in" >&2
    echo
    echo "check-m1 summary (busy)"
    echo "RESULT: FAIL (busy: another run holds the lock; nothing was checked)"
    exit 75   # EX_TEMPFAIL: busy, not red
  elif [ "$rc" != 0 ]; then
    echo "check-m1: flock failed (exit $rc) on $lockfile" >&2; exit 2
  fi
fi

run=$(date -u +%Y%m%dT%H%M%SZ)-$$
e2e_bg_pid=""
quick_bg_pids=()
fe_bg_pids=()
win_a_android_pid=""
win_a_target_pid=""
pool1_bg_pid=""
timing_prebuild_pid=""
timing_prebuild_done=0
_kill_tree() {
  local pid=$1 child
  [ -n "$pid" ] || return 0
  while IFS= read -r child; do
    [ -n "$child" ] && _kill_tree "$child"
  done < <(pgrep -P "$pid" 2>/dev/null || true)
  kill -TERM "$pid" 2>/dev/null || true
}
_kill_bg_pids() {
  local pid
  for pid in "$@"; do
    _kill_tree "$pid"
  done
  for pid in "$@"; do
    [ -n "$pid" ] && wait "$pid" 2>/dev/null || true
  done
}
cleanup_gate() {
  _kill_bg_pids "${quick_bg_pids[@]}" "${fe_bg_pids[@]}" "$win_a_android_pid" "$win_a_target_pid" "$pool1_bg_pid" "$timing_prebuild_pid" "$e2e_bg_pid"
  quick_bg_pids=()
  fe_bg_pids=()
  win_a_android_pid=""
  win_a_target_pid=""
  pool1_bg_pid=""
  timing_prebuild_pid=""
  e2e_bg_pid=""
  remote_session_end
  rm -f "$lockfile.owner"
}
echo "pid $$ run $run mode $mode started $(date -u +%FT%TZ)" >"$lockfile.owner" 2>/dev/null || true
trap cleanup_gate EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP
if [ "$real_disk_only" = 1 ]; then
  require_idle_for_real_disk_timing || exit $?
  scripts/disk-guard.sh || exit 1
  (cd src-tauri && cargo test -p kalem-core --features sync --lib --no-run && cargo test -p kalem --no-default-features --features sync-test-hooks --lib --no-run) || exit 1
  real_disk_timing
  exit $?
fi
logs=$state/runs/$run
mkdir -p "$logs"
ln -sfn "$logs" "$state/latest"
ln -sfn "$logs" "$state/latest-$mode"
history=$state/history.tsv

# cargo rewrites a Cargo.lock that is behind its Cargo.toml on its first run, which would read as
# an edit during the run: settle the lockfiles first, so the tree id is the tree cargo builds.
locks0=$(cat Cargo.lock crates/xbuild-spike/Cargo.lock 2>/dev/null | sha256sum)
(cd src-tauri && cargo metadata -q --format-version 1 >/dev/null 2>&1) || true
[ "$release" = 0 ] || (cd crates/xbuild-spike && cargo metadata -q --format-version 1 >/dev/null 2>&1) || true
if [ "$locks0" != "$(cat Cargo.lock crates/xbuild-spike/Cargo.lock 2>/dev/null | sha256sum)" ]; then
  echo "note:   cargo refreshed a Cargo.lock for an edited Cargo.toml: commit it with the change"
  # The tree the gate now certifies differs from the one the build decision saw (an
  # engine-manifest edit can resettle the app's lock after the decision): build.
  builds=1 builds_why="$builds_why; cargo refreshed a Cargo.lock after the build decision"
fi

# The run is judged on the tree as it is now: its key, and the references check_tree compares
# with after every step. The types as they are now are what ts-rs types clean compares with.
src0=$(src_id)
types_ref=$(types_id) in_types_window=0
env0=$(env_id)
key=$(tree_hash)-$env0
key0=$key
# each step's reuse key on this tree: the hash of its inputs (inputs_of) plus the env, one
# tree_hash per distinct set. Steps that share a set share a key.
declare -A _seen=()
for s in "${ALL_STEPS[@]}"; do
  spec=$(inputs_of "$s" | LC_ALL=C sort | tr '\n' ' ')
  if [ -z "${_seen[$spec]:-}" ]; then
    mapfile -t _p < <(inputs_of "$s")
    _seen[$spec]=$(tree_hash "${_p[@]}")
  fi
  stepkey0[$s]=$(with_tool_key "$s" "${_seen[$spec]}-$env0")
done
# The burn-in compares the tree with a base outside it (the upstream branch or the
# merge-base fallback): a PASS that burned in nothing must not stand once the base moves,
# so the base commit is part of its reuse key (`none` when there is no base at all).
if burn_base=$(burn_in_base 2>/dev/null); then
  stepkey0["playwright burn-in"]=${stepkey0["playwright burn-in"]}-$burn_base
else
  stepkey0["playwright burn-in"]=${stepkey0["playwright burn-in"]}-none
fi
# The sync tests run against the sibling checkout's HEAD (a detached worktree the step
# materialises), so the HEAD id plus the listed paths' content at that commit joins this
# step's reuse key the way the burn-in's base does (`none` when the sibling is absent):
# a contract bump re-runs it, an uncommitted edit neither re-runs it nor reaches what runs.
# inputs_of stays shared with `cargo test`: the sibling is outside this repo, so no
# pathspec can hold it.
sync_step_suffix0=$(sync_step_suffix)
stepkey0["cargo test (sync)"]=${stepkey0["cargo test (sync)"]}-$sync_step_suffix0
publish_step_suffix0=$(publish_step_suffix)
stepkey0["cargo test (publish)"]=${stepkey0["cargo test (publish)"]}-$publish_step_suffix0
# Opt-in remote Playwright e2e (outside the repo): key `playwright e2e` on the remote runner's
# fingerprint (VM image, Bun/Playwright versions, font set) so a runner change reruns it instead
# of reusing a PASS. Without remote-e2e.conf, the local key is unchanged.
e2e_local_key=${stepkey0["playwright e2e"]}
e2e_tree_hash=${e2e_local_key%-"$env0"}
e2e_review_local_key=${stepkey0["playwright e2e review"]}
e2e_review_tree_hash=${e2e_review_local_key%-"$env0"}
if [ "$fast" = 0 ]; then
  e2e_remote_key=$(remote_e2e_step_key "$e2e_local_key" "$(remote_e2e_conf)" "$run" || true)
  if [ "$e2e_remote_key" != "$e2e_local_key" ]; then
    step_local_key["playwright e2e"]=$e2e_local_key
    stepkey0["playwright e2e"]=$e2e_remote_key
  fi
  if [ "$release" = 1 ]; then
    if e2e_runner_probe=$(remote_e2e_runner "$(remote_e2e_conf)" 2>/dev/null) && remote_e2e_supports "$e2e_runner_probe" playwright-e2e-review; then
      e2e_review_remote_key=$(remote_e2e_step_key "$e2e_review_local_key" "$(remote_e2e_conf)" "$run" || true)
      if [ "$e2e_review_remote_key" != "$e2e_review_local_key" ]; then
        step_local_key["playwright e2e review"]=$e2e_review_local_key
        stepkey0["playwright e2e review"]=$e2e_review_remote_key
      fi
    fi
  fi
fi
# Opt-in remote builds & Rust offload: key each supported step from remote-build.conf
# (one fingerprint query per run). A step that fell back to local files under its local key
# (remote_build_dispatch writes it; step() applies it), and a matching local PASS satisfies reuse.
declare -A build_local_key=()
remote_build_init "$(remote_build_conf)" "$run" || true
for s in "${!REMOTE_BUILD_ID[@]}"; do
  build_local_key[$s]=${stepkey0[$s]}
  rb_id=${REMOTE_BUILD_ID[$s]}
  if [ "$rb_id" = "cargo-test-sync" ]; then
    if [ "$(sync_fake_mode)" != strict ] || ! sibling_head >/dev/null 2>&1; then
      continue
    fi
  fi
  if [ "$REMOTE_BUILD_STATE" = "ok" ] && remote_build_supports "$rb_id"; then
    step_local_key[$s]=${stepkey0[$s]}
    stepkey0[$s]=${stepkey0[$s]}$REMOTE_BUILD_SUFFIX
  elif [ "$REMOTE_BUILD_STATE" = "invalid" ]; then
    case "$rb_id" in
      build-win|build-linux|staging-build-order)
        step_local_key[$s]=${stepkey0[$s]}
        stepkey0[$s]=${stepkey0[$s]}$REMOTE_BUILD_SUFFIX ;;
    esac
  fi
done
tree_changed=0 tree_msg="" quick_red=0
git status --porcelain -uall >"$logs/status-start" 2>/dev/null || true
types_before="$logs/types-before"
rm -rf "$types_before" && cp -r src/lib/ipc/types "$types_before"

names=() results=() times=() origins=()
reused_remote_build_steps=()
REMOTE_BUILD_DRIFT_MSG=""
reused=0
failed=0

# a full C: crashes WSL and Windows together: stop before building
scripts/disk-guard.sh || { echo "RESULT: FAIL (disk space)"; exit 1; }

# The perf budgets are wall-clock: a run on a loaded machine reports slow frames that are not the
# app's. Print the load with every run, so a red perf step can be triaged before it is believed
# (and before anyone reruns the whole gate hoping for a quieter sample).
load0=$(cut -d' ' -f1-3 /proc/loadavg)
echo "load:   $load0 (1/5/15 min at start)"
if [ "$full" = 0 ] && [ -s "$history" ]; then
  last_run=$(awk -F'\t' -v m="$mode" '$2 == m { id = $3 } END { print id }' "$history")
  prev_red=$(awk -F'\t' -v m="$mode" -v r="$last_run" '$2 == m && $3 == r && $5 == "FAIL" { n++ } END { print n + 0 }' "$history")
  [ "$prev_red" = 0 ] || echo "note:   the last $mode run ($last_run) had $prev_red red step(s); re-running reuses every PASS whose inputs are unchanged and re-runs only the rest"
fi

# rerun_inputs_why <step>: one line saying why a step with no reusable PASS for this key
# runs: its latest row for these inputs is a FAIL or SKIP (still red, not a changed tree),
# else its inputs or env (the key holds both) changed since its last PASS, or it never
# passed in this mode.
rerun_inputs_why() {
  local row id p f r k=${stepkey0[$1]:-$key0} lk=${step_local_key[$1]:-}
  local base_lk=${lk:-$k}
  if [ -s "$history" ]; then
    row=$(awk -F'\t' -v k="$k" -v lk="$lk" -v rpfx="${base_lk}-remote-" -v m="$mode" -v s="$1" '
      $2 == m && $4 == s && $5 != "REUSED" {
        if ($5 == "PASS" || $5 == "FAIL") {
          if ($1 == k || (lk != "" && $1 == lk)) { r = $5; id = $3 }
          else if ($5 == "FAIL" && index($1, rpfx) == 1) { r = "FAIL"; id = $3 }
        } else if ($1 == k || (lk != "" && $1 == lk)) {
          sr = $5; sid = $3
        }
      }
      END { if (r != "") print r, id; else if (sr != "") print sr, sid }' "$history")
    if [ -n "$row" ]; then
      read -r r id <<<"$row"
      printf 'latest row for these inputs is %s (in %s)' "$r" "$id"
      return
    fi
    row=$(awk -F'\t' -v m="$mode" -v s="$1" '
      $2 == m && $4 == s && ($5 == "PASS" || $5 == "FAIL") { id = $3; if ($5 == "PASS") p++; else f++ }
      END { if (p + f > 0) print id, p + 0, f + 0 }' "$history")
  fi
  if [ -n "${row:-}" ]; then
    read -r id p f <<<"$row"
    printf 'inputs or env changed since %s (%s PASS, %s FAIL before on other inputs)' "$id" "$p" "$f"
  else
    printf 'no prior PASS for these inputs in %s mode' "$mode"
  fi
}

# step <name> <command...>: runs the command (or reuses its PASS), records PASS/FAIL and duration.
# Every step's log starts with one line saying why it was reused or ran (alpha.3 job 1), and the
# ledger's origin holds the same: REUSED names the run whose PASS stands, RAN names --full, the
# files on disk, the maker that must run, or the changed inputs.
step() {
  local name=$1; shift
  local log="$logs/${name//[^a-zA-Z0-9_-]/_}.log"
  local t0=$SECONDS rc from reason
  local io0="" io1="" stalled=""
  if [ "$tree_changed" = 1 ]; then
    # the run is already red and nothing it does now can be reused: don't spend an hour on it
    skip "$name" "the tree changed earlier in this run"
    return 0
  fi
  if [ "$quick_red" = 1 ]; then
    # a quick check is red: report it in a minute instead of after the whole run (--keep-going runs on)
    skip "$name" "a quick check failed: fix it first (--keep-going runs the rest)"
    return 0
  fi
  if [ "${STEP_NO_REUSE:-}" != 1 ] && from=$(can_reuse "$name"); then
    names+=("$name") results+=(REUSED) times+=("-") origins+=("$from")
    reused=$((reused + 1))
    if [ -n "${REMOTE_BUILD_ID[$name]:-}" ] && [ -n "${step_local_key[$name]:-}" ]; then
      reused_remote_build_steps+=("$name")
    fi
    ledger_add "$name" REUSED - "$(files_id "$name")" "$from"
    printf 'REUSED (inputs unchanged since %s)\n' "$from" >"$log"
    printf '== %-28s REUSED (inputs unchanged since %s)\n' "$name" "$from"
    check_tree "$name"
    [ -z "$tree_msg" ] || { echo "$tree_msg"; tree_msg=""; }
    return 0
  fi
  from=${from:-}
  if [ "$full" = 1 ]; then
    reason="--full: every step runs"
  elif [ -n "$from" ]; then
    reason="$from"
  else
    reason=$(rerun_inputs_why "$name")
  fi
  printf '   (%s: not reused: %s)\n' "$name" "$reason"
  printf 'RAN (%s)\n' "$reason" >"$log"
  ran[$name]=1
  case "$name" in
    "playwright e2e"|"playwright burn-in"|"timing tests (Rust: core)"|"timing tests (Rust: sync)"|"timing tests (JS)") io0=$(io_full) || io0="" ;;
  esac
  printf '== %-28s ' "$name"
  if [ "$verbose" = 1 ]; then
    echo; { "$@" 2>&1 | tee -a "$log"; rc=${PIPESTATUS[0]}; } 9>&-
  else
    "$@" >>"$log" 2>&1 9>&-; rc=$?
  fi
  local dt=$((SECONDS - t0))
  check_tree "$name"
  if [ "$name" = "playwright e2e" ] && [ -s "$logs/.e2e-key-override" ] && [ "$tree_changed" = 0 ]; then
    stepkey0["playwright e2e"]=$(cat "$logs/.e2e-key-override")
  fi
  if [ "$name" = "playwright e2e review" ] && [ -s "$logs/.e2e-review-key-override" ] && [ "$tree_changed" = 0 ]; then
    stepkey0["playwright e2e review"]=$(cat "$logs/.e2e-review-key-override")
  fi
  if [ -n "${REMOTE_BUILD_ID[$name]:-}" ] && [ -s "$logs/.remote-build-key-${REMOTE_BUILD_ID[$name]}" ] && [ "$tree_changed" = 0 ]; then
    stepkey0[$name]=$(cat "$logs/.remote-build-key-${REMOTE_BUILD_ID[$name]}")
  fi
  remote_build_sync_live_fp
  if [ "$rc" = 75 ] && [ "$name" = "timing tests (Rust: sync)" ] && [ "$release" = 1 ] && [ "$tree_changed" = 0 ]; then
    [ "$verbose" = 1 ] || { echo "DEFERRED (${dt}s)"; grep '^Real-disk timing tests deferred:' "$log"; }
    if [ "$failed" = 1 ]; then
      skip "$name" "real-disk measurement deferred"
      return 0
    fi
    echo "RESULT: DEFERRED (wait for an idle machine; log: $log)"
    exit 75
  fi
  names+=("$name") times+=("${dt}s") origins+=("")
  if [ "$rc" = 3 ] && [ "${STEP_SKIP_RC:-}" = 3 ]; then
    ledger_add "$name" SKIP "$dt" - "$(grep -m1 '^SKIP' "$log" | tr -d '\t')"
    # a step that reports "can't run here" with exit code 3 (epubcheck: no Java / no download): a SKIP, never a PASS
    results+=(SKIP); echo "SKIP (${dt}s)  $(grep -m1 '^SKIP' "$log")"
  elif [ "$rc" != 0 ] && [ "$android_policy" = advisory ] &&
       [[ "$name" == "cargo clippy (Android)" || "$name" == "android gradle" ]]; then
    ledger_add "$name" WARN "$dt" - "$reason"
    results+=(WARN); echo "WARN (${dt}s)  log: $log"
    [ "$verbose" = 1 ] || tail -n 12 "$log" | sed 's/^/   | /'
  elif [ "$rc" = 0 ]; then
    ledger_add "$name" PASS "$dt" "$(files_id "$name")" "$reason"
    results+=(PASS); echo "PASS (${dt}s)"
  else
    ledger_add "$name" FAIL "$dt" - "$reason"
    results+=(FAIL); failed=1; echo "FAIL (${dt}s)  log: $log"
    [ "$verbose" = 1 ] || tail -n 25 "$log" | sed 's/^/   | /'
  fi
  case "$name" in
    "playwright e2e"|"playwright burn-in"|"timing tests (Rust: core)"|"timing tests (Rust: sync)"|"timing tests (JS)")
      io1=$(io_full) || io1=""
      if [ -n "$io0" ] && [ -n "$io1" ]; then
        stalled=$(awk -v a="$io0" -v b="$io1" 'BEGIN { printf "%.1f", (b - a) / 1000000 }')
        printf '   io:   full %s -> %s (the disk stood still %ss during this step; load %s)\n' "$io0" "$io1" "$stalled" "$(cut -d' ' -f1-3 /proc/loadavg)" | tee -a "$log"
      else
        echo "   io:   /proc/pressure/io is not available: no disk-stall reading" | tee -a "$log"
      fi
      ;;
  esac
  [ -z "$tree_msg" ] || { echo "$tree_msg"; tree_msg=""; }
}

# check_tree <step>: after every step, the sources must still be the ones the run started on, and
# the generated types too, except between the cargo tests and ts-rs types clean, which regenerate
# and judge them. If not, the run is red, this step's row goes under a key that never matches a
# tree, and every later step is skipped.
check_tree() {
  [ "$tree_changed" = 1 ] && return 0
  [ "$(src_id)" = "$src0" ] && { [ "$in_types_window" = 1 ] || [ "$(types_id)" = "$types_ref" ]; } && return 0
  tree_changed=1 failed=1 key=changed-$run
  local what
  what=$(git status --porcelain -uall 2>/dev/null | diff "$logs/status-start" - | grep '^[<>]' | head -5 | sed 's/^/        /')
  tree_msg="   !! the tree changed while '$1' ran: the rest of the run is skipped, and nothing in it certifies either tree${what:+
      changed (< at start, > now; a file the gate itself wrote is a gate bug: report it):
$what}"
}

skip() {
  names+=("$1") results+=(SKIP) times+=("-") origins+=("")
  ledger_add "$1" SKIP - - "$2"
  printf '== %-28s SKIP (%s)\n' "$1" "$2"
}

android_step() {
  local name=$1 check=$2
  if [ "$android_policy" = skip ]; then
    skip "$name" "no Android path in this change"
  elif [ "$android_policy" = advisory ] && ! scripts/disk-guard.sh --android >/dev/null 2>&1; then
    skip "$name" "Android disk unavailable (advisory before P8)"
  elif ! scripts/check-android.sh toolchain >/dev/null 2>&1; then
    # Check the mount and toolchain even when the inputs have a cached PASS.
    STEP_NO_REUSE=1 step "$name" scripts/check-android.sh toolchain
  else
    step "$name" scripts/check-android.sh "$check"
  fi
}

run_quick_checks() {
  local -a qc_names=(
    "step inputs self-test"
    "cargo fmt --check"
    "sync legibility"
    "comment ratchet"
    "update config"
    "i18n lint"
    "names dataset"
    "dead code"
  )
  local -A qc_cmd=(
    ["step inputs self-test"]="selftest_inputs"
    ["cargo fmt --check"]="bash -c 'cd src-tauri && cargo fmt --all --check -- --color never'"
    ["sync legibility"]="python3 scripts/check-sync-legibility.py"
    ["comment ratchet"]="bash -c 'python3 scripts/check-comments.py --self-test && python3 scripts/check-comments.py'"
    ["update config"]="bash -c 'bun scripts/check-update-config.ts --self-test && bun scripts/check-update-config.ts && bun scripts/check-android-config.ts && bun scripts/arch-version.ts && bun scripts/check-noai.ts --staging-self-test && bun scripts/release.ts --staging-self-test'"
    ["i18n lint"]="bash -c 'bun x vitest run --config scripts/vitest.config.ts && bun scripts/lint-i18n.ts'"
    ["names dataset"]="bun scripts/check-names.ts"
    ["dead code"]="bash scripts/check-dead-code.sh"
  )
  local n from reason log meta slug need_count=0
  if [ "$verbose" = 0 ] && [ "$tree_changed" = 0 ] && [ "$quick_red" = 0 ]; then
    for n in "${qc_names[@]}"; do
      if [ "${STEP_NO_REUSE:-}" != 1 ] && from=$(can_reuse "$n"); then
        continue
      fi
      need_count=$((need_count + 1))
    done
  fi
  if [ "$verbose" = 1 ] || [ "$tree_changed" = 1 ] || [ "$quick_red" = 1 ] || [ "$need_count" -lt 2 ]; then
    step "step inputs self-test" selftest_inputs
    step "cargo fmt --check"   bash -c 'cd src-tauri && cargo fmt --all --check -- --color never'
    step "sync legibility"     python3 scripts/check-sync-legibility.py
    step "comment ratchet"     bash -c 'python3 scripts/check-comments.py --self-test && python3 scripts/check-comments.py'
    step "update config"       bash -c 'bun scripts/check-update-config.ts --self-test && bun scripts/check-update-config.ts && bun scripts/check-android-config.ts && bun scripts/arch-version.ts && bun scripts/check-noai.ts --staging-self-test && bun scripts/release.ts --staging-self-test'
    step "i18n lint"           bash -c 'bun x vitest run --config scripts/vitest.config.ts && bun scripts/lint-i18n.ts'
    step "names dataset"       bun scripts/check-names.ts
    step "dead code"           bash scripts/check-dead-code.sh
    return 0
  fi
  local -A qc_pid=() qc_log=() qc_reason=() qc_meta=()
  for n in "${qc_names[@]}"; do
    if [ "${STEP_NO_REUSE:-}" != 1 ] && from=$(can_reuse "$n"); then
      continue
    fi
    from=${from:-}
    if [ "$full" = 1 ]; then reason="--full: every step runs"
    elif [ -n "$from" ]; then reason="$from"
    else reason=$(rerun_inputs_why "$n")
    fi
    slug=${n//[^a-zA-Z0-9_-]/_}
    log="$logs/${slug}.log"
    meta="$logs/.qc-${slug}.meta"
    qc_log[$n]=$log
    qc_reason[$n]=$reason
    qc_meta[$n]=$meta
    ran[$n]=1
    printf '   (%s: not reused: %s)\n' "$n" "$reason"
    printf 'RAN (%s; parallel quick)\n' "$reason" >"$log"
    (
      t_sub=$SECONDS
      eval "${qc_cmd[$n]}" >>"$log" 2>&1
      rc_sub=$?
      printf '%s %s\n' "$rc_sub" "$((SECONDS - t_sub))" >"$meta"
      exit "$rc_sub"
    ) 9>&- &
    qc_pid[$n]=$!
    quick_bg_pids+=("$!")
  done
  for n in "${qc_names[@]}"; do
    if [ -z "${qc_pid[$n]:-}" ]; then
      step "$n" eval "${qc_cmd[$n]}"
      continue
    fi
    local rc=0 dt=0
    wait "${qc_pid[$n]}" || rc=$?
    if [ -f "${qc_meta[$n]}" ]; then
      read -r rc dt <"${qc_meta[$n]}"
      rm -f "${qc_meta[$n]}"
    fi
    if [ "$tree_changed" = 1 ]; then
      skip "$n" "the tree changed earlier in this run"
      continue
    fi
    check_tree "$n"
    names+=("$n") times+=("${dt}s") origins+=("")
    printf '== %-28s ' "$n"
    if [ "$rc" = 0 ]; then
      ledger_add "$n" PASS "$dt" "$(files_id "$n")" "${qc_reason[$n]}"
      results+=(PASS); echo "PASS (${dt}s; parallel)"
    else
      ledger_add "$n" FAIL "$dt" - "${qc_reason[$n]}"
      results+=(FAIL); failed=1; echo "FAIL (${dt}s; parallel)  log: ${qc_log[$n]}"
      tail -n 25 "${qc_log[$n]}" | sed 's/^/   | /'
    fi
    [ -z "$tree_msg" ] || { echo "$tree_msg"; tree_msg=""; }
  done
  quick_bg_pids=()
}
run_quick_checks
if [ "$failed" = 1 ] && [ "$keep_going" = 0 ] && [ "$tree_changed" = 0 ]; then
  quick_red=1
  echo "   !! a quick check is red: the rest of the run is skipped (fix it, or pass --keep-going to run everything)"
fi
# Release and scheduled full runs also replay the six fixed historical pixel checks.
historical=0
if [ "$release" = 1 ] || [ "$full" = 1 ]; then historical=1; fi
# Issue #8 (gate-speed-plan Item 2): when remote e2e is configured and `playwright e2e` is not
# reusable, launch the remote VM runner in parallel with the local Rust/frontend/sync steps.
# Because Playwright runs on the GCP VM, local `timing tests` stay unloaded; any exit-75 local
# fallback happens only at join time (after `timing tests` have already finished).
e2e_bg_runner="" e2e_bg_log="" e2e_bg_t0=0 e2e_bg_reason=""
e2e_bg_scope=()
e2e_bg_start() {
  # Run parallel remote e2e in commit mode only: --release runs real_disk_timing which needs an
  # unloaded machine (load <= 1.50, I/O full <= 0.25%), so avoid overlapping VM scp/tar/gcloud.
  [ "$fast" = 0 ] && [ "$release" = 0 ] && [ "$tree_changed" = 0 ] && [ "$quick_red" = 0 ] || return 0
  local need_timing=0 has_win_a_remote=0 rs ts
  for ts in "timing tests (Rust: core)" "timing tests (Rust: sync)" "timing tests (JS)"; do
    if [ "${STEP_NO_REUSE:-}" = 1 ] || ! can_reuse "$ts" >/dev/null 2>&1; then
      need_timing=1
      break
    fi
  done
  if [ "${REMOTE_BUILD_STATE:-}" = "ok" ]; then
    for rs in "cargo clippy" "cargo clippy (Windows)" "cargo test (engine)" "cargo test" "cargo test --features ai"; do
      if remote_build_supports "${REMOTE_BUILD_ID[$rs]}" && { [ "${STEP_NO_REUSE:-}" = 1 ] || ! can_reuse "$rs" >/dev/null 2>&1; }; then
        has_win_a_remote=1
        break
      fi
    done
  fi
  if [ "$need_timing" = 1 ] && [ "$has_win_a_remote" = 0 ]; then
    return 0
  fi
  local conf runner from=""
  conf=$(remote_e2e_conf)
  runner=$(remote_e2e_runner "$conf" 2>/dev/null) || return 0
  if ! remote_e2e_supports "$runner" snapshot-nonce; then
    return 0
  fi
  if [ "${STEP_NO_REUSE:-}" != 1 ] && from=$(can_reuse "playwright e2e"); then
    return 0
  fi
  if [ "$full" = 1 ]; then
    e2e_bg_reason="--full: every step runs"
  elif [ -n "$from" ]; then
    e2e_bg_reason="$from"
  else
    e2e_bg_reason=$(rerun_inputs_why "playwright e2e")
  fi
  mapfile -t e2e_bg_scope < <(inputs_of "playwright e2e")
  tree_manifest "${e2e_bg_scope[@]}" >"$logs/e2e-inputs.tsv" || return 0
  e2e_bg_runner=$runner
  e2e_bg_log="$logs/playwright_e2e.log"
  e2e_bg_t0=$SECONDS
  ran["playwright e2e"]=1
  printf '   (playwright e2e: not reused: %s)\n' "$e2e_bg_reason"
  printf 'RAN (%s; parallel remote)\n' "$e2e_bg_reason" >"$e2e_bg_log"
  printf '== %-28s STARTED in background (remote; overlaps Window A & local checks)\n' "playwright e2e"
  local file_id base_env fp_out ready_file snap_nonce
  local -a e2e_bg_extra=()
  file_id=$(remote_e2e_file_id "$e2e_bg_runner")
  base_env="${env0}-remote-${file_id}"
  fp_out="$logs/remote-e2e-fingerprint.txt"
  ready_file="$logs/.e2e-snapshot-ready"
  snap_nonce="snap-${run}-${RANDOM}-$$"
  rm -f "$fp_out" "$ready_file"
  if [ -n "${run:-}" ] && remote_e2e_supports "$e2e_bg_runner" session; then
    e2e_bg_extra+=(--session "$run")
    : >"$logs/.remote-e2e-session"
  fi
  e2e_bg_extra+=(--snapshot-nonce "$snap_nonce")
  printf 'remote e2e: running via %s (parallel)\n' "$e2e_bg_runner" >>"$e2e_bg_log"
  (
    exec "$e2e_bg_runner" run \
      --repo "$PWD" \
      --logs "$logs" \
      --state "$state" \
      --run "$run" \
      --mode "$mode" \
      --tree-hash "$e2e_tree_hash" \
      --base-env "$base_env" \
      --burn-base "$burn_base" \
      --historical "$historical" \
      --fp-out "$fp_out" \
      --snapshot-ready "$ready_file" \
      "${e2e_bg_extra[@]}" \
      -- "${e2e_bg_scope[@]}"
  ) >>"$e2e_bg_log" 2>&1 9>&- &
  e2e_bg_pid=$!
  # Positive fail-closed barrier: wait up to 20s for exact nonce match before any local step can
  # enter cargo test's ts-rs types window; on timeout/mismatch/early exit, cancel and defer to Window B.
  local _i=0 _max_ticks=${KALEM_E2E_SNAP_WAIT_TICKS:-400} _snap_ok=0 _got_nonce=""
  while [ "$_i" -lt "$_max_ticks" ]; do
    if [ -f "$ready_file" ]; then
      _got_nonce=$(cat "$ready_file" 2>/dev/null || true)
      if [ "$_got_nonce" = "$snap_nonce" ]; then
        _snap_ok=1
        break
      fi
    fi
    if ! kill -0 "$e2e_bg_pid" 2>/dev/null; then
      break
    fi
    sleep 0.05
    _i=$((_i + 1))
  done
  if [ "$_snap_ok" != 1 ]; then
    echo "   (playwright e2e: snapshot barrier failed or timed out; cancelling background job and deferring to Window B)"
    _kill_bg_pids "$e2e_bg_pid"
    e2e_bg_pid=""
    e2e_bg_runner=""
    unset 'ran[playwright e2e]'
    rm -f "$ready_file" "$fp_out"
    remote_e2e_clear_partial
    return 0
  fi
}
e2e_bg_start
timing_prebuild_run() {
  local need_core=$1 need_sync=$2
  if [ "$need_core" = 1 ]; then
    (cd src-tauri && cargo test -p kalem-core --lib --no-run) || return 1
    (cd src-tauri && cargo test -p kalem --tests --no-run) || return 1
    (cd src-tauri && cargo test -p kalem-ai --lib --no-run) || return 1
    (cd src-tauri && cargo test -p kalem-sync-engine -p kalem-sync-crypto --features kalem-sync-engine/vectors --tests --no-run) || return 1
  fi
  if [ "$need_sync" = 1 ]; then
    (cd src-tauri && cargo test -p kalem-core --features sync --lib --no-run) || return 1
    (cd src-tauri && cargo test -p kalem-sync-shell --lib --no-run) || return 1
    (cd src-tauri && cargo test -p kalem --no-default-features --features sync-test-hooks --lib --no-run) || return 1
  fi
  return 0
}
timing_prebuild_start() {
  [ "$timing_prebuild_done" = 0 ] && [ -z "${timing_prebuild_pid:-}" ] || return 0
  [ "$verbose" = 0 ] && [ "$tree_changed" = 0 ] && [ "$quick_red" = 0 ] && [ "${REMOTE_BUILD_STATE:-}" = "ok" ] || return 0
  local has_remote=0 rs
  for rs in "$@"; do
    if remote_build_supports "${REMOTE_BUILD_ID[$rs]}" && ! can_reuse "$rs" >/dev/null 2>&1; then
      has_remote=1
      break
    fi
  done
  [ "$has_remote" = 1 ] || return 0
  local need_core=0 need_sync=0
  if [ "${STEP_NO_REUSE:-}" = 1 ] || ! can_reuse "timing tests (Rust: core)" >/dev/null 2>&1; then
    need_core=1
  fi
  if [ "${STEP_NO_REUSE:-}" = 1 ] || ! can_reuse "timing tests (Rust: sync)" >/dev/null 2>&1; then
    need_sync=1
  fi
  if [ "$need_core" = 0 ] && [ "$need_sync" = 0 ]; then
    timing_prebuild_done=1
    return 0
  fi
  (
    timing_prebuild_run "$need_core" "$need_sync"
  ) >"$logs/.timing-prebuild.log" 2>&1 9>&- &
  timing_prebuild_pid=$!
}
regenerated="$logs/.types-regenerated"
cargo_test_publish_cmd() {
  local sib head pinned_head="" wt="" suffix rc=0
  sib=$(publish_sibling)
  head=$(publish_sibling_head) || head=""
  suffix=$(publish_step_suffix)
  if [ -n "${publish_step_suffix0:-}" ]; then
    [ "$suffix" = "$publish_step_suffix0" ] || { echo "publish sibling state moved since the run started ($publish_step_suffix0 -> $suffix): re-run"; return 1; }
    pinned_head=${publish_step_suffix0%%-*}
  fi
  if [ -n "$head" ]; then
    if [ -n "$pinned_head" ] && [ "$pinned_head" != "none" ] && [ "$pinned_head" != "nogit" ]; then
      head=$pinned_head
    fi
    if publish_sibling_dirty; then
      echo "publish sibling: $sib has uncommitted changes; the gate tests its HEAD ${head:0:12}"
    else
      echo "publish sibling: $sib (HEAD ${head:0:12}, clean)"
    fi
    wt=$(sync_head_prepare "$sib" "$head") || { echo "publish sibling: cannot materialise HEAD of $sib"; return 1; }
    echo "publish sibling: testing HEAD ${head:0:12} from $wt"
    trap 'sync_head_cleanup "$sib" "$wt"' RETURN
  fi
  run_cargo_test_nonzero "cargo test (kalem-publish-client)" cargo test -p kalem-publish-client &&
    (cd src-tauri && cargo check -p kalem-publish-client --target wasm32-unknown-unknown) &&
    run_cargo_test_nonzero "cargo test (kalem-net)" cargo test -p kalem-net &&
    run_cargo_test_nonzero "cargo test (kalem-publish)" env ${wt:+KALEM_PUBLISH_DIR="$wt"} cargo test -p kalem-publish &&
    run_cargo_test_nonzero "cargo test (kalem publish guide)" cargo test -p kalem --no-default-features --features publish --lib -- core::guide::tests:: || rc=$?
  trap - RETURN
  if [ -n "$wt" ]; then sync_head_cleanup "$sib" "$wt"; echo "publish sibling: worktree removed"; fi
  return "$rc"
}
sync_wasm32_cmd() {
  (cd src-tauri && cargo check --target wasm32-unknown-unknown -p kalem-sync-engine -p kalem-sync-crypto)
}
cargo_test_plain_local() {
  rm -rf "$fixtures"
  bash scripts/test-workspace.sh plain
}
cargo_test_plain() {
  : >"$regenerated"
  remote_build_dispatch "cargo test" "${build_local_key["cargo test"]}" cargo_test_plain_local
}
cargo_test_ai_local() {
  local out rc=0
  out=$(realpath -m "$logs/fixtures-ai")
  bash scripts/test-workspace.sh ai --fixtures "$out" || rc=$?
  rm -rf "$out"
  return $rc
}
cargo_test_ai() {
  : >"$regenerated"
  remote_build_dispatch "cargo test --features ai" "${build_local_key["cargo test --features ai"]}" cargo_test_ai_local
}

no_openssl() {
  local bad=0 crate target out features
  for features in '' ai sync sync,ai publish sync,publish ai,publish sync,ai,publish; do
    for target in host x86_64-pc-windows-msvc aarch64-linux-android; do
      [[ "$target" != aarch64-linux-android || "$features" == '' || "$features" == sync || "$features" == publish || "$features" == sync,publish ]] || continue
      local extra_args=(--no-default-features)
      [ "$target" = host ] || extra_args+=(--target "$target")
      [ -z "$features" ] || extra_args+=(--features "$features")
      if ! out=$(cd src-tauri && cargo tree --prefix none --format '{p}' "${extra_args[@]}" 2>&1); then
        echo "cargo tree failed ($target, features: ${features:-none}):"; echo "$out"; bad=1; continue
      fi
      for crate in openssl-sys openssl-src aws-lc-sys native-tls; do
        if grep -q "^$crate v" <<<"$out"; then
          echo "FOUND $crate in the $target graph (features: ${features:-none}):"
          (cd src-tauri && cargo tree -i "$crate" "${extra_args[@]}" 2>&1) || true
          bad=1
        else
          echo "ok: no $crate ($target, features: ${features:-none})"
        fi
      done
    done
  done
  for features in '' ai; do
    for target in host x86_64-pc-windows-msvc; do
      local extra_args=(-p kalem-installer)
      [ "$target" = host ] || extra_args+=(--target "$target")
      [ -z "$features" ] || extra_args+=(--no-default-features --features "$features")
      if ! out=$(cd src-tauri && cargo tree --prefix none --format '{p}' "${extra_args[@]}" 2>&1); then
        echo "cargo tree failed for kalem-installer ($target, features: ${features:-none}):"; echo "$out"; bad=1; continue
      fi
      for crate in openssl-sys openssl-src aws-lc-sys native-tls; do
        if grep -q "^$crate v" <<<"$out"; then
          echo "FOUND $crate in kalem-installer $target graph (features: ${features:-none}):"
          (cd src-tauri && cargo tree -i "$crate" "${extra_args[@]}" 2>&1) || true
          bad=1
        else
          echo "ok: no $crate (kalem-installer, $target, features: ${features:-none})"
        fi
      done
    done
  done
  return $bad
}

no_ai_deps() {
  local bad=0 crate target out hits
  for target in host x86_64-pc-windows-msvc aarch64-linux-android; do
    for crate in keyring keyring-core rmcp kalem-ai; do
      local args=(--no-default-features)
      [ "$target" = host ] || args+=(--target "$target")
      if out=$(cd src-tauri && cargo tree -e normal -i "$crate" "${args[@]}" 2>&1); then
        echo "FOUND $crate in the offline-only $target graph:"; echo "$out"; bad=1
      elif grep -q 'did not match any packages' <<<"$out"; then
        echo "ok: no $crate in the offline-only $target graph"
      else
        echo "cargo tree failed for $crate ($target):"; echo "$out"; bad=1
      fi
    done
    for crate in rmcp kalem-ai; do
      local args=()
      [ "$target" = host ] || args+=(--target "$target")
      if out=$(cd src-tauri && cargo tree -e normal -i "$crate" "${args[@]}" 2>&1); then
        echo "FOUND $crate in the shipped plain (sync,publish) $target graph:"; echo "$out"; bad=1
      elif grep -q 'did not match any packages' <<<"$out"; then
        echo "ok: no $crate in the shipped plain (sync,publish) $target graph"
      else
        echo "cargo tree failed for $crate ($target):"; echo "$out"; bad=1
      fi
    done
    for features in sync publish sync,publish; do
      local args=(--no-default-features --features "$features")
      [ "$target" = host ] || args+=(--target "$target")
      if out=$(cd src-tauri && cargo tree -e normal -i kalem-ai "${args[@]}" 2>&1); then
        echo "FOUND kalem-ai in the $features $target graph:"; echo "$out"; bad=1
      elif grep -q 'did not match any packages' <<<"$out"; then
        echo "ok: no kalem-ai in the $features $target graph"
      else
        echo "cargo tree failed for kalem-ai ($features, $target):"; echo "$out"; bad=1
      fi
    done
  done
  local scan_paths=(crates/kalem-sync-shell/src src-tauri/src/sync src-tauri/src/commands/sync.rs crates/kalem-net/src crates/kalem-publish/src src-tauri/src/commands/publish.rs)
  local sp rs_count
  for sp in "${scan_paths[@]}"; do
    if [ ! -e "$sp" ]; then
      echo "missing no-AI scan path: $sp (fail closed)"
      bad=1
      continue
    fi
    if ! rs_count=$(find "$sp" -type f -name '*.rs' | wc -l); then
      echo "failed to scan no-AI path: $sp (fail closed)"
      bad=1
    elif [ "${rs_count:-0}" -le 0 ]; then
      echo "empty no-AI scan path: $sp (0 .rs files, fail closed)"
      bad=1
    fi
  done
  if [ "$bad" = 0 ]; then
    local scan_rc=0
    hits=$(set -o pipefail; find "${scan_paths[@]}" -type f -name '*.rs' -print0 |
      LC_ALL=C sort -z | xargs -0 -r awk '
        {
          code = $0
          sub(/\/\/.*/, "", code)
          if (code ~ /(^|[^A-Za-z0-9_])(mod (ai|mcp)|(core|commands|crate|super)::(ai|mcp)|kalem_ai::|ai::|mcp::)([^A-Za-z0-9_]|$)/ || code ~ /\.complete\(/) {
            printf "%s:%d: %s\n", FILENAME, FNR, $0
          }
        }') || scan_rc=$?
    if [ "$scan_rc" != 0 ]; then
      echo "no-AI source scan pipeline failed (rc=$scan_rc, fail closed)"
      bad=1
    fi
  else
    hits=""
  fi
  if [ -n "$hits" ]; then
    echo "FOUND AI/MCP reference or .complete( in sync-gated sources (M9a #2 boundary):"; echo "$hits"; bad=1
  else
    echo "ok: no AI/MCP reference or .complete( in sync-gated sources"
  fi
  return $bad
}

sans_io_sync() {
  local bad=0 package crate target out hits
  for package in kalem-sync-engine kalem-sync-crypto; do
    for target in host x86_64-pc-windows-msvc; do
      for crate in reqwest hyper tungstenite ureq tokio mio async-std surf isahc curl; do
        local args=(-p "$package" -i "$crate")
        [ "$target" = host ] || args+=(--target "$target")
        if out=$(cd src-tauri && cargo tree "${args[@]}" 2>&1); then
          echo "FOUND $crate in the $package $target graph:"; echo "$out"; bad=1
        elif grep -q 'did not match any packages' <<<"$out"; then
          echo "ok: no $crate in the $package $target graph"
        else
          echo "cargo tree failed in $package for $crate ($target):"; echo "$out"; bad=1
        fi
      done
    done
    if hits=$(sans_io_src_hits "crates/$package/src"); then
      echo "$package sources name a banned IO/time/print API:"; echo "$hits"; bad=1
    else
      echo "ok: $package sources name no banned IO/time/print API"
    fi
    if hits=$(sans_io_env_hits "crates/$package/src"); then
      echo "std::env outside src/sim/ in $package:"; echo "$hits"; bad=1
    else
      echo "ok: no std::env outside src/sim/ in $package"
    fi
  done
  return $bad
}

no_sync_deps() {
  local bad=0 crate target out features
  # Offline-only (--no-default-features) and AI-without-hosted graphs must stay free of Sync/Publish/Android crates.
  for features in '' ai; do
    for target in host x86_64-pc-windows-msvc; do
      local args=(-e normal,features --prefix none --no-default-features)
      [ "$target" = host ] || args+=(--target "$target")
      [ -z "$features" ] || args+=(--features "$features")
      if ! out=$(cd src-tauri && cargo tree "${args[@]}" 2>&1); then
        echo "cargo tree failed ($target, offline features: ${features:-none}):"; echo "$out"; bad=1; continue
      fi
      for crate in kalem-sync-shell kalem-sync-engine kalem-sync-crypto kalem-publish-client kalem-net kalem-publish argon2 chacha20poly1305 zxcvbn tungstenite jni ndk-context; do
        if grep -q "^$crate v" <<<"$out"; then
          echo "FOUND $crate in the offline ${features:-none} $target graph"
          bad=1
        else
          echo "ok: no $crate ($target, offline features: ${features:-none})"
        fi
      done
    done
  done
  # Shipped default (sync+publish) and AI (ai+sync+publish) graphs must link Sync & Publish and exclude Android-only crates on desktop.
  for features in '' ai; do
    for target in host x86_64-pc-windows-msvc; do
      local args=(-e normal,features --prefix none)
      [ "$target" = host ] || args+=(--target "$target")
      [ -z "$features" ] || args+=(--features "$features")
      if ! out=$(cd src-tauri && cargo tree "${args[@]}" 2>&1); then
        echo "cargo tree failed ($target, shipped features: ${features:-default}):"; echo "$out"; bad=1; continue
      fi
      for crate in kalem-sync-engine kalem-publish; do
        if grep -q "^$crate v" <<<"$out"; then
          echo "ok: $crate linked ($target, shipped features: ${features:-default})"
        else
          echo "MISSING $crate in the shipped ${features:-default} $target graph"
          bad=1
        fi
      done
      for crate in jni ndk-context; do
        if grep -q "^$crate v" <<<"$out"; then
          echo "FOUND $crate in the shipped ${features:-default} $target graph (android-only crates must stay out of desktop graphs)"
          bad=1
        else
          echo "ok: no $crate ($target, shipped features: ${features:-default})"
        fi
      done
    done
  done
  for target in host x86_64-pc-windows-msvc; do
    local args=(-e normal,features --prefix none --no-default-features --features publish)
    [ "$target" = host ] || args+=(--target "$target")
    if ! out=$(cd src-tauri && cargo tree "${args[@]}" 2>&1); then
      echo "cargo tree failed ($target, features: publish):"; echo "$out"; bad=1; continue
    fi
    for crate in kalem-sync-shell kalem-sync-engine kalem-sync-crypto argon2 chacha20poly1305 zxcvbn tungstenite jni ndk-context; do
      if grep -q "^$crate v" <<<"$out"; then
        echo "FOUND $crate in the publish $target graph (publish must stay independent of sync/android crates)"
        bad=1
      else
        echo "ok: no $crate ($target, features: publish)"
      fi
    done
  done
  for target in host x86_64-pc-windows-msvc; do
    local args=(-e normal,features --prefix none --no-default-features --features sync)
    [ "$target" = host ] || args+=(--target "$target")
    if ! out=$(cd src-tauri && cargo tree "${args[@]}" 2>&1); then
      echo "cargo tree failed ($target, features: sync):"; echo "$out"; bad=1; continue
    fi
    for crate in kalem-publish kalem-publish-client jni ndk-context; do
      if grep -q "^$crate v" <<<"$out"; then
        echo "FOUND $crate in the sync $target graph (publish/android-only crates must stay out of sync-only desktop graphs)"
        bad=1
      else
        echo "ok: no $crate ($target, features: sync)"
      fi
    done
  done
  for features in '' ai sync publish sync,ai sync,publish ai,publish sync,ai,publish; do
    for target in host x86_64-pc-windows-msvc aarch64-linux-android; do
      [[ "$target" != aarch64-linux-android || "$features" == '' || "$features" == sync || "$features" == publish || "$features" == sync,publish ]] || continue
      local args=(-e no-dev --prefix none --format '{p} [{f}]' --no-default-features)
      [ "$target" = host ] || args+=(--target "$target")
      [ -z "$features" ] || args+=(--features "$features")
      if ! out=$(cd src-tauri && cargo tree "${args[@]}" 2>&1); then
        echo "cargo tree failed (test-hooks check, $target, features: ${features:-none}):"; echo "$out"; bad=1; continue
      fi
      if ! check_banned_test_features "$out"; then
        echo "FOUND test-only feature in normal dependency graph ($target, features: ${features:-none})"
        bad=1
      else
        echo "ok: no test-only feature in normal graph ($target, features: ${features:-none})"
      fi
    done
  done
  local hits grep_rc
  local -a build_scripts=(scripts/build-win.sh scripts/build-stub-win.sh scripts/build-linux.sh scripts/build-arch.sh scripts/build-mac.sh scripts/build-android.sh scripts/release.ts)
  grep_rc=0
  hits=$(grep -rnE -- "(--features|-f|-F)[\"', =]*[^#]*\\b(test-hooks|sync-test-hooks)\\b|--all-features" "${build_scripts[@]}" 2>&1) || grep_rc=$?
  if [ "$grep_rc" = 0 ]; then
    echo "a shipped build enables test-hooks, sync-test-hooks, or --all-features:"; echo "$hits"; bad=1
  elif [ "$grep_rc" = 1 ]; then
    echo "ok: no shipped build enables test-hooks, sync-test-hooks, or --all-features"
  else
    echo "shipped build script scan failed (grep rc=$grep_rc):"; echo "$hits"; bad=1
  fi
  local -a cfgs
  mapfile -t cfgs < <(git ls-files 'src-tauri/[tT]auri*' 2>/dev/null | grep -v 'update-test' || true)
  if [ "${#cfgs[@]}" -eq 0 ]; then
    echo "no shipped Tauri config found (git ls-files failed?)"; bad=1
  else
    grep_rc=0
    hits=$(grep -rnE -- '\b(test-hooks|sync-test-hooks)\b' "${cfgs[@]}" 2>&1) || grep_rc=$?
    if [ "$grep_rc" = 0 ]; then
      echo "a shipped Tauri config names test-hooks or sync-test-hooks:"; echo "$hits"; bad=1
    elif [ "$grep_rc" = 1 ]; then
      echo "ok: no shipped Tauri config names test-hooks or sync-test-hooks"
    else
      echo "shipped Tauri config scan failed (grep rc=$grep_rc):"; echo "$hits"; bad=1
    fi
  fi
  return $bad
}

updater_deps() {
  local bad=0 target feat out list n
  for target in host x86_64-pc-windows-msvc aarch64-linux-android; do
    for feat in plain ai sync; do
      if [[ "$target" == aarch64-linux-android ]]; then
        [[ "$feat" == sync ]] || continue
      else
        [[ "$feat" != sync ]] || continue
      fi
      local args=(-e normal --prefix none --format '{p}')
      [ "$target" = host ] || args+=(--target "$target")
      [ "$feat" = plain ] || args+=(--features "$feat")
      if ! out=$(cd src-tauri && cargo tree "${args[@]}" 2>&1); then
        echo "cargo tree failed ($target $feat):"; echo "$out"; bad=1; continue
      fi
      list=$(sed 's/ (.*//' <<<"$out" | sort -u)
      if [[ "$target" == aarch64-linux-android ]]; then
        if grep -q '^tauri-plugin-updater v' <<<"$list"; then
          echo "found desktop updater plugin ($target $feat)"
          bad=1
        fi
      else
        for want in 'tauri-plugin-updater v2.13.3' 'minisign-verify v0.3.0'; do
          grep -qx "$want" <<<"$list" || { echo "missing $want ($target $feat)"; bad=1; }
        done
      fi
      for one in zip reqwest rustls; do
        n=$(grep -c "^$one v" <<<"$list" || true)
        [ "$n" = 1 ] || { echo "$n versions of $one ($target $feat): $(grep "^$one v" <<<"$list" | tr '\n' ' ')"; bad=1; }
      done
      for no in openssl-sys aws-lc-sys native-tls; do
        if grep -q "^$no v" <<<"$list"; then echo "$no is in the $target $feat graph"; bad=1; fi
      done
      echo "checked: $target $feat"
    done
  done
  return $bad
}

types_clean() {
  if [ ! -e "$regenerated" ] || [ -z "${ran["cargo test"]:-}" ] || [ -z "${ran["cargo test --features ai"]:-}" ]; then
    echo "check-m1 bug: ts-rs types clean ran, but the two cargo tests did not both regenerate the types in this run"
    return 1
  fi
  diff -r "$types_before" src/lib/ipc/types || { echo "cargo test regenerated different types: commit or fix them"; return 1; }
  if git rev-parse --verify -q HEAD >/dev/null 2>&1; then
    local changed
    changed=$(git status --porcelain -- src/lib/ipc/types)
    [ -z "$changed" ] || { echo "regenerated types match; not yet committed:"; echo "$changed"; }
  fi
  return 0
}

run_window_a() {
  local use_window_a=0 rs
  if [ "$fast" = 0 ] && [ "$release" = 0 ] && [ "$verbose" = 0 ] && [ "$tree_changed" = 0 ] && [ "$quick_red" = 0 ] && [ "${REMOTE_BUILD_STATE:-}" = "ok" ]; then
    for rs in "cargo clippy" "cargo clippy (Windows)" "cargo test (engine)" "cargo test" "cargo test --features ai"; do
      if remote_build_supports "${REMOTE_BUILD_ID[$rs]}" && ! can_reuse "$rs" >/dev/null 2>&1; then
        use_window_a=1
        break
      fi
    done
  fi
  if [ "$use_window_a" = 0 ]; then
    timing_prebuild_start "cargo clippy" "cargo clippy (Windows)" "cargo test (engine)"
    step "cargo clippy"        remote_build_dispatch "cargo clippy" "${build_local_key["cargo clippy"]}" \
      scripts/clippy-matrix.sh linux
    step "cargo clippy (Windows)" remote_build_dispatch "cargo clippy (Windows)" "${build_local_key["cargo clippy (Windows)"]}" \
      scripts/clippy-matrix.sh windows
    android_step "cargo clippy (Android)" clippy
    step "cargo test (engine)" remote_build_dispatch "cargo test (engine)" "${build_local_key["cargo test (engine)"]}" \
      bash -c 'cd src-tauri && cargo test -p kalem-sync-engine -p kalem-sync-crypto --features kalem-sync-engine/vectors'
    timing_prebuild_join
    step "cargo test (publish)" cargo_test_publish_cmd
    timing_prebuild_start "cargo test" "cargo test --features ai"
    in_types_window=1
    step "cargo test"          cargo_test_plain
    step "cargo test --features ai" cargo_test_ai
    timing_prebuild_join
    step "no openssl"          no_openssl
    step "no-AI deps"          no_ai_deps
    step "sans-IO sync"        sans_io_sync
    step "sync wasm32"         sync_wasm32_cmd
    step "no-sync deps"        no_sync_deps
    step "updater deps"        updater_deps
    step "ts-rs types clean"   types_clean
    in_types_window=0 types_ref=$(types_id)
    return 0
  fi

  local -a win_a_target_names=("cargo test (publish)" "no openssl" "no-AI deps" "sans-IO sync" "sync wasm32" "no-sync deps" "updater deps")
  local -A win_a_cmd=(
    ["cargo test (publish)"]="cargo_test_publish_cmd"
    ["no openssl"]="no_openssl"
    ["no-AI deps"]="no_ai_deps"
    ["sans-IO sync"]="sans_io_sync"
    ["sync wasm32"]="sync_wasm32_cmd"
    ["no-sync deps"]="no_sync_deps"
    ["updater deps"]="updater_deps"
  )
  local -A win_a_queued=() win_a_log=() win_a_meta=() win_a_reason=()
  local -a win_a_queue=()
  local win_a_android_active=0 win_a_android_log="" win_a_android_meta="" win_a_android_reason=""
  local n from reason slug log meta
  if [ "$android_policy" != skip ] &&
     ! { [ "$android_policy" = advisory ] && ! scripts/disk-guard.sh --android >/dev/null 2>&1; } &&
     scripts/check-android.sh toolchain >/dev/null 2>&1; then
    from=""
    if [ "${STEP_NO_REUSE:-}" = 1 ] || ! from=$(can_reuse "cargo clippy (Android)"); then
      from=${from:-}
      if [ "$full" = 1 ]; then win_a_android_reason="--full: every step runs"
      elif [ -n "$from" ]; then win_a_android_reason="$from"
      else win_a_android_reason=$(rerun_inputs_why "cargo clippy (Android)")
      fi
      win_a_android_log="$logs/cargo_clippy__Android_.log"
      win_a_android_meta="$logs/.wina-android-clippy.meta"
      win_a_android_active=1
      ran["cargo clippy (Android)"]=1
      printf '   (%s: not reused: %s)\n' "cargo clippy (Android)" "$win_a_android_reason"
      printf 'RAN (%s; window A parallel)\n' "$win_a_android_reason" >"$win_a_android_log"
      (
        t_sub=$SECONDS
        scripts/check-android.sh clippy >>"$win_a_android_log" 2>&1
        rc_sub=$?
        printf '%s %s\n' "$rc_sub" "$((SECONDS - t_sub))" >"$win_a_android_meta"
        exit "$rc_sub"
      ) 9>&- &
      win_a_android_pid=$!
    fi
  fi

  for n in "${win_a_target_names[@]}"; do
    from=""
    if [ "${STEP_NO_REUSE:-}" != 1 ] && from=$(can_reuse "$n"); then
      continue
    fi
    from=${from:-}
    if [ "$full" = 1 ]; then reason="--full: every step runs"
    elif [ -n "$from" ]; then reason="$from"
    else reason=$(rerun_inputs_why "$n")
    fi
    slug=${n//[^a-zA-Z0-9_-]/_}
    log="$logs/${slug}.log"
    meta="$logs/.wina-${slug}.meta"
    win_a_queued[$n]=1
    win_a_queue+=("$n")
    win_a_log[$n]=$log
    win_a_meta[$n]=$meta
    win_a_reason[$n]=$reason
    ran[$n]=1
    printf '   (%s: not reused: %s)\n' "$n" "$reason"
    printf 'RAN (%s; window A local target)\n' "$reason" >"$log"
  done
  local win_a_need_core=0 win_a_need_sync=0
  if [ "${STEP_NO_REUSE:-}" = 1 ] || ! can_reuse "timing tests (Rust: core)" >/dev/null 2>&1; then
    win_a_need_core=1
  fi
  if [ "${STEP_NO_REUSE:-}" = 1 ] || ! can_reuse "timing tests (Rust: sync)" >/dev/null 2>&1; then
    win_a_need_sync=1
  fi
  if [ "${#win_a_queue[@]}" -gt 0 ] || [ "$win_a_need_core" = 1 ] || [ "$win_a_need_sync" = 1 ]; then
    (
      for qn in "${win_a_queue[@]}"; do
        t_sub=$SECONDS
        "${win_a_cmd[$qn]}" >>"${win_a_log[$qn]}" 2>&1
        rc_sub=$?
        printf '%s %s\n' "$rc_sub" "$((SECONDS - t_sub))" >"${win_a_meta[$qn]}"
      done
      if [ "$win_a_need_core" = 1 ] || [ "$win_a_need_sync" = 1 ]; then
        timing_prebuild_run "$win_a_need_core" "$win_a_need_sync" >"$logs/.timing-prebuild.log" 2>&1 || true
      fi
    ) 9>&- &
    win_a_target_pid=$!
  fi

  step "cargo clippy"        remote_build_dispatch "cargo clippy" "${build_local_key["cargo clippy"]}" \
    scripts/clippy-matrix.sh linux
  step "cargo clippy (Windows)" remote_build_dispatch "cargo clippy (Windows)" "${build_local_key["cargo clippy (Windows)"]}" \
    scripts/clippy-matrix.sh windows
  step "cargo test (engine)" remote_build_dispatch "cargo test (engine)" "${build_local_key["cargo test (engine)"]}" \
    bash -c 'cd src-tauri && cargo test -p kalem-sync-engine -p kalem-sync-crypto --features kalem-sync-engine/vectors'
  in_types_window=1
  step "cargo test"          cargo_test_plain
  step "cargo test --features ai" cargo_test_ai

  if [ "$tree_changed" = 1 ]; then
    _kill_bg_pids "$win_a_android_pid" "$win_a_target_pid"
  else
    if [ -n "${win_a_android_pid:-}" ]; then wait "$win_a_android_pid" 2>/dev/null || true; fi
    if [ -n "${win_a_target_pid:-}" ]; then wait "$win_a_target_pid" 2>/dev/null || true; fi
  fi
  win_a_android_pid=""
  win_a_target_pid=""
  timing_prebuild_done=1

  if [ "$win_a_android_active" = 1 ]; then
    local rc=1 dt=0
    if [ -f "$win_a_android_meta" ]; then
      read -r rc dt <"$win_a_android_meta"
      rm -f "$win_a_android_meta"
    fi
    if [ "$tree_changed" = 1 ]; then
      skip "cargo clippy (Android)" "the tree changed earlier in this run"
    else
      check_tree "cargo clippy (Android)"
      names+=("cargo clippy (Android)") times+=("${dt}s") origins+=("")
      printf '== %-28s ' "cargo clippy (Android)"
      if [ "$rc" != 0 ] && [ "$android_policy" = advisory ]; then
        ledger_add "cargo clippy (Android)" WARN "$dt" - "$win_a_android_reason"
        results+=(WARN); echo "WARN (${dt}s; window A)  log: $win_a_android_log"
        tail -n 12 "$win_a_android_log" | sed 's/^/   | /'
      elif [ "$rc" = 0 ]; then
        ledger_add "cargo clippy (Android)" PASS "$dt" "$(files_id "cargo clippy (Android)")" "$win_a_android_reason"
        results+=(PASS); echo "PASS (${dt}s; window A)"
      else
        ledger_add "cargo clippy (Android)" FAIL "$dt" - "$win_a_android_reason"
        results+=(FAIL); failed=1; echo "FAIL (${dt}s; window A)  log: $win_a_android_log"
        tail -n 25 "$win_a_android_log" | sed 's/^/   | /'
      fi
      [ -z "$tree_msg" ] || { echo "$tree_msg"; tree_msg=""; }
    fi
  else
    android_step "cargo clippy (Android)" clippy
  fi

  for n in "${win_a_target_names[@]}"; do
    if [ -z "${win_a_queued[$n]:-}" ]; then
      step "$n" "${win_a_cmd[$n]}"
      continue
    fi
    local rc=1 dt=0
    if [ -f "${win_a_meta[$n]}" ]; then
      read -r rc dt <"${win_a_meta[$n]}"
      rm -f "${win_a_meta[$n]}"
    fi
    if [ "$tree_changed" = 1 ]; then
      skip "$n" "the tree changed earlier in this run"
      continue
    fi
    check_tree "$n"
    names+=("$n") times+=("${dt}s") origins+=("")
    printf '== %-28s ' "$n"
    if [ "$rc" = 0 ]; then
      ledger_add "$n" PASS "$dt" "$(files_id "$n")" "${win_a_reason[$n]}"
      results+=(PASS); echo "PASS (${dt}s; window A)"
    else
      ledger_add "$n" FAIL "$dt" - "${win_a_reason[$n]}"
      results+=(FAIL); failed=1; echo "FAIL (${dt}s; window A)  log: ${win_a_log[$n]}"
      tail -n 25 "${win_a_log[$n]}" | sed 's/^/   | /'
    fi
    [ -z "$tree_msg" ] || { echo "$tree_msg"; tree_msg=""; }
  done

  step "ts-rs types clean" types_clean
  in_types_window=0 types_ref=$(types_id)
}
run_window_a

# ---- frontend gates (read-only checks overlapped when non-verbose) ----
run_frontend_gates() {
  if [ "$verbose" = 1 ] || [ "$tree_changed" = 1 ] || [ "$quick_red" = 1 ]; then
    step "svelte-check"        bun run check
    step "e2e typecheck"       bun x tsc -p e2e/tsconfig.json
    step "vitest"              bun run test
    return 0
  fi
  local -a fe_names=("svelte-check" "e2e typecheck" "vitest")
  local -A fe_cmd=(
    ["svelte-check"]="bun run check"
    ["e2e typecheck"]="bun x tsc -p e2e/tsconfig.json"
    ["vitest"]="bun run test"
  )
  local -A fe_pid=() fe_log=() fe_reason=() fe_meta=()
  local n from reason log meta slug need_count=0
  for n in "${fe_names[@]}"; do
    if [ "${STEP_NO_REUSE:-}" != 1 ] && from=$(can_reuse "$n"); then
      continue
    fi
    need_count=$((need_count + 1))
  done
  if [ "$need_count" -lt 2 ]; then
    step "svelte-check"        bun run check
    step "e2e typecheck"       bun x tsc -p e2e/tsconfig.json
    step "vitest"              bun run test
    return 0
  fi
  for n in "${fe_names[@]}"; do
    if [ "${STEP_NO_REUSE:-}" != 1 ] && from=$(can_reuse "$n"); then
      continue
    fi
    from=${from:-}
    if [ "$full" = 1 ]; then reason="--full: every step runs"
    elif [ -n "$from" ]; then reason="$from"
    else reason=$(rerun_inputs_why "$n")
    fi
    slug=${n//[^a-zA-Z0-9_-]/_}
    log="$logs/${slug}.log"
    meta="$logs/.fe-${slug}.meta"
    fe_log[$n]=$log
    fe_reason[$n]=$reason
    fe_meta[$n]=$meta
    ran[$n]=1
    printf '   (%s: not reused: %s)\n' "$n" "$reason"
    printf 'RAN (%s; parallel frontend)\n' "$reason" >"$log"
    (
      t_sub=$SECONDS
      eval "${fe_cmd[$n]}" >>"$log" 2>&1
      rc_sub=$?
      printf '%s %s\n' "$rc_sub" "$((SECONDS - t_sub))" >"$meta"
      exit "$rc_sub"
    ) 9>&- &
    fe_pid[$n]=$!
    fe_bg_pids+=("$!")
  done
  for n in "${fe_names[@]}"; do
    if [ -z "${fe_pid[$n]:-}" ]; then
      step "$n" bash -c "${fe_cmd[$n]}"
      continue
    fi
    local rc=0 dt=0
    wait "${fe_pid[$n]}" || rc=$?
    if [ -f "${fe_meta[$n]}" ]; then
      read -r rc dt <"${fe_meta[$n]}"
      rm -f "${fe_meta[$n]}"
    fi
    check_tree "$n"
    names+=("$n") times+=("${dt}s") origins+=("")
    printf '== %-28s ' "$n"
    if [ "$rc" = 0 ]; then
      ledger_add "$n" PASS "$dt" "$(files_id "$n")" "${fe_reason[$n]}"
      results+=(PASS); echo "PASS (${dt}s; parallel)"
    else
      ledger_add "$n" FAIL "$dt" - "${fe_reason[$n]}"
      results+=(FAIL); failed=1; echo "FAIL (${dt}s; parallel)  log: ${fe_log[$n]}"
      tail -n 25 "${fe_log[$n]}" | sed 's/^/   | /'
    fi
    [ -z "$tree_msg" ] || { echo "$tree_msg"; tree_msg=""; }
  done
  fe_bg_pids=()
}

timing_tests_rust_core() {
  run_cargo_test_nonzero "timing tests (Rust: kalem-core)" cargo test -p kalem-core --lib -- --ignored --test-threads=1 || return 1
  run_cargo_test_nonzero "timing tests (Rust: kalem)" cargo test -p kalem --tests -- --ignored --test-threads=1 || return 1
  run_cargo_test_nonzero "timing tests (Rust: kalem-ai)" cargo test -p kalem-ai --lib -- --ignored --test-threads=1 || return 1
  run_cargo_test_nonzero "timing tests (Rust: sync-engine)" cargo test -p kalem-sync-engine -p kalem-sync-crypto --features kalem-sync-engine/vectors --tests -- --ignored --test-threads=1 --skip sim:: || return 1
}
timing_tests_rust_sync() {
  run_cargo_test_nonzero "timing tests (Rust: syncapply)" cargo test -p kalem-core --features sync --lib -- --ignored --test-threads=1 project::syncapply --skip timing_tests::real_disk:: || return 1
  run_cargo_test_nonzero "timing tests (Rust: sync-shell)" cargo test -p kalem-sync-shell --lib -- --ignored --test-threads=1 --skip staging:: --skip tls::tests::live_ || return 1
  run_cargo_test_nonzero "timing tests (Rust: sync commands)" cargo test -p kalem --no-default-features --features sync-test-hooks --lib -- --ignored --test-threads=1 sync:: --skip timing_tests::real_disk:: || return 1
  if [ "$release" = 1 ]; then
    real_disk_timing || return $?
  fi
}
timing_tests_js() {
  local files
  files=$(grep -rlE "testing/timing" src --include='*.test.ts' | LC_ALL=C sort)
  [ -n "$files" ] || { echo "no vitest file imports testing/timing: check-m1 bug"; return 1; }
  # shellcheck disable=SC2086
  KALEM_TIMING=1 bun x vitest run --no-file-parallelism -t 'timing: ' $files
}

epubcheck_all() {
  local a b
  scripts/epubcheck.sh --self-test; a=$?
  [ "$a" = 1 ] && return 1
  scripts/epubcheck.sh; b=$?
  [ "$b" = 1 ] && return 1
  { [ "$a" = 3 ] || [ "$b" = 3 ]; } && return 3
  return 0
}
exe_and_setup() {
  local f=src-tauri/target/flavours
  ls -l "$f"/plain/kalem.exe "$f"/plain/kalem_*_x64-setup.exe \
    "$f"/ai/kalem.exe "$f"/ai/kalem-mcp.exe "$f"/ai/kalem-ai_*_x64-setup.exe \
    "$f"/stub/kalem-installer.exe "$f"/stub/kalem-ai-installer.exe
}
cargo_test_sync_local() {
  local cap=$1 seen=$2 sib=$3 head=$4 wt="" rc=0
  if [ -n "${sync_step_suffix0:-}" ]; then
    local suffix
    suffix=$(sync_step_suffix)
    [ "$suffix" = "$sync_step_suffix0" ] || { echo "sibling state moved since the run started ($sync_step_suffix0 -> $suffix): re-run"; return 1; }
  fi
  if [ -n "$head" ]; then
    if sibling_dirty; then
      echo "sibling: $sib has uncommitted changes; the gate tests its HEAD ${head:0:12}"
    else
      echo "sibling: $sib (HEAD ${head:0:12}, clean)"
    fi
    wt=$(sync_head_prepare "$sib") || { echo "sibling: cannot materialise HEAD of $sib"; return 1; }
    echo "sibling: testing HEAD ${head:0:12} from $wt"
    trap 'sync_head_cleanup "$sib" "$wt"' RETURN
  else
    echo "sibling: $sib (no HEAD to test: the live tree, as before)"
  fi
  local -a ws_args=(--cap-out "$cap" --seen-out "$seen")
  [ -z "$wt" ] || ws_args+=(--sync-dir "$wt")
  bash scripts/test-workspace.sh sync "${ws_args[@]}" || rc=$?
  trap - RETURN
  if [ -n "$wt" ]; then sync_head_cleanup "$sib" "$wt"; echo "sibling: worktree removed"; fi
  [ "$rc" = 0 ] || return 1
  check_sync_floor "$cap" "$seen"
}
cargo_test_sync() {
  local cap seen sib head suffix rc=0
  cap=$(realpath -m "$logs/cargo-test-sync.out")
  seen=$(realpath -m "$logs/sync-seen.tsv")
  : >"$seen"
  sib=$(sync_sibling)
  head=$(sibling_head) || head=""
  suffix=$(sync_step_suffix)
  if [ -n "${sync_step_suffix0:-}" ]; then
    [ "$suffix" = "$sync_step_suffix0" ] || { echo "sibling state moved since the run started ($sync_step_suffix0 -> $suffix): re-run"; return 1; }
  fi
  case "$suffix" in
    no-sibling-*)
      echo "WARN: $sib is absent — running non-fake Sync tests only (hosted-fake conformance and floor check skipped; clone ../kalem-sync, set KALEM_SYNC_DIR, or pass KALEM_SYNC_REQUIRE_FAKE=1 to fail closed)"
      bash scripts/test-workspace.sh sync --no-fake --cap-out "$cap"
      return $? ;;
  esac
  if [ -n "$head" ] && [ "${REMOTE_BUILD_STATE:-}" = "ok" ] && remote_build_supports cargo-test-sync; then
    REMOTE_SYNC_REPO=$sib REMOTE_SYNC_HEAD=$head \
      remote_build_dispatch "cargo test (sync)" "${build_local_key["cargo test (sync)"]}" \
      cargo_test_sync_local "$cap" "$seen" "$sib" "$head"
    return $?
  fi
  cargo_test_sync_local "$cap" "$seen" "$sib" "$head"
}
playwright_e2e_local() {
  local key=$1 env=$2
  shift 2
  KALEM_E2E_DIST="${KALEM_E2E_DIST:-dist-e2e-gate}" \
  KALEM_E2E_DIST_AI="${KALEM_E2E_DIST_AI:-dist-e2e-ai-gate}" \
  bun e2e/gate.ts "$logs" "$state" "$run" "$mode" "$key" "$env" "$burn_base" "$historical" "$@"
}
playwright_e2e() {
  local -a scope
  mapfile -t scope < <(inputs_of "playwright e2e")
  tree_manifest "${scope[@]}" >"$logs/e2e-inputs.tsv" || return 1
  remote_e2e_dispatch "$(remote_e2e_conf)" playwright_e2e_local "$e2e_tree_hash" "$env0" "$e2e_local_key" "${scope[@]}"
}
playwright_e2e_review_local() {
  KALEM_E2E_OUT="${KALEM_E2E_OUT:-test-results}/review" \
  KALEM_E2E_REPORT="${KALEM_E2E_REPORT:-playwright-report}-review" \
  bun run e2e --update-snapshots=none --project=review --project=review-ai --workers=5
}
playwright_e2e_review() {
  local -a scope
  mapfile -t scope < <(inputs_of "playwright e2e review")
  remote_e2e_review_dispatch "$(remote_e2e_conf)" playwright_e2e_review_local "$e2e_review_tree_hash" "$env0" "$e2e_review_local_key" "${scope[@]}"
}
e2e_bg_join() {
  local wait_t0=$SECONDS rc=0 dt wait_dt io0="" io1="" stalled="" fell_back=0
  if [ "$tree_changed" = 1 ]; then
    _kill_bg_pids "$e2e_bg_pid"
    e2e_bg_pid=""
    unset 'ran[playwright e2e]'
    remote_e2e_clear_partial
    skip "playwright e2e" "the tree changed earlier in this run"
    return 0
  fi
  printf '== %-28s ' "playwright e2e"
  wait "$e2e_bg_pid"; rc=$?
  e2e_bg_pid=""
  wait_dt=$((SECONDS - wait_t0))
  if [ "$rc" = 75 ] || { [ "$rc" = 0 ] && { [ ! -s "$logs/remote-e2e-fingerprint.txt" ] || [ ! -s "$logs/e2e-shadow.json" ] || { { [ "${mode:-}" != "commit" ] || [ "${historical:-0}" = "1" ] || [ "${KALEM_E2E_FULL:-}" = "1" ]; } && grep -Eq '"filtered"[[:space:]]*:[[:space:]]*true' "$logs/e2e-shadow.json"; }; }; }; then
    fell_back=1
    io0=$(io_full) || io0=""
    if [ "$verbose" = 1 ]; then
      echo
      cat "$e2e_bg_log"
      { remote_e2e_finalize_or_fallback "$e2e_bg_runner" "$rc" playwright_e2e_local "$e2e_tree_hash" "$env0" "$e2e_local_key" "${e2e_bg_scope[@]}" 2>&1 | tee -a "$e2e_bg_log"; rc=${PIPESTATUS[0]}; } 9>&-
    else
      remote_e2e_finalize_or_fallback "$e2e_bg_runner" "$rc" playwright_e2e_local "$e2e_tree_hash" "$env0" "$e2e_local_key" "${e2e_bg_scope[@]}" >>"$e2e_bg_log" 2>&1 9>&-; rc=$?
    fi
  else
    remote_e2e_finalize_or_fallback "$e2e_bg_runner" "$rc" playwright_e2e_local "$e2e_tree_hash" "$env0" "$e2e_local_key" "${e2e_bg_scope[@]}" >>"$e2e_bg_log" 2>&1; rc=$?
    if [ "$verbose" = 1 ]; then
      echo
      cat "$e2e_bg_log"
    fi
  fi
  dt=$((SECONDS - e2e_bg_t0))
  check_tree "playwright e2e"
  if [ -s "$logs/.e2e-key-override" ] && [ "$tree_changed" = 0 ]; then
    stepkey0["playwright e2e"]=$(cat "$logs/.e2e-key-override")
  fi
  names+=("playwright e2e") times+=("${dt}s") origins+=("")
  if [ "$rc" = 0 ]; then
    ledger_add "playwright e2e" PASS "$dt" "$(files_id "playwright e2e")" "$e2e_bg_reason"
    results+=(PASS)
    if [ "$fell_back" = 1 ]; then
      echo "PASS (${dt}s; fell back to local)"
    else
      echo "PASS (${dt}s; parallel remote, waited ${wait_dt}s)"
    fi
  else
    ledger_add "playwright e2e" FAIL "$dt" - "$e2e_bg_reason"
    results+=(FAIL); failed=1
    echo "FAIL (${dt}s; waited ${wait_dt}s)  log: $e2e_bg_log"
    [ "$verbose" = 1 ] || tail -n 25 "$e2e_bg_log" | sed 's/^/   | /'
  fi
  if [ "$fell_back" = 1 ]; then
    io1=$(io_full) || io1=""
    if [ -n "$io0" ] && [ -n "$io1" ]; then
      stalled=$(awk -v a="$io0" -v b="$io1" 'BEGIN { printf "%.1f", (b - a) / 1000000 }')
      printf '   io:   full %s -> %s (the disk stood still %ss during local fallback; load %s)\n' "$io0" "$io1" "$stalled" "$(cut -d' ' -f1-3 /proc/loadavg)" | tee -a "$e2e_bg_log"
    fi
  fi
  [ -z "$tree_msg" ] || { echo "$tree_msg"; tree_msg=""; }
}
keep_playwright_e2e_artifacts() {
  local phase
  local -a outputs=()
  for phase in changed affected main; do
    [ ! -f "$logs/$phase-output" ] || outputs+=("$(cat "$logs/$phase-output")")
  done
  if [ "${#outputs[@]}" -gt 0 ]; then
    keep_e2e_artifacts "${outputs[0]}" e2e "playwright e2e" "${outputs[@]:1}"
  fi
  rm -rf "$logs/.remote-artifacts" 2>/dev/null || true
}
burn_in() {
  local base
  if ! base=$(burn_in_base); then
    echo "SKIP: no upstream branch, origin/main or main to compare with: nothing to burn in"
    return 3
  fi
  local -a args=()
  if [ "$historical" = 1 ]; then args+=(--historical); fi
  KALEM_BURN_IN_BASE=$base bun e2e/burn-in.ts "${args[@]}"
}

pool1_reason_for() {
  local name=$1 from=""
  if [ "${STEP_NO_REUSE:-}" != 1 ]; then
    from=$(can_reuse "$name") || from=${from:-}
  fi
  if [ "$full" = 1 ]; then printf '%s\n' "--full: every step runs"
  elif [ -n "$from" ]; then printf '%s\n' "$from"
  else rerun_inputs_why "$name"
  fi
}

run_post_window_a() {
  local use_window_b=0 p1_sync=0 p1_e2e=0 p1_win=0
  local p1_sync_sib="" p1_sync_head="" p1_sync_cap="" p1_sync_seen="" p1_sync_log="" p1_sync_meta="" p1_sync_reason=""
  local p1_e2e_runner="" p1_e2e_log="" p1_e2e_meta="" p1_e2e_reason=""
  local -a p1_e2e_scope=()
  local p1_win_log="" p1_win_meta="" p1_win_reason=""

  if [ "$fast" = 0 ] && [ "$release" = 0 ] && [ "$verbose" = 0 ] && [ "$tree_changed" = 0 ] && [ "$quick_red" = 0 ]; then
    if [ "${REMOTE_BUILD_STATE:-}" = "ok" ] && [ "$(sync_fake_mode)" = strict ] && p1_sync_head=$(sibling_head 2>/dev/null) && [ -n "$p1_sync_head" ] &&
       remote_build_supports cargo-test-sync &&
       { [ "${STEP_NO_REUSE:-}" = 1 ] || ! can_reuse "cargo test (sync)" >/dev/null 2>&1; }; then
      p1_sync=1
    fi
    if [ -z "${e2e_bg_pid:-}" ] && p1_e2e_runner=$(remote_e2e_runner "$(remote_e2e_conf)" 2>/dev/null) &&
       { [ "${STEP_NO_REUSE:-}" = 1 ] || ! can_reuse "playwright e2e" >/dev/null 2>&1; }; then
      p1_e2e=1
    fi
    if [ "${REMOTE_BUILD_STATE:-}" = "ok" ] && [ "$builds" = 1 ] && remote_build_supports build-win &&
       { [ "${STEP_NO_REUSE:-}" = 1 ] || ! can_reuse "build-win" >/dev/null 2>&1; }; then
      p1_win=1
    fi
    if (( p1_sync || p1_e2e || p1_win )); then
      use_window_b=1
    fi
  fi

  if [ "$use_window_b" = 0 ]; then
    run_frontend_gates
    timing_prebuild_join
    if [ "$fast" = 1 ] || [ "$release" = 1 ]; then
      remote_session_end
    fi
    step "timing tests (Rust: core)" timing_tests_rust_core
    step "timing tests (Rust: sync)" timing_tests_rust_sync
    step "timing tests (JS)"   timing_tests_js
    if [ "$fast" = 1 ]; then
      for s in "android gradle" "cargo test (sync)" "epubcheck" "playwright e2e" "playwright burn-in" "web build" "bundle" "no-AI dist"; do skip "$s" "--fast"; done
    else
      android_step "android gradle" gradle
      if [ "$(sync_fake_mode)" = no-sibling ]; then
        echo "   WARN  cargo test (sync): $(sync_sibling) absent — hosted-fake conformance and floor check skipped (set KALEM_SYNC_DIR or KALEM_SYNC_REQUIRE_FAKE=1 for strict mode)"
      fi
      step "cargo test (sync)"  cargo_test_sync
      STEP_SKIP_RC=3 step "epubcheck" epubcheck_all
      if [ -n "${e2e_bg_pid:-}" ]; then
        e2e_bg_join
      else
        step "playwright e2e"    playwright_e2e
      fi
      keep_playwright_e2e_artifacts || true
      STEP_SKIP_RC=3 step "playwright burn-in" burn_in
      keep_e2e_artifacts "${KALEM_E2E_OUT:-test-results}/burn-in" burn-in "playwright burn-in" || true
      if [ "$release" = 1 ]; then
        step "playwright e2e review" playwright_e2e_review
        if [ -f "$logs/review-output" ]; then
          keep_e2e_artifacts "$(cat "$logs/review-output")" review "playwright e2e review" || true
          rm -rf "$logs/.remote-review-artifacts" 2>/dev/null || true
        else
          keep_e2e_artifacts "${KALEM_E2E_OUT:-test-results}/review" review "playwright e2e review" || true
        fi
        remote_session_end
        step "playwright perf"   env KALEM_E2E_OUT="${KALEM_E2E_OUT:-test-results}/perf" \
          KALEM_E2E_REPORT="${KALEM_E2E_REPORT:-playwright-report}-perf" bun run e2e --update-snapshots=none --project=perf --workers=1
      else
        skip "playwright e2e review" "release only"
        skip "playwright perf" "release only"
      fi
      step "web build"         bash -c 'KALEM_AI=1 bun scripts/web-build.ts && bun scripts/web-build.ts'
      step "bundle"            bash -c 'bun scripts/check-bundle.ts --self-test && bun scripts/check-bundle.ts dist --ai dist-ai'
      step "no-AI dist"        bash -c 'bun scripts/check-noai.ts --self-test && bun scripts/check-noai.ts --dist-only'
      if [ "$builds" = 1 ]; then
        echo "builds: $builds_why"
        step "build-win"         remote_build_dispatch "build-win" "${build_local_key["build-win"]}" \
          bash -c 'scripts/build-win.sh --flavour both && scripts/build-stub-win.sh'
        step "exe + setup exist" exe_and_setup
        step "no-AI gate"        bun scripts/check-noai.ts
      else
        for s in "build-win" "exe + setup exist" "no-AI gate"; do skip "$s" "$builds_why"; done
      fi
      if [ "$release" = 1 ]; then
        step "build-linux"         remote_build_dispatch "build-linux" "${build_local_key["build-linux"]}" \
          scripts/build-linux.sh --flavour both
        step "no-AI gate (Linux)"  bun scripts/check-noai.ts --linux
        if [ "$(uname -m)" = x86_64 ] && command -v makepkg >/dev/null 2>&1 && command -v bsdtar >/dev/null 2>&1; then
          step "build-arch"        scripts/build-arch.sh --flavour both
          step "no-AI gate (Arch)" bun scripts/check-noai.ts --arch
        else
          skip "build-arch"        "Arch x86_64 host only (no makepkg/bsdtar)"
          skip "no-AI gate (Arch)" "Arch x86_64 host only (no makepkg/bsdtar)"
        fi
        step "staging build order" remote_build_dispatch "staging build order" "${build_local_key["staging build order"]}" \
          scripts/build-staging.sh --order-test
        step "xbuild-spike"        remote_build_dispatch "xbuild-spike" "${build_local_key["xbuild-spike"]}" \
          bash -c 'cd crates/xbuild-spike && cargo test && cargo xwin build --release --target x86_64-pc-windows-msvc'
      else
        for s in "build-linux" "no-AI gate (Linux)" "build-arch" "no-AI gate (Arch)" "xbuild-spike" "staging build order"; do skip "$s" "release only"; done
      fi
      remote_session_end
    fi
    return 0
  fi

  timing_prebuild_join
  step "timing tests (Rust: core)" timing_tests_rust_core
  step "timing tests (Rust: sync)" timing_tests_rust_sync
  step "timing tests (JS)"   timing_tests_js

  if [ "$tree_changed" = 0 ]; then
    if [ "$p1_sync" = 1 ]; then
      if [ -n "${sync_step_suffix0:-}" ] && [ "$(sync_step_suffix)" != "$sync_step_suffix0" ]; then
        p1_sync=0
      else
        p1_sync_sib=$(sync_sibling)
        p1_sync_cap=$(realpath -m "$logs/cargo-test-sync.out")
        p1_sync_seen=$(realpath -m "$logs/sync-seen.tsv")
        : >"$p1_sync_seen"
        p1_sync_reason=$(pool1_reason_for "cargo test (sync)")
        p1_sync_log="$logs/cargo_test__sync_.log"
        p1_sync_meta="$logs/.vm-chain-cargo-test-sync.meta"
        ran["cargo test (sync)"]=1
        printf '   (%s: not reused: %s)\n' "cargo test (sync)" "$p1_sync_reason"
        printf 'RAN (%s; window B pool 1 remote)\n' "$p1_sync_reason" >"$p1_sync_log"
        printf '== %-28s QUEUED in Pool 1 (remote VM chain)\n' "cargo test (sync)"
      fi
    fi
    if [ "$p1_e2e" = 1 ]; then
      mapfile -t p1_e2e_scope < <(inputs_of "playwright e2e")
      if tree_manifest "${p1_e2e_scope[@]}" >"$logs/e2e-inputs.tsv"; then
        p1_e2e_reason=$(pool1_reason_for "playwright e2e")
        p1_e2e_log="$logs/playwright_e2e.log"
        p1_e2e_meta="$logs/.vm-chain-playwright-e2e.meta"
        ran["playwright e2e"]=1
        printf '   (%s: not reused: %s)\n' "playwright e2e" "$p1_e2e_reason"
        printf 'RAN (%s; window B pool 1 remote)\n' "$p1_e2e_reason" >"$p1_e2e_log"
        printf '== %-28s QUEUED in Pool 1 (remote VM chain)\n' "playwright e2e"
      else
        p1_e2e=0
      fi
    fi
    if [ "$p1_win" = 1 ]; then
      p1_win_reason=$(pool1_reason_for "build-win")
      p1_win_log="$logs/build-win.log"
      p1_win_meta="$logs/.vm-chain-build-win.meta"
      ran["build-win"]=1
      printf '   (%s: not reused: %s)\n' "build-win" "$p1_win_reason"
      printf 'RAN (%s; window B pool 1 remote)\n' "$p1_win_reason" >"$p1_win_log"
      printf '== %-28s QUEUED in Pool 1 (remote VM chain)\n' "build-win"
    fi
    if (( p1_sync || p1_e2e || p1_win )); then
      (
        if [ "$p1_sync" = 1 ]; then
          t_sub=$SECONDS
          REMOTE_SYNC_REPO=$p1_sync_sib REMOTE_SYNC_HEAD=$p1_sync_head \
            remote_build_run_only "cargo test (sync)" >>"$p1_sync_log" 2>&1
          rc_sub=$?
          printf '%s %s\n' "$rc_sub" "$((SECONDS - t_sub))" >"$p1_sync_meta"
        fi
        if [ "$p1_e2e" = 1 ]; then
          t_sub=$SECONDS
          remote_e2e_run_only "$p1_e2e_runner" "$e2e_tree_hash" "$env0" "${p1_e2e_scope[@]}" >>"$p1_e2e_log" 2>&1
          rc_sub=$?
          printf '%s %s\n' "$rc_sub" "$((SECONDS - t_sub))" >"$p1_e2e_meta"
        fi
        if [ "$p1_win" = 1 ]; then
          t_sub=$SECONDS
          remote_build_run_only "build-win" >>"$p1_win_log" 2>&1
          rc_sub=$?
          printf '%s %s\n' "$rc_sub" "$((SECONDS - t_sub))" >"$p1_win_meta"
        fi
      ) 9>&- &
      pool1_bg_pid=$!
    fi
  else
    p1_sync=0 p1_e2e=0 p1_win=0
  fi

  run_frontend_gates
  android_step "android gradle" gradle
  STEP_SKIP_RC=3 step "epubcheck" epubcheck_all
  step "web build"         bash -c 'KALEM_AI=1 bun scripts/web-build.ts && bun scripts/web-build.ts'
  step "bundle"            bash -c 'bun scripts/check-bundle.ts --self-test && bun scripts/check-bundle.ts dist --ai dist-ai'
  step "no-AI dist"        bash -c 'bun scripts/check-noai.ts --self-test && bun scripts/check-noai.ts --dist-only'
  STEP_SKIP_RC=3 step "playwright burn-in" burn_in
  keep_e2e_artifacts "${KALEM_E2E_OUT:-test-results}/burn-in" burn-in "playwright burn-in" || true

  local p1_wait_t0=$SECONDS
  if [ -n "${pool1_bg_pid:-}" ]; then
    if [ "$tree_changed" = 1 ]; then
      _kill_bg_pids "$pool1_bg_pid"
      pool1_bg_pid=""
      if [ "$p1_sync" = 1 ]; then
        unset 'ran[cargo test (sync)]'
        rm -f "$p1_sync_meta"
        remote_build_clear cargo-test-sync >/dev/null 2>&1 || true
      fi
      if [ "$p1_e2e" = 1 ]; then
        unset 'ran[playwright e2e]'
        rm -f "$p1_e2e_meta"
        remote_e2e_clear_partial
      fi
      if [ "$p1_win" = 1 ]; then
        unset 'ran[build-win]'
        rm -f "$p1_win_meta"
        remote_build_clear build-win >/dev/null 2>&1 || true
      fi
    else
      wait "$pool1_bg_pid" 2>/dev/null || true
      pool1_bg_pid=""
    fi
  fi
  local p1_wait_dt=$((SECONDS - p1_wait_t0))

  if [ "$p1_sync" = 1 ]; then
    if [ "$tree_changed" = 1 ]; then
      rm -f "$p1_sync_meta"
      skip "cargo test (sync)" "the tree changed earlier in this run"
    else
      local rc=75 dt=0 fb_t0=$SECONDS
      if [ -f "$p1_sync_meta" ]; then
        read -r rc dt <"$p1_sync_meta"
        rm -f "$p1_sync_meta"
      fi
      remote_build_finalize_or_fallback "cargo test (sync)" "${build_local_key["cargo test (sync)"]}" "$rc" \
        cargo_test_sync_local "$p1_sync_cap" "$p1_sync_seen" "$p1_sync_sib" "$p1_sync_head" >>"$p1_sync_log" 2>&1 9>&-; rc=$?
      dt=$((dt + SECONDS - fb_t0))
      check_tree "cargo test (sync)"
      if [ -s "$logs/.remote-build-key-cargo-test-sync" ] && [ "$tree_changed" = 0 ]; then
        stepkey0["cargo test (sync)"]=$(cat "$logs/.remote-build-key-cargo-test-sync")
      fi
      remote_build_sync_live_fp
      names+=("cargo test (sync)") times+=("${dt}s") origins+=("")
      printf '== %-28s ' "cargo test (sync)"
      if [ "$rc" = 0 ]; then
        ledger_add "cargo test (sync)" PASS "$dt" "$(files_id "cargo test (sync)")" "$p1_sync_reason"
        results+=(PASS); echo "PASS (${dt}s; pool 1)"
      else
        ledger_add "cargo test (sync)" FAIL "$dt" - "$p1_sync_reason"
        results+=(FAIL); failed=1; echo "FAIL (${dt}s; pool 1)  log: $p1_sync_log"
        tail -n 25 "$p1_sync_log" | sed 's/^/   | /'
      fi
      [ -z "$tree_msg" ] || { echo "$tree_msg"; tree_msg=""; }
    fi
  else
    if [ "$(sync_fake_mode)" = no-sibling ]; then
      echo "   WARN  cargo test (sync): $(sync_sibling) absent — hosted-fake conformance and floor check skipped (set KALEM_SYNC_DIR or KALEM_SYNC_REQUIRE_FAKE=1 for strict mode)"
    fi
    step "cargo test (sync)" cargo_test_sync
  fi

  if [ "$p1_e2e" = 1 ]; then
    if [ "$tree_changed" = 1 ]; then
      unset 'ran[playwright e2e]'
      rm -f "$p1_e2e_meta"
      remote_e2e_clear_partial
      skip "playwright e2e" "the tree changed earlier in this run"
    else
      local rc=75 dt=0 fb_t0=$SECONDS fell_back=0 io0="" io1="" stalled=""
      if [ -f "$p1_e2e_meta" ]; then
        read -r rc dt <"$p1_e2e_meta"
        rm -f "$p1_e2e_meta"
      fi
      if [ "$rc" = 75 ] || { [ "$rc" = 0 ] && { [ ! -s "$logs/remote-e2e-fingerprint.txt" ] || [ ! -s "$logs/e2e-shadow.json" ] || { { [ "${mode:-}" != "commit" ] || [ "${historical:-0}" = "1" ] || [ "${KALEM_E2E_FULL:-}" = "1" ]; } && grep -Eq '"filtered"[[:space:]]*:[[:space:]]*true' "$logs/e2e-shadow.json"; }; }; }; then
        fell_back=1
        io0=$(io_full) || io0=""
      fi
      remote_e2e_finalize_or_fallback "$p1_e2e_runner" "$rc" playwright_e2e_local "$e2e_tree_hash" "$env0" "$e2e_local_key" "${p1_e2e_scope[@]}" >>"$p1_e2e_log" 2>&1 9>&-; rc=$?
      dt=$((dt + SECONDS - fb_t0))
      check_tree "playwright e2e"
      if [ -s "$logs/.e2e-key-override" ] && [ "$tree_changed" = 0 ]; then
        stepkey0["playwright e2e"]=$(cat "$logs/.e2e-key-override")
      fi
      names+=("playwright e2e") times+=("${dt}s") origins+=("")
      printf '== %-28s ' "playwright e2e"
      if [ "$rc" = 0 ]; then
        ledger_add "playwright e2e" PASS "$dt" "$(files_id "playwright e2e")" "$p1_e2e_reason"
        results+=(PASS)
        if [ "$fell_back" = 1 ]; then
          echo "PASS (${dt}s; fell back to local)"
        else
          echo "PASS (${dt}s; pool 1 remote, waited ${p1_wait_dt}s)"
        fi
      else
        ledger_add "playwright e2e" FAIL "$dt" - "$p1_e2e_reason"
        results+=(FAIL); failed=1; echo "FAIL (${dt}s; pool 1, waited ${p1_wait_dt}s)  log: $p1_e2e_log"
        tail -n 25 "$p1_e2e_log" | sed 's/^/   | /'
      fi
      if [ "$fell_back" = 1 ]; then
        io1=$(io_full) || io1=""
        if [ -n "$io0" ] && [ -n "$io1" ]; then
          stalled=$(awk -v a="$io0" -v b="$io1" 'BEGIN { printf "%.1f", (b - a) / 1000000 }')
          printf '   io:   full %s -> %s (the disk stood still %ss during local fallback; load %s)\n' "$io0" "$io1" "$stalled" "$(cut -d' ' -f1-3 /proc/loadavg)" | tee -a "$p1_e2e_log"
        fi
      fi
      [ -z "$tree_msg" ] || { echo "$tree_msg"; tree_msg=""; }
    fi
  elif [ -n "${e2e_bg_pid:-}" ]; then
    e2e_bg_join
  else
    step "playwright e2e" playwright_e2e
  fi
  keep_playwright_e2e_artifacts || true

  if [ "$builds" = 1 ]; then
    echo "builds: $builds_why"
    if [ "$p1_win" = 1 ]; then
      if [ "$tree_changed" = 1 ]; then
        unset 'ran[build-win]'
        rm -f "$p1_win_meta"
        remote_build_clear build-win >/dev/null 2>&1 || true
        skip "build-win" "the tree changed earlier in this run"
      else
        local rc=75 dt=0 fb_t0=$SECONDS
        if [ -f "$p1_win_meta" ]; then
          read -r rc dt <"$p1_win_meta"
          rm -f "$p1_win_meta"
        fi
        remote_build_finalize_or_fallback "build-win" "${build_local_key["build-win"]}" "$rc" \
          bash -c 'scripts/build-win.sh --flavour both && scripts/build-stub-win.sh' >>"$p1_win_log" 2>&1 9>&-; rc=$?
        dt=$((dt + SECONDS - fb_t0))
        check_tree "build-win"
        if [ -s "$logs/.remote-build-key-build-win" ] && [ "$tree_changed" = 0 ]; then
          stepkey0["build-win"]=$(cat "$logs/.remote-build-key-build-win")
        fi
        remote_build_sync_live_fp
        names+=("build-win") times+=("${dt}s") origins+=("")
        printf '== %-28s ' "build-win"
        if [ "$rc" = 0 ]; then
          ledger_add "build-win" PASS "$dt" "$(files_id "build-win")" "$p1_win_reason"
          results+=(PASS); echo "PASS (${dt}s; pool 1)"
        else
          ledger_add "build-win" FAIL "$dt" - "$p1_win_reason"
          results+=(FAIL); failed=1; echo "FAIL (${dt}s; pool 1)  log: $p1_win_log"
          tail -n 25 "$p1_win_log" | sed 's/^/   | /'
        fi
        [ -z "$tree_msg" ] || { echo "$tree_msg"; tree_msg=""; }
      fi
    else
      step "build-win" remote_build_dispatch "build-win" "${build_local_key["build-win"]}" \
        bash -c 'scripts/build-win.sh --flavour both && scripts/build-stub-win.sh'
    fi
    step "exe + setup exist" exe_and_setup
    step "no-AI gate"        bun scripts/check-noai.ts
  else
    for s in "build-win" "exe + setup exist" "no-AI gate"; do skip "$s" "$builds_why"; done
  fi

  skip "playwright e2e review" "release only"
  skip "playwright perf" "release only"
  for s in "build-linux" "no-AI gate (Linux)" "build-arch" "no-AI gate (Arch)" "xbuild-spike" "staging build order"; do skip "$s" "release only"; done
  remote_session_end
}
run_post_window_a

# ---- summary ----
# A step that is green now but went red before on these same inputs and environment is a flake:
# say so, with the count, so a retry-until-green can't pass for a clean run (SKILL.md: a step
# that flakes twice on one tree gets fixed or reported, not retried a third time).
flaky=() worst=0
echo
echo "check-m1 summary ($mode)$([ "$full" = 1 ] && echo ' (--full)')"
for i in "${!names[@]}"; do
  note=""
  [ "${results[$i]}" = REUSED ] && note="inputs unchanged since ${origins[$i]}"
  if [ "${results[$i]}" = PASS ] || [ "${results[$i]}" = REUSED ]; then
    n=$(fails_on_key "${names[$i]}")
    if [ "$n" -gt 0 ]; then
      note="${note:+$note; }failed ${n}x on these inputs before"; flaky+=("${names[$i]} ${n}x")
      [ "$n" -le "$worst" ] || worst=$n
    fi
  fi
  if [ "${names[$i]}" = "cargo test (sync)" ] && [[ "${sync_step_suffix0:-}" == no-sibling-* ]] && { [ "${results[$i]}" = PASS ] || [ "${results[$i]}" = REUSED ]; }; then
    note="${note:+$note; }hosted-fake skipped, no kalem-sync"
  fi
  [ -n "$note" ] && note="  ($note)"
  printf '  %-6s  %-28s %s%s\n' "${results[$i]}" "${names[$i]}" "${times[$i]}" "$note"
done
echo "logs:   $logs"
echo "load:   $load0 (at start) -> $(cut -d' ' -f1-3 /proc/loadavg) (now)"
echo "ledger: $history"
if [ "$tree_changed" = 1 ]; then
  echo "RESULT: FAIL (tree changed during the run: the results certify neither tree, and none of them can be reused)"
  echo "  finish the edits, then run the gate once on the finished tree"
elif [ "$failed" = 0 ]; then
  extra=""
  [ "$reused" = 0 ] || extra="$reused of ${#names[@]} steps reused with unchanged inputs"
  if [ "$fast" = 0 ] && [[ "${sync_step_suffix0:-}" == no-sibling-* ]]; then
    extra="${extra:+$extra; }cargo test (sync): hosted-fake conformance skipped, no kalem-sync"
  fi
  if [ "${#flaky[@]}" -gt 0 ]; then
    extra="${extra:+$extra; }flaky on these inputs: $(IFS=,; echo "${flaky[*]}" | sed 's/,/, /g')"
  fi
  echo "RESULT: PASS${extra:+ ($extra)}"
  if [ "$release" = 1 ]; then
    ran_count=0 skipped=()
    for i in "${!names[@]}"; do
      [ "${results[$i]}" = PASS ] && ran_count=$((ran_count + 1))
      [[ "${results[$i]}" =~ ^(SKIP|WARN)$ ]] && skipped+=("${names[$i]}")
    done
    if [ "${#skipped[@]}" = 0 ]; then
      echo "  release: $ran_count ran, $reused reused, 0 skipped: every step either ran on this tree or was reused with byte-identical inputs"
    else
      echo "  release: $ran_count ran, $reused reused, ${#skipped[@]} skipped: $(IFS=,; echo "${skipped[*]}" | sed 's/,/, /g') (SKIP and WARN do not certify a step: see their logs)"
    fi
  fi
  [ "$worst" -lt 2 ] || echo "  a step that failed twice on one tree is a flaky test: fix it or report it (kalem-verify SKILL.md)"
else
  echo "RESULT: FAIL (logs in $logs)"
  echo "  a flake (nothing edited): re-run the same command: every PASS whose inputs are unchanged is reused, only the red steps (and what they depend on) re-run."
  echo "  after a fix: check it with that step alone first (SKILL.md), then run the gate once."
fi
exit "$failed"
