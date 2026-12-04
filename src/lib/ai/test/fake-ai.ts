import { emit } from '@tauri-apps/api/event';
import { mockIPC } from '@tauri-apps/api/mocks';
import { AI_MEMORY_PROGRESS, AI_TASK_PROGRESS } from '../../ipc/types/ai-events';
import type {
  AiConsent,
  AiCustomModel,
  AiMcpInfo,
  AiMemoryBuilt,
  AiMemoryEstimate,
  AiMemoryProgress,
  AiMemoryScope,
  AiMemoryStatus,
  AiModelList,
  AiModelRef,
  AiOpenrouterHosts,
  AiOpenrouterRoute,
  AiOverview,
  AiProviderId,
  AiProviderStatus,
  AiSettingsPatch,
  AiSignedOut,
  AiSigninResult,
  AiTestResult,
  AiCodexCandidate,
  AiPlaced,
  AiSend,
  AiTask,
  AiTaskAnswer,
  AiTaskEstimate,
  AiTaskProgress,
  AiUnmarked,
} from '../ipc';

type Args = Record<string, unknown>;

const PROVIDERS: AiProviderId[] = ['anthropic', 'openai', 'gemini', 'openrouter', 'chatgpt', 'ollama'];

export function status(id: AiProviderId, over: Partial<AiProviderStatus> = {}): AiProviderStatus {
  return {
    id,
    cloud: id !== 'ollama',
    connected: id === 'ollama',
    account: null,
    plan_usage: null,
    available: true,
    endpoint: id === 'ollama' ? 'http://127.0.0.1:11434' : null,
    ...over,
  };
}

const ipcError = (kind: string, message: string) => ({ kind, message });

export function deferred<T = void>() {
  let resolve!: (v: T) => void;
  const promise = new Promise<T>((r) => (resolve = r));
  return { promise, resolve };
}

export class FakeAi {
  calls: { cmd: string; args: Args }[] = [];
  providers: AiProviderStatus[] = PROVIDERS.map((p) => status(p));
  model: AiModelRef | null = null;
  keepFresh = false;
  custom: AiCustomModel[] = [];
  openrouter: AiOpenrouterRoute = { private: true, pin: null };
  hosts: AiOpenrouterHosts = {
    hosts: [
      { host: 'deepinfra', label: 'DeepInfra', zdr: true },
      { host: 'deepseek', label: 'DeepSeek', zdr: false },
    ],
    zdr_known: true,
    failure: null,
  };
  granted: AiProviderId[] = [];
  memory: AiMemoryStatus = { scenes: 14, built: 12, changed: 0, stale: 2, missing: 0, model: null, built_at: null };
  models: Partial<Record<AiProviderId, AiModelList>> = {
    anthropic: {
      provider: 'anthropic',
      models: [
        { id: 'claude-sonnet', label: 'Claude Sonnet', context: 200_000, source: 'provider' },
        { id: 'claude-haiku', label: 'Claude Haiku', context: 200_000, source: 'provider' },
      ],
      failure: null,
    },
    ollama: { provider: 'ollama', models: [{ id: 'llama3.2', label: 'llama3.2', context: 32_768, source: 'provider' }], failure: null },
  };
  mcp: AiMcpInfo = {
    exe: 'C:\\kalem\\kalem-mcp.exe',
    exists: true,
    project: null,
    claude_desktop: '{\n  "mcpServers": {}\n}',
    claude_code: 'claude mcp add kalem -- "C:\\kalem\\kalem-mcp.exe" "<project folder>"',
    codex: "[mcp_servers.kalem]\ncommand = 'C:\\kalem\\kalem-mcp.exe'\nargs = ['<project folder>']",
  };
  signin: (provider: AiProviderId, job: number) => Promise<AiSigninResult> | AiSigninResult = (provider) => ({
    kind: 'ok',
    status: status(provider, { connected: true, account: provider === 'chatgpt' ? 'writer@example.com' : null, plan_usage: provider === 'chatgpt' ? true : null }),
  });
  signedOut: boolean | null = true;
  test: AiTestResult = { kind: 'ok', model: 'claude-sonnet', ms: 812 };
  estimate: Partial<AiMemoryEstimate> = {};
  scenes: { id: string; failure: AiMemoryBuilt['stopped'] }[] = [
    { id: 'a', failure: null },
    { id: 'b', failure: null },
  ];
  gate: (() => Promise<void>) | null = null;
  fail: { cmd: string; kind: string; message: string } | null = null;
  grantedSends: Partial<Record<AiProviderId, AiSend[]>> = {};
  taskEstimate: Partial<AiTaskEstimate> | ((task: AiTask) => Partial<AiTaskEstimate>) = {};
  taskAnswer: (task: AiTask, job: number) => Promise<Partial<AiTaskAnswer>> | Partial<AiTaskAnswer> = () => ({});
  taskProgress: Omit<AiTaskProgress, 'job'>[] = [];
  placed: (doc: string, items: unknown[]) => Partial<AiPlaced> = (doc, items) => ({
    change: { id: doc, hash: `h-${doc}-placed`, counts: { words: 0, chars: 0 } },
    items: items.map((_, index) => ({ index, outcome: 'placed' as const })),
    version: { id: 'vp', kind: 'apply', reason: null, title: 'placed', at: '', counts: { words: 0, chars: 0 }, delta: { words: 0, chars: 0 }, files: 1, device: null, absent: false, origin: 'ai' },
  });
  unmarked: Partial<AiUnmarked> = {};
  candidates: AiCodexCandidate[] = [];
  dismissed: string[] = [];
  cancelledTasks: number[] = [];
  honourCancel = true;
  #cancelled = new Set<number>();
  #signinJobs = new Map<number, (r: AiSigninResult) => void>();

