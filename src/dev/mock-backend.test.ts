import { describe, expect, it } from 'vitest';

import type { BinderNode } from '../lib/ipc/types/BinderNode';
import type { BinderTree } from '../lib/ipc/types/BinderTree';
import type { Collection } from '../lib/ipc/types/Collection';
import type { CollectionSaved } from '../lib/ipc/types/CollectionSaved';
import type { CreatedNode } from '../lib/ipc/types/CreatedNode';
import type { DocRead } from '../lib/ipc/types/DocRead';
import type { ProjectSnapshot } from '../lib/ipc/types/ProjectSnapshot';
import type { WriteResult } from '../lib/ipc/types/WriteResult';
import { COMMANDS } from '../lib/ipc/types/commands';
import { COLLECTIONS_CHANGED, EXTERNAL_CHANGE, MENTIONS_UPDATED, PROJECT_RELOADED } from '../lib/ipc/types/events';
import type { ProjectInfo } from '../lib/ipc/types/ProjectInfo';
import type { SessionStatus } from '../lib/ipc/types/SessionStatus';
import fixture from '../../src-tauri/tests/fixtures/contract/collections.json';
import counts from '../../src-tauri/tests/fixtures/contract/counts.json';
import stems from '../../src-tauri/tests/fixtures/contract/stems.json';
import {
  BOARD_CHAPTERS,
  BOARD_PART,
  BOARD_SCENES,
  CONTRACT_ROOT,
  LANTERNS_BODY,
  MOCK_SYSTEM_FONTS,
  MockBackend,
  RESERVED_FIELDS,
  PERF_DOC_TITLE,
  SAMPLE_ROOT,
  SERIES_BIG_CHAPTER,
  SERIES_BIG_SCENES,
  SERIES_CHAPTERS,
  SERIES_PART,
  SERIES_SCENES,
  SERIES_TOTAL,
  seriesChapter,
  seriesScene,
  SAMPLE_TODAY,
  STATS_CSV,
  STATS_HEADER,
  countBody,
  hashBody,
  isoLocal,
  longBody,
  stemFromTitle,
  type SeedName,
} from './mock-backend';

const TZ = 7 * 60;

function setup(seed: SeedName = 'sample') {
  const events: [string, unknown][] = [];
  const b = new MockBackend((e, p) => events.push([e, p]), { seed, tzOffsetMin: TZ }, { contract: fixture });
  const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
  return { b, call, events };
}

async function opened(seed: 'sample' | 'perf' = 'sample') {
  const s = setup(seed);
  const snap = await s.call<ProjectSnapshot>('project_open', { path: SAMPLE_ROOT });
  return { ...s, snap };
}

const titles = (n: BinderNode): string[] => n.children.map((c) => c.title);
const find = (n: BinderNode, title: string): BinderNode | undefined =>
  n.title === title ? n : n.children.map((c) => find(c, title)).find(Boolean);

describe('mock backend: project', () => {
  it('handles every command in COMMANDS', async () => {
    const { b } = setup();
    for (const cmd of COMMANDS) {
      const e = await b.handle(cmd, {}).catch((x: unknown) => x);
      expect(String((e as { message?: string })?.message ?? e)).not.toMatch(/not found$/);
    }
  });

  it('rejects unknown commands like Tauri does', async () => {
    const { b } = setup();
    await expect(b.handle('nope', {})).rejects.toBe('command nope not found');
  });

  it('opens the EN+ID sample with a stable tree', async () => {
    const { snap } = await opened();
    expect(snap.project.root).toBe(SAMPLE_ROOT);
    expect(titles(snap.tree.manuscript)).toEqual(['Part One: Low Tide', 'Part Two: Undertow']);
    const ch1 = find(snap.tree.manuscript, 'Chapter 1: The Last Ferry')!;
    expect(titles(ch1)).toEqual(['Platform at Dusk', 'Toko Alat Tulis Kisaragi', 'Lanterns on the Water']);
    expect(ch1.children[1].path).toBe('manuscript/Part One Low Tide/Chapter 1 The Last Ferry/Toko Alat Tulis Kisaragi.md');
    expect(snap.tree.trash.map((t) => t.title)).toEqual(['Old Opening']);
    expect(snap.tree.trash[0].path).toBe('trash/Old Opening.md');
    expect(snap.tree.trash[0].trashed_from).toBe(snap.tree.manuscript.id);
  });

  it('is deterministic across instances (stable ids for screenshots)', async () => {
    const a = (await opened()).snap;
    const b = (await opened()).snap;
    expect(a).toEqual(b);
  });

  it('fails with no_project before opening and not_a_project for unknown folders', async () => {
    const { call } = setup();
    await expect(call('binder_tree')).rejects.toMatchObject({ kind: 'no_project' });
    await expect(call('project_open', { path: '/nowhere' })).rejects.toMatchObject({ kind: 'not_a_project' });
  });

  it('creates a project, opens it and lists it first in recents', async () => {
    const { call } = setup('empty');
    expect(await call('recent_projects')).toEqual([]);
    const snap = await call<ProjectSnapshot>('project_create', { path: '/p/Baru', title: 'Novel Baru' });
    expect(snap.tree.manuscript.children).toEqual([]);
    expect(snap.tree.trash).toEqual([]);
    expect(await call('recent_projects')).toMatchObject([{ path: '/p/Baru', title: 'Novel Baru' }]);
    await expect(call('project_create', { path: '/p/Baru', title: 'x' })).rejects.toMatchObject({
      kind: 'already_exists',
    });
    await expect(call('project_create', { path: '/p/x', title: '  ' })).rejects.toMatchObject({ kind: 'invalid' });
  });

  it('project_close makes later commands fail with no_project', async () => {
    const { call } = await opened();
    await call('project_close');
    await expect(call('binder_tree')).rejects.toMatchObject({ kind: 'no_project' });
  });
});

describe('mock backend: binder', () => {
  it('creates scenes with unique, Windows-safe filenames', async () => {
    const { call, snap } = await opened();
    const ch2 = find(snap.tree.manuscript, 'Bab 2: Surat Garam')!;
    const a = await call<CreatedNode>('node_create', { parent: ch2.id, kind: 'doc', title: 'Cap Pos', index: 0 });
    const n = find(a.tree.manuscript, 'Bab 2: Surat Garam')!;
    expect(n.children[0].id).toBe(a.id);
    expect(n.children[0].path.endsWith('/Cap Pos-2.md')).toBe(true);
    await expect(call('node_create', { parent: a.id, kind: 'doc', title: 'x' })).rejects.toMatchObject({
      kind: 'invalid',
    });
  });

  it('reorders within a folder and moves across folders', async () => {
    const { call, snap, b } = await opened();
    const ch1 = find(snap.tree.manuscript, 'Chapter 1: The Last Ferry')!;
    const [first, second] = ch1.children;
    let tree = await call<BinderTree>('node_move', { id: first.id, parent: ch1.id, index: 1 });
    expect(find(tree.manuscript, ch1.title)!.children.map((c) => c.id).slice(0, 2)).toEqual([second.id, first.id]);
    const ch2 = find(snap.tree.manuscript, 'Bab 2: Surat Garam')!;
    tree = await call<BinderTree>('node_move', { id: first.id, parent: ch2.id, index: 99 });
    expect(find(tree.manuscript, ch2.title)!.children.at(-1)!.id).toBe(first.id);
    expect(Object.keys(b.disk()).some((p) => p.includes('Bab 2 Surat Garam/Platform at Dusk.md'))).toBe(true);
  });

  it('refuses to move a folder into itself or a descendant', async () => {
    const { call, snap } = await opened();
    const part = find(snap.tree.manuscript, 'Part One: Low Tide')!;
    const ch1 = find(part, 'Chapter 1: The Last Ferry')!;
    await expect(call('node_move', { id: part.id, parent: ch1.id, index: 0 })).rejects.toMatchObject({
      kind: 'invalid',
    });
    await expect(call('node_move', { id: part.id, parent: part.id, index: 0 })).rejects.toMatchObject({
      kind: 'invalid',
    });
  });

  it('renames the title only; rename_file changes the path', async () => {
    const { call, snap } = await opened();
    const scene = find(snap.tree.manuscript, 'Cap Pos')!;
    let tree = await call<BinderTree>('node_rename', { id: scene.id, title: 'Perangko: Laut' });
    expect(find(tree.manuscript, 'Perangko: Laut')!.path).toBe(scene.path);
    tree = await call<BinderTree>('node_rename_file', { id: scene.id });
    expect(find(tree.manuscript, 'Perangko: Laut')!.path.endsWith('/Perangko Laut.md')).toBe(true);
    await expect(call('node_rename', { id: scene.id, title: '' })).rejects.toMatchObject({ kind: 'invalid' });
  });

  it('trashes and restores to the original folder', async () => {
    const { call, snap } = await opened();
    const ch1 = find(snap.tree.manuscript, 'Chapter 1: The Last Ferry')!;
    const scene = ch1.children[2];
    let tree = await call<BinderTree>('node_trash', { id: scene.id });
    expect(find(tree.manuscript, scene.title)).toBeUndefined();
    expect(tree.trash.at(-1)).toMatchObject({ id: scene.id, trashed_from: ch1.id });
    tree = await call<BinderTree>('node_restore', { id: scene.id });
    expect(find(tree.manuscript, ch1.title)!.children.at(-1)).toMatchObject({ id: scene.id, trashed_from: null });
    await expect(call('node_trash', { id: snap.tree.manuscript.id })).rejects.toMatchObject({ kind: 'invalid' });
    await expect(call('node_restore', { id: scene.id })).rejects.toMatchObject({ kind: 'invalid' });
    await expect(call('node_trash', { id: 'zzzzzzzz' })).rejects.toMatchObject({ kind: 'not_found' });
  });
});

