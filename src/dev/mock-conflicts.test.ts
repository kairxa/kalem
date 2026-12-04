import { describe, expect, it } from 'vitest';

import type { BinderNode } from '../lib/ipc/types/BinderNode';
import type { ConflictDetail } from '../lib/ipc/types/ConflictDetail';
import type { ConflictInfo } from '../lib/ipc/types/ConflictInfo';
import type { ConflictResolved } from '../lib/ipc/types/ConflictResolved';
import type { Version } from '../lib/ipc/types/Version';
import type { WriteResult } from '../lib/ipc/types/WriteResult';
import { EXTERNAL_CHANGE, SYNC_CONFLICT } from '../lib/ipc/types/events';
import fixture from '../../src-tauri/tests/fixtures/contract/conflicts.json';
import { MockBackend, SAMPLE_ROOT } from './mock-backend';
import { detectConflict, parseOwnCopy } from './mock-conflicts';

describe('mock conflicts: detection (conflicts.json › cases)', () => {
  for (const c of fixture.cases) {
    it(c.name, () => {
      const siblings = new Set(c.siblings);
      const ORIG_ID = 'k7f3q2xd';
      const idOf = (p: string) => {
        if (p !== c.path) return siblings.has(p) ? ORIG_ID : null;
        return c.same_id === null ? null : c.same_id ? ORIG_ID : 'zzzzzzzz';
      };
      const oneDrive = (c as { onedrive?: boolean }).onedrive ?? true;
      expect(detectConflict(c.path, (p) => siblings.has(p), idOf, oneDrive)).toEqual(c.expect);
    });
  }
  for (const o of fixture.ours) {
    it(`own copy: ${o.name}`, () => expect(parseOwnCopy(o.file)?.docId).toBe(o.doc_id));
  }
});

async function sample() {
  const events: [string, unknown][] = [];
  const b = new MockBackend((e, p) => events.push([e, p]), { tzOffsetMin: 420, oneDrive: true });
  await b.handle('project_open', { path: SAMPLE_ROOT });
  const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
  return { b, call, events };
}

const titles = (n: BinderNode): string[] => [n.title, ...n.children.flatMap(titles)];

