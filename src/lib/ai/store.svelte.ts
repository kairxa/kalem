import { untrack } from 'svelte';
import { KalemError } from '../ipc';
import type { SelectOption } from '../components/ui/select';
import { failureText, formatInt, modelValue, providerName } from './format';
import { endpointNames } from './names.svelte';
import { normalize } from './endpoint';
import { FRESH_BACKOFF_MAX_MS, FRESH_BACKOFF_MS, type FreshReady } from './keepFresh';
import { ta } from './i18n';
import { project } from '../stores/project.svelte';
import { ui } from '../stores/ui.svelte';
import {
  aiIpc,
  onAiMemoryProgress,
  type AiConsent,
  type AiCustomModel,
  type AiEndpointInput,
  type AiFailure,
  type AiMcpInfo,
  type AiMemoryBuilt,
  type AiMemoryProgress,
  type AiMemoryScope,
  type AiMemoryStatus,
  type AiModelList,
  type AiModelRef,
  type AiOpenrouterHosts,
  type AiOpenrouterRoute,
  type AiOverview,
  type AiProviderId,
  type AiProviderStatus,
  type AiSend,
  type AiSettingsPatch,
  type AiTestResult,
} from './ipc';

export type ProviderState = 'off' | 'connected' | 'plan-off' | 'unavailable';

export function providerState(p: AiProviderStatus): ProviderState {
  if (!p.available) return 'unavailable';
  if (!p.connected) return 'off';
  if (p.id === 'chatgpt' && p.plan_usage === false) return 'plan-off';
  return 'connected';
}

const usable = (p: AiProviderStatus): boolean => providerState(p) === 'connected';

const CONSENT_FALLBACK: AiProviderId = 'anthropic';

interface SigninFailure {
  provider: AiProviderId;
  failure: AiFailure;
  detail: string | null;
}

class AiStore {
  #overview = $state.raw<AiOverview | null>(null);
  get overview(): AiOverview | null {
    return this.#overview;
  }
  set overview(o: AiOverview | null) {
    this.#overview = o;
    endpointNames.custom = o?.providers.find((p) => p.id === 'custom')?.name ?? null;
  }
  models = $state.raw<Partial<Record<AiProviderId, AiModelList>>>({});
  loadingModels = $state.raw<AiProviderId[]>([]);
  memory = $state.raw<AiMemoryStatus | null>(null);
  consent = $state.raw<AiConsent | null>(null);
  mcp = $state.raw<AiMcpInfo | null>(null);
  signin = $state.raw<{ provider: AiProviderId; job: number } | null>(null);
  signinFailure = $state.raw<SigninFailure | null>(null);
  disclosure = $state(false);
  signoutNote = $state(false);
  test = $state.raw<AiTestResult | 'running' | null>(null);
  hostLists = $state.raw<Record<string, AiOpenrouterHosts>>({});
  build = $state.raw<(AiMemoryProgress & { quiet: boolean }) | null>(null);
  result = $state.raw<AiMemoryBuilt | null>(null);
  sheetOpen = $state(false);
  active = false;

  #jobs = 0;
  #projectId: string | null = null;
  #freshFails = 0;
  #freshRetryAt = 0;
  #freshToasted = new Set<string>();

  nextJob(): number {
    return ++this.#jobs;
  }

  provider(id: AiProviderId): AiProviderStatus | null {
    return this.overview?.providers.find((p) => p.id === id) ?? null;
  }

  get model(): AiModelRef | null {
    return this.overview?.model ?? null;
  }

  isCloud(provider: AiProviderId): boolean {
    return this.provider(provider)?.cloud ?? true;
  }

  consentNeeded(provider: AiProviderId): boolean {
    return this.isCloud(provider) && !(this.consent?.granted ?? []).includes(provider);
  }

  async open(): Promise<void> {
    this.active = true;
    try {
      const [overview, mcp] = await Promise.all([aiIpc.aiOverview(), aiIpc.aiMcpInfo()]);
      this.overview = overview;
      this.mcp = mcp;
      await this.#readProject();
    } catch (e) {
      ui.report(e);
    }
  }

