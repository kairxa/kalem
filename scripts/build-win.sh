#!/bin/bash
set -euo pipefail
source "$HOME/.cargo/env"
cd "$(dirname "$0")/.."
export XWIN_CACHE_DIR="${XWIN_CACHE_DIR:-$HOME/.cache/xwin}"

flavour=plain
dest_root=src-tauri/target/flavours
version_override=
overlays=()
ai_overlays=()
while [ $# -gt 0 ]; do
  case "$1" in
    --flavour) flavour=${2:-}; shift 2 ;;
    --flavour=*) flavour=${1#--flavour=}; shift ;;
    --dest) dest_root=$2; shift 2 ;;
    --version) version_override=$2; shift 2 ;;
    --config) overlays+=("$2"); shift 2 ;;
    --ai-config) ai_overlays+=("$2"); shift 2 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done
case "$flavour" in plain|ai|both) ;; *) echo "--flavour must be plain, ai or both" >&2; exit 2 ;; esac

out=src-tauri/target/x86_64-pc-windows-msvc/release
version=$(sed -n 's/^  "version": "\(.*\)",$/\1/p' src-tauri/tauri.conf.json)
[ -z "$version_override" ] || version=$version_override

build() {
  local f=$1 dest=$dest_root/$1 args=() o
  [ "$f" = ai ] && args=(--config src-tauri/tauri.ai.conf.json)
  for o in "${overlays[@]}"; do args+=(--config "$o"); done
  if [ "$f" = ai ]; then for o in "${ai_overlays[@]}"; do args+=(--config "$o"); done; fi
  [ -z "$version_override" ] || args+=(--config "{\"version\":\"$version_override\"}")
  rm -f "$out"/bundle/nsis/*-setup.exe
  bun tauri build --runner cargo-xwin --target x86_64-pc-windows-msvc "${args[@]}"
  mkdir -p "$dest"
  rm -f "$dest"/*
  cp "$out/kalem.exe" "$dest/kalem.exe"
  local name=kalem; [ "$f" = ai ] && name=kalem-ai
  cp "$out"/bundle/nsis/*-setup.exe "$dest/${name}_${version}_x64-setup.exe"
  if [ "$f" = ai ]; then
    cp "$out/kalem-mcp.exe" "$dest/kalem-mcp.exe"
    bun scripts/build-receipt.ts write --dest "$dest" --kind "win-ai" --version "$version" \
      kalem.exe kalem-mcp.exe "${name}_${version}_x64-setup.exe"
  else
    bun scripts/build-receipt.ts write --dest "$dest" --kind "win-plain" --version "$version" \
      kalem.exe "${name}_${version}_x64-setup.exe"
  fi
  ls -l "$dest"
}

if [ "$flavour" = both ]; then
  build ai
  build plain
else
  build "$flavour"
fi
ls -l "$out/kalem.exe" "$out"/bundle/nsis/*-setup.exe
