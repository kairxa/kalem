import type { SketchColor } from '../ipc/types/SketchColor';
import type { SketchDoc } from '../ipc/types/SketchDoc';
import type { SketchFrame } from '../ipc/types/SketchFrame';
import type { SketchSize } from '../ipc/types/SketchSize';
import type { SketchStroke } from '../ipc/types/SketchStroke';
import { MAX_FRAMES, MAX_STROKES, MAX_TOTAL_POINTS, SKETCH_PALETTE, SKETCH_PAPER, underlayRect } from './sketch';

const FRAME_STROKE_WIDTH = 3.5;
const FRAME_COLOR_HEX = SKETCH_PALETTE.black;
const GUIDE_COLOR_HEX = SKETCH_PALETTE.gray;
const BLUE_PENCIL_BLACK_LUMA = (0.299 * 27 + 0.587 * 26 + 0.114 * 24) / 255;
const CAP_STEPS = 6;
const EPS = 1e-6;

export type StrokeShape =
  | { kind: 'empty' }
  | { kind: 'circle'; cx: number; cy: number; r: number }
  | { kind: 'polygon'; vertices: [number, number][] };

function colorHex(color: SketchColor): string {
  return SKETCH_PALETTE[color] ?? SKETCH_PALETTE.black;
}

function bluePencilHex(color: SketchColor): string {
  const hex = colorHex(color);
  const r = Number.parseInt(hex.slice(1, 3), 16);
  const g = Number.parseInt(hex.slice(3, 5), 16);
  const b = Number.parseInt(hex.slice(5, 7), 16);
  const y = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
  const t = Math.max(0, Math.min(1, (y - BLUE_PENCIL_BLACK_LUMA) / (1 - BLUE_PENCIL_BLACK_LUMA)));
  const outR = Math.round(43 + 212 * t).toString(16).padStart(2, '0');
  const outG = Math.round(127 + 128 * t).toString(16).padStart(2, '0');
  return `#${outR}${outG}ff`;
}

function baseRadius(size: SketchSize): number {
  switch (size) {
    case 'fine':
      return 2.0;
    case 'med':
      return 4.5;
    case 'bold':
      return 9.0;
    default:
      return 4.5;
  }
}

export function radiusAt(size: SketchSize, pressure: number): number {
  const p = Math.max(1, Math.min(255, pressure));
  return baseRadius(size) * (0.35 + 0.95 * (p / 255.0));
}

function unitVec(dx: number, dy: number): [number, number] {
  const len = Math.hypot(dx, dy);
  return len > EPS ? [dx / len, dy / len] : [1.0, 0.0];
}

function cleanRibbonPoints(
  pts: readonly [number, number, number][],
  size: SketchSize,
): [number, number, number][] {
  const clean: [number, number, number][] = [];
  for (const pt of pts) {
    if (!Array.isArray(pt) || pt.length < 3) continue;
    const x = Number(pt[0]);
    const y = Number(pt[1]);
    const p = Number(pt[2]);
    if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(p)) continue;
    const r = radiusAt(size, p);
    const last = clean[clean.length - 1];
    if (last && (x - last[0]) ** 2 + (y - last[1]) ** 2 < EPS * EPS) {
      if (r > last[2]) last[2] = r;
      continue;
    }
    clean.push([x, y, r]);
  }
  return clean;
}

function tangentAt(clean: readonly [number, number, number][], i: number): [number, number] {
  const n = clean.length;
  if (i === 0) return unitVec(clean[1][0] - clean[0][0], clean[1][1] - clean[0][1]);
  if (i === n - 1) return unitVec(clean[n - 1][0] - clean[n - 2][0], clean[n - 1][1] - clean[n - 2][1]);
  const [ix, iy] = unitVec(clean[i][0] - clean[i - 1][0], clean[i][1] - clean[i - 1][1]);
  const [ox, oy] = unitVec(clean[i + 1][0] - clean[i][0], clean[i + 1][1] - clean[i][1]);
  const slen = Math.hypot(ix + ox, iy + oy);
  return slen > EPS ? [(ix + ox) / slen, (iy + oy) / slen] : [ox, oy];
}

function pushCapArc(poly: [number, number][], center: [number, number, number], startAngle: number): void {
  for (let step = 1; step < CAP_STEPS; step++) {
    const theta = startAngle - (Math.PI * step) / CAP_STEPS;
    poly.push([center[0] + Math.cos(theta) * center[2], center[1] + Math.sin(theta) * center[2]]);
  }
}

