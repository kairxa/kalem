import { describe, expect, it } from 'vitest';

import { affectedSpecs } from '../e2e/affected-specs';
import { riskOrder } from '../e2e/risk-order';
import { changedPaths, omittedFailures, shadowLedgerRow } from '../e2e/shadow-result';

const specs = [
  ...[
    'alpha2', 'beats', 'codex', 'codex-cast', 'codex-boards', 'conflicts', 'context', 'family', 'flows', 'focus', 'fonts', 'format', 'glass',
    'help', 'history', 'inspector', 'names', 'noai', 'outliner', 'paragraphs', 'plan', 'plan-walk', 'platform',
    'plot', 'plot-first', 'polish', 'settings', 'spine', 'sync-account', 'sync-attention', 'sync-capability',
    'sync-notices', 'sync-pill', 'themes', 'titlebar', 'ui-batch', 'updates', 'views', 'visual', 'writing',
  ].map((name) => `app/${name}.spec.ts`),
  ...['a11y', 'ask', 'flavour', 'settings-ai', 'sync-banner', 'visual'].map((name) => `ai/${name}.spec.ts`),
  'meta/baselines.spec.ts', 'meta/config.spec.ts',
];

describe('affected specs', () => {
  it('picks Sync in both flavours, the shared consumers and the sentinels', () => {
    const selection = affectedSpecs(['src/lib/sync/books.ts', 'src/lib/ipc/types/sync-commands.ts'], specs);
    expect(selection.full).toBe(false);
    expect(selection.specs).toEqual([
      'ai/a11y.spec.ts', 'ai/flavour.spec.ts', 'ai/settings-ai.spec.ts', 'ai/sync-banner.spec.ts', 'ai/visual.spec.ts',
      'app/alpha2.spec.ts', 'app/conflicts.spec.ts', 'app/flows.spec.ts', 'app/focus.spec.ts', 'app/help.spec.ts',
      'app/history.spec.ts', 'app/noai.spec.ts', 'app/settings.spec.ts', 'app/sync-account.spec.ts',
      'app/sync-attention.spec.ts', 'app/sync-capability.spec.ts', 'app/sync-notices.spec.ts', 'app/sync-pill.spec.ts',
      'app/titlebar.spec.ts', 'app/updates.spec.ts', 'app/visual.spec.ts', 'meta/baselines.spec.ts', 'meta/config.spec.ts',
    ]);
  });

  it('picks Sync + Help specs for Sync help/guide files and Help specs for general help/guide files', () => {
    const syncGuide = affectedSpecs(['src-tauri/resources/guide/en/13-sync.md', 'src/lib/help/entries-sync.json'], specs);
    expect(syncGuide.full).toBe(false);
    expect(syncGuide.specs).toContain('app/sync-account.spec.ts');
    expect(syncGuide.specs).toContain('app/help.spec.ts');
    expect(syncGuide.specs).toContain('app/polish.spec.ts');
    expect(syncGuide.specs).toContain('app/ui-batch.spec.ts');
    expect(syncGuide.specs).not.toContain('app/paragraphs.spec.ts');

    const generalHelp = affectedSpecs(['src/lib/help/entries.json', 'src-tauri/resources/guide/id/01-start.md'], specs);
    expect(generalHelp.full).toBe(false);
    expect(generalHelp.specs).toEqual([
      'ai/a11y.spec.ts', 'ai/flavour.spec.ts', 'ai/settings-ai.spec.ts', 'ai/visual.spec.ts',
      'app/alpha2.spec.ts', 'app/help.spec.ts', 'app/noai.spec.ts', 'app/polish.spec.ts', 'app/settings.spec.ts',
      'app/sync-attention.spec.ts', 'app/sync-capability.spec.ts', 'app/ui-batch.spec.ts', 'app/visual.spec.ts',
      'meta/baselines.spec.ts', 'meta/config.spec.ts',
    ]);
  });

  it('picks all AI specs + sentinels + meta for AI-only files', () => {
    const ai = affectedSpecs(['src/lib/ai/store.svelte.ts', 'src/lib/ipc/types/ai-commands.ts', 'src-tauri/resources/ai/prompt.txt'], specs);
    expect(ai.full).toBe(false);
    expect(ai.specs).toEqual([
      'ai/a11y.spec.ts', 'ai/ask.spec.ts', 'ai/flavour.spec.ts', 'ai/settings-ai.spec.ts', 'ai/sync-banner.spec.ts', 'ai/visual.spec.ts',
      'app/noai.spec.ts', 'meta/baselines.spec.ts', 'meta/config.spec.ts',
    ]);
  });

  it('picks Names/Family, Plot/Beats, and Theme fixture consumers narrowly', () => {
    const names = affectedSpecs(['src-tauri/resources/names.v1.json'], specs);
    expect(names.full).toBe(false);
    expect(names.specs).toContain('app/names.spec.ts');
    expect(names.specs).toContain('app/family.spec.ts');
    expect(names.specs).toContain('app/plan.spec.ts');
    expect(names.specs).toContain('app/themes.spec.ts');
    expect(names.specs).toContain('app/format.spec.ts');
    expect(names.specs).toContain('app/glass.spec.ts');
    expect(names.specs).not.toContain('app/paragraphs.spec.ts');

    const plot = affectedSpecs(['src-tauri/resources/beats.v1.json', 'src/lib/plot/beats.ts'], specs);
    expect(plot.full).toBe(false);
    expect(plot.specs).toContain('app/beats.spec.ts');
    expect(plot.specs).toContain('app/plot.spec.ts');
    expect(plot.specs).toContain('app/context.spec.ts');
    expect(plot.specs).toContain('app/inspector.spec.ts');
    expect(plot.specs).toContain('app/spine.spec.ts');
    expect(plot.specs).toContain('app/outliner.spec.ts');
    expect(plot.specs).not.toContain('app/paragraphs.spec.ts');

    const themes = affectedSpecs(['e2e/fixtures/themes/custom.json'], specs);
    expect(themes.full).toBe(false);
    expect(themes.specs).toContain('app/themes.spec.ts');
    expect(themes.specs).toContain('app/glass.spec.ts');
    expect(themes.specs).not.toContain('app/paragraphs.spec.ts');

    const mobileInventory = [...specs, 'app/apple-layouts.spec.ts', 'phone/mobile.spec.ts', 'tablet/tablet.spec.ts'];
    const mobile = affectedSpecs(['src/lib/mobile/styles/chrome.css'], mobileInventory);
    expect(mobile.full).toBe(false);
    expect(mobile.specs).toContain('phone/mobile.spec.ts');
    expect(mobile.specs).toContain('tablet/tablet.spec.ts');
    expect(mobile.specs).toContain('app/apple-layouts.spec.ts');
    expect(mobile.specs).not.toContain('app/paragraphs.spec.ts');
  });

  it('keeps sentinels and meta for non-runtime unit tests, docs, and non-chromium/ai e2e folders', () => {
    const nonRuntime = affectedSpecs([
      'src/dev/example.test.ts', 'src/lib/ipc/example.md', 'e2e/example.md', 'e2e/review/example.spec.ts', 'e2e/perf/example.spec.ts', 'e2e/qa/example.spec.ts',
    ], specs);
    expect(nonRuntime.full).toBe(false);
    expect(nonRuntime.specs).toEqual(['ai/flavour.spec.ts', 'app/noai.spec.ts', 'meta/baselines.spec.ts', 'meta/config.spec.ts']);
  });

  it('picks the listed Titlebar consumers and all AI specs', () => {
    const selection = affectedSpecs(['src/lib/components/titlebar/Titlebar.svelte'], specs);
    expect(selection.full).toBe(false);
    expect(selection.specs).toEqual(specs.filter((file) => ![
      'app/beats.spec.ts', 'app/codex.spec.ts', 'app/codex-cast.spec.ts', 'app/codex-boards.spec.ts', 'app/conflicts.spec.ts', 'app/context.spec.ts',
      'app/family.spec.ts', 'app/format.spec.ts', 'app/help.spec.ts', 'app/history.spec.ts',
      'app/inspector.spec.ts', 'app/names.spec.ts', 'app/outliner.spec.ts', 'app/paragraphs.spec.ts',
      'app/plan.spec.ts', 'app/plan-walk.spec.ts', 'app/plot.spec.ts', 'app/plot-first.spec.ts',
      'app/spine.spec.ts', 'app/sync-account.spec.ts', 'app/sync-attention.spec.ts', 'app/ui-batch.spec.ts',
    ].includes(file)).sort());
  });

  it('includes direct specs and snapshot owners, and falls back when an owner is missing', () => {
    const snapshot = 'e2e/__screenshots__/ai/visual.spec.ts/review-example.png';
    const inventory = [...specs, 'app/sample.spec.ts'];
    expect(affectedSpecs([snapshot, 'e2e/app/sample.spec.ts'], inventory).specs).toEqual([
      'ai/flavour.spec.ts', 'ai/visual.spec.ts', 'app/noai.spec.ts', 'app/sample.spec.ts',
      'meta/baselines.spec.ts', 'meta/config.spec.ts',
    ]);
    expect(affectedSpecs([snapshot], specs.filter((file) => file !== 'ai/visual.spec.ts')).full).toBe(true);
  });

  it.each([
    'src/App.svelte', 'src/app.css', 'src/lib/i18n/en.json', 'src/new-place.ts',
    'e2e/meta/shared-ledger.ts', 'e2e/helpers/shared-setup.ts', 'playwright.config.ts',
  ])('picks all specs for %s', (path) => {
    expect(affectedSpecs([path], specs)).toMatchObject({ full: true, specs: [...specs].sort() });
  });

  it('picks all specs without a verified base or empty path list and keeps both sides of an exact rename', () => {
    expect(affectedSpecs(null, specs).full).toBe(true);
    expect(affectedSpecs([], specs).full).toBe(true);
    const before = new Map([['src/lib/sync/old.ts', 'blob']]);
    expect(changedPaths(before, new Map([['src/lib/sync/new.ts', 'blob']]))).toEqual([
      'src/lib/sync/old.ts', 'src/lib/sync/new.ts',
    ]);
    expect(changedPaths(before, new Map([['src/lib/sync/new.ts', 'changed blob']]))).toBeNull();
  });
});

