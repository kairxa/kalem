import { describe, expect, it } from 'vitest';
import type { BinderNode, FieldDef, JsonValue, TagDef } from '../ipc';
import { allColumns, folderRows, nextSort, sortNodes, sortValue, toggleColumn, visibleColumns, type SortContext } from './outliner';

const FIELDS: FieldDef[] = [
  { key: 'pov', name: null, type: 'codex-ref', options: [], reserved: true },
  { key: 'story_sort', name: null, type: 'sort-key', options: [], reserved: true },
  { key: 'age', name: 'Age', type: 'number', options: [], reserved: false },
];
const STATUSES: TagDef[] = ['todo', 'draft', 'revised', 'done'].map((id) => ({ id, name: null, color: 'nezumi' }));
const ctx: SortContext = { fields: FIELDS, unit: 'words', statuses: STATUSES, labels: [] };

function doc(id: string, opts: { words?: number; chars?: number; status?: string; meta?: Record<string, JsonValue>; title?: string } = {}): BinderNode {
  return {
    id,
    kind: 'doc',
    title: opts.title ?? id,
    path: id,
    label: null,
    status: opts.status ?? null,
    trashed_from: null,
    counts: { words: opts.words ?? 0, chars: opts.chars ?? (opts.words ?? 0) * 3 },
    synopsis: null,
    keywords: [],
    meta: opts.meta ?? {},
    doc_type: null,
    compile: true,
    children: [],
  };
}

describe('columns', () => {
  it('lists every column with the fields in order, and keeps the title visible', () => {
    expect(allColumns(FIELDS)).toEqual(['title', 'status', 'label', 'meta.pov', 'meta.story_sort', 'meta.age', 'words', 'keywords', 'synopsis']);
    expect(visibleColumns(null, FIELDS)).toEqual(['title', 'status', 'label', 'meta.pov', 'words', 'synopsis']);
    expect(visibleColumns(['words', 'meta.gone'], FIELDS)).toEqual(['title', 'words']);
    const cols = visibleColumns(null, FIELDS);
    expect(toggleColumn(cols, 'title', FIELDS)).toEqual(cols);
    expect(toggleColumn(cols, 'meta.age', FIELDS)).toEqual(['title', 'status', 'label', 'meta.pov', 'meta.age', 'words', 'synopsis']);
    expect(toggleColumn(cols, 'status', FIELDS)).not.toContain('status');
  });
});

describe('rows', () => {
  it('walks the scope in binder order with a group row per folder', () => {
    const ch: BinderNode = { ...doc('ch1'), kind: 'folder', children: [doc('a', { words: 5 }), doc('b', { words: 7 })], counts: { words: 12, chars: 36 } };
    const part: BinderNode = { ...doc('p'), kind: 'folder', children: [doc('intro'), ch] };
    expect(folderRows(part).map((r) => [r.kind, r.node.id, r.depth, r.kind === 'group' ? r.scenes : null])).toEqual([
      ['row', 'intro', 0, null],
      ['group', 'ch1', 0, 2],
      ['row', 'a', 1, null],
      ['row', 'b', 1, null],
    ]);
  });
});

