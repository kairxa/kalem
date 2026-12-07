import type { CodexEntry, FamilyRelation } from '../ipc';
import {
  buildCardsAndBands,
  buildDirectConnectors,
  buildParentBuses,
  buildSpouseBars,
  resolveClusterName,
} from './family-connectors';
import {
  assignGenerations,
  buildFamilyLookups,
  collectFamilyEdges,
  filterClusterEdges,
  partitionComponents,
  validateClusterConstraints,
  type ClusterEdges,
  type FamilyEdgeMaps,
  type FamilyIssue,
  type FamilyLookups,
} from './family-graph';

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

export interface PositionedCard {
  entry: CodexEntry;
  gen: number;
  x: number;
  y: number;
  w: number;
  h: number;
  subtitle: string;
}

export interface SpouseBar {
  id: string;
  aId: string;
  bId: string;
  x1: number;
  x2: number;
  y: number;
}

export interface ParentChildBus {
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

export interface GenerationBand {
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

function sameRelationCategory(a: FamilyRelation, b: FamilyRelation): boolean {
  if (a === b) return true;
  const isParent = (r: FamilyRelation) => r === 'father' || r === 'mother' || r === 'parent';
  if (isParent(a) && isParent(b)) return true;
  const isAuntUncle = (r: FamilyRelation) => r === 'aunt' || r === 'uncle';
  return isAuntUncle(a) && isAuntUncle(b);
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
    const idx = list.findIndex((r) => r.otherId === otherId && sameRelationCategory(r.relation, relation));
    if (idx >= 0) {
      if (specificity(relation) > specificity(list[idx].relation) || (storedOnSelf && !list[idx].storedOnSelf)) {
        list[idx] = { relation, otherId, otherTitle: other.title, storedOnSelf: storedOnSelf || list[idx].storedOnSelf };
      }
      return;
    }
    list.push({ relation, otherId, otherTitle: other.title, storedOnSelf });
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

function rowSortKey(
  id: string,
  lookups: FamilyLookups,
  edges: ClusterEdges,
  posX: ReadonlyMap<string, number>,
  byId: ReadonlyMap<string, CodexEntry>,
): [number, string, string] {
  const title = byId.get(id)?.title ?? id;
  const ps = lookups.parentsOf.get(id) ?? [];
  if (ps.length > 0) {
    const avg = ps.reduce((sum, pid) => sum + (posX.get(pid) ?? 0), 0) / ps.length;
    return [avg, ps.join(','), title];
  }
  const aus = edges.auntUncles.filter((au) => au.niblingId === id).map((au) => au.elderId);
  if (aus.length > 0) {
    const avg = aus.reduce((sum, aid) => sum + (posX.get(aid) ?? 0), 0) / aus.length;
    return [avg, `au:${aus.join(',')}`, title];
  }
  const gps = edges.grandparents.filter((gp) => gp.grandchildId === id).map((gp) => gp.grandparentId);
  if (gps.length > 0) {
    const avg = gps.reduce((sum, gid) => sum + (posX.get(gid) ?? 0), 0) / gps.length;
    return [avg, `gp:${gps.join(',')}`, title];
  }
  return [Number.POSITIVE_INFINITY, '', title];
}

function orderSpousePair(
  id: string,
  partner: string,
  sortedCandidates: readonly string[],
  parentsOf: ReadonlyMap<string, string[]>,
): string[] {
  const aPs = parentsOf.get(id) ?? [];
  const bPs = parentsOf.get(partner) ?? [];
  if (aPs.length > 0 && bPs.length === 0) {
    const pKey = aPs.join(',');
    const sibs = sortedCandidates.filter((x) => (parentsOf.get(x)?.join(',') ?? '') === pKey);
    return sibs.length > 1 && sibs[0] === id ? [partner, id] : [id, partner];
  }
  if (aPs.length === 0 && bPs.length > 0) {
    const pKey = bPs.join(',');
    const sibs = sortedCandidates.filter((x) => (parentsOf.get(x)?.join(',') ?? '') === pKey);
    return sibs.length > 1 && sibs[0] === partner ? [id, partner] : [partner, id];
  }
  return [id, partner];
}

function buildGenerationRow(
  inRow: readonly string[],
  g: number,
  gen: ReadonlyMap<string, number>,
  lookups: FamilyLookups,
  edges: ClusterEdges,
  posX: ReadonlyMap<string, number>,
  byId: ReadonlyMap<string, CodexEntry>,
): string[] {
  const sortedCandidates = [...inRow].sort((a, b) => {
    const ka = rowSortKey(a, lookups, edges, posX, byId);
    const kb = rowSortKey(b, lookups, edges, posX, byId);
    if (ka[0] !== kb[0]) return ka[0] - kb[0];
    if (ka[1] !== kb[1]) return ka[1].localeCompare(kb[1]);
    return ka[2].localeCompare(kb[2]);
  });

  const used = new Set<string>();
  const units: string[][] = [];
  for (const id of sortedCandidates) {
    if (used.has(id)) continue;
    used.add(id);
    const partner = (lookups.spouseOf.get(id) ?? []).find((p) => !used.has(p) && gen.get(p) === g);
    if (partner) {
      used.add(partner);
      units.push(orderSpousePair(id, partner, sortedCandidates, lookups.parentsOf));
    } else {
      units.push([id]);
    }
  }

  const row = units.flat();
  for (let i = 0; i < row.length - 1; i++) {
    const a = row[i];
    if (!lookups.cousinPartnerSet.get(a)?.size) continue;
    const partnerIdx = row.findIndex(
      (id, j) => j > i + 1 && lookups.cousinPartnerSet.get(a)?.has(id) && !(lookups.spouseOf.get(id)?.length),
    );
    if (partnerIdx > i + 1 && !(lookups.spouseOf.get(a)?.includes(row[i + 1]))) {
      const [moved] = row.splice(partnerIdx, 1);
      row.splice(i + 1, 0, moved);
    }
  }
  return row;
}

function gapBetween(prev: string, id: string, lookups: FamilyLookups): number {
  if (lookups.spouseOf.get(prev)?.includes(id)) return SPOUSE_GAP;
  if (lookups.cousinPartnerSet.get(prev)?.has(id)) return COUSIN_GAP;
  const prevPs = lookups.parentsOf.get(prev) ?? [];
  const sameParents = prevPs.length > 0 && prevPs.join(',') === (lookups.parentsOf.get(id)?.join(',') ?? '');
  return sameParents ? SIBLING_GAP : SIBLING_GAP + 20;
}

function placeGenerationRow(row: readonly string[], lookups: FamilyLookups, posX: Map<string, number>): void {
  let cursorX = CLUSTER_PAD_X;
  for (let i = 0; i < row.length; i++) {
    const id = row[i];
    const prev = i > 0 ? row[i - 1] : null;
    const gap = prev ? gapBetween(prev, id, lookups) : SIBLING_GAP;
    const ps = lookups.parentsOf.get(id) ?? [];
    let desired = cursorX;
    if (ps.length > 0 && (!prev || !(lookups.spouseOf.get(prev)?.includes(id) ?? false))) {
      const parentCenter = ps.reduce((sum, pid) => sum + (posX.get(pid) ?? 0) + CARD_W / 2, 0) / ps.length;
      const sibs = row.filter((other) => (lookups.parentsOf.get(other)?.join(',') ?? '') === ps.join(','));
      const sibIdx = sibs.indexOf(id);
      const totalSibSpan = sibs.length * CARD_W + Math.max(0, sibs.length - 1) * SIBLING_GAP;
      desired = parentCenter - totalSibSpan / 2 + sibIdx * (CARD_W + SIBLING_GAP);
    }
    const x = prev ? Math.max(cursorX + gap, desired) : Math.max(CLUSTER_PAD_X, desired);
    posX.set(id, Math.round(x));
    cursorX = Math.round(x) + CARD_W;
  }
}

function centerParentsOverChildren(
  genCount: number,
  rowOrders: readonly string[][],
  lookups: FamilyLookups,
  posX: Map<string, number>,
): void {
  for (let g = genCount - 2; g >= 0; g--) {
    const row = rowOrders[g];
    if (!row.length) continue;
    const units: string[][] = [];
    for (let i = 0; i < row.length; i++) {
      const cur = row[i];
      const nxt = row[i + 1];
      if (nxt && (lookups.spouseOf.get(cur)?.includes(nxt) ?? false)) {
        units.push([cur, nxt]);
        i++;
      } else {
        units.push([cur]);
      }
    }
    let cursor = CLUSTER_PAD_X;
    for (const u of units) {
      const kids = [...new Set(u.flatMap((id) => lookups.childrenOf.get(id) ?? []))];
      const unitW = u.length === 2 ? CARD_W * 2 + SPOUSE_GAP : CARD_W;
      const target = kids.length
        ? Math.round(
            (Math.min(...kids.map((k) => posX.get(k) ?? 0)) +
              Math.max(...kids.map((k) => (posX.get(k) ?? 0) + CARD_W))) /
              2 -
              unitW / 2,
          )
        : null;
      const base = target !== null ? Math.max(cursor, target) : Math.max(cursor, posX.get(u[0]) ?? cursor);
      posX.set(u[0], base);
      if (u.length === 2) {
        posX.set(u[1], base + CARD_W + SPOUSE_GAP);
        cursor = base + CARD_W * 2 + SPOUSE_GAP + SIBLING_GAP + 20;
      } else {
        cursor = base + CARD_W + SIBLING_GAP + 20;
      }
    }
  }
}

function layoutCluster(
  memberIds: string[],
  byId: Map<string, CodexEntry>,
  allEdges: FamilyEdgeMaps,
  issues: FamilyIssue[],
): FamilyCluster {
  const edges = filterClusterEdges(memberIds, allEdges);
  const validDirected = validateClusterConstraints(memberIds, edges, byId, issues);
  const { gen, genCount } = assignGenerations(memberIds, validDirected, edges);
  const lookups = buildFamilyLookups(memberIds, gen, edges);

  const rowOrders: string[][] = Array.from({ length: genCount }, () => []);
  const posX = new Map<string, number>();
  for (let g = 0; g < genCount; g++) {
    const inRow = memberIds.filter((id) => gen.get(id) === g);
    const row = buildGenerationRow(inRow, g, gen, lookups, edges, posX, byId);
    rowOrders[g] = row;
    placeGenerationRow(row, lookups, posX);
  }
  centerParentsOverChildren(genCount, rowOrders, lookups, posX);

  const leftStart = GEN_GUTTER + CLUSTER_PAD_X;
  const minX = Math.min(...memberIds.map((id) => posX.get(id) ?? leftStart));
  const shiftX = leftStart - minX;
  for (const id of memberIds) {
    posX.set(id, (posX.get(id) ?? leftStart) + shiftX);
  }

  const { cards, cardById, bands } = buildCardsAndBands(genCount, rowOrders, posX, byId, {
    cardW: CARD_W,
    cardH: CARD_H,
    rowGap: ROW_GAP,
    clusterPadX: CLUSTER_PAD_X,
    clusterPadY: CLUSTER_PAD_Y,
  });
  const spouseBars = buildSpouseBars(edges.spouses, cardById);
  const parentBuses = buildParentBuses(memberIds, lookups.parentsOf, cardById, ROW_GAP);
  const directConnectors = buildDirectConnectors(edges, lookups.parentsOf, cardById, cards);
  const name = resolveClusterName(memberIds, byId, cards);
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

export function buildFamilyGraph(entries: readonly CodexEntry[]): FamilyGraph {
  const chars = entries.filter((e) => e.kind === 'character');
  const byId = new Map<string, CodexEntry>(chars.map((e) => [e.id, e]));
  const relationsById = resolveEntryRelations(chars);
  const edgeMaps = collectFamilyEdges(chars, byId);
  const { components, unlinked } = partitionComponents(chars, edgeMaps.adj);

  const issues: FamilyIssue[] = [];
  const clusters = components.map((comp) => layoutCluster(comp, byId, edgeMaps, issues));
  clusters.sort((a, b) => b.memberIds.length - a.memberIds.length || a.name.localeCompare(b.name));
  return { clusters, unlinked, issues, relationsById, byId };
}

export function lineageFocusIds(graph: FamilyGraph, focusId: string): Set<string> {
  const focus = new Set<string>([focusId]);
  for (const r of graph.relationsById.get(focusId) ?? []) focus.add(r.otherId);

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
