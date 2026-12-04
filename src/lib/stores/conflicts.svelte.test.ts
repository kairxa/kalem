import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { ipc, type ConflictCompare, type ConflictInfo, type ConflictList } from '../ipc';
import { connectBackend } from './backend';
import { TestBackend } from '../test/mock-adapter';
import { binder } from './binder.svelte';
import { conflicts } from './conflicts.svelte';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';
import { ui } from './ui.svelte';
import { startOpenNotices } from '../sync/openNotices.svelte';
import { conflictPresentation } from '../sync/conflictCopy';

let backend: TestBackend;

const info = (id: string, extra: Partial<ConflictInfo> = {}): ConflictInfo => ({
  id,
  path: 'manuscript/s1.md',
  doc_id: 's1',
  title: 'Platform',
  kind: 'doc',
  source: 'syncthing',
  found_at: '2026-10-22T21:20:00+07:00',
  ...extra,
});

beforeEach(async () => {
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  backend = new TestBackend();
  backend.install();
  await backend.openSeed();
  const docCopy = backend.mock.conflictCopy('s1', 'syncthing', 'Their ferry.');
  backend.mock.dropConflict(docCopy.path, docCopy.text);
  backend.mock.dropConflict('kalem.sync-conflict-20261022-101500-ABCDEFG.yaml', 'title: x');
  ui.reset();
  await project.open('/home/me/lantern');
  await vi.waitFor(() => expect(conflicts.count).toBe(2));
});

