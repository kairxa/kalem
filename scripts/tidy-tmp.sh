#!/usr/bin/env bash
set -uo pipefail

apply=0
case "${1:-}" in
  --apply) apply=1 ;;
  --self-test) ;;
  '') ;;
  *) echo "usage: scripts/tidy-tmp.sh [--apply] | --self-test" >&2; exit 2 ;;
esac

tmp=${KALEM_TIDY_TMP:-/tmp}
now=${KALEM_TIDY_NOW:-$(date +%s)}
state=${KALEM_CHECK_STATE:-${KALEM_CHECK_LOGS:-${XDG_CACHE_HOME:-$HOME/.cache}/kalem-check-m1}}
me=$(id -u)

candidates() {
  local out=$1 dir run age keep link
  : >"$out"
  for dir in "$state" "$tmp/kalem-check-m1"; do
    [ -d "$dir/runs" ] || continue
    keep=$(for link in "$dir"/latest*; do [ -L "$link" ] && readlink -f "$link"; done | sort -u)
    for run in "$dir"/runs/*/; do
      run=${run%/}
      [ -d "$run" ] && [ ! -L "$run" ] || continue
      age=$((now - $(stat -c %Y "$run")))
      [ "$age" -gt $((14 * 86400)) ] || continue
      grep -qxF -- "$(readlink -f "$run")" <<<"$keep" && continue
      printf '%s\n' "$run" >>"$out"
    done
  done
  # test temp folders holding a Kalem project, older than an hour, ours
  for dir in "$tmp"/.tmp*/; do
    dir=${dir%/}
    [ -d "$dir" ] && [ ! -L "$dir" ] || continue
    [ "$(stat -c %u "$dir")" = "$me" ] || continue
    age=$((now - $(stat -c %Y "$dir")))
    [ "$age" -gt 3600 ] || continue
    if find "$dir" -maxdepth 4 \( -name .kalem -type d -o -name kalem.yaml -type f \) -print -quit 2>/dev/null | grep -q .; then
      printf '%s\n' "$dir" >>"$out"
    fi
  done
  # muse scratch older than 7 days
  for dir in "$tmp"/kalem-scratch/*/; do
    dir=${dir%/}
    [ -d "$dir" ] && [ ! -L "$dir" ] || continue
    age=$((now - $(stat -c %Y "$dir")))
    [ "$age" -gt $((7 * 86400)) ] && printf '%s\n' "$dir" >>"$out"
  done
}

self_test() {
  local root fails=0 list t
  root=$(mktemp -d) || exit 1
  trap 'rm -rf "$root"' RETURN
  t=$((20 * 86400 + 1000000000)) # "now"; ages below are relative to it
  old() { touch -d "@$((t - $1))" "$2"; }
  mkdir -p "$root/tmp" "$root/state/runs"
  # gate runs: an old one (goes), a new one (stays), an old one a latest link points at (stays)
  mkdir -p "$root/state/runs/old" "$root/state/runs/new" "$root/state/runs/old-latest"
  printf 'row\n' >"$root/state/history.tsv"
  ln -s "$root/state/runs/old-latest" "$root/state/latest-commit"
  old $((15 * 86400)) "$root/state/runs/old"; old 3600 "$root/state/runs/new"; old $((30 * 86400)) "$root/state/runs/old-latest"
  # the old /tmp state folder: one old run (goes); its ledger stays
  mkdir -p "$root/tmp/kalem-check-m1/runs/legacy"; printf 'row\n' >"$root/tmp/kalem-check-m1/history.tsv"
  old $((20 * 86400)) "$root/tmp/kalem-check-m1/runs/legacy"
  # temp folders: a Kalem project (goes), a fresh one (stays), someone else's kind of folder (stays)
  mkdir -p "$root/tmp/.tmpKalem/en-id/.kalem/stats" "$root/tmp/.tmpFresh/p/.kalem" "$root/tmp/.tmpOther/x"
  printf 'title: x\n' >"$root/tmp/.tmpOther/x/notes.yaml"
  old 7200 "$root/tmp/.tmpKalem"; old 60 "$root/tmp/.tmpFresh"; old 7200 "$root/tmp/.tmpOther"
  # never looked at: another session's folder, even an old Kalem-looking one
  mkdir -p "$root/tmp/claude-1000/x/.kalem"; old $((30 * 86400)) "$root/tmp/claude-1000"
  # muse scratch: old (goes), recent (stays)
  mkdir -p "$root/tmp/kalem-scratch/job-old" "$root/tmp/kalem-scratch/job-new"
  old $((8 * 86400)) "$root/tmp/kalem-scratch/job-old"; old 86400 "$root/tmp/kalem-scratch/job-new"

  list=$(KALEM_TIDY_TMP="$root/tmp" KALEM_TIDY_NOW=$t KALEM_CHECK_STATE="$root/state" bash "$0" | sed -n 's/^would remove: //p' | sed "s#^$root/##" | sort)
  local want
  want=$(printf '%s\n' state/runs/old tmp/.tmpKalem tmp/kalem-check-m1/runs/legacy tmp/kalem-scratch/job-old | sort)
  if [ "$list" = "$want" ]; then echo "ok   dry run lists exactly the four leftovers"; else
    echo "FAIL dry run listed:"; printf '  %s\n' $list; echo "  wanted:"; printf '  %s\n' $want; fails=$((fails + 1)); fi
  [ -d "$root/state/runs/old" ] && [ -d "$root/tmp/.tmpKalem" ] && echo "ok   a dry run removes nothing" || { echo "FAIL a dry run removed something"; fails=$((fails + 1)); }

  KALEM_TIDY_TMP="$root/tmp" KALEM_TIDY_NOW=$t KALEM_CHECK_STATE="$root/state" bash "$0" --apply >/dev/null
  local gone=1 kept=1 p
  for p in state/runs/old tmp/.tmpKalem tmp/kalem-check-m1/runs/legacy tmp/kalem-scratch/job-old; do [ -e "$root/$p" ] && gone=0; done
  for p in state/history.tsv state/latest-commit state/runs/new state/runs/old-latest tmp/kalem-check-m1/history.tsv \
    tmp/.tmpFresh tmp/.tmpOther tmp/claude-1000/x/.kalem tmp/kalem-scratch/job-new; do [ -e "$root/$p" ] || { kept=0; echo "  lost: $p"; }; done
  [ "$gone" = 1 ] && echo "ok   --apply removed the four" || { echo "FAIL --apply left one of the four"; fails=$((fails + 1)); }
  [ "$kept" = 1 ] && echo "ok   --apply kept the ledger, the latest link and its run, fresh and foreign folders" || { echo "FAIL --apply removed something it must keep"; fails=$((fails + 1)); }
  [ "$fails" = 0 ] && echo "self-test: ok" || echo "self-test: $fails FAILED"
  return "$fails"
}

if [ "${1:-}" = --self-test ]; then self_test; exit $?; fi

list=$(mktemp) || exit 1
trap 'rm -f "$list"' EXIT
candidates "$list"
n=$(grep -c . "$list")
if [ "$n" = 0 ]; then echo "tidy-tmp: nothing to remove"; exit 0; fi
if [ "$apply" = 1 ]; then
  while IFS= read -r p; do rm -rf -- "$p" && echo "removed: $p"; done <"$list"
  echo "tidy-tmp: removed $n"
else
  sed 's/^/would remove: /' "$list"
  echo "tidy-tmp: $n to remove (dry run; --apply removes them)"
fi
