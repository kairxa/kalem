#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

URL="https://dl.kalem.ink/dev/baselines/baselines-0bdb67f8cc7d2873.tar.gz"
SHA256="0bdb67f8cc7d28734cc59be37b68cdb490489131999c0fe566dcc88c42823c6c"
STAMP="e2e/__screenshots__/.sha256"

if [ -d e2e/__screenshots__ ] && [ "${1:-}" != "--force" ] && [ -f "$STAMP" ] && [ "$(cat "$STAMP")" = "$SHA256" ]; then
  count=$(find e2e/__screenshots__ -type f -name '*.png' | wc -l)
  if [ "$count" -gt 0 ]; then
    printf 'ok   e2e/__screenshots__/ already up to date (%s PNGs; pass --force to re-fetch)\n' "$count"
    exit 0
  fi
fi

tmp=$(mktemp "${TMPDIR:-/tmp}/kalem-baselines.XXXXXX.tar.gz")
trap 'rm -f "$tmp"' EXIT

printf 'fetch %s\n' "$URL"
curl -fsSL "$URL" -o "$tmp"

actual=$(sha256sum "$tmp" | awk '{print $1}')
if [ "$actual" != "$SHA256" ]; then
  printf 'fetch-baselines: SHA-256 mismatch (got %s, want %s)\n' "$actual" "$SHA256" >&2
  exit 1
fi

rm -rf e2e/__screenshots__
tar -xzf "$tmp"
printf '%s\n' "$SHA256" > "$STAMP"
count=$(find e2e/__screenshots__ -type f -name '*.png' | wc -l)
printf 'ok   restored %s visual baselines into e2e/__screenshots__/\n' "$count"
