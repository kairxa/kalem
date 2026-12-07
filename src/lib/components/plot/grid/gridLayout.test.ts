import { describe, expect, it } from 'vitest';
import type { BinderNode, PlotStructure, TagDef } from '../../../ipc';
import { NO_PLOTLINE, cellKey, type Column, type GridModel } from '../../../plot/grid';
import {
  MAX_TITLE,
  buildCardView,
  buildStatusLookup,
  cleanSceneTitle,
  computeColCounts,
  computeColumnSizes,
  computePartRuns,
  computeShownIndices,
  computeShownParts,
  edgeAfter,
  findSceneRow,
  formatColumnMeta,
  formatWhere,
  isContextMenuKey,
  isPrintableKey,
  pasteSceneTitle,
  resolveAltMoveKey,
  resolveCardPlainKey,
  resolveColumnKeyAction,
  resolveNavKey,
  resolveRowKeyAction,
  sceneCountInRow,
  windowAt,
} from './gridLayout';

function makeNode(overrides: Partial<BinderNode> & { id: string }): BinderNode {
  return {
    id: overrides.id,
    kind: 'doc',
    title: overrides.title ?? overrides.id,
    synopsis: overrides.synopsis ?? null,
    status: overrides.status ?? null,
    meta: overrides.meta ?? {},
    counts: overrides.counts ?? { words: 120, chars: 600 },
    children: [],
  } as unknown as BinderNode;
}

function makeCol(overrides: Partial<Column> & { key: string; kind: Column['kind'] }): Column {
  return {
    key: overrides.key,
    kind: overrides.kind,
    title: overrides.title ?? overrides.key,
    kicker: overrides.kicker ?? null,
    folder: overrides.folder ?? null,
    parent: overrides.parent ?? null,
    placeholder: overrides.placeholder ?? null,
    sortKey: overrides.sortKey ?? null,
    scenes: overrides.scenes ?? [],
  };
}

function key(overrides: Partial<{ key: string; shiftKey: boolean; ctrlKey: boolean; metaKey: boolean; altKey: boolean }> = {}) {
  return {
    key: overrides.key ?? '',
    shiftKey: overrides.shiftKey ?? false,
    ctrlKey: overrides.ctrlKey ?? false,
    metaKey: overrides.metaKey ?? false,
    altKey: overrides.altKey ?? false,
  };
}

