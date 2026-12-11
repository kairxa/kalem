#!/usr/bin/env python3
"""Deterministic complexity, branch, and type-discipline ratchet for Kalem."""
import argparse
from collections import Counter, defaultdict
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_RATCHET = ROOT / "scripts/complexity-ratchet.json"
OXLINT_CONFIG = ROOT / ".oxlintrc.json"

ZERO_CEILING_RULES = frozenset({
    "typescript(no-explicit-any)",
    "typescript(no-floating-promises)",
})

RATCHETED_RULES = frozenset({
    "typescript(no-misused-promises)",
    "typescript(switch-exhaustiveness-check)",
    "typescript(no-base-to-string)",
    "eslint(no-unreachable)",
    "eslint(eqeqeq)",
    "eslint(complexity)",
    "eslint(max-depth)",
    "eslint(max-nested-callbacks)",
    "eslint(max-lines-per-function)",
    "eslint(max-lines)",
})

KNOWN_RULES = ZERO_CEILING_RULES | RATCHETED_RULES

CSS_LINE_CAP = 600
SVELTE_LINE_CAP = 1200
RUST_LINE_CAP = 1000
RUST_TEST_PATH_RE = re.compile(r"(?:^|/)(?:tests/|[^/]*_tests?\.rs$)")
RUST_SEMI_ITEM_RE = re.compile(
    r'^\s*(?:pub(?:\s*\([^)]*\))?\s+)?(?:use|type|static|const(?!\s+(?:unsafe\s+)?(?:extern(?:\s+"[^"]*")?\s+)?fn))\b'
)
RUST_TOKEN_RE = re.compile(
    r"//[^\n]*"
    r"|/\*|\*/"
    r'|\b(?:b|c)?r(?P<hashes>\#*)"'
    r'|"(?:\\[\s\S]|[^"\\])*"'
    r"|'(?:\\(?:u\{[0-9a-fA-F_]+\}|x[0-9a-fA-F]{2}|.)|[^'\\\n])'"
    r'|#\[cfg\(\s*(?:test|any\(\s*test\s*,\s*feature\s*=\s*"test-hooks"\s*\)|all\(\s*any\(\s*test\s*,\s*feature\s*=\s*"test-hooks"\s*\)\s*,\s*feature\s*=\s*"sync"\s*\))\s*\)\]'
    r"|#\["
    r"|[{}();\[\]]"
)


def normalize_rel(raw: str) -> str:
    rel = raw.replace("\\", "/")
    while rel.startswith("./"):
        rel = rel[2:]
    return rel


def parse_oxlint_payload(raw: str) -> tuple[dict[str, dict[str, int]], list[dict], list[dict]]:
    try:
        payload = json.loads(raw)
    except json.JSONDecodeError as exc:
        sys.stderr.write(f"complexity ratchet: invalid oxlint JSON ({exc})\n")
        sys.exit(2)

    if not isinstance(payload, dict):
        sys.stderr.write("complexity ratchet: oxlint output is not a JSON object\n")
        sys.exit(2)
    diags = payload.get("diagnostics")
    num_files = payload.get("number_of_files")
    if not isinstance(diags, list) or type(num_files) is not int or num_files <= 0:
        sys.stderr.write(
            "complexity ratchet: oxlint output missing valid 'diagnostics' list or positive 'number_of_files'\n"
        )
        sys.exit(2)

    by_file: dict[str, Counter[str]] = defaultdict(Counter)
    zero_hits: list[dict] = []
    unknown_hits: list[dict] = []
    for diag in diags:
        if not isinstance(diag, dict):
            unknown_hits.append({"file": "<unknown>", "code": "<malformed>", "message": str(diag)})
            continue
        code = diag.get("code")
        rel = normalize_rel(str(diag.get("filename", "")))
        msg = str(diag.get("message", ""))
        if not isinstance(code, str) or code not in KNOWN_RULES:
            unknown_hits.append({"file": rel or "<unknown>", "code": str(code), "message": msg})
            continue
        if code in ZERO_CEILING_RULES:
            zero_hits.append({"file": rel, "code": code, "message": msg})
            continue
        by_file[rel][code] += 1

    normalized = {
        file: dict(sorted(counts.items()))
        for file, counts in sorted(by_file.items())
    }
    return normalized, zero_hits, unknown_hits


