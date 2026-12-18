import { describe, expect, it } from 'vitest';
import type { BinderNode, BinderTree } from '../ipc';
import {
  eligibleBatchTargets,
  rangeMultiSelection,
  reconcileSelection,
  toggleMultiSelection,
  topLevelTargets,
  validMoveDestinations,
} from './selection';

function node(id: string, kind: 'doc' | 'folder', children: BinderNode[] = [], title = id): BinderNode {
  return {
    id,
    kind,
    title,
    path: `${id}.md`,
    status: null,
    label: null,
    synopsis: null,
    keywords: [],
    meta: {},
    doc_type: null,
    compile: true,
    counts: { words: 0, chars: 0 },
    trashed_from: null,
    children,
  };
}

function sampleTree(): BinderTree {
  return {
    manuscript: node('ms', 'folder', [
      node('f1', 'folder', [node('s1', 'doc'), node('s2', 'doc')], 'Chapter 1'),
      node('f2', 'folder', [node('s3', 'doc'), node('f3', 'folder', [node('s4', 'doc')], 'Part B')], 'Chapter 2'),
      node('s5', 'doc'),
    ]),
    trash: [node('t1', 'doc')],
  };
}

describe('selection helpers', () => {
  it('starts multi-select with primary + clicked and clears when toggled below 2', () => {
    const valid = new Set(['s1', 's2', 's3']);
    const first = toggleMultiSelection(new Set(), null, 's1', 's2', valid);
    expect(first.ids).toEqual(['s1', 's2']);
    expect(first.anchor).toBe('s2');

    const added = toggleMultiSelection(new Set(first.ids), first.anchor, 's1', 's3', valid);
    expect(added.ids).toEqual(['s1', 's2', 's3']);

    const downToTwo = toggleMultiSelection(new Set(added.ids), added.anchor, 's1', 's1', valid);
    expect(downToTwo.ids).toEqual(['s2', 's3']);

    const downToOne = toggleMultiSelection(new Set(downToTwo.ids), downToTwo.anchor, 's1', 's2', valid);
    expect(downToOne.ids).toEqual([]);
  });

  it('ignores invalid or trash IDs and preserves range anchor across shifts', () => {
    const order = ['s1', 's2', 's3', 's4'];
    const valid = new Set(order);
    const r1 = rangeMultiSelection(order, null, 's1', 's3', false, valid);
    expect(r1.ids).toEqual(['s1', 's2', 's3']);
    expect(r1.anchor).toBe('s1');

    const r2 = rangeMultiSelection(order, r1.anchor, 's1', 's2', false, valid);
    expect(r2.ids).toEqual(['s1', 's2']);
    expect(r2.anchor).toBe('s1');

    const r3 = rangeMultiSelection(order, r2.anchor, 's1', 's1', false, valid);
    expect(r3.ids).toEqual([]);

    const trashClick = toggleMultiSelection(new Set(), null, 's1', 't1', valid);
    expect(trashClick.ids).toEqual([]);
  });

  it('walks manuscript in canonical preorder, deduplicating descendants and excluding root/trash', () => {
    const tree = sampleTree();
    const out = topLevelTargets(['s5', 's2', 'f1', 't1', 'ms', 's4', 'f2'], tree);
    expect(out).toEqual(['f1', 'f2', 's5']);
  });

  it('separates docs, folders, and topLevel targets accurately', () => {
    const tree = sampleTree();
    const res = eligibleBatchTargets(['s3', 'f1', 's1', 't1'], tree);
    expect(res.all).toEqual(['f1', 's1', 's3']);
    expect(res.docs).toEqual(['s1', 's3']);
    expect(res.folders).toEqual(['f1']);
    expect(res.topLevel).toEqual(['f1', 's3']);
  });

  it('disables cycle targets and already-in-parent destinations', () => {
    const tree = sampleTree();
    const dests = validMoveDestinations(['f2'], tree, 'Manuscript');
    const byId = new Map(dests.map((d) => [d.id, d.disabled]));
    expect(byId.get('ms')).toBe(true);
    expect(byId.get('f1')).toBe(false);
    expect(byId.get('f2')).toBe(true);
    expect(byId.get('f3')).toBe(true);
  });

  it('reconciles visible selection and surfaces single remaining item', () => {
    const res = reconcileSelection(new Set(['s1', 's2']), new Set(['s2', 's3']));
    expect(res.ids).toEqual([]);
    expect(res.singleRemaining).toBe('s2');
  });

  it('seeds multi-selection from anchor when primary matches clicked (Space workflow)', () => {
    const valid = new Set(['s1', 's2', 's3']);
    const seed = toggleMultiSelection(new Set(), null, 's1', 's1', valid);
    expect(seed.ids).toEqual([]);
    expect(seed.anchor).toBe('s1');

    const second = toggleMultiSelection(new Set(), seed.anchor, 's3', 's3', valid);
    expect(second.ids).toEqual(['s1', 's3']);
  });
});
