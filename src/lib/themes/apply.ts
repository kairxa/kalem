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
  void syncGlass(theme.glass !== null, theme.base === 'dark');
}

export function resetApplied(): void {
  appliedKey = null;
}
