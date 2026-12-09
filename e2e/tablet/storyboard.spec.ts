import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { mock } from '../helpers/ipc';
import { openMobileScene } from '../helpers/mobile';
import { ui } from '../helpers/ui';

test.skip(!process.env.VITE_KALEM_FLAG_STORYBOARD, 'storyboard flag off');

type MobileWindow = Window & {
  __kalemAndroidBack?: {
    press: () => boolean;
    isRegistered: () => boolean;
  };
};

async function pressBack(page: Page): Promise<boolean> {
  return page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);
}

test.describe('Tablet Storyboard parity (Script + Read + Back)', () => {
  test('renders Script + Read with desktop-only controls hidden and Back returning to Script', async ({ page }) => {
    await page.goto('/');
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
    const u = ui(page);
    await expect(u.welcome).toBeVisible();
    await page.getByTestId('welcome-template-comic').click();
    await u.welcomeTitle.fill('Tablet Ink');
    await mock.dialog(page, '/home/writer/kalem-projects');
    await u.welcomeCreate.click();
    await openMobileScene(page, 'Chapter 1');

    await expect(page.getByTestId('storyboard-bar')).toBeVisible();
    await expect(page.getByTestId('storyboard-mode-board')).toHaveCount(0);
    await expect(page.getByTestId('storyboard-pdf-btn')).toHaveCount(0);

    await page.getByTestId('storyboard-mode-read').click();
    await expect(page.getByTestId('storyboard-read')).toBeVisible();
    await page.getByTestId('read-next').click();
    await expect(page.getByTestId('read-counter')).toContainText('2 /');

    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('storyboard-read')).toHaveCount(0);
    await expect(u.editor).toBeVisible();
  });
});
