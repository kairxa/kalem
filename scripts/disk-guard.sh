#!/bin/bash
set -uo pipefail
cd "$(dirname "$0")/.."
min_free=${KALEM_MIN_FREE_GB:-25}
wsl_mnt=${KALEM_DISK_GUARD_WSL_MNT:-/mnt/c}
proc_version=${KALEM_DISK_GUARD_PROC_VERSION:-/proc/version}
gb() {
  local out
  if ! out=$(df -Pk "$1" 2>/dev/null); then
    return 1
  fi
  awk 'NR==2 && $4 ~ /^[0-9]+$/ { printf "%d\n", int($4 / 1048576) }' <<<"$out"
}

total_gb() {
  local out
  if ! out=$(df -Pk "$1" 2>/dev/null); then
    return 1
  fi
  awk 'NR==2 && $2 ~ /^[0-9]+$/ { printf "%d\n", int($2 / 1048576) }' <<<"$out"
}

nearest_existing_path() {
  local p=$1
  while [ -n "$p" ] && [ ! -e "$p" ]; do
    local parent=${p%/*}
    if [ "$parent" = "$p" ]; then
      p=.
      break
    fi
    p=${parent:-/}
  done
  printf '%s\n' "${p:-/}"
}

is_native_linux() {
  [ "$(uname -s)" = Linux ] || return 1
  [ ! -d "$wsl_mnt" ] || return 1
  if [ -r "$proc_version" ] && grep -qiE 'microsoft|wsl' "$proc_version" 2>/dev/null; then
    return 1
  fi
  return 0
}

default_max_target_gb() {
  local probe=$1 cap
  if is_native_linux; then
    if ! cap=$(total_gb "$probe") || [[ ! "$cap" =~ ^[0-9]+$ ]]; then
      return 1
    fi
    if [ "$cap" -ge 200 ]; then
      printf '150\n'
      return 0
    fi
  fi
  printf '45\n'
}

check_free() {
  local mount free bad=0 extra=${1:-}
  local -a mounts=(/ "$wsl_mnt")
  if [ -n "$extra" ] && [ "$extra" != "/" ] && [ "$extra" != "$wsl_mnt" ]; then
    mounts+=("$extra")
  fi
  for mount in "${mounts[@]}"; do
    [ -d "$mount" ] || [ -e "$mount" ] || continue
    free=$(gb "$mount" || true)
    if [[ ! "$free" =~ ^[0-9]+$ ]]; then
      echo "disk-guard: could not measure free space on $mount" >&2
      bad=1
    elif [ "$free" -lt "$min_free" ]; then
      echo "disk-guard: only ${free} GB free on $mount (need ${min_free})" >&2
      bad=1
    fi
  done
  return "$bad"
}

target_low_free() {
  local free
  free=$(gb "$target_probe" || true)
  [[ "$free" =~ ^[0-9]+$ ]] && [ "$free" -lt "$min_free" ]
}

ok=1
if ! [ "$min_free" -eq "$min_free" ] 2>/dev/null; then
  echo "disk-guard: invalid KALEM_MIN_FREE_GB: $min_free" >&2
  exit 1
fi

if [[ ${1:-} == --android ]]; then
  check_free "" || ok=0
  label=${KALEM_ANDROID_LABEL:-kalem-android}
  explicit_root=${KALEM_ANDROID_ROOT:-}
  root=$explicit_root
  if [ -z "$root" ]; then
    root=$(findmnt -rn -o TARGET -S "LABEL=$label" 2>/dev/null | awk '{print $1; exit}')
  fi
  if [ -z "$root" ]; then
    root=$(findmnt --fstab -rn -o TARGET -S "LABEL=$label" 2>/dev/null | awk '{print $1; exit}')
  fi
  if [ -n "$root" ]; then
    if command -v timeout >/dev/null 2>&1; then
      timeout 5 stat -- "$root/." >/dev/null 2>&1
    else
      stat -- "$root/." >/dev/null 2>&1
    fi
    source=$(findmnt -n -o SOURCE,FSTYPE --mountpoint "$root" 2>/dev/null | awk '$2 == "ext4" { print $1; exit }')
  else
    source=""
  fi
  mounted_volume=0
  if [ -n "$root" ] && [ -n "$source" ] && [ "$(lsblk -no LABEL -- "$source" 2>/dev/null)" = "$label" ]; then
    mounted_volume=1
  fi
  native_dir=0
  if [ "$mounted_volume" -eq 0 ] && [ -n "$explicit_root" ] && [ -d "$root" ]; then
    fstab_target=$(findmnt --fstab -rn -o TARGET -S "LABEL=$label" 2>/dev/null | awk 'NR==1 { print $1 }')
    root_real=$(realpath -- "$root" 2>/dev/null || printf '%s' "$root")
    fstab_real=$([ -n "$fstab_target" ] && { realpath -- "$fstab_target" 2>/dev/null || printf '%s' "$fstab_target"; } || true)
    if [ -z "$fstab_real" ] || [ "$root_real" != "$fstab_real" ]; then
      fstype=$(findmnt -n -o FSTYPE --target "$root" 2>/dev/null | awk 'NR==1 { print $1 }')
      case "$fstype" in
        ext4|btrfs|xfs|f2fs|zfs) native_dir=1 ;;
      esac
    fi
  fi
  if [ "$mounted_volume" -eq 0 ] && [ "$native_dir" -eq 0 ]; then
    echo "disk-guard: the Android disk is not mounted${root:+ at $root} (mount the labelled ext4 volume or set KALEM_ANDROID_ROOT to a native Linux directory)" >&2
    exit 1
  fi
  free=$(gb "$root" || true)
  if [ -z "$free" ] || [ "$free" -lt "${KALEM_ANDROID_MIN_FREE_GB:-10}" ]; then
    echo "disk-guard: only ${free:-?} GB free on the Android disk (need ${KALEM_ANDROID_MIN_FREE_GB:-10})" >&2
    ok=0
  fi
  exit "$((1 - ok))"
fi

if [[ ${1:-} == --space-only ]]; then
  target=${KALEM_TARGET_DIR:-src-tauri/target}
  [[ "$target" != -* ]] || target=./$target
  target_probe=$(nearest_existing_path "$target")
  check_free "$target_probe" || ok=0
  exit "$((1 - ok))"
fi

KEEP=(flavours flavours-linux flavours-arch flavours-mac compile-fixtures release-out update-test)
target=${KALEM_TARGET_DIR:-src-tauri/target}
[[ "$target" != -* ]] || target=./$target
target_probe=$(nearest_existing_path "$target")
if [ -n "${KALEM_MAX_TARGET_GB+x}" ] && [ -n "$KALEM_MAX_TARGET_GB" ]; then
  max_target=$KALEM_MAX_TARGET_GB
elif ! max_target=$(default_max_target_gb "$target_probe"); then
  echo "disk-guard: could not measure filesystem capacity on $target_probe" >&2
  ok=0
  max_target=unknown
fi

measure_target() {
  if [ "$(uname -s)" = Darwin ]; then
    local kb
    if ! kb=$(du -sk -- "$target/." | awk '{ print $1 }') || [[ ! "$kb" =~ ^[0-9]+$ ]]; then
      echo "disk-guard: could not measure $target" >&2
      target_gb=unknown
      ok=0
      return 1
    fi
    target_gb=$(( (kb + 1048575) / 1048576 ))
    return 0
  fi
  if ! target_gb=$(du -s --block-size=1G --null -- "$target/." | cut -zf1 | tr -d '\0') ||
    [[ ! "$target_gb" =~ ^[0-9]+$ ]]; then
    echo "disk-guard: could not measure $target" >&2
    target_gb=unknown
    ok=0
    return 1
  fi
}

over_cap() { [ "$target_gb" != unknown ] && [ "$target_gb" -gt "$max_target" ]; }
needs_trim() { over_cap || target_low_free; }

is_profile_dir() {
  local dir=$1
  [[ -d "$dir" && ! -L "$dir" ]] || return 1
  [[ -d "$dir/.fingerprint" || -d "$dir/deps" || -d "$dir/build" || -d "$dir/incremental" ]]
}

is_triple_container() {
  local dir=$1 child
  [[ -d "$dir" && ! -L "$dir" ]] || return 1
  ! is_profile_dir "$dir" || return 1
  for child in "$dir"/*; do
    if is_profile_dir "$child"; then
      return 0
    fi
  done
  return 1
}

cache_entries() {
  local entry k
  entries=()
  for entry in "$target"/*; do
    for k in "${KEEP[@]}"; do [[ ${entry##*/} = "$k" ]] && continue 2; done
    entries+=("$entry")
  done
}

