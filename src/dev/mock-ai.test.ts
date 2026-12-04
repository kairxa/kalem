import { describe, expect, it } from 'vitest';

import ai from '../../src-tauri/tests/fixtures/contract/ai.json';
import { AI_COMMANDS } from '../lib/ipc/types/ai-commands';
import { AI_MEMORY_PROGRESS } from '../lib/ipc/types/ai-events';
import type { AiMemoryBuilt } from '../lib/ipc/types/AiMemoryBuilt';
import type { AiMemoryEstimate } from '../lib/ipc/types/AiMemoryEstimate';
import type { AiMemoryScope } from '../lib/ipc/types/AiMemoryScope';
import type { AiMemoryStatus } from '../lib/ipc/types/AiMemoryStatus';
import type { AiModelRef } from '../lib/ipc/types/AiModelRef';
import type { AiProviderId } from '../lib/ipc/types/AiProviderId';
import type { AiOverview } from '../lib/ipc/types/AiOverview';
import type { SceneMemory } from '../lib/ipc/types/SceneMemory';
import { MockBackend, MOCKUP_SCENE, SAMPLE_ROOT } from './mock-backend';
import { INSTRUCTION_TOKENS, createAiMock, estimateOf, firstSentence, mcpSnippets, memoryFileText, memoryFromReply, sceneHash, sceneInputOf, sharedBlockOf, statusOf, tokens } from './mock-ai';
import { MOCK_RESOURCES } from './mock-resources';

async function setup(seed: 'mockup' | 'ai-memory' | 'empty' = 'ai-memory', open = true) {
  const events: [string, unknown][] = [];
  const emit = (e: string, p: unknown) => events.push([e, p]);
  const b = new MockBackend(emit, { seed, tzOffsetMin: 7 * 60 }, { resources: MOCK_RESOURCES });
  const mock = createAiMock(b, emit);
  const call = <T,>(cmd: string, args: Record<string, unknown> = {}) => mock.handle(cmd, args) as Promise<T>;
  const app = <T,>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
  if (open) await app('project_open', { path: SAMPLE_ROOT });
  const c = mock.controls as Record<string, (...a: never[]) => unknown>;
  const ctl = c as unknown as {
    connect(p: string, o?: object): void;
    reply(r: object): void;
    replies(l: object[]): void;
    requests(): { kind: string; sceneId?: string; text?: string }[];
    state(): Record<string, unknown>;
    holdBuild(n: number | null): void;
    skipDocs(ids: string[]): void;
    release(): void;
    signin(p: string, o: string): void;
    chatgptAvailable(on: boolean): void;
    model(m: object | null): void;
  };
  return { b, mock, call, app, ctl, events };
}

const rejects = async (p: Promise<unknown>) => p.then(() => null, (e: { kind: string }) => e);
const memFiles = (b: MockBackend) => Object.entries(b.disk()).filter(([k]) => k.startsWith('.kalem/ai/'));
const OLLAMA = { provider: 'ollama', model: 'llama3.2' };

