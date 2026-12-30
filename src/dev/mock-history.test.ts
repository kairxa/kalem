import { describe, expect, it } from 'vitest';

import type { BinderTree } from '../lib/ipc/types/BinderTree';
import type { Diff } from '../lib/ipc/types/Diff';
import type { HistoryStatus } from '../lib/ipc/types/HistoryStatus';
import type { ReplaceResult } from '../lib/ipc/types/ReplaceResult';
import type { RestoreResult } from '../lib/ipc/types/RestoreResult';
import type { SearchQuery } from '../lib/ipc/types/SearchQuery';
import type { Version } from '../lib/ipc/types/Version';
import type { VersionDoc } from '../lib/ipc/types/VersionDoc';
import type { WriteResult } from '../lib/ipc/types/WriteResult';
import { COMMITTED, EXTERNAL_CHANGE } from '../lib/ipc/types/events';
import { MockBackend, SAMPLE_ROOT, SAMPLE_SNAPSHOTS, STATS_CSV, type MockConfig } from './mock-backend';
import { sides } from './mock-diff';
import { IDLE_MS, INTERVAL_MS } from './mock-history';

const MIN = 60_000;

async function sample(config: MockConfig = {}) {
  const events: [string, unknown][] = [];
  const b = new MockBackend((e, p) => events.push([e, p]), { tzOffsetMin: 420, ...config });
  const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
  await call('project_open', { path: SAMPLE_ROOT });
  const write = async (title: string, body: string) => {
    const id = b.findId(title)!;
    const { hash } = await call<{ hash: string }>('doc_read', { id });
    const w = await call<WriteResult>('doc_write', { id, body, baseHash: hash });
    expect(w.kind).toBe('written');
    return id;
  };
  const versions = () => call<Version[]>('history_list', { id: null });
  const committed = () => events.filter(([e]) => e === COMMITTED).map(([, p]) => p as { version: Version; docs: string[] });
  return { b, call, events, write, versions, committed };
}

describe('mock history: location', () => {
  it('a project outside a synced folder keeps .git in the project', async () => {
    const { call } = await sample();
    const s = await call<HistoryStatus>('history_status');
    expect(s).toMatchObject({ enabled: true, location: 'project', git_dir: `${SAMPLE_ROOT}/.git`, pending: false, error: null });
  });

  it('a project in a Dropbox/Syncthing/OneDrive folder gets a per-device store', async () => {
    const { call } = await sample();
    for (const root of ['/home/writer/Dropbox/Novel', '/home/writer/Sync/Novel', '/mnt/c/Users/kairx/OneDrive - Work/Novel']) {
      await call('project_create', { path: root, title: 'Novel' });
      const s = await call<HistoryStatus>('history_status');
      expect(s.location, root).toBe('device');
      expect(s.git_dir).toMatch(/^\/mock\/appdata\/repos\/[a-z2-7]{8}\.git$/);
      expect(s.pending).toBe(true);
    }
  });

  it('the seed flag picks the location; a store that cannot be created disables history only', async () => {
    const dev = await sample({ historyLocation: 'device' });
    expect((await dev.call<HistoryStatus>('history_status')).location).toBe('device');
    const broken = await sample({ historyLocation: 'broken' });
    const s = await broken.call<HistoryStatus>('history_status');
    expect(s).toMatchObject({ enabled: false, location: null, git_dir: null, last: null });
    expect(s.error).toMatch(/could not be created/);
    await expect(broken.call('history_list', { id: null })).rejects.toMatchObject({ kind: 'io' });
    await expect(broken.call('history_snapshot', { title: 'x' })).rejects.toMatchObject({ kind: 'io' });
    await broken.write('Cap Pos', 'Saving still works.\n');
  });
});

