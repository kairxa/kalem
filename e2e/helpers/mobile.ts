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

export type MobileTargetView =
  | 'write'
  | 'corkboard'
  | 'outliner'
  | 'plot'
  | 'plan'
  | 'timeline'
  | 'codex'
  | 'names'
  | 'history'
  | 'research';

async function openMobileRoom(page: Page, room: 'write' | 'board' | 'plot' | 'codex' | 'history'): Promise<void> {
  const form = await page.locator('html').getAttribute('data-mobile-form');
  if (form === 'tablet-land') {
    await page.getByTestId(`spine-${room}`).click();
    return;
  }
  if (form === 'tablet') {
    await page.getByTestId('tablet-spine-views').getByTestId(`view-tab-${room}`).click();
    return;
  }
  const contentsClose = page.getByTestId('mobile-contents-close');
  if (await contentsClose.isVisible()) await contentsClose.click();
  await page.getByTestId('mobile-room-toggle').click();
  const menu = page.getByTestId('mobile-room-menu');
  await expect(menu).toBeVisible();
  await menu.getByTestId(`view-tab-${room}`).click();
}

export async function openMobileView(page: Page, view: MobileTargetView): Promise<void> {
  if (view === 'write' || view === 'history') {
    await openMobileRoom(page, view);
    return;
  }
  if (view === 'research') {
    await openMobileContents(page);
    await page.getByTestId('research-open').click();
    return;
  }
  if (view === 'corkboard' || view === 'outliner') {
    await openMobileRoom(page, 'board');
    const target = page.getByTestId(`board-switch-${view}`);
    await expect(target).toBeVisible();
    if ((await target.getAttribute('aria-current')) !== 'page') await target.click();
    return;
  }
  if (view === 'plot' || view === 'plan' || view === 'timeline') {
    await openMobileRoom(page, 'plot');
    if (view === 'plot') {
      const gridBtn = page.getByTestId('plan-close');
      if (await gridBtn.isVisible()) await gridBtn.click();
    } else if (view === 'plan') {
      const planBtn = page.getByTestId('plot-plan');
      await expect(planBtn).toBeVisible();
      if ((await planBtn.getAttribute('aria-current')) !== 'page') await planBtn.click();
    } else {
      const tlBtn = page.getByTestId('plot-timeline');
      await expect(tlBtn).toBeVisible();
      if ((await tlBtn.getAttribute('aria-current')) !== 'page') await tlBtn.click();
    }
    return;
  }
  await openMobileRoom(page, 'codex');
  const codexTarget = page.getByTestId(view === 'names' ? 'cast-names-open' : 'codex-tab-cast');
  await expect(codexTarget).toBeVisible();
  if ((await codexTarget.getAttribute('aria-current')) !== 'page') await codexTarget.click();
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
