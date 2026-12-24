#!/bin/bash
set -euo pipefail
source "$HOME/.cargo/env"
cd "$(dirname "$0")/.."
unset KALEM_AI TAURI_SIGNING_PRIVATE_KEY TAURI_SIGNING_PRIVATE_KEY_PASSWORD
export CARGO_TARGET_DIR="$PWD/src-tauri/target"
dest="$CARGO_TARGET_DIR/flavours/staging"
export XWIN_CACHE_DIR="${XWIN_CACHE_DIR:-$HOME/.cache/xwin}"
windows=(--runner cargo-xwin --target x86_64-pc-windows-msvc)
win_exe="$CARGO_TARGET_DIR/x86_64-pc-windows-msvc/release/kalem.exe"

write_windows_launchers() {
  local side win_secret_file
  win_secret_file=""
  if command -v wslpath >/dev/null 2>&1; then
    win_secret_file=$(wslpath -w "${KALEM_SYNC_STAGING_SECRET_FILE:-$HOME/.config/kalem-staging/staging-header}" 2>/dev/null || true)
  fi
  if [[ -n "$win_secret_file" && "$win_secret_file" =~ [\"\&\|\<\>\^%!$'\r'$'\n'] ]]; then
    echo "build-staging: refusing unsafe characters in KALEM_SYNC_STAGING_SECRET_FILE for .cmd launcher" >&2
    exit 1
  fi
  for side in a b; do
    {
      printf '@echo off\r\nsetlocal\r\nset "KALEM_PROFILE=staging-%s"\r\n' "$side"
      printf 'if not "%%~2"=="" set "KALEM_PROFILE=%%~2"\r\n'
      if [[ -n "$win_secret_file" ]]; then
        printf 'if not defined KALEM_SYNC_STAGING_SECRET_FILE set "KALEM_SYNC_STAGING_SECRET_FILE=%s"\r\n' "$win_secret_file"
      fi
      sed 's/$/\r/' <<'CMD'
set "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="
if not "%~1"=="" set "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-address=127.0.0.1 --remote-debugging-port=%~1 --disable-features=CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows --disable-renderer-backgrounding"
cd /d "%~dp0" || exit /b 1
start "" /wait "%~dp0kalem.exe"
CMD
    } > "$dest/windows/run-staging-$side.cmd"
  done
}

write_linux_launcher() {
  cat > "$dest/linux/run-staging.sh" <<'SH'
#!/bin/bash
set -euo pipefail
cd -- "$(dirname -- "$0")"
export KALEM_PROFILE="${KALEM_PROFILE:-staging-linux}"
export KALEM_SYNC_STAGING_SECRET_FILE="${KALEM_SYNC_STAGING_SECRET_FILE:-$HOME/.config/kalem-staging/staging-header}"
if [[ -n ${WSL_DISTRO_NAME:-} ]] || grep -qi microsoft /proc/version; then
  export WEBKIT_DISABLE_DMABUF_RENDERER=1 GDK_BACKEND=x11
fi
exec ./kalem
SH
  chmod +x "$dest/linux/run-staging.sh"
}

build() {
  local platform=$1 exe=$2
  shift 2
  mkdir -p "$dest/$platform"
  scripts/disk-guard.sh
  local start=$SECONDS
  KALEM_SYNC_STAGING=1 bun tauri build --no-bundle --features sync --config src-tauri/tauri.staging.conf.json "$@" -- --no-default-features
  cp "$exe" "$dest/$platform/"
  case "$platform" in
    windows) write_windows_launchers ;;
    linux) write_linux_launcher ;;
  esac
  echo "$platform staging: $((SECONDS - start)) s, $(stat -c %s "$exe") bytes"
}

build_android() {
  local variant=debug target=aarch64 rust_target=aarch64-linux-android abi=arm64-v8a
  local -a cargo_profile=()
  while (( $# > 0 )); do
    case "$1" in
      --debug) variant=debug; cargo_profile=() ;;
      --release) variant=release; cargo_profile=(--release) ;;
      --target)
        shift
        target="${1:-}"
        case "$target" in
          aarch64) rust_target=aarch64-linux-android; abi=arm64-v8a ;;
          x86_64) rust_target=x86_64-linux-android; abi=x86_64 ;;
          *) echo "build-staging android: unsupported --target '$target' (use aarch64 or x86_64)" >&2; exit 2 ;;
        esac
        ;;
      *) echo "usage: scripts/build-staging.sh android [--debug | --release] [--target aarch64|x86_64]" >&2; exit 2 ;;
    esac
    shift
  done
  local host_dest="$dest/android"
  mkdir -p "$host_dest"
  source scripts/android-env.sh
  bun scripts/check-android-config.ts
  link_output dist-android web
  export KALEM_AI=0
  local start=$SECONDS
  bun scripts/android-web-build.ts
  local ndk_bin="$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
  export ANDROID_NATIVE_API_LEVEL=30
  local triple_env="${rust_target//-/_}"
  local triple_upper="${triple_env^^}"
  export "CC_${triple_env}=$ndk_bin/${rust_target}${ANDROID_NATIVE_API_LEVEL}-clang"
  export "CXX_${triple_env}=$ndk_bin/${rust_target}${ANDROID_NATIVE_API_LEVEL}-clang++"
  export "AR_${triple_env}=$ndk_bin/llvm-ar"
  export "CARGO_TARGET_${triple_upper}_LINKER=$ndk_bin/${rust_target}${ANDROID_NATIVE_API_LEVEL}-clang"
  export TAURI_ANDROID_PROJECT_PATH="$PWD/$project"
  export TAURI_ANDROID_PACKAGE_UNESCAPED=ink.kalem
  export WRY_ANDROID_PACKAGE=ink.kalem
  export WRY_ANDROID_LIBRARY=kalem_lib
  export WRY_ANDROID_KOTLIN_FILES_OUT_DIR="$TAURI_ANDROID_PROJECT_PATH/app/src/main/java/ink/kalem/generated"
  mkdir -p "$WRY_ANDROID_KOTLIN_FILES_OUT_DIR"
  KALEM_SYNC_STAGING=1 \
    TAURI_CONFIG='{"identifier":"ink.kalem.staging","plugins":{"updater":null}}' \
    cargo build --locked -p kalem --lib --target "$rust_target" "${cargo_profile[@]}" --no-default-features --features sync,tauri/custom-protocol
  local so_src="$CARGO_TARGET_DIR/$rust_target/$variant/libkalem_lib.so"
  local jni_dir="$project/app/src/main/jniLibs/$abi"
  android_cleanup_jni="$jni_dir/libkalem_lib.so"
  android_cleanup_tmp=$(mktemp)
  trap 'rm -f "${android_cleanup_jni:-}" "${android_cleanup_tmp:-}"' EXIT
  mkdir -p "$jni_dir"
  rm -f "$android_cleanup_jni"
  cp "$so_src" "$android_cleanup_jni"
  local gradle_dist="$GRADLE_USER_HOME/wrapper/dists/gradle-9.6.1-bin/4ticwg1pgcbps2hj28r8so764"
  if [[ ! -f "$gradle_dist/gradle-9.6.1-bin.zip.ok" || ! -x "$gradle_dist/gradle-9.6.1/bin/gradle" ]]; then
    echo 'build-staging android: the pinned 9.6.1 wrapper distribution is not cached' >&2
    exit 1
  fi
  local variant_name=${variant^}
  (
    cd "$project"
    "$gradle_dist/gradle-9.6.1/bin/gradle" --offline --dependency-verification=strict \
      -PkalemStaging "-PabiList=$abi" \
      ":app:assembleUniversal${variant_name}" -x ":app:rustBuildUniversal${variant_name}"
  )
  local staging_app="$project/build/staging/app"
  local apk="$staging_app/outputs/apk/universal/$variant/app-universal-$variant.apk"
  if [[ "$variant" == release ]]; then
    apk="${apk%.apk}-unsigned.apk"
  fi
  local native
  native=$(unzip -Z1 "$apk" | sed -n '/^lib\/.*\.so$/p')
  if [[ "$native" != "lib/$abi/libkalem_lib.so" ]]; then
    printf 'build-staging android: unexpected native libraries in %s\n%s\n' "$apk" "$native" >&2
    exit 1
  fi
  unzip -p "$apk" "$native" > "$android_cleanup_tmp"
  rg -aqF 'https://sync-staging.kalem.ink' "$android_cleanup_tmp" &&
    rg -aqF 'kalem-sync-engine-linked-v1' "$android_cleanup_tmp" &&
    ! rg -aqF 'https://sync.kalem.ink' "$android_cleanup_tmp" || {
      echo 'build-staging android: APK must be a Sync staging build without production URL' >&2
      exit 1
    }
  local manifest="$staging_app/intermediates/merged_manifest/universal${variant_name}/processUniversal${variant_name}MainManifest/AndroidManifest.xml"
  local backup_flags=()
  if [[ "$variant" == release ]]; then
    backup_flags+=(--release)
  fi
  python3 scripts/check-android-backup.py "${backup_flags[@]}" "$manifest" "$apk" "$aapt2"
  local out_apk="$host_dest/kalem-staging-$abi-$variant.apk"
  cp "$apk" "$out_apk"
  rm -f "$android_cleanup_jni" "$android_cleanup_tmp"
  trap - EXIT
  echo "android staging ($abi, $variant): $((SECONDS - start)) s, $(stat -c %s "$out_apk") bytes -> $out_apk"
}

