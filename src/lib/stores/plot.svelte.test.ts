import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { TestBackend } from '../test/mock-adapter';
import { NO_PLOTLINE, placeholderKey } from '../plot/grid';
import { binder } from './binder.svelte';
import { editorSession } from './editorSession.svelte';
import { plot } from './plot.svelte';
import { project } from './project.svelte';
import { settings } from './settings.svelte';
import { locate } from './tree';
import { ui } from './ui.svelte';

let backend: TestBackend;
const node = (id: string) => locate(binder.tree!, id)!.node;
const kids = (id: string) => locate(binder.tree!, id)!.node.children.map((c) => c.id);

beforeEach(async () => {
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  vi.spyOn(console, 'warn').mockImplementation(() => {});
  backend = new TestBackend();
  backend.install();
  backend.editMetaOnDisk('s1', { meta: { plotlines: ['main'] } });
  backend.editMetaOnDisk('s2', { meta: { plotlines: ['main', 'kai'] } });
  backend.editMetaOnDisk('s3', { meta: { plotlines: ['kai'] } });
  backend.addFolder('root0000', 'p2', 'Part Two');
  ui.reset();
  plot.reset();
  await project.open('/home/me/lantern');
  project.info = await backend.seedPlot({
    plotlines: [
      { id: 'main', name: 'Main plot' },
      { id: 'kai', name: "Kai's letters" },
    ],
    plot: { structure: null, columns: [{ id: 'ph1', title: 'Chapter 3', parent: 'p2', after: null }] },
  });
});

afterEach(() => {
  editorSession.reset();
  binder.reset();
  project.info = null;
  settings.plotOrders = {};
  clearMocks();
  vi.restoreAllMocks();
});

describe('the model', () => {
  it('columns and rows from the tree and kalem.yaml', () => {
    const m = plot.model()!;
    expect(m.columns.map((c) => c.key)).toEqual(['root', 'ch1', 'ch2', 'ph:ph1']);
    expect(m.rows.map((r) => r.id)).toEqual(['main', 'kai', NO_PLOTLINE]);
  });

  it('the order is per project id (settings.plotOrders)', () => {
    expect(plot.order).toBe('manuscript');
    plot.setOrder('story');
    expect(settings.plotOrders).toEqual({ p0000001: 'story' });
    expect(plot.order).toBe('story');
    expect(plot.model()!.columns.map((c) => c.key)).toEqual(['unsorted']);
  });
});

