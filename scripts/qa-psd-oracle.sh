#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

write_receipt=0
out_dir=""
for arg in "$@"; do
  case "$arg" in
    --write-receipt) write_receipt=1 ;;
    *) out_dir="$arg" ;;
  esac
done

cache_root="${XDG_CACHE_HOME:-$HOME/.cache}/kalem-qa/psd-oracle"
js_cache="$cache_root/js"
py_cache="$cache_root/py"
mkdir -p "$js_cache" "$py_cache"

if [ ! -d "$js_cache/node_modules/ag-psd" ] || ! cmp -s tools/qa-psd-oracle/bun.lock "$js_cache/bun.lock"; then
  cp tools/qa-psd-oracle/package.json tools/qa-psd-oracle/bun.lock "$js_cache/"
  (cd "$js_cache" && bun install --frozen-lockfile)
fi

if [ ! -x "$py_cache/venv/bin/python" ] || ! cmp -s tools/qa-psd-oracle/requirements.txt "$py_cache/requirements.txt"; then
  uv venv --clear "$py_cache/venv"
  uv pip install --python "$py_cache/venv/bin/python" -r tools/qa-psd-oracle/requirements.txt
  cp tools/qa-psd-oracle/requirements.txt "$py_cache/requirements.txt"
fi

cleanup_dir=""
if [ -z "$out_dir" ]; then
  out_dir="$(mktemp -d)"
  cleanup_dir="$out_dir"
  trap '[ -n "$cleanup_dir" ] && rm -rf "$cleanup_dir"' EXIT
else
  mkdir -p "$out_dir"
fi

(cd src-tauri && cargo run --release --quiet --example psd_oracle_gen -- "$out_dir")

KALEM_PSD_ORACLE_JS_DIR="$js_cache" node tools/qa-psd-oracle/oracle-ag-psd.mjs --self-test "$out_dir"
"$py_cache/venv/bin/python" tools/qa-psd-oracle/oracle-psd-tools.py --self-test "$out_dir"

KALEM_PSD_ORACLE_JS_DIR="$js_cache" node tools/qa-psd-oracle/oracle-ag-psd.mjs "$out_dir"
"$py_cache/venv/bin/python" tools/qa-psd-oracle/oracle-psd-tools.py "$out_dir"

if [ "$write_receipt" = "1" ]; then
  python3 - "$out_dir/manifest.json" "src-tauri/tests/psd-oracle-receipt.json" << 'PY'
import hashlib
import json
import sys
from pathlib import Path

manifest = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
receipt_path = Path(sys.argv[2])
pkg = json.loads(Path("tools/qa-psd-oracle/package.json").read_text(encoding="utf-8"))
reqs = {}
for line in Path("tools/qa-psd-oracle/requirements.txt").read_text(encoding="utf-8").splitlines():
    if "==" in line:
        k, v = line.split("==", 1)
        reqs[k.strip()] = v.strip()

src_hasher = hashlib.sha256()
for src_file in (
    "crates/kalem-core/src/storyboard/sketch_psd.rs",
    "crates/kalem-core/src/storyboard/sketch_render.rs",
):
    src_hasher.update(src_file.encode("utf-8"))
    src_hasher.update(b"\0")
    src_hasher.update(Path(src_file).read_bytes())

prev_manual = {"krita": "pending_manual_open", "clip_studio_paint": "pending_manual_open"}
if receipt_path.is_file():
    prev = json.loads(receipt_path.read_text(encoding="utf-8"))
    if isinstance(prev.get("manual_acceptance"), dict):
        prev_manual = prev["manual_acceptance"]

receipt = {
    "schema_v": 1,
    "oracles": {
        "ag_psd": pkg["dependencies"]["ag-psd"],
        "psd_tools": reqs["psd-tools"],
        "pillow": reqs["pillow"],
    },
    "encoder_source_sha256": src_hasher.hexdigest(),
    "manual_acceptance": prev_manual,
    "tier1_pins": manifest["tier1_pins"],
    "fixtures": {fx["file"]: fx["blake3"] for fx in manifest["fixtures"]},
}
receipt_path.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
print(f"wrote {receipt_path}")
PY
fi
