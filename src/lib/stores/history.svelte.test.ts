import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, render } from '@testing-library/svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import '../test/dom';
import { setLocale } from '../i18n';
import History from '../../views/History.svelte';
import { codemirror } from '../editor/codemirror';
import { TestBackend } from '../test/mock-adapter';
import { hashBody as hashOf } from '../../dev/mock-backend';
import type { Diff } from '../ipc/types/Diff';
import type { HistoryTrouble } from '../ipc/types/HistoryTrouble';
import type { Version } from '../ipc/types/Version';
import { binder } from './binder.svelte';
import { codex } from './codex.svelte';
import { editorSession } from './editorSession.svelte';
import { history } from './history.svelte';
import { project } from './project.svelte';
import { research } from './research.svelte';
import { revision } from './revision.svelte';
import { ui } from './ui.svelte';
import { EditorView } from '@codemirror/view';

let backend: TestBackend;
let host: HTMLElement;
let action: { destroy(): void };
let view: EditorView;

beforeEach(async () => {
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  backend = new TestBackend().install();
  host = document.createElement('div');
  document.body.append(host);
  action = codemirror(host, editorSession) as { destroy(): void };
  view = EditorView.findFromDOM(host.querySelector('.cm-editor') as HTMLElement)!;
  ui.reset();
  await project.open('/home/me/lantern');
  await binder.select('s1');
});

