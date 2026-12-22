label=${KALEM_ANDROID_LABEL:-kalem-android}
android_root=${KALEM_ANDROID_ROOT:-}
if [[ -z "$android_root" ]]; then
    android_root=$(findmnt -rn -o TARGET -S "LABEL=$label" 2>/dev/null | awk '{print $1; exit}' || true)
fi
if [[ -z "$android_root" ]]; then
    android_root=$(findmnt --fstab -rn -o TARGET -S "LABEL=$label" 2>/dev/null | awk '{print $1; exit}' || true)
fi
if [[ -z "$android_root" ]]; then
    printf 'android-env: set KALEM_ANDROID_ROOT or mount an ext4 volume labelled %s\n' "$label" >&2
    exit 1
fi
if [[ -n "${KALEM_ANDROID_ROOT:-}" ]]; then
    KALEM_ANDROID_ROOT="$android_root" KALEM_ANDROID_LABEL="$label" scripts/disk-guard.sh --android
else
    KALEM_ANDROID_LABEL="$label" scripts/disk-guard.sh --android
fi

ndk_version=30.0.16248370
sdk_api=36
sdk_revision=2
build_tools=36.1.0
jdk_version=21.0.13.1

export JAVA_HOME="$android_root/jdk"
export ANDROID_HOME="$android_root/sdk"
export NDK_HOME="$ANDROID_HOME/ndk/$ndk_version"
export GRADLE_USER_HOME="$android_root/gradle-home"
export ANDROID_USER_HOME="$android_root/android-user-home"
export CARGO_TARGET_DIR="$android_root/cargo-target"
export TMPDIR="$android_root/tmp"
export JAVA_TOOL_OPTIONS="-Djava.io.tmpdir=$TMPDIR"
export PATH="$JAVA_HOME/bin:$PATH"
aapt2="$ANDROID_HOME/build-tools/$build_tools/aapt2"

assert_version() {
    if ! grep -qxF "$2" "$1"; then
        printf 'Android toolchain: expected %s in %s\n' "$2" "$1" >&2
        exit 1
    fi
}
assert_version "$JAVA_HOME/release" "JAVA_VERSION=\"$jdk_version\""
assert_version "$NDK_HOME/source.properties" "Pkg.Revision = $ndk_version"
assert_version "$ANDROID_HOME/platforms/android-$sdk_api/source.properties" "AndroidVersion.ApiLevel=$sdk_api"
assert_version "$ANDROID_HOME/platforms/android-$sdk_api/source.properties" "Pkg.Revision=$sdk_revision"
assert_version "$ANDROID_HOME/build-tools/36.0.0/source.properties" "Pkg.Revision=36.0.0"
assert_version "$ANDROID_HOME/build-tools/$build_tools/source.properties" "Pkg.Revision=$build_tools"

project_key=$(printf '%s' "$PWD" | sha256sum | cut -d ' ' -f1)
outputs="$android_root/builds/$project_key"
project=src-tauri/gen/android
link_output() {
    local link_path=$1 target="$outputs/$2"
    mkdir -p "$target"
    if [[ ! -e "$link_path" && ! -L "$link_path" ]]; then
        ln -sT "$target" "$link_path"
    fi
    if [[ ! -L "$link_path" || "$(readlink -- "$link_path")" != "$target" ]]; then
        printf 'build-android: expected %s to link to %s\n' "$link_path" "$target" >&2
        exit 1
    fi
}

link_output "$project/build" gradle/root
link_output "$project/app/build" gradle/app
link_output "$project/buildSrc/build" gradle/buildSrc
link_output "$project/.gradle" gradle/project-cache
link_output "$project/buildSrc/.gradle" gradle/buildSrc-cache
link_output "$project/.kotlin" gradle/kotlin-cache
link_output "$project/buildSrc/.kotlin" gradle/buildSrc-kotlin-cache

