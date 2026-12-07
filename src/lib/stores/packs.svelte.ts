import { untrack } from 'svelte';
import type { EditorState, Text } from '@codemirror/state';
import type { ViewUpdate } from '@codemirror/view';
import { grammarLayer, grammarLintAt, NO_GRAMMAR, setGrammarLints } from '../editor/extensions/grammar';
import { isComposing } from '../editor/ime';
import { setGrammarExtension } from '../editor/setup';
import { onViewUpdate } from '../editor/viewUpdates';
import { ipc, onPacksChanged, type PackId, type PackInfo, type PacksStatus, type ThesaurusResult } from '../ipc';
import { later } from '../timers';
import type { GrammarClient, GrammarLint, WorkerConfig } from '../writing/grammar';
import { binder } from './binder.svelte';
import { codex } from './codex.svelte';
import { editorSession } from './editorSession.svelte';
import { settings } from './settings.svelte';
import { ui } from './ui.svelte';

const DEBOUNCE_MS = 500;
const APPLY_MEASURE = 'kalem:grammar-apply';

class PacksStore {
  status = $state.raw<PacksStatus | null>(null);
  busy = $state<Partial<Record<PackId, boolean>>>({});
  pausedScenes = $state.raw<string[]>([]);
  workerReady = $state(false);
  workerError = $state<string | null>(null);
  skippedIndonesian = $state(false);

  #started = false;
  #installed = false;
  #client: GrammarClient | null = null;
  #initPromise: Promise<void> | null = null;
  #initPackKey = '';
  #cancelTimer: (() => void) | null = null;
  #afterCompose = false;
  #nextSeq = 0;
  #requests = new Map<string, { seq: number; doc: Text }>();
  #listening = false;
  #statusGen = 0;
  #lastConfigKey = '';
  #loadedPackKey = '';
  #epoch = 0;
  #failedVersion: string | null = null;
  #recoveredOnce = false;

  async start(): Promise<void> {
    if (this.#started) return;
    this.#started = true;
    this.#installHooks();
    this.#listen();
    const gen = this.#statusGen;
    let status: PacksStatus;
    try {
      status = await ipc.packsStatus();
    } catch (e) {
      console.warn('[kalem] packs_status', e);
      this.#started = false;
      return;
    }
    if (gen === this.#statusGen) this.status = status;
    this.syncGrammar();
  }

  #listen(): void {
    if (this.#listening) return;
    this.#listening = true;
    void onPacksChanged((s) => this.#applyStatus(s)).catch((e: unknown) => {
      console.warn('[kalem] packs_changed listen', e);
      this.#listening = false;
      this.#started = false;
    });
  }

  #installHooks(): void {
    if (this.#installed) return;
    this.#installed = true;
    editorSession.onShow((id) => {
      if (this.grammarActiveFor(id)) this.#schedule(id, 60);
    });
    onViewUpdate((u) => this.#onUpdate(u));
  }

  pack(id: PackId): PackInfo | null {
    return this.status?.packs.find((p) => p.id === id) ?? null;
  }

  isInstalled(id: PackId): boolean {
    return this.pack(id)?.state === 'installed';
  }

  get customWords(): readonly string[] {
    return this.status?.custom_words ?? [];
  }

  get ignoredRules(): readonly string[] {
    return this.status?.ignored_rules ?? [];
  }

  isScenePaused(id: string | null | undefined): boolean {
    return !!id && this.pausedScenes.includes(id);
  }

  togglePauseScene(id: string): void {
    if (this.pausedScenes.includes(id)) {
      this.pausedScenes = this.pausedScenes.filter((x) => x !== id);
    } else {
      this.pausedScenes = [...this.pausedScenes, id];
    }
    this.syncGrammar();
  }

  get hasGrammarPack(): boolean {
    return this.isInstalled('en-grammar') || this.isInstalled('id-grammar');
  }

  #grammarPackKey(): string {
    const en = this.isInstalled('en-grammar') ? (this.pack('en-grammar')?.version ?? 'on') : '';
    const id = this.isInstalled('id-grammar') ? (this.pack('id-grammar')?.version ?? 'on') : '';
    return `${en}|${id}`;
  }

  grammarActiveFor(id: string | null | undefined): boolean {
    if (!id || !settings.grammarEnabled || !this.hasGrammarPack) return false;
    if (this.isScenePaused(id)) return false;
    const at = untrack(() => binder.find(id));
    return !!at && at.node.kind === 'doc' && !at.inTrash;
  }

  #applyStatus(next: PacksStatus): void {
    this.#statusGen++;
    const prevKey = this.#grammarPackKey();
    this.status = next;
    const nextKey = this.#grammarPackKey();
    if (nextKey !== prevKey) {
      this.#shutdownWorker();
      this.#failedVersion = null;
      this.#recoveredOnce = false;
    }
    this.syncGrammar();
  }

