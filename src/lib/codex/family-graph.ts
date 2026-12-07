import type { CodexEntry, FamilyLink } from '../ipc';

export interface FamilyIssue {
  kind: 'cycle' | 'conflict';
  ids: string[];
  detail: string;
}

interface ParentEdge {
  parentId: string;
  childId: string;
  role: 'father' | 'mother' | 'parent';
}

interface AuntUncleEdge {
  elderId: string;
  niblingId: string;
  role: 'aunt' | 'uncle' | 'aunt_uncle';
}

interface GrandparentEdge {
  grandparentId: string;
  grandchildId: string;
}

export interface PairEdge {
  a: string;
  b: string;
}

export interface FamilyEdgeMaps {
  parents: Map<string, ParentEdge>;
  spouses: Map<string, PairEdge>;
  siblings: Map<string, PairEdge>;
  cousins: Map<string, PairEdge>;
  auntUncles: Map<string, AuntUncleEdge>;
  grandparents: Map<string, GrandparentEdge>;
  adj: Map<string, Set<string>>;
}

export interface ClusterEdges {
  parents: ParentEdge[];
  spouses: PairEdge[];
  siblings: PairEdge[];
  cousins: PairEdge[];
  auntUncles: AuntUncleEdge[];
  grandparents: GrandparentEdge[];
}

export interface DiffConstraint {
  from: string;
  to: string;
  delta: number;
  kind: 'parent' | 'grandparent' | 'aunt_uncle';
}

export interface FamilyLookups {
  parentsOf: Map<string, string[]>;
  childrenOf: Map<string, string[]>;
  spouseOf: Map<string, string[]>;
  cousinPartnerSet: Map<string, Set<string>>;
}

const ROMAN = ['I', 'II', 'III', 'IV', 'V', 'VI', 'VII', 'VIII', 'IX', 'X'];

export function toRoman(n: number): string {
  return ROMAN[n] ?? `${n + 1}`;
}

export function pairKey(a: string, b: string): string {
  return a < b ? `${a}\0${b}` : `${b}\0${a}`;
}

export function surnameOf(entry: CodexEntry): string | null {
  const f = entry.name?.family?.trim();
  if (f) return f;
  const words = entry.title.trim().split(/\s+/);
  return words.length >= 2 ? words[words.length - 1] : null;
}

function addUndirectedPair(map: Map<string, PairEdge>, a: string, b: string): void {
  const [x, y] = a < b ? [a, b] : [b, a];
  map.set(pairKey(x, y), { a: x, b: y });
}

function setParentEdge(
  parents: Map<string, ParentEdge>,
  parentId: string,
  childId: string,
  role: ParentEdge['role'],
): void {
  const key = `${parentId}\0${childId}`;
  const prev = parents.get(key);
  if (!prev || (role !== 'parent' && prev.role === 'parent')) {
    parents.set(key, { parentId, childId, role });
  }
}

function setAuntUncleEdge(
  auntUncles: Map<string, AuntUncleEdge>,
  elderId: string,
  niblingId: string,
  role: AuntUncleEdge['role'],
): void {
  const key = `${elderId}\0${niblingId}`;
  const prev = auntUncles.get(key);
  if (!prev || (role !== 'aunt_uncle' && prev.role === 'aunt_uncle')) {
    auntUncles.set(key, { elderId, niblingId, role });
  }
}

function recordFamilyLink(maps: FamilyEdgeMaps, a: string, link: FamilyLink): void {
  const b = link.of;
  maps.adj.get(a)?.add(b);
  maps.adj.get(b)?.add(a);
  switch (link.relation) {
    case 'father':
    case 'mother':
    case 'parent':
      setParentEdge(maps.parents, a, b, link.relation);
      break;
    case 'child':
      setParentEdge(maps.parents, b, a, 'parent');
      break;
    case 'spouse':
      addUndirectedPair(maps.spouses, a, b);
      break;
    case 'sibling':
      addUndirectedPair(maps.siblings, a, b);
      break;
    case 'cousin':
      addUndirectedPair(maps.cousins, a, b);
      break;
    case 'aunt':
    case 'uncle':
      setAuntUncleEdge(maps.auntUncles, a, b, link.relation);
      break;
    case 'nibling':
      setAuntUncleEdge(maps.auntUncles, b, a, 'aunt_uncle');
      break;
    case 'grandparent':
      maps.grandparents.set(`${a}\0${b}`, { grandparentId: a, grandchildId: b });
      break;
    case 'grandchild':
      maps.grandparents.set(`${b}\0${a}`, { grandparentId: b, grandchildId: a });
      break;
  }
}