describe('mock backend: docs', () => {
  it('reads, writes with base hash, and changes the file on disk', async () => {
    const { call, b } = await opened();
    const id = b.findId('Platform at Dusk')!;
    const doc = await call<DocRead>('doc_read', { id });
    expect(doc.hash).toBe(hashBody(doc.body));
    expect(doc.meta.meta).toMatchObject({ pov: 'Mara', location: 'Shiomi Harbour', tension: 3, plotlines: ['main'] });
    const before = Object.entries(b.disk()).find(([p]) => p.endsWith('Platform at Dusk.md'))![1];
    const res = await call<WriteResult>('doc_write', { id, body: doc.body + 'x', baseHash: doc.hash });
    expect(res).toMatchObject({ kind: 'written', hash: hashBody(doc.body + 'x') });
    const after = Object.entries(b.disk()).find(([p]) => p.endsWith('Platform at Dusk.md'))![1];
    expect(after).toBe(before + 'x');
    await expect(call('doc_read', { id: b.findId('Bab 2: Surat Garam') })).rejects.toMatchObject({ kind: 'invalid' });
  });

  it('returns busy N times, then writes', async () => {
    const { call, b } = await opened();
    const id = b.findId('Cap Pos')!;
    const { hash } = await call<DocRead>('doc_read', { id });
    b.busyWrites = 2;
    expect(await call('doc_write', { id, body: 'a', baseHash: hash })).toEqual({ kind: 'busy' });
    expect(await call('doc_write', { id, body: 'a', baseHash: hash })).toEqual({ kind: 'busy' });
    expect(await call('doc_write', { id, body: 'a', baseHash: hash })).toMatchObject({ kind: 'written' });
  });

  it('returns conflict, saves theirs, and "keep mine" succeeds with theirs_hash', async () => {
    const { call, b } = await opened();
    const id = b.findId('Cap Pos')!;
    const { hash } = await call<DocRead>('doc_read', { id });
    b.conflictNext = true;
    const res = await call<WriteResult>('doc_write', { id, body: 'mine', baseHash: hash });
    if (res.kind !== 'conflict') throw new Error('expected conflict');
    expect(res.saved_to).toMatch(/^\.kalem\/conflicts\/[^/]+\.[a-z0-9]{8}\.\d+\.theirs\.md$/);
    expect(b.disk()[res.saved_to]).toContain('(edited on another device)');
    expect(await call('doc_write', { id, body: 'mine', baseHash: res.theirs_hash })).toMatchObject({
      kind: 'written',
    });
  });

  it('applies MetaPatch semantics (missing = keep, null = clear) without changing the hash', async () => {
    const { call, b } = await opened();
    const id = b.findId('Platform at Dusk')!;
    const { hash } = await call<DocRead>('doc_read', { id });
    const meta = await call<{ status: string | null; synopsis: string | null; meta: object }>('doc_set_meta', {
      id,
      patch: { status: null, keywords: ['malam'], meta: { pov: null, story_date: '14 Aug 1989' } },
    });
    expect(meta).toMatchObject({ status: null, synopsis: expect.stringContaining('Mara') });
    expect(meta.meta).toEqual({
      location: 'Shiomi Harbour',
      story_date: '14 Aug 1989',
      story_sort: '1989-08-14T18',
      plotlines: ['main'],
      mood: 'Sendu',
      tension: 3,
      revised_on: '2026-10-20',
    });
    expect((await call<DocRead>('doc_read', { id })).hash).toBe(hash);
  });

  it('like Rust: a body equal to the disk is written even with a stale baseHash', async () => {
    const { call, b } = await opened();
    const id = b.findId('Cap Pos')!;
    const { body } = await call<DocRead>('doc_read', { id });
    expect(await call('doc_write', { id, body, baseHash: 'stale' })).toMatchObject({ kind: 'written', hash: hashBody(body) });
  });

  it('a locked file fails doc_read with busy', async () => {
    const { call, b } = await opened();
    const id = b.findId('Cap Pos')!;
    b.busyReads = 1;
    await expect(call('doc_read', { id })).rejects.toMatchObject({ kind: 'busy' });
    await expect(call('doc_read', { id })).resolves.toBeTruthy();
  });

  it('recovery_save writes under .kalem/recovery with a safe name', async () => {
    const { call, b } = await opened();
    const path = await call<string>('recovery_save', { id: 'x/../evil', title: 'Bab 1: Pulang?', body: 'Unsaved.' });
    expect(path).toMatch(/^\.kalem\/recovery\/Bab 1 Pulang\.xevil\.\d+\.md$/);
    expect(b.disk()[path]).toBe('Unsaved.');
    expect(await call<string>('recovery_save', { id: 'x', title: 'T', body: '2' })).not.toBe(path);
  });

  it('injected failures reject once with the given kind', async () => {
    const { call, b } = await opened();
    b.failures.push({ cmd: 'binder_tree', error: { kind: 'io', message: 'disk on fire' } });
    await expect(call('binder_tree')).rejects.toEqual({ kind: 'io', message: 'disk on fire' });
    await expect(call('binder_tree')).resolves.toBeTruthy();
    expect(b.calls.map((c) => c.ok)).toEqual([true, false, true]);
  });
});

describe('mock backend: external changes', () => {
  it('emits ExternalChange and ProjectReloaded payloads', async () => {
    const { b, events } = await opened();
    const id = b.findId('Cap Pos')!;
    b.externalEdit(id, 'baru');
    b.externalAdd(b.rootId, 'From phone');
    b.externalRemove(id);
    b.externalProjectChange({ statuses: [{ id: 'todo', name: null, color: 'nezumi' }] });
    const other = b.findId('Platform at Dusk')!;
    const { body } = (await b.handle('doc_read', { id: other })) as DocRead;
    b.externalMetaEdit(other, { title: 'Renamed elsewhere' });
    expect(events.filter(([e]) => e === MENTIONS_UPDATED)).toEqual([[MENTIONS_UPDATED, { entries: ['brasslnt', 'kaiasano'] }]]);
    expect(events.filter(([e]) => e !== MENTIONS_UPDATED)).toEqual([
      [EXTERNAL_CHANGE, { kind: 'doc_modified', id, hash: hashBody('baru') }],
      [EXTERNAL_CHANGE, { kind: 'tree_changed' }],
      [EXTERNAL_CHANGE, { kind: 'tree_changed' }],
      [EXTERNAL_CHANGE, { kind: 'doc_removed', id }],
      [EXTERNAL_CHANGE, { kind: 'tree_changed' }],
      [PROJECT_RELOADED, expect.objectContaining({ project: expect.objectContaining({ statuses: [{ id: 'todo', name: null, color: 'nezumi' }] }) })],
      [EXTERNAL_CHANGE, { kind: 'doc_modified', id: other, hash: hashBody(body) }],
      [EXTERNAL_CHANGE, { kind: 'tree_changed' }],
    ]);
  });
});

describe('mock backend: seeds and helpers', () => {
  it('perf seed adds a ~60 KB scene', async () => {
    const { call, b } = await opened('perf');
    const doc = await call<DocRead>('doc_read', { id: b.findId(PERF_DOC_TITLE)! });
    const bytes = new TextEncoder().encode(doc.body).length;
    expect(bytes).toBeGreaterThanOrEqual(60_000);
    expect(bytes).toBeLessThan(62_000);
  });

  it('longBody mixes English and Indonesian', () => {
    const body = longBody(2000);
    expect(body).toContain('lanterns');
    expect(body).toContain('surat');
  });

  it('stemFromTitle strips forbidden characters, normalises to NFC and caps length', () => {
    expect(stemFromTitle('Bab 2: Surat/Garam?')).toBe('Bab 2 SuratGaram');
    expect(stemFromTitle('Café ')).toBe('Café');
    expect([...stemFromTitle('x'.repeat(100))]).toHaveLength(80);
  });

  it('stemFromTitle matches Rust on the shared contract table', () => {
    for (const [title, stem] of stems.cases) expect(stemFromTitle(title), JSON.stringify(title)).toBe(stem);
  });
});

