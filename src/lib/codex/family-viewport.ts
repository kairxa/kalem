import { t, type MessageKey } from '../i18n';
import type { CodexEntry, FamilyRelation } from '../ipc';
import {
  CARD_W,
  type DirectKinConnector,
  type FamilyCluster,
  type FamilyGraph,
  type PositionedCard,
} from './family-layout';

export interface FrameClusterResult {
  zoom: number;
  panX: number;
  panY: number;
}

type TreeMobileForm = 'phone' | 'phone-land' | 'tablet' | 'tablet-land';

export interface FrameClusterParams {
  cluster: FamilyCluster;
  graph: FamilyGraph;
  stageWidth: number;
  stageHeight: number;
  mobileActive: boolean;
  isPhone: boolean;
  mobileForm: TreeMobileForm;
  mode: 'canvas' | 'list';
  overviewAll: boolean;
  trayOpen: boolean;
  selectedId: string | null;
  focusSet: ReadonlySet<string> | null;
  fullOverview: boolean;
}

function snapZoom(raw: number): number {
  if (raw >= 0.96 && raw <= 1.04) return 1;
  return Math.round(raw * 20) / 20;
}

function resolveTargetCards(params: FrameClusterParams): PositionedCard[] {
  if (params.fullOverview || params.isPhone) return [];
  if (params.focusSet && params.focusSet.size > 0) {
    return params.cluster.cards.filter((c) => params.focusSet!.has(c.entry.id));
  }
  if (params.selectedId) {
    const relIds = new Set<string>([params.selectedId]);
    for (const r of params.graph.relationsById.get(params.selectedId) ?? []) relIds.add(r.otherId);
    return params.cluster.cards.filter((c) => relIds.has(c.entry.id));
  }
  return [];
}

function frameTargetCards(
  params: FrameClusterParams,
  targetCards: readonly PositionedCard[],
  fitH: number,
  padY: number,
): FrameClusterResult {
  const { cluster, graph, stageWidth, stageHeight, isPhone, mode, overviewAll, trayOpen, selectedId } = params;
  const railOpen =
    !isPhone && ((selectedId !== null && mode === 'canvas' && !overviewAll) || (trayOpen && graph.unlinked.length > 0));
  const tMinX = Math.min(...targetCards.map((c) => c.x));
  const tMaxX = Math.max(...targetCards.map((c) => c.x + c.w));
  const tbw = Math.max(CARD_W, tMaxX - tMinX);
  const leftPad = 24;
  const rightPad = railOpen ? 52 : 24;
  const availW = Math.max(160, stageWidth - leftPad - rightPad);
  const fitBox = Math.min(availW / tbw, fitH);
  const zoom = snapZoom(Math.max(0.7, Math.min(0.85, fitBox)));
  const renderedH = cluster.height * zoom;
  const boxW = tbw * zoom;
  return {
    zoom,
    panX: Math.round(leftPad + (availW - boxW) / 2 - tMinX * zoom),
    panY: renderedH < stageHeight ? Math.round((stageHeight - renderedH) / 2) : padY,
  };
}

function computeClusterPanX(cluster: FamilyCluster, stageWidth: number, padX: number, zoom: number): number {
  const renderedW = cluster.width * zoom;
  if (renderedW <= stageWidth - padX) return Math.round((stageWidth - renderedW) / 2);
  const topRow = cluster.cards.filter((c) => c.gen === 0);
  const focusCards = topRow.length > 0 ? topRow : cluster.cards.slice(0, 2);
  const targetMidX =
    (Math.min(...focusCards.map((c) => c.x)) + Math.max(...focusCards.map((c) => c.x + c.w))) / 2;
  const rawPanX = Math.round(stageWidth / 2 - targetMidX * zoom);
  const minPanX = Math.round(stageWidth - renderedW - padX);
  return Math.max(minPanX, Math.min(padX, rawPanX));
}

