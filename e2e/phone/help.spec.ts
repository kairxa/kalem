import { expect, test } from '../fixtures';
import { walkHelpShowPlaces } from '../helpers/helpWalk';
import { mock } from '../helpers/ipc';
import { openMobileSample, openMobileScene, openMobileSettings } from '../helpers/mobile';

for (const lang of ['en', 'id'] as const) {
  test.describe(`Phone Help (${lang})`, () => {
    test.use({ mockConfig: { capabilities: { sync: false }, settings: { locale: lang } } });

    test('Show me walks every entry with Android wording and computer placeholders', async ({ page }) => {
      test.setTimeout(240_000);
      await openMobileSample(page);
      await openMobileScene(page, 'Platform at Dusk');
      await walkHelpShowPlaces(page, {
        lang,
        sync: false,
        compact: 'phone',
        platform: 'android',
        openHelp: async () => {
          await openMobileSettings(page, 'help');
        },
        closeAfterStep: async () => {
          const notYetBack = page.getByTestId('mobile-not-yet-back');
          if (await notYetBack.isVisible()) await notYetBack.click();
          const snapshotSheet = page.getByTestId('snapshot-sheet');
          if (await snapshotSheet.isVisible()) {
            await page.keyboard.press('Escape');
            await expect(snapshotSheet).toBeHidden();
          }
          const contentsClose = page.getByTestId('mobile-contents-close');
          if (await contentsClose.isVisible()) await contentsClose.click();
          if (await page.getByTestId('settings-sheet').isVisible()) {
            await page.keyboard.press('Escape');
            await expect(page.getByTestId('settings-sheet')).toBeHidden();
          }
        },
      });
    });
  });
}

test.describe('Phone Help with Sync on', () => {
  test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: 'en' } } });

  test('Sync entries show Android wording and ring sync-state on the bottom spine', async ({ page }) => {
    await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');
    await mock.syncPush(page, 'synced');
    await expect(page.getByTestId('sync-state')).toBeVisible();
    await openMobileSettings(page, 'help');
    const saveEntry = page.locator('[data-testid="help-entry"][data-slug="do-i-need-to-save"]');
    await saveEntry.locator('summary').click();
    await expect(saveEntry).toContainText('this device');
    await expect(saveEntry.locator('.where')).toContainText('Bottom bar:');
    const syncStatus = page.locator('[data-testid="help-entry"][data-slug="sync-status"]');
    await syncStatus.locator('summary').click();
    await expect(syncStatus.locator('.where')).toContainText('Bottom bar, beside the save line');
    await syncStatus.getByTestId('help-show').click();
    await expect(page.getByTestId('settings-sheet')).toBeHidden();
    await expect(page.getByTestId('sync-state')).toBeVisible();
  });

  test('Help and About open Report a problem on Android phone and About hides Updates', async ({ page }) => {
    await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');
    await openMobileSettings(page, 'help');
    await page.getByTestId('help-report').click();
    await expect(page.getByTestId('settings-sheet')).toBeHidden();
    await expect(page.getByTestId('report-sheet')).toBeVisible();
    await page.getByTestId('report-close').click();
    await expect(page.getByTestId('report-sheet')).toBeHidden();
    await expect(page.getByTestId('settings-sheet')).toBeVisible();

    await page.getByTestId('settings-tab-about').click();
    await expect(page.getByTestId('settings-updates')).toHaveCount(0);
    await page.getByTestId('about-report').click();
    await expect(page.getByTestId('report-sheet')).toBeVisible();
    await page.getByTestId('report-details').locator('summary').click();
    await expect(page.getByTestId('report-details')).toContainText('Android 15 (aarch64)');
    await page.getByTestId('report-close').click();
    await page.getByTestId('settings-close').click();

    await mock.syncPush(page, 'ask-bulk');
    const toastAction = page.getByTestId('toast-action').first();
    await expect(toastAction).toBeVisible();
    const hitOk = await toastAction.evaluate((el) => {
      const r = el.getBoundingClientRect();
      const cx = r.left + r.width / 2;
      const topEl = document.elementFromPoint(cx, r.top - 10);
      const botEl = document.elementFromPoint(cx, r.bottom + 10);
      return topEl === el && botEl === el;
    });
    expect(hitOk).toBe(true);
  });
});
