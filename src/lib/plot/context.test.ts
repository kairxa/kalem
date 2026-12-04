import { describe, expect, it } from 'vitest';

import type { BinderNode, BinderTree } from '../ipc';
import { contextLevels } from './context';

const base = { label: null, status: null, trashed_from: null, keywords: [], meta: {}, doc_type: null, compile: true, counts: { words: 0, chars: 0 } };
const doc = (id: string): BinderNode => ({ ...base, id, kind: 'doc', title: id, path: `${id}.md`, synopsis: null, children: [] });
const folder = (id: string, synopsis: string | null, children: BinderNode[]): BinderNode => ({ ...base, id, kind: 'folder', title: `T ${id}`, path: id, synopsis, children });
const tree = (children: BinderNode[], trash: BinderNode[] = []): BinderTree => ({ manuscript: folder('root', 'the root never counts', children), trash });
const book = { logline: 'A ferry that stopped running.' };
const levels = (t: BinderTree, id: string, info: { logline: string | null } | null = book) =>
  contextLevels(t, info, id).map((i) => `${i.level}:${i.id}:${i.text}`);

describe('contextLevels', () => {
  it('a scene at the root: the book only', () => {
    expect(levels(tree([doc('s1')]), 's1')).toEqual(['book::A ferry that stopped running.']);
    expect(levels(tree([doc('s1')]), 's1', { logline: '  ' })).toEqual([]);
    expect(levels(tree([doc('s1')]), 's1', null)).toEqual([]);
  });

  it('a chapter at the root: book and chapter, no part', () => {
    const t = tree([folder('ch1', 'The festival night.', [doc('s1')])]);
    expect(levels(t, 's1')).toEqual(['book::A ferry that stopped running.', 'chapter:ch1:The festival night.']);
    const item = contextLevels(t, book, 's1')[1];
    expect(item.title).toBe('T ch1');
  });

  it('part › chapter: all three, book first', () => {
    const t = tree([folder('p1', 'Mara comes home.', [folder('ch1', 'The ferry never comes.', [doc('s1')])])]);
    expect(levels(t, 's1')).toEqual(['book::A ferry that stopped running.', 'part:p1:Mara comes home.', 'chapter:ch1:The ferry never comes.']);
  });

  it('deeper nesting: only the nearest two folders', () => {
    const t = tree([folder('b1', 'Book one', [folder('p1', 'Part', [folder('ch1', 'Chapter', [doc('s1')])])])]);
    expect(levels(t, 's1', null)).toEqual(['part:p1:Part', 'chapter:ch1:Chapter']);
  });

  it('only levels with text show; none → no stack', () => {
    const t = tree([folder('p1', 'Part text', [folder('ch1', '  ', [doc('s1')])]), folder('p2', null, [folder('ch2', null, [doc('s2')])])]);
    expect(levels(t, 's1', null)).toEqual(['part:p1:Part text']);
    expect(levels(t, 's2', null)).toEqual([]);
    expect(levels(t, 's2')).toEqual(['book::A ferry that stopped running.']);
  });

  it('texts are trimmed', () => {
    const t = tree([folder('ch1', '  Night.  ', [doc('s1')])]);
    expect(contextLevels(t, { logline: ' Sea. ' }, 's1').map((i) => i.text)).toEqual(['Sea.', 'Night.']);
  });

  it('the trash, a folder, an unknown id or no tree: nothing', () => {
    const t = tree([folder('ch1', 'Chapter', [doc('s1')])], [folder('old', 'Gone', [doc('s9')])]);
    expect(levels(t, 's9')).toEqual([]);
    expect(levels(t, 'ch1')).toEqual([]);
    expect(levels(t, 'nope')).toEqual([]);
    expect(contextLevels(null, book, 's1')).toEqual([]);
  });
});
