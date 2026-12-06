import type { Page } from '@playwright/test';

import { SAMPLE_TITLE } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { gotoWelcome, settled } from '../helpers/ui';

async function openSampleTimeline(page: Page) {
  const u = await gotoWelcome(page);
  await u.recent(SAMPLE_TITLE).click();
  await expect(u.welcome).toBeHidden();
  await settled(page);
  await page.getByTestId('spine-timeline').click();
  await expect(page.getByTestId('timeline-view')).toBeVisible();
  await expect(page.getByTestId('timeline-slip').first()).toBeVisible();
  await settled(page);
}

test('closing a Timeline drawer hands the keys back to its toggle, so F/U/N/? keep working', async ({ page }) => {
  await openSampleTimeline(page);
  const filterToggle = page.getByTestId('timeline-filter-toggle');
  const trayToggle = page.getByTestId('timeline-unscheduled-toggle');
  const addToggle = page.getByTestId('timeline-add-toggle');

  await filterToggle.click();
  await expect(page.getByTestId('timeline-filter-text')).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('timeline-filter')).toHaveCount(0);
  await expect(filterToggle).toBeFocused();

  await page.keyboard.press('u');
  const tray = page.getByTestId('timeline-tray');
  await expect(tray).toBeVisible();
  await tray.locator('button.done').click();
  await expect(tray).toHaveCount(0);
  await expect(trayToggle).toBeFocused();

  await page.keyboard.press('n');
  const add = page.getByTestId('timeline-add-drawer');
  await expect(add).toBeVisible();
  await add.locator('input').first().focus();
  await page.keyboard.press('Escape');
  await expect(add).toHaveCount(0);
  await expect(addToggle).toBeFocused();

  await page.keyboard.press('/');
  await expect(page.getByTestId('timeline-filter')).toBeVisible();
  await page.getByTestId('timeline-filter').locator('button.act').last().click();
  await expect(page.getByTestId('timeline-filter')).toHaveCount(0);
  await expect(filterToggle).toBeFocused();

  await page.keyboard.press('?');
  await expect(page.getByTestId('timeline-guide')).toBeVisible();
});

test('the Help "Show me" ring is visible on the Timeline room, drawn inside its edge', async ({ page }) => {
  await openSampleTimeline(page);
  const room = page.getByTestId('timeline-view');
  const plain = await room.evaluate((el) => getComputedStyle(el).outlineStyle);
  expect(plain).toBe('none');
  await room.evaluate((el) => el.setAttribute('data-show-ring', ''));
  const ring = await room.evaluate((el) => {
    const s = getComputedStyle(el);
    return { style: s.outlineStyle, width: s.outlineWidth, offset: s.outlineOffset };
  });
  expect(ring).toEqual({ style: 'solid', width: '2px', offset: '-2px' });
});
