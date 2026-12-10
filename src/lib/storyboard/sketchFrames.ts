import type { SketchDoc } from '../ipc/types/SketchDoc';
import type { SketchFrame } from '../ipc/types/SketchFrame';
import type { SketchKind } from '../ipc/types/SketchKind';
import type { SketchLayerId } from '../ipc/types/SketchLayerId';
import type { SketchStroke } from '../ipc/types/SketchStroke';
import {
  canAddFrames,
  canAddStroke,
  canAddStrokes,
  newItemId,
  normalizeTombstones,
  VIEWBOX_MARGIN,
} from './sketch';
import { framePoly, splitPolyFrame } from './sketchPoly';
import { radiusAt } from './sketchRender';

const SAFE_MARGIN = 110;
const SNAP_DIST = 16;
const MIN_PANEL_SIZE = 40;
const MIN_SPLIT_HALF = 60;
const MIN_POLY_AREA = 2400;
export const H_GUTTER = 24;
export const V_GUTTER = 18;
const D_GUTTER = 20;

export interface PanelRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface KnifeCut {
  axis: 'h' | 'v' | 'd';
  x0: number;
  y0: number;
  x1: number;
  y1: number;
  gutter: number;
}

export interface SplitReplacement {
  original: SketchFrame;
  first: SketchFrame;
  second: SketchFrame;
}

function snapCoord(value: number, guides: readonly number[], dist = SNAP_DIST): number {
  let best = value;
  let bestDelta = dist + 1;
  for (const g of guides) {
    const d = Math.abs(value - g);
    if (d <= dist && d < bestDelta) {
      bestDelta = d;
      best = g;
    }
  }
  return Math.round(best);
}

export function snapPanelBox(
  x0: number,
  y0: number,
  x1: number,
  y1: number,
  vb: readonly [number, number],
  kind: SketchKind,
  existingFrames: readonly SketchFrame[],
  layers?: SketchDoc['layers'],
): PanelRect | null {
  const xGuides: number[] = [SAFE_MARGIN, vb[0] - SAFE_MARGIN];
  const yGuides: number[] = [SAFE_MARGIN, vb[1] - SAFE_MARGIN];
  if (kind === 'spread') {
    const mid = Math.floor(vb[0] / 2);
    xGuides.push(mid - Math.floor(V_GUTTER / 2), mid + Math.floor(V_GUTTER / 2), mid);
  }
  for (const f of existingFrames) {
    if (layers && !layers[f.layer].visible) continue;
    xGuides.push(f.x, f.x + f.w);
    yGuides.push(f.y, f.y + f.h);
  }

  const clampX = (v: number) => Math.max(-VIEWBOX_MARGIN, Math.min(vb[0] + VIEWBOX_MARGIN, v));
  const clampY = (v: number) => Math.max(-VIEWBOX_MARGIN, Math.min(vb[1] + VIEWBOX_MARGIN, v));

  const left = clampX(snapCoord(Math.min(x0, x1), xGuides));
  const right = clampX(snapCoord(Math.max(x0, x1), xGuides));
  const top = clampY(snapCoord(Math.min(y0, y1), yGuides));
  const bottom = clampY(snapCoord(Math.max(y0, y1), yGuides));

  const w = right - left;
  const h = bottom - top;
  if (w < MIN_PANEL_SIZE || h < MIN_PANEL_SIZE) return null;
  return { x: left, y: top, w, h };
}

const MAGNET_RAD = (4 * Math.PI) / 180;
const STEP_45 = Math.PI / 4;

export function snapKnifeLine(
  x0: number,
  y0: number,
  x1: number,
  y1: number,
  constrain45 = false,
): KnifeCut | null {
  let dx = x1 - x0;
  let dy = y1 - y0;
  const len = Math.hypot(dx, dy);
  if (len < 20) return null;
  const rawAngle = Math.atan2(dy, dx);
  const nearest45 = Math.round(rawAngle / STEP_45) * STEP_45;
  if (constrain45 || Math.abs(rawAngle - nearest45) <= MAGNET_RAD) {
    dx = Math.cos(nearest45) * len;
    dy = Math.sin(nearest45) * len;
    x1 = x0 + dx;
    y1 = y0 + dy;
  }
  const adx = Math.abs(dx);
  const ady = Math.abs(dy);
  if (ady <= adx * 0.08) {
    const y = Math.round((y0 + y1) * 0.5);
    return {
      axis: 'h',
      x0: Math.round(Math.min(x0, x1)),
      y0: y,
      x1: Math.round(Math.max(x0, x1)),
      y1: y,
      gutter: H_GUTTER,
    };
  }
  if (adx <= ady * 0.08) {
    const x = Math.round((x0 + x1) * 0.5);
    return {
      axis: 'v',
      x0: x,
      y0: Math.round(Math.min(y0, y1)),
      x1: x,
      y1: Math.round(Math.max(y0, y1)),
      gutter: V_GUTTER,
    };
  }
  return {
    axis: 'd',
    x0: Math.round(x0),
    y0: Math.round(y0),
    x1: Math.round(x1),
    y1: Math.round(y1),
    gutter: D_GUTTER,
  };
}

