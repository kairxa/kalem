#!/usr/bin/env python3
"""From WSL, cross-build and run the Sync L4 tests on a case-folding NTFS disk."""

import base64
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
TARGET = "x86_64-pc-windows-msvc"
COMCTL_V6_MANIFEST = """<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
</assembly>
"""
APPLY = "core::project::syncapply"
MTIME = f"{APPLY}::scan::an_mtime_at_the_end_of_time_is_never_trusted_and_never_panics"
RUNS = [
    (APPLY, "--skip", MTIME),
    ("sync::store",),
    ("sync::history_capture",),
    ("sync::worker::history_consent",),
    ("core::git::checkpoint",),
    ("contained",),
    ("respell", "--skip", "sync::account_tests::signout::a_respelled_own_id_still_takes_the_this_device_path"),
    *[
        ("--exact", f"{APPLY}::apply_tests::{name}")
        for name in (
            "a_rename_onto_an_occupied_target_fails",
            "a_folder_case_respell_keeps_store_and_disk_in_step",
            "same_entry_reads_the_listing",
            "contained_refuses_windows_aliases",
            "paths_outside_the_project_are_refused",
        )
    ],
    ("--exact", "sync::bind_tests::a_join_after_the_old_folder_left_runs_a_true_first_sync"),
    ("--exact", "sync::worker_tests::accounts::vault_gone_unbinds_on_the_worker"),
    ("--exact", MTIME),
]

def build():
    subprocess.run([ROOT / "scripts/disk-guard.sh"], cwd=ROOT, check=True)
    env = os.environ.copy()
    env["PATH"] = f"{Path.home() / '.cargo/bin'}:{env['PATH']}"
    env.setdefault("XWIN_CACHE_DIR", str(Path.home() / ".cache/xwin"))
    command = [
        "cargo", "xwin", "test", "--target", TARGET, "-p", "kalem",
        "--features", "sync", "--lib", "--no-run", "--message-format=json-render-diagnostics",
    ]
    exe = None
    with subprocess.Popen(command, cwd=ROOT, env=env, stdout=subprocess.PIPE, text=True) as cargo:
        for line in cargo.stdout:
            msg = json.loads(line)
            if msg["reason"] == "compiler-artifact" and msg["target"]["name"] == "kalem_lib":
                exe = msg["executable"]
        if cargo.wait() or exe is None:
            sys.exit("Windows test build did not produce the kalem_lib test executable")
    return Path(exe)

def powershell(program, command, check=False):
    setup = """
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
"""
    encoded = base64.b64encode((setup + command).encode("utf-16-le")).decode("ascii")
    return subprocess.run(
        [program, "-NoProfile", "-NonInteractive", "-EncodedCommand", encoded],
        cwd=Path(program).parent, encoding="utf-8", errors="replace", stdout=subprocess.PIPE,
        check=check,
    )

def quote(value):
    return "'" + value.replace("'", "''") + "'"

def run_windows(program, exe):
    app_data = powershell(program, "$env:LOCALAPPDATA", check=True).stdout.strip()
    local_path = subprocess.check_output(["wslpath", "-u", app_data], text=True).strip()
    status = 0
    with tempfile.TemporaryDirectory(prefix="kalem-l4-", dir=local_path) as folder:
        win_folder = subprocess.check_output(["wslpath", "-w", folder], text=True).strip()
        shutil.copyfile(exe, Path(folder) / "kalem-lib-tests.exe")
        (Path(folder) / "kalem-lib-tests.exe.manifest").write_text(COMCTL_V6_MANIFEST, encoding="utf-8")
        shutil.copytree(ROOT / "src-tauri/tests/fixtures/en-id", Path(folder) / "fixtures/en-id")
        setup = f"""
$dir = {quote(win_folder)}
$env:TEMP = $dir
$env:TMP = $dir
$env:KALEM_SYNC_TEST_FIXTURES = Join-Path $dir 'fixtures'
"""
        probe = powershell(program, setup + """
$drive = [IO.DriveInfo]::new([IO.Path]::GetPathRoot($dir))
"Windows version=$([Environment]::OSVersion.Version); filesystem=$($drive.DriveFormat)"
"TEMP=$env:TEMP; TMP=$env:TMP"
if ($drive.DriveFormat -ne 'NTFS') { exit 1 }
[IO.File]::WriteAllText((Join-Path $dir 'Case.md'), 'case probe')
$folds = [IO.File]::Exists((Join-Path $dir 'case.md'))
"Case.md and case.md alias=$folds"
if (!$folds) { exit 1 }
[IO.File]::WriteAllText((Join-Path $dir 'Straße.md'), 'lower eszett')
$stream = [IO.File]::Open((Join-Path $dir 'Straẞe.md'), [IO.FileMode]::CreateNew)
$stream.Dispose()
"Straße.md and Straẞe.md are distinct entries"
""")
        print(probe.stdout, end="", flush=True)
        if probe.returncode:
            sys.exit("Windows filesystem probe failed")
        for args in RUNS:
            print(f"\n=== {' '.join(args)} ===", flush=True)
            arguments = ", ".join(map(quote, (*args, "--nocapture")))
            deadline = 5 if args == ("--exact", MTIME) else 120
            run = powershell(program, setup + f"""
$child = Start-Process -FilePath (Join-Path $dir 'kalem-lib-tests.exe') -WorkingDirectory $dir `
    -ArgumentList @({arguments}) -NoNewWindow -PassThru
$null = $child.Handle
if (!$child.WaitForExit({deadline * 1000})) {{
    $child.Kill()
    $child.WaitForExit()
    "Timed out after {deadline} s"
    exit 124
}}
if ($child.ExitCode -ne 0) {{
    "Child exited $($child.ExitCode)"
    exit 1
}}
exit 0
""")
            print(run.stdout, end="", flush=True)
            if run.returncode:
                print(f"Windows tests exited {run.returncode}", flush=True)
                status = status or run.returncode
            elif not re.search(r"test result: ok\. [1-9][0-9]* passed", run.stdout):
                print("No passing test result for this filter", flush=True)
                status = status or 1
    print(f"Windows scratch cleanup verified: {not Path(folder).exists()}", flush=True)
    return status

if __name__ == "__main__":
    powershell_exe = shutil.which("powershell.exe")
    if not powershell_exe or not shutil.which("wslpath"):
        sys.exit("Run from WSL with Windows PowerShell interop enabled")
    sys.exit(run_windows(powershell_exe, build()))
