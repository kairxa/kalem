<script lang="ts">
  import { tick } from 'svelte';
  import { portraitMonogram, portraitPosition, portraitSrc } from '../../codex/portrait';
  import { t, type MessageKey } from '../../i18n';
  import type { BoardEdge, BoardEdgeKind, BoardNode, CodexEntry } from '../../ipc';
  import { mobile } from '../../mobile/hooks.svelte';
  import { reducedMotion } from '../../actions/motion';
  import { assets } from '../../stores/assets.svelte';
  import { boards, computeLiveKinEdges, resolveBoardEntry } from '../../stores/boards.svelte';
  import { codex, inkOf } from '../../stores/codex.svelte';
  import { project } from '../../stores/project.svelte';
  import { formatNumber } from '../../stores/stats.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';
  import Select from '../ui/Select.svelte';
  import { focusDialog, sheetKeys, viewModal } from '../ui/sheet';
  import CodexPortrait from './CodexPortrait.svelte';
  import { openEntry } from './open';

  const uid = $props.id();

  const EDGE_KINDS: BoardEdgeKind[] = ['ally', 'secret', 'tension', 'custom'];

  let mode = $state<'canvas' | 'list'>('canvas');
  let showKin = $state(true);
  let trayOpen = $state(false);
  let moreMenuOpen = $state(false);
  let unpinnedQuery = $state('');

  let localNodes = $state.raw<BoardNode[]>([]);
  let localEdges = $state.raw<BoardEdge[]>([]);

  let selectedNodeId = $state<string | null>(null);
  let focusNodeId = $state<string | null>(null);
  let connectingFromId = $state<string | null>(null);

  let stageEl = $state<HTMLDivElement>();
  let stageWidth = $state(0);
  let zoom = $state(1);
  let panX = $state(24);
  let panY = $state(24);
  let fitOverview = $state(false);
  let panning = $state(false);
  let panOrigin = { x: 0, y: 0, panX: 0, panY: 0, pointerId: -1, pending: false };
  let suppressClick = false;
  const activePointers = new Map<number, { x: number; y: number }>();
  let pinchState: { dist: number; midX: number; midY: number; zoom: number; panX: number; panY: number } | null = null;
  let lastFramedKey = '';

  let draggingNodeId = $state<string | null>(null);
  let nodeDrag = { startX: 0, startY: 0, origX: 0, origY: 0, moved: false };

  let boardModal = $state<'create' | 'rename' | null>(null);
  let boardNameInput = $state('');
  let edgeModal = $state<{ fromId: string; toId: string } | null>(null);
  let edgeKindInput = $state<BoardEdgeKind>('ally');
  let edgeLabelInput = $state('');
  let textModal = $state<{ kind: 'text' | 'group'; nodeId: string | null } | null>(null);
  let textValueInput = $state('');

  const isTouchForm = $derived(mobile.active);

  $effect(() => {
    const cur = boards.current;
    if (!cur) {
      localNodes = [];
      localEdges = [];
      selectedNodeId = null;
      focusNodeId = null;
      connectingFromId = null;
      lastFramedKey = '';
      return;
    }
    localNodes = cur.nodes.map((n) => ({ ...n }));
    localEdges = cur.edges.map((e) => ({ ...e }));
    if (selectedNodeId && !cur.nodes.some((n) => n.id === selectedNodeId)) selectedNodeId = null;
    if (focusNodeId && !cur.nodes.some((n) => n.id === focusNodeId)) focusNodeId = null;
  });

  $effect(() => {
    const cur = boards.current;
    const inCanvas = mode === 'canvas';
    if (!cur || !inCanvas || !stageEl) return;
    const key = `${cur.info.id}:${cur.nodes.length > 0 ? 'has' : 'empty'}`;
    if (key === lastFramedKey) return;
    lastFramedKey = key;
    const id = requestAnimationFrame(() => frameBoard());
    return () => cancelAnimationFrame(id);
  });

  $effect(() => {
    const pid = project.info?.id ?? null;
    boards.reset();
    if (pid) void boards.loadList();
  });

  $effect(() => {
    const el = stageEl;
    if (!el) return;
    stageWidth = el.clientWidth;
    const ro = new ResizeObserver(() => {
      stageWidth = el.clientWidth;
      if (mode === 'canvas' && boards.current && localNodes.length > 0) frameBoard(fitOverview);
    });
    ro.observe(el);
    return () => ro.disconnect();
  });

  const liveKin = $derived(showKin ? computeLiveKinEdges(localNodes, codex.entries) : []);

  const nodeById = $derived(new Map(localNodes.map((n) => [n.id, n])));

  const groupNodes = $derived(localNodes.filter((n) => n.type === 'group'));
  const foregroundNodes = $derived(localNodes.filter((n) => n.type !== 'group'));

  const pinnedEntryIds = $derived.by(() => {
    const set = new Set<string>();
    for (const n of localNodes) {
      const e = resolveBoardEntry(n, codex.entries);
      if (e) set.add(e.id);
    }
    return set;
  });

  const unpinnedEntries = $derived.by(() => {
    const q = unpinnedQuery.trim().toLowerCase();
    return codex.entries.filter((e) => {
      if (pinnedEntryIds.has(e.id)) return false;
      if (!q) return true;
      return (
        e.title.toLowerCase().includes(q) ||
        (e.summary?.toLowerCase().includes(q) ?? false) ||
        e.aliases.some((a) => a.text.toLowerCase().includes(q))
      );
    });
  });

  const selectedNode = $derived<BoardNode | null>(
    selectedNodeId ? (nodeById.get(selectedNodeId) ?? null) : null,
  );

  const selectedEntry = $derived<CodexEntry | null>(
    selectedNode ? resolveBoardEntry(selectedNode, codex.entries) : null,
  );

  const focusNeighbors = $derived.by(() => {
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
  });

  const showEdgeLabels = $derived(
    focusNodeId !== null || (zoom >= 0.68 && localEdges.length + liveKin.length <= 16),
  );

  interface EdgeGeom {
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

  interface EdgeLabelPlacement {
    id: string;
    text: string;
    x: number;
    y: number;
    w: number;
  }

  function pointOnGeom(g: EdgeGeom, t: number): { x: number; y: number } {
    const u = 1 - t;
    if (g.cx !== null && g.cy !== null && g.cx2 !== undefined && g.cy2 !== undefined) {
      return {
        x: Math.round(
          u * u * u * g.x1 + 3 * u * u * t * g.cx + 3 * u * t * t * g.cx2 + t * t * t * g.x2,
        ),
        y: Math.round(
          u * u * u * g.y1 + 3 * u * u * t * g.cy + 3 * u * t * t * g.cy2 + t * t * t * g.y2,
        ),
      };
    }
    if (g.cx !== null && g.cy !== null) {
      return {
        x: Math.round(u * u * g.x1 + 2 * u * t * g.cx + t * t * g.x2),
        y: Math.round(u * u * g.y1 + 2 * u * t * g.cy + t * t * g.y2),
      };
    }
    return {
      x: Math.round(g.x1 + (g.x2 - g.x1) * t),
      y: Math.round(g.y1 + (g.y2 - g.y1) * t),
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

  const LABEL_FONT_BASE = 11;
  const LABEL_FONT_FLOOR = 12;
  const LABEL_FONT_CAP = 18;

  const labelFont = $derived(
    mobile.active || zoom < 1
      ? Math.min(LABEL_FONT_CAP, Math.max(LABEL_FONT_FLOOR, Math.ceil(LABEL_FONT_FLOOR / Math.max(0.3, zoom))))
      : LABEL_FONT_BASE,
  );
  const labelPillH = $derived(labelFont * 2);

  function pillHitsNode(x: number, y: number, w: number): boolean {
    const hw = w / 2 + 2;
    const hh = labelPillH / 2;
    return foregroundNodes.some(
      (o) => x + hw > o.x && x - hw < o.x + o.width && y + hh > o.y && y - hh < o.y + o.height,
    );
  }

  const boardBounds = $derived.by(() => {
    if (localNodes.length === 0) return { minX: 0, minY: 0, maxX: 960, maxY: 600 };
    return {
      minX: Math.min(...localNodes.map((n) => n.x)),
      minY: Math.min(...localNodes.map((n) => n.y)),
      maxX: Math.max(...localNodes.map((n) => n.x + n.width)),
      maxY: Math.max(...localNodes.map((n) => n.y + n.height)),
    };
  });

  const overflowLeft = $derived(
    stageWidth > 40 && localNodes.length > 0 && panX + boardBounds.minX * zoom < -10,
  );
  const overflowRight = $derived(
    stageWidth > 40 && localNodes.length > 0 && panX + boardBounds.maxX * zoom > stageWidth + 10,
  );

  const edgeGeoms = $derived.by(() => {
    const map = new Map<string, EdgeGeom>();
    for (const edge of localEdges) {
      const a = nodeById.get(edge.fromNode);
      const b = nodeById.get(edge.toNode);
      if (a && b) map.set(`e:${edge.id}`, edgePath(a, b));
    }
    for (const k of liveKin) {
      const a = nodeById.get(k.fromNodeId);
      const b = nodeById.get(k.toNodeId);
      if (a && b) map.set(`k:${k.id}`, edgePath(a, b));
    }
    return map;
  });

  const labelPlacements = $derived.by((): EdgeLabelPlacement[] => {
    const showAll = showEdgeLabels;
    const secretOnly = !showAll && localEdges.length <= 14;
    if (!showAll && !secretOnly) return [];
    const placed: EdgeLabelPlacement[] = [];
    const fs = labelFont;
    const charW = fs * 0.51;
    const candidates = [0.5, 0.36, 0.64, 0.28, 0.72, 0.43, 0.57, 0.22, 0.78];

    const placeOnCurve = (
      id: string,
      text: string,
      w: number,
      geom: EdgeGeom,
    ) => {
      let best = pointOnGeom(geom, 0.5);
      let bestScore = Number.POSITIVE_INFINITY;
      for (const s of candidates) {
        const pt = pointOnGeom(geom, s);
        let score = Math.abs(s - 0.5) * 4;
        if (stageWidth >= 40) {
          const sx = panX + pt.x * zoom;
          const shw = (w / 2) * zoom;
          if (sx - shw < 10 || sx + shw > stageWidth - 10) score += 1000;
        }
        if (pillHitsNode(pt.x, pt.y, w)) score += 100;
        for (const p of placed) {
          if (Math.abs(p.x - pt.x) < (p.w + w) / 2 + 6 && Math.abs(p.y - pt.y) < labelPillH + 2) {
            score += 40;
          }
        }
        if (score < bestScore) {
          bestScore = score;
          best = pt;
          if (score < 1) break;
        }
      }
      if (bestScore >= 1000) return;
      placed.push({ id, text, x: best.x, y: best.y, w });
    };

    for (const edge of localEdges) {
      if (edgeDimmed(edge.fromNode, edge.toNode)) continue;
      if (secretOnly && edge.kalemKind !== 'secret') continue;
      const geom = edgeGeoms.get(`e:${edge.id}`);
      if (!geom) continue;
      const rawText = edge.label || edgeKindLabel(edge.kalemKind);
      const maxChars = focusNodeId !== null ? 28 : Math.max(12, Math.min(26, Math.floor((geom.span + 20) / charW)));
      const short = rawText.length > maxChars ? `${rawText.slice(0, maxChars - 1)}…` : rawText;
      const w = Math.max(fs * 4.5, Math.min(fs * 17.5, Math.round(short.length * charW + fs * 1.25)));
      placeOnCurve(`e:${edge.id}`, short, w, geom);
    }

    if (showAll) {
      for (const k of liveKin) {
        if (edgeDimmed(k.fromNodeId, k.toNodeId)) continue;
        const geom = edgeGeoms.get(`k:${k.id}`);
        if (!geom || geom.span < 56) continue;
        const kinText = t('pinboard.kind.kin');
        const kinW = Math.max(fs * 2.7, Math.round(kinText.length * charW + fs * 1.1));
        placeOnCurve(`k:${k.id}`, kinText, kinW, geom);
      }
    }

    return placed;
  });

  const worldBounds = $derived.by(() => {
    if (localNodes.length === 0) return { width: 1200, height: 760 };
    const maxX = Math.max(...localNodes.map((n) => n.x + n.width), 960) + 140;
    const maxY = Math.max(...localNodes.map((n) => n.y + n.height), 600) + 140;
    return { width: maxX, height: maxY };
  });

  function nodeLabel(node: BoardNode): string {
    if (node.type === 'file') {
      const entry = resolveBoardEntry(node, codex.entries);
      if (entry) return entry.title;
      return node.file?.split('/').pop()?.replace(/\.md$/i, '') ?? t('pinboard.missingEntry');
    }
    if (node.type === 'group') return node.label || t('pinboard.addGroup');
    if (node.type === 'text') return node.text?.split('\n')[0]?.slice(0, 48) || t('pinboard.addNote');
    return node.url ?? node.id;
  }

  function nextId(prefix: string): string {
    const taken = new Set([...localNodes.map((n) => n.id), ...localEdges.map((e) => e.id)]);
    let i = taken.size + 1;
    while (taken.has(`${prefix}${i}`)) i++;
    return `${prefix}${i}`;
  }

  function centerOf(n: BoardNode): { x: number; y: number } {
    return { x: Math.round(n.x + n.width / 2), y: Math.round(n.y + n.height / 2) };
  }

  function edgePath(a: BoardNode, b: BoardNode): EdgeGeom {
    const ca = centerOf(a);
    const cb = centerOf(b);
    const dx = cb.x - ca.x;
    const dy = cb.y - ca.y;
    let x1 = ca.x;
    let y1 = ca.y;
    let x2 = cb.x;
    let y2 = cb.y;
    if (Math.abs(dx) >= Math.abs(dy)) {
      if (dx >= 0) {
        x1 = a.x + a.width;
        x2 = b.x;
      } else {
        x1 = a.x;
        x2 = b.x + b.width;
      }
    } else if (dy >= 0) {
      y1 = a.y + a.height;
      y2 = b.y;
    } else {
      y1 = a.y;
      y2 = b.y + b.height;
    }

    const obstacles = foregroundNodes.filter(
      (o) => o.id !== a.id && o.id !== b.id && segmentHitsNode(x1, y1, x2, y2, o),
    );
    const span = Math.hypot(x2 - x1, y2 - y1);

    if (obstacles.length > 0) {
      const obsTop = Math.min(...obstacles.map((o) => o.y));
      const obsBot = Math.max(...obstacles.map((o) => o.y + o.height));
      if (Math.abs(dx) >= Math.abs(dy) * 0.55) {
        if (Math.abs(dy) < 56) {
          const enclosingA = groupNodes.find(
            (g) => ca.x >= g.x && ca.x <= g.x + g.width && ca.y >= g.y && ca.y <= g.y + g.height,
          );
          const enclosingB = groupNodes.find(
            (g) => cb.x >= g.x && cb.x <= g.x + g.width && cb.y >= g.y && cb.y <= g.y + g.height,
          );
          const clearAnchorX = (card: BoardNode, center: { x: number; y: number }, grp?: BoardNode) => {
            if (!grp) return center.x;
            const labelRight = grp.x + 14 + Math.min(grp.width - 28, Math.round((grp.label?.length ?? 8) * 7.8 + 18));
            if (center.x < labelRight + 10) {
              return Math.min(card.x + card.width - 14, Math.max(center.x, labelRight + 12));
            }
            return center.x;
          };
          const sx1 = clearAnchorX(a, ca, enclosingA);
          const sy1 = a.y;
          const sx2 = clearAnchorX(b, cb, enclosingB);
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
      const cy = Math.round((y1 + y2) / 2);
      return {
        d: `M ${x1} ${y1} Q ${cx} ${cy} ${x2} ${y2}`,
        x1,
        y1,
        cx,
        cy,
        x2,
        y2,
        span,
      };
    }

    return {
      d: `M ${x1} ${y1} L ${x2} ${y2}`,
      x1,
      y1,
      cx: null,
      cy: null,
      x2,
      y2,
      span,
    };
  }

  async function commit(nodes: BoardNode[], edges: BoardEdge[]) {
    localNodes = nodes;
    localEdges = edges;
    await boards.save(nodes, edges);
  }

  function snapZoom(raw: number): number {
    if (raw >= 0.96 && raw <= 1.04) return 1;
    return Math.round(raw * 20) / 20;
  }

  function frameBoard(fullOverview = false) {
    if (!stageEl || localNodes.length === 0) {
      zoom = 1;
      panX = 24;
      panY = 24;
      return;
    }
    const rect = stageEl.getBoundingClientRect();
    if (rect.width < 40 || rect.height < 40) return;
    stageWidth = rect.width;
    const minX = Math.min(...localNodes.map((n) => n.x));
    const minY = Math.min(...localNodes.map((n) => n.y));
    const maxX = Math.max(...localNodes.map((n) => n.x + n.width));
    const maxY = Math.max(...localNodes.map((n) => n.y + n.height));
    const bw = Math.max(240, maxX - minX);
    const bh = Math.max(180, maxY - minY);
    const padX = rect.width < 600 ? 16 : 28;
    const padY = rect.width < 600 ? 28 : 44;
    const focusNodes =
      !fullOverview && focusNeighbors
        ? localNodes.filter((n) => n.type !== 'group' && focusNeighbors.has(n.id))
        : [];
    const targetNodes = focusNodes.length >= 2 ? focusNodes : localNodes;
    const tMinX = Math.min(...targetNodes.map((n) => n.x));
    const tMinY = Math.min(...targetNodes.map((n) => n.y));
    const tMaxX = Math.max(...targetNodes.map((n) => n.x + n.width));
    const tMaxY = Math.max(...targetNodes.map((n) => n.y + n.height));
    const tbw = Math.max(240, tMaxX - tMinX);
    const tbh = Math.max(180, tMaxY - tMinY);
    const raw = Math.min((rect.width - padX * 2) / tbw, (rect.height - padY * 2) / tbh);
    const minZoom = fullOverview
      ? 0.30
      : mobile.active
        ? 0.80
        : focusNodes.length >= 2
          ? 0.80
          : 0.85;
    const clamped = Math.max(minZoom, Math.min(1.0, raw));
    zoom = fullOverview ? Number(clamped.toFixed(2)) : snapZoom(clamped);
    const renderedW = bw * zoom;
    const renderedH = bh * zoom;
    const targetW = tbw * zoom;
    if (focusNodes.length >= 2 && targetW <= rect.width - padX) {
      panX = Math.round((rect.width - targetW) / 2 - tMinX * zoom);
    } else if (renderedW <= rect.width - padX) {
      panX = Math.round((rect.width - renderedW) / 2 - minX * zoom);
    } else if (selectedNodeId && nodeById.has(selectedNodeId)) {
      const sel = nodeById.get(selectedNodeId)!;
      const rawPanX = Math.round(rect.width / 2 - (sel.x + sel.width / 2) * zoom);
      const minPanX = Math.round(rect.width - padX - maxX * zoom);
      const maxPanX = Math.round(padX - minX * zoom);
      panX = Math.max(minPanX, Math.min(maxPanX, rawPanX));
    } else {
      panX = Math.round(padX - minX * zoom);
    }
    if (mobile.isPhone && !fullOverview) {
      panY = Math.round(padY - minY * zoom);
    } else if (renderedH <= rect.height - padY) {
      panY = Math.round((rect.height - renderedH) / 2 - minY * zoom);
    } else {
      panY = Math.round(padY - minY * zoom);
    }
  }

  function togglePhoneFit() {
    fitOverview = !fitOverview;
    frameBoard(fitOverview);
  }

  function stepZoom(delta: number) {
    const prev = zoom;
    const next = Math.max(0.30, Math.min(1.8, Number((prev + delta).toFixed(2))));
    if (next === prev || !stageEl) return;
    const rect = stageEl.getBoundingClientRect();
    const cx = rect.width / 2;
    const cy = rect.height / 2;
    const ratio = next / prev;
    panX = Math.round(cx - (cx - panX) * ratio);
    panY = Math.round(cy - (cy - panY) * ratio);
    zoom = next;
  }

  function onWheel(e: WheelEvent) {
    if (e.ctrlKey || e.metaKey) {
      e.preventDefault();
      stepZoom(e.deltaY < 0 ? 0.12 : -0.12);
    } else {
      e.preventDefault();
      panX -= Math.round(e.deltaX);
      panY -= Math.round(e.deltaY);
    }
  }

  function pointerDistance(): { dist: number; midX: number; midY: number } | null {
    if (activePointers.size < 2 || !stageEl) return null;
    const pts = [...activePointers.values()];
    const rect = stageEl.getBoundingClientRect();
    return {
      dist: Math.max(10, Math.hypot(pts[1].x - pts[0].x, pts[1].y - pts[0].y)),
      midX: (pts[0].x + pts[1].x) / 2 - rect.left,
      midY: (pts[0].y + pts[1].y) / 2 - rect.top,
    };
  }

  function onStagePointerDown(e: PointerEvent) {
    const target = e.target as HTMLElement;
    if (target.closest('.detail-dock, .focus-chip, .connect-chip, .floating-fit, .pb-drag-handle, input, select, textarea')) return;
    activePointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (activePointers.size === 2) {
      const m = pointerDistance();
      if (m) {
        draggingNodeId = null;
        panning = true;
        panOrigin.pending = false;
        pinchState = { dist: m.dist, midX: m.midX, midY: m.midY, zoom, panX, panY };
      }
      return;
    }
    const onNode = Boolean(target.closest('.pb-node, .pb-group'));
    if (onNode && !isTouchForm) return;
    if (!onNode && !target.closest('button')) {
      selectedNodeId = null;
      focusNodeId = null;
      moreMenuOpen = false;
    }
    panOrigin = { x: e.clientX, y: e.clientY, panX, panY, pointerId: e.pointerId, pending: true };
    if (!onNode) {
      panning = true;
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    }
  }

  function onStagePointerMove(e: PointerEvent) {
    if (activePointers.has(e.pointerId)) {
      activePointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    }
    if (pinchState && activePointers.size >= 2) {
      const m = pointerDistance();
      if (!m) return;
      const ratio = m.dist / pinchState.dist;
      const nextZoom = Math.max(0.30, Math.min(1.8, Number((pinchState.zoom * ratio).toFixed(2))));
      const applied = nextZoom / pinchState.zoom;
      zoom = nextZoom;
      panX = Math.round(m.midX - (pinchState.midX - pinchState.panX) * applied);
      panY = Math.round(m.midY - (pinchState.midY - pinchState.panY) * applied);
      suppressClick = true;
      return;
    }
    if (draggingNodeId) {
      const dx = Math.round((e.clientX - nodeDrag.startX) / zoom);
      const dy = Math.round((e.clientY - nodeDrag.startY) / zoom);
      if (!nodeDrag.moved && (Math.abs(dx) >= 4 || Math.abs(dy) >= 4)) {
        nodeDrag.moved = true;
        stageEl?.setPointerCapture(e.pointerId);
      }
      if (nodeDrag.moved) {
        const id = draggingNodeId;
        localNodes = localNodes.map((n) =>
          n.id === id ? { ...n, x: nodeDrag.origX + dx, y: nodeDrag.origY + dy } : n,
        );
      }
      return;
    }
    if (!panOrigin.pending || panOrigin.pointerId !== e.pointerId) return;
    const dx = e.clientX - panOrigin.x;
    const dy = e.clientY - panOrigin.y;
    if (!panning && (Math.abs(dx) >= 6 || Math.abs(dy) >= 6)) {
      panning = true;
      suppressClick = true;
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    }
    if (panning) {
      panX = panOrigin.panX + Math.round(dx);
      panY = panOrigin.panY + Math.round(dy);
    }
  }

  function onStagePointerUp(e: PointerEvent) {
    activePointers.delete(e.pointerId);
    if (activePointers.size < 2) pinchState = null;
    if (draggingNodeId) {
      const moved = nodeDrag.moved;
      draggingNodeId = null;
      if (stageEl?.hasPointerCapture(e.pointerId)) {
        stageEl.releasePointerCapture(e.pointerId);
      }
      if (moved) void commit(localNodes, localEdges);
      return;
    }
    if (panOrigin.pointerId === e.pointerId) {
      panOrigin.pending = false;
      panning = false;
    }
    if ((e.currentTarget as HTMLElement).hasPointerCapture(e.pointerId)) {
      (e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId);
    }
  }

  function startNodeDrag(e: PointerEvent, node: BoardNode) {
    if (e.button !== 0 && e.pointerType === 'mouse') return;
    if (connectingFromId) return;
    e.stopPropagation();
    draggingNodeId = node.id;
    nodeDrag = { startX: e.clientX, startY: e.clientY, origX: node.x, origY: node.y, moved: false };
  }

  function onNodePointerDown(e: PointerEvent, node: BoardNode) {
    if (isTouchForm) return;
    startNodeDrag(e, node);
  }

  function onNodeClick(node: BoardNode) {
    if (nodeDrag.moved) {
      nodeDrag.moved = false;
      return;
    }
    if (suppressClick) {
      suppressClick = false;
      return;
    }
    if (connectingFromId) {
      if (connectingFromId !== node.id) {
        edgeModal = { fromId: connectingFromId, toId: node.id };
        edgeKindInput = 'ally';
        edgeLabelInput = '';
      }
      connectingFromId = null;
      return;
    }
    if (selectedNodeId === node.id) {
      focusNodeId = focusNodeId === node.id ? null : node.id;
    } else {
      selectedNodeId = node.id;
      focusNodeId = node.id;
    }
  }

  function onNodeKeydown(e: KeyboardEvent, node: BoardNode) {
    if (e.key === 'Enter') {
      const entry = resolveBoardEntry(node, codex.entries);
      if (entry) {
        e.preventDefault();
        openFolio(entry.id);
      }
      return;
    }
    if (e.altKey && ['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(e.key)) {
      e.preventDefault();
      const step = e.shiftKey ? 48 : 20;
      const dx = e.key === 'ArrowLeft' ? -step : e.key === 'ArrowRight' ? step : 0;
      const dy = e.key === 'ArrowUp' ? -step : e.key === 'ArrowDown' ? step : 0;
      void nudgeNode(node.id, dx, dy);
    }
  }

  function onWindowKeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    if (boardModal) {
      e.preventDefault();
      boardModal = null;
      return;
    }
    if (edgeModal) {
      e.preventDefault();
      edgeModal = null;
      return;
    }
    if (textModal) {
      e.preventDefault();
      textModal = null;
      return;
    }
    if (moreMenuOpen) {
      e.preventDefault();
      moreMenuOpen = false;
      return;
    }
    if (connectingFromId) {
      e.preventDefault();
      connectingFromId = null;
      return;
    }
    if (selectedNodeId || focusNodeId) {
      const prev = selectedNodeId;
      selectedNodeId = null;
      focusNodeId = null;
      if (prev) {
        void tick().then(() => {
          stageEl?.querySelector<HTMLButtonElement>(`[data-node-id="${CSS.escape(prev)}"]`)?.focus();
        });
      }
    }
  }

  async function nudgeNode(id: string, dx: number, dy: number) {
    const next = localNodes.map((n) => (n.id === id ? { ...n, x: n.x + dx, y: n.y + dy } : n));
    await commit(next, localEdges);
  }

  function openFolio(entryId: string) {
    ui.codexReturnId = entryId;
    void openEntry(entryId);
  }

  async function pinEntry(entry: CodexEntry) {
    if (!boards.current) {
      const created = await boards.create(t('pinboard.defaultName'));
      if (!created) return;
    }
    const idx = localNodes.filter((n) => n.type !== 'group').length;
    const col = idx % 4;
    const row = Math.floor(idx / 4);
    const node: BoardNode = {
      id: nextId('n'),
      type: 'file',
      x: 60 + col * 204,
      y: 60 + row * 212,
      width: 164,
      height: 176,
      file: entry.path,
      kalemId: entry.id,
    };
    const next = [...localNodes, node];
    selectedNodeId = node.id;
    await commit(next, localEdges);
  }

  async function removeNode(nodeId: string) {
    const nextNodes = localNodes.filter((n) => n.id !== nodeId);
    const nextEdges = localEdges.filter((e) => e.fromNode !== nodeId && e.toNode !== nodeId);
    if (selectedNodeId === nodeId) selectedNodeId = null;
    if (focusNodeId === nodeId) focusNodeId = null;
    await commit(nextNodes, nextEdges);
  }

  async function removeEdge(edgeId: string) {
    const nextEdges = localEdges.filter((e) => e.id !== edgeId);
    await commit(localNodes, nextEdges);
  }

  async function submitBoardModal(e: Event) {
    e.preventDefault();
    const name = boardNameInput.trim();
    if (!name) return;
    if (boardModal === 'create') {
      const created = await boards.create(name);
      if (created) {
        boardModal = null;
        await tick();
        frameBoard();
      }
    } else if (boardModal === 'rename' && boards.current) {
      const renamed = await boards.rename(boards.current.info.id, name);
      if (renamed) boardModal = null;
    }
  }

  async function submitEdgeModal(e: Event) {
    e.preventDefault();
    if (!edgeModal) return;
    const edge: BoardEdge = {
      id: nextId('e'),
      fromNode: edgeModal.fromId,
      toNode: edgeModal.toId,
      kalemKind: edgeKindInput,
      ...(edgeLabelInput.trim() ? { label: edgeLabelInput.trim() } : {}),
    };
    edgeModal = null;
    await commit(localNodes, [...localEdges, edge]);
  }

  async function submitTextModal(e: Event) {
    e.preventDefault();
    if (!textModal) return;
    const clean = textValueInput.trim();
    if (!clean) return;
    if (!boards.current) {
      const created = await boards.create(t('pinboard.defaultName'));
      if (!created) return;
    }
    if (textModal.nodeId) {
      const targetId = textModal.nodeId;
      const next = localNodes.map((n) =>
        n.id === targetId
          ? textModal!.kind === 'group'
            ? { ...n, label: clean }
            : { ...n, text: clean }
          : n,
      );
      textModal = null;
      await commit(next, localEdges);
      return;
    }
    const idx = localNodes.length;
    const node: BoardNode =
      textModal.kind === 'group'
        ? {
            id: nextId('g'),
            type: 'group',
            x: 40 + (idx % 3) * 140,
            y: 40 + Math.floor(idx / 3) * 100,
            width: 380,
            height: 248,
            label: clean,
          }
        : {
            id: nextId('t'),
            type: 'text',
            x: 80 + (idx % 4) * 210,
            y: 80 + Math.floor(idx / 4) * 130,
            width: 204,
            height: 112,
            text: clean,
          };
    textModal = null;
    selectedNodeId = node.id;
    await commit([...localNodes, node], localEdges);
  }

  async function deleteCurrentBoard() {
    if (!boards.current) return;
    moreMenuOpen = false;
    await boards.remove(boards.current.info.id);
  }

  function edgeKindClass(kind?: BoardEdgeKind): string {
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

  function edgeKindLabel(kind?: BoardEdgeKind): string {
    const k = kind ?? 'custom';
    return t(`pinboard.kind.${k}` as MessageKey);
  }

  function nodeDimmed(id: string): boolean {
    return focusNeighbors !== null && !focusNeighbors.has(id);
  }

  function edgeDimmed(a: string, b: string): boolean {
    if (!focusNodeId) return false;
    return a !== focusNodeId && b !== focusNodeId;
  }

  function selectedEdges(): BoardEdge[] {
    if (!selectedNodeId) return [];
    return localEdges.filter((e) => e.fromNode === selectedNodeId || e.toNode === selectedNodeId);
  }
</script>

<svelte:window onkeydown={onWindowKeydown} />

<div class="pb-root" class:reduced-motion={reducedMotion()} data-testid="pinboard-view">
  <div class="pb-bar" role="toolbar" aria-label={t('pinboard.title')}>
    <div class="pb-bar-left">
      {#if boards.list.length > 0}
        <div class="select-wrap" title={boards.current?.info.name ?? ''}>
          <Select
            class="board-select"
            testid="pb-board-select"
            label={t('pinboard.boardPicker')}
            width="auto"
            value={boards.current?.info.id ?? ''}
            options={boards.list.map((b) => ({ value: b.id, label: b.name }))}
            onchange={(v) => {
              lastFramedKey = '';
              void boards.open(v).then(() => frameBoard());
            }}
          />
        </div>
      {/if}

      {#if !mobile.isPhone}
        <button
          type="button"
          class="tool-btn"
          data-testid="pb-new-board"
          onclick={() => {
            boardNameInput = '';
            boardModal = 'create';
          }}
        >
          <Icon name="plus" size={13} />
          <span>{t('pinboard.newBoard')}</span>
        </button>
      {/if}

      {#if boards.current}
        {#if !mobile.isPhone}
          <button
            type="button"
            class="tool-btn"
            data-testid="pb-rename-board"
            onclick={() => {
              boardNameInput = boards.current?.info.name ?? '';
              boardModal = 'rename';
            }}
          >
            <span>{t('pinboard.renameBoard')}</span>
          </button>
        {/if}
        <button
          type="button"
          class="tool-btn kin-toggle"
          data-testid="pb-kin-toggle"
          aria-pressed={showKin}
          aria-label={t('pinboard.kinOverlay')}
          title={t('pinboard.kinOverlayHint')}
          onclick={() => (showKin = !showKin)}
        >
          <span class="swatch-kin" aria-hidden="true"></span>
          <span>{mobile.isPhone ? t('pinboard.kind.kin') : t('pinboard.kinOverlay')}</span>
        </button>
      {/if}
    </div>

    <div class="pb-bar-right">
      {#if boards.current && !mobile.isPhone}
        <button
          type="button"
          class="tool-btn"
          data-testid="pb-add-note"
          onclick={() => {
            textValueInput = '';
            textModal = { kind: 'text', nodeId: null };
          }}
        >
          <Icon name="note" size={13} />
          <span>{t('pinboard.addNote')}</span>
        </button>
        <button
          type="button"
          class="tool-btn"
          data-testid="pb-add-group"
          onclick={() => {
            textValueInput = '';
            textModal = { kind: 'group', nodeId: null };
          }}
        >
          <Icon name="folder" size={13} />
          <span>{t('pinboard.addGroup')}</span>
        </button>
        <button
          type="button"
          class="tool-btn"
          data-testid="pb-unpinned-toggle"
          aria-expanded={trayOpen}
          onclick={() => (trayOpen = !trayOpen)}
        >
          <Icon name="codex" size={13} />
          <span>{t('pinboard.unpinnedCount', { n: formatNumber(unpinnedEntries.length) })}</span>
        </button>
      {/if}

      {#if boards.current && mode === 'canvas' && !mobile.isPhone}
        <div class="zoom-group" role="group" aria-label={t('familyTree.zoomGroup')}>
          <button
            type="button"
            class="icon-btn"
            aria-label={t('familyTree.zoomOut')}
            onclick={() => stepZoom(-0.14)}
          >−</button>
          <button
            type="button"
            class="zoom-readout"
            title={t('familyTree.fitCluster')}
            onclick={() => frameBoard(false)}
          >
            {Math.round(zoom * 100)}%
          </button>
          <button
            type="button"
            class="icon-btn"
            aria-label={t('familyTree.zoomIn')}
            onclick={() => stepZoom(0.14)}
          >+</button>
        </div>
      {/if}

      {#if boards.current}
        <div class="seg" role="group" aria-label={t('pinboard.title')}>
          <button
            type="button"
            class="seg-btn"
            data-testid="pb-mode-canvas"
            aria-pressed={mode === 'canvas'}
            aria-label={t('pinboard.viewCanvas')}
            title={t('pinboard.viewCanvas')}
            onclick={() => (mode = 'canvas')}
          >
            <Icon name="grid" size={14} />
          </button>
          <button
            type="button"
            class="seg-btn"
            data-testid="pb-mode-list"
            aria-pressed={mode === 'list'}
            aria-label={t('pinboard.viewList')}
            title={t('pinboard.viewList')}
            onclick={() => (mode = 'list')}
          >
            <Icon name="list" size={14} />
          </button>
        </div>
      {/if}

      {#if mobile.isPhone}
        <div class="more-wrap">
          <button
            type="button"
            class="icon-btn more-btn"
            data-testid="pb-more-menu-btn"
            aria-label={t('pinboard.moreActions')}
            aria-expanded={moreMenuOpen}
            aria-haspopup="menu"
            onclick={() => (moreMenuOpen = !moreMenuOpen)}
          >
            <Icon name="more" size={16} />
          </button>
          {#if moreMenuOpen}
            <div class="more-menu" role="menu" data-testid="pb-more-menu">
              {#if boards.current}
                <button
                  type="button"
                  role="menuitem"
                  class="more-item"
                  data-testid="pb-unpinned-toggle"
                  onclick={() => {
                    moreMenuOpen = false;
                    trayOpen = !trayOpen;
                  }}
                >
                  <Icon name="codex" size={14} />
                  <span>{t('pinboard.unpinnedCount', { n: formatNumber(unpinnedEntries.length) })}</span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  class="more-item"
                  data-testid="pb-add-note"
                  onclick={() => {
                    moreMenuOpen = false;
                    textValueInput = '';
                    textModal = { kind: 'text', nodeId: null };
                  }}
                >
                  <Icon name="note" size={14} />
                  <span>{t('pinboard.addNote')}</span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  class="more-item"
                  data-testid="pb-add-group"
                  onclick={() => {
                    moreMenuOpen = false;
                    textValueInput = '';
                    textModal = { kind: 'group', nodeId: null };
                  }}
                >
                  <Icon name="folder" size={14} />
                  <span>{t('pinboard.addGroup')}</span>
                </button>
                <div class="more-sep" role="separator"></div>
              {/if}
              <button
                type="button"
                role="menuitem"
                class="more-item"
                data-testid="pb-new-board"
                onclick={() => {
                  moreMenuOpen = false;
                  boardNameInput = '';
                  boardModal = 'create';
                }}
              >
                <Icon name="plus" size={14} />
                <span>{t('pinboard.newBoard')}</span>
              </button>
              {#if boards.current}
                <button
                  type="button"
                  role="menuitem"
                  class="more-item"
                  data-testid="pb-rename-board"
                  onclick={() => {
                    moreMenuOpen = false;
                    boardNameInput = boards.current?.info.name ?? '';
                    boardModal = 'rename';
                  }}
                >
                  <span>{t('pinboard.renameBoard')}</span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  class="more-item danger"
                  data-testid="pb-delete-board"
                  onclick={() => void deleteCurrentBoard()}
                >
                  <Icon name="trash" size={14} />
                  <span>{t('pinboard.deleteBoard')}</span>
                </button>
              {/if}
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </div>

  {#if boards.conflict || boards.current?.info.has_conflict}
    <div class="conflict-strip" role="alert" data-testid="pb-conflict-banner">
      <span>
        {boards.conflict ? t('pinboard.conflictBanner') : t('pinboard.conflictCopyNote')}
      </span>
      {#if boards.current}
        <button
          type="button"
          class="quiet-btn sm"
          data-testid="pb-reload-board"
          onclick={() => boards.current && void boards.open(boards.current.info.id)}
        >
          {t('pinboard.reloadBoard')}
        </button>
      {/if}
    </div>
  {/if}

  <div class="pb-body">
    {#if !boards.current && !boards.loading}
      <div class="empty-stage" data-testid="pb-empty">
        <h2>{t('pinboard.emptyTitle')}</h2>
        <p>{t('pinboard.emptyBody')}</p>
        <div class="empty-actions">
          <button
            type="button"
            class="primary-btn"
            data-testid="pb-create-first"
            onclick={() => {
              boardNameInput = t('pinboard.defaultName');
              boardModal = 'create';
            }}
          >
            <Icon name="plus" size={13} />{t('pinboard.newBoard')}
          </button>
        </div>
      </div>
    {:else if boards.current && mode === 'list'}
      <div class="list-stage" data-testid="pb-list-view">
        <div class="list-head-row">
          <h2>{boards.current.info.name}</h2>
          <button
            type="button"
            class="quiet-btn sm danger"
            data-testid="pb-delete-board"
            onclick={() => void deleteCurrentBoard()}
          >
            <Icon name="trash" size={12} />{t('pinboard.deleteBoard')}
          </button>
        </div>

        {#if localNodes.length === 0}
          <p class="list-empty">{t('pinboard.emptyBoardHint')}</p>
        {:else}
          <ul class="pb-list">
            {#each localNodes as node (node.id)}
              {@const entry = resolveBoardEntry(node, codex.entries)}
              {@const edges = localEdges.filter((e) => e.fromNode === node.id || e.toNode === node.id)}
              <li class="pb-list-item" data-testid="pb-list-item" data-node-id={node.id}>
                <div class="pb-list-main">
                  {#if entry}
                    <CodexPortrait {entry} size="sm" />
                  {/if}
                  <div>
                    <div class="pb-list-title">{nodeLabel(node)}</div>
                    <div class="pb-list-meta">
                      {node.type} · ({node.x}, {node.y})
                    </div>
                    {#if edges.length}
                      <div class="pb-list-edges">
                        {#each edges as edge (edge.id)}
                          {@const otherId = edge.fromNode === node.id ? edge.toNode : edge.fromNode}
                          {@const other = nodeById.get(otherId)}
                          <span class="edge-pill {edgeKindClass(edge.kalemKind)}">
                            <span>{edgeKindLabel(edge.kalemKind)}{edge.label ? `: ${edge.label}` : ''} → {other ? nodeLabel(other) : otherId}</span>
                            <button
                              type="button"
                              class="rel-x"
                              aria-label={t('pinboard.removeEdge')}
                              onclick={() => void removeEdge(edge.id)}
                            >
                              <Icon name="close" size={10} />
                            </button>
                          </span>
                        {/each}
                      </div>
                    {/if}
                  </div>
                </div>
                <div class="pb-list-actions">
                  {#if entry}
                    <button type="button" class="quiet-btn xs" onclick={() => openFolio(entry.id)}>
                      {t('familyTree.openEntry')}
                    </button>
                  {/if}
                  <button
                    type="button"
                    class="quiet-btn xs"
                    onclick={() => {
                      connectingFromId = node.id;
                      mode = 'canvas';
                    }}
                  >
                    {t('pinboard.connect')}
                  </button>
                  <button type="button" class="quiet-btn xs" onclick={() => void removeNode(node.id)}>
                    {t('pinboard.removeItem')}
                  </button>
                </div>
              </li>
            {/each}
          </ul>
        {/if}
      </div>
    {:else if boards.current}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <div
        class="canvas-stage"
        class:is-panning={panning}
        bind:this={stageEl}
        data-testid="pb-canvas-stage"
        role="region"
        aria-label="{t('pinboard.title')}: {boards.current.info.name}"
        onwheel={onWheel}
        onpointerdown={onStagePointerDown}
        onpointermove={onStagePointerMove}
        onpointerup={onStagePointerUp}
        onpointercancel={onStagePointerUp}
      >
        <div
          class="canvas-world"
          style:width="{worldBounds.width}px"
          style:height="{worldBounds.height}px"
          style:transform="translate({panX}px, {panY}px) scale({zoom})"
        >
          {#each groupNodes as group (group.id)}
            <button
              type="button"
              class="pb-group"
              class:is-selected={selectedNodeId === group.id}
              style:left="{group.x}px"
              style:top="{group.y}px"
              style:width="{group.width}px"
              style:height="{group.height}px"
              data-testid="pb-group"
              data-node-id={group.id}
              onpointerdown={(e) => onNodePointerDown(e, group)}
              onclick={() => onNodeClick(group)}
            >
              <span class="group-label">{group.label || t('pinboard.addGroup')}</span>
            </button>
          {/each}

          <svg
            class="pb-svg"
            width={worldBounds.width}
            height={worldBounds.height}
            viewBox="0 0 {worldBounds.width} {worldBounds.height}"
            aria-hidden="true"
          >
            {#each liveKin as k (k.id)}
              {@const geom = edgeGeoms.get(`k:${k.id}`)}
              {#if geom}
                <g class="pb-edge ek-kin" class:dim={edgeDimmed(k.fromNodeId, k.toNodeId)} data-edge-kind="kin">
                  <path d={geom.d} fill="none" />
                </g>
              {/if}
            {/each}

            {#each localEdges as edge (edge.id)}
              {@const geom = edgeGeoms.get(`e:${edge.id}`)}
              {#if geom}
                <g
                  class="pb-edge {edgeKindClass(edge.kalemKind)}"
                  class:dim={edgeDimmed(edge.fromNode, edge.toNode)}
                  data-edge-id={edge.id}
                  data-edge-kind={edge.kalemKind ?? 'custom'}
                >
                  <path d={geom.d} fill="none" />
                </g>
              {/if}
            {/each}
          </svg>

          {#each foregroundNodes as node (node.id)}
            {#if node.type === 'file'}
              {@const entry = resolveBoardEntry(node, codex.entries)}
              {@const pic = entry ? portraitSrc(entry.portrait, assets.version) : null}
              {@const mono = entry ? portraitMonogram(entry) : { glyph: '·', cjk: false }}
              <div
                class="pb-node-shell"
                style:left="{node.x}px"
                style:top="{node.y}px"
                style:width="{node.width}px"
                style:height="{node.height}px"
              >
                <button
                  type="button"
                  class="pb-node pb-card c-{entry ? inkOf(entry) : 'nezumi'}"
                  class:is-selected={selectedNodeId === node.id}
                  class:is-dim={nodeDimmed(node.id)}
                  class:is-dragging={draggingNodeId === node.id}
                  data-testid="pb-card"
                  data-node-id={node.id}
                  data-entry-id={entry?.id ?? node.kalemId ?? ''}
                  aria-pressed={selectedNodeId === node.id}
                  onpointerdown={(e) => onNodePointerDown(e, node)}
                  onclick={() => onNodeClick(node)}
                  ondblclick={() => entry && openFolio(entry.id)}
                  onkeydown={(e) => onNodeKeydown(e, node)}
                >
                  <span class="pb-art" class:has-photo={!!pic} aria-hidden="true">
                    {#if pic && entry}
                      <img
                        src={pic}
                        alt=""
                        style:object-position={portraitPosition(entry.portrait_focus)}
                        loading="lazy"
                        decoding="async"
                      />
                    {:else}
                      <span class="pb-mono" class:cjk={mono.cjk}>{mono.glyph}</span>
                    {/if}
                  </span>
                  <span class="pb-card-text">
                    <span class="pb-card-title">{nodeLabel(node)}</span>
                    {#if entry?.summary}
                      <span class="pb-card-sub">{entry.summary}</span>
                    {:else if !entry}
                      <span class="pb-card-sub">{t('pinboard.missingEntry')}</span>
                    {/if}
                  </span>
                </button>
                {#if isTouchForm}
                  <button
                    type="button"
                    class="pb-drag-handle"
                    data-testid="pb-drag-handle"
                    aria-label={t('pinboard.dragCard')}
                    style:width="{Math.round(44 / Math.max(0.3, zoom))}px"
                    style:height="{Math.round(44 / Math.max(0.3, zoom))}px"
                    onpointerdown={(e) => startNodeDrag(e, node)}
                  >
                    <Icon name="grip" size={14} />
                  </button>
                {/if}
              </div>
            {:else if node.type === 'text'}
              <div
                class="pb-node-shell"
                style:left="{node.x}px"
                style:top="{node.y}px"
                style:width="{node.width}px"
                style:min-height="{node.height}px"
              >
                <button
                  type="button"
                  class="pb-node pb-note"
                  class:has-handle={isTouchForm}
                  class:is-selected={selectedNodeId === node.id}
                  class:is-dim={nodeDimmed(node.id)}
                  class:is-dragging={draggingNodeId === node.id}
                  data-testid="pb-note"
                  data-node-id={node.id}
                  aria-pressed={selectedNodeId === node.id}
                  onpointerdown={(e) => onNodePointerDown(e, node)}
                  onclick={() => onNodeClick(node)}
                  ondblclick={() => {
                    textValueInput = node.text ?? '';
                    textModal = { kind: 'text', nodeId: node.id };
                  }}
                  onkeydown={(e) => onNodeKeydown(e, node)}
                >
                  <span class="note-kicker">{t('pinboard.noteKicker')}</span>
                  <span class="note-body">{node.text}</span>
                </button>
                {#if isTouchForm}
                  <button
                    type="button"
                    class="pb-drag-handle"
                    data-testid="pb-drag-handle"
                    aria-label={t('pinboard.dragCard')}
                    style:width="{Math.round(44 / Math.max(0.3, zoom))}px"
                    style:height="{Math.round(44 / Math.max(0.3, zoom))}px"
                    onpointerdown={(e) => startNodeDrag(e, node)}
                  >
                    <Icon name="grip" size={14} />
                  </button>
                {/if}
              </div>
            {/if}
          {/each}

          {#if labelPlacements.length > 0}
            <svg
              class="pb-svg pb-labels"
              width={worldBounds.width}
              height={worldBounds.height}
              viewBox="0 0 {worldBounds.width} {worldBounds.height}"
              aria-hidden="true"
            >
              {#each labelPlacements as lbl (lbl.id)}
                <g class="pb-label-pill">
                  <rect
                    class="edge-halo"
                    x={lbl.x - lbl.w / 2}
                    y={lbl.y - labelPillH / 2}
                    width={lbl.w}
                    height={labelPillH}
                    rx={labelPillH / 2}
                  />
                  <text
                    class="edge-label"
                    x={lbl.x}
                    y={lbl.y + Math.round(labelFont * 0.36)}
                    text-anchor="middle"
                    style:font-size="{labelFont}px"
                  >
                    {lbl.text}
                  </text>
                </g>
              {/each}
            </svg>
          {/if}
        </div>

        {#if connectingFromId && nodeById.get(connectingFromId)}
          <div class="connect-chip" data-testid="pb-connecting-chip">
            <span>{t('pinboard.connectingFrom', { name: nodeLabel(nodeById.get(connectingFromId)!) })}</span>
            <button type="button" class="chip-clear" onclick={() => (connectingFromId = null)}>
              {t('pinboard.cancelConnect')}
            </button>
          </div>
        {:else if focusNodeId && nodeById.get(focusNodeId)}
          <div class="focus-chip" data-testid="pb-focus-chip">
            <span>{t('pinboard.focusedOn', { name: nodeLabel(nodeById.get(focusNodeId)!) })}</span>
            <button
              type="button"
              class="chip-clear"
              data-testid="pb-clear-focus"
              onclick={() => {
                focusNodeId = null;
                selectedNodeId = null;
              }}
            >
              {t('pinboard.clearFocus')}
            </button>
          </div>
        {/if}

        {#if localNodes.length === 0}
          <div class="board-hint" data-testid="pb-empty-board">
            <p>{t('pinboard.emptyBoardHint')}</p>
            <button type="button" class="primary-btn sm" onclick={() => (trayOpen = true)}>
              {t('pinboard.unpinned')}
            </button>
          </div>
        {/if}

        {#if overflowLeft}
          <div class="canvas-scrim left" aria-hidden="true"></div>
        {/if}
        {#if overflowRight}
          <div class="canvas-scrim right" aria-hidden="true"></div>
        {/if}

        {#if !selectedNode || (!mobile.isPhone && stageWidth >= 520)}
          <div class="pb-legend" aria-hidden="true">
            {#if showKin}
              <span class="leg-item">
                <svg class="leg-svg ek-kin" width="22" height="6" viewBox="0 0 22 6">
                  <line x1="1" y1="3" x2="21" y2="3" />
                </svg>
                {t('pinboard.kind.kin')}
              </span>
            {/if}
            <span class="leg-item">
              <svg class="leg-svg ek-ally" width="22" height="6" viewBox="0 0 22 6">
                <line x1="1" y1="3" x2="21" y2="3" />
              </svg>
              {t('pinboard.kind.ally')}
            </span>
            <span class="leg-item">
              <svg class="leg-svg ek-secret" width="22" height="6" viewBox="0 0 22 6">
                <line x1="1" y1="3" x2="21" y2="3" />
              </svg>
              {t('pinboard.kind.secret')}
            </span>
            <span class="leg-item">
              <svg class="leg-svg ek-tension" width="22" height="6" viewBox="0 0 22 6">
                <line x1="1" y1="3" x2="21" y2="3" />
              </svg>
              {t('pinboard.kind.tension')}
            </span>
          </div>
        {/if}

        {#if mobile.isPhone && !selectedNode && localNodes.length > 0}
          <button
            type="button"
            class="floating-fit"
            data-testid="pb-floating-fit"
            aria-pressed={fitOverview}
            aria-label={t('familyTree.fitCluster')}
            onclick={togglePhoneFit}
          >
            <Icon name="focus" size={15} />
            <span>{t('familyTree.fitCluster')}</span>
            <span class="fit-pct">{Math.round(zoom * 100)}%</span>
          </button>
        {/if}

        {#if selectedNode && mobile.isPhone}
          {@render detailDock(selectedNode, false)}
        {/if}
      </div>
    {/if}

    {#if (!mobile.isPhone && selectedNode && mode === 'canvas') || (trayOpen && boards.current)}
      <div class="side-rail">
        {#if !mobile.isPhone && selectedNode && mode === 'canvas'}
          {@render detailDock(selectedNode, true)}
        {/if}

        {#if trayOpen && boards.current}
          <aside class="unpinned-tray" data-testid="pb-unpinned-tray" aria-label={t('pinboard.unpinned')}>
            <div class="tray-head">
              <h3>{t('pinboard.unpinned')} ({formatNumber(unpinnedEntries.length)})</h3>
              <button
                type="button"
                class="icon-btn sm"
                aria-label={t('family.close')}
                onclick={() => (trayOpen = false)}
              >
                <Icon name="close" size={12} />
              </button>
            </div>
            <label class="tray-search">
              <Icon name="search" size={13} />
              <input
                type="search"
                bind:value={unpinnedQuery}
                data-testid="pb-unpinned-search"
                placeholder={t('pinboard.searchUnpinned')}
                aria-label={t('pinboard.searchUnpinned')}
              />
            </label>
            <ul class="tray-list">
              {#each unpinnedEntries as entry (entry.id)}
                <li class="tray-item" data-testid="pb-unpinned-item" data-entry-id={entry.id}>
                  <div class="tray-entry">
                    <CodexPortrait {entry} size="xs" />
                    <span class="tray-title">{entry.title}</span>
                  </div>
                  <button
                    type="button"
                    class="quiet-btn xs"
                    data-testid="pb-pin-entry"
                    onclick={() => void pinEntry(entry)}
                  >
                    {t('pinboard.pinEntry')}
                  </button>
                </li>
              {/each}
            </ul>
          </aside>
        {/if}
      </div>
    {/if}
  </div>

  {#if boardModal}
    <div
      class="modal-scrim"
      role="presentation"
      onclick={(e) => {
        if (e.target === e.currentTarget) boardModal = null;
      }}
    >
      <div
        class="pb-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="{uid}-bm-title"
        tabindex="-1"
        data-chrome="sheet"
        data-testid="pb-board-modal"
        {@attach viewModal}
        {@attach focusDialog}
        onkeydown={(e) => sheetKeys(e, e.currentTarget, () => (boardModal = null))}
      >
        <form class="pb-form" onsubmit={submitBoardModal}>
          <h2 id="{uid}-bm-title">
            {boardModal === 'create' ? t('pinboard.newBoard') : t('pinboard.renameBoard')}
          </h2>
          <input
            type="text"
            bind:value={boardNameInput}
            data-testid="pb-board-name-input"
            placeholder={t('pinboard.boardNamePlaceholder')}
            aria-label={t('pinboard.boardNamePlaceholder')}
            required
          />
          <div class="modal-actions">
            <button type="button" class="quiet-btn" onclick={() => (boardModal = null)}>
              {t('pinboard.cancel')}
            </button>
            <button type="submit" class="primary-btn" data-testid="pb-board-modal-submit">
              {boardModal === 'create' ? t('pinboard.create') : t('pinboard.save')}
            </button>
          </div>
        </form>
      </div>
    </div>
  {/if}

  {#if edgeModal}
    <div
      class="modal-scrim"
      role="presentation"
      onclick={(e) => {
        if (e.target === e.currentTarget) edgeModal = null;
      }}
    >
      <div
        class="pb-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="{uid}-em-title"
        tabindex="-1"
        data-chrome="sheet"
        data-testid="pb-edge-modal"
        {@attach viewModal}
        {@attach focusDialog}
        onkeydown={(e) => sheetKeys(e, e.currentTarget, () => (edgeModal = null))}
      >
        <form class="pb-form" onsubmit={submitEdgeModal}>
          <h2 id="{uid}-em-title">{t('pinboard.connect')}</h2>
          <div class="form-row">
            <label for="{uid}-ek">{t('pinboard.edgeKind')}</label>
            <Select
              id="{uid}-ek"
              testid="pb-edge-kind"
              value={edgeKindInput}
              options={EDGE_KINDS.map((k) => ({ value: k, label: edgeKindLabel(k) }))}
              onchange={(v) => (edgeKindInput = v as BoardEdgeKind)}
            />
          </div>
          <div class="form-row">
            <label for="{uid}-el">{t('pinboard.edgeLabel')}</label>
            <input
              id="{uid}-el"
              type="text"
              bind:value={edgeLabelInput}
              data-testid="pb-edge-label"
              placeholder={t('pinboard.edgeLabelPlaceholder')}
            />
          </div>
          <div class="modal-actions">
            <button type="button" class="quiet-btn" onclick={() => (edgeModal = null)}>
              {t('pinboard.cancel')}
            </button>
            <button type="submit" class="primary-btn" data-testid="pb-edge-submit">
              {t('pinboard.save')}
            </button>
          </div>
        </form>
      </div>
    </div>
  {/if}

  {#if textModal}
    <div
      class="modal-scrim"
      role="presentation"
      onclick={(e) => {
        if (e.target === e.currentTarget) textModal = null;
      }}
    >
      <div
        class="pb-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="{uid}-tm-title"
        tabindex="-1"
        data-chrome="sheet"
        data-testid="pb-text-modal"
        {@attach viewModal}
        {@attach focusDialog}
        onkeydown={(e) => sheetKeys(e, e.currentTarget, () => (textModal = null))}
      >
        <form class="pb-form" onsubmit={submitTextModal}>
          <h2 id="{uid}-tm-title">
            {textModal.kind === 'group' ? t('pinboard.addGroup') : t('pinboard.addNote')}
          </h2>
          {#if textModal.kind === 'group'}
            <input
              type="text"
              bind:value={textValueInput}
              data-testid="pb-text-input"
              placeholder={t('pinboard.groupPlaceholder')}
              aria-label={t('pinboard.groupPlaceholder')}
              required
            />
          {:else}
            <textarea
              rows="4"
              bind:value={textValueInput}
              data-testid="pb-text-input"
              placeholder={t('pinboard.notePlaceholder')}
              aria-label={t('pinboard.notePlaceholder')}
              required
            ></textarea>
          {/if}
          <div class="modal-actions">
            <button type="button" class="quiet-btn" onclick={() => (textModal = null)}>
              {t('pinboard.cancel')}
            </button>
            <button type="submit" class="primary-btn" data-testid="pb-text-submit">
              {t('pinboard.save')}
            </button>
          </div>
        </form>
      </div>
    </div>
  {/if}
</div>

{#snippet detailDock(node: BoardNode, rail: boolean)}
  {@const nodeEdges = selectedEdges()}
  <aside class="detail-dock" class:rail-dock={rail} data-testid="pb-detail-dock" aria-label={nodeLabel(node)}>
    <div class="dock-head">
      <div class="dock-id">
        {#if selectedEntry}
          <CodexPortrait entry={selectedEntry} size="sm" />
        {/if}
        <h3 class="dock-name">{nodeLabel(node)}</h3>
      </div>
      <button
        type="button"
        class="icon-btn sm"
        aria-label={t('family.close')}
        onclick={() => {
          selectedNodeId = null;
          focusNodeId = null;
        }}
      >
        <Icon name="close" size={12} />
      </button>
    </div>

    {#if nodeEdges.length > 0}
      <ul class="dock-list">
        {#each nodeEdges as edge (edge.id)}
          {@const otherId = edge.fromNode === node.id ? edge.toNode : edge.fromNode}
          {@const other = nodeById.get(otherId)}
          <li>
            <span class="dock-edge-text">
              <span class="dock-edge-target">{other ? nodeLabel(other) : otherId}</span>
              <span class="dock-edge-meta">
                <span class="edge-dot {edgeKindClass(edge.kalemKind)}"></span>
                {edgeKindLabel(edge.kalemKind)}{edge.label ? ` · ${edge.label}` : ''}
              </span>
            </span>
            <button
              type="button"
              class="dock-unlink"
              data-testid="pb-remove-edge"
              onclick={() => void removeEdge(edge.id)}
            >
              {t('pinboard.removeEdge')}
            </button>
          </li>
        {/each}
      </ul>
    {/if}

    <div class="dock-nudge" role="group" aria-label={t('pinboard.move')}>
      <span class="nudge-label">{t('pinboard.move')}</span>
      <button type="button" class="nudge-btn" aria-label={t('pinboard.moveLeft')} onclick={() => void nudgeNode(node.id, -32, 0)}>←</button>
      <button type="button" class="nudge-btn" aria-label={t('pinboard.moveUp')} onclick={() => void nudgeNode(node.id, 0, -32)}>↑</button>
      <button type="button" class="nudge-btn" aria-label={t('pinboard.moveDown')} onclick={() => void nudgeNode(node.id, 0, 32)}>↓</button>
      <button type="button" class="nudge-btn" aria-label={t('pinboard.moveRight')} onclick={() => void nudgeNode(node.id, 32, 0)}>→</button>
    </div>

    <div class="dock-actions">
      {#if selectedEntry}
        <button
          type="button"
          class="primary-btn sm"
          data-testid="pb-open-folio"
          onclick={() => openFolio(selectedEntry.id)}
        >
          {t('familyTree.openEntry')}
        </button>
      {/if}
      {#if node.type !== 'group'}
        <button
          type="button"
          class="quiet-btn sm"
          data-testid="pb-connect-btn"
          onclick={() => (connectingFromId = node.id)}
        >
          <Icon name="link" size={12} />{t('pinboard.connect')}
        </button>
      {/if}
      <button
        type="button"
        class="quiet-btn sm"
        data-testid="pb-unpin-btn"
        onclick={() => void removeNode(node.id)}
      >
        {node.type === 'file' ? t('pinboard.unpin') : t('pinboard.removeItem')}
      </button>
    </div>
  </aside>
{/snippet}

<style>
  .pb-root {
    display: flex;
    flex-direction: column;
    flex: 1 1 auto;
    min-height: 0;
    position: relative;
  }

  .pb-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px 14px;
    flex-wrap: wrap;
    padding: 8px var(--room-x-end) 8px var(--room-x);
    border-bottom: 1px solid var(--line-soft);
    background: var(--bg);
    flex-shrink: 0;
  }
  .pb-bar-left,
  .pb-bar-right {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    min-width: 0;
  }

  .select-wrap {
    position: relative;
    display: inline-flex;
    align-items: center;
    min-width: 0;
  }
  .select-wrap :global(.board-select) {
    height: 30px;
    padding: 0 10px;
    border-radius: 6px;
    border: 1px solid var(--line);
    background: var(--bg-raise);
    color: var(--ink);
    font-size: 12.5px;
    font-weight: 500;
    max-width: 190px;
  }
  .select-wrap :global(.board-select:hover) {
    border-color: var(--ink-3);
  }

  .swatch-kin {
    width: 14px;
    height: 0;
    border-top: 2px dashed var(--kaki);
  }

  .tool-btn,
  .quiet-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 11px;
    border-radius: 6px;
    border: 1px solid var(--line);
    background: var(--bg-raise);
    color: var(--ink-2);
    font-size: 12.5px;
    cursor: pointer;
    transition: border-color 0.15s var(--ease), color 0.15s var(--ease), background 0.15s var(--ease);
  }
  .tool-btn:hover,
  .quiet-btn:hover {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .tool-btn:focus-visible,
  .quiet-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .tool-btn[aria-expanded='true'] {
    border-color: var(--ink-3);
    color: var(--ink);
    background: var(--bg-hover);
  }
  .kin-toggle[aria-pressed='true'] {
    border-color: color-mix(in oklch, var(--kaki) 65%, var(--line));
    color: var(--ink);
    background: var(--bg-hover);
  }
  .quiet-btn.sm,
  .primary-btn.sm {
    height: 28px;
    padding: 0 10px;
    font-size: 12px;
    white-space: nowrap;
    flex-shrink: 0;
  }
  .quiet-btn.xs {
    height: 26px;
    padding: 0 8px;
    font-size: 11.5px;
    flex-shrink: 0;
  }
  .quiet-btn.danger:hover {
    border-color: var(--kuchiba);
    color: var(--ink);
  }

  .primary-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 12px;
    border-radius: 999px;
    border: 1px solid color-mix(in oklch, var(--akari) 58%, transparent);
    background: transparent;
    color: var(--akari);
    font-size: 12.5px;
    font-weight: 500;
    cursor: pointer;
    transition: background-color 0.15s var(--ease), color 0.15s var(--ease);
  }
  .primary-btn:hover,
  .primary-btn:focus-visible {
    background: color-mix(in oklch, var(--akari) 16%, transparent);
    color: var(--ink);
  }
  .primary-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }

  .focus-chip,
  .connect-chip {
    position: absolute;
    top: 12px;
    left: var(--room-x);
    z-index: 4;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    padding: 0 12px;
    border-radius: 999px;
    border: 1px solid var(--akari);
    background: var(--bg-drawer);
    color: var(--ink);
    font-size: 12px;
    box-shadow: 0 4px 14px color-mix(in oklch, var(--shadow) 24%, transparent);
  }
  .chip-clear {
    border: 0;
    background: transparent;
    color: var(--akari);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    padding: 2px 4px;
  }
  .chip-clear:hover {
    text-decoration: underline;
  }
  .chip-clear:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
    border-radius: 4px;
  }

  .floating-fit {
    position: absolute;
    right: 12px;
    bottom: 12px;
    z-index: 4;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 44px;
    min-width: 44px;
    padding: 0 14px;
    border-radius: 999px;
    border: 1px solid var(--line);
    background: var(--bg-drawer);
    color: var(--ink);
    font-size: 12.5px;
    font-weight: 500;
    box-shadow: 0 6px 18px color-mix(in oklch, var(--shadow) 28%, transparent);
    cursor: pointer;
  }
  .fit-pct {
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }

  .more-wrap {
    position: relative;
  }
  .more-btn {
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg-raise);
  }
  .more-menu {
    position: absolute;
    right: 0;
    top: calc(100% + 6px);
    min-width: 204px;
    padding: 6px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--bg-drawer);
    box-shadow: 0 12px 32px color-mix(in oklch, var(--shadow) 38%, transparent);
    display: flex;
    flex-direction: column;
    gap: 2px;
    z-index: 30;
  }
  .more-item {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 44px;
    padding: 0 12px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--ink);
    font-size: 13.5px;
    text-align: left;
    cursor: pointer;
  }
  .more-item:hover {
    background: var(--bg-hover);
  }
  .more-item.danger {
    color: var(--kuchiba);
  }
  .more-sep {
    height: 1px;
    background: var(--line-soft);
    margin: 4px 6px;
  }

  .zoom-group {
    display: inline-flex;
    align-items: center;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg-raise);
    overflow: hidden;
  }
  .icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    border: 0;
    background: transparent;
    color: var(--ink-2);
    font-size: 14px;
    cursor: pointer;
  }
  .icon-btn:hover {
    color: var(--ink);
    background: var(--bg-hover);
  }
  .icon-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -2px;
  }
  .icon-btn.sm {
    width: 26px;
    height: 26px;
    border-radius: 5px;
  }
  .zoom-readout {
    height: 28px;
    min-width: 44px;
    padding: 0 6px;
    border: 0;
    border-left: 1px solid var(--line-soft);
    border-right: 1px solid var(--line-soft);
    background: transparent;
    color: var(--ink-2);
    font-size: 11.5px;
    font-variant-numeric: tabular-nums;
    cursor: pointer;
  }
  .zoom-readout:hover {
    color: var(--ink);
  }
  .zoom-readout:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -2px;
  }

  .seg {
    display: inline-flex;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg-raise);
    padding: 2px;
    gap: 2px;
  }
  .seg-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 26px;
    height: 24px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--ink-3);
    cursor: pointer;
  }
  .seg-btn[aria-pressed='true'] {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .seg-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }

  .conflict-strip {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 8px 24px;
    border-bottom: 1px solid var(--line-soft);
    background: color-mix(in oklch, var(--kuchiba) 12%, var(--bg));
    color: var(--ink);
    font-size: 12.5px;
  }

  .pb-body {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    position: relative;
    overflow: hidden;
  }

  .canvas-stage {
    flex: 1 1 auto;
    min-width: 0;
    min-height: 0;
    position: relative;
    overflow: hidden;
    cursor: grab;
    background:
      radial-gradient(circle at 1px 1px, color-mix(in oklch, var(--line) 42%, transparent) 1px, transparent 0);
    background-size: 24px 24px;
    touch-action: none;
  }
  .canvas-stage.is-panning {
    cursor: grabbing;
  }
  .canvas-scrim {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 44px;
    pointer-events: none;
    z-index: 4;
  }
  .canvas-scrim.left {
    left: 0;
    background: linear-gradient(
      to right,
      var(--bg) 0%,
      color-mix(in oklch, var(--bg) 82%, transparent) 42%,
      transparent 100%
    );
  }
  .canvas-scrim.right {
    right: 0;
    background: linear-gradient(
      to left,
      var(--bg) 0%,
      color-mix(in oklch, var(--bg) 82%, transparent) 42%,
      transparent 100%
    );
  }

  .canvas-world {
    position: absolute;
    left: 0;
    top: 0;
    transform-origin: 0 0;
    text-rendering: geometricPrecision;
  }

  .pb-group {
    position: absolute;
    border-radius: 8px;
    border: 1.5px dashed var(--ink-3);
    background: color-mix(in oklch, var(--bg-raise) 36%, transparent);
    text-align: left;
    padding: 10px 14px;
    cursor: move;
    display: flex;
    align-items: flex-start;
  }
  .pb-group.is-selected {
    border-color: var(--akari);
  }
  .group-label {
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ink-2);
  }

  .pb-svg {
    position: absolute;
    inset: 0;
    pointer-events: none;
    overflow: visible;
  }
  .pb-labels {
    z-index: 2;
  }

  .pb-edge path {
    stroke-linecap: round;
    transition: stroke 0.15s var(--ease), opacity 0.15s var(--ease);
  }
  .pb-edge.ek-kin path {
    stroke: var(--kaki);
    stroke-width: 1.7;
    stroke-dasharray: 9 4;
  }
  .pb-edge.ek-ally path {
    stroke: var(--koke);
    stroke-width: 1.9;
  }
  .pb-edge.ek-secret path {
    stroke: var(--fuji);
    stroke-width: 1.9;
    stroke-dasharray: 5 4;
  }
  .pb-edge.ek-tension path {
    stroke: var(--kuchiba);
    stroke-width: 2.1;
    stroke-dasharray: 2.2 4.5;
  }
  .pb-edge.ek-custom path {
    stroke: var(--ai);
    stroke-width: 1.8;
    stroke-dasharray: 7 3 2 3;
  }
  .pb-svg .pb-edge.dim path {
    stroke: var(--line);
  }

  .edge-halo {
    fill: var(--bg);
    stroke: var(--line);
    stroke-width: 1;
  }
  .edge-label {
    fill: var(--ink-2);
    font-family: var(--sans);
    font-size: 11px;
    font-weight: 500;
  }

  .pb-node-shell {
    position: absolute;
  }

  .pb-node {
    width: 100%;
    height: 100%;
    text-align: left;
    cursor: grab;
    transition:
      border-color 200ms var(--ease),
      background-color 200ms var(--ease),
      box-shadow 200ms var(--ease),
      transform 200ms var(--ease);
  }
  .pb-node:hover:not(.is-dragging) {
    border-color: var(--ink-3);
    transform: translateY(-2px);
  }
  .pb-node.is-dragging {
    cursor: grabbing;
    z-index: 3;
  }
  .pb-node:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }

  .pb-card {
    position: relative;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    padding: 0;
    border-radius: 3px;
    border: 1px solid var(--line-soft);
    background: var(--bg-raise);
    color: var(--ink);
    overflow: hidden;
    box-shadow: 0 10px 22px -15px var(--shadow);
  }
  .pb-card.is-selected {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
  }
  .pb-card.is-dim {
    background: var(--bg);
    border-color: var(--line-soft);
    box-shadow: none;
  }
  .pb-card.is-dim .pb-art {
    opacity: 0.45;
  }
  .pb-card.is-dim .pb-card-title,
  .pb-card.is-dim .pb-card-sub {
    color: var(--ink-3);
  }

  .pb-art {
    position: absolute;
    inset: 0 0 auto 0;
    height: 58%;
    pointer-events: none;
    -webkit-mask-image: linear-gradient(to bottom, var(--ink) 44%, transparent 100%);
    mask-image: linear-gradient(to bottom, var(--ink) 44%, transparent 100%);
    display: flex;
    align-items: center;
    justify-content: center;
    background: color-mix(in oklch, var(--c, var(--kaki)) 18%, var(--bg-hover));
  }
  .pb-art.has-photo {
    background: transparent;
  }
  .pb-art img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .pb-mono {
    font-family: var(--serif);
    font-size: 32px;
    font-weight: 400;
    letter-spacing: 0.1em;
    color: color-mix(in oklch, var(--c, var(--kaki)) 78%, var(--ink));
    margin-bottom: 12px;
    user-select: none;
  }
  .pb-mono.cjk {
    font-size: 34px;
    letter-spacing: 0;
  }

  .pb-card-text {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
    padding: 0 11px 11px;
    gap: 4px;
  }
  .pb-card-title {
    font-family: var(--serif);
    font-size: 15px;
    font-weight: 400;
    line-height: 1.2;
    color: var(--ink);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pb-card-sub {
    font-size: 11.5px;
    line-height: 1.38;
    color: var(--ink-2);
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .pb-note {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px 12px;
    border-radius: 4px;
    border: 1px solid color-mix(in oklch, var(--kuchiba) 34%, var(--line));
    border-top: 2px solid var(--kuchiba);
    background: color-mix(in oklch, var(--kuchiba) 7%, var(--bg-raise));
    color: var(--ink);
    box-shadow: 0 10px 22px -15px var(--shadow);
  }
  .pb-note.has-handle {
    padding-right: 48px;
  }
  .pb-note.is-selected {
    border-color: var(--akari);
    border-top-color: var(--akari);
  }
  .pb-note.is-dim {
    background: var(--bg);
    border-color: var(--line-soft);
    border-top-color: var(--line);
    box-shadow: none;
  }
  .pb-note.is-dim .note-kicker,
  .pb-note.is-dim .note-body {
    color: var(--ink-3);
  }
  .note-kicker {
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--kuchiba);
  }
  .note-body {
    font-size: 12px;
    line-height: 1.46;
    color: var(--ink);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .pb-drag-handle {
    position: absolute;
    top: 2px;
    right: 2px;
    z-index: 2;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 44px;
    height: 44px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--ink-3);
    cursor: grab;
    touch-action: none;
    transition: background-color 0.15s var(--ease), color 0.15s var(--ease);
  }
  .pb-drag-handle:active,
  .pb-drag-handle:focus-visible {
    background: color-mix(in oklch, var(--bg-drawer) 74%, transparent);
    color: var(--ink);
  }

  .reduced-motion .pb-node {
    transition: none;
  }

  .c-kaki { --c: var(--kaki); }
  .c-koke { --c: var(--koke); }
  .c-ai { --c: var(--ai); }
  .c-fuji { --c: var(--fuji); }
  .c-kuchiba { --c: var(--kuchiba); }
  .c-seiji { --c: var(--seiji); }
  .c-nezumi { --c: var(--nezumi); }

  .pb-legend {
    position: absolute;
    right: 16px;
    bottom: 16px;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 6px 12px;
    border-radius: 999px;
    border: 1px solid var(--line-soft);
    background: color-mix(in oklch, var(--bg-drawer) 92%, transparent);
    font-size: 11.5px;
    color: var(--ink-2);
    pointer-events: none;
  }
  .leg-item {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .leg-svg {
    flex: none;
    overflow: visible;
  }
  .leg-svg line {
    stroke-width: 2;
    stroke-linecap: round;
  }
  .leg-svg.ek-kin line { stroke: var(--kaki); stroke-dasharray: 9 4; }
  .leg-svg.ek-ally line { stroke: var(--koke); }
  .leg-svg.ek-secret line { stroke: var(--fuji); stroke-dasharray: 5 4; }
  .leg-svg.ek-tension line { stroke: var(--kuchiba); stroke-dasharray: 2.2 4.5; }

  .board-hint {
    position: absolute;
    left: 50%;
    top: 46%;
    transform: translate(-50%, -50%);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 20px 24px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--bg-drawer);
    color: var(--ink-2);
    font-size: 13px;
    text-align: center;
  }
  .board-hint p {
    margin: 0;
  }

  .side-rail {
    width: 296px;
    flex-shrink: 0;
    border-left: 1px solid var(--line-soft);
    background: var(--bg-rail);
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
  }

  .detail-dock {
    position: absolute;
    left: 16px;
    bottom: 16px;
    width: min(330px, calc(100% - 32px));
    max-height: 54%;
    overflow-y: auto;
    padding: 14px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--bg-drawer);
    box-shadow: 0 8px 24px color-mix(in oklch, var(--shadow) 32%, transparent);
    display: flex;
    flex-direction: column;
    gap: 10px;
    z-index: 4;
  }
  .detail-dock.rail-dock {
    position: static;
    width: auto;
    max-height: 56%;
    border: 0;
    border-radius: 0;
    border-bottom: 1px solid var(--line-soft);
    background: var(--bg-rail);
    box-shadow: none;
    flex-shrink: 0;
  }
  .detail-dock.rail-dock:last-child {
    border-bottom: 0;
    max-height: 100%;
    flex: 1 1 auto;
  }
  .dock-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .dock-id {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .dock-name {
    margin: 0;
    font-family: var(--serif);
    font-size: 16px;
    font-weight: 500;
  }
  .dock-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .dock-list li {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .dock-edge-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .dock-edge-target {
    color: var(--ink);
    font-size: 12.5px;
    line-height: 1.25;
  }
  .dock-edge-meta {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--ink-3);
    font-size: 11.5px;
    line-height: 1.3;
  }
  .edge-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex-shrink: 0;
    background: var(--ai);
  }
  .edge-dot.ek-ally { background: var(--koke); }
  .edge-dot.ek-secret { background: var(--fuji); }
  .edge-dot.ek-tension { background: var(--kuchiba); }
  .dock-unlink {
    border: 0;
    background: transparent;
    color: var(--ink-3);
    font-size: 11.5px;
    cursor: pointer;
    white-space: nowrap;
    flex-shrink: 0;
  }
  .dock-unlink:hover {
    color: var(--ink);
  }
  .dock-nudge {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .nudge-label {
    font-size: 11.5px;
    color: var(--ink-3);
    margin-right: 4px;
  }
  .nudge-btn {
    width: 28px;
    height: 26px;
    border-radius: 5px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--ink-2);
    font-size: 12px;
    cursor: pointer;
  }
  .nudge-btn:hover {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .dock-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    padding-top: 6px;
    border-top: 1px solid var(--line-soft);
  }

  .unpinned-tray {
    width: 100%;
    flex: 1 1 auto;
    background: var(--bg-rail);
    display: flex;
    flex-direction: column;
    min-height: 0;
    padding: 12px;
    gap: 10px;
  }
  .tray-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .tray-head h3 {
    margin: 0;
    font-size: 12.5px;
    font-weight: 600;
  }
  .tray-search {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 8px;
    height: 30px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg);
    color: var(--ink-3);
    transition: border-color 0.15s var(--ease), box-shadow 0.15s var(--ease);
  }
  .tray-search:focus-within {
    border-color: var(--akari);
    box-shadow: 0 0 0 2px color-mix(in oklch, var(--akari) 22%, transparent);
  }
  .tray-search input {
    border: 0;
    background: transparent;
    color: var(--ink);
    font-size: 12.5px;
    width: 100%;
    outline: none;
  }
  .tray-search input::placeholder {
    color: var(--ink-3);
    opacity: 1;
  }
  .tray-list {
    list-style: none;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .tray-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px;
    border-radius: 6px;
    border: 1px solid var(--line-soft);
    background: var(--bg-raise);
  }
  .tray-entry {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .tray-title {
    font-size: 12.5px;
    color: var(--ink);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .list-stage {
    flex: 1 1 auto;
    overflow-y: auto;
    padding: 24px;
    max-width: 820px;
    margin: 0 auto;
    width: 100%;
  }
  .list-head-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    border-bottom: 1px solid var(--line);
    padding-bottom: 10px;
    margin-bottom: 16px;
  }
  .list-head-row h2 {
    margin: 0;
    font-family: var(--serif);
    font-size: 20px;
    font-weight: 500;
  }
  .list-empty {
    color: var(--ink-2);
    font-size: 13px;
  }
  .pb-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .pb-list-item {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 14px;
    border-radius: 8px;
    border: 1px solid var(--line-soft);
    background: var(--bg-raise);
  }
  .pb-list-main {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    min-width: 0;
  }
  .pb-list-title {
    font-family: var(--serif);
    font-size: 15px;
    font-weight: 500;
    color: var(--ink);
  }
  .pb-list-meta {
    font-size: 11.5px;
    color: var(--ink-3);
    margin-top: 2px;
  }
  .pb-list-edges {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 6px;
  }
  .edge-pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 4px 2px 8px;
    border-radius: 999px;
    border: 1px solid var(--line);
    background: var(--bg);
    font-size: 11.5px;
    color: var(--ink-2);
  }
  .rel-x {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 24px;
    min-height: 24px;
    border: 0;
    background: transparent;
    color: var(--ink-3);
    cursor: pointer;
    padding: 0;
    border-radius: 999px;
  }
  .pb-list-actions {
    display: flex;
    gap: 6px;
    flex-shrink: 0;
  }

  .empty-stage {
    flex: 1 1 auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    padding: 36px 24px;
    gap: 10px;
  }
  .empty-stage h2 {
    margin: 0;
    font-family: var(--serif);
    font-size: 20px;
    font-weight: 500;
  }
  .empty-stage p {
    margin: 0;
    max-width: 430px;
    font-size: 13.5px;
    color: var(--ink-2);
    line-height: 1.5;
  }
  .empty-actions {
    display: flex;
    gap: 10px;
    margin-top: 8px;
  }

  .modal-scrim {
    position: fixed;
    inset: 0;
    background: color-mix(in oklch, var(--shadow) 54%, transparent);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
    z-index: 40;
  }
  .pb-modal {
    width: min(380px, 100%);
    padding: 20px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--bg-drawer);
  }
  .pb-form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .pb-modal h2 {
    margin: 0;
    font-family: var(--serif);
    font-size: 18px;
    font-weight: 500;
  }
  .pb-modal input,
  .pb-modal textarea {
    padding: 8px 10px;
    border-radius: 6px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--ink);
    font-size: 13px;
    font-family: var(--sans);
  }
  .form-row {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .form-row label {
    font-size: 12px;
    color: var(--ink-2);
  }
  .modal-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
