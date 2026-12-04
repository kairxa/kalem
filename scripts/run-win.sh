#!/bin/bash
set -euo pipefail
source "$HOME/.cargo/env"
cd "$(dirname "$0")/.."

profile=release flavour=plain start=0 cdp=0 port=9222 stop_only=0
while [ $# -gt 0 ]; do
  case "$1" in
    release|debug) profile=$1 ;;
    --start) start=1 ;;
    --cdp) start=1 cdp=1 ;;
    --port) port=$2; shift ;;
    --stop) stop_only=1 ;;
    --flavour) flavour=${2:-}; shift ;;
    --flavour=*) flavour=${1#--flavour=} ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
  shift
done

case "$flavour" in plain|ai) ;; *) echo "--flavour must be plain or ai" >&2; exit 2 ;; esac

winuser=$(cmd.exe /c 'echo %USERNAME%' 2>/dev/null | tr -d '\r')
[ -n "$winuser" ] || { echo "cannot read the Windows user name via cmd.exe" >&2; exit 1; }
dest=/mnt/c/Users/$winuser/kalem-dev
windest="C:\\Users\\$winuser\\kalem-dev"
node_exe="/mnt/c/Program Files/nodejs/node.exe"

stop_dev_copy() {
  powershell.exe -NoProfile -NonInteractive -Command \
    "Get-Process kalem -ErrorAction SilentlyContinue | Where-Object { \$_.Path -like '*\\kalem-dev\\kalem.exe' } | Stop-Process -Force; Start-Sleep -Milliseconds 300" \
    >/dev/null 2>&1 || true
}

others() {
  powershell.exe -NoProfile -NonInteractive -Command \
    "Get-Process kalem -ErrorAction SilentlyContinue | Where-Object { \$_.Path -notlike '*\\kalem-dev\\kalem.exe' } | ForEach-Object { \$_.Path }" \
    2>/dev/null | tr -d '\r' || true
}

if [ "$stop_only" = 1 ]; then
  stop_dev_copy
  echo "stopped $windest\\kalem.exe (if it was running)"
  exit 0
fi

exe=src-tauri/target/flavours/$flavour/kalem.exe
if [ ! -f "$exe" ] && [ "$flavour" = plain ]; then exe=src-tauri/target/x86_64-pc-windows-msvc/$profile/kalem.exe; fi
[ -f "$exe" ] || { echo "missing $exe (run scripts/build-win.sh --flavour $flavour first)" >&2; exit 1; }
if grep -aq 'ink.kalem.updatetest' "$exe"; then
  echo "$exe is an update-test build (ink.kalem.updatetest): rebuild with scripts/build-win.sh" >&2
  exit 1
fi

stop_dev_copy
mkdir -p "$dest"
cp "$exe" "$dest/"
echo "copied $exe -> $windest\\kalem.exe ($flavour flavour)"
if [ "$flavour" = ai ]; then
  mcp=src-tauri/target/flavours/ai/kalem-mcp.exe
  [ -f "$mcp" ] || { echo "missing $mcp (run scripts/build-win.sh --flavour ai first)" >&2; exit 1; }
  cp "$mcp" "$dest/"
  echo "copied $mcp -> $windest\\kalem-mcp.exe"
else
  if [ -e src-tauri/target/flavours/plain/kalem-mcp.exe ]; then
    echo "src-tauri/target/flavours/plain/kalem-mcp.exe exists: the plain build must not make kalem-mcp" >&2
    exit 1
  fi
  if [ -e "$dest/kalem-mcp.exe" ]; then
    rm -f "$dest/kalem-mcp.exe"
    echo "removed the AI flavour's kalem-mcp.exe left in $windest"
  fi
fi
[ "$start" = 1 ] || exit 0

other=$(others)
[ -z "$other" ] || echo "note: another Kalem is running ($other); the dev copy runs beside it (profile ${KALEM_PROFILE-dev})."

cd "$dest"
profile_name=${KALEM_PROFILE-dev}
if [ -n "$profile_name" ]; then
  export KALEM_PROFILE=$profile_name
  export WSLENV="${WSLENV:+$WSLENV:}KALEM_PROFILE"
fi
for knob in KALEM_CHECKPOINT_IDLE_SECS KALEM_CHECKPOINT_INTERVAL_SECS; do
  if [ -n "${!knob:-}" ]; then
    export WSLENV="${WSLENV:+$WSLENV:}$knob"
    echo "passing $knob=${!knob}"
  fi
done
if [ "$cdp" = 1 ]; then
  export WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--remote-debugging-port=$port --disable-features=CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows --disable-renderer-backgrounding"
  export WSLENV="${WSLENV:+$WSLENV:}WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"
fi
powershell.exe -NoProfile -NonInteractive -Command \
  "Start-Process -FilePath '$windest\\kalem.exe' -WorkingDirectory '$windest'" </dev/null
echo "started $windest\\kalem.exe"
[ "$cdp" = 1 ] || exit 0

probe="fetch('http://127.0.0.1:$port/json/version').then(r=>r.json()).then(j=>{console.log(j.Browser);process.exit(0)},()=>process.exit(1))"
for _ in $(seq 1 40); do
  if [ -x "$node_exe" ]; then
    if browser=$("$node_exe" -e "$probe" 2>/dev/null); then
      echo "CDP ready on 127.0.0.1:$port (Windows side): ${browser//$'\r'/}"
      exit 0
    fi
  elif powershell.exe -NoProfile -Command "try { Invoke-WebRequest -UseBasicParsing http://127.0.0.1:$port/json/version | Out-Null; exit 0 } catch { exit 1 }" >/dev/null 2>&1; then
    echo "CDP ready on 127.0.0.1:$port (Windows side)"
    exit 0
  fi
  sleep 0.5
done
alive=$(powershell.exe -NoProfile -NonInteractive -Command \
  "(Get-Process kalem -ErrorAction SilentlyContinue | Where-Object { \$_.Path -like '*\\kalem-dev\\kalem.exe' }).Count" 2>/dev/null | tr -d '\r' || true)
if [ "${alive:-0}" = 0 ]; then
  echo "CDP did not answer on 127.0.0.1:$port: $windest\\kalem.exe is not running (it exited at start)." >&2
else
  echo "CDP did not answer on 127.0.0.1:$port within 20 s though kalem.exe runs. Is the port taken, or is WebView2 ignoring WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS?" >&2
fi
exit 1