const sum = (n: BinderNode): { words: number; chars: number } =>
  n.kind === 'doc'
    ? n.counts
    : n.children.map(sum).reduce((a, c) => ({ words: a.words + c.words, chars: a.chars + c.chars }), { words: 0, chars: 0 });

const fileOf = (b: MockBackend, suffix: string) => Object.entries(b.disk()).find(([p]) => p.endsWith(suffix))![1];
const csvRows = (b: MockBackend) => (b.disk()[STATS_CSV] ?? '').split('\n').slice(1).filter(Boolean);
const MIN = 60_000;

describe('mock backend: counting (shared contract table)', () => {
  it('matches every case of counts.json in words and chars', () => {
    for (const c of counts.cases) expect(countBody(c.body), c.name).toEqual({ words: c.words, chars: c.chars });
  });

  it('counts the live-styling showcase scene without its markup', () => {
    const c = countBody(LANTERNS_BODY);
    expect(c.words).toBe(73);
    expect(countBody(LANTERNS_BODY.replace('**seven**', 'seven').replace('## ', ''))).toEqual(c);
  });

  it('hashBody matches exact 64-bit FNV-1a over UTF-8 bytes', () => {
    const refFnv1a = (body: string) => {
      let h = 0xcbf29ce484222325n;
      for (const b of new TextEncoder().encode(body)) {
        h ^= BigInt(b);
        h = (h * 0x100000001b3n) & 0xffffffffffffffffn;
      }
      return h.toString(16).padStart(16, '0');
    };
    for (const sample of ['', 'a', 'hello world', 'café ☕ 日本語 🌊', LANTERNS_BODY, 'x'.repeat(10_000)]) {
      expect(hashBody(sample)).toBe(refFnv1a(sample));
    }
  });
});

describe('mock backend: BinderNode.counts', () => {
  it('docs count their body, folders sum their docs, the trash stays out', async () => {
    const { snap } = await opened();
    const m = snap.tree.manuscript;
    const platform = find(m, 'Platform at Dusk')!;
    expect(platform.counts).toEqual(countBody((await opened()).b.projects.get(SAMPLE_ROOT)!.nodes.get(platform.id)!.body));
    expect(platform.counts.words).toBeGreaterThan(50);
    expect(find(m, 'Kai Returns')!.counts).toEqual({ words: 0, chars: 0 });
    for (const title of ['Chapter 1: The Last Ferry', 'Bab 2: Surat Garam', 'Part One: Low Tide']) {
      const f = find(m, title)!;
      expect(f.counts, title).toEqual(sum(f));
    }
    expect(m.counts).toEqual(sum(m));
    expect(snap.tree.trash[0].counts.words).toBe(7);
  });

  it('stays right after create, write, move, trash, restore and an external edit', async () => {
    const { call, b, snap } = await opened();
    const ch2 = find(snap.tree.manuscript, 'Bab 2: Surat Garam')!;
    const created = await call<CreatedNode>('node_create', { parent: ch2.id, kind: 'doc', title: 'Baru' });
    expect(find(created.tree.manuscript, 'Baru')!.counts).toEqual({ words: 0, chars: 0 });
    const { hash } = await call<DocRead>('doc_read', { id: created.id });
    const w = await call<WriteResult>('doc_write', { id: created.id, body: 'Satu dua **tiga**.\n', baseHash: hash });
    expect(w).toMatchObject({ kind: 'written', counts: { words: 3, chars: 12 } });
    let tree = await call<BinderTree>('binder_tree');
    expect(find(tree.manuscript, 'Bab 2: Surat Garam')!.counts.words).toBe(ch2.counts.words + 3);
    expect(tree.manuscript.counts.words).toBe(snap.tree.manuscript.counts.words + 3);

    const ch1 = find(snap.tree.manuscript, 'Chapter 1: The Last Ferry')!;
    tree = await call<BinderTree>('node_move', { id: created.id, parent: ch1.id, index: 0 });
    expect(find(tree.manuscript, ch1.title)!.counts.words).toBe(ch1.counts.words + 3);
    expect(find(tree.manuscript, ch2.title)!.counts).toEqual(ch2.counts);

    tree = await call<BinderTree>('node_trash', { id: created.id });
    expect(tree.manuscript.counts).toEqual(snap.tree.manuscript.counts);
    tree = await call<BinderTree>('node_restore', { id: created.id });
    expect(tree.manuscript.counts.words).toBe(snap.tree.manuscript.counts.words + 3);

    b.externalEdit(created.id, 'Satu dua tiga empat lima.\n');
    tree = await call<BinderTree>('binder_tree');
    expect(find(tree.manuscript, 'Baru')!.counts).toEqual({ words: 5, chars: 21 });
    for (const n of [tree.manuscript, ...tree.manuscript.children]) expect(n.counts).toEqual(sum(n));
  });

  it('written.counts are the counts of the body now on disk (also for an unchanged body)', async () => {
    const { call, b } = await opened();
    const id = b.findId('Cap Pos')!;
    const { body, hash } = await call<DocRead>('doc_read', { id });
    expect(await call('doc_write', { id, body, baseHash: 'stale' })).toMatchObject({ counts: countBody(body) });
    const res = await call<WriteResult>('doc_write', { id, body: body + 'Akhir.\n', baseHash: hash });
    expect(res).toMatchObject({ kind: 'written', counts: countBody(body + 'Akhir.\n') });
  });
});