describe('mock history: the sample', () => {
  it('has four days of history, two snapshots, nothing pending', async () => {
    const { call, versions, b } = await sample();
    const list = await versions();
    expect(list).toHaveLength(11);
    expect(list.filter((v) => v.kind === 'snapshot').map((v) => v.title)).toEqual([...SAMPLE_SNAPSHOTS].reverse());
    expect(list.map((v) => v.at.slice(0, 10))).toEqual([
      '2026-10-22', '2026-10-22', '2026-10-21', '2026-10-21', '2026-10-20', '2026-10-20', '2026-10-20', '2026-10-20',
      '2026-10-19', '2026-10-18', '2026-10-18',
    ]);
    expect(list.every((v) => v.device === 'mock-device')).toBe(true);
    const status = await call<HistoryStatus>('history_status');
    expect(status.pending).toBe(false);
    expect(status.last).toEqual(list[0]);
    const tree = await call<BinderTree>('binder_tree');
    expect(list[0].counts).toEqual(tree.manuscript.counts);
    for (let i = 0; i < list.length - 1; i++) {
      expect(list[i].delta).toEqual({ words: list[i].counts.words - list[i + 1].counts.words, chars: list[i].counts.chars - list[i + 1].counts.chars });
    }
    expect(b.historyRaw().filter((v) => v.tag).map((v) => v.tag)).toEqual(['snap/2026-10-19-1720', 'snap/2026-10-21-2205']);
  });

  it("a scene's list: the versions that changed it plus every snapshot, with its own counts", async () => {
    const { call, b } = await sample();
    const id = b.findId('Platform at Dusk')!;
    const list = await call<Version[]>('history_list', { id });
    expect(list.map((v) => `${v.kind}:${v.reason ?? v.title}`)).toEqual([
      'checkpoint:idle',
      'snapshot:Before the rooftop rewrite',
      'checkpoint:idle',
      'checkpoint:idle',
      'checkpoint:interval',
      'snapshot:First draft done',
      'checkpoint:idle',
      'checkpoint:idle',
    ]);
    const tree = await call<BinderTree>('binder_tree');
    const node = tree.manuscript.children[0].children[0].children[0];
    expect(list[0].counts).toEqual(node.counts);
    expect(list[list.length - 1].delta).toEqual(list[list.length - 1].counts);
    await expect(call('history_list', { id: 'nope' })).rejects.toMatchObject({ kind: 'not_found' });
  });

  it("a scene keeps its versions across a rename, a file rename and a move (DoD #8's scripted steps)", async () => {
    const { b, call, write } = await sample();
    const id = await write('Cap Pos', 'Versi pertama.\n');
    await call('history_checkpoint', { reason: 'manual' });
    await call('node_rename', { id, title: 'Cap Pos Lama' });
    await call('node_rename_file', { id });
    await write('Cap Pos Lama', 'Versi kedua.\n');
    await call('history_checkpoint', { reason: 'manual' });
    const tree = await call<BinderTree>('binder_tree');
    const chapter1 = tree.manuscript.children[0].children[0].id;
    await call('node_move', { id, parent: chapter1, index: 0 });
    await call('history_checkpoint', { reason: 'manual' });
    expect(b.disk()[Object.keys(b.disk()).find((k) => k.endsWith('Cap Pos Lama.md'))!]).toContain('Versi kedua.');
    const list = await call<Version[]>('history_list', { id });
    const mine = list.filter((v) => v.reason === 'manual');
    expect(mine).toHaveLength(3);
    const [moved, renamed, first] = mine;
    expect(first.counts.words).toBe(2);
    expect(renamed.counts.words).toBe(2);
    expect(moved.delta).toEqual({ words: 0, chars: 0 });
    const d = await call<Diff>('history_compare', { id, from: first.id, to: null, granularity: 'word' });
    expect(d.ops.filter((o) => o.kind !== 'equal').map((o) => `${o.kind}:${o.text}`)).toEqual(['delete:pertama', 'insert:kedua']);
  });

  it('compares a snapshot with now and lists the scenes that changed since', async () => {
    const { call, b, write } = await sample();
    const id = b.findId('Platform at Dusk')!;
    const snap = (await call<Version[]>('history_list', { id })).find((v) => v.title === 'Before the rooftop rewrite')!;
    const d = await call<Diff>('history_compare', { id, from: snap.id, to: null, granularity: 'word' });
    expect(d.ops.filter((o) => o.kind !== 'equal')).toEqual([
      { kind: 'insert', text: ', and the smell of fried tofu drifted after the closing hour like a rumour' },
      { kind: 'insert', text: ', and stayed' },
    ]);
    expect(d.deleted).toEqual({ words: 0, chars: 0 });
    expect(d.inserted.words).toBe(16);
    const changes = await call<VersionDoc[]>('history_changes', { version: snap.id });
    expect(changes.map((c) => c.title)).toEqual(['Platform at Dusk', 'Toko Alat Tulis Kisaragi', 'Lanterns on the Water', 'Cap Pos']);
    expect(changes[0].then!.words).toBeLessThan(changes[0].now!.words);
    const snap2 = await call<Version>('history_snapshot', { title: 'After edit' });
    await write('Cap Pos', 'Edited again after snap2.\n');
    const between = await call<VersionDoc[]>('history_changes', { version: snap.id, to: snap2.id });
    expect(between.map((c) => c.title).sort()).toEqual(['Cap Pos', 'Lanterns on the Water', 'Platform at Dusk', 'Toko Alat Tulis Kisaragi']);
    await expect(call('history_changes', { version: snap.id, to: 'nope' })).rejects.toMatchObject({ kind: 'not_found' });
    await expect(call('history_compare', { id, from: 'nope', to: null, granularity: 'word' })).rejects.toMatchObject({ kind: 'not_found' });
  });
});

