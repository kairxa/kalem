import { describe, expect, it } from 'vitest';
import { BAR_MAX, barLayout, barPath, niceCeil, summarise, valueScale } from './statsChart';

describe('niceCeil', () => {
  it('rounds up to 1 / 2 / 2.5 / 5 × 10^k', () => {
    expect(niceCeil(0)).toBe(0);
    expect(niceCeil(1)).toBe(1);
    expect(niceCeil(3)).toBe(5);
    expect(niceCeil(412)).toBe(500);
    expect(niceCeil(640)).toBe(1000);
    expect(niceCeil(2100)).toBe(2500);
    expect(niceCeil(1000)).toBe(1000);
    expect(niceCeil(0.3)).toBe(0.5);
  });
});

describe('valueScale', () => {
  it('maps values linearly; the top is a clean number', () => {
    const s = valueScale([100, 412, 0], 100);
    expect(s.max).toBe(500);
    expect(s.min).toBe(0);
    expect(s.zero).toBe(100);
    expect(s.y(500)).toBe(0);
    expect(s.y(250)).toBe(50);
  });

  it('heights are proportional to the values', () => {
    const s = valueScale([200, 400], 120);
    expect((s.zero - s.y(400)) / (s.zero - s.y(200))).toBeCloseTo(2);
  });

  it('makes room below the baseline for negative days', () => {
    const s = valueScale([300, -60], 100);
    expect(s.min).toBe(-100);
    expect(s.max).toBe(500);
    expect(s.zero).toBeCloseTo(100 * (500 / 600));
    expect(s.y(-60)).toBeGreaterThan(s.zero);
  });

  it('holds the session target hairline', () => {
    expect(valueScale([200], 100, 1000).max).toBe(1000);
  });

  it('an empty or all-zero series still has a span', () => {
    const s = valueScale([0, 0], 80);
    expect(s.max).toBe(1);
    expect(s.zero).toBe(80);
    expect(Number.isFinite(s.y(0))).toBe(true);
  });
});

describe('bars', () => {
  it('caps the bar at 24 px and keeps a 2 px gap', () => {
    expect(barLayout(10, 1000).bar).toBe(BAR_MAX);
    const thin = barLayout(30, 300);
    expect(thin.bar).toBe(8);
    expect(thin.x(0)).toBe(1);
    expect(barLayout(365, 300).bar).toBe(1);
  });

  it('draws up with a rounded top, down with a rounded bottom, nothing for zero', () => {
    const up = barPath(0, 10, 100, 40);
    expect(up.startsWith('M0 100V44Q0 40')).toBe(true);
    const down = barPath(0, 10, 100, 130);
    expect(down.startsWith('M0 100V126Q0 130')).toBe(true);
    expect(barPath(0, 10, 100, 100)).toBe('');
    expect(barPath(0, 10, 100, 99)).toContain('V100');
  });
});

describe('summarise', () => {
  it('totals, the best day and the writing days', () => {
    const days = [
      { date: 'a', words: 10 },
      { date: 'b', words: -5 },
      { date: 'c', words: 40 },
      { date: 'd', words: 0 },
    ];
    const s = summarise(days, (d) => d.words);
    expect(s.total).toBe(45);
    expect(s.best?.date).toBe('c');
    expect(s.writing).toBe(2);
  });
});
