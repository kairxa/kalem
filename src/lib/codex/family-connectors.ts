import type { CodexEntry } from '../ipc';
import { pairKey, surnameOf, toRoman, type ClusterEdges, type PairEdge } from './family-graph';
import type {
  DirectKinConnector,
  GenerationBand,
  ParentChildBus,
  PositionedCard,
  SpouseBar,
} from './family-layout';

export interface LayoutMetrics {
  cardW: number;
  cardH: number;
  rowGap: number;
  clusterPadX: number;
  clusterPadY: number;
}

export function buildCardsAndBands(
  genCount: number,
  rowOrders: readonly string[][],
  posX: ReadonlyMap<string, number>,
  byId: ReadonlyMap<string, CodexEntry>,
  m: LayoutMetrics,
): { cards: PositionedCard[]; cardById: Map<string, PositionedCard>; bands: GenerationBand[] } {
  const cards: PositionedCard[] = [];
  const cardById = new Map<string, PositionedCard>();
  const bands: GenerationBand[] = [];
  for (let g = 0; g < genCount; g++) {
    const y = m.clusterPadY + g * (m.cardH + m.rowGap);
    bands.push({ gen: g, roman: toRoman(g), y, height: m.cardH });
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
        x: posX.get(id) ?? m.clusterPadX,
        y,
        w: m.cardW,
        h: m.cardH,
        subtitle,
      };
      cards.push(card);
      cardById.set(id, card);
    }
  }
  return { cards, cardById, bands };
}

export function buildSpouseBars(
  spouses: readonly PairEdge[],
  cardById: ReadonlyMap<string, PositionedCard>,
): SpouseBar[] {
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
  return spouseBars;
}

export function buildParentBuses(
  memberIds: readonly string[],
  parentsOf: ReadonlyMap<string, string[]>,
  cardById: ReadonlyMap<string, PositionedCard>,
  rowGap: number,
): ParentChildBus[] {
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
    const busY = Math.round(childTop - rowGap / 2 + offset);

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
  return parentBuses;
}

function shareParent(parentsOf: ReadonlyMap<string, string[]>, a: string, b: string): boolean {
  const pa = parentsOf.get(a) ?? [];
  const pb = parentsOf.get(b) ?? [];
  return pa.some((p) => pb.includes(p));
}

function areLineageSiblings(
  parentsOf: ReadonlyMap<string, string[]>,
  siblingPairSet: ReadonlySet<string>,
  a: string,
  b: string,
): boolean {
  return shareParent(parentsOf, a, b) || siblingPairSet.has(pairKey(a, b));
}

function areLineageCousins(
  parentsOf: ReadonlyMap<string, string[]>,
  siblingPairSet: ReadonlySet<string>,
  a: string,
  b: string,
): boolean {
  const pa = parentsOf.get(a) ?? [];
  const pb = parentsOf.get(b) ?? [];
  for (const x of pa) {
    for (const y of pb) {
      if (x !== y && areLineageSiblings(parentsOf, siblingPairSet, x, y)) return true;
    }
  }
  return false;
}