function splitRectFrame(
  f: SketchFrame,
  cut: KnifeCut,
  mintId: () => string,
): SplitReplacement | null {
  if (cut.axis === 'h') {
    const pos = cut.y0;
    if (pos <= f.y || pos >= f.y + f.h) return null;
    if (cut.x1 < f.x || cut.x0 > f.x + f.w) return null;
    const h1 = Math.round(pos - f.y - H_GUTTER / 2);
    const y2 = f.y + h1 + H_GUTTER;
    const h2 = f.y + f.h - y2;
    if (h1 < MIN_SPLIT_HALF || h2 < MIN_SPLIT_HALF) return null;
    return {
      original: f,
      first: { id: mintId(), layer: f.layer, x: f.x, y: f.y, w: f.w, h: h1 },
      second: { id: mintId(), layer: f.layer, x: f.x, y: y2, w: f.w, h: h2 },
    };
  }
  const pos = cut.x0;
  if (pos <= f.x || pos >= f.x + f.w) return null;
  if (cut.y1 < f.y || cut.y0 > f.y + f.h) return null;
  const w1 = Math.round(pos - f.x - V_GUTTER / 2);
  const x2 = f.x + w1 + V_GUTTER;
  const w2 = f.x + f.w - x2;
  if (w1 < MIN_SPLIT_HALF || w2 < MIN_SPLIT_HALF) return null;
  return {
    original: f,
    first: { id: mintId(), layer: f.layer, x: f.x, y: f.y, w: w1, h: f.h },
    second: { id: mintId(), layer: f.layer, x: x2, y: f.y, w: w2, h: f.h },
  };
}

export function computeGutterSplit(
  frames: readonly SketchFrame[],
  cut: KnifeCut,
  mintId: () => string = () => newItemId('f'),
  layers?: SketchDoc['layers'],
): SplitReplacement[] {
  const replacements: SplitReplacement[] = [];
  for (const f of frames) {
    if (layers && !layers[f.layer].visible) continue;
    if (cut.axis !== 'd' && !f.poly) {
      const rep = splitRectFrame(f, cut, mintId);
      if (rep) replacements.push(rep);
      continue;
    }
    const split = splitPolyFrame(
      f,
      cut.x0,
      cut.y0,
      cut.x1,
      cut.y1,
      cut.gutter,
      mintId,
      MIN_PANEL_SIZE,
      MIN_POLY_AREA,
    );
    if (split) {
      replacements.push({ original: f, first: split.first, second: split.second });
    }
  }
  return replacements;
}

function pointSegDist(px: number, py: number, ax: number, ay: number, bx: number, by: number): number {
  const dx = bx - ax;
  const dy = by - ay;
  const lenSq = dx * dx + dy * dy;
  if (lenSq <= 1e-9) return Math.hypot(px - ax, py - ay);
  const t = Math.max(0, Math.min(1, ((px - ax) * dx + (py - ay) * dy) / lenSq));
  return Math.hypot(px - (ax + t * dx), py - (ay + t * dy));
}

export function hitTestErase(
  sketch: SketchDoc,
  x: number,
  y: number,
  eraserRadius = 18,
): { strokes: SketchStroke[]; frames: SketchFrame[] } {
  const hitStrokes: SketchStroke[] = [];
  for (const s of sketch.strokes) {
    if (!sketch.layers[s.layer].visible) continue;
    let hit = false;
    if (s.pts.length === 1) {
      const [px, py, p] = s.pts[0];
      hit = Math.hypot(x - px, y - py) <= radiusAt(s.size, p) + eraserRadius;
    } else {
      for (let i = 1; i < s.pts.length; i++) {
        const [ax, ay, ap] = s.pts[i - 1];
        const [bx, by, bp] = s.pts[i];
        const r = Math.max(radiusAt(s.size, ap), radiusAt(s.size, bp));
        if (pointSegDist(x, y, ax, ay, bx, by) <= r + eraserRadius) {
          hit = true;
          break;
        }
      }
    }
    if (hit) hitStrokes.push(s);
  }

  const hitFrames: SketchFrame[] = [];
  const frameTol = eraserRadius + 6;
  for (const f of sketch.frames) {
    if (!sketch.layers[f.layer].visible) continue;
    const pts = framePoly(f);
    let minD = Infinity;
    for (let i = 0; i < pts.length; i++) {
      const [ax, ay] = pts[i];
      const [bx, by] = pts[(i + 1) % pts.length];
      minD = Math.min(minD, pointSegDist(x, y, ax, ay, bx, by));
    }
    if (minD <= frameTol) hitFrames.push(f);
  }

  return { strokes: hitStrokes, frames: hitFrames };
}

