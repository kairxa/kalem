import type { BinderNode, BinderTree, CountUnit } from '../ipc';

export type DropPosition = 'before' | 'after' | 'inside';

export interface MoveTarget {
  parent: string;
  index: number;
}

export interface Located {
  node: BinderNode;
  parent: BinderNode | null;
  index: number;
  inTrash: boolean;
}

export interface Row {
  node: BinderNode;
  depth: number;
  parentId: string;
  expanded: boolean;
}

function search(nodes: BinderNode[], parent: BinderNode | null, id: string, inTrash: boolean): Located | null {
  for (let i = 0; i < nodes.length; i++) {
    const node = nodes[i];
    if (node.id === id) return { node, parent, index: i, inTrash };
    const hit = search(node.children, node, id, inTrash);
    if (hit) return hit;
  }
  return null;
}

export function locate(tree: BinderTree, id: string): Located | null {
  if (tree.manuscript.id === id) return { node: tree.manuscript, parent: null, index: 0, inTrash: false };
  return search(tree.manuscript.children, tree.manuscript, id, false) ?? search(tree.trash, null, id, true);
}

export function trail(tree: BinderTree, id: string): string[] {
  const walk = (nodes: BinderNode[], above: string[]): string[] | null => {
    for (const n of nodes) {
      if (n.id === id) return [...above, n.title];
      const hit = walk(n.children, [...above, n.title]);
      if (hit) return hit;
    }
    return null;
  };
  return walk(tree.manuscript.children, []) ?? walk(tree.trash, []) ?? [];
}

export function contains(node: BinderNode, id: string): boolean {
  return node.id === id || node.children.some((c) => contains(c, id));
}

export function subtreeIds(node: BinderNode): string[] {
  return [node.id, ...node.children.flatMap(subtreeIds)];
}

export function flatten(root: BinderNode, collapsed: ReadonlySet<string>, previous: readonly Row[] = []): Row[] {
  const old = new Map(previous.map((r) => [r.node.id, r]));
  const rows: Row[] = [];
  const walk = (nodes: BinderNode[], depth: number, parentId: string) => {
    for (const node of nodes) {
      const expanded = node.kind === 'folder' && !collapsed.has(node.id);
      const was = old.get(node.id);
      const same = was && was.node === node && was.depth === depth && was.parentId === parentId && was.expanded === expanded;
      rows.push(same ? was : { node, depth, parentId, expanded });
      if (expanded) walk(node.children, depth + 1, node.id);
    }
  };
  walk(root.children, 0, root.id);
  return rows;
}

export function moveDelta(tree: BinderTree, id: string, delta: -1 | 1): MoveTarget | null {
  const at = locate(tree, id);
  if (!at || at.inTrash || !at.parent) return null;
  const siblings = at.parent.children;
  const next = at.index + delta;
  if (next >= 0 && next < siblings.length) return { parent: at.parent.id, index: next };
  if (at.parent.id === tree.manuscript.id) return null;
  const up = locate(tree, at.parent.id);
  if (!up || !up.parent) return null;
  return { parent: up.parent.id, index: delta < 0 ? up.index : up.index + 1 };
}

export function dropToMove(tree: BinderTree, id: string, targetId: string, pos: DropPosition): MoveTarget | null {
  if (id === targetId) return null;
  const from = locate(tree, id);
  const to = locate(tree, targetId);
  if (!from || !to || from.inTrash || to.inTrash || !from.parent) return null;
  if (contains(from.node, targetId)) return null;

  if (pos === 'inside') {
    if (to.node.kind !== 'folder') return null;
    return { parent: to.node.id, index: to.node.children.filter((c) => c.id !== id).length };
  }
  if (!to.parent) return null;
  const siblings = to.parent.children.filter((c) => c.id !== id);
  const index = siblings.findIndex((c) => c.id === targetId) + (pos === 'after' ? 1 : 0);
  return { parent: to.parent.id, index };
}

export function isNoop(tree: BinderTree, id: string, target: MoveTarget): boolean {
  const at = locate(tree, id);
  return !!at?.parent && at.parent.id === target.parent && at.index === target.index;
}

export function insertionPoint(tree: BinderTree, selectedId: string | null): { parent: string; index: number | null } {
  const at = selectedId ? locate(tree, selectedId) : null;
  if (!at || at.inTrash) return { parent: tree.manuscript.id, index: null };
  if (at.node.kind === 'folder') return { parent: at.node.id, index: null };
  return { parent: at.parent!.id, index: at.index + 1 };
}

export function ancestors(tree: BinderTree, id: string): string[] {
  const walk = (nodes: BinderNode[], above: string[]): string[] | null => {
    for (const n of nodes) {
      if (n.id === id) return above;
      const hit = walk(n.children, [...above, n.id]);
      if (hit) return hit;
    }
    return null;
  };
  return walk(tree.manuscript.children, []) ?? [];
}

export function manuscriptPosition(tree: BinderTree, id: string, unit: CountUnit): number | null {
  const docs: BinderNode[] = [];
  const walk = (nodes: BinderNode[]) => {
    for (const n of nodes) {
      if (n.kind === 'doc') docs.push(n);
      walk(n.children);
    }
  };
  walk(tree.manuscript.children);
  const i = docs.findIndex((d) => d.id === id);
  if (i < 0) return null;
  let before = 0;
  let total = 0;
  docs.forEach((d, j) => {
    if (j < i) before += d.counts[unit];
    total += d.counts[unit];
  });
  if (total <= 0) return (i + 0.5) / docs.length;
  return Math.min(1, Math.max(0, (before + docs[i].counts[unit] / 2) / total));
}
