---
name: kalem-review
description: How to review Kalem code or a technical design, and how to triage findings by severity × likelihood. Use when writing a review brief, reviewing a commit or technical design, or deciding which findings block a landing.
---

# Kalem review and triage

For Sync code, also apply [kalem-legibility](../kalem-legibility/SKILL.md). For security, crypto, auth/TLS, signature-verification, or destructive data-safety paths, run [kalem-skeptic](../kalem-skeptic/SKILL.md) in a fresh independent context. For visual critique, use [kalem-design-review](../kalem-design-review/SKILL.md).

## Writing a review

- Review code by commit hash with `git show <hash>` or `git show <hash>:<path>`. For a technical design, cite the version of the brief. Keep this review read-only and use existing test evidence.
- Tag every claim **[read]** (seen in the code), **[inferred]** (reasoned from it) or **unchecked**.
- Give each finding a file:line, a concrete scenario, a fix, and its **severity** and **likelihood** (below).
- End with a verdict (**land now**, **land after these fixes**, **don't land**) and a "Not checked" list. No style nits.

## Score findings by severity × likelihood

| | Severity (S) | Likelihood (L) |
|---|---|---|
| 9–10 | lost or duplicated writing, a leak, a raised bill | |
| 8–10 | | normal use: most writers, regularly |
| 6–8 | a stuck book, a needed user action, a drained request allowance | |
| 4–7 | | uncommon but plausible: several devices, sleep or clock changes, a flaky network, a restore |
| 3–5 | slower or noisier | |
| 1–3 | | needs a buggy or lying server, or an exotic race |
| 1–2 | cosmetic | |

Judge likelihood in real writing sessions. The simulator deliberately exercises rare faults.

Multiply severity by likelihood.
- **Blocks the landing:** lost work at any likelihood, or a score of 40 or more.
- **Fixed before Sync ships** (one launch backlog, fixed in batches): 11–39.
- **Noted only:** 10 or less. Add it as a simulator fault if that's cheap.
- **Security is never discounted by likelihood:** a privacy, credential or billing finding is fixed before launch,
  because an attacker makes it likely.

## After the review

- A round of path fixes gets no second reviewer: the commit gate, the grids and the exam check it. A round that
  changes a design is re-checked.
- If the second review of an area finds new blockers, stop patching: find the simplest design that is right by
  construction (consult a second model on it), then build that.
- When a reviewer finds a class of bug, add it to the simulator once, so it is caught by the sim instead of by every
  later review.