describe('the AI mock: contract parity', () => {
  it('handles every AI command (none is left "not mocked")', async () => {
    const { call } = await setup();
    const args: Record<string, Record<string, unknown>> = {
      ai_settings_set: { patch: {} },
      ai_key_set: { provider: 'anthropic', key: 'k' },
      ai_key_clear: { provider: 'anthropic' },
      ai_signin: { provider: 'openrouter', job: 1 },
      ai_signin_cancel: { job: 1 },
      ai_signout: { provider: 'anthropic' },
      ai_models: { provider: 'ollama', refresh: false },
      ai_test: { model: OLLAMA },
      ai_consent: { provider: 'anthropic' },
      ai_consent_grant: { provider: 'anthropic' },
      ai_consent_revoke: { provider: 'anthropic' },
      ai_memory_estimate: { model: OLLAMA, scope: 'all' },
      ai_memory_build: { model: OLLAMA, scope: 'stale', job: 1 },
      ai_memory_cancel: { job: 1 },
      ai_memory_read: { id: 'nope' },
    };
    for (const cmd of AI_COMMANDS) {
      const e = await rejects(call(cmd, args[cmd] ?? {}));
      expect(e?.kind, cmd).not.toBe('not_implemented');
    }
  });

  it('token estimate passes every ai.json case (astral Han is one, five emoji are two)', () => {
    for (const c of ai.tokens) expect(tokens(c.text), JSON.stringify(c.text)).toBe(c.tokens);
  });

  it('cloud or local follows the ai.json consent rule for the Ollama endpoint', async () => {
    const { call } = await setup();
    for (const c of ai.consent) {
      if (c.endpoint) await call('ai_settings_set', { patch: { ollama_endpoint: c.endpoint } });
      const o = await call<AiOverview>('ai_overview');
      expect(o.providers.find((p) => p.id === c.provider)!.cloud, `${c.provider} ${c.endpoint}`).toBe(c.cloud);
    }
  });

  it('consent: needed for a cloud provider until granted for this project, revoke asks again', async () => {
    const { call } = await setup();
    expect(await call('ai_consent', { provider: 'anthropic' })).toEqual({ provider: 'anthropic', needed: true, granted: [] });
    expect(await call('ai_consent_grant', { provider: 'anthropic' })).toEqual({ provider: 'anthropic', needed: false, granted: ['anthropic'] });
    expect(await call('ai_consent_revoke', { provider: 'anthropic' })).toEqual({ provider: 'anthropic', needed: true, granted: [] });
    expect(await call('ai_consent', { provider: 'ollama' })).toMatchObject({ needed: false });
  });

  it('Ollama on another address asks each project again; the same address keeps the consent', async () => {
    const { call } = await setup();
    const at = (e: string) => call('ai_settings_set', { patch: { ollama_endpoint: e } });
    const needed = async () => (await call<{ needed: boolean }>('ai_consent', { provider: 'ollama' })).needed;
    await at('https://gpu.example.org:11434');
    await call('ai_consent_grant', { provider: 'ollama' });
    await call('ai_consent_grant', { provider: 'anthropic' });
    expect(await needed()).toBe(false);
    await at('https://gpu.example.org:11434');
    expect(await needed()).toBe(false);
    await at('https://other.example.org:11434');
    expect(await needed()).toBe(true);
    expect(await call('ai_consent', { provider: 'anthropic' })).toMatchObject({ needed: false });
  });

  it('consent needs a project', async () => {
    const { call } = await setup('mockup', false);
    expect((await rejects(call('ai_consent', { provider: 'anthropic' })))?.kind).toBe('no_project');
  });

  it('snippets equal ai.json › mcp_snippets for every case', () => {
    for (const c of ai.mcp_snippets) {
      const s = mcpSnippets(c.exe, c.project);
      expect(s.claude_desktop).toBe(c.claude_desktop);
      expect(s.claude_code).toBe(c.claude_code);
      expect(s.codex).toBe(c.codex);
    }
    expect(JSON.parse(mcpSnippets('C:\\a b\\kalem-mcp.exe', 'D:\\x').claude_desktop)).toEqual({ mcpServers: { kalem: { command: 'C:\\a b\\kalem-mcp.exe', args: ['D:\\x'] } } });
  });

  it('mcp info names the open project, or "<project folder>" without one', async () => {
    const withP = await setup();
    expect(await withP.call('ai_mcp_info')).toMatchObject({ exe: 'C:\\Program Files\\kalem\\kalem-mcp.exe', exists: true, project: SAMPLE_ROOT });
    const without = await setup('mockup', false);
    const i = await without.call<{ project: null; claude_code: string }>('ai_mcp_info');
    expect(i.project).toBeNull();
    expect(i.claude_code).toContain('"<project folder>"');
  });
});

