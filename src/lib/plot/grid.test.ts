import { describe, expect, it } from 'vitest';
import type { BinderNode, BinderTree, JsonValue, PlotColumn, PlotConfig, PlotlineDef } from '../ipc';
import { dropToMove, moveDelta } from '../stores/tree';
import { timing } from '../testing/timing';
import {
  NEW_FOLDER,
  NO_PLOTLINE,
  addPlaceholder,
  cardMove,
  cellCreate,
  cellKey,
  cellOf,
  gridModel,
  gridNav,
  keyMove,
  manuscriptColumns,
  movePlaceholder,
  placeholderTarget,
  plotlineAdd,
  plotlineMove,
  plotlineRemove,
  plotlineRename,
  plotlinesPatch,
  removePlaceholder,
  renamePlaceholder,
  resolveFocus,
  resolvePlot,
  rowsOf,
  type Call,
  type GridModel,
} from './grid';

const base = (id: string, kind: 'doc' | 'folder', title: string, children: BinderNode[], meta: Record<string, JsonValue>, words: number): BinderNode => ({
  id,
  kind,
  title,
  path: `manuscript/${id}`,
  label: null,
  status: kind === 'doc' ? 'draft' : null,
  trashed_from: null,
  counts: { words, chars: words * 5 },
  synopsis: null,
  keywords: [],
  meta,
  doc_type: null,
  compile: true,
  children,
});
const D = (id: string, meta: Record<string, JsonValue> = {}, words = 10) => base(id, 'doc', id.toUpperCase(), [], meta, words);
const F = (id: string, children: BinderNode[] = [], title = `T-${id}`) => base(id, 'folder', title, children, {}, 0);
const T = (children: BinderNode[], trash: BinderNode[] = []): BinderTree => ({ manuscript: F('root', children, 'Manuscript'), trash });
const PL = (...ids: string[]): PlotlineDef[] => ids.map((id) => ({ id, name: id.toUpperCase() }));
const ph = (id: string, parent: string, after: string | null, title: string | null = `Ph ${id}`): PlotColumn => ({ id, title, parent, after });
const P = (...columns: PlotColumn[]): PlotConfig => ({ structure: null, columns });
const keys = (m: GridModel) => m.columns.map((c) => c.key);
const OPTS = { untitled: 'Untitled column' };
const plain = (calls: Call[]) => calls.map((c) => (c.cmd === 'doc_set_meta' ? { cmd: c.cmd, id: c.id, patch: c.patch } : c));
const M = (tree: BinderTree, plotlines: PlotlineDef[] = [], plot: PlotConfig | null = null, order: 'manuscript' | 'story' = 'manuscript') => gridModel(tree, plotlines, plot, order, 'en');

describe('columns, manuscript order (DoD #6)', () => {
  it('a folder holding a scene is a chapter; its title, folder and parent', () => {
    const m = M(T([F('c1', [D('a')])]));
    expect(m.columns).toHaveLength(1);
    expect(m.columns[0]).toMatchObject({ key: 'c1', kind: 'chapter', title: 'T-c1', folder: 'c1', parent: 'root', kicker: null });
  });

  it('an empty folder is a chapter to fill', () => {
    expect(keys(M(T([F('c1', [D('a')]), F('c2')])))).toEqual(['c1', 'c2']);
  });

  it('an empty folder named as a placeholder parent is a part (no column)', () => {
    const m = M(T([F('p2')]), [], P(ph('x', 'p2', null)));
    expect(keys(m)).toEqual(['ph:x']);
    expect(m.columns[0].kicker).toBe('T-p2');
  });

  it('a folder holding only folders is a part: its title is the kicker over its chapters', () => {
    const m = M(T([F('p1', [F('c1', [D('a')]), F('c2', [D('b')])], 'Part One')]));
    expect(keys(m)).toEqual(['c1', 'c2']);
    expect(m.columns.map((c) => c.kicker)).toEqual(['Part One', 'Part One']);
    expect(m.columns[0].parent).toBe('p1');
  });

  it('the root is a Loose scenes column only while it holds scenes, and comes first', () => {
    expect(keys(M(T([F('c1', [D('a')]), D('z')])))).toEqual(['root', 'c1']);
    expect(M(T([F('c1', [D('a')]), D('z')])).columns[0]).toMatchObject({ kind: 'loose', folder: 'root' });
    expect(keys(M(T([F('c1', [D('a')])])))).toEqual(['c1']);
  });

  it('binder pre-order: a folder\'s own column before its subfolders\'', () => {
    const tree = T([F('c1', [D('a'), F('c1a', [D('b')]), F('c1b', [D('c')])]), F('p', [F('c2', [D('d')])]), F('c3', [D('e')])]);
    expect(keys(M(tree))).toEqual(['c1', 'c1a', 'c1b', 'c2', 'c3']);
    expect(M(tree).columns.find((c) => c.key === 'c1a')!.kicker).toBe('T-c1');
  });

  it('the trash never shows', () => {
    const m = M(T([F('c1', [D('a')])], [F('tf', [D('t1')]), D('t2')]));
    expect(keys(m)).toEqual(['c1']);
    expect(m.nodes.has('t1')).toBe(false);
    expect(m.nodes.has('t2')).toBe(false);
  });

  it('a placeholder after null is first in its parent', () => {
    expect(keys(M(T([F('c1', [D('a')]), F('c2', [D('b')])]), [], P(ph('x', 'root', null))))).toEqual(['ph:x', 'c1', 'c2']);
  });

  it('a placeholder after a real sibling sits right after it', () => {
    expect(keys(M(T([F('c1', [D('a')]), F('c2', [D('b')])]), [], P(ph('x', 'root', 'c1'))))).toEqual(['c1', 'ph:x', 'c2']);
  });

  it('placeholders chain after one another (in any file order)', () => {
    const plot = P(ph('z', 'root', 'y'), ph('x', 'root', 'c1'), ph('y', 'root', 'x'));
    expect(keys(M(T([F('c1', [D('a')]), F('c2', [D('b')])]), [], plot))).toEqual(['c1', 'ph:x', 'ph:y', 'ph:z', 'c2']);
  });

  it('a stale anchor puts it last in its parent', () => {
    const tree = T([F('p', [F('c1', [D('a')])], 'Part'), F('c2', [D('b')])]);
    expect(keys(M(tree, [], P(ph('x', 'p', 'gone'))))).toEqual(['c1', 'ph:x', 'c2']);
  });

  it('an anchor in another parent is stale too', () => {
    const tree = T([F('p', [F('c1', [D('a')])]), F('c2', [D('b')])]);
    expect(keys(M(tree, [], P(ph('x', 'p', 'c2'))))).toEqual(['c1', 'ph:x', 'c2']);
  });

  it('a gone parent puts it last of all', () => {
    expect(keys(M(T([F('c1', [D('a')]), F('c2', [D('b')])]), [], P(ph('x', 'gone', null), ph('y', 'root', 'c1'))))).toEqual(['c1', 'ph:y', 'c2', 'ph:x']);
  });

  it('a placeholder under a part carries the part\'s kicker; at the root none', () => {
    const tree = T([F('p1', [F('c1', [D('a')])], 'Part One'), F('p2', [F('c2', [D('b')])], 'Part Two')]);
    const m = M(tree, [], P(ph('x', 'p2', 'c2', 'Chapter 3'), ph('y', 'root', 'p2')));
    expect(keys(m)).toEqual(['c1', 'c2', 'ph:x', 'ph:y']);
    expect(m.columns[2]).toMatchObject({ kind: 'placeholder', title: 'Chapter 3', kicker: 'Part Two', parent: 'p2', folder: null });
    expect(m.columns[3].kicker).toBeNull();
  });

  it('a placeholder after a doc of a chapter-folder sits by that doc\'s place', () => {
    const tree = T([F('c1', [D('a'), F('sub', [D('b')]), D('c')])]);
    expect(keys(M(tree, [], P(ph('x', 'c1', 'a'))))).toEqual(['c1', 'ph:x', 'sub']);
  });

  it('an empty manuscript has only its placeholders', () => {
    const m = M(T([]), PL('main'), P(ph('a', 'root', null), ph('b', 'root', 'a')));
    expect(keys(m)).toEqual(['ph:a', 'ph:b']);
    expect(m.rows.map((r) => r.id)).toEqual(['main']);
    expect(m.cells.size).toBe(0);
  });

  it('a placeholder repeated in the file shows once', () => {
    expect(keys(M(T([F('c1', [D('a')])]), [], P(ph('x', 'root', 'c1'), ph('x', 'root', null))))).toEqual(['ph:x', 'c1']);
  });
});

