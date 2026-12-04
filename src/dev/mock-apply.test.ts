import { describe, expect, it } from 'vitest';

import type { HistoryStatus } from '../lib/ipc/types/HistoryStatus';
import type { RestoreResult } from '../lib/ipc/types/RestoreResult';
import type { Version } from '../lib/ipc/types/Version';
import type { WriteResult } from '../lib/ipc/types/WriteResult';
import { scanDialect } from '../lib/editor/dialect/scan';
import { ANNOTATED_BODY, TAGGED_APPLY_TITLE, TAGGED_BODY, TAGGED_FOLLOWERS, TAGGED_NOTES } from './mock-annotated';
import { hashBody, MockBackend, MOCKUP_SCENE, SAMPLE_ROOT, type MockConfig } from './mock-backend';

type V = Version;

async function open(config: MockConfig = {}) {
  const b = new MockBackend(() => {}, { tzOffsetMin: 420, ...config });
  const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
  await call('project_open', { path: SAMPLE_ROOT });
  const id = b.findId('Platform at Dusk')!;
  const body = async () => (await call<{ body: string; hash: string }>('doc_read', { id })).body;
  const versions = () => call<V[]>('history_list', { id: null });
  const pendingStats = () => (b.session?.pending ?? []).reduce((n, x) => n + Math.abs(x.words) + Math.abs(x.chars), 0);
  return { b, call, id, body, versions, pendingStats };
}

describe('mock applyBody (Project::apply_body)', () => {
  it('with pending typing: a before_apply checkpoint, the rewrite, then an apply version with its origin; no stats row', async () => {
    const { b, call, id, body, versions, pendingStats } = await open();
    const { hash } = await call<{ hash: string }>('doc_read', { id });
    const typed = (await body()) + '\nThe writer typed this.\n';
    expect((await call<WriteResult>('doc_write', { id, body: typed, baseHash: hash })).kind).toBe('written');
    const stats = pendingStats();
    expect(stats).toBeGreaterThan(0);
    const before = (await versions()).length;
    const placed = typed.replace('The writer typed this.', '{==The writer typed this.==}{>>@x: a note<<} Three more words.');
    const r = b.applyBody(id, hashBody(typed), placed, { origin: 'x', title: 'Placed' });
    expect(r.change).toMatchObject({ id, hash: hashBody(placed) });
    const list = await versions();
    expect(list.length).toBe(before + 2);
    expect(list[0]).toMatchObject({ kind: 'apply', title: 'Placed', origin: 'x', reason: null });
    expect(list[1]).toMatchObject({ kind: 'checkpoint', reason: 'before_apply', origin: null });
    expect(r.version?.id).toBe(list[0].id);
    expect(await body()).toBe(placed);
    expect(pendingStats()).toBe(stats);
    expect((await call<HistoryStatus>('history_status')).pending).toBe(false);
  });

  it('nothing pending: no checkpoint, only the apply version (the restore point is the version before it)', async () => {
    const { b, id, body, versions } = await open();
    const old = await body();
    const before = (await versions()).length;
    b.applyBody(id, hashBody(old), old + 'x', { origin: 'ai', title: 'T' });
    const list = await versions();
    expect(list.length).toBe(before + 1);
    expect(list[0]).toMatchObject({ kind: 'apply', origin: 'ai' });
    expect(list[1].reason).not.toBe('before_apply');
  });

  it('refuses a stale base hash (conflict) and writes nothing', async () => {
    const { b, id, body, versions } = await open();
    const old = await body();
    const n = (await versions()).length;
    expect(() => b.applyBody(id, 'not-the-hash', old + 'x', { origin: 'ai', title: 'T' })).toThrow(expect.objectContaining({ kind: 'conflict' }));
    expect(await body()).toBe(old);
    expect((await versions()).length).toBe(n);
  });

  it('without a version (a reject): the write alone; History off: the write, no version', async () => {
    const { b, id, body, versions } = await open();
    const old = await body();
    const n = (await versions()).length;
    const r = b.applyBody(id, hashBody(old), old + 'y', null);
    expect(r.version).toBeNull();
    expect((await versions()).length).toBe(n);
    const off = await open({ historyLocation: 'broken' });
    const o = await off.body();
    const r2 = off.b.applyBody(off.id, hashBody(o), o + 'z', { origin: 'ai', title: 'T' });
    expect(r2).toMatchObject({ version: null, change: { id: off.id } });
    expect(await off.body()).toBe(o + 'z');
  });

  it('commitApply: an apply version of what is pending, null when nothing is', async () => {
    const { b, call, id, versions } = await open();
    expect(b.commitApply('ai', 'Nothing')).toBeNull();
    await call('doc_set_meta', { id, patch: { synopsis: 'A new synopsis.' } });
    const v = b.commitApply('ai', 'Synopsis replaced') as V;
    expect(v).toMatchObject({ kind: 'apply', title: 'Synopsis replaced', origin: 'ai' });
    expect((await versions())[0].id).toBe(v.id);
  });

  it('history_checkpoint takes before_apply; versions from before M9b read origin null', async () => {
    const { call, id, body } = await open();
    const { hash } = await call<{ hash: string }>('doc_read', { id });
    await call('doc_write', { id, body: (await body()) + 'q', baseHash: hash });
    const v = await call<V>('history_checkpoint', { reason: 'before_apply' });
    expect(v).toMatchObject({ kind: 'checkpoint', reason: 'before_apply', origin: null });
    const all = await call<V[]>('history_list', { id: null });
    expect(all.every((x) => 'origin' in x)).toBe(true);
    expect(all.filter((x) => x.kind !== 'apply').every((x) => x.origin === null)).toBe(true);
  });
});

