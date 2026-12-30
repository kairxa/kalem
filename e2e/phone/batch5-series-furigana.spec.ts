import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { openMobileContents, openMobileSample, openMobileView } from '../helpers/mobile';

type MobileWindow = Window & {
  __kalemAndroidBack?: {
    press: () => boolean;
    isRegistered: () => boolean;
  };
};

async function pressBack(page: Page): Promise<boolean> {
  return page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);
}

test.describe('Phone Batch 5: Series Modal & Furigana Popover', () => {
  test('opens Furigana and Series on phone with 44px touch targets, Back dismissal, and <= 1px overflow', async ({ page }) => {
    const u = await openMobileSample(page);
    await expect(u.editor).toBeVisible();

    await u.editor.click();
    await page.keyboard.press('Control+End');
    await page.keyboard.type(' {漢字|かんじ}');

    const rt = u.editor.locator('ruby.cm-ruby rt.cm-ruby-rt').first();
    await expect(rt).toBeVisible();
    await rt.click();

    const pop = page.getByTestId('furigana-popover');
    await expect(pop).toBeVisible();
    expect(await pressBack(page)).toBe(true);
    await expect(pop).toBeHidden();

    await openMobileContents(page);
    await page.getByTestId('mobile-series-open').click();
    const modal = page.getByTestId('series-modal');
    await expect(modal).toBeVisible();

    await page.getByTestId('series-create-input').fill('Harbour Mobile');
    await page.getByTestId('series-create-submit').click();
    await expect(page.getByTestId('series-overview-title')).toHaveText('Harbour Mobile');
    await page.getByTestId('series-link-current').click();
    await expect(page.getByTestId('series-book-row')).toHaveCount(1);

    const closeBox = await page.getByTestId('series-modal-close').boundingBox();
    expect(closeBox?.height ?? 0).toBeGreaterThanOrEqual(44);
    expect(closeBox?.width ?? 0).toBeGreaterThanOrEqual(44);

    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    expect(overflow).toBeLessThanOrEqual(1);
    expect(await axe(page, '[data-testid="series-modal"]')).toEqual([]);

    expect(await pressBack(page)).toBe(true);
    await expect(modal).toBeHidden();

    await openMobileView(page, 'codex');
    await page.getByTestId('codex-tab-series').click();
    await expect(page.getByTestId('series-codex-view')).toBeVisible();

    const firstRow = page.getByTestId('series-codex-row').first();
    await expect(firstRow).toBeVisible();
    await firstRow.click();

    const backBtn = page.getByTestId('series-detail-back');
    await expect(backBtn).toBeVisible();
    const deskInert = await page.locator('main.desk').evaluate((el) => el.hasAttribute('inert'));
    expect(deskInert).toBe(false);
    await backBtn.click();
    await expect(backBtn).toBeHidden();

    await firstRow.click();
    await expect(backBtn).toBeVisible();
    expect(await pressBack(page)).toBe(true);
    await expect(backBtn).toBeHidden();
    await expect(firstRow).toBeVisible();
  });
});
