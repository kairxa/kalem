import type { ComicFormat } from '../ipc/types/ComicFormat';
import type { SketchAspect } from '../ipc/types/SketchAspect';
import type { SketchColor } from '../ipc/types/SketchColor';
import type { SketchDoc } from '../ipc/types/SketchDoc';
import type { SketchKind } from '../ipc/types/SketchKind';

export const MAX_STROKES = 4_000;
const MAX_POINTS_PER_STROKE = 2_000;
export const MAX_TOTAL_POINTS = 50_000;
export const MAX_FRAMES = 128;
export const MAX_TOMBSTONES = 8_000;
export const VIEWBOX_MARGIN = 200;
export const RDP_EPSILON = 1.5;

export const SKETCH_PAPER = '#f8f6f1';
export const SKETCH_PAPER_DIM = '#e6e2d8';

export const SKETCH_PALETTE: Record<SketchColor, string> = {
  black: '#1b1a18',
  blue: '#3b82c4',
  gray: '#8a867e',
  red: '#c44536',
};

const SKETCH_REL_RE = /^_assets\/roughs\/(sk-[0-9a-f]{12})\.ksketch\.json$/;
const ROUGH_JPG_REL_RE = /^_assets\/roughs\/[^/\\]+\.jpg$/i;

export interface UnderlayRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export function isValidSketchRelPath(rel: string): boolean {
  return SKETCH_REL_RE.test(rel);
}

export function sketchStemFromRelPath(rel: string): string | null {
  const m = SKETCH_REL_RE.exec(rel);
  return m ? m[1] : null;
}

export function isValidRoughRelPath(rel: string): boolean {
  if (!ROUGH_JPG_REL_RE.test(rel)) return false;
  const leaf = rel.slice('_assets/roughs/'.length);
  return leaf.length > 4 && !leaf.startsWith('.') && !leaf.includes('..');
}

export function isValidRoughAssetRelPath(rel: string): boolean {
  return isValidRoughRelPath(rel) || isValidSketchRelPath(rel);
}

export function isSketchPath(path: string | null | undefined): boolean {
  if (!path) return false;
  return path.endsWith('.ksketch.json');
}

function expectedSketchVb(kind: SketchKind, aspect: SketchAspect): [number, number] {
  if (kind === 'spread') return aspect === 'comic_us' ? [2000, 1500] : [2000, 1414];
  return aspect === 'comic_us' ? [1000, 1500] : [1000, 1414];
}

export function aspectForFormat(format: ComicFormat): SketchAspect {
  return format === 'comic' ? 'comic_us' : 'manga_b5';
}

export function makeMonotonicId(
  prefix: 's' | 'f',
  epochMs: number,
  randBytes: Uint8Array | readonly number[],
): string {
  const msBig = BigInt(Math.max(0, Math.floor(epochMs))) & 0xffffffffffffn;
  const msHex = msBig.toString(16).padStart(12, '0');
  let randHex = '';
  for (let i = 0; i < 6; i++) {
    randHex += ((randBytes[i] ?? 0) & 0xff).toString(16).padStart(2, '0');
  }
  return `${prefix}-${msHex}${randHex}`;
}

let lastIdMs = 0;

export function newItemId(prefix: 's' | 'f'): string {
  const now = Date.now();
  const ms = now > lastIdMs ? now : ++lastIdMs;
  lastIdMs = ms;
  const bytes = new Uint8Array(6);
  if (typeof crypto !== 'undefined' && typeof crypto.getRandomValues === 'function') {
    crypto.getRandomValues(bytes);
  } else {
    for (let i = 0; i < 6; i++) bytes[i] = Math.floor(Math.random() * 256);
  }
  return makeMonotonicId(prefix, ms, bytes);
}

export function underlayRect(vbW: number, vbH: number, imgW: number, imgH: number): UnderlayRect {
  if (vbW <= 0 || vbH <= 0 || imgW <= 0 || imgH <= 0) {
    return { x: 0, y: 0, w: 0, h: 0 };
  }
  const scale = Math.min(vbW / imgW, vbH / imgH);
  const w = imgW * scale;
  const h = imgH * scale;
  return {
    x: (vbW - w) * 0.5,
    y: (vbH - h) * 0.5,
    w,
    h,
  };
}

function pointSegDistSq(px: number, py: number, ax: number, ay: number, bx: number, by: number): number {
  const dx = bx - ax;
  const dy = by - ay;
  const lenSq = dx * dx + dy * dy;
  if (lenSq <= 1e-9) {
    const ox = px - ax;
    const oy = py - ay;
    return ox * ox + oy * oy;
  }
  const t = Math.max(0, Math.min(1, ((px - ax) * dx + (py - ay) * dy) / lenSq));
  const cx = ax + t * dx;
  const cy = ay + t * dy;
  const ox = px - cx;
  const oy = py - cy;
  return ox * ox + oy * oy;
}

function rdpIndices(pts: readonly [number, number, number][], epsSq: number): number[] {
  const n = pts.length;
  if (n <= 2) return Array.from({ length: n }, (_, i) => i);
  const keep = new Uint8Array(n);
  keep[0] = 1;
  keep[n - 1] = 1;
  const stack: [number, number][] = [[0, n - 1]];
  while (stack.length > 0) {
    const [start, end] = stack.pop()!;
    let maxDistSq = -1;
    let maxIdx = -1;
    const [ax, ay] = pts[start];
    const [bx, by] = pts[end];
    for (let i = start + 1; i < end; i++) {
      const dSq = pointSegDistSq(pts[i][0], pts[i][1], ax, ay, bx, by);
      if (dSq > maxDistSq) {
        maxDistSq = dSq;
        maxIdx = i;
      }
    }
    if (maxDistSq > epsSq && maxIdx > start && maxIdx < end) {
      keep[maxIdx] = 1;
      stack.push([start, maxIdx], [maxIdx, end]);
    }
  }
  const out: number[] = [];
  for (let i = 0; i < n; i++) if (keep[i]) out.push(i);
  return out;
}

