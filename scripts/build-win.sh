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

seed_nsis() {
  local cache=${XDG_CACHE_HOME:-$HOME/.cache}
  local tools=$cache/tauri/NSIS keep=$cache/kalem-build/nsis
  local dll=Plugins/x86-unicode/additional/nsis_tauri_utils.dll
  local exe_sha=6d45d4e8ccf18fe1fdac9164058f356102a2ecf2
  local dll_sha=75197fee3c6a814fe035788d1c34ead39349b860
  local zip_sha=db14f8af2ea346b786c6ae19343f61aaf5e09b8e
  local base=https://github.com/tauri-apps
  _sha1() { sha1sum "$1" 2>/dev/null | cut -d' ' -f1 || true; }
  if [ "$(_sha1 "$tools/NSIS.exe")" = "$exe_sha" ] && [ "$(_sha1 "$tools/$dll")" = "$dll_sha" ]; then
    return 0
  fi
  mkdir -p "$keep"
  if [ "$(_sha1 "$keep/NSIS.exe")" != "$exe_sha" ]; then
    curl -fsSL --retry 3 -o "$keep/nsis.zip" "$base/binary-releases/releases/download/nsis-3.13/nsis-3.13.zip"
    [ "$(_sha1 "$keep/nsis.zip")" = "$zip_sha" ] || { echo "build-win: nsis-3.13.zip has the wrong hash" >&2; exit 1; }
    unzip -p "$keep/nsis.zip" nsis-3.13/NSIS.exe > "$keep/NSIS.exe"
    rm -f "$keep/nsis.zip"
    [ "$(_sha1 "$keep/NSIS.exe")" = "$exe_sha" ] || { echo "build-win: NSIS.exe has the wrong hash" >&2; exit 1; }
  fi
  if [ "$(_sha1 "$keep/nsis_tauri_utils.dll")" != "$dll_sha" ]; then
    curl -fsSL --retry 3 -o "$keep/nsis_tauri_utils.dll" \
      "$base/nsis-tauri-utils/releases/download/nsis_tauri_utils-v0.5.3/nsis_tauri_utils.dll"
    [ "$(_sha1 "$keep/nsis_tauri_utils.dll")" = "$dll_sha" ] || { echo "build-win: nsis_tauri_utils.dll has the wrong hash" >&2; exit 1; }
  fi
  mkdir -p "$tools/${dll%/*}"
  cp "$keep/NSIS.exe" "$tools/NSIS.exe"
  cp "$keep/nsis_tauri_utils.dll" "$tools/$dll"
}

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

seed_nsis
if [ "$flavour" = both ]; then
  build ai
  build plain
else
  build "$flavour"
fi
ls -l "$out/kalem.exe" "$out"/bundle/nsis/*-setup.exe