export type SketchCommand =
  | { kind: 'add_stroke'; stroke: SketchStroke }
  | { kind: 'add_frame'; frame: SketchFrame }
  | { kind: 'erase'; strokes: SketchStroke[]; frames: SketchFrame[] }
  | { kind: 'gutter_split'; splits: SplitReplacement[] }
  | { kind: 'clear_layer'; layer: SketchLayerId; strokes: SketchStroke[]; frames: SketchFrame[] }
  | {
      kind: 'layer_state';
      layer: SketchLayerId;
      before: { visible: boolean; opacity: number };
      after: { visible: boolean; opacity: number };
    };

function addTombstones(doc: SketchDoc, ids: readonly string[]): string[] {
  return normalizeTombstones([...doc.tombstones, ...ids]);
}

function removeById<T extends { id: string }>(list: readonly T[], ids: ReadonlySet<string>): T[] {
  return list.filter((x) => !ids.has(x.id));
}

function applyCommand(
  doc: SketchDoc,
  cmd: SketchCommand,
  mintId: (prefix: 's' | 'f') => string = newItemId,
): { doc: SketchDoc; cmd: SketchCommand } | null {
  switch (cmd.kind) {
    case 'add_stroke': {
      if (!canAddStroke(doc, cmd.stroke.pts.length)) return null;
      const stroke = doc.tombstones.includes(cmd.stroke.id)
        ? { ...cmd.stroke, id: mintId('s') }
        : cmd.stroke;
      return {
        doc: { ...doc, strokes: [...doc.strokes, stroke] },
        cmd: { kind: 'add_stroke', stroke },
      };
    }
    case 'add_frame': {
      if (!canAddFrames(doc, 1)) return null;
      const frame = doc.tombstones.includes(cmd.frame.id)
        ? { ...cmd.frame, id: mintId('f') }
        : cmd.frame;
      return {
        doc: { ...doc, frames: [...doc.frames, frame] },
        cmd: { kind: 'add_frame', frame },
      };
    }
    case 'erase': {
      const sIds = new Set(cmd.strokes.map((s) => s.id));
      const fIds = new Set(cmd.frames.map((f) => f.id));
      return {
        doc: {
          ...doc,
          strokes: removeById(doc.strokes, sIds),
          frames: removeById(doc.frames, fIds),
          tombstones: addTombstones(doc, [...sIds, ...fIds]),
        },
        cmd,
      };
    }
    case 'gutter_split': {
      if (!canAddFrames(doc, cmd.splits.length)) return null;
      const origIds = new Set(cmd.splits.map((s) => s.original.id));
      const nextSplits: SplitReplacement[] = cmd.splits.map((sp) => ({
        original: sp.original,
        first: doc.tombstones.includes(sp.first.id) ? { ...sp.first, id: mintId('f') } : sp.first,
        second: doc.tombstones.includes(sp.second.id) ? { ...sp.second, id: mintId('f') } : sp.second,
      }));
      const added = nextSplits.flatMap((sp) => [sp.first, sp.second]);
      return {
        doc: {
          ...doc,
          frames: [...removeById(doc.frames, origIds), ...added],
          tombstones: addTombstones(doc, [...origIds]),
        },
        cmd: { kind: 'gutter_split', splits: nextSplits },
      };
    }
    case 'clear_layer': {
      const sIds = new Set(cmd.strokes.map((s) => s.id));
      const fIds = new Set(cmd.frames.map((f) => f.id));
      return {
        doc: {
          ...doc,
          strokes: removeById(doc.strokes, sIds),
          frames: removeById(doc.frames, fIds),
          tombstones: addTombstones(doc, [...sIds, ...fIds]),
        },
        cmd,
      };
    }
    case 'layer_state':
      return {
        doc: {
          ...doc,
          layers: {
            ...doc.layers,
            [cmd.layer]: { ...cmd.after },
          },
        },
        cmd,
      };
  }
}