describe('the AI mock: keys and sign-in', () => {
  it('ai_key_set validates like Rust: trims, rejects blank, long, spaced, control, chatgpt and ollama', async () => {
    const { call } = await setup();
    for (const key of ['', '   ', 'sk ant', 'a\u0007b', 'x'.repeat(513)]) expect((await rejects(call('ai_key_set', { provider: 'anthropic', key })))?.kind, JSON.stringify(key)).toBe('invalid');
    for (const provider of ['chatgpt', 'ollama']) expect((await rejects(call('ai_key_set', { provider, key: 'k' })))?.kind).toBe('invalid');
    expect(await call('ai_key_set', { provider: 'anthropic', key: '  sk-1  ' })).toMatchObject({ id: 'anthropic', connected: true });
    expect(await call('ai_key_clear', { provider: 'gemini' })).toMatchObject({ connected: false });
  });

  it('no returned value, control or event holds the key (canary over a scripted session)', async () => {
    const { call, ctl, events } = await setup();
    const canary = 'sk-CANARY-123456';
    const out: unknown[] = [];
    out.push(await call('ai_key_set', { provider: 'anthropic', key: canary }));
    out.push(await call('ai_overview'));
    out.push(await call('ai_models', { provider: 'anthropic', refresh: true }));
    out.push(await call('ai_settings_set', { patch: { model: { provider: 'anthropic', model: 'anthropic-large' } } }));
    out.push(await call('ai_consent_grant', { provider: 'anthropic' }));
    out.push(await call('ai_test', { model: { provider: 'anthropic', model: 'anthropic-large' } }));
    out.push(await call('ai_memory_build', { model: { provider: 'anthropic', model: 'anthropic-large' }, scope: 'all', job: 1 }));
    out.push(await call('ai_signout', { provider: 'anthropic' }));
    out.push(ctl.state(), ctl.requests(), events);
    expect(JSON.stringify(out)).not.toContain('CANARY');
    expect(JSON.stringify(Object.entries((await setup()).b.aiState ?? {}))).not.toContain('CANARY');
  });

  it('the overview lists seven providers in enum order, all off but Ollama', async () => {
    const { call } = await setup();
    const o = await call<AiOverview>('ai_overview');
    expect(o.providers.map((p) => p.id)).toEqual(['anthropic', 'openai', 'gemini', 'openrouter', 'chatgpt', 'ollama', 'custom']);
    expect(Object.keys(o.providers[0]).sort()).toEqual(['account', 'available', 'cloud', 'connected', 'endpoint', 'id', 'plan_usage']);
    expect(o.providers.filter((p) => p.connected).map((p) => p.id)).toEqual(['ollama']);
    expect(o.providers[5].endpoint).toBe('http://127.0.0.1:11434');
  });

  it('a bad Ollama endpoint or a blank custom id is invalid, nothing changes', async () => {
    const { call } = await setup();
    for (const e of ['http://host/path', 'ftp://host', 'http://u@host', 'host:11434', 'http://host?x=1']) expect((await rejects(call('ai_settings_set', { patch: { ollama_endpoint: e } })))?.kind, e).toBe('invalid');
    expect((await rejects(call('ai_settings_set', { patch: { add_custom: { provider: 'gemini', id: '  ', context: null } } })))?.kind).toBe('invalid');
    expect((await call<AiOverview>('ai_overview')).providers[5].endpoint).toBe('http://127.0.0.1:11434');
  });

  it('keyless ai_test is no_credentials; a queued failure is the answer', async () => {
    const { call, ctl } = await setup();
    const m = { provider: 'anthropic', model: 'anthropic-small' };
    expect(await call('ai_test', { model: m })).toEqual({ kind: 'failed', failure: 'no_credentials', detail: null });
    ctl.connect('anthropic');
    ctl.reply({ failure: 'usage_limit', detail: '429' });
    expect(await call('ai_test', { model: m })).toEqual({ kind: 'failed', failure: 'usage_limit', detail: '429' });
    expect(await call('ai_test', { model: m })).toEqual({ kind: 'ok', model: 'anthropic-small', ms: 800 });
  });

  it('ChatGPT: signed in without plan usage answers plan_usage_disabled', async () => {
    const { call, ctl } = await setup();
    ctl.connect('chatgpt', { planUsage: false });
    expect(await call('ai_test', { model: { provider: 'chatgpt', model: 'gpt-mock' } })).toMatchObject({ failure: 'plan_usage_disabled' });
  });

  it('sign-in outcomes: ok, no_plan, denied, hold + cancel, unavailable', async () => {
    const { call, ctl } = await setup();
    expect(await call('ai_signin', { provider: 'chatgpt', job: 1 })).toMatchObject({ kind: 'ok', status: { connected: true, account: 'writer@example.com', plan_usage: true } });
    expect(await call('ai_signout', { provider: 'chatgpt' })).toMatchObject({ revoked: true, status: { connected: false } });
    ctl.signin('chatgpt', 'no_plan');
    expect(await call('ai_signin', { provider: 'chatgpt', job: 2 })).toMatchObject({ kind: 'ok', status: { plan_usage: false } });
    await call('ai_signout', { provider: 'chatgpt' });
    ctl.signin('chatgpt', 'denied');
    expect(await call('ai_signin', { provider: 'chatgpt', job: 3 })).toEqual({ kind: 'failed', failure: 'denied', detail: null });
    ctl.signin('chatgpt', 'hold');
    const held = call('ai_signin', { provider: 'chatgpt', job: 4 });
    await call('ai_signin_cancel', { job: 4 });
    expect(await held).toMatchObject({ kind: 'failed', failure: 'cancelled' });
    ctl.signin('openrouter', 'ok');
    expect(await call('ai_signin', { provider: 'openrouter', job: 5 })).toMatchObject({ kind: 'ok', status: { id: 'openrouter', connected: true } });
    expect((await rejects(call('ai_signin', { provider: 'anthropic', job: 6 })))?.kind).toBe('invalid');
    const before = ctl.requests().length;
    ctl.chatgptAvailable(false);
    expect(await call('ai_signin', { provider: 'chatgpt', job: 7 })).toMatchObject({ failure: 'not_available_yet' });
    expect(ctl.requests().length).toBe(before);
  });
});

