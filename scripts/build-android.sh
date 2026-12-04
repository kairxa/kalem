#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

case "${1:---debug}" in
    --debug) variant=debug; build_flags=(--debug) ;;
    --release) variant=release; build_flags=() ;;
    *) echo "usage: scripts/build-android.sh [--debug | --release]" >&2; exit 2 ;;
esac
if (( $# > 1 )); then
    echo "usage: scripts/build-android.sh [--debug | --release]" >&2
    exit 2
fi

source scripts/android-env.sh
bun scripts/check-android-config.ts
version_code=$(bun scripts/android-version.ts)
link_output dist-android web
export KALEM_AI=0

bun tauri android build --ci "${build_flags[@]}" --target aarch64 --apk

apk="$outputs/gradle/app/outputs/apk/universal/$variant/app-universal-$variant.apk"
if [[ "$variant" == release ]]; then
    apk="${apk%.apk}-unsigned.apk"
fi
"$aapt2" dump badging "$apk" | awk -v code="$version_code" '
    /^package:/ && index($0, "versionCode=\047" code "\047") { found = 1 }
    END { exit !found }
' || { echo "build-android: APK versionCode must be $version_code" >&2; exit 1; }
entries=$(unzip -Z1 "$apk")
native=$(printf '%s\n' "$entries" | sed -n '/^lib\/.*\.so$/p')
if [[ "$native" != 'lib/arm64-v8a/libkalem_lib.so' ]]; then
    printf 'build-android: unexpected native libraries in %s\n%s\n' "$apk" "$native" >&2
    exit 1
fi
set +e
unzip -p "$apk" "$native" | LC_ALL=C grep -aF 'kalem-sync-engine-linked-v1' >/dev/null
scan_status=("${PIPESTATUS[@]}")
set -e
if [[ "${scan_status[0]}" != 0 || "${scan_status[1]}" != 1 ]]; then
    printf 'build-android: Sync marker found or APK scan failed in %s\n' "$apk" >&2
    exit 1
fi
variant_name=${variant^}
manifest="$outputs/gradle/app/intermediates/merged_manifest/universal$variant_name/processUniversal${variant_name}MainManifest/AndroidManifest.xml"
python3 scripts/check-android-backup.py "$manifest" "$apk" "$aapt2"
printf '%s APK: %s\n' "$variant" "$apk"
