import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { TestBackend } from '../test/mock-adapter';
import type { WorkerRequest, WorkerResponse } from '../writing/grammarWorker';

type Mode = 'ready' | 'fail-init';

class FakeWorker {
  static instances: FakeWorker[] = [];
  static inits: Mode[] = [];
  onmessage: ((event: MessageEvent<WorkerResponse>) => void) | null = null;
  onerror: ((event: ErrorEvent) => void) | null = null;
  onmessageerror: (() => void) | null = null;
  posted: WorkerRequest[] = [];
  terminated = false;

  constructor() {
    FakeWorker.instances.push(this);
  }

  postMessage(req: WorkerRequest): void {
    this.posted.push(req);
    if (req.type !== 'init') return;
    const mode = FakeWorker.inits.shift() ?? 'ready';
    const reply: WorkerResponse = mode === 'ready' ? { type: 'ready' } : { type: 'error', message: 'bad pack' };
    queueMicrotask(() => this.reply(reply));
  }

  reply(msg: WorkerResponse): void {
    if (!this.terminated) this.onmessage?.({ data: msg } as MessageEvent<WorkerResponse>);
  }

  lints(): Extract<WorkerRequest, { type: 'lint' }>[] {
    return this.posted.filter((r): r is Extract<WorkerRequest, { type: 'lint' }> => r.type === 'lint');
  }

  terminate(): void {
    this.terminated = true;
  }
}

let backend: TestBackend;

async function load() {
  vi.resetModules();
  const { packs } = await import('./packs.svelte');
  const { project } = await import('./project.svelte');
  const { editorSession } = await import('./editorSession.svelte');
  const { settings } = await import('./settings.svelte');
  const { ipc } = await import('../ipc');
  const { GrammarClient } = await import('../writing/grammar');
  return { packs, project, editorSession, settings, ipc, GrammarClient };
}

beforeEach(() => {
  FakeWorker.instances = [];
  FakeWorker.inits = [];
  vi.stubGlobal('Worker', FakeWorker);
  vi.spyOn(console, 'warn').mockImplementation(() => {});
  backend = new TestBackend().install();
});

afterEach(() => {
  clearMocks();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe('GrammarClient', () => {
  it('an init failure rejects init and does not count as a crash', async () => {
    const { GrammarClient } = await load();
    FakeWorker.inits = ['fail-init'];
    const onError = vi.fn();
    const client = new GrammarClient(() => {}, onError);
    await expect(client.init('wasm', null, { dialect: 'american', preset: 'fiction', customWords: [], ignoredRules: [] })).rejects.toThrow('bad pack');
    expect(onError).not.toHaveBeenCalled();
    expect(client.ready).toBe(false);
  });

  it('an error after ready reports a crash once', async () => {
    const { GrammarClient } = await load();
    const onError = vi.fn();
    const client = new GrammarClient(() => {}, onError);
    await client.init('wasm', null, { dialect: 'american', preset: 'fiction', customWords: [], ignoredRules: [] });
    const worker = FakeWorker.instances[0];
    worker.onmessage?.({ data: { type: 'error', message: 'boom' } } as MessageEvent<WorkerResponse>);
    worker.onerror?.({ message: 'again' } as ErrorEvent);
    expect(onError).toHaveBeenCalledTimes(1);
    expect(onError).toHaveBeenCalledWith('boom');
    expect(worker.terminated).toBe(true);
  });
});

describe('packs store', () => {
  async function grammarOn() {
    const m = await load();
    await m.project.open('/home/me/lantern');
    await backend.call('pack_download', { id: 'en-grammar' });
    m.settings.grammarEnabled = true;
    await m.editorSession.open('s1');
    return m;
  }

  it('a lint reply from the previous project does not set the next project\'s Indonesian notice', async () => {
    const { packs, editorSession } = await grammarOn();
    await packs.start();
    await vi.waitFor(() => expect(FakeWorker.instances.at(-1)?.lints()).toHaveLength(1));
    const worker = FakeWorker.instances.at(-1)!;
    const stale = worker.lints()[0];

    packs.resetProject();
    editorSession.reset();
    await editorSession.open('s1');
    packs.syncGrammar();
    await vi.waitFor(() => expect(worker.lints()).toHaveLength(2));
    const fresh = worker.lints()[1];
    expect(fresh.seq).not.toBe(stale.seq);

    worker.reply({ type: 'lints', docId: 's1', seq: stale.seq, lints: [], skippedIndonesian: 3 });
    expect(packs.skippedIndonesian).toBe(false);
    worker.reply({ type: 'lints', docId: 's1', seq: fresh.seq, lints: [], skippedIndonesian: 1 });
    expect(packs.skippedIndonesian).toBe(true);
  });

  it('a worker that fails to start gets one real retry', async () => {
    FakeWorker.inits = ['fail-init', 'ready'];
    const { packs } = await grammarOn();
    await packs.start();
    await vi.waitFor(() => expect(packs.workerReady).toBe(true));
    expect(FakeWorker.instances).toHaveLength(2);
    expect(packs.workerError).toBeNull();
  });

  it('a worker that keeps failing to start stops after the retry, with the error shown', async () => {
    FakeWorker.inits = ['fail-init', 'fail-init', 'fail-init'];
    const { packs } = await grammarOn();
    await packs.start();
    await vi.waitFor(() => expect(FakeWorker.instances).toHaveLength(2));
    await vi.waitFor(() => expect(packs.workerError).toBe('bad pack'));
    packs.syncGrammar();
    await new Promise((r) => setTimeout(r, 20));
    expect(FakeWorker.instances).toHaveLength(2);
    expect(packs.workerReady).toBe(false);
  });

  it('a crash after a good start recovers once', async () => {
    const { packs } = await grammarOn();
    await packs.start();
    await vi.waitFor(() => expect(packs.workerReady).toBe(true));
    FakeWorker.instances.at(-1)!.reply({ type: 'error', message: 'crashed' });
    await vi.waitFor(() => expect(FakeWorker.instances).toHaveLength(2));
    await vi.waitFor(() => expect(packs.workerReady).toBe(true));
  });

  it('a failed packs_status still hears pack changes, and start() can run again', async () => {
    const { packs, ipc } = await load();
    const status = vi.spyOn(ipc, 'packsStatus').mockRejectedValueOnce(new Error('store busy'));
    await packs.start();
    expect(packs.status).toBeNull();

    await backend.call('pack_download', { id: 'en-thesaurus' });
    await vi.waitFor(() => expect(packs.isInstalled('en-thesaurus')).toBe(true));

    await packs.start();
    expect(status).toHaveBeenCalledTimes(2);
    expect(packs.status).not.toBeNull();
  });
});