describe('mock backend: stats CSV and session_status', () => {
  async function writing() {
    const s = await opened();
    const id = s.b.findId('Kai Returns')!;
    let hash = (await s.call<DocRead>('doc_read', { id })).hash;
    const write = async (body: string) => {
      const r = await s.call<WriteResult>('doc_write', { id, body, baseHash: hash });
      if (r.kind === 'written') hash = r.hash;
      return r;
    };
    return { ...s, id, write };
  }

  it('the sample seeds this device\'s CSV: header, a row yesterday, rows earlier today', async () => {
    const { b, call } = await opened();
    const csv = b.disk()[STATS_CSV];
    expect(csv.split('\n')[0]).toBe(STATS_HEADER);
    expect(csvRows(b)).toHaveLength(5);
    expect(csvRows(b)[0]).toMatch(/^2026-10-21T23:52:00\+07:00,\w{8},\d+,\d+$/);
    const st = await call<SessionStatus>('session_status', { mode: 'midnight' });
    expect(st).toEqual({
      project: (await call<BinderTree>('binder_tree')).manuscript.counts,
      session: SAMPLE_TODAY,
      mode: 'midnight',
      since: '2026-10-22T00:00:00+07:00',
    });
    expect(SAMPLE_TODAY.words).toBeLessThanOrEqual(st.project.words);
  });

  it('app_opened counts net writing since the project was opened, never below 0', async () => {
    const { call, write } = await writing();
    expect(await call('session_status', { mode: 'app_opened' })).toMatchObject({
      session: { words: 0, chars: 0 },
      since: '2026-10-22T21:14:00+07:00',
    });
    await write('One two three four.\n');
    expect((await call<SessionStatus>('session_status', { mode: 'app_opened' })).session).toEqual({ words: 4, chars: 16 });
    await write('');
    await write('');
    const st = await call<SessionStatus>('session_status', { mode: 'app_opened' });
    expect(st.session).toEqual({ words: 0, chars: 0 });
  });

  it('deleting older text clamps the session at 0', async () => {
    const { call, b } = await opened();
    const id = b.findId('Platform at Dusk')!;
    const { hash } = await call<DocRead>('doc_read', { id });
    await call('doc_write', { id, body: 'Short.\n', baseHash: hash });
    expect((await call<SessionStatus>('session_status', { mode: 'app_opened' })).session).toEqual({ words: 0, chars: 0 });
    const today = (await call<SessionStatus>('session_status', { mode: 'midnight' })).session;
    expect(today.words).toBeLessThan(SAMPLE_TODAY.words);
    expect(today.words).toBeGreaterThanOrEqual(0);
  });

  it('one row per doc per minute with net deltas; flushed on a minute change and on close', async () => {
    const { b, call, id, write } = await writing();
    await write('Halo.\n');
    await write('Halo dunia.\n');
    expect(csvRows(b)).toHaveLength(5);
    b.advanceClock(MIN);
    await write('Halo dunia lagi.\n');
    expect(csvRows(b).slice(5)).toEqual([`2026-10-22T21:14:00+07:00,${id},10,2`]);
    await call('project_close');
    expect(csvRows(b).slice(5)).toEqual([`2026-10-22T21:14:00+07:00,${id},10,2`, `2026-10-22T21:15:00+07:00,${id},4,1`]);
  });

  it('a torn last line gets its newline and an empty file its header before new rows (Rust parity)', async () => {
    for (const [old, fixed] of [
      ['', `${STATS_HEADER}\n`],
      [`${STATS_HEADER}\n2026-10-22T20:00:00+07:00,a,1`, `${STATS_HEADER}\n2026-10-22T20:00:00+07:00,a,1\n`],
    ]) {
      const { b, call, id, write } = await writing();
      b.projects.get(SAMPLE_ROOT)!.statsCsv = old;
      await write('Satu dua.\n');
      await call('project_close');
      expect(b.disk()[STATS_CSV]).toBe(`${fixed}2026-10-22T21:14:00+07:00,${id},8,2\n`);
      await call('project_open', { path: SAMPLE_ROOT });
      expect((await call<SessionStatus>('session_status', { mode: 'midnight' })).session).toEqual({ words: 2, chars: 8 });
    }
  });

  it('zero net deltas, external edits, trash and restore write no rows', async () => {
    const { b, call, id, write, snap } = await writing();
    await write('Ada.\n');
    await write('');
    b.externalEdit(id, 'Ditulis di ponsel, bukan di sini.\n');
    await call('node_trash', { id: b.findId('Cap Pos') });
    await call('node_restore', { id: b.findId('Cap Pos') });
    await call('project_open', { path: snap.project.root });
    expect(csvRows(b)).toHaveLength(5);
  });

  it('flushes on a project switch and starts a new app_opened session', async () => {
    const { b, call, id, write } = await writing();
    await write('Satu dua.\n');
    await call('project_create', { path: '/p/Lain', title: 'Lain' });
    expect((await call<SessionStatus>('session_status', { mode: 'app_opened' })).session).toEqual({ words: 0, chars: 0 });
    await call('project_open', { path: SAMPLE_ROOT });
    expect(csvRows(b).at(-1)).toBe(`2026-10-22T21:14:00+07:00,${id},8,2`);
  });

  it('midnight mode: rows since local midnight plus pending; crossing midnight starts over', async () => {
    const { b, call, write } = await writing();
    await write('Satu dua tiga.\n');
    expect((await call<SessionStatus>('session_status', { mode: 'midnight' })).session.words).toBe(SAMPLE_TODAY.words + 3);
    b.advanceClock(3 * 60 * MIN);
    let st = await call<SessionStatus>('session_status', { mode: 'midnight' });
    expect(st).toMatchObject({ session: { words: 0, chars: 0 }, since: '2026-10-23T00:00:00+07:00' });
    await write('Satu dua tiga empat.\n');
    st = await call<SessionStatus>('session_status', { mode: 'midnight' });
    expect(st.session).toEqual({ words: 1, chars: 5 });
    expect(csvRows(b).at(-1)).toMatch(/^2026-10-22T21:14:00\+07:00,/);
    expect((await call<SessionStatus>('session_status', { mode: 'app_opened' })).session.words).toBe(4);
  });

  it('isoLocal formats the local offset like chrono (+07:00, -03:30, +00:00)', () => {
    const t = Date.UTC(2026, 9, 22, 14, 14);
    expect(isoLocal(t, 420)).toBe('2026-10-22T21:14:00+07:00');
    expect(isoLocal(t, -210)).toBe('2026-10-22T10:44:00-03:30');
    expect(isoLocal(t, 0)).toBe('2026-10-22T14:14:00+00:00');
  });
});

describe('mock backend: targets_set and kalem.yaml', () => {
  it('a new project writes the same kalem.yaml as Rust (golden, title aside)', async () => {
    const { call, b } = setup('empty');
    const snap = await call<ProjectSnapshot>('project_create', { path: '/p/Baru', title: 'Novel Baru' });
    expect(b.disk()['kalem.yaml']).toBe(
      `format: 1\nid: ${snap.project.id}\ntitle: "Novel Baru"\nlang: en\n` +
        'targets: {project: null, session: null, unit: words}\n' +
        'labels: [scene, chapter, interlude]\nstatuses: [todo, draft, revised, done]\n',
    );
    expect(snap.project.statuses.map((s) => s.color)).toEqual(['nezumi', 'ai', 'fuji', 'koke']);
  });

  it('rewrites only the targets line and returns ProjectInfo', async () => {
    const { call, b } = await opened();
    const before = b.disk()['kalem.yaml'].split('\n');
    const info = await call<ProjectInfo>('targets_set', { targets: { project: 50000, session: null, unit: 'chars' } });
    expect(info).toMatchObject({ root: SAMPLE_ROOT, targets: { project: 50000, session: null, unit: 'chars' } });
    const after = b.disk()['kalem.yaml'].split('\n');
    expect(after.filter((l, i) => l !== before[i])).toEqual(['targets: {project: 50000, session: null, unit: chars}']);
    expect((await call<ProjectSnapshot>('project_open', { path: SAMPLE_ROOT })).project.targets.unit).toBe('chars');
  });

  it('rejects 0 with invalid and malformed values like a Tauri arg error', async () => {
    const { call } = await opened();
    await expect(call('targets_set', { targets: { project: 0, session: 1000, unit: 'words' } })).rejects.toMatchObject({ kind: 'invalid' });
    await expect(call('targets_set', { targets: { project: 10, session: 0, unit: 'words' } })).rejects.toMatchObject({ kind: 'invalid' });
    await expect(call('targets_set', { targets: { project: -5, session: null, unit: 'words' } })).rejects.toMatch(/invalid args/);
    await expect(call('targets_set', { targets: { project: 1.5, session: null, unit: 'words' } })).rejects.toMatch(/invalid args/);
    await expect(call('targets_set', { targets: { project: 5, session: null, unit: 'pages' } })).rejects.toMatch(/invalid args/);
    await expect(call('session_status', { mode: 'week' })).rejects.toMatch(/invalid args/);
  });

  it('the sample lists a named, coloured label in the {id, name, color} form', async () => {
    const { b, snap } = await opened();
    expect(snap.project.labels.at(-1)).toEqual({ id: 'flashback', name: 'Flashback', color: 'fuji' });
    expect(b.disk()['kalem.yaml']).toContain('labels: [scene, chapter, interlude, {id: flashback, name: Flashback, color: fuji}]');
  });
});

