import { describe, expect, it, vi } from 'vitest';
import type { BinderNode, PlotStructure, PlotlineDef, TagDef } from '../../../ipc';
import type { Dye } from '../../../plot/dyes';
import { NO_PLOTLINE, type Column, type GridModel } from '../../../plot/grid';
import {
  buildPhoneCardMenu,
  buildPhoneCardView,
  chapterWordCount,
  plotlineDisplayName,
  resolveCreateSceneRow,
  sanitizePhoneRename,
  sanitizePhoneSceneTitle,
  scenesForPhoneColumn,
} from './phonePlotHelpers';

function makeNode(overrides: Partial<BinderNode> & { id: string }): BinderNode {
  return {
    id: overrides.id,
    kind: 'doc',
    title: overrides.title ?? overrides.id,
    synopsis: overrides.synopsis ?? null,
    status: overrides.status ?? null,
    meta: overrides.meta ?? {},
    counts: overrides.counts ?? { words: 100, chars: 500 },
    children: [],
  } as unknown as BinderNode;
}

function makeCol(key: string, scenes: string[]): Column {
  return {
    key,
    kind: 'chapter',
    title: key,
    kicker: null,
    folder: null,
    parent: null,
    placeholder: null,
    sortKey: null,
    scenes,
  };
}

describe('phonePlotHelpers', () => {
  const plotlines: PlotlineDef[] = [
    { id: 'main', name: 'Main Arc' },
    { id: 'sub', name: '  ' },
  ];
  const known = new Set(['main', 'sub']);

  it('filters column scenes by plotline and sums word counts', () => {
    const n1 = makeNode({ id: 's1', meta: { plotlines: ['main'] }, counts: { words: 120, chars: 600 } });
    const n2 = makeNode({ id: 's2', meta: {}, counts: { words: 80, chars: 400 } });
    const col = makeCol('c1', ['s1', 'missing', 's2']);
    const model = {
      order: 'manuscript',
      columns: [col],
      rows: [],
      cells: new Map(),
      nodes: new Map([
        ['s1', n1],
        ['s2', n2],
      ]),
      columnOf: new Map(),
      scenes: [n1, n2],
    } as unknown as GridModel;

    expect(scenesForPhoneColumn(null, col, null, known)).toEqual([]);
    expect(scenesForPhoneColumn(model, col, null, known).map((n) => n.id)).toEqual(['s1', 's2']);
    expect(scenesForPhoneColumn(model, col, 'main', known).map((n) => n.id)).toEqual(['s1']);
    expect(scenesForPhoneColumn(model, col, NO_PLOTLINE, known).map((n) => n.id)).toEqual(['s2']);
    expect(chapterWordCount(null, col, (c) => c?.words ?? 0)).toBe(0);
    expect(chapterWordCount(model, col, (c) => c?.words ?? 0)).toBe(200);
  });

  it('resolves plotline display names, creation rows, and sanitized titles', () => {
    expect(plotlineDisplayName('main', plotlines)).toBe('Main Arc');
    expect(plotlineDisplayName('sub', plotlines)).toBe('sub');
    expect(plotlineDisplayName(NO_PLOTLINE, plotlines)).toBeTruthy();

    expect(resolveCreateSceneRow('sub', plotlines)).toBe('sub');
    expect(resolveCreateSceneRow(null, plotlines)).toBe('main');
    expect(resolveCreateSceneRow(null, [])).toBe(NO_PLOTLINE);

    expect(sanitizePhoneSceneTitle('  Hello\r\nworld  ')).toBe('Hello world');
    expect(sanitizePhoneSceneTitle('x'.repeat(250)).length).toBe(200);
    expect(sanitizePhoneRename('  A   B\tC  ')).toBe('A B C');
  });

  it('builds phone card view with multi-plotline badge, beat label, and stub status', () => {
    const statuses: TagDef[] = [{ id: 'idea', name: 'Idea', color: 'ai' }];
    const dyes = new Map<string, Dye>([['main', 'kaki']]);
    const structure = {
      template: 'three-act',
      beats: [{ id: 'opening', name: 'Opening', pct: 0.05 }],
    } as unknown as PlotStructure;

    const node = makeNode({
      id: 's1',
      status: 'idea',
      counts: { words: 0, chars: 0 },
      synopsis: '  Short summary  ',
      meta: { plotlines: ['main', 'sub'], beat: 'opening', pov: 'Kaito' },
    });

    const view = buildPhoneCardView(node, {
      known,
      plotlines,
      dyes,
      statuses,
      structure,
      unit: 'words',
      pickCount: (c) => c?.words ?? 0,
    });
    expect(view.stub).toBe(true);
    expect(view.dye).toBe('kaki');
    expect(view.statusColor).toBe('ai');
    expect(view.statusUnset).toBe(false);
    expect(view.beatId).toBe('opening');
    expect(view.beatLabel).toBeTruthy();
    expect(view.plotlineLabel).toBe('Main Arc +1');
    expect(view.pov).toBe('Kaito');
    expect(view.synopsis).toBe('Short summary');
  });

  it('builds phone card menu with plotlines, beats, manuscript move items, and callbacks', () => {
    const structure = {
      template: 'three-act',
      beats: [{ id: 'midpoint', name: 'Midpoint', pct: 0.5 }],
    } as unknown as PlotStructure;
    const node = makeNode({ id: 's1', title: 'Scene 1', meta: { plotlines: ['main'], beat: 'midpoint' } });
    const onOpen = vi.fn();
    const onInspect = vi.fn();
    const onRename = vi.fn();
    const onTogglePlotline = vi.fn();
    const onPlaceBeat = vi.fn();
    const onClearBeat = vi.fn();
    const onMoveOrder = vi.fn();
    const onTrash = vi.fn();

    const items = buildPhoneCardMenu(node, {
      known,
      plotlines,
      structure,
      order: 'manuscript',
      onOpen,
      onInspect,
      onRename,
      onTogglePlotline,
      onPlaceBeat,
      onClearBeat,
      onMoveOrder,
      onTrash,
    });

    expect(items.map((i) => i.id)).toEqual(['open', 'inspect', 'rename', 'plotlines', 'beat', 'earlier', 'later', 'trash']);
    const rename = items.find((i) => i.id === 'rename');
    if (rename && !('kind' in rename)) rename.run();
    expect(onRename).toHaveBeenCalledWith('s1', 'Scene 1');

    const earlier = items.find((i) => i.id === 'earlier');
    if (earlier && !('kind' in earlier)) earlier.run();
    expect(onMoveOrder).toHaveBeenCalledWith('s1', 'main', 'earlier');

    const storyItems = buildPhoneCardMenu(node, {
      known,
      plotlines: [],
      structure: null,
      order: 'story',
      onOpen,
      onInspect,
      onRename,
      onTogglePlotline,
      onPlaceBeat,
      onClearBeat,
      onMoveOrder,
      onTrash,
    });
    expect(storyItems.map((i) => i.id)).toEqual(['open', 'inspect', 'rename', 'trash']);
  });
});
