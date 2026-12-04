#!/usr/bin/env python3
"""Ratcheted comment-banning linter for Kalem."""
import argparse
import json
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
RATCHET_PATH = ROOT / "scripts/comment-ratchet.json"
DECISIONS_DIR = ROOT / "docs/decisions"

EXTENSIONS = {".rs", ".ts", ".tsx", ".svelte", ".js", ".mjs", ".py", ".sh"}
EXCLUDED_PREFIXES = (
    "src-tauri/gen/",
    "src/lib/ipc/types/",
    "crates/xbuild-spike/",
    "docs/",
)

SAFETY_RE = re.compile(r"^//\s*SAFETY:")
ADR_RE = re.compile(r"^(?://|#)\s*adr:([a-z0-9][a-z0-9._-]*)$")
TOOL_DIRECTIVE_PATTERNS = (
    re.compile(r"^///\s*<reference\b"),
    re.compile(r"^//\s*@(?:ts-expect-error|ts-ignore|ts-nocheck)\b"),
    re.compile(r"^(?://|/\*)\s*(?:eslint-disable|eslint-enable|prettier-ignore|biome-ignore|v8 ignore|c8 ignore)\b"),
    re.compile(r"^(?://|<!--)\s*svelte-ignore\b"),
    re.compile(r"^/\*\*\s*@public\s*\*/$"),
    re.compile(r"^#\s*(?:type:\s*ignore|noqa(?::|\b)|pylint:|shellcheck\b|fmt:)"),
    re.compile(r"^(?://|#|/\*)\s*SPDX-License-Identifier:"),
)

RUST_NON_CODE = re.compile(
    r'//[^\n]*|/\*|\b(?:b|c)?r(?P<hashes>\#*)"'
    r'|"(?:\\[\s\S]|[^"\\])*"'
    r"|'(?:\\(?:u\{[0-9a-fA-F_]+\}|x[0-9a-fA-F]{2}|.)|[^'\\\n])'"
)
RUST_BLOCK_DELIM = re.compile(r"/\*|\*/")

JS_REGEX_PREFIX_KEYWORDS = {
    "return",
    "case",
    "throw",
    "in",
    "of",
    "typeof",
    "void",
    "delete",
    "do",
    "else",
    "await",
    "yield",
    "new",
    "instanceof",
    "export",
    "default",
}
JS_REGEX_PREFIX_CHARS = set("([{:;,=!?&|+-*%^~<>")
JS_IDENT_RE = re.compile(r"[A-Za-z_$][A-Za-z0-9_$]*")

PY_NON_CODE = re.compile(
    r'#[^\n]*|"""[\s\S]*?"""|\'\'\'[\s\S]*?\'\'\''
    r'|"(?:\\[\s\S]|[^"\\\n])*"'
    r"|'(?:\\[\s\S]|[^'\\\n])*'"
)

SHELL_HEREDOC_RE = re.compile(r"<<-?\s*(?:'([^']+)'|\"([^\"]+)\"|\\?([A-Za-z_][A-Za-z0-9_]*))")
SHELL_TOKEN = re.compile(
    r"'(?:[^']*)'"
    r'|"(?:\\[\s\S]|[^"\\])*"'
    r"|\$\{[^}]*\}"
    r"|\$#"
    r"|\\."
    r"|(?P<comment>(?:^|[ \t;(&|])#[^\n]*)",
    re.M,
)


def known_adrs() -> set[str]:
    if not DECISIONS_DIR.is_dir():
        return set()
    return {p.stem for p in DECISIONS_DIR.glob("*.md") if p.stem != "README"}


def is_allowed_comment_line(
    text: str,
    suffix: str,
    *,
    is_first_line: bool = False,
    adrs: set[str] | None = None,
) -> bool:
    stripped = text.strip()
    if not stripped:
        return True
    if is_first_line and stripped.startswith("#!"):
        return True
    if suffix == ".rs" and SAFETY_RE.match(stripped):
        return True
    adr_match = ADR_RE.match(stripped)
    if adr_match:
        return adrs is None or adr_match.group(1) in adrs
    return any(pat.match(stripped) for pat in TOOL_DIRECTIVE_PATTERNS)


