import { describe, expect, it, vi } from 'vitest';

import table from '../../src-tauri/tests/fixtures/contract/revision.json';
import type { BinderNode } from '../lib/ipc/types/BinderNode';
import type { Diff } from '../lib/ipc/types/Diff';
import type { ProjectSnapshot } from '../lib/ipc/types/ProjectSnapshot';
import type { RevisionEnded } from '../lib/ipc/types/RevisionEnded';
import type { RevisionMarks } from '../lib/ipc/types/RevisionMarks';
import type { RevisionStatus } from '../lib/ipc/types/RevisionStatus';
import { REVISIONS_CHANGED } from '../lib/ipc/types/events';
import { MOCKUP_SCENE, MockBackend, PERF_DOC_TITLE, SAMPLE_ROOT, type SeedName } from './mock-backend';
import { MOCK_RESOURCES } from './mock-resources';
import { timing } from '../lib/testing/timing';
import type { CompileResult } from '../lib/ipc/types/CompileResult';
import { defaultPreset } from './mock-compile';
import { diffTexts } from './mock-diff';
import { paragraphSet, revisionMarks, rules, type RoundInput } from './mock-revision';

interface Case {
  name: string;
  rounds: { n: number; this: string | null; others: string[] }[];
  body: string;
  want: [number, number, number][];
}
const cases = (table as unknown as { marks: Case[] }).marks;

const run = (c: Case) =>
  revisionMarks(
    c.body,
    c.rounds.map((r): RoundInput => ({ n: r.n, thisText: r.this, others: paragraphSet(r.others) })),
  ).map((m) => [m.from, m.to, m.round]);

function setup(seed: SeedName = 'mockup') {
  const events: [string, unknown][] = [];
  const b = new MockBackend((e, p) => events.push([e, p]), { seed, tzOffsetMin: 420 }, { resources: MOCK_RESOURCES });
  const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
  return { b, call, events };
}

async function opened(seed: SeedName = 'mockup') {
  const s = setup(seed);
  const snap = await s.call<ProjectSnapshot>('project_open', { path: SAMPLE_ROOT });
  s.events.length = 0;
  return { ...s, snap };
}

const find = (n: BinderNode, title: string): BinderNode | undefined => (n.title === title ? n : n.children.map((c) => find(c, title)).find(Boolean));
const slice = (body: string, m: { from: number; to: number }) => body.slice(m.from, m.to);
const docRead = async (call: ReturnType<typeof setup>['call'], id: string) => (await call<{ body: string; hash: string }>('doc_read', { id }));

describe('mock revision_marks: the shared table', () => {
  it('has at least the cases the contract names', () => {
    expect(cases.length).toBeGreaterThanOrEqual(10);
  });

  it.each(cases.map((c) => [c.name, c] as const))('%s', (_name, c) => {
    expect(run(c)).toEqual(c.want);
  });

  it('every case yields sorted, disjoint, non-empty marks', () => {
    for (const c of cases) {
      const marks = run(c);
      marks.forEach(([from, to], i) => {
        expect(to, c.name).toBeGreaterThan(from);
        if (i) expect(from, c.name).toBeGreaterThanOrEqual(marks[i - 1][1]);
      });
    }
  });
});

describe('mock revision_marks: mutation checks (each rule off must fail a table case)', () => {
  const failing = (rule: keyof typeof rules) => {
    rules[rule] = false;
    try {
      return cases.filter((c) => JSON.stringify(run(c)) !== JSON.stringify(c.want)).map((c) => c.name);
    } finally {
      rules[rule] = true;
    }
  };

  it('the moved-paragraph rule off fails a case', () => {
    expect(failing('moved').length).toBeGreaterThanOrEqual(1);
  });
  it('comments not stripped fails a case', () => {
    expect(failing('stripComments').length).toBeGreaterThanOrEqual(1);
  });
  it('the oldest round winning fails a case', () => {
    expect(failing('newestWins').length).toBeGreaterThanOrEqual(1);
  });
});