describe('mock conflicts: the backend', () => {
  it('a copy from each client moves to .kalem/conflicts with a sidecar and fires SYNC_CONFLICT', async () => {
    const { b, call, events } = await sample();
    const id = b.findId('Platform at Dusk')!;
    for (const source of ['syncthing', 'dropbox', 'onedrive'] as const) {
      const copy = b.conflictCopy(id, source);
      const info = b.dropConflict(copy.path, copy.text)!;
      expect(info).toMatchObject({ source, kind: 'doc', doc_id: id, title: 'Platform at Dusk' });
      expect(b.disk()[copy.path]).toBeUndefined();
      expect(b.disk()[`.kalem/conflicts/${info.id}.json`]).toContain(`"source":"${source}"`);
    }
    const list = await call<ConflictInfo[]>('conflicts_list');
    expect(list.map((c) => c.source)).toEqual(['syncthing', 'dropbox', 'onedrive']);
    expect(events.filter(([e]) => e === SYNC_CONFLICT).map(([, l]) => (l as unknown[]).length)).toEqual([1, 2, 3]);
    const tree = (await call<{ manuscript: BinderNode }>('binder_tree')).manuscript;
    expect(titles(tree).filter((t) => t === 'Platform at Dusk')).toHaveLength(1);
  });

  it('a _folder.yaml and a kalem.yaml copy are detected too; a plain new file is adopted', async () => {
    const { b, call, events } = await sample();
    const disk = b.disk();
    const folder = Object.keys(disk).find((k) => k.endsWith('Chapter 1 The Last Ferry/_folder.yaml'))!;
    const f = b.dropConflict(folder.replace('_folder.yaml', '_folder.sync-conflict-20261022-101500-ABCDEFG.yaml'), disk[folder])!;
    expect(f).toMatchObject({ kind: 'folder', title: 'Chapter 1: The Last Ferry' });
    const p = b.dropConflict('kalem (conflicted copy 2026-10-22).yaml', disk['kalem.yaml'])!;
    expect(p).toMatchObject({ kind: 'project', source: 'dropbox', path: 'kalem.yaml' });
    events.length = 0;
    expect(b.dropConflict('manuscript/Part Two Undertow/notes-DRAFT.md', '---\nid: newnotes\ntitle: Notes\n---\nHalo.\n')).toBeNull();
    expect(events).toEqual([[EXTERNAL_CHANGE, { kind: 'tree_changed' }]]);
    expect(titles((await call<{ manuscript: BinderNode }>('binder_tree')).manuscript)).toContain('Notes');
  });

  it('conflict_read: bodies of a doc, mine → theirs diff', async () => {
    const { b, call } = await sample();
    const id = b.findId('Cap Pos')!;
    const copy = b.conflictCopy(id, 'dropbox', 'Surat itu tiba kemarin.\n');
    const info = b.dropConflict(copy.path, copy.text)!;
    const d = await call<ConflictDetail>('conflict_read', { id: info.id, granularity: 'word' });
    expect(d.theirs).toBe('Surat itu tiba kemarin.\n');
    expect(d.mine).toMatch(/^Surat itu tiba dengan cap pos/);
    expect(d.diff.ops.some((o) => o.kind === 'insert' && o.text.includes('kemarin'))).toBe(true);
    await expect(call('conflict_read', { id: 'nope', granularity: 'word' })).rejects.toMatchObject({ kind: 'not_found' });
  });

  it('keep mine moves the copy to recovery; take theirs keeps the id; merge writes the text', async () => {
    const { b, call, events } = await sample();
    const id = b.findId('Platform at Dusk')!;
    const drop = (source: 'syncthing' | 'dropbox' | 'onedrive', body: string) => {
      const c = b.conflictCopy(id, source, body);
      return b.dropConflict(c.path, c.text.replace('title: "Platform at Dusk"', 'title: "Platform at Night"'))!;
    };
    const a = drop('syncthing', 'Theirs.\n');
    const c = drop('dropbox', 'Dropbox.\n');
    const o = drop('onedrive', 'OneDrive.\n');
    const other = b.findId('Kai Returns')!;
    const { hash } = (await call('doc_read', { id: other })) as { hash: string };
    await call('doc_write', { id: other, body: 'Kai pulang.\n', baseHash: hash });
    const disk = b.disk();
    events.length = 0;

    const r1 = await call<ConflictResolved>('conflict_resolve', { id: a.id, resolution: { kind: 'mine' } });
    expect(r1.version).toBeNull();
    expect(r1.conflicts.map((x) => x.id)).toEqual([c.id, o.id]);
    const after1 = b.disk();
    expect(Object.keys(after1).filter((k) => k.includes(a.id))).toEqual([`.kalem/recovery/${a.id}`]);
    expect(after1[`.kalem/recovery/${a.id}`]).toBe(disk[`.kalem/conflicts/${a.id}`]);
    for (const k of Object.keys(after1).filter((k) => !k.startsWith('.kalem/'))) expect(after1[k]).toBe(disk[k]);

    const r2 = await call<ConflictResolved>('conflict_resolve', { id: c.id, resolution: { kind: 'theirs' } });
    expect(r2.version).toMatchObject({ kind: 'resolve' });
    expect(r2.changed).toEqual([{ id, hash: expect.any(String), counts: { words: 1, chars: 8 } }]);
    const read = (await call('doc_read', { id })) as { meta: { id: string; title: string }; body: string };
    expect(read).toMatchObject({ meta: { id, title: 'Platform at Night' }, body: 'Dropbox.\n' });

    const r3 = await call<ConflictResolved>('conflict_resolve', { id: o.id, resolution: { kind: 'merged', text: 'Both.\n' } });
    expect(r3.conflicts).toEqual([]);
    expect(((await call('doc_read', { id })) as { body: string }).body).toBe('Both.\n');
    expect(events.filter(([e]) => e === SYNC_CONFLICT)).toEqual([]);
    expect(events.filter(([e]) => e === EXTERNAL_CHANGE)).toEqual([]);
    const kinds = b.historyRaw().slice(-3).map((v) => `${v.kind}:${v.reason ?? ''}`);
    expect(kinds).toEqual(['checkpoint:before_resolve', 'resolve:', 'resolve:']);
  });

  it('merged YAML that does not parse is refused and nothing is written', async () => {
    const { b, call } = await sample();
    const disk = b.disk();
    const p = b.dropConflict('kalem.sync-conflict-20261022-101500-ABCDEFG.yaml', disk['kalem.yaml'])!;
    const before = b.disk();
    await expect(call('conflict_resolve', { id: p.id, resolution: { kind: 'merged', text: 'title: [unclosed\n' } })).rejects.toMatchObject({
      kind: 'invalid',
    });
    expect(b.disk()).toEqual(before);
    const ok = await call<ConflictResolved>('conflict_resolve', { id: p.id, resolution: { kind: 'merged', text: disk['kalem.yaml'].replace('Kapal Lentera', 'Kapal Baru') } });
    expect(ok.conflicts).toEqual([]);
    expect(b.disk()['kalem.yaml']).toContain('Kapal Baru');
  });

  it('our own doc_write conflict copies are listed with source Kalem and resolve the same way', async () => {
    const { b, call } = await sample();
    const id = b.findId('Cap Pos')!;
    const { hash } = (await call('doc_read', { id })) as { hash: string };
    b.conflictNext = true;
    const w = await call<WriteResult>('doc_write', { id, body: 'Mine now.\n', baseHash: hash });
    expect(w.kind).toBe('conflict');
    if (w.kind === 'conflict') await call('doc_write', { id, body: 'Mine now.\n', baseHash: w.theirs_hash });
    const list = await call<ConflictInfo[]>('conflicts_list');
    expect(list).toEqual([expect.objectContaining({ source: 'kalem', doc_id: id, kind: 'doc', title: 'Cap Pos' })]);
    const r = await call<ConflictResolved>('conflict_resolve', { id: list[0].id, resolution: { kind: 'theirs' } });
    expect(r.conflicts).toEqual([]);
    expect(((await call('doc_read', { id })) as { body: string }).body).toMatch(/edited on another device/);
    expect((await call<Version[]>('history_list', { id }))[0].kind).toBe('resolve');
  });

  it("our own copy of a doc that is gone since is still a doc: its id, no path, the copy's stem as title", async () => {
    const { b, call } = await sample();
    const id = b.findId('Cap Pos')!;
    const { hash } = (await call('doc_read', { id })) as { hash: string };
    b.conflictNext = true;
    await call('doc_write', { id, body: 'Mine now.\n', baseHash: hash });
    b.externalRemove(id);
    const [c] = await call<ConflictInfo[]>('conflicts_list');
    expect(c).toMatchObject({ source: 'kalem', kind: 'doc', doc_id: id, path: '' });
    expect(c.title).toBe(c.id.split('.')[0]);
  });

  it('outside a OneDrive folder, a OneDrive-looking name is not a conflict copy', async () => {
    const events: [string, unknown][] = [];
    const b = new MockBackend((e, p) => events.push([e, p]), { tzOffsetMin: 420 });
    await b.handle('project_open', { path: SAMPLE_ROOT });
    const copy = b.conflictCopy(b.findId('Platform at Dusk')!, 'onedrive');
    expect(b.dropConflict(copy.path, copy.text)).toBeNull();
    expect(events.filter(([e]) => e === SYNC_CONFLICT)).toEqual([]);
    expect(await b.handle('conflicts_list', {})).toEqual([]);
    const st = b.conflictCopy(b.findId('Cap Pos')!, 'syncthing');
    expect(b.dropConflict(st.path, st.text)).toMatchObject({ source: 'syncthing' });
  });

  it('a copy follows its scene through a rename, never the scene that took its old name', async () => {
    const { b, call } = await sample();
    const id = b.findId('Platform at Dusk')!;
    const copy = b.conflictCopy(id, 'syncthing', 'Theirs, from the laptop.\n');
    const info = b.dropConflict(copy.path, copy.text)!;
    const oldPath = info.path;
    await call('node_rename', { id, title: 'Platform at Night' });
    await call('node_rename_file', { id });
    const parent = (await call<{ manuscript: BinderNode }>('binder_tree')).manuscript;
    const folderOf = (n: BinderNode): BinderNode | undefined =>
      n.children.some((c) => c.id === id) ? n : n.children.map(folderOf).find(Boolean);
    const created = await call<{ id: string }>('node_create', { parent: folderOf(parent)!.id, kind: 'doc', title: 'Platform at Dusk', index: null, template: null });
    const [c] = await call<ConflictInfo[]>('conflicts_list');
    expect(c.doc_id).toBe(id);
    expect(c.path).not.toBe(oldPath);
    const r = await call<ConflictResolved>('conflict_resolve', { id: c.id, resolution: { kind: 'theirs' } });
    expect(r.changed.map((x) => x.id)).toEqual([id]);
    expect(((await call('doc_read', { id })) as { body: string }).body).toBe('Theirs, from the laptop.\n');
    expect(((await call('doc_read', { id: created.id })) as { body: string }).body).toBe('');
  });

  it('a _folder.yaml copy taken reorders the binder; a collections.yaml copy: bad YAML refused, theirs listed', async () => {
    const { b, call } = await sample();
    const disk = b.disk();
    const folder = Object.keys(disk).find((k) => k.endsWith('Chapter 1 The Last Ferry/_folder.yaml'))!;
    const reversed = disk[folder].replace(/order: \[(.*)\]/, (_, ids: string) => `order: [${ids.split(', ').reverse().join(', ')}]`);
    const f = b.dropConflict(folder.replace('_folder.yaml', '_folder.sync-conflict-20261022-101500.yaml'), reversed)!;
    const kids = async () => {
      const find = (n: BinderNode): BinderNode | undefined => (n.id === f.doc_id ? n : n.children.map(find).find(Boolean));
      return find((await call<{ manuscript: BinderNode }>('binder_tree')).manuscript)!.children.map((c) => c.id);
    };
    const before = await kids();
    const r = await call<ConflictResolved>('conflict_resolve', { id: f.id, resolution: { kind: 'theirs' } });
    expect(r.version).toMatchObject({ kind: 'resolve' });
    expect(await kids()).toEqual([...before].reverse());
    const c = b.dropConflict('collections.sync-conflict-20261022-101500.yaml', '- { id: picks, name: Laptop picks, kind: manual, items: [] }\n')!;
    expect(c).toMatchObject({ kind: 'collections', path: 'collections.yaml' });
    const unchanged = b.disk();
    await expect(call('conflict_resolve', { id: c.id, resolution: { kind: 'merged', text: '- { id: picks, name: [unclosed\n' } })).rejects.toMatchObject({
      kind: 'invalid',
    });
    expect(b.disk()).toEqual(unchanged);
    await call('conflict_resolve', { id: c.id, resolution: { kind: 'theirs' } });
    expect((await call<{ name: string }[]>('collections_list')).map((x) => x.name)).toEqual(['Laptop picks']);
  });
});