describe('gridLayout', () => {
  it('builds status lookup and card views including stubs, normalized status, and beats', () => {
    const statuses: TagDef[] = [
      { id: 'idea', name: 'Idea', color: 'ai' },
      { id: 'First Draft', name: 'First Draft', color: 'koke' },
    ];
    const lookup = buildStatusLookup(statuses);
    const structure: PlotStructure = {
      template: 'three-act',
      beats: [{ id: 'inciting', name: 'Inciting', pct: 0.12 }],
    } as unknown as PlotStructure;

    const stubNode = makeNode({
      id: 's1',
      title: 'Opening',
      status: 'idea',
      counts: { words: 0, chars: 0 },
      meta: { plotlines: ['main'], pov: 'Mara', beat: 'inciting' },
      synopsis: '  First look  ',
    });
    const stubView = buildCardView(stubNode, {
      statusLookup: lookup,
      statusNone: 'None',
      stubLabel: 'Stub',
      structure,
      known: new Set(['main']),
      unit: 'words',
      pickCount: (c) => c?.words ?? 0,
    });
    expect(stubView.stub).toBe(true);
    expect(stubView.countText).toBe('Stub');
    expect(stubView.statusColor).toBe('ai');
    expect(stubView.pov).toBe('Mara');
    expect(stubView.synopsis).toBe('First look');
    expect(stubView.beat).toBe('inciting');
    expect(stubView.beatLabel).toBeTruthy();
    expect(stubView.primary).toBe('main');

    const normNode = makeNode({ id: 's2', status: 'firstdraft', counts: { words: 450, chars: 2000 } });
    const normView = buildCardView(normNode, {
      statusLookup: lookup,
      statusNone: 'None',
      stubLabel: 'Stub',
      structure: null,
      known: new Set(['main']),
      unit: 'words',
      pickCount: (c) => c?.words ?? 0,
    });
    expect(normView.stub).toBe(false);
    expect(normView.statusColor).toBe('koke');
    expect(normView.unset).toBe(false);
    expect(normView.primary).toBe(NO_PLOTLINE);

    const unknownNode = makeNode({ id: 's3', status: 'custom-tag' });
    const unknownView = buildCardView(unknownNode, {
      statusLookup: lookup,
      statusNone: 'None',
      stubLabel: 'Stub',
      structure: null,
      known: new Set(),
      unit: 'words',
      pickCount: (c) => c?.words ?? 0,
    });
    expect(unknownView.statusColor).toBe('nezumi');
    expect(unknownView.unset).toBe(false);
  });

  it('computes column counts, part runs, shown indices, and shown parts', () => {
    const n1 = makeNode({ id: 'a', counts: { words: 100, chars: 0 } });
    const n2 = makeNode({ id: 'b', counts: { words: 250, chars: 0 } });
    const cols = [
      makeCol({ key: 'c1', kind: 'chapter', kicker: 'Part I', scenes: ['a'] }),
      makeCol({ key: 'c2', kind: 'chapter', kicker: 'Part I', scenes: ['b'] }),
      makeCol({ key: 'c3', kind: 'chapter', kicker: 'Part II', scenes: [] }),
    ];
    const nodes = new Map([
      ['a', n1],
      ['b', n2],
    ]);
    const counts = computeColCounts(cols, nodes, (c) => c?.words ?? 0);
    expect(counts.get('c1')).toBe(100);
    expect(counts.get('c2')).toBe(250);
    expect(counts.get('c3')).toBe(0);

    const runs = computePartRuns(cols, counts);
    expect(runs.runs).toEqual([
      { key: 'c1', start: 0, end: 2, kicker: 'Part I', total: 350 },
      { key: 'c3', start: 2, end: 3, kicker: 'Part II', total: 0 },
    ]);
    expect([...runs.runOf]).toEqual([0, 0, 1]);

    const colIndex = new Map(cols.map((c, i) => [c.key, i]));
    expect(computeShownIndices(cols.length, [0, 1], ['c3', null, undefined], colIndex)).toEqual([0, 2]);
    expect(computeShownParts(true, [0, 2], runs).map((r) => r.kicker)).toEqual(['Part I', 'Part II']);
    expect(computeShownParts(false, [0, 2], runs)).toEqual([]);
    expect(formatColumnMeta(cols[0], counts, 'words')).toContain('100');
    expect(formatColumnMeta(cols[2], counts, 'words')).not.toContain('·');
  });

  it('computes column sizes, edges, and virtualization window accurately', () => {
    const cols = [
      makeCol({ key: 'c1', kind: 'chapter' }),
      makeCol({ key: 'p1', kind: 'placeholder' }),
      makeCol({ key: 'c2', kind: 'chapter' }),
    ];
    const fitted = computeColumnSizes(cols, 1200, 196, false);
    expect(fitted.edges[0]).toBe(196);
    expect(fitted.edges[3]).toBeCloseTo(196 + (1200 - 196 - 64));
    expect(fitted.template.startsWith('196px ')).toBe(true);

    const many = Array.from({ length: 12 }, (_, i) => makeCol({ key: `c${i}`, kind: 'chapter' }));
    const overflowing = computeColumnSizes(many, 1000, 196, false);
    expect(overflowing.template).toBe('196px repeat(12, 216px)');
    expect(edgeAfter(overflowing.edges, 196)).toBe(0);
    expect(edgeAfter(overflowing.edges, 196 + 216 * 3 + 10)).toBe(3);
    expect(windowAt(overflowing.edges, many.length, 0, 1000, 196)).toEqual([0, 7]);
    expect(windowAt(overflowing.edges, many.length, 1500, 1000, 196)).toEqual([4, 12]);
  });

  it('sanitizes titles and handles clipboard paste with caret placement', () => {
    expect(formatWhere('{column} / {plotline}', 'Ch 1', 'Main')).toBe('Ch 1 / Main');
    expect(cleanSceneTitle('Line 1\r\nLine 2\nLine 3')).toBe('Line 1 Line 2 Line 3');
    expect(cleanSceneTitle('a'.repeat(MAX_TITLE + 20)).length).toBe(MAX_TITLE);

    const pasted = pasteSceneTitle('Hello world', 6, 11, 'new\r\nline');
    expect(pasted).toEqual({ next: 'Hello new line', caret: 14 });

    const capped = pasteSceneTitle('x'.repeat(MAX_TITLE - 2), MAX_TITLE - 2, MAX_TITLE - 2, '12345');
    expect(capped.next.length).toBe(MAX_TITLE);
    expect(capped.caret).toBe(MAX_TITLE);
  });

  it('maps navigation, move, header, and plain card keys cleanly', () => {
    expect(isContextMenuKey(key({ key: 'ContextMenu' }))).toBe(true);
    expect(isContextMenuKey(key({ key: 'F10', shiftKey: true }))).toBe(true);
    expect(isContextMenuKey(key({ key: 'F10' }))).toBe(false);

    expect(isPrintableKey(key({ key: 'a' }))).toBe(true);
    expect(isPrintableKey(key({ key: '😀' }))).toBe(true);
    expect(isPrintableKey(key({ key: 'Enter' }))).toBe(false);
    expect(isPrintableKey(key({ key: 'a', ctrlKey: true }))).toBe(false);

    expect(resolveNavKey(key({ key: 'ArrowLeft' }))).toBe('left');
    expect(resolveNavKey(key({ key: 'Home', ctrlKey: true }))).toBe('first');
    expect(resolveNavKey(key({ key: 'End', ctrlKey: true }))).toBe('last');
    expect(resolveNavKey(key({ key: 'ArrowLeft', ctrlKey: true }))).toBeNull();
    expect(resolveNavKey(key({ key: 'ArrowLeft', altKey: true }))).toBeNull();

    expect(resolveAltMoveKey(key({ key: 'ArrowLeft', altKey: true }))).toBe('left');
    expect(resolveAltMoveKey(key({ key: 'ArrowUp', altKey: true }))).toBe('up');
    expect(resolveAltMoveKey(key({ key: 'ArrowUp', altKey: true, shiftKey: true }))).toBe('add-up');
    expect(resolveAltMoveKey(key({ key: 'ArrowDown', altKey: true, shiftKey: true }))).toBe('add-down');
    expect(resolveAltMoveKey(key({ key: 'PageUp', altKey: true }))).toBe('earlier');
    expect(resolveAltMoveKey(key({ key: 'PageDown', altKey: true }))).toBe('later');
    expect(resolveAltMoveKey(key({ key: 'ArrowLeft', altKey: true, ctrlKey: true }))).toBeNull();

    expect(resolveRowKeyAction(key({ key: 'F2' }))).toEqual({ kind: 'rename' });
    expect(resolveRowKeyAction(key({ key: 'ArrowUp', altKey: true }))).toEqual({ kind: 'move', dir: -1 });
    expect(resolveRowKeyAction(key({ key: 'ContextMenu' }))).toEqual({ kind: 'menu' });

    expect(resolveColumnKeyAction(key({ key: 'F2' }), 'chapter')).toEqual({ kind: 'rename' });
    expect(resolveColumnKeyAction(key({ key: 'F2' }), 'loose')).toBeNull();
    expect(resolveColumnKeyAction(key({ key: 'ArrowRight', altKey: true }), 'placeholder')).toEqual({ kind: 'move', dir: 1 });
    expect(resolveColumnKeyAction(key({ key: 'ArrowRight', altKey: true }), 'chapter')).toBeNull();

    expect(resolveCardPlainKey(key({ key: 'Enter' }), true, false)).toEqual({ kind: 'place' });
    expect(resolveCardPlainKey(key({ key: 'Enter' }), false, true)).toEqual({ kind: 'open' });
    expect(resolveCardPlainKey(key({ key: 'Enter' }), false, false)).toEqual({ kind: 'select', nextSelected: true });
    expect(resolveCardPlainKey(key({ key: ' ' }), false, true)).toEqual({ kind: 'select', nextSelected: false });
    expect(resolveCardPlainKey(key({ key: 'F2' }), false, false)).toEqual({ kind: 'rename' });
    expect(resolveCardPlainKey(key({ key: 'Enter', ctrlKey: true }), false, false)).toBeNull();
  });

  it('counts row scenes and locates echo rows when primary cell is absent', () => {
    const model = {
      order: 'manuscript',
      columns: [makeCol({ key: 'c1', kind: 'chapter', scenes: ['s1'] })],
      rows: [
        { id: 'main', name: 'Main' },
        { id: 'sub', name: 'Sub' },
      ],
      cells: new Map([
        [cellKey('c1', 'main'), []],
        [cellKey('c1', 'sub'), ['s1']],
      ]),
      nodes: new Map(),
      columnOf: new Map([['s1', 'c1']]),
    } as unknown as GridModel;

    expect(sceneCountInRow(model, 'sub')).toBe(1);
    expect(sceneCountInRow(model, 'main')).toBe(0);
    expect(findSceneRow(model, 'c1', 's1', 'main')).toBe('sub');
    expect(findSceneRow(model, 'c1', 'missing', 'main')).toBe('main');
  });
});
