import { oklchRgb, type Rgb } from '../themes/color';

export { contrast, over, type Rgb } from '../themes/color';

export function parseOklch(css: string): [number, number, number] {
  const m = /oklch\(\s*([\d.]+)(%?)\s+([\d.]+)\s+([\d.]+)\s*\)/.exec(css);
  if (!m) throw new Error(`not an oklch() colour: ${css}`);
  const l = Number(m[1]) / (m[2] ? 100 : 1);
  return [l, Number(m[3]), Number(m[4])];
}

export function oklchToRgb(css: string): Rgb {
  return oklchRgb(...parseOklch(css));
}