def count_block_lines(raw_block: str, suffix: str, adrs: set[str] | None = None) -> int:
    lines = raw_block.splitlines()
    if len(lines) == 1 and is_allowed_comment_line(lines[0], suffix, adrs=adrs):
        return 0
    return sum(
        1 for line in lines if line.strip() and not is_allowed_comment_line(line, suffix, adrs=adrs)
    )


def count_rust_comments(source: str, adrs: set[str] | None = None) -> int:
    count = 0
    pos = 0
    while match := RUST_NON_CODE.search(source, pos):
        start, end = match.span()
        token = match[0]
        if token == "/*":
            depth = 1
            while depth:
                delim = RUST_BLOCK_DELIM.search(source, end)
                if delim is None:
                    end = len(source)
                    break
                depth += 1 if delim[0] == "/*" else -1
                end = delim.end()
            count += count_block_lines(source[start:end], ".rs", adrs=adrs)
        elif token.startswith("//"):
            if not is_allowed_comment_line(token, ".rs", adrs=adrs):
                count += 1
        elif match["hashes"] is not None:
            closing = '"' + match["hashes"]
            idx = source.find(closing, end)
            end = len(source) if idx < 0 else idx + len(closing)
        pos = end
    return count


def _js_can_start_regex(prev_kind: str, prev_value: str) -> bool:
    if prev_kind in {"", "punct"}:
        return prev_value == "" or prev_value in JS_REGEX_PREFIX_CHARS
    if prev_kind == "ident":
        return prev_value in JS_REGEX_PREFIX_KEYWORDS
    return False


def _scan_js_string(source: str, pos: int, quote: str) -> int:
    n = len(source)
    pos += 1
    while pos < n:
        ch = source[pos]
        if ch == "\\":
            pos += 2
            continue
        if ch == quote:
            return pos + 1
        pos += 1
    return n


def _scan_js_regex(source: str, pos: int) -> int:
    n = len(source)
    pos += 1
    in_class = False
    while pos < n:
        ch = source[pos]
        if ch == "\\":
            pos += 2
            continue
        if ch == "\n":
            return pos
        if ch == "[":
            in_class = True
        elif ch == "]":
            in_class = False
        elif ch == "/" and not in_class:
            pos += 1
            while pos < n and source[pos].isalpha():
                pos += 1
            return pos
        pos += 1
    return n


def count_js_comments(source: str, suffix: str, adrs: set[str] | None = None) -> int:
    is_svelte = suffix == ".svelte"
    count = 0
    n = len(source)
    pos = 0
    prev_kind = ""
    prev_value = ""
    brace_stack: list[bool] = []

    def scan_template_tail(start: int) -> int:
        i = start
        while i < n:
            ch = source[i]
            if ch == "\\":
                i += 2
                continue
            if ch == "`":
                return i + 1
            if ch == "$" and i + 1 < n and source[i + 1] == "{":
                brace_stack.append(True)
                return i + 2
            i += 1
        return n

    while pos < n:
        ch = source[pos]
        if ch in " \t\r\n":
            pos += 1
            continue
        if ch == "/" and pos + 1 < n and source[pos + 1] == "/":
            end = source.find("\n", pos)
            if end < 0:
                end = n
            if not is_allowed_comment_line(source[pos:end], suffix, adrs=adrs):
                count += 1
            pos = end
            continue
        if ch == "/" and pos + 1 < n and source[pos + 1] == "*":
            end = source.find("*/", pos + 2)
            end = n if end < 0 else end + 2
            count += count_block_lines(source[pos:end], suffix, adrs=adrs)
            pos = end
            continue
        if is_svelte and source.startswith("<!--", pos):
            end = source.find("-->", pos + 4)
            end = n if end < 0 else end + 3
            count += count_block_lines(source[pos:end], suffix, adrs=adrs)
            pos = end
            continue
        if ch in {"'", '"'}:
            pos = _scan_js_string(source, pos, ch)
            prev_kind, prev_value = "other", ch
            continue
        if ch == "`":
            pos = scan_template_tail(pos + 1)
            if brace_stack and brace_stack[-1]:
                prev_kind, prev_value = "punct", "{"
            else:
                prev_kind, prev_value = "other", "`"
            continue
        if ch == "{":
            brace_stack.append(False)
            prev_kind, prev_value = "punct", "{"
            pos += 1
            continue
        if ch == "}":
            if brace_stack and brace_stack.pop():
                pos = scan_template_tail(pos + 1)
                if brace_stack and brace_stack[-1]:
                    prev_kind, prev_value = "punct", "{"
                else:
                    prev_kind, prev_value = "other", "`"
                continue
            prev_kind, prev_value = "punct", "}"
            pos += 1
            continue
        if ch == "/" and _js_can_start_regex(prev_kind, prev_value):
            pos = _scan_js_regex(source, pos)
            prev_kind, prev_value = "other", "/"
            continue
        ident = JS_IDENT_RE.match(source, pos)
        if ident:
            prev_kind, prev_value = "ident", ident[0]
            pos = ident.end()
            continue
        if ch.isdigit():
            pos += 1
            while pos < n and (source[pos].isalnum() or source[pos] in "._"):
                pos += 1
            prev_kind, prev_value = "other", "0"
            continue
        if ch in ")]":
            prev_kind, prev_value = "other", ch
        else:
            prev_kind, prev_value = "punct", ch
        pos += 1
    return count


