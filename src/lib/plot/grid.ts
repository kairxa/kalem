import type { BinderNode, BinderTree, MetaPatch, PlotColumn, PlotConfig, PlotlineDef } from '../ipc';
import { displayValue, listValue } from '../stores/fields';
import type { PlotOrder } from '../stores/settings.svelte';
import { dropToMove, isNoop, locate, moveDelta, type MoveTarget } from '../stores/tree';
import { uniqueSlug } from './slug';

export type { PlotOrder };
type ColumnKind = 'chapter' | 'placeholder' | 'loose' | 'sort' | 'unsorted';

export interface Column {
  key: string;
  kind: ColumnKind;
  title: string | null;
  kicker: string | null;
  folder: string | null;
  parent: string | null;
  placeholder: PlotColumn | null;
  sortKey: string | null;
  scenes: string[];
}

export interface GridRow {
  id: string;
  name: string | null;
}

export interface GridModel {
  order: PlotOrder;
  columns: Column[];
  rows: GridRow[];
  cells: Map<string, string[]>;
  columnOf: Map<string, string>;
  nodes: Map<string, BinderNode>;
  scenes: BinderNode[];
}

export const NO_PLOTLINE = '';
export const NEW_FOLDER = '\u0000new-folder';

export const cellKey = (column: string, row: string) => `${column}\u0001${row}`;
export const placeholderKey = (id: string) => `ph:${id}`;

const EMPTY_PLOT: PlotConfig = { structure: null, columns: [] };

function sortKeyOf(node: BinderNode): string {
  return displayValue(node.meta.story_sort).trim();
}

export function rowsOf(node: BinderNode, known: ReadonlySet<string>): string[] {
  const out: string[] = [];
  for (const raw of listValue(node.meta.plotlines)) {
    const id = raw.trim();
    if (known.has(id) && !out.includes(id)) out.push(id);
  }
  return out.length ? out : [NO_PLOTLINE];
}

function docsOf(root: BinderNode): BinderNode[] {
  const out: BinderNode[] = [];
  const walk = (nodes: readonly BinderNode[]) => {
    for (const n of nodes) {
      if (n.kind === 'doc') out.push(n);
      else walk(n.children);
    }
  };
  walk(root.children);
  return out;
}

const blank = (key: string, kind: ColumnKind): Column => ({
  key,
  kind,
  title: null,
  kicker: null,
  folder: null,
  parent: null,
  placeholder: null,
  sortKey: null,
  scenes: [],
});

export function manuscriptColumns(tree: BinderTree, plot: PlotConfig): Column[] {
  const root = tree.manuscript;
  const phs = plot.columns;
  const phParents = new Set(phs.map((p) => p.parent));
  const byParent = new Map<string, PlotColumn[]>();
  for (const p of phs) byParent.set(p.parent, [...(byParent.get(p.parent) ?? []), p]);
  const placed = new Set<string>();
  const cols: Column[] = [];

  const phColumn = (p: PlotColumn, kicker: string | null): Column => ({
    ...blank(placeholderKey(p.id), 'placeholder'),
    title: p.title,
    kicker,
    parent: p.parent,
    placeholder: p,
  });
  const chain = (parent: string, anchor: string | null, kicker: string | null) => {
    for (const p of byParent.get(parent) ?? []) {
      if (p.after !== anchor || placed.has(p.id)) continue;
      placed.add(p.id);
      cols.push(phColumn(p, kicker));
      chain(parent, p.id, kicker);
    }
  };
  const visit = (folder: BinderNode, parent: BinderNode | null) => {
    const kids = folder.children;
    const holdsDoc = kids.some((k) => k.kind === 'doc');
    if (!parent) {
      if (holdsDoc) cols.push({ ...blank('root', 'loose'), folder: folder.id });
    } else if (holdsDoc || (kids.length === 0 && !phParents.has(folder.id))) {
      cols.push({
        ...blank(folder.id, 'chapter'),
        title: folder.title,
        kicker: parent === root ? null : parent.title,
        folder: folder.id,
        parent: parent.id,
      });
    }
    const kicker = parent ? folder.title : null;
    chain(folder.id, null, kicker);
    for (const k of kids) {
      if (k.kind === 'folder') visit(k, folder);
      chain(folder.id, k.id, kicker);
    }
    for (const p of byParent.get(folder.id) ?? []) {
      if (placed.has(p.id)) continue;
      placed.add(p.id);
      cols.push(phColumn(p, kicker));
      chain(folder.id, p.id, kicker);
    }
  };
  visit(root, null);
  for (const p of phs) {
    if (placed.has(p.id)) continue;
    placed.add(p.id);
    cols.push(phColumn(p, null));
    chain(p.parent, p.id, null);
  }
  return cols;
}

