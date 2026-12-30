import { importCoverFile, pickCoverDialog } from '../compile/cover';
import { isValidSeriesNumber } from '../compile/coverPath';
import {
  attachEpubFields,
  BUNDLED_FONT,
  comicDocsInScope,
  compileErrorText,
  countText,
  defaultPath,
  folderOptions,
  FORMAT_LABEL,
  FORMATS,
  safeSeriesNumber,
  sameConfig,
  scopeCount,
  scopeExistsIn,
  scopeNameOf,
  scopeOf,
  scopeValue,
  USES,
  warningText,
  writeCause,
  type ComicDocRef,
  type ScopeCount,
} from '../compile/helpers';
import { save } from '../ipc/dialog';
import { t } from '../i18n';
import {
  ipc,
  onCompileProgress,
  type CompileConfig,
  type CompileFormat,
  type CompilePreset,
  type CompileProgress,
  type CompileScope,
  type CompileWarning,
} from '../ipc';
import { binder } from './binder.svelte';
import { collections } from './collections.svelte';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';
import { ui } from './ui.svelte';

export {
  BUNDLED_FONT,
  comicDocsInScope,
  compileErrorText,
  countText,
  defaultPath,
  folderOptions,
  FORMAT_LABEL,
  FORMATS,
  scopeCount,
  scopeOf,
  scopeValue,
  USES,
  warningText,
  writeCause,
};

class CompileStore {
  config = $state.raw<CompileConfig | null>(null);
  drafts = $state<Record<CompileFormat, CompilePreset> | null>(null);
  format = $state<CompileFormat>('pdf');
  author = $state('');
  cover = $state<string | null>(null);
  description = $state('');
  series = $state('');
  seriesNumber = $state('');
  fonts = $state.raw<string[] | null>(null);
  collectionIds = $state.raw<Record<string, string[]>>({});
  running = $state(false);
  coverBusy = $state(false);
  activeJob = $state.raw<{ format: CompileFormat; scope: CompileScope; scopeLabel: string | null } | null>(null);
  progress = $state.raw<CompileProgress | null>(null);
  error = $state<string | null>(null);
  scopeGone = $state.raw<CompileFormat[]>([]);
  #token = 0;
  #jobSeq = 0;
  #activeJobOrigin: { id: number; session: number; root: string } | null = null;
  #pendingSave: Promise<void> = Promise.resolve();