def count_py_comments(source: str, adrs: set[str] | None = None) -> int:
    count = 0
    for match in PY_NON_CODE.finditer(source):
        token = match[0]
        if token.startswith("#"):
            is_first = match.start() == 0
            if not is_allowed_comment_line(token, ".py", is_first_line=is_first, adrs=adrs):
                count += 1
    return count


def _strip_shell_heredocs(source: str) -> str:
    out: list[str] = []
    pending_delims: list[tuple[str, bool]] = []
    for line in source.splitlines(keepends=True):
        if pending_delims:
            delim, strip_tabs = pending_delims[0]
            body = line.rstrip("\r\n")
            if strip_tabs:
                body = body.lstrip("\t")
            out.append("\n" if line.endswith("\n") else "")
            if body == delim:
                pending_delims.pop(0)
            continue
        out.append(line)
        code_part = SHELL_TOKEN.sub(
            lambda m: "" if m.group("comment") is not None else m[0],
            line,
        )
        for hm in SHELL_HEREDOC_RE.finditer(code_part):
            delim = hm.group(1) or hm.group(2) or hm.group(3)
            strip_tabs = hm[0].startswith("<<-")
            pending_delims.append((delim, strip_tabs))
    return "".join(out)


def count_shell_comments(source: str, adrs: set[str] | None = None) -> int:
    filtered = _strip_shell_heredocs(source)
    count = 0
    for match in SHELL_TOKEN.finditer(filtered):
        comment = match.group("comment")
        if comment is None:
            continue
        hash_pos = comment.index("#")
        text = comment[hash_pos:]
        is_first = match.start() + hash_pos == 0
        if not is_allowed_comment_line(text, ".sh", is_first_line=is_first, adrs=adrs):
            count += 1
    return count


def _scan_css_comments(source: str, adrs: set[str] | None = None) -> int:
    count = 0
    n = len(source)
    pos = 0
    while pos < n:
        ch = source[pos]
        if ch in {"'", '"'}:
            pos = _scan_js_string(source, pos, ch)
            continue
        if ch == "/" and pos + 1 < n and source[pos + 1] == "*":
            end = source.find("*/", pos + 2)
            end = n if end < 0 else end + 2
            count += count_block_lines(source[pos:end], ".svelte", adrs=adrs)
            pos = end
            continue
        pos += 1
    return count


SVELTE_BLOCK_RE = re.compile(
    r"<!--[\s\S]*?-->|<script\b[^>]*>[\s\S]*?</script>|<style\b[^>]*>[\s\S]*?</style>",
    re.I,
)


