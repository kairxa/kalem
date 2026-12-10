import type { SketchFrame } from '../ipc/types/SketchFrame';

export type Pt2 = [number, number];

const MAX_POLY_VERTICES = 16;

export function framePoly(f: SketchFrame): Pt2[] {
  if (f.poly && f.poly.length >= 3) {
    return f.poly.map(([x, y]) => [x, y]);
  }
  return [
    [f.x, f.y],
    [f.x + f.w, f.y],
    [f.x + f.w, f.y + f.h],
    [f.x, f.y + f.h],
  ];
}

function clipHalfPlane(
  poly: readonly Pt2[],
  p0x: number,
  p0y: number,
  nx: number,
  ny: number,
  offset: number,
): Pt2[] {
  if (poly.length < 3) return [];
  const out: Pt2[] = [];
  const n = poly.length;
  for (let i = 0; i < n; i++) {
    const a = poly[i];
    const b = poly[(i + 1) % n];
    const da = (a[0] - p0x) * nx + (a[1] - p0y) * ny - offset;
    const db = (b[0] - p0x) * nx + (b[1] - p0y) * ny - offset;
    const inA = da >= -1e-6;
    const inB = db >= -1e-6;
    if (inA) out.push(a);
    if (inA !== inB) {
      const denom = da - db;
      if (Math.abs(denom) > 1e-9) {
        const t = da / denom;
        out.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
      }
    }
  }
  return out;
}

function dedupeRounded(pts: readonly Pt2[]): Pt2[] {
  const dedup: Pt2[] = [];
  for (const [x, y] of pts) {
    const rx = Math.round(x);
    const ry = Math.round(y);
    const prev = dedup[dedup.length - 1];
    if (!prev || prev[0] !== rx || prev[1] !== ry) {
      dedup.push([rx, ry]);
    }
  }
  if (dedup.length > 1) {
    const first = dedup[0];
    const last = dedup[dedup.length - 1];
    if (first[0] === last[0] && first[1] === last[1]) {
      dedup.pop();
    }
  }
  return dedup;
}

function isConvexPoly(pts: readonly Pt2[]): boolean {
  const n = pts.length;
  if (n < 3) return false;
  let sign = 0;
  for (let i = 0; i < n; i++) {
    const a = pts[i];
    const b = pts[(i + 1) % n];
    const c = pts[(i + 2) % n];
    const cross = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
    if (cross !== 0) {
      const s = cross > 0 ? 1 : -1;
      if (sign === 0) sign = s;
      else if (sign !== s) return false;
    }
  }
  return sign !== 0;
}

function simplifyIntPoly(pts: readonly Pt2[]): Pt2[] {
  const dedup = dedupeRounded(pts);
  if (dedup.length < 3) return [];
  const clean: Pt2[] = [];
  const n = dedup.length;
  for (let i = 0; i < n; i++) {
    const prev = dedup[(i + n - 1) % n];
    const cur = dedup[i];
    const next = dedup[(i + 1) % n];
    const cross = (cur[0] - prev[0]) * (next[1] - cur[1]) - (cur[1] - prev[1]) * (next[0] - cur[0]);
    if (cross !== 0) {
      clean.push(cur);
    }
  }
  const finalPts = dedupeRounded(clean);
  if (finalPts.length < 3 || finalPts.length > MAX_POLY_VERTICES) return [];
  if (!isConvexPoly(finalPts)) return [];
  return finalPts;
}

function polyBoundsAndArea(pts: readonly Pt2[]): { x: number; y: number; w: number; h: number; area: number } | null {
  if (pts.length < 3) return null;
  let minX = pts[0][0];
  let maxX = pts[0][0];
  let minY = pts[0][1];
  let maxY = pts[0][1];
  let area2 = 0;
  for (let i = 0; i < pts.length; i++) {
    const [x1, y1] = pts[i];
    const [x2, y2] = pts[(i + 1) % pts.length];
    if (x1 < minX) minX = x1;
    if (x1 > maxX) maxX = x1;
    if (y1 < minY) minY = y1;
    if (y1 > maxY) maxY = y1;
    area2 += x1 * y2 - x2 * y1;
  }
  return { x: minX, y: minY, w: maxX - minX, h: maxY - minY, area: Math.abs(area2) * 0.5 };
}

