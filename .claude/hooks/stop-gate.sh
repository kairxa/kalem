#!/bin/bash
set -uo pipefail
source "$HOME/.cargo/env" 2>/dev/null || true

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
stamp="$here/.last-green"
MAX_BLOCKS=${KALEM_STOP_MAX_BLOCKS:-3}
cd "$root" || exit 0

read -r active session < <(python3 -c '
import json, re, sys
try:
    d = json.load(sys.stdin)
except Exception:
    d = {}
sid = re.sub(r"[^A-Za-z0-9_-]", "", str(d.get("session_id") or "nosession"))[:64] or "nosession"
print(str(d.get("stop_hook_active", False)).lower(), sid)
' 2>/dev/null)
blocks_file="$here/.stop-blocks-${session:-nosession}"

fingerprint() {
  if git rev-parse --git-dir >/dev/null 2>&1; then
    git ls-files -c -o --exclude-standard -z
  else
    find src src-tauri/src e2e scripts .claude -type f -print0 2>/dev/null
  fi | grep -zv -e '^\.claude/hooks/\.last-green$' -e '^\.claude/hooks/\.stop-blocks-' -e '^src/lib/ipc/types/' \
     | LC_ALL=C sort -zu \
     | while IFS= read -r -d '' f; do
         if [ -e "$f" ]; then stat -c '%n %Y' -- "$f"; else echo "$f missing"; fi
       done | sha256sum | cut -d' ' -f1
}

before=$(fingerprint)
if [ -f "$stamp" ] && [ "$(cat "$stamp")" = "$before" ]; then
  rm -f "$blocks_file"
  exit 0
fi

out=$(scripts/gate.sh --fast 2>&1)
rc=$?
if [ $rc = 75 ]; then
  echo "stop-gate: another check-m1 run holds the lock; not blocking. Rerun when it is done." >&2
  exit 0
fi
if [ $rc = 0 ]; then
  echo "$before" >"$stamp"
  rm -f "$blocks_file"
  exit 0
fi

summary() {
  echo "stop-gate: gates are RED, fix them before finishing."
  sed -n '/^check-m1 summary/,$p' <<<"$out"
  echo
  echo "First failure:"
  grep -m1 -A25 ' FAIL (' <<<"$out"
}

blocks=$(cat "$blocks_file" 2>/dev/null || echo 0)
if [ "$active" = "true" ] && [ "$blocks" -ge "$MAX_BLOCKS" ]; then
  # Don't loop forever, but don't hide it either.
  { echo "stop-gate: still RED after $blocks blocks this session; letting you stop."; summary; } | head -60 >&2
  exit 0
fi
echo $((blocks + 1)) >"$blocks_file"
summary | head -60 >&2
exit 2
