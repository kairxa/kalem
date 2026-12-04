import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync } from 'svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import { ui } from '../stores/ui.svelte';
import { freshBuild } from './start';
import { aiStore, providerState } from './store.svelte';
import { watchProject } from './project.svelte';
import { FakeAi, deferred, status } from './test/fake-ai';
import { closeProject, openProject } from './test/project';

let ai: FakeAi;

beforeEach(() => {
  ai = new FakeAi().install();
});

afterEach(() => {
  aiStore.reset();
  closeProject();
  ui.toasts = [];
  clearMocks();
  vi.restoreAllMocks();
});

const cmds = () => ai.calls.map((c) => c.cmd).sort();

describe('AI store: what opening Settings › AI reads (DoD #20)', () => {
  it('with a project: overview, mcp info, memory status and one consent', async () => {
    openProject();
    await aiStore.open();
    expect(cmds()).toEqual(['ai_consent', 'ai_mcp_info', 'ai_memory_status', 'ai_overview']);
    expect(ai.of('ai_consent')).toEqual([{ provider: 'anthropic' }]);
    expect(aiStore.memory?.built).toBe(12);
    expect(aiStore.consent?.granted).toEqual([]);
  });

  it('without a project: overview and mcp info only', async () => {
    await aiStore.open();
    expect(cmds()).toEqual(['ai_mcp_info', 'ai_overview']);
    expect(aiStore.memory).toBeNull();
  });

  it("the one consent read names the chosen model's provider", async () => {
    openProject();
    ai.model = { provider: 'ollama', model: 'llama3.2' };
    await aiStore.open();
    expect(ai.of('ai_consent')).toEqual([{ provider: 'ollama' }]);
  });
});

describe('AI store: providers', () => {
  it('row states', () => {
    expect(providerState(status('anthropic'))).toBe('off');
    expect(providerState(status('anthropic', { connected: true }))).toBe('connected');
    expect(providerState(status('chatgpt', { connected: true, plan_usage: false }))).toBe('plan-off');
    expect(providerState(status('chatgpt', { available: false }))).toBe('unavailable');
    expect(providerState(status('ollama'))).toBe('connected');
  });

  it('a saved key is in no state of the store', async () => {
    await aiStore.open();
    const key = 'sk-canary-0123456789';
    await aiStore.setKey('anthropic', key);
    expect(aiStore.provider('anthropic')?.connected).toBe(true);
    expect(JSON.stringify({ ...aiStore, overview: aiStore.overview, models: aiStore.models, consent: aiStore.consent })).not.toContain(key);
  });

  it('a sign-in waits, then saves; cancel answers cancelled with no failure shown', async () => {
    await aiStore.open();
    const gate = deferred();
    ai.signin = async (provider) => {
      await gate.promise;
      return { kind: 'ok', status: status(provider, { connected: true, account: 'me@example.com', plan_usage: true }) };
    };
    const done = aiStore.signIn('chatgpt');
    expect(aiStore.signin?.provider).toBe('chatgpt');
    gate.resolve();
    expect(await done).toBe(true);
    expect(aiStore.signin).toBeNull();
    expect(aiStore.disclosure).toBe(true);
    expect(aiStore.provider('chatgpt')?.account).toBe('me@example.com');

    ai.signin = () => new Promise(() => {});
    const waiting = aiStore.signIn('openrouter');
    await vi.waitFor(() => expect(ai.of('ai_signin')).toHaveLength(2));
    await aiStore.cancelSignin();
    expect(await waiting).toBe(false);
    expect(ai.of('ai_signin_cancel')).toEqual([{ job: ai.of('ai_signin')[1].job }]);
    expect(aiStore.signinFailure).toBeNull();
  });

  it('signed in without plan usage: no plan-usage line until Enable plan usage succeeds', async () => {
    await aiStore.open();
    ai.signin = async (provider) => ({ kind: 'ok', status: status(provider, { connected: true, account: 'me@example.com', plan_usage: false }) });
    expect(await aiStore.signIn('chatgpt')).toBe(true);
    expect(aiStore.disclosure).toBe(false);
    ai.signin = async (provider) => ({ kind: 'ok', status: status(provider, { connected: true, account: 'me@example.com', plan_usage: true }) });
    expect(await aiStore.signIn('chatgpt')).toBe(true);
    expect(aiStore.disclosure).toBe(true);
  });

  it('a failed sign-in is kept for its row', async () => {
    await aiStore.open();
    ai.signin = () => ({ kind: 'failed', failure: 'denied', detail: null });
    expect(await aiStore.signIn('chatgpt')).toBe(false);
    expect(aiStore.signinFailure).toEqual({ provider: 'chatgpt', failure: 'denied', detail: null });
  });

  it('jobs are a counter', () => {
    const a = aiStore.nextJob();
    expect(aiStore.nextJob()).toBe(a + 1);
  });
});