def run_oxlint(root: Path, oxlint_json: Path | None = None) -> tuple[dict[str, dict[str, int]], list[dict], list[dict]]:
    if oxlint_json is not None:
        return parse_oxlint_payload(oxlint_json.read_text(encoding="utf-8"))

    proc = subprocess.run(
        [
            "bun",
            "x",
            "oxlint",
            "--type-aware",
            "--config",
            str(OXLINT_CONFIG),
            "--format=json",
            "src/",
        ],
        cwd=root,
        capture_output=True,
        text=True,
        check=False,
    )
    if proc.returncode not in (0, 1):
        sys.stderr.write(proc.stderr or proc.stdout or "oxlint failed to run\n")
        sys.exit(2)
    return parse_oxlint_payload(proc.stdout)


def count_non_blank_lines(text: str) -> int:
    return sum(1 for line in text.splitlines() if line.strip())


def rust_production_lines(text: str) -> int:
    n = len(text)
    excluded_spans: list[tuple[int, int]] = []
    pos = 0
    block_comment = 0
    skip_mode: str | None = None
    skip_start = 0
    semi_only = False
    brace_depth = 0
    paren_depth = 0
    bracket_depth = 0

    while pos < n:
        if block_comment > 0:
            nxt_open = text.find("/*", pos)
            nxt_close = text.find("*/", pos)
            if nxt_close == -1:
                pos = n
                break
            if nxt_open != -1 and nxt_open < nxt_close:
                block_comment += 1
                pos = nxt_open + 2
            else:
                block_comment -= 1
                pos = nxt_close + 2
            continue

        match = RUST_TOKEN_RE.search(text, pos)
        if not match:
            break
        start, end = match.span()
        tok = match.group(0)
        pos = end

        if tok == "/*":
            block_comment = 1
            continue
        if tok.startswith("//") or tok.startswith("'") or tok.startswith('"'):
            continue
        if match.group("hashes") is not None:
            close = '"' + match.group("hashes")
            idx = text.find(close, pos)
            pos = n if idx == -1 else idx + len(close)
            continue

        if skip_mode is None:
            if tok.startswith("#[cfg("):
                skip_mode = "await_item"
                skip_start = start
                semi_only = bool(RUST_SEMI_ITEM_RE.match(text[end:]))
                brace_depth = 0
                paren_depth = 0
                bracket_depth = 0
            continue

        if skip_mode == "attr":
            if tok == "[":
                bracket_depth += 1
            elif tok == "]":
                bracket_depth -= 1
                if bracket_depth == 0:
                    skip_mode = "await_item"
                    semi_only = bool(RUST_SEMI_ITEM_RE.match(text[end:]))
            continue

        if skip_mode == "await_item":
            if tok == "#[" and paren_depth == 0 and bracket_depth == 0 and brace_depth == 0:
                skip_mode = "attr"
                bracket_depth = 1
            elif tok == "(":
                paren_depth += 1
            elif tok == ")" and paren_depth > 0:
                paren_depth -= 1
            elif tok == "[":
                bracket_depth += 1
            elif tok == "]" and bracket_depth > 0:
                bracket_depth -= 1
            elif tok == "{":
                brace_depth += 1
                if not semi_only and paren_depth == 0 and bracket_depth == 0:
                    skip_mode = "block"
            elif tok == "}" and brace_depth > 0:
                brace_depth -= 1
            elif tok == ";" and paren_depth == 0 and bracket_depth == 0 and brace_depth == 0:
                excluded_spans.append((skip_start, end))
                skip_mode = None
            continue

        if skip_mode == "block":
            if tok == "{":
                brace_depth += 1
            elif tok == "}":
                brace_depth -= 1
                if brace_depth == 0:
                    excluded_spans.append((skip_start, end))
                    skip_mode = None

    if skip_mode is not None:
        excluded_spans.append((skip_start, n))

    if not excluded_spans:
        return count_non_blank_lines(text)

    parts: list[str] = []
    cursor = 0
    for s, e in excluded_spans:
        if s > cursor:
            parts.append(text[cursor:s])
        cursor = max(cursor, e)
    if cursor < n:
        parts.append(text[cursor:])
    return count_non_blank_lines("".join(parts))


