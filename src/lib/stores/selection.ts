import type { BinderNode, BinderTree } from '../ipc';
import { subtreeIds } from './tree';

export type MultiSurface = 'binder' | 'outliner';

export interface SelectionResult {
  ids: string[];
  anchor: string | null;
  focusId: string | null;
}

export interface BatchTargets {
  all: string[];
  docs: string[];
  folders: string[];
  topLevel: string[];
}

export interface MoveDestination {
  id: string;
  title: string;
  depth: number;
  disabled: boolean;
}

export function toggleMultiSelection(
  current: ReadonlySet<string>,
  anchor: string | null,
  primaryId: string | null,
  clickedId: string,
  validIds: ReadonlySet<string>,
): SelectionResult {
  if (!validIds.has(clickedId)) {
    return { ids: [...current].filter((id) => validIds.has(id)), anchor, focusId: clickedId };
  }
  const next = new Set<string>();
  for (const id of current) {
    if (validIds.has(id)) next.add(id);
  }
  if (next.size === 0) {
    const seed =
      primaryId && primaryId !== clickedId && validIds.has(primaryId)
        ? primaryId
        : anchor && anchor !== clickedId && validIds.has(anchor)
          ? anchor
          : null;
    if (seed) {
      next.add(seed);
      next.add(clickedId);
      return { ids: [...next], anchor: clickedId, focusId: clickedId };
    }
    return { ids: [], anchor: clickedId, focusId: clickedId };
  }
  if (next.has(clickedId)) {
    next.delete(clickedId);
  } else {
    next.add(clickedId);
  }
  if (next.size < 2) {
    return { ids: [], anchor: clickedId, focusId: clickedId };
  }
  return { ids: [...next], anchor: clickedId, focusId: clickedId };
}

export function rangeMultiSelection(
  visibleOrder: readonly string[],
  anchor: string | null,
  primaryId: string | null,
  clickedId: string,
  additive: boolean,
  validIds: ReadonlySet<string>,
  current: ReadonlySet<string> = new Set(),
): SelectionResult {
  const clickedIdx = visibleOrder.indexOf(clickedId);
  if (clickedIdx < 0 || !validIds.has(clickedId)) {
    return { ids: [...current].filter((id) => validIds.has(id)), anchor, focusId: clickedId };
  }
  const baseAnchor = anchor && visibleOrder.includes(anchor) ? anchor : primaryId && visibleOrder.includes(primaryId) ? primaryId : clickedId;
  const anchorIdx = visibleOrder.indexOf(baseAnchor);
  const start = Math.min(anchorIdx, clickedIdx);
  const end = Math.max(anchorIdx, clickedIdx);
  const next = new Set<string>();
  if (additive) {
    for (const id of current) {
      if (validIds.has(id)) next.add(id);
    }
  }
  for (let i = start; i <= end; i++) {
    const id = visibleOrder[i];
    if (validIds.has(id)) next.add(id);
  }
  if (next.size < 2) {
    return { ids: [], anchor: baseAnchor, focusId: clickedId };
  }
  return { ids: [...next], anchor: baseAnchor, focusId: clickedId };
}

export function reconcileSelection(current: ReadonlySet<string>, visibleIds: ReadonlySet<string>): { ids: string[]; singleRemaining: string | null } {
  const kept = [...current].filter((id) => visibleIds.has(id));
  if (kept.length >= 2) return { ids: kept, singleRemaining: null };
  return { ids: [], singleRemaining: kept.length === 1 ? kept[0] : null };
}

export function topLevelTargets(ids: readonly string[] | ReadonlySet<string>, tree: BinderTree): string[] {
  const wanted = ids instanceof Set ? ids : new Set(ids);
  if (wanted.size === 0) return [];
  const out: string[] = [];
  const walk = (nodes: readonly BinderNode[]) => {
    for (const node of nodes) {
      if (wanted.has(node.id)) {
        out.push(node.id);
        continue;
      }
      if (node.children.length) walk(node.children);
    }
  };
  walk(tree.manuscript.children);
  return out;
}

export function eligibleBatchTargets(ids: readonly string[] | ReadonlySet<string>, tree: BinderTree): BatchTargets {
  const wanted = ids instanceof Set ? ids : new Set(ids);
  const all: string[] = [];
  const docs: string[] = [];
  const folders: string[] = [];
  const walk = (nodes: readonly BinderNode[]) => {
    for (const node of nodes) {
      if (wanted.has(node.id)) {
        all.push(node.id);
        if (node.kind === 'doc') docs.push(node.id);
        else folders.push(node.id);
      }
      if (node.children.length) walk(node.children);
    }
  };
  walk(tree.manuscript.children);
  return {
    all,
    docs,
    folders,
    topLevel: topLevelTargets(wanted, tree),
  };
}

export function validMoveDestinations(topLevelIds: readonly string[], tree: BinderTree, rootTitle: string): MoveDestination[] {
  const topSet = new Set(topLevelIds);
  const blocked = new Set<string>();
  const parentOf = new Map<string, string>();
  const indexParents = (node: BinderNode, parentId: string | null) => {
    if (parentId !== null) parentOf.set(node.id, parentId);
    if (topSet.has(node.id)) {
      for (const sub of subtreeIds(node)) blocked.add(sub);
    }
    for (const child of node.children) indexParents(child, node.id);
  };
  indexParents(tree.manuscript, null);

  const allAlreadyIn = (folderId: string) =>
    topLevelIds.length > 0 && topLevelIds.every((id) => parentOf.get(id) === folderId);

  const out: MoveDestination[] = [
    {
      id: tree.manuscript.id,
      title: rootTitle,
      depth: 0,
      disabled: blocked.has(tree.manuscript.id) || allAlreadyIn(tree.manuscript.id),
    },
  ];
  const walkFolders = (nodes: readonly BinderNode[], depth: number) => {
    for (const node of nodes) {
      if (node.kind !== 'folder') continue;
      out.push({
        id: node.id,
        title: node.title,
        depth,
        disabled: blocked.has(node.id) || allAlreadyIn(node.id),
      });
      if (node.children.length) walkFolders(node.children, depth + 1);
    }
  };
  walkFolders(tree.manuscript.children, 1);
  return out;
}
