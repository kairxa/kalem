import type { Locator, Page } from '@playwright/test';

import { alpha, computedColor } from './themes';

interface Paint {
  bg: string;
  backdrop: string;
}

const paintOf = (loc: Locator): Promise<Paint> =>
  loc.first().evaluate((el) => {
    const cs = getComputedStyle(el);
    return { bg: cs.backgroundColor, backdrop: cs.getPropertyValue('backdrop-filter') || cs.getPropertyValue('-webkit-backdrop-filter') };
  });

export async function pageOpaqueProblems(page: Page, bg?: string): Promise<string[]> {
  const out: string[] = [];
  const main = page.locator('main[data-page]');
  if ((await main.count()) !== 1) return [`${await main.count()} main[data-page] elements, wanted 1`];
  const p = await paintOf(main);
  if (alpha(p.bg) !== 1) out.push(`main[data-page] background ${p.bg} is see-through`);
  if (bg !== undefined) {
    const want = await computedColor(page, bg);
    if (p.bg !== want) out.push(`main[data-page] background ${p.bg}, wanted ${want}`);
  }
  return out;
}

export const engineOf = (page: Page) => page.evaluate(() => document.documentElement.getAttribute('data-engine'));

export async function frostedProblems(name: string, loc: Locator, engine: 'chromium' | 'webkit'): Promise<string[]> {
  const out: string[] = [];
  if ((await loc.count()) === 0) return [`${name}: not on screen`];
  const p = await paintOf(loc);
  if (!(alpha(p.bg) < 1)) out.push(`${name}: background ${p.bg} is opaque`);
  if (!p.backdrop.includes('blur(')) out.push(`${name}: backdrop-filter "${p.backdrop}" has no blur(`);
  if (engine === 'chromium' && !p.backdrop.includes('url(')) out.push(`${name}: backdrop-filter "${p.backdrop}" has no refraction url(`);
  if (engine === 'webkit' && p.backdrop.includes('url(')) out.push(`${name}: backdrop-filter "${p.backdrop}" has a refraction url( on WebKit`);
  return out;
}

export async function solidProblems(name: string, loc: Locator): Promise<string[]> {
  const out: string[] = [];
  if ((await loc.count()) === 0) return [`${name}: not on screen`];
  const p = await paintOf(loc);
  if (alpha(p.bg) !== 1) out.push(`${name}: background ${p.bg} is see-through`);
  if (p.backdrop && p.backdrop !== 'none') out.push(`${name}: backdrop-filter "${p.backdrop}" on a solid surface`);
  return out;
}