function isAxisAlignedRect(pts: readonly Pt2[], x: number, y: number, w: number, h: number): boolean {
  if (pts.length !== 4) return false;
  const x2 = x + w;
  const y2 = y + h;
  return pts.every(([px, py]) => (px === x || px === x2) && (py === y || py === y2));
}

function pointInPoly(px: number, py: number, poly: readonly Pt2[]): boolean {
  let inside = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const [xi, yi] = poly[i];
    const [xj, yj] = poly[j];
    const crosses = yi > py !== yj > py && px < ((xj - xi) * (py - yi)) / (yj - yi) + xi;
    if (crosses) inside = !inside;
  }
  return inside;
}

function orient(ax: number, ay: number, bx: number, by: number, cx: number, cy: number): number {
  return (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
}

function onSegment(ax: number, ay: number, bx: number, by: number, px: number, py: number): boolean {
  return (
    px >= Math.min(ax, bx) - 1e-6 &&
    px <= Math.max(ax, bx) + 1e-6 &&
    py >= Math.min(ay, by) - 1e-6 &&
    py <= Math.max(ay, by) + 1e-6
  );
}

function segmentsIntersect(
  ax: number,
  ay: number,
  bx: number,
  by: number,
  cx: number,
  cy: number,
  dx: number,
  dy: number,
): boolean {
  const o1 = orient(ax, ay, bx, by, cx, cy);
  const o2 = orient(ax, ay, bx, by, dx, dy);
  const o3 = orient(cx, cy, dx, dy, ax, ay);
  const o4 = orient(cx, cy, dx, dy, bx, by);
  if ((o1 > 0 && o2 < 0 || o1 < 0 && o2 > 0) && (o3 > 0 && o4 < 0 || o3 < 0 && o4 > 0)) {
    return true;
  }
  if (Math.abs(o1) <= 1e-6 && onSegment(ax, ay, bx, by, cx, cy)) return true;
  if (Math.abs(o2) <= 1e-6 && onSegment(ax, ay, bx, by, dx, dy)) return true;
  if (Math.abs(o3) <= 1e-6 && onSegment(cx, cy, dx, dy, ax, ay)) return true;
  if (Math.abs(o4) <= 1e-6 && onSegment(cx, cy, dx, dy, bx, by)) return true;
  return false;
}

function segmentCrossesPoly(ax: number, ay: number, bx: number, by: number, poly: readonly Pt2[]): boolean {
  if (pointInPoly(ax, ay, poly) || pointInPoly(bx, by, poly)) return true;
  for (let i = 0; i < poly.length; i++) {
    const [cx, cy] = poly[i];
    const [dx, dy] = poly[(i + 1) % poly.length];
    if (segmentsIntersect(ax, ay, bx, by, cx, cy, dx, dy)) return true;
  }
  return false;
}

function buildPiece(
  pts: Pt2[],
  layer: SketchFrame['layer'],
  mintId: () => string,
  minDim: number,
  minArea: number,
): SketchFrame | null {
  const m = polyBoundsAndArea(pts);
  if (!m || m.w < minDim || m.h < minDim || m.area < minArea) return null;
  const frame: SketchFrame = {
    id: mintId(),
    layer,
    x: m.x,
    y: m.y,
    w: m.w,
    h: m.h,
  };
  if (!isAxisAlignedRect(pts, m.x, m.y, m.w, m.h)) {
    frame.poly = pts;
  }
  return frame;
}

export function splitPolyFrame(
  f: SketchFrame,
  x0: number,
  y0: number,
  x1: number,
  y1: number,
  gutter: number,
  mintId: () => string,
  minDim: number,
  minArea: number,
): { first: SketchFrame; second: SketchFrame } | null {
  const dx = x1 - x0;
  const dy = y1 - y0;
  const len = Math.hypot(dx, dy);
  if (len < 1) return null;
  const poly = framePoly(f);
  if (!isConvexPoly(poly)) return null;
  if (!segmentCrossesPoly(x0, y0, x1, y1, poly)) return null;
  const nx = -dy / len;
  const ny = dx / len;
  const hg = gutter * 0.5;
  const aPts = simplifyIntPoly(clipHalfPlane(poly, x0, y0, nx, ny, hg));
  const bPts = simplifyIntPoly(clipHalfPlane(poly, x0, y0, -nx, -ny, hg));
  const first = buildPiece(aPts, f.layer, mintId, minDim, minArea);
  const second = buildPiece(bPts, f.layer, mintId, minDim, minArea);
  if (!first || !second) return null;
  return { first, second };
}
