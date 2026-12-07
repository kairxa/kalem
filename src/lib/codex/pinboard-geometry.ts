import { t, type MessageKey } from '../i18n';
import type { BoardEdge, BoardEdgeKind, BoardNode, CodexEntry } from '../ipc';
import { resolveBoardEntry, type LiveKinOverlayEdge } from '../stores/boards.svelte';

export const EDGE_KINDS: BoardEdgeKind[] = ['ally', 'secret', 'tension', 'custom'];

const LABEL_FONT_BASE = 11;
const LABEL_FONT_FLOOR = 12;
const LABEL_FONT_CAP = 18;

export interface EdgeGeom {
  d: string;
  x1: number;
  y1: number;
  cx: number | null;
  cy: number | null;
  cx2?: number;
  cy2?: number;
  x2: number;
  y2: number;
  span: number;
}

export interface EdgeLabelPlacement {
  id: string;
  text: string;
  x: number;
  y: number;
  w: number;
}

export interface BoardBounds {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}

export function edgeKindClass(kind?: BoardEdgeKind): string {
  switch (kind) {
    case 'ally':
      return 'ek-ally';
    case 'secret':
      return 'ek-secret';
    case 'tension':
      return 'ek-tension';
    default:
      return 'ek-custom';
  }
}

export function edgeKindLabel(kind?: BoardEdgeKind): string {
  const k = kind ?? 'custom';
  return t(`pinboard.kind.${k}` as MessageKey);
}

export function nodeLabel(node: BoardNode, entries: readonly CodexEntry[]): string {
  if (node.type === 'file') {
    const entry = resolveBoardEntry(node, entries);
    if (entry) return entry.title;
    return node.file?.split('/').pop()?.replace(/\.md$/i, '') ?? t('pinboard.missingEntry');
  }
  if (node.type === 'group') return node.label || t('pinboard.addGroup');
  if (node.type === 'text') return node.text?.split('\n')[0]?.slice(0, 48) || t('pinboard.addNote');
  return node.url ?? node.id;
}

export function nextBoardId(prefix: string, nodes: readonly BoardNode[], edges: readonly BoardEdge[]): string {
  const taken = new Set([...nodes.map((n) => n.id), ...edges.map((e) => e.id)]);
  let i = taken.size + 1;
  while (taken.has(`${prefix}${i}`)) i++;
  return `${prefix}${i}`;
}

export function computeLabelFont(mobileActive: boolean, zoom: number): number {
  if (!mobileActive && zoom >= 1) return LABEL_FONT_BASE;
  return Math.min(LABEL_FONT_CAP, Math.max(LABEL_FONT_FLOOR, Math.ceil(LABEL_FONT_FLOOR / Math.max(0.3, zoom))));
}

export function computeFocusNeighbors(
  focusNodeId: string | null,
  nodeById: ReadonlyMap<string, BoardNode>,
  localEdges: readonly BoardEdge[],
  liveKin: readonly LiveKinOverlayEdge[],
): Set<string> | null {
  if (!focusNodeId || !nodeById.has(focusNodeId)) return null;
  const set = new Set<string>([focusNodeId]);
  for (const e of localEdges) {
    if (e.fromNode === focusNodeId) set.add(e.toNode);
    if (e.toNode === focusNodeId) set.add(e.fromNode);
  }
  for (const k of liveKin) {
    if (k.fromNodeId === focusNodeId) set.add(k.toNodeId);
    if (k.toNodeId === focusNodeId) set.add(k.fromNodeId);
  }
  return set;
}

export function computeBoardBounds(nodes: readonly BoardNode[]): BoardBounds {
  if (nodes.length === 0) return { minX: 0, minY: 0, maxX: 960, maxY: 600 };
  return {
    minX: Math.min(...nodes.map((n) => n.x)),
    minY: Math.min(...nodes.map((n) => n.y)),
    maxX: Math.max(...nodes.map((n) => n.x + n.width)),
    maxY: Math.max(...nodes.map((n) => n.y + n.height)),
  };
}

export function computeWorldBounds(nodes: readonly BoardNode[]): { width: number; height: number } {
  if (nodes.length === 0) return { width: 1200, height: 760 };
  const maxX = Math.max(...nodes.map((n) => n.x + n.width), 960) + 140;
  const maxY = Math.max(...nodes.map((n) => n.y + n.height), 600) + 140;
  return { width: maxX, height: maxY };
}

