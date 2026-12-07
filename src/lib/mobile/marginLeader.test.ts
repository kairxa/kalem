import { describe, expect, it } from 'vitest';
import { clipQuote, computeAnchorScrollDelta, computeLeaderGeometry, isSideBySideMargin } from './marginLeader';

describe('marginLeader', () => {
  it('clips quotes cleanly at word boundaries when possible', () => {
    expect(clipQuote('  short quote  ', 20)).toBe('short quote');
    expect(clipQuote('The ferry stopped in autumn mist', 20)).toBe('The ferry stopped…');
    expect(clipQuote('Supercalifragilisticexpialidocious', 10)).toBe('Supercalif…');
  });

  it('computes horizontal side-by-side, tablet elbow, and portrait vertical leaders', () => {
    const bodyRect = { left: 480, right: 820, top: 80, bottom: 580, height: 500 };

    const horiz = computeLeaderGeometry({
      coords: { top: 180, bottom: 200 },
      sheetRect: { left: 480, right: 820, top: 20, bottom: 600, height: 580 },
      bodyRect,
      proseRect: { left: 40, right: 440 },
      cardRect: { top: 200, bottom: 280 },
      headRect: null,
      viewportHeight: 640,
      isLand: true,
      isTablet: false,
      kind: 'comment',
    });
    expect(horiz).toEqual({ orient: 'h', x1: 450, x2: 480, y1: 190, y2: 220, kind: 'comment' });

    const tabletElbow = computeLeaderGeometry({
      coords: { top: 100, bottom: 120 },
      sheetRect: { left: 300, right: 740, top: 320, bottom: 880, height: 560 },
      bodyRect: { left: 300, right: 740, top: 370, bottom: 860, height: 490 },
      proseRect: { left: 60, right: 560 },
      cardRect: { top: 410, bottom: 490 },
      headRect: { top: 416, bottom: 436 },
      viewportHeight: 960,
      isLand: false,
      isTablet: true,
      kind: 'footnote',
    });
    expect(tabletElbow).toEqual({ orient: 'v', x: 48, y1: 110, y2: 426, w: 252, kind: 'footnote' });

    const phoneVert = computeLeaderGeometry({
      coords: { top: 100, bottom: 120 },
      sheetRect: { left: 0, right: 390, top: 360, bottom: 780, height: 420 },
      bodyRect: { left: 0, right: 390, top: 410, bottom: 760, height: 350 },
      proseRect: { left: 24, right: 366 },
      cardRect: { top: 430, bottom: 510 },
      headRect: null,
      viewportHeight: 844,
      isLand: false,
      isTablet: false,
      kind: 'comment',
    });
    expect(phoneVert).toEqual({ orient: 'v', x: 12, y1: 110, y2: 360, kind: 'comment' });

    expect(
      computeLeaderGeometry({
        coords: { top: 350, bottom: 370 },
        sheetRect: { left: 0, right: 390, top: 360, bottom: 780, height: 420 },
        bodyRect: { left: 0, right: 390, top: 410, bottom: 760, height: 350 },
        proseRect: { left: 24, right: 366 },
        cardRect: { top: 430, bottom: 510 },
        headRect: null,
        viewportHeight: 844,
        isLand: false,
        isTablet: false,
        kind: 'comment',
      }),
    ).toBeNull();

    expect(isSideBySideMargin(false, true, 520, 500)).toBe(true);
    expect(isSideBySideMargin(false, true, 505, 500)).toBe(false);
  });

  it('computes scroll deltas for keyboard-open and keyboard-closed states', () => {
    expect(
      computeAnchorScrollDelta({
        coords: { top: 120, bottom: 142 },
        sheetTop: 180,
        scrollerTop: 60,
        kbOpen: true,
        isTablet: false,
      }),
    ).toBe(52);

    expect(
      computeAnchorScrollDelta({
        coords: { top: 70, bottom: 92 },
        sheetTop: 180,
        scrollerTop: 60,
        kbOpen: true,
        isTablet: false,
      }),
    ).toBeNull();

    expect(
      computeAnchorScrollDelta({
        coords: { top: 340, bottom: 364 },
        sheetTop: 380,
        scrollerTop: 60,
        kbOpen: false,
        isTablet: false,
      }),
    ).toBe(16);

    expect(
      computeAnchorScrollDelta({
        coords: { top: 200, bottom: 224 },
        sheetTop: 380,
        scrollerTop: 60,
        kbOpen: false,
        isTablet: false,
      }),
    ).toBeNull();

    expect(
      computeAnchorScrollDelta({
        coords: { top: 280, bottom: 310 },
        sheetTop: 400,
        scrollerTop: 60,
        kbOpen: false,
        isTablet: true,
      }),
    ).toBe(22);
  });
});