describe('mock revision_start / revision_status', () => {
  it('seed mockup has no round', async () => {
    const { call } = await opened();
    expect(await call<RevisionStatus>('revision_status')).toEqual({ rounds: [], current: null });
  });

  it('writes round 1 with the body of every manuscript doc, byte for byte, and round.yaml', async () => {
    const { call, b, snap } = await opened();
    const lantern = find(snap.tree.manuscript, MOCKUP_SCENE)!;
    const status = await call<RevisionStatus>('revision_start');
    expect(status.current).toBe(1);
    expect(status.rounds[0]).toMatchObject({ n: 1 });
    expect(status.rounds[0].started).toMatch(/^2026-10-22T\d\d:\d\d:\d\d\+07:00$/);
    const disk = b.disk();
    const docs: BinderNode[] = [];
    const walk = (n: BinderNode) => (n.kind === 'doc' ? docs.push(n) : n.children.forEach(walk));
    walk(snap.tree.manuscript);
    for (const d of docs) expect(disk[`.kalem/revisions/r1/${d.id}.md`], d.title).toBe((await docRead(call, d.id)).body);
    expect(disk[`.kalem/revisions/r1/${lantern.id}.md`]).toContain('like it owed him money');
    expect(disk['.kalem/revisions/r1/round.yaml']).toBe(`round: 1\nstarted: ${status.rounds[0].started}\ndocs: ${docs.length}\n`);
    expect(status.rounds[0].docs).toBe(docs.length);
  });

  it('leaves the trash, the Codex and research notes out of a round', async () => {
    const { call, b, snap } = await opened('research');
    await call('revision_start');
    const files = Object.keys(b.disk()).filter((k) => k.startsWith('.kalem/revisions/r1/') && k.endsWith('.md'));
    const trashed = snap.tree.trash[0].id;
    const entry = b.codexList()[0].id;
    const note = (await call<{ items: { id: string | null; kind: string }[] }>('research_list')).items.find((i) => i.kind === 'note')!.id!;
    for (const id of [trashed, entry, note]) expect(files).not.toContain(`.kalem/revisions/r1/${id}.md`);
  });

  it('counts up: the next start is round 2 and the status lists both, oldest first', async () => {
    const { call } = await opened();
    await call('revision_start');
    const s = await call<RevisionStatus>('revision_start');
    expect(s.rounds.map((r) => r.n)).toEqual([1, 2]);
    expect(s.current).toBe(2);
  });

  it('a body typed before the start is in the baseline, one typed after it is not', async () => {
    const { call, b, snap } = await opened();
    const id = find(snap.tree.manuscript, MOCKUP_SCENE)!.id;
    const r = await docRead(call, id);
    await call('doc_write', { id, body: `${r.body}Typed before.\n`, baseHash: r.hash });
    await call('revision_start');
    const r2 = await docRead(call, id);
    await call('doc_write', { id, body: `${r2.body}Typed after.\n`, baseHash: r2.hash });
    expect(b.disk()[`.kalem/revisions/r1/${id}.md`]).toContain('Typed before.');
    expect(b.disk()[`.kalem/revisions/r1/${id}.md`]).not.toContain('Typed after.');
  });
});

