#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
[ "$(uname -s)" = Darwin ] || { echo "build-mac.sh runs on macOS (this is $(uname -s))" >&2; exit 2; }
[ -f "$HOME/.cargo/env" ] && source "$HOME/.cargo/env"

flavour=plain
universal=0
while [ $# -gt 0 ]; do
  case "$1" in
    --flavour) flavour=${2:-}; shift 2 ;;
    --flavour=*) flavour=${1#--flavour=}; shift ;;
    --universal) universal=1; shift ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done
case "$flavour" in plain|ai|both) ;; *) echo "--flavour must be plain, ai or both" >&2; exit 2 ;; esac

for tool in bun cargo rustup; do command -v "$tool" >/dev/null || { echo "missing $tool: see docs/build/macos.md" >&2; exit 2; }; done
xcode-select -p >/dev/null 2>&1 || { echo "missing the Xcode command line tools: xcode-select --install" >&2; exit 2; }

if [ "$universal" = 1 ]; then
  target=universal-apple-darwin; arch=universal
  rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
  out=src-tauri/target/universal-apple-darwin/release
  target_args=(--target universal-apple-darwin)
else
  case "$(uname -m)" in arm64) arch=aarch64 ;; *) arch=x64 ;; esac
  out=src-tauri/target/release
  target_args=()
fi
version=$(sed -n 's/^  "version": "\(.*\)",$/\1/p' src-tauri/tauri.conf.json)
[ -d node_modules ] || bun install

mcp() {
  local triple
  mkdir -p src-tauri/binaries
  if [ "$universal" = 1 ]; then
    for t in aarch64-apple-darwin x86_64-apple-darwin; do
      (cd src-tauri && cargo build --release --no-default-features --features ai --bin kalem-mcp --target "$t")
    done
    lipo -create -output src-tauri/binaries/kalem-mcp-universal-apple-darwin \
      src-tauri/target/aarch64-apple-darwin/release/kalem-mcp src-tauri/target/x86_64-apple-darwin/release/kalem-mcp
  else
    triple=$(rustc -vV | sed -n 's/^host: //p')
    (cd src-tauri && cargo build --release --no-default-features --features ai --bin kalem-mcp)
    cp src-tauri/target/release/kalem-mcp "src-tauri/binaries/kalem-mcp-$triple"
  fi
}

build() {
  local f=$1 dest=src-tauri/target/flavours-mac/$1 args=()
  if [ "$f" = ai ]; then
    mcp
    args=(--config src-tauri/tauri.ai.conf.json --config src-tauri/tauri.ai.macos.conf.json)
  fi
  rm -rf "$out"/bundle/dmg/*.dmg "$out"/bundle/macos/*.app
  bun tauri build --bundles app ${target_args[@]+"${target_args[@]}"} ${args[@]+"${args[@]}"}
  mkdir -p "$dest"
  rm -rf "${dest:?}"/*
  local name=kalem; [ "$f" = ai ] && name=kalem-ai
  local dmg="$dest/${name}_${version}_${arch}.dmg"
  (
    stage=$(mktemp -d "${TMPDIR:-/tmp}/kalem-dmg.XXXXXX")
    trap 'rm -rf "$stage"' EXIT
    ditto "$out/bundle/macos/Kalem.app" "$stage/Kalem.app"
    codesign --verify --deep --strict "$stage/Kalem.app"
    ln -s /Applications "$stage/Applications"
    hdiutil create -volname "Kalem" -srcfolder "$stage" -ov -format UDZO "$dmg" >/dev/null
  )
  (cd "$out/bundle/macos" && ditto -c -k --keepParent Kalem.app "$OLDPWD/$dest/${name}_${version}_${arch}.app.zip")
  ls -l "$dest"
}

if [ "$flavour" = both ]; then
  build ai
  build plain
else
  build "$flavour"
fi
echo "done: open src-tauri/target/flavours-mac/ (first launch: right-click › Open, or System Settings › Privacy & Security › Open Anyway)"
