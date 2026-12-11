#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

force_psd=0
skip_e2e=0
with_win_smoke=0
seeds="101 202 303 404 505"

for arg in "$@"; do
  case "$arg" in
    --force-psd) force_psd=1 ;;
    --skip-e2e) skip_e2e=1 ;;
    --with-win-smoke) with_win_smoke=1 ;;
    *) echo "usage: scripts/qa-release.sh [--force-psd] [--skip-e2e] [--with-win-smoke]" >&2; exit 2 ;;
  esac
done

bash scripts/disk-guard.sh

sha="$(git rev-parse --short HEAD)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
results=()
failed=0

record() {
  local name="$1" status="$2" detail="$3"
  results+=("$(printf '%-36s %-6s %s' "$name" "$status" "$detail")")
  if [ "$status" = "FAIL" ]; then
    failed=1
  fi
}

run_step() {
  local name="$1"
  shift
  local t0 t1
  t0="$(date +%s)"
  if "$@"; then
    t1="$(date +%s)"
    record "$name" "PASS" "$((t1 - t0))s"
  else
    t1="$(date +%s)"
    record "$name" "FAIL" "$((t1 - t0))s"
  fi
}

psd_receipt_matches() {
  python3 - "src-tauri/tests/psd-oracle-receipt.json" << 'PY'
import hashlib
import json
import sys
from pathlib import Path

receipt_path = Path(sys.argv[1])
if not receipt_path.is_file():
    sys.exit(1)
receipt = json.loads(receipt_path.read_text(encoding="utf-8"))
src_hasher = hashlib.sha256()
for src_file in (
    "crates/kalem-core/src/storyboard/sketch_psd.rs",
    "crates/kalem-core/src/storyboard/sketch_render.rs",
):
    src_hasher.update(src_file.encode("utf-8"))
    src_hasher.update(b"\0")
    src_hasher.update(Path(src_file).read_bytes())
sys.exit(0 if receipt.get("encoder_source_sha256") == src_hasher.hexdigest() else 1)
PY
}

psd_pin_passes() {
  local out
  out="$(cd src-tauri && cargo test -p kalem-core --lib -- --exact storyboard::sketch_psd::tests::psd_oracle_blake3_byte_pin_matches_receipt 2>&1)" || return 1
  grep -q 'test result: ok\. 1 passed;' <<<"$out"
}

if [ "$force_psd" = "0" ] && psd_receipt_matches && psd_pin_passes; then
  record "psd-oracle (ag-psd + psd-tools)" "SKIP" "encoder source + BLAKE3 pin matched (pass --force-psd to re-run)"
else
  run_step "psd-oracle (ag-psd + psd-tools)" bash scripts/qa-psd-oracle.sh
fi

torture_dir="$work/torture"
mkdir -p "$torture_dir"
run_step "qa_torture (150k prose + 40 PSD)" bash -c 'cd src-tauri && cargo run --release --features publish --example qa_torture -- --out-dir "$1"' _ "$torture_dir"

if [ -f "$torture_dir/torture.epub" ]; then
  run_step "epubcheck (torture.epub)" bash scripts/epubcheck.sh "$torture_dir/torture.epub"
else
  record "epubcheck (torture.epub)" "FAIL" "missing torture.epub"
fi

if [ -f "$torture_dir/torture.pdf" ]; then
  run_step "pdfjs-dist --self-test" node scripts/qa-pdf-oracle.mjs --self-test "$torture_dir/torture.pdf"
  run_step "pdfjs-dist (torture.pdf)" node scripts/qa-pdf-oracle.mjs "$torture_dir/torture.pdf" 100 "Torture Novel"
else
  record "pdfjs-dist (torture.pdf)" "FAIL" "missing torture.pdf"
fi

run_step "storyboard-parity (500 docs)" bash scripts/qa-storyboard-parity.sh 500
run_step "publish-html-conformance" bun scripts/test-publish-html-conformance.ts

if [ "$skip_e2e" = "1" ]; then
  record "playwright-qa-monkeys (5 seeds)" "SKIP" "--skip-e2e"
else
  monkey_ok=1
  t0="$(date +%s)"
  for seed in $seeds; do
    if ! KALEM_MONKEY_SEED="$seed" KALEM_MONKEY_STEPS=180 bun run e2e --project=qa; then
      monkey_ok=0
      break
    fi
  done
  t1="$(date +%s)"
  if [ "$monkey_ok" = "1" ]; then
    record "playwright-qa-monkeys (5 seeds)" "PASS" "$((t1 - t0))s"
  else
    record "playwright-qa-monkeys (5 seeds)" "FAIL" "$((t1 - t0))s"
  fi
fi

if [ "$with_win_smoke" = "1" ]; then
  run_step "real-smoke (Windows plain)" bash e2e/real/run-smoke.sh --launch --flavour plain
else
  record "real-smoke (Windows plain)" "SKIP" "pass --with-win-smoke on Windows host"
fi

echo ""
echo "=== Kalem Tier 3 Pre-Release QA Summary (HEAD $sha) ==="
printf '%s\n' "${results[@]}"
echo "======================================================="

exit "$failed"