export function strokeRibbonPolygon(
  pts: readonly [number, number, number][],
  size: SketchSize,
): StrokeShape {
  if (!pts.length) return { kind: 'empty' };
  const clean = cleanRibbonPoints(pts, size);
  if (!clean.length) return { kind: 'empty' };
  if (clean.length === 1) {
    return { kind: 'circle', cx: clean[0][0], cy: clean[0][1], r: clean[0][2] };
  }

  const left: [number, number][] = [];
  const right: [number, number][] = [];
  const normals: [number, number][] = [];
  for (let i = 0; i < clean.length; i++) {
    const [tx, ty] = tangentAt(clean, i);
    const nx = -ty;
    const ny = tx;
    const r = clean[i][2];
    normals.push([nx, ny]);
    left.push([clean[i][0] + nx * r, clean[i][1] + ny * r]);
    right.push([clean[i][0] - nx * r, clean[i][1] - ny * r]);
  }

  const poly: [number, number][] = [...left];
  const last = clean.length - 1;
  pushCapArc(poly, clean[last], Math.atan2(normals[last][1], normals[last][0]));
  for (let i = right.length - 1; i >= 0; i--) poly.push(right[i]);
  pushCapArc(poly, clean[0], Math.atan2(-normals[0][1], -normals[0][0]));
  return { kind: 'polygon', vertices: poly };
}

function fmtQ1(v: number): string {
  const tenths = Math.round(v * 10);
  if (tenths === 0) return '0';
  const sign = tenths < 0 ? '-' : '';
  const abs = Math.abs(tenths);
  const whole = Math.floor(abs / 10);
  const frac = abs % 10;
  return frac === 0 ? `${sign}${whole}` : `${sign}${whole}.${frac}`;
}

function isFinitePoly(poly: unknown): poly is readonly [number, number][] {
  return (
    Array.isArray(poly) &&
    poly.length >= 3 &&
    poly.every(
      (pt) => Array.isArray(pt) && pt.length >= 2 && Number.isFinite(Number(pt[0])) && Number.isFinite(Number(pt[1])),
    )
  );
}

function renderSvgFrame(f: SketchFrame): string {
  if (isFinitePoly(f.poly)) {
    const pts = f.poly.map(([px, py]) => `${fmtQ1(Number(px))},${fmtQ1(Number(py))}`).join(' ');
    return `<polygon points="${pts}" fill="none" stroke="${FRAME_COLOR_HEX}" stroke-width="${FRAME_STROKE_WIDTH}" stroke-linejoin="miter"/>`;
  }
  const x = Number(f.x);
  const y = Number(f.y);
  const w = Number(f.w);
  const h = Number(f.h);
  if (!Number.isFinite(x) || !Number.isFinite(y) || !Number.isFinite(w) || !Number.isFinite(h) || w <= 0 || h <= 0) {
    return '';
  }
  return `<rect x="${fmtQ1(x)}" y="${fmtQ1(y)}" width="${fmtQ1(w)}" height="${fmtQ1(h)}" fill="none" stroke="${FRAME_COLOR_HEX}" stroke-width="${FRAME_STROKE_WIDTH}"/>`;
}

function renderSvgLayer(
  strokes: readonly SketchStroke[],
  frames: readonly SketchFrame[],
  opacity: number,
  bluePencil = false,
): string {
  if (!strokes.length && !frames.length) return '';
  let out = opacity < 100 ? `<g opacity="${(opacity / 100).toFixed(2)}">` : '<g>';
  for (const s of strokes) {
    const hex = bluePencil ? bluePencilHex(s.color) : colorHex(s.color);
    const shape = strokeRibbonPolygon(s.pts, s.size);
    if (shape.kind === 'circle') {
      out += `<circle cx="${fmtQ1(shape.cx)}" cy="${fmtQ1(shape.cy)}" r="${fmtQ1(shape.r)}" fill="${hex}"/>`;
    } else if (shape.kind === 'polygon') {
      let d = 'M';
      for (let i = 0; i < shape.vertices.length; i++) {
        if (i > 0) d += 'L';
        d += `${fmtQ1(shape.vertices[i][0])} ${fmtQ1(shape.vertices[i][1])}`;
      }
      out += `<path d="${d}Z" fill="${hex}" fill-rule="nonzero"/>`;
    }
  }
  for (const f of frames) {
    out += renderSvgFrame(f);
  }
  out += '</g>';
  return out;
}

