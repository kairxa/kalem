import { describe, expect, it } from 'vitest';

import ai from '../../src-tauri/tests/fixtures/contract/ai.json';
import corpus from '../../src-tauri/tests/fixtures/dialect/corpus.json';
import { scanDialect } from '../lib/editor/dialect/scan';
import type { Version } from '../lib/ipc/types/Version';
import { TAGGED_BODY } from './mock-annotated';
import { hashBody, MockBackend, MOCKUP_SCENE, PERF_DOC_TITLE, SAMPLE_ROOT, type SeedName } from './mock-backend';
import { AI_TASK_PROGRESS, DISMISSED_FILE, M9B_COMMANDS, SEED_CANDIDATES, createAiMock, hasPrompt, promptOf, tokens } from './mock-ai';
import { estimateOf, parseReply, planTask, runPlan, type TaskBook } from './mock-ai-run';
import type { SceneMemory } from '../lib/ipc/types/SceneMemory';
import {
  OUTPUT,
  TASK_KINDS,
  codexCandidates,
  commentRanges,
  continuityOk,
  editOk,
  feedbackOk,
  filterEdits,
  findAll,
  noteText,
  parseItems,
  placeItems,
  resolveCites,
  stripComments,
  synopsisText,
  taggedSuggestions,
  unmarkBody,
  unplace,
  type AiPlaceItem,
  type AiTask,
  type AiTaskKind,
  type TaskEntry,
} from './mock-ai-tasks';
import { MOCK_RESOURCES } from './mock-resources';

type V = Version & { origin: string | null };
const OLLAMA = { provider: 'ollama', model: 'llama3.2' };
const LARGE = { provider: 'anthropic', model: 'anthropic-large' };

async function setup(seed: SeedName = 'ai-memory', open = true) {
  const events: [string, unknown][] = [];
  const emit = (e: string, p: unknown) => events.push([e, p]);
  const b = new MockBackend(emit, { seed, tzOffsetMin: 7 * 60 }, { resources: MOCK_RESOURCES });
  const mock = createAiMock(b, emit);
  const call = <T,>(cmd: string, args: Record<string, unknown> = {}) => mock.handle(cmd, args) as Promise<T>;
  const app = <T,>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
  if (open) await app('project_open', { path: SAMPLE_ROOT });
  const ctl = mock.controls as unknown as {
    connect(p: string, o?: object): void;
    reply(r: object): void;
    replies(l: object[]): void;
    requests(): { kind: string; task?: string; sceneId?: string; text?: string; shared?: string; instructions?: string; maxOutput?: number | null }[];
    hold(what: 'task', at?: number): void;
    holdBuild(n: number | null): void;
    release(): void;
    model(m: object | null): void;
    dismissed(): string[];
  };
  const id = (title: string) => b.findId(title)!;
  const body = async (doc: string) => (await app<{ body: string; hash: string }>('doc_read', { id: doc })).body;
  const versions = () => app<V[]>('history_list', { id: null });
  return { b, mock, call, app, ctl, events, id, body, versions };
}

const rejects = async (p: Promise<unknown>) => p.then(() => null, (e: { kind: string }) => e);
type Answer = { state: string; result: Record<string, unknown> | null; failed: { id: string; failure: string }[]; failure: string | null; unreadable: number; input_tokens: number; output_tokens: number };
type Estimate = { requests: number; input_tokens: number; output_tokens: number; context: number; fits: boolean; cost_usd: number | null; cloud: boolean; consent_needed: boolean; missing_sends: string[]; sends: string[]; words: number; entries: number; lore: number; memory_needed: boolean; memory_fresh: boolean; reason: string | null };

const taskOf = (kind: AiTaskKind, doc: string): AiTask =>
  kind === 'synopsis'
    ? { kind, ids: [doc] }
    : kind === 'continuity'
      ? { kind, ids: [doc], range: null }
      : kind === 'feedback'
        ? { kind, id: doc, range: null, focus: null }
        : kind === 'edit'
          ? { kind, id: doc, range: null, instruction: null }
          : kind === 'ask'
            ? { kind, question: 'Where does Mara wait?' }
            : { kind };

const table = <T,>(name: string): T[] => {
  const t = (ai as unknown as Record<string, unknown>)[name];
  expect(Array.isArray(t), `ai.json › ${name} exists`).toBe(true);
  return t as T[];
};

type TBook = {
  title: string;
  logline: string | null;
  synopsis: string | null;
  scenes: { id: string; title: string; body: string; synopsis: string | null }[];
  entries: { id: string; kind: string; title: string; aliases: string[]; disabled?: string[]; summary?: string | null; body?: string; fields?: [string, string][]; link?: boolean }[];
  folders: { id: string; title: string; synopsis: string | null; children: ({ scene: string } | { folder: string })[] }[];
};
type TMemory = { id: string; fresh: boolean; summary: string; who: SceneMemory['who']; where: SceneMemory['where']; when: string | null; changes: string[] };
const entriesOf = (list: TBook['entries']): TaskEntry[] =>
  list.map((e) => ({ id: e.id, kind: e.kind, title: e.title, aliases: [...e.aliases.map((text) => ({ text, disabled: false })), ...(e.disabled ?? []).map((text) => ({ text, disabled: true }))], fields: e.fields ?? [], summary: e.summary ?? null, body: e.body ?? '', link: e.link ?? true }));