function computeClusterPanY(
  cluster: FamilyCluster,
  stageHeight: number,
  padY: number,
  padBottom: number,
  zoom: number,
  mobileForm: TreeMobileForm,
  isPhone: boolean,
  fullOverview: boolean,
): number {
  const renderedH = cluster.height * zoom;
  if (mobileForm === 'phone-land') {
    const minCardY = cluster.cards.length ? Math.min(...cluster.cards.map((c) => c.y)) : 0;
    const maxCardY = cluster.cards.length ? Math.max(...cluster.cards.map((c) => c.y + c.h)) : cluster.height;
    const contentH = (maxCardY - minCardY) * zoom;
    const availH = stageHeight - padY - padBottom;
    return contentH < availH
      ? Math.round(padY + (availH - contentH) / 2 - minCardY * zoom)
      : Math.round(padY - minCardY * zoom);
  }
  if (mobileForm === 'tablet' && !fullOverview) {
    return renderedH < stageHeight ? Math.round((stageHeight - renderedH) * 0.36) : padY;
  }
  if (isPhone && !fullOverview) return padY;
  return renderedH < stageHeight ? Math.round((stageHeight - renderedH) / 2) : padY;
}

export function computeFrameCluster(params: FrameClusterParams): FrameClusterResult | null {
  const { cluster, stageWidth, stageHeight, mobileActive, isPhone, mobileForm, fullOverview } = params;
  if (stageWidth < 40 || stageHeight < 40) return null;

  const isPhoneLand = mobileForm === 'phone-land';
  const padX = stageWidth < 600 ? 16 : 24;
  const padY = isPhoneLand ? 8 : stageWidth < 600 ? 24 : mobileActive ? 44 : 28;
  const padBottom = isPhoneLand ? 64 : padY;
  const fitW = (stageWidth - padX * 2) / Math.max(1, cluster.width);
  const fitH = (stageHeight - padY - padBottom) / Math.max(1, cluster.height);

  const targetCards = resolveTargetCards(params);
  if (targetCards.length > 0) {
    return frameTargetCards(params, targetCards, fitH, padY);
  }

  const rawFit = Math.min(fitW, fitH);
  const minZoom = fullOverview ? 0.28 : isPhoneLand ? 0.55 : 0.85;
  const clamped = Math.max(minZoom, Math.min(1.0, rawFit));
  const zoom = fullOverview
    ? Number(clamped.toFixed(2))
    : isPhoneLand
      ? Math.max(minZoom, Math.floor(clamped * 20) / 20)
      : snapZoom(clamped);

  return {
    zoom,
    panX: computeClusterPanX(cluster, stageWidth, padX, zoom),
    panY: computeClusterPanY(cluster, stageHeight, padY, padBottom, zoom, mobileForm, isPhone, fullOverview),
  };
}

export function computeCardVisiblePan(
  card: PositionedCard,
  stageWidth: number,
  stageHeight: number,
  zoom: number,
  panX: number,
  panY: number,
): { panX: number; panY: number } | null {
  if (stageWidth < 40 || stageHeight < 40) return null;
  let nextX = panX;
  let nextY = panY;
  const left = panX + card.x * zoom;
  const right = left + card.w * zoom;
  const top = panY + card.y * zoom;
  const bottom = top + card.h * zoom;
  const pad = 28;
  if (left < pad) nextX += Math.round(pad - left);
  else if (right > stageWidth - pad) nextX -= Math.round(right - (stageWidth - pad));
  if (top < pad + 36) nextY += Math.round(pad + 36 - top);
  else if (bottom > stageHeight - pad) nextY -= Math.round(bottom - (stageHeight - pad));
  return { panX: nextX, panY: nextY };
}

export function computeTreeStepZoom(
  prevZoom: number,
  delta: number,
  stageWidth: number,
  stageHeight: number,
  panX: number,
  panY: number,
): FrameClusterResult | null {
  const next = Math.max(0.34, Math.min(1.8, Number((prevZoom + delta).toFixed(2))));
  if (next === prevZoom) return null;
  const cx = stageWidth / 2;
  const cy = stageHeight / 2;
  const ratio = next / prevZoom;
  return {
    zoom: next,
    panX: Math.round(cx - (cx - panX) * ratio),
    panY: Math.round(cy - (cy - panY) * ratio),
  };
}

export function computeTreePinchTransform(
  pinch: { dist: number; midX: number; midY: number; zoom: number; panX: number; panY: number },
  dist: number,
  midX: number,
  midY: number,
): FrameClusterResult {
  const ratio = dist / pinch.dist;
  const nextZoom = Math.max(0.34, Math.min(1.8, Number((pinch.zoom * ratio).toFixed(2))));
  const applied = nextZoom / pinch.zoom;
  return {
    zoom: nextZoom,
    panX: Math.round(midX - (pinch.midX - pinch.panX) * applied),
    panY: Math.round(midY - (pinch.midY - pinch.panY) * applied),
  };
}

