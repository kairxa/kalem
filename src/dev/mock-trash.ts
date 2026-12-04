import type { MockNode } from './mock-backend';

export function subtreeIds(nodes: Map<string, MockNode>, id: string): string[] {
  const n = nodes.get(id);
  if (!n) return [];
  return [id, ...n.children.flatMap((c) => subtreeIds(nodes, c))];
}