describe('mock history: checkpoints on the mock clock', () => {
  it('5 min idle with changes: exactly one idle checkpoint, then none', async () => {
    const { b, write, versions, committed, call } = await sample();
    const n = (await versions()).length;
    const id = await write('Kai Returns', 'Kai pulang.\n');
    expect((await call<HistoryStatus>('history_status')).pending).toBe(true);
    b.advanceClock(IDLE_MS - MIN);
    expect(await versions()).toHaveLength(n);
    b.advanceClock(MIN);
    const list = await versions();
    expect(list).toHaveLength(n + 1);
    expect(list[0]).toMatchObject({ kind: 'checkpoint', reason: 'idle', files: 1 });
    expect(committed()).toEqual([{ version: list[0], docs: [id] }]);
    b.advanceClock(IDLE_MS * 3);
    expect(await versions()).toHaveLength(n + 1);
    expect((await call<HistoryStatus>('history_status')).pending).toBe(false);
  });

  it('writing without a pause: at most one checkpoint per 10 min (interval)', async () => {
    const { b, write, versions } = await sample();
    const n = (await versions()).length;
    for (let i = 0; i < 12; i++) {
      await write('Kai Returns', `Kai pulang.${' lagi'.repeat(i)}\n`);
      b.advanceClock(2 * MIN);
    }
    const list = (await versions()).slice(0, -n);
    expect(list.map((v) => v.reason)).toEqual(['interval', 'interval']);
    const gap = Date.parse(list[0].at) - Date.parse(list[1].at);
    expect(gap).toBeGreaterThanOrEqual(INTERVAL_MS);
  });

  it('close, switch and blur make a checkpoint only when something is pending', async () => {
    const { write, versions, call } = await sample();
    expect(await call('history_checkpoint', { reason: 'blur' })).toBeNull();
    await write('Cap Pos', 'Satu.\n');
    expect(await call<Version>('history_checkpoint', { reason: 'blur' })).toMatchObject({ kind: 'checkpoint', reason: 'blur' });
    await write('Cap Pos', 'Dua.\n');
    await call('project_close');
    await call('project_open', { path: SAMPLE_ROOT });
    expect((await versions())[0]).toMatchObject({ kind: 'checkpoint', reason: 'close' });
    await write('Cap Pos', 'Tiga.\n');
    await call('project_create', { path: '/p/Lain', title: 'Lain' });
    await call('project_open', { path: SAMPLE_ROOT });
    expect((await versions())[0]).toMatchObject({ kind: 'checkpoint', reason: 'close' });
    const n = (await versions()).length;
    await call('project_close');
    await call('project_open', { path: SAMPLE_ROOT });
    expect(await versions()).toHaveLength(n);
  });
});