def scan_file_lines(root: Path) -> dict[str, int]:
    over_cap: dict[str, int] = {}
    src_root = root / "src"
    if src_root.is_dir():
        for path in sorted(src_root.rglob("*.css")):
            rel = path.relative_to(root).as_posix()
            count = count_non_blank_lines(path.read_text(encoding="utf-8"))
            if count > CSS_LINE_CAP:
                over_cap[rel] = count

        for path in sorted(src_root.rglob("*.svelte")):
            rel = path.relative_to(root).as_posix()
            count = count_non_blank_lines(path.read_text(encoding="utf-8"))
            if count > SVELTE_LINE_CAP:
                over_cap[rel] = count

    for rel_dir in ("src-tauri/src", "crates/kalem-core/src", "crates/kalem-ai/src", "crates/kalem-net/src", "crates/kalem-publish/src"):
        rust_root = root / rel_dir
        if not rust_root.is_dir():
            raise SystemExit(f"complexity ratchet: missing Rust root directory {rel_dir} (fail closed)")
        for path in sorted(rust_root.rglob("*.rs")):
            rel = path.relative_to(root).as_posix()
            if rel.startswith("src-tauri/src/sync/") or RUST_TEST_PATH_RE.search(rel):
                continue
            count = rust_production_lines(path.read_text(encoding="utf-8"))
            if count > RUST_LINE_CAP:
                over_cap[rel] = count

    return dict(sorted(over_cap.items()))


def build_snapshot(root: Path, oxlint_json: Path | None = None) -> tuple[dict, list[dict], list[dict]]:
    oxlint_counts, zero_hits, unknown_hits = run_oxlint(root, oxlint_json)
    file_lines = scan_file_lines(root)
    snapshot = {
        "caps": {
            "css_lines": CSS_LINE_CAP,
            "svelte_lines": SVELTE_LINE_CAP,
            "rust_lines": RUST_LINE_CAP,
            "ts_file_lines": 500,
            "ts_fn_lines": 120,
            "ts_complexity": 18,
            "ts_max_depth": 4,
            "ts_max_nested_callbacks": 3,
        },
        "oxlint": oxlint_counts,
        "file_lines": file_lines,
    }
    return snapshot, zero_hits, unknown_hits


def cap_for_file(file: str) -> int:
    if file.endswith(".css"):
        return CSS_LINE_CAP
    if file.endswith(".svelte"):
        return SVELTE_LINE_CAP
    return RUST_LINE_CAP


def print_report(snapshot: dict, zero_hits: list[dict], unknown_hits: list[dict]) -> None:
    if unknown_hits:
        print(f"UNRECOGNIZED / PARSER DIAGNOSTICS ({len(unknown_hits)}):")
        for hit in unknown_hits:
            print(f"  {hit['file']}  [{hit['code']}]: {hit['message']}")
        print()

    if zero_hits:
        print(f"ZERO-CEILING VIOLATIONS ({len(zero_hits)}):")
        for hit in zero_hits:
            print(f"  {hit['file']}  [{hit['code']}]: {hit['message']}")
        print()

    scored: list[tuple[int, str, str]] = []
    for file, rules in snapshot["oxlint"].items():
        total = sum(rules.values())
        detail = ", ".join(f"{rule}={n}" for rule, n in rules.items())
        scored.append((total * 100, file, f"oxlint({total}): {detail}"))
    for file, lines in snapshot["file_lines"].items():
        cap = cap_for_file(file)
        scored.append((lines - cap, file, f"lines={lines} (cap {cap}, +{lines - cap})"))

    scored.sort(key=lambda item: (-item[0], item[1]))
    print("Top simplification hotspots:")
    for _, file, detail in scored[:25]:
        print(f"  {file:<54} {detail}")
    total_ox = sum(sum(r.values()) for r in snapshot["oxlint"].values())
    print(
        f"\nSummary: {total_ox} oxlint diagnostics across {len(snapshot['oxlint'])} TS/Svelte files; "
        f"{len(snapshot['file_lines'])} CSS/Svelte/Rust files over cap."
    )


def compare_ratchet(current: dict, recorded: dict) -> tuple[list[str], list[str]]:
    regressions: list[str] = []
    stale: list[str] = []

    cur_ox: dict[str, dict[str, int]] = current.get("oxlint", {})
    rec_ox: dict[str, dict[str, int]] = recorded.get("oxlint", {})
    for file in sorted(set(cur_ox) | set(rec_ox)):
        cur_rules = cur_ox.get(file, {})
        rec_rules = rec_ox.get(file, {})
        for rule in sorted(set(cur_rules) | set(rec_rules)):
            c = cur_rules.get(rule, 0)
            r = rec_rules.get(rule, 0)
            if c > r:
                regressions.append(f"  {file} [{rule}]: {c} > ceiling {r}")
            elif c < r:
                stale.append(f"  {file} [{rule}]: {c} < ceiling {r} (lower with --update)")

    cur_lines: dict[str, int] = current.get("file_lines", {})
    rec_lines: dict[str, int] = recorded.get("file_lines", {})
    for file in sorted(set(cur_lines) | set(rec_lines)):
        c = cur_lines.get(file, 0)
        r = rec_lines.get(file, 0)
        if c > r:
            regressions.append(f"  {file} [file_lines]: {c} > ceiling {r}")
        elif c < r:
            stale.append(f"  {file} [file_lines]: {c} < ceiling {r} (lower with --update)")

    return regressions, stale


