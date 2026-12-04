import { describe, expect, it } from 'vitest';
import type { BinderNode, BinderTree, PlotColumn, PlotConfig } from '../ipc';
import { planSections, sceneGroups } from './steps';

const node = (id: string, kind: 'doc' | 'folder', children: BinderNode[] = [], title = id.toUpperCase()): BinderNode => ({
  id,
  kind,
  title,
  path: `manuscript/${id}`,
  label: null,
  status: null,
  trashed_from: null,
  counts: { words: 10, chars: 50 },
  synopsis: null,
  keywords: [],
  meta: {},
  doc_type: null,
  compile: true,
  children,
});
const D = (id: string) => node(id, 'doc');
const F = (id: string, children: BinderNode[] = [], title?: string) => node(id, 'folder', children, title);
const T = (children: BinderNode[]): BinderTree => ({ manuscript: F('root', children, 'Manuscript'), trash: [] });
const ph = (id: string, parent: string, after: string | null, title: string | null = `Ph ${id}`): PlotColumn => ({ id, title, parent, after });
const P = (...columns: PlotColumn[]): PlotConfig => ({ structure: null, columns });
const shape = (tree: BinderTree, plot: PlotConfig | null) =>
  planSections(tree, plot).map((g) => (g.planned ? `planned:${g.column}:${g.title}` : `${g.loose ? 'loose' : g.folder}:${g.scenes.map((s) => s.id).join(',')}`));

describe('planSections', () => {
  it('no tree, no sections', () => {
    expect(planSections(null, null)).toEqual([]);
  });

  it('chapters keep their scenes and planned chapters sit where the grid puts them', () => {
    const tree = T([F('c1', [D('a'), D('b')]), F('c2', [D('c')])]);
    expect(shape(tree, P(ph('x', 'root', 'c1', 'Chapter 1½'), ph('y', 'root', 'c2', null)))).toEqual(['c1:a,b', 'planned:ph:x:Chapter 1½', 'c2:c', 'planned:ph:y:null']);
  });

  it('a planned chapter under a part carries the part kicker', () => {
    const tree = T([F('p1', [F('c1', [D('a')])], 'Part One')]);
    const planned = planSections(tree, P(ph('x', 'p1', 'c1'))).find((g) => g.planned);
    expect(planned).toMatchObject({ planned: true, column: 'ph:x', kicker: 'Part One' });
  });

  it('loose scenes at the root come first', () => {
    expect(shape(T([D('a'), F('c1', [D('b')])]), null)).toEqual(['loose:a', 'c1:b']);
  });

  it('only planned chapters: an empty loose group still leads, so the plan has somewhere to add a scene', () => {
    expect(shape(T([]), P(ph('x', 'root', null)))).toEqual(['loose:', 'planned:ph:x:Ph x']);
  });

  it('sceneGroups is planSections without the planned chapters', () => {
    const tree = T([F('c1', [D('a')])]);
    const plot = P(ph('x', 'root', 'c1'));
    expect(sceneGroups(tree, plot).map((g) => g.folder)).toEqual(['c1']);
  });
});