describe('guarded Sync conflict fixtures', () => {
  const cases = [
    ['sync-clash-visible', 'doc', 'other', 'clash'],
    ['sync-copy-first-local', 'doc', 'earlier_local', 'first_sync_local'],
    ['sync-copy-history-fallback', 'doc', 'earlier_local', 'history_fallback'],
    ['sync-conflict-internal', 'project', 'other', 'clash'],
    ['sync-folder-orders', 'folder', 'other', 'clash'],
    ['sync-folder-missing-child', 'folder', 'other', 'clash'],
    ['sync-folder-bad-order', 'folder', 'other', 'clash'],
  ] as const;

  it.each(cases)('%s returns its scoped row and provenance', async (conflict, kind, owner, cause) => {
    const events: [string, unknown][] = [];
    const b = new MockBackend((name, payload) => events.push([name, payload]), {
      capabilities: { sync: true }, sync: { conflict, conflictArrival: 'fresh' },
    });
    const opened = await b.handle('project_open', { path: SAMPLE_ROOT }) as import('../lib/ipc').ProjectSnapshot;
    const instance = opened.open!.instance;
    const list = await b.handle('conflicts_open', { instance }) as import('../lib/ipc').ConflictList;
    expect(list).toMatchObject({ instance, sequence: 1, conflicts: [{ kind, source: 'kalem-sync', owner, cause }] });
    expect(events.find(([name]) => name === 'kalem://conflict-arrival')?.[1]).toEqual({ list, fresh: list.conflicts });
    const { id } = list.conflicts[0];
    const compare = await b.handle('conflict_compare', { instance, id, granularity: 'word' }) as import('../lib/ipc').ConflictCompare;
    if (conflict === 'sync-folder-bad-order') {
      expect(compare.folder?.saved.kind).toBe('invalid');
      expect(await b.handle('conflict_choose', { instance, id, revision: compare.revision, resolution: { kind: 'theirs' } }))
        .toMatchObject({ kind: 'refused', reason: 'invalid' });
    }
    if (conflict === 'sync-folder-missing-child') {
      expect(compare.folder?.saved).toMatchObject({ kind: 'order', entries: expect.arrayContaining([
        { id: 'missing1', position: 2, title: null, status: 'missing' },
      ]) });
    }
  });

  it('reads a legacy sidecar with unknown provenance', async () => {
    const b = new MockBackend(undefined, { capabilities: { sync: true }, sync: { conflict: 'legacy-sidecar' } });
    await b.handle('project_open', { path: SAMPLE_ROOT });
    const rows = await b.handle('conflicts_list', {}) as ConflictInfo[];
    expect(rows).toHaveLength(1);
    const { id } = rows[0];
    const sidecar = JSON.parse(b.disk()[`.kalem/conflicts/${id}.json`]);
    expect(Object.keys(sidecar).sort()).toEqual(['found_at', 'id', 'path', 'source']);
    expect(JSON.parse(JSON.stringify(rows[0]))).not.toHaveProperty('owner');
    expect(JSON.parse(JSON.stringify(rows[0]))).not.toHaveProperty('cause');
  });

  it('checks scope and refreshes the revision after a changed side', async () => {
    const b = new MockBackend(undefined, { capabilities: { sync: true }, sync: { conflict: 'sync-copy-first-local' } });
    const open = async () => (await b.handle('project_open', { path: SAMPLE_ROOT }) as import('../lib/ipc').ProjectSnapshot).open!.instance;
    const instance = await open();
    const list = await b.handle('conflicts_open', { instance }) as import('../lib/ipc').ConflictList;
    const { id, doc_id } = list.conflicts[0];
    const compare = await b.handle('conflict_compare', { instance, id, granularity: 'word' }) as import('../lib/ipc').ConflictCompare;
    const request = { instance, id, revision: compare.revision, resolution: { kind: 'theirs' } };
    const section = await b.handle('doc_read', { id: doc_id }) as { hash: string };
    await b.handle('doc_write', { id: doc_id, body: 'More words', baseHash: section.hash });
    expect(await b.handle('conflict_choose', request)).toMatchObject({ kind: 'refused', reason: 'stale' });
    const next = await open();
    expect(next).not.toBe(instance);
    expect(await b.handle('conflict_choose', request)).toMatchObject({ kind: 'refused', reason: 'wrong_open' });
    expect(await b.handle('conflicts_open', { instance: next })).toMatchObject({ conflicts: [{ id }] });
  });

  it('replies for the current open and current body when cleanup is retried', async () => {
    const { b, call } = await sample();
    const docId = b.findId('Platform at Dusk')!;
    const copy = b.conflictCopy(docId, 'syncthing', 'Saved body.\n');
    const { id } = b.dropConflict(copy.path, copy.text)!;
    const first = b.openContext!.instance;
    const select = async (instance: string) => {
      const { revision } = await call<import('../lib/ipc').ConflictCompare>('conflict_compare', { instance, id, granularity: 'word' });
      return call<import('../lib/ipc').ConflictOutcome>('conflict_choose', { instance, id, revision, resolution: { kind: 'theirs' } });
    };
    b.writeFault = { at: 2, kind: 'busy' };
    const pending = await select(first);
    expect(pending).toMatchObject({ kind: 'cleanup_pending', result: { instance: first, wrote_target: true, conflicts: [{ id }] } });
    const saved = await call<{ body: string; hash: string }>('doc_read', { id: docId });
    expect(saved.body).toBe('Saved body.\n');

    await call('project_open', { path: SAMPLE_ROOT });
    const instance = b.openContext!.instance;
    expect(instance).not.toBe(first);
    await call('doc_write', { id: docId, body: 'New words after reopening.', baseHash: saved.hash });
    const latest = await call<{ body: string; hash: string }>('doc_read', { id: docId });
    expect(await select(instance)).toMatchObject({
      kind: 'applied',
      result: { instance, conflicts: [], wrote_target: true, changed: [{ id: docId, hash: latest.hash }] },
    });
    expect(await call('doc_read', { id: docId })).toMatchObject({ body: latest.body, hash: latest.hash });
  });
});
