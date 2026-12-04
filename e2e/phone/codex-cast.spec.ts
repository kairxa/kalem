import { expect, test } from '../fixtures';
import { openMobileContents, openMobileSample } from '../helpers/mobile';

type MobileWindow = Window & {
  __kalemAndroidBack?: { press: () => boolean };
};

test.describe('Phone Cast & World gallery', () => {
  test('opens from Contents, defaults to compact list, toggles grid, and returns on Back', async ({ page }) => {
    await openMobileSample(page);
    await openMobileContents(page);
    await page.getByTestId('codex-browse').click();

    await expect(page.getByTestId('codex-view')).toBeVisible();
    await expect(page.getByTestId('contents')).toBeHidden();
    await expect(page.getByTestId('cast-list').first()).toBeVisible();
    await expect(page.getByTestId('cast-list-row')).toHaveCount(7);
    await expect(page.getByTestId('cast-names-open')).toHaveCount(0);

    await page.getByTestId('cast-layout-grid').click();
    await expect(page.getByTestId('cast-grid').first()).toBeVisible();
    await expect(page.getByTestId('cast-card')).toHaveCount(7);

    await page.getByTestId('cast-card').filter({ hasText: 'Mara Kisaragi' }).click();
    await expect(page.getByTestId('phone-folio-lead')).toBeVisible();
    await expect(page.getByTestId('editor-host')).toBeVisible();
    await expect(page.getByTestId('phone-entry-details')).not.toHaveAttribute('open');

    const backToCast = await page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);
    expect(backToCast).toBe(true);
    await expect(page.getByTestId('codex-view')).toBeVisible();

    const handled = await page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);
    expect(handled).toBe(true);
    await expect(page.getByTestId('codex-view')).toBeHidden();
  });
});
