#!/bin/bash
set -euo pipefail
source "$HOME/.cargo/env"
cd "$(dirname "$0")/../.."
repo=$PWD

setup_only=0 launch=0 flavour=plain pass=()
args=("$@")
for ((i = 0; i < ${#args[@]}; i++)); do
  arg=${args[$i]}
  case "$arg" in
    --setup-only) setup_only=1 ;;
    --launch) launch=1 ;;
    --flavour) i=$((i + 1)); flavour=${args[$i]:-} ;;
    --flavour=*) flavour=${arg#--flavour=} ;;
    --probe|--keep|--no-close) pass+=("$arg") ;;
    *) echo "unknown argument: $arg" >&2; exit 2 ;;
  esac
done

node_dir="/mnt/c/Program Files/nodejs"
node_exe="$node_dir/node.exe"
npm_cli='C:\Program Files\nodejs\node_modules\npm\bin\npm-cli.js'
[ -x "$node_exe" ] || { echo "Windows node.exe not found at $node_exe" >&2; exit 1; }

winuser=$(cmd.exe /c 'echo %USERNAME%' < /dev/null 2>/dev/null | tr -d '\r')
runner=/mnt/c/Users/$winuser/kalem-dev/e2e-runner
mkdir -p "$runner"
cp e2e/real/package.json e2e/real/smoke.mjs e2e/real/startup.js "$runner/"

want=$(python3 -c 'import json;print(json.load(open("e2e/real/package.json"))["dependencies"]["playwright-core"])')
have=$(python3 -c 'import json,sys
try: print(json.load(open(sys.argv[1]))["version"])
except Exception: print("")' "$runner/node_modules/playwright-core/package.json")
if [ "$have" != "$want" ]; then
  echo "installing playwright-core $want into C:\\Users\\$winuser\\kalem-dev\\e2e-runner"
  (cd "$runner" && "$node_exe" "$npm_cli" install --no-audit --no-fund --loglevel=error < /dev/null)
fi
echo "runner ready: playwright-core $want"
[ "$setup_only" = 0 ] || exit 0
case "$flavour" in plain|ai) ;; *) echo "--flavour must be plain or ai" >&2; exit 2 ;; esac
[ "$flavour" = plain ] || pass+=("--flavour=ai")

for f in src-tauri/target/flavours/plain/kalem.exe src-tauri/target/flavours/ai/kalem.exe "/mnt/c/Users/$winuser/kalem-dev/kalem.exe"; do
  if [ -f "$f" ] && grep -aq 'ink.kalem.updatetest' "$f"; then
    echo "$f is an update-test build (ink.kalem.updatetest): rebuild with scripts/build-win.sh" >&2
    exit 1
  fi
done
[ "$launch" = 0 ] || KALEM_CHECKPOINT_IDLE_SECS=${KALEM_CHECKPOINT_IDLE_SECS:-3} scripts/run-win.sh release --flavour "$flavour" --cdp

wintemp=$(wslpath "$(cmd.exe /c 'echo %TEMP%' < /dev/null 2>/dev/null | tr -d '\r')" 2>/dev/null || true)
if [ -n "$wintemp" ] && [ -d "$wintemp" ]; then
  find "$wintemp" -maxdepth 1 -type d \( -name 'kalem-smoke-*' -o -name 'kalem-smoke-sync-*' \) -mmin +1440 -print0 2>/dev/null |
    while IFS= read -r -d '' d; do echo "pruning an old smoke project: $d"; rm -rf "$d"; done