function test(id: string, file: string, title = id) {
  return { id, project: file.startsWith('ai/') ? 'ai' : 'chromium', file, line: 1, title, titles: [title] };
}

it('puts changed cases first, then affected specs, then every remaining case once', () => {
  const file = 'app/titlebar.spec.ts';
  const tests = [
    test('rest', 'app/paragraphs.spec.ts'), test('affected', file), test('changed', file),
    test('other changed', 'ai/ask.spec.ts', 'ask › answer?'), test('other rest', 'ai/ask.spec.ts'),
  ];
  const phases = riskOrder(tests, new Set(['changed', 'other changed']), new Set([file]));
  expect(phases.map(({ name, tests: cases }) => [name, cases.map(({ id }) => id)])).toEqual([
    ['changed', ['changed', 'other changed']], ['affected', ['affected']], ['rest', ['rest', 'other rest']],
  ]);
  const grep = new RegExp(`^(?:${phases[0].patterns.join('|')})`);
  expect(grep.test('chromium app/titlebar.spec.ts changed @motion')).toBe(true);
  expect(grep.test('ai ai/ask.spec.ts ask › answer?')).toBe(true);
  expect(grep.test('ai ai/ask.spec.ts ask › answer')).toBe(false);
});

it('keeps separate grep patterns when one spec runs in multiple projects', () => {
  const file = 'tablet/tablet.spec.ts';
  const portrait = { id: 'p1', project: 'tablet', file, line: 1, title: 'portrait', titles: ['portrait'] };
  const landscape = { id: 'l1', project: 'tablet-landscape', file, line: 1, title: 'landscape', titles: ['landscape'] };
  const phases = riskOrder([portrait, landscape], new Set(['p1', 'l1']), new Set([file]));
  expect(phases).toHaveLength(1);
  const grep = new RegExp(`^(?:${phases[0].patterns.join('|')})`);
  expect(grep.test('tablet tablet/tablet.spec.ts portrait')).toBe(true);
  expect(grep.test('tablet-landscape tablet/tablet.spec.ts landscape')).toBe(true);
});

it('writes an unexpected failure outside the map into the shadow ledger', () => {
  const outside = test('miss', 'ai/ask.spec.ts', 'a title with\ta tab');
  const inside = test('hit', 'app/titlebar.spec.ts');
  const omitted = omittedFailures([inside, outside, test('passed', outside.file)], new Set([inside.file]), new Set(['hit', 'miss']));
  const row = shadowLedgerRow({
    run: 'a run', mode: 'commit', key: 'input key', historical: '0', first: true, comparedWith: 'a base',
    full: false, selectedCount: 1, specCount: 2, firstResultMs: 123, complete: true, verdict: 'FAIL',
    omittedFailures: omitted, omittedChanged: [],
  }).trimEnd().split('\t');
  expect(row.slice(4, 12)).toEqual(['1', 'a base', '0', '1', '2', '123', '1', 'FAIL']);
  expect(JSON.parse(row[12])).toEqual([outside]);
});
