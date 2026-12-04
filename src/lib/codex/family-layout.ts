import type { CodexEntry, FamilyRelation } from '../ipc';

export const CARD_W = 200;
const CARD_H = 74;
const SPOUSE_GAP = 26;
const SIBLING_GAP = 20;
export const COUSIN_GAP = 116;
const ROW_GAP = 82;
const GEN_GUTTER = 62;
const CLUSTER_PAD_X = 22;
const CLUSTER_PAD_Y = 44;

export interface ResolvedRelation {
  relation: FamilyRelation;
  otherId: string;
  otherTitle: string;
  storedOnSelf: boolean;
}

interface FamilyIssue {
  kind: 'cycle' | 'conflict';
  ids: string[];
  detail: string;
}

export interface PositionedCard {
  entry: CodexEntry;
  gen: number;
  x: number;
  y: number;
  w: number;
  h: number;
  subtitle: string;
}

interface SpouseBar {
  id: string;
  aId: string;
  bId: string;
  x1: number;
  x2: number;
  y: number;
}

interface ParentChildBus {
  id: string;
  parentIds: string[];
  childIds: string[];
  originX: number;
  originY: number;
  busY: number;
  drops: { childId: string; x: number; y: number }[];
}

export interface DirectKinConnector {
  id: string;
  fromId: string;
  toId: string;
  relation: 'cousin' | 'aunt' | 'uncle' | 'sibling' | 'grandparent';
  labelKey: 'cousin' | 'aunt' | 'uncle' | 'sibling' | 'grandparent' | 'aunt_uncle';
  path: string;
  labelX: number;
  labelY: number;
}

interface GenerationBand {
  gen: number;
  roman: string;
  y: number;
  height: number;
}

export interface FamilyCluster {
  id: string;
  name: string;
  memberIds: string[];
  generationCount: number;
  previewNames: string[];
  width: number;
  height: number;
  bands: GenerationBand[];
  cards: PositionedCard[];
  spouseBars: SpouseBar[];
  parentBuses: ParentChildBus[];
  directConnectors: DirectKinConnector[];
}

