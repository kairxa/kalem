import type { BinderNode, BinderTree, Counts } from '../ipc';
import { contains, dropToMove, locate, type DropPosition, type MoveTarget } from './tree';

export type Scope = { kind: 'folder'; id: string } | { kind: 'collection'; id: string };

export const scopeKey = (s: Scope): string => `${s.kind}:${s.id}`;

export const sameScope = (a: Scope | null, b: Scope | null): boolean => !!a && !!b && a.kind === b.kind && a.id === b.id;

type BandItem = { kind: 'card'; node: BinderNode; num: string } | { kind: 'folder'; node: BinderNode };

export interface Band {
  key: string;
  kind: 'loose' | 'folder' | 'collection';
  folderId: string | null;
  title: string | null;
  position: number;
  items: BandItem[];
  scenes: number;
  counts: Counts;
}

const ZERO: Counts = { words: 0, chars: 0 };
const add = (a: Counts, b: Counts): Counts => ({ words: a.words + b.words, chars: a.chars + b.chars });
const sumCounts = (nodes: readonly BinderNode[]): Counts => nodes.reduce((c, n) => add(c, n.counts), { ...ZERO });

export function docsIn(node: BinderNode): BinderNode[] {
  return node.kind === 'doc' ? [node] : node.children.flatMap(docsIn);
}

export function liveFolder(tree: BinderTree, id: string): BinderNode | null {
  const at = locate(tree, id);
  return at && !at.inTrash && at.node.kind === 'folder' ? at.node : null;
}

export function liveDoc(tree: BinderTree, id: string): BinderNode | null {
  const at = locate(tree, id);
  return at && !at.inTrash && at.node.kind === 'doc' ? at.node : null;
}

export function folderBands(folder: BinderNode): Band[] {
  const bands: Band[] = [];
  const loose = folder.children.filter((c) => c.kind === 'doc');
  const subfolders = folder.children.filter((c) => c.kind === 'folder');
  if (loose.length || !subfolders.length) {
    bands.push({
      key: 'loose',
      kind: 'loose',
      folderId: folder.id,
      title: null,
      position: 0,
      items: loose.map((node, i) => ({ kind: 'card', node, num: `${i + 1}` })),
      scenes: loose.length,
      counts: sumCounts(loose),
    });
  }
  subfolders.forEach((sub, i) => {
    const position = i + 1;
    let n = 0;
    bands.push({
      key: sub.id,
      kind: 'folder',
      folderId: sub.id,
      title: sub.title,
      position,
      items: sub.children.map((node) => (node.kind === 'doc' ? { kind: 'card', node, num: `${position}.${++n}` } : { kind: 'folder', node })),
      scenes: docsIn(sub).length,
      counts: sub.counts,
    });
  });
  return bands;
}

export function collectionBand(tree: BinderTree, id: string, title: string, ids: readonly string[]): Band {
  const nodes = ids.map((x) => liveDoc(tree, x)).filter((n): n is BinderNode => !!n);
  return {
    key: id,
    kind: 'collection',
    folderId: null,
    title,
    position: 0,
    items: nodes.map((node, i) => ({ kind: 'card', node, num: `${i + 1}` })),
    scenes: nodes.length,
    counts: sumCounts(nodes),
  };
}

export const bandIds = (bands: readonly Band[]): string[][] => bands.map((b) => b.items.map((i) => i.node.id));

export function defaultScope(tree: BinderTree, selectedId: string | null, openId: string | null): Scope {
  const root = tree.manuscript.id;
  if (selectedId && liveFolder(tree, selectedId)) return { kind: 'folder', id: selectedId };
  const open = openId ? locate(tree, openId) : null;
  if (open && !open.inTrash && open.parent && open.parent.id !== root) {
    const chapter = locate(tree, open.parent.id);
    const part = chapter?.parent;
    return { kind: 'folder', id: !part || part.id === root ? open.parent.id : part.id };
  }
  return { kind: 'folder', id: root };
}

