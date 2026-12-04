import { execFileSync, spawnSync } from 'node:child_process';
import { appendFileSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

import { affectedSpecs } from './affected-specs';
import { changedTests } from './changed-tests';
import type { GateReport } from './gate-reporter';
import { riskOrder } from './risk-order';
import { changedPaths, omittedFailures, shadowBase, shadowLedgerRow } from './shadow-result';

const started = Date.now();
const rawArgs = process.argv.slice(2);
let workers = 5;
if (rawArgs[0]?.startsWith('--workers=')) {
  const parsed = Number(rawArgs.shift()!.slice('--workers='.length));
  if (!Number.isInteger(parsed) || parsed < 1) {
    throw new Error(`e2e/gate.ts: invalid --workers value (${parsed})`);
  }
  workers = parsed;
}
const [dir, state, run, mode, key, env, burnBase, historical, ...scope] = rawArgs;
const config = [
  '--config',
  'playwright.e2e-build.config.ts',
  '--project=chromium',
  '--project=ai',
  '--project=phone',
  '--project=tablet',
  '--project=tablet-landscape',
];
if (historical !== '1') config.push('--grep-invert', '@historical-pixels\\b');

function playwright(name: string, args: string[], overrides: NodeJS.ProcessEnv = {}) {
  const report = resolve(dir, `${name}.json`);
  const result = spawnSync('bun', ['x', 'playwright', 'test', ...config, ...args], {
    stdio: 'inherit',
    env: {
      ...process.env,
      KALEM_E2E_GATE_REPORT: report,
      KALEM_E2E_GATE_STARTED: String(started),
      KALEM_E2E_PHASE_PATTERN: '',
      ...overrides,
    },
  });
  try {
    return { status: result.status ?? 1, report: JSON.parse(readFileSync(report, 'utf8')) as GateReport };
  } catch {
    throw new Error(`Playwright did not report ${name} (exit ${result.status ?? result.signal})`);
  }
}

function readOrEmpty(path: string) {
  try {
    return readFileSync(path, 'utf8');
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code !== 'ENOENT') throw error;
    return '';
  }
}

const REQUIRED_PROJECTS = ['chromium', 'ai', 'phone', 'tablet', 'tablet-landscape'] as const;
const projectMatchesFile = (project: string, file: string) =>
  file.startsWith('ai/')
    ? project === 'ai'
    : file.startsWith('phone/')
      ? project === 'phone'
      : file.startsWith('tablet/')
        ? project === 'tablet' || project === 'tablet-landscape'
        : project === 'chromium';

const inventory = playwright('e2e-inventory', ['--list', '--reporter=./e2e/gate-reporter.ts']);
const { tests } = inventory.report;
if (inventory.status || inventory.report.errors || new Set(tests.map((test) => test.id)).size !== tests.length ||
    REQUIRED_PROJECTS.some((project) => !tests.some((test) => test.project === project)) ||
    tests.some((test) => !projectMatchesFile(test.project, test.file))) {
  throw new Error('could not verify the Chromium, AI, phone, and tablet test inventory');
}

let paths: string[] | null = null;
let comparedWith: string | null = null;
try {
  const base = shadowBase(dir, readOrEmpty(join(state, 'history.tsv')), mode, key, env);
  if (base) {
    comparedWith = base.run;
    paths = changedPaths(base.previous, base.current);
    const git = (...args: string[]) => execFileSync('git', args, { encoding: 'utf8', maxBuffer: 64 << 20 });
    if (git('ls-files', '--unmerged', '--', ...scope)) paths = null;
    if (paths) {
      const staged = git('diff', '--cached', '--name-status', '-z', '--no-renames', 'HEAD', '--', ...scope)
        .split('\0').slice(0, -1);
      const statuses = staged.filter((_, i) => i % 2 === 0);
      const names = staged.filter((_, i) => i % 2 === 1);
      if (statuses.includes('A') && statuses.includes('D') && names.some((path) => !paths!.includes(path))) paths = null;
      else paths = [...new Set([...paths, ...names])].sort();
    }
  }
} catch (error) {
  console.log(`e2e shadow: ${String(error)}`);
  paths = null;
}

const files = [...new Set(tests.map((test) => test.file))].sort();
const selection = affectedSpecs(paths, files);
const selected = new Set(selection.specs);

let changed: GateReport['tests'] = [];
try {
  if (burnBase) changed = changedTests(burnBase, tests);
} catch (error) {
  console.log(`e2e: could not find changed tests: ${String(error)}`);
}

const omittedChanged = changed.filter((test) => !selected.has(test.file));
omittedChanged.forEach((test) => selected.add(test.file));

