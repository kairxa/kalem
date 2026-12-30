import type { ProjectOpenContext } from '../ipc/types/ProjectOpenContext';
import { tick } from 'svelte';
import { ipc, onOpenProgress, type BookPatch, type FieldDef, type ImportKind, type ImportResult, type PlotConfig, type PlotlineDef, type ProjectInfo, type ProjectSnapshot, type RecentProject, type OpenProgress, type StartupProject, type Targets, type CodexKindMove, type CodexKindPatch, type Ink } from '../ipc';
import { openInitialMobileDoc, openStarterManuscriptDoc } from './binderComic';
import { mobile } from '../mobile/hooks.svelte';
import { assets } from './assets.svelte';
import { binder } from './binder.svelte';
import { board } from './board.svelte';
import { codex } from './codex.svelte';
import { names } from './names.svelte';
import { packs } from './packs.svelte';
import { research } from './research.svelte';
import { revision } from './revision.svelte';
import { collections } from './collections.svelte';
import { compile } from './compile.svelte';
import { conflicts } from './conflicts.svelte';
import { history } from './history.svelte';
import { search } from './search.svelte';
import { sceneFind } from './sceneFind.svelte';
import { flushSketch, flushStyle, resetInlineSaveState, settleBatch } from './sketchFlush';
import { runBackupExport, runBackupFlushBarrier, runBackupImport } from './projectBackup';
import { editorSession } from './editorSession.svelte';
import { settings } from './settings.svelte';
import { stats } from './stats.svelte';
import { ui } from './ui.svelte';
import type { ProjectTemplate } from '../ipc/types/ProjectTemplate';
import { getLocale, t } from '../i18n';
import { later } from '../timers';

const nextFrame = () =>
  new Promise<void>((done) => {
    setTimeout(done, 1000);
    if (typeof requestAnimationFrame === 'function') requestAnimationFrame(() => setTimeout(done));
    else setTimeout(done);
  });

const OPEN_SHOW_MS = 200;
const OPEN_SLOW_MS = 3000;
const ANNOUNCE_AFTER_MS = 150;

type OpenOptions = { quiet?: boolean; allowDiscard?: boolean; onCloseRefused?: (message: string) => void };

class ProjectStore {
  #info = $state.raw<ProjectInfo | null>(null);
  get info(): ProjectInfo | null {
    return this.#info;
  }
  set info(v: ProjectInfo | null) {
    this.#info = v;
    codex.kinds = v?.codex_kinds ?? [];
  }
  session = $state(0);
  #sessionHooks = new Set<() => void>();

  onSession(hook: () => void): () => void {
    this.#sessionHooks.add(hook);
    return () => this.#sessionHooks.delete(hook);
  }

  #nextSession(): void {
    this.session++;
    this.#plotFailed = false;
    this.#targetsFailed = false;
    this.#plotQueue = Promise.resolve();
    this.#targetsQueue = Promise.resolve(true);
    for (const hook of this.#sessionHooks) hook();
  }
  recent = $state.raw<RecentProject[]>([]);
  #recentSeq = 0;
  starting = $state(true);
  busy = $state(false);
  #backupPending = false;
  #plotFailed = false;
  #targetsFailed = false;
  openProgress = $state.raw<OpenProgress | null>(null);
  startShown = $state(false);
  openPhase = $state<'idle' | 'opening' | 'slow'>('idle');

