#!/usr/bin/env bash
set -euo pipefail
source "$HOME/.cargo/env"
cd "$(dirname "$0")/.."
export XWIN_CACHE_DIR="${XWIN_CACHE_DIR:-$HOME/.cache/xwin}"

dest=src-tauri/target/flavours/stub
verify_only=0
while [ $# -gt 0 ]; do
  case "$1" in
    --dest) dest=$2; shift 2 ;;
    --dest=*) dest=${1#--dest=}; shift ;;
    --verify) verify_only=1; shift ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

check_stubs() {
python3 - "$1" "$2" "$HOME" "$PWD" <<'PY'
import json
from pathlib import Path
import struct
import sys

plain_path = Path(sys.argv[1])
ai_path = Path(sys.argv[2])
home_dir = sys.argv[3]
pwd_dir = sys.argv[4]

conf = json.loads(Path("src-tauri/tauri.conf.json").read_text(encoding="utf-8"))
real_pubkey = conf["plugins"]["updater"]["pubkey"].strip()
test_pubs = [
    Path(p).read_text(encoding="utf-8").strip()
    for p in (
        "src-tauri/tests/fixtures/update/test.key.pub",
        "src-tauri/tests/fixtures/update/foreign.key.pub",
    )
]
staging_host = "sync-staging." + "kalem.ink"

def contains(blob: bytes, text: str) -> bool:
    return text.encode("utf-8") in blob or text.encode("utf-16le") in blob

def inspect_pe64(data: bytes, label: str) -> tuple[list[str], int]:
    if len(data) < 0x40 or data[:2] != b"MZ":
        raise SystemExit(f"{label}: missing MZ PE header")
    pe_off = struct.unpack_from("<I", data, 0x3C)[0]
    if pe_off + 24 > len(data) or data[pe_off : pe_off + 4] != b"PE\0\0":
        raise SystemExit(f"{label}: invalid PE signature")
    num_sections = struct.unpack_from("<H", data, pe_off + 6)[0]
    opt_size = struct.unpack_from("<H", data, pe_off + 20)[0]
    opt_off = pe_off + 24
    magic = struct.unpack_from("<H", data, opt_off)[0]
    if magic != 0x20B:
        raise SystemExit(f"{label}: expected PE32+ (0x20B), got 0x{magic:x}")

    sec_off = opt_off + opt_size
    sections = []
    for i in range(num_sections):
        off = sec_off + i * 40
        vsize, vaddr, rsize, rptr = struct.unpack_from("<IIII", data, off + 8)
        sections.append((vaddr, max(vsize, rsize), rptr, rsize))

    def rva_to_off(rva: int) -> int | None:
        for vaddr, span, rptr, rsize in sections:
            if vaddr <= rva < vaddr + span:
                delta = rva - vaddr
                if delta < rsize and rptr + delta < len(data):
                    return rptr + delta
        return None

    dd_off = opt_off + 112
    imp_rva, _imp_size = struct.unpack_from("<II", data, dd_off + 8)
    imports: list[str] = []
    if imp_rva:
        cur = rva_to_off(imp_rva)
        if cur is None:
            raise SystemExit(f"{label}: invalid import directory RVA")
        while cur + 20 <= len(data):
            ilt, ts, fwd, name_rva, iat = struct.unpack_from("<IIIII", data, cur)
            if (ilt, ts, fwd, name_rva, iat) == (0, 0, 0, 0, 0):
                break
            name_off = rva_to_off(name_rva)
            if name_off is None:
                raise SystemExit(f"{label}: invalid import name RVA")
            end = data.index(b"\0", name_off)
            imports.append(data[name_off:end].decode("ascii", errors="replace"))
            cur += 20

    lc_rva, lc_size = struct.unpack_from("<II", data, dd_off + 10 * 8)
    dep_load_flags = 0
    if lc_rva and lc_size:
        lc_off = rva_to_off(lc_rva)
        if lc_off is None or lc_off + 4 > len(data):
            raise SystemExit(f"{label}: invalid load config RVA")
        struct_size = struct.unpack_from("<I", data, lc_off)[0]
        if struct_size >= 0x50 and lc_off + 0x50 <= len(data):
            dep_load_flags = struct.unpack_from("<H", data, lc_off + 0x4E)[0]

    return imports, dep_load_flags

def check_binary(path: Path, label: str, required: list[str], forbidden: list[str]) -> None:
    data = path.read_bytes()
    imports, dep_load_flags = inspect_pe64(data, label)
    bad_imports = [
        dll for dll in imports
        if dll.lower().startswith(("vcruntime", "msvcp"))
    ]
    if bad_imports:
        raise SystemExit(f"{label}: imports non-static VC++ runtime DLLs: {bad_imports}")
    if dep_load_flags != 0x800:
        raise SystemExit(
            f"{label}: DependentLoadFlags is 0x{dep_load_flags:x}, expected 0x800 (LOAD_LIBRARY_SEARCH_SYSTEM32)"
        )
    for leak in (home_dir, pwd_dir):
        if leak and len(leak) > 3 and contains(data, leak):
            raise SystemExit(f"{label}: leaks local build path {leak!r}")
    for needle in required:
        if not contains(data, needle):
            raise SystemExit(f"{label}: missing required string {needle!r}")
    for needle in forbidden:
        if contains(data, needle):
            raise SystemExit(f"{label}: contains forbidden string {needle!r}")

check_binary(
    plain_path,
    "kalem-installer.exe",
    required=[
        "https://updates.kalem.ink/stable.json",
        "https://updates.kalem.ink/alpha.json",
        "https://dl.kalem.ink",
        real_pubkey,
    ],
    forbidden=[
        "stable-ai.json",
        "alpha-ai.json",
        "kalem-ai_",
        "kalem-ai-installer",
        "Kalem AI",
        staging_host,
        "127.0.0.1:47613",
        *test_pubs,
    ],
)

check_binary(
    ai_path,
    "kalem-ai-installer.exe",
    required=[
        "https://updates.kalem.ink/stable-ai.json",
        "https://updates.kalem.ink/alpha-ai.json",
        "https://dl.kalem.ink",
        real_pubkey,
    ],
    forbidden=[
        "https://updates.kalem.ink/stable.json",
        "https://updates.kalem.ink/alpha.json",
        "/stable.json",
        "/alpha.json",
        staging_host,
        "127.0.0.1:47613",
        *test_pubs,
    ],
)

print(
    f"ok   stub binary purity, static CRT, DependentLoadFlags=0x800, and zero path leaks verified: "
    f"kalem-installer.exe ({plain_path.stat().st_size} B), "
    f"kalem-ai-installer.exe ({ai_path.stat().st_size} B)"
)
PY
}

