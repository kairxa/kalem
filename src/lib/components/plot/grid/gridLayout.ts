import { t } from '../../../i18n';
import type { BinderNode, CountUnit, Counts, PlotStructure, TagDef } from '../../../ipc';
import { beatOf, fieldValueLabel } from '../../../plot/beats';
import { cellOf, rowsOf, type Column, type GridModel, type MoveKey, type NavKey } from '../../../plot/grid';
import { displayValue } from '../../../stores/fields';
import { formatCount } from '../../../stores/stats.svelte';
import { sameTag, tagName } from '../../../stores/tags';
import { scenesText } from '../../board/text';
import type { CardView } from './Card.svelte';
import { sceneWhen } from './labels';

export const MAX_TITLE = 200;
const COL_MAX = 216;
const COL_MIN = 210;
const PLANNED = 0.84;
const BUFFER = 2;

interface StatusLookup {
  exact: Map<string, TagDef>;
  norm: Map<string, TagDef>;
}

interface PartRun {
  key: string;
  start: number;
  end: number;
  kicker: string;
  total: number;
}

interface CardViewContext {
  statusLookup: StatusLookup;
  statusNone: string;
  stubLabel: string;
  structure: PlotStructure | null;
  known: ReadonlySet<string>;
  unit: CountUnit;
  pickCount: (counts: Counts | null | undefined) => number;
}

export function buildStatusLookup(statuses: readonly TagDef[]): StatusLookup {
  const exact = new Map<string, TagDef>();
  const norm = new Map<string, TagDef>();
  for (const d of statuses) {
    exact.set(d.id, d);
    norm.set(d.id.toLowerCase().replace(/\s+/g, ''), d);
  }
  return { exact, norm };
}

export function buildCardView(node: BinderNode, ctx: CardViewContext): CardView {
  const rawStatus = node.status;
  let status: TagDef | null = null;
  if (rawStatus?.trim()) {
    status =
      ctx.statusLookup.exact.get(rawStatus) ??
      ctx.statusLookup.norm.get(rawStatus.toLowerCase().replace(/\s+/g, '')) ??
      { id: rawStatus, name: null, color: 'nezumi' };
  }
  const statusText = status ? tagName(status, 'status') : ctx.statusNone;
  const count = ctx.pickCount(node.counts);
  const stub = count === 0 && sameTag(rawStatus, 'idea');
  const countText = stub ? ctx.stubLabel : formatCount(count, ctx.unit);
  const pov = displayValue(node.meta.pov).trim();
  const when = sceneWhen(displayValue(node.meta.story_date), displayValue(node.meta.story_sort));
  const synopsis = node.synopsis?.trim() ?? '';
  const beat = beatOf(node);
  const beatLabel = ctx.structure && beat ? fieldValueLabel(ctx.structure, 'beat', beat) : null;
  const primary = rowsOf(node, ctx.known)[0];
  return {
    statusColor: status?.color ?? 'none',
    unset: !status,
    statusText,
    stub,
    countText,
    pov,
    whenText: when.text,
    whenSort: when.sort,
    synopsis,
    beat,
    beatLabel,
    primary,
    cardLabel: t('plot.cardLabel', { title: node.title, status: statusText, count: countText }),
    menuLabel: t('plot.menu.label', { name: node.title }),
  };
}

export function computeColCounts(
  columns: readonly Column[],
  nodes: ReadonlyMap<string, BinderNode>,
  pickCount: (counts: Counts | null | undefined) => number,
): Map<string, number> {
  const out = new Map<string, number>();
  for (const c of columns) {
    let sum = 0;
    for (const id of c.scenes) {
      const node = nodes.get(id);
      if (node) sum += pickCount(node.counts);
    }
    out.set(c.key, sum);
  }
  return out;
}

export function computePartRuns(
  columns: readonly Column[],
  colCounts: ReadonlyMap<string, number>,
): { runs: PartRun[]; runOf: Int32Array } {
  const runs: PartRun[] = [];
  const runOf = new Int32Array(columns.length);
  columns.forEach((c, i) => {
    let run = runs[runs.length - 1];
    if (!run || columns[i - 1].kicker !== c.kicker) {
      run = { key: c.key, start: i, end: i, kicker: c.kicker ?? '', total: 0 };
      runs.push(run);
    }
    run.end = i + 1;
    run.total += colCounts.get(c.key) ?? 0;
    runOf[i] = runs.length - 1;
  });
  return { runs, runOf };
}

