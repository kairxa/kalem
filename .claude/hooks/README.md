# Kalem Claude Code hooks

Two hook scripts for the verification loop (ARCHITECTURE §11, M1a DoD #15). They are **not
wired up** until `.claude/settings.json` contains the snippet below.

| Script | Event | What it does | Typical time |
|---|---|---|---|
| `post-edit.sh` | `PostToolUse` on `Edit\|Write\|MultiEdit` | Fast check of the edited side only. `.rs` in `src-tauri/` runs `cargo check`, then the tests of that side: any `src/core/**` file runs `cargo test --lib core::` (the behaviour tests live in `core::tests::*`, apart from the modules they cover), `src/commands/**` runs `commands::`, `lib.rs` runs every lib test. `.ts`/`.svelte` in `src/` runs `svelte-check`, listing the edited file's problems first, then its test: `foo.svelte.ts` → `foo.svelte.test.ts` (or `foo.test.ts`), `Foo.svelte` → `Foo.test.ts`, `foo.ts` → `foo.test.ts`. `e2e/*.ts` runs `tsc -p e2e`. `*.sh` runs `bash -n`. Everything else is skipped. | 2–20 s |
| `stop-gate.sh` | `Stop` | Runs `scripts/gate.sh --fast` (fmt, clippy, both cargo tests, the dependency checks, ts-rs types, svelte-check, e2e typecheck, vitest, i18n lint, names dataset), but only if files changed since the last green run. On red it blocks finishing with a short summary. | 0 s when unchanged, about 1–3 min otherwise |

Exit codes follow Claude Code's convention: `0` means fine or skipped; `2` sends stderr to Claude
(for `PostToolUse` Claude sees the failure; for `Stop` Claude has to keep working).

## Enable

Merge this into `.claude/settings.json`:

```json
{
  "hooks": {
    "PostToolUse": [
      {
        "matcher": "Edit|Write|MultiEdit",
        "hooks": [
          { "type": "command", "command": "\"$CLAUDE_PROJECT_DIR\"/.claude/hooks/post-edit.sh", "timeout": 60 }
        ]
      }
    ],
    "Stop": [
      {
        "hooks": [
          { "type": "command", "command": "\"$CLAUDE_PROJECT_DIR\"/.claude/hooks/stop-gate.sh", "timeout": 900 }
        ]
      }
    ],
    "SubagentStop": [
      {
        "hooks": [
          { "type": "command", "command": "\"$CLAUDE_PROJECT_DIR\"/.claude/hooks/stop-gate.sh", "timeout": 900 }
        ]
      }
    ]
  }
}
```

`SubagentStop` is optional: it gates subagents (such as workflow agents) the same way. Leave it
out if several agents edit in parallel, because each one would be blocked by the others'
half-finished work.

Also add `.claude/hooks/.last-green` and `.claude/hooks/.stop-blocks-*` to `.gitignore` (done in this repo).

## Details

- **Budget:** `post-edit.sh` stops at `KALEM_HOOK_BUDGET` seconds (default 20). A step that
  would run past it, such as a cold `cargo test` compile, is skipped with a note and never
  reported as a failure.
- **Change detection:** `stop-gate.sh` hashes every tracked and untracked (not ignored) file
  from `git ls-files -c -o --exclude-standard` with its mtime; a deleted tracked file hashes as
  `missing`. Generated `src/lib/ipc/types/` are left out. Without a git repo it hashes `src`,
  `src-tauri/src`, `e2e`, `scripts` and `.claude`. The hash is taken **before** the run and
  written to `.claude/hooks/.last-green` only if the run was green, so an edit made while the
  gates ran is checked next time. Delete that file to force a rerun.
- **The stop after a block is checked too:** with `stop_hook_active: true` it still runs the
  gates and blocks again while they are red, up to 3 blocks per `session_id`
  (`KALEM_STOP_MAX_BLOCKS`, counted in `.claude/hooks/.stop-blocks-<session>`). After that it
  lets Claude stop but prints the red summary on stderr. A green run resets the count.
- **Logs** of the last `check-m1.sh --fast` run are in `~/.cache/kalem-check-m1/latest-fast/<step>.log` (state dir overridable with `KALEM_CHECK_STATE`); the ledger `history.tsv` sits beside them.
- **Busy is not red, and not green either:** `check-m1.sh` holds a `flock` per checkout
  (`.git/kalem-check-m1.lock`). While another run holds it (a full gate, say), this hook's `--fast` run
  exits **75** without checking anything, and the hook prints a note on stderr and lets the agent stop
  unchecked; the next stop checks again, because nothing was written to `.last-green`. It does not
  wait (`--wait`): a Stop hook that blocks behind a 63-minute gate would look like a hang. Two
  concurrent runs would corrupt every timing test (and fight over `target/`).
- **Manual test:**
  ```bash
  echo '{"tool_input":{"file_path":"src/dev/mock-backend.ts"}}' | .claude/hooks/post-edit.sh; echo $?
  echo '{"stop_hook_active":false}' | .claude/hooks/stop-gate.sh; echo $?
  ```