if [ "$verify_only" = 1 ]; then
  check_stubs "$dest/kalem-installer.exe" "$dest/kalem-ai-installer.exe"
  exit
fi

scripts/disk-guard.sh

out=src-tauri/target/x86_64-pc-windows-msvc/release
mkdir -p "$dest"

cargo_home="${CARGO_HOME:-$HOME/.cargo}"
remap_flags="--remap-path-prefix=$PWD=/kalem --remap-path-prefix=$cargo_home=/cargo --remap-path-prefix=$XWIN_CACHE_DIR=/xwin --remap-path-prefix=$HOME=/home/builder"
export RUSTFLAGS="${RUSTFLAGS:+$RUSTFLAGS }$remap_flags"

plain_tmp="$dest/.kalem-installer.exe.tmp.$$"
ai_tmp="$dest/.kalem-ai-installer.exe.tmp.$$"
trap 'rm -f "$plain_tmp" "$ai_tmp"' EXIT

cargo xwin build --locked --release --target x86_64-pc-windows-msvc -p kalem-installer --no-default-features --features plain --bin kalem-installer
cp "$out/kalem-installer.exe" "$plain_tmp"

cargo xwin build --locked --release --target x86_64-pc-windows-msvc -p kalem-installer --no-default-features --features ai --bin kalem-ai-installer
cp "$out/kalem-ai-installer.exe" "$ai_tmp"

check_stubs "$plain_tmp" "$ai_tmp"

mv -f "$plain_tmp" "$dest/kalem-installer.exe"
mv -f "$ai_tmp" "$dest/kalem-ai-installer.exe"
version=$(sed -n 's/^  "version": "\(.*\)",$/\1/p' src-tauri/tauri.conf.json)
bun scripts/build-receipt.ts write --dest "$dest" --kind "win-stub" --version "$version" \
  kalem-installer.exe kalem-ai-installer.exe

ls -lh "$dest/kalem-installer.exe" "$dest/kalem-ai-installer.exe"
sha256sum "$dest/kalem-installer.exe" "$dest/kalem-ai-installer.exe"
