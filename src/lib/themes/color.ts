export type Rgb = [number, number, number];

export interface Color {
  css: string;
  rgb: Rgb;
  alpha: number;
}

const MAX_VALUE_CHARS = 64;

const NUM = /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)$/;
const HEX = /^#([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/i;
const FN = /^(rgba?|hsla?|oklch)\(([^()]*)\)$/i;
const INNER = /^[0-9.,%/ +-]*(?:deg)?[0-9.,%/ +-]*$/i;

function fmt(n: number): string {
  const r = Math.round(n * 10_000) / 10_000;
  return Object.is(r, -0) ? '0' : String(r);
}

interface Num {
  value: number;
  pct: boolean;
  deg: boolean;
}

function num(token: string): Num | null {
  let t = token;
  const pct = t.endsWith('%');
  const deg = !pct && /deg$/i.test(t);
  if (pct) t = t.slice(0, -1);
  if (deg) t = t.slice(0, -3);
  if (!NUM.test(t)) return null;
  const value = Number(t);
  return Number.isFinite(value) ? { value, pct, deg } : null;
}

function split(inner: string, commas: boolean): { ch: string[]; alpha: string | null } | null {
  const s = inner.trim();
  if (commas) {
    const parts = s.split(',').map((p) => p.trim());
    if (parts.length < 3 || parts.length > 4 || parts.some((p) => !p || /\s/.test(p))) return null;
    return { ch: parts.slice(0, 3), alpha: parts[3] ?? null };
  }
  const halves = s.split('/');
  if (halves.length > 2) return null;
  const ch = halves[0].trim().split(/\s+/);
  if (ch.length !== 3) return null;
  if (halves.length === 1) return { ch, alpha: null };
  const a = halves[1].trim();
  return a && !/\s/.test(a) ? { ch, alpha: a } : null;
}

function alphaOf(token: string | null): number | null {
  if (token === null) return 1;
  const n = num(token);
  if (!n || n.deg) return null;
  const a = n.pct ? n.value / 100 : n.value;
  return a >= 0 && a <= 1 ? a : null;
}

const hue = (n: Num) => (n.pct ? null : ((n.value % 360) + 360) % 360);
const fnCss = (name: string, body: string, a: number) => `${name}(${body}${a < 1 ? ` / ${fmt(a)}` : ''})`;

const encode = (x: number) => (x <= 0.0031308 ? 12.92 * x : 1.055 * Math.pow(x, 1 / 2.4) - 0.055);
const decode = (x: number) => (x <= 0.04045 ? x / 12.92 : Math.pow((x + 0.055) / 1.055, 2.4));
const clip = (x: number) => Math.min(1, Math.max(0, x));

export function oklchRgb(L: number, C: number, H: number): Rgb {
  const a = C * Math.cos((H * Math.PI) / 180);
  const b = C * Math.sin((H * Math.PI) / 180);
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  const r = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s;
  const g = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s;
  const bl = -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s;
  return [encode(clip(r)), encode(clip(g)), encode(clip(bl))];
}

function hslRgb(h: number, s: number, l: number): Rgb {
  const f = (n: number) => {
    const k = (n + h / 30) % 12;
    return l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1));
  };
  return [f(0), f(8), f(4)];
}

function parseHex(s: string): Color | null {
  const m = HEX.exec(s);
  if (!m) return null;
  let h = m[1].toLowerCase();
  if (h.length <= 4) h = [...h].map((c) => c + c).join('');
  const byte = (i: number) => parseInt(h.slice(i, i + 2), 16);
  const alpha = h.length === 8 ? byte(6) / 255 : 1;
  const css = h.length === 8 && h.slice(6) !== 'ff' ? `#${h}` : `#${h.slice(0, 6)}`;
  return { css, rgb: [byte(0) / 255, byte(2) / 255, byte(4) / 255], alpha };
}

function parseRgb(x: Num, y: Num, z: Num, alpha: number): Color | null {
  if (x.deg || y.deg || z.deg) return null;
  const ch = [x, y, z].map((c) => (c.pct ? (c.value / 100) * 255 : c.value));
  if (ch.some((c) => c < 0 || c > 255)) return null;
  const v = ch.map((c) => Number(fmt(c)));
  return { css: fnCss('rgb', v.join(' '), alpha), rgb: v.map((c) => c / 255) as Rgb, alpha };
}

function parseHsl(x: Num, y: Num, z: Num, alpha: number): Color | null {
  const h = hue(x);
  if (h === null || y.deg || z.deg) return null;
  const [sat, light] = [y.value, z.value];
  if (sat < 0 || sat > 100 || light < 0 || light > 100) return null;
  const [hh, ss, ll] = [Number(fmt(h)), Number(fmt(sat)), Number(fmt(light))];
  return { css: fnCss('hsl', `${hh} ${ss}% ${ll}%`, alpha), rgb: hslRgb(hh, ss / 100, ll / 100), alpha };
}

function parseOklch(x: Num, y: Num, z: Num, alpha: number): Color | null {
  if (x.deg || y.deg) return null;
  const L = x.pct ? x.value / 100 : x.value;
  const C = y.pct ? (y.value / 100) * 0.4 : y.value;
  const H = hue(z);
  if (L < 0 || L > 1 || C < 0 || C > 0.5 || H === null) return null;
  const [l, c, h] = [Number(fmt(L)), Number(fmt(C)), Number(fmt(H))];
  return { css: fnCss('oklch', `${l} ${c} ${h}`, alpha), rgb: oklchRgb(l, c, h), alpha };
}

function parseFn(s: string): Color | null {
  const m = FN.exec(s);
  if (!m || !INNER.test(m[2])) return null;
  const name = m[1].toLowerCase();
  const commas = m[2].includes(',');
  if (commas && name === 'oklch') return null;
  const parts = split(m[2], commas);
  if (!parts) return null;
  const n = parts.ch.map(num);
  if (n.some((x) => !x)) return null;
  const [x, y, z] = n as Num[];
  const alpha = alphaOf(parts.alpha);
  if (alpha === null) return null;
  if (name.startsWith('rgb')) return parseRgb(x, y, z, alpha);
  if (name.startsWith('hsl')) return parseHsl(x, y, z, alpha);
  return parseOklch(x, y, z, alpha);
}

export function parseColor(value: unknown): Color | null {
  if (typeof value !== 'string' || value.length > MAX_VALUE_CHARS) return null;
  const s = value.trim();
  if (s.startsWith('#')) return parseHex(s);
  return parseFn(s);
}

export function parseLength(value: unknown, range: { min: number; max: number }): string | null {
  if (typeof value !== 'string' || value.length > MAX_VALUE_CHARS) return null;
  const m = /^(.+)px$/i.exec(value.trim());
  if (!m || !NUM.test(m[1])) return null;
  const n = Number(m[1]);
  return Number.isFinite(n) && n >= range.min && n <= range.max ? `${fmt(n)}px` : null;
}

export function over(fg: Rgb, alpha: number, bg: Rgb): Rgb {
  return [0, 1, 2].map((i) => fg[i] * alpha + bg[i] * (1 - alpha)) as Rgb;
}

function luminance([r, g, b]: Rgb): number {
  return 0.2126 * decode(r) + 0.7152 * decode(g) + 0.0722 * decode(b);
}

export function contrast(a: Rgb, b: Rgb): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}
