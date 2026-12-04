import { expect, type Page } from '@playwright/test';

export async function expectNoKitLeak(page: Page, key: string): Promise<void> {
  const plain = key.replace(/-/g, '');
  const groups = Array.from({ length: 7 }, (_, i) => plain.slice(i * 4, i * 4 + 4));
  const spaced = groups.join(' ');
  const outside = await page.evaluate(() => {
    const clone = document.body.cloneNode(true) as HTMLElement;
    clone.querySelector('[data-testid="sync-kit-paper"]')?.remove();
    return clone.outerHTML;
  });
  for (const form of [key, plain, spaced]) expect(outside).not.toContain(form);
  for (const group of groups) expect(outside).not.toContain(group);
  const log = await page.evaluate(() => JSON.stringify(window.__kalemIpcLog));
  for (const form of [key, plain, spaced]) expect(log).not.toContain(form);
}