describe('columns, story order (DoD #6)', () => {
  const tree = T([
    F('c1', [D('a', { story_sort: 'S10' }), D('b', { story_sort: 'S2' }), D('c')]),
    F('c2', [D('d', { story_sort: ' S2 ' }), D('e', { story_sort: 'S1' })]),
  ]);

  it('distinct trimmed keys, numeric order (S2 < S10), then Unsorted', () => {
    const m = M(tree, [], null, 'story');
    expect(keys(m)).toEqual(['sort:S1', 'sort:S2', 'sort:S10', 'unsorted']);
    expect(m.columns.at(-1)!.kind).toBe('unsorted');
  });

  it('cells by key, binder order; unsorted holds the rest', () => {
    const m = M(tree, [], null, 'story');
    expect(cellOf(m, 'sort:S2', NO_PLOTLINE)).toEqual(['b', 'd']);
    expect(cellOf(m, 'unsorted', NO_PLOTLINE)).toEqual(['c']);
    expect(m.columnOf.get('a')).toBe('sort:S10');
  });

  it('ISO-like keys sort as written (1989-08-14T18 < 1989-08-14T21 < 1989-08-15T06)', () => {
    const t2 = T([F('c', [D('x', { story_sort: '1989-08-15T06' }), D('y', { story_sort: '1989-08-14T21' }), D('z', { story_sort: '1989-08-14T18' })])]);
    expect(keys(M(t2, [], null, 'story'))).toEqual(['sort:1989-08-14T18', 'sort:1989-08-14T21', 'sort:1989-08-15T06', 'unsorted']);
  });

  it('the header is the first scene\'s story_date, else the key', () => {
    const t2 = T([F('c', [D('x', { story_sort: 'k1', story_date: ' 1989-08-14 ' }), D('y', { story_sort: 'k1', story_date: 'other' }), D('z', { story_sort: 'k2' })])]);
    const m = M(t2, [], null, 'story');
    expect(m.columns.map((c) => c.title)).toEqual(['1989-08-14', 'k2', null]);
  });

  it('a number key counts as text; a blank one is unsorted', () => {
    const t2 = T([F('c', [D('x', { story_sort: 3 }), D('y', { story_sort: '  ' }), D('z', { story_sort: 12 })])]);
    const m = M(t2, [], null, 'story');
    expect(keys(m)).toEqual(['sort:3', 'sort:12', 'unsorted']);
    expect(cellOf(m, 'unsorted', NO_PLOTLINE)).toEqual(['y']);
  });

  it('no placeholders in story order', () => {
    expect(keys(M(tree, [], P(ph('x', 'root', null)), 'story'))).not.toContain('ph:x');
  });
});

