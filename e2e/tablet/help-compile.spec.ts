import { expect, test } from '../fixtures';
import { openMobileSample, openMobileSettings } from '../helpers/mobile';

type MobileWindow = Window & { __kalemAndroidBack?: { press: () => boolean } };

test('Help "Show me" for Compile shows the not-yet screen on Android tablets, never the Compile sheet', async ({ page }, testInfo) => {
  await openMobileSample(page);
  await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
  const form = testInfo.project.name === 'tablet-landscape' ? 'tablet-land' : 'tablet';
  await expect(page.locator('html')).toHaveAttribute('data-mobile-form', form);

  await openMobileSettings(page, 'help');
  const details = page.locator('[data-testid="help-entry"][data-slug="export-to-word"]');
  if (!(await details.evaluate((d) => (d as HTMLDetailsElement).open))) await details.locator('summary').click();
  const show = details.getByTestId('help-show');
  await expect(show).toHaveAttribute('data-place', 'compile');
  await show.click();

  await expect(page.getByTestId('settings-sheet')).toBeHidden();
  const notYet = page.getByTestId('mobile-not-yet');
  await expect(notYet).toBeVisible();
  await expect(notYet).toHaveAttribute('data-view', 'compile');
  await expect(page.getByTestId('compile-sheet')).toHaveCount(0);
  expect(await page.evaluate(() => !!document.querySelector('main.desk')?.hasAttribute('inert'))).toBe(true);

  const handled = await page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);
  expect(handled).toBe(true);
  await expect(notYet).toHaveCount(0);
  await expect(page.getByTestId('compile-sheet')).toHaveCount(0);
  expect(await page.evaluate(() => !!document.querySelector('main.desk')?.hasAttribute('inert'))).toBe(false);

  await openMobileSettings(page, 'help');
  const detailsAgain = page.locator('[data-testid="help-entry"][data-slug="export-to-word"]');
  if (!(await detailsAgain.evaluate((d) => (d as HTMLDetailsElement).open))) await detailsAgain.locator('summary').click();
  await detailsAgain.getByTestId('help-show').click();
  await expect(notYet).toBeVisible();
  expect(await page.evaluate(() => !!document.querySelector('main.desk')?.hasAttribute('inert'))).toBe(true);

  if (form === 'tablet') {
    await page.getByTestId('focus-toggle').click();
    await expect(notYet).toHaveCount(0);
    await expect(page.getByTestId('focus-exit')).toBeVisible();
    expect(await page.evaluate(() => !!document.querySelector('main.desk')?.hasAttribute('inert'))).toBe(false);
    await page.getByTestId('focus-exit').click();
    expect(await page.evaluate(() => !!document.querySelector('main.desk')?.hasAttribute('inert'))).toBe(false);
  } else {
    await page.keyboard.press('Control+.');
    await expect(notYet).toHaveCount(0);
    expect(await page.evaluate(() => !!document.querySelector('main.desk')?.hasAttribute('inert'))).toBe(false);
    await page.keyboard.press('Escape');
    expect(await page.evaluate(() => !!document.querySelector('main.desk')?.hasAttribute('inert'))).toBe(false);
  }
});