describe('mock revision_end', () => {
  it('takes a before_revision_end checkpoint that holds the rounds, then removes them', async () => {
    const { call, b } = await opened('revised');
    expect(Object.keys(b.disk()).some((k) => k.startsWith('.kalem/revisions/r2/'))).toBe(true);
    const r = await call<RevisionEnded>('revision_end');
    expect(r.status).toEqual({ rounds: [], current: null });
    expect(r.checkpoint).toMatchObject({ kind: 'checkpoint', reason: 'before_revision_end' });
    expect(b.historyRaw().at(-1)!.reason).toBe('before_revision_end');
    expect(Object.keys(b.disk()).filter((k) => k.startsWith('.kalem/revisions/'))).toEqual([]);
    await call('history_restore', { id: null, version: r.checkpoint!.id });
    expect((await call<RevisionStatus>('revision_status')).rounds.map((x) => x.n)).toEqual([1, 2]);
  });

  it('with history off still ends, and the checkpoint is null', async () => {
    const b = new MockBackend(() => {}, { seed: 'revised', tzOffsetMin: 420, historyLocation: 'broken' }, { resources: MOCK_RESOURCES });
    await b.handle('project_open', { path: SAMPLE_ROOT });
    const r = (await b.handle('revision_end')) as RevisionEnded;
    expect(r.checkpoint).toBeNull();
    expect(r.status.current).toBeNull();
  });

  it('with no round does nothing and takes no checkpoint', async () => {
    const { call, b } = await opened();
    const before = b.historyRaw().length;
    expect(await call<RevisionEnded>('revision_end')).toEqual({ checkpoint: null, status: { rounds: [], current: null } });
    expect(b.historyRaw()).toHaveLength(before);
  });
});

describe('mock revision_marks on the seeds', () => {
  const lanternsMarks = async (seed: SeedName = 'revised') => {
    const s = await opened(seed);
    const id = find(s.snap.tree.manuscript, MOCKUP_SCENE)!.id;
    const body = (await docRead(s.call, id)).body;
    const r = await s.call<RevisionMarks>('revision_marks', { id, body });
    return { ...s, id, body, r };
  };

  it('colours "like it owed him money" with round 2 and the first sentence of paragraph 5 with round 1', async () => {
    const { r, body } = await lanternsMarks();
    expect(r.rounds).toEqual([1, 2]);
    const round2 = r.marks.filter((m) => m.round === 2).map((m) => slice(body, m));
    expect(round2).toEqual(['like it owed him money']);
    const round1 = r.marks.filter((m) => m.round === 1).map((m) => slice(body, m));
    expect(round1).toHaveLength(1);
    expect(round1[0]).toContain('He smelled of diesel');
  });

  it('leaves the moved paragraph 4 plain', async () => {
    const { r, body } = await lanternsMarks();
    const at = body.indexOf('She didn’t turn.');
    expect(at).toBeGreaterThan(0);
    for (const m of r.marks) expect(m.to <= at || m.from >= at + 100).toBe(true);
  });

  it('colours text typed after the round, and a doc with the baseline unchanged has no marks', async () => {
    const { call, snap, id, body } = await lanternsMarks();
    const typed = body.replace('caught.\n', 'caught. Slowly.\n');
    const r = await call<RevisionMarks>('revision_marks', { id, body: typed });
    expect(r.marks.map((m) => slice(typed, m))).toContain(' Slowly.');
    const other = find(snap.tree.manuscript, 'Platform at Dusk')!.id;
    const plat = await docRead(call, other);
    expect((await call<RevisionMarks>('revision_marks', { id: other, body: plat.body })).marks).toEqual([]);
  });

  it('gives no marks without a round, and none for the trash, a Codex entry or a research note', async () => {
    const { call, b, snap } = await opened('revised');
    const trashed = snap.tree.trash[0].id;
    const entry = b.codexList()[0].id;
    const note = (await call<{ items: { id: string | null; kind: string }[] }>('research_list')).items.find((i) => i.kind === 'note')!.id!;
    for (const id of [trashed, entry, note]) expect(await call<RevisionMarks>('revision_marks', { id, body: 'Some text.\n' }), id).toEqual({ id, rounds: [], marks: [] });
    const none = await opened();
    const id = find(none.snap.tree.manuscript, MOCKUP_SCENE)!.id;
    expect((await none.call<RevisionMarks>('revision_marks', { id, body: 'x' })).marks).toEqual([]);
  });

  it('rejects an unknown id as not_found', async () => {
    const { call } = await opened('revised');
    await expect(call('revision_marks', { id: 'nosuchid', body: '' })).rejects.toMatchObject({ kind: 'not_found' });
  });

  it('compares only the newest four rounds', async () => {
    const { call, snap } = await opened();
    const id = find(snap.tree.manuscript, MOCKUP_SCENE)!.id;
    for (let i = 0; i < 5; i++) await call('revision_start');
    expect((await call<RevisionMarks>('revision_marks', { id, body: 'x' })).rounds).toEqual([2, 3, 4, 5]);
  });

  it('marks both rounds on the 60 KB scene', async () => {
    const { call, snap } = await opened('perf-revised');
    const id = find(snap.tree.manuscript, PERF_DOC_TITLE)!.id;
    const body = (await docRead(call, id)).body;
    expect(body.length).toBeGreaterThan(58_000);
    const r = await call<RevisionMarks>('revision_marks', { id, body });
    expect(r.marks.length).toBeGreaterThan(60);
    expect(r.marks.some((m) => m.round === 1) && r.marks.some((m) => m.round === 2)).toBe(true);
  });

  timing('answers in 60 ms or less on the 60 KB scene with two rounds', async () => {
    const { call, snap } = await opened('perf-revised');
    const id = find(snap.tree.manuscript, PERF_DOC_TITLE)!.id;
    const body = (await docRead(call, id)).body;
    await call('revision_marks', { id, body });
    let ms = Infinity;
    let r!: RevisionMarks;
    for (let i = 0; i < 12; i++) {
      const t0 = performance.now();
      r = await call<RevisionMarks>('revision_marks', { id, body });
      ms = Math.min(ms, performance.now() - t0);
    }
    // eslint-disable-next-line no-console
    console.log(`revision_marks 60 KB, 2 rounds: ${ms.toFixed(1)} ms (best of 12), ${r.marks.length} marks (round 1: ${r.marks.filter((m) => m.round === 1).length})`);
    expect(ms).toBeLessThanOrEqual(60);
  });
});