describe('seed tagged', () => {
  it('the scene holds two tagged notes and two suggestions followed by a tagged point comment; nothing is pending', async () => {
    const b = new MockBackend(() => {}, { tzOffsetMin: 420, seed: 'tagged' });
    await b.handle('project_open', { path: SAMPLE_ROOT });
    const id = b.findId(MOCKUP_SCENE)!;
    const { body } = (await b.handle('doc_read', { id })) as { body: string };
    expect(body).toBe(TAGGED_BODY);
    const spans = scanDialect(body).critic;
    const text = (s: { innerFrom: number; innerTo: number }) => body.slice(s.innerFrom, s.innerTo);
    const comments = spans.filter((s) => s.kind === 'comment');
    expect(comments.map(text).filter((t) => t.startsWith('@ai:'))).toEqual([TAGGED_NOTES[0], TAGGED_NOTES[1], TAGGED_FOLLOWERS[0], TAGGED_FOLLOWERS[1]]);
    expect(comments.filter((c) => !text(c).startsWith('@ai:')).length).toBe(1);
    const subs = spans.filter((s) => s.kind === 'substitute');
    const followed = subs.filter((s) => spans.some((c) => c.kind === 'comment' && c.from === s.to && text(c).startsWith('@ai:')));
    expect(followed.length).toBe(2);
    expect(((await b.handle('history_status', {})) as HistoryStatus).pending).toBe(false);
  });

  it('History: an apply version (origin ai) over a before_apply checkpoint; restoring the one before the apply gives the pre-tag bytes', async () => {
    const b = new MockBackend(() => {}, { tzOffsetMin: 420, seed: 'tagged' });
    await b.handle('project_open', { path: SAMPLE_ROOT });
    const id = b.findId(MOCKUP_SCENE)!;
    const list = (await b.handle('history_list', { id })) as V[];
    expect(list[0]).toMatchObject({ kind: 'apply', title: TAGGED_APPLY_TITLE, origin: 'ai' });
    expect(list[1]).toMatchObject({ kind: 'checkpoint', reason: 'before_apply', origin: null });
    const r = (await b.handle('history_restore', { id, version: list[1].id })) as RestoreResult;
    expect(r.changed.map((c) => c.id)).toEqual([id]);
    expect(((await b.handle('doc_read', { id })) as { body: string }).body).toBe(ANNOTATED_BODY);
  });
});
