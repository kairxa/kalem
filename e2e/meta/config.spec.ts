import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { affectedSpecs } from '../affected-specs';
import { expect, test } from '../fixtures';

const e2eRoot = dirname(dirname(fileURLToPath(import.meta.url)));

test('a stray test.only fails the run instead of narrowing it', ({}, testInfo) => {
  test.skip(!!process.env.PW_ALLOW_ONLY, 'PW_ALLOW_ONLY is set for local focus');
  expect(testInfo.config.forbidOnly).toBe(true);
});

test('Playwright never reuses a leftover Vite (static preview or dev server), for the plain and the AI server', () => {
  const text = readFileSync(join(e2eRoot, '../playwright.config.ts'), 'utf8');
  const reuse = [...text.matchAll(/reuseExistingServer:\s*(\w+)/g)].map((m) => m[1]);
  expect(reuse).toEqual(['false', 'false', 'false', 'false']);
  expect(text).toContain('env -u KALEM_AI');
  expect(text).toContain('KALEM_AI=1');
  expect(text).toContain('vite build --mode mock --config e2e/vite.e2e-build.config.ts');
  expect(text).toContain('vite preview --port');
});

test('affected-specs maps every real Plot and Names/Family consumer spec', () => {
  const listDir = (sub: string) =>
    readdirSync(join(e2eRoot, sub)).filter((f) => f.endsWith('.spec.ts')).map((f) => `${sub}/${f}`);
  const inventory = [...listDir('app'), ...listDir('ai'), ...listDir('meta')].sort();

  const plotSelection = new Set(affectedSpecs(['src/lib/plot/beats.ts'], inventory).specs);
  const namesSelection = new Set(affectedSpecs(['src/lib/names/family.ts'], inventory).specs);

  for (const spec of [...listDir('app'), ...listDir('ai')]) {
    const src = readFileSync(join(e2eRoot, spec), 'utf8');
    if (/helpers\/plot\b/.test(src)) {
      expect(plotSelection.has(spec), `${spec} imports helpers/plot but is missing from plotApp`).toBe(true);
    }
    if (/helpers\/family\b|\bopenNames\b|family-panel/.test(src)) {
      expect(namesSelection.has(spec), `${spec} uses family/names helpers but is missing from namesApp`).toBe(true);
    }
  }
});
