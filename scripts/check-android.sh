#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ $# != 1 || ! "$1" =~ ^(clippy|gradle|cargo-check|toolchain)$ ]]; then
    echo 'usage: scripts/check-android.sh {clippy|gradle|cargo-check|toolchain}' >&2
    exit 2
fi
source scripts/android-env.sh
[[ "$1" != toolchain ]] || exit 0

target=aarch64-linux-android
ndk_bin="$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
export ANDROID_NATIVE_API_LEVEL=30
export CC_aarch64_linux_android="$ndk_bin/${target}${ANDROID_NATIVE_API_LEVEL}-clang"
export CXX_aarch64_linux_android="$ndk_bin/${target}${ANDROID_NATIVE_API_LEVEL}-clang++"
export AR_aarch64_linux_android="$ndk_bin/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CC_aarch64_linux_android"
export TAURI_ANDROID_PROJECT_PATH="$PWD/$project"
export TAURI_ANDROID_PACKAGE_UNESCAPED=ink.kalem
export WRY_ANDROID_PACKAGE=ink.kalem
export WRY_ANDROID_LIBRARY=kalem_lib
export WRY_ANDROID_KOTLIN_FILES_OUT_DIR="$TAURI_ANDROID_PROJECT_PATH/app/src/main/java/ink/kalem/generated"
mkdir -p "$WRY_ANDROID_KOTLIN_FILES_OUT_DIR"

cargo_args=(--locked -p kalem -p kalem-core --lib --target "$target")
if [[ "$1" == clippy ]]; then
    cargo clippy "${cargo_args[@]}" -- -D warnings
    cargo clippy --locked -p kalem --lib --target "$target" --no-default-features -- -D warnings
    cargo clippy --locked -p kalem --lib --target "$target" --no-default-features --features sync -- -D warnings
    cargo clippy --locked -p kalem --lib --target "$target" --no-default-features --features publish -- -D warnings
    cargo clippy --locked -p kalem-core --lib --target "$target" --features sync -- -D warnings
    cargo clippy --locked -p kalem-net --lib --target "$target" -- -D warnings
    cargo clippy --locked -p kalem-sync-shell --lib --target "$target" -- -D warnings
    cargo clippy --locked -p kalem-publish -p kalem-publish-client --lib --target "$target" -- -D warnings
    exit
fi
cargo check "${cargo_args[@]}"
[[ "$1" == gradle ]] || exit 0

bun scripts/check-android-config.ts --gradle-only
gradle_dist="$GRADLE_USER_HOME/wrapper/dists/gradle-9.6.1-bin/4ticwg1pgcbps2hj28r8so764"
if [[ ! -f "$gradle_dist/gradle-9.6.1-bin.zip.ok" || ! -x "$gradle_dist/gradle-9.6.1/bin/gradle" ]]; then
    echo 'Android Gradle: the pinned 9.6.1 wrapper distribution is not cached' >&2
    exit 1
fi
python3 scripts/check-android-backup.py --self-test
(
    cd "$project"
    "$gradle_dist/gradle-9.6.1/bin/gradle" --offline --dependency-verification=strict -PkalemGate \
        :app:assembleUniversalDebug :app:testUniversalDebugUnitTest -x :app:rustBuildUniversalDebug
)
gate_app="$project/build/gate/app"
manifest="$gate_app/intermediates/merged_manifest/universalDebug/processUniversalDebugMainManifest/AndroidManifest.xml"
apk="$gate_app/outputs/apk/universal/debug/app-universal-debug.apk"
python3 scripts/check-android-backup.py "$manifest" "$apk" "$aapt2"