export interface FamilyGraph {
  clusters: FamilyCluster[];
  unlinked: CodexEntry[];
  issues: FamilyIssue[];
  relationsById: Map<string, ResolvedRelation[]>;
  byId: Map<string, CodexEntry>;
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

interface PairEdge {
  a: string;
  b: string;
}

const ROMAN = ['I', 'II', 'III', 'IV', 'V', 'VI', 'VII', 'VIII', 'IX', 'X'];

function toRoman(n: number): string {
  return ROMAN[n] ?? `${n + 1}`;
}

function pairKey(a: string, b: string): string {
  return a < b ? `${a}\0${b}` : `${b}\0${a}`;
}

function surnameOf(entry: CodexEntry): string | null {
  const f = entry.name?.family?.trim();
  if (f) return f;
  const words = entry.title.trim().split(/\s+/);
  return words.length >= 2 ? words[words.length - 1] : null;
}

function invertRelation(rel: FamilyRelation): FamilyRelation {
  switch (rel) {
    case 'father':
    case 'mother':
    case 'parent':
      return 'child';
    case 'child':
      return 'parent';
    case 'sibling':
      return 'sibling';
    case 'spouse':
      return 'spouse';
    case 'grandparent':
      return 'grandchild';
    case 'grandchild':
      return 'grandparent';
    case 'cousin':
      return 'cousin';
    case 'aunt':
    case 'uncle':
      return 'nibling';
    case 'nibling':
      return 'aunt';
  }
}

function specificity(rel: FamilyRelation): number {
  if (rel === 'father' || rel === 'mother' || rel === 'aunt' || rel === 'uncle') return 2;
  return 1;
}

export function resolveEntryRelations(entries: readonly CodexEntry[]): Map<string, ResolvedRelation[]> {
  const byId = new Map<string, CodexEntry>();
  for (const e of entries) {
    if (e.kind === 'character') byId.set(e.id, e);
  }
  const map = new Map<string, ResolvedRelation[]>();
  for (const id of byId.keys()) map.set(id, []);

  const add = (ownerId: string, relation: FamilyRelation, otherId: string, storedOnSelf: boolean) => {
    const other = byId.get(otherId);
    const list = map.get(ownerId);
    if (!other || !list || ownerId === otherId) return;
    const sameCategory = (a: FamilyRelation, b: FamilyRelation) => {
      if (a === b) return true;
      const pSet = new Set<FamilyRelation>(['father', 'mother', 'parent']);
      if (pSet.has(a) && pSet.has(b)) return true;
      const auSet = new Set<FamilyRelation>(['aunt', 'uncle']);
      if (auSet.has(a) && auSet.has(b)) return true;
      return false;
    };
    const idx = list.findIndex((r) => r.otherId === otherId && sameCategory(r.relation, relation));
    if (idx >= 0) {
      if (specificity(relation) > specificity(list[idx].relation) || (storedOnSelf && !list[idx].storedOnSelf)) {
        list[idx] = { relation, otherId, otherTitle: other.title, storedOnSelf: storedOnSelf || list[idx].storedOnSelf };
      }
      return;
    }
    list.push({ relation, otherId, otherTitle: other.title, storedOnSelf });
  };

const RELATION_ORDER: Record<FamilyRelation, number> = {
  child: 0,
  spouse: 1,
  father: 2,
  mother: 2,
  parent: 2,
  sibling: 3,
  grandchild: 4,
  grandparent: 4,
  aunt: 5,
  uncle: 5,
  nibling: 5,
  cousin: 6,
};

  for (const e of byId.values()) {
    for (const link of e.family ?? []) {
      if (!byId.has(link.of) || link.of === e.id) continue;
      add(e.id, link.relation, link.of, true);
      add(link.of, invertRelation(link.relation), e.id, false);
    }
  }
  for (const list of map.values()) {
    list.sort(
      (a, b) =>
        RELATION_ORDER[a.relation] - RELATION_ORDER[b.relation] ||
        a.otherTitle.localeCompare(b.otherTitle),
    );
  }
  return map;
}

export function buildFamilyGraph(entries: readonly CodexEntry[]): FamilyGraph {
  const chars = entries.filter((e) => e.kind === 'character');
  const byId = new Map<string, CodexEntry>(chars.map((e) => [e.id, e]));
  const relationsById = resolveEntryRelations(chars);

  const parentMap = new Map<string, ParentEdge>();
  const spouseMap = new Map<string, PairEdge>();
  const siblingMap = new Map<string, PairEdge>();
  const cousinMap = new Map<string, PairEdge>();
  const auntUncleMap = new Map<string, AuntUncleEdge>();
  const grandparentMap = new Map<string, GrandparentEdge>();

  const adj = new Map<string, Set<string>>();
  for (const c of chars) adj.set(c.id, new Set());
  const connect = (a: string, b: string) => {
    adj.get(a)?.add(b);
    adj.get(b)?.add(a);
  };

  for (const e of chars) {
    for (const link of e.family ?? []) {
      if (!byId.has(link.of) || link.of === e.id) continue;
      const a = e.id;
      const b = link.of;
      connect(a, b);
      switch (link.relation) {
        case 'father':
        case 'mother':
        case 'parent': {
          const key = `${a}\0${b}`;
          const prev = parentMap.get(key);
          if (!prev || prev.role === 'parent') {
            parentMap.set(key, { parentId: a, childId: b, role: link.relation });
          }
          break;
        }
        case 'child': {
          const key = `${b}\0${a}`;
          if (!parentMap.has(key)) {
            parentMap.set(key, { parentId: b, childId: a, role: 'parent' });
          }
          break;
        }
        case 'spouse': {
          const [x, y] = a < b ? [a, b] : [b, a];
          spouseMap.set(pairKey(x, y), { a: x, b: y });
          break;
        }
        case 'sibling': {
          const [x, y] = a < b ? [a, b] : [b, a];
          siblingMap.set(pairKey(x, y), { a: x, b: y });
          break;
        }
        case 'cousin': {
          const [x, y] = a < b ? [a, b] : [b, a];
          cousinMap.set(pairKey(x, y), { a: x, b: y });
          break;
        }
        case 'aunt':
        case 'uncle': {
          const key = `${a}\0${b}`;
          const prev = auntUncleMap.get(key);
          if (!prev || prev.role === 'aunt_uncle') {
            auntUncleMap.set(key, { elderId: a, niblingId: b, role: link.relation });
          }
          break;
        }
        case 'nibling': {
          const key = `${b}\0${a}`;
          if (!auntUncleMap.has(key)) {
            auntUncleMap.set(key, { elderId: b, niblingId: a, role: 'aunt_uncle' });
          }
          break;
        }
        case 'grandparent': {
          grandparentMap.set(`${a}\0${b}`, { grandparentId: a, grandchildId: b });
          break;
        }
        case 'grandchild': {
          grandparentMap.set(`${b}\0${a}`, { grandparentId: b, grandchildId: a });
          break;
        }
      }
    }
  }

  const visited = new Set<string>();
  const components: string[][] = [];
  const unlinked: CodexEntry[] = [];

  for (const c of chars) {
    if ((adj.get(c.id)?.size ?? 0) === 0) {
      unlinked.push(c);
      visited.add(c.id);
      continue;
    }
    if (visited.has(c.id)) continue;
    const comp: string[] = [];
    const queue = [c.id];
    visited.add(c.id);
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
    components.push(comp);
  }

  unlinked.sort((a, b) => a.title.localeCompare(b.title));

  const issues: FamilyIssue[] = [];
  const clusters: FamilyCluster[] = components.map((comp) =>
    layoutCluster(
      comp,
      byId,
      parentMap,
      spouseMap,
      siblingMap,
      cousinMap,
      auntUncleMap,
      grandparentMap,
      issues,
    ),
  );

  clusters.sort((a, b) => b.memberIds.length - a.memberIds.length || a.name.localeCompare(b.name));

  return { clusters, unlinked, issues, relationsById, byId };
}

function layoutCluster(
  memberIds: string[],
  byId: Map<string, CodexEntry>,
  allParents: Map<string, ParentEdge>,
  allSpouses: Map<string, PairEdge>,
  allSiblings: Map<string, PairEdge>,
  allCousins: Map<string, PairEdge>,
  allAuntUncles: Map<string, AuntUncleEdge>,
  allGrandparents: Map<string, GrandparentEdge>,
  issues: FamilyIssue[],
): FamilyCluster {
  const memberSet = new Set(memberIds);
  const parents = [...allParents.values()].filter((e) => memberSet.has(e.parentId) && memberSet.has(e.childId));
  const spouses = [...allSpouses.values()].filter((e) => memberSet.has(e.a) && memberSet.has(e.b));
  const siblings = [...allSiblings.values()].filter((e) => memberSet.has(e.a) && memberSet.has(e.b));
  const cousins = [...allCousins.values()].filter((e) => memberSet.has(e.a) && memberSet.has(e.b));
  const auntUncles = [...allAuntUncles.values()].filter((e) => memberSet.has(e.elderId) && memberSet.has(e.niblingId));
  const grandparents = [...allGrandparents.values()].filter(
    (e) => memberSet.has(e.grandparentId) && memberSet.has(e.grandchildId),
  );

  interface DiffConstraint {
    from: string;
    to: string;
    delta: number;
    kind: 'parent' | 'grandparent' | 'aunt_uncle';
  }
  const directed: DiffConstraint[] = [
    ...parents.map((e) => ({ from: e.parentId, to: e.childId, delta: 1, kind: 'parent' as const })),
    ...auntUncles.map((e) => ({ from: e.elderId, to: e.niblingId, delta: 1, kind: 'aunt_uncle' as const })),
    ...grandparents.map((e) => ({ from: e.grandparentId, to: e.grandchildId, delta: 2, kind: 'grandparent' as const })),
  ];

  const validDirected: DiffConstraint[] = [];
  const reachAdj = new Map<string, Set<string>>();
  for (const id of memberIds) reachAdj.set(id, new Set());
  const canReach = (start: string, target: string): boolean => {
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
  };
  for (const edge of directed) {
    if (canReach(edge.to, edge.from)) {
      const fromName = byId.get(edge.from)?.title ?? edge.from;
      const toName = byId.get(edge.to)?.title ?? edge.to;
      issues.push({
        kind: 'cycle',
        ids: [edge.from, edge.to],
        detail: `${fromName} → ${toName}`,
      });
      continue;
    }
    reachAdj.get(edge.from)?.add(edge.to);
    validDirected.push(edge);
  }

  const parentPairSet = new Set(parents.map((e) => pairKey(e.parentId, e.childId)));
  const siblingPairSet = new Set(siblings.map((e) => pairKey(e.a, e.b)));
  for (const c of cousins) {
    const k = pairKey(c.a, c.b);
    if (parentPairSet.has(k) || siblingPairSet.has(k)) {
      const aName = byId.get(c.a)?.title ?? c.a;
      const bName = byId.get(c.b)?.title ?? c.b;
      issues.push({
        kind: 'conflict',
        ids: [c.a, c.b],
        detail: `${aName} & ${bName}`,
      });
    }
  }

  const gen = new Map<string, number>();
  for (const id of memberIds) gen.set(id, 0);
  const sameGenPairs: PairEdge[] = [...spouses, ...siblings, ...cousins];
  const maxIter = memberIds.length * 4 + 8;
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

  for (let iter = 0; iter < memberIds.length; iter++) {
    let changed = false;
    for (const id of memberIds) {
      const hasIn = validDirected.some((d) => d.to === id);
      if (hasIn) continue;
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

  const minGen = Math.min(...memberIds.map((id) => gen.get(id) ?? 0));
  const distinctGens = [...new Set(memberIds.map((id) => (gen.get(id) ?? 0) - minGen))].sort((a, b) => a - b);
  const compactGen = new Map<number, number>(distinctGens.map((g, idx) => [g, idx]));
  for (const id of memberIds) {
    gen.set(id, compactGen.get((gen.get(id) ?? 0) - minGen) ?? 0);
  }
  const genCount = Math.max(1, distinctGens.length);

  const parentsOf = new Map<string, string[]>();
  const childrenOf = new Map<string, string[]>();
  for (const id of memberIds) {
    parentsOf.set(id, []);
    childrenOf.set(id, []);
  }
  for (const e of parents) {
    if ((gen.get(e.parentId) ?? 0) >= (gen.get(e.childId) ?? 0)) continue;
    parentsOf.get(e.childId)!.push(e.parentId);
    childrenOf.get(e.parentId)!.push(e.childId);
  }
  for (const list of parentsOf.values()) list.sort();
  for (const list of childrenOf.values()) list.sort();

  const spouseOf = new Map<string, string[]>();
  for (const id of memberIds) spouseOf.set(id, []);
  for (const s of spouses) {
    if (gen.get(s.a) === gen.get(s.b)) {
      spouseOf.get(s.a)!.push(s.b);
      spouseOf.get(s.b)!.push(s.a);
    }
  }
  for (const list of spouseOf.values()) list.sort();

  const cousinPartnerSet = new Map<string, Set<string>>();
  for (const id of memberIds) cousinPartnerSet.set(id, new Set());
  for (const c of cousins) {
    cousinPartnerSet.get(c.a)?.add(c.b);
    cousinPartnerSet.get(c.b)?.add(c.a);
  }

  const rowOrders: string[][] = Array.from({ length: genCount }, () => []);
  const posX = new Map<string, number>();

  for (let g = 0; g < genCount; g++) {
    const inRow = memberIds.filter((id) => gen.get(id) === g);
    const used = new Set<string>();
    const units: string[][] = [];

    const sortKey = (id: string): [number, string, string] => {
      const ps = parentsOf.get(id) ?? [];
      if (ps.length > 0) {
        const avg = ps.reduce((sum, pid) => sum + (posX.get(pid) ?? 0), 0) / ps.length;
        return [avg, ps.join(','), byId.get(id)?.title ?? id];
      }
      const aus = auntUncles.filter((au) => au.niblingId === id).map((au) => au.elderId);
      if (aus.length > 0) {
        const avg = aus.reduce((sum, aid) => sum + (posX.get(aid) ?? 0), 0) / aus.length;
        return [avg, `au:${aus.join(',')}`, byId.get(id)?.title ?? id];
      }
      const gps = grandparents.filter((gp) => gp.grandchildId === id).map((gp) => gp.grandparentId);
      if (gps.length > 0) {
        const avg = gps.reduce((sum, gid) => sum + (posX.get(gid) ?? 0), 0) / gps.length;
        return [avg, `gp:${gps.join(',')}`, byId.get(id)?.title ?? id];
      }
      return [Number.POSITIVE_INFINITY, '', byId.get(id)?.title ?? id];
    };

    const sortedCandidates = [...inRow].sort((a, b) => {
      const ka = sortKey(a);
      const kb = sortKey(b);
      if (ka[0] !== kb[0]) return ka[0] - kb[0];
      if (ka[1] !== kb[1]) return ka[1].localeCompare(kb[1]);
      return ka[2].localeCompare(kb[2]);
    });

    for (const id of sortedCandidates) {
      if (used.has(id)) continue;
      used.add(id);
      const partner = (spouseOf.get(id) ?? []).find((p) => !used.has(p) && gen.get(p) === g);
      if (partner) {
        used.add(partner);
        const aPs = parentsOf.get(id) ?? [];
        const bPs = parentsOf.get(partner) ?? [];
        const aHasParents = aPs.length > 0;
        const bHasParents = bPs.length > 0;
        if (aHasParents && !bHasParents) {
          const pKey = aPs.join(',');
          const sibs = sortedCandidates.filter((x) => (parentsOf.get(x)?.join(',') ?? '') === pKey);
          const isLeftmostOfMultiple = sibs.length > 1 && sibs[0] === id;
          units.push(isLeftmostOfMultiple ? [partner, id] : [id, partner]);
        } else if (!aHasParents && bHasParents) {
          const pKey = bPs.join(',');
          const sibs = sortedCandidates.filter((x) => (parentsOf.get(x)?.join(',') ?? '') === pKey);
          const isLeftmostOfMultiple = sibs.length > 1 && sibs[0] === partner;
          units.push(isLeftmostOfMultiple ? [id, partner] : [partner, id]);
        } else {
          units.push([id, partner]);
        }
      } else {
        units.push([id]);
      }
    }

    const row = units.flat();
    for (let i = 0; i < row.length - 1; i++) {
      const a = row[i];
      if (!cousinPartnerSet.get(a)?.size) continue;
      const partnerIdx = row.findIndex((id, j) => j > i + 1 && cousinPartnerSet.get(a)?.has(id) && !(spouseOf.get(id)?.length));
      if (partnerIdx > i + 1 && !(spouseOf.get(a)?.includes(row[i + 1]))) {
        const [moved] = row.splice(partnerIdx, 1);
        row.splice(i + 1, 0, moved);
      }
    }
    rowOrders[g] = row;

    let cursorX = CLUSTER_PAD_X;
    for (let i = 0; i < row.length; i++) {
      const id = row[i];
      const prev = i > 0 ? row[i - 1] : null;
      let gap = SIBLING_GAP;
      if (prev) {
        const isSpouse = spouseOf.get(prev)?.includes(id) ?? false;
        const isDirectCousin = cousinPartnerSet.get(prev)?.has(id) ?? false;
        const sameParents =
          (parentsOf.get(prev)?.length ?? 0) > 0 &&
          (parentsOf.get(prev)?.join(',') ?? '') === (parentsOf.get(id)?.join(',') ?? '');
        if (isSpouse) gap = SPOUSE_GAP;
        else if (isDirectCousin) gap = COUSIN_GAP;
        else if (!sameParents) gap = SIBLING_GAP + 20;
      }

      const ps = parentsOf.get(id) ?? [];
      let desired = cursorX;
      if (ps.length > 0 && (!prev || !(spouseOf.get(prev)?.includes(id) ?? false))) {
        const parentCenter = ps.reduce((sum, pid) => sum + (posX.get(pid) ?? 0) + CARD_W / 2, 0) / ps.length;
        const sibs = row.filter((other) => (parentsOf.get(other)?.join(',') ?? '') === ps.join(','));
        const sibIdx = sibs.indexOf(id);
        const totalSibSpan = sibs.length * CARD_W + Math.max(0, sibs.length - 1) * SIBLING_GAP;
        const groupStart = parentCenter - totalSibSpan / 2;
        desired = groupStart + sibIdx * (CARD_W + SIBLING_GAP);
      }

      const x = prev ? Math.max(cursorX + gap, desired) : Math.max(CLUSTER_PAD_X, desired);
      posX.set(id, Math.round(x));
      cursorX = Math.round(x) + CARD_W;
    }
  }

  for (let g = genCount - 2; g >= 0; g--) {
    const row = rowOrders[g];
    if (!row.length) continue;
    const units: string[][] = [];
    for (let i = 0; i < row.length; i++) {
      const cur = row[i];
      const nxt = row[i + 1];
      if (nxt && (spouseOf.get(cur)?.includes(nxt) ?? false)) {
        units.push([cur, nxt]);
        i++;
      } else {
        units.push([cur]);
      }
    }
    const targets = units.map((u) => {
      const kids = [...new Set(u.flatMap((id) => childrenOf.get(id) ?? []))];
      if (!kids.length) return null;
      const minK = Math.min(...kids.map((k) => posX.get(k) ?? 0));
      const maxK = Math.max(...kids.map((k) => (posX.get(k) ?? 0) + CARD_W));
      const unitW = u.length === 2 ? CARD_W * 2 + SPOUSE_GAP : CARD_W;
      return Math.round((minK + maxK) / 2 - unitW / 2);
    });
    let cursor = CLUSTER_PAD_X;
    for (let uIdx = 0; uIdx < units.length; uIdx++) {
      const u = units[uIdx];
      const t = targets[uIdx];
      const base = t !== null ? Math.max(cursor, t) : Math.max(cursor, posX.get(u[0]) ?? cursor);
      posX.set(u[0], base);
      if (u.length === 2) {
        posX.set(u[1], base + CARD_W + SPOUSE_GAP);
        cursor = base + CARD_W * 2 + SPOUSE_GAP + SIBLING_GAP + 20;
      } else {
        cursor = base + CARD_W + SIBLING_GAP + 20;
      }
    }
  }

  const leftStart = GEN_GUTTER + CLUSTER_PAD_X;
  const minX = Math.min(...memberIds.map((id) => posX.get(id) ?? leftStart));
  const shiftX = leftStart - minX;
  for (const id of memberIds) {
    posX.set(id, (posX.get(id) ?? leftStart) + shiftX);
  }

  const cards: PositionedCard[] = [];
  const cardById = new Map<string, PositionedCard>();
  const bands: GenerationBand[] = [];
  for (let g = 0; g < genCount; g++) {
    const y = CLUSTER_PAD_Y + g * (CARD_H + ROW_GAP);
    bands.push({
      gen: g,
      roman: toRoman(g),
      y,
      height: CARD_H,
    });
    for (const id of rowOrders[g]) {
      const entry = byId.get(id)!;
      const subtitle =
        entry.summary?.trim() ||
        entry.aliases.find((a) => !a.disabled)?.text ||
        entry.name?.native ||
        '';
      const card: PositionedCard = {
        entry,
        gen: g,
        x: posX.get(id) ?? CLUSTER_PAD_X,
        y,
        w: CARD_W,
        h: CARD_H,
        subtitle,
      };
      cards.push(card);
      cardById.set(id, card);
    }
  }

  const spouseBars: SpouseBar[] = [];
  for (const s of spouses) {
    const ca = cardById.get(s.a);
    const cb = cardById.get(s.b);
    if (!ca || !cb || ca.gen !== cb.gen) continue;
    const [left, right] = ca.x <= cb.x ? [ca, cb] : [cb, ca];
    spouseBars.push({
      id: `spouse:${pairKey(s.a, s.b)}`,
      aId: left.entry.id,
      bId: right.entry.id,
      x1: left.x + left.w + 7,
      x2: right.x - 7,
      y: left.y + Math.round(left.h / 2),
    });
  }

  const busGroups = new Map<string, { parentIds: string[]; childIds: string[] }>();
  for (const id of memberIds) {
    const ps = parentsOf.get(id) ?? [];
    if (!ps.length) continue;
    const key = ps.join(',');
    const existing = busGroups.get(key);
    if (existing) existing.childIds.push(id);
    else busGroups.set(key, { parentIds: [...ps], childIds: [id] });
  }

  const parentBuses: ParentChildBus[] = [];
  let busIdx = 0;
  for (const [key, grp] of busGroups) {
    const pCards = grp.parentIds.map((pid) => cardById.get(pid)).filter((c): c is PositionedCard => !!c);
    const cCards = grp.childIds.map((cid) => cardById.get(cid)).filter((c): c is PositionedCard => !!c);
    if (!pCards.length || !cCards.length) continue;

    let originX: number;
    let originY: number;
    if (pCards.length === 2 && pCards[0].gen === pCards[1].gen) {
      const [left, right] = pCards[0].x <= pCards[1].x ? [pCards[0], pCards[1]] : [pCards[1], pCards[0]];
      originX = Math.round((left.x + left.w + right.x) / 2);
      originY = left.y + Math.round(left.h / 2) + 3;
    } else {
      const p0 = pCards[0];
      originX = Math.round(p0.x + p0.w / 2);
      originY = p0.y + p0.h;
    }

    const childTop = Math.min(...cCards.map((c) => c.y));
    const offset = (busIdx++ % 3) * 10 - 10;
    const busY = Math.round(childTop - ROW_GAP / 2 + offset);

    parentBuses.push({
      id: `bus:${key}`,
      parentIds: grp.parentIds,
      childIds: grp.childIds,
      originX,
      originY,
      busY,
      drops: cCards
        .sort((a, b) => a.x - b.x)
        .map((c) => ({ childId: c.entry.id, x: Math.round(c.x + c.w / 2), y: c.y })),
    });
  }

  const shareParent = (a: string, b: string) => {
    const pa = parentsOf.get(a) ?? [];
    const pb = parentsOf.get(b) ?? [];
    return pa.some((p) => pb.includes(p));
  };
  const areLineageSiblings = (a: string, b: string) => shareParent(a, b) || siblingPairSet.has(pairKey(a, b));
  const areLineageCousins = (a: string, b: string) => {
    const pa = parentsOf.get(a) ?? [];
    const pb = parentsOf.get(b) ?? [];
    for (const x of pa) {
      for (const y of pb) {
        if (x !== y && areLineageSiblings(x, y)) return true;
      }
    }
    return false;
  };

  const directConnectors: DirectKinConnector[] = [];

  for (const c of cousins) {
    if (areLineageCousins(c.a, c.b)) continue;
    const ca = cardById.get(c.a);
    const cb = cardById.get(c.b);
    if (!ca || !cb) continue;
    const [left, right] = ca.x <= cb.x ? [ca, cb] : [cb, ca];
    const adjacent = left.gen === right.gen && !cards.some((o) => o.gen === left.gen && o.x > left.x && o.x < right.x);
    if (adjacent) {
      const y = left.y + Math.round(left.h / 2);
      const x1 = left.x + left.w + 4;
      const x2 = right.x - 4;
      directConnectors.push({
        id: `cousin:${pairKey(c.a, c.b)}`,
        fromId: left.entry.id,
        toId: right.entry.id,
        relation: 'cousin',
        labelKey: 'cousin',
        path: `M ${x1} ${y} L ${x2} ${y}`,
        labelX: Math.round((x1 + x2) / 2),
        labelY: y,
      });
    } else {
      const x1 = Math.round(left.x + left.w / 2);
      const y1 = left.y + left.h;
      const x2 = Math.round(right.x + right.w / 2);
      const y2 = right.y + right.h;
      const archY = Math.max(y1, y2) + 26;
      directConnectors.push({
        id: `cousin:${pairKey(c.a, c.b)}`,
        fromId: left.entry.id,
        toId: right.entry.id,
        relation: 'cousin',
        labelKey: 'cousin',
        path: `M ${x1} ${y1} L ${x1} ${archY} L ${x2} ${archY} L ${x2} ${y2}`,
        labelX: Math.round((x1 + x2) / 2),
        labelY: archY,
      });
    }
  }

  for (const au of auntUncles) {
    const nParents = parentsOf.get(au.niblingId) ?? [];
    if (nParents.some((p) => areLineageSiblings(p, au.elderId))) continue;
    const ce = cardById.get(au.elderId);
    const cn = cardById.get(au.niblingId);
    if (!ce || !cn) continue;
    const x1 = Math.round(ce.x + ce.w / 2);
    const y1 = ce.y + ce.h;
    const x2 = Math.round(cn.x + cn.w / 2);
    const y2 = cn.y;
    const midY = y1 + Math.round((y2 - y1) * 0.38);
    directConnectors.push({
      id: `au:${au.elderId}:${au.niblingId}`,
      fromId: au.elderId,
      toId: au.niblingId,
      relation: au.role === 'aunt' ? 'aunt' : 'uncle',
      labelKey: au.role,
      path: `M ${x1} ${y1} L ${x1} ${midY} L ${x2} ${midY} L ${x2} ${y2}`,
      labelX: Math.round((x1 + x2) / 2),
      labelY: midY,
    });
  }

  for (const s of siblings) {
    if (shareParent(s.a, s.b)) continue;
    const ca = cardById.get(s.a);
    const cb = cardById.get(s.b);
    if (!ca || !cb) continue;
    const [left, right] = ca.x <= cb.x ? [ca, cb] : [cb, ca];
    const x1 = Math.round(left.x + left.w / 2);
    const y1 = left.y;
    const x2 = Math.round(right.x + right.w / 2);
    const y2 = right.y;
    const archY = Math.min(y1, y2) - 30;
    directConnectors.push({
      id: `sib:${pairKey(s.a, s.b)}`,
      fromId: left.entry.id,
      toId: right.entry.id,
      relation: 'sibling',
      labelKey: 'sibling',
      path: `M ${x1} ${y1} L ${x1} ${archY} L ${x2} ${archY} L ${x2} ${y2}`,
      labelX: Math.round((x1 + x2) / 2),
      labelY: archY,
    });
  }

  for (const gp of grandparents) {
    const gParents = parentsOf.get(gp.grandchildId) ?? [];
    const hasMiddle = gParents.some((p) => (parentsOf.get(p) ?? []).includes(gp.grandparentId));
    if (hasMiddle) continue;
    const c1 = cardById.get(gp.grandparentId);
    const c2 = cardById.get(gp.grandchildId);
    if (!c1 || !c2) continue;
    const x1 = Math.round(c1.x + c1.w / 2);
    const y1 = c1.y + c1.h;
    const x2 = Math.round(c2.x + c2.w / 2);
    const y2 = c2.y;
    const midY = Math.round((y1 + y2) / 2);
    directConnectors.push({
      id: `gp:${gp.grandparentId}:${gp.grandchildId}`,
      fromId: gp.grandparentId,
      toId: gp.grandchildId,
      relation: 'grandparent',
      labelKey: 'grandparent',
      path: `M ${x1} ${y1} L ${x1} ${midY} L ${x2} ${midY} L ${x2} ${y2}`,
      labelX: Math.round((x1 + x2) / 2),
      labelY: midY,
    });
  }

  const surnameCounts = new Map<string, number>();
  for (const id of memberIds) {
    const sn = surnameOf(byId.get(id)!);
    if (sn) surnameCounts.set(sn, (surnameCounts.get(sn) ?? 0) + 1);
  }
  const topSurnames = [...surnameCounts.entries()]
    .filter(([, count]) => count >= 2)
    .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));

  const name =
    topSurnames.length >= 2 && topSurnames[1][1] >= Math.ceil(topSurnames[0][1] * 0.5)
      ? `${topSurnames[0][0]} & ${topSurnames[1][0]}`
      : topSurnames.length >= 1
        ? topSurnames[0][0]
        : (cards[0]?.entry.title ?? 'Family');

  const maxX = Math.max(...cards.map((c) => c.x + c.w), CLUSTER_PAD_X + CARD_W);
  const maxY = Math.max(
    ...cards.map((c) => c.y + c.h),
    ...directConnectors.map((d) => d.labelY + 16),
    CLUSTER_PAD_Y + CARD_H,
  );

  return {
    id: `cluster:${memberIds[0]}`,
    name,
    memberIds,
    generationCount: genCount,
    previewNames: cards.slice(0, 5).map((c) => c.entry.title),
    width: maxX + CLUSTER_PAD_X,
    height: maxY + CLUSTER_PAD_Y,
    bands,
    cards,
    spouseBars,
    parentBuses,
    directConnectors,
  };
}

export function lineageFocusIds(graph: FamilyGraph, focusId: string): Set<string> {
  const focus = new Set<string>([focusId]);
  const direct = graph.relationsById.get(focusId) ?? [];
  for (const r of direct) focus.add(r.otherId);

  const walk = (dir: 'up' | 'down') => {
    const queue = [focusId];
    const seen = new Set<string>([focusId]);
    while (queue.length) {
      const cur = queue.shift()!;
      for (const r of graph.relationsById.get(cur) ?? []) {
        const match =
          dir === 'up'
            ? r.relation === 'child' || r.relation === 'grandchild'
            : r.relation === 'father' || r.relation === 'mother' || r.relation === 'parent' || r.relation === 'grandparent';
        if (match && !seen.has(r.otherId)) {
          seen.add(r.otherId);
          focus.add(r.otherId);
          queue.push(r.otherId);
        }
      }
    }
  };
  walk('up');
  walk('down');
  return focus;
}