  #isCurrentJob(): boolean {
    return (
      this.running &&
      !!this.activeJob &&
      !!this.#activeJobOrigin &&
      this.#activeJobOrigin.session === project.session &&
      this.#activeJobOrigin.root === project.info?.root
    );
  }

  #matchesOrigin(jobId: number, session: number, root: string): boolean {
    return this.#activeJobOrigin?.id === jobId && project.session === session && project.info?.root === root;
  }

  get preset(): CompilePreset | null {
    return this.drafts?.[this.format] ?? null;
  }

  get count(): ScopeCount | null {
    const scope = this.preset?.scope;
    if (!scope) return null;
    return scopeCount(binder.tree, scope, scope.kind === 'collection' ? this.collectionIds[scope.id] : null);
  }

  get comicDocs(): ComicDocRef[] {
    const scope = this.preset?.scope;
    if (!scope) return [];
    return comicDocsInScope(binder.tree, scope, scope.kind === 'collection' ? this.collectionIds[scope.id] : null);
  }

  #clearJobState(clearError = false): void {
    this.running = false;
    if (clearError) this.error = null;
    this.progress = null;
    this.activeJob = null;
    this.#activeJobOrigin = null;
  }

  #sameLoadOrigin(token: number, session: number, root: string | null): boolean {
    return token === this.#token && project.session === session && (project.info?.root ?? null) === root;
  }

  #applyLoadedConfig(config: CompileConfig, active: typeof this.activeJob): void {
    this.config = config;
    this.drafts = Object.fromEntries(config.presets.map((p) => [p.format, structuredClone(p)])) as Record<CompileFormat, CompilePreset>;
    this.format = active ? active.format : (config.last ?? 'pdf');
    if (active) {
      this.drafts[active.format] = {
        ...this.drafts[active.format],
        scope: structuredClone(active.scope),
      };
    }
    this.author = config.author ?? '';
    this.cover = config.cover ?? null;
    this.description = config.description ?? '';
    this.series = config.series ?? '';
    this.seriesNumber = config.series_number ?? '';
    this.scopeGone = [];
    this.fixScopes();
    void this.loadFonts();
    this.#evalScope();
  }

  async load(): Promise<void> {
    const token = ++this.#token;
    const originSession = project.session;
    const originRoot = project.info?.root ?? null;
    if (!this.#isCurrentJob()) this.#clearJobState(true);
    this.collectionIds = {};
    await this.#pendingSave;
    if (!this.#sameLoadOrigin(token, originSession, originRoot)) return;
    let config: CompileConfig;
    try {
      config = await ipc.compileConfig();
    } catch (e) {
      if (this.#sameLoadOrigin(token, originSession, originRoot)) {
        this.error = compileErrorText(e);
      }
      return;
    }
    if (!this.#sameLoadOrigin(token, originSession, originRoot)) return;
    const active = this.#isCurrentJob() ? this.activeJob : null;
    if (!active && this.running) this.#clearJobState();
    this.#applyLoadedConfig(config, active);
  }

  fixScopes(): void {
    if (!this.drafts) return;
    const ids = collections.list.map((c) => c.id);
    const activeFormat = this.#isCurrentJob() ? this.activeJob?.format ?? null : null;
    const gone: CompileFormat[] = [];
    for (const f of FORMATS) {
      if (activeFormat && f === activeFormat) continue;
      const draft = this.drafts[f];
      if (scopeExistsIn(draft.scope, binder.tree, ids)) continue;
      this.drafts[f] = { ...draft, scope: { kind: 'manuscript' } };
      gone.push(f);
    }
    if (gone.length) this.scopeGone = [...new Set([...this.scopeGone, ...gone])];
  }

  get nothing(): boolean {
    return this.count?.docs === 0;
  }

  get seriesNumberInvalid(): boolean {
    return !!this.series.trim() && !isValidSeriesNumber(this.seriesNumber);
  }

  #enqueueSave(fn: () => Promise<boolean>): Promise<boolean> {
    const run = this.#pendingSave.then(fn, fn);
    this.#pendingSave = run.then(
      () => undefined,
      () => undefined,
    );
    return run;
  }

  #sameProject(session: number, root: string | null): boolean {
    return project.session === session && (project.info?.root ?? null) === root;
  }

  async #persistCover(path: string | null, token: number, session: number, root: string | null): Promise<boolean> {
    return this.#enqueueSave(async () => {
      if (!this.#sameLoadOrigin(token, session, root) || !this.config) return false;
      const next: CompileConfig = { ...this.config };
      if (path) next.cover = path;
      else delete next.cover;
      try {
        const saved = await ipc.compileConfigSet(next);
        if (!this.#sameProject(session, root)) return false;
        this.config = saved;
        if (this.#sameLoadOrigin(token, session, root)) this.cover = saved.cover ?? null;
        return true;
      } catch (e) {
        if (this.#sameProject(session, root)) ui.report(e);
        return false;
      }
    });
  }

  async #runCoverAction(work: (isCurrent: () => boolean) => Promise<string | null | undefined>): Promise<boolean> {
    if (this.running || this.coverBusy || !this.config) return false;
    const token = this.#token;
    const session = project.session;
    const root = project.info?.root ?? null;
    const isCurrent = () => this.#sameLoadOrigin(token, session, root);
    this.coverBusy = true;
    try {
      const next = await work(isCurrent);
      if (next === undefined || !isCurrent()) return false;
      return await this.#persistCover(next, token, session, root);
    } finally {
      this.coverBusy = false;
    }
  }

  pickCover(): Promise<boolean> {
    return this.#runCoverAction(async (isCurrent) => (await pickCoverDialog(isCurrent)) ?? undefined);
  }

  importCover(file: File): Promise<boolean> {
    return this.#runCoverAction(async (isCurrent) => (await importCoverFile(file, isCurrent)) ?? undefined);
  }

  removeCover(): Promise<boolean> {
    if (!this.cover) return Promise.resolve(false);
    return this.#runCoverAction(async () => null);
  }

  saveMeta(): Promise<boolean> {
    if (!this.config || !this.drafts) return Promise.resolve(false);
    const session = project.session;
    const root = project.info?.root ?? null;
    const description = this.description;
    const series = this.series;
    const seriesNumber = this.seriesNumber;
    const invalid = this.seriesNumberInvalid;
    return this.#enqueueSave(async () => {
      if (!this.#sameProject(session, root) || !this.config) return false;
      const base = this.config;
      const next: CompileConfig = {
        author: base.author,
        last: base.last,
        presets: base.presets,
      };
      attachEpubFields(next, {
        cover: base.cover ?? null,
        description,
        series,
        seriesNumber: safeSeriesNumber(series, seriesNumber, invalid, base),
      });
      if (sameConfig(next, base)) return true;
      try {
        const saved = await ipc.compileConfigSet(next);
        if (!this.#sameProject(session, root)) return false;
        this.config = saved;
        return true;
      } catch (e) {
        if (this.#sameProject(session, root)) ui.report(e);
        return false;
      }
    });
  }

  close(): void {
    if (!this.running && this.config && this.drafts) void this.saveMeta();
    this.#token++;
    this.drafts = null;
    this.error = null;
    if (!this.#isCurrentJob()) this.#clearJobState();
    this.scopeGone = [];
  }

  reset(): void {
    this.#jobSeq++;
    this.running = false;
    this.activeJob = null;
    this.#activeJobOrigin = null;
    this.close();
    this.config = null;
    this.fonts = null;
  }

  async loadFonts(): Promise<void> {
    if (this.fonts) return;
    try {
      const list = await ipc.fontsList();
      this.fonts = [...new Set(list.map((f) => f.family))].filter((f) => f !== BUNDLED_FONT);
    } catch (e) {
      console.warn('[kalem] fonts_list', e);
      this.fonts = [];
    }
  }

  setFormat(format: CompileFormat): void {
    this.format = format;
    this.#evalScope();
  }

  update(patch: Partial<CompilePreset>): void {
    if (!this.drafts) return;
    this.drafts[this.format] = { ...this.drafts[this.format], ...patch };
    if (patch.scope) {
      this.scopeGone = this.scopeGone.filter((f) => f !== this.format);
      this.#evalScope();
    }
  }

  #evalScope(): void {
    const scope = this.preset?.scope;
    if (scope?.kind !== 'collection' || this.collectionIds[scope.id]) return;
    if (!collections.list.some((c) => c.id === scope.id)) return;
    const token = this.#token;
    ipc.collectionEval(scope.id).then(
      (ids) => {
        if (token === this.#token) this.collectionIds = { ...this.collectionIds, [scope.id]: ids };
      },
      (e) => console.warn('[kalem] collection_eval', e),
    );
  }

  #next(): CompileConfig | null {
    const config = this.config;
    const preset = this.preset;
    if (!config || !preset) return null;
    const next: CompileConfig = {
      author: this.author.trim() || null,
      last: this.format,
      presets: config.presets.map((p) => (p.format === this.format ? $state.snapshot(preset) : p)),
    };
    attachEpubFields(next, {
      cover: this.cover,
      description: this.description,
      series: this.series,
      seriesNumber: safeSeriesNumber(this.series, this.seriesNumber, this.seriesNumberInvalid, config),
    });
    return next;
  }

  async savePdfPreset(nextPdf: CompilePreset): Promise<boolean> {
    if (!this.drafts || !this.config) return false;
    const originSession = project.session;
    const originRoot = project.info?.root ?? null;
    const isOrigin = () => project.session === originSession && (project.info?.root ?? null) === originRoot;
    const prevPdf = structuredClone($state.snapshot(this.drafts.pdf));
    const pdfSnap = structuredClone($state.snapshot(nextPdf));
    this.drafts.pdf = structuredClone(pdfSnap);
    let ok = false;
    const saveOp = this.#pendingSave.then(async () => {
      if (!isOrigin() || !this.config) return;
      const nextConfig: CompileConfig = {
        ...(this.#next() ?? this.config),
        presets: this.config.presets.map((p) => (p.format === 'pdf' ? structuredClone(pdfSnap) : p)),
      };
      ok = await this.#savePendingConfig(nextConfig, isOrigin);
    });
    this.#pendingSave = saveOp.catch(() => {});
    try {
      await saveOp;
      return ok;
    } catch {
      if (isOrigin() && this.drafts) this.drafts.pdf = prevPdf;
      return false;
    }
  }

  async #savePendingConfig(next: CompileConfig, isOrigin: () => boolean): Promise<boolean> {
    if (sameConfig(next, this.config)) return true;
    const saved = await ipc.compileConfigSet(next);
    if (!isOrigin()) return false;
    this.config = saved;
    return true;
  }

  async #attachProgressListener(isOrigin: () => boolean): Promise<{ unlisten: () => void; start: () => void }> {
    let asked = false;
    let job: number | null = null;
    const unlisten = await onCompileProgress((p) => {
      if (!asked || !isOrigin()) return;
      if (job === null) {
        if (p.stage !== 'reading' || p.done !== 0) return;
        job = p.job;
      }
      if (p.job === job) this.progress = p;
    });
    return {
      unlisten,
      start: () => {
        asked = true;
      },
    };
  }

  #announceCompileDone(
    path: string,
    result: { path: string; warnings: CompileWarning[] },
    isOrigin: () => boolean,
  ): void {
    const name = path.split(/[\\/]/).pop() ?? path;
    const text = [t('compile.done', { name }), ...result.warnings.map(warningText)].join(' ');
    if (isOrigin()) ui.compileOpen = false;
    ui.toast(text, 'info', {
      key: 'compile',
      action: {
        label: t('compile.showInFolder'),
        run: () => void ipc.compileReveal(result.path || path).catch((e) => ui.report(e)),
      },
    });
  }

  #reportRunError(e: unknown, format: CompileFormat | undefined, isOrigin: () => boolean): void {
    console.warn('[kalem] compile', e);
    const text = compileErrorText(e, format);
    if (isOrigin() && ui.compileOpen) this.error = text;
    else ui.toast(text, 'error');
  }

  #finishRun(jobId: number, sameOrigin: boolean): void {
    if (this.#activeJobOrigin?.id !== jobId) return;
    this.#clearJobState();
    if (sameOrigin) this.fixScopes();
  }

  #canRun(next: CompileConfig | null, root: string | undefined): boolean {
    return (
      !this.running &&
      !this.coverBusy &&
      !!next &&
      !!root &&
      !this.nothing &&
      !(USES.cover(this.format) && this.seriesNumberInvalid)
    );
  }

  async run(): Promise<boolean> {
    const initial = this.#next();
    const root = project.info?.root;
    if (!this.#canRun(initial, root) || !initial || !root) return false;
    const format = this.format;
    const preset = initial.presets.find((p) => p.format === format)!;
    const jobId = ++this.#jobSeq;
    const originSession = project.session;
    const isOrigin = () => this.#matchesOrigin(jobId, originSession, root);
    this.running = true;
    this.#activeJobOrigin = { id: jobId, session: originSession, root };
    this.activeJob = { format, scope: structuredClone(preset.scope), scopeLabel: scopeNameOf(preset.scope, binder.tree, collections.list) };
    this.error = null;
    this.progress = null;
    let unlisten: (() => void) | null = null;
    let compiling = false;
    try {
      await editorSession.flushAll();
      await this.#pendingSave;
      if (!isOrigin()) return false;
      const next = this.#next() ?? initial;
      if (!(await this.#savePendingConfig(next, isOrigin))) return false;
      const path = await save({
        title: t('compile.saveTitle'),
        defaultPath: defaultPath(root, project.info?.title ?? '', format),
        filters: [{ name: t(FORMAT_LABEL[format]), extensions: [format] }],
      });
      if (!path || !isOrigin()) return false;
      const listener = await this.#attachProgressListener(isOrigin);
      unlisten = listener.unlisten;
      if (!isOrigin()) return false;
      this.progress = { job: -1, stage: 'reading', done: 0, total: this.count?.docs ?? 0 };
      listener.start();
      compiling = true;
      const result = await ipc.compile(preset, path);
      this.#announceCompileDone(path, result, isOrigin);
      return true;
    } catch (e) {
      this.#reportRunError(e, compiling ? format : undefined, isOrigin);
      return false;
    } finally {
      unlisten?.();
      this.#finishRun(jobId, isOrigin());
    }
  }
}

export const compile = new CompileStore();
