#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../.."

build=src-tauri/target/flavours/staging/linux
tauri_driver="${TAURI_DRIVER:-$HOME/.cargo/bin/tauri-driver}"
for tool in node dbus-run-session gnome-keyring-daemon gdbus WebKitWebDriver "$tauri_driver"; do
  command -v "$tool" >/dev/null || { echo "Missing $tool." >&2; exit 1; }
done
if [[ ! -x "$build/kalem" || ! -x "$build/run-staging.sh" ]]; then
  echo 'Run scripts/build-staging.sh linux first.' >&2
  exit 1
fi
scripts/build-staging.sh --verify-linux

workspace=$(mktemp -d /tmp/kalem-staging-linux.XXXXXXXX)
cat > "$workspace/session.conf" <<EOF_CONF
<busconfig>
  <type>session</type>
  <listen>unix:path=$workspace/bus</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*"/>
    <allow receive_sender="*"/>
    <allow own="*"/>
  </policy>
</busconfig>
EOF_CONF
exec dbus-run-session --config-file="$workspace/session.conf" -- \
  node e2e/real/staging-two-profile-linux.mjs "$workspace" "$PWD/$build/run-staging.sh" "$tauri_driver"