export function computeColumnSizes(
  columns: readonly Column[],
  viewport: number,
  labelW: number,
  narrow: boolean,
): { edges: Float64Array; template: string } {
  let planned = 0;
  for (const c of columns) if (c.kind === 'placeholder') planned++;
  const units = columns.length - planned + planned * PLANNED;
  const room = (viewport || 1440) - labelW - (narrow ? 24 : 64);
  const fit = units > 0 ? Math.floor(room / units) : COL_MAX;
  const fits = fit >= COL_MIN;
  const w = fits ? fit : COL_MAX;
  const p = Math.floor(w * PLANNED);
  const widths = columns.map((c) => (c.kind === 'placeholder' ? p : w));
  if (fits && widths.length) {
    widths[widths.length - 1] += Math.max(0, Math.floor(room - widths.reduce((a, b) => a + b, 0)));
  }
  const edges = new Float64Array(columns.length + 1);
  edges[0] = labelW;
  widths.forEach((x, i) => (edges[i + 1] = edges[i] + x));
  const track = fits || planned ? widths.map((x) => `${x}px`).join(' ') : `repeat(${columns.length}, ${w}px)`;
  return { edges, template: `${labelW}px ${track}` };
}

export function edgeAfter(edges: Float64Array, x: number): number {
  let lo = 0;
  let hi = edges.length - 1;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (edges[mid + 1] > x) hi = mid;
    else lo = mid + 1;
  }
  return lo;
}

export function windowAt(
  edges: Float64Array,
  colCount: number,
  left: number,
  width: number,
  labelW: number,
): [number, number] {
  const first = Math.max(0, edgeAfter(edges, left + labelW) - BUFFER);
  return [Math.min(first, colCount), Math.min(colCount, edgeAfter(edges, left + width) + 2 + BUFFER)];
}

export function computeShownIndices(
  colCount: number,
  win: readonly [number, number],
  pinnedKeys: readonly (string | null | undefined)[],
  colIndex: ReadonlyMap<string, number>,
): number[] {
  const end = Math.min(win[1], colCount);
  const keep = new Set<number>();
  for (let i = Math.min(win[0], end); i < end; i++) keep.add(i);
  for (const key of pinnedKeys) {
    const idx = key ? colIndex.get(key) : undefined;
    if (idx !== undefined) keep.add(idx);
  }
  return [...keep].sort((a, b) => a - b);
}

export function computeShownParts(
  tiers: boolean,
  shownIndices: readonly number[],
  partRuns: { runs: readonly PartRun[]; runOf: Int32Array },
): PartRun[] {
  if (!tiers) return [];
  const seen = new Set<number>();
  for (const ci of shownIndices) seen.add(partRuns.runOf[ci]);
  return [...seen].sort((a, b) => a - b).map((ri) => partRuns.runs[ri]);
}

export function formatWhere(tpl: string, column: string, plotline: string): string {
  return tpl.replace('{column}', column).replace('{plotline}', plotline);
}

export function cleanSceneTitle(s: string): string {
  return s.replace(/[\r\n]+/g, ' ').slice(0, MAX_TITLE);
}

export function pasteSceneTitle(
  current: string,
  start: number,
  end: number,
  pasted: string,
): { next: string; caret: number } {
  const inserted = pasted.replace(/\r\n|\r|\n/g, ' ');
  const next = (current.slice(0, start) + inserted + current.slice(end)).slice(0, MAX_TITLE);
  const caret = Math.min(next.length, start + inserted.length);
  return { next, caret };
}

type KeyLike = Pick<KeyboardEvent, 'key' | 'shiftKey' | 'ctrlKey' | 'metaKey' | 'altKey'>;

const NAV_KEYS: Record<string, NavKey> = {
  ArrowLeft: 'left',
  ArrowRight: 'right',
  ArrowUp: 'up',
  ArrowDown: 'down',
  Home: 'home',
  End: 'end',
};