describe('rows and cells (DoD #6)', () => {
  it('rows are the plotlines in order; No plotline only while a scene needs it', () => {
    const tree = T([F('c1', [D('a', { plotlines: ['kai'] }), D('b', { plotlines: ['main'] })])]);
    expect(M(tree, PL('main', 'kai')).rows.map((r) => r.id)).toEqual(['main', 'kai']);
    const t2 = T([F('c1', [D('a', { plotlines: ['kai'] }), D('b')])]);
    expect(M(t2, PL('main', 'kai')).rows.map((r) => r.id)).toEqual(['main', 'kai', NO_PLOTLINE]);
  });

  it('a scene in two plotlines has a card in both rows', () => {
    const m = M(T([F('c1', [D('a', { plotlines: ['main', 'harbour'] })])]), PL('main', 'harbour'));
    expect(cellOf(m, 'c1', 'main')).toEqual(['a']);
    expect(cellOf(m, 'c1', 'harbour')).toEqual(['a']);
  });

  it('an unknown plotline id goes under No plotline; a known one wins over it', () => {
    const m = M(T([F('c1', [D('a', { plotlines: ['ghost'] }), D('b', { plotlines: ['ghost', 'main'] })])]), PL('main'));
    expect(cellOf(m, 'c1', NO_PLOTLINE)).toEqual(['a']);
    expect(cellOf(m, 'c1', 'main')).toEqual(['b']);
  });

  it('a plotline listed twice (or as a scalar, or padded) counts once', () => {
    const known = new Set(['main', 'kai']);
    expect(rowsOf(D('a', { plotlines: ['main', ' main', 'kai'] }), known)).toEqual(['main', 'kai']);
    expect(rowsOf(D('a', { plotlines: 'kai' }), known)).toEqual(['kai']);
    expect(rowsOf(D('a', { plotlines: [] }), known)).toEqual([NO_PLOTLINE]);
  });

  it('no plotlines yet: one No plotline row once there is a column to type in', () => {
    expect(M(T([]), [], P(ph('a', 'root', null))).rows).toEqual([{ id: NO_PLOTLINE, name: null }]);
    expect(M(T([])).rows).toEqual([]);
  });

  it('cells keep binder order across nesting; loose scenes in root', () => {
    const tree = T([D('l1', { plotlines: ['m'] }), F('c1', [D('b', { plotlines: ['m'] }), D('a', { plotlines: ['m'] })]), D('l2', { plotlines: ['m'] })]);
    const m = M(tree, PL('m'));
    expect(cellOf(m, 'root', 'm')).toEqual(['l1', 'l2']);
    expect(cellOf(m, 'c1', 'm')).toEqual(['b', 'a']);
    expect(m.columns.find((c) => c.key === 'c1')!.scenes).toEqual(['b', 'a']);
    expect(m.cells.get(cellKey('c1', 'm'))).toEqual(['b', 'a']);
    expect(m.scenes.map((s) => s.id)).toEqual(['l1', 'b', 'a', 'l2']);
  });

  const big = () => {
    const lines = ['main', 'kai', 'harbour'];
    const chapters = Array.from({ length: 100 }, (_, c) =>
      F(`c${c}`, Array.from({ length: 20 }, (_, s) => D(`s${c}-${s}`, { plotlines: [lines[(c * 20 + s) % 3]], ...(s % 2 ? { story_sort: `S${c}-${s}` } : {}) }))),
    );
    const tree = T([F('p1', chapters.slice(0, 50)), F('p2', chapters.slice(50))]);
    const plot = P(ph('x', 'root', 'p2'), ph('y', 'root', 'x'), ph('z', 'root', 'y'));
    return { lines, tree, plot };
  };

  it('2,000 scenes in 100 chapters: 103 columns, 1,001 in story order', () => {
    const { lines, tree, plot } = big();
    expect(M(tree, PL(...lines), plot).columns).toHaveLength(103);
    expect(M(tree, PL(...lines), plot, 'story').columns).toHaveLength(1001);
  });

  timing('speed: 2,000 scenes in 100 chapters ≤ 20 ms', () => {
    const { lines, tree, plot } = big();
    for (let i = 0; i < 3; i++) M(tree, PL(...lines), plot);
    M(tree, PL(...lines), plot, 'story');
    const median = (f: () => void) => {
      const times = Array.from({ length: 7 }, () => {
        const t0 = performance.now();
        f();
        return performance.now() - t0;
      }).sort((a, b) => a - b);
      return times[3];
    };
    const ms = median(() => M(tree, PL(...lines), plot));
    const story = median(() => M(tree, PL(...lines), plot, 'story'));
    console.log(`[perf] gridModel 2,000 scenes / 100 chapters: manuscript ${ms.toFixed(2)} ms, story ${story.toFixed(2)} ms`);
    expect(ms).toBeLessThanOrEqual(20);
    expect(story).toBeLessThanOrEqual(20);
  });
});