export function collectFamilyEdges(chars: readonly CodexEntry[], byId: ReadonlyMap<string, CodexEntry>): FamilyEdgeMaps {
  const maps: FamilyEdgeMaps = {
    parents: new Map(),
    spouses: new Map(),
    siblings: new Map(),
    cousins: new Map(),
    auntUncles: new Map(),
    grandparents: new Map(),
    adj: new Map(),
  };
  for (const c of chars) maps.adj.set(c.id, new Set());
  for (const e of chars) {
    for (const link of e.family ?? []) {
      if (!byId.has(link.of) || link.of === e.id) continue;
      recordFamilyLink(maps, e.id, link);
    }
  }
  return maps;
}

function collectConnectedComponent(startId: string, adj: ReadonlyMap<string, Set<string>>, visited: Set<string>): string[] {
  const comp: string[] = [];
  const queue = [startId];
  visited.add(startId);
  while (queue.length > 0) {
    const cur = queue.shift()!;
    comp.push(cur);
    const next = [...(adj.get(cur) ?? [])].sort();
    for (const n of next) {
      if (!visited.has(n)) {
        visited.add(n);
        queue.push(n);
      }
    }
  }
  comp.sort();
  return comp;
}

export function partitionComponents(
  chars: readonly CodexEntry[],
  adj: ReadonlyMap<string, Set<string>>,
): { components: string[][]; unlinked: CodexEntry[] } {
  const visited = new Set<string>();
  const components: string[][] = [];
  const unlinked: CodexEntry[] = [];
  for (const c of chars) {
    if ((adj.get(c.id)?.size ?? 0) === 0) {
      unlinked.push(c);
      visited.add(c.id);
      continue;
    }
    if (!visited.has(c.id)) {
      components.push(collectConnectedComponent(c.id, adj, visited));
    }
  }
  unlinked.sort((a, b) => a.title.localeCompare(b.title));
  return { components, unlinked };
}

export function filterClusterEdges(memberIds: readonly string[], all: FamilyEdgeMaps): ClusterEdges {
  const memberSet = new Set(memberIds);
  return {
    parents: [...all.parents.values()].filter((e) => memberSet.has(e.parentId) && memberSet.has(e.childId)),
    spouses: [...all.spouses.values()].filter((e) => memberSet.has(e.a) && memberSet.has(e.b)),
    siblings: [...all.siblings.values()].filter((e) => memberSet.has(e.a) && memberSet.has(e.b)),
    cousins: [...all.cousins.values()].filter((e) => memberSet.has(e.a) && memberSet.has(e.b)),
    auntUncles: [...all.auntUncles.values()].filter((e) => memberSet.has(e.elderId) && memberSet.has(e.niblingId)),
    grandparents: [...all.grandparents.values()].filter(
      (e) => memberSet.has(e.grandparentId) && memberSet.has(e.grandchildId),
    ),
  };
}

function canReach(start: string, target: string, reachAdj: ReadonlyMap<string, Set<string>>): boolean {
  const seen = new Set<string>([start]);
  const stack = [start];
  while (stack.length) {
    const cur = stack.pop()!;
    if (cur === target) return true;
    for (const nxt of reachAdj.get(cur) ?? []) {
      if (!seen.has(nxt)) {
        seen.add(nxt);
        stack.push(nxt);
      }
    }
  }
  return false;
}

export function validateClusterConstraints(
  memberIds: readonly string[],
  edges: ClusterEdges,
  byId: ReadonlyMap<string, CodexEntry>,
  issues: FamilyIssue[],
): DiffConstraint[] {
  const directed: DiffConstraint[] = [
    ...edges.parents.map((e) => ({ from: e.parentId, to: e.childId, delta: 1, kind: 'parent' as const })),
    ...edges.auntUncles.map((e) => ({ from: e.elderId, to: e.niblingId, delta: 1, kind: 'aunt_uncle' as const })),
    ...edges.grandparents.map((e) => ({ from: e.grandparentId, to: e.grandchildId, delta: 2, kind: 'grandparent' as const })),
  ];

  const validDirected: DiffConstraint[] = [];
  const reachAdj = new Map<string, Set<string>>();
  for (const id of memberIds) reachAdj.set(id, new Set());

  for (const edge of directed) {
    if (canReach(edge.to, edge.from, reachAdj)) {
      const fromName = byId.get(edge.from)?.title ?? edge.from;
      const toName = byId.get(edge.to)?.title ?? edge.to;
      issues.push({ kind: 'cycle', ids: [edge.from, edge.to], detail: `${fromName} → ${toName}` });
      continue;
    }
    reachAdj.get(edge.from)?.add(edge.to);
    validDirected.push(edge);
  }

  const parentPairSet = new Set(edges.parents.map((e) => pairKey(e.parentId, e.childId)));
  const siblingPairSet = new Set(edges.siblings.map((e) => pairKey(e.a, e.b)));
  for (const c of edges.cousins) {
    const k = pairKey(c.a, c.b);
    if (parentPairSet.has(k) || siblingPairSet.has(k)) {
      const aName = byId.get(c.a)?.title ?? c.a;
      const bName = byId.get(c.b)?.title ?? c.b;
      issues.push({ kind: 'conflict', ids: [c.a, c.b], detail: `${aName} & ${bName}` });
    }
  }
  return validDirected;
}