function centerOf(n: BoardNode): { x: number; y: number } {
  return { x: Math.round(n.x + n.width / 2), y: Math.round(n.y + n.height / 2) };
}

function pointOnGeom(g: EdgeGeom, s: number): { x: number; y: number } {
  const u = 1 - s;
  if (g.cx !== null && g.cy !== null && g.cx2 !== undefined && g.cy2 !== undefined) {
    return {
      x: Math.round(u * u * u * g.x1 + 3 * u * u * s * g.cx + 3 * u * s * s * g.cx2 + s * s * s * g.x2),
      y: Math.round(u * u * u * g.y1 + 3 * u * u * s * g.cy + 3 * u * s * s * g.cy2 + s * s * s * g.y2),
    };
  }
  if (g.cx !== null && g.cy !== null) {
    return {
      x: Math.round(u * u * g.x1 + 2 * u * s * g.cx + s * s * g.x2),
      y: Math.round(u * u * g.y1 + 2 * u * s * g.cy + s * s * g.y2),
    };
  }
  return {
    x: Math.round(g.x1 + (g.x2 - g.x1) * s),
    y: Math.round(g.y1 + (g.y2 - g.y1) * s),
  };
}

function segmentHitsNode(x1: number, y1: number, x2: number, y2: number, o: BoardNode): boolean {
  const pad = 8;
  const left = o.x - pad;
  const right = o.x + o.width + pad;
  const top = o.y - pad;
  const bottom = o.y + o.height + pad;
  for (let i = 1; i <= 11; i++) {
    const s = i / 12;
    const px = x1 + (x2 - x1) * s;
    const py = y1 + (y2 - y1) * s;
    if (px >= left && px <= right && py >= top && py <= bottom) return true;
  }
  return false;
}

function straightEndpoints(
  a: BoardNode,
  b: BoardNode,
  ca: { x: number; y: number },
  cb: { x: number; y: number },
): { x1: number; y1: number; x2: number; y2: number } {
  const dx = cb.x - ca.x;
  const dy = cb.y - ca.y;
  if (Math.abs(dx) >= Math.abs(dy)) {
    return dx >= 0
      ? { x1: a.x + a.width, y1: ca.y, x2: b.x, y2: cb.y }
      : { x1: a.x, y1: ca.y, x2: b.x + b.width, y2: cb.y };
  }
  return dy >= 0
    ? { x1: ca.x, y1: a.y + a.height, x2: cb.x, y2: b.y }
    : { x1: ca.x, y1: a.y, x2: cb.x, y2: b.y + b.height };
}

function findEnclosingGroup(pt: { x: number; y: number }, groupNodes: readonly BoardNode[]): BoardNode | undefined {
  return groupNodes.find((g) => pt.x >= g.x && pt.x <= g.x + g.width && pt.y >= g.y && pt.y <= g.y + g.height);
}

function clearGroupAnchorX(card: BoardNode, center: { x: number; y: number }, grp?: BoardNode): number {
  if (!grp) return center.x;
  const labelRight = grp.x + 14 + Math.min(grp.width - 28, Math.round((grp.label?.length ?? 8) * 7.8 + 18));
  if (center.x < labelRight + 10) {
    return Math.min(card.x + card.width - 14, Math.max(center.x, labelRight + 12));
  }
  return center.x;
}

function archHorizontalEdge(
  a: BoardNode,
  b: BoardNode,
  ca: { x: number; y: number },
  cb: { x: number; y: number },
  obsTop: number,
  groupNodes: readonly BoardNode[],
): EdgeGeom {
  const enclosingA = findEnclosingGroup(ca, groupNodes);
  const enclosingB = findEnclosingGroup(cb, groupNodes);
  const sx1 = clearGroupAnchorX(a, ca, enclosingA);
  const sy1 = a.y;
  const sx2 = clearGroupAnchorX(b, cb, enclosingB);
  const sy2 = b.y;
  const clearTop = Math.min(
    a.y,
    b.y,
    obsTop,
    ...(enclosingA ? [enclosingA.y] : []),
    ...(enclosingB ? [enclosingB.y] : []),
  );
  const archY = clearTop - 44;
  return {
    d: `M ${sx1} ${sy1} C ${sx1} ${archY} ${sx2} ${archY} ${sx2} ${sy2}`,
    x1: sx1,
    y1: sy1,
    cx: sx1,
    cy: archY,
    cx2: sx2,
    cy2: archY,
    x2: sx2,
    y2: sy2,
    span: Math.hypot(sx2 - sx1, sy2 - sy1),
  };
}