const collators = new Map<string, Intl.Collator>();
function collatorFor(locale: string): Intl.Collator {
  let c = collators.get(locale);
  if (!c) collators.set(locale, (c = new Intl.Collator(locale, { numeric: true, sensitivity: 'base' })));
  return c;
}

function storyColumns(docs: readonly BinderNode[], sortKeys: ReadonlyMap<string, string>, locale: string): Column[] {
  const collator = collatorFor(locale);
  const first = new Map<string, BinderNode>();
  for (const d of docs) {
    const k = sortKeys.get(d.id);
    if (k && !first.has(k)) first.set(k, d);
  }
  const keys = [...first.keys()].sort((a, b) => collator.compare(a, b) || (a < b ? -1 : a > b ? 1 : 0));
  const cols = keys.map((k) => ({
    ...blank(`sort:${k}`, 'sort'),
    title: displayValue(first.get(k)!.meta.story_date).trim() || k,
    sortKey: k,
  }));
  return [...cols, blank('unsorted', 'unsorted')];
}

export function gridModel(tree: BinderTree, plotlines: readonly PlotlineDef[], plot: PlotConfig | null, order: PlotOrder, locale: string): GridModel {
  const docs = docsOf(tree.manuscript);
  const sortKeys = new Map<string, string>();
  if (order === 'story') for (const d of docs) sortKeys.set(d.id, sortKeyOf(d));
  const columns = order === 'story' ? storyColumns(docs, sortKeys, locale) : manuscriptColumns(tree, plot ?? EMPTY_PLOT);
  const byKey = new Map(columns.map((c) => [c.key, c]));
  const known = new Set(plotlines.map((p) => p.id));
  const cells = new Map<string, string[]>();
  const columnOf = new Map<string, string>();
  const nodes = new Map<string, BinderNode>();
  let unplotted = false;

  const parentOf = new Map<string, string>();
  if (order === 'manuscript') {
    const walk = (folder: BinderNode, key: string) => {
      for (const n of folder.children) {
        if (n.kind === 'doc') parentOf.set(n.id, key);
        else walk(n, n.id);
      }
    };
    walk(tree.manuscript, 'root');
  }
  for (const d of docs) {
    nodes.set(d.id, d);
    const sk = sortKeys.get(d.id);
    const key = order === 'story' ? (sk ? `sort:${sk}` : 'unsorted') : parentOf.get(d.id)!;
    columnOf.set(d.id, key);
    byKey.get(key)?.scenes.push(d.id);
    for (const row of rowsOf(d, known)) {
      if (row === NO_PLOTLINE) unplotted = true;
      const ck = cellKey(key, row);
      const list = cells.get(ck);
      if (list) list.push(d.id);
      else cells.set(ck, [d.id]);
    }
  }
  const rows: GridRow[] = plotlines.map((p) => ({ id: p.id, name: p.name }));
  if (unplotted || (!rows.length && columns.length)) rows.push({ id: NO_PLOTLINE, name: null });
  return { order, columns, rows, cells, columnOf, nodes, scenes: docs };
}

export function cellOf(model: GridModel, column: string, row: string): readonly string[] {
  return model.cells.get(cellKey(column, row)) ?? [];
}

