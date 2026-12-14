import { existsSync, readFileSync, statSync } from 'node:fs';
import { dirname, relative, resolve } from 'node:path';
import ts from 'typescript';
import { describe, expect, it } from 'vitest';

import { affectedSpecs } from '../e2e/affected-specs';
import { riskOrder } from '../e2e/risk-order';
import { changedPaths, omittedFailures, shadowLedgerRow } from '../e2e/shadow-result';

const specs = [
  ...[
    'alpha2', 'batch3-polish', 'beats', 'codex', 'codex-cast', 'codex-boards', 'conflicts', 'context', 'family', 'flows', 'focus', 'fonts', 'format', 'glass',
    'help', 'history', 'inspector', 'names', 'noai', 'outliner', 'paragraphs', 'plan', 'plan-walk', 'platform',
    'plot', 'plot-first', 'polish', 'settings', 'spine', 'sync-account', 'sync-attention', 'sync-capability',
    'sync-notices', 'sync-pill', 'themes', 'titlebar', 'ui-batch', 'updates', 'views', 'visual', 'writing',
  ].map((name) => `app/${name}.spec.ts`),
  ...['a11y', 'ask', 'flavour', 'settings-ai', 'sync-banner', 'visual'].map((name) => `ai/${name}.spec.ts`),
  'meta/baselines.spec.ts', 'meta/config.spec.ts',
];