describe('cellCreate (DoD #7)', () => {
  const tree = T([F('p1', [F('c1', [D('a', { plotlines: ['main'] }), D('b', { story_sort: 'S1' })]), F('c2', [D('c', { story_sort: 'S1' })])], 'Part One'), F('p2', [], 'Part Two')]);
  const plot = P(ph('x', 'p2', null, 'Chapter 3'));
  const stub = (lines?: string[], extra: Record<string, JsonValue> = {}) => ({
    status: 'idea',
    ...(lines || Object.keys(extra).length ? { meta: { ...(lines ? { plotlines: lines } : {}), ...extra } } : {}),
  });

  it('a chapter: one node_create at the end of its folder, with the stub meta', () => {
    const m = M(tree, PL('main', 'kai'), plot);
    expect(cellCreate(m, tree, plot, 'c1', 'kai', 'Mara finds the letter', OPTS)).toEqual([
      { cmd: 'node_create', parent: 'c1', kind: 'doc', title: 'Mara finds the letter', index: null, meta: stub(['kai']) },
    ]);
  });

  it('the title is trimmed; a blank one or an unknown column makes nothing', () => {
    const m = M(tree, PL('main'), plot);
    expect(cellCreate(m, tree, plot, 'c1', 'main', '  Hi  ', OPTS)[0]).toMatchObject({ title: 'Hi' });
    expect(cellCreate(m, tree, plot, 'c1', 'main', '   ', OPTS)).toEqual([]);
    expect(cellCreate(m, tree, plot, 'nope', 'main', 'Hi', OPTS)).toEqual([]);
  });

  it('the No plotline row writes no plotlines', () => {
    const m = M(tree, PL('main'), plot);
    expect(cellCreate(m, tree, plot, 'c2', NO_PLOTLINE, 'Hi', OPTS)).toEqual([{ cmd: 'node_create', parent: 'c2', kind: 'doc', title: 'Hi', index: null, meta: { status: 'idea' } }]);
  });

  it('Loose scenes: the root', () => {
    const t2 = T([D('l'), F('c1', [D('a')])]);
    const m = M(t2, PL('main'));
    expect(cellCreate(m, t2, null, 'root', 'main', 'Hi', OPTS)).toEqual([{ cmd: 'node_create', parent: 'root', kind: 'doc', title: 'Hi', index: null, meta: stub(['main']) }]);
  });

  it('a placeholder after null: its folder at index 0, the scene in it, then plot_set without it', () => {
    const m = M(tree, PL('main'), plot);
    expect(cellCreate(m, tree, plot, 'ph:x', 'main', 'Hi', OPTS)).toEqual([
      { cmd: 'node_create', parent: 'p2', kind: 'folder', title: 'Chapter 3', index: 0 },
      { cmd: 'node_create', parent: NEW_FOLDER, kind: 'doc', title: 'Hi', index: null, meta: stub(['main']) },
      { cmd: 'plot_set', plot: { structure: null, columns: [] }, placeholder: 'x' },
    ]);
  });

  it('a placeholder after a real sibling at i: index i + 1', () => {
    const p = P(ph('x', 'p1', 'c1'));
    const m = M(tree, PL('main'), p);
    expect(cellCreate(m, tree, p, 'ph:x', 'main', 'Hi', OPTS)[0]).toEqual({ cmd: 'node_create', parent: 'p1', kind: 'folder', title: 'Ph x', index: 1 });
  });

  it('a placeholder after a chain: its real anchor\'s index + 1', () => {
    const p = P(ph('x', 'p1', 'c2'), ph('y', 'p1', 'x'), ph('z', 'p1', 'y'));
    expect(placeholderTarget(tree, p, p.columns[2])).toEqual({ parent: 'p1', index: 2 });
    const q = P(ph('x', 'root', null), ph('y', 'root', 'x'));
    expect(placeholderTarget(tree, q, q.columns[1])).toEqual({ parent: 'root', index: 0 });
  });

  it('a stale anchor: the end of its parent; a gone parent: the root\'s end', () => {
    expect(placeholderTarget(tree, P(), ph('x', 'p1', 'gone'))).toEqual({ parent: 'p1', index: null });
    expect(placeholderTarget(tree, P(), ph('x', 'gone', null))).toEqual({ parent: 'root', index: null });
  });

  it('placeholders anchored to it follow the new folder; untitled gets the untitled name', () => {
    const p = P(ph('x', 'root', 'p2', null), ph('y', 'root', 'x'), ph('w', 'p2', null));
    const m = M(tree, PL('main'), p);
    const calls = cellCreate(m, tree, p, 'ph:x', 'main', 'Hi', OPTS);
    expect(calls[0]).toEqual({ cmd: 'node_create', parent: 'root', kind: 'folder', title: 'Untitled column', index: 2 });
    expect(calls[2]).toEqual({ cmd: 'plot_set', placeholder: 'x', plot: P(ph('y', 'root', NEW_FOLDER), ph('w', 'p2', null)) });
    expect(resolvePlot((calls[2] as { plot: PlotConfig }).plot, 'f1').columns[0].after).toBe('f1');
  });

  it('story order: right after the column\'s binder-last scene, in its folder, with story_sort', () => {
    const m = M(tree, PL('main'), plot, 'story');
    expect(cellCreate(m, tree, plot, 'sort:S1', 'main', 'Hi', OPTS)).toEqual([
      { cmd: 'node_create', parent: 'c2', kind: 'doc', title: 'Hi', index: 1, meta: stub(['main'], { story_sort: 'S1' }) },
    ]);
  });

  it('Unsorted: the end of the last chapter in manuscript order, no story_sort', () => {
    const m = M(tree, PL('main'), plot, 'story');
    expect(cellCreate(m, tree, plot, 'unsorted', 'main', 'Hi', OPTS)).toEqual([{ cmd: 'node_create', parent: 'c2', kind: 'doc', title: 'Hi', index: null, meta: stub(['main']) }]);
  });

  it('Unsorted with no chapter at all: the root', () => {
    const t2 = T([]);
    const m = M(t2, [], null, 'story');
    expect(cellCreate(m, t2, null, 'unsorted', NO_PLOTLINE, 'Hi', OPTS)).toEqual([{ cmd: 'node_create', parent: 'root', kind: 'doc', title: 'Hi', index: null, meta: { status: 'idea' } }]);
  });

  it('a story key with its last scene in a deeper folder: after that scene there', () => {
    const t2 = T([F('c1', [D('a', { story_sort: 'k' })]), F('c2', [D('b'), D('c', { story_sort: 'k' }), D('d')])]);
    const m = M(t2, [], null, 'story');
    expect(cellCreate(m, t2, null, 'sort:k', NO_PLOTLINE, 'Hi', OPTS)[0]).toMatchObject({ parent: 'c2', index: 2 });
  });
});

