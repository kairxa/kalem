import type { PlotlineDef } from '../ipc';
import { NO_PLOTLINE } from './grid';

export const DYES = ['ai', 'fuji', 'koke', 'kaki', 'kuchiba', 'seiji', 'nezumi'] as const;
export type Dye = (typeof DYES)[number];

export const isDye = (v: unknown): v is Dye => typeof v === 'string' && (DYES as readonly string[]).includes(v);

export function dyeAt(list: readonly PlotlineDef[], index: number): Dye {
  const own = list[index]?.color;
  return isDye(own) ? own : DYES[index % DYES.length];
}

export function dyeMap(list: readonly PlotlineDef[]): Map<string, Dye> {
  const out = new Map<string, Dye>(list.map((p, i) => [p.id, dyeAt(list, i)]));
  out.set(NO_PLOTLINE, 'nezumi');
  return out;
}

const ROMAN: readonly [number, string][] = [
  [1000, 'M'],
  [900, 'CM'],
  [500, 'D'],
  [400, 'CD'],
  [100, 'C'],
  [90, 'XC'],
  [50, 'L'],
  [40, 'XL'],
  [10, 'X'],
  [9, 'IX'],
  [5, 'V'],
  [4, 'IV'],
  [1, 'I'],
];

export function roman(n: number): string {
  if (!Number.isInteger(n) || n < 1 || n > 3999) return String(n);
  let out = '';
  let left = n;
  for (const [v, s] of ROMAN) {
    while (left >= v) {
      out += s;
      left -= v;
    }
  }
  return out;
}

export function setColor(list: readonly PlotlineDef[], id: string, color: Dye | null): PlotlineDef[] {
  return list.map((p) => {
    if (p.id !== id) return p;
    const next: PlotlineDef = { id: p.id, name: p.name };
    if (color) next.color = color;
    return next;
  });
}
