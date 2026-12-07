import { describe, expect, it } from 'vitest';
import type { BinderNode } from '../ipc';
import { buildTaskRequest, sameText, scenesOf, scopeIds, sentRangeTarget } from './taskHelpers';

function docNode(id: string): BinderNode {
  return { id, kind: 'doc', title: id, file: `${id}.md`, children: [] } as unknown as BinderNode;
}

function folderNode(id: string, children: BinderNode[]): BinderNode {
  return { id, kind: 'folder', title: id, file: `${id}/`, children } as unknown as BinderNode;
}

describe('ai taskHelpers', () => {
  it('scenesOf flattens nested folder hierarchies into doc nodes', () => {
    const part = folderNode('part-1', [
      folderNode('ch-1', [docNode('s1'), docNode('s2')]),
      docNode('s3'),
    ]);
    expect(scenesOf(part).map((n) => n.id)).toEqual(['s1', 's2', 's3']);
  });

  it('sameText trims and treats nullish values as empty', () => {
    expect(sameText(null, '')).toBe(true);
    expect(sameText(undefined, '   ')).toBe(true);
    expect(sameText('  hello ', 'hello')).toBe(true);
    expect(sameText('hello', 'world')).toBe(false);
  });

  it('sentRangeTarget extracts single-doc targets with ranges only', () => {
    const range = { start: 2, end: 10 };
    expect(sentRangeTarget({ kind: 'edit', id: 'd1', range, instruction: null })).toEqual({ doc: 'd1', range });
    expect(sentRangeTarget({ kind: 'feedback', id: 'd2', range: null, focus: null })).toBeNull();
    expect(sentRangeTarget({ kind: 'continuity', ids: ['d3'], range })).toEqual({ doc: 'd3', range });
    expect(sentRangeTarget({ kind: 'continuity', ids: ['d3', 'd4'], range })).toBeNull();
    expect(sentRangeTarget({ kind: 'ask', question: 'why?' })).toBeNull();
  });

  it('scopeIds and buildTaskRequest build scope-aware requests', () => {
    const ch1 = folderNode('ch-1', [docNode('s1'), docNode('s2')]);
    const part = folderNode('part-1', [ch1, docNode('s3')]);
    const ctx = { doc: 's1', range: { start: 0, end: 5 }, chapter: ch1, part };

    expect(scopeIds(ctx, 'chapter', 'continuity')).toEqual(['ch-1']);
    expect(scopeIds(ctx, 'chapter', 'synopsis')).toEqual(['s1', 's2', 'ch-1']);
    expect(scopeIds(ctx, 'part', 'synopsis')).toEqual(['ch-1', 'part-1']);
    expect(buildTaskRequest('edit', ctx, 'selection', ' tighten ', ctx.range)).toEqual({
      kind: 'edit',
      id: 's1',
      range: ctx.range,
      instruction: 'tighten',
    });
    expect(buildTaskRequest('ask', ctx, 'book', ' who? ', null)).toEqual({ kind: 'ask', question: 'who?' });
    expect(buildTaskRequest('unmark', ctx, 'scene', '', null)).toBeNull();
  });
});