describe('cardMove (DoD #7)', () => {
  const tree = T([
    F('c1', [D('a', { plotlines: ['main'] }), D('b', { plotlines: ['kai', 'main', 'ghost'] }), D('c', { plotlines: ['main'] })]),
    F('c2', [D('d', { plotlines: ['main'] }), D('e', { plotlines: ['kai'] })]),
    F('p2', [], 'Part Two'),
  ]);
  const plot = P(ph('x', 'p2', null, 'Chapter 3'));
  const m = M(tree, PL('main', 'kai', 'harbour'), plot);
  const mv = (card: { id: string; row: string }, target: Parameters<typeof cardMove>[4], mode: 'move' | 'add' = 'move') => plain(cardMove(m, tree, plot, card, target, mode, OPTS));

  it('to another column\'s end: node_move equal to dropToMove inside its folder', () => {
    const to = dropToMove(tree, 'a', 'c2', 'inside')!;
    expect(mv({ id: 'a', row: 'main' }, { column: 'c2', row: 'main' })).toEqual([{ cmd: 'node_move', id: 'a', ...to }]);
    expect(to).toEqual({ parent: 'c2', index: 2 });
  });

  it('before a card in another column: equal to dropToMove before it', () => {
    expect(mv({ id: 'a', row: 'main' }, { column: 'c2', row: 'main', at: { id: 'd', pos: 'before' } })).toEqual([{ cmd: 'node_move', id: 'a', ...dropToMove(tree, 'a', 'd', 'before')! }]);
  });

  it('after a card in another column: equal to dropToMove after it', () => {
    expect(mv({ id: 'c', row: 'main' }, { column: 'c2', row: 'main', at: { id: 'd', pos: 'after' } })).toEqual([{ cmd: 'node_move', id: 'c', parent: 'c2', index: 1 }]);
  });

  it('within its own cell: a new place is a node_move; its own spot is nothing', () => {
    expect(mv({ id: 'c', row: 'main' }, { column: 'c1', row: 'main', at: { id: 'a', pos: 'before' } })).toEqual([{ cmd: 'node_move', id: 'c', parent: 'c1', index: 0 }]);
    expect(mv({ id: 'b', row: 'main' }, { column: 'c1', row: 'main', at: { id: 'a', pos: 'after' } })).toEqual([]);
    expect(mv({ id: 'b', row: 'main' }, { column: 'c1', row: 'main', at: { id: 'b', pos: 'before' } })).toEqual([]);
    expect(mv({ id: 'b', row: 'main' }, { column: 'c1', row: 'main' })).toEqual([]);
  });

  it('across rows: the dragged row\'s id replaced in place (unknown ids kept)', () => {
    expect(mv({ id: 'b', row: 'main' }, { column: 'c1', row: 'harbour' })).toEqual([{ cmd: 'doc_set_meta', id: 'b', patch: { meta: { plotlines: ['kai', 'harbour', 'ghost'] } } }]);
  });

  it('across rows, the position in the other stack is ignored (no node_move)', () => {
    expect(mv({ id: 'a', row: 'main' }, { column: 'c1', row: 'kai', at: { id: 'b', pos: 'after' } })).toEqual([{ cmd: 'doc_set_meta', id: 'a', patch: { meta: { plotlines: ['kai'] } } }]);
  });

  it('Shift adds the target row instead', () => {
    expect(mv({ id: 'a', row: 'main' }, { column: 'c1', row: 'kai' }, 'add')).toEqual([{ cmd: 'doc_set_meta', id: 'a', patch: { meta: { plotlines: ['main', 'kai'] } } }]);
  });

  it('Shift onto a row it already has, or onto No plotline: nothing', () => {
    expect(mv({ id: 'b', row: 'main' }, { column: 'c1', row: 'kai' }, 'add')).toEqual([]);
    expect(mv({ id: 'a', row: 'main' }, { column: 'c1', row: NO_PLOTLINE }, 'add')).toEqual([]);
  });

  it('onto No plotline: removed; the last one removed clears the key', () => {
    expect(mv({ id: 'b', row: 'kai' }, { column: 'c1', row: NO_PLOTLINE })).toEqual([{ cmd: 'doc_set_meta', id: 'b', patch: { meta: { plotlines: ['main', 'ghost'] } } }]);
    expect(mv({ id: 'a', row: 'main' }, { column: 'c1', row: NO_PLOTLINE })).toEqual([{ cmd: 'doc_set_meta', id: 'a', patch: { meta: { plotlines: null } } }]);
  });

  it('replacing with a row it already has keeps one', () => {
    expect(mv({ id: 'b', row: 'kai' }, { column: 'c1', row: 'main' })).toEqual([{ cmd: 'doc_set_meta', id: 'b', patch: { meta: { plotlines: ['main', 'ghost'] } } }]);
  });

  it('from No plotline: the target row is added', () => {
    const t2 = T([F('c1', [D('a'), D('g', { plotlines: ['ghost'] })])]);
    const m2 = M(t2, PL('main'));
    expect(plain(cardMove(m2, t2, null, { id: 'a', row: NO_PLOTLINE }, { column: 'c1', row: 'main' }, 'move', OPTS))).toEqual([{ cmd: 'doc_set_meta', id: 'a', patch: { meta: { plotlines: ['main'] } } }]);
    expect(plain(cardMove(m2, t2, null, { id: 'g', row: NO_PLOTLINE }, { column: 'c1', row: 'main' }, 'move', OPTS))).toEqual([{ cmd: 'doc_set_meta', id: 'g', patch: { meta: { plotlines: ['ghost', 'main'] } } }]);
  });

  it('a plotline edit carries its rows, so the store works it out again from the scene when it runs (review fix)', () => {
    const calls = cardMove(m, tree, plot, { id: 'b', row: 'main' }, { column: 'c1', row: 'harbour' }, 'move', OPTS);
    expect(calls).toEqual([{ cmd: 'doc_set_meta', id: 'b', patch: { meta: { plotlines: ['kai', 'harbour', 'ghost'] } }, lines: { from: 'main', to: 'harbour', mode: 'move' } }]);
    const edit = (calls[0] as Extract<Call, { cmd: 'doc_set_meta' }>).lines!;
    const now = { ...m.nodes.get('b')!, meta: { ...m.nodes.get('b')!.meta, plotlines: ['main', 'kai', 'ghost', 'extra'] } };
    expect(plotlinesPatch(now, edit.from, edit.to, edit.mode)).toEqual({ meta: { plotlines: ['harbour', 'kai', 'ghost', 'extra'] } });
  });

  it('diagonal: the move, then the plotline edit', () => {
    expect(mv({ id: 'a', row: 'main' }, { column: 'c2', row: 'kai' })).toEqual([
      { cmd: 'node_move', id: 'a', parent: 'c2', index: 2 },
      { cmd: 'doc_set_meta', id: 'a', patch: { meta: { plotlines: ['kai'] } } },
    ]);
  });

  it('onto a placeholder: its chapter folder, node_move into it, then plot_set without it', () => {
    expect(mv({ id: 'a', row: 'main' }, { column: 'ph:x', row: 'main' })).toEqual([
      { cmd: 'node_create', parent: 'p2', kind: 'folder', title: 'Chapter 3', index: 0 },
      { cmd: 'node_move', id: 'a', parent: NEW_FOLDER, index: 0 },
      { cmd: 'plot_set', plot: P(), placeholder: 'x' },
    ]);
  });

  it('an unknown card or column: nothing', () => {
    expect(mv({ id: 'zz', row: 'main' }, { column: 'c2', row: 'main' })).toEqual([]);
    expect(mv({ id: 'a', row: 'main' }, { column: 'nope', row: 'main' })).toEqual([]);
  });

  it('story order: a new column writes its story_sort; Unsorted clears it; the same column nothing', () => {
    const t2 = T([F('c1', [D('a', { story_sort: 'S1', plotlines: ['main'] }), D('b', { story_sort: 'S2', plotlines: ['main'] }), D('c', { plotlines: ['main'] })])]);
    const s = M(t2, PL('main', 'kai'), null, 'story');
    const go = (id: string, column: string, row = 'main') => plain(cardMove(s, t2, null, { id, row: 'main' }, { column, row, at: { id: 'b', pos: 'before' } }, 'move', OPTS));
    expect(go('a', 'sort:S2')).toEqual([{ cmd: 'doc_set_meta', id: 'a', patch: { meta: { story_sort: 'S2' } } }]);
    expect(go('a', 'unsorted')).toEqual([{ cmd: 'doc_set_meta', id: 'a', patch: { meta: { story_sort: null } } }]);
    expect(go('c', 'sort:S1')).toEqual([{ cmd: 'doc_set_meta', id: 'c', patch: { meta: { story_sort: 'S1' } } }]);
    expect(go('a', 'sort:S1')).toEqual([]);
    expect(go('a', 'sort:S2', 'kai')).toEqual([
      { cmd: 'doc_set_meta', id: 'a', patch: { meta: { story_sort: 'S2' } } },
      { cmd: 'doc_set_meta', id: 'a', patch: { meta: { plotlines: ['kai'] } } },
    ]);
  });

  it('plotlinesPatch: same row is nothing', () => {
    expect(plotlinesPatch(D('a', { plotlines: ['main'] }), 'main', 'main', 'move')).toBeNull();
  });
});