export function isContextMenuKey(e: Pick<KeyLike, 'key' | 'shiftKey'>): boolean {
  return e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10');
}

export function isPrintableKey(e: Pick<KeyLike, 'key' | 'ctrlKey' | 'metaKey' | 'altKey'>): boolean {
  return !e.ctrlKey && !e.metaKey && !e.altKey && [...e.key].length === 1;
}

export function resolveNavKey(e: Pick<KeyLike, 'key' | 'ctrlKey' | 'metaKey' | 'altKey'>): NavKey | null {
  if (e.altKey || e.metaKey || !(e.key in NAV_KEYS)) return null;
  const key = NAV_KEYS[e.key];
  if (!e.ctrlKey) return key;
  if (key === 'home') return 'first';
  if (key === 'end') return 'last';
  return null;
}

export function resolveAltMoveKey(e: KeyLike): MoveKey | null {
  if (!e.altKey || e.ctrlKey || e.metaKey) return null;
  switch (e.key) {
    case 'ArrowLeft':
      return 'left';
    case 'ArrowRight':
      return 'right';
    case 'ArrowUp':
      return e.shiftKey ? 'add-up' : 'up';
    case 'ArrowDown':
      return e.shiftKey ? 'add-down' : 'down';
    case 'PageUp':
      return 'earlier';
    case 'PageDown':
      return 'later';
    default:
      return null;
  }
}

type HeaderKeyAction = { kind: 'rename' } | { kind: 'move'; dir: -1 | 1 } | { kind: 'menu' };

export function resolveRowKeyAction(e: KeyLike): HeaderKeyAction | null {
  if (e.key === 'F2' && !e.altKey && !e.ctrlKey) return { kind: 'rename' };
  if (e.altKey && !e.ctrlKey && !e.metaKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
    return { kind: 'move', dir: e.key === 'ArrowUp' ? -1 : 1 };
  }
  if (isContextMenuKey(e)) return { kind: 'menu' };
  return null;
}

export function resolveColumnKeyAction(e: KeyLike, colKind: Column['kind']): HeaderKeyAction | null {
  const named = colKind === 'chapter' || colKind === 'placeholder';
  if (e.key === 'F2' && named && !e.altKey && !e.ctrlKey) return { kind: 'rename' };
  if (colKind === 'placeholder' && e.altKey && !e.ctrlKey && !e.metaKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) {
    return { kind: 'move', dir: e.key === 'ArrowLeft' ? -1 : 1 };
  }
  if (named && isContextMenuKey(e)) return { kind: 'menu' };
  return null;
}

type CardPlainKeyAction =
  | { kind: 'place' }
  | { kind: 'open' }
  | { kind: 'select'; nextSelected: boolean }
  | { kind: 'rename' };

export function resolveCardPlainKey(
  e: Pick<KeyLike, 'key' | 'ctrlKey' | 'metaKey' | 'altKey'>,
  armed: boolean,
  selected: boolean,
): CardPlainKeyAction | null {
  if (e.ctrlKey || e.metaKey || e.altKey) return null;
  if (e.key === 'Enter') {
    if (armed) return { kind: 'place' };
    return selected ? { kind: 'open' } : { kind: 'select', nextSelected: true };
  }
  if (e.key === ' ') return { kind: 'select', nextSelected: !selected };
  if (e.key === 'F2') return { kind: 'rename' };
  return null;
}

export function formatColumnMeta(col: Column, colCounts: ReadonlyMap<string, number>, unit: CountUnit): string {
  const n = col.scenes.length;
  return n ? `${scenesText(n)} · ${formatCount(colCounts.get(col.key) ?? 0, unit)}` : scenesText(0);
}

export function sceneCountInRow(model: GridModel, row: string): number {
  let n = 0;
  for (const col of model.columns) n += cellOf(model, col.key, row).length;
  return n;
}

export function findSceneRow(model: GridModel, column: string, id: string, primary: string): string {
  if (cellOf(model, column, primary).includes(id)) return primary;
  return model.rows.find((r) => cellOf(model, column, r.id).includes(id))?.id ?? primary;
}
