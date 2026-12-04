import { describe, expect, it } from 'vitest';
import { fitZoom, keepInView, layout, pageAt, visiblePages, ZOOM_MAX, ZOOM_MIN, ZOOM_STEPS, zoomIn, zoomOut } from './pdf';

describe('zoom steps', () => {
  it('step up from 50 % to 300 % and back down, clamped at both ends', () => {
    const up: number[] = [ZOOM_MIN];
    while (up.at(-1)! < ZOOM_MAX) up.push(zoomIn(up.at(-1)!));
    expect(up).toEqual([...ZOOM_STEPS]);
    expect(zoomIn(ZOOM_MAX)).toBe(ZOOM_MAX);
    const down: number[] = [ZOOM_MAX];
    while (down.at(-1)! > ZOOM_MIN) down.push(zoomOut(down.at(-1)!));
    expect(down).toEqual([...ZOOM_STEPS].reverse());
    expect(zoomOut(ZOOM_MIN)).toBe(ZOOM_MIN);
  });

  it('from a zoom between steps (fit width) to the nearest step each way', () => {
    expect(zoomIn(112.4)).toBe(125);
    expect(zoomOut(112.4)).toBe(110);
    expect(zoomIn(99.8)).toBe(110);
    expect(zoomOut(30)).toBe(ZOOM_MIN);
    expect(zoomIn(400)).toBe(ZOOM_MAX);
  });
});

describe('page layout', () => {
  const letter = { width: 816, height: 1056 };

  it('fit width: the widest page fills the column', () => {
    expect(fitZoom([letter, { width: 408, height: 528 }], 680)).toBeCloseTo(83.33, 2);
  });

  it('tops and heights at a zoom, with the gap between pages', () => {
    const l = layout([letter, letter, letter], 50, 16);
    expect(l.heights).toEqual([528, 528, 528]);
    expect(l.tops).toEqual([0, 544, 1088]);
    expect(l.total).toBe(1616);
  });

  it('the page under the viewport’s top', () => {
    const { tops } = layout([letter, letter, letter], 50, 16);
    expect(pageAt(tops, 0)).toBe(0);
    expect(pageAt(tops, 543)).toBe(0);
    expect(pageAt(tops, 544)).toBe(1);
    expect(pageAt(tops, 5000)).toBe(2);
  });
});

describe('which pages are drawn', () => {
  it('only the pages near the viewport', () => {
    const sizes = Array.from({ length: 40 }, () => ({ width: 816, height: 1056 }));
    const { tops, heights } = layout(sizes, 80, 16);
    expect(visiblePages(tops, heights, 0, 800, 400)).toEqual([0, 1]);
    const y = tops[20];
    expect(visiblePages(tops, heights, y, 800, 400)).toEqual([19, 20, 21]);
    expect(visiblePages(tops, heights, tops[39], 800, 400)).toEqual([38, 39]);
  });

  it('at most 6 at once, the nearest ones, even with tiny pages', () => {
    const sizes = Array.from({ length: 40 }, () => ({ width: 200, height: 100 }));
    const { tops, heights } = layout(sizes, 100, 10);
    const shown = visiblePages(tops, heights, 1100, 800, 400);
    expect(shown).toHaveLength(6);
    expect(shown).toEqual([...shown].sort((a, b) => a - b));
    expect(shown).toContain(13);
    for (let top = 0; top < tops[39]; top += 137) expect(visiblePages(tops, heights, top, 800, 400).length).toBeLessThanOrEqual(6);
  });
});

describe('zooming keeps the top page in view', () => {
  it('the same page, the same fraction of it, at the viewport’s top', () => {
    const sizes = Array.from({ length: 12 }, () => ({ width: 816, height: 1056 }));
    const before = layout(sizes, 100, 16);
    const after = layout(sizes, 200, 16);
    const scrollTop = before.tops[4] + before.heights[4] / 4;
    const next = keepInView(before, after, scrollTop);
    expect(pageAt(after.tops, next)).toBe(4);
    expect((next - after.tops[4]) / after.heights[4]).toBeCloseTo(0.25, 5);
  });
});