function relaxGenerations(
  gen: Map<string, number>,
  validDirected: readonly DiffConstraint[],
  sameGenPairs: readonly PairEdge[],
  maxIter: number,
): void {
  for (let iter = 0; iter < maxIter; iter++) {
    let changed = false;
    for (const d of validDirected) {
      const want = (gen.get(d.from) ?? 0) + d.delta;
      if ((gen.get(d.to) ?? 0) < want) {
        gen.set(d.to, want);
        changed = true;
      }
    }
    for (const p of sameGenPairs) {
      const ga = gen.get(p.a) ?? 0;
      const gb = gen.get(p.b) ?? 0;
      if (ga !== gb) {
        const hi = Math.max(ga, gb);
        gen.set(p.a, hi);
        gen.set(p.b, hi);
        changed = true;
      }
    }
    if (!changed) break;
  }
}

function pullRootsDown(
  memberIds: readonly string[],
  gen: Map<string, number>,
  validDirected: readonly DiffConstraint[],
  spouses: readonly PairEdge[],
): void {
  for (let iter = 0; iter < memberIds.length; iter++) {
    let changed = false;
    for (const id of memberIds) {
      if (validDirected.some((d) => d.to === id)) continue;
      const outs = validDirected.filter((d) => d.from === id);
      if (!outs.length) continue;
      const partnerIds = spouses.filter((s) => s.a === id || s.b === id).map((s) => (s.a === id ? s.b : s.a));
      if (partnerIds.some((pid) => validDirected.some((d) => d.to === pid))) continue;
      const maxAllow = Math.min(...outs.map((d) => (gen.get(d.to) ?? 0) - d.delta));
      if (maxAllow > (gen.get(id) ?? 0)) {
        gen.set(id, maxAllow);
        changed = true;
      }
    }
    if (!changed) break;
  }
}

export function assignGenerations(
  memberIds: readonly string[],
  validDirected: readonly DiffConstraint[],
  edges: ClusterEdges,
): { gen: Map<string, number>; genCount: number } {
  const gen = new Map<string, number>();
  for (const id of memberIds) gen.set(id, 0);
  const sameGenPairs: PairEdge[] = [...edges.spouses, ...edges.siblings, ...edges.cousins];
  relaxGenerations(gen, validDirected, sameGenPairs, memberIds.length * 4 + 8);
  pullRootsDown(memberIds, gen, validDirected, edges.spouses);

  const minGen = Math.min(...memberIds.map((id) => gen.get(id) ?? 0));
  const distinctGens = [...new Set(memberIds.map((id) => (gen.get(id) ?? 0) - minGen))].sort((a, b) => a - b);
  const compactGen = new Map<number, number>(distinctGens.map((g, idx) => [g, idx]));
  for (const id of memberIds) {
    gen.set(id, compactGen.get((gen.get(id) ?? 0) - minGen) ?? 0);
  }
  return { gen, genCount: Math.max(1, distinctGens.length) };
}

export function buildFamilyLookups(
  memberIds: readonly string[],
  gen: ReadonlyMap<string, number>,
  edges: ClusterEdges,
): FamilyLookups {
  const parentsOf = new Map<string, string[]>();
  const childrenOf = new Map<string, string[]>();
  const spouseOf = new Map<string, string[]>();
  const cousinPartnerSet = new Map<string, Set<string>>();
  for (const id of memberIds) {
    parentsOf.set(id, []);
    childrenOf.set(id, []);
    spouseOf.set(id, []);
    cousinPartnerSet.set(id, new Set());
  }
  for (const e of edges.parents) {
    if ((gen.get(e.parentId) ?? 0) >= (gen.get(e.childId) ?? 0)) continue;
    parentsOf.get(e.childId)!.push(e.parentId);
    childrenOf.get(e.parentId)!.push(e.childId);
  }
  for (const list of parentsOf.values()) list.sort();
  for (const list of childrenOf.values()) list.sort();
  for (const s of edges.spouses) {
    if (gen.get(s.a) === gen.get(s.b)) {
      spouseOf.get(s.a)!.push(s.b);
      spouseOf.get(s.b)!.push(s.a);
    }
  }
  for (const list of spouseOf.values()) list.sort();
  for (const c of edges.cousins) {
    cousinPartnerSet.get(c.a)?.add(c.b);
    cousinPartnerSet.get(c.b)?.add(c.a);
  }
  return { parentsOf, childrenOf, spouseOf, cousinPartnerSet };
}
