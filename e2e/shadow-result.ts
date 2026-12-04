import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

import type { GateTest } from './gate-reporter';

function manifest(input: string, key: string): Map<string, string> {
  const digest = createHash('sha256').update(input).digest('hex');
  if (!key.startsWith(`${digest}-`)) throw new Error('input manifest does not match its gate key');

  const files = new Map<string, string>();
  for (const line of input.split('\n').slice(0, -1)) {
    const row = line.match(/^([^\t\r]+)\t(\d{6} [0-9a-f]{40,64})$/);
    if (!row || files.has(row[1])) throw new Error('input manifest contains an unresolved path');
    files.set(row[1], row[2]);
  }
  return files;
}

export function shadowBase(dir: string, history: string, mode: string, key: string, env: string) {
  const current = manifest(readFileSync(join(dir, 'e2e-inputs.tsv'), 'utf8'), key);
  const checked = new Set<string>();
  for (const row of history.trimEnd().split('\n').reverse()) {
    const [oldKey, oldMode, run, step, result] = row.split('\t');
    if (step !== 'playwright e2e' || oldMode !== mode || !oldKey.endsWith(`-${env}`)) continue;
    if (checked.has(oldKey) || (result !== 'PASS' && result !== 'FAIL')) continue;
    checked.add(oldKey);
    if (result !== 'PASS' || !/^\d{8}T\d{6}Z-\d+$/.test(run)) continue;
    try {
      const previous = manifest(readFileSync(join(dir, '..', run, 'e2e-inputs.tsv'), 'utf8'), oldKey);
      return { run, previous, current };
    } catch {
    }
  }
  return null;
}

export function changedPaths(previous: Map<string, string>, current: Map<string, string>): string[] | null {
  const touched = [...previous.keys()].filter((path) => previous.get(path) !== current.get(path));
  const removed = touched.filter((path) => !current.has(path));
  const added = [...current.keys()].filter((path) => !previous.has(path));

  if (removed.length && added.length) {
    for (const path of removed) {
      const blob = previous.get(path);
      if (added.filter((name) => current.get(name) === blob).length !== 1 ||
          removed.filter((name) => previous.get(name) === blob).length !== 1) return null;
    }
  }
  return [...touched, ...added];
}

export function omittedFailures(tests: GateTest[], selected: Set<string>, failed: Set<string>) {
  return tests.filter((test) => !selected.has(test.file) && failed.has(test.id));
}

export function shadowLedgerRow(summary: {
  run: string; mode: string; key: string; historical: string; first: boolean;
  comparedWith: string | null; full: boolean; selectedCount: number; specCount: number;
  firstResultMs: number | null; complete: boolean; verdict: string;
  omittedFailures: GateTest[]; omittedChanged: GateTest[];
}) {
  return [
    summary.run, summary.mode, summary.key, summary.historical, Number(summary.first), summary.comparedWith ?? '-',
    Number(summary.full), summary.selectedCount, summary.specCount, summary.firstResultMs ?? '-',
    Number(summary.complete), summary.verdict, JSON.stringify(summary.omittedFailures), JSON.stringify(summary.omittedChanged),
  ].join('\t') + '\n';
}