describe('sort', () => {
  it('cycles ascending → descending → binder order', () => {
    expect(nextSort(null, 'words')).toEqual({ col: 'words', dir: 'ascending' });
    expect(nextSort({ col: 'words', dir: 'ascending' }, 'words')).toEqual({ col: 'words', dir: 'descending' });
    expect(nextSort({ col: 'words', dir: 'descending' }, 'words')).toBeNull();
    expect(nextSort({ col: 'words', dir: 'descending' }, 'title')).toEqual({ col: 'title', dir: 'ascending' });
  });

  it('sorts numbers numerically in the current unit, with empty values last both ways', () => {
    const nodes = [doc('a', { words: 900 }), doc('b', { words: 80 }), doc('c', { words: 1000 })];
    expect(sortNodes(nodes, { col: 'words', dir: 'ascending' }, ctx, 'en').map((n) => n.id)).toEqual(['b', 'a', 'c']);
    const mixed = [doc('short', { words: 50, chars: 200 }), doc('long', { words: 10, chars: 900 })];
    expect(sortNodes(mixed, { col: 'words', dir: 'ascending' }, ctx, 'en').map((n) => n.id)).toEqual(['long', 'short']);
    expect(sortNodes(mixed, { col: 'words', dir: 'ascending' }, { ...ctx, unit: 'chars' }, 'en').map((n) => n.id)).toEqual(['short', 'long']);
    const ages = [doc('x', { meta: { age: '12' } }), doc('y'), doc('z', { meta: { age: 3 } }), doc('w', { meta: { age: 'old' } })];
    expect(sortNodes(ages, { col: 'meta.age', dir: 'ascending' }, ctx, 'en').map((n) => n.id)).toEqual(['z', 'x', 'w', 'y']);
    expect(sortNodes(ages, { col: 'meta.age', dir: 'descending' }, ctx, 'en').map((n) => n.id)).toEqual(['w', 'x', 'z', 'y']);
  });

  it('collates text and sort keys numerically, and statuses in their defined order', () => {
    const keys = [doc('a', { meta: { story_sort: '0010' } }), doc('b', { meta: { story_sort: '9' } }), doc('c', { meta: { story_sort: 'Day 2' } }), doc('d', { meta: { story_sort: 'day 10' } })];
    expect(sortNodes(keys, { col: 'meta.story_sort', dir: 'ascending' }, ctx, 'en').map((n) => n.id)).toEqual(['b', 'a', 'c', 'd']);
    const st = [doc('a', { status: 'done' }), doc('b', { status: 'todo' }), doc('c'), doc('d', { status: 'Draft' })];
    expect(sortNodes(st, { col: 'status', dir: 'ascending' }, ctx, 'en').map((n) => n.id)).toEqual(['b', 'd', 'a', 'c']);
    expect(sortValue(doc('t', { title: '  ' }), 'title', ctx)).toBeNull();
  });

  it('M7b review fix: a POV holding an entry id sorts by the entry\'s title, among the POVs written as text', () => {
    const titles: Record<string, string> = { kaiasano: 'Kai Asano' };
    const rctx: SortContext = { ...ctx, refText: (v) => titles[v.trim()] ?? v };
    const nodes = [doc('a', { meta: { pov: 'Mara' } }), doc('b', { meta: { pov: 'kaiasano' } }), doc('c', { meta: { pov: 'Hana' } })];
    expect(sortValue(nodes[1], 'meta.pov', rctx)).toBe('Kai Asano');
    expect(sortNodes(nodes, { col: 'meta.pov', dir: 'ascending' }, rctx, 'en').map((n) => n.id)).toEqual(['c', 'b', 'a']);
    expect(sortValue(nodes[1], 'meta.pov', ctx)).toBe('kaiasano');
  });

  it('M7a: the derived beat field sorts in template order, ids it lacks after, empty last', () => {
    const beat: FieldDef = { key: 'beat', name: null, type: 'choice', options: ['opening-image', 'catalyst', 'midpoint', 'finale'], reserved: true };
    const bctx: SortContext = { ...ctx, fields: [...FIELDS, beat] };
    const nodes = [
      doc('a', { meta: { beat: 'finale' } }),
      doc('b', { meta: { beat: ' catalyst ' } }),
      doc('c'),
      doc('d', { meta: { beat: 'zzz-gone' } }),
      doc('e', { meta: { beat: 'midpoint' } }),
      doc('f', { meta: { beat: 'opening-image' } }),
    ];
    expect(sortNodes(nodes, { col: 'meta.beat', dir: 'ascending' }, bctx, 'en').map((n) => n.id)).toEqual(['f', 'b', 'e', 'a', 'd', 'c']);
    expect(sortNodes(nodes, { col: 'meta.beat', dir: 'descending' }, bctx, 'en').map((n) => n.id)).toEqual(['d', 'a', 'e', 'b', 'f', 'c']);
    const own: FieldDef = { ...beat, reserved: false, options: ['z', 'a'] };
    const plain = [doc('x', { meta: { beat: 'z' } }), doc('y', { meta: { beat: 'a' } })];
    expect(sortNodes(plain, { col: 'meta.beat', dir: 'ascending' }, { ...ctx, fields: [own] }, 'en').map((n) => n.id)).toEqual(['y', 'x']);
  });
});