function routeAroundObstacles(
  a: BoardNode,
  b: BoardNode,
  ca: { x: number; y: number },
  cb: { x: number; y: number },
  end: { x1: number; y1: number; x2: number; y2: number },
  obstacles: readonly BoardNode[],
  groupNodes: readonly BoardNode[],
  span: number,
): EdgeGeom {
  const dx = cb.x - ca.x;
  const dy = cb.y - ca.y;
  const obsTop = Math.min(...obstacles.map((o) => o.y));
  const obsBot = Math.max(...obstacles.map((o) => o.y + o.height));

  if (Math.abs(dx) >= Math.abs(dy) * 0.55) {
    if (Math.abs(dy) < 56) {
      return archHorizontalEdge(a, b, ca, cb, obsTop, groupNodes);
    }
    const goingDown = dy > 0;
    const sx1 = dx >= 0 ? a.x + a.width - 14 : a.x + 14;
    const sy1 = goingDown ? a.y + a.height : a.y;
    const sx2 = dx >= 0 ? b.x : b.x + b.width;
    const sy2 = cb.y;
    const cx = Math.round(sx1 + (sx2 - sx1) * 0.42);
    const cy = goingDown
      ? Math.max(obsBot + 34, Math.round((sy1 + sy2) / 2) + 26)
      : Math.min(obsTop - 34, Math.round((sy1 + sy2) / 2) - 26);
    return {
      d: `M ${sx1} ${sy1} Q ${cx} ${cy} ${sx2} ${sy2}`,
      x1: sx1,
      y1: sy1,
      cx,
      cy,
      x2: sx2,
      y2: sy2,
      span: Math.hypot(sx2 - sx1, sy2 - sy1),
    };
  }

  const obsRight = Math.max(...obstacles.map((o) => o.x + o.width));
  const cx = obsRight + 44;
  const cy = Math.round((end.y1 + end.y2) / 2);
  return {
    d: `M ${end.x1} ${end.y1} Q ${cx} ${cy} ${end.x2} ${end.y2}`,
    x1: end.x1,
    y1: end.y1,
    cx,
    cy,
    x2: end.x2,
    y2: end.y2,
    span,
  };
}

function edgePath(
  a: BoardNode,
  b: BoardNode,
  foregroundNodes: readonly BoardNode[],
  groupNodes: readonly BoardNode[],
): EdgeGeom {
  const ca = centerOf(a);
  const cb = centerOf(b);
  const end = straightEndpoints(a, b, ca, cb);
  const obstacles = foregroundNodes.filter(
    (o) => o.id !== a.id && o.id !== b.id && segmentHitsNode(end.x1, end.y1, end.x2, end.y2, o),
  );
  const span = Math.hypot(end.x2 - end.x1, end.y2 - end.y1);
  if (obstacles.length > 0) {
    return routeAroundObstacles(a, b, ca, cb, end, obstacles, groupNodes, span);
  }
  return {
    d: `M ${end.x1} ${end.y1} L ${end.x2} ${end.y2}`,
    x1: end.x1,
    y1: end.y1,
    cx: null,
    cy: null,
    x2: end.x2,
    y2: end.y2,
    span,
  };
}

export function computeEdgeGeoms(
  localEdges: readonly BoardEdge[],
  liveKin: readonly LiveKinOverlayEdge[],
  nodeById: ReadonlyMap<string, BoardNode>,
  foregroundNodes: readonly BoardNode[],
  groupNodes: readonly BoardNode[],
): Map<string, EdgeGeom> {
  const map = new Map<string, EdgeGeom>();
  for (const edge of localEdges) {
    const a = nodeById.get(edge.fromNode);
    const b = nodeById.get(edge.toNode);
    if (a && b) map.set(`e:${edge.id}`, edgePath(a, b, foregroundNodes, groupNodes));
  }
  for (const k of liveKin) {
    const a = nodeById.get(k.fromNodeId);
    const b = nodeById.get(k.toNodeId);
    if (a && b) map.set(`k:${k.id}`, edgePath(a, b, foregroundNodes, groupNodes));
  }
  return map;
}

