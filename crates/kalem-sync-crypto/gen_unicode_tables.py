#!/usr/bin/env python3
"""Port kalem-sync's Unicode 15.1 tables (contract/unicode/tables.ts) to Rust.

Reads tables.ts (plus the two hand-kept properties, asserted here against
props.ts so they can't drift), and writes
crates/kalem-sync-crypto/src/unicode_tables.rs.

Kept in the repo (not /tmp) so a table refresh re-runs it rather than
re-typing data. Run from anywhere:
  python3 crates/kalem-sync-crypto/gen_unicode_tables.py [KALEM_SYNC_DIR]
The kalem-sync checkout (only read) is the argument, else $KALEM_SYNC_DIR,
else ../kalem-sync beside the kalem repo root.
"""
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
KALEM_SYNC = (
    sys.argv[1]
    if len(sys.argv) > 1
    else os.environ.get("KALEM_SYNC_DIR", os.path.join(ROOT, "..", "kalem-sync"))
)
SYNC = os.path.join(KALEM_SYNC, "contract", "unicode")
OUT = os.path.join(HERE, "src", "unicode_tables.rs")

WHITE_SPACE = [
    0x0009, 0x000A, 0x000B, 0x000C, 0x000D, 0x0020, 0x0085, 0x00A0, 0x1680,
    0x2000, 0x2001, 0x2002, 0x2003, 0x2004, 0x2005, 0x2006, 0x2007, 0x2008,
    0x2009, 0x200A, 0x2028, 0x2029, 0x202F, 0x205F, 0x3000,
]
DEFAULT_IGNORABLE = [
    (0x00AD, 0x00AD), (0x034F, 0x034F), (0x061C, 0x061C),
    (0x115F, 0x1160), (0x17B4, 0x17B5), (0x180B, 0x180F),
    (0x200B, 0x200F), (0x202A, 0x202E), (0x2060, 0x206F),
    (0x3164, 0x3164), (0xFE00, 0xFE0F), (0xFEFF, 0xFEFF),
    (0xFFA0, 0xFFA0), (0xFFF0, 0xFFF8), (0x1BCA0, 0x1BCA3),
    (0x1D173, 0x1D17A), (0xE0000, 0xE0FFF),
]

def check_props():
    """The two hand-kept lists above must equal props.ts exactly."""
    props = open(f"{SYNC}/props.ts").read()
    ws = [int(x, 16) for x in re.findall(r"0x([0-9a-fA-F]{4})(?![0-9a-fA-F])", props.split("DEFAULT_IGNORABLE")[0])]
    assert ws == WHITE_SPACE, f"WHITE_SPACE drifted: {ws[:8]}..."
    di = [(int(a, 16), int(b, 16)) for a, b in
          re.findall(r"\[0x([0-9a-fA-F]+), 0x([0-9a-fA-F]+)\]", props.split("DEFAULT_IGNORABLE")[1])]
    assert di == DEFAULT_IGNORABLE, f"DEFAULT_IGNORABLE drifted: {di[:4]}..."

def section(text, name):
    m = re.search(r"export const " + name + r" = `\n(.*?)\n`;", text, re.S)
    assert m, f"missing {name}"
    return m.group(1).split()

def parse_ranges(tokens):
    out = []
    for t in tokens:
        a, _, b = t.partition("-")
        out.append((int(a, 16), int(b or a, 16)))
    return out

def parse_map(tokens):
    out = []
    for t in tokens:
        frm, to = t.split(":")
        out.append((int(frm, 16), [int(h, 16) for h in to.split("+")]))
    return out

def rust_str(cps):
    for c in cps:
        assert 0 <= c <= 0x10FFFF and not 0xD800 <= c <= 0xDFFF, f"bad scalar {c:#x}"
    return "".join(f"\\u{{{c:x}}}" for c in cps)

def main():
    check_props()
    text = open(f"{SYNC}/tables.ts").read()
    version = re.search(r"UNICODE_VERSION = '(.*?)'", text).group(1)
    sources = re.findall(r"url: '(.*?)', sha256: '(.*?)'", text)
    assigned = parse_ranges(section(text, "ASSIGNED"))
    control = parse_ranges(section(text, "CC_CF_CO_CS"))
    fold_c = parse_map(section(text, "FOLD_C"))
    fold_f = parse_map(section(text, "FOLD_F"))
    fold_s = parse_map(section(text, "FOLD_S"))
    conf = parse_map(section(text, "CONFUSABLES"))

    by = dict(fold_f)
    assert by[0x00DF] == [0x73, 0x73], "ß must fully fold to ss"
    assert 0x0130 not in dict(fold_s), "İ has no simple fold (it stays İ)"
    assert by[0x0130] == [0x69, 0x307], "İ must fully fold to i + U+0307"
    assert dict(fold_c)[0x0041] == [0x61], "A must fold to a"
    assert dict(conf)[0x0430] == [0x61], "Cyrillic а must skeleton to a"
    assert len(WHITE_SPACE) == 25

    def ranges(name, rs):
        body = ", ".join(f"(0x{a:04X}, 0x{b:04X})" for a, b in rs)
        return f"pub static {name}: &[(u32, u32)] = &[{body}];\n"

    def maps(name, ms):
        body = ", ".join(f'(0x{c:04X}, "{rust_str(to)}")' for c, to in ms)
        return f"pub static {name}: &[(u32, &str)] = &[{body}];\n"

    assert len(sources) >= 3
    src_lines = [
        "// adr:platform-os-quirks",
        f'pub const UNICODE_VERSION: &str = "{version}";',
        "",
        ranges("ASSIGNED", assigned),
        ranges("CONTROL", control),
        maps("FOLD_C", fold_c),
        maps("FOLD_F", fold_f),
        maps("FOLD_S", fold_s),
        maps("CONFUSABLES", conf),
        "pub static WHITE_SPACE: &[u32] = &["
        + ", ".join(f"0x{c:04X}" for c in WHITE_SPACE) + "];",
        "",
        "pub static DEFAULT_IGNORABLE: &[(u32, u32)] = &["
        + ", ".join(f"(0x{a:04X}, 0x{b:04X})" for a, b in DEFAULT_IGNORABLE) + "];",
        "",
    ]
    open(OUT, "w").write("\n".join(src_lines))
    print(f"wrote {OUT}: {len(assigned)} assigned ranges, {len(control)} control ranges, "
          f"{len(fold_c)} C + {len(fold_f)} F + {len(fold_s)} S folds, {len(conf)} confusables")

main()
