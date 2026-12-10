import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { mock } from '../helpers/ipc';
import { openMobileScene } from '../helpers/mobile';
import { ui } from '../helpers/ui';

type MobileWindow = Window & {
  __kalemAndroidBack?: {
    press: () => boolean;
    isRegistered: () => boolean;
  };
};

async function pressBack(page: Page): Promise<boolean> {
  return page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);
}

test.describe('Phone Storyboard parity (Script + Read + Back)', () => {
  test('hides desktop-only board/PDF controls, runs Script comicMode, Read preview, and Back exits cleanly', async ({ page }) => {
    await page.goto('/');
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
    const u = ui(page);
    await expect(u.welcome).toBeVisible();
    await page.getByTestId('welcome-template-comic').click();
    await u.welcomeTitle.fill('Phone Ink');
    await mock.dialog(page, '/home/writer/kalem-projects');
    await u.welcomeCreate.click();
    await openMobileScene(page, 'Chapter 1');

    await expect(page.getByTestId('storyboard-bar')).toBeVisible();
    await expect(page.getByTestId('storyboard-board')).toHaveCount(0);
    await expect(page.getByTestId('storyboard-mode-script')).toBeVisible();
    await expect(page.getByTestId('storyboard-mode-read')).toBeVisible();
    await expect(page.getByTestId('storyboard-mode-board')).toHaveCount(0);
    await expect(page.getByTestId('storyboard-layout-btn')).toHaveCount(0);
    await expect(page.getByTestId('storyboard-refresh-btn')).toHaveCount(0);
    await expect(page.getByTestId('storyboard-pdf-btn')).toHaveCount(0);

    await page.getByTestId('companion-toggle').click();
    await expect(page.getByTestId('companion-body')).toBeVisible();
    await expect(page.getByTestId('companion-body')).not.toContainText('Drop rough');
    await expect(page.getByTestId('companion-body').getByRole('button')).toHaveCount(0);
    await page.getByTestId('companion-toggle').click();

    await page.getByTestId('storyboard-sheet-btn').click();
    await expect(page.getByTestId('chapter-sheet-dialog')).toBeVisible();
    await expect(page.getByTestId('sheet-copy-all')).toBeVisible();
    await expect(page.getByTestId('sheet-save-txt')).toHaveCount(0);

    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('chapter-sheet-dialog')).toHaveCount(0);

    await page.getByTestId('storyboard-mode-read').click();
    await expect(page.getByTestId('storyboard-read')).toBeVisible();
    await expect(page.getByTestId('read-counter')).toContainText('1 /');
    await expect(page.getByTestId('read-page-0')).toBeVisible();
    await expect(page.getByTestId('read-page-1')).toBeHidden();

    await page.getByTestId('read-dialogue-drawer-btn').click();
    await expect(page.getByTestId('read-dialogue-drawer')).toBeVisible();
    await page.getByTestId('read-dialogue-drawer-btn').click();
    await expect(page.getByTestId('read-dialogue-drawer')).toHaveCount(0);

    await page.evaluate(() => {
      const el = document.querySelector('[data-testid="storyboard-read"]')!;
      const start = new Touch({ identifier: 1, target: el, clientX: 60, clientY: 200 });
      const end = new Touch({ identifier: 1, target: el, clientX: 240, clientY: 202 });
      el.dispatchEvent(new TouchEvent('touchstart', { touches: [start], changedTouches: [start], bubbles: true }));
      el.dispatchEvent(new TouchEvent('touchend', { touches: [], changedTouches: [end], bubbles: true }));
    });
    await expect(page.getByTestId('read-counter')).toContainText('2 /');
    await expect(page.getByTestId('read-page-1')).toBeVisible();
    await expect(page.getByTestId('read-page-0')).toBeHidden();

    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('storyboard-read')).toHaveCount(0);
    await expect(u.editor).toBeVisible();
  });
});
