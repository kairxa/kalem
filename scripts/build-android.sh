#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

variant=debug
build_flags=(--debug)
format=apk
while (( $# > 0 )); do
    case "$1" in
        --debug) variant=debug; build_flags=(--debug) ;;
        --release) variant=release; build_flags=() ;;
        --apk) format=apk ;;
        --aab) format=aab ;;
        *) echo "usage: scripts/build-android.sh [--debug | --release] [--apk | --aab]" >&2; exit 2 ;;
    esac
    shift
done

source scripts/android-env.sh
bun scripts/check-android-config.ts
version_code=$(bun scripts/android-version.ts)
link_output dist-android web
export KALEM_AI=0

bun tauri android build --ci "${build_flags[@]}" --target aarch64 "--$format"

check_native_so() {
    local archive=$1 expected_entry=$2
    local entries native so_tmp
    local staging_sync='sync-staging.''kalem.ink'
    local staging_pub='publish-api-staging.''kalem.ink'
    local staging_studio='studio-staging.''kalem.ink'
    local staging_connect='staging.''kalem.ink'
    local staging_marker='KALEM_SYNC_''STAGING_BUILD_V1'
    entries=$(unzip -Z1 "$archive")
    native=$(printf '%s\n' "$entries" | sed -n '/lib\/.*\.so$/p')
    if [[ "$native" != "$expected_entry" ]]; then
        printf 'build-android: unexpected native libraries in %s\n%s\n' "$archive" "$native" >&2
        return 1
    fi
    so_tmp=$(mktemp)
    trap 'rm -f "$so_tmp"' RETURN
    unzip -p "$archive" "$native" >"$so_tmp" || return 1
    LC_ALL=C grep -aFq 'kalem-sync-engine-linked-v1' "$so_tmp" || {
        printf 'build-android: Sync marker missing from %s\n' "$archive" >&2
        return 1
    }
    if LC_ALL=C grep -aFq "$staging_sync" "$so_tmp" \
        || LC_ALL=C grep -aFq "$staging_pub" "$so_tmp" \
        || LC_ALL=C grep -aFq "$staging_studio" "$so_tmp" \
        || LC_ALL=C grep -aFq "$staging_connect" "$so_tmp" \
        || LC_ALL=C grep -aFq "$staging_marker" "$so_tmp"; then
        printf 'build-android: staging URL/marker leaked into %s\n' "$archive" >&2
        return 1
    fi
    if LC_ALL=C grep -aFq 'KALEM_PUBLISH_CLIENT_V1' "$so_tmp" \
        || LC_ALL=C grep -aFq 'publish_create_site' "$so_tmp" \
        || LC_ALL=C grep -aFq 'publish_sign_in_sync' "$so_tmp"; then
        printf 'build-android: Publish symbols leaked into Android library in %s\n' "$archive" >&2
        return 1
    fi
}

variant_name=${variant^}
manifest="$outputs/gradle/app/intermediates/merged_manifest/universal$variant_name/processUniversal${variant_name}MainManifest/AndroidManifest.xml"

backup_flags=()
if [[ "$variant" == release ]]; then
    backup_flags+=(--release)
fi

if [[ "$format" == apk ]]; then
    artifact="$outputs/gradle/app/outputs/apk/universal/$variant/app-universal-$variant.apk"
    if [[ "$variant" == release ]]; then
        artifact="${artifact%.apk}-unsigned.apk"
    fi
    "$aapt2" dump badging "$artifact" | awk -v code="$version_code" '
        /^package:/ && index($0, "versionCode=\047" code "\047") { found = 1 }
        END { exit !found }
    ' || { echo "build-android: APK versionCode must be $version_code" >&2; exit 1; }
    check_native_so "$artifact" 'lib/arm64-v8a/libkalem_lib.so'
    python3 scripts/check-android-backup.py "${backup_flags[@]}" --version-code "$version_code" "$manifest" "$artifact" "$aapt2"
    printf '%s APK: %s\n' "$variant" "$artifact"
else
    artifact="$outputs/gradle/app/outputs/bundle/universal${variant_name}/app-universal-$variant.aab"
    check_native_so "$artifact" 'base/lib/arm64-v8a/libkalem_lib.so'
    python3 scripts/check-android-backup.py "${backup_flags[@]}" --aab --version-code "$version_code" "$manifest" "$artifact"
    printf '%s AAB: %s\n' "$variant" "$artifact"
fi
