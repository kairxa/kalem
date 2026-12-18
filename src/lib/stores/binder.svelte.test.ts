import { settings } from './settings.svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { makeView } from '../test/dom';
import { TestBackend } from '../test/mock-adapter';
import { countBody } from '../../dev/mock-counts';
import { binder } from './binder.svelte';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';
import { stats } from './stats.svelte';
import { ui } from './ui.svelte';

let backend: TestBackend;

const ids = () => binder.rows.map((r) => r.node.id);

beforeEach(async () => {
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  backend = new TestBackend().install();
  ui.reset();
  await project.open('/home/me/lantern');
});

afterEach(() => {
  settings.fileNamesFollowTitles = true;
  editorSession.reset();
  binder.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

describe('binder store', () => {
  it('loads the tree from project_open', () => {
    expect(project.info?.title).toBe('The Lantern Ferry');
    expect(ui.view).toBe('write');
    expect(ids()).toEqual(['ch1', 's1', 's2', 'ch2', 's3', 's4']);
  });

  it('select opens a doc in the editor', async () => {
    await binder.select('s2');
    expect(binder.selectedId).toBe('s2');
    expect(editorSession.activeId).toBe('s2');
    await binder.select('ch1');
    expect(editorSession.activeId).toBe('s2');
  });

  it('creates a scene after the selected doc and opens it in Write', async () => {
    await binder.select('s1');
    ui.view = 'corkboard';
    const id = await binder.create('doc');
    expect(backend.callsOf('node_create')[0]).toEqual({ parent: 'ch1', kind: 'doc', title: 'Untitled scene', index: 1, template: null });
    expect(ids()).toEqual(['ch1', 's1', id, 's2', 'ch2', 's3', 's4']);
    expect(binder.selectedId).toBe(id);
    expect(binder.renamingId).toBeNull();
    expect(editorSession.activeId).toBe(id);
    expect(ui.view).toBe('write');
  });

  it('creates a folder inside the selected folder', async () => {
    binder.selectedId = 'ch2';
    const id = await binder.create('folder');
    expect(backend.callsOf('node_create')[0]).toMatchObject({ parent: 'ch2', kind: 'folder', index: null });
    expect(binder.find(id!)?.parent?.id).toBe('ch2');
  });

  it('renames (title only), skipping empty and unchanged titles', async () => {
    await binder.select('s1');
    binder.startRename('s1');
    await binder.rename('s1', '  Platform at Dusk ');
    expect(binder.renamingId).toBeNull();
    expect(binder.find('s1')?.node.title).toBe('Platform at Dusk');
    expect(editorSession.docs.s1.title).toBe('Platform at Dusk');
    await binder.rename('s1', '   ');
    settings.fileNamesFollowTitles = false;
    await binder.rename('s1', 'Platform at Dusk');
    expect(backend.callsOf('node_rename')).toHaveLength(1);
  });

  it('renames the file to match the title on request', async () => {
    settings.fileNamesFollowTitles = false;
    await binder.rename('s1', 'Platform at Dusk');
    await binder.renameFile('s1');
    expect(backend.callsOf('node_rename_file')).toEqual([{ id: 's1' }]);
    expect(binder.find('s1')?.node.path).toBe('manuscript/Chapter 1/Platform at Dusk.md');
    expect(ui.toasts[0].text).toContain('Platform at Dusk.md');
  });

  it('trashes (flushing and closing open docs) and restores', async () => {
    await binder.select('s1');
    editorSession.markDirty('s1');
    await binder.trash('ch1');
    expect(backend.callsOf('doc_write').map((a) => a.id)).toEqual(['s1']);
    expect(editorSession.isOpen('s1')).toBe(false);
    expect(ids()).toEqual(['ch2', 's3', 's4']);
    expect(binder.tree?.trash.map((n) => n.id)).toEqual(['ch1']);

    await binder.restore('ch1');
    expect(ids()).toEqual(['ch2', 's3', 's4', 'ch1', 's1', 's2']);
    expect(binder.tree?.trash).toEqual([]);
  });

  it('moves with Alt+↑/↓ semantics', async () => {
    expect(await binder.moveBy('s1', 1)).toBe(true);
    expect(backend.callsOf('node_move').at(-1)).toEqual({ id: 's1', parent: 'ch1', index: 1 });
    expect(ids()).toEqual(['ch1', 's2', 's1', 'ch2', 's3', 's4']);

    expect(await binder.moveBy('s1', 1)).toBe(true);
    expect(binder.rows.map((r) => `${r.depth}:${r.node.id}`)).toEqual(['0:ch1', '1:s2', '0:s1', '0:ch2', '1:s3', '0:s4']);
    expect(binder.find('s1')).toMatchObject({ parent: { id: 'root0000' }, index: 1 });

    expect(await binder.moveBy('ch1', -1)).toBe(false);
  });

  it('quick Alt+↓ then Alt+↑ (the first still in flight) runs one after the other on the fresh tree', async () => {
    const down = binder.moveBy('s1', 1);
    const up = binder.moveBy('s1', -1);
    expect(await down).toBe(true);
    expect(await up).toBe(true);
    expect(backend.callsOf('node_move')).toEqual([
      { id: 's1', parent: 'ch1', index: 1 },
      { id: 's1', parent: 'ch1', index: 0 },
    ]);
    expect(ids()).toEqual(['ch1', 's1', 's2', 'ch2', 's3', 's4']);
  });

  it('drops via dropToMove and skips no-ops', async () => {
    expect(await binder.drop('s4', 'ch1', 'inside')).toBe(true);
    expect(backend.callsOf('node_move').at(-1)).toEqual({ id: 's4', parent: 'ch1', index: 2 });
    expect(await binder.drop('s1', 's2', 'before')).toBe(false);
    expect(binder.canDrop('ch1', 's1', 'after')).toBe(false);
    expect(backend.callsOf('node_move')).toHaveLength(1);
  });

  it('expands a collapsed folder that receives a node', async () => {
    binder.toggle('ch2', false);
    expect(ids()).not.toContain('s3');
    await binder.drop('s4', 'ch2', 'inside');
    expect(ids()).toContain('s4');
    expect(binder.collapsed.has('ch2')).toBe(false);
  });

  it('trash backs up a buffer it cannot save, and refuses when even that fails', async () => {
    vi.useFakeTimers();
    try {
      await binder.select('s1');
      editorSession.markDirty('s1');
      backend.writeQueue = Array(40).fill('busy');
      backend.recoveryQueue = [{ error: { kind: 'io', message: 'disk full' } }];
      let trashing = binder.trash('ch1');
      await vi.advanceTimersByTimeAsync(5000);
      expect(await trashing).toBe(false);
      expect(backend.callsOf('node_trash')).toHaveLength(0);
      expect(editorSession.isOpen('s1')).toBe(true);
      expect(ui.toasts.at(-1)?.kind).toBe('error');

      trashing = binder.trash('ch1');
      await vi.advanceTimersByTimeAsync(5000);
      expect(await trashing).toBe(true);
      expect(backend.recovered.size).toBe(1);
      expect(editorSession.isOpen('s1')).toBe(false);
    } finally {
      vi.useRealTimers();
    }
  });

  it('a doc back in the tree saves again', async () => {
    await binder.select('s1');
    editorSession.markDirty('s1');
    await editorSession.external({ kind: 'doc_removed', id: 's1' });
    expect(editorSession.docs.s1.orphan).toBe(true);
    await binder.refresh();
    expect(editorSession.docs.s1.orphan).toBe(false);
  });

  it('shows errors as toasts', async () => {
    await binder.renameFile('missing');
    expect(ui.toasts.at(-1)).toMatchObject({ kind: 'error' });
    expect(ui.toasts.at(-1)?.rawError).toContain('not found: missing');
    expect(ui.toasts.at(-1)?.text).not.toContain('not found: missing');
  });
});

describe('status, label and counts (M1b)', () => {
  const node = (id: string) => binder.find(id)!.node;

  it('setMeta calls doc_set_meta and patches the row in place, without binder_tree', async () => {
    backend.calls.length = 0;
    expect(await binder.setMeta('s2', { status: 'done' })).toBe(true);
    expect(backend.callsOf('doc_set_meta')).toEqual([{ id: 's2', patch: { status: 'done' } }]);
    expect(node('s2').status).toBe('done');
    expect(await binder.setMeta('s2', { label: 'scene' })).toBe(true);
    expect(node('s2')).toMatchObject({ status: 'done', label: 'scene' });
    expect(await binder.setMeta('s2', { status: null })).toBe(true);
    expect(node('s2')).toMatchObject({ status: null, label: 'scene' });
    expect(await binder.setMeta('ch1', { label: 'chapter' })).toBe(true);
    expect(node('ch1').label).toBe('chapter');
    expect(backend.callsOf('binder_tree')).toEqual([]);
  });

  it('setCompile (M5a) sends one compile patch and flips BinderNode.compile in place, without binder_tree', async () => {
    backend.calls.length = 0;
    expect(node('s2').compile).toBe(true);
    expect(await binder.setCompile('s2', false)).toBe(true);
    expect(backend.callsOf('doc_set_meta')).toEqual([{ id: 's2', patch: { compile: false } }]);
    expect(node('s2').compile).toBe(false);
    expect(await binder.setCompile('ch1', false)).toBe(true);
    expect(node('ch1').compile).toBe(false);
    expect(await binder.setCompile('s2', true)).toBe(true);
    expect(backend.callsOf('doc_set_meta').at(-1)).toEqual({ id: 's2', patch: { compile: null } });
    expect(node('s2').compile).toBe(true);
    expect(backend.callsOf('binder_tree')).toEqual([]);
  });

  it('setMeta (M2) patches synopsis, keywords and meta keys in place, and createIn appends without selecting', async () => {
    backend.calls.length = 0;
    expect(await binder.setMeta('s1', { synopsis: 'Mara waits.', keywords: ['night', 'rain'], meta: { pov: 'Mara', age: 3 } })).toBe(true);
    expect(node('s1')).toMatchObject({ synopsis: 'Mara waits.', keywords: ['night', 'rain'], meta: { pov: 'Mara', age: 3 } });
    expect(await binder.setMeta('s1', { meta: { age: null }, synopsis: null })).toBe(true);
    expect(node('s1')).toMatchObject({ synopsis: null, meta: { pov: 'Mara' } });
    expect(node('s1').meta).not.toHaveProperty('age');
    expect(backend.callsOf('binder_tree')).toEqual([]);

    const id = await binder.createIn('ch2', 'doc');
    expect(binder.find(id!)?.parent?.id).toBe('ch2');
    expect(binder.find('ch2')?.node.children.at(-1)?.id).toBe(id);
    expect(binder.selectedId).not.toBe(id);
  });

  it('setMeta failures toast and change nothing', async () => {
    const before = binder.tree;
    expect(await binder.setMeta('missing', { status: 'done' })).toBe(false);
    expect(binder.tree).toBe(before);
    expect(ui.toasts.at(-1)?.kind).toBe('error');
  });

  it('setMeta runs one edit per doc at a time; a function patch sees the previous edit (no lost keywords)', async () => {
    let open!: () => void;
    backend.metaGate = new Promise<void>((r) => (open = r));
    const add = (k: string) => (n: { keywords: string[] }) => ({ keywords: [...n.keywords, k] });
    const a = binder.setMeta('s1', add('kai'));
    const b = binder.setMeta('s1', add('ruth'));
    await Promise.resolve();
    expect(backend.callsOf('doc_set_meta')).toHaveLength(1);
    backend.metaGate = null;
    open();
    expect(await a).toBe(true);
    expect(await b).toBe(true);
    expect(backend.callsOf('doc_set_meta').map((c) => (c.patch as { keywords: string[] }).keywords)).toEqual([['kai'], ['kai', 'ruth']]);
    expect(binder.find('s1')?.node.keywords).toEqual(['kai', 'ruth']);
    expect(await binder.setMeta('s1', () => null)).toBe(true);
    expect(backend.callsOf('doc_set_meta')).toHaveLength(2);
    await binder.settleMeta();
  });

  it('setMeta retries busy quietly, then reports it', async () => {
    vi.useFakeTimers();
    const report = vi.spyOn(ui, 'report').mockImplementation(() => {});
    backend.metaQueue = [{ kind: 'busy', message: 'held' }, { kind: 'busy', message: 'held' }];
    const ok = binder.setMeta('s2', { synopsis: 'Lanterns.' });
    await vi.advanceTimersByTimeAsync(2500);
    expect(await ok).toBe(true);
    expect(report).not.toHaveBeenCalled();
    expect(binder.find('s2')?.node.synopsis).toBe('Lanterns.');
    backend.metaQueue = Array.from({ length: 9 }, () => ({ kind: 'busy', message: 'held' }));
    const failed = binder.setMeta('s2', { synopsis: 'Never.' });
    await vi.advanceTimersByTimeAsync(10_000);
    expect(await failed).toBe(false);
    expect(report).toHaveBeenCalledTimes(1);
    expect(binder.find('s2')?.node.synopsis).toBe('Lanterns.');
    backend.metaQueue = [];
    vi.useRealTimers();
  });

  it('setCounts moves every folder above the doc by the same delta', () => {
    const root = node('root0000').counts;
    const ch1 = node('ch1').counts;
    const s1 = node('s1').counts;
    binder.setCounts('s1', { words: s1.words + 5, chars: s1.chars + 20 });
    expect(node('s1').counts).toEqual({ words: s1.words + 5, chars: s1.chars + 20 });
    expect(node('ch1').counts).toEqual({ words: ch1.words + 5, chars: ch1.chars + 20 });
    expect(node('root0000').counts).toEqual({ words: root.words + 5, chars: root.chars + 20 });
    expect(node('ch2').counts).toEqual(countBody('A postmark.'));
    binder.setCounts('missing', { words: 1, chars: 1 });
  });

  it('an autosave updates the row, the chapter sum and the session, without binder_tree', async () => {
    vi.useFakeTimers();
    const view = makeView();
    try {
      editorSession.attach(view);
      await binder.select('s1');
      const ch1 = node('ch1').counts.words;
      backend.calls.length = 0;
      view.dispatch({ changes: { from: view.state.doc.length, insert: ' Two more.' } });
      editorSession.markDirty('s1');
      await editorSession.flush('s1');
      expect(node('s1').counts).toEqual(countBody('The ferry was late. Two more.'));
      expect(node('ch1').counts.words).toBe(ch1 + 2);
      await vi.advanceTimersByTimeAsync(500);
      expect(backend.callsOf('session_status')).toHaveLength(1);
      expect(stats.sessionCount).toBe(2);
      expect(backend.callsOf('binder_tree')).toEqual([]);
    } finally {
      editorSession.detach(view);
      view.destroy();
      vi.useRealTimers();
    }
  });

  it('comic projects default to serialized comic chapter creation with explicit prose override', async () => {
    await project.create('/mock/comic-book', 'My Manga', 'comic');
    backend.calls.length = 0;
    const [ch2, ch3] = await Promise.all([binder.create('doc'), binder.create('doc')]);
    expect(ch2).toBeTruthy();
    expect(ch3).toBeTruthy();
    expect(binder.find(ch2!)?.node.title).toBe('Chapter 2');
    expect(binder.find(ch3!)?.node.title).toBe('Chapter 3');
    expect(binder.find(ch2!)?.node.doc_type).toBe('comic');
    expect(editorSession.bodyOf(ch3!)).toContain('## Page');

    const proseId = await binder.create('doc', { docType: 'prose' });
    expect(proseId).toBeTruthy();
    expect(binder.find(proseId!)?.node.doc_type).toBe('prose');
    expect(backend.callsOf('node_create').at(-1)).toMatchObject({ meta: { doc_type: 'prose' } });
  });
});