describe('the AI mock: models', () => {
  it('lists the defaults per provider, the writer’s custom ids last', async () => {
    const { call, ctl } = await setup();
    ctl.connect('anthropic');
    await call('ai_settings_set', { patch: { add_custom: { provider: 'anthropic', id: 'my-model', context: 4096 } } });
    const l = await call<{ models: { id: string; source: string; context: number | null }[]; failure: null }>('ai_models', { provider: 'anthropic', refresh: false });
    expect(l.models.map((m) => [m.id, m.source, m.context])).toEqual([
      ['anthropic-small', 'provider', 32000],
      ['anthropic-large', 'provider', 200000],
      ['my-model', 'custom', 4096],
    ]);
    expect(await call('ai_models', { provider: 'ollama', refresh: false })).toMatchObject({ models: [{ id: 'llama3.2', context: 8192 }] });
    expect(await call('ai_models', { provider: 'chatgpt', refresh: false })).toMatchObject({ failure: 'no_credentials' });
  });

  it('§14 #40: the writer’s own endpoint: set, key, edits, remove', async () => {
    const { call, ctl, mock } = await setup();
    const custom = async () => (await call<AiOverview>('ai_overview')).providers.find((p) => p.id === 'custom')!;
    expect(await custom()).toMatchObject({ connected: false, cloud: true });
    expect((await rejects(call('ai_key_set', { provider: 'custom', key: 'k' })))?.kind).toBe('invalid');
    for (const bad of [{ name: '', base_url: 'http://127.0.0.1:1234/v1' }, { name: 'A', base_url: 'ftp://x' }, { name: 'A\u202Eb', base_url: 'http://127.0.0.1:1' }])
      expect((await rejects(call('ai_settings_set', { patch: { set_endpoint: { ...bad, format: 'openai_chat' } } })))?.kind, JSON.stringify(bad)).toBe('invalid');
    await call('ai_settings_set', { patch: { set_endpoint: { name: ' Studio ', base_url: 'http://127.0.0.1:1234/v1/', format: 'openai_chat' } } });
    expect(await custom()).toMatchObject({ connected: true, cloud: false, name: 'Studio', endpoint: 'http://127.0.0.1:1234/v1', request_url: 'http://127.0.0.1:1234/v1/chat/completions', key_saved: false });
    await call('ai_key_set', { provider: 'custom', key: 'k'.repeat(1280) });
    expect((await custom()).key_saved).toBe(true);
    expect((await rejects(call('ai_key_set', { provider: 'custom', key: 'k'.repeat(1281) })))?.kind).toBe('invalid');
    await call('ai_settings_set', { patch: { set_endpoint: { name: 'Studio', base_url: 'http://127.0.0.1:1234/openai/v1', format: 'openai_chat' } } });
    expect((await custom()).key_saved).toBe(true);
    await call('ai_settings_set', { patch: { set_endpoint: { name: 'Studio', base_url: 'https://llm.example.org/v1', format: 'anthropic_messages' } } });
    expect(await custom()).toMatchObject({ key_saved: false, cloud: true, request_url: 'https://llm.example.org/v1/messages' });
    expect(await call('ai_models', { provider: 'custom', refresh: true })).toMatchObject({ models: [{ id: 'local-model', source: 'provider' }], failure: null });
    await call('ai_settings_set', { patch: { remove_endpoint: true } });
    expect((await custom()).connected).toBe(false);
    (mock.controls as { endpoint(e: object): void }).endpoint({ name: 'Later', baseUrl: 'https://x.example', format: 'gemini_native' });
    expect(await custom()).toMatchObject({ connected: true, available: false });
    expect(await call('ai_models', { provider: 'custom', refresh: true })).toMatchObject({ models: [], failure: 'not_available_yet' });
    ctl.connect('custom');
    expect(await custom()).toMatchObject({ name: 'Studio server', cloud: false });
  });

  it('a failed fetch answers the catalogue rows plus the failure', async () => {
    const { call, ctl, mock } = await setup();
    ctl.connect('gemini');
    (mock.controls as { models(p: string, o: object): void }).models('gemini', { failure: 'network' });
    const l = await call<{ models: { source: string }[]; failure: string }>('ai_models', { provider: 'gemini', refresh: true });
    expect(l.failure).toBe('network');
    expect(l.models.map((m) => m.source)).toEqual(['catalogue', 'catalogue']);
  });
});