def atomic_write_json(path: Path, data: dict) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp_name = tempfile.mkstemp(dir=path.parent, prefix=f".{path.name}.", suffix=".tmp")
    tmp_path = Path(tmp_name)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as fh:
            fh.write(json.dumps(data, indent=2) + "\n")
        os.replace(tmp_path, path)
    except Exception:
        tmp_path.unlink(missing_ok=True)
        raise


def display_path(path: Path, root: Path) -> str:
    resolved = path.resolve()
    root_resolved = root.resolve()
    if resolved.is_relative_to(root_resolved):
        return resolved.relative_to(root_resolved).as_posix()
    return str(path)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--update", action="store_true", help="Lower recorded ceilings to current counts (refuses increases)")
    parser.add_argument("--allow-increase", action="store_true", help="With --update, explicitly allow raising ceilings")
    parser.add_argument("--report", action="store_true", help="Print top simplification hotspots")
    parser.add_argument("--ratchet", type=Path, default=DEFAULT_RATCHET, help="Path to ratchet JSON")
    parser.add_argument("--root", type=Path, default=ROOT, help="Repository root to scan")
    parser.add_argument("--oxlint-json", type=Path, default=None, help="Precomputed oxlint JSON payload (for tests)")
    args = parser.parse_args()

    snapshot, zero_hits, unknown_hits = build_snapshot(args.root, args.oxlint_json)
    if args.report:
        print_report(snapshot, zero_hits, unknown_hits)
        return 1 if (zero_hits or unknown_hits) else 0

    if unknown_hits:
        print("complexity ratchet: unrecognized or parser diagnostic(s):", file=sys.stderr)
        for hit in unknown_hits:
            print(f"  {hit['file']} [{hit['code']}]: {hit['message']}", file=sys.stderr)
        return 1

    if zero_hits:
        print("complexity ratchet: zero-ceiling rule violation(s):", file=sys.stderr)
        for hit in zero_hits:
            print(f"  {hit['file']} [{hit['code']}]: {hit['message']}", file=sys.stderr)
        return 1

    if args.update:
        if args.ratchet.is_file() and not args.allow_increase:
            recorded = json.loads(args.ratchet.read_text(encoding="utf-8"))
            regressions, _ = compare_ratchet(snapshot, recorded)
            if regressions:
                print(
                    "complexity ratchet: refusing --update because ceiling(s) would increase "
                    "(fix the regression or pass --allow-increase intentionally):",
                    file=sys.stderr,
                )
                for line in regressions:
                    print(line, file=sys.stderr)
                return 1
        atomic_write_json(args.ratchet, snapshot)
        total_ox = sum(sum(r.values()) for r in snapshot["oxlint"].values())
        print(
            f"updated {display_path(args.ratchet, args.root)} "
            f"({total_ox} oxlint diagnostics across {len(snapshot['oxlint'])} files; "
            f"{len(snapshot['file_lines'])} CSS/Svelte/Rust files over cap)"
        )
        return 0

    if not args.ratchet.is_file():
        print(f"complexity ratchet: missing {args.ratchet} (run with --update)", file=sys.stderr)
        return 1

    recorded = json.loads(args.ratchet.read_text(encoding="utf-8"))
    regressions, stale = compare_ratchet(snapshot, recorded)
    if regressions or stale:
        if regressions:
            print("complexity ratchet: regression(s) above recorded ceiling:", file=sys.stderr)
            for line in regressions:
                print(line, file=sys.stderr)
        if stale:
            print("complexity ratchet: stale ceiling(s) — lock in the improvement with --update:", file=sys.stderr)
            for line in stale:
                print(line, file=sys.stderr)
        return 1

    total_ox = sum(sum(r.values()) for r in snapshot["oxlint"].values())
    print(
        f"ok   complexity ratchet ({total_ox} oxlint diagnostics across {len(snapshot['oxlint'])} files; "
        f"{len(snapshot['file_lines'])} CSS/Svelte/Rust files over cap; 0 zero-ceiling violations)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