export function scopeHas(tree: BinderTree, scope: Scope, id: string, collectionIds: readonly string[] = []): boolean {
  if (scope.kind === 'collection') return collectionIds.includes(id);
  const folder = liveFolder(tree, scope.id);
  return !!folder && folder.id !== id && contains(folder, id);
}

export type GridKey = 'left' | 'right' | 'up' | 'down' | 'home' | 'end';

export function gridMove(bands: readonly (readonly string[])[], cols: number | readonly number[], current: string, key: GridKey): string | null {
  const flat = bands.flat();
  const at = flat.indexOf(current);
  if (at < 0) return flat[0] ?? null;
  if (key === 'left') return flat[at - 1] ?? null;
  if (key === 'right') return flat[at + 1] ?? null;
  if (key === 'home') return flat[0] ?? null;
  if (key === 'end') return flat.at(-1) ?? null;

  const colsOf = (b: number) => Math.max(1, typeof cols === 'number' ? cols : (cols[b] ?? 1));
  const b = bands.findIndex((band) => band.includes(current));
  const i = bands[b].indexOf(current);
  const c = colsOf(b);
  const row = Math.floor(i / c);
  const col = i % c;
  const lastRow = (band: readonly string[], n: number) => Math.floor((band.length - 1) / n);

  if (key === 'up') {
    if (row > 0) return bands[b][(row - 1) * c + col];
    for (let p = b - 1; p >= 0; p--) {
      const band = bands[p];
      if (!band.length) continue;
      const pc = colsOf(p);
      return band[Math.min(lastRow(band, pc) * pc + Math.min(col, pc - 1), band.length - 1)];
    }
    return null;
  }
  if (row < lastRow(bands[b], c)) return bands[b][Math.min((row + 1) * c + col, bands[b].length - 1)];
  for (let n = b + 1; n < bands.length; n++) {
    const band = bands[n];
    if (!band.length) continue;
    return band[Math.min(col, colsOf(n) - 1, band.length - 1)];
  }
  return null;
}

export function boardMoveTarget(tree: BinderTree, bands: readonly Band[], id: string, delta: -1 | 1): MoveTarget | null {
  const b = bands.findIndex((band) => band.items.some((it) => it.node.id === id));
  if (b < 0) return null;
  const items = bands[b].items;
  const i = items.findIndex((it) => it.node.id === id);
  const neighbour = items[i + delta];
  if (neighbour) return dropToMove(tree, id, neighbour.node.id, delta < 0 ? 'before' : 'after');

  const next = bands[b + delta];
  if (!next || !next.folderId) return null;
  if (delta < 0) {
    const last = next.items.at(-1);
    if (next.kind === 'loose') return last ? dropToMove(tree, id, last.node.id, 'after') : null;
    return dropToMove(tree, id, next.folderId, 'inside');
  }
  const first = next.items[0];
  return first ? dropToMove(tree, id, first.node.id, 'before') : dropToMove(tree, id, next.folderId, 'inside');
}

export function boardDropTarget(tree: BinderTree, id: string, targetId: string, pos: DropPosition): MoveTarget | null {
  return dropToMove(tree, id, targetId, pos);
}

export function moveInList(items: readonly string[], id: string, targetId: string, pos: 'before' | 'after'): string[] | null {
  if (id === targetId || !items.includes(id) || !items.includes(targetId)) return null;
  const rest = items.filter((x) => x !== id);
  const at = rest.indexOf(targetId) + (pos === 'after' ? 1 : 0);
  rest.splice(at, 0, id);
  return rest.every((x, i) => x === items[i]) ? null : rest;
}

export function collectionMoveItems(items: readonly string[], shown: readonly string[], id: string, delta: -1 | 1): string[] | null {
  const i = shown.indexOf(id);
  const neighbour = i < 0 ? undefined : shown[i + delta];
  return neighbour ? moveInList(items, id, neighbour, delta < 0 ? 'before' : 'after') : null;
}