describe('stubs (typing in a cell)', () => {
  it('a chapter: one node_create with the stub meta; the card gets the focus', async () => {
    const id = await plot.create('ch2', 'main', '  Mara finds the letter ');
    expect(backend.callsOf('node_create')).toEqual([
      { parent: 'ch2', kind: 'doc', title: 'Mara finds the letter', index: null, template: null, meta: { status: 'idea', meta: { plotlines: ['main'] } } },
    ]);
    expect(kids('ch2')).toEqual(['s3', id]);
    expect(node(id!)).toMatchObject({ status: 'idea', meta: { plotlines: ['main'] } });
    expect(plot.focus).toEqual({ column: 'ch2', row: 'main', id });
    expect(plot.announcement).toBe('Added “Mara finds the letter” to Chapter 2');
    expect(backend.callsOf('binder_tree')).toEqual([]);
  });

  it('a placeholder: its folder at its anchor, the scene in it, then plot_set without it', async () => {
    const id = await plot.create('ph:ph1', 'kai', 'Letters');
    const [folder, scene] = backend.callsOf('node_create');
    expect(folder).toEqual({ parent: 'p2', kind: 'folder', title: 'Chapter 3', index: 0, template: null });
    const fid = kids('p2')[0];
    expect(scene).toMatchObject({ parent: fid, kind: 'doc', title: 'Letters', meta: { status: 'idea', meta: { plotlines: ['kai'] } } });
    expect(kids(fid)).toEqual([id]);
    expect(backend.callsOf('plot_set')).toEqual([{ plot: { structure: null, columns: [] } }]);
    expect(project.info!.plot.columns).toEqual([]);
    expect(plot.realising.size).toBe(0);
    expect(plot.columnKey(placeholderKey('ph1'))).toBe(fid);
  });

  it('two stubs typed back to back in one placeholder make one chapter, in order', async () => {
    const a = plot.create('ph:ph1', 'main', 'First');
    const b = plot.create('ph:ph1', 'main', 'Second');
    const [ia, ib] = await Promise.all([a, b]);
    expect(backend.callsOf('node_create').filter((c) => c.kind === 'folder')).toHaveLength(1);
    expect(kids(kids('p2')[0])).toEqual([ia, ib]);
  });

  it('followers of the placeholder take the new folder as their anchor', async () => {
    const cfg = {
      structure: null,
      columns: [
        { id: 'ph1', title: 'Chapter 3', parent: 'p2', after: null },
        { id: 'ph2', title: 'Chapter 4', parent: 'p2', after: 'ph1' },
      ],
    };
    const { ipc } = await import('../ipc');
    project.info = await ipc.plotSet(cfg);
    await plot.create('ph:ph1', 'main', 'Hi');
    const fid = kids('p2')[0];
    expect(project.info!.plot.columns).toEqual([{ id: 'ph2', title: 'Chapter 4', parent: 'p2', after: fid }]);
  });

  it('a failed create stops the list: nothing else is sent', async () => {
    backend.mock.externalRemove('p2');
    const id = await plot.create('ph:ph1', 'main', 'Hi');
    expect(id).toBeNull();
    expect(backend.callsOf('node_create')).toHaveLength(1);
    expect(backend.callsOf('plot_set')).toEqual([]);
    expect(plot.realising.size).toBe(0);
  });

  it('Undo of the first stub in a planned chapter brings the planned chapter back', async () => {
    const cfg = {
      structure: null,
      columns: [
        { id: 'ph1', title: 'Chapter 3', parent: 'p2', after: null },
        { id: 'ph2', title: 'Chapter 4', parent: 'p2', after: 'ph1' },
      ],
    };
    const { ipc } = await import('../ipc');
    project.info = await ipc.plotSet(cfg);
    const id = await plot.create('ph:ph1', 'main', 'Hi');
    const fid = kids('p2')[0];
    expect(plot.undoCount).toBe(1);
    expect(await plot.undo()).toBe(true);
    expect(kids('p2')).toEqual([]);
    expect(binder.find(fid)?.inTrash).toBe(true);
    expect(binder.find(id!)?.inTrash).toBe(true);
    expect(project.info!.plot.columns).toEqual(cfg.columns);
    expect(plot.columnKey(placeholderKey('ph1'))).toBe(placeholderKey('ph1'));
    expect(plot.model()!.columns.map((c) => c.key)).toEqual(['root', 'ch1', 'ch2', 'ph:ph1', 'ph:ph2']);
  });

  it('Undo of that stub after another scene joined the chapter trashes only the stub', async () => {
    const id = await plot.create('ph:ph1', 'main', 'First');
    const fid = kids('p2')[0];
    const later = await binder.createWithMeta(fid, 'doc', 'Second', null, { status: 'idea' });
    expect(kids(fid)).toEqual([id, later]);
    expect(await plot.undo()).toBe(true);
    expect(binder.find(id!)?.inTrash).toBe(true);
    expect(kids('p2')).toEqual([fid]);
    expect(kids(fid)).toEqual([later]);
    expect(project.info!.plot.columns).toEqual([]);
    expect(plot.columnKey(placeholderKey('ph1'))).toBe(fid);
  });
});

