import type { Page } from '@playwright/test';
import { test } from '../fixtures';

export const reviewOutput = () => `${test.info().project.outputDir}/design-review`;

export async function shot(page: Page, name: string) {
  await page.evaluate(() => document.fonts.ready);
  await page.screenshot({ path: `${reviewOutput()}/${name}.png` });
}
