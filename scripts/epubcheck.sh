#!/bin/bash
set -uo pipefail
cd "$(dirname "$0")/.."

JRE_URL="https://github.com/adoptium/temurin21-binaries/releases/download/jdk-21.0.13%2B9/OpenJDK21U-jre_x64_linux_hotspot_21.0.13_9.tar.gz"
JRE_SHA256="a535a1df9c6284d9618872984e026ae0352d1f7e9e0605425c0e6114f47351dd"
EPUBCHECK_URL="https://github.com/w3c/epubcheck/releases/download/v5.2.1/epubcheck-5.2.1.zip"
EPUBCHECK_SHA256="0532f6291faa2bb729dd253f958868a2a57dbd2c32f881a97c7c980c5940309e"

tools=${KALEM_TOOLS:-$HOME/.cache/kalem-tools}
skip() { echo "SKIP: $1"; exit 3; }

fetch() {
  local url=$1 sha=$2 dest=$3
  curl -fsSL --retry 2 --max-time 300 -o "$dest" "$url" || return 1
  [ "$(sha256sum "$dest" | cut -d' ' -f1)" = "$sha" ] || { echo "sha256 mismatch for $url" >&2; rm -f "$dest"; return 1; }
}

ensure_tools() {
  mkdir -p "$tools" || skip "cannot create $tools"
  if command -v java >/dev/null 2>&1; then
    JAVA=$(command -v java)
  else
    JAVA=$(find "$tools/jre" -path '*/bin/java' -type f 2>/dev/null | head -n1)
    if [ -z "$JAVA" ]; then
      echo "fetching Temurin JRE 21 into $tools/jre …"
      fetch "$JRE_URL" "$JRE_SHA256" "$tools/jre.tar.gz" || skip "Java is not installed and the Temurin JRE could not be fetched"
      mkdir -p "$tools/jre" && tar -xzf "$tools/jre.tar.gz" -C "$tools/jre" && rm -f "$tools/jre.tar.gz"
      JAVA=$(find "$tools/jre" -path '*/bin/java' -type f | head -n1)
      [ -n "$JAVA" ] || skip "the fetched JRE has no bin/java"
    fi
  fi
  JAR="$tools/epubcheck-5.2.1/epubcheck.jar"
  if [ ! -f "$JAR" ]; then
    echo "fetching epubcheck 5.2.1 into $tools …"
    fetch "$EPUBCHECK_URL" "$EPUBCHECK_SHA256" "$tools/epubcheck.zip" || skip "epubcheck 5.2.1 could not be fetched"
    unzip -q -o "$tools/epubcheck.zip" -d "$tools" && rm -f "$tools/epubcheck.zip"
    [ -f "$JAR" ] || skip "the epubcheck zip has no epubcheck.jar"
  fi
}

check_one() {
  local f=$1 out
  out=$("$JAVA" -jar "$JAR" "$f" --json - 2>/dev/null)
  python3 -I - "$f" "$out" <<'PY'
import json, sys
name, raw = sys.argv[1], sys.argv[2]
try:
    # epubcheck prints a status line before (or after) the JSON
    report, _ = json.JSONDecoder().raw_decode(raw[raw.index("{"):])
except ValueError:
    print(f"FAIL {name}: epubcheck printed no JSON report")
    sys.exit(1)
count = {"FATAL": 0, "ERROR": 0, "WARNING": 0}
lines = []
for m in report.get("messages", []):
    sev = m.get("severity", "").upper()
    if sev in count:
        count[sev] += 1
    if sev in ("FATAL", "ERROR", "WARNING"):
        loc = (m.get("locations") or [{}])[0]
        lines.append(f"  {sev:7} {m.get('ID', '?')}: {m.get('message', '')} ({loc.get('path', '')}:{loc.get('line', '')})")
ok = count["FATAL"] == 0 and count["ERROR"] == 0 and count["WARNING"] == 0
print(f"{'PASS' if ok else 'FAIL'} {name}: {count['FATAL']} fatal, {count['ERROR']} errors, {count['WARNING']} warnings")
print("\n".join(lines))
sys.exit(0 if ok else 1)
PY
}

make_epub() {
  python3 -I - "$1" "${2:-}" <<'PY'
import sys, zipfile
dest, broken = sys.argv[1], sys.argv[2] == "broken"
files = {
 "META-INF/container.xml": '<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>',
 "OEBPS/content.opf": '<?xml version="1.0" encoding="UTF-8"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id" xml:lang="en"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">urn:uuid:12345678-1234-1234-1234-123456789abc</dc:identifier><dc:title>Self test</dc:title><dc:language>en</dc:language><meta property="dcterms:modified">2026-10-22T00:00:00Z</meta></metadata><manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/><item id="c1" href="c1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/></spine></package>',
 "OEBPS/nav.xhtml": '<?xml version="1.0" encoding="UTF-8"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" xml:lang="en" lang="en"><head><title>Contents</title></head><body><nav epub:type="toc"><ol><li><a href="c1.xhtml">One</a></li></ol></nav></body></html>',
 "OEBPS/c1.xhtml": '<?xml version="1.0" encoding="UTF-8"?><html xmlns="http://www.w3.org/1999/xhtml" xml:lang="en" lang="en"><head><title>One</title></head><body><h1>One</h1><p>Text.</p></body></html>',
}
if broken:
    del files["OEBPS/nav.xhtml"]  # still in the manifest: a missing resource
with zipfile.ZipFile(dest, "w") as z:
    z.writestr(zipfile.ZipInfo("mimetype"), "application/epub+zip", compress_type=zipfile.ZIP_STORED)
    for n, t in files.items():
        z.writestr(n, t, compress_type=zipfile.ZIP_DEFLATED)
PY
}

self_test() {
  local dir; dir=$(mktemp -d)
  trap 'rm -rf "$dir"' RETURN
  make_epub "$dir/good.epub"
  make_epub "$dir/broken.epub" broken
  check_one "$dir/good.epub" || { echo "self-test: the valid EPUB did not pass"; return 1; }
  if check_one "$dir/broken.epub"; then echo "self-test: the broken EPUB passed (the checker finds nothing)"; return 1; fi
  echo "self-test ok: valid passes, broken fails"
}

selftest=0
files=()
for arg in "$@"; do
  case "$arg" in
    --self-test) selftest=1 ;;
    -h|--help) sed -n '2,15p' "$0"; exit 0 ;;
    *) files+=("$arg") ;;
  esac
done

ensure_tools
if [ "$selftest" = 1 ]; then
  self_test && exit 0 || exit 1
fi

if [ ${#files[@]} -eq 0 ]; then
  dir=${KALEM_COMPILE_FIXTURES_OUT:-src-tauri/target/compile-fixtures}
  for name in en id en-marked id-marked en-store id-store; do
    [ -f "$dir/$name.epub" ] || { echo "FAIL: $dir/$name.epub is missing (cargo test's write_the_fixture_outputs writes it)"; exit 1; }
  done
  shopt -s nullglob
  files=("$dir"/*.epub)
fi

rc=0
for f in "${files[@]}"; do
  check_one "$f" || rc=1
done
[ "$rc" = 0 ] && echo "epubcheck: ${#files[@]} EPUB(s) clean"
exit "$rc"
