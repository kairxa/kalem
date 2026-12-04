export const NOTE_GAP = 22;
export const LINE_OFFSET = 12;
export const TITLE_OFFSET = 4;
export const HEADER_Y = 9;
export const METER_GAP = 24;
export const TITLE_DOT = 0.55;
export const LEAD_IN = 6;
export const LEAD_OUT = 6;
export const LEAD_RUN = 8;

export type AnchorAlign = 'title' | 'line';

export function anchorTarget(align: AnchorAlign, line: { top: number; height: number }): { want: number; anchorY: number } {
  if (align === 'title') return { want: line.top + TITLE_OFFSET, anchorY: line.top + line.height * TITLE_DOT };
  const middle = line.top + line.height / 2;
  return { want: middle - LINE_OFFSET, anchorY: middle };
}

export interface NoteBox {
  id: string;
  order: number;
  want: number;
  anchorY: number;
  height: number;
  pinned?: boolean;
  belowFold?: boolean;
}

export interface LayoutBounds {
  floor: number;
  ceil: number;
  gap?: number;
}

export interface NotePlace {
  id: string;
  top: number;
  anchorY: number;
  hidden: boolean;
  natural: number;
}

export function layoutNotes(notes: readonly NoteBox[], bounds: LayoutBounds): NotePlace[] {
  const gap = bounds.gap ?? NOTE_GAP;
  const items = notes
    .map((n, i) => ({ n, i, top: n.want, natural: n.want, hidden: false }))
    .sort((a, b) => a.n.order - b.n.order || a.i - b.i);

  let floor = bounds.floor;
  for (const it of items) {
    it.top = it.natural = it.n.pinned ? it.n.want : Math.max(it.n.want, floor);
    floor = Math.max(floor, it.top + it.n.height + gap);
  }

  let ceil = bounds.ceil;
  for (let k = items.length - 1; k >= 0; k--) {
    const it = items[k];
    if (it.n.belowFold && !it.n.pinned) continue;
    if (!it.n.pinned && it.top + it.n.height > ceil) it.top = ceil - it.n.height;
    ceil = Math.min(ceil, it.top - gap);
  }

  floor = bounds.floor;
  for (const it of items) {
    if (!it.n.pinned && it.top < floor - 0.5) {
      it.hidden = true;
      continue;
    }
    floor = Math.max(floor, it.top + it.n.height + gap);
  }

  return items.map(({ n, top, natural, hidden }) => ({ id: n.id, top, anchorY: n.anchorY, hidden, natural }));
}

export function leaderPath(anchorY: number, top: number, width: number, headerY = HEADER_Y): string {
  const x0 = LEAD_IN;
  const x1 = width - LEAD_OUT;
  const xLeft = x0 + LEAD_RUN;
  const xRight = x1 - LEAD_RUN;
  const targetY = top + headerY;
  const dy = targetY - anchorY;
  if (dy > 28 && xRight > xLeft) {
    const knee = Math.min(dy, xRight - xLeft);
    return `M${x0} ${anchorY} H${xLeft} V${targetY - knee} L${xRight} ${targetY} H${x1}`;
  }
  return `M${x0} ${anchorY} H${xLeft} L${xRight} ${targetY} H${x1}`;
}
