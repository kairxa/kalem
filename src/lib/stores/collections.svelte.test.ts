import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { TestBackend } from '../test/mock-adapter';
import type { Collection } from '../ipc/types/Collection';
import { binder } from './binder.svelte';
import { board } from './board.svelte';
import { collections, EVAL_MS } from './collections.svelte';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';
import { settings } from './settings.svelte';
import { ui } from './ui.svelte';

let backend: TestBackend;
const flush = async () => {
  for (let i = 0; i < 10; i++) await Promise.resolve();
};

beforeEach(async () => {
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  backend = new TestBackend();
  backend.collections = [
    { id: 'm1', name: 'Needs revision', kind: 'manual', color: 'fuji', items: ['s3', 'gone', 's1'], query: null },
    { id: 'q1', name: 'Drafts', kind: 'smart', color: 'ai', items: [], query: { text: null, regex: false, case: false, scope: [], filters: { status: ['draft'] } } },
  ];
  backend.install();
  ui.reset();
  await project.open('/home/me/lantern');
  await flush();
});

afterEach(() => {
  vi.useRealTimers();
  editorSession.reset();
  binder.reset();
  board.reset();
  collections.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

describe('collections store', () => {
  it('loads the list on project open and resets on close', async () => {
    expect(collections.list.map((c) => c.id)).toEqual(['m1', 'q1']);
    await project.close();
    expect(collections.list).toEqual([]);
  });

  it('evaluates the shown collection: a manual one in its order, skipping missing ids', async () => {
    await collections.show('m1');
    expect(collections.ids).toEqual(['s3', 's1']);
    await collections.show('q1');
    expect(collections.ids).toEqual(['s1', 's2', 's3', 's4']);
  });

  it('creates, renames, recolours, toggles membership and deletes through collection_save/delete', async () => {
    const id = await collections.create('manual');
    expect(id).toBeTruthy();
    expect((await backend.call<Collection[]>('collections_list')).at(-1)).toMatchObject({ id, name: 'New collection', kind: 'manual', items: [], query: null });
    await collections.rename(id!, '  Kai  ');
    await collections.setColor(id!, 'kaki');
    await collections.toggleMember(id!, 's2');
    await collections.toggleMember(id!, 's4');
    await collections.toggleMember(id!, 's2');
    expect((await backend.call<Collection[]>('collections_list')).at(-1)).toMatchObject({ name: 'Kai', color: 'kaki', items: ['s4'] });
    expect(collections.has(id!, 's4')).toBe(true);
    await collections.remove(id!);
    expect(collections.find(id!)).toBeNull();
    expect(backend.callsOf('collection_delete')).toEqual([{ id }]);
  });

  it('re-evaluates (debounced) after a metadata edit, a tree change and COLLECTIONS_CHANGED', async () => {
    await collections.show('q1');
    vi.useFakeTimers();
    const evals = () => backend.callsOf('collection_eval').length;
    const before = evals();
    await binder.setMeta('s2', { status: 'done' });
    await binder.refresh();
    collections.replace(await backend.call<Collection[]>('collections_list'));
    expect(evals()).toBe(before);
    await vi.advanceTimersByTimeAsync(EVAL_MS + 10);
    expect(evals()).toBe(before + 1);
    expect(collections.ids).toEqual(['s1', 's3', 's4']);
  });

  it('re-evaluates (debounced) after a body save (`written` → setCounts)', async () => {
    await collections.show('q1');
    vi.useFakeTimers();
    const before = backend.callsOf('collection_eval').length;
    binder.setCounts('s2', { words: 9, chars: 40 });
    expect(backend.callsOf('collection_eval')).toHaveLength(before);
    await vi.advanceTimersByTimeAsync(EVAL_MS + 10);
    expect(backend.callsOf('collection_eval')).toHaveLength(before + 1);
  });

  it('a failed evaluation clears the list and keeps the error kind for the board', async () => {
    await collections.show('q1');
    expect(collections.ids.length).toBeGreaterThan(0);
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    backend.evalQueue = [{ kind: 'invalid', message: 'regex parse error' }];
    await collections.evaluate();
    expect(collections.ids).toEqual([]);
    expect(collections.errorKind).toBe('invalid');
    await collections.evaluate();
    expect(collections.errorKind).toBeNull();
    expect(collections.error).toBeNull();
  });

  it('a trashed doc leaves a manual board and comes back on restore', async () => {
    await collections.show('m1');
    vi.useFakeTimers();
    await binder.trash('s3');
    await vi.advanceTimersByTimeAsync(EVAL_MS + 10);
    expect(collections.ids).toEqual(['s1']);
    await binder.restore('s3');
    await vi.advanceTimersByTimeAsync(EVAL_MS + 10);
    expect(collections.ids).toEqual(['s3', 's1']);
  });

  it('a save error is reported, and an invalid smart query throws for the editor', async () => {
    const report = vi.spyOn(ui, 'report').mockImplementation(() => {});
    expect(await collections.save({ id: '', name: ' ', kind: 'manual', color: 'fuji', items: [], query: null })).toBeNull();
    expect(report).toHaveBeenCalled();
    await expect(
      collections.saveOrThrow({ id: '', name: 'Bad', kind: 'smart', color: 'fuji', items: [], query: { text: '(', regex: true, case: false, scope: [], filters: {} } }),
    ).rejects.toMatchObject({ kind: 'invalid' });
  });
});

describe('board store', () => {
  it('Ctrl+2 shows the open scene part, remembers the view per scope, and opens collections', async () => {
    await binder.select('s1');
    board.show('corkboard');
    expect(ui.view).toBe('corkboard');
    expect(board.current).toEqual({ kind: 'folder', id: 'ch1' });
    board.show('outliner');
    expect(settings.boardView('p0000001', 'folder:ch1')).toBe('outliner');

    board.open({ kind: 'collection', id: 'm1' });
    expect(ui.view).toBe('outliner');
    await flush();
    expect(collections.shownId).toBe('m1');
    board.show('corkboard');
    board.open({ kind: 'folder', id: 'ch1' });
    expect(ui.view).toBe('outliner');
  });

  it('keeps the scope that holds the open scene, and takes a folder chosen in Contents', async () => {
    board.open({ kind: 'folder', id: 'ch2' });
    ui.view = 'write';
    await binder.select('s3');
    board.show('corkboard');
    expect(board.current).toEqual({ kind: 'folder', id: 'ch2' });
    ui.view = 'write';
    binder.selectedId = 'ch1';
    board.show('corkboard');
    expect(board.current).toEqual({ kind: 'folder', id: 'ch1' });
  });

  it('Ctrl+2 right after a click in Contents shows the part of the scene still loading', async () => {
    let open!: () => void;
    backend.readGate = new Promise<void>((r) => (open = r));
    const opening = binder.select('s3');
    board.show('corkboard');
    expect(board.current).toEqual({ kind: 'folder', id: 'ch2' });
    backend.readGate = null;
    open();
    await opening;
  });

  it('reveal() switches to the scene part when the board does not show it', () => {
    board.open({ kind: 'folder', id: 'ch2' });
    board.reveal('s1');
    expect(board.current).toEqual({ kind: 'folder', id: 'ch1' });
    expect(board.focusId).toBe('s1');
  });
});