function bookOf(b: TBook, memories: TMemory[] = [], dismissed: string[] = []): TaskBook {
  const fresh = new Map<string, SceneMemory>();
  const all = new Map<string, SceneMemory>();
  for (const m of memories) {
    const mem = { v: 1, id: m.id, hash: m.fresh ? 'fresh' : 'stale', provider: 'ollama', model: 'm', built: '', summary: m.summary, who: m.who, where: m.where, when: m.when, changes: m.changes, entries: [], tokens: { input: 0, output: 0, cached: 0 } } as SceneMemory;
    all.set(m.id, mem);
    if (m.fresh) fresh.set(m.id, mem);
  }
  return { title: b.title, logline: b.logline, synopsis: b.synopsis, scenes: b.scenes, entries: entriesOf(b.entries), folders: b.folders, fresh, all, dismissed };
}
const M9A_KINDS = ['scene_titles', 'scene_text', 'codex_entries'] as const;
const noHash = (v: unknown): unknown => JSON.parse(JSON.stringify(v ?? null, (k, x) => (k === 'base_hash' ? 'H' : x)));

describe('M9b: every new command dispatches', () => {
  it('none is left "not mocked", and each needs a project where the contract says so', async () => {
    const { call, id } = await setup();
    const doc = id('Platform at Dusk');
    const args: Record<string, Record<string, unknown>> = {
      ai_task_estimate: { model: OLLAMA, task: taskOf('feedback', doc) },
      ai_task_run: { model: OLLAMA, task: taskOf('feedback', doc), job: 1 },
      ai_task_cancel: { job: 1 },
      ai_place: { doc, baseHash: 'x', items: [], title: 'T' },
      ai_resolve: { doc, baseHash: 'x', body: '', accepted: false, title: 'T' },
      ai_commit: { title: 'T' },
      ai_unmark: { ids: [doc], title: 'T' },
      ai_codex_candidates: {},
      ai_codex_dismiss: { names: [] },
    };
    for (const cmd of M9B_COMMANDS) {
      const e = await rejects(call(cmd, args[cmd] ?? {}));
      expect(e?.kind, cmd).not.toBe('not_implemented');
    }
    const closed = await setup('ai-memory', false);
    for (const cmd of ['ai_task_estimate', 'ai_task_run', 'ai_place', 'ai_unmark', 'ai_codex_candidates', 'ai_codex_dismiss', 'ai_commit']) {
      expect((await rejects(closed.call(cmd, args[cmd])))?.kind, cmd).toBe('no_project');
    }
  });

  it('every task has its prompt resource (src-tauri/resources/ai/<kind>-prompt.v1.txt)', () => {
    for (const k of TASK_KINDS) expect(hasPrompt(k), k).toBe(true);
  });
});