export type Call =
  | { cmd: 'node_create'; parent: string; kind: 'doc' | 'folder'; title: string; index: number | null; meta?: MetaPatch }
  | { cmd: 'node_move'; id: string; parent: string; index: number }
  | { cmd: 'doc_set_meta'; id: string; patch: MetaPatch; lines?: PlotlinesEdit }
  | { cmd: 'plot_set'; plot: PlotConfig; placeholder: string };

function liveFolder(tree: BinderTree, id: string): boolean {
  const at = locate(tree, id);
  return !!at && !at.inTrash && at.node.kind === 'folder';
}

export function placeholderTarget(tree: BinderTree, plot: PlotConfig, ph: PlotColumn): { parent: string; index: number | null } {
  const at = locate(tree, ph.parent);
  if (!at || at.inTrash || at.node.kind !== 'folder') return { parent: tree.manuscript.id, index: null };
  const kids = at.node.children;
  const seen = new Set<string>();
  let anchor = ph.after;
  while (anchor !== null) {
    const i = kids.findIndex((k) => k.id === anchor);
    if (i >= 0) return { parent: ph.parent, index: i + 1 };
    const next = plot.columns.find((p) => p.id === anchor && p.parent === ph.parent);
    if (!next || seen.has(next.id)) return { parent: ph.parent, index: null };
    seen.add(next.id);
    anchor = next.after;
  }
  return { parent: ph.parent, index: 0 };
}

export function withoutPlaceholder(plot: PlotConfig, id: string, anchor: string | null): PlotConfig {
  return { ...plot, columns: plot.columns.filter((c) => c.id !== id).map((c) => (c.after === id ? { ...c, after: anchor } : c)) };
}

export function resolvePlot(plot: PlotConfig, folder: string): PlotConfig {
  return { ...plot, columns: plot.columns.map((c) => (c.after === NEW_FOLDER ? { ...c, after: folder } : c)) };
}

export function restorePlaceholder(plot: PlotConfig, ph: PlotColumn, index: number, folder: string): PlotConfig {
  if (plot.columns.some((c) => c.id === ph.id)) return plot;
  const columns = plot.columns.map((c) => (c.after === folder ? { ...c, after: ph.id } : c));
  columns.splice(Math.min(index, columns.length), 0, ph);
  return { ...plot, columns };
}

function realise(tree: BinderTree, plot: PlotConfig, ph: PlotColumn, untitled: string, inside: Call): Call[] {
  const at = placeholderTarget(tree, plot, ph);
  return [
    { cmd: 'node_create', parent: at.parent, kind: 'folder', title: ph.title?.trim() || untitled, index: at.index },
    inside,
    { cmd: 'plot_set', plot: withoutPlaceholder(plot, ph.id, NEW_FOLDER), placeholder: ph.id },
  ];
}

function lastChapter(tree: BinderTree, plot: PlotConfig): string {
  return manuscriptColumns(tree, plot).filter((c) => c.kind === 'chapter').at(-1)?.folder ?? tree.manuscript.id;
}

export interface PlaceOptions {
  untitled: string;
}

export function cellCreate(
  model: GridModel,
  tree: BinderTree,
  plot: PlotConfig | null,
  column: string,
  row: string,
  title: string,
  opts: PlaceOptions,
): Call[] {
  const col = model.columns.find((c) => c.key === column);
  const name = title.trim();
  if (!col || !name) return [];
  const cfg = plot ?? EMPTY_PLOT;
  const meta: NonNullable<MetaPatch['meta']> = {};
  if (row !== NO_PLOTLINE) meta.plotlines = [row];
  if (col.kind === 'sort') meta.story_sort = col.sortKey;
  const patch: MetaPatch = { status: 'idea', ...(Object.keys(meta).length ? { meta } : {}) };
  const create = (parent: string, index: number | null): Call => ({ cmd: 'node_create', parent, kind: 'doc', title: name, index, meta: patch });
  switch (col.kind) {
    case 'chapter':
      return [create(col.folder!, null)];
    case 'loose':
      return [create(tree.manuscript.id, null)];
    case 'placeholder':
      return realise(tree, cfg, col.placeholder!, opts.untitled, create(NEW_FOLDER, null));
    case 'sort': {
      const last = col.scenes.at(-1);
      const at = last ? locate(tree, last) : null;
      if (at?.parent) return [create(at.parent.id, at.index + 1)];
      return [create(lastChapter(tree, cfg), null)];
    }
    case 'unsorted':
      return [create(lastChapter(tree, cfg), null)];
  }
}

