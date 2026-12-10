#!/usr/bin/env python3
import argparse
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]

REQUIRED_FILES = (
    "LICENSE",
    "LICENSE-EXCEPTION-APPSTORE.md",
    "TRADEMARKS.md",
    "CONTRIBUTING.md",
    "SECURITY.md",
    "CHANGELOG.md",
    ".github/workflows/ci.yml",
    ".github/PULL_REQUEST_TEMPLATE.md",
    "docs/public-cutover-plan.md",
)

FORBIDDEN_FILENAMES = (
    re.compile(r"(^|/)\.dev\.vars$"),
    re.compile(r"(^|/)\.env\.wslg$"),
    re.compile(r"\.(?:pem|key|jks|p12|pfx)$"),
    re.compile(r"(^|/)staging-header$"),
)

SECRET_PATTERNS = (
    ("private-key-header", re.compile(r"BEGIN [A-Z0-9 ]*PRIVATE KEY")),
    ("kalem-sync-token", re.compile(r"\bks1_[A-Za-z0-9_-]{64}\b")),
    ("kalem-publish-token", re.compile(r"(?<![A-Za-z0-9_-])kp1_[A-Za-z0-9_-]{64}(?![A-Za-z0-9_-])")),
    ("paddle-api-key", re.compile(r"\bpdl_(?:live|sdbx)_[A-Za-z0-9]{20,}\b")),
    ("anthropic-key", re.compile(r"\bsk-ant-[A-Za-z0-9_-]{20,}\b")),
    ("openai-key", re.compile(r"\bsk-proj-[A-Za-z0-9_-]{20,}\b")),
    ("github-pat", re.compile(r"\b(?:ghp|gho|github_pat)_[A-Za-z0-9_]{20,}\b")),
)

LOCAL_PATH_PATTERNS = (
    ("personal-home-path", re.compile(r"/home/kairxa\b", re.I)),
    ("personal-win-path", re.compile(r"\\home\\kairxa\b", re.I)),
    ("wsl-unc-path", re.compile(r"\\\\wsl\.localhost\\", re.I)),
    ("local-android-mount", re.compile(r"/mnt/kalem-android\b")),
    ("local-android-vhdx", re.compile(r"KalemAndroid\\kalem-android", re.I)),
    ("local-wslg-env", re.compile(r"(?:^|[\s\"'])\.env\.wslg\b")),
)

LOCAL_PATH_SCAN_PREFIXES = (
    "scripts/",
    ".github/",
    "src/",
    "src-tauri/src/",
    "crates/kalem-sync-engine/src/",
    "crates/kalem-sync-crypto/src/",
    "crates/kalem-publish-client/src/",
    "e2e/",
)

ALLOWED_TEST_FIXTURE_FILES = frozenset({
    "src-tauri/tests/fixtures/update/foreign.key",
    "src-tauri/tests/fixtures/update/test.key",
})

ALLOWED_SYNTHETIC_SECRETS = frozenset({
    ("src-tauri/src/core/ai/tests/settings.rs", "anthropic-key", "sk-ant-CANARY-settings-0042"),
    (
        "src-tauri/src/sync/hosted/tests_calls.rs",
        "kalem-sync-token",
        "ks1_" + "a" * 64,
    ),
    (
        "src-tauri/src/sync/http/tests.rs",
        "kalem-sync-token",
        "ks1_" + "a" * 64,
    ),
})

SELF_AUDIT_PATH = "scripts/pre-public-audit.py"
STRICT_BASELINE_MAX_BYTES = 10 * 1024 * 1024


STRICT_SINGLE_FILE_MAX_BYTES = 10 * 1024 * 1024


def git_tracked_files(root: Path) -> list[str]:
    proc = subprocess.run(
        ["git", "ls-files", "-z"],
        cwd=root,
        check=True,
        capture_output=True,
    )
    raw = proc.stdout.decode("utf-8", errors="replace")
    return [entry for entry in raw.split("\0") if entry]


def is_binary(data: bytes) -> bool:
    return b"\x00" in data[:8192]


def scan_text(rel: str, text: str, *, check_local_paths: bool) -> list[str]:
    findings: list[str] = []
    for line_no, line in enumerate(text.splitlines(), start=1):
        for name, pattern in SECRET_PATTERNS:
            for match in pattern.finditer(line):
                if (rel, name, match.group(0)) in ALLOWED_SYNTHETIC_SECRETS:
                    continue
                findings.append(f"{rel}:{line_no}: secret pattern ({name})")
        if check_local_paths:
            for name, pattern in LOCAL_PATH_PATTERNS:
                if pattern.search(line):
                    findings.append(f"{rel}:{line_no}: machine-local path ({name})")
    return findings