describe('moves', () => {
  it('a drop across columns is the binder\'s node_move; across rows a plotline edit', async () => {
    expect(await plot.move({ id: 's1', row: 'main' }, { column: 'ch2', row: 'kai', at: { id: 's3', pos: 'before' } }, 'move')).toBe(true);
    expect(backend.callsOf('node_move')).toEqual([{ id: 's1', parent: 'ch2', index: 0 }]);
    expect(backend.callsOf('doc_set_meta')).toEqual([{ id: 's1', patch: { meta: { plotlines: ['kai'] } } }]);
    expect(kids('ch2')).toEqual(['s1', 's3']);
    expect(plot.focus).toEqual({ column: 'ch2', row: 'kai', id: 's1' });
    expect(plot.announcement).toBe('Moved “Platform” to Chapter 2 “Platform” is now in Kai\'s letters');
  });

  it('Shift adds; the focus stays on the card it started from', async () => {
    await plot.move({ id: 's1', row: 'main' }, { column: 'ch1', row: 'kai' }, 'add');
    expect(node('s1').meta.plotlines).toEqual(['main', 'kai']);
    expect(plot.focus).toEqual({ column: 'ch1', row: 'main', id: 's1' });
    expect(plot.announcement).toBe('“Platform” is also in Kai\'s letters');
  });

  it('a drop on its own spot sends nothing', async () => {
    expect(await plot.move({ id: 's1', row: 'main' }, { column: 'ch1', row: 'main', at: { id: 's2', pos: 'before' } }, 'move')).toBe(false);
    expect(backend.callsOf('node_move')).toEqual([]);
  });

  it('keys: Alt+→, Alt+↓, Alt+Shift+↑, Alt+PageDown', async () => {
    await plot.keyMove({ id: 's1', row: 'main' }, 'right');
    expect(kids('ch2')).toEqual(['s3', 's1']);
    await plot.keyMove({ id: 's1', row: 'main' }, 'down');
    expect(node('s1').meta.plotlines).toEqual(['kai']);
    await plot.keyMove({ id: 's1', row: 'kai' }, 'add-up');
    expect(node('s1').meta.plotlines).toEqual(['kai', 'main']);
    await plot.keyMove({ id: 's2', row: 'main' }, 'earlier');
    expect(kids('root0000').slice(0, 2)).toEqual(['s2', 'ch1']);
    expect(plot.focus).toEqual({ column: 'root', row: 'main', id: 's2' });
    expect(plot.announcement).toBe('Moved “Lanterns” to Loose scenes');
  });

  it('quick key moves each see the state the one before left', async () => {
    const a = plot.keyMove({ id: 's1', row: 'main' }, 'right');
    const b = plot.keyMove({ id: 's1', row: 'main' }, 'right');
    await Promise.all([a, b]);
    expect(backend.callsOf('node_move').map((c) => c.parent)).toEqual(['ch2', kids('p2')[0]]);
    expect(kids(kids('p2')[0])).toEqual(['s1']);
  });

  it('onto a placeholder: chapter, node_move, plot_set', async () => {
    await plot.move({ id: 's3', row: 'kai' }, { column: 'ph:ph1', row: 'kai' }, 'move');
    const fid = kids('p2')[0];
    expect(backend.callsOf('node_move')).toEqual([{ id: 's3', parent: fid, index: 0 }]);
    expect(project.info!.plot.columns).toEqual([]);
    expect(plot.announcement).toBe('Moved “Postmark” to Chapter 3');
  });
});