interface PlotlinesEdit {
  from: string;
  to: string;
  mode: 'move' | 'add';
}

export function plotlinesPatch(node: BinderNode, from: string, to: string, mode: 'move' | 'add'): MetaPatch | null {
  if (from === to) return null;
  const list = listValue(node.meta.plotlines).map((x) => x.trim());
  let next: string[];
  if (mode === 'add') {
    if (to === NO_PLOTLINE || list.includes(to)) return null;
    next = [...list, to];
  } else if (to === NO_PLOTLINE) {
    next = list.filter((x) => x !== from);
  } else if (from === NO_PLOTLINE) {
    next = list.includes(to) ? list : [...list, to];
  } else {
    next = list.map((x) => (x === from ? to : x)).filter((x, i, all) => all.indexOf(x) === i);
  }
  if (next.length === list.length && next.every((x, i) => x === list[i])) return null;
  return { meta: { plotlines: next.length ? next : null } };
}

export interface CardTarget {
  column: string;
  row: string;
  at?: { id: string; pos: 'before' | 'after' } | null;
}

export function cardMove(
  model: GridModel,
  tree: BinderTree,
  plot: PlotConfig | null,
  card: { id: string; row: string },
  target: CardTarget,
  mode: 'move' | 'add',
  opts: PlaceOptions,
): Call[] {
  const node = model.nodes.get(card.id);
  const from = model.columnOf.get(card.id);
  const col = model.columns.find((c) => c.key === target.column);
  if (!node || !from || !col) return [];
  const calls: Call[] = [];
  const newColumn = target.column !== from;
  const sameCell = !newColumn && target.row === card.row;
  if (model.order === 'manuscript' && (newColumn || (sameCell && target.at))) {
    if (col.kind === 'placeholder') {
      calls.push(...realise(tree, plot ?? EMPTY_PLOT, col.placeholder!, opts.untitled, { cmd: 'node_move', id: card.id, parent: NEW_FOLDER, index: 0 }));
    } else if (col.folder) {
      const to: MoveTarget | null = target.at && target.at.id !== card.id ? dropToMove(tree, card.id, target.at.id, target.at.pos) : newColumn ? dropToMove(tree, card.id, col.folder, 'inside') : null;
      if (to && !isNoop(tree, card.id, to)) calls.push({ cmd: 'node_move', id: card.id, ...to });
    }
  } else if (model.order === 'story' && newColumn) {
    calls.push({ cmd: 'doc_set_meta', id: card.id, patch: { meta: { story_sort: col.kind === 'sort' ? col.sortKey : null } } });
  }
  const patch = plotlinesPatch(node, card.row, target.row, mode);
  if (patch) calls.push({ cmd: 'doc_set_meta', id: card.id, patch, lines: { from: card.row, to: target.row, mode } });
  return calls;
}

export type MoveKey = 'left' | 'right' | 'up' | 'down' | 'add-up' | 'add-down' | 'earlier' | 'later';

