#!/usr/bin/env bash
set -euo pipefail
die() { printf 'sign-android: %s\n' "$*" >&2; exit 1; }

[[ $# == 1 ]] || die 'usage: scripts/sign-android.sh <unsigned.apk>'
[[ -t 0 ]] || die 'run at a terminal so apksigner can ask for the password'
certificate_sha256=a95ac8e671f689c1acb27d48863c227a870d821b4c6549d17510bacb91d31962
[[ "$certificate_sha256" =~ ^[0-9a-f]{64}$ ]] || die 'the release certificate digest has not been pinned'
[[ "$1" == *.apk && -f "$1" ]] || die 'expected an APK file'
apk=$(realpath -- "$1")
out="${apk%.apk}"
out="${out%-unsigned}-signed.apk"
[[ ! -e "$out" ]] || die "output already exists: $out"

android_home=${ANDROID_HOME:-}
java_home=${JAVA_HOME:-}
if [[ -z "$android_home" || -z "$java_home" ]]; then
    label=${KALEM_ANDROID_LABEL:-kalem-android}
    android_root=${KALEM_ANDROID_ROOT:-}
    if [[ -z "$android_root" ]]; then
        android_root=$(findmnt -rn -o TARGET -S "LABEL=$label" 2>/dev/null | awk '{print $1; exit}' || true)
    fi
    if [[ -z "$android_root" ]]; then
        android_root=$(findmnt --fstab -rn -o TARGET -S "LABEL=$label" 2>/dev/null | awk '{print $1; exit}' || true)
    fi
    android_home=${android_home:-${android_root:+$android_root/sdk}}
    java_home=${java_home:-${android_root:+$android_root/jdk}}
fi
[[ -n "$android_home" && -n "$java_home" ]] || die 'set ANDROID_HOME and JAVA_HOME (or KALEM_ANDROID_ROOT)'
apk_tools="$android_home/build-tools/36.1.0"
export JAVA_HOME="$java_home"
export PATH="$JAVA_HOME/bin:$PATH"
key="$HOME/.config/kalem/android-release.jks"
scratch=$(mktemp -d -- "$(dirname "$out")/.kalem-sign.XXXXXX")
trap 'rm -rf -- "$scratch"' EXIT

"$apk_tools/zipalign" -P 16 -f 4 "$apk" "$scratch/aligned.apk"
"$apk_tools/apksigner" sign --ks "$key" --ks-key-alias kalem \
    --out "$scratch/signed.apk" "$scratch/aligned.apk"
certificates=$("$apk_tools/apksigner" verify --print-certs "$scratch/signed.apk")
actual=$(sed -n 's/^Signer #[0-9][0-9]* certificate SHA-256 digest: //p' <<<"$certificates")
[[ "$actual" == "$certificate_sha256" ]] || die 'signed APK certificate does not match the pinned release digest'
python3 "$(dirname "$0")/check-android-backup.py" --release --apk-only "$scratch/signed.apk" "$apk_tools/aapt2"
ln -T -- "$scratch/signed.apk" "$out"
printf 'Signed APK: %s\n' "$out"
