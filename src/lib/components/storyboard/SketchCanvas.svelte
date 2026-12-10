<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { t } from '../../i18n';
  import type { SketchColor } from '../../ipc/types/SketchColor';
  import type { SketchDoc } from '../../ipc/types/SketchDoc';
  import type { SketchFrame } from '../../ipc/types/SketchFrame';
  import type { SketchLayerId } from '../../ipc/types/SketchLayerId';
  import type { SketchSize } from '../../ipc/types/SketchSize';
  import type { SketchStroke } from '../../ipc/types/SketchStroke';
  import {
    canAddStroke,
    decimateRdp,
    newItemId,
    RDP_EPSILON,
    SKETCH_PALETTE,
    SKETCH_PAPER,
    SKETCH_PAPER_DIM,
  } from '../../storyboard/sketch';
  import {
    computeGutterSplit,
    hitTestErase,
    snapKnifeLine,
    snapPanelBox,
    type KnifeCut,
    type PanelRect,
    type SketchCommand,
  } from '../../storyboard/sketchFrames';
  import { drawStrokeToCanvas, renderSketchToCanvas } from '../../storyboard/sketchRender';

  export type SketchTool = 'pen' | 'eraser' | 'box' | 'knife';

  let {
    doc,
    renderRev,
    tool,
    layer,
    color,
    size,
    dimPaper,
    showGuides,
    penMode,
    spacePan = false,
    disabled = false,
    underlaySrc,
    oncommit,
    onpenmode,
    oncapwarn,
  }: {
    doc: SketchDoc;
    renderRev: number;
    tool: SketchTool;
    layer: SketchLayerId;
    color: SketchColor;
    size: SketchSize;
    dimPaper: boolean;
    showGuides: boolean;
    penMode: boolean;
    spacePan?: boolean;
    disabled?: boolean;
    underlaySrc: string | null;
    oncommit: (cmd: SketchCommand) => void;
    onpenmode: () => void;
    oncapwarn?: () => void;
  } = $props();

  const MIN_ZOOM = 0.5;
  const MAX_ZOOM = 4.0;
  const PINCH_GRACE_MS = 40;

  let stageEl = $state<HTMLDivElement>();
  let paperEl = $state<HTMLDivElement>();
  let baseCanvas = $state<HTMLCanvasElement>();
  let liveCanvas = $state<HTMLCanvasElement>();

  let zoom = $state(1);
  let settledZoom = $state(1);
  let tx = $state(0);
  let ty = $state(0);
  let underlayImg = $state.raw<HTMLImageElement | null>(null);

  let zoomSettleTimer: ReturnType<typeof setTimeout> | null = null;
  let rafId: number | null = null;
  let baseW = 0;
  let baseH = 0;

  let activePointerId: number | null = null;
  let activeTool: SketchTool | 'pan' | null = null;
  let activePointerType: string | null = null;
  let activeDownAt = 0;
  let activePts: [number, number, number][] = [];
  let lastPenPressure = 128;
  let boxStart: [number, number] | null = null;
  let boxPreview: PanelRect | null = null;
  let knifeStart: [number, number] | null = null;
  let knifePreview: KnifeCut | null = null;
  let erasedStrokes = new Map<string, SketchStroke>();
  let erasedFrames = new Map<string, SketchFrame>();
  let eraserCursor: [number, number] | null = null;

  let panStartClient: [number, number] | null = null;
  let panStartOffset: [number, number] = [0, 0];

  const touchPointers = new Map<number, { x: number; y: number }>();
  let pinchStartDist = 0;
  let pinchStartZoom = 1;
  let pinchStartMid: [number, number] = [0, 0];
  let pinchStartTx = 0;
  let pinchStartTy = 0;
  let pinching = false;

  export function resetZoom(): void {
    zoom = 1;
    settledZoom = 1;
    tx = 0;
    ty = 0;
    scheduleBaseRedraw();
  }

  export function zoomBy(factor: number): void {
    zoom = Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, zoom * factor));
    scheduleZoomSettle();
  }

  function scheduleZoomSettle(): void {
    if (zoomSettleTimer) clearTimeout(zoomSettleTimer);
    zoomSettleTimer = setTimeout(() => {
      zoomSettleTimer = null;
      settledZoom = zoom;
      resizeBackingStores();
      redrawBase();
    }, 120);
  }

  function clientToViewBox(clientX: number, clientY: number): [number, number] {
    if (!baseCanvas) return [0, 0];
    const rect = baseCanvas.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return [0, 0];
    const x = ((clientX - rect.left) / rect.width) * doc.vb[0];
    const y = ((clientY - rect.top) / rect.height) * doc.vb[1];
    return [x, y];
  }

  function getSafeSamples(e: PointerEvent): PointerEvent[] {
    const raw = typeof e.getCoalescedEvents === 'function' ? e.getCoalescedEvents() : null;
    if (!raw || !raw.length) return [e];
    const vw = window.innerWidth || 10_000;
    const vh = window.innerHeight || 10_000;
    const valid = raw.filter(
      (s) =>
        Number.isFinite(s.clientX) &&
        Number.isFinite(s.clientY) &&
        !(s.clientX === 0 && s.clientY === 0 && (e.clientX !== 0 || e.clientY !== 0)) &&
        s.clientX >= -vw &&
        s.clientX <= vw * 2 &&
        s.clientY >= -vh &&
        s.clientY <= vh * 2,
    );
    return valid.length ? valid : [e];
  }

  function pressureOf(e: PointerEvent, isUp = false): number {
    if (e.pointerType !== 'pen') return 128;
    if (isUp && (!Number.isFinite(e.pressure) || e.pressure <= 0)) {
      return lastPenPressure;
    }
    const raw = Number.isFinite(e.pressure) && e.pressure > 0 ? e.pressure : 0.5;
    const p = Math.max(1, Math.min(255, Math.round(raw * 255)));
    lastPenPressure = p;
    return p;
  }

  function resizeBackingStores(): void {
    if (!paperEl || !baseCanvas || !liveCanvas) return;
    const cssW = paperEl.clientWidth;
    const cssH = paperEl.clientHeight;
    if (cssW <= 0 || cssH <= 0) return;
    const dpr = typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1;
    const eff = Math.min(dpr * settledZoom, 4);
    const w = Math.max(1, Math.round(cssW * eff));
    const h = Math.max(1, Math.round(cssH * eff));
    if (w !== baseW || h !== baseH) {
      baseW = w;
      baseH = h;
      baseCanvas.width = w;
      baseCanvas.height = h;
      liveCanvas.width = w;
      liveCanvas.height = h;
    }
  }

  function redrawBase(): void {
    if (!baseCanvas) return;
    resizeBackingStores();
    const ctx = baseCanvas.getContext('2d');
    if (!ctx) return;
    renderSketchToCanvas(ctx, baseCanvas.width, baseCanvas.height, doc, {
      paperColor: dimPaper ? SKETCH_PAPER_DIM : SKETCH_PAPER,
      showGuides,
      underlayImage: underlayImg,
    });
  }

  function scheduleBaseRedraw(): void {
    redrawBase();
  }

  function clearLive(): void {
    if (!liveCanvas) return;
    const ctx = liveCanvas.getContext('2d');
    if (!ctx) return;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, liveCanvas.width, liveCanvas.height);
  }

  function redrawLiveNow(): void {
    rafId = null;
    if (!liveCanvas) return;
    const ctx = liveCanvas.getContext('2d');
    if (!ctx) return;
    const [vbW, vbH] = doc.vb;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, liveCanvas.width, liveCanvas.height);
    if (vbW <= 0 || vbH <= 0) return;
    ctx.setTransform(liveCanvas.width / vbW, 0, 0, liveCanvas.height / vbH, 0, 0);

    if (activeTool === 'pen' && activePts.length > 0) {
      const layerOpacity = doc.layers[layer].opacity / 100;
      ctx.save();
      ctx.globalAlpha = Math.max(0.1, Math.min(1, layerOpacity));
      drawStrokeToCanvas(ctx, activePts, color, size);
      ctx.restore();
    } else if (activeTool === 'box' && boxPreview) {
      ctx.save();
      ctx.strokeStyle = SKETCH_PALETTE.blue;
      ctx.lineWidth = 3;
      ctx.setLineDash([8, 5]);
      ctx.strokeRect(boxPreview.x, boxPreview.y, boxPreview.w, boxPreview.h);
      ctx.restore();
    } else if (activeTool === 'knife' && knifePreview) {
      ctx.save();
      ctx.strokeStyle = SKETCH_PALETTE.red;
      ctx.lineWidth = 3;
      ctx.setLineDash([10, 6]);
      ctx.beginPath();
      if (knifePreview.axis === 'h') {
        ctx.moveTo(knifePreview.from, knifePreview.pos);
        ctx.lineTo(knifePreview.to, knifePreview.pos);
      } else {
        ctx.moveTo(knifePreview.pos, knifePreview.from);
        ctx.lineTo(knifePreview.pos, knifePreview.to);
      }
      ctx.stroke();
      ctx.restore();
    } else if (activeTool === 'eraser' && eraserCursor) {
      ctx.save();
      ctx.strokeStyle = SKETCH_PALETTE.red;
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.arc(eraserCursor[0], eraserCursor[1], 18, 0, Math.PI * 2);
      ctx.stroke();
      ctx.restore();
    }
  }

  function scheduleLiveRedraw(): void {
    if (rafId !== null) return;
    if (typeof requestAnimationFrame === 'function') {
      rafId = requestAnimationFrame(redrawLiveNow);
    } else {
      redrawLiveNow();
    }
  }

  function cancelActiveAction(): void {
    if (rafId !== null && typeof cancelAnimationFrame === 'function') {
      cancelAnimationFrame(rafId);
      rafId = null;
    }
    activePointerId = null;
    activeTool = null;
    activePointerType = null;
    activePts = [];
    boxStart = null;
    boxPreview = null;
    knifeStart = null;
    knifePreview = null;
    erasedStrokes.clear();
    erasedFrames.clear();
    eraserCursor = null;
    panStartClient = null;
    clearLive();
  }

  function finishActiveAction(): void {
    const tTool = activeTool;
    const pts = activePts;
    const box = boxPreview;
    const knife = knifePreview;
    const eStrokes = [...erasedStrokes.values()];
    const eFrames = [...erasedFrames.values()];

    cancelActiveAction();

    if (tTool === 'pen' && pts.length > 0) {
      const decimated = decimateRdp(pts, doc.vb, RDP_EPSILON);
      if (!decimated.length) return;
      if (!canAddStroke(doc, decimated.length)) {
        oncapwarn?.();
        return;
      }
      oncommit({
        kind: 'add_stroke',
        stroke: {
          id: newItemId('s'),
          layer,
          color,
          size,
          pts: decimated,
        },
      });
    } else if (tTool === 'box' && box) {
      oncommit({
        kind: 'add_frame',
        frame: {
          id: newItemId('f'),
          layer,
          x: box.x,
          y: box.y,
          w: box.w,
          h: box.h,
        },
      });
    } else if (tTool === 'knife' && knife) {
      const splits = computeGutterSplit(doc.frames, knife);
      if (splits.length > 0) {
        oncommit({ kind: 'gutter_split', splits });
      }
    } else if (tTool === 'eraser' && (eStrokes.length > 0 || eFrames.length > 0)) {
      oncommit({ kind: 'erase', strokes: eStrokes, frames: eFrames });
    }
  }

  function startPinch(): void {
    const pts = [...touchPointers.values()];
    if (pts.length < 2) return;
    pinching = true;
    pinchStartDist = Math.max(10, Math.hypot(pts[1].x - pts[0].x, pts[1].y - pts[0].y));
    pinchStartZoom = zoom;
    pinchStartMid = [(pts[0].x + pts[1].x) * 0.5, (pts[0].y + pts[1].y) * 0.5];
    pinchStartTx = tx;
    pinchStartTy = ty;
  }

  function updatePinch(): void {
    const pts = [...touchPointers.values()];
    if (pts.length < 2) return;
    const dist = Math.max(10, Math.hypot(pts[1].x - pts[0].x, pts[1].y - pts[0].y));
    const midX = (pts[0].x + pts[1].x) * 0.5;
    const midY = (pts[0].y + pts[1].y) * 0.5;
    const nextZoom = Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, pinchStartZoom * (dist / pinchStartDist)));
    zoom = nextZoom;
    tx = pinchStartTx + (midX - pinchStartMid[0]);
    ty = pinchStartTy + (midY - pinchStartMid[1]);
    scheduleZoomSettle();
  }

  function onPointerDown(e: PointerEvent): void {
    if (disabled) return;
    stageEl?.focus({ preventScroll: true });
    if (e.pointerType === 'pen' && !penMode) {
      onpenmode();
    }

    if (e.pointerType === 'touch') {
      if (activePointerType === 'pen') {
        return;
      }
      touchPointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
      if (touchPointers.size >= 2) {
        if (activeTool && activePointerType === 'touch') {
          if (Date.now() - activeDownAt <= PINCH_GRACE_MS) {
            cancelActiveAction();
          } else {
            finishActiveAction();
          }
        }
        startPinch();
        try {
          stageEl?.setPointerCapture(e.pointerId);
        } catch {
        }
        return;
      }
      if (penMode) {
        try {
          stageEl?.setPointerCapture(e.pointerId);
        } catch {
        }
        return;
      }
    }

    if (e.pointerType === 'mouse' && (e.button === 1 || (e.button === 0 && spacePan))) {
      activePointerId = e.pointerId;
      activeTool = 'pan';
      activePointerType = 'mouse';
      panStartClient = [e.clientX, e.clientY];
      panStartOffset = [tx, ty];
      try {
        stageEl?.setPointerCapture(e.pointerId);
      } catch {
      }
      return;
    }

    if (e.pointerType === 'mouse' && e.button !== 0) return;
    if (activePointerId !== null) return;
    if (e.pointerType === 'pen') {
      touchPointers.clear();
      pinching = false;
    }

    const penTempEraser =
      e.pointerType === 'pen' && ((e.buttons & 32) !== 0 || (e.buttons & 2) !== 0 || e.button === 5 || e.button === 2);

    const effTool: SketchTool = penTempEraser ? 'eraser' : tool;
    activePointerId = e.pointerId;
    activeTool = effTool;
    activePointerType = e.pointerType;
    activeDownAt = Date.now();

    try {
      stageEl?.setPointerCapture(e.pointerId);
    } catch {
    }

    const [vx, vy] = clientToViewBox(e.clientX, e.clientY);
    if (effTool === 'pen') {
      lastPenPressure = 128;
      activePts = [[vx, vy, pressureOf(e)]];
      scheduleLiveRedraw();
    } else if (effTool === 'box') {
      boxStart = [vx, vy];
      boxPreview = null;
    } else if (effTool === 'knife') {
      knifeStart = [vx, vy];
      knifePreview = null;
    } else if (effTool === 'eraser') {
      erasedStrokes.clear();
      erasedFrames.clear();
      eraserCursor = [vx, vy];
      const hit = hitTestErase(doc, vx, vy);
      for (const s of hit.strokes) erasedStrokes.set(s.id, s);
      for (const f of hit.frames) erasedFrames.set(f.id, f);
      scheduleLiveRedraw();
    }
  }

  function onPointerMove(e: PointerEvent): void {
    if (e.pointerType === 'touch' && touchPointers.has(e.pointerId)) {
      touchPointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
      if (pinching && touchPointers.size >= 2) {
        updatePinch();
        return;
      }
    }

    if (e.buttons === 0 && e.pointerType !== 'touch') return;
    if (activePointerId !== e.pointerId || !activeTool) return;

    if (activeTool === 'pan' && panStartClient) {
      tx = panStartOffset[0] + (e.clientX - panStartClient[0]);
      ty = panStartOffset[1] + (e.clientY - panStartClient[1]);
      return;
    }

    if (activeTool === 'pen') {
      for (const sample of getSafeSamples(e)) {
        const [vx, vy] = clientToViewBox(sample.clientX, sample.clientY);
        activePts.push([vx, vy, pressureOf(sample)]);
      }
      scheduleLiveRedraw();
    } else if (activeTool === 'box' && boxStart) {
      const [vx, vy] = clientToViewBox(e.clientX, e.clientY);
      boxPreview = snapPanelBox(boxStart[0], boxStart[1], vx, vy, doc.vb, doc.kind, doc.frames);
      scheduleLiveRedraw();
    } else if (activeTool === 'knife' && knifeStart) {
      const [vx, vy] = clientToViewBox(e.clientX, e.clientY);
      knifePreview = snapKnifeLine(knifeStart[0], knifeStart[1], vx, vy);
      scheduleLiveRedraw();
    } else if (activeTool === 'eraser') {
      for (const sample of getSafeSamples(e)) {
        const [vx, vy] = clientToViewBox(sample.clientX, sample.clientY);
        eraserCursor = [vx, vy];
        const hit = hitTestErase(doc, vx, vy);
        for (const s of hit.strokes) erasedStrokes.set(s.id, s);
        for (const f of hit.frames) erasedFrames.set(f.id, f);
      }
      scheduleLiveRedraw();
    }
  }

  function onPointerUp(e: PointerEvent): void {
    if (e.pointerType === 'touch') {
      touchPointers.delete(e.pointerId);
      if (pinching) {
        if (touchPointers.size < 2) pinching = false;
        return;
      }
    }
    if (activePointerId !== e.pointerId) return;
    if (activeTool === 'pen') {
      const [vx, vy] = clientToViewBox(e.clientX, e.clientY);
      activePts.push([vx, vy, pressureOf(e, true)]);
    }
    finishActiveAction();
  }

  function onPointerCancel(e: PointerEvent): void {
    if (e.pointerType === 'touch') {
      touchPointers.delete(e.pointerId);
      if (touchPointers.size < 2) pinching = false;
    }
    if (activePointerId === e.pointerId) {
      cancelActiveAction();
    }
  }

  function onWheel(e: WheelEvent): void {
    if (!e.ctrlKey && !e.metaKey) return;
    e.preventDefault();
    const factor = e.deltaY < 0 ? 1.12 : 1 / 1.12;
    zoom = Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, zoom * factor));
    scheduleZoomSettle();
  }

  $effect(() => {
    if (disabled && activePointerId !== null) {
      cancelActiveAction();
    }
  });

  $effect(() => {
    const src = underlaySrc;
    if (!src) {
      underlayImg = null;
      return;
    }
    const img = new Image();
    let cancelled = false;
    img.onload = () => {
      if (cancelled) return;
      underlayImg = img;
    };
    img.onerror = () => {
      if (cancelled) return;
      underlayImg = null;
    };
    img.src = src;
    return () => {
      cancelled = true;
    };
  });

  $effect(() => {
    void doc;
    void renderRev;
    void dimPaper;
    void showGuides;
    void underlayImg;
    void settledZoom;
    redrawBase();
  });

  onMount(() => {
    const onResize = () => {
      if (activePointerId !== null) finishActiveAction();
      resizeBackingStores();
      redrawBase();
    };
    const ro = typeof ResizeObserver === 'function' ? new ResizeObserver(onResize) : null;
    if (stageEl && ro) ro.observe(stageEl);
    if (paperEl && ro) ro.observe(paperEl);
    const vv = window.visualViewport;
    vv?.addEventListener('resize', onResize);
    redrawBase();

    return () => {
      ro?.disconnect();
      vv?.removeEventListener('resize', onResize);
    };
  });

  onDestroy(() => {
    if (zoomSettleTimer) clearTimeout(zoomSettleTimer);
    if (rafId !== null && typeof cancelAnimationFrame === 'function') cancelAnimationFrame(rafId);
  });
