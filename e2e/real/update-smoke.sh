#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../.."
repo=$(pwd)

flavour=both
skip_build=0
real_key=0
while [ $# -gt 0 ]; do
  case "$1" in
    --flavour) flavour=$2; shift 2 ;;
    --skip-build) skip_build=1; shift ;;
    --real-key) real_key=1; shift ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done
case "$flavour" in plain|ai|both) ;; *) echo "--flavour must be plain, ai or both" >&2; exit 2 ;; esac

V1=0.0.1-updatetest.1
V2=0.0.1-updatetest.2
base=src-tauri/target/update-test
key_args=(--test-key)
[ "$real_key" = 0 ] || key_args=(--key "$HOME/.config/kalem/updater.key")

scripts/disk-guard.sh
if [ "$skip_build" = 0 ]; then
  rm -rf "$base"
  for v in "$V1" "$V2"; do
    bun scripts/release.ts --version "$v" "${key_args[@]}" --overlay test --out "$base/out"
    mkdir -p "$base/exes/$v"
    cp "$base/build/plain/kalem.exe" "$base/exes/$v/plain-kalem.exe"
    cp "$base/build/ai/kalem.exe" "$base/exes/$v/ai-kalem.exe"
    cp "$base/build/ai/kalem-mcp.exe" "$base/exes/$v/ai-kalem-mcp.exe"
  done
fi

winuser=$(cmd.exe /c 'echo %USERNAME%' < /dev/null 2>/dev/null | tr -d '\r')
seven=${KALEM_7Z:-"/mnt/c/Program Files/7-Zip/7z.exe"}
[ -x "$seven" ] || { echo "7-Zip not found at $seven (set KALEM_7Z)" >&2; exit 2; }
wdir=/mnt/c/Users/$winuser/kalem-dev/update-test
rm -rf "$wdir"
mkdir -p "$wdir"
name() { if [ "$1" = ai ]; then echo "kalem-ai_$2_x64-setup.exe"; else echo "kalem_$2_x64-setup.exe"; fi; }
other() { if [ "$1" = ai ]; then echo plain; else echo ai; fi; }
for f in plain ai; do
  d="$wdir/$f"
  mkdir -p "$d"
  cp "$base/out/$V1/$(name "$f" "$V1")" "$d/"
  m=alpha.json; [ "$f" = ai ] && m=alpha-ai.json
  n2=$(name "$f" "$V2")
  x="$d/v2-extract"
  mkdir -p "$x"
  "$seven" e -y "$(wslpath -w "$base/out/$V2/$n2")" kalem.exe kalem-mcp.exe -o"$(wslpath -w "$x")" < /dev/null >/dev/null
  cp "$x/kalem.exe" "$d/v2-kalem.exe"
  [ "$f" = ai ] && cp "$x/kalem-mcp.exe" "$d/v2-kalem-mcp.exe"
  rm -rf "$x"
  mkdir -p "$d/serve-good/alpha/$V2"
  cp "$base/out/$V2/$m" "$d/serve-good/$m"
  cp "$base/out/$V2/$n2" "$d/serve-good/alpha/$V2/"
  cp -r "$d/serve-good" "$d/serve-tampered"
  python3 - "$d/serve-tampered/alpha/$V2/$n2" <<'EOF'
import sys
p = sys.argv[1]
b = bytearray(open(p, 'rb').read())
b[len(b) // 2] ^= 0x01
open(p, 'wb').write(bytes(b))
EOF
  o=$(other "$f"); om=alpha.json; [ "$o" = ai ] && om=alpha-ai.json
  on2=$(name "$o" "$V2")
  mkdir -p "$d/serve-cross/alpha/$V2"
  python3 - "$base/out/$V2/$om" "$d/serve-cross/$m" <<'EOF'
import sys
src, dst = sys.argv[1], sys.argv[2]
open(dst, 'w').write(open(src).read())
EOF
  cp "$base/out/$V2/$on2" "$d/serve-cross/alpha/$V2/"
done

runner=/mnt/c/Users/$winuser/kalem-dev/e2e-runner
e2e/real/run-smoke.sh --setup-only >/dev/null
cp e2e/real/update-smoke.mjs e2e/real/update-server.mjs "$runner/"
node_exe=$(command -v node.exe || echo "/mnt/c/Program Files/nodejs/node.exe")
rc=0
for f in plain ai; do
  [ "$flavour" = both ] || [ "$flavour" = "$f" ] || continue
  echo "== update smoke: $f"
  (cd "$runner" && "$node_exe" update-smoke.mjs --dir "$(wslpath -w "$wdir")" --flavour "$f" --out out-update < /dev/null) || rc=1
done
mkdir -p "$repo/test-results/real-smoke"
[ -d "$runner/out-update" ] && cp -r "$runner/out-update/." "$repo/test-results/real-smoke/"
if [ "$real_key" = 1 ]; then
  find "$base" -type f \( -name '*.sig' -o -name '*-setup.exe' \) -exec shred -u {} + 2>/dev/null || true
fi
rm -rf "$wdir"
echo "RESULT: $([ $rc = 0 ] && echo PASS || echo FAIL) (update smoke, $flavour)"
exit $rc