  close(): void {
    this.active = false;
    this.sheetOpen = false;
    this.disclosure = false;
    this.signoutNote = false;
    this.signinFailure = null;
    this.test = null;
    this.hostLists = {};
  }

  async #readProject(): Promise<void> {
    const id = project.info?.id ?? null;
    this.#projectId = id;
    if (!id) {
      this.memory = null;
      this.consent = null;
      return;
    }
    const [memory, consent] = await Promise.all([aiIpc.aiMemoryStatus(), aiIpc.aiConsent(this.model?.provider ?? CONSENT_FALLBACK)]);
    if (project.info?.id !== id) return;
    this.memory = memory;
    this.consent = consent;
  }

  projectChanged(id: string | null): void {
    if (id === this.#projectId) return;
    this.#projectId = id;
    this.memory = null;
    this.consent = null;
    if (this.active && id) void this.#readProject().catch((e) => ui.report(e));
  }

  #setStatus(status: AiProviderStatus): void {
    if (!this.overview) return;
    this.overview = { ...this.overview, providers: this.overview.providers.map((p) => (p.id === status.id ? status : p)) };
    this.#dropModels(status.id);
  }

  #dropModels(id: AiProviderId): void {
    if (!(id in this.models)) return;
    const next = { ...this.models };
    delete next[id];
    this.models = next;
  }

  async #settings(patch: AiSettingsPatch): Promise<void> {
    this.overview = await aiIpc.aiSettingsSet(patch);
    this.freshResume();
  }

  async setKey(provider: AiProviderId, key: string): Promise<void> {
    this.#setStatus(await aiIpc.aiKeySet(provider, key));
    this.freshResume();
  }

  async clearKey(provider: AiProviderId): Promise<void> {
    try {
      this.#setStatus(await aiIpc.aiKeyClear(provider));
    } catch (e) {
      ui.report(e);
    }
  }

  async signIn(provider: AiProviderId): Promise<boolean> {
    if (this.signin) return false;
    const job = this.nextJob();
    this.signin = { provider, job };
    this.signinFailure = null;
    this.disclosure = false;
    this.signoutNote = false;
    try {
      const result = await aiIpc.aiSignin(provider, job);
      if (result.kind === 'ok') {
        this.#setStatus(result.status);
        this.freshResume();
        if (provider === 'chatgpt' && result.status.plan_usage) this.disclosure = true;
        return true;
      }
      if (result.failure !== 'cancelled') this.signinFailure = { provider, failure: result.failure, detail: result.detail };
      return false;
    } catch (e) {
      ui.report(e);
      return false;
    } finally {
      if (this.signin?.job === job) this.signin = null;
    }
  }

  async cancelSignin(): Promise<void> {
    const job = this.signin?.job;
    if (job === undefined) return;
    try {
      await aiIpc.aiSigninCancel(job);
    } catch (e) {
      ui.report(e);
    }
  }

  async signOut(provider: AiProviderId): Promise<void> {
    this.disclosure = false;
    try {
      const out = await aiIpc.aiSignout(provider);
      this.#setStatus(out.status);
      this.signoutNote = out.revoked === false;
    } catch (e) {
      ui.report(e);
    }
  }

  async setOpenrouter(route: AiOpenrouterRoute): Promise<void> {
    try {
      await this.#settings({ openrouter: route });
    } catch (e) {
      ui.report(e);
    }
  }

  async loadHosts(model: string): Promise<AiOpenrouterHosts | null> {
    const have = this.hostLists[model];
    if (have && !have.failure) return have;
    try {
      const got = await aiIpc.aiOpenrouterHosts(model);
      this.hostLists = { ...this.hostLists, [model]: got };
      return got;
    } catch (e) {
      ui.report(e);
      return null;
    }
  }

  async setEndpoint(url: string): Promise<void> {
    await this.#settings({ ollama_endpoint: url });
    this.#dropModels('ollama');
  }

  #listGen = 0;

  async setCustomEndpoint(input: AiEndpointInput): Promise<void> {
    const was = this.provider('custom');
    const moved = !was?.connected || was.endpoint !== normalize(input.base_url) || was.format !== input.format;
    await this.#settings({ set_endpoint: input });
    if (moved) {
      this.#listGen++;
      this.#dropModels('custom');
      this.test = null;
    }
    await this.#rereadConsent();
  }

  async removeCustomEndpoint(): Promise<void> {
    try {
      await this.#settings({ remove_endpoint: true });
      this.#listGen++;
      this.#dropModels('custom');
      this.test = null;
      await this.#rereadConsent();
    } catch (e) {
      ui.report(e);
    }
  }

  async #rereadConsent(): Promise<void> {
    if (this.#projectId && project.info?.id === this.#projectId) this.consent = await aiIpc.aiConsent(this.model?.provider ?? CONSENT_FALLBACK);
  }

  async chooseModel(model: AiModelRef): Promise<void> {
    try {
      await this.#settings({ model });
      this.test = null;
      if (this.#projectId && project.info?.id === this.#projectId) this.consent = await aiIpc.aiConsent(model.provider);
    } catch (e) {
      ui.report(e);
    }
  }

  async setKeepFresh(on: boolean): Promise<void> {
    try {
      await this.#settings({ keep_fresh: on });
    } catch (e) {
      ui.report(e);
    }
  }

  async addCustom(custom: AiCustomModel): Promise<void> {
    await this.#settings({ add_custom: custom });
  }

  async removeCustom(custom: AiCustomModel): Promise<void> {
    try {
      await this.#settings({ remove_custom: { provider: custom.provider, model: custom.id } });
    } catch (e) {
      ui.report(e);
    }
  }

  get usableProviders(): AiProviderId[] {
    return (this.overview?.providers ?? []).filter(usable).map((p) => p.id);
  }

  async loadModels(refresh = false): Promise<void> {
    const want = this.usableProviders.filter((p) => (refresh || !this.models[p]) && !this.loadingModels.includes(p));
    if (!want.length) return;
    this.loadingModels = [...this.loadingModels, ...want];
    await Promise.all(
      want.map(async (p) => {
        const gen = this.#listGen;
        try {
          const list = await aiIpc.aiModels(p, refresh);
          if (p === 'custom' && gen !== this.#listGen) return;
          this.models = { ...this.models, [p]: list };
        } catch (e) {
          ui.report(e);
        } finally {
          this.loadingModels = this.loadingModels.filter((x) => x !== p);
        }
      }),
    );
  }

  modelOptions(current: AiModelRef | null): SelectOption[] {
    const opts: SelectOption[] = [];
    const providers = [...this.usableProviders];
    if (current && !providers.includes(current.provider)) providers.push(current.provider);
    const customNote = ta('ai.model.customNote');
    for (const p of providers) {
      const group = providerName(p);
      const list = this.models[p];
      const rows: SelectOption[] = (list?.models ?? []).map((m) => ({ value: modelValue({ provider: p, model: m.id }), label: m.label || m.id, group, note: m.source === 'custom' ? customNote : undefined }));
      for (const c of this.overview?.custom ?? []) {
        const value = modelValue({ provider: p, model: c.id });
        if (c.provider === p && !rows.some((o) => o.value === value)) rows.push({ value, label: c.id, group, note: customNote });
      }
      if (current?.provider === p && !rows.some((o) => o.value === modelValue(current))) rows.unshift({ value: modelValue(current), label: current.model, group });
      opts.push(...rows);
    }
    if (!current) opts.unshift({ value: '', label: ta('ai.model.none'), disabled: true });
    return opts;
  }

  contextOf(model: AiModelRef | null): number | null {
    if (!model) return null;
    const typed = this.overview?.custom.find((c) => c.provider === model.provider && c.id === model.model);
    const hit = this.models[model.provider]?.models.find((m) => m.id === model.model);
    if (hit && hit.source !== 'custom' && hit.context) return hit.context;
    return typed?.context ?? hit?.context ?? null;
  }

  async runTest(): Promise<void> {
    const model = this.model;
    if (!model || this.test === 'running') return;
    this.test = 'running';
    try {
      this.test = await aiIpc.aiTest(model);
    } catch (e) {
      this.test = null;
      ui.report(e);
    }
  }

  async grantConsent(provider: AiProviderId, sends: AiSend[]): Promise<void> {
    this.consent = await aiIpc.aiConsentGrant(provider, sends);
    this.freshResume();
  }

  async revokeConsent(provider: AiProviderId): Promise<void> {
    try {
      this.consent = await aiIpc.aiConsentRevoke(provider);
    } catch (e) {
      ui.report(e);
    }
  }

  async refreshMemory(): Promise<void> {
    if (!project.info) return;
    try {
      this.memory = await aiIpc.aiMemoryStatus();
    } catch (e) {
      ui.report(e);
    }
  }

  async buildMemory(model: AiModelRef, scope: AiMemoryScope, quiet = false): Promise<AiMemoryBuilt> {
    if (this.build) throw new KalemError('ai_memory_build', 'busy', 'a build is running');
    const job = this.nextJob();
    this.build = { job, done: 0, total: 0, id: null, quiet };
    if (!quiet) this.result = null;
    let unlisten: (() => void) | null = null;
    try {
      unlisten = await onAiMemoryProgress((p) => {
        if (p.job === job && this.build?.job === job) this.build = { ...p, quiet };
      });
      const built = await aiIpc.aiMemoryBuild(model, scope, job);
      this.memory = built.status;
      if (!quiet) {
        this.result = built;
        this.freshResume();
        if (!this.sheetOpen) this.#toastResult(built);
      }
      return built;
    } finally {
      unlisten?.();
      if (this.build?.job === job) this.build = null;
    }
  }

  #toastResult(built: AiMemoryBuilt): void {
    const n = formatInt(built.built);
    let text: string;
    let kind: 'info' | 'warn' = 'info';
    if (built.cancelled) text = ta('ai.sheet.cancelled', { n });
    else if (built.stopped) {
      text = `${failureText(built.stopped)} ${ta('ai.sheet.stopped', { n })}`;
      kind = 'warn';
    } else {
      text = built.built === 1 ? ta('ai.sheet.doneOne') : ta('ai.sheet.done', { n });
      if (built.failed.length) {
        text += ` ${ta('ai.memory.someFailed', { n: formatInt(built.failed.length) })}`;
        kind = 'warn';
      }
    }
    ui.toast(ta('ai.memory.builtToast', { result: text }), kind, { key: 'ai-memory-result' });
  }

  async cancelBuild(): Promise<void> {
    const job = this.build?.job;
    if (job === undefined) return;
    try {
      await aiIpc.aiMemoryCancel(job);
    } catch (e) {
      ui.report(e);
    }
  }

  async clearMemory(): Promise<void> {
    try {
      this.memory = await aiIpc.aiMemoryClear();
    } catch (e) {
      ui.report(e);
    }
  }

  async freshReady(): Promise<FreshReady> {
    if (!project.info) return null;
    if (!this.overview) this.overview = await aiIpc.aiOverview();
    const model = this.model;
    if (!this.overview.keep_fresh || !model) return null;
    if (Date.now() < this.#freshRetryAt) return null;
    if (this.isCloud(model.provider)) {
      const id = project.info.id;
      if (!this.consent || this.#projectId !== id) {
        const consent = await aiIpc.aiConsent(model.provider);
        if (project.info?.id !== id) return null;
        this.consent = consent;
        this.#projectId = id;
      }
      if (this.consentNeeded(model.provider)) return null;
    }
    return this.build || this.sheetOpen ? 'wait' : model;
  }

  freshFailed(): void {
    this.#freshFails++;
    this.#freshRetryAt = Date.now() + Math.min(FRESH_BACKOFF_MS * 2 ** (this.#freshFails - 1), FRESH_BACKOFF_MAX_MS);
  }

  freshFirst(kind: string): boolean {
    if (this.#freshToasted.has(kind)) return false;
    this.#freshToasted.add(kind);
    return true;
  }

  freshResume(): void {
    this.#freshFails = 0;
    this.#freshRetryAt = 0;
  }

  reset(): void {
    untrack(() => {
      this.overview = null;
      this.models = {};
      this.loadingModels = [];
      this.memory = null;
      this.consent = null;
      this.mcp = null;
      this.signin = null;
      this.build = null;
      this.result = null;
      this.sheetOpen = false;
      this.#projectId = null;
      this.freshResume();
      this.#freshToasted.clear();
      this.close();
    });
  }
}

export const aiStore = new AiStore();