  #buildConfig(): WorkerConfig {
    const words = new Set<string>(this.customWords);
    for (const entry of untrack(() => codex.entries)) {
      for (const token of entry.title.split(/[\s/,-]+/)) {
        const t = token.trim();
        if (t.length >= 2) words.add(t);
      }
      for (const alias of entry.aliases) {
        const raw = typeof alias === 'string' ? alias : alias.text;
        for (const token of raw.split(/[\s/,-]+/)) {
          const t = token.trim();
          if (t.length >= 2) words.add(t);
        }
      }
    }
    return {
      dialect: settings.grammarDialect,
      preset: settings.grammarPreset,
      customWords: [...words].sort(),
      ignoredRules: [...this.ignoredRules],
    };
  }

  lintAt(state: EditorState, pos: number): GrammarLint | null {
    return grammarLintAt(state, pos);
  }

  syncGrammar(): void {
    const enabled = settings.grammarEnabled && this.hasGrammarPack;
    if (!enabled) {
      this.#clearTimer();
      setGrammarExtension(NO_GRAMMAR);
      this.skippedIndonesian = false;
      this.#shutdownWorker();
      return;
    }

    const activeId = editorSession.activeId;
    if (!this.grammarActiveFor(activeId)) {
      this.#clearTimer();
      setGrammarExtension(NO_GRAMMAR);
      this.skippedIndonesian = false;
      return;
    }

    setGrammarExtension(grammarLayer);
    void this.#ensureWorker().then(() => {
      if (!this.#client?.ready || !activeId || !this.grammarActiveFor(activeId)) return;
      const cfg = this.#buildConfig();
      const key = JSON.stringify(cfg);
      if (key !== this.#lastConfigKey) {
        this.#lastConfigKey = key;
        this.#client.configure(cfg);
      }
      this.#schedule(activeId, 40);
    });
  }

  retryGrammarWorker(): void {
    this.#failedVersion = null;
    this.#recoveredOnce = false;
    this.workerError = null;
    this.#shutdownWorker();
    this.syncGrammar();
  }

  async #ensureWorker(): Promise<void> {
    const packKey = this.#grammarPackKey();
    if (this.#client?.ready && this.#loadedPackKey === packKey) return;
    if (this.#initPromise && this.#initPackKey === packKey) return this.#initPromise;
    if (this.#failedVersion === packKey) return;
    if (this.#client || this.#initPromise) {
      this.#shutdownWorker();
    }
    const enOn = this.isInstalled('en-grammar');
    const idOn = this.isInstalled('id-grammar');
    if (!enOn && !idOn) return;
    const epoch = this.#epoch;
    this.#initPackKey = packKey;
    this.#initPromise = this.#runWorkerInit(packKey, enOn, idOn, epoch);
    return this.#initPromise;
  }

  async #loadGrammarAssets(enOn: boolean, idOn: boolean) {
    const [{ GrammarClient }, enRes, idRes] = await Promise.all([
      import('../writing/grammar'),
      enOn ? Promise.allSettled([ipc.packWasmBytes('en-grammar')]).then((r) => r[0]) : Promise.resolve(null),
      idOn ? Promise.allSettled([ipc.packGrammarJson('id-grammar')]).then((r) => r[0]) : Promise.resolve(null),
    ]);
    const wasmBase64 = enRes && enRes.status === 'fulfilled' ? enRes.value : null;
    const idGrammarJson = idRes && idRes.status === 'fulfilled' ? idRes.value : null;
    const errors: string[] = [];
    for (const res of [enRes, idRes]) {
      if (res && res.status === 'rejected') {
        errors.push(res.reason instanceof Error ? res.reason.message : String(res.reason));
      }
    }
    return { GrammarClient, wasmBase64, idGrammarJson, errors };
  }

  #onWorkerCrash(client: GrammarClient, packKey: string, msg: string): void {
    if (this.#client !== client) return;
    this.workerError = msg;
    this.workerReady = false;
    this.#client = null;
    this.#loadedPackKey = '';
    if (!this.#recoveredOnce && this.hasGrammarPack && settings.grammarEnabled) {
      this.#recoveredOnce = true;
      this.syncGrammar();
    } else {
      this.#failedVersion = packKey;
    }
  }

  #handleWorkerInitError(packKey: string, e: unknown): boolean {
    this.workerError = e instanceof Error ? e.message : String(e);
    this.workerReady = false;
    this.#loadedPackKey = '';
    this.#client?.terminate();
    this.#client = null;
    const retry = !this.#recoveredOnce && this.hasGrammarPack && settings.grammarEnabled;
    if (retry) this.#recoveredOnce = true;
    else this.#failedVersion = packKey;
    return retry;
  }

  async #runWorkerInit(packKey: string, enOn: boolean, idOn: boolean, epoch: number): Promise<void> {
    let retry = false;
    try {
      this.workerError = null;
      const { GrammarClient, wasmBase64, idGrammarJson, errors } = await this.#loadGrammarAssets(enOn, idOn);
      if (epoch !== this.#epoch) return;
      if (wasmBase64 === null && idGrammarJson === null) {
        throw new Error(errors.join('; ') || 'Grammar pack failed to load');
      }
      if (errors.length > 0) this.workerError = errors.join('; ');
      const cfg = this.#buildConfig();
      this.#lastConfigKey = JSON.stringify(cfg);
      const client = new GrammarClient(
        (res) => {
          if (this.#client !== client) return;
          this.#onLints(res.docId, res.seq, res.lints, res.skippedIndonesian);
        },
        (msg) => this.#onWorkerCrash(client, packKey, msg),
      );
      this.#client = client;
      await client.init(wasmBase64, idGrammarJson, cfg);
      if (epoch !== this.#epoch || this.#client !== client) {
        client.terminate();
        return;
      }
      this.#loadedPackKey = packKey;
      this.#failedVersion = null;
      this.workerReady = true;
    } catch (e) {
      if (epoch !== this.#epoch) return;
      retry = this.#handleWorkerInitError(packKey, e);
    } finally {
      if (epoch === this.#epoch) {
        this.#initPromise = null;
        this.#initPackKey = '';
      }
    }
    if (retry && epoch === this.#epoch) this.syncGrammar();
  }

  #shutdownWorker(): void {
    this.#epoch++;
    this.#client?.terminate();
    this.#client = null;
    this.#initPromise = null;
    this.#initPackKey = '';
    this.workerReady = false;
    this.#lastConfigKey = '';
    this.#loadedPackKey = '';
  }

  #onUpdate(u: ViewUpdate): void {
    if (u.view !== editorSession.view) return;
    const id = editorSession.activeId;
    if (!id || !this.grammarActiveFor(id)) return;
    if (u.docChanged) {
      if (isComposing(u.view)) {
        this.#clearTimer();
        this.#afterCompose = true;
        return;
      }
      this.#schedule(id, DEBOUNCE_MS);
    } else if (this.#afterCompose && !isComposing(u.view)) {
      this.#afterCompose = false;
      this.#schedule(id, DEBOUNCE_MS);
    }
  }

  #schedule(id: string, ms: number): void {
    this.#clearTimer();
    this.#cancelTimer = later('grammar.debounce', ms, () => {
      this.#cancelTimer = null;
      const view = editorSession.view;
      if (view && isComposing(view)) {
        this.#afterCompose = true;
        return;
      }
      this.#runLint(id);
    });
  }

  #clearTimer(): void {
    this.#cancelTimer?.();
    this.#cancelTimer = null;
  }

  #runLint(id: string): void {
    if (!this.#client?.ready || !this.grammarActiveFor(id)) return;
    const state = editorSession.stateOf(id);
    if (!state) return;
    const seq = ++this.#nextSeq;
    this.#requests.set(id, { seq, doc: state.doc });
    this.#client.lint(id, seq, state.sliceDoc());
  }

  #onLints(docId: string, seq: number, lints: GrammarLint[], skippedIndonesian: number): void {
    const request = this.#requests.get(docId);
    if (request?.seq !== seq || !this.grammarActiveFor(docId)) return;
    if (docId === editorSession.activeId) {
      this.skippedIndonesian = skippedIndonesian > 0;
    }
    const effects = setGrammarLints.of({ doc: request.doc, lints });
    const mark = typeof performance !== 'undefined' && typeof performance.mark === 'function';
    if (mark) performance.mark(`${APPLY_MEASURE}:start`);
    editorSession.update(docId, { effects });
    if (mark) performance.measure(APPLY_MEASURE, `${APPLY_MEASURE}:start`);
  }

  async download(id: PackId): Promise<void> {
    this.busy = { ...this.busy, [id]: true };
    try {
      this.status = await ipc.packDownload(id);
      this.syncGrammar();
    } catch (e) {
      ui.report(e);
    } finally {
      this.busy = { ...this.busy, [id]: false };
    }
  }

  async cancel(id: PackId): Promise<void> {
    try {
      this.status = await ipc.packCancel(id);
    } catch (e) {
      ui.report(e);
    }
  }

  async importLocal(id: PackId, path: string, signaturePath?: string | null): Promise<boolean> {
    this.busy = { ...this.busy, [id]: true };
    try {
      this.status = await ipc.packImport(id, path, signaturePath);
      this.syncGrammar();
      return true;
    } catch (e) {
      ui.report(e);
      return false;
    } finally {
      this.busy = { ...this.busy, [id]: false };
    }
  }

  async remove(id: PackId): Promise<void> {
    this.busy = { ...this.busy, [id]: true };
    try {
      this.status = await ipc.packRemove(id);
      if (id === 'en-grammar' || id === 'id-grammar') {
        this.#shutdownWorker();
        if (!this.hasGrammarPack && settings.grammarEnabled) settings.set('grammarEnabled', false);
      }
      this.syncGrammar();
    } catch (e) {
      ui.report(e);
    } finally {
      this.busy = { ...this.busy, [id]: false };
    }
  }

  async addWord(word: string): Promise<void> {
    try {
      this.status = await ipc.packDictAdd(word);
      this.syncGrammar();
    } catch (e) {
      ui.report(e);
    }
  }

  async removeWord(word: string): Promise<void> {
    try {
      this.status = await ipc.packDictRemove(word);
      this.syncGrammar();
    } catch (e) {
      ui.report(e);
    }
  }

  async ignoreRule(rule: string): Promise<boolean> {
    try {
      this.status = await ipc.packRuleIgnore(rule);
      this.syncGrammar();
      return true;
    } catch (e) {
      ui.report(e);
      return false;
    }
  }

  async restoreRule(rule: string): Promise<void> {
    try {
      this.status = await ipc.packRuleRestore(rule);
      this.syncGrammar();
    } catch (e) {
      ui.report(e);
    }
  }

  async lookupThesaurus(word: string, lang?: 'en' | 'id' | null): Promise<ThesaurusResult> {
    return ipc.thesaurusLookup(word, lang);
  }

  resetProject(): void {
    this.pausedScenes = [];
    this.skippedIndonesian = false;
    this.#clearTimer();
    this.#requests.clear();
  }
}

export const packs = new PacksStore();
