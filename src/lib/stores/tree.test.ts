import { describe, expect, it } from 'vitest';
import { sampleTree } from '../test/mock-adapter';
import type { BinderNode, BinderTree } from '../ipc';
import { ancestors, dropToMove, flatten, insertionPoint, isNoop, locate, manuscriptPosition, moveDelta, trail } from './tree';

const tree = sampleTree();

describe('tree helpers', () => {
  it('locates nodes with parent and index', () => {
    expect(locate(tree, 's2')).toMatchObject({ parent: { id: 'ch1' }, index: 1, inTrash: false });
    expect(locate(tree, 'root0000')?.parent).toBeNull();
    expect(locate(tree, 'nope')).toBeNull();
  });

  it('trail: the titles from the top level down to a node', () => {
    const ch1 = locate(tree, 'ch1')!.node.title;
    expect(trail(tree, 's2')).toEqual([ch1, locate(tree, 's2')!.node.title]);
    expect(trail(tree, 'nope')).toEqual([]);
  });

  it('flattens visible rows and skips collapsed children', () => {
    expect(flatten(tree.manuscript, new Set()).map((r) => `${r.depth}:${r.node.id}`)).toEqual([
      '0:ch1',
      '1:s1',
      '1:s2',
      '0:ch2',
      '1:s3',
      '0:s4',
    ]);
    expect(flatten(tree.manuscript, new Set(['ch1'])).map((r) => r.node.id)).toEqual(['ch1', 'ch2', 's3', 's4']);
  });

  it('flatten keeps the Row objects of rows that did not change', () => {
    const before = flatten(tree.manuscript, new Set());
    const s3 = locate(tree, 's3')!.node;
    const ch2 = { ...locate(tree, 'ch2')!.node, children: [{ ...s3, counts: { words: 9, chars: 40 } }] };
    const root = { ...tree.manuscript, children: tree.manuscript.children.map((n) => (n.id === 'ch2' ? ch2 : n)) };
    const after = flatten(root, new Set(), before);
    const same = after.map((r, i) => r === before[i]);
    expect(after.map((r) => r.node.id)).toEqual(['ch1', 's1', 's2', 'ch2', 's3', 's4']);
    expect(same).toEqual([true, true, true, false, false, true]);
    const folded = flatten(root, new Set(['ch1']), after);
    expect(folded[0]).not.toBe(after[0]);
    expect(folded[1]).toBe(after[3]);
  });

  describe('moveDelta (Alt+↑/↓)', () => {
    it('swaps with siblings', () => {
      expect(moveDelta(tree, 's1', 1)).toEqual({ parent: 'ch1', index: 1 });
      expect(moveDelta(tree, 's2', -1)).toEqual({ parent: 'ch1', index: 0 });
      expect(moveDelta(tree, 'ch2', -1)).toEqual({ parent: 'root0000', index: 0 });
    });

    it('steps out of a folder at its edges', () => {
      expect(moveDelta(tree, 's1', -1)).toEqual({ parent: 'root0000', index: 0 });
      expect(moveDelta(tree, 's2', 1)).toEqual({ parent: 'root0000', index: 1 });
      expect(moveDelta(tree, 's3', 1)).toEqual({ parent: 'root0000', index: 2 });
    });

    it('stops at the manuscript edges', () => {
      expect(moveDelta(tree, 'ch1', -1)).toBeNull();
      expect(moveDelta(tree, 's4', 1)).toBeNull();
      expect(moveDelta(tree, 'root0000', 1)).toBeNull();
    });
  });

  describe('dropToMove', () => {
    it('drops before / after a sibling (index after removal)', () => {
      expect(dropToMove(tree, 's1', 's2', 'after')).toEqual({ parent: 'ch1', index: 1 });
      expect(dropToMove(tree, 's4', 'ch1', 'before')).toEqual({ parent: 'root0000', index: 0 });
      expect(dropToMove(tree, 's1', 's3', 'before')).toEqual({ parent: 'ch2', index: 0 });
    });

    it('drops inside a folder at the end', () => {
      expect(dropToMove(tree, 's4', 'ch1', 'inside')).toEqual({ parent: 'ch1', index: 2 });
      expect(dropToMove(tree, 's1', 'ch1', 'inside')).toEqual({ parent: 'ch1', index: 1 });
    });

    it('refuses impossible drops', () => {
      expect(dropToMove(tree, 'ch1', 's1', 'after')).toBeNull();
      expect(dropToMove(tree, 's1', 's2', 'inside')).toBeNull();
      expect(dropToMove(tree, 's1', 's1', 'after')).toBeNull();
      expect(dropToMove(tree, 'root0000', 's1', 'after')).toBeNull();
    });

    it('detects no-op moves', () => {
      expect(isNoop(tree, 's1', { parent: 'ch1', index: 0 })).toBe(true);
      expect(isNoop(tree, 's1', { parent: 'ch1', index: 1 })).toBe(false);
    });
  });

  it('picks where new nodes go', () => {
    expect(insertionPoint(tree, null)).toEqual({ parent: 'root0000', index: null });
    expect(insertionPoint(tree, 'ch2')).toEqual({ parent: 'ch2', index: null });
    expect(insertionPoint(tree, 's1')).toEqual({ parent: 'ch1', index: 1 });
  });
});

