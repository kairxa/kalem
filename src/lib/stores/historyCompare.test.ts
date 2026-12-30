import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ipc, type Diff, type Version } from '../ipc';
import { binder } from './binder.svelte';
import { editorSession } from './editorSession.svelte';
import { history } from './history.svelte';

const v = (id: string, absent = false): Version => ({
  id,
  at: '2026-12-30T10:00:00Z',
  kind: 'checkpoint',
  title: null,
  reason: null,
  absent,
  counts: { words: 100, chars: 500 },
  delta: { words: 10, chars: 50 },
  files: 1,
  device: null,
  origin: null,
});

const fakeDiff = (text: string): Diff => ({
  ops: [{ kind: 'equal', text }],
  inserted: { words: 0, chars: 0 },
  deleted: { words: 0, chars: 0 },
});

describe('history store compare-to', () => {
  beforeEach(() => {
    history.reset();
    history.setScope('scene');
    editorSession.activeId = 'doc-1';
    vi.spyOn(binder, 'find').mockReturnValue({
      node: { id: 'doc-1', kind: 'doc', title: 'Scene 1', path: 'manuscript/scene-1.md', children: [] },
      parent: null,
      inTrash: false,
      index: 0,
    } as unknown as ReturnType<typeof binder.find>);
    history.versions = [v('v3'), v('v2'), v('v1'), v('v0', true), v('v-1', true)];
  });

  afterEach(() => {
    vi.restoreAllMocks();
    editorSession.activeId = null;
    history.reset();
  });

  it('orders pairs chronologically, disables self/double-absent targets, returns to Now, and clears stale diff on error', async () => {
    const compareSpy = vi.spyOn(ipc, 'historyCompare').mockResolvedValue(fakeDiff('ok'));

    await history.select('v3');
    expect(history.canCompareWith(history.versions[0])).toBe(false);
    expect(history.canCompareWith(history.versions[2])).toBe(true);

    await history.setCompareTo('v1');
    expect(history.comparePair?.older.id).toBe('v1');
    expect(history.comparePair?.newer?.id).toBe('v3');
    expect(compareSpy).toHaveBeenLastCalledWith('doc-1', 'v1', 'v3', history.granularity);

    await history.setCompareTo(null);
    expect(history.compareToId).toBeNull();
    expect(history.comparePair?.older.id).toBe('v3');
    expect(history.comparePair?.newer).toBeNull();

    await history.select('v0');
    expect(history.canCompareWith(history.versions[4])).toBe(false);
    await history.setCompareTo('v-1');
    expect(history.compareToId).toBeNull();

    await history.select('v1');
    await history.setCompareTo('v2');
    expect(history.comparePair?.older.id).toBe('v1');
    expect(history.comparePair?.newer?.id).toBe('v2');

    compareSpy.mockRejectedValueOnce(new Error('boom'));
    await history.select('v2');
    expect(history.compareToId).toBeNull();
    expect(history.diff).toBeNull();
  });
});