  async loadRecent(): Promise<void> {
    const seq = ++this.#recentSeq;
    try {
      const list = (await ipc.recentProjects()) ?? [];
      if (seq === this.#recentSeq) this.recent = list;
    } catch (e) {
      ui.report(e);
    }
  }

  async removeRecent(path: string): Promise<boolean> {
    if (this.busy || this.#backupPending) return false;
    const seq = ++this.#recentSeq;
    try {
      const list = (await ipc.recentRemove(path)) ?? [];
      if (seq === this.#recentSeq) this.recent = list;
      return true;
    } catch (e) { ui.report(e); return false; }
  }

  async deleteLocalProject(path: string, token: string): Promise<boolean> {
    if (this.busy || this.#backupPending) return false;
    const seq = ++this.#recentSeq;
    this.busy = true;
    try {
      const list = (await ipc.projectDeleteLocal(path, token)) ?? [];
      if (seq === this.#recentSeq) this.recent = list;
      return true;
    } catch (e) { ui.report(e); return false; }
    finally { this.busy = false; }
  }

  #starterDeps() {
    return {
      session: this.session,
      getSession: () => this.session,
      navSeq: ui.viewSeq,
      getNavSeq: () => ui.viewSeq,
      getView: () => ui.view,
      isCompact: () => mobile.isCompact,
      isBlocked: () => mobile.contentsOpen || mobile.marginOpen || ui.settingsOpen,
      tree: binder.tree,
      findNode: (id: string) => binder.find(id),
      setSelected: (id: string) => { binder.selectedId = id; },
      getActiveId: () => editorSession.activeId,
      openDoc: (id: string, opts: { shouldApply: () => boolean }) => editorSession.open(id, opts),
      focusEditor: () => editorSession.focus(),
      focusComicBoard: (id: string) => { if (!ui.comicFocusBoard?.()) ui.pendingComicBoardFocus = id; },
    };
  }

  async create(path: string, title: string, template?: ProjectTemplate | null): Promise<boolean> {
    const ok = await this.#load(() => ipc.projectCreate(path, title, template ?? null, template === 'comic' ? getLocale() : null));
    if (!ok) return false;
    await openStarterManuscriptDoc(this.#starterDeps());
    return true;
  }

  async openGuide(lang: string): Promise<boolean> {
    if (!(await this.#load(() => ipc.guideOpen(lang)))) return false;
    if (ui.focus) ui.setFocus(false);
    const manuscript = binder.tree?.manuscript;
    const first =
      manuscript?.children.map((c) => c.children.find((n) => n.kind === 'doc') ?? (c.kind === 'doc' ? c : null)).find((n) => n) ?? null;
    if (first) {
      await binder.select(first.id, { holdInput: true });
      await tick();
      editorSession.focus();
    }
    return true;
  }

  async open(path: string, opts: OpenOptions = {}): Promise<boolean> {
    if (this.busy || this.#backupPending) return false;
    const off = await onOpenProgress((p) => {
      if (!this.openProgress || p.done > this.openProgress.done) this.openProgress = p;
      if (this.starting) this.startShown = true;
    }).catch(() => null);
    const timers = [
      later('project.openShow', OPEN_SHOW_MS, () => {
        if (this.openPhase === 'idle') this.openPhase = 'opening';
      }),
      later('project.openSlow', OPEN_SLOW_MS, () => {
        if (this.starting && !this.startShown) {
          this.startShown = true;
          const id = setTimeout(() => (this.openPhase = 'slow'), ANNOUNCE_AFTER_MS);
          timers.push(() => clearTimeout(id));
        } else this.openPhase = 'slow';
      }),
    ];
    try {
      const ok = await this.#load(() => ipc.projectOpen(path), opts);
      if (ok) await this.#autoOpenMobileScene();
      return ok;
    } finally {
      timers.forEach((cancel) => cancel());
      off?.();
      this.openProgress = null;
      this.openPhase = 'idle';
    }
  }

  async importProject(kind: ImportKind, source: string, dest: string, lang: string): Promise<ImportResult | null> {
    if (this.busy || this.#backupPending) return null;
    this.busy = true;
    try {
      await settleBatch();
      if (this.info && !(await flushSketch({ closing: true, allowDiscard: true }))) return null;
      if (this.info && !(await flushStyle())) { ui.toast(t('lenses.saveFailedClose'), 'error'); return null; }
      if (this.info && !(await editorSession.closeAll())) return null;
      conflicts.beginOpen();
      const result = await ipc.importProject(kind, source, dest, lang);
      this.#adopt(result.snapshot);
      return result;
    } finally {
      conflicts.endOpen();
      this.busy = false;
    }
  }

  openContext = $state.raw<ProjectOpenContext | null>(null);

  reload(snapshot: ProjectSnapshot): void {
    if (snapshot.open && this.openContext?.instance !== snapshot.open.instance) return;
    this.info = snapshot.project;
    binder.setTree(snapshot.tree);
    stats.refreshSoon();
  }

  async setFields(fields: FieldDef[]): Promise<boolean> {
    if (this.busy) return false;
    const session = this.session;
    const next = await ipc.fieldsSet(fields);
    if (this.session !== session || this.busy) return false;
    this.info = next;
    return true;
  }

  async createKind(name: string, color: Ink): Promise<string | null> {
    if (this.busy) return null;
    const session = this.session;
    try {
      const made = await ipc.codexKindCreate(name, color);
      if (this.session !== session || this.busy) return null;
      this.info = made.project;
      return `custom:${made.id}`;
    } catch (e) {
      if (this.session === session && !this.busy) ui.report(e);
      return null;
    }
  }

  async setKind(id: string, patch: CodexKindPatch): Promise<boolean> {
    if (this.busy) return false;
    const session = this.session;
    try {
      const next = await ipc.codexKindSet(id, patch);
      if (this.session !== session || this.busy) return false;
      this.info = next;
      return true;
    } catch (e) {
      if (this.session === session && !this.busy) ui.report(e);
      return false;
    }
  }

  async deleteKind(id: string, moveTo: CodexKindMove | null): Promise<boolean> {
    if (this.busy) return false;
    const session = this.session;
    try {
      const next = await ipc.codexKindDelete(id, moveTo);
      if (this.session !== session || this.busy) return false;
      this.info = next;
      await codex.load();
      if (this.session !== session || this.busy) return false;
      const tree = await ipc.binderTree();
      if (this.session !== session || this.busy) return false;
      binder.setTree(tree);
      return true;
    } catch (e) {
      if (this.session === session && !this.busy) ui.report(e);
      return false;
    }
  }

  #plotQueue: Promise<unknown> = Promise.resolve();

  setPlotlines(edit: (current: PlotlineDef[]) => PlotlineDef[]): Promise<boolean> {
    return this.#queuePlot(async (info) => ipc.plotlinesSet(edit(info.plotlines)));
  }

  setPlot(edit: (current: PlotConfig) => PlotConfig): Promise<boolean> {
    return this.#queuePlot(async (info) => ipc.plotSet(edit(info.plot)));
  }

  setBook(patch: BookPatch): Promise<boolean> {
    return this.#queuePlot(async () => ipc.bookSet(patch));
  }

  #queuePlot(call: (info: ProjectInfo) => Promise<ProjectInfo>): Promise<boolean> {
    const root = this.info?.root;
    const session = this.session;
    if (!root || this.busy) return Promise.resolve(false);
    const run = this.#plotQueue.then(async () => {
      if (!this.info || this.info.root !== root || this.session !== session || this.busy) return false;
      try {
        const next = await call(this.info);
        if (this.session !== session || this.busy) return false;
        this.info = next;
        this.#plotFailed = false;
      } catch (e) {
        if (this.session !== session || this.busy) return false;
        this.#plotFailed = true;
        ui.report(e);
        return false;
      }
      return true;
    });
    this.#plotQueue = run;
    return run;
  }

  #targetsQueue: Promise<boolean> = Promise.resolve(true);

  setTargets(patch: Partial<Targets>): Promise<boolean> {
    const root = this.info?.root;
    const session = this.session;
    if (!root) return Promise.resolve(false);
    const run = this.#targetsQueue.then(async () => {
      if (!this.info || this.info.root !== root || this.session !== session) return false;
      try {
        const next = await ipc.targetsSet({ ...this.info.targets, ...patch });
        if (this.session !== session) return false;
        this.info = next;
        this.#targetsFailed = false;
      } catch (e) {
        if (this.session !== session) return false;
        this.#targetsFailed = true;
        ui.report(e);
        return false;
      }
      return true;
    });
    this.#targetsQueue = run;
    return run;
  }

  async #flushPlotAndTargets(): Promise<boolean> {
    const session = this.session;
    let prevPlot: Promise<unknown> | null = null;
    while (prevPlot !== this.#plotQueue) {
      prevPlot = this.#plotQueue;
      const res = await prevPlot.catch(() => false);
      if (res === false && this.session === session) return false;
    }
    let prevTargets: Promise<boolean> | null = null;
    while (prevTargets !== this.#targetsQueue) {
      prevTargets = this.#targetsQueue;
      const res = await prevTargets.catch(() => false);
      if (res === false && this.session === session) return false;
    }
    return this.session === session && !this.#plotFailed && !this.#targetsFailed;
  }

  flushForBackup(): Promise<boolean> {
    return runBackupFlushBarrier({
      getSession: () => this.session,
      hasProject: () => !!this.info,
      flushPlotAndTargets: () => this.#flushPlotAndTargets(),
    });
  }

  async exportBackup(): Promise<'saved' | 'cancelled' | 'failed' | 'busy'> {
    if (this.busy || this.#backupPending || !this.info || !this.openContext) return 'busy';
    this.#backupPending = true;
    try {
      return await runBackupExport(
        {
          getSession: () => this.session,
          hasProject: () => !!this.info,
          flushPlotAndTargets: () => this.#flushPlotAndTargets(),
          getInstance: () => this.openContext?.instance ?? null,
          isBusy: () => this.busy,
          setBusy: (b) => {
            this.busy = b;
          },
        },
        this.session,
        this.openContext.instance,
      );
    } finally {
      this.busy = false;
      this.#backupPending = false;
    }
  }

  async importBackup(): Promise<'restored' | 'cancelled' | 'failed' | 'busy'> {
    if (this.busy || this.#backupPending) return 'busy';
    this.busy = true;
    try {
      return await runBackupImport({ hasProject: () => !!this.info, adopt: (s) => this.#adopt(s), autoOpenMobileScene: () => this.#autoOpenMobileScene() });
    } finally {
      this.busy = false;
    }
  }

  async startup(enabled: boolean): Promise<void> {
    try {
      if (!enabled || this.info) return;
      let found: StartupProject | null;
      try {
        found = await ipc.projectStartup();
      } catch (e) {
        console.warn('[kalem] project_startup', e);
        return;
      }
      if (!found) return;
      if (found.outcome !== 'open') {
        ui.toast(t(found.outcome === 'missing' ? 'startup.missing' : 'startup.crashed', { title: found.title }), 'warn', { key: 'startup-reopen', ms: 10_000 });
        return;
      }
      const opened = !this.info && (await this.open(found.path, { quiet: true }));
      if (opened) await nextFrame();
      await ipc.projectStartupDone(opened).catch((e) => console.warn('[kalem] project_startup_done', e));
      if (!opened && !this.info) ui.toast(t('startup.failed', { title: found.title }), 'warn', { key: 'startup-reopen', ms: 10_000 });
    } finally {
      this.starting = false;
    }
  }

  async close(): Promise<void> {
    if (!this.info || this.busy || this.#backupPending) return;
    this.busy = true;
    try {
      await settleBatch();
      if (!(await flushSketch({ closing: true, allowDiscard: true }))) return;
      if (!(await flushStyle())) return void ui.toast(t('lenses.saveFailedClose'), 'error');
      if (!(await editorSession.closeAll())) return;
      await binder.settleMeta();
      this.#nextSession();
      this.openContext = null;
      ui.clearTransientToasts();
      try {
        await ipc.projectClose();
      } catch (e) {
        ui.report(e);
      }
      this.info = null;
      binder.reset();
      board.reset();
      collections.reset();
      compile.reset();
      stats.reset();
      history.reset();
      search.reset();
      sceneFind.reset();
      conflicts.reset();
      codex.reset();
      names.reset();
      assets.reset();
      revision.reset();
      research.reset();
      packs.resetProject();
      this.#resetProjectUi(false);
      ui.view = 'welcome';
    } finally {
      this.busy = false;
    }
    await this.loadRecent();
  }

  #resetProjectUi(clearToasts = true): void {
    if (clearToasts) ui.clearTransientToasts();
    resetInlineSaveState();
    ui.switcherOpen = false;
    ui.switcherMode = 'all';
    ui.recentTargets = [];
    ui.confirm = null;
    ui.codexTab = 'cast';
    ui.codexSub = 'cast';
    ui.plotSub = 'plot';
    ui.codexReturnId = null;
    ui.codexReturn = false;
    ui.pendingComicBoardFocus = null;
    ui.thesaurusPopover = null;
    ui.grammarPopover = null;
    ui.veilPopoverOpen = false;
    ui.sprintPopoverOpen = false;
    ui.closeQuoteCard();
  }

  async #load(fn: () => Promise<ProjectSnapshot>, opts: OpenOptions = {}): Promise<boolean> {
    if (this.busy || this.#backupPending) return false;
    this.busy = true;
    try {
      await settleBatch();
      if (!(await flushSketch({ closing: true, allowDiscard: opts.allowDiscard ?? true, onCloseRefused: opts.onCloseRefused }))) {
        return false;
      }
      if (!(await flushStyle())) { if (!opts.quiet) ui.toast(t('lenses.saveFailedClose'), 'error'); return false; }
      if (!(await editorSession.closeAll(opts))) return false;
      await Promise.all([binder.settleMeta(), this.#plotQueue.catch(() => {})]);
      conflicts.beginOpen();
      this.#adopt(await fn());
      return true;
    } catch (e) {
      if (!opts.quiet) ui.report(e);
      return false;
    } finally {
      conflicts.endOpen();
      this.busy = false;
    }
  }

  async #autoOpenMobileScene(): Promise<void> {
    if (!mobile.isCompact || !this.info) return;
    await openInitialMobileDoc({
      ...this.#starterDeps(),
      savedId: settings.lastScene(this.info.id),
      openContents: () => mobile.openContents('manuscript'),
    });
  }

  #adopt(snapshot: ProjectSnapshot): void {
    this.#nextSession();
    editorSession.reset();
    binder.reset();
    board.reset();
    collections.reset();
    compile.reset();
    stats.reset();
    history.reset();
    search.reset();
    sceneFind.reset();
    conflicts.adoptOpen(snapshot.open?.instance);
    codex.reset();
    names.reset();
    assets.reset();
    revision.reset();
    research.reset();
    packs.resetProject();
    this.#resetProjectUi();
    this.info = snapshot.project;
    this.openContext = snapshot.open ?? null;
    binder.setTree(snapshot.tree);
    ui.view = 'write';
    void stats.refresh();
    void collections.load();
    void conflicts.load();
    void codex.load();
    void assets.load();
    void revision.load();
    void research.load();
  }
}

export const project = new ProjectStore();