const extendedSpecs = [
  ...specs,
  'app/apple-layouts.spec.ts', 'app/binder.spec.ts', 'app/clips.spec.ts', 'app/compile.spec.ts', 'app/dates.spec.ts',
  'app/modal-isolation.spec.ts', 'app/publish.spec.ts', 'app/research.spec.ts', 'app/storyboard.spec.ts',
  'app/storyboard-canvas.spec.ts', 'app/timeline-align.spec.ts', 'app/timeline-focus.spec.ts',
  'phone/help.spec.ts', 'phone/mobile.spec.ts', 'phone/rooms-wave1.spec.ts', 'phone/storyboard.spec.ts',
  'phone/storyboard-canvas.spec.ts', 'phone/timeline-modal.spec.ts',
  'tablet/storyboard.spec.ts', 'tablet/storyboard-canvas.spec.ts', 'tablet/tablet.spec.ts',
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
      'app/batch3-polish.spec.ts', 'app/beats.spec.ts', 'app/codex.spec.ts', 'app/codex-cast.spec.ts', 'app/codex-boards.spec.ts', 'app/conflicts.spec.ts', 'app/context.spec.ts',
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

  it('narrows leaf Publish, Storyboard, Research, Timeline, and feature Help/Guide paths while failing closed on shared boot/mock seams', () => {
    const pub = affectedSpecs(['src/lib/publish/store.svelte.ts', 'src/dev/mock-publish.ts', 'src/lib/ipc/types/publish-commands.ts'], extendedSpecs);
    expect(pub.full).toBe(false);
    expect(pub.specs).toContain('app/publish.spec.ts');
    expect(pub.specs).toContain('app/compile.spec.ts');
    expect(pub.specs).toContain('app/binder.spec.ts');
    expect(pub.specs).toContain('app/storyboard.spec.ts');
    expect(pub.specs).toContain('ai/settings-ai.spec.ts');
    expect(pub.specs).not.toContain('app/paragraphs.spec.ts');

    const pubHelp = affectedSpecs(['src/lib/help/entries-publish.json', 'src-tauri/resources/guide/en/16-publish.md'], extendedSpecs);
    expect(pubHelp.full).toBe(false);
    expect(pubHelp.specs).toContain('app/publish.spec.ts');
    expect(pubHelp.specs).toContain('app/help.spec.ts');
    expect(pubHelp.specs).toContain('phone/help.spec.ts');
    expect(pubHelp.specs).not.toContain('app/paragraphs.spec.ts');

    const sbHelp = affectedSpecs(['src-tauri/resources/guide/id/15-storyboard.android.md'], extendedSpecs);
    expect(sbHelp.full).toBe(false);
    expect(sbHelp.specs).toContain('app/storyboard.spec.ts');
    expect(sbHelp.specs).toContain('phone/storyboard-canvas.spec.ts');
    expect(sbHelp.specs).toContain('app/help.spec.ts');
    expect(sbHelp.specs).toContain('phone/help.spec.ts');
    expect(sbHelp.specs).not.toContain('app/paragraphs.spec.ts');

    const sb = affectedSpecs([
      'src/lib/storyboard/sketch.ts',
      'src/lib/components/storyboard/SketchCanvas.svelte',
      'src/lib/ipc/types/PruneRoughsResult.ts',
      'src/lib/ipc/types/SpreadSeed.ts',
      'src/lib/ipc/types/UnusedRoughInfo.ts',
    ], extendedSpecs);
    expect(sb.full).toBe(false);
    expect(sb.specs).toContain('app/storyboard.spec.ts');
    expect(sb.specs).toContain('app/storyboard-canvas.spec.ts');
    expect(sb.specs).toContain('phone/storyboard.spec.ts');
    expect(sb.specs).toContain('tablet/storyboard-canvas.spec.ts');
    expect(sb.specs).toContain('app/publish.spec.ts');
    expect(sb.specs).toContain('app/conflicts.spec.ts');
    expect(sb.specs).not.toContain('app/paragraphs.spec.ts');

    const res = affectedSpecs(['src/lib/research/pdf.ts', 'src/lib/components/research/ClipSheet.svelte', 'src/dev/mock-research.ts'], extendedSpecs);
    expect(res.full).toBe(false);
    expect(res.specs).toContain('app/research.spec.ts');
    expect(res.specs).toContain('app/clips.spec.ts');
    expect(res.specs).toContain('phone/rooms-wave1.spec.ts');
    expect(res.specs).toContain('phone/mobile.spec.ts');
    expect(res.specs).toContain('tablet/tablet.spec.ts');
    expect(res.specs).not.toContain('app/paragraphs.spec.ts');

    const tl = affectedSpecs(['src/lib/timeline/tip.ts', 'src/lib/components/timeline/TimelineMap.svelte', 'src/dev/mock-timeline.ts', 'src/lib/ipc/types/CalendarConfig.ts'], extendedSpecs);
    expect(tl.full).toBe(false);
    expect(tl.specs).toContain('app/timeline-align.spec.ts');
    expect(tl.specs).toContain('app/timeline-focus.spec.ts');
    expect(tl.specs).toContain('app/dates.spec.ts');
    expect(tl.specs).toContain('app/modal-isolation.spec.ts');
    expect(tl.specs).toContain('phone/timeline-modal.spec.ts');
    expect(tl.specs).toContain('tablet/tablet.spec.ts');
    expect(tl.specs).not.toContain('app/paragraphs.spec.ts');

    for (const seam of [
      'src/lib/publish/hooks.ts',
      'src/lib/publish/capabilities.svelte.ts',
      'src/lib/publish-hooks.ts',
      'src/lib/storyboard/index.ts',
      'src/lib/storyboard/ast.ts',
      'src/lib/storyboard/classify.ts',
      'src/lib/storyboard/defaultMode.ts',
      'src/lib/storyboard/engine.ts',
      'src/lib/storyboard/mask.ts',
      'src/lib/storyboard/sheet.ts',
      'src/lib/components/storyboard/StoryboardHost.svelte',
      'src/lib/components/storyboard/ComicMarginHost.svelte',
      'src/lib/components/research/ResearchSection.svelte',
      'src/lib/components/research/drop.ts',
      'src/lib/research/opens.ts',
      'src/lib/timeline/layout.ts',
      'src/lib/timeline/text.ts',
      'src/dev/mock-research-files.ts',
    ]) {
      expect(affectedSpecs([seam], extendedSpecs).full, `${seam} must fail closed`).toBe(true);
    }
  });

  it('keeps static boot, mobile boot, and mock entrypoint import closures fail-closed except explicitly allowlisted seams', () => {
    const repoRoot = process.cwd();
    const resolveExts = ['', '.ts', '.svelte', '.js', '.json', '.css', '/index.ts', '/index.js'];
    const aliases: Record<string, readonly string[]> = {
      '$kalem-ai': ['src/lib/ai/hooks.ts', 'src/lib/ai-off/hooks.ts'],
      '$kalem-ai-mock': ['src/dev/mock-ai.ts', 'src/dev/mock-ai-off.ts'],
    };
    const unresolved: string[] = [];
    const resolveDep = (fromFile: string, spec: string): string[] => {
      const cleaned = spec.split('?')[0];
      if (cleaned in aliases) return [...aliases[cleaned]];
      if (!cleaned.startsWith('.') && !cleaned.startsWith('$')) return [];
      const base = resolve(dirname(resolve(repoRoot, fromFile)), cleaned);
      for (const ext of resolveExts) {
        const cand = base + ext;
        if (existsSync(cand) && statSync(cand).isFile()) {
          return [relative(repoRoot, cand).replace(/\\/g, '/')];
        }
      }
      unresolved.push(`${fromFile} -> ${spec}`);
      return [];
    };
    const valueImportsOf = (file: string): string[] => {
      const raw = readFileSync(resolve(repoRoot, file), 'utf8');
      const code = file.endsWith('.svelte')
        ? [...raw.matchAll(/<script\b[^>]*>([\s\S]*?)<\/script>/gi)].map((m) => m[1]).join('\n')
        : raw;
      const sf = ts.createSourceFile(file, code, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
      const out: string[] = [];
      for (const stmt of sf.statements) {
        if (ts.isImportDeclaration(stmt) && ts.isStringLiteral(stmt.moduleSpecifier)) {
          const clause = stmt.importClause;
          if (clause) {
            if (clause.isTypeOnly) continue;
            if (!clause.name && clause.namedBindings && ts.isNamedImports(clause.namedBindings)) {
              const elts = clause.namedBindings.elements;
              if (elts.length > 0 && elts.every((e) => e.isTypeOnly)) continue;
            }
          }
          out.push(...resolveDep(file, stmt.moduleSpecifier.text));
        } else if (ts.isExportDeclaration(stmt) && stmt.moduleSpecifier && ts.isStringLiteral(stmt.moduleSpecifier)) {
          if (stmt.isTypeOnly) continue;
          if (stmt.exportClause && ts.isNamedExports(stmt.exportClause)) {
            const elts = stmt.exportClause.elements;
            if (elts.length > 0 && elts.every((e) => e.isTypeOnly)) continue;
          }
          out.push(...resolveDep(file, stmt.moduleSpecifier.text));
        }
      }
      return out;
    };
    const staticClosure = (entries: readonly string[]): string[] => {
      const seen = new Set<string>();
      const queue = [...entries];
      while (queue.length > 0) {
        const current = queue.shift()!;
        if (seen.has(current)) continue;
        seen.add(current);
        if (!/\.(ts|svelte|js)$/.test(current)) continue;
        for (const dep of valueImportsOf(current)) {
          if (!seen.has(dep)) queue.push(dep);
        }
      }
      return [...seen].sort();
    };

    const BOOT_ALLOWLIST: Record<string, string> = {
      'src/lib/ai/hooks.ts': 'pre-existing AI hooks seam mapped via AI_PATH (runs all ai/ specs)',
      'src/lib/components/titlebar/Titlebar.svelte': 'pre-existing explicit titlebarApp + all-AI + tablet mapping',
      'src/lib/help/entries-publish.json': 'pre-existing help catalog mapped via PUBLISH_HELP_PATH',
      'src/lib/help/entries-sync.json': 'pre-existing help catalog mapped via SYNC_HELP_PATH',
      'src/lib/help/index.ts': 'pre-existing help index mapped via HELP_PATH',
      'src/lib/help/show.ts': 'pre-existing help show-me helper mapped via HELP_PATH',
      'src/lib/mobile/drafts.ts': 'pre-existing mobile draft state mapped via MOBILE_PATH',
      'src/lib/names/family.ts': 'pre-existing names/family helper mapped via NAMES_PATH',
      'src/lib/plot/beats.ts': 'pre-existing beat helpers mapped via PLOT_PATH',
      'src/lib/plot/context.ts': 'pre-existing plot context helper mapped via PLOT_PATH',
      'src/lib/sync/capabilities.svelte.ts': 'pre-existing sync capabilities store mapped via SYNC_PATH',
      'src/lib/sync/hooks.ts': 'pre-existing sync hooks seam mapped via SYNC_PATH',
    };

    const MOCK_DELEGATE_ALLOWLIST: Record<string, string> = {
      ...BOOT_ALLOWLIST,
      'src-tauri/resources/ai/memory-prompt.v1.txt': 'pre-existing AI prompt fixture imported by mock-ai (AI_PATH runs all ai/ specs)',
      'src-tauri/resources/beats.v1.json': 'pre-existing plot beat catalog imported by mock-plot',
      'src-tauri/resources/family.v1.json': 'pre-existing family dataset imported by mock-family',
      'src-tauri/resources/names.v1.json': 'pre-existing names dataset imported by mock-names',
      'src/dev/mock-ai.ts': 'feature-isolated AI mock RPC delegate',
      'src/dev/mock-family.ts': 'pre-existing feature-isolated family mock RPC delegate',
      'src/dev/mock-names.ts': 'pre-existing feature-isolated names mock RPC delegate',
      'src/dev/mock-plot.ts': 'pre-existing feature-isolated plot mock RPC delegate',
      'src/dev/mock-publish.ts': 'feature-isolated Publish mock RPC delegate',
      'src/dev/mock-research.ts': 'feature-isolated Research mock RPC delegate',
      'src/dev/mock-sync.ts': 'pre-existing feature-isolated Sync mock RPC delegate',
      'src/dev/mock-timeline.ts': 'feature-isolated Timeline mock RPC delegate',
      'src/dev/sync-fixtures.json': 'pre-existing sync fixture catalog imported by mock-sync',
      'src/dev/sync-state-fixtures.json': 'pre-existing sync state fixtures imported by mock-sync',
      'src/lib/ai/endpoint.ts': 'pre-existing AI endpoint helper imported by mock-ai (AI_PATH runs all ai/ specs)',
      'src/lib/ipc/sync-args.json': 'pre-existing sync command arg table imported by mock-sync',
      'src/lib/ipc/types/ai-commands.ts': 'pre-existing AI command table imported by mock-ai (AI_PATH runs all ai/ specs)',
      'src/lib/ipc/types/publish-commands.ts': 'feature-isolated publish command table imported by mock-publish',
      'src/lib/ipc/types/sync-commands.ts': 'pre-existing sync command table imported by mock-sync',
    };

    const bootEntries = [
      'src/main.ts',
      'src/App.svelte',
      'src/views/Write.svelte',
      'src/lib/components/binder/Binder.svelte',
    ];
    const bootViolations = staticClosure(bootEntries).filter(
      (file) => !affectedSpecs([file], extendedSpecs).full && !(file in BOOT_ALLOWLIST),
    );
    expect(bootViolations).toEqual([]);

    const MOBILE_BOOT_ALLOWLIST: Record<string, string> = {
      ...BOOT_ALLOWLIST,
      'src/lib/plot/dyes.ts': 'pre-existing plot dye helper mapped via PLOT_PATH',
      'src/lib/plot/grid.ts': 'pre-existing plot grid helper mapped via PLOT_PATH',
      'src/lib/plot/gridNav.ts': 'pre-existing plot grid nav helper mapped via PLOT_PATH',
      'src/lib/plot/slug.ts': 'pre-existing plot slug helper mapped via PLOT_PATH',
    };

    const mobileSpecs = extendedSpecs.filter((s) => s.startsWith('phone/') || s.startsWith('tablet/'));
    const mobileBootViolations = staticClosure(['src/lib/mobile/bootstrap.ts']).filter((file) => {
      const sel = affectedSpecs([file], extendedSpecs);
      if (sel.full || file in MOBILE_BOOT_ALLOWLIST) return false;
      const picked = new Set(sel.specs);
      return !mobileSpecs.every((ms) => picked.has(ms));
    });
    expect(mobileBootViolations).toEqual([]);

    const mockEntries = ['src/dev/mock-backend.ts', 'src/dev/mock-ipc.ts'];
    const mockViolations = staticClosure(mockEntries).filter(
      (file) => !affectedSpecs([file], extendedSpecs).full && !(file in MOCK_DELEGATE_ALLOWLIST),
    );
    expect(mockViolations).toEqual([]);
    expect(unresolved).toEqual([]);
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