  install(fallback?: (cmd: string, args: Args) => unknown): this {
    mockIPC(
      (cmd, args) => {
        const a = (args ?? {}) as Args;
        if (cmd.startsWith('ai_')) return this.handle(cmd, a);
        return fallback?.(cmd, a);
      },
      { shouldMockEvents: true },
    );
    return this;
  }

  of(cmd: string): Args[] {
    return this.calls.filter((c) => c.cmd === cmd).map((c) => c.args);
  }

  overview(): AiOverview {
    return { providers: this.providers.map((p) => ({ ...p })), model: this.model, keep_fresh: this.keepFresh, custom: [...this.custom], openrouter: { ...this.openrouter } };
  }

  set(id: AiProviderId, over: Partial<AiProviderStatus>): void {
    this.providers = this.providers.map((p) => (p.id === id ? { ...p, ...over } : p));
  }

  #status(id: AiProviderId): AiProviderStatus {
    return { ...this.providers.find((p) => p.id === id)! };
  }

  #consent(provider: AiProviderId): AiConsent {
    const cloud = this.#status(provider).cloud;
    return { provider, needed: cloud && !this.granted.includes(provider), granted: [...this.granted] };
  }

  async handle(cmd: string, a: Args): Promise<unknown> {
    this.calls.push({ cmd, args: a });
    if (this.fail?.cmd === cmd) {
      const f = this.fail;
      this.fail = null;
      throw ipcError(f.kind, f.message);
    }
    switch (cmd) {
      case 'ai_overview':
        return this.overview();
      case 'ai_mcp_info':
        return { ...this.mcp };
      case 'ai_settings_set': {
        const patch = a.patch as AiSettingsPatch;
        if (patch.ollama_endpoint !== undefined) {
          if (!/^https?:\/\/[^/\s]+$/.test(patch.ollama_endpoint)) throw ipcError('invalid', 'bad endpoint');
          const local = /\/\/(127\.0\.0\.1|localhost|\[::1\])(:|$)/.test(patch.ollama_endpoint);
          this.set('ollama', { endpoint: patch.ollama_endpoint, cloud: !local });
        }
        if (patch.model) this.model = patch.model;
        if (patch.keep_fresh !== undefined) this.keepFresh = patch.keep_fresh;
        if (patch.add_custom) {
          if (!patch.add_custom.id.trim()) throw ipcError('invalid', 'blank id');
          this.custom.push(patch.add_custom);
        }
        if (patch.remove_custom) {
          const r = patch.remove_custom;
          this.custom = this.custom.filter((c) => !(c.provider === r.provider && c.id === r.model));
        }
        if (patch.openrouter) this.openrouter = { ...patch.openrouter };
        return this.overview();
      }
      case 'ai_openrouter_hosts':
        return structuredClone(this.hosts);
      case 'ai_key_set': {
        const key = String(a.key).trim();
        if (!key || /[\s\p{Cc}]/u.test(key)) throw ipcError('invalid', 'not a key');
        this.set(a.provider as AiProviderId, { connected: true });
        return this.#status(a.provider as AiProviderId);
      }
      case 'ai_key_clear':
        this.set(a.provider as AiProviderId, { connected: false });
        return this.#status(a.provider as AiProviderId);
      case 'ai_signin': {
        const job = a.job as number;
        const cancelled = new Promise<AiSigninResult>((r) => this.#signinJobs.set(job, r));
        const result = await Promise.race([Promise.resolve(this.signin(a.provider as AiProviderId, job)), cancelled]);
        this.#signinJobs.delete(job);
        if (result.kind === 'ok') this.set(result.status.id, result.status);
        return result;
      }
      case 'ai_signin_cancel':
        this.#signinJobs.get(a.job as number)?.({ kind: 'failed', failure: 'cancelled', detail: null });
        return null;
      case 'ai_signout': {
        const id = a.provider as AiProviderId;
        this.set(id, { connected: false, account: null, plan_usage: null });
        return { status: this.#status(id), revoked: id === 'chatgpt' ? this.signedOut : null } satisfies AiSignedOut;
      }
      case 'ai_models': {
        const p = a.provider as AiProviderId;
        return this.models[p] ?? { provider: p, models: [], failure: null };
      }
      case 'ai_test':
        return this.test;
      case 'ai_consent':
        return this.#consent(a.provider as AiProviderId);
      case 'ai_consent_grant': {
        const p = a.provider as AiProviderId;
        if (this.#status(p).cloud && !this.granted.includes(p)) this.granted.push(p);
        this.grantedSends[p] = [...new Set([...(this.grantedSends[p] ?? []), ...((a.sends as AiSend[]) ?? [])])];
        return this.#consent(p);
      }
      case 'ai_consent_revoke':
        this.granted = this.granted.filter((p) => p !== a.provider);
        return this.#consent(a.provider as AiProviderId);
      case 'ai_memory_status':
        return { ...this.memory };
      case 'ai_memory_estimate': {
        const model = a.model as AiModelRef;
        const scope = a.scope as AiMemoryScope;
        const cloud = this.#status(model.provider).cloud;
        const scenes = scope === 'stale' ? this.memory.stale + this.memory.missing : this.memory.scenes;
        return {
          model,
          scope,
          scenes,
          fresh: this.memory.scenes - scenes,
          input_tokens: 37_812,
          output_tokens: 300 * scenes,
          book_tokens: 52_000,
          context: 200_000,
          fits: true,
          cost_usd: 0.1234,
          cloud,
          consent_needed: cloud && !this.granted.includes(model.provider),
          sends: ['scene_titles', 'scene_text', 'codex_entries'],
          ...this.estimate,
        } satisfies AiMemoryEstimate;
      }
      case 'ai_memory_build':
        return this.#build(a.model as AiModelRef, a.job as number);
      case 'ai_memory_cancel':
        this.#cancelled.add(a.job as number);
        return null;
      case 'ai_memory_clear':
        this.memory = { ...this.memory, built: 0, stale: 0, missing: this.memory.scenes, model: null, built_at: null };
        return { ...this.memory };
      case 'ai_memory_read':
        return null;
      case 'ai_task_estimate':
        return this.#taskEstimate(a.model as AiModelRef, a.task as AiTask);
      case 'ai_task_run': {
        const job = a.job as number;
        for (const p of this.taskProgress) await emit(AI_TASK_PROGRESS, { job, ...p });
        const over = await this.taskAnswer(a.task as AiTask, job);
        const base: AiTaskAnswer = { state: 'done', result: null, failed: [], failure: null, detail: null, unreadable: 0, input_tokens: 1200, output_tokens: 300, cached_tokens: 0 };
        if (this.honourCancel && this.cancelledTasks.includes(job)) return { ...base, state: 'cancelled', failure: 'cancelled' };
        return { ...base, ...over };
      }
      case 'ai_task_cancel':
        this.cancelledTasks.push(a.job as number);
        return null;
      case 'ai_place':
        return { change: null, version: null, items: [], ...this.placed(a.doc as string, a.items as unknown[]) };
      case 'ai_resolve':
        return { change: { id: a.doc, hash: `h-${a.doc}-resolved`, counts: { words: 0, chars: 0 } }, version: null };
      case 'ai_commit':
        return null;
      case 'ai_unmark':
        return { changes: [], removed: 0, version: null, ...this.unmarked };
      case 'ai_codex_candidates':
        return this.candidates.filter((c) => !this.dismissed.includes(c.name));
      case 'ai_codex_dismiss':
        this.dismissed.push(...(a.names as string[]));
        return null;
    }
    throw ipcError('not_implemented', cmd);
  }

  #taskEstimate(model: AiModelRef, task: AiTask): AiTaskEstimate {
    const cloud = this.#status(model.provider).cloud;
    const sends: AiSend[] = task.kind === 'codex' ? ['codex_entries'] : task.kind === 'ask' ? ['scene_titles', 'scene_text', 'codex_entries', 'synopses'] : ['scene_titles', 'scene_text'];
    const have = this.grantedSends[model.provider] ?? (this.granted.includes(model.provider) ? ['scene_titles', 'scene_text', 'codex_entries'] : []);
    const missing = cloud ? sends.filter((s) => !have.includes(s)) : [];
    const over = typeof this.taskEstimate === 'function' ? this.taskEstimate(task) : this.taskEstimate;
    return {
      model,
      kind: task.kind,
      requests: 1,
      input_tokens: 2_840,
      output_tokens: 700,
      context: 200_000,
      fits: true,
      cost_usd: 0.0123,
      cloud,
      consent_needed: missing.length > 0,
      missing_sends: missing,
      sends,
      words: 2_140,
      entries: 18,
      lore: 6,
      memory_needed: false,
      memory_fresh: false,
      reason: null,
      ...over,
    };
  }

  async #build(model: AiModelRef, job: number): Promise<AiMemoryBuilt> {
    const result: AiMemoryBuilt = { built: 0, fresh: 0, failed: [], stopped: null, cancelled: false, input_tokens: 0, output_tokens: 0, cached_tokens: 0, status: this.memory };
    if (this.#status(model.provider).cloud && !this.granted.includes(model.provider)) return { ...result, stopped: 'consent_required' };
    const total = this.scenes.length;
    const progress = (p: Omit<AiMemoryProgress, 'job'>) => emit(AI_MEMORY_PROGRESS, { job, ...p });
    for (const [i, scene] of this.scenes.entries()) {
      if (this.#cancelled.has(job)) {
        result.cancelled = true;
        break;
      }
      await progress({ done: i, total, id: scene.id });
      if (this.gate) await this.gate();
      if (this.#cancelled.has(job)) {
        result.cancelled = true;
        break;
      }
      if (scene.failure === 'usage_limit') {
        result.stopped = scene.failure;
        break;
      }
      if (scene.failure) result.failed.push({ id: scene.id, failure: scene.failure });
      else result.built++;
    }
    if (!result.cancelled && !result.stopped) await progress({ done: total, total, id: null });
    this.memory = { ...this.memory, built: this.memory.built + result.built, stale: Math.max(0, this.memory.stale - result.built) };
    return { ...result, status: { ...this.memory } };
  }
}
