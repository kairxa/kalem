import { ipc, KalemError, type BoardData, type BoardEdge, type BoardInfo, type BoardNode, type CodexEntry, type FamilyRelation } from '../ipc';
import { resolveEntryRelations } from '../codex/family-layout';
import { ui } from './ui.svelte';

export interface LiveKinOverlayEdge {
  id: string;
  fromNodeId: string;
  toNodeId: string;
  relation: FamilyRelation;
}

export function resolveBoardEntry(node: BoardNode, entries: readonly CodexEntry[]): CodexEntry | null {
  if (node.type !== 'file') return null;
  if (node.kalemId) {
    const byId = entries.find((e) => e.id === node.kalemId);
    if (byId) return byId;
  }
  if (node.file) {
    const byPath = entries.find((e) => e.path === node.file);
    if (byPath) return byPath;
  }
  return null;
}

export function computeLiveKinEdges(
  nodes: readonly BoardNode[],
  entries: readonly CodexEntry[],
): LiveKinOverlayEdge[] {
  const nodeByEntryId = new Map<string, BoardNode>();
  for (const n of nodes) {
    const entry = resolveBoardEntry(n, entries);
    if (entry && entry.kind === 'character' && !nodeByEntryId.has(entry.id)) {
      nodeByEntryId.set(entry.id, n);
    }
  }
  if (nodeByEntryId.size < 2) return [];
  const rels = resolveEntryRelations(entries);
  const seen = new Set<string>();
  const out: LiveKinOverlayEdge[] = [];
  const pushEdge = (a: BoardNode, b: BoardNode, relation: FamilyRelation) => {
    if (a.id === b.id) return;
    const key = a.id < b.id ? `${a.id}\0${b.id}` : `${b.id}\0${a.id}`;
    if (seen.has(key)) return;
    seen.add(key);
    out.push({
      id: `kin:${a.id}:${b.id}`,
      fromNodeId: a.id,
      toNodeId: b.id,
      relation,
    });
  };

  for (const [entryId, node] of nodeByEntryId) {
    for (const rel of rels.get(entryId) ?? []) {
      const targetNode = nodeByEntryId.get(rel.otherId);
      if (targetNode) pushEdge(node, targetNode, rel.relation);
    }
  }

  const parentsOf = new Map<string, Set<string>>();
  for (const e of entries) {
    if (e.kind !== 'character') continue;
    const ps = new Set<string>();
    for (const r of rels.get(e.id) ?? []) {
      if (r.relation === 'child') ps.add(r.otherId);
    }
    parentsOf.set(e.id, ps);
  }

  const pinnedIds = [...nodeByEntryId.keys()];
  for (let i = 0; i < pinnedIds.length; i++) {
    const aId = pinnedIds[i];
    const aParents = parentsOf.get(aId) ?? new Set<string>();
    for (let j = i + 1; j < pinnedIds.length; j++) {
      const bId = pinnedIds[j];
      const bParents = parentsOf.get(bId) ?? new Set<string>();
      const shareParent = [...aParents].some((p) => bParents.has(p));
      if (shareParent) {
        pushEdge(nodeByEntryId.get(aId)!, nodeByEntryId.get(bId)!, 'sibling');
        continue;
      }
      const aGrandparents = new Set([...aParents].flatMap((p) => [...(parentsOf.get(p) ?? [])]));
      if (aGrandparents.has(bId)) {
        pushEdge(nodeByEntryId.get(bId)!, nodeByEntryId.get(aId)!, 'grandparent');
        continue;
      }
      const bGrandparents = new Set([...bParents].flatMap((p) => [...(parentsOf.get(p) ?? [])]));
      if (bGrandparents.has(aId)) {
        pushEdge(nodeByEntryId.get(aId)!, nodeByEntryId.get(bId)!, 'grandparent');
      }
    }
  }
  return out;
}

class BoardsStore {
  list = $state.raw<BoardInfo[]>([]);
  current = $state.raw<BoardData | null>(null);
  loading = $state(false);
  saving = $state(false);
  conflict = $state(false);

  reset(): void {
    this.list = [];
    this.current = null;
    this.loading = false;
    this.saving = false;
    this.conflict = false;
  }

  async loadList(preferredId?: string | null): Promise<void> {
    this.loading = true;
    try {
      const items = await ipc.boardList();
      this.list = items;
      if (items.length === 0) {
        this.current = null;
        this.conflict = false;
        return;
      }
      const target =
        (preferredId && items.find((b) => b.id === preferredId)?.id) ??
        (this.current && items.find((b) => b.id === this.current!.info.id)?.id) ??
        items[0].id;
      await this.open(target);
    } catch (e) {
      ui.report(e);
    } finally {
      this.loading = false;
    }
  }

  async open(id: string): Promise<BoardData | null> {
    this.loading = true;
    try {
      const data = await ipc.boardRead(id);
      this.current = data;
      this.conflict = false;
      this.#upsertInfo(data.info);
      return data;
    } catch (e) {
      ui.report(e);
      return null;
    } finally {
      this.loading = false;
    }
  }

  async create(name: string, nodes: BoardNode[] = [], edges: BoardEdge[] = []): Promise<BoardData | null> {
    this.saving = true;
    try {
      const data = await ipc.boardCreate(name, nodes, edges);
      this.current = data;
      this.conflict = false;
      this.#upsertInfo(data.info);
      return data;
    } catch (e) {
      ui.report(e);
      return null;
    } finally {
      this.saving = false;
    }
  }

  async save(nodes: BoardNode[], edges: BoardEdge[]): Promise<boolean> {
    if (!this.current) return false;
    this.saving = true;
    const id = this.current.info.id;
    const expectedRev = this.current.info.rev;
    try {
      const saved = await ipc.boardSave(id, nodes, edges, expectedRev);
      this.current = saved;
      this.conflict = false;
      this.#upsertInfo(saved.info);
      return true;
    } catch (e) {
      if (e instanceof KalemError && e.kind === 'conflict') {
        this.conflict = true;
        return false;
      }
      ui.report(e);
      return false;
    } finally {
      this.saving = false;
    }
  }

  async rename(id: string, name: string): Promise<BoardInfo | null> {
    this.saving = true;
    try {
      const info = await ipc.boardRename(id, name);
      this.list = this.list
        .map((b) => (b.id === id ? info : b))
        .sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()) || a.name.localeCompare(b.name));
      if (this.current?.info.id === id) {
        this.current = { ...this.current, info };
      }
      return info;
    } catch (e) {
      ui.report(e);
      return null;
    } finally {
      this.saving = false;
    }
  }

  async remove(id: string): Promise<boolean> {
    this.saving = true;
    try {
      await ipc.boardDelete(id);
      this.list = this.list.filter((b) => b.id !== id);
      if (this.current?.info.id === id) {
        this.current = null;
        this.conflict = false;
        if (this.list.length > 0) {
          await this.open(this.list[0].id);
        }
      }
      return true;
    } catch (e) {
      ui.report(e);
      return false;
    } finally {
      this.saving = false;
    }
  }

  #upsertInfo(info: BoardInfo): void {
    const rest = this.list.filter((b) => b.id !== info.id);
    this.list = [...rest, info].sort(
      (a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()) || a.name.localeCompare(b.name),
    );
  }
}

export const boards = new BoardsStore();