describe('the AI mock: story memory', () => {
  it('status of the ai-memory seed: 5 scenes, 3 built, 1 stale, 1 missing, model ollama', async () => {
    const { call } = await setup();
    const s = await call<AiMemoryStatus>('ai_memory_status');
    expect(s).toMatchObject({ scenes: 5, built: 3, stale: 1, missing: 1, model: OLLAMA });
    expect(s.built_at).toMatch(/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\+07:00$/);
  });

  it('every seeded file is in the contract bytes and parses back to the same text', async () => {
    const { b } = await setup();
    const files = memFiles(b);
    expect(files).toHaveLength(4);
    for (const [path, text] of files) {
      const m = JSON.parse(text) as SceneMemory;
      expect(path).toBe(`.kalem/ai/scenes/${m.id}.json`);
      expect(Object.keys(m)).toEqual(['v', 'id', 'hash', 'provider', 'model', 'built', 'summary', 'who', 'where', 'when', 'changes', 'entries', 'tokens']);
      expect(memoryFileText(m)).toBe(text);
      expect(text.endsWith('}\n')).toBe(true);
      expect(text.startsWith('{\n  "v": 1,\n  "id": "')).toBe(true);
    }
  });

  it('the file bytes of a hand-written memory', () => {
    const m: SceneMemory = { v: 1, id: 'abcdefgh', hash: 'h', provider: 'ollama', model: 'llama3.2', built: '2026-10-22T21:14:00+07:00', summary: 'Mara waits.', who: [{ id: 'mara0001' }, { name: 'Kai' }], where: [], when: null, changes: ['x'], entries: ['mara0001'], tokens: { input: 10, output: 5, cached: 0 } };
    expect(memoryFileText(m)).toBe(
      '{\n  "v": 1,\n  "id": "abcdefgh",\n  "hash": "h",\n  "provider": "ollama",\n  "model": "llama3.2",\n  "built": "2026-10-22T21:14:00+07:00",\n  "summary": "Mara waits.",\n  "who": [\n    {\n      "id": "mara0001"\n    },\n    {\n      "name": "Kai"\n    }\n  ],\n  "where": [],\n  "when": null,\n  "changes": [\n    "x"\n  ],\n  "entries": [\n    "mara0001"\n  ],\n  "tokens": {\n    "input": 10,\n    "output": 5,\n    "cached": 0\n  }\n}\n',
    );
  });

  it('estimate: stale scope counts stale + missing, all counts every scene, no request is sent', async () => {
    const { call, ctl } = await setup();
    const stale = await call<AiMemoryEstimate>('ai_memory_estimate', { model: OLLAMA, scope: 'stale' });
    expect(stale).toMatchObject({ scenes: 2, fresh: 3, output_tokens: 600, cloud: false, consent_needed: false, context: 8192 });
    expect(stale.sends).toEqual(['scene_titles', 'scene_text', 'codex_entries']);
    const all = await call<AiMemoryEstimate>('ai_memory_estimate', { model: OLLAMA, scope: 'all' });
    expect(all).toMatchObject({ scenes: 5, fresh: 0, output_tokens: 1500 });
    expect(all.input_tokens).toBeGreaterThan(stale.input_tokens);
    expect(ctl.requests()).toEqual([]);
  });

  it('estimate: cloud needs consent, cost only for a priced model, fits by the model’s context', async () => {
    const { call } = await setup();
    const large = await call<AiMemoryEstimate>('ai_memory_estimate', { model: { provider: 'anthropic', model: 'anthropic-large' }, scope: 'all' });
    expect(large).toMatchObject({ cloud: true, consent_needed: true, fits: true });
    expect(large.cost_usd).toBeCloseTo((large.input_tokens * 3 + large.output_tokens * 15) / 1e6, 10);
    const small = await call<AiMemoryEstimate>('ai_memory_estimate', { model: { provider: 'anthropic', model: 'anthropic-small' }, scope: 'all' });
    expect(small.cost_usd).toBeNull();
    expect(small.fits).toBe(large.book_tokens + 8000 <= 32000);
  });

  it('a stale build sends one request per stale or missing scene and writes exactly those two files', async () => {
    const { call, ctl, b } = await setup();
    const before = Object.fromEntries(memFiles(b));
    const r = await call<AiMemoryBuilt>('ai_memory_build', { model: OLLAMA, scope: 'stale', job: 1 });
    expect(r).toMatchObject({ built: 2, fresh: 3, failed: [], stopped: null, cancelled: false, status: { built: 5, stale: 0, missing: 0 } });
    expect(ctl.requests().map((x) => x.kind)).toEqual(['memory', 'memory']);
    const after = Object.fromEntries(memFiles(b));
    const changed = Object.keys(after).filter((k) => before[k] !== after[k]);
    expect(changed).toHaveLength(2);
    const again = await call<AiMemoryBuilt>('ai_memory_build', { model: OLLAMA, scope: 'stale', job: 2 });
    expect(again).toMatchObject({ built: 0, fresh: 5 });
    expect(ctl.requests()).toHaveLength(2);
  });

  it('the request carries the scene exactly: id, title, blank line, body as stored', async () => {
    const { call, ctl, b } = await setup();
    await call('ai_memory_build', { model: OLLAMA, scope: 'stale', job: 1 });
    const id = b.findId(MOCKUP_SCENE)!;
    const req = ctl.requests().find((x) => x.sceneId === id)!;
    const doc = await b.handle('doc_read', { id }) as { body: string };
    expect(req.text).toBe(`Scene id: ${id}\nTitle: ${MOCKUP_SCENE}\n\n${doc.body}`);
  });

  it('a queued reply is parsed leniently: fenced JSON, ids by title and alias, blank when is null', async () => {
    const { call, ctl, b } = await setup();
    const mara = b.codexList().find((e) => e.title === 'Mara Tanaka') ?? b.codexList().find((e) => e.kind === 'character')!;
    const alias = mara.aliases[0]?.text ?? mara.title;
    ctl.replies([
      { text: `Sure:\n\`\`\`json\n${JSON.stringify({ summary: '  Mara arrives.  ', who: [alias.toUpperCase(), 'Stranger', mara.id], where: [], when: '  ', changes: ['a', 3] })}\n\`\`\`` },
      { text: JSON.stringify({ summary: 'Second.' }) },
    ]);
    const r = await call<AiMemoryBuilt>('ai_memory_build', { model: OLLAMA, scope: 'stale', job: 1 });
    expect(r.built).toBe(2);
    const first = JSON.parse(memFiles(b).map(([, t]) => t).find((t) => t.includes('Mara arrives.'))!) as SceneMemory;
    expect(first.summary).toBe('Mara arrives.');
    expect(first.who).toEqual([{ id: mara.id }, { name: 'Stranger' }]);
    expect(first.when).toBeNull();
    expect(first.changes).toEqual(['a']);
    expect(first.entries).toContain(mara.id);
    expect([...first.entries].sort()).toEqual(first.entries);
  });

  it('non-JSON for one scene fails that scene (bad_response) and the build goes on', async () => {
    const { call, ctl, b } = await setup();
    ctl.replies([{ text: 'not json' }, { text: JSON.stringify({ summary: 'ok' }) }]);
    const r = await call<AiMemoryBuilt>('ai_memory_build', { model: OLLAMA, scope: 'stale', job: 1 });
    expect(r).toMatchObject({ built: 1, failed: [{ failure: 'bad_response' }], stopped: null });
    expect(memFiles(b)).toHaveLength(5);
  });

  it('usage_limit stops the build: scene 1 kept, scene 2 not sent', async () => {
    const { call, ctl } = await setup();
    ctl.replies([{ text: JSON.stringify({ summary: 'one' }) }, { failure: 'usage_limit' }]);
    const r = await call<AiMemoryBuilt>('ai_memory_build', { model: OLLAMA, scope: 'all', job: 1 });
    expect(r).toMatchObject({ built: 1, stopped: 'usage_limit' });
    expect(ctl.requests()).toHaveLength(2);
  });

  it('progress: an event before every scene, then one with id null', async () => {
    const { call, events } = await setup();
    await call('ai_memory_build', { model: OLLAMA, scope: 'stale', job: 7 });
    const prog = events.filter(([e]) => e === AI_MEMORY_PROGRESS).map(([, p]) => p as { job: number; done: number; total: number; id: string | null });
    expect(prog.map((p) => [p.job, p.done, p.total, p.id === null])).toEqual([
      [7, 0, 2, false],
      [7, 1, 2, false],
      [7, 2, 2, true],
    ]);
  });

  it('a cloud build without consent is stopped consent_required and sends nothing', async () => {
    const { call, ctl, b } = await setup();
    ctl.connect('anthropic');
    const before = memFiles(b);
    const r = await call<AiMemoryBuilt>('ai_memory_build', { model: { provider: 'anthropic', model: 'anthropic-large' }, scope: 'all', job: 1 });
    expect(r).toMatchObject({ built: 0, stopped: 'consent_required' });
    expect(ctl.requests()).toEqual([]);
    expect(memFiles(b)).toEqual(before);
  });

  it('a keyless cloud build with consent is stopped no_credentials', async () => {
    const { call } = await setup();
    await call('ai_consent_grant', { provider: 'anthropic' });
    const r = await call<AiMemoryBuilt>('ai_memory_build', { model: { provider: 'anthropic', model: 'anthropic-small' }, scope: 'all', job: 1 });
    expect(r.stopped).toBe('no_credentials');
  });

  it('holdBuild pauses after n scenes; cancel then release ends it cancelled with n files', async () => {
    const { call, ctl, b } = await setup();
    ctl.holdBuild(1);
    const run = call<AiMemoryBuilt>('ai_memory_build', { model: OLLAMA, scope: 'stale', job: 3 });
    await new Promise((r) => setTimeout(r, 10));
    expect((await rejects(call('ai_memory_build', { model: OLLAMA, scope: 'stale', job: 4 })))?.kind).toBe('busy');
    expect((await rejects(call('ai_memory_clear')))?.kind).toBe('busy');
    await call('ai_memory_cancel', { job: 3 });
    ctl.release();
    const r = await run;
    expect(r).toMatchObject({ built: 1, cancelled: true });
    expect(ctl.requests()).toHaveLength(1);
    const paths = Object.keys(b.disk());
    expect(paths).not.toContain(`.kalem/ai/scenes/${b.findId('Cap Pos')}.json`);
    expect((await call<AiMemoryStatus>('ai_memory_status')).stale).toBe(0);
  });

  it('files of ids that are not in the project are removed after a build; a trashed scene’s file stays', async () => {
    const { call, app, b } = await setup();
    const trashed = b.findId('Kai Returns')!;
    await app('node_trash', { id: trashed }).catch(() => app('doc_trash', { id: trashed }));
    const view = b.aiView()!;
    view.files['.kalem/ai/scenes/zzzzzzzz.json'] = '{}\n';
    await call('ai_memory_build', { model: OLLAMA, scope: 'stale', job: 1 });
    const paths = Object.keys(b.disk());
    expect(paths).not.toContain('.kalem/ai/scenes/zzzzzzzz.json');
    expect(paths).toContain(`.kalem/ai/scenes/${trashed}.json`);
  });

  it('a body edit makes exactly that scene stale; a title edit too; a synopsis change does not', async () => {
    const { call, app, b } = await setup();
    const id = b.findId('Platform at Dusk')!;
    const d = await app<{ body: string; hash: string }>('doc_read', { id });
    await app('doc_write', { id, body: d.body + '\nNew line.', baseHash: d.hash });
    expect(await call<AiMemoryStatus>('ai_memory_status')).toMatchObject({ stale: 2, built: 2 });
    await app('doc_set_meta', { id: b.findId('Toko Alat Tulis Kisaragi'), patch: { synopsis: 'x' } });
    expect(await call<AiMemoryStatus>('ai_memory_status')).toMatchObject({ stale: 2, built: 2 });
    await app('node_rename', { id: b.findId('Kai Returns'), title: 'Kai Comes Back' });
    expect(await call<AiMemoryStatus>('ai_memory_status')).toMatchObject({ stale: 3, built: 1 });
  });

  it('second device: a copy of the memory files in another project folder is all built, a stale build sends nothing', async () => {
    const first = await setup();
    await first.call('ai_memory_build', { model: OLLAMA, scope: 'all', job: 1 });
    const second = await setup('ai-memory');
    await second.call('ai_memory_clear');
    for (const [path, text] of memFiles(first.b)) second.b.aiView()!.files[path] = text;
    expect(await second.call<AiMemoryStatus>('ai_memory_status')).toMatchObject({ scenes: 5, built: 5, stale: 0, missing: 0 });
    const r = await second.call<AiMemoryBuilt>('ai_memory_build', { model: OLLAMA, scope: 'stale', job: 1 });
    expect(r.built).toBe(0);
    expect(second.ctl.requests()).toEqual([]);
  });

  it('orphans: a file of an id the project never had goes, a sync conflict copy and a trashed scene’s file stay', async () => {
    const { call, b, app } = await setup();
    const files = b.aiView()!.files;
    const trashed = b.findId('Kai Returns')!;
    await app('node_trash', { id: trashed });
    files['.kalem/ai/scenes/zz0rphan.json'] = '{}\n';
    files[`.kalem/ai/scenes/${trashed}.sync-conflict-20261025-120000-ABCDEFG.json`] = '{}\n';
    await call('ai_memory_build', { model: OLLAMA, scope: 'stale', job: 1 });
    const names = Object.keys(files);
    expect(names).not.toContain('.kalem/ai/scenes/zz0rphan.json');
    expect(names).toContain(`.kalem/ai/scenes/${trashed}.sync-conflict-20261025-120000-ABCDEFG.json`);
    expect(names).toContain(`.kalem/ai/scenes/${trashed}.json`);
  });

  it('a doc the scan left out (an incomplete view) keeps its memory file, and no orphan goes', async () => {
    const { call, b, ctl } = await setup();
    const held = b.findId('Kai Returns')!;
    const files = b.aiView()!.files;
    files['.kalem/ai/scenes/zz0rphan.json'] = '{}\n';
    const before = files[`.kalem/ai/scenes/${held}.json`];
    expect(before).toBeDefined();
    ctl.skipDocs([held]);
    expect(await call<AiMemoryStatus>('ai_memory_status')).toMatchObject({ scenes: 4 });
    await call('ai_memory_build', { model: OLLAMA, scope: 'stale', job: 1 });
    expect(files[`.kalem/ai/scenes/${held}.json`]).toBe(before);
    expect(files['.kalem/ai/scenes/zz0rphan.json']).toBe('{}\n');
    expect(ctl.requests().map((r) => r.sceneId)).not.toContain(held);
    ctl.skipDocs([]);
    await call('ai_memory_build', { model: OLLAMA, scope: 'stale', job: 2 });
    expect(files['.kalem/ai/scenes/zz0rphan.json']).toBeUndefined();
    expect(files[`.kalem/ai/scenes/${held}.json`]).toBeDefined();
  });

  it('read returns the file (stale ones too) or null; clear removes every .kalem/ai/ path', async () => {
    const { call, b } = await setup();
    const id = b.findId(MOCKUP_SCENE)!;
    expect(await call<SceneMemory>('ai_memory_read', { id })).toMatchObject({ id, hash: 'stale0000000000' });
    expect(await call('ai_memory_read', { id: b.findId('Cap Pos') })).toBeNull();
    expect(await call<AiMemoryStatus>('ai_memory_clear')).toMatchObject({ built: 0, missing: 5, model: null });
    expect(memFiles(b)).toEqual([]);
  });

  it('the memory is derived data: History and the tracked files never see it', async () => {
    const { b } = await setup();
    const hist = b.historyRaw();
    expect(JSON.stringify(hist)).not.toContain('.kalem/ai');
  });

  it('the first sentence strips Markdown marks and is at most 80 words', () => {
    expect(firstSentence('*Mara* waited on the **platform**. The ferry did not come.')).toBe('Mara waited on the platform.');
    expect(firstSentence('word '.repeat(200)).split(' ')).toHaveLength(80);
  });

  it('a CRLF scene hashes over its bytes: built until the text changes', async () => {
    const { call, b } = await setup();
    const id = b.findId('Toko Alat Tulis Kisaragi')!;
    const doc = (await b.handle('doc_read', { id })) as { body: string };
    expect(doc.body).toContain('\r\n');
    const m = await call<SceneMemory>('ai_memory_read', { id });
    expect(m.hash).toBe(sceneHash({ title: 'Toko Alat Tulis Kisaragi', body: doc.body }));
  });

  it('the persisted state survives a dump/restore and is cleared by reset', async () => {
    const { b, ctl } = await setup();
    ctl.connect('anthropic');
    ctl.model({ provider: 'anthropic', model: 'anthropic-large' });
    const dump = b.dump();
    const again = new MockBackend(() => {}, { seed: 'ai-memory', tzOffsetMin: 7 * 60 }, { resources: MOCK_RESOURCES });
    const mock2 = createAiMock(again, () => {});
    again.restore(dump, { seed: 'ai-memory', tzOffsetMin: 7 * 60 });
    expect((mock2.controls as { state(): { keys: string[] } }).state().keys).toEqual(['anthropic']);
    again.reset({ seed: 'ai-memory', tzOffsetMin: 7 * 60 });
    expect((mock2.controls as { state(): { keys: string[] } }).state().keys).toEqual([]);
  });
});

