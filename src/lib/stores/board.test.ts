import { describe, expect, it } from 'vitest';
import type { BinderNode, BinderTree } from '../ipc';
import {
  bandIds,
  boardDropTarget,
  boardMoveTarget,
  collectionBand,
  collectionMoveItems,
  defaultScope,
  folderBands,
  gridMove,
  moveInList,
  scopeHas,
  scopeKey,
} from './board';
import { locate, moveDelta } from './tree';

function node(id: string, kind: 'doc' | 'folder', children: BinderNode[] = [], words = 0): BinderNode {
  const counts = kind === 'doc' ? { words, chars: words * 5 } : children.reduce((c, n) => ({ words: c.words + n.counts.words, chars: c.chars + n.counts.chars }), { words: 0, chars: 0 });
  return {
    id,
    kind,
    title: id.toUpperCase(),
    path: id,
    label: null,
    status: null,
    trashed_from: null,
    counts,
    synopsis: null,
    keywords: [],
    meta: {},
    doc_type: null,
    compile: true,
    children,
  };
}
const doc = (id: string, words = 10) => node(id, 'doc', [], words);
const folder = (id: string, children: BinderNode[]) => node(id, 'folder', children);

function sample(): BinderTree {
  return {
    manuscript: folder('root', [
      folder('part1', [doc('intro'), folder('ch1', [doc('s1', 100), doc('s2', 200), doc('s3', 300)]), folder('ch2', [doc('cap'), doc('kai', 0), folder('sub', [doc('deep')])])]),
      folder('part2', []),
      doc('loose'),
    ]),
    trash: [doc('gone')],
  };
}

describe('bands', () => {
  it('lists loose scenes first, then one band per child folder with numbered cards', () => {
    const tree = sample();
    const bands = folderBands(locate(tree, 'part1')!.node);
    expect(bands.map((b) => [b.kind, b.key, b.position, b.scenes])).toEqual([
      ['loose', 'loose', 0, 1],
      ['folder', 'ch1', 1, 3],
      ['folder', 'ch2', 2, 3],
    ]);
    expect(bands[1].items.map((i) => (i.kind === 'card' ? i.num : 'folder'))).toEqual(['1.1', '1.2', '1.3']);
    expect(bands[2].items.map((i) => (i.kind === 'card' ? i.num : i.node.id))).toEqual(['2.1', '2.2', 'sub']);
    expect(bands[1].counts.words).toBe(600);
    expect(bands[0].items.map((i) => i.kind === 'card' && i.num)).toEqual(['1']);
  });

  it('gives an empty folder one empty band (room for "New scene")', () => {
    const bands = folderBands(locate(sample(), 'part2')!.node);
    expect(bands).toHaveLength(1);
    expect(bands[0]).toMatchObject({ kind: 'loose', folderId: 'part2', items: [] });
  });

  it('a collection band keeps the given order and skips trashed, missing and folder ids', () => {
    const band = collectionBand(sample(), 'c1', 'Needs revision', ['s3', 'gone', 'nope', 'ch1', 's1']);
    expect(band.items.map((i) => [i.node.id, i.kind === 'card' && i.num])).toEqual([
      ['s3', '1'],
      ['s1', '2'],
    ]);
    expect(band.counts.words).toBe(400);
    expect(band).toMatchObject({ kind: 'collection', folderId: null, title: 'Needs revision' });
  });
});

describe('scope', () => {
  it('defaults to the selected folder, else the open scene part, else the manuscript', () => {
    const tree = sample();
    expect(defaultScope(tree, 'ch2', 's1')).toEqual({ kind: 'folder', id: 'ch2' });
    expect(defaultScope(tree, 's1', 's1')).toEqual({ kind: 'folder', id: 'part1' });
    expect(defaultScope(tree, null, 'intro')).toEqual({ kind: 'folder', id: 'part1' });
    expect(defaultScope(tree, null, 'deep')).toEqual({ kind: 'folder', id: 'ch2' });
    expect(defaultScope(tree, null, 'loose')).toEqual({ kind: 'folder', id: 'root' });
    expect(defaultScope(tree, null, 'gone')).toEqual({ kind: 'folder', id: 'root' });
    expect(defaultScope(tree, null, null)).toEqual({ kind: 'folder', id: 'root' });
    expect(scopeKey({ kind: 'collection', id: 'c1' })).toBe('collection:c1');
  });

  it('knows which nodes a scope shows', () => {
    const tree = sample();
    expect(scopeHas(tree, { kind: 'folder', id: 'part1' }, 'deep')).toBe(true);
    expect(scopeHas(tree, { kind: 'folder', id: 'part1' }, 'loose')).toBe(false);
    expect(scopeHas(tree, { kind: 'collection', id: 'c' }, 's1', ['s1'])).toBe(true);
  });
});

