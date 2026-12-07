import { describe, expect, it } from 'vitest';
import { BUBBLE_H, bubbleWidth, EDGE, GAP, GAP_MAX, GAP_MIN, HINT_GAP, HINT_H, placeBubble, placeHint, placeMenu, type PlaceInput } from './place';

const base: PlaceInput = {
  first: { left: 400, right: 520, top: 300 },
  lastBottom: 330,
  width: 200,
  height: 32,
  viewport: { width: 1280, height: 820 },
  minTop: 36,
};

describe('placeBubble', () => {
  it('is null while the whole selection is scrolled out of the desk (under the title bar or below the window)', () => {
    expect(placeBubble({ ...base, first: { left: 400, right: 520, top: -218 }, lastBottom: -190 })).toBeNull();
    expect(placeBubble({ ...base, first: { left: 400, right: 520, top: 10 }, lastBottom: 36 })).toBeNull();
    expect(placeBubble({ ...base, first: { left: 400, right: 520, top: 830 }, lastBottom: 860 })).toBeNull();
    expect(placeBubble({ ...base, first: { left: 400, right: 520, top: 20 }, lastBottom: 40 })?.below).toBe(true);
  });

  it('centres over the first line, its bottom GAP px above the line', () => {
    const p = placeBubble(base)!;
    expect(p.left + base.width / 2).toBe(460);
    expect(p.top + base.height).toBe(300 - GAP);
    expect(GAP).toBeGreaterThanOrEqual(6);
    expect(GAP).toBeLessThanOrEqual(12);
    expect(p.below).toBe(false);
  });

  it('U5: with the line pitch, centres on the line above the first one, 6–12 px from the text', () => {
    const grid = { ...base, height: BUBBLE_H, first: { left: 400, right: 520, top: 300, bottom: 323 }, pitch: 30 };
    const p = placeBubble(grid)!;
    const gap = 300 - (p.top + BUBBLE_H);
    expect(gap).toBeGreaterThanOrEqual(GAP_MIN);
    expect(gap).toBeLessThanOrEqual(GAP_MAX);
    expect(Math.abs(p.top + BUBBLE_H / 2 - 281.5)).toBeLessThanOrEqual(2);
    const loose = placeBubble({ ...grid, pitch: 40 })!;
    expect(300 - (loose.top + BUBBLE_H)).toBe(GAP_MAX);
    const tight = placeBubble({ ...grid, pitch: 22 })!;
    expect(300 - (tight.top + BUBBLE_H)).toBe(GAP_MIN);
  });

  it('stays EDGE px inside the window on both sides', () => {
    expect(placeBubble({ ...base, first: { left: 0, right: 30, top: 300 } })!.left).toBe(EDGE);
    expect(placeBubble({ ...base, first: { left: 1250, right: 1275, top: 300 } })!.left).toBe(1280 - 200 - EDGE);
  });

  it('goes under the last line when there is no room above (under the title bar)', () => {
    const p = placeBubble({ ...base, first: { left: 400, right: 520, top: 60 }, lastBottom: 120 })!;
    expect(p.below).toBe(true);
    expect(p.top).toBe(120 + GAP);
  });

  it('never leaves the window at the bottom either', () => {
    const p = placeBubble({ ...base, first: { left: 400, right: 520, top: 20 }, lastBottom: 900 })!;
    expect(p.top).toBe(820 - 32 - EDGE);
  });
});

describe('bubbleWidth', () => {
  it('adds up the buttons, gaps, separators, padding and border', () => {
    expect(bubbleWidth(1, 0)).toBe(36);
    expect(bubbleWidth(6, 1)).toBe(2 + 6 + 6 * 28 + 7 + 6);
  });
});

describe('placeMenu', () => {
  const view = { width: 1440, height: 900 };
  const size = { width: 240, height: 228 };
  it('opens at its anchor when it fits', () => {
    expect(placeMenu({ x: 300, y: 200 }, size, view)).toEqual({ left: 300, top: 200 });
  });
  it('flips above the anchor near the window bottom (above the caret line for the keys)', () => {
    expect(placeMenu({ x: 300, y: 790 }, size, view)).toEqual({ left: 300, top: 790 - 228 });
    expect(placeMenu({ x: 300, y: 790, above: 762 }, size, view)).toEqual({ left: 300, top: 762 - 228 });
    const tall = placeMenu({ x: 300, y: 790 }, { width: 240, height: 355 }, view);
    expect(tall.top + 355).toBeLessThanOrEqual(900 - EDGE);
  });
  it('stays EDGE px inside on the right, and clamps when it fits neither above nor below', () => {
    expect(placeMenu({ x: 1400, y: 100 }, size, view).left).toBe(1440 - 240 - EDGE);
    expect(placeMenu({ x: 10, y: 120 }, { width: 240, height: 800 }, view).top).toBe(900 - 800 - EDGE);
    expect(placeMenu({ x: 10, y: 120 }, { width: 240, height: 895 }, view).top).toBe(EDGE);
    expect(placeMenu({ x: 300, y: 800 }, { width: 240, height: 200 }, { width: 1440, height: 500 }).top).toBe(500 - 200 - EDGE);
  });
});

describe('placeHint (M5b, design review idea 3)', () => {
  it('goes under the selection, HINT_GAP px below its last line, when the window has room', () => {
    const bubble = placeBubble(base)!;
    const h = placeHint(bubble, { lastBottom: base.lastBottom, height: 32, viewport: base.viewport });
    expect(h).toEqual({ below: true, top: base.lastBottom + HINT_GAP });
    expect(h.top! - base.lastBottom).toBeGreaterThanOrEqual(6);
  });

  it('above the bubble when there is no room under the selection', () => {
    const lastBottom = base.viewport.height - EDGE - HINT_H - HINT_GAP + 1;
    const bubble = placeBubble({ ...base, first: { ...base.first, top: lastBottom - 30 }, lastBottom })!;
    expect(placeHint(bubble, { lastBottom, height: 32, viewport: base.viewport })).toEqual({ below: false, top: null });
    const fits = lastBottom - 1;
    expect(placeHint(bubble, { lastBottom: fits, height: 32, viewport: base.viewport }).below).toBe(true);
  });

  it('under the bubble when the bubble itself sits under the selection', () => {
    const bubble = placeBubble({ ...base, first: { left: 400, right: 520, top: 60 }, lastBottom: 120 })!;
    expect(bubble.below).toBe(true);
    expect(placeHint(bubble, { lastBottom: 120, height: 32, viewport: base.viewport })).toEqual({ below: true, top: bubble.top + 32 + HINT_GAP });
  });
});
