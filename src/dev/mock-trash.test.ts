import { describe, expect, it } from 'vitest';

import type { BinderNode } from '../lib/ipc/types/BinderNode';
import type { BinderTree } from '../lib/ipc/types/BinderTree';
import type { CodexCreated } from '../lib/ipc/types/CodexCreated';
import type { ProjectSnapshot } from '../lib/ipc/types/ProjectSnapshot';
import type { TrashDeleted } from '../lib/ipc/types/TrashDeleted';
import type { Version } from '../lib/ipc/types/Version';
import { EXTERNAL_CHANGE } from '../lib/ipc/types/events';
import { LANTERNS_ASSET, MockBackend, SAMPLE_ROOT, type SeedName } from './mock-backend';
import { MOCK_RESOURCES } from './mock-resources';

function setup(seed: SeedName = 'sample') {
  const events: [string, unknown][] = [];
  const b = new MockBackend((e, p) => events.push([e, p]), { seed, tzOffsetMin: 420 }, { resources: MOCK_RESOURCES });
  const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
  return { b, call, events };
}

async function opened(seed: SeedName = 'sample') {
  const s = setup(seed);
  const snap = await s.call<ProjectSnapshot>('project_open', { path: SAMPLE_ROOT });
  s.events.length = 0;
  return { ...s, snap };
}

const find = (n: BinderNode, title: string): BinderNode | undefined => (n.title === title ? n : n.children.map((c) => find(c, title)).find(Boolean));
const inTree = (t: BinderTree, id: string): boolean => {
  const walk = (n: BinderNode): boolean => n.id === id || n.children.some(walk);
  return walk(t.manuscript) || t.trash.some(walk);
};

describe('mock trash: trash_delete', () => {
  it('removes a scene for good, checkpoints first and the checkpoint still holds the old text', async () => {
    const { call, b, snap } = await opened();
    const old = snap.tree.trash[0];
    expect(old.title).toBe('Old Opening');
    const r = await call<TrashDeleted>('trash_delete', { id: old.id });
    expect(r.removed).toEqual([old.id]);
    expect(r.tree.trash).toEqual([]);
    expect(Object.keys(b.disk())).not.toContain('trash/Old Opening.md');
    const newest = b.historyRaw().at(-1)!;
    expect(newest.reason).toBe('before_delete');
    expect(r.checkpoint).toMatchObject({ id: newest.id, kind: 'checkpoint', reason: 'before_delete' });
    await call('history_restore', { id: null, version: r.checkpoint!.id });
    const back = (await call<BinderTree>('binder_tree')).trash.find((t) => t.title === 'Old Opening')!;
    expect((await call<{ body: string }>('doc_read', { id: back.id })).body).toBe('It was a dark and stormy night.\n');
  });

  it('removes a trashed folder with its scenes, folder first, in binder order', async () => {
    const { call, snap } = await opened();
    const ch = find(snap.tree.manuscript, 'Chapter 1: The Last Ferry')!;
    await call('node_trash', { id: ch.id });
    const r = await call<TrashDeleted>('trash_delete', { id: ch.id });
    expect(r.removed).toEqual([ch.id, ...ch.children.map((c) => c.id)]);
    for (const id of r.removed) expect(inTree(r.tree, id)).toBe(false);
    expect(r.tree.trash.map((t) => t.title)).toEqual(['Old Opening']);
  });

  it('removes a trashed Codex entry', async () => {
    const { call, b } = await opened();
    const made = await call<CodexCreated>('codex_create', { kind: 'character', title: 'Temp Person', aliases: [], template: null });
    const id = made.id;
    await call('node_trash', { id });
    const r = await call<TrashDeleted>('trash_empty');
    expect(r.removed).toContain(id);
    expect(b.codexList().map((e) => e.id)).not.toContain(id);
    expect(r.tree.trash).toEqual([]);
  });

  it('refuses a live node, the manuscript root and a child of a trashed folder as invalid; an unknown id as not_found', async () => {
    const { call, snap } = await opened();
    const live = find(snap.tree.manuscript, 'Platform at Dusk')!;
    await expect(call('trash_delete', { id: live.id })).rejects.toMatchObject({ kind: 'invalid' });
    await expect(call('trash_delete', { id: snap.tree.manuscript.id })).rejects.toMatchObject({ kind: 'invalid' });
    const ch = find(snap.tree.manuscript, 'Chapter 1: The Last Ferry')!;
    await call('node_trash', { id: ch.id });
    await expect(call('trash_delete', { id: ch.children[0].id })).rejects.toMatchObject({ kind: 'invalid' });
    await expect(call('trash_delete', { id: 'zzzzzzzz' })).rejects.toMatchObject({ kind: 'not_found' });
    expect((await call<BinderTree>('binder_tree')).trash.map((t) => t.title)).toEqual(['Old Opening', 'Chapter 1: The Last Ferry']);
  });

  it('sends no EXTERNAL_CHANGE', async () => {
    const { call, events, snap } = await opened();
    await call('trash_delete', { id: snap.tree.trash[0].id });
    expect(events.filter(([e]) => e === EXTERNAL_CHANGE)).toEqual([]);
  });
});

