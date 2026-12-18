import { ipc, KalemError, type BoardData, type BoardEdge, type BoardInfo, type BoardNode, type CodexEntry, type FamilyRelation } from '../ipc';
import { resolveEntryRelations } from '../codex/family-layout';
import { project } from './project.svelte';
import { registerBoardsFlush } from './sketchFlush';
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

function buildCharacterNodeMap(
  nodes: readonly BoardNode[],
  entries: readonly CodexEntry[],
): Map<string, BoardNode> {
  const nodeByEntryId = new Map<string, BoardNode>();
  for (const n of nodes) {
    const entry = resolveBoardEntry(n, entries);
    if (entry && entry.kind === 'character' && !nodeByEntryId.has(entry.id)) {
      nodeByEntryId.set(entry.id, n);
    }
  }
  return nodeByEntryId;
}

function buildParentsMap(
  entries: readonly CodexEntry[],
  rels: ReturnType<typeof resolveEntryRelations>,
): Map<string, Set<string>> {
  const parentsOf = new Map<string, Set<string>>();
  for (const e of entries) {
    if (e.kind !== 'character') continue;
    const ps = new Set<string>();
    for (const r of rels.get(e.id) ?? []) {
      if (r.relation === 'child') ps.add(r.otherId);
    }
    parentsOf.set(e.id, ps);
  }
  return parentsOf;
}

function inferIndirectRelation(
  aId: string,
  bId: string,
  parentsOf: Map<string, Set<string>>,
): [string, string, FamilyRelation] | null {
  const aParents = parentsOf.get(aId);
  const bParents = parentsOf.get(bId);
  if (aParents && bParents && [...aParents].some((p) => bParents.has(p))) {
    return [aId, bId, 'sibling'];
  }
  if (aParents && [...aParents].some((p) => parentsOf.get(p)?.has(bId))) {
    return [bId, aId, 'grandparent'];
  }
  if (bParents && [...bParents].some((p) => parentsOf.get(p)?.has(aId))) {
    return [aId, bId, 'grandparent'];
  }
  return null;
}

function addKinEdge(
  out: LiveKinOverlayEdge[],
  seen: Set<string>,
  a: BoardNode,
  b: BoardNode,
  relation: FamilyRelation,
): void {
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
}

export function computeLiveKinEdges(
  nodes: readonly BoardNode[],
  entries: readonly CodexEntry[],
): LiveKinOverlayEdge[] {
  const nodeByEntryId = buildCharacterNodeMap(nodes, entries);
  if (nodeByEntryId.size < 2) return [];
  const rels = resolveEntryRelations(entries);
  const seen = new Set<string>();
  const out: LiveKinOverlayEdge[] = [];

  for (const [entryId, node] of nodeByEntryId) {
    for (const rel of rels.get(entryId) ?? []) {
      const targetNode = nodeByEntryId.get(rel.otherId);
      if (targetNode) addKinEdge(out, seen, node, targetNode, rel.relation);
    }
  }

  const parentsOf = buildParentsMap(entries, rels);
  const pinnedIds = [...nodeByEntryId.keys()];
  for (let i = 0; i < pinnedIds.length; i++) {
    for (let j = i + 1; j < pinnedIds.length; j++) {
      const inferred = inferIndirectRelation(pinnedIds[i], pinnedIds[j], parentsOf);
      if (inferred) {
        addKinEdge(out, seen, nodeByEntryId.get(inferred[0])!, nodeByEntryId.get(inferred[1])!, inferred[2]);
      }
    }
  }
  return out;
}

interface SaveJob {
  id: string;
  boardEpoch: number;
  nodes: BoardNode[];
  edges: BoardEdge[];
  done: Promise<boolean>;
}

class BoardsStore {
  list = $state.raw<BoardInfo[]>([]);
  current = $state.raw<BoardData | null>(null);
  loading = $state(false);
  saving = $state(false);
  conflict = $state(false);

