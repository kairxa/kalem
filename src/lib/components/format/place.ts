export const GAP = 10;
export const GAP_MIN = 6;
export const GAP_MAX = 12;
export const EDGE = 8;

export const BUBBLE_H = 28;
export const BUBBLE_H_TOUCH = 48;
export function bubbleWidth(buttons: number, separators: number, touch = false): number {
  const children = buttons + separators;
  if (touch) {
    return 2 + 8 + buttons * 44 + separators * 7 + Math.max(0, children - 1) * 2;
  }
  return 2 + 6 + buttons * 28 + separators * 7 + Math.max(0, children - 1);
}

export interface PlaceInput {
  first: { left: number; right: number; top: number; bottom?: number };
  pitch?: number;
  lastBottom: number;
  width: number;
  height: number;
  viewport: { width: number; height: number };
  minTop: number;
  minLeft?: number;
  maxRight?: number;
  preferBelow?: boolean;
}

export interface Placement {
  left: number;
  top: number;
  below: boolean;
}

const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));

export function placeBubble(i: PlaceInput): Placement | null {
  if (i.lastBottom <= i.minTop || i.first.top >= i.viewport.height) return null;
  const centre = (i.first.left + i.first.right) / 2;
  const lo = Math.max(EDGE, i.minLeft ?? EDGE);
  const hi = Math.min(i.viewport.width - EDGE, i.maxRight ?? i.viewport.width - EDGE);
  const left = clamp(centre - i.width / 2, lo, Math.max(lo, hi - i.width));
  const below = i.lastBottom + GAP;
  if (i.preferBelow && below + i.height <= i.viewport.height - EDGE) {
    return { left, top: Math.max(i.minTop + EDGE, below), below: true };
  }
  let bottom = i.first.top - GAP;
  if (i.pitch && i.first.bottom !== undefined) {
    const lineAbove = (i.first.top + i.first.bottom) / 2 - i.pitch;
    bottom = clamp(lineAbove + i.height / 2, i.first.top - GAP_MAX, i.first.top - GAP_MIN);
  }
  const above = bottom - i.height;
  if (above >= i.minTop + EDGE) return { left, top: above, below: false };
  return { left, top: clamp(below, i.minTop + EDGE, Math.max(i.minTop + EDGE, i.viewport.height - i.height - EDGE)), below: true };
}

export const HINT_GAP = 6;
export const HINT_H = 46;

export function placeHint(bubble: Placement, i: { lastBottom: number; height: number; viewport: { height: number } }): { below: boolean; top: number | null } {
  const under = bubble.below ? bubble.top + i.height + HINT_GAP : i.lastBottom + HINT_GAP;
  if (under + HINT_H <= i.viewport.height - EDGE) return { below: true, top: under };
  return { below: false, top: null };
}

export interface MenuAnchor {
  x: number;
  y: number;
  above?: number;
}

export function placeMenu(at: MenuAnchor, size: { width: number; height: number }, viewport: { width: number; height: number }): { left: number; top: number } {
  const left = clamp(at.x, EDGE, Math.max(EDGE, viewport.width - size.width - EDGE));
  const maxTop = Math.max(EDGE, viewport.height - size.height - EDGE);
  if (at.y + size.height <= viewport.height - EDGE) return { left, top: clamp(at.y, EDGE, maxTop) };
  const flipped = (at.above ?? at.y) - size.height;
  if (flipped >= EDGE && flipped <= maxTop) return { left, top: flipped };
  return { left, top: maxTop };
}