describe('M9b: one door (ai.json › run)', () => {
  it('cloud without consent: stopped consent_required and 0 requests, for every kind', async () => {
    for (const kind of TASK_KINDS) {
      const { call, ctl, id } = await setup();
      ctl.connect('anthropic');
      const a = await call<Answer>('ai_task_run', { model: LARGE, task: taskOf(kind, id('Platform at Dusk')), job: 1 });
      expect([kind, a.state, a.failure]).toEqual([kind, 'stopped', 'consent_required']);
      expect(ctl.requests().filter((r) => r.kind === 'task')).toEqual([]);
    }
  });

  it('a grant lacking a needed kind is consent_required; an M9a grant covers the memory kinds as shown then', async () => {
    const { call, ctl, id } = await setup();
    ctl.connect('anthropic');
    await call('ai_consent_grant', { provider: 'anthropic' });
    const doc = id('Platform at Dusk');
    expect((await call<Answer>('ai_task_run', { model: LARGE, task: taskOf('feedback', doc), job: 1 })).state).toBe('empty');
    const est = await call<Estimate>('ai_task_estimate', { model: LARGE, task: { kind: 'synopsis', ids: [id('Chapter 1: The Last Ferry')] } });
    expect(est).toMatchObject({ consent_needed: true, missing_sends: ['synopses'] });
    expect((await call<Answer>('ai_task_run', { model: LARGE, task: { kind: 'synopsis', ids: [id('Chapter 1: The Last Ferry')] }, job: 2 })).failure).toBe('consent_required');
    await call('ai_consent_grant', { provider: 'anthropic', sends: ['synopses'] });
    expect(await call<Estimate>('ai_task_estimate', { model: LARGE, task: { kind: 'synopsis', ids: [id('Chapter 1: The Last Ferry')] } })).toMatchObject({ consent_needed: false, missing_sends: [] });
    await call('ai_consent_revoke', { provider: 'anthropic' });
    expect(await call<Estimate>('ai_task_estimate', { model: LARGE, task: taskOf('feedback', doc) })).toMatchObject({ consent_needed: true, missing_sends: ['scene_titles', 'scene_text'] });
  });

  it('a Stop that arrives before the job starts: cancelled, nothing sent; the next job of that number runs', async () => {
    const { call, ctl, id } = await setup();
    const doc = id('Platform at Dusk');
    await call('ai_task_cancel', { job: 9 });
    expect(await call<Answer>('ai_task_run', { model: OLLAMA, task: taskOf('feedback', doc), job: 9 })).toMatchObject({ state: 'cancelled', result: null });
    expect(ctl.requests().filter((r) => r.kind === 'task')).toEqual([]);
    expect((await call<Answer>('ai_task_run', { model: OLLAMA, task: taskOf('feedback', doc), job: 9 })).state).not.toBe('cancelled');
    expect(ctl.requests().filter((r) => r.kind === 'task')).toHaveLength(1);
  });

  it('no key: stopped no_credentials, 0 requests; loopback Ollama needs no consent', async () => {
    const { call, ctl, id } = await setup();
    await call('ai_consent_grant', { provider: 'anthropic', sends: ['scene_titles', 'scene_text'] });
    expect(await call<Answer>('ai_task_run', { model: LARGE, task: taskOf('feedback', id('Platform at Dusk')), job: 1 })).toMatchObject({ state: 'stopped', failure: 'no_credentials' });
    expect(ctl.requests()).toEqual([]);
    expect(await call<Estimate>('ai_task_estimate', { model: OLLAMA, task: taskOf('continuity', id('Platform at Dusk')) })).toMatchObject({ cloud: false, consent_needed: false });
  });

  it('oversize against a 4,000-token custom context: context_too_long before sending; Ollama 128 k is budgeted at 32,768', async () => {
    const { call, ctl, id } = await setup('perf');
    ctl.connect('anthropic');
    await call('ai_settings_set', { patch: { add_custom: { provider: 'anthropic', id: 'tiny', context: 4000 } } });
    const tiny = { provider: 'anthropic', model: 'tiny' };
    await call('ai_consent_grant', { provider: 'anthropic', sends: ['scene_titles', 'scene_text'] });
    const doc = id(PERF_DOC_TITLE);
    const est = await call<Estimate>('ai_task_estimate', { model: tiny, task: taskOf('feedback', doc) });
    expect(est).toMatchObject({ fits: false, reason: 'too_long', context: 4000 });
    expect(await call<Answer>('ai_task_run', { model: tiny, task: taskOf('feedback', doc), job: 1 })).toMatchObject({ state: 'failed', failure: 'context_too_long' });
    expect(ctl.requests()).toEqual([]);
    await call('ai_settings_set', { patch: { add_custom: { provider: 'ollama', id: 'big', context: 131072 } } });
    expect((await call<Estimate>('ai_task_estimate', { model: { provider: 'ollama', model: 'big' }, task: taskOf('feedback', doc) })).context).toBe(32768);
  });

  it('a second run rejects busy; a held memory build blocks no task', async () => {
    const { call, ctl, id } = await setup();
    const doc = id('Platform at Dusk');
    ctl.holdBuild(0);
    const build = call('ai_memory_build', { model: OLLAMA, scope: 'all', job: 9 });
    ctl.hold('task');
    const first = call<Answer>('ai_task_run', { model: OLLAMA, task: taskOf('feedback', doc), job: 1 });
    await new Promise((r) => setTimeout(r, 0));
    expect((await rejects(call('ai_task_run', { model: OLLAMA, task: taskOf('feedback', doc), job: 2 })))?.kind).toBe('busy');
    ctl.release();
    expect((await first).state).toBe('empty');
    await build;
  });

  it('Stop during a held reply: cancelled, nothing sent after it, the doc unchanged', async () => {
    const { call, ctl, id, body } = await setup();
    const doc = id('Platform at Dusk');
    const before = await body(doc);
    ctl.hold('task');
    const run = call<Answer>('ai_task_run', { model: OLLAMA, task: taskOf('feedback', doc), job: 5 });
    await new Promise((r) => setTimeout(r, 0));
    await call('ai_task_cancel', { job: 5 });
    expect((await run).state).toBe('cancelled');
    expect(ctl.requests().filter((r) => r.kind === 'task')).toEqual([]);
    expect(await body(doc)).toBe(before);
  });

  it('ai.json › run: every case passes in the mock (state, failure, requests, result, progress, inputs)', async () => {
    type Case = { name: string; book: TBook; memories: TMemory[]; provider: string; model: string | null; custom_context: number | null; key: boolean; consent: null | 'm9a' | string[]; replies: string[]; task: AiTask; inputs: boolean; expect: Record<string, unknown> };
    const cases = table<Case>('run');
    expect(cases.length).toBeGreaterThanOrEqual(12);
    for (const c of cases) {
      const b = bookOf(c.book, c.memories);
      const local = c.provider === 'ollama';
      const context = c.custom_context ?? (local ? 32768 : 200000);
      const p = planTask(b, c.task, { prompt: promptOf, hash: () => 'H', context });
      const replies = [...c.replies];
      const inputs: string[] = [];
      const progress: [number, number, string | null][] = [];
      const lore = b.entries.some((e) => e.kind === 'lore');
      const a = await runPlan(b, p, {
        missing: (sends) => {
          if (local) return [];
          const have: string[] = c.consent === null ? [] : c.consent === 'm9a' ? [...M9A_KINDS, ...(lore ? ['lore_entries'] : [])] : c.consent;
          return sends.filter((k) => !have.includes(k));
        },
        credentials: () => (local || c.key ? null : 'no_credentials'),
        context,
        cancelled: () => false,
        progress: (done, total, id) => progress.push([done, total, id]),
        send: async (r) => {
          inputs.push(r.input);
          return { text: replies.shift() ?? '[]' };
        },
      });
      const e = c.expect;
      expect([c.name, a.state, a.failure, a.unreadable], c.name).toEqual([c.name, e.state, e.failure, e.unreadable]);
      expect(a.failed, c.name).toEqual(e.failed);
      expect(inputs.length, c.name).toBe(e.requests);
      expect(noHash(a.result), c.name).toEqual(noHash(e.result));
      expect(progress, c.name).toEqual(e.progress);
      if (c.inputs) expect(inputs, c.name).toEqual(e.inputs);
    }
  });
});

