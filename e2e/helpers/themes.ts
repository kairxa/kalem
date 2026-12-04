import { expect, type Locator, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { openSettings, ui } from './ui';

const root = join(dirname(fileURLToPath(import.meta.url)), '../..');

export const BUILTIN_IDS = ['utsuwa-dark', 'utsuwa-light', 'paper', 'high-contrast', 'glass'] as const;
export type BuiltinId = (typeof BUILTIN_IDS)[number];

export const themeTid = {
  section: 'settings-theme',
  follow: 'theme-follow',
  grid: 'theme-grid',
  card: 'theme-card',
  swatch: 'theme-swatch',
  forLight: 'theme-for-light',
  forDark: 'theme-for-dark',
  add: 'theme-add',
  folder: 'theme-folder',
  missing: 'theme-missing',
  glassNote: 'glass-note',
} as const;

export const themeSection = (page: Page) => page.getByTestId(themeTid.section);
export const followBox = (page: Page) => page.getByTestId(themeTid.follow);
export const themeGrid = (page: Page) => page.getByTestId(themeTid.grid);
export const themeCards = (page: Page) => page.getByTestId(themeTid.card);
export const themeCard = (page: Page, id: string): Locator => page.locator(`[data-testid="theme-card"][data-theme-id="${id}"]`);
export const themeCell = (page: Page, id: string): Locator =>
  page.getByTestId('theme-cell').filter({ has: page.locator(`[data-testid="theme-card"][data-theme-id="${id}"]`) });
export const glassNote = (page: Page) => page.getByTestId(themeTid.glassNote);

export async function removeTheme(page: Page, id: string): Promise<void> {
  await themeCell(page, id).getByTestId('theme-card-remove').click();
  await expect(page.getByTestId('confirm-sheet')).toBeVisible();
  await page.getByTestId('confirm-ok').click();
  await expect(themeCard(page, id)).toHaveCount(0);
}

export async function openAppearance(page: Page): Promise<void> {
  if (!(await ui(page).settingsSheet.isVisible())) await openSettings(page);
  await themeSection(page).scrollIntoViewIfNeeded();
  await expect(themeSection(page)).toBeVisible();
}

export async function setFollow(page: Page, on: boolean): Promise<void> {
  await followBox(page).setChecked(on);
  await expect(followBox(page)).toBeChecked({ checked: on });
}

export async function chooseTheme(page: Page, id: string): Promise<void> {
  if (await followBox(page).isChecked()) await setFollow(page, false);
  await themeCard(page, id).scrollIntoViewIfNeeded();
  await themeCard(page, id).click();
  await expect(page.locator('html')).toHaveAttribute('data-theme-id', id);
}

export interface HtmlTheme {
  id: string | null;
  base: string | null;
  glass: string | null;
  engine: string | null;
  switching: string | null;
  colorScheme: string;
  styleText: string;
  bodyBg: string;
  htmlBg: string;
}

export function htmlTheme(page: Page): Promise<HtmlTheme> {
  return page.evaluate(() => {
    const h = document.documentElement;
    return {
      id: h.getAttribute('data-theme-id'),
      base: h.getAttribute('data-theme'),
      glass: h.getAttribute('data-glass'),
      engine: h.getAttribute('data-engine'),
      switching: h.getAttribute('data-theme-switching'),
      colorScheme: h.style.colorScheme,
      styleText: h.style.cssText,
      bodyBg: getComputedStyle(document.body).backgroundColor,
      htmlBg: getComputedStyle(h).backgroundColor,
    };
  });
}

export interface ThemeData {
  id: string;
  base: 'dark' | 'light';
  name: { en: string; id: string };
  tokens: Record<string, string>;
  glass: Record<string, string> | null;
}

const readTheme = (id: string): { id?: string; base?: string; name?: string | { en?: string; id?: string }; tokens?: Record<string, string>; glass?: Record<string, string> } =>
  JSON.parse(readFileSync(join(root, 'src/lib/themes/builtin', `${id}.json`), 'utf8'));

export function builtinTheme(id: BuiltinId): ThemeData {
  const raw = readTheme(id);
  const base = (raw.base === 'light' ? 'light' : 'dark') as 'dark' | 'light';
  const utsuwa = readTheme(base === 'light' ? 'utsuwa-light' : 'utsuwa-dark');
  const name = typeof raw.name === 'string' ? { en: raw.name, id: raw.name } : { en: raw.name?.en ?? id, id: raw.name?.id ?? raw.name?.en ?? id };
  return { id, base, name, tokens: { ...(utsuwa.tokens ?? {}), ...(raw.tokens ?? {}) }, glass: raw.glass ?? null };
}

export async function computedColor(page: Page, cssValue: string): Promise<string> {
  return page.evaluate((v) => {
    const probe = document.createElement('span');
    probe.style.color = v;
    document.body.append(probe);
    const out = getComputedStyle(probe).color;
    probe.remove();
    return out;
  }, cssValue);
}

export function alpha(css: string): number {
  const s = css.trim().toLowerCase();
  if (s === 'transparent') return 0;
  const slash = /\/\s*([\d.]+)(%?)\s*\)\s*$/.exec(s);
  if (slash) return Number(slash[1]) / (slash[2] ? 100 : 1);
  const comma = /^rgba\(\s*[^,]+,[^,]+,[^,]+,\s*([\d.]+)(%?)\s*\)$/.exec(s);
  if (comma) return Number(comma[1]) / (comma[2] ? 100 : 1);
  if (/^(rgb|hsl|oklch|oklab|lab|lch|color)\(/.test(s)) return 1;
  throw new Error(`not a colour: ${css}`);
}

export interface FirstFrame {
  id: string | null;
  base: string | null;
  bg: string;
}

export async function firstFrameRecorder(page: Page): Promise<void> {
  await page.addInitScript(() => {
    requestAnimationFrame(() => {
      const h = document.documentElement;
      (window as unknown as { __firstFrame: unknown }).__firstFrame = {
        id: h.getAttribute('data-theme-id'),
        base: h.getAttribute('data-theme'),
        bg: getComputedStyle(h).backgroundColor,
      };
    });
  });
}

export function readFirstFrame(page: Page): Promise<FirstFrame> {
  return page.waitForFunction(() => (window as unknown as { __firstFrame?: unknown }).__firstFrame, null, { timeout: 5_000 }).then(() =>
    page.evaluate(() => (window as unknown as { __firstFrame: FirstFrame }).__firstFrame),
  );
}

export function noRunningTransitions(page: Page): Promise<boolean> {
  return page.evaluate(() => document.getAnimations().filter((a) => a.playState === 'running' && a instanceof CSSTransition).length === 0);
}

export interface RequestLog {
  urls: string[];
  outside(): string[];
}

export function collectRequests(page: Page): RequestLog {
  const urls: string[] = [];
  page.on('request', (r) => urls.push(r.url()));
  return { urls, outside: () => requestsOutsideApp(urls, new URL(page.url() === 'about:blank' ? 'http://127.0.0.1' : page.url()).origin) };
}

export function requestsOutsideApp(urls: string[], origin: string): string[] {
  return urls.filter((u) => !(u.startsWith(origin + '/') || u === origin || /^(data|blob|about):/.test(u)));
}

export interface SwatchColours {
  ground: string;
  colours: string[];
}

export function swatchColours(_page: Page, card: Locator): Promise<SwatchColours> {
  return card.getByTestId(themeTid.swatch).evaluate((sw) => {
    const transparent = (c: string) => c === 'transparent' || /(\/\s*0\s*\)|,\s*0\s*\))$/.test(c);
    const colours: string[] = [];
    for (const el of sw.querySelectorAll('*')) {
      const cs = getComputedStyle(el);
      if (!transparent(cs.backgroundColor)) colours.push(cs.backgroundColor);
      if ([...el.childNodes].some((n) => n.nodeType === Node.TEXT_NODE && n.textContent?.trim())) colours.push(cs.color);
    }
    return { ground: getComputedStyle(sw).backgroundColor, colours };
  });
}