describe('mock history: snapshots', () => {
  it('always make a version and a tag (-2, -3 within a minute); a blank title is null', async () => {
    const { call, b, versions } = await sample();
    const a = await call<Version>('history_snapshot', { title: '  Before edit  ' });
    const c = await call<Version>('history_snapshot', { title: '' });
    const d = await call<Version>('history_snapshot', { title: null });
    expect([a.title, c.title, d.title]).toEqual(['Before edit', null, null]);
    expect([a.kind, c.kind, d.kind]).toEqual(['snapshot', 'snapshot', 'snapshot']);
    expect(c.files).toBe(0);
    expect(b.historyRaw().slice(-3).map((v) => v.tag)).toEqual(['snap/2026-10-22-2114', 'snap/2026-10-22-2114-2', 'snap/2026-10-22-2114-3']);
    expect((await versions())[0].id).toBe(d.id);
  });
});

describe('mock history: restore', () => {
  it('a scene: before_restore checkpoint, body only, one restore version on top', async () => {
    const { call, b, write, events } = await sample();
    const id = b.findId('Platform at Dusk')!;
    const snap = (await call<Version[]>('history_list', { id })).find((v) => v.title === 'First draft done')!;
    await call('doc_set_meta', { id, patch: { status: 'revised' } });
    await write('Platform at Dusk', 'Typed just before the click.\n');
    const before = await call<Version[]>('history_list', { id: null });
    events.length = 0;
    const r = await call<RestoreResult>('history_restore', { id, version: snap.id });
    expect(r.checkpoint).toMatchObject({ kind: 'checkpoint', reason: 'before_restore' });
    expect(r.version).toMatchObject({ kind: 'restore', title: 'First draft done' });
    const read = await call<{ body: string; hash: string; meta: { status: string } }>('doc_read', { id });
    expect(read.meta.status).toBe('revised');
    expect(r.changed).toEqual([{ id, hash: read.hash, counts: expect.any(Object) }]);
    expect(read.body).toMatch(/^Rain drummed on the platform roof\. Mara checked the timetable again\.\n/);
    expect(events.filter(([e]) => e === EXTERNAL_CHANGE)).toEqual([]);
    const after = await call<Version[]>('history_list', { id: null });
    expect(after.slice(2)).toEqual(before);
    expect(b.historyRaw().at(-1)!.parent).toBe(r.checkpoint!.id);
    const d = await call<Diff>('history_compare', { id, from: r.checkpoint!.id, to: null, granularity: 'word' });
    expect(sides(d).old).toBe('Typed just before the click.\n');
    const disk = b.disk();
    await call('history_restore', { id: null, version: r.checkpoint!.id });
    expect(Object.entries(b.disk()).filter(([k]) => k.endsWith('Platform at Dusk.md'))[0][1]).toContain('Typed just before the click.');
    expect(disk).not.toEqual(b.disk());
  });

  it('the project: every file as then except .kalem/stats; files added since are removed', async () => {
    const { call, b, write } = await sample();
    const disk0 = b.disk();
    const v0 = (await call<Version[]>('history_list', { id: null }))[0];
    await write('Cap Pos', 'Changed.\n');
    const ch = b.findId('Bab 2: Surat Garam')!;
    await call('node_create', { parent: ch, kind: 'doc', title: 'Brand New', index: null });
    b.advanceClock(61_000);
    await write('Kai Returns', 'A new minute, a CSV row.\n');
    b.advanceClock(61_000);
    await write('Kai Returns', 'Another.\n');
    const csv = b.disk()[STATS_CSV];
    expect(csv).not.toBe(disk0[STATS_CSV]);
    const r = await call<RestoreResult>('history_restore', { id: null, version: v0.id });
    expect(r.version).toMatchObject({ kind: 'restore' });
    const now = b.disk();
    expect(Object.keys(now).some((k) => k.includes('Brand New'))).toBe(false);
    for (const [k, v] of Object.entries(disk0)) if (k !== STATS_CSV) expect(now[k], k).toBe(v);
    expect(now[STATS_CSV]).toBe(csv);
    expect(r.changed.map((c) => c.id).sort()).toEqual([b.findId('Cap Pos'), b.findId('Kai Returns')].sort());
    expect(r.tree.manuscript.counts).toEqual(v0.counts);
  });

  it('unknown versions and docs are not_found', async () => {
    const { call, b } = await sample();
    await expect(call('history_restore', { id: null, version: 'nope' })).rejects.toMatchObject({ kind: 'not_found' });
    const v = (await call<Version[]>('history_list', { id: null }))[0];
    await expect(call('history_restore', { id: 'nope', version: v.id })).rejects.toMatchObject({ kind: 'not_found' });
    expect(b.findId('Cap Pos')).toBeTruthy();
  });
});