describe('M9b: the estimate equals the request (ai.json › task_estimate)', () => {
  it('per kind: input tokens = tokens(instructions) + tokens(shared) + tokens(input) of what is sent; an estimate sends nothing', async () => {
    for (const kind of TASK_KINDS) {
      const { call, ctl, id } = await setup();
      const task = taskOf(kind, id('Lanterns on the Water'));
      const est = await call<Estimate>('ai_task_estimate', { model: OLLAMA, task });
      expect(ctl.requests(), kind).toEqual([]);
      if (kind === 'codex') ctl.reply({ text: '[]' });
      await call('ai_task_run', { model: OLLAMA, task, job: 1 });
      const sent = ctl.requests().filter((r) => r.kind === 'task');
      expect(sent.length, kind).toBe(est.requests);
      expect(sent.reduce((n, r) => n + tokens(r.instructions!) + tokens(r.shared ?? '') + tokens(r.text!), 0), kind).toBe(est.input_tokens);
      expect(est.output_tokens, kind).toBe(OUTPUT[kind].expected * est.requests);
      expect(sent.every((r) => r.instructions === promptOf(kind) && r.maxOutput === OUTPUT[kind].cap), kind).toBe(true);
    }
  });

  it('cost: usd for a priced model, null for local; sends, entries and lore counted', async () => {
    const { call, id } = await setup('lore');
    const doc = id(MOCKUP_SCENE);
    const est = await call<Estimate>('ai_task_estimate', { model: LARGE, task: taskOf('continuity', doc) });
    expect(est.cost_usd).toBeCloseTo((est.input_tokens * 3 + est.output_tokens * 15) / 1e6, 10);
    expect(est.sends).toEqual(expect.arrayContaining(['scene_titles', 'scene_text', 'codex_entries', 'lore_entries']));
    expect(est.lore).toBeGreaterThan(0);
    expect(est.entries).toBeGreaterThan(0);
    expect((await call<Estimate>('ai_task_estimate', { model: OLLAMA, task: taskOf('continuity', doc) })).cost_usd).toBeNull();
  });

  it('an edit target over 2,000 words: edit_too_long; codex without memory: memory_needed', async () => {
    const perf = await setup('perf');
    expect(await perf.call<Estimate>('ai_task_estimate', { model: OLLAMA, task: taskOf('edit', perf.id(PERF_DOC_TITLE)) })).toMatchObject({ reason: 'edit_too_long', fits: false });
    const none = await setup('mockup');
    expect(await none.call<Estimate>('ai_task_estimate', { model: OLLAMA, task: { kind: 'codex' } })).toMatchObject({ memory_needed: true, reason: 'no_memory' });
  });

  it('ai.json › task_estimate: every case passes in the mock (the same requests, counted)', () => {
    type Case = { name: string; book: TBook; memories: TMemory[]; task: AiTask; context: number; price: [number, number] | null; cloud: boolean; covered: string[] | null; expect: Record<string, unknown> & { per_request: number[] } };
    const cases = table<Case>('task_estimate');
    expect(cases.length).toBeGreaterThanOrEqual(12);
    for (const c of cases) {
      const b = bookOf(c.book, c.memories);
      const p = planTask(b, c.task, { prompt: promptOf, hash: () => 'H', context: c.context });
      const missing = c.cloud ? p.sends.filter((k) => !(c.covered ?? []).includes(k)) : [];
      const got = estimateOf(p, { context: c.context, price: c.price, cloud: c.cloud, missing });
      const { per_request, ...want } = c.expect;
      expect({ name: c.name, ...got }, c.name).toEqual({ name: c.name, ...want });
      expect(p.requests.map((r) => r.tokens), c.name).toEqual(per_request);
    }
  });
});

