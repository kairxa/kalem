import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, relative } from 'node:path';
import { describe, expect, it } from 'vitest';

import * as bundle from './check-bundle';
import { AI_MARKERS, AI_STARTUP_SLACK, STARTUP_JUMP, STARTUP_LAST, checkAiDist, checkDist, staticImports, startupSet } from './check-bundle';

const OVER = STARTUP_LAST.bytes + STARTUP_JUMP + 1;

function dist(files: Record<string, string>): string {
  const dir = mkdtempSync(join(tmpdir(), 'kalem-bundle-test-'));
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(join(dir, path, '..'), { recursive: true });
    writeFileSync(join(dir, path), text);
  }
  return dir;
}

const GOOD = {
  'index.html': '<script type="module" crossorigin src="/assets/index-a.js"></script><link rel="modulepreload" href="/assets/shared-f.js">',
  'assets/index-a.js': 'import{a}from"./shared-f.js";const l=()=>import("./Plan-g.js");console.log(a)',
  'assets/shared-f.js': 'export const a = 1;',
  'assets/pdf-b.js': 'GlobalWorkerOptions',
  'assets/Research-c.js': '<main data-testid="research-view">',
  'assets/Plot-e.js': '<main data-testid="plot-view">',
  'assets/Plan-g.js': '<section data-testid="plan-view">',
  'assets/Family-h.js': '<div data-testid="family-panel">',
  'assets/Names-i.js': '<section data-testid="names-view">',
  'assets/History-j.js': '<section data-testid="history-view">',
  'assets/SyncPill-k.js': '<button data-testid="sync-state">',
  'assets/SyncSettings-l.js': '<section data-testid="settings-sync">',
  'assets/MobileShell-m.js': '<nav data-testid="mobile-spine">',
  'assets/Timeline-n.js': '<main data-testid="timeline-view">',
  'assets/StoryboardBoard-o.js': '<div data-testid="storyboard-board">',
  'assets/SketchSheet-p.js': '<div data-testid="sketch-sheet">',
  'assets/ComicMarginPanel-q.js': '<div data-testid="comic-margin-panel">',
  'assets/PublishSheet-r.js': '<div data-testid="publish-sheet">',
  'assets/PublishSettings-s.js': '<section data-testid="settings-publish">',
  'assets/PublishCompileCard-t.js': '<section data-testid="publish-compile-card">',
  'assets/QuickSwitcher-u.js': '<div data-testid="quick-switcher">',
  'assets/QuoteCardModal-v.js': '<div data-testid="quote-card-modal">',
  'assets/SceneFindBar-w.js': '<div data-testid="scene-find-bar">',
  'assets/KeepBesidePane-x.js': '<aside data-testid="keep-beside-pane">',
  'assets/LensPopover-y.js': '<div data-testid="lens-popover">',
  'assets/OnlineHistoryTab-z.js': '<div data-testid="online-history-tab">',
  'assets/DocxReviewSheet-aa.js': '<div data-testid="docx-review-sheet">',
  'assets/WebCopyModal-ab.js': '<div data-testid="web-copy-modal">',
  'assets/BookStudioModal-ac.js': '<div data-testid="book-studio-modal">',
  'assets/ChapterFlowView-ad.js': '<div data-testid="chapter-flow-view">',
  'assets/CuttingsDrawer-ae.js': '<aside data-testid="cuttings-drawer">',
  'assets/SplitSceneModal-af.js': '<div data-testid="split-scene-modal">',
  'assets/MergeScenesModal-ag.js': '<div data-testid="merge-scenes-modal">',
  'assets/ReadAloudBar-ah.js': '<div data-testid="read-aloud-bar">',
  'assets/SeriesCodexView-ai.js': '<div data-testid="series-codex-view">',
  'assets/SeriesTimelineTab-aj.js': '<div data-testid="series-timeline">',
  'assets/SeriesModal-ak.js': '<div data-testid="series-modal">',
  'assets/FuriganaPopover-al.js': '<div data-testid="furigana-popover">',
  'assets/pdf.worker.min-d.mjs': 'x',
  'pdfjs/standard_fonts/LiberationSans-Regular.ttf': 'f',
};