describe('mock history: replace', () => {
  const q: SearchQuery = { text: 'ferry', regex: false, case: false, whole_word: true, fields: [], scope: { kind: 'manuscript' } };

  it('commits a before_replace checkpoint holding the old text, then writes, then a replace version', async () => {
    const { call, b, write, committed } = await sample();
    await write('Kai Returns', 'Kai took the ferry home.\n');
    const r = await call<ReplaceResult>('replace_apply', { query: q, replacement: 'boat', hits: null });
    expect(r.replaced).toBe(3);
    expect(r.checkpoint).toMatchObject({ kind: 'checkpoint', reason: 'before_replace' });
    expect(r.version).toMatchObject({ kind: 'replace', title: 'ferry → boat' });
    expect(committed().map((c) => c.version.id)).toEqual([r.checkpoint!.id, r.version!.id]);
    const id = b.findId('Kai Returns')!;
    const d = await call<Diff>('history_compare', { id, from: r.checkpoint!.id, to: r.version!.id, granularity: 'word' });
    expect(d.ops).toEqual([
      { kind: 'equal', text: 'Kai took the ' },
      { kind: 'delete', text: 'ferry' },
      { kind: 'insert', text: 'boat' },
      { kind: 'equal', text: ' home.\n' },
    ]);
    const bodies = Object.entries(b.disk()).filter(([k]) => k.startsWith('manuscript/') && k.endsWith('.md'));
    expect(bodies.filter(([, t]) => /\bferry\b/i.test(t.split('\n---\n').pop()!)).map(([k]) => k)).toEqual([]);
  });

  it('a failing second write leaves the checkpoint and the first file; restoring the checkpoint gives every byte back', async () => {
    const { call, b, write } = await sample();
    await write('Kai Returns', 'Kai took the ferry home.\n');
    b.writeFault = { at: 2, kind: 'io' };
    const n = b.historyRaw().length;
    await expect(call('replace_apply', { query: q, replacement: 'boat', hits: null })).rejects.toMatchObject({ kind: 'io' });
    const raw = b.historyRaw();
    expect(raw.slice(n).map((v) => v.reason)).toEqual(['before_replace']);
    const disk = b.disk();
    const changed = Object.keys(disk).filter((k) => k.endsWith('.md') && /\bboat\b/.test(disk[k]));
    expect(changed).toHaveLength(1);
    const checkpoint = raw[raw.length - 1].id;
    await call('history_restore', { id: null, version: checkpoint });
    const back = b.disk();
    expect(Object.keys(back).filter((k) => k.endsWith('.md') && /\bboat\b/.test(back[k]))).toEqual([]);
  });
});