function pushCousinConnectors(
  cousins: readonly PairEdge[],
  parentsOf: ReadonlyMap<string, string[]>,
  siblingPairSet: ReadonlySet<string>,
  cardById: ReadonlyMap<string, PositionedCard>,
  cards: readonly PositionedCard[],
  out: DirectKinConnector[],
): void {
  for (const c of cousins) {
    if (areLineageCousins(parentsOf, siblingPairSet, c.a, c.b)) continue;
    const ca = cardById.get(c.a);
    const cb = cardById.get(c.b);
    if (!ca || !cb) continue;
    const [left, right] = ca.x <= cb.x ? [ca, cb] : [cb, ca];
    const adjacent = left.gen === right.gen && !cards.some((o) => o.gen === left.gen && o.x > left.x && o.x < right.x);
    if (adjacent) {
      const y = left.y + Math.round(left.h / 2);
      const x1 = left.x + left.w + 4;
      const x2 = right.x - 4;
      out.push({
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
      out.push({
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
}

function pushAuntUncleConnectors(
  edges: ClusterEdges,
  parentsOf: ReadonlyMap<string, string[]>,
  siblingPairSet: ReadonlySet<string>,
  cardById: ReadonlyMap<string, PositionedCard>,
  out: DirectKinConnector[],
): void {
  for (const au of edges.auntUncles) {
    const nParents = parentsOf.get(au.niblingId) ?? [];
    if (nParents.some((p) => areLineageSiblings(parentsOf, siblingPairSet, p, au.elderId))) continue;
    const ce = cardById.get(au.elderId);
    const cn = cardById.get(au.niblingId);
    if (!ce || !cn) continue;
    const x1 = Math.round(ce.x + ce.w / 2);
    const y1 = ce.y + ce.h;
    const x2 = Math.round(cn.x + cn.w / 2);
    const y2 = cn.y;
    const midY = y1 + Math.round((y2 - y1) * 0.38);
    out.push({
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
}

function pushSiblingConnectors(
  edges: ClusterEdges,
  parentsOf: ReadonlyMap<string, string[]>,
  cardById: ReadonlyMap<string, PositionedCard>,
  out: DirectKinConnector[],
): void {
  for (const s of edges.siblings) {
    if (shareParent(parentsOf, s.a, s.b)) continue;
    const ca = cardById.get(s.a);
    const cb = cardById.get(s.b);
    if (!ca || !cb) continue;
    const [left, right] = ca.x <= cb.x ? [ca, cb] : [cb, ca];
    const x1 = Math.round(left.x + left.w / 2);
    const y1 = left.y;
    const x2 = Math.round(right.x + right.w / 2);
    const y2 = right.y;
    const archY = Math.min(y1, y2) - 30;
    out.push({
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
}

function pushGrandparentConnectors(
  edges: ClusterEdges,
  parentsOf: ReadonlyMap<string, string[]>,
  cardById: ReadonlyMap<string, PositionedCard>,
  out: DirectKinConnector[],
): void {
  for (const gp of edges.grandparents) {
    const gParents = parentsOf.get(gp.grandchildId) ?? [];
    if (gParents.some((p) => (parentsOf.get(p) ?? []).includes(gp.grandparentId))) continue;
    const c1 = cardById.get(gp.grandparentId);
    const c2 = cardById.get(gp.grandchildId);
    if (!c1 || !c2) continue;
    const x1 = Math.round(c1.x + c1.w / 2);
    const y1 = c1.y + c1.h;
    const x2 = Math.round(c2.x + c2.w / 2);
    const y2 = c2.y;
    const midY = Math.round((y1 + y2) / 2);
    out.push({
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
}

export function buildDirectConnectors(
  edges: ClusterEdges,
  parentsOf: ReadonlyMap<string, string[]>,
  cardById: ReadonlyMap<string, PositionedCard>,
  cards: readonly PositionedCard[],
): DirectKinConnector[] {
  const siblingPairSet = new Set(edges.siblings.map((e) => pairKey(e.a, e.b)));
  const out: DirectKinConnector[] = [];
  pushCousinConnectors(edges.cousins, parentsOf, siblingPairSet, cardById, cards, out);
  pushAuntUncleConnectors(edges, parentsOf, siblingPairSet, cardById, out);
  pushSiblingConnectors(edges, parentsOf, cardById, out);
  pushGrandparentConnectors(edges, parentsOf, cardById, out);
  return out;
}

export function resolveClusterName(
  memberIds: readonly string[],
  byId: ReadonlyMap<string, CodexEntry>,
  cards: readonly PositionedCard[],
): string {
  const surnameCounts = new Map<string, number>();
  for (const id of memberIds) {
    const sn = surnameOf(byId.get(id)!);
    if (sn) surnameCounts.set(sn, (surnameCounts.get(sn) ?? 0) + 1);
  }
  const topSurnames = [...surnameCounts.entries()]
    .filter(([, count]) => count >= 2)
    .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));

  if (topSurnames.length >= 2 && topSurnames[1][1] >= Math.ceil(topSurnames[0][1] * 0.5)) {
    return `${topSurnames[0][0]} & ${topSurnames[1][0]}`;
  }
  if (topSurnames.length >= 1) return topSurnames[0][0];
  return cards[0]?.entry.title ?? 'Family';
}