case "${1:-both}" in
  --verify-windows|--verify-linux)
    case "$1" in
      --verify-windows) exe="$dest/windows/kalem.exe" ;;
      --verify-linux) exe="$dest/linux/kalem" ;;
    esac
    rg -aqF 'https://sync-staging.kalem.ink' "$exe" &&
      ! rg -aqF 'https://sync.kalem.ink' "$exe" || {
        echo 'The executable must be the Sync staging build.' >&2
        exit 1
      }
    ;;
  windows) build windows "$win_exe" "${windows[@]}" ;;
  linux) build linux "$CARGO_TARGET_DIR/release/kalem" ;;
  android)
    shift
    build_android "$@"
    ;;
  both)
    build windows "$win_exe" "${windows[@]}"
    build linux "$CARGO_TARGET_DIR/release/kalem"
    ;;
  --order-test|--check-order)
    start=$SECONDS
    scripts/disk-guard.sh
    mkdir -p "$dest/order"
    order_dist="$dest/order-dist"
    mkdir -p "$order_dist"
    order_html='<!doctype html><title>kalem-staging-order</title>'
    if [ ! -f "$order_dist/index.html" ] || [ "$(cat "$order_dist/index.html")" != "$order_html" ]; then
      printf '%s\n' "$order_html" > "$order_dist/index.html"
    fi
    order_config=$(bun -e '
      import config from "./src-tauri/tauri.staging.conf.json";
      console.log(JSON.stringify({
        ...config,
        identifier: "ink.kalem.staging-order",
        build: { beforeBuildCommand: null, frontendDist: "target/flavours/staging/order-dist" },
      }));
    ')
    args=(--no-bundle --features sync --config "$order_config" "${windows[@]}" -- --no-default-features)
    staging_start=$SECONDS
    KALEM_SYNC_STAGING=1 bun tauri build "${args[@]}"
    cp "$win_exe" "$dest/order/kalem.exe"
    echo "windows staging control: $((SECONDS - staging_start)) s, $(stat -c %s "$win_exe") bytes"
    scripts/disk-guard.sh --space-only
    plain_start=$SECONDS
    env -u KALEM_SYNC_STAGING bun tauri build "${args[@]}"
    echo "windows plain control: $((SECONDS - plain_start)) s, $(stat -c %s "$win_exe") bytes"
    cp "$win_exe" "$dest/order/plain-control.exe"
    bun scripts/check-noai.ts --staging-order "$dest/order/plain-control.exe" "$dest/order/kalem.exe"
    version=$(sed -n 's/^  "version": "\(.*\)",$/\1/p' src-tauri/tauri.conf.json)
    bun scripts/build-receipt.ts write --dest "$dest/order" --kind "staging-order" --version "$version" \
      plain-control.exe kalem.exe
    echo "order test: $((SECONDS - start)) s total"
    ;;
  *) echo "usage: scripts/build-staging.sh [windows|linux|android|both|--order-test|--check-order|--verify-windows|--verify-linux]" >&2; exit 2 ;;
esac