export function decimateRdp(
  pts: readonly [number, number, number][],
  vb: readonly [number, number],
  epsilon = RDP_EPSILON,
): [number, number, number][] {
  if (!pts.length) return [];
  const clampPt = ([x, y, p]: readonly [number, number, number]): [number, number, number] => [
    Math.max(-VIEWBOX_MARGIN, Math.min(vb[0] + VIEWBOX_MARGIN, Math.round(x))),
    Math.max(-VIEWBOX_MARGIN, Math.min(vb[1] + VIEWBOX_MARGIN, Math.round(y))),
    Math.max(1, Math.min(255, Math.round(p))),
  ];
  const clamped = pts.map(clampPt);
  if (clamped.length <= 2) return clamped;
  const indices = rdpIndices(clamped, epsilon * epsilon);
  let out = indices.map((i) => clamped[i]);
  if (out.length > MAX_POINTS_PER_STROKE) {
    const sampled: [number, number, number][] = [];
    const step = (out.length - 1) / (MAX_POINTS_PER_STROKE - 1);
    for (let i = 0; i < MAX_POINTS_PER_STROKE; i++) {
      sampled.push(out[Math.round(i * step)]);
    }
    out = sampled;
  }
  return out;
}

function totalSketchPoints(sketch: SketchDoc): number {
  let sum = 0;
  for (const s of sketch.strokes) sum += s.pts.length;
  return sum;
}

export function canAddStroke(sketch: SketchDoc, pointCount: number): boolean {
  if (pointCount < 1 || pointCount > MAX_POINTS_PER_STROKE) return false;
  if (sketch.strokes.length + 1 > MAX_STROKES) return false;
  if (totalSketchPoints(sketch) + pointCount > MAX_TOTAL_POINTS) return false;
  return true;
}

export function canAddStrokes(
  sketch: SketchDoc,
  strokeCount: number,
  totalPoints: number,
): boolean {
  if (sketch.strokes.length + strokeCount > MAX_STROKES) return false;
  if (totalSketchPoints(sketch) + totalPoints > MAX_TOTAL_POINTS) return false;
  return true;
}

export function canAddFrames(sketch: SketchDoc, delta: number): boolean {
  return sketch.frames.length + delta <= MAX_FRAMES;
}

export function normalizeTombstones(list: readonly string[]): string[] {
  const unique = [...new Set(list)];
  if (unique.length > MAX_TOMBSTONES) {
    unique.sort((a, b) => {
      const ta = a.slice(2);
      const tb = b.slice(2);
      if (ta !== tb) return ta < tb ? -1 : 1;
      return a < b ? -1 : a > b ? 1 : 0;
    });
    unique.splice(0, unique.length - MAX_TOMBSTONES);
  }
  return unique.sort();
}

export function createEmptySketchDoc(
  kind: SketchKind,
  aspect: SketchAspect,
  underlay: string | null = null,
): SketchDoc {
  return {
    v: 1,
    id: '',
    kind,
    aspect,
    vb: expectedSketchVb(kind, aspect),
    underlay,
    underlay_opacity: 25,
    underlay_visible: true,
    underlay_rev: underlay ? 1 : 0,
    layers: {
      rough: { visible: true, opacity: 70 },
      ink: { visible: true, opacity: 100 },
    },
    strokes: [],
    frames: [],
    tombstones: [],
  };
}

export function cloneSketchDoc(sketch: SketchDoc): SketchDoc {
  return {
    v: sketch.v,
    id: sketch.id,
    kind: sketch.kind,
    aspect: sketch.aspect,
    vb: [sketch.vb[0], sketch.vb[1]],
    underlay: sketch.underlay,
    underlay_opacity: sketch.underlay_opacity,
    underlay_visible: sketch.underlay_visible,
    underlay_rev: sketch.underlay_rev,
    layers: {
      rough: { ...sketch.layers.rough },
      ink: { ...sketch.layers.ink },
    },
    strokes: sketch.strokes.map((s) => ({
      id: s.id,
      layer: s.layer,
      color: s.color,
      size: s.size,
      pts: s.pts.map(([x, y, p]) => [x, y, p] as [number, number, number]),
    })),
    frames: sketch.frames.map((f) => ({
      ...f,
      ...(f.poly ? { poly: f.poly.map(([x, y]) => [x, y] as [number, number]) } : {}),
    })),
    tombstones: [...sketch.tombstones],
  };
}

export function canonicalSketchHash(sketch: SketchDoc): string {
  const normalized: SketchDoc = {
    ...sketch,
    tombstones: normalizeTombstones(sketch.tombstones),
  };
  const str = JSON.stringify(normalized);
  let h1 = 0x811c9dc5;
  let h2 = 0x9e3779b9;
  for (let i = 0; i < str.length; i++) {
    const ch = str.charCodeAt(i);
    h1 ^= ch;
    h1 = Math.imul(h1, 0x01000193);
    h2 ^= ch + (i & 0xff);
    h2 = Math.imul(h2, 0x85ebca6b);
  }
  return `${(h1 >>> 0).toString(16).padStart(8, '0')}${(h2 >>> 0).toString(16).padStart(8, '0')}`;
}
