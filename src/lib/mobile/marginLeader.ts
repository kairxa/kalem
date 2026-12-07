export type MarginLeader =
  | { orient: 'v'; x: number; y1: number; y2: number; w?: number; kind: 'comment' | 'footnote' }
  | { orient: 'h'; x1: number; x2: number; y1: number; y2: number; kind: 'comment' | 'footnote' };

interface BoxRect {
  left: number;
  right: number;
  top: number;
  bottom: number;
  height: number;
}

export interface LeaderGeometryParams {
  coords: { top: number; bottom: number };
  sheetRect: BoxRect;
  bodyRect: BoxRect;
  proseRect: { left: number; right: number };
  cardRect: { top: number; bottom: number } | null;
  headRect: { top: number; bottom: number } | null;
  viewportHeight: number;
  isLand: boolean;
  isTablet: boolean;
  kind: 'comment' | 'footnote';
}

export interface AnchorScrollParams {
  coords: { top: number; bottom: number };
  sheetTop: number;
  scrollerTop: number;
  kbOpen: boolean;
  isTablet: boolean;
}

export function clipQuote(raw: string, max: number): string {
  const clean = raw.trim();
  if (clean.length <= max) return clean;
  const cut = clean.slice(0, max);
  const space = cut.lastIndexOf(' ');
  return `${(space > max * 0.5 ? cut.slice(0, space) : cut).trimEnd()}…`;
}

export function isSideBySideMargin(isLand: boolean, isTablet: boolean, sheetLeft: number, proseRight: number): boolean {
  return isLand || (isTablet && sheetLeft > proseRight + 8);
}

function isCardVisible(cardRect: { top: number; bottom: number } | null, bodyRect: BoxRect): boolean {
  return !!cardRect && cardRect.bottom > bodyRect.top + 8 && cardRect.top < bodyRect.bottom - 8;
}

export function computeLeaderGeometry(params: LeaderGeometryParams): MarginLeader | null {
  const { coords, sheetRect, bodyRect, proseRect, cardRect, headRect, viewportHeight, isLand, isTablet, kind } = params;
  if (sheetRect.height <= 0) return null;

  const visible = isCardVisible(cardRect, bodyRect);
  const anchorY = Math.round((coords.top + coords.bottom) / 2);

  if (isSideBySideMargin(isLand, isTablet, sheetRect.left, proseRect.right)) {
    if (!visible || !cardRect) return null;
    const cardY = Math.round(Math.max(bodyRect.top + 14, Math.min(bodyRect.bottom - 14, cardRect.top + 20)));
    const x1 = Math.round(Math.min(sheetRect.left - 12, proseRect.right + 10));
    const x2 = Math.round(sheetRect.left);
    if (anchorY < 16 || anchorY > viewportHeight - 16 || x2 - x1 < 8) return null;
    return { orient: 'h', x1, x2, y1: anchorY, y2: cardY, kind };
  }

  if (anchorY < 16 || coords.bottom >= Math.round(sheetRect.top) - 6) return null;
  if (!visible || !cardRect) return null;

  const x = Math.max(10, Math.round(proseRect.left - 12));
  if (isTablet) {
    const rawY = headRect ? (headRect.top + headRect.bottom) / 2 : cardRect.top + 16;
    const targetY = Math.round(Math.max(bodyRect.top + 10, Math.min(bodyRect.bottom - 10, rawY)));
    const elbowW = sheetRect.left > x + 16 ? Math.round(sheetRect.left - x) : undefined;
    return { orient: 'v', x, y1: anchorY, y2: targetY, w: elbowW, kind };
  }

  return { orient: 'v', x, y1: anchorY, y2: Math.round(sheetRect.top), kind };
}

export function computeAnchorScrollDelta(params: AnchorScrollParams): number | null {
  const { coords, sheetTop, scrollerTop, kbOpen, isTablet } = params;
  if (kbOpen) {
    const exposedH = sheetTop - scrollerTop;
    const lineH = Math.max(18, coords.bottom - coords.top);
    const desiredTop =
      exposedH <= 130
        ? scrollerTop + 8
        : exposedH > lineH + 24
          ? scrollerTop + Math.min(28, Math.max(12, Math.round((exposedH - lineH) / 2)))
          : scrollerTop + 10;
    const delta = coords.top - desiredTop;
    return Math.abs(delta) > 4 ? delta : null;
  }
  const desiredBottom = isTablet ? Math.min(sheetTop - 36, Math.round(sheetTop * 0.72)) : sheetTop - 32;
  if (coords.bottom > desiredBottom || coords.top < 48) {
    return coords.bottom - desiredBottom;
  }
  return null;
}
