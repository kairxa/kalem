import { t, type MessageKey } from '../i18n';
import {
  KalemError,
  type BinderNode,
  type BinderTree,
  type CompileConfig,
  type CompileFormat,
  type CompileScope,
  type CompileWarning,
} from '../ipc';
import { folderName } from '../paths';
import { os } from '../platform';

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
  cover: (f: CompileFormat) => f === 'epub',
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

function findBinderNode(node: BinderNode, id: string): BinderNode | null {
  if (node.id === id) return node;
  for (const c of node.children) {
    const hit = findBinderNode(c, id);
    if (hit) return hit;
  }
  return null;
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
    const folder = findBinderNode(tree.manuscript, scope.id);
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
    const folder = findBinderNode(tree.manuscript, scope.id);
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

export function countText(c: ScopeCount): string {
  const docs = t('compile.scopeCount', { docs: c.docs });
  return c.excluded ? `${docs} · ${t('compile.scopeExcluded', { count: c.excluded })}` : docs;
}

export function scopeNameOf(
  scope: CompileScope,
  tree: BinderTree | null,
  collectionsList: readonly { id: string; name: string }[],
): string | null {
  if (scope.kind === 'manuscript') return null;
  if (scope.kind === 'folder') {
    const node = tree ? findBinderNode(tree.manuscript, scope.id) : null;
    return node && node.kind === 'folder' ? node.title : null;
  }
  return collectionsList.find((c) => c.id === scope.id)?.name ?? null;
}

export function scopeExistsIn(
  scope: CompileScope,
  tree: BinderTree | null,
  collectionIds: readonly string[] | null,
): boolean {
  if (scope.kind === 'manuscript') return true;
  if (scope.kind === 'folder') {
    if (!tree) return true;
    const node = findBinderNode(tree.manuscript, scope.id);
    return !!node && node.kind === 'folder';
  }
  return !collectionIds || collectionIds.includes(scope.id);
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
    case 'gutter_narrow':
      return t('compile.warnGutterNarrow', {
        inside: w.inside_mm,
        recommended: w.recommended_mm,
        pages: w.pages,
      });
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
  if (kind === 'invalid') {
    if (/nothing to compile/i.test(raw)) return t('compile.error', { message: t('compile.errNothing') });
    if (/absolute file path|export path|inside the project|overwrite the project/i.test(raw)) {
      return t('compile.error', { message: t('compile.errInvalidPath') });
    }
    return t('compile.error', { message: raw });
  }
  if (kind === 'not_found') return t('compile.error', { message: t('compile.errNotFound') });
  if (kind !== 'io' && kind !== 'busy') return t('compile.error', { message: raw });
  const cause = writeCause(kind, raw);
  const detail = raw.charAt(0).toLowerCase() + raw.slice(1);
  const message = cause ? t(cause) : t('compile.errIo', { detail });
  return format ? t('compile.errSave', { format: FORMAT_NAME[format], message }) : t('compile.error', { message });
}

export function sameConfig(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (typeof a !== 'object' || typeof b !== 'object' || !a || !b || Array.isArray(a) !== Array.isArray(b)) return false;
  if (Array.isArray(a)) {
    const ba = b as unknown[];
    return a.length === ba.length && a.every((v, i) => sameConfig(v, ba[i]));
  }
  const ra = a as Record<string, unknown>;
  const rb = b as Record<string, unknown>;
  const ka = Object.keys(ra).filter((k) => ra[k] !== undefined);
  const kb = Object.keys(rb).filter((k) => rb[k] !== undefined);
  return ka.length === kb.length && ka.every((k) => sameConfig(ra[k], rb[k]));
}

export function attachEpubFields(
  next: CompileConfig,
  fields: { cover: string | null; description: string; series: string; seriesNumber: string },
): void {
  const cover = fields.cover?.trim();
  const description = fields.description.replace(/\r\n?/g, '\n').trim();
  const series = fields.series.trim().split(/\s+/).join(' ');
  const seriesNumber = series ? fields.seriesNumber.trim() : '';
  if (cover) next.cover = cover;
  if (description) next.description = description;
  if (series) next.series = series;
  if (seriesNumber) next.series_number = seriesNumber;
}

export function safeSeriesNumber(
  series: string,
  seriesNumber: string,
  invalid: boolean,
  saved: CompileConfig,
): string {
  const normSeries = series.trim().split(/\s+/).join(' ');
  if (!normSeries) return '';
  if (!invalid) return seriesNumber;
  return saved.series === normSeries ? (saved.series_number ?? '') : '';
}