describe('manuscriptPosition (P1 spine bookmark)', () => {
  function counted(words: Record<string, number>, chars: Record<string, number> = {}): BinderTree {
    const t = sampleTree();
    const set = (n: BinderNode): BinderNode => {
      const children = n.children.map(set);
      const w = n.kind === 'folder' ? children.reduce((a, c) => a + c.counts.words, 0) : (words[n.id] ?? 0);
      const c = n.kind === 'folder' ? children.reduce((a, k) => a + k.counts.chars, 0) : (chars[n.id] ?? (words[n.id] ?? 0) * 5);
      return { ...n, children, counts: { words: w, chars: c } };
    };
    return { ...t, manuscript: set(t.manuscript), trash: t.trash };
  }
  const t = counted({ s1: 100, s2: 300, s3: 50, s4: 50 });

  it('is the count before the scene plus half its own, over the total', () => {
    expect(manuscriptPosition(t, 's1', 'words')).toBeCloseTo(50 / 500);
    expect(manuscriptPosition(t, 's2', 'words')).toBeCloseTo(250 / 500);
    expect(manuscriptPosition(t, 's3', 'words')).toBeCloseTo(425 / 500);
    expect(manuscriptPosition(t, 's4', 'words')).toBeCloseTo(475 / 500);
  });

  it('follows the unit', () => {
    const tree = counted({ s1: 100, s2: 0, s3: 0, s4: 100 }, { s1: 900, s2: 0, s3: 0, s4: 100 });
    expect(manuscriptPosition(tree, 's4', 'words')).toBeCloseTo(150 / 200);
    expect(manuscriptPosition(tree, 's4', 'chars')).toBeCloseTo(950 / 1000);
    expect(manuscriptPosition(tree, 's1', 'words')).toBeCloseTo(50 / 200);
    expect(manuscriptPosition(tree, 's1', 'chars')).toBeCloseTo(450 / 1000);
  });

  it('goes by scene index when nothing is counted yet', () => {
    const zero = sampleTree();
    expect(manuscriptPosition(zero, 's1', 'words')).toBeCloseTo(0.5 / 4);
    expect(manuscriptPosition(zero, 's3', 'words')).toBeCloseTo(2.5 / 4);
    expect(manuscriptPosition(zero, 's4', 'words')).toBeCloseTo(3.5 / 4);
  });

  it('is null for a folder, a trashed scene or an unknown id', () => {
    const trashed: BinderTree = { ...t, trash: [{ ...locate(t, 's4')!.node, id: 'gone' }] };
    expect(manuscriptPosition(t, 'ch1', 'words')).toBeNull();
    expect(manuscriptPosition(t, 'root0000', 'words')).toBeNull();
    expect(manuscriptPosition(trashed, 'gone', 'words')).toBeNull();
    expect(manuscriptPosition(t, 'nope', 'words')).toBeNull();
  });

  it('ancestors: the folders above a node, outermost first', () => {
    expect(ancestors(t, 's3')).toEqual(['ch2']);
    expect(ancestors(t, 's4')).toEqual([]);
    expect(ancestors(t, 'nope')).toEqual([]);
  });
});