function renderSvgGuides(vbW: number, vbH: number, kind: SketchDoc['kind']): string {
  const trim = 60;
  const safe = 110;
  if (vbW <= trim * 2 || vbH <= trim * 2) return '';
  let out = `<g opacity="0.22"><rect x="${trim}" y="${trim}" width="${vbW - trim * 2}" height="${vbH - trim * 2}" fill="none" stroke="${GUIDE_COLOR_HEX}" stroke-width="1.5"/>`;
  if (vbW > safe * 2 && vbH > safe * 2) {
    out += `<rect x="${safe}" y="${safe}" width="${vbW - safe * 2}" height="${vbH - safe * 2}" fill="none" stroke="${GUIDE_COLOR_HEX}" stroke-width="1"/>`;
  }
  if (kind === 'spread') {
    const mid = Math.floor(vbW / 2);
    out += `<path d="M${mid} 0L${mid} ${vbH}" fill="none" stroke="${GUIDE_COLOR_HEX}" stroke-width="1.5"/>`;
  }
  return `${out}</g>`;
}

export function renderSketchSvg(
  sketch: SketchDoc,
  opts: { includeGuides?: boolean; paperColor?: string | null; bluePencil?: boolean } = {},
): string {
  const vbW = Number(sketch.vb[0]);
  const vbH = Number(sketch.vb[1]);
  if (!Number.isFinite(vbW) || !Number.isFinite(vbH) || vbW <= 0 || vbH <= 0) {
    return '<svg xmlns="http://www.w3.org/2000/svg"></svg>';
  }
  let out = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${vbW} ${vbH}">`;
  if (opts.paperColor) {
    out += `<rect x="0" y="0" width="${vbW}" height="${vbH}" fill="${opts.paperColor}"/>`;
  }
  if (opts.includeGuides) out += renderSvgGuides(vbW, vbH, sketch.kind);
  if (sketch.layers.rough.visible && sketch.layers.rough.opacity > 0) {
    out += renderSvgLayer(
      sketch.strokes.filter((s) => s.layer === 'rough'),
      sketch.frames.filter((f) => f.layer === 'rough'),
      sketch.layers.rough.opacity,
      opts.bluePencil ?? false,
    );
  }
  if (sketch.layers.ink.visible && sketch.layers.ink.opacity > 0) {
    out += renderSvgLayer(
      sketch.strokes.filter((s) => s.layer === 'ink'),
      sketch.frames.filter((f) => f.layer === 'ink'),
      sketch.layers.ink.opacity,
    );
  }
  return `${out}</svg>`;
}