evict_entries() {
  local entry child
  evictable=()
  for entry in ${entries[@]+"${entries[@]}"}; do
    if is_triple_container "$entry"; then
      for child in "$entry"/*; do
        evictable+=("$child")
      done
    else
      evictable+=("$entry")
    fi
  done
}

remove_cache() {
  local step=$1 entry=$2 name parent
  [[ -e "$entry" || -L "$entry" ]] || return 0
  if rm -rf -- "$entry"; then
    if [[ "$step" == lru ]]; then
      parent=${entry%/*}
      if [[ "$parent" != "$target" ]]; then
        rmdir -- "$parent" 2>/dev/null || true
      fi
    fi
    printf -v name '%q' "${entry#"$target"/}"
    removed+=("$step:$name")
  else
    return 1
  fi
}

cache_order() {
  local entry fingerprints stamp tier is_darwin=0
  local -x LC_ALL=C
  [ "$(uname -s)" = Darwin ] && is_darwin=1
  for entry in ${evictable[@]+"${evictable[@]}"}; do
    if [[ "${entry##*/}" == debug ]]; then
      tier=1
    else
      tier=0
    fi
    stamp=
    if [[ -d "$entry" && ! -L "$entry" ]]; then
      stamp=$(for fingerprints in "$entry"/.fingerprint "$entry"/*/.fingerprint; do
        if [[ -d "$fingerprints" ]]; then
          if (( is_darwin )); then
            find "$fingerprints" -type f -exec stat -f '%m' {} + 2>/dev/null
          else
            find "$fingerprints" -type f -printf '%T@\n'
          fi
        fi
      done | sort -n | tail -1)
    fi
    if [[ -z "$stamp" ]]; then
      if (( is_darwin )); then
        stamp=$(stat -f '%m' "$entry" 2>/dev/null) || continue
      else
        stamp=$(find "$entry" -maxdepth 0 -printf '%T@' 2>/dev/null) || continue
      fi
    fi
    printf '%d\t%s\t%s\0' "$tier" "$stamp" "$entry"
  done | sort -z -t $'\t' -k1,1n -k2,2n
}

log_trim() (
  log="$HOME/.cache/kalem-check-m1/disk-guard.tsv"
  mkdir -p -- "${log%/*}" || exit 1
  utc=$(date -u +'%Y-%m-%dT%H:%M:%SZ') || exit 1
  rustc_version=$(rustc --version 2>/dev/null) || rustc_version=unavailable
  cargo_version=$(cargo --version 2>/dev/null) || cargo_version=unavailable
  if command -v flock >/dev/null 2>&1; then
    exec 9>>"$log" || exit 1
    flock -x 9 || exit 1
  else
    lock="${log}.lock"
    tries=0
    while ! mkdir -- "$lock" 2>/dev/null; do
      tries=$((tries + 1))
      [ "$tries" -lt 50 ] || exit 1
      sleep 0.05
    done
    trap 'rmdir -- "$lock" 2>/dev/null || true' EXIT
    exec 9>>"$log" || exit 1
  fi
  if [[ ! -s "$log" ]]; then
    printf 'utc\tbefore_gb\tremoved\tafter_gb\trustc\tcargo\n' >&9 || exit 1
  fi
  printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$utc" "$before_gb" "${removed[*]}" "$target_gb" "$rustc_version" "$cargo_version" >&9
)

if [ "$ok" -eq 0 ]; then
  :
elif ! [ "$max_target" -eq "$max_target" ] 2>/dev/null; then
  echo "disk-guard: invalid KALEM_MAX_TARGET_GB: $max_target" >&2
  ok=0
elif ! gb "$target_probe" >/dev/null; then
  echo "disk-guard: could not measure free space on $target_probe" >&2
  ok=0
elif [[ -e "$target" || -L "$target" ]] && measure_target && needs_trim; then
  before_gb=$target_gb
  if over_cap; then
    echo "disk-guard: $target is ${before_gb} GB; cleaning the build cache (it rebuilds; kept: ${KEEP[*]})" >&2
  else
    echo "disk-guard: low disk space; cleaning the build cache in $target (${before_gb} GB; kept: ${KEEP[*]})" >&2
  fi
  shopt -s dotglob nullglob
  removed=()
  cache_entries
  if (( ${#entries[@]} )); then
    attempted=0
    while IFS= read -r -d '' entry; do
      attempted=1
      remove_cache incremental "$entry" || true
    done < <(find "${entries[@]}" -type d -name incremental -prune -print0)
    (( ! attempted )) || measure_target
  fi

  if needs_trim; then
    cache_entries
    evict_entries
    while IFS= read -r -d '' record; do
      entry=${record#*$'\t'}
      entry=${entry#*$'\t'}
      remove_cache lru "$entry" || true
      measure_target
      needs_trim || break
    done < <(cache_order)
  fi

  if needs_trim; then
    cache_entries
    for entry in ${entries[@]+"${entries[@]}"}; do
      remove_cache fallback "$entry" || ok=0
    done
    measure_target
  fi
  if over_cap; then
    echo "disk-guard: $target is still ${target_gb} GB after trimming (limit ${max_target} GB)" >&2
    ok=0
  fi
  if (( ${#removed[@]} )) && ! log_trim; then
    echo "disk-guard: could not append to $HOME/.cache/kalem-check-m1/disk-guard.tsv" >&2
    ok=0
  fi
fi

check_free "$target_probe" || ok=0

if [ $ok -eq 0 ]; then
  echo "disk-guard: free space before building: cargo clean in src-tauri and crates/*, rm -rf test-results /tmp/kalem-*" >&2
  exit 1
fi
echo "disk-guard: ok"