const forceFull = mode !== 'commit' || historical === '1' || process.env.KALEM_E2E_FULL === '1';
const forceFullReason = mode !== 'commit'
  ? `mode=${mode} requires full suite`
  : historical === '1'
    ? 'historical/full run requires full suite'
    : 'KALEM_E2E_FULL=1';
const filtered = !forceFull && !selection.full && selected.size < files.length;
const allPhases = riskOrder(tests, new Set(changed.map((test) => test.id)), selected);
const phases = filtered ? allPhases.filter((phase) => phase.name !== 'rest') : allPhases;
const plannedTests = phases.flatMap((phase) => phase.tests);
const selectionReason = forceFull ? `${forceFullReason} (${selection.reason})` : selection.reason;
console.log(
  filtered
    ? `e2e affected: filtered (${selected.size}/${files.length} specs, ${plannedTests.length}/${tests.length} tests). ${selectionReason}`
    : `e2e affected: full (${files.length} specs, ${tests.length} tests). ${selectionReason}`,
);

const out = process.env.KALEM_E2E_OUT ?? 'test-results';
const html = process.env.KALEM_E2E_REPORT ?? 'playwright-report';
const failed = new Set<string>();
const finished = new Set<string>();
let firstResultMs: number | null = null;
let previewOnly = false;
let red = false;
let complete = plannedTests.length > 0;
for (const [index, phase] of phases.entries()) {
  const last = index === phases.length - 1;
  const output = last ? out : `${out}-${phase.name}`;
  const args = [`--workers=${workers}`, '--update-snapshots=none', '--reporter=list,html,./e2e/gate-reporter.ts'];
  const pattern = join(dir, `${phase.name}-pattern.txt`);
  const needsGrep = filtered || phases.length > 1;
  if (needsGrep) writeFileSync(pattern, `^(?:${phase.patterns.join('|')})`);
  console.log(`e2e: ${phase.name}, ${phase.tests.length} tests`);
  writeFileSync(join(dir, `${last ? 'main' : phase.name}-output`), output);
  try {
    const actual = playwright(`e2e-${phase.name}`, args, {
      KALEM_E2E_OUT: output,
      PLAYWRIGHT_HTML_OPEN: 'never',
      PLAYWRIGHT_HTML_OUTPUT_DIR: last ? html : `${html}-${phase.name}`,
      KALEM_E2E_PREVIEW_ONLY: previewOnly ? '1' : '',
      KALEM_E2E_PHASE_PATTERN: needsGrep ? pattern : '',
    });
    red ||= actual.status !== 0;
    const ids = new Set(actual.report.tests.map((test) => test.id));
    if (actual.report.errors || ids.size !== phase.tests.length || !phase.tests.every((test) => ids.has(test.id))) {
      console.log(`e2e: ${phase.name} did not report the planned inventory or had a runner error`);
      complete = false;
    }
    actual.report.failed.forEach((id) => failed.add(id));
    actual.report.finished.forEach((id) => finished.add(id));
    firstResultMs ??= actual.report.firstResultMs;
    if (actual.report.firstResultMs !== null && !actual.report.errors) previewOnly = true;
  } catch (error) {
    console.log(String(error));
    complete = false;
  }
}

complete &&= plannedTests.every((test) => finished.has(test.id));
const omittedSpecs = files.filter((file) => !selected.has(file));
const omitted = omittedFailures(tests, selected, failed);
const ledger = join(state, 'e2e-shadow.tsv');
const first = !readOrEmpty(ledger).split('\n').some((line) => {
  const [, oldMode, oldKey, oldHistorical] = line.split('\t');
  return mode === oldMode && key === oldKey && historical === oldHistorical;
});
const verdict = red || !complete || failed.size > 0 ? 'FAIL' : 'PASS';
const summary = {
  run, mode, key, historical, first, comparedWith, paths,
  selection: { ...selection, specs: [...selected].sort() },
  filtered, plannedTests: plannedTests.length, totalTests: tests.length,
  firstResultMs, complete, verdict,
  phases: phases.map(({ name, tests: phaseTests }) => ({ name, tests: phaseTests.length })),
  omittedSpecs, omittedFailures: omitted, omittedChanged,
};
writeFileSync(join(dir, 'e2e-shadow.json'), JSON.stringify(summary, null, 2) + '\n');
appendFileSync(ledger, shadowLedgerRow({
  ...summary, full: !filtered, selectedCount: filtered ? selected.size : files.length,
  specCount: files.length,
}));
console.log(
  `e2e affected: ${filtered ? `ran ${plannedTests.length}/${tests.length} tests` : `ran full ${tests.length} tests`}; `
  + `${omitted.length} omitted failure(s), ${omittedChanged.length} omitted changed test(s); inventory ${complete ? 'complete' : 'incomplete'}`,
);
process.exitCode = verdict === 'PASS' ? 0 : 1;
