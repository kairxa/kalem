import type { Page } from '@playwright/test';

import { SAMPLE_TITLE } from '../../src/dev/mock-backend';
import { expect } from '../fixtures';
import { gotoWelcome, settled, ui, type Ui } from './ui';

export async function openMobileSample(page: Page): Promise<Ui> {
  const u = await gotoWelcome(page);
  await u.recent(SAMPLE_TITLE).click();
  await expect(u.welcome).toBeHidden();
  const form = await page.locator('html').getAttribute('data-mobile-form');
  if (form === 'tablet-land') {
    await expect(u.tree).toBeVisible();
  } else {
    await expect(page.getByTestId('mobile-spine')).toBeVisible();
  }
  await settled(page);
  return u;
}

export async function openMobileContents(page: Page): Promise<Ui> {
  const u = ui(page);
  if (!(await u.tree.isVisible())) {
    await u.contentsToggle.click();
    await expect(u.tree).toBeVisible();
  }
  return u;
}

export async function openMobileScene(page: Page, title: string): Promise<Ui> {
  const u = await openMobileContents(page);
  await u.node(title).click();
  await expect(u.sceneTitle).toHaveText(title);
  await expect(u.editor).toBeVisible();
  return u;
}

export async function openMobileComicScene(page: Page, title: string): Promise<Ui> {
  const u = await openMobileContents(page);
  await u.node(title).click();
  await expect(page.getByTestId('storyboard-bar')).toBeVisible();
  return u;
}

export async function openMobileSettings(
  page: Page,
  tab: 'general' | 'ai' | 'sync' | 'help' | 'about' = 'general',
): Promise<Ui> {
  const u = ui(page);
  if (!(await u.settingsSheet.isVisible())) {
    const form = await page.locator('html').getAttribute('data-mobile-form');
    if (form === 'tablet-land') {
      await u.settingsOpen.click();
    } else {
      const closeNotYet = page.getByTestId('mobile-not-yet-back');
      if (await closeNotYet.isVisible()) await closeNotYet.click();
      await openMobileContents(page);
      await page.getByTestId('contents').getByTestId('settings-open').click();
    }
    await expect(u.settingsSheet).toBeVisible();
  }
  const pageEl = page.getByTestId('settings-page');
  if ((await pageEl.getAttribute('data-page')) !== tab) {
    await page.getByTestId(`settings-tab-${tab}`).click();
  }
  await expect(pageEl).toHaveAttribute('data-page', tab);
  return u;
}