def audit_tree(
    root: Path,
    files: list[str],
    *,
    strict_size: bool = False,
    require_tracked: bool = False,
) -> tuple[list[str], list[str]]:
    errors: list[str] = []
    notes: list[str] = []

    tracked_set = set(files)
    must_be_tracked = require_tracked or strict_size
    for req in REQUIRED_FILES:
        if must_be_tracked:
            if req not in tracked_set:
                errors.append(f"required public-launch file is not tracked in git: {req}")
        elif req not in tracked_set and not (root / req).is_file():
            errors.append(f"missing required public-launch file: {req}")

    screenshot_count = 0
    screenshot_bytes = 0

    for rel in files:
        if rel not in ALLOWED_TEST_FIXTURE_FILES:
            for fn_pat in FORBIDDEN_FILENAMES:
                if fn_pat.search(rel):
                    errors.append(f"{rel}: forbidden tracked filename")

        full = root / rel
        if not full.is_file():
            continue

        file_size = full.stat().st_size
        if rel.startswith("e2e/__screenshots__/"):
            screenshot_count += 1
            screenshot_bytes += file_size
        elif strict_size and file_size > STRICT_SINGLE_FILE_MAX_BYTES:
            mb = file_size / (1024 * 1024)
            errors.append(f"{rel}: tracked file is {mb:.1f} MiB (exceeds 10.0 MiB public cutover cap)")

        if rel == SELF_AUDIT_PATH or rel.startswith("src-tauri/resources/fonts/"):
            continue

        data = full.read_bytes()
        if is_binary(data):
            continue

        text = data.decode("utf-8", errors="replace")
        check_local = rel.startswith(LOCAL_PATH_SCAN_PREFIXES)
        errors.extend(scan_text(rel, text, check_local_paths=check_local))

    if screenshot_count > 0:
        mb = screenshot_bytes / (1024 * 1024)
        msg = (
            f"e2e/__screenshots__/: {screenshot_count} tracked files ({mb:.1f} MiB) "
            "- move outside public git history per docs/public-cutover-plan.md before cutover"
        )
        if strict_size and screenshot_bytes > STRICT_BASELINE_MAX_BYTES:
            errors.append(msg)
        else:
            notes.append(msg)

    return errors, notes


def run_self_test() -> int:
    clean = scan_text("scripts/ok.sh", "export KALEM_ANDROID_ROOT=${KALEM_ANDROID_ROOT:-}\n", check_local_paths=True)
    assert clean == [], clean

    local_hits = scan_text(
        "scripts/bad.sh",
        "source .env.wslg\nexport X=/home/kairxa/.config\nroot=/mnt/kalem-android\n",
        check_local_paths=True,
    )
    assert len(local_hits) == 3, local_hits

    secret_hits = scan_text(
        "src/leak.ts",
        "const k = '-----BEGIN " + "PRIVATE KEY-----';\n"
        + "const p = 'pdl_" + "live_1234567890abcdefghij';\n"
        + "const pub1 = 'kp1_" + "a" * 63 + "_';\n"
        + "const pub2 = 'kp1_" + "b" * 63 + "-';\n"
        + "const ok = 'xkp1_" + "c" * 64 + "';\n"
        + "const ok2 = 'kp1_" + "d" * 65 + "';\n",
        check_local_paths=False,
    )
    assert len(secret_hits) == 4, secret_hits

    print("ok  pre-public audit self-test")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Audit tracked files before public launch cutover.")
    parser.add_argument("--self-test", action="store_true", help="Run built-in pattern self-tests.")
    parser.add_argument(
        "--require-tracked",
        action="store_true",
        help="Require all public-launch files to be tracked in git.",
    )
    parser.add_argument(
        "--strict-size",
        action="store_true",
        help="Fail if tracked e2e/__screenshots__/ or any single tracked file exceeds 10 MiB.",
    )
    args = parser.parse_args()

    if args.self_test:
        return run_self_test()

    files = git_tracked_files(ROOT)
    errors, notes = audit_tree(
        ROOT,
        files,
        strict_size=args.strict_size,
        require_tracked=args.require_tracked,
    )
    for note in notes:
        print(f"note  {note}")
    if errors:
        print(f"FAIL  pre-public audit ({len(errors)} findings)", file=sys.stderr)
        for err in errors[:50]:
            print(f"  {err}", file=sys.stderr)
        if len(errors) > 50:
            print(f"  ... and {len(errors) - 50} more", file=sys.stderr)
        return 1

    print(f"ok  pre-public audit ({len(files)} tracked files clean)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
