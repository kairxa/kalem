import type { BinderNode, CountUnit, Counts, FieldDef, FieldType, TagDef } from '../ipc';
import { docsIn } from './board';
import { displayValue, parseNumber } from './fields';
import { findTag } from './tags';

const DEFAULT_COLUMNS = ['title', 'status', 'label', 'meta.pov', 'words', 'synopsis'];

export const metaColumn = (key: string): string => `meta.${key}`;
export const metaKeyOf = (col: string): string | null => (col.startsWith('meta.') ? col.slice(5) : null);

export function allColumns(fields: readonly FieldDef[]): string[] {
  return ['title', 'status', 'label', ...fields.map((f) => metaColumn(f.key)), 'words', 'keywords', 'synopsis'];
}

export function visibleColumns(saved: readonly string[] | null, fields: readonly FieldDef[]): string[] {
  const want = new Set(saved ?? DEFAULT_COLUMNS);
  want.add('title');
  return allColumns(fields).filter((c) => want.has(c));
}

export function toggleColumn(visible: readonly string[], col: string, fields: readonly FieldDef[]): string[] {
  if (col === 'title') return [...visible];
  const set = new Set(visible);
  if (set.has(col)) set.delete(col);
  else set.add(col);
  return visibleColumns([...set], fields);
}

export type OutlineRow =
  | { kind: 'group'; node: BinderNode; depth: number; scenes: number; counts: Counts }
  | { kind: 'row'; node: BinderNode; depth: number };

export function folderRows(folder: BinderNode): OutlineRow[] {
  const rows: OutlineRow[] = [];
  const walk = (nodes: readonly BinderNode[], depth: number) => {
    for (const node of nodes) {
      if (node.kind === 'doc') rows.push({ kind: 'row', node, depth });
      else {
        rows.push({ kind: 'group', node, depth, scenes: docsIn(node).length, counts: node.counts });
        walk(node.children, depth + 1);
      }
    }
  };
  walk(folder.children, 0);
  return rows;
}

type SortDir = 'ascending' | 'descending';
export interface Sort {
  col: string;
  dir: SortDir;
}

export function nextSort(current: Sort | null, col: string): Sort | null {
  if (!current || current.col !== col) return { col, dir: 'ascending' };
  return current.dir === 'ascending' ? { col, dir: 'descending' } : null;
}

export type SortValue = number | string | null;

export interface SortContext {
  fields: readonly FieldDef[];
  unit: CountUnit;
  statuses: readonly TagDef[];
  labels: readonly TagDef[];
  refText?: (value: string) => string;
}

function tagValue(defs: readonly TagDef[], id: string | null): SortValue {
  const def = findTag(defs, id);
  if (!def) return null;
  const i = defs.indexOf(def);
  return i >= 0 ? i : `~${def.id}`;
}

function fieldValue(def: FieldDef | undefined, raw: unknown, refText?: (value: string) => string): SortValue {
  if (raw === null || raw === undefined) return null;
  const type: FieldType | undefined = def?.type;
  if (def?.key === 'beat' && def.reserved && type === 'choice') {
    const id = displayValue(raw as never).trim();
    if (!id) return null;
    const i = def.options.indexOf(id);
    return i >= 0 ? i : `~${id}`;
  }
  if (type === 'number') {
    const n = typeof raw === 'number' ? raw : parseNumber(displayValue(raw as never));
    if (n !== null) return n;
  }
  const text = displayValue(raw as never).trim();
  if (type === 'codex-ref' && refText && text) return refText(text).trim() || null;
  return text || null;
}

export function sortValue(node: BinderNode, col: string, ctx: SortContext): SortValue {
  switch (col) {
    case 'title':
      return node.title.trim() || null;
    case 'status':
      return tagValue(ctx.statuses, node.status);
    case 'label':
      return tagValue(ctx.labels, node.label);
    case 'words':
      return node.counts[ctx.unit];
    case 'keywords':
      return node.keywords.join(', ').trim() || null;
    case 'synopsis':
      return node.synopsis?.trim() || null;
  }
  const key = metaKeyOf(col);
  if (!key) return null;
  return fieldValue(ctx.fields.find((f) => f.key === key), node.meta[key], ctx.refText);
}

function compareValues(a: Exclude<SortValue, null>, b: Exclude<SortValue, null>, collator: Intl.Collator): number {
  if (typeof a === 'number' && typeof b === 'number') return a - b;
  if (typeof a === 'number') return -1;
  if (typeof b === 'number') return 1;
  return collator.compare(a, b);
}

export function sortNodes(nodes: readonly BinderNode[], sort: Sort, ctx: SortContext, locale: string): BinderNode[] {
  const collator = new Intl.Collator(locale, { numeric: true, sensitivity: 'base' });
  const sign = sort.dir === 'ascending' ? 1 : -1;
  const keyed = nodes.map((node, i) => ({ node, i, v: sortValue(node, sort.col, ctx) }));
  keyed.sort((x, y) => {
    if (x.v === null || y.v === null) return x.v === y.v ? x.i - y.i : x.v === null ? 1 : -1;
    return sign * compareValues(x.v, y.v, collator) || x.i - y.i;
  });
  return keyed.map((k) => k.node);
}
