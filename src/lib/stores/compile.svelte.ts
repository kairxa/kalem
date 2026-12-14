import { save } from '../ipc/dialog';
import { t, type MessageKey } from '../i18n';
import {
  ipc,
  onCompileProgress,
  KalemError,
  type BinderNode,
  type BinderTree,
  type CompileConfig,
  type CompileFormat,
  type CompilePreset,
  type CompileProgress,
  type CompileScope,
  type CompileWarning,
} from '../ipc';
import { folderName } from '../paths';
import { os } from '../platform';
import { binder } from './binder.svelte';
import { collections } from './collections.svelte';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';
import { ui } from './ui.svelte';

export const FORMATS: readonly CompileFormat[] = ['docx', 'pdf', 'epub', 'md', 'html'];
export const FORMAT_LABEL: Record<CompileFormat, MessageKey> = {
  md: 'compile.formatMd',
  html: 'compile.formatHtml',
  docx: 'compile.formatDocx',
  epub: 'compile.formatEpub',
  pdf: 'compile.formatPdf',
};
export const BUNDLED_FONT = 'Libertinus Serif';

export const USES = {
  page: (f: CompileFormat) => f === 'pdf' || f === 'docx',
  font: (f: CompileFormat) => f !== 'md',
  heads: (f: CompileFormat) => f === 'pdf' || f === 'docx',
  comments: (f: CompileFormat) => f === 'docx' || f === 'md',
};

export function scopeValue(scope: CompileScope): string {
  return scope.kind === 'manuscript' ? 'manuscript' : `${scope.kind}:${scope.id}`;
}
export function scopeOf(value: string): CompileScope {
  if (value.startsWith('folder:')) return { kind: 'folder', id: value.slice(7) };
  if (value.startsWith('collection:')) return { kind: 'collection', id: value.slice(11) };
  return { kind: 'manuscript' };
}

export function folderOptions(tree: BinderTree | null): { id: string; title: string; depth: number }[] {
  const out: { id: string; title: string; depth: number }[] = [];
  const walk = (node: BinderNode, depth: number) => {
    for (const c of node.children) {
      if (c.kind !== 'folder') continue;
      out.push({ id: c.id, title: c.title, depth });
      walk(c, depth + 1);
    }
  };
  if (tree) walk(tree.manuscript, 0);
  return out;
}

export interface ScopeCount {
  docs: number;
  excluded: number;
}

export function scopeCount(tree: BinderTree | null, scope: CompileScope, ids?: readonly string[] | null): ScopeCount | null {
  if (!tree) return null;
  const count: ScopeCount = { docs: 0, excluded: 0 };
  const walk = (node: BinderNode, left: boolean) => {
    const out = left || node.compile === false;
    if (node.kind === 'folder') node.children.forEach((c) => walk(c, out));
    else if (out || node.doc_type === 'vn' || node.doc_type === 'comic') count.excluded++;
    else count.docs++;
  };
  if (scope.kind === 'manuscript') {
    tree.manuscript.children.forEach((c) => walk(c, false));
    return count;
  }
  if (scope.kind === 'folder') {
    const folder = findNode(tree.manuscript, scope.id);
    if (!folder || folder.kind !== 'folder') return null;
    folder.children.forEach((c) => walk(c, false));
    return count;
  }
  if (!ids) return null;
  const state = new Map<string, boolean>();
  const mark = (node: BinderNode, left: boolean) => {
    const out = left || node.compile === false;
    if (node.kind === 'doc') state.set(node.id, !out && node.doc_type !== 'vn' && node.doc_type !== 'comic');
    node.children.forEach((c) => mark(c, out));
  };
  tree.manuscript.children.forEach((c) => mark(c, false));
  for (const id of ids) {
    const included = state.get(id);
    if (included === undefined) continue;
    if (included) count.docs++;
    else count.excluded++;
  }
  return count;
}

export interface ComicDocRef {
  id: string;
  title: string;
}

