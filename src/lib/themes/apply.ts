import { PAINTED_BY_CSS } from './builtin';
import { syncGlass } from './glass.svelte';
import { GLASS_TOKENS, TOKENS } from './tokens';
import { BASE_TOKENS, type Theme, type ThemeBase } from './validate';

export const CACHE_KEY = 'kalem.theme.v1';

export interface CacheEntry {
  id: string;
  base: ThemeBase;
  bg: string;
  tokens: [string, string][];
  glass: boolean;
}

export interface BootCache {
  v: 1;
  follow: boolean;
  fixed: CacheEntry;
  light: CacheEntry;
  dark: CacheEntry;
}

export interface ApplyPlan {
  follow: boolean;
  light: Theme;
  dark: Theme;
}

const ALL_PROPS = [...TOKENS.map((t) => `--${t.name}`), ...GLASS_TOKENS.map((t) => `--glass-${t.name}`)];

export function inlineProps(theme: Theme): [string, string][] {
  if (PAINTED_BY_CSS.includes(theme.id)) return [];
  const out: [string, string][] = [];
  for (const t of TOKENS) if (theme.tokens[t.name]) out.push([`--${t.name}`, theme.tokens[t.name]]);
  if (theme.glass) for (const t of GLASS_TOKENS) if (theme.glass[t.name]) out.push([`--glass-${t.name}`, theme.glass[t.name]]);
  return out;
}

function cacheEntry(theme: Theme): CacheEntry {
  const tokens = PAINTED_BY_CSS.includes(theme.id) ? [] : TOKENS.filter((t) => theme.tokens[t.name]).map((t): [string, string] => [t.name, theme.tokens[t.name]]);
  return { id: theme.id, base: theme.base, bg: theme.tokens.bg ?? BASE_TOKENS[theme.base].bg, tokens, glass: theme.glass !== null };
}

function writeCache(theme: Theme, plan: ApplyPlan): void {
  const cache: BootCache = { v: 1, follow: plan.follow, fixed: cacheEntry(theme), light: cacheEntry(plan.light), dark: cacheEntry(plan.dark) };
  try {
    localStorage.setItem(CACHE_KEY, JSON.stringify(cache));
  } catch {
  }
}

interface AndroidChromeBridge {
  postMessage?: (message: string) => void;
}

type Rgb = [number, number, number];

function srgbLinear(c: number): number {
  const v = c / 255;
  return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
}

function isLightRgb(r: number, g: number, b: number): boolean {
  return 0.2126 * srgbLinear(r) + 0.7152 * srgbLinear(g) + 0.0722 * srgbLinear(b) > 0.1791;
}

function cssColorToRgba(raw: string): [number, number, number, number] | null {
  const color = raw.trim();
  if (!color || typeof document === 'undefined') return null;
  const canvas = document.createElement('canvas');
  canvas.width = 1;
  canvas.height = 1;
  const ctx = canvas.getContext('2d');
  if (!ctx) return null;
  ctx.clearRect(0, 0, 1, 1);
  ctx.fillStyle = 'rgba(0, 0, 0, 0)';
  ctx.fillStyle = color;
  ctx.fillRect(0, 0, 1, 1);
  const [r, g, b, a] = ctx.getImageData(0, 0, 1, 1).data;
  if (a === 0) return null;
  return [r, g, b, a];
}

function compositeOver(fg: [number, number, number, number], bg: Rgb): Rgb {
  if (fg[3] === 255) return [fg[0], fg[1], fg[2]];
  const alpha = fg[3] / 255;
  return [
    Math.round(fg[0] * alpha + bg[0] * (1 - alpha)),
    Math.round(fg[1] * alpha + bg[1] * (1 - alpha)),
    Math.round(fg[2] * alpha + bg[2] * (1 - alpha)),
  ];
}

function syncAndroidBars(theme: Theme): void {
  if (typeof window === 'undefined') return;
  const bridge = (window as unknown as { KalemAndroidChrome?: AndroidChromeBridge }).KalemAndroidChrome;
  if (!bridge?.postMessage) return;
  const fallbackRgb: Rgb = theme.base === 'light' ? [0xf1, 0xec, 0xe1] : [0x10, 0x0f, 0x0d];
  const style = getComputedStyle(document.documentElement);
  let backdrop = fallbackRgb;
  for (const raw of [style.getPropertyValue('--bg'), theme.tokens.bg ?? '']) {
    const rgba = cssColorToRgba(raw);
    if (rgba) {
      backdrop = compositeOver(rgba, fallbackRgb);
      break;
    }
  }
  let railRgb = backdrop;
  for (const raw of [style.getPropertyValue('--bg-rail'), theme.tokens['bg-rail'] ?? '']) {
    const rgba = cssColorToRgba(raw);
    if (rgba) {
      railRgb = compositeOver(rgba, backdrop);
      break;
    }
  }
  const argb = ((0xff << 24) | (railRgb[0] << 16) | (railRgb[1] << 8) | railRgb[2]) | 0;
  const lightIcons = isLightRgb(railRgb[0], railRgb[1], railRgb[2]);
  try {
    bridge.postMessage(JSON.stringify({ argb, lightIcons }));
  } catch {
  }
}

let switchToken = 0;
let appliedKey: string | null = null;
const nextFrame = (fn: () => void) => (typeof requestAnimationFrame === 'function' ? requestAnimationFrame(() => fn()) : setTimeout(fn, 16));

export function applyTheme(theme: Theme, plan: ApplyPlan = { follow: false, light: theme, dark: theme }): void {
  if (typeof document === 'undefined') return;
  const html = document.documentElement;
  const props = inlineProps(theme);
  const key = JSON.stringify([theme.id, theme.base, props, theme.glass !== null]);
  if (key === appliedKey && html.dataset.themeId === theme.id && html.dataset.theme === theme.base) {
    writeCache(theme, plan);
    syncAndroidBars(theme);
    return;
  }
  appliedKey = key;
  const token = ++switchToken;
  html.setAttribute('data-theme-switching', '');
  nextFrame(() =>
    nextFrame(() => {
      if (token === switchToken) html.removeAttribute('data-theme-switching');
    }),
  );

  html.dataset.theme = theme.base;
  html.dataset.themeId = theme.id;
  html.style.colorScheme = theme.base;
  for (const p of ALL_PROPS) html.style.removeProperty(p);
  for (const [p, v] of props) html.style.setProperty(p, v);
  html.style.removeProperty('background-color');

  writeCache(theme, plan);
  syncAndroidBars(theme);
  void syncGlass(theme.glass !== null, theme.base === 'dark');
}

export function resetApplied(): void {
  appliedKey = null;
}