  #epoch = 0;
  #openToken = 0;
  #loads = 0;
  #saves = 0;
  #saveChain: Promise<unknown> = Promise.resolve();
  #nextSave: SaveJob | null = null;
  #queued = new Set<SaveJob>();
  #boardEpoch = new Map<string, number>();
  #failedIds = new Set<string>();

  constructor() {
    project.onSession(() => this.reset());
    registerBoardsFlush(() => this.flush());
  }

  async flush(): Promise<boolean> {
    let prev: Promise<unknown> | null = null;
    while (prev !== this.#saveChain) {
      prev = this.#saveChain;
      await prev.catch(() => {});
    }
    return this.#failedIds.size === 0 && !this.conflict;
  }

  reset(): void {
    this.#epoch++;
    this.#openToken++;
    this.#loads = 0;
    this.#saves = 0;
    this.#saveChain = Promise.resolve();
    this.#nextSave = null;
    this.#queued.clear();
    this.#boardEpoch.clear();
    this.#failedIds.clear();
    this.list = [];
    this.current = null;
    this.loading = false;
    this.saving = false;
    this.conflict = false;
  }

  #cancelBoardSaves(id: string): void {
    this.#boardEpoch.set(id, (this.#boardEpoch.get(id) ?? 0) + 1);
    this.#failedIds.delete(id);
    if (this.#nextSave?.id === id) this.#nextSave = null;
    for (const job of this.#queued) {
      if (job.id === id) this.#queued.delete(job);
    }
  }

