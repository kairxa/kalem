import type { BoardEdge, BoardNode, CodexEntry } from '../ipc';
import { computeBoardBounds, nextBoardId } from './pinboard-geometry';

export interface FrameBoardResult {
  zoom: number;
  panX: number;
  panY: number;
}

export interface FrameBoardParams {
  stageWidth: number;
  stageHeight: number;
  localNodes: readonly BoardNode[];
  nodeById: ReadonlyMap<string, BoardNode>;
  selectedNodeId: string | null;
  focusNeighbors: ReadonlySet<string> | null;
  mobileActive: boolean;
  isPhone: boolean;
  fullOverview: boolean;
}

function snapZoom(raw: number): number {
  if (raw >= 0.96 && raw <= 1.04) return 1;
  return Math.round(raw * 20) / 20;
}

function resolveMinZoom(fullOverview: boolean, mobileActive: boolean, hasFocusCluster: boolean): number {
  if (fullOverview) return 0.3;
  if (mobileActive || hasFocusCluster) return 0.8;
  return 0.85;
}

export function computeFrameBoard(params: FrameBoardParams): FrameBoardResult | null {
  const { stageWidth, stageHeight, localNodes, nodeById, selectedNodeId, focusNeighbors, mobileActive, isPhone, fullOverview } =
    params;
  if (localNodes.length === 0) return { zoom: 1, panX: 24, panY: 24 };
  if (stageWidth < 40 || stageHeight < 40) return null;

  const all = computeBoardBounds(localNodes);
  const bw = Math.max(240, all.maxX - all.minX);
  const bh = Math.max(180, all.maxY - all.minY);
  const padX = stageWidth < 600 ? 16 : 28;
  const padY = stageWidth < 600 ? 28 : 44;

  const focusNodes =
    !fullOverview && focusNeighbors
      ? localNodes.filter((n) => n.type !== 'group' && focusNeighbors.has(n.id))
      : [];
  const hasFocus = focusNodes.length >= 2;
  const target = computeBoardBounds(hasFocus ? focusNodes : localNodes);
  const tbw = Math.max(240, target.maxX - target.minX);
  const tbh = Math.max(180, target.maxY - target.minY);

  const raw = Math.min((stageWidth - padX * 2) / tbw, (stageHeight - padY * 2) / tbh);
  const minZoom = resolveMinZoom(fullOverview, mobileActive, hasFocus);
  const clamped = Math.max(minZoom, Math.min(1.0, raw));
  const zoom = fullOverview ? Number(clamped.toFixed(2)) : snapZoom(clamped);

  const renderedW = bw * zoom;
  const renderedH = bh * zoom;
  const targetW = tbw * zoom;

  let panX: number;
  if (hasFocus && targetW <= stageWidth - padX) {
    panX = Math.round((stageWidth - targetW) / 2 - target.minX * zoom);
  } else if (renderedW <= stageWidth - padX) {
    panX = Math.round((stageWidth - renderedW) / 2 - all.minX * zoom);
  } else if (selectedNodeId && nodeById.has(selectedNodeId)) {
    const sel = nodeById.get(selectedNodeId)!;
    const rawPanX = Math.round(stageWidth / 2 - (sel.x + sel.width / 2) * zoom);
    const minPanX = Math.round(stageWidth - padX - all.maxX * zoom);
    const maxPanX = Math.round(padX - all.minX * zoom);
    panX = Math.max(minPanX, Math.min(maxPanX, rawPanX));
  } else {
    panX = Math.round(padX - all.minX * zoom);
  }

  let panY: number;
  if (isPhone && !fullOverview) {
    panY = Math.round(padY - all.minY * zoom);
  } else if (renderedH <= stageHeight - padY) {
    panY = Math.round((stageHeight - renderedH) / 2 - all.minY * zoom);
  } else {
    panY = Math.round(padY - all.minY * zoom);
  }

  return { zoom, panX, panY };
}

export function filterUnpinnedEntries(
  entries: readonly CodexEntry[],
  pinnedIds: ReadonlySet<string>,
  query: string,
): CodexEntry[] {
  const q = query.trim().toLowerCase();
  return entries.filter((e) => {
    if (pinnedIds.has(e.id)) return false;
    if (!q) return true;
    return (
      e.title.toLowerCase().includes(q) ||
      (e.summary?.toLowerCase().includes(q) ?? false) ||
      e.aliases.some((a) => a.text.toLowerCase().includes(q))
    );
  });
}

export function computeStepZoom(
  prevZoom: number,
  delta: number,
  stageWidth: number,
  stageHeight: number,
  panX: number,
  panY: number,
): FrameBoardResult | null {
  const next = Math.max(0.3, Math.min(1.8, Number((prevZoom + delta).toFixed(2))));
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

export function computePinchTransform(
  pinch: { dist: number; midX: number; midY: number; zoom: number; panX: number; panY: number },
  dist: number,
  midX: number,
  midY: number,
): FrameBoardResult {
  const ratio = dist / pinch.dist;
  const nextZoom = Math.max(0.3, Math.min(1.8, Number((pinch.zoom * ratio).toFixed(2))));
  const applied = nextZoom / pinch.zoom;
  return {
    zoom: nextZoom,
    panX: Math.round(midX - (pinch.midX - pinch.panX) * applied),
    panY: Math.round(midY - (pinch.midY - pinch.panY) * applied),
  };
}

export function createPinnedFileNode(
  entry: CodexEntry,
  nodes: readonly BoardNode[],
  edges: readonly BoardEdge[],
): BoardNode {
  const idx = nodes.filter((n) => n.type !== 'group').length;
  return {
    id: nextBoardId('n', nodes, edges),
    type: 'file',
    x: 60 + (idx % 4) * 204,
    y: 60 + Math.floor(idx / 4) * 212,
    width: 164,
    height: 176,
    file: entry.path,
    kalemId: entry.id,
  };
}

export function createTextOrGroupNode(
  kind: 'text' | 'group',
  clean: string,
  nodes: readonly BoardNode[],
  edges: readonly BoardEdge[],
): BoardNode {
  const idx = nodes.length;
  if (kind === 'group') {
    return {
      id: nextBoardId('g', nodes, edges),
      type: 'group',
      x: 40 + (idx % 3) * 140,
      y: 40 + Math.floor(idx / 3) * 100,
      width: 380,
      height: 248,
      label: clean,
    };
  }
  return {
    id: nextBoardId('t', nodes, edges),
    type: 'text',
    x: 80 + (idx % 4) * 210,
    y: 80 + Math.floor(idx / 4) * 130,
    width: 204,
    height: 112,
    text: clean,
  };
}