describe('kalem.yaml edits', () => {
  it('plotlines: add (slug), rename, move, remove', async () => {
    expect(await plot.addPlotline('The harbour')).toBe('harbour');
    expect(await plot.addPlotline('Main plot')).toBe('main-2');
    expect(project.info!.plotlines.map((p) => p.id)).toEqual(['main', 'kai', 'harbour', 'main-2']);
    expect(await plot.renamePlotline('harbour', ' The Harbour ')).toBe(true);
    expect(await plot.renamePlotline('harbour', 'The Harbour')).toBe(false);
    expect(await plot.movePlotline('harbour', -1)).toBe(true);
    expect(await plot.movePlotline('main', -1)).toBe(false);
    expect(project.info!.plotlines.map((p) => p.id)).toEqual(['main', 'harbour', 'kai', 'main-2']);
    await plot.removePlotline('kai');
    expect(project.info!.plotlines.map((p) => p.id)).toEqual(['main', 'harbour', 'main-2']);
    expect(node('s3').meta.plotlines).toEqual(['kai']);
    expect(backend.callsOf('plotlines_set')).toHaveLength(5);
  });

  it('columns: add after the last ("Chapter n"), rename, move, remove', async () => {
    const id = await plot.addColumn();
    expect(id).toMatch(/^[a-z2-7]{8}$/);
    expect(project.info!.plot.columns.at(-1)).toEqual({ id, title: 'Chapter 5', parent: 'p2', after: 'ph1' });
    expect(await plot.renameColumn(id!, 'The Letter')).toBe(true);
    expect(await plot.moveColumn(id!, -1)).toBe(true);
    expect(plot.model()!.columns.map((c) => c.key)).toEqual(['root', 'ch1', 'ch2', `ph:${id}`, 'ph:ph1']);
    expect(await plot.moveColumn('ph1', 1)).toBe(false);
    await plot.removeColumn(id!);
    expect(project.info!.plot.columns).toEqual([{ id: 'ph1', title: 'Chapter 3', parent: 'p2', after: null }]);
  });

  it('structure: a template, then none; never a doc write', async () => {
    await plot.setStructure('save-the-cat');
    expect(project.info!.plot.structure?.template).toBe('save-the-cat');
    expect(project.info!.plot.structure?.beats.length).toBe(15);
    await plot.setStructure(null);
    expect(project.info!.plot.structure).toBeNull();
    expect(project.info!.plot.columns).toHaveLength(1);
    expect(backend.callsOf('doc_set_meta')).toEqual([]);
  });

  it('the live region reads the same text twice', () => {
    plot.say('Moved');
    const first = plot.announcement;
    plot.say('Moved');
    expect(plot.announcement).not.toBe(first);
    expect(plot.announcement.trim()).toBe('Moved');
  });

  it('show() opens the view and asks the grid for the keys', () => {
    const seq = ui.plotShowSeq;
    plot.show();
    expect(ui.view).toBe('plot');
    expect(ui.plotShowSeq).toBe(seq + 1);
  });
});

describe('#49: beats, dyes, primary, and Undo', () => {
  const S = { template: 'three-act', beats: [{ id: 'inciting', name: null, at: 12, end: null }, { id: 'midpoint', name: null, at: 50, end: null }] };

  it('place, replace, clear a beat; each step undoes back to the one before', async () => {
    expect(await plot.placeBeat('inciting', 's1', S)).toBe(true);
    expect(node('s1').meta.beat).toBe('inciting');
    expect(await plot.placeBeat('inciting', 's1', S)).toBe(true);
    expect(plot.undoCount).toBe(1);
    expect(await plot.placeBeat('midpoint', 's1', S)).toBe(true);
    expect(plot.announcement).toMatch(/replac/i);
    expect(await plot.clearBeat('s1', S)).toBe(true);
    expect(node('s1').meta.beat).toBeUndefined();
    expect(plot.undoCount).toBe(3);
    expect(await plot.undo()).toBe(true);
    expect(node('s1').meta.beat).toBe('midpoint');
    expect(plot.announcement).toMatch(/^Undone/i);
    expect(await plot.undo()).toBe(true);
    expect(node('s1').meta.beat).toBe('inciting');
    expect(await plot.undo()).toBe(true);
    expect(node('s1').meta.beat).toBeUndefined();
    expect(await plot.undo()).toBe(false);
    expect(plot.undoCount).toBe(0);
  });

  it('a dye lands in kalem.yaml and undoes to no dye', async () => {
    expect(await plot.setPlotlineColor('kai', 'seiji')).toBe(true);
    expect(project.info!.plotlines.find((p) => p.id === 'kai')).toEqual({ id: 'kai', name: "Kai's letters", color: 'seiji' });
    expect(await plot.setPlotlineColor('kai', 'seiji')).toBe(false);
    expect(await plot.setPlotlineColor('gone', 'ai')).toBe(false);
    await plot.undo();
    expect(project.info!.plotlines.find((p) => p.id === 'kai')).toEqual({ id: 'kai', name: "Kai's letters" });
  });

  it('make primary moves the plotline to the front; Undo restores the order', async () => {
    expect(await plot.makePrimary('s2', 'kai', "Kai's letters")).toBe(true);
    expect(node('s2').meta.plotlines).toEqual(['kai', 'main']);
    expect(await plot.makePrimary('s2', 'kai', "Kai's letters")).toBe(false);
    expect(await plot.makePrimary('s1', 'kai', "Kai's letters")).toBe(false);
    await plot.undo();
    expect(node('s2').meta.plotlines).toEqual(['main', 'kai']);
  });

  it('a rename undoes, and the stack keeps the last 50', async () => {
    expect(await plot.renamePlotline('main', 'The Lantern')).toBe(true);
    await plot.undo();
    expect(project.info!.plotlines[0].name).toBe('Main plot');
    for (let i = 0; i < 55; i++) plot.pushUndo(`step ${i}`, async () => {});
    expect(plot.undoCount).toBe(50);
    plot.reset();
    expect(plot.undoCount).toBe(0);
    expect(await plot.undo()).toBe(false);
  });
});