export function isSubsequence<T>(hay: T[], needle: T[]): boolean {
  let i = 0;
  for (const x of hay) if (i < needle.length && x === needle[i]) i++;
  return i === needle.length;
}

export async function caretOnLanternsMention(page: Page): Promise<void> {
  const { cmDoc, setCaret } = await import('./ui');
  await page.addStyleTag({ content: '.cm-cursorLayer { visibility: hidden !important; }' });
  const doc = await cmDoc(page);
  const at = doc.indexOf('Kai Asano');
  if (at !== 0 && doc[at - 1] !== '\n') throw new Error('"Kai Asano" does not start its line');
  await setCaret(page, at);
  await expect(ui(page).codexCard).toHaveAttribute('data-entry-id', 'kaiasano');
  await expect(ui(page).synopsisNote).toBeVisible();
}

export function normalisedColour(page: Page, value: string): Promise<string> {
  return page.evaluate((v) => {
    const probe = document.createElement('span');
    probe.style.color = v;
    document.body.appendChild(probe);
    const c = getComputedStyle(probe).color;
    probe.remove();
    return c;
  }, value);
}

export const pageLine = (page: Page) => normalisedColour(page, 'var(--line)');

export function ringOf(el: Locator): Promise<{ colour: string | null; width: number | null }> {
  return el.evaluate((node) => {
    const norm = (v: string) => {
      const probe = document.createElement('span');
      probe.style.color = v;
      document.body.appendChild(probe);
      const c = getComputedStyle(probe).color;
      probe.remove();
      return c;
    };
    const cs = getComputedStyle(node);
    if (cs.outlineStyle !== 'none' && parseFloat(cs.outlineWidth) > 0) return { colour: norm(cs.outlineColor), width: parseFloat(cs.outlineWidth) };
    const shadows: string[] = [];
    let depth = 0;
    let cur = '';
    for (const ch of cs.boxShadow) {
      if (ch === '(') depth++;
      if (ch === ')') depth--;
      if (ch === ',' && depth === 0) (shadows.push(cur.trim()), (cur = ''));
      else cur += ch;
    }
    if (cur.trim()) shadows.push(cur.trim());
    for (const sh of shadows) {
      if (sh === 'none') continue;
      const colour = /^(rgba?\([^)]*\)|color\([^)]*\)|oklch\([^)]*\)|oklab\([^)]*\)|lab\([^)]*\)|lch\([^)]*\)|#[0-9a-f]+)/i.exec(sh)?.[0] ?? /(rgba?\([^)]*\)|color\([^)]*\)|oklch\([^)]*\))\s*$/i.exec(sh)?.[0];
      if (!colour) continue;
      const nums = sh.replace(colour, '').match(/-?[\d.]+px/g) ?? [];
      return { colour: norm(colour), width: nums[3] ? parseFloat(nums[3]) : null };
    }
    return { colour: null, width: null };
  });
}
