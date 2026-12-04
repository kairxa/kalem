import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { CONFIRM_MAX, confirmItem, confirmTrashDelete } from '../components/binder/trashConfirm';
import { setLocale } from '../i18n';
import { makeView } from '../test/dom';
import { TestBackend } from '../test/mock-adapter';
import type { Version } from '../ipc/types/Version';
import { assets } from './assets.svelte';
import { binder } from './binder.svelte';
import { editorSession } from './editorSession.svelte';
import { history } from './history.svelte';
import { project } from './project.svelte';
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
  history.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
  setLocale('en');
});

const trashIds = () => binder.tree?.trash.map((n) => n.id) ?? [];

describe('delete from the trash', () => {
  it('deleteForever: one trash_delete, the row goes, a quiet toast; History has the before_delete checkpoint', async () => {
    await binder.trash('s4');
    expect(trashIds()).toEqual(['s4']);
    expect(await binder.deleteForever('s4')).toBe(true);
    expect(backend.callsOf('trash_delete')).toEqual([{ id: 's4' }]);
    expect(trashIds()).toEqual([]);
    expect(ui.toasts.at(-1)).toMatchObject({ kind: 'info', text: 'Deleted permanently. History keeps a copy.' });
    expect((await backend.call<Version[]>('history_list', { id: null }))[0]).toMatchObject({ kind: 'checkpoint', reason: 'before_delete' });
  });

  it('an open buffer of a doc that goes is flushed first, then closed with no doc_write or recovery_save after the call', async () => {
    const view = makeView();
    editorSession.attach(view);
    try {
      await binder.select('s3');
      view.dispatch({ changes: { from: 0, insert: 'Typed. ' } });
      await binder.trash('ch2');
      expect(editorSession.isOpen('s3')).toBe(false);
      await backend.call('node_restore', { id: 'ch2' });
      await binder.refresh();
      await binder.select('s3');
      view.dispatch({ changes: { from: 0, insert: 'More. ' } });
      await backend.call('node_trash', { id: 'ch2' });
      await binder.refresh();
      expect(editorSession.activeId).toBe('s3');
      backend.calls = [];
      expect(await binder.emptyTrash()).toBe(true);
      const cmds = backend.calls.map((c) => c.cmd);
      expect(cmds.indexOf('doc_write')).toBeLessThan(cmds.indexOf('trash_empty'));
      expect(cmds.slice(cmds.indexOf('trash_empty') + 1)).not.toContain('doc_write');
      expect(cmds).not.toContain('recovery_save');
      expect(editorSession.activeId).toBeNull();
      expect(editorSession.isOpen('s3')).toBe(false);
      expect(ui.toasts.filter((t) => t.kind === 'error')).toEqual([]);
    } finally {
      editorSession.detach(view);
      view.destroy();
    }
  });

  it('names images no longer used, and refreshes the asset list', async () => {
    backend.addAsset('_assets/only-000000000001.png');
    backend.addAsset('_assets/shared-000000000002.png');
    backend.bodies.set('s4', '![](../_assets/only-000000000001.png)\n\n![](../_assets/shared-000000000002.png)');
    backend.bodies.set('s1', '![](../../_assets/shared-000000000002.png)');
    await binder.trash('s4');
    backend.calls = [];
    await binder.deleteForever('s4');
    expect(ui.toasts.at(-1)?.text).toBe('Deleted permanently. History keeps a copy. 1 image is no longer used; it stays in _assets.');
    await new Promise((r) => setTimeout(r, 0));
    expect(backend.callsOf('assets_list')).toHaveLength(1);
    expect(assets.has('_assets/only-000000000001.png')).toBe(true);
  });

  it('with history off the toast says nothing about a copy', async () => {
    backend.historyEnabled = false;
    await binder.trash('s4');
    await binder.deleteForever('s4');
    expect(ui.toasts.at(-1)?.text).toBe('Deleted permanently.');
  });

  it('a failure: one error toast and a fresh tree', async () => {
    await binder.trash('s4');
    backend.m5bFail.set('trash_empty', { kind: 'io', message: 'disk on fire' });
    backend.calls = [];
    expect(await binder.emptyTrash()).toBe(false);
    expect(ui.toasts.filter((t) => t.kind === 'error')).toHaveLength(1);
    expect(backend.callsOf('binder_tree')).toHaveLength(1);
    expect(trashIds()).toEqual(['s4']);
  });
});

describe('the confirm sheet request', () => {
  it('one item: its title, the History note, Delete permanently; OK runs trash_delete', async () => {
    await binder.trash('s4');
    await confirmTrashDelete('s4');
    const req = ui.confirm!;
    expect(req.title).toBe('Delete “Epilogue” permanently?');
    expect(req.items).toEqual([{ id: 's4', kind: 'doc', title: 'Epilogue', icon: 'doc', tint: 'trash' }]);
    expect(req.more).toBe(0);
    expect(req.note).toBe('You can still get it back from History (“Before deleting from the trash”).');
    expect(req.ok).toBe('Delete permanently');
    await req.run();
    expect(backend.callsOf('trash_delete')).toEqual([{ id: 's4' }]);
  });

  it('Empty trash: a folder says how many scenes, an entry its kind; more than 8 → "and n more"; history off → can\'t be undone', async () => {
    backend.historyEnabled = false;
    await binder.trash('ch1');
    expect(confirmItem(binder.tree!.trash[0])).toMatchObject({ kind: 'folder', icon: 'folder', detail: 'with 2 scenes' });
    const entry = { ...binder.tree!.trash[0], id: 'cx1', kind: 'doc' as const, title: 'Mara', children: [], trashed_from: 'codex-character' };
    expect(confirmItem(entry)).toMatchObject({ kind: 'entry', icon: 'person', detail: 'Character' });
    for (let i = 0; i < 9; i++) {
      const id = await binder.createIn('root0000', 'doc');
      await binder.trash(id!);
    }
    await confirmTrashDelete(null);
    const req = ui.confirm!;
    expect(req.title).toBe('Empty the trash?');
    expect(req.items).toHaveLength(CONFIRM_MAX);
    expect(req.more).toBe(2);
    expect(req.note).toBe("This can't be undone.");
    expect(req.ok).toBe('Empty trash');
  });

  it('the History note says "them" for several items or a folder, "it" for one scene', async () => {
    await binder.trash('ch1');
    await confirmTrashDelete('ch1');
    expect(ui.confirm!.note).toBe('You can still get them back from History (“Before deleting from the trash”).');
    await binder.trash('s4');
    await confirmTrashDelete(null);
    expect(ui.confirm!.note).toBe('You can still get them back from History (“Before deleting from the trash”).');
    await confirmTrashDelete('s4');
    expect(ui.confirm!.note).toBe('You can still get it back from History (“Before deleting from the trash”).');
  });

  it('Indonesian', async () => {
    setLocale('id');
    await binder.trash('ch2');
    await confirmTrashDelete(null);
    expect(ui.confirm!.title).toBe('Kosongkan Sampah?');
    expect(ui.confirm!.items[0].detail).toBe('berisi 1 adegan');
    expect(ui.confirm!.ok).toBe('Kosongkan Sampah');
  });
});
