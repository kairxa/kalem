interface PopoverAnchor {
  left: number;
  right: number;
  top: number;
  bottom: number;
}

interface PopoverPlacement {
  left: number;
  width: number;
  top: string;
  bottom: string;
  maxH: number;
}

interface PlacementOptions {
  anchor: PopoverAnchor | null;
  viewportW: number;
  viewportH: number;
  maxW: number;
  maxH: number;
  titlebarH: number;
  isCompact: boolean;
  form: string;
  kbOffsetPx: number;
  fullWidthOnCompactPortrait: boolean;
  compactMaxH: 'avail' | 'capped';
  landSideVertical: 'smart' | 'full';
}

function bottomMargin(isCompact: boolean, isLand: boolean, form: string, kbOffsetPx: number): number {
  if (!isCompact) return 16;
  if (isLand) return kbOffsetPx + 12;
  return (form === 'tablet' ? 64 : 56) + kbOffsetPx + 12;
}

function landVerticalBounds(
  mode: 'smart' | 'full',
  anchorTop: number,
  anchorBottom: number,
  topMargin: number,
  usableBottom: number,
  availTotal: number,
  viewportH: number,
): { top: string; bottom: string; maxH: number } {
  if (mode === 'full') return { top: `${topMargin}px`, bottom: 'auto', maxH: availTotal };
  const lineGap = 6;
  const belowTop = anchorBottom + lineGap;
  const belowRoom = usableBottom - belowTop;
  const aboveRoom = anchorTop - lineGap - topMargin;
  if (Math.max(belowRoom, aboveRoom) < 120) return { top: `${topMargin}px`, bottom: 'auto', maxH: availTotal };
  if (belowRoom >= aboveRoom) return { top: `${belowTop}px`, bottom: 'auto', maxH: belowRoom };
  return { top: 'auto', bottom: `${viewportH - anchorTop + lineGap}px`, maxH: aboveRoom };
}

function tryLandSidePlacement(
  anchor: PopoverAnchor,
  viewportW: number,
  leftMargin: number,
  rightMargin: number,
  maxW: number,
  vertical: { top: string; bottom: string; maxH: number },
): PopoverPlacement | null {
  const rightStart = Math.max(leftMargin, anchor.right + 12);
  const rightRoom = viewportW - rightMargin - rightStart;
  if (rightRoom >= 240) {
    return { left: rightStart, width: Math.min(maxW, rightRoom), ...vertical };
  }
  const leftRoom = anchor.left - 12 - leftMargin;
  if (leftRoom >= 240) {
    const w = Math.min(maxW, leftRoom);
    return { left: anchor.left - 12 - w, width: w, ...vertical };
  }
  return null;
}

function computeHorizontalBounds(
  opts: PlacementOptions,
  anchor: PopoverAnchor,
  isLand: boolean,
): { leftMargin: number; rightMargin: number; left: number; width: number } {
  const leftMargin = isLand ? 80 : 8;
  const rightMargin = isLand && opts.viewportW >= 640 ? 176 : 8;
  const fullPhoneWidth = opts.fullWidthOnCompactPortrait && opts.isCompact && !isLand;
  const availW = Math.max(220, opts.viewportW - leftMargin - rightMargin);
  const width = fullPhoneWidth ? availW : Math.min(opts.maxW, availW);
  const left = fullPhoneWidth
    ? leftMargin
    : Math.max(leftMargin, Math.min(anchor.left - 15, opts.viewportW - width - rightMargin));
  return { leftMargin, rightMargin, left, width };
}

export function computePopoverPlacement(opts: PlacementOptions): PopoverPlacement {
  const { anchor, viewportW, viewportH, maxW, maxH, titlebarH, isCompact, form, kbOffsetPx } = opts;
  if (!anchor) return { left: 0, width: maxW, top: 'auto', bottom: 'auto', maxH };
  const isLand = isCompact && form === 'phone-land';
  const { leftMargin, rightMargin, left, width } = computeHorizontalBounds(opts, anchor, isLand);
  const topMargin = isCompact ? 12 : titlebarH + 12;
  const botMargin = bottomMargin(isCompact, isLand, form, kbOffsetPx);
  const usableBottom = Math.max(topMargin + 80, viewportH - botMargin);
  const availTotal = Math.max(80, usableBottom - topMargin);
  const anchorTop = Math.max(topMargin, Math.min(usableBottom, anchor.top));
  const anchorBottom = Math.max(topMargin, Math.min(usableBottom, anchor.bottom));
  const under = Math.max(0, usableBottom - anchorBottom - 8);
  const over = Math.max(0, anchorTop - topMargin - 8);
  const cap = opts.compactMaxH === 'avail' ? (isCompact ? availTotal : maxH) : Math.min(maxH, availTotal);
  if (isLand && Math.max(under, over) < 160) {
    const vertical = landVerticalBounds(opts.landSideVertical, anchorTop, anchorBottom, topMargin, usableBottom, availTotal, viewportH);
    const side = tryLandSidePlacement(anchor, viewportW, leftMargin, rightMargin, maxW, vertical);
    if (side) return side;
  }
  if (Math.max(under, over) < 120) {
    return { left, width, top: `${topMargin}px`, bottom: 'auto', maxH: availTotal };
  }
  const up = under < cap && over > under;
  return {
    left,
    width,
    top: up ? 'auto' : `${anchorBottom + 8}px`,
    bottom: up ? `${viewportH - anchorTop + 8}px` : 'auto',
    maxH: Math.max(80, Math.min(cap, up ? over : under)),
  };
}
