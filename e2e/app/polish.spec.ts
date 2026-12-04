import { expect, test } from '../fixtures';
import { openPlanFromPlot } from '../helpers/plan';
import { openPlot } from '../helpers/plot';
import { openSample, openSettings } from '../helpers/ui';

for (const width of [1440, 1000]) {
  test(`at ${width}px Grid ↔ Plan moves neither the kicker, the switch nor the title line`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await openSample(page);
    await openPlot(page);
    const plotView = page.getByTestId('plot-view');
    const kickerInPlot = plotView.locator('.room-kicker');
    const switchInPlot = plotView.getByTestId('plan-switch');
    const title = plotView.locator('h1.room-title');
    await expect(kickerInPlot).toBeVisible();
    const kp = (await kickerInPlot.boundingBox())!;
    const sp = (await switchInPlot.boundingBox())!;
    const tp = (await title.boundingBox())!;
    await openPlanFromPlot(page);
    const planView = page.getByTestId('plan-view');
    const kickerInPlan = planView.locator('.room-kicker');
    const switchInPlan = planView.getByTestId('plan-switch');
    await expect(kickerInPlan).toBeVisible();
    const kl = (await kickerInPlan.boundingBox())!;
    const sl = (await switchInPlan.boundingBox())!;
    expect(Math.abs(kl.x - kp.x), 'kicker x').toBeLessThanOrEqual(1);
    expect(Math.abs(kl.y - kp.y), 'kicker y').toBeLessThanOrEqual(1);
    expect(Math.abs(kl.height - kp.height), 'kicker height').toBeLessThanOrEqual(1);
    expect(Math.abs(sl.x - sp.x), 'switch x').toBeLessThanOrEqual(1);
    expect(Math.abs(sl.y - sp.y), 'switch y').toBeLessThanOrEqual(1);
    expect(Math.abs(sl.width - sp.width), 'switch width').toBeLessThanOrEqual(1);
    expect(Math.abs(sl.height - sp.height), 'switch height').toBeLessThanOrEqual(1);
    expect(Math.abs(tp.x - kp.x), 'title under the kicker').toBeLessThanOrEqual(1);
  });
}

test("Help's answers use the app chevron, turning down when opened from the keyboard", async ({ page }) => {
  await openSample(page);
  await openSettings(page, 'help');
  const entry = page.locator('[data-testid="help-entry"][data-slug="make-text-bold"]');
  const summary = entry.locator('summary');
  const chev = summary.locator('.chev');
  await expect(summary.locator('[data-icon="chev"]')).toBeVisible();
  expect(await summary.evaluate((el) => getComputedStyle(el).listStyleType)).toBe('none');
  expect(await chev.evaluate((el) => getComputedStyle(el).transform)).toBe('none');
  await summary.focus();
  await page.keyboard.press('Enter');
  await expect(entry).toHaveJSProperty('open', true);
  await page.waitForTimeout(300);
  expect(await chev.evaluate((el) => getComputedStyle(el).transform), 'the chevron turns down').not.toBe('none');
  await page.keyboard.press('Enter');
  await expect(entry).toHaveJSProperty('open', false);
});