export function sketchToSvgDataUri(sketch: SketchDoc, paperColor = SKETCH_PAPER): string {
  const svg = renderSketchSvg(sketch, { includeGuides: false, paperColor });
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

export function drawStrokeToCanvas(
  ctx: CanvasRenderingContext2D,
  pts: readonly [number, number, number][],
  color: SketchColor,
  size: SketchSize,
): void {
  const shape = strokeRibbonPolygon(pts, size);
  if (shape.kind === 'empty') return;
  ctx.fillStyle = colorHex(color);
  ctx.beginPath();
  if (shape.kind === 'circle') {
    ctx.arc(shape.cx, shape.cy, shape.r, 0, Math.PI * 2);
  } else {
    ctx.moveTo(shape.vertices[0][0], shape.vertices[0][1]);
    for (let i = 1; i < shape.vertices.length; i++) {
      ctx.lineTo(shape.vertices[i][0], shape.vertices[i][1]);
    }
    ctx.closePath();
  }
  ctx.fill('nonzero');
}

export interface CanvasRenderOptions {
  paperColor: string;
  showGuides: boolean;
  underlayImage: HTMLImageElement | null;
}

function drawLayerToCanvas(
  ctx: CanvasRenderingContext2D,
  strokes: readonly SketchStroke[],
  frames: readonly SketchFrame[],
  opacity: number,
): void {
  if (!strokes.length && !frames.length) return;
  ctx.save();
  ctx.globalAlpha = Math.max(0, Math.min(1, opacity / 100));
  for (const s of strokes) {
    drawStrokeToCanvas(ctx, s.pts, s.color, s.size);
  }
  if (frames.length) {
    ctx.strokeStyle = FRAME_COLOR_HEX;
    ctx.lineWidth = FRAME_STROKE_WIDTH;
    ctx.lineJoin = 'miter';
    for (const f of frames) {
      if (f.poly && f.poly.length >= 3) {
        ctx.beginPath();
        ctx.moveTo(f.poly[0][0], f.poly[0][1]);
        for (let i = 1; i < f.poly.length; i++) {
          ctx.lineTo(f.poly[i][0], f.poly[i][1]);
        }
        ctx.closePath();
        ctx.stroke();
      } else {
        ctx.strokeRect(f.x, f.y, f.w, f.h);
      }
    }
  }
  ctx.restore();
}

function isValidPreviewShape(parsed: Partial<SketchDoc>): parsed is SketchDoc {
  if (parsed?.v !== 1 || !Array.isArray(parsed.vb) || parsed.vb.length !== 2) return false;
  const vbW = Number(parsed.vb[0]);
  const vbH = Number(parsed.vb[1]);
  if (!Number.isFinite(vbW) || !Number.isFinite(vbH) || vbW <= 0 || vbH <= 0) return false;
  if (!parsed.layers?.rough || !parsed.layers?.ink) return false;
  if (!Array.isArray(parsed.strokes) || !Array.isArray(parsed.frames)) return false;
  return parsed.strokes.length <= MAX_STROKES && parsed.frames.length <= MAX_FRAMES;
}

function previewPointsWithinCap(strokes: readonly SketchStroke[]): boolean {
  let totalPts = 0;
  for (const s of strokes) {
    if (!s || !Array.isArray(s.pts)) return false;
    totalPts += s.pts.length;
    if (totalPts > MAX_TOTAL_POINTS) return false;
  }
  return true;
}

export function parseSketchPreview(
  raw: string | null,
): { uri: string; strokes: number; frames: number } | null {
  if (!raw) return null;
  try {
    const parsed = JSON.parse(raw) as Partial<SketchDoc>;
    if (!isValidPreviewShape(parsed) || !previewPointsWithinCap(parsed.strokes)) return null;
    return {
      uri: sketchToSvgDataUri(parsed),
      strokes: parsed.strokes.length,
      frames: parsed.frames.length,
    };
  } catch {
    return null;
  }
}

function drawCanvasUnderlay(
  ctx: CanvasRenderingContext2D,
  vbW: number,
  vbH: number,
  sketch: SketchDoc,
  img: HTMLImageElement | null,
): void {
  if (!img || img.naturalWidth <= 0 || img.naturalHeight <= 0) return;
  if (!sketch.underlay || !sketch.underlay_visible || sketch.underlay_opacity <= 0) return;
  const r = underlayRect(vbW, vbH, img.naturalWidth, img.naturalHeight);
  ctx.save();
  ctx.globalAlpha = Math.max(0, Math.min(1, sketch.underlay_opacity / 100));
  ctx.drawImage(img, r.x, r.y, r.w, r.h);
  ctx.restore();
}

function drawCanvasGuides(
  ctx: CanvasRenderingContext2D,
  vbW: number,
  vbH: number,
  kind: SketchDoc['kind'],
): void {
  const trim = 60;
  const safe = 110;
  if (vbW <= trim * 2 || vbH <= trim * 2) return;
  ctx.save();
  ctx.globalAlpha = 0.22;
  ctx.strokeStyle = GUIDE_COLOR_HEX;
  ctx.lineWidth = 1.5;
  ctx.strokeRect(trim, trim, vbW - trim * 2, vbH - trim * 2);
  if (vbW > safe * 2 && vbH > safe * 2) {
    ctx.lineWidth = 1;
    ctx.setLineDash([8, 6]);
    ctx.strokeRect(safe, safe, vbW - safe * 2, vbH - safe * 2);
    ctx.setLineDash([]);
  }
  if (kind === 'spread') {
    const mid = Math.floor(vbW / 2);
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    ctx.moveTo(mid, 0);
    ctx.lineTo(mid, vbH);
    ctx.stroke();
  }
  ctx.restore();
}

export function renderSketchToCanvas(
  ctx: CanvasRenderingContext2D,
  canvasWidth: number,
  canvasHeight: number,
  sketch: SketchDoc,
  opts: CanvasRenderOptions,
): void {
  const [vbW, vbH] = sketch.vb;
  if (vbW <= 0 || vbH <= 0 || canvasWidth <= 0 || canvasHeight <= 0) return;

  ctx.setTransform(canvasWidth / vbW, 0, 0, canvasHeight / vbH, 0, 0);
  ctx.clearRect(0, 0, vbW, vbH);
  ctx.fillStyle = opts.paperColor;
  ctx.fillRect(0, 0, vbW, vbH);

  drawCanvasUnderlay(ctx, vbW, vbH, sketch, opts.underlayImage);
  if (opts.showGuides) drawCanvasGuides(ctx, vbW, vbH, sketch.kind);

  for (const layerId of ['rough', 'ink'] as const) {
    const layer = sketch.layers[layerId];
    if (layer.visible && layer.opacity > 0) {
      drawLayerToCanvas(
        ctx,
        sketch.strokes.filter((s) => s.layer === layerId),
        sketch.frames.filter((f) => f.layer === layerId),
        layer.opacity,
      );
    }
  }
}