describe('mock revision_compare', () => {
  it('is the diff of the round-2 baseline with the body on disk', async () => {
    const { call, b, snap } = await opened('revised');
    const id = find(snap.tree.manuscript, MOCKUP_SCENE)!.id;
    const baseline = b.disk()[`.kalem/revisions/r2/${id}.md`];
    const body = (await docRead(call, id)).body;
    for (const g of ['word', 'char'] as const) expect(await call<Diff>('revision_compare', { id, round: 2, granularity: g })).toEqual(diffTexts(baseline, body, g));
    const d = await call<Diff>('revision_compare', { id, round: 2, granularity: 'word' });
    expect(d.ops.filter((o) => o.kind === 'insert').map((o) => o.text)).toContain('like it owed him money');
  });

  it('compares a doc that had no baseline with an empty text', async () => {
    const { call, snap } = await opened('revised');
    await call('revision_start');
    const created = await call<{ id: string }>('node_create', { parent: snap.tree.manuscript.id, kind: 'doc', title: 'Fresh' });
    const r = await docRead(call, created.id);
    await call('doc_write', { id: created.id, body: 'Brand new text.\n', baseHash: r.hash });
    const d = await call<Diff>('revision_compare', { id: created.id, round: 3, granularity: 'word' });
    expect(d.ops).toEqual([{ kind: 'insert', text: 'Brand new text.\n' }]);
  });

  it('answers not_found for an unknown round or doc and invalid for a folder', async () => {
    const { call, snap } = await opened('revised');
    const id = find(snap.tree.manuscript, MOCKUP_SCENE)!.id;
    await expect(call('revision_compare', { id, round: 9, granularity: 'word' })).rejects.toMatchObject({ kind: 'not_found' });
    await expect(call('revision_compare', { id: 'nosuchid', round: 2, granularity: 'word' })).rejects.toMatchObject({ kind: 'not_found' });
    await expect(call('revision_compare', { id: snap.tree.manuscript.id, round: 2, granularity: 'word' })).rejects.toMatchObject({ kind: 'invalid' });
  });
});

