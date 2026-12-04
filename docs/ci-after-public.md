# CI after Kalem goes public: the release gate on GitHub, and an agent on a red step

A plan (the user, 2026-10-30), for when the repository is public. Nothing here is built yet. Today every
gate runs on the user's machine (`scripts/check-m1.sh`; CLAUDE.md, ARCHITECTURE §14 #31).

## Who runs what

- **Fast and commit gates** stay local (the user's machine, or a pull-request check later). Nothing changes.
- **The release gate** moves to GitHub Actions. `check-m1.sh` assumes this machine: Windows is built from
  WSL, Linux locally, the Mac on a Mac (`scripts/build-mac.sh`). In CI it splits into native jobs on
  Windows, Linux and macOS runners, with the same steps and the same per-step logs. That split is the real
  work; plan it together with going public.
- **Signing and publishing** stay behind the user's approval click (an environment with required reviewers).
  The updater key and the R2 credentials live only in that environment's secrets; no other job reads them.

## Knowing something is wrong

- A red release workflow notifies the user (GitHub's own email or app notifications).
- Each step uploads its log as an artifact (the logs `check-m1.sh` writes today), so a fix starts from the
  exact failure.

## An agent dispatched on a red step

- **Retry once first.** A red step re-runs once by itself, the local rule: a step that failed twice on one
  tree is a real failure; a pass on the retry is recorded as flaky and nothing is dispatched.
- **Dispatch.** A last job runs only when an earlier job failed twice: Anthropic's Claude Code GitHub Action,
  given the failing step's log and a prompt that follows this repo's rules: read the failing step's log
  first; reproduce it with that step's own command; a flake is said and nothing changed; a real failure is
  fixed on a new branch and opened as a pull request that says the cause and how the fix was checked.
- **Follow-up.** The user's own Claude Code sessions can subscribe to that pull request's activity and review
  or extend the fix.

## Guardrails

- **Never merges, signs or publishes.** The agent opens a pull request and stops. The user merges; the
  release still waits for the approval click.
- **No secrets.** The agent's job has repository write for its branch and nothing else: no updater key, no R2
  credentials, no release environment.
- **Budget.** One agent per failing release commit; a cap on its turns; no new dispatch while one of its
  pull requests is open. (2026-10-30: another agent spawned 68 subagents in one session; the cap matters.)
- **Not for it to fix alone.** A red perf step on a shared runner is most often noise (CLAUDE.md: perf reds
  are measurements); a broken runner (full disk, missing toolchain) is not code. For those the agent reports
  and stops: it never raises a budget or edits a test to pass.
