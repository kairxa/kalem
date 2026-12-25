#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
[ "$(uname -s)" = Linux ] || { echo "build-linux.sh runs on Linux (this is $(uname -s))" >&2; exit 2; }
[ -f "$HOME/.cargo/env" ] && source "$HOME/.cargo/env"

flavour=plain
while [ $# -gt 0 ]; do
  case "$1" in
    --flavour) flavour=${2:-}; shift 2 ;;
    --flavour=*) flavour=${1#--flavour=}; shift ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done
case "$flavour" in plain|ai|both) ;; *) echo "--flavour must be plain, ai or both" >&2; exit 2 ;; esac
[ "$(uname -m)" = x86_64 ] || { echo "build-linux.sh builds x86_64 only (this is $(uname -m))" >&2; exit 2; }
if [ "${KALEM_ALLOW_NON_DEBIAN_DEB:-0}" != 1 ]; then
  os_id=""
  os_like=""
  if [ -r /etc/os-release ]; then
    os_id=$(sed -n 's/^ID=//p' /etc/os-release | head -n 1 | tr -d "\"'\r")
    os_like=$(sed -n 's/^ID_LIKE=//p' /etc/os-release | head -n 1 | tr -d "\"'\r")
  fi
  case " $os_id $os_like " in
    *" debian "*|*" ubuntu "*) ;;
    *)
      echo "build-linux.sh builds .deb packages for Ubuntu 24.04+ / Debian 13+ and refuses to run on '${os_id:-unknown}' (glibc mismatch)." >&2
      echo "Use scripts/build-arch.sh on Arch/Omarchy, build .deb on an Ubuntu/Debian host or remote build runner, or set KALEM_ALLOW_NON_DEBIAN_DEB=1 to override." >&2
      exit 2
      ;;
  esac
fi

out=src-tauri/target/release
version=$(sed -n 's/^  "version": "\(.*\)",$/\1/p' src-tauri/tauri.conf.json)
[ -d node_modules ] || bun install
[ -x scripts/disk-guard.sh ] && scripts/disk-guard.sh

triple=$(rustc -vV | sed -n 's/^host: //p')

mcp() {
  mkdir -p src-tauri/binaries
  (cd src-tauri && cargo build --release --no-default-features --features ai --bin kalem-mcp)
  cp "$out/kalem-mcp" "src-tauri/binaries/kalem-mcp-$triple"
}

build() {
  local f=$1 dest=src-tauri/target/flavours-linux/$1 args=()
  if [ "$f" = ai ]; then
    mcp
    args=(--config src-tauri/tauri.ai.conf.json --config src-tauri/tauri.ai.linux.conf.json)
  fi
  rm -f "$out"/bundle/deb/*.deb
  bun tauri build "${args[@]}"
  mkdir -p "$dest"
  rm -rf "${dest:?}"/*
  local name=kalem; [ "$f" = ai ] && name=kalem-ai
  cp "$out/kalem" "$dest/kalem"
  [ "$f" = ai ] && cp "src-tauri/binaries/kalem-mcp-$triple" "$dest/kalem-mcp"
  cp "$out"/bundle/deb/*.deb "$dest/${name}_${version}_amd64.deb"
  if [ "$f" = ai ]; then
    bun scripts/build-receipt.ts write --dest "$dest" --kind "linux-ai" --version "$version" \
      kalem kalem-mcp "${name}_${version}_amd64.deb"
  else
    bun scripts/build-receipt.ts write --dest "$dest" --kind "linux-plain" --version "$version" \
      kalem "${name}_${version}_amd64.deb"
  fi
  ls -l "$dest"
}

if [ "$flavour" = both ]; then
  build ai
  build plain
else
  build "$flavour"
fi
echo "done: src-tauri/target/flavours-linux/ (check: bun scripts/check-noai.ts --linux)"
