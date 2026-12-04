import { afterEach, describe, expect, it, vi } from 'vitest';
import { captureRects, cubicBezier, ease, playFlip, unfold, UNFOLD_MS, viewFade } from './motion';

afterEach(() => vi.unstubAllGlobals());

const reduce = (on: boolean) => vi.stubGlobal('matchMedia', vi.fn(() => ({ matches: on })));

function el(id: string, left: number, top: number) {
  const e = document.createElement('div');
  e.dataset.flipId = id;
  e.getBoundingClientRect = () => ({ left, top, right: left + 10, bottom: top + 10, width: 10, height: 10 }) as DOMRect;
  e.animate = vi.fn(() => ({}) as Animation);
  return e;
}

describe('easing', () => {
  it('matches the CSS curve at its ends and stays monotonic', () => {
    const linear = cubicBezier(0, 0, 1, 1);
    expect(linear(0.3)).toBeCloseTo(0.3, 4);
    expect(ease(0)).toBe(0);
    expect(ease(1)).toBe(1);
    let prev = 0;
    for (let t = 0.05; t < 1; t += 0.05) {
      expect(ease(t)).toBeGreaterThanOrEqual(prev);
      prev = ease(t);
    }
    expect(ease(0.5)).toBeGreaterThan(0.8);
  });
});

describe('view fade', () => {
  it('fades over 0.35 s, and not at all under reduced motion', () => {
    reduce(false);
    const node = document.createElement('section');
    node.animate = vi.fn();
    const cfg = viewFade(node);
    expect(cfg.duration).toBe(350);
    expect(cfg.css?.(0.5, 0.5)).toBe('opacity: 0.5');
    expect(viewFade(node, {}, { direction: 'out' }).css?.(0.5, 0.5)).toBe('opacity: 0.5; pointer-events: none');
    expect(viewFade(document.createElement('div'))).toEqual({ duration: 0 });
    reduce(true);
    expect(viewFade(node)).toEqual({ duration: 0 });
  });
});

describe('FLIP', () => {
  it('animates only what moved, from its old place', () => {
    reduce(false);
    const root = document.createElement('div');
    const a = el('a', 0, 0);
    const b = el('b', 100, 0);
    root.append(a, b);
    const before = captureRects(root);
    a.getBoundingClientRect = () => ({ left: 100, top: 0 }) as DOMRect;
    expect(playFlip(root, before)).toHaveLength(1);
    expect(a.animate).toHaveBeenCalledWith([{ transform: 'translate(-100px, 0px)' }, { transform: 'none' }], expect.objectContaining({ duration: 260 }));
    expect(b.animate).not.toHaveBeenCalled();
  });

  it('does nothing under reduced motion', () => {
    reduce(true);
    const root = document.createElement('div');
    const a = el('a', 0, 0);
    root.append(a);
    const before = captureRects(root);
    a.getBoundingClientRect = () => ({ left: 50, top: 0 }) as DOMRect;
    expect(playFlip(root, before)).toEqual([]);
  });
});

describe('unfold (P1 Details)', () => {
  const box = () => {
    const e = document.createElement('div');
    Object.defineProperty(e, 'offsetHeight', { value: 180 });
    e.animate = vi.fn(() => ({}) as Animation);
    return e;
  };

  it('grows height and opacity from 0 to the natural height in ≤ 250 ms', () => {
    reduce(false);
    const cfg = unfold(box());
    expect(cfg.duration).toBe(UNFOLD_MS);
    expect(UNFOLD_MS).toBeLessThanOrEqual(250);
    expect(cfg.css?.(0, 1)).toBe('overflow: hidden; height: 0px; opacity: 0');
    expect(cfg.css?.(1, 0)).toBe('overflow: hidden; height: 180px; opacity: 1');
  });

  it('stands still under reduced motion', () => {
    reduce(true);
    expect(unfold(box())).toEqual({ duration: 0 });
  });
});