describe('the AI mock: ai.json › models and errors (the parts that are the mock’s to honour)', () => {
  type Case = { name: string; provider: string; custom: { provider: string; id: string; context: number | null }[]; expect: { provider: string; models: { id: string; label: string; context: number | null; source: string }[]; failure: string | null } };
  const cases = ai.models as unknown as Case[];

  it('has the table the Rust track filled (so these loops are not empty)', () => {
    expect(cases.length).toBeGreaterThanOrEqual(8);
    expect((ai.errors as unknown[]).length).toBeGreaterThanOrEqual(30);
  });

  for (const c of cases) {
    it(`models: ${c.name}: the provider's rows (or the catalogue's), the writer's custom ids of this provider last`, async () => {
      const { call, ctl, mock } = await setup();
      if (c.provider !== 'ollama') ctl.connect(c.provider);
      for (const custom of c.custom) await call('ai_settings_set', { patch: { add_custom: custom } });
      const ctrl = mock.controls as { models(p: string, l: unknown): void };
      const providerRows = c.expect.models.filter((m) => m.source === 'provider');
      ctrl.models(c.provider, c.expect.failure ? { failure: c.expect.failure } : providerRows);
      const got = await call<{ provider: string; models: { id: string; label: string; context: number | null; source: string }[]; failure: string | null }>('ai_models', { provider: c.provider, refresh: true });
      expect(got.failure).toBe(c.expect.failure);
      const customs = c.expect.models.filter((m) => m.source === 'custom');
      expect(got.models.slice(got.models.length - customs.length)).toEqual(customs);
      if (!c.expect.failure) expect(got.models).toEqual(c.expect.models);
      else expect(got.models.slice(0, got.models.length - customs.length).every((m) => m.source === 'catalogue')).toBe(true);
    });
  }

  it('every failure the errors table maps to can come back as a Test connection answer', async () => {
    const kinds = [...new Set((ai.errors as { failure: string }[]).map((e) => e.failure))];
    expect(kinds.length).toBeGreaterThan(8);
    for (const failure of kinds) {
      const { call, ctl } = await setup();
      ctl.connect('anthropic');
      ctl.reply({ failure });
      expect(await call('ai_test', { model: { provider: 'anthropic', model: 'anthropic-small' } }), failure).toMatchObject({ kind: 'failed', failure });
    }
  });
});