export function comicDocsInScope(tree: BinderTree | null, scope: CompileScope, ids?: readonly string[] | null): ComicDocRef[] {
  if (!tree) return [];
  const out: ComicDocRef[] = [];
  const collect = (node: BinderNode, folderExcluded: boolean) => {
    if (node.kind === 'folder') {
      const next = folderExcluded || node.compile === false;
      node.children.forEach((c) => collect(c, next));
    } else if (!folderExcluded && node.doc_type === 'comic') {
      out.push({ id: node.id, title: node.title });
    }
  };
  if (scope.kind === 'manuscript') {
    tree.manuscript.children.forEach((c) => collect(c, false));
    return out;
  }
  if (scope.kind === 'folder') {
    const folder = findNode(tree.manuscript, scope.id);
    if (!folder || folder.kind !== 'folder') return [];
    folder.children.forEach((c) => collect(c, false));
    return out;
  }
  if (!ids) return [];
  const live = new Map<string, ComicDocRef>();
  const index = (node: BinderNode, folderExcluded: boolean) => {
    if (node.kind === 'folder') {
      const next = folderExcluded || node.compile === false;
      node.children.forEach((c) => index(c, next));
    } else if (!folderExcluded && node.doc_type === 'comic') {
      live.set(node.id, { id: node.id, title: node.title });
    }
  };
  tree.manuscript.children.forEach((c) => index(c, false));
  for (const id of ids) {
    const hit = live.get(id);
    if (hit) out.push(hit);
  }
  return out;
}

function findNode(node: BinderNode, id: string): BinderNode | null {
  if (node.id === id) return node;
  for (const c of node.children) {
    const hit = findNode(c, id);
    if (hit) return hit;
  }
  return null;
}

export function countText(c: ScopeCount): string {
  const docs = t('compile.scopeCount', { docs: c.docs });
  return c.excluded ? `${docs} · ${t('compile.scopeExcluded', { count: c.excluded })}` : docs;
}

export function warningText(w: CompileWarning): string {
  switch (w.kind) {
    case 'font_missing':
      return t('compile.warnFont', { font: w.font });
    case 'images_skipped':
      return t('compile.warnImages', { count: w.count });
    case 'comments_skipped':
      return t('compile.warnComments', { count: w.count });
    case 'glyphs_missing':
      return t('compile.warnGlyphsMissing', { script: w.script });
  }
}

export function defaultPath(root: string, title: string, format: CompileFormat): string {
  const sep = root.includes('\\') && !root.includes('/') ? '\\' : '/';
  const trimmed = root.replace(/[\\/]+$/, '');
  const cut = trimmed.lastIndexOf(sep);
  const parent = cut > 0 ? trimmed.slice(0, cut) : cut === 0 ? sep : trimmed;
  const name = folderName(title);
  return `${parent.endsWith(sep) ? parent : parent + sep}${name}.${format}`;
}

function messageOf(e: unknown): string {
  if (e instanceof KalemError) return e.message.startsWith(`${e.cmd}: `) ? e.message.slice(e.cmd.length + 2) : e.message;
  return e instanceof Error ? e.message : String(e);
}

const FORMAT_NAME: Record<CompileFormat, string> = { md: 'Markdown', html: 'HTML', docx: 'DOCX', epub: 'EPUB', pdf: 'PDF' };

export function writeCause(kind: string | null, raw: string, win = os === 'win'): MessageKey | null {
  const code = (codes: string) => win && new RegExp(`os error (${codes})\\)`).test(raw);
  if (kind === 'busy' || /being used by another process|sharing violation|resource busy|text file busy/i.test(raw) || code('32|33')) return 'compile.errLocked';
  if (/no space left|disk (is )?full|not enough space|quota exceeded/i.test(raw) || code('39|112')) return 'compile.errDiskFull';
  if (/permission denied|access is denied|operation not permitted|read-only file system/i.test(raw) || code('5')) return 'compile.errDenied';
  return null;
}