</script>

<div
  class="sketch-stage"
  class:is-pan={spacePan}
  role="application"
  tabindex="-1"
  aria-label={t('storyboard.sketchTitle')}
  bind:this={stageEl}
  data-testid="sketch-stage"
  onpointerdown={onPointerDown}
  onpointermove={onPointerMove}
  onpointerup={onPointerUp}
  onpointercancel={onPointerCancel}
  onwheel={onWheel}
  oncontextmenu={(e) => e.preventDefault()}
>
  <div
    class="paper-transform"
    data-testid="sketch-paper-transform"
    data-zoom={zoom.toFixed(2)}
    style:transform={`translate(${tx}px, ${ty}px) scale(${zoom})`}
  >
    <div class="paper-fit">
      <div
        class="paper-box"
        bind:this={paperEl}
        data-testid="sketch-paper"
        data-vb={`${doc.vb[0]}x${doc.vb[1]}`}
        style:width={`min(100cqw, calc(100cqh * ${doc.vb[0] / doc.vb[1]}))`}
        style:height={`min(100cqh, calc(100cqw / ${doc.vb[0] / doc.vb[1]}))`}
        style:aspect-ratio={`${doc.vb[0]} / ${doc.vb[1]}`}
      >
        <canvas class="sketch-canvas base" bind:this={baseCanvas} data-testid="sketch-base-canvas"></canvas>
        <canvas class="sketch-canvas live" bind:this={liveCanvas} data-testid="sketch-live-canvas"></canvas>
      </div>
    </div>
  </div>
</div>

<style>
  .sketch-stage {
    position: relative;
    flex: 1 1 auto;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--bg);
    touch-action: none;
    user-select: none;
    -webkit-user-select: none;
    cursor: crosshair;
  }
  .sketch-stage.is-pan {
    cursor: grab;
  }
  .paper-transform {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 100%;
    padding: 18px;
    box-sizing: border-box;
    transform-origin: center center;
    will-change: transform;
  }
  .paper-fit {
    width: 100%;
    height: 100%;
    container-type: size;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .paper-box {
    position: relative;
    box-shadow: 0 8px 30px color-mix(in oklch, var(--shadow) 34%, transparent);
    border-radius: 3px;
    overflow: hidden;
  }
  .sketch-canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
    pointer-events: none;
  }
  @media (max-width: 719px) {
    .paper-transform {
      padding: 6px;
    }
  }
</style>
