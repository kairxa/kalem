import { describe, expect, it } from 'vitest';
import { computePopoverPlacement } from './popoverPlace';

describe('computePopoverPlacement', () => {
  it('returns default placement when anchor is null', () => {
    expect(
      computePopoverPlacement({
        anchor: null,
        viewportW: 1200,
        viewportH: 800,
        maxW: 448,
        maxH: 560,
        titlebarH: 44,
        isCompact: false,
        form: 'desktop',
        kbOffsetPx: 0,
        fullWidthOnCompactPortrait: false,
        compactMaxH: 'avail',
        landSideVertical: 'smart',
      }),
    ).toEqual({ left: 0, width: 448, top: 'auto', bottom: 'auto', maxH: 560 });
  });

  it('places below or flips above on desktop depending on vertical space', () => {
    const below = computePopoverPlacement({
      anchor: { left: 100, right: 160, top: 120, bottom: 140 },
      viewportW: 1200,
      viewportH: 800,
      maxW: 352,
      maxH: 260,
      titlebarH: 44,
      isCompact: false,
      form: 'desktop',
      kbOffsetPx: 0,
      fullWidthOnCompactPortrait: true,
      compactMaxH: 'capped',
      landSideVertical: 'full',
    });
    expect(below).toEqual({ left: 85, width: 352, top: '148px', bottom: 'auto', maxH: 260 });

    const above = computePopoverPlacement({
      anchor: { left: 100, right: 160, top: 700, bottom: 720 },
      viewportW: 1200,
      viewportH: 800,
      maxW: 352,
      maxH: 260,
      titlebarH: 44,
      isCompact: false,
      form: 'desktop',
      kbOffsetPx: 0,
      fullWidthOnCompactPortrait: true,
      compactMaxH: 'capped',
      landSideVertical: 'full',
    });
    expect(above).toEqual({ left: 85, width: 352, top: 'auto', bottom: '108px', maxH: 260 });
  });

  it('uses full width on compact portrait when requested and side-places in phone landscape when tight vertically', () => {
    const portrait = computePopoverPlacement({
      anchor: { left: 200, right: 260, top: 100, bottom: 120 },
      viewportW: 390,
      viewportH: 844,
      maxW: 352,
      maxH: 260,
      titlebarH: 44,
      isCompact: true,
      form: 'phone',
      kbOffsetPx: 0,
      fullWidthOnCompactPortrait: true,
      compactMaxH: 'capped',
      landSideVertical: 'full',
    });
    expect(portrait.left).toBe(8);
    expect(portrait.width).toBe(374);

    const landRight = computePopoverPlacement({
      anchor: { left: 120, right: 180, top: 160, bottom: 180 },
      viewportW: 844,
      viewportH: 390,
      maxW: 448,
      maxH: 560,
      titlebarH: 44,
      isCompact: true,
      form: 'phone-land',
      kbOffsetPx: 60,
      fullWidthOnCompactPortrait: false,
      compactMaxH: 'avail',
      landSideVertical: 'smart',
    });
    expect(landRight.left).toBe(192);
    expect(landRight.width).toBe(448);

    const landLeft = computePopoverPlacement({
      anchor: { left: 500, right: 560, top: 160, bottom: 180 },
      viewportW: 844,
      viewportH: 390,
      maxW: 352,
      maxH: 260,
      titlebarH: 44,
      isCompact: true,
      form: 'phone-land',
      kbOffsetPx: 60,
      fullWidthOnCompactPortrait: true,
      compactMaxH: 'capped',
      landSideVertical: 'full',
    });
    expect(landLeft.left).toBe(136);
    expect(landLeft.width).toBe(352);
    expect(landLeft.top).toBe('12px');
  });
});