export function isSpouseBarVisible(
  bar: { aId: string; bId: string },
  activeCardById: ReadonlyMap<string, PositionedCard>,
  stageWidth: number,
  panX: number,
  zoom: number,
): boolean {
  if (stageWidth < 40) return true;
  const ca = activeCardById.get(bar.aId);
  const cb = activeCardById.get(bar.bId);
  if (!ca || !cb) return true;
  const vis = (c: PositionedCard) => {
    const l = panX + c.x * zoom;
    const r = l + c.w * zoom;
    const shown = Math.max(0, Math.min(r, stageWidth) - Math.max(l, 0));
    return shown >= c.w * zoom * 0.5;
  };
  return vis(ca) && vis(cb);
}

export function nextCardIndex(cards: readonly PositionedCard[], currentId: string, key: string): number {
  const idx = cards.findIndex((c) => c.entry.id === currentId);
  if (idx < 0) return -1;
  if (key === 'ArrowRight') return (idx + 1) % cards.length;
  if (key === 'ArrowLeft') return (idx - 1 + cards.length) % cards.length;
  const cur = cards[idx];
  if (key === 'ArrowDown') {
    const below = cards
      .filter((c) => c.gen > cur.gen)
      .sort((a, b) => a.gen - b.gen || Math.abs(a.x - cur.x) - Math.abs(b.x - cur.x));
    return below[0] ? cards.indexOf(below[0]) : -1;
  }
  if (key === 'ArrowUp') {
    const above = cards
      .filter((c) => c.gen < cur.gen)
      .sort((a, b) => b.gen - a.gen || Math.abs(a.x - cur.x) - Math.abs(b.x - cur.x));
    return above[0] ? cards.indexOf(above[0]) : -1;
  }
  return -1;
}

export function filterUnlinkedCharacters(unlinked: readonly CodexEntry[], query: string): CodexEntry[] {
  const q = query.trim().toLowerCase();
  if (!q) return [...unlinked];
  return unlinked.filter(
    (e) =>
      e.title.toLowerCase().includes(q) ||
      (e.summary?.toLowerCase().includes(q) ?? false) ||
      e.aliases.some((a) => a.text.toLowerCase().includes(q)),
  );
}

const DIRECT_LABEL_KEYS: Record<DirectKinConnector['labelKey'], MessageKey> = {
  cousin: 'familyTree.directCousin',
  aunt: 'familyTree.directAunt',
  uncle: 'familyTree.directUncle',
  aunt_uncle: 'familyTree.directAuntUncle',
  sibling: 'familyTree.directSibling',
  grandparent: 'familyTree.directGrandparent',
};

export function directKinLabel(conn: DirectKinConnector): string {
  return t(DIRECT_LABEL_KEYS[conn.labelKey]);
}

const ROLE_PRIORITY: readonly FamilyRelation[] = [
  'father',
  'mother',
  'parent',
  'aunt',
  'uncle',
  'grandparent',
  'child',
  'spouse',
  'cousin',
  'sibling',
  'nibling',
  'grandchild',
];

function shortName(full: string): string {
  const parts = full.trim().split(/\s+/).filter(Boolean);
  return parts[0] ?? full;
}

export function formatLineageCaption(
  relationsById: FamilyGraph['relationsById'],
  entryId: string,
  fallback: string,
): string {
  const rels = relationsById.get(entryId) ?? [];
  if (rels.length === 0) return fallback;
  for (const kind of ROLE_PRIORITY) {
    const matching = rels.filter((r) => r.relation === kind);
    if (matching.length === 0) continue;
    const names = matching.slice(0, 2).map((r) => shortName(r.otherTitle));
    const label = matching.length > 2 ? `${names.join(', ')}, …` : names.join(', ');
    const rawRole = t(`family.rel.${kind}` as MessageKey);
    const role = rawRole.charAt(0).toUpperCase() + rawRole.slice(1);
    return t('familyTree.roleOf', { role, names: label });
  }
  return fallback;
}

export function capFirst(s: string): string {
  return s ? s.charAt(0).toUpperCase() + s.slice(1) : s;
}