afterEach(() => {
  conflicts.presentation = null;
  conflicts.reset();
  editorSession.reset();
  binder.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

const docId = () => conflicts.list.find((c) => c.kind === 'doc')!.id;
const projId = () => conflicts.list.find((c) => c.kind === 'project')!.id;

describe('conflicts store', () => {
  it('reads a conflict side by side (mine = the doc now)', async () => {
    await conflicts.open(docId());
    expect(backend.callsOf('conflict_read')).toEqual([{ id: docId(), granularity: 'word', instance: project.openContext?.instance }]);
    expect(conflicts.detail?.mine).toBe('The ferry was late.');
    expect(conflicts.detail?.theirs).toBe('Their ferry.');
  });

  it('take theirs: writes, reloads the open buffer, the list counts down', async () => {
    await binder.select('s1');
    const id = docId();
    await conflicts.open(id);
    expect(await conflicts.resolve({ kind: 'theirs' })).toBe(true);
    expect(backend.callsOf('conflict_resolve')).toEqual([{ id, resolution: { kind: 'theirs' }, instance: project.openContext?.instance }]);
    expect(editorSession.bodyOf('s1')).toBe('Their ferry.');
    expect(conflicts.count).toBe(1);
    expect(conflicts.detail).toBeNull();
  });

  it('merge by hand starts from mine; invalid YAML is refused inline and the copy stays', async () => {
    await conflicts.open(projId());
    conflicts.startMerge();
    expect(conflicts.merging).toBe(backend.mock.disk()['kalem.yaml']);
    conflicts.merging = 'fields: {';
    expect(await conflicts.resolve({ kind: 'merged', text: conflicts.merging })).toBe(false);
    expect(conflicts.error).toBeTruthy();
    expect(conflicts.count).toBe(2);
    expect(ui.toasts.filter((x) => x.kind === 'error')).toEqual([]);
  });

  it.each([['mine', 'theirs'], ['theirs', 'mine']] as const)(
    'sends the confirmed %s choice with a prepared %s choice',
    async (pressed, prepared) => {
      const instance = project.openContext!.instance;
      const id = docId();
      const comparison = await backend.call<ConflictCompare>('conflict_compare', { instance, id, granularity: 'word' });
      vi.spyOn(ipc, 'conflictCompare').mockResolvedValue({
        ...comparison, pending_resolution: { kind: prepared }, cleanup_pending: false, pending_finishable: true,
      });
      conflicts.presentation = conflictPresentation();
      await conflicts.open(id);
      expect(await conflicts.resolve({ kind: pressed })).toBe(true);
      expect(backend.callsOf('conflict_choose')).toEqual([
        { instance, id, revision: comparison.revision, resolution: { kind: pressed } },
      ]);
    },
  );

  it('SYNC_CONFLICT replaces the list; a resolved one on screen closes', async () => {
    await conflicts.open(docId());
    conflicts.replace([info('b')]);
    expect(conflicts.selectedId).toBeNull();
    expect(conflicts.count).toBe(1);
  });
});

describe('scoped conflict arrivals', () => {
  it('restores unread notices from a list and acknowledges one only on explicit close', async () => {
    const stop = startOpenNotices();
    try {
      const id = docId();
      expect(conflicts.arrivals).toEqual([]);
      await vi.waitFor(() => expect(ui.toasts).toHaveLength(1));
      const toast = ui.toasts[0];
      stop();
      expect(backend.callsOf('conflict_acknowledge')).toHaveLength(0);
      const restart = startOpenNotices();
      try {
        await vi.waitFor(() => expect(ui.toasts).toHaveLength(1));
        expect(ui.toasts[0].id).not.toBe(toast.id);
        ui.toasts[0].onClose?.();
        await vi.waitFor(() => expect(ui.toasts).toHaveLength(0));
        expect(backend.callsOf('conflict_acknowledge')).toEqual([{ id, instance: project.openContext?.instance }]);
        expect(conflicts.list.find((row) => row.id === id)?.notice_unread).toBeUndefined();
        expect(conflicts.count).toBe(2);
      } finally {
        restart();
      }
    } finally {
      stop();
    }
  });

  it('keeps the newer list and announces a fresh insertion already in the initial read', async () => {
    const instance = project.openContext!.instance;
    const original = await backend.call<ConflictList>('conflicts_open', { instance });
    const inserted = info('inserted');
    const newer = { ...original, sequence: original.sequence + 2, conflicts: [...original.conflicts, inserted] };
    conflicts.arrive({ list: newer, fresh: [] });
    const insertion = { list: { ...newer, sequence: newer.sequence - 1 }, fresh: [inserted] };
    conflicts.arrive(insertion);
    conflicts.arrive(insertion);
    expect(conflicts.list).toEqual(newer.conflicts);
    expect(conflicts.arrivals).toEqual([inserted]);
  });

  it('keeps an insertion that arrives while the initial list is waiting', async () => {
    const instance = project.openContext!.instance;
    const old = await backend.call<ConflictList>('conflicts_open', { instance });
    let deliver!: (list: ConflictList) => void;
    vi.spyOn(ipc, 'conflictsOpen').mockImplementationOnce(() => new Promise((resolve) => { deliver = resolve; }));
    const disconnect = await connectBackend();
    const initial = conflicts.load();
    const copy = backend.mock.conflictCopy('s1', 'dropbox', 'New copy.');
    const inserted = backend.mock.dropConflict(copy.path, copy.text)!;
    await vi.waitFor(() => expect(conflicts.arrivals).toEqual([inserted]));
    deliver(old);
    await initial;
    expect(conflicts.list.map((row) => row.id)).toContain(inserted.id);
    disconnect();
  });

  it('ignores a delayed arrival for a different open of the same files', async () => {
    const instance = project.openContext!.instance;
    const previous = await backend.call<ConflictList>('conflicts_open', { instance });
    await project.open('/home/me/lantern');
    expect(project.openContext!.instance).not.toBe(instance);
    await vi.waitFor(() => expect(conflicts.count).toBe(2));
    conflicts.arrive({ list: { ...previous, sequence: 999, conflicts: [info('old')] }, fresh: [info('old')] });
    expect(conflicts.list.map((row) => row.id)).toEqual(previous.conflicts.map((row) => row.id));
    expect(conflicts.arrivals).toEqual([]);
  });

  it('preserves unsaved merge drafts across close and reopen, clears on cancel, and blocks close while busy', async () => {
    const id = conflicts.list[0].id;
    expect(await conflicts.open(id)).toBe(true);
    conflicts.startMerge();
    conflicts.merging = 'Combined harbour draft.';

    conflicts.close();
    expect(conflicts.selectedId).toBeNull();
    expect(conflicts.merging).toBeNull();

    expect(await conflicts.open(id)).toBe(true);
    expect(conflicts.merging).toBe('Combined harbour draft.');

    conflicts.busy = true;
    conflicts.close();
    expect(conflicts.selectedId).toBe(id);
    conflicts.busy = false;

    conflicts.cancelMerge();
    expect(conflicts.merging).toBeNull();
    conflicts.close();
    expect(await conflicts.open(id)).toBe(true);
    expect(conflicts.merging).toBeNull();
  });

  it('discards a stashed merge draft if the live scene changed before reopening', async () => {
    const id = docId();
    const row = conflicts.list.find((c) => c.id === id)!;
    expect(await conflicts.open(id)).toBe(true);
    conflicts.startMerge();
    conflicts.merging = 'Stale merged draft.';
    conflicts.close();

    const doc = await backend.call<{ hash: string }>('doc_read', { id: row.doc_id });
    await backend.call('doc_write', { id: row.doc_id, body: 'Fresh scene edit written while away.', baseHash: doc.hash });
    expect(await conflicts.open(id)).toBe(true);
    expect(conflicts.merging).toBeNull();
    expect(conflicts.detail?.mine).toContain('Fresh scene edit written while away.');
  });

  it('closes an open guarded merge on stale refresh so the writer reviews the updated comparison', async () => {
    const id = docId();
    const row = conflicts.list.find((c) => c.id === id)!;
    conflicts.presentation = {
      stale: 'Changed while comparing',
      failed: 'Failed',
      gone: 'Gone',
      unsafe: 'Unsafe',
      firstPending: 'Pending',
      cleanup: 'Cleanup',
      labels: () => ({ kept: 'Kept', taken: 'Taken' }),
    } as never;
    expect(await conflicts.open(id)).toBe(true);
    conflicts.startMerge();
    conflicts.merging = 'Draft written before live edit.';

    const doc = await backend.call<{ hash: string }>('doc_read', { id: row.doc_id });
    await backend.call('doc_write', { id: row.doc_id, body: 'Newer scene written externally.', baseHash: doc.hash });

    expect(await conflicts.resolve({ kind: 'merged', text: conflicts.merging })).toBe(false);
    expect(conflicts.merging).toBeNull();
    expect(conflicts.notice).toBe('Changed while comparing');
    expect(conflicts.detail?.mine).toContain('Newer scene written externally.');

    conflicts.close();
    expect(await conflicts.open(id)).toBe(true);
    expect(conflicts.merging).toBeNull();
  });
});