afterEach(() => {
  editorSession.reset();
  action.destroy();
  host.remove();
  binder.reset();
  history.reset();
  codex.reset();
  research.reset();
  revision.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

describe('history store', () => {
  it('lists the open scene by default, the project on request (scene needs an open scene)', async () => {
    await backend.addVersion('snapshot', { title: 'Before rooftop' });
    expect(history.scope).toBe('scene');
    await history.load();
    expect(backend.callsOf('history_list')).toEqual([{ id: 's1' }]);
    expect(history.versions).toHaveLength(1);
    history.setScope('project');
    await history.load();
    expect(backend.callsOf('history_list').at(-1)).toEqual({ id: null });
    editorSession.close('s1');
    history.setScope('scene');
    expect(history.scope).toBe('project');
  });

  it('choosing a version flushes the scene, then compares that version with now', async () => {
    const v = await backend.addVersion('snapshot', { title: 'Before rooftop' });
    await history.load();
    editorSession.markDirty('s1');
    view.dispatch({ changes: { from: view.state.doc.length, insert: ' Later.' } });
    await history.select(v.id);
    const order = backend.calls.map((c) => c.cmd).filter((c) => c === 'doc_write' || c === 'history_compare');
    expect(order).toEqual(['doc_write', 'history_compare']);
    expect(backend.callsOf('history_compare').at(-1)).toEqual({ id: 's1', from: v.id, to: null, granularity: 'word' });
    expect(history.diff?.ops.map((o) => o.kind)).toEqual(['equal', 'insert']);
    expect(history.diffKey).toBe(`${v.id}:now:s1`);
    await history.setGranularity('char');
    expect(backend.callsOf('history_compare').at(-1)?.granularity).toBe('char');
    expect(history.diffKey).toBe(`${v.id}:now:s1`);
  });

  it('a refresh (COMMITTED) keeps the selection; a gone version clears it', async () => {
    const v = await backend.addVersion('snapshot', { title: 'Keep' });
    await history.load();
    await history.select(v.id);
    ui.view = 'history';
    backend.editOnDisk('s1', 'The ferry was late. A quiet edit.');
    await backend.addVersion('checkpoint', { reason: 'idle' });
    history.onCommitted();
    await vi.waitFor(() => expect(history.versions).toHaveLength(2));
    expect(history.selectedId).toBe(v.id);
    backend.mock.open!.history!.versions = backend.mock.open!.history!.versions.filter((x) => x.id !== v.id);
    await history.load();
    expect(history.selectedId).toBeNull();
  });

  it('opens the fold that holds a chosen checkpoint', async () => {
    backend.editOnDisk('s1', 'The ferry was late. A quiet edit.');
    const c = await backend.addVersion('checkpoint', { reason: 'idle' });
    await history.load();
    await history.select(c.id);
    expect(history.openFolds.size).toBe(1);
  });

  it('restore: flushes, restores, swaps the buffer in as one undoable step, takes the tree (no binder_tree)', async () => {
    const v = await backend.addVersion('snapshot', { title: 'Before edit' });
    await history.load();
    view.dispatch({ changes: { from: view.state.doc.length, insert: ' Typed just now.' } });
    await history.select(v.id);
    backend.calls.length = 0;
    expect(await history.restore()).toBe(true);
    const cmds = backend.calls.map((c) => c.cmd);
    expect(cmds).not.toContain('binder_tree');
    expect(cmds.indexOf('history_restore')).toBeGreaterThanOrEqual(0);
    expect(backend.callsOf('history_restore')).toEqual([{ id: 's1', version: v.id }]);
    expect(view.state.doc.toString()).toBe('The ferry was late.');
    expect(editorSession.docs.s1).toMatchObject({ dirty: false, hash: hashOf('The ferry was late.') });
    const versions = await backend.call<Version[]>('history_list', { id: 's1' });
    const checkpoint = versions.find((x) => x.reason === 'before_restore')!;
    const cmp = await backend.call<Diff>('history_compare', { id: 's1', from: checkpoint.id, to: null, granularity: 'word' });
    expect(cmp.ops.map((o) => o.kind)).toEqual(['equal', 'delete']);
    expect(cmp.ops.find((o) => o.kind === 'delete')).toEqual({ kind: 'delete', text: ' Typed just now.' });
    expect(versions[0].kind).toBe('restore');
    expect(binder.find('s1')?.node.counts.words).toBe(4);
    expect(ui.toasts.at(-1)?.kind).toBe('info');
  });

  it('restore flushes text typed AFTER the version was chosen, before the restore call', async () => {
    const v = await backend.addVersion('snapshot', { title: 'Before edit' });
    await history.load();
    await history.select(v.id);
    view.dispatch({ changes: { from: view.state.doc.length, insert: ' Typed at the last moment.' } });
    backend.calls.length = 0;
    expect(await history.restore()).toBe(true);
    const cmds = backend.calls.map((c) => c.cmd);
    expect(cmds.indexOf('doc_write')).toBeGreaterThanOrEqual(0);
    expect(cmds.indexOf('doc_write')).toBeLessThan(cmds.indexOf('history_restore'));
    const versions = await backend.call<Version[]>('history_list', { id: 's1' });
    const checkpoint = versions.find((x) => x.reason === 'before_restore')!;
    const cmp = await backend.call<Diff>('history_compare', { id: 's1', from: checkpoint.id, to: null, granularity: 'word' });
    expect(cmp.ops.map((o) => o.kind)).toEqual(['equal', 'delete']);
    expect(cmp.ops.find((o) => o.kind === 'delete')).toEqual({ kind: 'delete', text: ' Typed at the last moment.' });
  });

  it('a scene version from before the scene existed cannot be restored (it would empty the scene)', async () => {
    const v = await backend.addVersion('snapshot', { title: 'Older than the scene' });
    const { id } = await backend.call<{ id: string }>('node_create', { parent: 'ch1', kind: 'doc', title: 'New scene', index: null, template: null });
    await binder.refresh();
    await binder.select(id);
    await history.load();
    await history.select(v.id);
    backend.calls.length = 0;
    expect(await history.restore()).toBe(false);
    expect(backend.callsOf('history_restore')).toHaveLength(0);
  });

  it('a whole-project restore closes the buffers of scenes it removed, without saving them', async () => {
    const v = await backend.addVersion('snapshot');
    const { id } = await backend.call<{ id: string }>('node_create', { parent: 'ch1', kind: 'doc', title: 'Newcomer', index: null, template: null });
    await binder.refresh();
    await binder.select(id);
    history.setScope('project');
    await history.load();
    await history.select(v.id);
    expect(await history.restore()).toBe(true);
    expect(editorSession.isOpen(id)).toBe(false);
    expect(editorSession.isOpen('s1')).toBe(true);
    expect(backend.callsOf('doc_write').filter((a) => a.id === id)).toHaveLength(0);
  });

  it('review fix: a whole-project restore keeps an open Codex entry (not in the tree) and saves it to its file', async () => {
    backend.addEntry('mara0001', 'character', 'Mara', [], {}, 'Mara.');
    await codex.load();
    await editorSession.open('mara0001');
    const v = await backend.addVersion('snapshot');
    history.setScope('project');
    await history.load();
    await history.select(v.id);
    expect(await history.restore()).toBe(true);
    expect(editorSession.isOpen('mara0001')).toBe(true);
    expect(backend.callsOf('codex_list').length).toBeGreaterThanOrEqual(2);
    expect(backend.callsOf('recovery_save')).toHaveLength(0);
  });

  it('review fix (M6b): a whole-project restore reads Research and the rounds again and keeps an open research note', async () => {
    backend.addResearch('research/Lantern notes.md', { id: 'note0001', title: 'Lantern notes' }, 'Paper lanterns.\n');
    await research.load();
    await editorSession.open('note0001');
    backend.addResearch('research/Ferry timetable.pdf', { bytes: 52_000 });
    backend.rounds.push({ n: 1, started: '2026-10-20T21:00:00+07:00', baselines: {} });
    const v = await backend.addVersion('snapshot');
    history.setScope('project');
    await history.load();
    await history.select(v.id);
    expect(await history.restore()).toBe(true);
    expect(research.find('research/Ferry timetable.pdf')).not.toBeNull();
    expect(revision.current).toBe(1);
    expect(editorSession.isOpen('note0001')).toBe(true);
    expect(backend.callsOf('recovery_save')).toHaveLength(0);
  });

  it('project scope: lists the changed scenes and compares the first, or the one chosen', async () => {
    const v = await backend.addVersion('snapshot');
    backend.editOnDisk('s2', 'Lanterns on the water. Changed.');
    const { id: added } = await backend.call<{ id: string }>('node_create', { parent: 'ch1', kind: 'doc', title: 'Added later', index: null, template: null });
    await binder.refresh();
    history.setScope('project');
    await history.load();
    await history.select(v.id);
    expect(history.changes?.map((c) => c.id)).toEqual(['s2', added]);
    expect(history.docId).toBe('s2');
    expect(backend.callsOf('history_compare').at(-1)?.id).toBe('s2');
    await history.chooseDoc(added);
    expect(backend.callsOf('history_compare').at(-1)?.id).toBe(added);
    expect(history.diffKey).toBe(`${v.id}:now:${added}`);
  });

  it('a store that stopped making versions shows a quiet note (never its own error text)', async () => {
    await history.load();
    expect(history.storeTrouble).toBe(false);
    expect(history.trouble).toBeNull();
    backend.statusError = 'the history could not be read or written';
    await history.load();
    expect(history.storeTrouble).toBe(true);
    expect(history.trouble).toEqual({ kind: 'store' });
    expect(ui.toasts).toEqual([]);
  });

  it('picks items 5, 6, 7, and storeTrouble in History view across English and Indonesian', async () => {
    try {
      for (const [locale, expected] of [
        [
          'en',
          {
            syncPaused: 'New versions wait while Sync is paused for this book. Close the book and open it again to try once more.',
            folder: '“manuscript/Bab” can\'t be opened, so new versions wait. History catches up once the folder opens again.',
            unknown: 'A folder in this book can\'t be opened, so new versions wait. History catches up once the folder opens again.',
            store: 'The latest versions couldn\'t be kept. Your writing is saved on disk; History catches up by itself.',
          },
        ],
        [
          'id',
          {
            syncPaused: 'Versi baru menunggu selama Sync dijeda untuk buku ini. Tutup buku ini lalu buka kembali untuk mencoba lagi.',
            folder: '“manuscript/Bab” nggak bisa dibuka, jadi versi baru menunggu. Riwayat akan menyusul begitu folder-nya terbuka lagi.',
            unknown: 'Salah satu folder di buku ini nggak bisa dibuka, jadi versi baru menunggu. Riwayat akan menyusul begitu folder-nya terbuka lagi.',
            store: 'Versi terbaru nggak bisa disimpan di Riwayat. Tulisanmu tetap tersimpan di disk, dan Riwayat akan menyusul sendiri.',
          },
        ],
      ] as const) {
        setLocale(locale);
        const cases: [HistoryTrouble, string][] = [
          [{ kind: 'sync_paused' }, expected.syncPaused],
          [{ kind: 'folder_unopenable', folder: 'manuscript/Bab' }, expected.folder],
          [{ kind: 'folder_unopenable', folder: null }, expected.unknown],
          [{ kind: 'store' }, expected.store],
        ];
        for (const [trouble, text] of cases) {
          backend.statusError = null;
          backend.statusTrouble = trouble;
          await history.load();
          expect(history.trouble).toEqual(trouble);
          const { getByTestId } = render(History);
          expect(getByTestId('history-store-trouble').textContent?.trim()).toBe(text);
          cleanup();
        }
      }
    } finally {
      cleanup();
      setLocale('en');
    }
  });

  it('a list that cannot be read shows as unavailable, never an error toast', async () => {
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    backend.m3Fail.set('history_list', { kind: 'io', message: 'no store' });
    await history.load();
    expect(history.failed).toBe(true);
    expect(ui.toasts).toEqual([]);
  });
});