describe('check-bundle', () => {
  it('passes a good dist and fails when pdf.js is in the entry chunk', () => {
    const good = dist(GOOD);
    const bad = dist({ ...GOOD, 'assets/index-a.js': 'import "pdfjs-dist"' });
    try {
      expect(checkDist(good)).toEqual([]);
      expect(checkDist(bad).join('\n')).toContain('pdf.js is not lazy');
    } finally {
      rmSync(good, { recursive: true, force: true });
      rmSync(bad, { recursive: true, force: true });
    }
  });

  it('Sync E4 3a-1: fails when the pill or page is in the entry chunk or in no chunk', () => {
    const inEntry = dist({ ...GOOD, 'assets/index-a.js': '<button data-testid="sync-state">' });
    const nowhere = dist({ ...GOOD, 'assets/SyncPill-k.js': 'x', 'assets/SyncSettings-l.js': 'x' });
    try {
      expect(checkDist(inEntry).join('\n')).toMatch(/entry chunk .*contains the Sync pill/);
      expect(checkDist(nowhere).join('\n')).toMatch(/no chunk contains the Sync pill/);
      expect(checkDist(nowhere).join('\n')).toMatch(/no chunk contains the Sync page/);
    } finally {
      rmSync(inEntry, { recursive: true, force: true });
      rmSync(nowhere, { recursive: true, force: true });
    }
  });

  it('M7a #24: fails when the Plot view is in the entry chunk or in no chunk', () => {
    const inEntry = dist({ ...GOOD, 'assets/index-a.js': '<main data-testid="plot-view">' });
    const nowhere = dist({ ...GOOD, 'assets/Plot-e.js': 'x' });
    try {
      expect(checkDist(inEntry).join('\n')).toMatch(/entry chunk .*contains the Plot view/);
      expect(checkDist(nowhere).join('\n')).toMatch(/no chunk contains the Plot view/);
    } finally {
      rmSync(inEntry, { recursive: true, force: true });
      rmSync(nowhere, { recursive: true, force: true });
    }
  });

  it('§14 #29: fails when the startup set grows more than STARTUP_JUMP past the last accepted size; no fixed ceiling', () => {
    const big = dist({ ...GOOD, 'assets/index-a.js': 'x'.repeat(OVER) });
    const large = dist({ ...GOOD, 'assets/index-a.js': 'x'.repeat(2_000_000) });
    try {
      expect(checkDist(big).join('\n')).toMatch(/startup set grew [\d,]+ B since .*more than 16,384 B/);
      expect(checkDist(large, null, 1_999_000)).toEqual([]);
    } finally {
      rmSync(big, { recursive: true, force: true });
      rmSync(large, { recursive: true, force: true });
    }
  });

  it('M7b #28: the startup set is the entry plus its static imports, transitively, never a dynamic import', () => {
    const d = dist({ ...GOOD, 'assets/shared-f.js': 'import"./deep-k.js";export const a = 1;', 'assets/deep-k.js': 'export const d = 2;' });
    try {
      const names = startupSet(d).map((f) => f.slice(d.length + 1));
      expect(names.sort()).toEqual(['assets/deep-k.js', 'assets/index-a.js', 'assets/shared-f.js']);
    } finally {
      rmSync(d, { recursive: true, force: true });
    }
    expect(staticImports('import{a as b}from"./x.js";import"./y.js";import("./z.js");const s="from ./w.js"')).toEqual(['./x.js', './y.js']);
  });

  it('M7b #28: a relative dist names each chunk once and still follows static imports (a shared chunk with a big transitive import fails)', () => {
    const d = dist({ ...GOOD, 'assets/shared-f.js': 'import"./deep-k.js";export const a = 1;', 'assets/deep-k.js': 'x'.repeat(OVER) });
    try {
      const rel = relative(process.cwd(), d);
      expect(startupSet(rel)).toHaveLength(3);
      expect(checkDist(rel).join('\n')).toMatch(/startup set grew [\d,]+ B since/);
    } finally {
      rmSync(d, { recursive: true, force: true });
    }
  });

  it('M7b #28: fails when the entry statically imports the chunk with the Plan view or the family panel', () => {
    const plan = dist({ ...GOOD, 'assets/index-a.js': GOOD['assets/index-a.js'] + ';import"./Plan-g.js"' });
    const family = dist({ ...GOOD, 'assets/index-a.js': GOOD['assets/index-a.js'] + ';import"./Family-h.js"' });
    try {
      expect(checkDist(plan).join('\n')).toMatch(/Plan-g\.js.* contains the Plan view/);
      expect(checkDist(family).join('\n')).toMatch(/Family-h\.js.* contains the family panel/);
    } finally {
      rmSync(plan, { recursive: true, force: true });
      rmSync(family, { recursive: true, force: true });
    }
  });

  it('M7b #28: fails when a startup set split over two chunks together grew too much, passes with lazy-only big chunks', () => {
    const half = Math.ceil(OVER / 2);
    const split = dist({ ...GOOD, 'assets/index-a.js': GOOD['assets/index-a.js'] + ' '.repeat(half), 'assets/shared-f.js': 'export const a = "' + 'x'.repeat(half) + '";' });
    const lazyBig = dist({ ...GOOD, 'assets/Plan-g.js': '<section data-testid="plan-view">' + ' '.repeat(3_000_000) });
    try {
      expect(checkDist(split).join('\n')).toMatch(/startup set grew [\d,]+ B since/);
      expect(checkDist(lazyBig)).toEqual([]);
    } finally {
      rmSync(split, { recursive: true, force: true });
      rmSync(lazyBig, { recursive: true, force: true });
    }
  });

  it('M7b #28: fails when a view is in no chunk', () => {
    const none = dist({ ...GOOD, 'assets/Names-i.js': 'x', 'assets/History-j.js': 'x' });
    try {
      const out = checkDist(none).join('\n');
      expect(out).toMatch(/no chunk contains the Names view/);
      expect(out).toMatch(/no chunk contains the History view/);
    } finally {
      rmSync(none, { recursive: true, force: true });
    }
  });

  it('§14 #29: the plain startup set: at most +16,384 B per change, and no fixed ceiling (user, 2026-10-29)', () => {
    expect(STARTUP_JUMP).toBe(16_384);
    expect(Object.keys(bundle).filter((k) => /MAX|CEILING/.test(k))).toEqual([]);
  });

  const AI = {
    ...GOOD,
    'assets/AiSettings-p.js': '<section data-testid="ai-settings">',
    'assets/AiMemorySheet-q.js': '<div data-testid="ai-memory-sheet">',
    'assets/AiConsent-r.js': '<div data-testid="ai-consent">',
    'assets/AiPanel-s.js': '<section data-testid="ai-panel" role="region"><div data-testid="ai-ask-answer">',
  };

  it('M9b #3: the task panel and the Ask answer are AI markers: lazy chunks only, and present', () => {
    expect(AI_MARKERS).toEqual(expect.arrayContaining(['data-testid="ai-panel"', 'data-testid="ai-ask-answer"']));
    const plain = dist(GOOD);
    const eager = dist({ ...AI, 'assets/index-a.js': AI['assets/index-a.js'] + ';import"./AiPanel-s.js"' });
    const gone = dist({ ...AI, 'assets/AiPanel-s.js': 'x' });
    try {
      expect(checkAiDist(eager, plain, ['ai_overview']).join('\n')).toMatch(/AiPanel-s\.js.* contains data-testid="ai-panel"/);
      const missing = checkAiDist(gone, plain, ['ai_overview']).join('\n');
      expect(missing).toMatch(/no chunk contains data-testid="ai-panel"/);
      expect(missing).toMatch(/no chunk contains data-testid="ai-ask-answer"/);
    } finally {
      for (const d of [plain, eager, gone]) rmSync(d, { recursive: true, force: true });
    }
  });

  it('M9a #3: a good AI dist passes; the entry importing the AI settings chunk, a missing AI screen and an AI command in the entry chunk each fail', () => {
    const plain = dist(GOOD);
    const good = dist(AI);
    const eager = dist({ ...AI, 'assets/index-a.js': AI['assets/index-a.js'] + ';import"./AiSettings-p.js"' });
    const missing = dist({ ...AI, 'assets/AiConsent-r.js': 'x' });
    const cmd = dist({ ...AI, 'assets/index-a.js': AI['assets/index-a.js'] + ';call("ai_overview")' });
    try {
      expect(checkAiDist(good, plain, ['ai_overview'])).toEqual([]);
      expect(checkAiDist(eager, plain, ['ai_overview']).join('\n')).toMatch(/AiSettings-p\.js.* contains data-testid="ai-settings"/);
      expect(checkAiDist(missing, plain, ['ai_overview']).join('\n')).toMatch(/no chunk contains data-testid="ai-consent"/);
      expect(checkAiDist(cmd, plain, ['ai_overview']).join('\n')).toMatch(/contains the AI command ai_overview/);
    } finally {
      for (const d of [plain, good, eager, missing, cmd]) rmSync(d, { recursive: true, force: true });
    }
  });

  it('M9a #3: the AI startup set may be 4,096 B over the plain one, not 1 B more', () => {
    const plain = dist(GOOD);
    const base = AI['assets/index-a.js'];
    const pad = (n: number) => dist({ ...AI, 'assets/index-a.js': base + ' '.repeat(n) });
    const at = pad(AI_STARTUP_SLACK);
    const over = pad(AI_STARTUP_SLACK + 1);
    try {
      expect(checkAiDist(at, plain, ['ai_overview'])).toEqual([]);
      expect(checkAiDist(over, plain, ['ai_overview']).join('\n')).toMatch(/startup set .* over/);
    } finally {
      for (const d of [plain, at, over]) rmSync(d, { recursive: true, force: true });
    }
  });

  it('its own --self-test passes (every failure it builds is found)', () => {
    const out = execFileSync('bun', ['scripts/check-bundle.ts', '--self-test'], { encoding: 'utf8' });
    expect(out).toContain('self-test: ok');
    expect(out).not.toContain('FAIL');
  });
});