export function keyMove(model: GridModel, tree: BinderTree, plot: PlotConfig | null, card: { id: string; row: string }, key: MoveKey, opts: PlaceOptions): Call[] {
  const from = model.columnOf.get(card.id);
  if (!from) return [];
  if (key === 'earlier' || key === 'later') {
    if (model.order !== 'manuscript') return [];
    const to = moveDelta(tree, card.id, key === 'earlier' ? -1 : 1);
    return to && !isNoop(tree, card.id, to) ? [{ cmd: 'node_move', id: card.id, ...to }] : [];
  }
  if (key === 'left' || key === 'right') {
    const i = model.columns.findIndex((c) => c.key === from);
    const next = model.columns[i + (key === 'left' ? -1 : 1)];
    return next ? cardMove(model, tree, plot, card, { column: next.key, row: card.row }, 'move', opts) : [];
  }
  const r = model.rows.findIndex((x) => x.id === card.row);
  const next = model.rows[r + (key === 'up' || key === 'add-up' ? -1 : 1)];
  if (r < 0 || !next) return [];
  return cardMove(model, tree, plot, card, { column: from, row: next.id }, key.startsWith('add') ? 'add' : 'move', opts);
}

export function addPlaceholder(model: GridModel, tree: BinderTree, plot: PlotConfig | null, title: string): PlotConfig {
  const cfg = plot ?? EMPTY_PLOT;
  const last = model.columns.filter((c) => c.kind !== 'placeholder' || liveFolder(tree, c.placeholder!.parent)).at(-1);
  let parent = tree.manuscript.id;
  let after: string | null = null;
  if (last?.kind === 'placeholder') {
    parent = last.placeholder!.parent;
    after = last.placeholder!.id;
  } else if (last?.kind === 'chapter') {
    parent = last.parent!;
    after = last.folder;
  } else if (last?.kind === 'loose') {
    after = tree.manuscript.children.at(-1)?.id ?? null;
  }
  return { ...cfg, columns: [...cfg.columns, { id: '', title, parent, after }] };
}

export function renamePlaceholder(plot: PlotConfig, id: string, title: string): PlotConfig {
  return { ...plot, columns: plot.columns.map((c) => (c.id === id ? { ...c, title } : c)) };
}

export function removePlaceholder(plot: PlotConfig, id: string): PlotConfig {
  const ph = plot.columns.find((c) => c.id === id);
  return ph ? withoutPlaceholder(plot, id, ph.after) : plot;
}

export function movePlaceholder(model: GridModel, tree: BinderTree, plot: PlotConfig, id: string, dir: -1 | 1): PlotConfig | null {
  const k = model.columns.findIndex((c) => c.key === placeholderKey(id));
  const ph = plot.columns.find((c) => c.id === id);
  const n = model.columns[k + dir];
  if (k < 0 || !ph || !n || n.kind === 'loose' || (n.kind !== 'chapter' && n.kind !== 'placeholder')) return null;
  if (n.kind === 'placeholder' && !liveFolder(tree, n.placeholder!.parent)) return null;
  let cols = plot.columns.map((c) => (c.after === id ? { ...c, after: ph.after } : c));
  const get = (pid: string) => cols.find((c) => c.id === pid)!;
  const set = (pid: string, patch: Partial<PlotColumn>) => (cols = cols.map((c) => (c.id === pid ? { ...c, ...patch } : c)));
  if (dir === 1) {
    const parent = n.kind === 'placeholder' ? get(n.placeholder!.id).parent : n.parent!;
    const anchor = n.kind === 'placeholder' ? n.placeholder!.id : n.folder!;
    cols = cols.map((c) => (c.id !== id && c.parent === parent && c.after === anchor ? { ...c, after: id } : c));
    set(id, { parent, after: anchor });
  } else if (n.kind === 'placeholder') {
    const other = get(n.placeholder!.id);
    set(id, { parent: other.parent, after: other.after });
    set(other.id, { after: id });
  } else {
    const m = model.columns[k - 2];
    const at = locate(tree, n.folder!);
    const parent = n.parent!;
    const before = m?.kind === 'placeholder' && m.placeholder!.id !== id && get(m.placeholder!.id).parent === parent ? m.placeholder!.id : null;
    const sibling = at && at.parent && at.index > 0 ? at.parent.children[at.index - 1].id : null;
    set(id, { parent, after: before ?? sibling });
  }
  return { ...plot, columns: cols };
}

export function plotlineAdd(list: readonly PlotlineDef[], name: string): PlotlineDef[] {
  return [...list, { id: uniqueSlug(name, list.map((p) => p.id)), name: name.trim() }];
}

