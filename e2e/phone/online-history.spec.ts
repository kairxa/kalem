import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { mock } from '../helpers/ipc';
import { openMobileSample, openMobileView } from '../helpers/mobile';

type MobileWindow = Window & {
  __kalemAndroidBack?: {
    press: () => boolean;
  };
};

async function pressBack(page: Page): Promise<boolean> {
  return page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);
}

test.describe('Phone Online History', () => {
  test.use({
    mockConfig: {
      capabilities: { sync: true },
      sync: { account: 'trial', book: 'synced' },
    },
  });

  test('navigates list to detail, enforces Back precedence, 44px targets, 320px/360px/412px fit, and axe', async ({ page }) => {
    await openMobileSample(page);
    await mock.syncPush(page, 'synced', {
      book: {
        history_inventory: { freshness: 'complete', confirmed: true, bytes: 3160 },
        history_publication: { enabled: true },
      },
    });

    await openMobileView(page, 'history');
    await expect(page.getByTestId('history-view')).toBeVisible();

    await page.getByTestId('history-tab-online').click();
    const tab = page.getByTestId('online-history-tab');
    await expect(tab).toBeVisible();
    const listCol = tab.locator('.list-col');
    const compareCol = tab.locator('.compare-col');
    await expect(listCol).toBeVisible();
    await expect(compareCol).toBeHidden();
    const firstRow = page.getByTestId('online-version-row').first();
    await expect(firstRow).toBeVisible();

    const rowBox = (await firstRow.boundingBox())!;
    expect(rowBox.height).toBeGreaterThanOrEqual(44);
    const devFilter = page.getByTestId('online-history-device-filter');
    await expect(devFilter).toBeVisible();
    expect((await devFilter.boundingBox())!.height).toBeGreaterThanOrEqual(44);

    for (const width of [320, 360, 412]) {
      await page.setViewportSize({ width, height: 740 });
      const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
      expect(overflow, `overflow at ${width}px`).toBeLessThanOrEqual(1);
    }
    await page.setViewportSize({ width: 412, height: 839 });
    expect(await axe(page, '[data-testid="online-history-tab"]')).toEqual([]);

    await firstRow.click();
    await expect(tab).toHaveAttribute('data-phone-detail', 'true');
    await expect(listCol).toBeHidden();
    await expect(compareCol).toBeVisible();
    await page.setViewportSize({ width: 844, height: 390 });
    await expect(listCol).toBeHidden();
    await expect(compareCol).toBeVisible();
    await page.setViewportSize({ width: 412, height: 839 });
    const backBtn = page.getByTestId('online-history-back-list');
    await expect(backBtn).toBeVisible();
    expect((await backBtn.boundingBox())!.height).toBeGreaterThanOrEqual(44);
    await expect(page.getByTestId('compare-view')).toBeVisible();

    await page.getByTestId('online-restore-replace').click();
    await expect(page.getByTestId('online-restore-confirm-box')).toBeVisible();

    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('online-restore-confirm-box')).toBeHidden();
    await expect(tab).toHaveAttribute('data-phone-detail', 'true');

    expect(await pressBack(page)).toBe(true);
    await expect(tab).not.toHaveAttribute('data-phone-detail', 'true');
    await expect(page.getByTestId('history-view')).toBeVisible();

    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('history-view')).toBeHidden();
  });
});
