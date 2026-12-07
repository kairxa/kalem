import { execFileSync, spawnSync } from 'node:child_process';

import { changedTests } from './changed-tests';

const CONFIG = 'playwright.e2e-build.config.ts';
const PROJECTS = ['--project=chromium', '--project=ai', '--project=phone', '--project=tablet', '--project=tablet-landscape'];
const FILTER = process.argv.includes('--historical') ? [] : ['--grep-invert', '@historical-pixels\\b'];
const REPEATS = 10;
const BUDGET = 400;

function baseRef(): string | null {
  if (process.env.KALEM_BURN_IN_BASE) return process.env.KALEM_BURN_IN_BASE;
  try {
    return execFileSync('git', ['rev-parse', '-q', '--verify', '@{upstream}'], { encoding: 'utf8' }).trim();
  } catch {
    return null;
  }
}

interface Spec {
  file: string;
  line: number;
  title: string;
}
interface Suite {
  specs?: Spec[];
  suites?: Suite[];
}

function listTests(): Spec[] {
  const r = spawnSync('bun', ['x', 'playwright', 'test', '--list', '--reporter=json', '--config', CONFIG, ...PROJECTS, ...FILTER], {
    encoding: 'utf8',
    maxBuffer: 256 << 20,
  });
  if (r.status !== 0) throw new Error(`playwright --list failed:\n${r.stderr}`);
  const report = JSON.parse(r.stdout.slice(r.stdout.indexOf('{'))) as { suites: Suite[] };
  const out: Spec[] = [];
  const walk = (s: Suite) => {
    for (const sp of s.specs ?? []) out.push({ file: sp.file, line: sp.line, title: sp.title });
    for (const c of s.suites ?? []) walk(c);
  };
  report.suites.forEach(walk);
  return out;
}

const base = baseRef();
if (!base) {
  console.log('burn-in: no upstream branch to compare with: nothing to burn in');
  process.exit(0);
}
const picked = changedTests(base, listTests());
if (!picked.length) {
  console.log(`burn-in: no new or changed tests since ${base.slice(0, 10)}`);
  process.exit(0);
}
const titles = [...new Set(picked.map((t) => t.title))];
const relFiles = [...new Set(picked.map((t) => t.file))];
const files = relFiles.map((f) => `e2e/${f}`);
const runProjects = [...new Set(relFiles.flatMap((f) => {
  if (f.startsWith('phone/')) return ['--project=phone'];
  if (f.startsWith('tablet/')) return ['--project=tablet', '--project=tablet-landscape'];
  if (f.startsWith('ai/')) return ['--project=ai'];
  return ['--project=chromium'];
}))];
const repeats = picked.length * REPEATS <= BUDGET ? REPEATS : Math.max(3, Math.floor(BUDGET / picked.length));
console.log(`burn-in: ${picked.length} new or changed test(s) in ${files.length} file(s) since ${base.slice(0, 10)}, ${repeats} times each at 5 workers${repeats < REPEATS ? ` (fewer than ${REPEATS}: over the ${BUDGET}-run budget)` : ''}`);
for (const t of picked.slice(0, 40)) console.log(`  ${t.file}:${t.line}  ${t.title}`);
if (picked.length > 40) console.log(`  … and ${picked.length - 40} more`);
const escape = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
const run = spawnSync(
  'bun',
  ['x', 'playwright', 'test', '--config', CONFIG, ...runProjects, ...FILTER, '--workers=5', `--repeat-each=${repeats}`, '--update-snapshots=none', '-g', titles.map(escape).join('|'), ...files],
  {
    stdio: 'inherit',
    env: { ...process.env, KALEM_E2E_OUT: `${process.env.KALEM_E2E_OUT ?? 'test-results'}/burn-in`, KALEM_E2E_REPORT: `${process.env.KALEM_E2E_REPORT ?? 'playwright-report'}-burn-in` },
  },
);
process.exit(run.status ?? 1);