export function compileErrorText(e: unknown, format?: CompileFormat): string {
  const raw = messageOf(e);
  const kind = e instanceof KalemError ? e.kind : null;
  if (kind === 'invalid') return t('compile.error', { message: /nothing to compile/i.test(raw) ? t('compile.errNothing') : t('compile.errInvalidPath') });
  if (kind === 'not_found') return t('compile.error', { message: t('compile.errNotFound') });
  if (kind !== 'io' && kind !== 'busy') return t('compile.error', { message: raw });
  const cause = writeCause(kind, raw);
  const detail = raw.charAt(0).toLowerCase() + raw.slice(1);
  const message = cause ? t(cause) : t('compile.errIo', { detail });
  return format ? t('compile.errSave', { format: FORMAT_NAME[format], message }) : t('compile.error', { message });
}

function scopeName(scope: CompileScope): string | null {
  if (scope.kind === 'manuscript') return null;
  if (scope.kind === 'folder') {
    const node = binder.tree ? findNode(binder.tree.manuscript, scope.id) : null;
    return node && node.kind === 'folder' ? node.title : null;
  }
  return collections.list.find((c) => c.id === scope.id)?.name ?? null;
}

function scopeExists(scope: CompileScope, tree: BinderTree | null, collectionIds: readonly string[] | null): boolean {
  if (scope.kind === 'manuscript') return true;
  if (scope.kind === 'folder') {
    if (!tree) return true;
    const node = findNode(tree.manuscript, scope.id);
    return !!node && node.kind === 'folder';
  }
  return !collectionIds || collectionIds.includes(scope.id);
}

function same(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (typeof a !== 'object' || typeof b !== 'object' || !a || !b || Array.isArray(a) !== Array.isArray(b)) return false;
  const ka = Object.keys(a);
  const kb = Object.keys(b);
  return ka.length === kb.length && ka.every((k) => same((a as Record<string, unknown>)[k], (b as Record<string, unknown>)[k]));
}

class CompileStore {
  config = $state.raw<CompileConfig | null>(null);
  drafts = $state<Record<CompileFormat, CompilePreset> | null>(null);
  format = $state<CompileFormat>('pdf');
  author = $state('');
  fonts = $state.raw<string[] | null>(null);
  collectionIds = $state.raw<Record<string, string[]>>({});
  running = $state(false);
  activeJob = $state.raw<{ format: CompileFormat; scope: CompileScope; scopeLabel: string | null } | null>(null);
  progress = $state.raw<CompileProgress | null>(null);
  error = $state<string | null>(null);
  scopeGone = $state.raw<CompileFormat[]>([]);
  #token = 0;
  #jobSeq = 0;
  #activeJobOrigin: { id: number; session: number; root: string } | null = null;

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
      if (scopeExists(draft.scope, binder.tree, ids)) continue;
      this.drafts[f] = { ...draft, scope: { kind: 'manuscript' } };
      gone.push(f);
    }
    if (gone.length) this.scopeGone = [...new Set([...this.scopeGone, ...gone])];
  }

  get nothing(): boolean {
    return this.count?.docs === 0;
  }

  close(): void {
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
    return {
      author: this.author.trim() || null,
      last: this.format,
      presets: config.presets.map((p) => (p.format === this.format ? $state.snapshot(preset) : p)),
    };
  }

  async #savePendingConfig(next: CompileConfig, isOrigin: () => boolean): Promise<boolean> {
    if (same(next, this.config)) return true;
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

  async run(): Promise<boolean> {
    const next = this.#next();
    const root = project.info?.root;
    if (this.running || !next || !root || this.nothing) return false;
    const format = this.format;
    const preset = next.presets.find((p) => p.format === format)!;
    const jobId = ++this.#jobSeq;
    const originSession = project.session;
    const isOrigin = () => this.#matchesOrigin(jobId, originSession, root);
    this.running = true;
    this.#activeJobOrigin = { id: jobId, session: originSession, root };
    this.activeJob = { format, scope: structuredClone(preset.scope), scopeLabel: scopeName(preset.scope) };
    this.error = null;
    this.progress = null;
    let unlisten: (() => void) | null = null;
    let compiling = false;
    try {
      await editorSession.flushAll();
      if (!isOrigin()) return false;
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
