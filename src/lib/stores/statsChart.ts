export function niceCeil(n: number): number {
  if (n <= 0) return 0;
  const exp = Math.floor(Math.log10(n));
  const base = 10 ** exp;
  for (const step of [1, 2, 2.5, 5, 10]) {
    const v = step * base;
    if (v >= n - 1e-9) return v;
  }
  return 10 * base;
}

export interface Scale {
  max: number;
  min: number;
  zero: number;
  y: (v: number) => number;
}

export function valueScale(values: readonly number[], height: number, target: number | null = null): Scale {
  const hi = Math.max(0, ...values, target ?? 0);
  const lo = Math.min(0, ...values);
  const max = niceCeil(hi) || (lo < 0 ? 0 : 1);
  const min = lo < 0 ? -niceCeil(-lo) : 0;
  const span = max - min || 1;
  const y = (v: number) => ((max - v) / span) * height;
  return { max, min, zero: y(0), y };
}

export interface Bars {
  slot: number;
  bar: number;
  x: (i: number) => number;
}

export const BAR_MAX = 24;
const BAR_GAP = 2;

export function barLayout(n: number, width: number): Bars {
  const slot = n > 0 ? width / n : width;
  const bar = Math.max(1, Math.min(BAR_MAX, slot - BAR_GAP));
  return { slot, bar, x: (i) => i * slot + (slot - bar) / 2 };
}

export function barPath(x: number, w: number, zero: number, y: number): string {
  const h = Math.abs(zero - y);
  if (h < 0.01) return '';
  const r = Math.min(4, w / 2, h);
  const f = (n: number) => +n.toFixed(2);
  if (y < zero) {
    return `M${f(x)} ${f(zero)}V${f(y + r)}Q${f(x)} ${f(y)} ${f(x + r)} ${f(y)}H${f(x + w - r)}Q${f(x + w)} ${f(y)} ${f(x + w)} ${f(y + r)}V${f(zero)}Z`;
  }
  return `M${f(x)} ${f(zero)}V${f(y - r)}Q${f(x)} ${f(y)} ${f(x + r)} ${f(y)}H${f(x + w - r)}Q${f(x + w)} ${f(y)} ${f(x + w)} ${f(y - r)}V${f(zero)}Z`;
}

export function summarise<T extends { date: string }>(days: readonly T[], value: (d: T) => number): { total: number; best: T | null; writing: number } {
  let total = 0;
  let best: T | null = null;
  let writing = 0;
  for (const d of days) {
    const v = value(d);
    total += v;
    if (v > 0) writing++;
    if (v > 0 && (!best || v > value(best))) best = d;
  }
  return { total, best, writing };
}