def _scan_svelte_expr(source: str, start: int, adrs: set[str] | None = None) -> tuple[int, int]:
    n = len(source)
    pos = start + 1
    depth = 1
    chunks: list[str] = []
    chunk_start = pos
    prev_kind = "punct"
    prev_value = "{"
    brace_stack: list[bool] = []

    def scan_template_tail(i: int) -> int:
        while i < n:
            ch = source[i]
            if ch == "\\":
                i += 2
                continue
            if ch == "`":
                return i + 1
            if ch == "$" and i + 1 < n and source[i + 1] == "{":
                brace_stack.append(True)
                return i + 2
            i += 1
        return n

    while pos < n and depth > 0:
        ch = source[pos]
        if ch == "/" and pos + 1 < n and source[pos + 1] == "/":
            end = source.find("\n", pos)
            pos = n if end < 0 else end
            continue
        if ch == "/" and pos + 1 < n and source[pos + 1] == "*":
            end = source.find("*/", pos + 2)
            pos = n if end < 0 else end + 2
            continue
        if ch in {"'", '"'}:
            pos = _scan_js_string(source, pos, ch)
            prev_kind, prev_value = "other", ch
            continue
        if ch == "`":
            pos = scan_template_tail(pos + 1)
            prev_kind, prev_value = ("punct", "{") if (brace_stack and brace_stack[-1]) else ("other", "`")
            continue
        if ch == "{":
            brace_stack.append(False)
            depth += 1
            prev_kind, prev_value = "punct", "{"
            pos += 1
            continue
        if ch == "}":
            if brace_stack and brace_stack.pop():
                pos = scan_template_tail(pos + 1)
                prev_kind, prev_value = ("punct", "{") if (brace_stack and brace_stack[-1]) else ("other", "`")
                continue
            depth -= 1
            if depth == 0:
                chunks.append(source[chunk_start:pos])
                pos += 1
                break
            prev_kind, prev_value = "punct", "}"
            pos += 1
            continue
        if ch == "/" and _js_can_start_regex(prev_kind, prev_value):
            pos = _scan_js_regex(source, pos)
            prev_kind, prev_value = "other", "/"
            continue
        ident = JS_IDENT_RE.match(source, pos)
        if ident:
            prev_kind, prev_value = "ident", ident[0]
            pos = ident.end()
            continue
        if ch.isdigit():
            pos += 1
            while pos < n and (source[pos].isalnum() or source[pos] in "._"):
                pos += 1
            prev_kind, prev_value = "other", "0"
            continue
        if ch not in " \t\r\n":
            prev_kind, prev_value = ("other", ch) if ch in ")]" else ("punct", ch)
        pos += 1
    return pos, count_js_comments("".join(chunks), ".svelte", adrs=adrs)


def count_svelte_comments(source: str, adrs: set[str] | None = None) -> int:
    count = 0
    pos = 0
    n = len(source)
    for m in SVELTE_BLOCK_RE.finditer(source):
        markup = source[pos:m.start()]
        i = 0
        while i < len(markup):
            if markup[i] == "{":
                i, expr_count = _scan_svelte_expr(markup, i, adrs=adrs)
                count += expr_count
            else:
                i += 1
        block = m[0]
        if block.startswith("<!--"):
            count += count_block_lines(block, ".svelte", adrs=adrs)
        elif block[:7].lower() == "<script":
            gt = block.find(">")
            end = block.rfind("<")
            if gt >= 0 and end > gt:
                count += count_js_comments(block[gt + 1:end], ".svelte", adrs=adrs)
        elif block[:6].lower() == "<style":
            gt = block.find(">")
            end = block.rfind("<")
            if gt >= 0 and end > gt:
                count += _scan_css_comments(block[gt + 1:end], adrs=adrs)
        pos = m.end()
    tail = source[pos:n]
    i = 0
    while i < len(tail):
        if tail[i] == "{":
            i, expr_count = _scan_svelte_expr(tail, i, adrs=adrs)
            count += expr_count
        else:
            i += 1
    return count


def count_file(path: Path, adrs: set[str] | None = None) -> int:
    text = path.read_text(encoding="utf-8", errors="replace")
    suffix = path.suffix
    if suffix == ".rs":
        return count_rust_comments(text, adrs=adrs)
    if suffix == ".svelte":
        return count_svelte_comments(text, adrs=adrs)
    if suffix in {".ts", ".tsx", ".js", ".mjs"}:
        return count_js_comments(text, suffix, adrs=adrs)
    if suffix == ".py":
        return count_py_comments(text, adrs=adrs)
    if suffix == ".sh":
        return count_shell_comments(text, adrs=adrs)
    return 0