describe('M9b: exact requests', () => {
  it('the body is sent without comments; a range is respected; focus and instruction lines', async () => {
    const { call, ctl, id, b } = await setup('tagged');
    const doc = id(MOCKUP_SCENE);
    const body = TAGGED_BODY;
    await call('ai_task_run', { model: OLLAMA, task: { kind: 'feedback', id: doc, range: null, focus: 'pacing' }, job: 1 });
    const [r] = ctl.requests();
    expect(r.text).toBe(`Title: ${MOCKUP_SCENE}\n\n${stripComments(body)}\n\nFocus: pacing`);
    expect(r.text).not.toContain('{>>');
    const start = body.indexOf('Below her');
    const end = body.indexOf('back from.') + 'back from.'.length;
    await call('ai_task_run', { model: OLLAMA, task: { kind: 'edit', id: doc, range: { start, end }, instruction: 'tighten' }, job: 2 });
    expect(ctl.requests()[1].text).toBe(`Title: ${MOCKUP_SCENE}\n\n${stripComments(body.slice(start, end))}\n\nInstruction: tighten`);
    expect(b).toBeTruthy();
  });

  it('continuity: the entries block is identical for two scenes (by id, link: false entries too) and memories of earlier scenes follow', async () => {
    const { call, ctl, id } = await setup('lore');
    await call('ai_task_run', { model: OLLAMA, task: { kind: 'continuity', ids: [id('Platform at Dusk'), id(MOCKUP_SCENE)], range: null }, job: 1 });
    const [a, c] = ctl.requests();
    expect(a.shared).toBe(c.shared);
    const ids = [...a.shared!.matchAll(/^### ([^\t]+)\t/gm)].map((m) => m[1]);
    expect(ids).toEqual([...ids].sort());
    expect(a.text!.startsWith(`Scene id: ${id('Platform at Dusk')}\nTitle: Platform at Dusk\n\n`)).toBe(true);
  });

  it('ChatGPT gets no output cap', async () => {
    const { call, ctl, id } = await setup();
    ctl.connect('chatgpt');
    await call('ai_consent_grant', { provider: 'chatgpt', sends: ['scene_titles', 'scene_text'] });
    await call('ai_task_run', { model: { provider: 'chatgpt', model: 'gpt-mock' }, task: taskOf('feedback', id('Platform at Dusk')), job: 1 });
    expect(ctl.requests().find((r) => r.kind === 'task')!.maxOutput).toBeNull();
  });
});

describe('M9b: reply parsing (reply.rs port; ai.json › replies)', () => {
  const cont = (t: string) => parseItems(t, 12, continuityOk);
  it('fenced JSON, trailing prose, a truncated array (complete items kept), a wrong type, an empty array, prose only, the cap', () => {
    const one = { quote: 'Rain drummed', problem: 'It rained in ch. 1 too.', entries: [] };
    expect(cont('```json\n' + JSON.stringify([one]) + '\n```')).toEqual({ items: [one], unreadable: 0 });
    expect(cont(`Here you go: ${JSON.stringify([one])} Hope it helps.`)?.items).toEqual([one]);
    expect(cont(`[${JSON.stringify(one)}, ${JSON.stringify(one)}, {"quote": "cut`)).toEqual({ items: [one, one], unreadable: 0 });
    expect(cont(JSON.stringify([one, { quote: 3, problem: 'x' }]))).toEqual({ items: [one], unreadable: 1 });
    expect(cont('[]')).toEqual({ items: [], unreadable: 0 });
    expect(cont('I found no problems.')).toBeNull();
    expect(cont(JSON.stringify([{ quote: 1 }]))).toBeNull();
    expect(cont(JSON.stringify(Array.from({ length: 20 }, () => one)))?.items.length).toBe(12);
    expect(parseItems(JSON.stringify([{ quote: '', note: 'A point note.' }]), 8, feedbackOk)?.items.length).toBe(1);
    expect(parseItems(JSON.stringify([{ old: ' ', new: 'x', why: '' }]), 12, editOk)).toBeNull();
  });

  it('a synopsis: one paragraph, cut at 600 on a word (≥ 400 kept), else hard', () => {
    expect(synopsisText('One.\n\nTwo  three.')).toBe('One. Two three.');
    const long = 'word '.repeat(200);
    const s = synopsisText(long)!;
    expect([...s].length).toBeLessThanOrEqual(600);
    expect(s.endsWith('word')).toBe(true);
    const cjk = '雨'.repeat(700);
    expect(synopsisText(cjk)).toBe('雨'.repeat(600));
    expect(synopsisText('   ')).toBeNull();
  });

  it('ai.json › replies: every case passes in the mock', () => {
    type Case = { name: string; kind: AiTaskKind; text: string; context?: { entries?: TBook['entries']; at?: number; body?: string; candidates?: { name: string; scenes: number; snippet: string }[] }; expect: Record<string, unknown> };
    const cases = table<Case>('replies');
    expect(cases.length).toBeGreaterThanOrEqual(25);
    for (const c of cases) {
      const ctx = c.context ?? {};
      if (c.kind === 'synopsis' || c.kind === 'ask') {
        const t = c.kind === 'synopsis' ? synopsisText(c.text) : (c.text.trim() ? c.text.replace(/^[\s]+|[\s]+$/gu, '') : null);
        expect(t === null ? { failure: 'bad_response' } : { text: t }, c.name).toEqual(c.expect);
        continue;
      }
      const b = bookOf({ title: 'T', logline: null, synopsis: null, scenes: [{ id: 'x', title: 'X', body: ctx.body ?? '', synopsis: null }], entries: ctx.entries ?? [], folders: [] });
      const p = { kind: c.kind, requests: [], sends: [], words: 0, entries: 0, lore: 0, memoryNeeded: false, memoryFresh: false, editTooLong: false, keys: [], candidates: ctx.candidates ?? [] };
      const r = { target: c.kind === 'edit' ? 'x' : '', instructions: '', shared: null, input: '', maxOutput: 0, tokens: 0, baseHash: null, at: ctx.at ?? null };
      const got = parseReply(b, p, r, c.text);
      if (!got) {
        expect({ failure: 'bad_response' }, c.name).toEqual(c.expect);
        continue;
      }
      const [g, unreadable] = got;
      const items = g.kind === 'codex' ? { ideas: g.ideas } : { items: (g as { items: unknown[] }).items };
      expect({ ...items, unreadable }, c.name).toEqual(c.expect);
    }
  });
});

describe('M9b: the placer never corrupts a scene (place.rs port; ai.json › place)', () => {
  const note = (anchor: string | null, text: string, at: number | null = null): AiPlaceItem => ({ kind: 'note', anchor, text, at });
  const edit = (old: string, nw: string, why = 'why'): AiPlaceItem => ({ kind: 'edit', old, new: nw, why });

  it('writes the contract forms and keeps the invariant', () => {
    const body = 'Rain drummed on the roof. Mara waited.\n\nThe ferry was late.\n';
    const r = placeItems(body, [note('Mara  waited', 'She left in ch. 1.'), edit('The ferry', 'A ferry', 'Indefinite.'), note(null, 'End note.', body.length)]);
    expect(r.items.map((x) => x.outcome)).toEqual(['placed', 'placed', 'placed']);
    expect(r.body).toBe('Rain drummed on the roof. {==Mara waited==}{>>@ai: She left in ch. 1.<<}.\n\n{~~The ferry~>A ferry~~}{>>@ai: Indefinite.<<} was late.{>>@ai: End note.<<}\n');
    expect(unplace(r.body)).toBe(body);
  });

  it('every outcome: stale, ambiguous (across a paragraph, inside a span), inside_markup (code, a link destination), overlap, unsafe_text', () => {
    const body = 'Mara waited by `the code` and [the map](https://ex.com/the-link).\n\nKai came {==late==}{>>human<<}.\n';
    const out = (items: AiPlaceItem[]) => placeItems(body, items).items.map((x) => x.outcome);
    expect(out([note('not here', 'x')])).toEqual(['stale']);
    expect(out([note('the map). Kai', 'x')])).toEqual(['stale']);
    expect(out([note('the-link', 'x')])).toEqual(['inside_markup']);
    expect(out([note('the code', 'x')])).toEqual(['inside_markup']);
    expect(out([note('late', 'x')])).toEqual(['ambiguous']);
    expect(out([note('Mara waited', 'a'), note('waited by', 'b')])).toEqual(['placed', 'overlap']);
    expect(out([edit('Mara', 'Ma~>ra')])).toEqual(['unsafe_text']);
    expect(out([note('a ==} b', 'x')])).toEqual(['unsafe_text']);
  });

  it('a note’s `<<}` is written `<< }` and its line breaks become spaces', () => {
    const r = placeItems('Mara waited.\n', [note('Mara', 'a <<} b\nc')]);
    expect(r.body).toBe('{==Mara==}{>>@ai: a << } b c<<} waited.\n');
    expect(noteText('x\r\n y')).toBe('x y');
    expect(scanDialect(r.body).critic.map((s) => s.kind)).toEqual(['highlight', 'comment']);
  });

  it('a repeated quote takes the first occurrence after the previous placement; CRLF, a soft break, an em dash and an emoji', () => {
    const body = 'the lantern — 🏮 and the lantern\r\nagain, the lantern.\r\n';
    const r = placeItems(body, [note('and the', 'a'), note('the lantern', 'b')]);
    expect(r.items.map((x) => x.outcome)).toEqual(['placed', 'placed']);
    expect(r.body).toContain('{==and the==}{>>@ai: a<<} lantern\r\nagain, {==the lantern==}');
    expect(placeItems(body, [note('lantern again', 'c')]).body).toContain('{==lantern\r\nagain==}');
    expect(findAll(body, '— 🏮')).toEqual([[12, 16]]);
    expect(unplace(r.body)).toBe(body);
  });

  it('NFC and NFD match each other', () => {
    const body = 'Café Minato at dusk.';
    expect(placeItems(body, [note('Café Minato', 'x')]).items[0].outcome).toBe('placed');
  });

  it('the invariant over every body of the dialect corpus: removing what was placed gives the bytes back, and the spans are the old ones plus the placed ones', () => {
    let placedAny = 0;
    for (const c of corpus.cases) {
      const words = [...c.md.matchAll(/[A-Za-z]{3,}/g)].map((m) => m[0]);
      const items = words.filter((_, i) => i % 3 === 0).slice(0, 4).map((w, i) => (i % 2 ? edit(w, `${w}s`) : note(w, `note ${i} <<} x`)));
      const r = placeItems(c.md, items);
      const n = r.items.filter((x) => x.outcome === 'placed').length;
      placedAny += n;
      expect(unplace(r.body), c.name).toBe(unplace(c.md));
      expect(scanDialect(r.body).critic.length, c.name).toBe(scanDialect(c.md).critic.length + 2 * n);
    }
    expect(placedAny).toBeGreaterThan(20);
  });

  it('unmark removes only tagged comments and the highlights they anchor; human comments stay byte-identical', () => {
    const u = unmarkBody(TAGGED_BODY);
    expect(u.removed).toBe(4);
    expect(u.body).toContain('{==a colour that was not quite orange==}{>>Decide the colour; echo it in ch. 4?<<}');
    expect(u.body).not.toContain('@ai:');
    expect(u.body).toContain('{~~close enough~>near enough~~}');
    expect(taggedSuggestions(TAGGED_BODY)).toBe(2);
    const placed = placeItems('Mara waited.\n', [note('waited', 'x')]).body;
    expect(unmarkBody(placed).body).toBe('Mara waited.\n');
  });

  it('ai.json › place: every case passes in the mock (the exact body and each outcome; the invariant)', () => {
    type Case = { name: string; body: string; items: AiPlaceItem[]; range?: { start: number; end: number }; expect: { body: string; outcomes: string[] } };
    const cases = table<Case>('place');
    expect(cases.length).toBeGreaterThanOrEqual(30);
    for (const c of cases) {
      const r = placeItems(c.body, c.items, undefined, c.range ?? null);
      expect({ name: c.name, body: r.body, outcomes: r.items.map((x) => x.outcome) }).toEqual({ name: c.name, ...c.expect });
      expect(unplace(r.body), c.name).toBe(c.body);
    }
  });
});

describe('M9b: comments are never sent', () => {
  it('CriticMarkup and HTML comments go, everything else stays', () => {
    const body = 'a {==b==}{>>c<<} d <!-- e --> f {++g++}\n\n<!--\nblock\n-->\n';
    expect(stripComments(body)).toBe('a {==b==} d  f {++g++}\n\n\n');
    expect(commentRanges('`{>>x<<}`')).toEqual([]);
  });
});

describe('M9b: edits', () => {
  it('drops an empty old, an over-long new, CriticMarkup or a line break in new, and overlapping pairs (the first wins)', () => {
    const body = 'Mara waited by the water for the ferry.';
    const f = filterEdits(
      [
        { old: '', new: 'x', why: '' },
        { old: 'Mara', new: 'w '.repeat(23), why: '' },
        { old: 'waited', new: 'stood {++x++}', why: '' },
        { old: 'water', new: 'sea\nside', why: '' },
        { old: 'by the water', new: 'at the sea', why: 'a' },
        { old: 'the water for', new: 'x', why: 'b' },
        { old: 'ferry', new: 'boat', why: 'c' },
      ],
      body,
    );
    expect(f.kept.map((e) => e.why)).toEqual(['a', 'c']);
    expect(f.dropped).toBe(5);
  });
});

describe('M9b: Ask cites (cite.rs port; ai.json › cite)', () => {
  const bodies: Record<string, string> = { s1: 'Rain drummed on the platform roof.', s2: 'The ferry was late.' };
  const keys = ['s1', 's2'];
  it('found, not found, an unknown key dropped, the same cite reuses its number', () => {
    const r = resolveCites('It rained [S1 "Rain  drummed"]; the ferry was late [S2 “ferry was late”] [S9 "x"]. Again [S1 "Rain  drummed"], and [S2 "a paraphrase"].', keys, (d) => bodies[d] ?? null);
    expect(r.cites).toEqual([
      { doc: 's1', start: 0, end: 12, quote: 'Rain  drummed', found: true },
      { doc: 's2', start: 4, end: 18, quote: 'ferry was late', found: true },
      { doc: 's2', start: 0, end: 0, quote: 'a paraphrase', found: false },
    ]);
    expect(r.text).toBe('It rained [1]; the ferry was late [2]. Again [1], and [3].');
  });

  it('ai.json › cite: every case passes in the mock', () => {
    type Case = { name: string; answer: string; keys: string[]; bodies: Record<string, string>; expect: { text: string; cites: unknown[] } };
    const cases = table<Case>('cite');
    expect(cases.length).toBeGreaterThanOrEqual(12);
    for (const c of cases) {
      const r = resolveCites(c.answer, c.keys, (d) => c.bodies[d] ?? null);
      expect({ name: c.name, ...r }).toEqual({ name: c.name, ...c.expect });
    }
  });
});

describe('M9b: Codex suggestions (local, free)', () => {
  it('from the ai-memory seed: the exact candidates, 0 requests; a disabled alias and a one-scene name are not candidates', async () => {
    const { call, ctl } = await setup();
    const c = await call<{ name: string; scenes: number; snippet: string }[]>('ai_codex_candidates');
    expect(c.map((x) => x.name)).toEqual(SEED_CANDIDATES);
    expect(c.map((x) => x.scenes)).toEqual([3, 2, 2]);
    expect(c[0].snippet.toLowerCase()).toContain('ticket clerk');
    expect(c[2].snippet.toLowerCase()).toContain('shrine steps');
    expect(c[1].snippet.startsWith('Rain drummed')).toBe(true);
    expect(ctl.requests()).toEqual([]);
  });

  it('dismissals persist across a reload and survive ai_memory_clear; NFC and case do not split a name', async () => {
    const { call, b, ctl } = await setup();
    await call('ai_codex_dismiss', { names: ['CAFÉ MINATO'] });
    expect(ctl.dismissed()).toEqual(['café minato']);
    expect(JSON.parse(b.disk()[DISMISSED_FILE])).toEqual({ v: 1, names: ['café minato'] });
    const dump = b.dump();
    const again = new MockBackend(() => {}, { seed: 'ai-memory', tzOffsetMin: 7 * 60 }, { resources: MOCK_RESOURCES });
    const mock2 = createAiMock(again, () => {});
    again.restore(dump, { seed: 'ai-memory', tzOffsetMin: 7 * 60 });
    expect(((await mock2.handle('ai_codex_candidates', {})) as { name: string }[]).map((x) => x.name)).toEqual(['ticket clerk', 'Shrine Steps']);
    await call('ai_memory_clear');
    expect(b.disk()[DISMISSED_FILE]).toBeDefined();
  });

  it('the rule on its own: a title, an alias or a disabled alias removes a name; ranked by scenes, then name', () => {
    const mem = (names: string[]) => ({ v: 1, id: 'x', hash: 'h', provider: 'ollama', model: 'm', built: '', summary: 's', who: names.map((name) => ({ name })), where: [], when: null, changes: [], entries: [], tokens: { input: 0, output: 0, cached: 0 } }) as never;
    const scenes = [
      { id: 'a', body: 'Old Pier and Zed.', memory: mem(['Zed', 'Old Pier', 'Kisa', 'Alias One']) },
      { id: 'b', body: 'b', memory: mem(['zed', 'old pier', 'Kisa', 'alias one']) },
      { id: 'c', body: 'c', memory: mem(['Old Pier']) },
    ];
    const entries = [{ id: 'e1', kind: 'character', title: 'T', aliases: [{ text: 'kisa', disabled: true }, { text: 'Alias One', disabled: false }], fields: [], summary: '', body: '' }];
    expect(codexCandidates(scenes, entries, []).map((x) => [x.name, x.scenes])).toEqual([
      ['Old Pier', 3],
      ['Zed', 2],
    ]);
  });
});

describe('M9b: placing, resolving, unmarking and committing write through applyBody', () => {
  it('ai_place: one apply version (origin ai) after a before_apply checkpoint when typing was pending; no stats row', async () => {
    const { call, app, id, body, versions, b } = await setup();
    const doc = id('Platform at Dusk');
    const { hash } = await app<{ hash: string }>('doc_read', { id: doc });
    await app('doc_write', { id: doc, body: (await body(doc)) + '\nTyped.\n', baseHash: hash });
    const stats = JSON.stringify(b.session?.pending);
    const cur = await body(doc);
    const r = await call<{ change: { hash: string } | null; version: V | null; items: { outcome: string }[] }>('ai_place', { doc, baseHash: hashBody(cur), items: [{ kind: 'note', anchor: 'Rain drummed', text: 'x', at: null }], title: 'Check continuity' });
    expect(r.items).toEqual([{ index: 0, outcome: 'placed' }]);
    const [apply, before] = await versions();
    expect(apply).toMatchObject({ kind: 'apply', origin: 'ai', title: 'Check continuity' });
    expect(before).toMatchObject({ kind: 'checkpoint', reason: 'before_apply' });
    expect(JSON.stringify(b.session?.pending)).toBe(stats);
    expect((await rejects(call('ai_place', { doc, baseHash: 'stale', items: [], title: 'x' })))?.kind).toBe('conflict');
  });

  it('nothing placed: no write, no version', async () => {
    const { call, id, body, versions } = await setup();
    const doc = id('Platform at Dusk');
    const n = (await versions()).length;
    const r = await call<{ change: unknown; items: { outcome: string }[] }>('ai_place', { doc, baseHash: hashBody(await body(doc)), items: [{ kind: 'note', anchor: 'nowhere', text: 'x', at: null }], title: 'T' });
    expect(r).toMatchObject({ change: null, version: null, items: [{ index: 0, outcome: 'stale' }] });
    expect((await versions()).length).toBe(n);
  });

  it('ai_resolve: accept is an apply version, reject none; ai_commit; ai_unmark is one version for a folder', async () => {
    const { call, id, body, versions } = await setup('tagged');
    const doc = id(MOCKUP_SCENE);
    const n = (await versions()).length;
    const accepted = TAGGED_BODY.replace(/\{~~close enough~>near enough~~\}\{>>[^<]*<<\}/, 'near enough');
    const a = await call<{ version: V | null }>('ai_resolve', { doc, baseHash: hashBody(TAGGED_BODY), body: accepted, accepted: true, title: 'Accepted AI suggestion' });
    expect(a.version).toMatchObject({ kind: 'apply', origin: 'ai', title: 'Accepted AI suggestion' });
    const rejected = accepted.replace(/\{~~like it owed him money~>as if it owed him money~~\}\{>>[^<]*<<\}/, 'like it owed him money');
    expect((await call<{ version: V | null }>('ai_resolve', { doc, baseHash: hashBody(accepted), body: rejected, accepted: false, title: 'x' })).version).toBeNull();
    expect((await versions()).length).toBe(n + 1);
    const u = await call<{ removed: number; version: V | null; changes: { id: string }[] }>('ai_unmark', { ids: [id('Chapter 1: The Last Ferry')], title: 'Removed AI notes' });
    expect(u).toMatchObject({ removed: 2, changes: [{ id: doc }], version: { kind: 'apply', origin: 'ai' } });
    expect(await body(doc)).not.toContain('@ai:');
    expect(await call('ai_commit', { title: 'Nothing' })).toBeNull();
  });
});

describe('M9b: batches and progress', () => {
  it('a chapter synopsis batch reports progress per target and once at the end; a usage_limit mid-run stops with finished targets kept', async () => {
    const { call, ctl, id, events } = await setup();
    const ids = [id('Platform at Dusk'), id('Toko Alat Tulis Kisaragi'), id(MOCKUP_SCENE)];
    ctl.replies([{ text: 'First.' }, { failure: 'usage_limit' }]);
    const a = await call<Answer>('ai_task_run', { model: OLLAMA, task: { kind: 'synopsis', ids }, job: 3 });
    expect(a.state).toBe('stopped');
    expect(a.failure).toBe('usage_limit');
    expect((a.result as { items: { id: string }[] }).items.map((x) => x.id)).toEqual([ids[0]]);
    const prog = events.filter(([e]) => e === AI_TASK_PROGRESS).map(([, p]) => p as { done: number; total: number; id: string | null });
    expect(prog.map((p) => [p.done, p.id])).toEqual([
      [0, ids[0]],
      [1, ids[1]],
      [1, null],
    ]);
  });

  it('a per-scene bad_response is listed and the batch goes on: partial', async () => {
    const { call, ctl, id } = await setup();
    const ids = [id('Platform at Dusk'), id(MOCKUP_SCENE)];
    ctl.replies([{ text: 'not json' }, { text: JSON.stringify([{ quote: 'The ferry was late', problem: 'x', entries: [] }]) }]);
    const a = await call<Answer>('ai_task_run', { model: OLLAMA, task: { kind: 'continuity', ids, range: null }, job: 1 });
    expect(a.state).toBe('partial');
    expect(a.failed).toEqual([{ id: ids[0], failure: 'bad_response' }]);
    expect((a.result as { docs: { doc: string }[] }).docs.map((d) => d.doc)).toEqual([ids[1]]);
  });
});