describe('grid navigation', () => {
  const bands = [['a0', 'a1', 'a2', 'a3', 'a4'], ['b0', 'b1'], [], ['d0', 'd1', 'd2', 'd3']];

  it('moves left/right through the flat order and Home/End to the ends', () => {
    expect(gridMove(bands, 3, 'a2', 'right')).toBe('a3');
    expect(gridMove(bands, 3, 'b0', 'left')).toBe('a4');
    expect(gridMove(bands, 3, 'a0', 'left')).toBeNull();
    expect(gridMove(bands, 3, 'b1', 'home')).toBe('a0');
    expect(gridMove(bands, 3, 'a1', 'end')).toBe('d3');
  });

  it('moves up/down by column, across bands, skipping empty ones', () => {
    expect(gridMove(bands, 3, 'a1', 'down')).toBe('a4');
    expect(gridMove(bands, 3, 'a2', 'down')).toBe('a4');
    expect(gridMove(bands, 3, 'a4', 'down')).toBe('b1');
    expect(gridMove(bands, 3, 'a3', 'down')).toBe('b0');
    expect(gridMove(bands, 3, 'b1', 'down')).toBe('d1');
    expect(gridMove(bands, 3, 'd3', 'down')).toBeNull();
    expect(gridMove(bands, 3, 'd2', 'up')).toBe('b1');
    expect(gridMove(bands, 3, 'b0', 'up')).toBe('a3');
    expect(gridMove(bands, 3, 'a4', 'up')).toBe('a1');
    expect(gridMove(bands, 3, 'a0', 'up')).toBeNull();
    expect(gridMove(bands, [2, 2, 1, 2], 'a2', 'down')).toBe('a4');
  });
});

describe('moves', () => {
  it('a card dropped before its previous sibling moves like the binder Alt+↑ (DoD 8)', () => {
    const tree = sample();
    expect(boardDropTarget(tree, 'kai', 'cap', 'before')).toEqual(moveDelta(tree, 'kai', -1));
    expect(boardDropTarget(tree, 'kai', 'cap', 'before')).toEqual({ parent: 'ch2', index: 0 });
  });

  it('Alt+arrows move one place, and across band edges', () => {
    const tree = sample();
    const bands = folderBands(locate(tree, 'part1')!.node);
    expect(bandIds(bands)).toEqual([['intro'], ['s1', 's2', 's3'], ['cap', 'kai', 'sub']]);
    expect(boardMoveTarget(tree, bands, 's2', -1)).toEqual({ parent: 'ch1', index: 0 });
    expect(boardMoveTarget(tree, bands, 's2', 1)).toEqual({ parent: 'ch1', index: 2 });
    expect(boardMoveTarget(tree, bands, 'cap', -1)).toEqual({ parent: 'ch1', index: 3 });
    expect(boardMoveTarget(tree, bands, 's3', 1)).toEqual({ parent: 'ch2', index: 0 });
    expect(boardMoveTarget(tree, bands, 's1', -1)).toEqual({ parent: 'part1', index: 1 });
    expect(boardMoveTarget(tree, bands, 'intro', 1)).toEqual({ parent: 'ch1', index: 0 });
    expect(boardMoveTarget(tree, bands, 'intro', -1)).toBeNull();
    expect(boardMoveTarget(tree, bands, 'kai', 1)).toEqual({ parent: 'ch2', index: 2 });
  });

  it('crosses into an empty band with "inside"', () => {
    const tree = sample();
    const root = folderBands(tree.manuscript);
    expect(bandIds(root)).toEqual([['loose'], ['intro', 'ch1', 'ch2'], []]);
    expect(boardDropTarget(tree, 'loose', 'part2', 'inside')).toEqual({ parent: 'part2', index: 0 });
  });

  it('reorders a manual collection list without touching hidden ids', () => {
    expect(moveInList(['a', 'x', 'b', 'c'], 'c', 'a', 'before')).toEqual(['c', 'a', 'x', 'b']);
    expect(moveInList(['a', 'b'], 'a', 'b', 'before')).toBeNull();
    expect(moveInList(['a', 'b'], 'a', 'zz', 'after')).toBeNull();
    expect(collectionMoveItems(['a', 'x', 'b', 'c'], ['a', 'b', 'c'], 'b', -1)).toEqual(['b', 'a', 'x', 'c']);
    expect(collectionMoveItems(['a', 'b'], ['a', 'b'], 'b', 1)).toBeNull();
  });
});
