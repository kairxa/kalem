import type { SketchColor } from '../ipc/types/SketchColor';
import type { SketchDoc } from '../ipc/types/SketchDoc';
import type { SketchFrame } from '../ipc/types/SketchFrame';
import type { SketchLayerId } from '../ipc/types/SketchLayerId';
import type { SketchSize } from '../ipc/types/SketchSize';
import type { SketchStroke } from '../ipc/types/SketchStroke';
import { canAddStroke, decimateRdp, newItemId, RDP_EPSILON, SKETCH_PALETTE } from './sketch';
import { computeGutterSplit, type KnifeCut, type PanelRect, type SketchCommand } from './sketchFrames';
import { drawStrokeToCanvas } from './sketchRender';

export function getSafePointerSamples(e: PointerEvent): PointerEvent[] {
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

export function isPenTempEraser(e: PointerEvent): boolean {
  if (e.pointerType !== 'pen') return false;
  return (e.buttons & 32) !== 0 || (e.buttons & 2) !== 0 || e.button === 5 || e.button === 2;
}

export function tryCapturePointer(el: HTMLElement | undefined, pointerId: number): void {
  try {
    el?.setPointerCapture(pointerId);
  } catch {
  }
}

export function withRoughOpacity(doc: SketchDoc, override: number | null): SketchDoc {
  if (override === null) return doc;
  return {
    ...doc,
    layers: { ...doc.layers, rough: { ...doc.layers.rough, opacity: override } },
  };
}

export function pinchMetrics(
  pts: readonly { x: number; y: number }[],
): { dist: number; mid: [number, number] } | null {
  if (pts.length < 2) return null;
  return {
    dist: Math.max(10, Math.hypot(pts[1].x - pts[0].x, pts[1].y - pts[0].y)),
    mid: [(pts[0].x + pts[1].x) * 0.5, (pts[0].y + pts[1].y) * 0.5],
  };
}

type FinalizeResult =
  | { kind: 'none' }
  | { kind: 'cap_warn' }
  | { kind: 'commit'; cmd: SketchCommand; ensureLayer?: SketchLayerId };

export function buildSketchCommit(input: {
  doc: SketchDoc;
  tool: 'pen' | 'eraser' | 'box' | 'knife' | 'pan' | null;
  layer: SketchLayerId;
  color: SketchColor;
  size: SketchSize;
  pts: [number, number, number][];
  box: PanelRect | null;
  knife: KnifeCut | null;
  erasedStrokes: SketchStroke[];
  erasedFrames: SketchFrame[];
}): FinalizeResult {
  if (input.tool === 'pen' && input.pts.length > 0) {
    const decimated = decimateRdp(input.pts, input.doc.vb, RDP_EPSILON);
    if (!decimated.length) return { kind: 'none' };
    if (!canAddStroke(input.doc, decimated.length)) return { kind: 'cap_warn' };
    return {
      kind: 'commit',
      ensureLayer: input.layer,
      cmd: {
        kind: 'add_stroke',
        stroke: {
          id: newItemId('s'),
          layer: input.layer,
          color: input.color,
          size: input.size,
          pts: decimated,
        },
      },
    };
  }
  if (input.tool === 'box' && input.box) {
    return {
      kind: 'commit',
      ensureLayer: 'ink',
      cmd: {
        kind: 'add_frame',
        frame: {
          id: newItemId('f'),
          layer: 'ink',
          x: input.box.x,
          y: input.box.y,
          w: input.box.w,
          h: input.box.h,
        },
      },
    };
  }
  if (input.tool === 'knife' && input.knife) {
    const splits = computeGutterSplit(input.doc.frames, input.knife, undefined, input.doc.layers);
    if (splits.length > 0) return { kind: 'commit', cmd: { kind: 'gutter_split', splits } };
  }
  if (input.tool === 'eraser' && (input.erasedStrokes.length > 0 || input.erasedFrames.length > 0)) {
    return { kind: 'commit', cmd: { kind: 'erase', strokes: input.erasedStrokes, frames: input.erasedFrames } };
  }
  return { kind: 'none' };
}

export interface LiveOverlayState {
  doc: SketchDoc;
  activeTool: 'pen' | 'eraser' | 'box' | 'knife' | 'pan' | null;
  layer: SketchLayerId;
  color: SketchColor;
  size: SketchSize;
  activePts: readonly [number, number, number][];
  boxPreview: PanelRect | null;
  knifePreview: KnifeCut | null;
  eraserCursor: [number, number] | null;
}

export function drawLiveOverlay(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  state: LiveOverlayState,
): void {
  const [vbW, vbH] = state.doc.vb;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, width, height);
  if (vbW <= 0 || vbH <= 0) return;
  ctx.setTransform(width / vbW, 0, 0, height / vbH, 0, 0);

  if (state.activeTool === 'pen' && state.activePts.length > 0) {
    const layerOpacity = state.doc.layers[state.layer].opacity / 100;
    ctx.save();
    ctx.globalAlpha = Math.max(0.1, Math.min(1, layerOpacity));
    drawStrokeToCanvas(ctx, state.activePts, state.color, state.size);
    ctx.restore();
    return;
  }
  if (state.activeTool === 'box' && state.boxPreview) {
    ctx.save();
    ctx.strokeStyle = SKETCH_PALETTE.blue;
    ctx.lineWidth = 3;
    ctx.setLineDash([8, 5]);
    ctx.strokeRect(state.boxPreview.x, state.boxPreview.y, state.boxPreview.w, state.boxPreview.h);
    ctx.restore();
    return;
  }
  if (state.activeTool === 'knife' && state.knifePreview) {
    const { x0, y0, x1, y1, gutter } = state.knifePreview;
    const len = Math.hypot(x1 - x0, y1 - y0);
    ctx.save();
    if (len > 1) {
      const nx = (-(y1 - y0) / len) * (gutter * 0.5);
      const ny = ((x1 - x0) / len) * (gutter * 0.5);
      ctx.strokeStyle = SKETCH_PALETTE.red;
      ctx.globalAlpha = 0.35;
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      ctx.moveTo(x0 + nx, y0 + ny);
      ctx.lineTo(x1 + nx, y1 + ny);
      ctx.moveTo(x0 - nx, y0 - ny);
      ctx.lineTo(x1 - nx, y1 - ny);
      ctx.stroke();
    }
    ctx.globalAlpha = 1;
    ctx.strokeStyle = SKETCH_PALETTE.red;
    ctx.lineWidth = 2.5;
    ctx.setLineDash([10, 6]);
    ctx.beginPath();
    ctx.moveTo(x0, y0);
    ctx.lineTo(x1, y1);
    ctx.stroke();
    ctx.restore();
    return;
  }
  if (state.activeTool === 'eraser' && state.eraserCursor) {
    ctx.save();
    ctx.strokeStyle = SKETCH_PALETTE.red;
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.arc(state.eraserCursor[0], state.eraserCursor[1], 18, 0, Math.PI * 2);
    ctx.stroke();
    ctx.restore();
  }
}