describe('the AI mock: ai.json › memory, status and estimate (the shared bytes and numbers)', () => {
  type Entry = { id: string; kind: string; title: string; aliases: string[] };
  type Scene = { id: string; title: string; body: string };
  const memoryCases = ai.memory as unknown as { name: string; scene: Scene; mentions: string[]; entries: Entry[]; provider: AiProviderId; model: string; built: string; tokens: { input: number; output: number; cached: number }; hash: string; reply: string; file?: string; failure?: string }[];
  const statusCases = ai.status as unknown as { name: string; scenes: Scene[]; files: Record<string, string>; expect: AiMemoryStatus }[];
  const estimateCases = ai.estimate as unknown as { name: string; scenes: Scene[]; entries: Entry[]; logline: string | null; synopsis: string | null; files: Record<string, string>; model: AiModelRef; scope: AiMemoryScope; context: number; price: [number, number] | null; cloud: boolean; consent_needed: boolean; sums: { instructions: number; shared: number; inputs: Record<string, number> }; shared_text: string | null; expect: AiMemoryEstimate }[];

  it('the tables are there', () => {
    expect(memoryCases.length).toBeGreaterThanOrEqual(15);
    expect(statusCases.length).toBeGreaterThanOrEqual(5);
    expect(estimateCases.length).toBeGreaterThanOrEqual(5);
  });

  for (const c of memoryCases) {
    it(`memory: ${c.name}`, () => {
      const got = memoryFromReply(c.reply, { scene: c.scene, entries: c.entries, mentions: c.mentions, provider: c.provider, model: c.model, built: c.built, tokens: c.tokens });
      if (c.failure) {
        expect(got, 'a reply that cannot be read fails the scene (bad_response)').toBeNull();
        return;
      }
      expect(memoryFileText(got!)).toBe(c.file!.replace(c.hash, sceneHash(c.scene)).replace(/,\n {2}"shape": "v1:[0-9a-f]+"/, ''));
    });
  }

  for (const c of statusCases.filter((x) => !x.name.startsWith('§14 #39'))) {
    it(`status: ${c.name}`, () => {
      const hashes = Object.fromEntries(c.scenes.map((s) => [s.id, sceneHash(s)]));
      const files = Object.fromEntries(Object.entries(c.files).map(([id, text]) => [id, text.replace('$HASH', hashes[id] ?? '')]));
      expect(statusOf(c.scenes, files)).toEqual(c.expect);
    });
  }

  for (const c of estimateCases) {
    it(`estimate: ${c.name}`, () => {
      const hashes = Object.fromEntries(c.scenes.map((s) => [s.id, sceneHash(s)]));
      const files = Object.fromEntries(Object.entries(c.files).map(([id, text]) => [id, text.replace('$HASH', hashes[id] ?? '')]));
      expect(INSTRUCTION_TOKENS, 'the instructions').toBe(c.sums.instructions);
      expect(sharedBlockOf(c.entries), 'the entries block, byte for byte').toBe(c.shared_text ?? '');
      expect(tokens(sharedBlockOf(c.entries)), 'the entries block').toBe(c.sums.shared);
      for (const s of c.scenes) expect(tokens(sceneInputOf(s)), `scene ${s.id}`).toBe(c.sums.inputs[s.id]);
      const got = estimateOf({ ...c, files, consentNeeded: c.consent_needed });
      expect({ ...got, cost_usd: got.cost_usd === null ? null : Math.round(got.cost_usd * 1e6) / 1e6 }).toEqual(c.expect);
    });
  }
});