describe('mock history: append-only', () => {
  it('after checkpoints, snapshots, restores, replaces and resolutions every earlier version is an ancestor of the newest', async () => {
    const { call, b, write } = await sample();
    const seen: string[] = [];
    const check = async () => {
      const raw = b.historyRaw();
      const byId = new Map(raw.map((v) => [v.id, v]));
      const ancestors = new Set<string>();
      for (let v = raw.at(-1); v; v = v.parent ? byId.get(v.parent) : undefined) ancestors.add(v.id);
      for (const id of seen) expect(ancestors.has(id)).toBe(true);
      seen.splice(0, seen.length, ...raw.map((v) => v.id));
      expect(await call<Version[]>('history_list', { id: null })).toHaveLength(raw.length);
    };
    const pd = b.findId('Platform at Dusk')!;
    const steps: (() => Promise<unknown>)[] = [
      () => write('Cap Pos', 'Satu.\n'),
      () => call('history_checkpoint', { reason: 'manual' }),
      () => call('history_snapshot', { title: 'A' }),
      async () => call('history_restore', { id: pd, version: b.historyRaw()[0].id }),
      () => write('Kai Returns', 'ferry\n'),
      () => call('replace_apply', { query: { text: 'ferry', regex: false, case: false, whole_word: false, fields: [], scope: { kind: 'manuscript' } }, replacement: 'boat', hits: null }),
      async () => {
        const c = b.conflictCopy(pd, 'syncthing');
        const info = b.dropConflict(c.path, c.text)!;
        return call('conflict_resolve', { id: info.id, resolution: { kind: 'theirs' } });
      },
      async () => call('history_restore', { id: null, version: b.historyRaw()[3].id }),
      () => write('Cap Pos', 'Dua.\n'),
      async () => b.advanceClock(IDLE_MS),
    ];
    await check();
    for (const s of steps) {
      await s();
      await check();
    }
    expect(seen.length).toBeGreaterThan(18);
  });
});

describe('mock history: a scene from after a version', () => {
  it('lists that snapshot as absent and refuses to restore the scene from it (Rust: not_found)', async () => {
    const { b, call, versions } = await sample();
    const snap = await call<Version>('history_snapshot', { title: 'Before the new scene' });
    const parent = b.findId('Chapter 1: The Last Ferry')!;
    const { id } = await call<{ id: string }>('node_create', { parent, kind: 'doc', title: 'Brand New', index: null, template: null });
    const { hash } = await call<{ hash: string }>('doc_read', { id });
    await call('doc_write', { id, body: 'Fresh words.\n', baseHash: hash });
    await call('history_checkpoint', { reason: 'manual' });
    const list = await call<Version[]>('history_list', { id });
    expect(list.find((v) => v.id === snap.id)).toMatchObject({ absent: true, counts: { words: 0, chars: 0 } });
    expect(list[0].absent).toBe(false);
    expect((await versions()).every((v) => !v.absent)).toBe(true);
    const n = (await versions()).length;
    await expect(call('history_restore', { id, version: snap.id })).rejects.toMatchObject({ kind: 'not_found' });
    expect(((await call('doc_read', { id })) as { body: string }).body).toBe('Fresh words.\n');
    expect((await versions()).length).toBe(n);
  });

  it('an unknown version never echoes its id', async () => {
    const { call } = await sample();
    const hex = '0123456789abcdef0123456789abcdef01234567';
    await expect(call('history_restore', { id: null, version: hex })).rejects.toSatisfy(
      (e: { kind: string; message: string }) => e.kind === 'not_found' && !e.message.includes(hex.slice(0, 7)),
    );
  });
});