export function plotlineRename(list: readonly PlotlineDef[], id: string, name: string): PlotlineDef[] {
  return list.map((p) => (p.id === id ? { ...p, name: name.trim() } : p));
}

export function plotlineMove(list: readonly PlotlineDef[], id: string, dir: -1 | 1): PlotlineDef[] | null {
  const i = list.findIndex((p) => p.id === id);
  const j = i + dir;
  if (i < 0 || j < 0 || j >= list.length) return null;
  const next = [...list];
  [next[i], next[j]] = [next[j], next[i]];
  return next;
}

export function plotlineRemove(list: readonly PlotlineDef[], id: string): PlotlineDef[] {
  return list.filter((p) => p.id !== id);
}

export interface Focus {
  column: string;
  row: string;
  id: string | null;
}

export type NavKey = 'left' | 'right' | 'up' | 'down' | 'home' | 'end' | 'first' | 'last';

function slots(model: GridModel, column: string, row: string): (string | null)[] {
  return [...cellOf(model, column, row), null];
}

export function resolveFocus(model: GridModel, focus: Focus | null): Focus | null {
  const first = model.columns[0] && model.rows[0] ? { column: model.columns[0].key, row: model.rows[0].id, id: cellOf(model, model.columns[0].key, model.rows[0].id)[0] ?? null } : null;
  if (!focus) return first;
  const hasRow = model.rows.some((r) => r.id === focus.row);
  const hasCol = model.columns.some((c) => c.key === focus.column);
  if (focus.id === null) return hasRow && hasCol ? focus : first;
  const col = model.columnOf.get(focus.id);
  if (col) {
    if (cellOf(model, col, focus.row).includes(focus.id)) return { column: col, row: focus.row, id: focus.id };
    const row = model.rows.find((r) => cellOf(model, col, r.id).includes(focus.id!));
    if (row) return { column: col, row: row.id, id: focus.id };
  }
  return hasRow && hasCol ? { column: focus.column, row: focus.row, id: null } : first;
}

export function gridNav(model: GridModel, focus: Focus, key: NavKey): Focus | null {
  const cols = model.columns;
  const rows = model.rows;
  const c = cols.findIndex((x) => x.key === focus.column);
  const r = rows.findIndex((x) => x.id === focus.row);
  if (c < 0 || r < 0) return null;
  const here = slots(model, focus.column, focus.row);
  const i = Math.max(0, here.indexOf(focus.id));
  const stop = (ci: number, ri: number, pick: (s: (string | null)[]) => number): Focus => {
    const s = slots(model, cols[ci].key, rows[ri].id);
    return { column: cols[ci].key, row: rows[ri].id, id: s[pick(s)] };
  };
  const lastCard = (s: (string | null)[]) => Math.max(0, s.length - 2);
  switch (key) {
    case 'left':
    case 'right': {
      const ci = c + (key === 'left' ? -1 : 1);
      if (ci < 0 || ci >= cols.length) return null;
      const fromAdd = focus.id === null && here.length > 1;
      return stop(ci, r, (s) => (fromAdd || s.length === 1 ? s.length - 1 : Math.min(i, s.length - 2)));
    }
    case 'up':
      if (i > 0) return { ...focus, id: here[i - 1] };
      return r > 0 ? stop(c, r - 1, lastCard) : null;
    case 'down':
      if (i < here.length - 1) return { ...focus, id: here[i + 1] };
      return r < rows.length - 1 ? stop(c, r + 1, () => 0) : null;
    case 'home':
      return stop(0, r, () => 0);
    case 'end':
      return stop(cols.length - 1, r, () => 0);
    case 'first':
      return stop(0, 0, () => 0);
    case 'last':
      return stop(cols.length - 1, rows.length - 1, lastCard);
  }
}

export const sameFocus = (a: Focus | null, b: Focus | null) => !!a && !!b && a.column === b.column && a.row === b.row && a.id === b.id;