describe('AI store: models', () => {
  it('lists are fetched for usable providers only, once, until a refresh', async () => {
    await aiStore.open();
    await aiStore.setKey('anthropic', 'sk-x');
    await aiStore.loadModels();
    await aiStore.loadModels();
    expect(ai.of('ai_models')).toEqual([
      { provider: 'anthropic', refresh: false },
      { provider: 'ollama', refresh: false },
    ]);
    await aiStore.loadModels(true);
    expect(ai.of('ai_models').slice(2)).toEqual([
      { provider: 'anthropic', refresh: true },
      { provider: 'ollama', refresh: true },
    ]);
    expect(aiStore.contextOf({ provider: 'anthropic', model: 'claude-sonnet' })).toBe(200_000);
  });

  it('options are grouped by provider, the chosen one listed before its list loads', async () => {
    ai.model = { provider: 'anthropic', model: 'claude-old' };
    ai.set('anthropic', { connected: true });
    await aiStore.open();
    const before = aiStore.modelOptions(aiStore.model);
    expect(before.map((o) => o.value)).toEqual(['anthropic:claude-old']);
    await aiStore.loadModels();
    const after = aiStore.modelOptions(aiStore.model);
    expect(after.map((o) => [o.group, o.value])).toEqual([
      ['Anthropic', 'anthropic:claude-old'],
      ['Anthropic', 'anthropic:claude-sonnet'],
      ['Anthropic', 'anthropic:claude-haiku'],
      ['Ollama (on this computer)', 'ollama:llama3.2'],
    ]);
    expect(aiStore.modelOptions(null)[0]).toMatchObject({ value: '', disabled: true });
  });

  it('a key change drops that provider’s cached list', async () => {
    await aiStore.open();
    await aiStore.setKey('anthropic', 'sk-x');
    await aiStore.loadModels();
    await aiStore.clearKey('anthropic');
    expect(aiStore.models.anthropic).toBeUndefined();
  });
});

describe('AI store: building memory', () => {
  it('progress events of its job drive `build`; the answer updates the status', async () => {
    openProject();
    ai.model = { provider: 'ollama', model: 'llama3.2' };
    await aiStore.open();
    const gates = [deferred(), deferred()];
    let n = 0;
    ai.gate = () => gates[n++].promise;
    const done = aiStore.buildMemory(aiStore.model!, 'stale');
    await vi.waitFor(() => expect(aiStore.build).toMatchObject({ done: 0, total: 2, id: 'a' }));
    gates[0].resolve();
    await vi.waitFor(() => expect(aiStore.build).toMatchObject({ done: 1, total: 2, id: 'b' }));
    gates[1].resolve();
    const built = await done;
    expect(built.built).toBe(2);
    expect(aiStore.build).toBeNull();
    expect(aiStore.memory?.stale).toBe(0);
  });

  it('one build at a time', async () => {
    openProject();
    await aiStore.open();
    const gate = deferred();
    ai.gate = () => gate.promise;
    const model = { provider: 'ollama', model: 'llama3.2' } as const;
    const first = aiStore.buildMemory(model, 'all');
    await expect(aiStore.buildMemory(model, 'all')).rejects.toMatchObject({ kind: 'busy' });
    gate.resolve();
    await first;
  });
});

describe('keep-fresh: when it may run, and its toast', () => {
  it('needs keep_fresh, a model, a project and (cloud) the permission', async () => {
    expect(await aiStore.freshReady()).toBeNull();
    openProject();
    expect(await aiStore.freshReady()).toBeNull();
    ai.keepFresh = true;
    aiStore.overview = null;
    expect(await aiStore.freshReady()).toBeNull();
    ai.model = { provider: 'anthropic', model: 'claude-sonnet' };
    aiStore.overview = null;
    expect(await aiStore.freshReady()).toBeNull();
    ai.granted = ['anthropic'];
    aiStore.consent = null;
    aiStore.projectChanged('p2');
    openProject('p2');
    expect(await aiStore.freshReady()).toEqual(ai.model);
  });

  it('a local model needs no permission and reads it not at all', async () => {
    openProject();
    ai.keepFresh = true;
    ai.model = { provider: 'ollama', model: 'llama3.2' };
    expect(await aiStore.freshReady()).toEqual(ai.model);
    expect(ai.of('ai_consent')).toEqual([]);
  });

  it('a failure is one quiet toast; success none', async () => {
    openProject();
    ai.model = { provider: 'ollama', model: 'llama3.2' };
    await aiStore.open();
    await freshBuild(ai.model);
    expect(ui.toasts).toEqual([]);
    expect(ai.of('ai_memory_build')[0]).toMatchObject({ model: ai.model, scope: 'stale' });
    ai.scenes = [{ id: 'a', failure: 'timeout' }];
    await freshBuild(ai.model);
    await freshBuild(ai.model);
    expect(ui.toasts).toHaveLength(1);
    expect(ui.toasts[0]).toMatchObject({ kind: 'info', text: "Story memory couldn't refresh: The provider took too long to answer." });
  });
});

