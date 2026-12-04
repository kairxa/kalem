import { expect, test } from '../fixtures';
import { openMobileSample, openMobileScene } from '../helpers/mobile';

type MobileWindow = Window & {
  __kalemAndroidBack?: { press: () => boolean; isRegistered: () => boolean };
};

test.describe('Phone Timeline modal isolation', () => {
  test('detail sheet guards competing spine controls, toggles closed, and does not reopen on return', async ({ page }) => {
    await openMobileSample(page);
    await page.getByTestId('mobile-timeline-toggle').click();
    await expect(page.getByTestId('timeline-view')).toBeVisible();
    await expect(page.getByTestId('timeline-rail-card').first()).toBeVisible();

    await page.getByTestId('timeline-rail-card').first().click();
    await expect(page.getByTestId('timeline-phone-sheet')).toBeVisible();

    for (const id of ['contents-toggle', 'mobile-timeline-toggle', 'focus-toggle']) {
      const inert = await page.getByTestId(id).evaluate((el) => !!el.closest('[inert]'));
      expect(inert, `${id} inert while phone detail sheet open`).toBe(true);
    }
    const marginInert = await page.getByTestId('mobile-margin-toggle').evaluate((el) => !!el.closest('[inert]'));
    expect(marginInert).toBe(false);

    await page.getByTestId('mobile-margin-toggle').click();
    await expect(page.getByTestId('timeline-phone-sheet')).toHaveCount(0);

    const contentsInertAfter = await page.getByTestId('contents-toggle').evaluate((el) => !!el.closest('[inert]'));
    expect(contentsInertAfter).toBe(false);

    await openMobileScene(page, 'Platform at Dusk');
    await expect(page.getByTestId('editor-host')).toBeVisible();

    await page.getByTestId('mobile-timeline-toggle').click();
    await expect(page.getByTestId('timeline-view')).toBeVisible();
    await expect(page.getByTestId('timeline-rail-card').first()).toBeVisible();
    await expect(page.getByTestId('timeline-phone-sheet')).toHaveCount(0);
  });

  test('navigating from an open detail sheet unmounts cleanly without reopening on return', async ({ page }) => {
    await openMobileSample(page);
    await page.getByTestId('mobile-timeline-toggle').click();
    await expect(page.getByTestId('timeline-rail-card').first()).toBeVisible();

    const sceneCard = page.getByTestId('timeline-rail-card').filter({ hasText: 'Platform at Dusk' }).first();
    await sceneCard.click();
    await expect(page.getByTestId('timeline-phone-sheet')).toBeVisible();

    const openBtn = page.getByTestId('timeline-phone-sheet').getByTestId('timeline-open-write');
    await expect(openBtn).toBeVisible();
    await openBtn.click();
    await expect(page.getByTestId('editor-host')).toBeVisible();
    await expect(page.getByTestId('timeline-phone-sheet')).toHaveCount(0);

    const contentsInertInWrite = await page.getByTestId('contents-toggle').evaluate((el) => !!el.closest('[inert]'));
    expect(contentsInertInWrite).toBe(false);

    await page.getByTestId('mobile-timeline-toggle').click();
    await expect(page.getByTestId('timeline-view')).toBeVisible();
    await expect(page.getByTestId('timeline-rail-card').first()).toBeVisible();
    await expect(page.getByTestId('timeline-phone-sheet')).toHaveCount(0);
  });

  test('Android Back arms for and dismisses Timeline phone detail and Calendar sheets, then returns to Write', async ({ page }) => {
    await openMobileSample(page);
    await page.getByTestId('mobile-timeline-toggle').click();
    await expect(page.getByTestId('timeline-rail-card').first()).toBeVisible();

    await expect.poll(() => page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.isRegistered() ?? false)).toBe(true);

    await page.getByTestId('timeline-rail-card').first().click();
    await expect(page.getByTestId('timeline-phone-sheet')).toBeVisible();
    await expect.poll(() => page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.isRegistered() ?? false)).toBe(true);

    const closedDetail = await page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);
    expect(closedDetail).toBe(true);
    await expect(page.getByTestId('timeline-phone-sheet')).toHaveCount(0);
    await expect(page.getByTestId('timeline-view')).toBeVisible();

    await page.getByTestId('timeline-cal-trigger').click();
    await expect(page.getByTestId('timeline-calendar-sheet')).toBeVisible();

    const closedCal = await page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);
    expect(closedCal).toBe(true);
    await expect(page.getByTestId('timeline-calendar-sheet')).toHaveCount(0);
    await expect(page.getByTestId('timeline-view')).toBeVisible();

    const backToWrite = await page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);
    expect(backToWrite).toBe(true);
    await expect(page.getByTestId('timeline-view')).toHaveCount(0);
    await expect.poll(() => page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.isRegistered() ?? false)).toBe(false);
  });
});