describe('mock backend: status and label on disk', () => {
  it('doc_set_meta changes only the status / label line; null removes the key', async () => {
    const { call, b } = await opened();
    const id = b.findId('Kai Returns')!;
    const before = fileOf(b, '/Kai Returns.md');
    const { hash } = await call<DocRead>('doc_read', { id });
    await call('doc_set_meta', { id, patch: { status: 'draft' } });
    const draft = fileOf(b, '/Kai Returns.md');
    expect(draft).toBe(before.replace('status: todo', 'status: draft'));
    await call('doc_set_meta', { id, patch: { label: 'interlude' } });
    expect(fileOf(b, '/Kai Returns.md')).toBe(draft.replace('status: draft', 'label: interlude\nstatus: draft'));
    await call('doc_set_meta', { id, patch: { status: null, label: null } });
    const cleared = fileOf(b, '/Kai Returns.md');
    expect(cleared).not.toMatch(/status:|label:/);
    expect(cleared.split('\n').filter((l) => !before.split('\n').includes(l))).toEqual([]);
    expect((await call<DocRead>('doc_read', { id })).hash).toBe(hash);
  });

  it('frontmatter keys follow Rust Front order; folders carry their label', async () => {
    const { b, call } = await opened();
    const id = b.findId('Toko Alat Tulis Kisaragi')!;
    await call('doc_set_meta', { id, patch: { keywords: ['hujan', 'peron'], target: 1200 } });
    const fm = fileOf(b, '/Toko Alat Tulis Kisaragi.md').split('---\n')[1];
    expect(fm.split('\n').map((l) => l.split(':')[0]).filter((k) => k && !k.startsWith(' '))).toEqual([
      'id', 'title', 'status', 'synopsis', 'keywords', 'target', 'meta',
    ]);
    expect(fm).toContain('keywords: [hujan, peron]\ntarget: 1200\nmeta:\n  location: "Toko Kisaragi"\n  mood: "Tenang"\n  pov: "Mara"\n');
    expect(fileOf(b, 'Chapter 1 The Last Ferry/_folder.yaml')).toMatch(/^id: \w{8}\ntitle: "Chapter 1: The Last Ferry"\nlabel: chapter\norder: \[/);
  });

  it('the sample has all four statuses and labels on scenes', async () => {
    const { snap } = await opened();
    const docs: BinderNode[] = [];
    const walk = (n: BinderNode) => (n.kind === 'doc' ? docs.push(n) : n.children.forEach(walk));
    walk(snap.tree.manuscript);
    expect(new Set(docs.map((d) => d.status))).toEqual(new Set(['todo', 'draft', 'revised', 'done']));
    expect(docs.map((d) => d.label).filter(Boolean)).toEqual(['interlude', 'flashback']);
  });
});

describe('mock backend: dump and restore (page reloads)', () => {
  it('round-trips the whole state, including pending stats', async () => {
    const { call, b } = await opened();
    const id = b.findId('Cap Pos')!;
    const { hash } = await call<DocRead>('doc_read', { id });
    await call('doc_write', { id, body: 'Baru.\n', baseHash: hash });
    await call('targets_set', { targets: { project: 3000, session: 500, unit: 'words' } });
    const c = new MockBackend(() => {}, { tzOffsetMin: TZ });
    expect(c.restore(JSON.parse(JSON.stringify(b.dump())), { tzOffsetMin: TZ })).toBe(true);
    expect(c.disk()).toEqual(b.disk());
    expect(await c.handle('binder_tree')).toEqual(await call('binder_tree'));
    expect(await c.handle('session_status', { mode: 'midnight' })).toEqual(await call('session_status', { mode: 'midnight' }));
    expect(c.restore(b.dump(), { seed: 'perf' })).toBe(false);
  });
});

describe('mock backend: stats flush order (Rust Session::record parity)', () => {
  it('any written change in a later minute flushes every older bucket, sorted by minute then doc id', async () => {
    const { call, b } = await opened();
    const ids = ['Kai Returns', 'Cap Pos'].map((t) => b.findId(t)!).sort();
    const hashes = new Map<string, string>();
    for (const id of ids) hashes.set(id, (await call<DocRead>('doc_read', { id })).hash);
    const write = async (id: string, body: string) => {
      const r = await call<WriteResult>('doc_write', { id, body, baseHash: hashes.get(id) });
      if (r.kind === 'written') hashes.set(id, r.hash);
    };
    await write(ids[1], 'Dua kata.\n');
    await write(ids[0], 'Satu.\n');
    b.advanceClock(MIN);
    await write(ids[0], 'Satu?\n');
    expect(csvRows(b).slice(5).map((r) => r.split(',')[1])).toEqual(ids);
  });
});

function diffLines(a: string, b: string): { removed: string[]; added: string[] } {
  const x = a.split('\n');
  const y = b.split('\n');
  const lcs = Array.from({ length: x.length + 1 }, () => new Array<number>(y.length + 1).fill(0));
  for (let i = x.length - 1; i >= 0; i--) {
    for (let j = y.length - 1; j >= 0; j--) lcs[i][j] = x[i] === y[j] ? lcs[i + 1][j + 1] + 1 : Math.max(lcs[i + 1][j], lcs[i][j + 1]);
  }
  const removed: string[] = [];
  const added: string[] = [];
  let i = 0;
  let j = 0;
  while (i < x.length || j < y.length) {
    if (i < x.length && j < y.length && x[i] === y[j]) (i++, j++);
    else if (j < y.length && (i === x.length || lcs[i][j + 1] >= lcs[i + 1][j])) added.push(y[j++]);
    else removed.push(x[i++]);
  }
  return { removed, added };
}

async function contract() {
  const s = setup('contract');
  const snap = await s.call<ProjectSnapshot>('project_open', { path: CONTRACT_ROOT });
  return { ...s, snap };
}

const allNodes = (t: BinderTree): BinderNode[] => {
  const out: BinderNode[] = [];
  const walk = (n: BinderNode) => (out.push(n), n.children.forEach(walk));
  walk(t.manuscript);
  t.trash.forEach(walk);
  return out;
};

describe('mock backend: collections.json contract table (Rust core/tests/collections.rs runs the same)', () => {
  it('lists the fields, plotlines and doc types the table expects', async () => {
    const { snap } = await contract();
    expect(snap.project.fields).toEqual(fixture.expect.fields);
    expect(snap.project.plotlines).toEqual(fixture.expect.plotlines);
    const types = Object.fromEntries(allNodes(snap.tree).filter((n) => n.kind === 'doc').map((n) => [n.id, n.doc_type]));
    expect(types).toEqual(fixture.expect.doc_types);
    for (const n of allNodes(snap.tree)) if (n.kind === 'folder') expect(n.doc_type, n.id).toBeNull();
  });

  it('collections_list returns the entries in order, colours resolved, unknown keys hidden', async () => {
    const { call } = await contract();
    expect(await call('collections_list')).toEqual(fixture.expect.collections);
  });

  it('collection_eval returns exactly the expected ids or error kind of every case', async () => {
    const { call } = await contract();
    for (const c of fixture.eval) {
      const got = await call<string[]>('collection_eval', { id: c.id }).then(
        (ids) => ({ ids }),
        (e: { kind: string }) => ({ error: e.kind }),
      );
      expect(got, c.id).toEqual('error' in c ? { error: c.error } : { ids: c.expect });
    }
  });

  it('collection_preview returns exactly the expected ids or error kind of every case', async () => {
    const { call } = await contract();
    for (const c of fixture.preview) {
      const got = await call<string[]>('collection_preview', { query: c.query }).then(
        (ids) => ({ ids }),
        (e: { kind: string }) => ({ error: e.kind }),
      );
      expect(got, c.name).toEqual('error' in c ? { error: c.error } : { ids: c.expect });
    }
  });

  it('M4: collection_preview runs every `mentions` case (the smart filter, with the fixture\'s Codex)', async () => {
    const { call } = await contract();
    for (const c of fixture.mentions) {
      expect(await call<string[]>('collection_preview', { query: c.query }), c.name).toEqual(c.expect);
    }
  });

  it('a manual collection skips a trashed doc and lists it again after restore', async () => {
    const { call } = await contract();
    await call('node_trash', { id: 'scen0004' });
    expect(await call('collection_eval', { id: 'needsrev' })).toEqual(['scen0001']);
    await call('node_restore', { id: 'scen0004' });
    expect(await call('collection_eval', { id: 'needsrev' })).toEqual(['scen0004', 'scen0001']);
  });

  it('every call fails with no_project before a project is open', async () => {
    const { call } = setup('contract');
    for (const [cmd, args] of [
      ['collections_list', {}],
      ['collection_save', { collection: { id: '', name: 'x', kind: 'manual', color: 'fuji', items: [], query: null } }],
      ['collection_delete', { id: 'needsrev' }],
      ['collection_eval', { id: 'needsrev' }],
      ['collection_preview', { query: {} }],
      ['fields_set', { fields: [] }],
    ] as const) {
      await expect(call(cmd, args), cmd).rejects.toMatchObject({ kind: 'no_project' });
    }
  });
});

describe('mock backend: fields_set and kalem.yaml (§ Fields)', () => {
  type Def = { key: string; name: string | null; type: string; options: string[]; reserved: boolean };

  it('a new project lists the five reserved fields and writes no fields: entry', async () => {
    const { call, b } = setup('empty');
    const snap = await call<ProjectSnapshot>('project_create', { path: '/p/Baru', title: 'Baru' });
    expect(snap.project.fields).toEqual(RESERVED_FIELDS);
    expect(snap.project.plotlines).toEqual([]);
    expect(b.disk()['kalem.yaml']).not.toMatch(/fields:|plotlines:/);
    expect(b.disk()['collections.yaml']).toBeUndefined();
  });

  it('rewrites only the fields: block, one line per field, and returns ProjectInfo', async () => {
    const { call, b } = setup('empty');
    await call('project_create', { path: '/p/Baru', title: 'Baru' });
    const before = b.disk()['kalem.yaml'];
    const fields: Def[] = [...RESERVED_FIELDS, { key: 'mood', name: 'Mood', type: 'choice', options: ['Tenang', 'Tegang'], reserved: false }];
    const info = await call<ProjectInfo>('fields_set', { fields });
    expect(info.fields).toEqual(fields);
    const after = b.disk()['kalem.yaml'];
    expect(after.startsWith(before)).toBe(true);
    expect(after.slice(before.length)).toBe(
      'fields:\n' +
        '  pov: { type: codex-ref }\n  story_date: { type: text }\n  story_sort: { type: sort-key }\n' +
        '  location: { type: text }\n  plotlines: { type: plotlines }\n' +
        '  mood: { type: choice, name: Mood, options: [Tenang, Tegang] }\n',
    );
    fields[5] = { ...fields[5], options: ['Tenang', 'Tegang', 'Sendu'] };
    await call('fields_set', { fields });
    expect(diffLines(after, b.disk()['kalem.yaml'])).toEqual({
      removed: ['  mood: { type: choice, name: Mood, options: [Tenang, Tegang] }'],
      added: ['  mood: { type: choice, name: Mood, options: [Tenang, Tegang, Sendu] }'],
    });
  });

  it('keeps unknown per-field keys (kind), unchanged entries as written and skipped entries', async () => {
    const { call, b, snap } = await contract();
    const before = b.disk()['kalem.yaml'];
    expect(before).toContain('  pov: { type: codex-ref, kind: character }\n');
    const fields = snap.project.fields.filter((f) => f.key !== 'weird');
    const info = await call<ProjectInfo>('fields_set', { fields });
    expect(info.fields.map((f) => f.key)).toEqual(fields.map((f) => f.key));
    const d = diffLines(before, b.disk()['kalem.yaml']);
    expect(d.removed).toEqual(['  weird: { type: banana }']);
    expect(d.added).toEqual(['  story_date: { type: text }', '  plotlines: { type: plotlines }']);
    expect(b.disk()['kalem.yaml']).toContain(
      '  story_sort: { type: text }\n  Bad: { type: text }\n  1a: { type: text }\n  blank: { type: choice, name: "  ", options: [1, true, x, null, [a]] }\n',
    );
  });

  it('a new field keeps unknown types and bad keys in place (Rust parity)', async () => {
    const { call, b, snap } = await contract();
    const before = b.disk()['kalem.yaml'];
    const fields = [...snap.project.fields, { key: 'tension2', name: 'Tension', type: 'number' as const, options: [], reserved: false }];
    await call<ProjectInfo>('fields_set', { fields });
    const d = diffLines(before, b.disk()['kalem.yaml']);
    expect(d.removed).toEqual([]);
    expect(d.added).toEqual(['  story_date: { type: text }', '  plotlines: { type: plotlines }', '  tension2: { type: number, name: Tension }']);
    expect(b.disk()['kalem.yaml']).toContain('  weird: { type: banana }\n  Bad: { type: text }\n');
  });

  it('rejects bad definitions with invalid and writes nothing', async () => {
    const { call, b } = await opened();
    const before = b.disk()['kalem.yaml'];
    const base = (await call<ProjectSnapshot>('project_open', { path: SAMPLE_ROOT })).project.fields;
    const cases: [string, Def[]][] = [
      ['missing reserved', base.filter((f) => f.key !== 'location')],
      ['retyped reserved', base.map((f) => (f.key === 'pov' ? { ...f, type: 'text' } : f))],
      ['malformed key', [...base, { key: 'Mood!', name: null, type: 'text', options: [], reserved: false }]],
      ['key starting with a digit', [...base, { key: '1st', name: null, type: 'text', options: [], reserved: false }]],
      ['duplicate key', [...base, { ...base[5] }]],
      ['blank name', [...base, { key: 'extra', name: '  ', type: 'text', options: [], reserved: false }]],
    ];
    for (const [what, fields] of cases) {
      await expect(call('fields_set', { fields }), what).rejects.toMatchObject({ kind: 'invalid' });
    }
    expect(b.disk()['kalem.yaml']).toBe(before);
  });

  it('the sample defines plotlines and a choice, a number and a date field', async () => {
    const { snap, b } = await opened();
    expect(snap.project.plotlines.map((p) => p.id)).toEqual(['main', 'kai-letters']);
    expect(snap.project.fields.map((f) => `${f.key}:${f.type}`)).toEqual([
      'pov:codex-ref', 'story_date:text', 'story_sort:sort-key', 'location:text', 'plotlines:plotlines',
      'mood:choice', 'tension:number', 'revised_on:date',
    ]);
    expect(b.disk()['kalem.yaml']).toContain('plotlines:\n  - { id: main, name: Main plot }\n  - { id: kai-letters, name: "Kai\'s letters" }\nfields:\n');
  });
});

describe('mock backend: collection_save / collection_delete (§ Collections)', () => {
  const manual = (name: string, items: string[] = []) => ({ id: '', name, kind: 'manual', color: 'fuji', items, query: null });

  it('collections.yaml is created on the first save, one flow-map line per collection', async () => {
    const { call, b } = setup('empty');
    await call('project_create', { path: '/p/Baru', title: 'Baru' });
    expect(await call('collections_list')).toEqual([]);
    const saved = await call<CollectionSaved>('collection_save', { collection: manual('Revisi', ['abc', 'def']) });
    expect(saved.id).toMatch(/^[a-z2-7]{8}$/);
    expect(b.disk()['collections.yaml']).toBe(`- { id: ${saved.id}, name: Revisi, kind: manual, items: [abc, def] }\n`);
    const smart = await call<CollectionSaved>('collection_save', {
      collection: {
        id: '', name: 'Draf malam', kind: 'smart', color: 'kaki', items: ['ignored'],
        query: { text: 'night', regex: false, case: false, scope: [], filters: { status: ['draft'], keywords: [] } },
      },
    });
    expect(smart.collections.map((c) => c.id)).toEqual([saved.id, smart.id]);
    expect(smart.collections[1]).toMatchObject({ items: [], color: 'kaki' });
    expect(b.disk()['collections.yaml'].split('\n')[1]).toBe(
      `- { id: ${smart.id}, name: Draf malam, kind: smart, color: kaki, query: { text: night, filters: { keywords: [], status: [draft] } } }`,
    );
  });

  it('editing one collection is a one-line diff and keeps its unknown keys', async () => {
    const { call, b } = await contract();
    const before = b.disk()['collections.yaml'];
    const list = await call<Collection[]>('collections_list');
    const kai = list.find((c) => c.id === 'kaisalt')!;
    await call('collection_save', { collection: { ...kai, name: 'Kai by the salt sea' } });
    const after = b.disk()['collections.yaml'];
    await call('collection_save', { collection: { ...kai, name: 'Kai by the sea, again' } });
    expect(diffLines(after, b.disk()['collections.yaml'])).toEqual({
      removed: ['- { id: kaisalt, name: Kai by the salt sea, kind: smart, color: kaki, query: { text: salt, filters: { meta.pov: [Kai] } }, note: unknown keys are kept }'],
      added: ['- { id: kaisalt, name: "Kai by the sea, again", kind: smart, color: kaki, query: { text: salt, filters: { meta.pov: [Kai] } }, note: unknown keys are kept }'],
    });
    expect(before.trimEnd().split('\n')).toHaveLength(5);
    expect(after.trimEnd().split('\n')).toHaveLength(5);
    expect(after).toContain('- { id: allscenes, name: All scenes, kind: smart, color: notacolour }\n');
    expect(after).toContain('- { id: emptyman, name: Empty, kind: manual }\n');
  });

  it('validates: blank name and bad regex → invalid, unknown id → not_found; nothing written', async () => {
    const { call, b } = await contract();
    await call('collection_delete', { id: 'emptyman' });
    const before = b.disk()['collections.yaml'];
    const smart = (text: string) => ({ ...manual('Bad'), kind: 'smart', query: { text, regex: true, case: false, scope: [], filters: {} } });
    await expect(call('collection_save', { collection: manual('  ') })).rejects.toMatchObject({ kind: 'invalid' });
    await expect(call('collection_save', { collection: smart('(') })).rejects.toMatchObject({ kind: 'invalid' });
    await expect(call('collection_save', { collection: { ...manual('x'), id: 'nosuch00' } })).rejects.toMatchObject({ kind: 'not_found' });
    await expect(call('collection_delete', { id: 'nosuch00' })).rejects.toMatchObject({ kind: 'not_found' });
    expect(b.disk()['collections.yaml']).toBe(before);
    expect(await call('collection_save', { collection: smart('night|rain') })).toMatchObject({ id: expect.stringMatching(/^[a-z2-7]{8}$/) });
  });

  it('delete removes one line and returns the list', async () => {
    const { call, b } = await opened();
    const before = b.disk()['collections.yaml'];
    const list = await call<Collection[]>('collection_delete', { id: 'needsrev' });
    expect(list.map((c) => c.id)).toEqual(['kaiscene']);
    const d = diffLines(before, b.disk()['collections.yaml']);
    expect(d.added).toEqual([]);
    expect(d.removed).toHaveLength(1);
    expect(d.removed[0]).toMatch(/^- \{ id: needsrev, /);
  });

  it('an unreadable file lists [] and is never overwritten (saves fail with format)', async () => {
    const { call, b } = await opened();
    const broken = '- { id: x, name: [unclosed\n';
    b.externalCollectionsEdit(broken);
    expect(await call('collections_list')).toEqual([]);
    await expect(call('collection_save', { collection: manual('Baru') })).rejects.toMatchObject({ kind: 'format' });
    await expect(call('collection_delete', { id: 'needsrev' })).rejects.toMatchObject({ kind: 'format' });
    expect(b.disk()['collections.yaml']).toBe(broken);
    b.externalCollectionsEdit('- { id: x, name: X, kind: manual }\n');
    expect(await call('collections_list')).toMatchObject([{ id: 'x', items: [] }]);
  });

  it('an external edit emits COLLECTIONS_CHANGED with the new list; our own writes emit nothing', async () => {
    const { call, b, events } = await opened();
    await call('collection_save', { collection: manual('Mine') });
    expect(events).toEqual([]);
    b.externalCollectionsEdit('- { id: fromphone, name: From the phone, kind: manual, items: [a] }\n');
    b.externalCollectionsEdit(null);
    expect(events).toEqual([
      [COLLECTIONS_CHANGED, [{ id: 'fromphone', name: 'From the phone', kind: 'manual', color: 'fuji', items: ['a'], query: null }]],
      [COLLECTIONS_CHANGED, []],
    ]);
    expect(b.disk()['collections.yaml']).toBeUndefined();
  });

  it('the sample has a manual "Needs revision" and a smart "Scenes with Kai"', async () => {
    const { call, b } = await opened();
    const list = await call<Collection[]>('collections_list');
    expect(list.map((c) => [c.name, c.kind])).toEqual([
      ['Needs revision', 'manual'],
      ['Scenes with Kai', 'smart'],
    ]);
    const title = (id: string) => [...b.projects.get(SAMPLE_ROOT)!.nodes.values()].find((n) => n.id === id)!.title;
    expect((await call<string[]>('collection_eval', { id: 'needsrev' })).map(title)).toEqual(['Cap Pos', 'Platform at Dusk']);
    expect((await call<string[]>('collection_eval', { id: 'kaiscene' })).map(title)).toEqual(['Cap Pos', 'Kai Returns']);
    expect(b.disk()['collections.yaml'].trimEnd().split('\n')).toHaveLength(2);
  });

  it('keeps entries, query members, scope values and colours it does not understand (Rust parity)', async () => {
    const { call, b } = await contract();
    const src =
      '- { id: ab12cd34, name: Later, kind: folder-view }\n' +
      '- { name: no id here, kind: manual }\n' +
      '- { id: dated000, name: Dated, kind: smart, color: sakura, query: { text: x, scope: [title, notes], since: soon } }\n' +
      '- { id: picks000, name: Picks, kind: manual, items: [scen0001] }\n';
    b.externalCollectionsEdit(src);
    const list = await call<Collection[]>('collections_list');
    expect(list.map((c) => c.id)).toEqual(['dated000', 'picks000']);
    expect(list[0].color).toBe('fuji');
    expect(list[0].query!.scope).toEqual(['title']);
    await call('collection_save', { collection: { ...list[1], name: 'My picks' } });
    expect(b.disk()['collections.yaml']).toBe(src.replace('name: Picks,', 'name: My picks,'));
    await call('collection_save', { collection: { ...list[0], color: 'shu', query: { ...list[0].query!, scope: ['body'] } } });
    expect(b.disk()['collections.yaml']).toContain(
      '- { id: dated000, name: Dated, kind: smart, color: shu, query: { text: x, scope: [body], since: soon } }\n',
    );
    const made = await call<CollectionSaved>('collection_save', { collection: manual('New') });
    expect(made.id).not.toBe('ab12cd34');
    await call('collection_delete', { id: 'picks000' });
    expect(b.disk()['collections.yaml'].startsWith('- { id: ab12cd34, name: Later, kind: folder-view }\n- { name: no id here, kind: manual }\n')).toBe(true);
  });
});

describe('mock backend: one-line metadata writes (§ Metadata writes)', () => {
  async function scene(title: string) {
    const s = await opened();
    const id = s.b.findId(title)!;
    const file = () => fileOf(s.b, `/${title}.md`);
    const set = async (patch: Record<string, unknown>) => {
      const before = file();
      await s.call('doc_set_meta', { id, patch });
      return diffLines(before, file());
    };
    return { ...s, id, file, set };
  }

  it('synopsis, keywords, target, status and one meta key each change exactly their line', async () => {
    const { set, call, id, file } = await scene('Lanterns on the Water');
    const { hash } = await call<DocRead>('doc_read', { id });
    const body = file().split('\n---\n')[1];
    expect(await set({ synopsis: 'Lanterns, then the horn.' })).toEqual({
      removed: ['synopsis: "Mara counts the lanterns on the harbour and walks toward the ferry horn."'],
      added: ['synopsis: "Lanterns, then the horn."'],
    });
    expect(await set({ keywords: ['lanterns', 'night', 'festival'] })).toEqual({
      removed: ['keywords: [lanterns, night]'],
      added: ['keywords: [lanterns, night, festival]'],
    });
    expect(await set({ target: 1500 })).toEqual({ removed: [], added: ['target: 1500'] });
    expect(await set({ meta: { pov: 'Kai' } })).toEqual({ removed: ['  pov: "Mara"'], added: ['  pov: "Kai"'] });
    expect(await set({ meta: { story_sort: '1989-08-14T22' } })).toEqual({ removed: [], added: ['  story_sort: "1989-08-14T22"'] });
    expect(await set({ meta: { plotlines: ['main', 'kai-letters'] } })).toEqual({
      removed: ['  plotlines: [main]'],
      added: ['  plotlines: [main, kai-letters]'],
    });
    expect(await set({ meta: { tension: 4 } })).toEqual({ removed: [], added: ['  tension: 4'] });
    expect(await set({ synopsis: null })).toEqual({ removed: ['synopsis: "Lanterns, then the horn."'], added: [] });
    expect(await set({ keywords: [] })).toEqual({ removed: ['keywords: [lanterns, night, festival]'], added: [] });
    expect(await set({ status: 'draft' })).toEqual({ removed: [], added: [] });
    expect(file().split('\n---\n')[1]).toBe(body);
    expect((await call<DocRead>('doc_read', { id })).hash).toBe(hash);
  });

  it('meta keys stay in key order; the first adds meta: too, clearing the last removes it', async () => {
    const { call, b, snap } = await opened();
    const ch2 = find(snap.tree.manuscript, 'Bab 2: Surat Garam')!;
    const created = await call<CreatedNode>('node_create', { parent: ch2.id, kind: 'doc', title: 'Kosong' });
    const file = () => fileOf(b, '/Kosong.md');
    const before = file();
    await call('doc_set_meta', { id: created.id, patch: { meta: { pov: 'Sumi' } } });
    expect(diffLines(before, file())).toEqual({ removed: [], added: ['meta:', '  pov: "Sumi"'] });
    const one = file();
    await call('doc_set_meta', { id: created.id, patch: { meta: { location: 'Pelabuhan' } } });
    expect(diffLines(one, file())).toEqual({ removed: [], added: ['  location: "Pelabuhan"'] });
    expect(file()).toContain('meta:\n  location: "Pelabuhan"\n  pov: "Sumi"\n');
    await call('doc_set_meta', { id: created.id, patch: { meta: { location: null, pov: null } } });
    expect(file()).toBe(before);
  });

  it('folders: the same one-line rule in _folder.yaml', async () => {
    const { call, b } = await opened();
    const id = b.findId('Chapter 1: The Last Ferry')!;
    const path = 'Chapter 1 The Last Ferry/_folder.yaml';
    const before = fileOf(b, path);
    await call('doc_set_meta', { id, patch: { synopsis: 'Malam terakhir di pelabuhan.' } });
    expect(diffLines(before, fileOf(b, path))).toEqual({ removed: [], added: ['synopsis: "Malam terakhir di pelabuhan."'] });
    expect((await call<BinderTree>('binder_tree')).manuscript.children[0].children[0].synopsis).toBe('Malam terakhir di pelabuhan.');
  });
});

describe('mock backend: doc types and external metadata edits', () => {
  it('the sample starts without VN scenes; an explicit type: vn marks only that scene', async () => {
    const { b, call, snap } = await opened();
    const docs = allNodes(snap.tree).filter((n) => n.kind === 'doc');
    expect(docs.filter((d) => d.doc_type !== null)).toEqual([]);
    const kai = b.findId('Kai Returns')!;
    b.externalMetaEdit(kai, { type: 'vn' });
    const next = allNodes(await call<BinderTree>('binder_tree')).filter((n) => n.kind === 'doc');
    expect(next.filter((d) => d.doc_type === 'vn').map((d) => d.title)).toEqual(['Kai Returns']);
    expect(next.filter((d) => d.doc_type !== null && d.doc_type !== 'vn')).toEqual([]);
    expect(fileOf(b, '/Kai Returns.md')).toMatch(/^---\nid: \w{8}\ntitle: "Kai Returns"\ntype: vn\n/);
  });

  it('a folder default_type reaches the docs below it unless they have their own type', async () => {
    const { b, call } = await opened();
    const ch2 = b.findId('Bab 2: Surat Garam')!;
    b.externalMetaEdit(ch2, { type: 'vn' });
    const tree = await call<BinderTree>('binder_tree');
    const docs = allNodes(tree).filter((n) => n.kind === 'doc');
    expect(Object.fromEntries(docs.filter((d) => d.doc_type).map((d) => [d.title, d.doc_type]))).toEqual({ 'Cap Pos': 'vn', 'Kai Returns': 'vn' });
    expect(fileOf(b, 'Bab 2 Surat Garam/_folder.yaml')).toContain('default_type: vn\n');
  });

  it('synopsis, keywords, meta and type edits emit tree_changed; a target-only edit does not', async () => {
    const { b, events } = await opened();
    const id = b.findId('Cap Pos')!;
    const tree = [EXTERNAL_CHANGE, { kind: 'tree_changed' }];
    for (const patch of [{ synopsis: 'Baru.' }, { keywords: ['x'] }, { meta: { pov: 'Sumi' } }, { meta: { pov: null } }, { type: 'vn' }]) {
      events.length = 0;
      b.externalMetaEdit(id, patch);
      expect(events, JSON.stringify(patch)).toEqual([[EXTERNAL_CHANGE, { kind: 'doc_modified', id, hash: expect.any(String) }], tree]);
    }
    events.length = 0;
    b.externalMetaEdit(id, { target: 900 });
    expect(events).toEqual([[EXTERNAL_CHANGE, { kind: 'doc_modified', id, hash: expect.any(String) }]]);
    events.length = 0;
    b.externalMetaEdit(b.findId('Bab 2: Surat Garam')!, { synopsis: 'Bab surat.' });
    expect(events).toEqual([tree]);
  });
});

describe('mock backend: M2 seeds and reloads', () => {
  it('every sample scene has a synopsis and most have a POV', async () => {
    const { snap } = await opened();
    const docs = allNodes({ manuscript: snap.tree.manuscript, trash: [] }).filter((n) => n.kind === 'doc');
    expect(docs.every((d) => d.synopsis)).toBe(true);
    expect(docs.filter((d) => d.meta.pov).length).toBeGreaterThan(docs.length / 2);
    expect(docs.some((d) => d.keywords.length && d.meta.story_date && d.meta.location)).toBe(true);
  });

  it('board seed: one part with 10 chapters × 20 scenes, each with a synopsis', async () => {
    const s = setup('board');
    const snap = await s.call<ProjectSnapshot>('project_open', { path: SAMPLE_ROOT });
    const part = find(snap.tree.manuscript, BOARD_PART)!;
    expect(part.children).toHaveLength(BOARD_CHAPTERS);
    for (const ch of part.children) {
      expect(ch.children).toHaveLength(BOARD_SCENES);
      expect(ch.children.every((c) => c.kind === 'doc' && c.synopsis)).toBe(true);
    }
    expect(find(snap.tree.manuscript, 'Platform at Dusk')).toBeTruthy();
  });

  it('contract seed lists the fixture project first in recents', async () => {
    const { call } = setup('contract');
    expect((await call<{ path: string }[]>('recent_projects')).map((r) => r.path)).toEqual([CONTRACT_ROOT, SAMPLE_ROOT]);
  });

  it('dump/restore keeps fields, collections and doc types', async () => {
    const { call, b } = await opened();
    await call('collection_save', { collection: { id: '', name: 'Baru', kind: 'manual', color: 'ai', items: [], query: null } });
    const fields = (await call<ProjectSnapshot>('project_open', { path: SAMPLE_ROOT })).project.fields.slice(0, 6);
    await call('fields_set', { fields });
    const c = new MockBackend(() => {}, { tzOffsetMin: TZ });
    expect(c.restore(JSON.parse(JSON.stringify(b.dump())), { tzOffsetMin: TZ })).toBe(true);
    expect(c.disk()).toEqual(b.disk());
    expect(await c.handle('collections_list')).toEqual(await call('collections_list'));
    expect(await c.handle('binder_tree')).toEqual(await call('binder_tree'));
  });
});

describe('mock backend: P1 (fonts_list, series seed, paragraphs on disk)', () => {
  it('fonts_list needs no project and returns the installed families, sorted, as Rust does', async () => {
    const { call } = setup();
    const fonts = await call<{ family: string; monospace: boolean }[]>('fonts_list');
    expect(fonts).toEqual(MOCK_SYSTEM_FONTS);
    expect(fonts.length).toBeGreaterThan(0);
    const names = fonts.map((f) => f.family);
    expect(names).toEqual([...names].sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase())));
    expect(fonts.filter((f) => f.monospace).map((f) => f.family)).toEqual(['DejaVu Sans Mono']);
    fonts.pop();
    expect(await call('fonts_list')).toEqual(MOCK_SYSTEM_FONTS);
  });

  it('fonts_list follows config.systemFonts (incl. none) and the systemFonts control', async () => {
    const none = new MockBackend(() => {}, { systemFonts: [] });
    expect(await none.handle('fonts_list')).toEqual([]);
    none.systemFonts = [{ family: 'Georgia', monospace: false }];
    expect(await none.handle('fonts_list')).toEqual([{ family: 'Georgia', monospace: false }]);
    none.reset({});
    expect(await none.handle('fonts_list')).toEqual(MOCK_SYSTEM_FONTS);
  });

  it(`series seed: ${SERIES_CHAPTERS} chapters, chapter ${SERIES_BIG_CHAPTER} holds ${SERIES_BIG_SCENES}, ${SERIES_TOTAL} scenes`, async () => {
    expect(SERIES_TOTAL).toBe(1981);
    const s = setup('series');
    const snap = await s.call<ProjectSnapshot>('project_open', { path: SAMPLE_ROOT });
    const part = find(snap.tree.manuscript, SERIES_PART)!;
    expect(part.children).toHaveLength(SERIES_CHAPTERS);
    part.children.forEach((ch, c0) => {
      expect(ch.title).toBe(seriesChapter(c0 + 1));
      expect(ch.children).toHaveLength(c0 + 1 === SERIES_BIG_CHAPTER ? SERIES_BIG_SCENES : SERIES_SCENES);
      expect(ch.children.every((d) => d.kind === 'doc')).toBe(true);
    });
    const docs = part.children.flatMap((ch) => ch.children);
    expect(docs).toHaveLength(SERIES_TOTAL);
    expect(docs[0].title).toBe(seriesScene(1, 1));
    expect(docs.at(-1)!.title).toBe(seriesScene(SERIES_CHAPTERS, SERIES_SCENES));
    expect(new Set(docs.map((d) => d.id)).size).toBe(SERIES_TOTAL);
    for (const d of [docs[0], docs[977], docs.at(-1)!]) {
      expect(d.counts.words).toBeGreaterThanOrEqual(80);
      expect(d.counts.words).toBeLessThanOrEqual(400);
      const read = await s.call<DocRead>('doc_read', { id: d.id });
      expect(read.body).toMatch(/\S\n\n\S/);
      expect(read.body).not.toMatch(/\n\n\n/);
    }
    expect(find(snap.tree.manuscript, 'Platform at Dusk')).toBeTruthy();
  });

  it('keeps bodies byte for byte: CRLF, blank-line runs, trailing-space and backslash breaks', async () => {
    const { b, call } = await opened();
    const body = 'One\r\nline paragraphs\r\n\r\n\r\n\r\nA run above.  \r\nTrailing-space break\\\r\nbackslash break\r\n';
    const ch1 = b.findId('Chapter 1: The Last Ferry')!;
    const id = b.externalAdd(ch1, 'Odd Paragraphs', body);
    const read = await call<DocRead>('doc_read', { id });
    expect(read.body).toBe(body);
    const file = fileOf(b, '/Odd Paragraphs.md');
    expect(file.endsWith(body)).toBe(true);
    expect(await call<WriteResult>('doc_write', { id, body: read.body, baseHash: read.hash })).toMatchObject({ kind: 'written' });
    expect(fileOf(b, '/Odd Paragraphs.md')).toBe(file);
  });
});
