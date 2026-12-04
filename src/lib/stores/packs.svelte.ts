import { untrack } from 'svelte';
import type { EditorState } from '@codemirror/state';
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
  #cancelTimer: (() => void) | null = null;
  #afterCompose = false;
  #seq = new Map<string, number>();
  #lastConfigKey = '';
  #epoch = 0;
  #failedVersion: string | null = null;
  #recoveredOnce = false;

  async start(): Promise<void> {
    if (this.#started) return;
    this.#started = true;
    this.#installHooks();
    try {
      this.status = await ipc.packsStatus();
    } catch (e) {
      console.warn('[kalem] packs_status', e);
      return;
    }
    void onPacksChanged((s) => this.#applyStatus(s)).catch(() => {});
    this.syncGrammar();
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

  grammarActiveFor(id: string | null | undefined): boolean {
    if (!id || !settings.grammarEnabled || !this.isInstalled('en-grammar')) return false;
    if (this.isScenePaused(id)) return false;
    const at = untrack(() => binder.find(id));
    return !!at && at.node.kind === 'doc' && !at.inTrash;
  }

  #applyStatus(next: PacksStatus): void {
    const prevGrammar = this.pack('en-grammar');
    this.status = next;
    const nowGrammar = this.pack('en-grammar');
    if (prevGrammar?.state === 'installed' && nowGrammar?.state !== 'installed') {
      this.#shutdownWorker();
      this.#failedVersion = null;
      this.#recoveredOnce = false;
    } else if (nowGrammar?.state === 'installed' && nowGrammar.version !== prevGrammar?.version) {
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
    const enabled = settings.grammarEnabled && this.isInstalled('en-grammar');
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
    if (this.#client?.ready) return;
    if (this.#initPromise) return this.#initPromise;
    const installedVersion = this.pack('en-grammar')?.version ?? 'installed';
    if (this.#failedVersion === installedVersion) return;
    const epoch = this.#epoch;
    this.#initPromise = (async () => {
      try {
        this.workerError = null;
        const [{ GrammarClient }, wasmBase64] = await Promise.all([
          import('../writing/grammar'),
          ipc.packWasmBytes('en-grammar'),
        ]);
        if (epoch !== this.#epoch) return;
        const cfg = this.#buildConfig();
        this.#lastConfigKey = JSON.stringify(cfg);
        const client = new GrammarClient(
          (res) => this.#onLints(res.docId, res.seq, res.body, res.lints, res.skippedIndonesian),
          (msg) => {
            this.workerError = msg;
            this.workerReady = false;
            this.#client = null;
            if (!this.#recoveredOnce && this.isInstalled('en-grammar') && settings.grammarEnabled) {
              this.#recoveredOnce = true;
              this.syncGrammar();
            } else {
              this.#failedVersion = installedVersion;
            }
          },
        );
        this.#client = client;
        await client.init(wasmBase64, cfg);
        if (epoch !== this.#epoch) {
          client.terminate();
          return;
        }
        this.#failedVersion = null;
        this.workerReady = true;
      } catch (e) {
        this.workerError = e instanceof Error ? e.message : String(e);
        this.workerReady = false;
        this.#failedVersion = installedVersion;
        this.#client?.terminate();
        this.#client = null;
      } finally {
        this.#initPromise = null;
      }
    })();
    return this.#initPromise;
  }

  #shutdownWorker(): void {
    this.#epoch++;
    this.#client?.terminate();
    this.#client = null;
    this.#initPromise = null;
    this.workerReady = false;
    this.#lastConfigKey = '';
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
    const body = state.sliceDoc();
    const seq = (this.#seq.get(id) ?? 0) + 1;
    this.#seq.set(id, seq);
    this.#client.lint(id, seq, body);
  }

  #onLints(docId: string, seq: number, body: string, lints: GrammarLint[], skippedIndonesian: number): void {
    if (this.#seq.get(docId) !== seq || !this.grammarActiveFor(docId)) return;
    if (docId === editorSession.activeId) {
      this.skippedIndonesian = skippedIndonesian > 0;
    }
    const effects = setGrammarLints.of({ text: body, lints });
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
      if (id === 'en-grammar') {
        this.#shutdownWorker();
        if (settings.grammarEnabled) settings.set('grammarEnabled', false);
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

  async lookupThesaurus(word: string): Promise<ThesaurusResult> {
    return ipc.thesaurusLookup(word);
  }

  resetProject(): void {
    this.pausedScenes = [];
    this.skippedIndonesian = false;
    this.#clearTimer();
    this.#seq.clear();
  }
}

export const packs = new PacksStore();