const LABEL_CANDIDATES = [0.5, 0.36, 0.64, 0.28, 0.72, 0.43, 0.57, 0.22, 0.78];

export interface LabelLayoutParams {
  showEdgeLabels: boolean;
  focusNodeId: string | null;
  localEdges: readonly BoardEdge[];
  liveKin: readonly LiveKinOverlayEdge[];
  edgeGeoms: ReadonlyMap<string, EdgeGeom>;
  foregroundNodes: readonly BoardNode[];
  labelFont: number;
  labelPillH: number;
  stageWidth: number;
  panX: number;
  zoom: number;
}

function scoreLabelCandidate(
  pt: { x: number; y: number },
  s: number,
  w: number,
  placed: readonly EdgeLabelPlacement[],
  params: LabelLayoutParams,
): number {
  let score = Math.abs(s - 0.5) * 4;
  if (params.stageWidth >= 40) {
    const sx = params.panX + pt.x * params.zoom;
    const shw = (w / 2) * params.zoom;
    if (sx - shw < 10 || sx + shw > params.stageWidth - 10) score += 1000;
  }
  const hw = w / 2 + 2;
  const hh = params.labelPillH / 2;
  if (
    params.foregroundNodes.some(
      (o) => pt.x + hw > o.x && pt.x - hw < o.x + o.width && pt.y + hh > o.y && pt.y - hh < o.y + o.height,
    )
  ) {
    score += 100;
  }
  for (const p of placed) {
    if (Math.abs(p.x - pt.x) < (p.w + w) / 2 + 6 && Math.abs(p.y - pt.y) < params.labelPillH + 2) {
      score += 40;
    }
  }
  return score;
}

function placeOnCurve(
  id: string,
  text: string,
  w: number,
  geom: EdgeGeom,
  placed: EdgeLabelPlacement[],
  params: LabelLayoutParams,
): void {
  let best = pointOnGeom(geom, 0.5);
  let bestScore = Number.POSITIVE_INFINITY;
  for (const s of LABEL_CANDIDATES) {
    const pt = pointOnGeom(geom, s);
    const score = scoreLabelCandidate(pt, s, w, placed, params);
    if (score < bestScore) {
      bestScore = score;
      best = pt;
      if (score < 1) break;
    }
  }
  if (bestScore >= 1000) return;
  placed.push({ id, text, x: best.x, y: best.y, w });
}

function isEdgeDimmed(focusNodeId: string | null, a: string, b: string): boolean {
  return focusNodeId !== null && a !== focusNodeId && b !== focusNodeId;
}

export function computeLabelPlacements(params: LabelLayoutParams): EdgeLabelPlacement[] {
  const showAll = params.showEdgeLabels;
  const secretOnly = !showAll && params.localEdges.length <= 14;
  if (!showAll && !secretOnly) return [];

  const placed: EdgeLabelPlacement[] = [];
  const fs = params.labelFont;
  const charW = fs * 0.51;

  for (const edge of params.localEdges) {
    if (isEdgeDimmed(params.focusNodeId, edge.fromNode, edge.toNode)) continue;
    if (secretOnly && edge.kalemKind !== 'secret') continue;
    const geom = params.edgeGeoms.get(`e:${edge.id}`);
    if (!geom) continue;
    const rawText = edge.label || edgeKindLabel(edge.kalemKind);
    const maxChars =
      params.focusNodeId !== null ? 28 : Math.max(12, Math.min(26, Math.floor((geom.span + 20) / charW)));
    const short = rawText.length > maxChars ? `${rawText.slice(0, maxChars - 1)}…` : rawText;
    const w = Math.max(fs * 4.5, Math.min(fs * 17.5, Math.round(short.length * charW + fs * 1.25)));
    placeOnCurve(`e:${edge.id}`, short, w, geom, placed, params);
  }

  if (showAll) {
    for (const k of params.liveKin) {
      if (isEdgeDimmed(params.focusNodeId, k.fromNodeId, k.toNodeId)) continue;
      const geom = params.edgeGeoms.get(`k:${k.id}`);
      if (!geom || geom.span < 56) continue;
      const kinText = t('pinboard.kind.kin');
      const kinW = Math.max(fs * 2.7, Math.round(kinText.length * charW + fs * 1.1));
      placeOnCurve(`k:${k.id}`, kinText, kinW, geom, placed, params);
    }
  }

  return placed;
}
