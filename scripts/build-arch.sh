#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
[ "$(uname -s)" = Linux ] || { echo "build-arch.sh runs on Linux (this is $(uname -s))" >&2; exit 2; }
[ "$(uname -m)" = x86_64 ] || { echo "build-arch.sh builds x86_64 only (this is $(uname -m))" >&2; exit 2; }
command -v makepkg >/dev/null || { echo "build-arch.sh requires makepkg (run on Arch Linux / Omarchy)" >&2; exit 2; }
command -v bsdtar >/dev/null || { echo "build-arch.sh requires bsdtar (libarchive)" >&2; exit 2; }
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

unset CARGO_TARGET_DIR
out=src-tauri/target/release
version=$(sed -n 's/^  "version": "\(.*\)",$/\1/p' src-tauri/tauri.conf.json)
pkgver=$(bun scripts/arch-version.ts)
[ -d node_modules ] || bun install --frozen-lockfile
[ -x scripts/disk-guard.sh ] && scripts/disk-guard.sh

triple=$(rustc -vV | sed -n 's/^host: //p')
ACTIVE_SCRATCH=""
cleanup() {
  if [ -n "${ACTIVE_SCRATCH:-}" ]; then
    rm -rf "$ACTIVE_SCRATCH"
    ACTIVE_SCRATCH=""
  fi
}
trap cleanup EXIT

mcp() {
  mkdir -p src-tauri/binaries
  (cd src-tauri && cargo build --release --no-default-features --features ai --bin kalem-mcp)
  cp "$out/kalem-mcp" "src-tauri/binaries/kalem-mcp-$triple"
}

build() {
  local f=$1 dest=src-tauri/target/flavours-arch/$1 args=()
  if [ "$f" = ai ]; then
    mcp
    args=(--config src-tauri/tauri.ai.conf.json --config src-tauri/tauri.ai.linux.conf.json)
    bun tauri build --no-bundle "${args[@]}"
  else
    env -u KALEM_AI bun tauri build --no-bundle
  fi

  local name=kalem
  [ "$f" = ai ] && name=kalem-ai
  local tmp_base=/tmp
  [ -w "$tmp_base" ] || tmp_base="${TMPDIR:-/tmp}"
  ACTIVE_SCRATCH=$(mktemp -d "$tmp_base/kalem-arch-pkg.XXXXXX")
  local scratch="$ACTIVE_SCRATCH"

  mkdir -p "$scratch/prebuilt/icons" "$scratch/pkg" "$scratch/out" "$scratch/build"
  cp "$out/kalem" "$scratch/prebuilt/kalem"
  if [ "$f" = ai ]; then
    cp "src-tauri/binaries/kalem-mcp-$triple" "$scratch/prebuilt/kalem-mcp"
  fi
  cp packaging/arch/kalem.desktop "$scratch/prebuilt/kalem.desktop"
  cp LICENSE "$scratch/prebuilt/LICENSE"
  cp src-tauri/icons/32x32.png \
    src-tauri/icons/64x64.png \
    src-tauri/icons/128x128.png \
    src-tauri/icons/128x128@2x.png \
    src-tauri/icons/icon.png \
    src-tauri/icons/source.svg \
    "$scratch/prebuilt/icons/"
  cp packaging/arch/PKGBUILD "$scratch/pkg/PKGBUILD"

  local packager="${KALEM_ARCH_PACKAGER:-Kalem Contributors <https://github.com/kairxa/kalem>}"
  cat >"$scratch/makepkg.conf" <<EOF
CARCH="x86_64"
CHOST="x86_64-pc-linux-gnu"
BUILDENV=(!distcc !color !ccache !check !sign)
OPTIONS=(!strip !docs !libtool !staticlibs emptydirs !zipman !purge !debug !lto)
COMPRESSZST=(zstd -c -T0 -)
PKGEXT='.pkg.tar.zst'
SRCEXT='.src.tar.gz'
PACMAN="true"
PACKAGER='${packager//\'/\'\"\'\"\'}'
EOF

  (
    cd "$scratch/pkg"
    env \
      -u PACKAGER -u PKGEXT -u SRCEXT -u CARCH -u GPGKEY \
      -u SRCDEST -u SRCPKGDEST -u LOGDEST -u BUILDTOOL -u BUILDTOOLVER \
      KALEM_FLAVOUR="$f" \
      KALEM_PREBUILT_DIR="$scratch/prebuilt" \
      PACKAGER="$packager" \
      PKGDEST="$scratch/out" \
      BUILDDIR="$scratch/build" \
      PKGEXT='.pkg.tar.zst' \
      SRCEXT='.src.tar.gz' \
      CARCH='x86_64' \
      makepkg --config "$scratch/makepkg.conf" --nosign --nodeps --force --clean --noconfirm
  )

  local built="$scratch/out/${name}-${pkgver}-1-x86_64.pkg.tar.zst"
  [ -f "$built" ] || { echo "expected Arch package missing: $built" >&2; exit 1; }
  local buildinfo pkginfo
  buildinfo=$(bsdtar -xOf "$built" -- .BUILDINFO)
  pkginfo=$(bsdtar -xOf "$built" -- .PKGINFO)
  if grep -q '^installed = ' <<<"$buildinfo"; then
    echo "refusing Arch package with workstation installed-package inventory in .BUILDINFO" >&2
    exit 1
  fi
  if ! grep -Fxq "packager = $packager" <<<"$pkginfo" || ! grep -Fxq "packager = $packager" <<<"$buildinfo"; then
    echo "refusing Arch package with unexpected packager metadata" >&2
    exit 1
  fi

  local pkg_name="${name}_${version}_x86_64.pkg.tar.zst"
  mkdir -p "$dest"
  rm -rf "${dest:?}"/*
  cp "$out/kalem" "$dest/kalem"
  [ "$f" = ai ] && cp "src-tauri/binaries/kalem-mcp-$triple" "$dest/kalem-mcp"
  cp "$built" "$dest/$pkg_name"

  rm -rf "$scratch"
  ACTIVE_SCRATCH=""

  if [ "$f" = ai ]; then
    bun scripts/build-receipt.ts write --dest "$dest" --kind "arch-ai" --version "$version" \
      kalem kalem-mcp "$pkg_name"
  else
    bun scripts/build-receipt.ts write --dest "$dest" --kind "arch-plain" --version "$version" \
      kalem "$pkg_name"
  fi
  ls -l "$dest"
}

if [ "$flavour" = both ]; then
  build ai
  build plain
else
  build "$flavour"
fi
echo "done: src-tauri/target/flavours-arch/ (check: bun scripts/check-noai.ts --arch)"
