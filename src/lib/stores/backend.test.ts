import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { emit } from '@tauri-apps/api/event';
import { events } from '../ipc';
import { TestBackend } from '../test/mock-adapter';
import { connectBackend, flushDrafts } from './backend';
import { binder } from './binder.svelte';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';
import { stats } from './stats.svelte';
import { ui } from './ui.svelte';

let backend: TestBackend;

beforeEach(async () => {
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  backend = new TestBackend().install();
  ui.reset();
  await project.open('/home/me/lantern');
});

afterEach(() => {
  editorSession.reset();
  binder.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

describe('backend wiring', () => {
  it('refreshes the binder on tree_changed and replaces the project on reload', async () => {
    const off = await connectBackend();
    backend.mock.externalRemove('s4');
    await emit(events.EXTERNAL_CHANGE, { kind: 'tree_changed' });
    await vi.waitFor(() => expect(binder.rows.map((r) => r.node.id)).not.toContain('s4'));

    const snap = backend.snapshot();
    snap.project.title = 'Renamed on disk';
    await emit(events.PROJECT_RELOADED, snap);
    expect(project.info?.title).toBe('Renamed on disk');
    off();
  });

  it('re-reads the session after external changes (counts move, the session does not)', async () => {
    const off = await connectBackend();
    await vi.waitFor(() => expect(stats.status).not.toBeNull());
    backend.calls.length = 0;
    backend.editOnDisk('s4', 'A much longer ending now.');
    await emit(events.EXTERNAL_CHANGE, { kind: 'tree_changed' });
    await vi.waitFor(() => expect(backend.callsOf('session_status')).toHaveLength(1), { timeout: 2000 });
    expect(binder.find('s4')?.node.counts).toEqual({ words: 5, chars: 21 });
    expect(stats.sessionCount).toBe(0);
    off();
  });

  it('flushes dirty docs on window blur', async () => {
    const off = await connectBackend();
    await binder.select('s1');
    editorSession.markDirty('s1');
    window.dispatchEvent(new Event('blur'));
    await vi.waitFor(() => expect(backend.callsOf('doc_write')).toHaveLength(1));
    off();
  });

  it('project close keeps the project open when unsaved text cannot be saved or backed up', async () => {
    vi.useFakeTimers();
    try {
      await binder.select('s1');
      editorSession.markDirty('s1');
      backend.writeQueue = Array(40).fill({ error: { kind: 'io', message: 'Permission denied (os error 13)' } });
      backend.recoveryQueue = [{ error: { kind: 'io', message: 'Permission denied' } }];
      const closing = project.close();
      await vi.advanceTimersByTimeAsync(5000);
      await closing;
      expect(backend.callsOf('project_close')).toHaveLength(0);
      expect(ui.view).toBe('write');
      expect(editorSession.isOpen('s1')).toBe(true);
      backend.recoveryQueue = [{ error: { kind: 'io', message: 'Permission denied' } }];
      vi.setSystemTime(Date.now() + 60_000);
      const opening = project.open('/elsewhere');
      await vi.advanceTimersByTimeAsync(5000);
      expect(await opening).toBe(false);
      expect(backend.callsOf('project_open')).toHaveLength(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it('project close flushes, then calls project_close and returns to welcome', async () => {
    await binder.select('s1');
    editorSession.markDirty('s1');
    await project.close();
    const cmds = backend.calls.map((c) => c.cmd);
    expect(cmds.indexOf('doc_write')).toBeLessThan(cmds.indexOf('project_close'));
    expect(ui.view).toBe('welcome');
    expect(binder.tree).toBeNull();
  });

  it('flushDrafts (window close) commits a focused draft and waits for its write', async () => {
    let open!: () => void;
    backend.metaGate = new Promise<void>((r) => (open = r));
    const input = document.createElement('input');
    document.body.append(input);
    input.addEventListener('blur', () => void binder.setMeta('s1', { synopsis: 'Typed before Alt+F4.' }));
    input.focus();
    let done = false;
    const flushing = flushDrafts().then(() => (done = true));
    await Promise.resolve();
    expect(document.activeElement).not.toBe(input);
    expect(done).toBe(false);
    backend.metaGate = null;
    open();
    await flushing;
    expect(backend.callsOf('doc_set_meta')).toEqual([{ id: 's1', patch: { synopsis: 'Typed before Alt+F4.' } }]);
    input.remove();
  });
});

describe('M3 events', () => {
  it('reloads unannounced removals at the same sequence', async () => {
    const { conflicts } = await import('./conflicts.svelte');
    const instance = project.openContext!.instance;
    const copy = backend.mock.conflictCopy('s1', 'syncthing');
    const row = backend.mock.dropConflict(copy.path, copy.text)!;
    const list = await backend.mock.handle('conflicts_open', { instance }) as import('../ipc').ConflictList;
    conflicts.arrive({ list, fresh: [row] });
    expect(conflicts.arrivals).toEqual([row]);

    backend.mock.open!.conflicts.delete(`.kalem/conflicts/${row.id}`);
    await conflicts.load();
    expect(conflicts.list).toEqual([]);

    conflicts.arrive({ list, fresh: [row] });
    expect(conflicts.list).toEqual([]);
  });

  it('drops a resolved conflict from earlier arrivals', async () => {
    const { conflicts } = await import('./conflicts.svelte');
    const instance = project.openContext!.instance;
    const copy = backend.mock.conflictCopy('s1', 'syncthing');
    const row = backend.mock.dropConflict(copy.path, copy.text)!;
    const list = await backend.mock.handle('conflicts_open', { instance }) as import('../ipc').ConflictList;
    conflicts.arrive({ list, fresh: [row] });
    expect(conflicts.arrivals).toEqual([row]);

    await conflicts.open(row.id);
    expect(await conflicts.resolve({ kind: 'mine' })).toBe(true);
    expect(conflicts.list).toEqual([]);
    expect(conflicts.arrivals).toEqual([]);
    const nextCopy = backend.mock.conflictCopy('s2', 'syncthing');
    const next = backend.mock.dropConflict(nextCopy.path, nextCopy.text)!;
    const newer = await backend.mock.handle('conflicts_open', { instance }) as import('../ipc').ConflictList;
    conflicts.arrive({ list: newer, fresh: [next] });
    expect(conflicts.arrivals).toEqual([next]);
  });

  it('COMMITTED refreshes History and the scoped arrival replaces the conflicts', async () => {
    const { history } = await import('./history.svelte');
    const { conflicts } = await import('./conflicts.svelte');
    const off = await connectBackend();
    ui.view = 'history';
    history.setScope('project');
    backend.editOnDisk('s1', 'The ferry was late. Again.');
    const v = await backend.addVersion('checkpoint', { reason: 'idle' });
    backend.calls.length = 0;
    await emit(events.COMMITTED, { version: v, docs: [] });
    await vi.waitFor(() => expect(backend.callsOf('history_list')).toHaveLength(1));
    const list = [{ id: 'c1', path: 'manuscript/s1.md', doc_id: 's1', title: 'Platform', kind: 'doc', source: 'onedrive', found_at: '2026-10-22T21:00:00+07:00' }];
    await emit(events.SYNC_CONFLICT, []);
    await emit(events.CONFLICT_ARRIVAL, {
      list: { instance: project.openContext!.instance, sequence: 1, conflicts: list },
      fresh: list,
    });
    expect(conflicts.list).toEqual(list);
    expect(conflicts.arrivals).toEqual(list);
    off();
    history.reset();
    conflicts.reset();
  });

  it('asks for a blur checkpoint 60 s after the window blurs, not when focus came back', async () => {
    vi.useFakeTimers();
    const off = await connectBackend();
    backend.calls.length = 0;
    window.dispatchEvent(new Event('blur'));
    await vi.advanceTimersByTimeAsync(30_000);
    window.dispatchEvent(new Event('focus'));
    await vi.advanceTimersByTimeAsync(60_000);
    expect(backend.callsOf('history_checkpoint')).toHaveLength(0);
    window.dispatchEvent(new Event('blur'));
    await vi.advanceTimersByTimeAsync(60_000);
    expect(backend.callsOf('history_checkpoint')).toEqual([{ reason: 'blur' }]);
    off();
    vi.useRealTimers();
  });
});
