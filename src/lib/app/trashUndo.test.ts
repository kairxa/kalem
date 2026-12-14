import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import '../test/dom';
import { TestBackend } from '../test/mock-adapter';
import { ipc, KalemError } from '../ipc';
import { binder } from '../stores/binder.svelte';
import { codex } from '../stores/codex.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import { ui } from '../stores/ui.svelte';
import { confirmTrashFolder, trashBinderWithUndo, trashCodexWithUndo } from './trashUndo';

let backend: TestBackend;

const flush = async () => {
  for (let i = 0; i < 8; i++) await Promise.resolve();
};

beforeEach(async () => {
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  vi.spyOn(console, 'warn').mockImplementation(() => {});
  backend = new TestBackend();
  backend.install();
  ui.reset();
  binder.reset();
  codex.reset();
  editorSession.reset();
  await project.open('/home/me/lantern');
});

afterEach(() => {
  editorSession.reset();
  codex.reset();
  binder.reset();
  ui.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

describe('trashUndo', () => {
  it('restores a trashed folder with descendants and reopens its active scene', async () => {
    await editorSession.open('s1');
    expect(editorSession.activeId).toBe('s1');

    expect(await trashBinderWithUndo('ch1')).toBe(true);
    expect(editorSession.activeId).toBeNull();
    expect(binder.find('ch1')?.inTrash).toBe(true);
    expect(binder.find('s1')?.inTrash).toBe(true);

    const toast = ui.toasts.find((x) => x.key === 'trash-undo:ch1');
    expect(toast?.action?.label).toBe('Undo');
    toast!.action!.run();
    await vi.waitFor(() => expect(editorSession.activeId).toBe('s1'));

    expect(binder.find('ch1')?.inTrash).toBe(false);
    expect(binder.find('s1')?.inTrash).toBe(false);
    expect(ui.toasts.find((x) => x.key === 'trash-undo:ch1')).toBeUndefined();
  });

  it('emits no undo toast when binder.trash fails to save a dirty scene', async () => {
    await editorSession.open('s1');
    editorSession.markDirty('s1');
    backend.writeQueue = Array(10).fill({ error: { kind: 'io', message: 'disk full' } });
    backend.recoveryQueue = Array(10).fill({ error: { kind: 'io', message: 'disk full' } });

    expect(await trashBinderWithUndo('s1')).toBe(false);
    expect(binder.find('s1')?.inTrash).toBe(false);
    expect(ui.toasts.find((x) => x.key === 'trash-undo:s1')).toBeUndefined();
  });

  it('emits no undo toast when binder.trash is called directly for internal rollbacks', async () => {
    expect(await binder.trash('s2')).toBe(true);
    expect(ui.toasts.filter((x) => x.key?.startsWith('trash-undo:'))).toEqual([]);
  });

  it('is idempotent on rapid double-click of Undo', async () => {
    expect(await trashBinderWithUndo('s2')).toBe(true);
    const toast = ui.toasts.find((x) => x.key === 'trash-undo:s2')!;
    toast.action!.run();
    toast.action!.run();
    await flush();

    expect(backend.callsOf('node_restore')).toHaveLength(1);
    expect(binder.find('s2')?.inTrash).toBe(false);
  });

  it('refuses stale Undo after switching or closing the project', async () => {
    expect(await trashBinderWithUndo('s2')).toBe(true);
    const toast = ui.toasts.find((x) => x.key === 'trash-undo:s2')!;
    await project.close();
    expect(ui.toasts.find((x) => x.key === 'trash-undo:s2')).toBeUndefined();

    toast.action!.run();
    await flush();
    expect(backend.callsOf('node_restore')).toHaveLength(0);
  });

  it('restores a trashed Codex entry via Undo', async () => {
    await codex.load();
    const id = await codex.create('character', 'Mara');
    expect(id).toBeTruthy();
    expect(await trashCodexWithUndo(id!)).toBe(true);
    expect(codex.find(id!)).toBeNull();

    const toast = ui.toasts.find((x) => x.key === `trash-undo:${id}`)!;
    toast.action!.run();
    await vi.waitFor(() => expect(codex.find(id!)).not.toBeNull());
  });

  it('confirmTrashFolder guards session and runs afterRun on confirmation', async () => {
    const folder = binder.find('ch1')!.node;
    let landed = false;
    confirmTrashFolder(folder, () => {
      landed = true;
    });
    expect(ui.confirm).not.toBeNull();
    expect(await ui.confirm!.run()).toBe(true);
    ui.confirm!.afterRun?.();
    expect(landed).toBe(true);
    expect(binder.find('ch1')?.inTrash).toBe(true);
  });

  it('confirmTrashFolder skips afterRun when trashing is refused', async () => {
    await editorSession.open('s1');
    editorSession.markDirty('s1');
    backend.writeQueue = Array(10).fill({ error: { kind: 'io', message: 'disk full' } });
    backend.recoveryQueue = Array(10).fill({ error: { kind: 'io', message: 'disk full' } });
    const folder = binder.find('ch1')!.node;
    let landed = false;
    confirmTrashFolder(folder, () => {
      landed = true;
    });
    expect(await ui.confirm!.run()).toBe(false);
    ui.confirm!.afterRun?.();
    expect(landed).toBe(false);
    expect(binder.find('ch1')?.inTrash).toBe(false);
  });

  it('delayed Undo restore does not override a newer pending open or creation', async () => {
    await editorSession.open('s1');
    expect(await trashBinderWithUndo('s1')).toBe(true);
    expect(editorSession.activeId).toBeNull();

    let releaseRestore!: () => void;
    backend.holds.set(
      'node_restore',
      new Promise<void>((resolve) => {
        releaseRestore = resolve;
      }),
    );
    const toast = ui.toasts.find((x) => x.key === 'trash-undo:s1')!;
    toast.action!.run();

    const creation = editorSession.holdInputForCreation();
    expect(creation.current()).toBe(true);

    releaseRestore();
    backend.holds.delete('node_restore');
    await vi.waitFor(() => expect(binder.find('s1')?.inTrash).toBe(false));
    await flush();

    expect(creation.current()).toBe(true);
    expect(editorSession.activeId).toBeNull();
    creation.release();
  });

  it('Undo clicked while a creation is already in flight does not supersede held input', async () => {
    await editorSession.open('s1');
    expect(await trashBinderWithUndo('s1')).toBe(true);
    expect(editorSession.activeId).toBeNull();

    const creation = editorSession.holdInputForCreation();
    expect(creation.current()).toBe(true);

    const toast = ui.toasts.find((x) => x.key === 'trash-undo:s1')!;
    toast.action!.run();
    await vi.waitFor(() => expect(binder.find('s1')?.inTrash).toBe(false));
    await flush();

    expect(creation.current()).toBe(true);
    expect(editorSession.activeId).toBeNull();
    creation.release();
  });

  it('preserves edits typed while nodeTrash IPC is in flight and restores them on Undo', async () => {
    await editorSession.open('s1');
    let releaseTrash!: () => void;
    const origTrash = ipc.nodeTrash.bind(ipc);
    vi.spyOn(ipc, 'nodeTrash').mockImplementation(
      (id) =>
        new Promise((resolve) => {
          releaseTrash = () => void origTrash(id).then(resolve);
        }),
    );

    const pending = trashBinderWithUndo('s1');
    await vi.waitFor(() => expect(releaseTrash).toBeDefined());
    const draft = 'Intervening draft typed during slow trash';
    editorSession.update('s1', { changes: { from: 0, to: editorSession.bodyOf('s1')!.length, insert: draft } });
    editorSession.markDirty('s1');
    releaseTrash();

    expect(await pending).toBe(true);
    expect(editorSession.activeId).toBeNull();
    await expect(ipc.docRead('s1')).resolves.toMatchObject({ body: draft });

    const toast = ui.toasts.find((x) => x.key === 'trash-undo:s1')!;
    toast.action!.run();
    await vi.waitFor(() => expect(editorSession.activeId).toBe('s1'));
    expect(editorSession.bodyOf('s1')).toBe(draft);
  });
});

describe('bounded plain-language error toasts', () => {
  it('caps err:* toasts at 3 without evicting save/discard warnings, invokes onDismiss, and names kalem.yaml', async () => {
    const dismissed: string[] = [];
    ui.toast('Save failed', 'error', { key: 'save:s1', ms: 0 });
    ui.toast('Close again to discard', 'error', { key: 'close-refused', ms: 10_000 });
    ui.toast('Old err', 'error', { key: 'err:old', ms: 0, onDismiss: () => dismissed.push('old') });
    ui.report(new KalemError('save_1', 'io', 'boom 1'));
    ui.report(new KalemError('save_2', 'io', 'boom 2'));
    ui.report(new KalemError('save_3', 'io', 'boom 3'));
    ui.report(new KalemError('save_4', 'io', 'boom 4'));

    expect(dismissed).toEqual(['old']);
    expect(ui.toasts.find((x) => x.key === 'save:s1')).toBeDefined();
    expect(ui.toasts.find((x) => x.key === 'close-refused')).toBeDefined();
    expect(ui.toasts.filter((x) => x.key?.startsWith('err:'))).toHaveLength(3);

    ui.report(new KalemError('project_open', 'not_a_project', 'bad'));
    expect(ui.toasts.at(-1)?.text).toContain('kalem.yaml');

    ui.report(new KalemError('doc_save', 'io', 'disk full'));
    const disk = ui.toasts.at(-1)!;
    expect(disk.text).toBe('Your disk is full. Free up space and try again.');
    expect(disk.rawError).toBe('doc_save: disk full');

    await project.close();
    expect(ui.toasts.filter((x) => x.key?.startsWith('err:'))).toEqual([]);
    expect(ui.toasts.find((x) => x.key === 'save:s1')).toBeDefined();
  });

  it('pauses timed toasts on hover or focus and resumes cleanly without timer drift', () => {
    vi.useFakeTimers();
    try {
      const id = ui.toast('Moved to trash', 'info', { key: 'trash-undo:s1', ms: 5000 });
      vi.advanceTimersByTime(3000);
      ui.setToastPause(id, 'hover', true);
      vi.advanceTimersByTime(10_000);
      expect(ui.toasts.find((x) => x.id === id)).toBeDefined();

      ui.setToastPause(id, 'focus', true);
      ui.setToastPause(id, 'hover', false);
      vi.advanceTimersByTime(10_000);
      expect(ui.toasts.find((x) => x.id === id)).toBeDefined();

      ui.setToastPause(id, 'focus', false);
      vi.advanceTimersByTime(1500);
      expect(ui.toasts.find((x) => x.id === id)).toBeDefined();
      vi.advanceTimersByTime(600);
      expect(ui.toasts.find((x) => x.id === id)).toBeUndefined();

      const leaked = ui.toast('Will reset', 'info', { key: 'trash-undo:s2', ms: 5000 });
      ui.setToastPause(leaked, 'hover', true);
      ui.reset();
      expect(ui.toasts).toEqual([]);
      expect(vi.getTimerCount()).toBe(0);
    } finally {
      vi.useRealTimers();
    }
  });
});
