#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")/.."

command -v cargo-machete >/dev/null || {
  echo "dead code: cargo-machete is missing (cargo install cargo-machete --version 0.9.2 --locked)" >&2
  exit 1
}

inc=(--include='*.ts' --include='*.svelte' --include='*.mjs' --include='*.js')
opaque=$(
  grep -rnE "${inc[@]}" '\(await import\(' src e2e scripts tools 2>/dev/null
  grep -rnE "${inc[@]}" '^[[:space:]]*(void[[:space:]]+)?await import\(' src e2e scripts tools 2>/dev/null |
    grep -vE "^src/main\.ts:[0-9]+:[[:space:]]*await import\('\./dev/mock-ipc'\);$"
)
if [ -n "$opaque" ]; then
  echo "dead code: dynamic imports knip can't follow (destructure them: const { name } = await import(...)):" >&2
  printf '%s\n' "$opaque" >&2
  exit 1
fi
echo "ok   no opaque dynamic imports"

bun x knip --no-progress --treat-config-hints-as-errors || { echo "dead code: knip found the above (kalem-verify \"dead code\" says how to fix)" >&2; exit 1; }
echo "ok   knip: no unused files, exports, types or packages"

out=$(cargo machete 2>&1)
rc=$?
printf '%s\n' "$out"
if grep -q 'error when handling' <<<"$out"; then
  echo "dead code: cargo-machete could not read a manifest (above)" >&2
  exit 1
fi
[ "$rc" = 0 ] || { echo "dead code: cargo-machete found unused dependencies (above)" >&2; exit 1; }
echo "ok   cargo-machete: no unused [dependencies]"