describe('keyMove (DoD #7, #10)', () => {
  const tree = T([
    F('c1', [D('a', { plotlines: ['main'] }), D('b', { plotlines: ['main'] })]),
    F('c2', [D('c', { plotlines: ['kai'] })]),
    F('p2', [], 'Part Two'),
  ]);
  const plot = P(ph('x', 'p2', null));
  const m = M(tree, PL('main', 'kai'), plot);
  const k = (id: string, row: string, key: Parameters<typeof keyMove>[4], mm = m) => plain(keyMove(mm, tree, plot, { id, row }, key, OPTS));

  it('Alt+→: the end of the next chapter (as dropToMove inside it)', () => {
    expect(k('a', 'main', 'right')).toEqual([{ cmd: 'node_move', id: 'a', ...dropToMove(tree, 'a', 'c2', 'inside')! }]);
  });

  it('Alt+←: the end of the previous chapter; nothing at the first column', () => {
    expect(k('c', 'kai', 'left')).toEqual([{ cmd: 'node_move', id: 'c', parent: 'c1', index: 2 }]);
    expect(k('a', 'main', 'left')).toEqual([]);
  });

  it('Alt+→ into a placeholder makes its chapter', () => {
    expect(k('c', 'kai', 'right').map((c) => c.cmd)).toEqual(['node_create', 'node_move', 'plot_set']);
    expect(k('c', 'kai', 'right')[0]).toMatchObject({ kind: 'folder', parent: 'p2', index: 0 });
  });

  it('Alt+↓ / Alt+↑ replace the row; nothing past the edge', () => {
    expect(k('a', 'main', 'down')).toEqual([{ cmd: 'doc_set_meta', id: 'a', patch: { meta: { plotlines: ['kai'] } } }]);
    expect(k('c', 'kai', 'up')).toEqual([{ cmd: 'doc_set_meta', id: 'c', patch: { meta: { plotlines: ['main'] } } }]);
    expect(k('a', 'main', 'up')).toEqual([]);
    expect(k('c', 'kai', 'down')).toEqual([]);
  });

  it('Alt+Shift+↓ adds the next row', () => {
    expect(k('a', 'main', 'add-down')).toEqual([{ cmd: 'doc_set_meta', id: 'a', patch: { meta: { plotlines: ['main', 'kai'] } } }]);
    expect(k('c', 'kai', 'add-up')).toEqual([{ cmd: 'doc_set_meta', id: 'c', patch: { meta: { plotlines: ['kai', 'main'] } } }]);
  });

  it('Alt+PageDown / PageUp: the binder\'s Alt+↓ / Alt+↑ target', () => {
    expect(k('a', 'main', 'later')).toEqual([{ cmd: 'node_move', id: 'a', ...moveDelta(tree, 'a', 1)! }]);
    expect(k('b', 'main', 'earlier')).toEqual([{ cmd: 'node_move', id: 'b', ...moveDelta(tree, 'b', -1)! }]);
    expect(k('a', 'main', 'earlier')).toEqual([{ cmd: 'node_move', id: 'a', parent: 'root', index: 0 }]);
    const t2 = T([D('z'), F('c9', [D('y')])]);
    expect(keyMove(M(t2), t2, null, { id: 'z', row: NO_PLOTLINE }, 'earlier', OPTS)).toEqual([]);
  });

  it('Alt+PageUp in story order: nothing', () => {
    const s = M(tree, PL('main', 'kai'), plot, 'story');
    expect(k('b', 'main', 'earlier', s)).toEqual([]);
  });

  it('Alt+→ in story order: the next story column', () => {
    const t2 = T([F('c1', [D('a', { story_sort: 'S1' }), D('b', { story_sort: 'S2' })])]);
    const s = M(t2, [], null, 'story');
    expect(plain(keyMove(s, t2, null, { id: 'a', row: NO_PLOTLINE }, 'right', OPTS))).toEqual([{ cmd: 'doc_set_meta', id: 'a', patch: { meta: { story_sort: 'S2' } } }]);
    expect(plain(keyMove(s, t2, null, { id: 'b', row: NO_PLOTLINE }, 'right', OPTS))).toEqual([{ cmd: 'doc_set_meta', id: 'b', patch: { meta: { story_sort: null } } }]);
  });
});

