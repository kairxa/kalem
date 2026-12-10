import type { SketchColor } from '../ipc/types/SketchColor';
import type { SketchDoc } from '../ipc/types/SketchDoc';
import type { SketchLayerId } from '../ipc/types/SketchLayerId';
import type { SketchSize } from '../ipc/types/SketchSize';
import { SKETCH_PALETTE } from './sketch';
import type { KnifeCut, PanelRect } from './sketchFrames';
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
    ctx.save();
    ctx.strokeStyle = SKETCH_PALETTE.red;
    ctx.lineWidth = 3;
    ctx.setLineDash([10, 6]);
    ctx.beginPath();
    if (state.knifePreview.axis === 'h') {
      ctx.moveTo(state.knifePreview.from, state.knifePreview.pos);
      ctx.lineTo(state.knifePreview.to, state.knifePreview.pos);
    } else {
      ctx.moveTo(state.knifePreview.pos, state.knifePreview.from);
      ctx.lineTo(state.knifePreview.pos, state.knifePreview.to);
    }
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