fi
repos="/mnt/c/Users/$winuser/AppData/Local/ink.kalem/profiles/dev/repos"
if [ -d "$repos" ]; then
  for store in "$repos"/*.git; do
    [ -d "$store" ] || continue
    wt=$(sed -n 's/^[[:space:]]*worktree = //p' "$store/config" 2>/dev/null | head -1 | sed 's/^"//; s/"$//; s/\\\\/\\/g')
    case "$wt" in *kalem-smoke*) ;; *) continue ;; esac
    wsl_wt=$(wslpath "$wt" 2>/dev/null || true)
    if [ -n "$wsl_wt" ] && [ ! -e "$wsl_wt" ]; then
      echo "pruning an orphaned smoke history store: $store (project: $wt)"
      rm -rf "$store"
    fi
  done
fi

fixtures="$runner/fixtures"
rm -rf "$fixtures"
mkdir -p "$fixtures/images" "$fixtures/import"
cp e2e/fixtures/images/lanterns-1600x900.png "$fixtures/images/"
cp src-tauri/tests/fixtures/contract/import.json "$fixtures/import.json"
mkdir -p "$fixtures/research"
cp e2e/fixtures/research/shiomi-map-1200x800.png e2e/fixtures/research/ferry-timetable-1989.pdf "$fixtures/research/"
if [ -d src-tauri/tests/fixtures/webclip ]; then
  cp -r src-tauri/tests/fixtures/webclip "$fixtures/webclip"
else
  echo "WARNING: src-tauri/tests/fixtures/webclip is missing: the smoke's web clip step will FAIL" >&2
fi
mkdir -p "$fixtures/themes"
cp src/lib/themes/builtin/*.json "$fixtures/themes/"
for d in scriv-mac scriv-win md-folder; do
  if [ -d "src-tauri/tests/fixtures/import/$d" ]; then
    cp -r "src-tauri/tests/fixtures/import/$d" "$fixtures/import/$d"
  else
    echo "WARNING: src-tauri/tests/fixtures/import/$d is missing: the smoke's import step will FAIL" >&2
  fi
done
export KALEM_SMOKE_FIXTURES=$(wslpath -w "$fixtures")

port=${KALEM_CDP_PORT:-9222}
export KALEM_CDP_PORT=$port
export KALEM_SMOKE_FLAVOURS=$(wslpath -w "$repo/src-tauri/target/flavours")
export WSLENV="${WSLENV:+$WSLENV:}KALEM_CDP_PORT:KALEM_SMOKE_FIXTURES:KALEM_SMOKE_FLAVOURS"
rc=0
rm -rf "$runner/out" "$repo/test-results/real-smoke"
steps_log=$(mktemp)
set +e
(cd "$runner" && "$node_exe" smoke.mjs "${pass[@]}" < /dev/null) 2>&1 | tee "$steps_log"
rc=${PIPESTATUS[0]}
set -e
steps=$(sed -n 's/^STEPS: //p' "$steps_log" | tail -1 | tr -d '\r')
rm -f "$steps_log"

mkdir -p "$repo/test-results/real-smoke"
if [ -d "$runner/out" ]; then
  cp -r "$runner/out/." "$repo/test-results/real-smoke/"
  echo "artifacts: test-results/real-smoke/ ($(ls "$runner/out" | tr '\n' ' '))"
fi

epubcheck=none
epub_win=$(python3 -c 'import json,sys
try: print(json.load(open(sys.argv[1])).get("epub") or "")
except Exception: print("")' "$runner/out/report.json" 2>/dev/null || true)
if [ -n "$epub_win" ]; then
  epub=$(wslpath -u "$epub_win" 2>/dev/null || true)
  if [ -f "$epub" ]; then
    echo "epubcheck on the smoke's EPUB: $epub_win"
    ec=0
    scripts/epubcheck.sh "$epub" || ec=$?
    case "$ec" in
      0) echo "epubcheck: PASS (the smoke's EPUB)"; epubcheck=PASS ;;
      3) echo "epubcheck: SKIP (the smoke's EPUB was not checked; see the reason above)"; epubcheck=SKIP ;;
      *) echo "epubcheck: FAIL (exit $ec) on the smoke's EPUB" >&2; epubcheck=FAIL; rc=1 ;;
    esac
    rm -rf "$(dirname "$epub")"
  else
    echo "epubcheck: FAIL: the smoke's EPUB $epub_win is not readable from WSL" >&2
    epubcheck=FAIL
    rc=1
  fi
elif [ "$flavour" = ai ]; then
  epubcheck=n/a
elif [ "$rc" = 0 ] && [ ${#pass[@]} -eq 0 -o "${pass[*]}" != "--probe" ]; then
  echo "epubcheck: FAIL: report.json names no EPUB (the M6a step did not run)" >&2
  epubcheck=FAIL
  rc=1
fi
fl="$repo/src-tauri/target/flavours"
dev_exe=/mnt/c/Users/$winuser/kalem-dev/kalem.exe
[ -f "$dev_exe" ] && echo "size: dev copy kalem.exe ($flavour) $(stat -c %s "$dev_exe") B"
sizes=$(python3 - "$fl" "$repo" <<'PY'
import glob, json, os, sys
fl, repo = sys.argv[1], sys.argv[2]
def size(pattern):
    hits = sorted(glob.glob(pattern))
    return os.path.getsize(hits[0]) if hits else None
sizes = {
    "plain_exe": size(fl + "/plain/kalem.exe") or size(repo + "/src-tauri/target/x86_64-pc-windows-msvc/release/kalem.exe"),
    "plain_setup": size(fl + "/plain/kalem_*_x64-setup.exe") or size(repo + "/src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis/*-setup.exe"),
    "ai_exe": size(fl + "/ai/kalem.exe"),
    "ai_setup": size(fl + "/ai/kalem-ai_*_x64-setup.exe"),
    "kalem_mcp_exe": size(fl + "/ai/kalem-mcp.exe"),
}
print(json.dumps(sizes))
PY
)
echo "sizes: $sizes"
if [ -f "$runner/out/report.json" ]; then
  python3 - "$runner/out/report.json" "$repo/test-results/real-smoke/report.json" "$sizes" <<'PY'
import json, sys
src, dst, sizes = sys.argv[1], sys.argv[2], json.loads(sys.argv[3])
r = json.load(open(src))
r["sizes"] = sizes
for p in {src, dst}:
    try:
        json.dump(r, open(p, "w"), indent=2)
    except OSError:
        pass
PY
fi
if [ -n "$steps" ]; then
  echo
  echo "RESULT: $([ "$rc" = 0 ] && echo PASS || echo FAIL)  (steps: $steps; epubcheck: $epubcheck)"
fi
exit $rc