describe('mock revision: another device', () => {
  it('externalRound adds round 3 and sends REVISIONS_CHANGED with the new status after the debounce', async () => {
    const { b, events, call } = await opened('revised');
    vi.useFakeTimers();
    try {
      b.externalRound(3, { x: 'baseline' }, '2026-10-22T20:00:00+07:00');
      expect(events.filter(([e]) => e === REVISIONS_CHANGED)).toHaveLength(0);
      await vi.advanceTimersByTimeAsync(300);
    } finally {
      vi.useRealTimers();
    }
    const sent = events.filter(([e]) => e === REVISIONS_CHANGED);
    expect(sent).toHaveLength(1);
    expect((sent[0][1] as RevisionStatus).current).toBe(3);
    expect((await call<RevisionStatus>('revision_status')).rounds.map((r) => r.n)).toEqual([1, 2, 3]);
    expect(b.disk()['.kalem/revisions/r3/x.md']).toBe('baseline');
  });

  it('externalRound with null baselines removes the round', async () => {
    const { b, call } = await opened('revised');
    b.externalRound(2, null, undefined, 0);
    expect((await call<RevisionStatus>('revision_status')).current).toBe(1);
  });
});

describe('mock revision_marks: holding', () => {
  it('holdRevisionMarks keeps the answer back, computed from the body sent, until released', async () => {
    const { b, call, snap } = await opened('revised');
    const id = find(snap.tree.manuscript, MOCKUP_SCENE)!.id;
    const body = (await docRead(call, id)).body;
    b.holdRevisionMarks(true);
    let done = false;
    const pending = call<RevisionMarks>('revision_marks', { id, body }).then((r) => ((done = true), r));
    await new Promise((r) => setTimeout(r, 10));
    expect(done).toBe(false);
    expect(b.revisionMarksCalls().map((c) => c.id)).toEqual([id]);
    b.holdRevisionMarks(false);
    expect((await pending).marks.length).toBeGreaterThan(0);
  });
});

describe('mock revision_marks: releasing one', () => {
  it('releaseOneRevisionMarks answers the oldest held call only', async () => {
    const { b, call, snap } = await opened('revised');
    const id = find(snap.tree.manuscript, MOCKUP_SCENE)!.id;
    const body = (await docRead(call, id)).body;
    b.holdRevisionMarks(true);
    const done: string[] = [];
    const first = call<RevisionMarks>('revision_marks', { id, body: body + ' a' }).then(() => done.push('a'));
    const second = call<RevisionMarks>('revision_marks', { id, body: body + ' b' }).then(() => done.push('b'));
    await new Promise((r) => setTimeout(r, 10));
    expect(b.releaseOneRevisionMarks()).toBe(true);
    await first;
    expect(done).toEqual(['a']);
    b.holdRevisionMarks(false);
    await second;
    expect(done).toEqual(['a', 'b']);
    expect(b.releaseOneRevisionMarks()).toBe(false);
  });
});

describe('mock compile ignores the rounds', () => {
  it.each(['md', 'html', 'docx', 'epub', 'pdf'] as const)('%s: the result is the same with and without rounds', async (format) => {
    const preset = defaultPreset(format);
    const plain = await opened('research');
    const revised = await opened('revised');
    const a = await plain.call<CompileResult>('compile', { preset, path: `/tmp/out/a.${format}` });
    const b = await revised.call<CompileResult>('compile', { preset, path: `/tmp/out/a.${format}` });
    expect({ ...b, ms: 0 }).toEqual({ ...a, ms: 0 });
    expect(revised.b.compiled[0].docIds).toEqual(plain.b.compiled[0].docIds);
  });
});