describe('mock trash: trash_empty', () => {
  it('removes every top-level trash node and checkpoints once', async () => {
    const { call, b, snap } = await opened();
    const scene = find(snap.tree.manuscript, 'Cap Pos')!;
    await call('node_trash', { id: scene.id });
    const before = b.historyRaw().length;
    const r = await call<TrashDeleted>('trash_empty');
    expect(r.removed.sort()).toEqual([snap.tree.trash[0].id, scene.id].sort());
    expect(r.tree.trash).toEqual([]);
    expect(b.historyRaw().length).toBe(before + 1);
    expect(b.historyRaw().at(-1)!.reason).toBe('before_delete');
  });

  it('does nothing for an empty trash: removed [], no checkpoint, no new history entry', async () => {
    const { call, b, snap } = await opened();
    await call('trash_delete', { id: snap.tree.trash[0].id });
    const before = b.historyRaw().length;
    const r = await call<TrashDeleted>('trash_empty');
    expect(r).toMatchObject({ removed: [], checkpoint: null, unused_assets: [] });
    expect(b.historyRaw()).toHaveLength(before);
  });

  it('makes the checkpoint even with nothing else pending', async () => {
    const { call, b } = await opened();
    await call('history_checkpoint', { reason: 'manual' });
    const before = b.historyRaw().length;
    const r = await call<TrashDeleted>('trash_empty');
    expect(r.checkpoint).not.toBeNull();
    expect(b.historyRaw()).toHaveLength(before + 1);
  });

  it('still deletes with history off, and returns no checkpoint', async () => {
    const events: [string, unknown][] = [];
    const b = new MockBackend((e, p) => events.push([e, p]), { seed: 'sample', tzOffsetMin: 420, historyLocation: 'broken' }, { resources: MOCK_RESOURCES });
    const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
    const snap = await call<ProjectSnapshot>('project_open', { path: SAMPLE_ROOT });
    expect(snap.tree.trash).toHaveLength(1);
    const r = await call<TrashDeleted>('trash_empty');
    expect(r.checkpoint).toBeNull();
    expect(r.removed).toHaveLength(1);
    expect(r.tree.trash).toEqual([]);
  });
});

describe('mock trash: files History cannot hold (kept)', () => {
  it('with history on, they are reported moved to .kalem/kept/<time>/<path below trash/>; with history off, nothing is kept', async () => {
    const { call, b } = await opened();
    const part = b.findId('Part Two: Undertow')!;
    const folder = (await call<{ id: string }>('node_create', { parent: part, kind: 'folder', title: 'Bundle' })).id;
    b.externalAdd(folder, 'In it', 'Text.\n');
    b.unheldFiles(folder, ['scan.pdf', 'In it.sync-conflict-20261020-101010-ABCDEFG.md']);
    await call('node_trash', { id: folder });
    const r = await call<TrashDeleted>('trash_empty');
    expect(r.kept).toEqual([
      '.kalem/kept/2026-10-22 09.01.00/Bundle/In it.sync-conflict-20261020-101010-ABCDEFG.md',
      '.kalem/kept/2026-10-22 09.01.00/Bundle/scan.pdf',
    ]);
    const empty = await call<TrashDeleted>('trash_empty');
    expect(empty.kept).toEqual([]);

    const off = new MockBackend(() => {}, { seed: 'sample', tzOffsetMin: 420, historyLocation: 'broken' }, { resources: MOCK_RESOURCES });
    const snap = (await off.handle('project_open', { path: SAMPLE_ROOT })) as ProjectSnapshot;
    off.unheldFiles(snap.tree.trash[0].id, ['x (conflicted copy).md']);
    expect(((await off.handle('trash_empty', {})) as TrashDeleted).kept).toEqual([]);
  });
});

describe('mock trash: unused images', () => {
  it('lists an image no doc references any more, and keeps the file', async () => {
    const { call, b } = await opened('illustrated');
    const id = b.findId('Lanterns on the Water')!;
    await call('node_trash', { id });
    const r = await call<TrashDeleted>('trash_delete', { id });
    expect(r.unused_assets).toEqual([LANTERNS_ASSET]);
    expect(b.assetList().map((a) => a.path)).toEqual([LANTERNS_ASSET]);
    expect(b.assetList()[0].refs).toBe(0);
  });

  it('does not list it while another live scene still references it', async () => {
    const { call, b } = await opened('illustrated');
    const other = b.findId('Platform at Dusk')!;
    const read = await call<{ body: string; hash: string }>('doc_read', { id: other });
    await call('doc_write', { id: other, body: `${read.body}\n![](../../../${LANTERNS_ASSET})\n`, baseHash: read.hash });
    const id = b.findId('Lanterns on the Water')!;
    await call('node_trash', { id });
    const r = await call<TrashDeleted>('trash_delete', { id });
    expect(r.unused_assets).toEqual([]);
  });

  it('lists nothing for the reference to a file that was never there', async () => {
    const { call, b } = await opened('illustrated');
    b.externalAsset(LANTERNS_ASSET, null);
    const id = b.findId('Lanterns on the Water')!;
    await call('node_trash', { id });
    expect((await call<TrashDeleted>('trash_delete', { id })).unused_assets).toEqual([]);
  });
});

describe('mock trash: the checkpoint is a normal version', () => {
  it('shows up in history_list with the before_delete reason', async () => {
    const { call, snap } = await opened();
    await call('trash_delete', { id: snap.tree.trash[0].id });
    const list = await call<Version[]>('history_list', { id: null });
    expect(list[0]).toMatchObject({ kind: 'checkpoint', reason: 'before_delete' });
  });
});
