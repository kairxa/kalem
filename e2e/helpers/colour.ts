import { expect, type Page } from '@playwright/test';

export type Rgba = [number, number, number, number];

export function parseColour(css: string): Rgba {
  const tokens = [...css.matchAll(/(-?\d*\.?\d+(?:e-?\d+)?)(%?)/g)].map((m) => ({ v: Number(m[1]), pct: m[2] === '%' }));
  const n = tokens.map((t) => t.v);
  const alpha = tokens[3] ? (tokens[3].pct ? tokens[3].v / 100 : tokens[3].v) : 1;
  if (css.startsWith('color(')) return [n[0] * 255, n[1] * 255, n[2] * 255, alpha];
  if (css.startsWith('lab(') || css.startsWith('lch(')) {
    const L = n[0];
    let a: number;
    let b: number;
    if (css.startsWith('lch(')) {
      const c = tokens[1].pct ? (n[1] / 100) * 150 : n[1];
      const h = (n[2] * Math.PI) / 180;
      a = c * Math.cos(h);
      b = c * Math.sin(h);
    } else {
      a = tokens[1].pct ? (n[1] / 100) * 125 : n[1];
      b = tokens[2].pct ? (n[2] / 100) * 125 : n[2];
    }
    const [r, g, bl] = labToSrgb(L, a, b);
    return [r, g, bl, alpha];
  }
  if (css.startsWith('oklch(') || css.startsWith('oklab(')) {
    const L = tokens[0].pct ? n[0] / 100 : n[0];
    let a: number;
    let b: number;
    if (css.startsWith('oklch(')) {
      const c = tokens[1].pct ? (n[1] / 100) * 0.4 : n[1];
      const h = (n[2] * Math.PI) / 180;
      a = c * Math.cos(h);
      b = c * Math.sin(h);
    } else {
      a = tokens[1].pct ? (n[1] / 100) * 0.4 : n[1];
      b = tokens[2].pct ? (n[2] / 100) * 0.4 : n[2];
    }
    const [r, g, bl] = oklabToSrgb(L, a, b);
    return [r, g, bl, alpha];
  }
  return [n[0], n[1], n[2], alpha];
}

function labToSrgb(L: number, a: number, b: number): [number, number, number] {
  const fy = (L + 16) / 116;
  const fx = fy + a / 500;
  const fz = fy - b / 200;
  const f = (t: number) => (t > 6 / 29 ? t ** 3 : 3 * (6 / 29) ** 2 * (t - 4 / 29));
  const X50 = 0.96422 * f(fx);
  const Y50 = 1.0 * f(fy);
  const Z50 = 0.82521 * f(fz);
  const X = 0.9555766 * X50 - 0.0230393 * Y50 + 0.0631636 * Z50;
  const Y = -0.0282895 * X50 + 1.0099416 * Y50 + 0.0210077 * Z50;
  const Z = 0.0122982 * X50 - 0.020483 * Y50 + 1.3299098 * Z50;
  const lin = [3.2404542 * X - 1.5371385 * Y - 0.4985314 * Z, -0.969266 * X + 1.8760108 * Y + 0.041556 * Z, 0.0556434 * X - 0.2040259 * Y + 1.0572252 * Z];
  const gamma = (x: number) => (x <= 0.0031308 ? 12.92 * x : 1.055 * x ** (1 / 2.4) - 0.055);
  return lin.map((x) => Math.min(255, Math.max(0, gamma(x) * 255))) as [number, number, number];
}

function oklabToSrgb(L: number, a: number, b: number): [number, number, number] {
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  const lin = [4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s, -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s];
  const gamma = (x: number) => (x <= 0.0031308 ? 12.92 * x : 1.055 * x ** (1 / 2.4) - 0.055);
  return lin.map((x) => Math.min(255, Math.max(0, gamma(x) * 255))) as [number, number, number];
}

export async function resolveColour(page: Page, value: string): Promise<Rgba> {
  const css = await page.evaluate((v) => {
    const probe = document.createElement('span');
    probe.style.color = v;
    document.body.appendChild(probe);
    const c = getComputedStyle(probe).color;
    probe.remove();
    return c;
  }, value);
  return parseColour(css);
}

export function expectSameColour(got: Rgba | string, want: Rgba | string, what: string): void {
  const a = typeof got === 'string' ? parseColour(got) : got;
  const b = typeof want === 'string' ? parseColour(want) : want;
  expect(Math.abs(a[3] - b[3]), `${what} alpha: ${a} vs ${b}`).toBeLessThanOrEqual(0.02);
  if (a[3] === 0 && b[3] === 0) return;
  for (let i = 0; i < 3; i++) expect(Math.abs(a[i] - b[i]), `${what} channel ${i}: ${a} vs ${b}`).toBeLessThanOrEqual(2.5);
}