describe('Undo belongs to the open book', () => {
  it('switching to another book clears Plot Undo, so a rename in book A never lands on book B', async () => {
    expect(await plot.renamePlotline('main', 'Book A spine')).toBe(true);
    expect(plot.undoCount).toBe(1);
    expect(await project.create('/home/me/book-b', 'Book B')).toBe(true);
    expect(plot.undoCount).toBe(0);
    expect(await project.setPlotlines(() => [{ id: 'main', name: 'Book B spine' }])).toBe(true);
    const sent = backend.callsOf('plotlines_set').length;
    expect(await plot.undo()).toBe(false);
    expect(backend.callsOf('plotlines_set').length).toBe(sent);
    expect(project.info!.plotlines).toEqual([{ id: 'main', name: 'Book B spine' }]);
  });

  it('reopening the same book clears Plot Undo too, and an edit in flight across the reopen adds no step', async () => {
    expect(await plot.placeBeat('inciting', 's1', { template: 'three-act', beats: [{ id: 'inciting', name: null, at: 12, end: null }] })).toBe(true);
    expect(plot.undoCount).toBe(1);
    const renaming = plot.renamePlotline('kai', 'Letters home');
    expect(await project.open('/home/me/lantern')).toBe(true);
    await renaming;
    expect(plot.undoCount).toBe(0);
    const sent = backend.callsOf('doc_set_meta').length;
    expect(await plot.undo()).toBe(false);
    expect(backend.callsOf('doc_set_meta').length).toBe(sent);
    expect(node('s1').meta.beat).toBe('inciting');
  });
});

describe('Undo of a planned chapter made real', () => {
  it('a failed plot_set does not announce Undo, brings the chapter back, and keeps the step to retry', async () => {
    const id = await plot.create('ph:ph1', 'main', 'Hi');
    const fid = kids('p2')[0];
    const { ipc } = await import('../ipc');
    vi.spyOn(ipc, 'plotSet').mockRejectedValueOnce(new Error('disk full'));
    const report = vi.spyOn(ui, 'report').mockImplementation(() => {});
    plot.say('before');
    expect(await plot.undo()).toBe(false);
    expect(report).toHaveBeenCalled();
    expect(plot.announcement).toBe('before');
    expect(plot.undoCount).toBe(1);
    expect(binder.find(fid)?.inTrash).toBe(false);
    expect(kids('p2')).toEqual([fid]);
    expect(kids(fid)).toEqual([id]);
    expect(plot.columnKey(placeholderKey('ph1'))).toBe(fid);
    expect(project.info!.plot.columns).toEqual([]);

    expect(await plot.undo()).toBe(true);
    expect(plot.undoCount).toBe(0);
    expect(binder.find(fid)?.inTrash).toBe(true);
    expect(project.info!.plot.columns.map((c) => c.id)).toEqual(['ph1']);
    expect(plot.announcement).toMatch(/^Undone/i);
  });

  it('a scene added to the chapter behind the store\'s back keeps the folder: only the stub goes', async () => {
    const id = await plot.create('ph:ph1', 'main', 'First');
    const fid = kids('p2')[0];
    const { ipc } = await import('../ipc');
    await ipc.nodeCreate(fid, 'doc', 'Written on the tablet', null);
    expect(kids(fid)).toEqual([id]);
    expect(await plot.undo()).toBe(true);
    expect(binder.find(id!)?.inTrash).toBe(true);
    expect(binder.find(fid)?.inTrash).toBe(false);
    expect(kids(fid)).toHaveLength(1);
    expect(backend.callsOf('node_trash').map((c) => c.id)).toEqual([id]);
    expect(project.info!.plot.columns).toEqual([]);
  });
});