def scan_repo() -> dict[str, int]:
    adrs = known_adrs()
    raw = subprocess.check_output(
        ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
        cwd=ROOT,
    ).decode()
    counts: dict[str, int] = {}
    for rel in sorted(set(raw.split("\0"))):
        if not rel or any(rel.startswith(prefix) for prefix in EXCLUDED_PREFIXES):
            continue
        path = ROOT / rel
        if path.suffix not in EXTENSIONS or not path.is_file():
            continue
        n = count_file(path, adrs=adrs)
        if n > 0:
            counts[rel] = n
    return counts


def compare_ratchet(expected: dict[str, int], actual: dict[str, int]) -> list[str]:
    failures = []
    for key in sorted(expected.keys() | actual.keys()):
        exp = expected.get(key, 0)
        act = actual.get(key, 0)
        if act > exp:
            failures.append(
                f"{key}: {act} banned comment lines (ratchet ceiling {exp}) — "
                "delete new comments or use // SAFETY:, // adr:<id>, or #[allow(..., reason = \"...\")]"
            )
        elif act < exp:
            failures.append(
                f"{key}: {act} banned comment lines (ratchet ceiling {exp}) — "
                "lower ceiling with `python3 scripts/check-comments.py --ratchet-down`"
            )
    return failures


def run_self_test() -> int:
    sample_adrs = {"e4-l15-first-cover"}
    rust_sample = "\n".join([
        "fn demo() {",
        '    let url = "https://example.com//not-a-comment";',
        '    let raw = r#"/* not a comment */ // also not"#;',
        "    // SAFETY: invariant holds",
        "    // adr:e4-l15-first-cover",
        "    // adr:e4-l15-first-cover trailing prose is banned",
        "    // adr:nonexistent-slug",
        '    #[allow(clippy::too_many_lines, reason = "legibility ratchet: demo")]',
        "    let x = 1; // banned inline comment",
        "    /* banned",
        "       block comment */",
        "}",
    ])
    assert count_rust_comments(rust_sample, adrs=sample_adrs) == 5, count_rust_comments(rust_sample, sample_adrs)

    ts_sample = "\n".join([
        'const u = "https://kalem.ink//path";',
        "const r1 = /^https?:\\/\\//i;",
        "const r2 = 'a/b'.replace(/\\//g, '\\\\');",
        "const r3 = s.replace(/url\\('(@fontsource[^']+)'\\)/g, (_m, p) => `url('https://x/${p}')`);",
        "const r4 = s.replace(/\\/\\*[\\s\\S]*?\\*\\//g, '');",
        "/** @public */",
        "/** @public extra prose is banned */",
        "// @ts-expect-error test fixture",
        "// adr:e4-l15-first-cover",
        "// SAFETY: not allowed outside Rust",
        "// eslint-disable-next-line no-console",
        "// banned ts comment",
    ])
    assert count_js_comments(ts_sample, ".ts", adrs=sample_adrs) == 3, count_js_comments(ts_sample, ".ts", sample_adrs)

    svelte_sample = "\n".join([
        "<!-- svelte-ignore a11y_autofocus -->",
        "<!-- banned html comment -->",
        "<p>Don't break on apostrophes // or slashes</p>",
        "<button onclick={() => { // banned expr comment",
        "  return 1;",
        "}} />",
        "<style>/* banned css comment */ .a { color: red; }</style>",
    ])
    assert count_svelte_comments(svelte_sample, adrs=sample_adrs) == 3, count_svelte_comments(svelte_sample, sample_adrs)

    sh_sample = "\n".join([
        "#!/usr/bin/env bash",
        "# shellcheck disable=SC2034",
        "# adr:e4-l15-first-cover",
        '[ $# -lt 2 ] && echo "${v#prefix}" "${f##*/}"',
        'echo "not # a comment"',
        "cat <<'SH'",
        "#!/bin/bash",
        "# inside heredoc payload",
        "SH",
        "#!/not-line-one-shebang",
        "# banned shell comment",
    ])
    assert count_shell_comments(sh_sample, adrs=sample_adrs) == 2, count_shell_comments(sh_sample, sample_adrs)

    assert len(compare_ratchet({"a.rs": 2}, {"a.rs": 3})) == 1
    assert len(compare_ratchet({"a.rs": 2}, {"a.rs": 1})) == 1
    assert len(compare_ratchet({}, {"new.rs": 1})) == 1
    assert len(compare_ratchet({"a.rs": 2}, {"a.rs": 2})) == 0
    print("ok  comment ratchet self-test")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Ratcheted comment-banning linter.")
    parser.add_argument("--self-test", action="store_true", help="Run built-in lexer and ratchet self-tests.")
    parser.add_argument("--init-ratchet", action="store_true", help="Write initial ratchet baseline from current tree.")
    parser.add_argument("--ratchet-down", action="store_true", help="Lower ratchet ceilings for cleaned/removed files only.")
    parser.add_argument("--rename", nargs=2, metavar=("OLD", "NEW"), help="Transfer one file's ratchet ceiling across a rename.")
    parser.add_argument("--summary", action="store_true", help="Print total banned comment lines by top-level directory.")
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()

    if args.rename:
        old_path, new_path = args.rename
        expected: dict[str, int] = json.loads(RATCHET_PATH.read_text(encoding="utf-8"))
        if old_path not in expected:
            print(f"FAIL  {old_path} is not in {RATCHET_PATH.relative_to(ROOT)}", file=sys.stderr)
            return 1
        if new_path in expected:
            print(f"FAIL  {new_path} is already in {RATCHET_PATH.relative_to(ROOT)}", file=sys.stderr)
            return 1
        ceiling = expected.pop(old_path)
        expected[new_path] = ceiling
        RATCHET_PATH.write_text(json.dumps(expected, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        print(f"Transferred ratchet ceiling ({ceiling}) from {old_path} to {new_path}")
        return 0

    actual = scan_repo()

    if args.summary:
        by_dir: dict[str, int] = {}
        for rel, n in actual.items():
            parts = Path(rel).parts
            bucket = "/".join(parts[:2]) if len(parts) > 1 else parts[0]
            by_dir[bucket] = by_dir.get(bucket, 0) + n
        print(f"Total banned comment lines: {sum(actual.values())} across {len(actual)} files")
        for bucket, n in sorted(by_dir.items(), key=lambda kv: -kv[1])[:25]:
            print(f"  {n:6d}  {bucket}")
        return 0

    if args.init_ratchet:
        RATCHET_PATH.write_text(json.dumps(actual, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        print(f"Wrote {len(actual)} entries ({sum(actual.values())} comment lines) to {RATCHET_PATH.relative_to(ROOT)}")
        return 0

    if not RATCHET_PATH.is_file():
        print(f"FAIL  missing {RATCHET_PATH.relative_to(ROOT)}", file=sys.stderr)
        return 1

    expected = json.loads(RATCHET_PATH.read_text(encoding="utf-8"))

    if args.ratchet_down:
        grown = [k for k in actual if actual[k] > expected.get(k, 0)]
        if grown:
            print("FAIL  cannot ratchet down while files grew:", file=sys.stderr)
            for k in sorted(grown):
                print(f"  {k}: {actual[k]} > {expected.get(k, 0)}", file=sys.stderr)
            return 1
        updated = {k: actual[k] for k in sorted(actual)}
        before = sum(expected.values())
        after = sum(updated.values())
        RATCHET_PATH.write_text(json.dumps(updated, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        print(f"Ratcheted down: {before} -> {after} banned comment lines (-{before - after})")
        return 0

    failures = compare_ratchet(expected, actual)
    if failures:
        print(f"FAIL  comment ratchet ({len(failures)} mismatches)")
        for line in failures[:50]:
            print(f"  {line}")
        if len(failures) > 50:
            print(f"  ... and {len(failures) - 50} more")
        return 1

    print(f"ok  comment ratchet ({sum(actual.values())} lines across {len(actual)} files)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