function undoCommand(
  doc: SketchDoc,
  cmd: SketchCommand,
  mintId: (prefix: 's' | 'f') => string = newItemId,
): { doc: SketchDoc; cmd: SketchCommand } | null {
  switch (cmd.kind) {
    case 'add_stroke': {
      const id = cmd.stroke.id;
      return {
        doc: {
          ...doc,
          strokes: doc.strokes.filter((s) => s.id !== id),
          tombstones: addTombstones(doc, [id]),
        },
        cmd,
      };
    }
    case 'add_frame': {
      const id = cmd.frame.id;
      return {
        doc: {
          ...doc,
          frames: doc.frames.filter((f) => f.id !== id),
          tombstones: addTombstones(doc, [id]),
        },
        cmd,
      };
    }
    case 'erase': {
      const addedPts = cmd.strokes.reduce((n, s) => n + s.pts.length, 0);
      if (
        (cmd.strokes.length > 0 && !canAddStrokes(doc, cmd.strokes.length, addedPts)) ||
        (cmd.frames.length > 0 && !canAddFrames(doc, cmd.frames.length))
      ) {
        return null;
      }
      const restoredStrokes = cmd.strokes.map((s) => ({ ...s, id: mintId('s') }));
      const restoredFrames = cmd.frames.map((f) => ({ ...f, id: mintId('f') }));
      return {
        doc: {
          ...doc,
          strokes: [...doc.strokes, ...restoredStrokes],
          frames: [...doc.frames, ...restoredFrames],
        },
        cmd: { kind: 'erase', strokes: restoredStrokes, frames: restoredFrames },
      };
    }
    case 'gutter_split': {
      const splitIds = new Set(cmd.splits.flatMap((sp) => [sp.first.id, sp.second.id]));
      const nextSplits: SplitReplacement[] = cmd.splits.map((sp) => ({
        original: { ...sp.original, id: mintId('f') },
        first: sp.first,
        second: sp.second,
      }));
      return {
        doc: {
          ...doc,
          frames: [...removeById(doc.frames, splitIds), ...nextSplits.map((sp) => sp.original)],
          tombstones: addTombstones(doc, [...splitIds]),
        },
        cmd: { kind: 'gutter_split', splits: nextSplits },
      };
    }
    case 'clear_layer': {
      const addedPts = cmd.strokes.reduce((n, s) => n + s.pts.length, 0);
      if (
        (cmd.strokes.length > 0 && !canAddStrokes(doc, cmd.strokes.length, addedPts)) ||
        (cmd.frames.length > 0 && !canAddFrames(doc, cmd.frames.length))
      ) {
        return null;
      }
      const restoredStrokes = cmd.strokes.map((s) => ({ ...s, id: mintId('s') }));
      const restoredFrames = cmd.frames.map((f) => ({ ...f, id: mintId('f') }));
      return {
        doc: {
          ...doc,
          strokes: [...doc.strokes, ...restoredStrokes],
          frames: [...doc.frames, ...restoredFrames],
        },
        cmd: {
          kind: 'clear_layer',
          layer: cmd.layer,
          strokes: restoredStrokes,
          frames: restoredFrames,
        },
      };
    }
    case 'layer_state':
      return {
        doc: {
          ...doc,
          layers: {
            ...doc.layers,
            [cmd.layer]: { ...cmd.before },
          },
        },
        cmd,
      };
  }
}

export class SketchHistory {
  #undo: SketchCommand[] = [];
  #redo: SketchCommand[] = [];

  get canUndo(): boolean {
    return this.#undo.length > 0;
  }

  get canRedo(): boolean {
    return this.#redo.length > 0;
  }

  clear(): void {
    this.#undo = [];
    this.#redo = [];
  }

  commit(
    doc: SketchDoc,
    cmd: SketchCommand,
    mintId: (prefix: 's' | 'f') => string = newItemId,
  ): SketchDoc | null {
    const res = applyCommand(doc, cmd, mintId);
    if (!res) return null;
    this.#undo.push(res.cmd);
    this.#redo = [];
    return res.doc;
  }

  undo(doc: SketchDoc, mintId: (prefix: 's' | 'f') => string = newItemId): SketchDoc | null {
    const cmd = this.#undo.pop();
    if (!cmd) return null;
    const res = undoCommand(doc, cmd, mintId);
    if (!res) {
      this.#undo.push(cmd);
      return null;
    }
    this.#redo.push(res.cmd);
    return res.doc;
  }

  redo(doc: SketchDoc, mintId: (prefix: 's' | 'f') => string = newItemId): SketchDoc | null {
    const cmd = this.#redo.pop();
    if (!cmd) return null;
    const res = applyCommand(doc, cmd, mintId);
    if (!res) {
      this.#redo.push(cmd);
      return null;
    }
    this.#undo.push(res.cmd);
    return res.doc;
  }
}
