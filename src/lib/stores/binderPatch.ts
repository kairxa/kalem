import type { BinderNode, BinderTree, MetaPatch } from '../ipc';
import type { Located } from './tree';

export function buildBinderIndex(tree: BinderTree | null): Map<string, Located> {
  const map = new Map<string, Located>();
  if (!tree) return map;
  map.set(tree.manuscript.id, { node: tree.manuscript, parent: null, index: 0, inTrash: false });
  const walk = (nodes: BinderNode[], parent: BinderNode | null, inTrash: boolean) => {
    for (let i = 0; i < nodes.length; i++) {
      const node = nodes[i];
      map.set(node.id, { node, parent, index: i, inTrash });
      if (node.children.length) walk(node.children, node, inTrash);
    }
  };
  walk(tree.manuscript.children, tree.manuscript, false);
  walk(tree.trash, null, true);
  return map;
}

export function metaPatchFields(patch: MetaPatch): string[] {
  const out: string[] = [];
  for (const [k, v] of Object.entries(patch)) {
    if (v === undefined) continue;
    if ((k === 'meta' || k === 'comic') && v && typeof v === 'object' && !Array.isArray(v)) {
      const children = Object.entries(v as Record<string, unknown>)
        .filter(([, cv]) => cv !== undefined)
        .map(([ck]) => `${k}.${ck}`);
      if (children.length) out.push(...children);
      else out.push(k);
    } else {
      out.push(k);
    }
  }
  return out;
}

export function patchTree(tree: BinderTree, id: string, fn: (n: BinderNode) => BinderNode): BinderTree {
  const manuscript = patchNode(tree.manuscript, id, fn);
  if (manuscript) return { ...tree, manuscript };
  for (let i = 0; i < tree.trash.length; i++) {
    const hit = patchNode(tree.trash[i], id, fn);
    if (hit) return { ...tree, trash: tree.trash.map((n, j) => (j === i ? hit : n)) };
  }
  return tree;
}

function patchNode(node: BinderNode, id: string, fn: (n: BinderNode) => BinderNode): BinderNode | null {
  if (node.id === id) return fn(node);
  for (let i = 0; i < node.children.length; i++) {
    const old = node.children[i];
    const hit = patchNode(old, id, fn);
    if (!hit) continue;
    const children = node.children.map((c, j) => (j === i ? hit : c));
    const counts = {
      words: node.counts.words + hit.counts.words - old.counts.words,
      chars: node.counts.chars + hit.counts.chars - old.counts.chars,
    };
    return { ...node, children, counts };
  }
  return null;
}