  #live(epoch: number): boolean {
    return epoch === this.#epoch;
  }

  #beginLoad(): number {
    this.#loads++;
    this.loading = true;
    return this.#epoch;
  }

  #endLoad(epoch: number): void {
    if (!this.#live(epoch)) return;
    this.#loads = Math.max(0, this.#loads - 1);
    this.loading = this.#loads > 0;
  }

  #beginSave(): number {
    this.#saves++;
    this.saving = true;
    return this.#epoch;
  }

  #endSave(epoch: number): void {
    if (!this.#live(epoch)) return;
    this.#saves = Math.max(0, this.#saves - 1);
    this.saving = this.#saves > 0;
  }

  async loadList(preferredId?: string | null): Promise<void> {
    const epoch = this.#beginLoad();
    const token = ++this.#openToken;
    try {
      const items = await ipc.boardList();
      if (!this.#live(epoch)) return;
      this.list = items;
      if (token !== this.#openToken) return;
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
      if (this.#live(epoch)) ui.report(e);
    } finally {
      this.#endLoad(epoch);
    }
  }

  async open(id: string): Promise<BoardData | null> {
    const epoch = this.#beginLoad();
    const token = ++this.#openToken;
    this.#cancelBoardSaves(id);
    try {
      const data = await ipc.boardRead(id);
      if (!this.#live(epoch) || token !== this.#openToken) return null;
      this.current = data;
      this.conflict = false;
      this.#upsertInfo(data.info);
      return data;
    } catch (e) {
      if (this.#live(epoch) && token === this.#openToken) ui.report(e);
      return null;
    } finally {
      this.#endLoad(epoch);
    }
  }

  async create(name: string, nodes: BoardNode[] = [], edges: BoardEdge[] = []): Promise<BoardData | null> {
    const epoch = this.#beginSave();
    try {
      const data = await ipc.boardCreate(name, nodes, edges);
      if (!this.#live(epoch)) return null;
      this.#openToken++;
      this.current = data;
      this.conflict = false;
      this.#upsertInfo(data.info);
      return data;
    } catch (e) {
      if (this.#live(epoch)) ui.report(e);
      return null;
    } finally {
      this.#endSave(epoch);
    }
  }

  save(nodes: BoardNode[], edges: BoardEdge[]): Promise<boolean> {
    if (!this.current) return Promise.resolve(false);
    const id = this.current.info.id;
    const boardEpoch = this.#boardEpoch.get(id) ?? 0;
    const queued = this.#nextSave;
    if (queued && queued.id === id && queued.boardEpoch === boardEpoch && this.#queued.has(queued)) {
      queued.nodes = nodes;
      queued.edges = edges;
      return queued.done;
    }
    const epoch = this.#epoch;
    const job: SaveJob = { id, boardEpoch, nodes, edges, done: Promise.resolve(false) };
    this.#queued.add(job);
    job.done = this.#saveChain.then(() => {
      this.#queued.delete(job);
      if (this.#nextSave === job) this.#nextSave = null;
      return this.#runSave(job, epoch);
    });
    this.#nextSave = job;
    this.#saveChain = job.done.catch(() => {});
    return job.done;
  }

  #revOf(id: string): string | null {
    return this.list.find((b) => b.id === id)?.rev ?? (this.current?.info.id === id ? this.current.info.rev : null);
  }

  #isSaveStale(job: SaveJob, epoch: number): boolean {
    return !this.#live(epoch) || (this.#boardEpoch.get(job.id) ?? 0) !== job.boardEpoch;
  }

  #applySavedBoard(saved: BoardData): void {
    this.#upsertInfo(saved.info);
    const hasPending = [...this.#queued].some((j) => j.id === saved.info.id);
    if (!hasPending && this.current?.info.id === saved.info.id) {
      this.current = saved;
      this.conflict = false;
    }
  }

  #handleSaveError(job: SaveJob, e: unknown): void {
    if (e instanceof KalemError && e.kind === 'conflict') {
      if (this.current?.info.id === job.id) this.conflict = true;
      return;
    }
    if (this.#revOf(job.id) !== null) ui.report(e);
  }

  async #runSave(job: SaveJob, epoch: number): Promise<boolean> {
    if (this.#isSaveStale(job, epoch)) return false;
    const expectedRev = this.#revOf(job.id);
    if (expectedRev === null) return false;
    this.#beginSave();
    try {
      const saved = await ipc.boardSave(job.id, job.nodes, job.edges, expectedRev);
      if (this.#isSaveStale(job, epoch)) return false;
      this.#failedIds.delete(job.id);
      this.#applySavedBoard(saved);
      return true;
    } catch (e) {
      if (this.#isSaveStale(job, epoch)) return false;
      this.#failedIds.add(job.id);
      this.#handleSaveError(job, e);
      return false;
    } finally {
      this.#endSave(epoch);
    }
  }

  async rename(id: string, name: string): Promise<BoardInfo | null> {
    const epoch = this.#beginSave();
    try {
      const info = await ipc.boardRename(id, name);
      if (!this.#live(epoch)) return null;
      this.list = this.list
        .map((b) => (b.id === id ? info : b))
        .sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()) || a.name.localeCompare(b.name));
      if (this.current?.info.id === id) {
        this.current = { ...this.current, info };
      }
      return info;
    } catch (e) {
      if (this.#live(epoch)) ui.report(e);
      return null;
    } finally {
      this.#endSave(epoch);
    }
  }

  async remove(id: string): Promise<boolean> {
    const epoch = this.#beginSave();
    try {
      await ipc.boardDelete(id);
      if (!this.#live(epoch)) return false;
      this.list = this.list.filter((b) => b.id !== id);
      this.#cancelBoardSaves(id);
      if (this.current?.info.id === id) {
        this.#openToken++;
        this.current = null;
        this.conflict = false;
        if (this.list.length > 0) {
          await this.open(this.list[0].id);
        }
      }
      return true;
    } catch (e) {
      if (this.#live(epoch)) ui.report(e);
      return false;
    } finally {
      this.#endSave(epoch);
    }
  }

  #upsertInfo(info: BoardInfo): void {
    if (!this.list.some((b) => b.id === info.id) && this.current?.info.id !== info.id) return;
    const rest = this.list.filter((b) => b.id !== info.id);
    this.list = [...rest, info].sort(
      (a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()) || a.name.localeCompare(b.name),
    );
  }
}

export const boards = new BoardsStore();
