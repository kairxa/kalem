# Decision records: Sync E4, commits 2a through 2c-3

This folder holds one short record per landed commit, written for an agent
reader that must change the sync code without re-deriving the rationale.
Each record follows the same format, and cites by file and symbol name,
never by line number.

## Why this folder exists

The rationale for E4 lived in scratch files outside the repo (under
the housekeeping backup's e4 lanes), and every commit needed fresh
code maps because line numbers go stale. These records keep the decisions
beside the code they govern, in `docs/decisions/`, landed as one
housekeeping batch after 2c.

## Record format

Each file covers five things:

1. **Context**: the commit hash, the branch, and the one-paragraph goal.
2. **What was decided**: the behaviour, with the symbols an agent would
   search for.
3. **Alternatives rejected**: what was considered, and why it lost.
4. **User calls**: Q-numbers with their answers and dates, so a later
   agent knows what is maintainer-settled and must not be re-asked. An
   answer settled in review is labelled as a Fable or Claude call, never
   as the user's.
5. **Invariants and pins**: the key invariants, and the test names that
   go red when each invariant breaks.

Conventions: prose uses the Oxford comma, cites symbols in code spans,
and never uses the banned voice words. Where a Q-answer is inferred
from the amendments rather than quoted from a user message, the record
says so under its own "Unchecked" note.

## Index

| File | Commit | Subject |
|---|---|---|
| `e4-2a-shared-handle.md` | `a761e68` | One shared handle, and no large read under the lock |
| `e4-2b-1-keyless-seed.md` | `2910f68` (L10, precursor) and `84ad62c` | The sync store, the device-file owner, the keyless seed, and `before_sync` |
| `e4-2b-2-lanes-snapshot.md` | `924d943` | The sync lanes and the snapshot types |
| `e4-2b-3-worker.md` | `6deddd3` | The sync worker |
| `e4-2b-4-binding.md` | `e6f0d6a` | Binding, turn on and join, Get a book, the audit, and two profiles |
| `e4-l15-first-cover.md` | `ca93b4a` | The first rename after a download no longer asks |
| `e4-2c-1-account-thread.md` | `916fa64` (step 0, precursor) and `ae73549` | The account store, registry, and thread |
| `e4-2c-2-auth-flows.md` | `695f963` | The auth flows |
| `e4-2c-3-books-openers.md` | `b0ea4d3` | Books, notices, sizes, the openers, and the web side |
| `e4-7-close.md` | `501629f` | Sync E4 desktop staging results, canary audit, and Windows NTFS proof |
| `e6-l6-enablement.md` | `ebacfd7f` | E6 L6 Synced History launch enablement: measured limits, rollout, and recovery verification |
| `platform-os-quirks.md` | `#36` | Desktop windowing, OS filesystem, export/import, AI provider, and Unicode UCD quirks |
| `sync-runtime-quirks.md` | `#36` | App-side Sync runtime, drop-order, OS network, and engine/crypto invariants |
| `frontend-and-tooling-quirks.md` | `#36` | Browser, Svelte 5, CodeMirror 6, Tauri web, Playwright, and CI gate quirks |

Precursors (L10, step 0) are folded into the record they gate with,
because each shared one gate run with its follower, and re-reading them
apart would mislead. Follow-up `37568ac` (the 2a timing setups sync
their 200 MB file before measuring, after two gate reds; the budget is
unchanged) is noted in the 2a record.