describe('placeholder columns', () => {
  it('Add column on an empty manuscript: the root, after null, then after the last placeholder', () => {
    const tree = T([]);
    const p1 = addPlaceholder(M(tree), tree, null, 'Chapter 1');
    expect(p1.columns).toEqual([{ id: '', title: 'Chapter 1', parent: 'root', after: null }]);
    const with1 = P(ph('a', 'root', null));
    expect(addPlaceholder(M(tree, [], with1), tree, with1, 'Chapter 2').columns[1]).toEqual({ id: '', title: 'Chapter 2', parent: 'root', after: 'a' });
  });

  it('Add column after a chapter: its parent, after its folder (a part\'s chapter too)', () => {
    const tree = T([F('p1', [F('c1', [D('a')])]), F('c2', [D('b')])]);
    expect(addPlaceholder(M(tree), tree, null, 'X').columns[0]).toMatchObject({ parent: 'root', after: 'c2' });
    const t2 = T([F('p1', [F('c1', [D('a')])])]);
    expect(addPlaceholder(M(t2), t2, null, 'X').columns[0]).toMatchObject({ parent: 'p1', after: 'c1' });
  });

  it('Add column after Loose scenes only: the root\'s end', () => {
    const tree = T([D('a'), D('b')]);
    expect(addPlaceholder(M(tree), tree, null, 'X').columns[0]).toMatchObject({ parent: 'root', after: 'b' });
  });

  it('placeholders whose part went to the trash (shown last) are skipped: Add column goes after the last column with a home; none moves beside them (review fix)', () => {
    const tree = T([F('c1', [D('a')])]);
    const plot = P(ph('o1', 'gone', null), ph('o2', 'gone', 'o1'));
    const m = M(tree, [], plot);
    expect(m.columns.map((c) => c.key)).toEqual(['c1', 'ph:o1', 'ph:o2']);
    const next = addPlaceholder(m, tree, plot, 'X');
    expect(next.columns.at(-1)).toEqual({ id: '', title: 'X', parent: 'root', after: 'c1' });
    const withNew = P(ph('o1', 'gone', null), ph('o2', 'gone', 'o1'), ph('n', 'root', 'c1'));
    const m2 = M(tree, [], withNew);
    expect(m2.columns.map((c) => c.key)).toEqual(['c1', 'ph:n', 'ph:o1', 'ph:o2']);
    expect(movePlaceholder(m2, tree, withNew, 'n', 1)).toBeNull();
    expect(movePlaceholder(m2, tree, withNew, 'o1', -1)!.columns.find((c) => c.id === 'o1')).toMatchObject({ parent: 'root' });
  });

  it('keeps the structure and other sub-keys', () => {
    const tree = T([]);
    const plot: PlotConfig = { structure: { template: 'save-the-cat', beats: [] }, columns: [] };
    expect(addPlaceholder(M(tree), tree, plot, 'X').structure).toEqual(plot.structure);
  });

  it('Move left: the two afters swap (DoD #9: column 3 left)', () => {
    const tree = T([]);
    const plot = P(ph('a', 'root', null), ph('b', 'root', 'a'), ph('c', 'root', 'b'));
    const next = movePlaceholder(M(tree, [], plot), tree, plot, 'c', -1)!;
    expect(next.columns).toEqual([ph('a', 'root', null), ph('b', 'root', 'c'), ph('c', 'root', 'a')]);
    expect(keys(M(tree, [], next))).toEqual(['ph:a', 'ph:c', 'ph:b']);
  });

  it('Remove: the follower takes its anchor (DoD #9)', () => {
    const plot = P(ph('a', 'root', null), ph('b', 'root', 'c'), ph('c', 'root', 'a'));
    expect(removePlaceholder(plot, 'c').columns).toEqual([ph('a', 'root', null), ph('b', 'root', 'a')]);
    expect(removePlaceholder(plot, 'zz')).toBe(plot);
  });

  it('Move right past a placeholder, its follower taking the old anchor', () => {
    const tree = T([]);
    const plot = P(ph('a', 'root', null), ph('b', 'root', 'a'), ph('c', 'root', 'b'));
    const next = movePlaceholder(M(tree, [], plot), tree, plot, 'a', 1)!;
    expect(keys(M(tree, [], next))).toEqual(['ph:b', 'ph:a', 'ph:c']);
  });

  it('Move right past a chapter, and left before a chapter', () => {
    const tree = T([F('c1', [D('a')]), F('c2', [D('b')])]);
    const plot = P(ph('x', 'root', null));
    const right = movePlaceholder(M(tree, [], plot), tree, plot, 'x', 1)!;
    expect(right.columns).toEqual([ph('x', 'root', 'c1')]);
    expect(keys(M(tree, [], right))).toEqual(['c1', 'ph:x', 'c2']);
    const left = movePlaceholder(M(tree, [], right), tree, right, 'x', -1)!;
    expect(keys(M(tree, [], left))).toEqual(['ph:x', 'c1', 'c2']);
    const p2 = P(ph('y', 'root', 'c2'));
    expect(keys(M(tree, [], movePlaceholder(M(tree, [], p2), tree, p2, 'y', -1)!))).toEqual(['c1', 'ph:y', 'c2']);
  });

  it('Move left before a chapter that follows another placeholder', () => {
    const tree = T([F('c1', [D('a')]), F('c2', [D('b')])]);
    const plot = P(ph('w', 'root', 'c1'), ph('y', 'root', 'c2'));
    const next = movePlaceholder(M(tree, [], plot), tree, plot, 'y', -1)!;
    expect(keys(M(tree, [], next))).toEqual(['c1', 'ph:w', 'ph:y', 'c2']);
  });

  it('Move into a part: takes the neighbour\'s parent', () => {
    const tree = T([F('p1', [F('c1', [D('a')])]), F('c2', [D('b')])]);
    const plot = P(ph('x', 'root', 'p1'));
    const left = movePlaceholder(M(tree, [], plot), tree, plot, 'x', -1)!;
    expect(left.columns[0]).toEqual(ph('x', 'p1', null));
    expect(keys(M(tree, [], left))).toEqual(['ph:x', 'c1', 'c2']);
  });

  it('no move past the edges or before Loose scenes', () => {
    const tree = T([D('l'), F('c1', [D('a')])]);
    const plot = P(ph('x', 'root', null));
    const m = M(tree, [], plot);
    expect(keys(m)).toEqual(['root', 'ph:x', 'c1']);
    expect(movePlaceholder(m, tree, plot, 'x', -1)).toBeNull();
    const end = P(ph('x', 'root', 'c1'));
    expect(movePlaceholder(M(tree, [], end), tree, end, 'x', 1)).toBeNull();
  });

  it('Rename', () => {
    expect(renamePlaceholder(P(ph('x', 'root', null)), 'x', 'The Letter').columns[0].title).toBe('The Letter');
  });

  it('manuscriptColumns ignores the plot\'s structure', () => {
    expect(manuscriptColumns(T([]), { structure: { template: 'custom', beats: [] }, columns: [] })).toEqual([]);
  });
});