describe('keep-fresh: waiting, resting after failures (M9a review fixes)', () => {
  const OLLAMA = { provider: 'ollama', model: 'llama3.2' } as const;
  const on = async () => {
    openProject();
    ai.keepFresh = true;
    ai.model = { ...OLLAMA };
    await aiStore.open();
  };

  it("'wait' while a build runs or the memory sheet is open (the saved edits wait, they are not dropped)", async () => {
    await on();
    const gate = deferred();
    ai.gate = () => gate.promise;
    const running = aiStore.buildMemory(OLLAMA, 'stale', true);
    expect(await aiStore.freshReady()).toBe('wait');
    gate.resolve();
    await running;
    expect(await aiStore.freshReady()).toEqual(OLLAMA);
    aiStore.sheetOpen = true;
    expect(await aiStore.freshReady()).toBe('wait');
  });

  it('after a failure it rests 5 minutes, then 10; a settings change ends the rest', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    try {
      await on();
      ai.scenes = [{ id: 'a', failure: 'network' }];
      await freshBuild(OLLAMA);
      expect(await aiStore.freshReady()).toBeNull();
      vi.setSystemTime(Date.now() + 5 * 60_000);
      expect(await aiStore.freshReady()).toEqual(OLLAMA);
      await freshBuild(OLLAMA);
      vi.setSystemTime(Date.now() + 5 * 60_000);
      expect(await aiStore.freshReady(), 'the second rest is 10 minutes').toBeNull();
      vi.setSystemTime(Date.now() + 5 * 60_000);
      expect(await aiStore.freshReady()).toEqual(OLLAMA);
      await freshBuild(OLLAMA);
      expect(await aiStore.freshReady()).toBeNull();
      await aiStore.setKeepFresh(true);
      expect(await aiStore.freshReady(), 'a settings change').toEqual(OLLAMA);
      ai.scenes = [{ id: 'a', failure: null }];
      await freshBuild(OLLAMA);
      expect(await aiStore.freshReady(), 'a success').toEqual(OLLAMA);
    } finally {
      vi.useRealTimers();
    }
  });

  it('each kind of failure is toasted once per session; an io rejection in the writer’s words', async () => {
    await on();
    ai.scenes = [{ id: 'a', failure: 'network' }];
    await freshBuild(OLLAMA);
    aiStore.freshResume();
    await freshBuild(OLLAMA);
    expect(ui.toasts).toHaveLength(1);
    const first = ui.toasts[0].id;
    ai.fail = { cmd: 'ai_memory_build', kind: 'io', message: 'D-Bus: org.freedesktop.secrets not provided' };
    aiStore.freshResume();
    await freshBuild(OLLAMA);
    expect(ui.toasts).toHaveLength(1);
    expect(ui.toasts[0].id).not.toBe(first);
    expect(ui.toasts[0].text).toBe("Story memory couldn't refresh: this computer couldn't read or write it. Try again.");
    expect(ui.toasts[0].text).not.toContain('D-Bus');
  });
});

describe('AI store: a sheet build the writer closed the sheet on', () => {
  const OLLAMA = { provider: 'ollama', model: 'llama3.2' } as const;

  it('closing Settings closes the sheet (it does not come back by itself)', () => {
    aiStore.sheetOpen = true;
    aiStore.close();
    expect(aiStore.sheetOpen).toBe(false);
  });

  it('the answer stays in `result`; with the sheet closed a toast says how it ended', async () => {
    openProject();
    await aiStore.open();
    ai.scenes = [
      { id: 'a', failure: null },
      { id: 'b', failure: 'bad_response' },
    ];
    aiStore.sheetOpen = true;
    const built = await aiStore.buildMemory(OLLAMA, 'stale');
    expect(aiStore.result).toEqual(built);
    expect(ui.toasts).toEqual([]);
    aiStore.sheetOpen = false;
    await aiStore.buildMemory(OLLAMA, 'stale');
    expect(ui.toasts).toHaveLength(1);
    expect(ui.toasts[0]).toMatchObject({ kind: 'warn', text: "Story memory: Remembered 1 scene 1 couldn't be read; build again to retry them." });
    ai.scenes = [{ id: 'a', failure: 'usage_limit' }];
    await aiStore.buildMemory(OLLAMA, 'stale');
    expect(ui.toasts.at(-1)?.text).toContain('The build stopped after 0 scenes.');
  });

  it('a quiet build neither keeps a result nor toasts one', async () => {
    openProject();
    await aiStore.open();
    await aiStore.buildMemory(OLLAMA, 'stale', true);
    expect(aiStore.result).toBeNull();
    expect(ui.toasts).toEqual([]);
  });
});

describe('AI store: project switches', () => {
  it('forgets the old project; re-reads while Settings › AI shows', async () => {
    const stop = watchProject();
    openProject('p1');
    flushSync();
    await aiStore.open();
    ai.calls.length = 0;
    openProject('p2');
    flushSync();
    expect(aiStore.memory).toBeNull();
    await vi.waitFor(() => expect(cmds()).toEqual(['ai_consent', 'ai_memory_status']));
    aiStore.close();
    ai.calls.length = 0;
    closeProject();
    flushSync();
    expect(aiStore.memory).toBeNull();
    expect(ai.calls).toEqual([]);
    stop();
  });
});