describe('plotlines', () => {
  it('Add: a slug id, -2 on a clash; the name trimmed', () => {
    expect(plotlineAdd([], ' Main plot ')).toEqual([{ id: 'main', name: 'Main plot' }]);
    expect(plotlineAdd([{ id: 'main', name: 'Main' }], 'Main')).toEqual([
      { id: 'main', name: 'Main' },
      { id: 'main-2', name: 'Main' },
    ]);
  });

  it('Rename, Move up / down, Remove', () => {
    const list = PL('a', 'b', 'c');
    expect(plotlineRename(list, 'b', ' Bee ')[1]).toEqual({ id: 'b', name: 'Bee' });
    expect(plotlineMove(list, 'b', 1)!.map((p) => p.id)).toEqual(['a', 'c', 'b']);
    expect(plotlineMove(list, 'a', -1)).toBeNull();
    expect(plotlineMove(list, 'c', 1)).toBeNull();
    expect(plotlineRemove(list, 'b').map((p) => p.id)).toEqual(['a', 'c']);
  });
});

describe('keyboard grid (DoD #11)', () => {
  const tree = T([F('c1', [D('a', { plotlines: ['m'] }), D('b', { plotlines: ['m'] })]), F('c2', [D('c', { plotlines: ['k'] })]), F('c3')]);
  const m = M(tree, PL('m', 'k'));

  it('↓ walks a stack card by card, then its add slot, then the next row', () => {
    let f = { column: 'c1', row: 'm', id: 'a' as string | null };
    f = gridNav(m, f, 'down')!;
    expect(f.id).toBe('b');
    f = gridNav(m, f, 'down')!;
    expect(f).toEqual({ column: 'c1', row: 'm', id: null });
    f = gridNav(m, f, 'down')!;
    expect(f).toEqual({ column: 'c1', row: 'k', id: null });
    expect(gridNav(m, f, 'down')).toBeNull();
  });

  it('↑ into a stack lands on its last card', () => {
    expect(gridNav(m, { column: 'c1', row: 'k', id: null }, 'up')).toEqual({ column: 'c1', row: 'm', id: 'b' });
  });

  it('←/→ keep the place in the stack, empty cells are stops', () => {
    expect(gridNav(m, { column: 'c1', row: 'm', id: 'b' }, 'right')).toEqual({ column: 'c2', row: 'm', id: null });
    expect(gridNav(m, { column: 'c2', row: 'k', id: 'c' }, 'left')).toEqual({ column: 'c1', row: 'k', id: null });
    expect(gridNav(m, { column: 'c2', row: 'm', id: null }, 'left')).toEqual({ column: 'c1', row: 'm', id: 'a' });
    expect(gridNav(m, { column: 'c1', row: 'm', id: null }, 'right')).toEqual({ column: 'c2', row: 'm', id: null });
    expect(gridNav(m, { column: 'c1', row: 'm', id: 'a' }, 'left')).toBeNull();
  });

  it('Home / End along the row; Ctrl+Home / End to the grid\'s first / last', () => {
    expect(gridNav(m, { column: 'c2', row: 'k', id: 'c' }, 'home')).toEqual({ column: 'c1', row: 'k', id: null });
    expect(gridNav(m, { column: 'c1', row: 'm', id: 'b' }, 'end')).toEqual({ column: 'c3', row: 'm', id: null });
    expect(gridNav(m, { column: 'c3', row: 'k', id: null }, 'first')).toEqual({ column: 'c1', row: 'm', id: 'a' });
    expect(gridNav(m, { column: 'c1', row: 'm', id: 'a' }, 'last')).toEqual({ column: 'c3', row: 'k', id: null });
  });

  it('resolveFocus: kept, followed to the card\'s new cell, else the first stop', () => {
    expect(resolveFocus(m, null)).toEqual({ column: 'c1', row: 'm', id: 'a' });
    expect(resolveFocus(m, { column: 'c2', row: 'k', id: 'c' })).toEqual({ column: 'c2', row: 'k', id: 'c' });
    expect(resolveFocus(m, { column: 'c3', row: 'm', id: 'c' })).toEqual({ column: 'c2', row: 'k', id: 'c' });
    expect(resolveFocus(m, { column: 'c1', row: 'm', id: 'gone' })).toEqual({ column: 'c1', row: 'm', id: null });
    expect(resolveFocus(m, { column: 'zz', row: 'm', id: null })).toEqual({ column: 'c1', row: 'm', id: 'a' });
    expect(resolveFocus(M(T([])), null)).toBeNull();
  });
});
