import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { ipcCalls } from '../helpers/ipc';
import { openMobileContents, openMobileSample } from '../helpers/mobile';

type MobileWindow = Window & {
  __kalemAndroidBack?: {
    press: () => boolean;
    isRegistered: () => boolean;
  };
};

async function pressBack(page: Page): Promise<boolean> {
  return page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);
}

test.describe('Phone Drafting Comfort (Focus Veil, Peek, Sprint, Quote Card Share)', () => {
  test('supports mobile Focus Veil + Peek, Back precedence, 320px fit, Write Sprint pill, and mobile Quote Card share', async ({ page }) => {
    const u = await openMobileSample(page);
    const writeSection = page.locator('section.write');
    await expect(u.editor).toBeVisible();

    const sprintPill = page.getByTestId('mobile-session-count');
    await expect(sprintPill).toBeVisible();
    await sprintPill.click();
    await expect(page.getByTestId('sprint-popover')).toBeVisible();
    await page.getByTestId('sprint-preset-10').click();
    await page.getByTestId('sprint-start-btn').click();
    await expect(page.getByTestId('sprint-popover')).toBeHidden();
    await expect(sprintPill).toContainText('10 min');

    await page.getByTestId('focus-toggle').click();
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await expect(page.getByTestId('mobile-focus-bar')).toBeVisible();

    await page.getByTestId('mobile-focus-veil').click();
    await expect(page.getByTestId('focus-veil-popover')).toBeVisible();
    await page.getByTestId('veil-toggle').click();
    await expect(writeSection).toHaveAttribute('data-veil', 'line');

    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('focus-veil-popover')).toBeHidden();
    await expect(u.app).toHaveAttribute('data-focus', 'true');

    const peek = page.getByTestId('mobile-veil-peek');
    await expect(peek).toBeVisible();
    const peekBox = (await peek.boundingBox())!;
    await page.mouse.move(peekBox.x + peekBox.width / 2, peekBox.y + peekBox.height / 2);
    await page.mouse.down();
    await expect(writeSection).not.toHaveAttribute('data-veil');
    await page.mouse.up();
    await expect(writeSection).toHaveAttribute('data-veil', 'line');

    await page.setViewportSize({ width: 320, height: 568 });
    const overflow320 = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    expect(overflow320).toBeLessThanOrEqual(1);
    await page.setViewportSize({ width: 412, height: 839 });

    expect(await axe(page)).toEqual([]);

    expect(await pressBack(page)).toBe(true);
    await expect(u.app).toHaveAttribute('data-focus', 'false');

    await sprintPill.click();
    await page.getByTestId('sprint-finish-btn').click();
    await expect(page.getByTestId('sprint-popover')).toBeHidden();

    await u.editor.click();
    await page.keyboard.press('Control+a');
    await expect(page.getByTestId('mobile-format-bar')).toBeVisible();
    await page.getByTestId('mobile-fmt-more').click();
    await expect(page.getByTestId('mobile-fmt-quote-card')).toBeVisible();
    await page.getByTestId('mobile-fmt-quote-card').click();

    const modal = page.getByTestId('quote-card-modal');
    await expect(modal).toBeVisible();
    await expect(page.locator('[data-testid^="quote-card-theme-"]')).toHaveCount(16);
    expect(await axe(page)).toEqual([]);

    await page.getByTestId('quote-card-share').click();
    await expect.poll(async () => (await ipcCalls(page, 'quote_card_share')).length, { timeout: 15_000 }).toBeGreaterThan(0);

    expect(await pressBack(page)).toBe(true);
    await expect(modal).toBeHidden();
  });

  test('opens In-Scene Find by touch from Contents bar and Focus bar, fits 320px/360px with axe, and Android Back closes it before Focus', async ({ page }) => {
    const u = await openMobileSample(page);
    await expect(u.editor).toBeVisible();

    await openMobileContents(page);
    await page.getByTestId('mobile-scene-find-open').click();
    await expect(page.getByTestId('scene-find-bar')).toBeVisible();
    const input = page.getByTestId('scene-find-input');
    await input.fill('the');
    await expect(page.getByTestId('scene-find-count')).toHaveText(/\d+ of \d+/);

    for (const width of [360, 320]) {
      await page.setViewportSize({ width, height: 640 });
      const box = (await input.boundingBox())!;
      expect(box.width).toBeGreaterThanOrEqual(140);
      const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
      expect(overflow).toBeLessThanOrEqual(1);
    }
    await page.setViewportSize({ width: 412, height: 839 });
    expect(await axe(page)).toEqual([]);

    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('scene-find-bar')).toBeHidden();
    await expect(page.getByTestId('mobile-format-bar')).toBeVisible();
    await page.getByRole('button', { name: 'Close formatting' }).click();

    await page.getByTestId('focus-toggle').click();
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await page.getByTestId('mobile-focus-find').click();
    await expect(page.getByTestId('scene-find-bar')).toBeVisible();

    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('scene-find-bar')).toBeHidden();
    await expect(u.app).toHaveAttribute('data-focus', 'true');
  });

  test('opens Craft Lenses from Contents & Focus bar, fits 320px/360px in EN/ID with zero overflow, and respects Android Back', async ({ page }) => {
    const u = await openMobileSample(page);
    await expect(u.editor).toBeVisible();

    await openMobileContents(page);
    await page.getByTestId('mobile-lens-open').click();
    const pop = page.getByTestId('lens-popover');
    await expect(pop).toBeVisible();
    await page.getByTestId('lens-opt-dialogue').click();
    expect(await axe(page)).toEqual([]);

    expect(await pressBack(page)).toBe(true);
    await expect(pop).toBeHidden();
    const chip = page.getByTestId('active-lens-chip');
    await expect(chip).toBeVisible();
    for (const vp of [
      { width: 412, height: 839 },
      { width: 844, height: 390 },
    ]) {
      await page.setViewportSize(vp);
      const box = (await chip.boundingBox())!;
      expect(box.height).toBeLessThanOrEqual(64);
      expect(box.width).toBeLessThan(vp.width - 32);
      await u.editor.click();
    }
    await page.setViewportSize({ width: 412, height: 839 });

    expect(await pressBack(page)).toBe(true);
    await expect(chip).toBeHidden();

    await page.getByTestId('focus-toggle').click();
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    for (const width of [441, 440, 360, 320]) {
      await page.setViewportSize({ width, height: 640 });
      await expect(page.getByTestId('mobile-focus-lens')).toBeVisible();
      const overflowLens = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
      expect(overflowLens).toBeLessThanOrEqual(1);

      await page.getByTestId('mobile-focus-veil').click();
      await page.getByTestId('veil-toggle').click();
      await page.getByTestId('mobile-veil-close').click();
      await expect(page.getByTestId('mobile-veil-peek')).toBeVisible();
      const sprintBox = (await page.getByTestId('mobile-focus-sprint').boundingBox())!;
      expect(sprintBox.x + sprintBox.width).toBeLessThanOrEqual(width + 1);
      const sessTruncated = await page.locator('[data-testid="mobile-focus-sprint"] .m-fsess').evaluate((el) => el.scrollWidth > el.clientWidth + 1);
      expect(sessTruncated).toBe(false);
      const overflowPeek = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
      expect(overflowPeek).toBeLessThanOrEqual(1);

      await page.getByTestId('mobile-focus-veil').click();
      await page.getByTestId('veil-toggle').click();
      await expect(page.getByTestId('focus-veil-popover')).toBeHidden();
    }
    await page.setViewportSize({ width: 412, height: 839 });
    await page.getByTestId('mobile-focus-lens').click();
    await page.getByTestId('lens-opt-repeats').click();
    expect(await pressBack(page)).toBe(true);
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    expect(await pressBack(page)).toBe(true);
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    expect(await pressBack(page)).toBe(true);
    await expect(u.app).toHaveAttribute('data-focus', 'false');

    await openMobileContents(page);
    await page.getByTestId('settings-open').click();
    await page.getByTestId('settings-language').locator('input[type="radio"][value="id"]').check();
    expect(await pressBack(page)).toBe(true);
    expect(await pressBack(page)).toBe(true);
    await page.getByTestId('focus-toggle').click();
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    for (const width of [360, 320]) {
      await page.setViewportSize({ width, height: 640 });
      await expect(page.getByTestId('mobile-focus-lens')).toBeVisible();
      const overflowId = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
      expect(overflowId).toBeLessThanOrEqual(1);
    }
    expect(await pressBack(page)).toBe(true);
    await expect(u.app).toHaveAttribute('data-focus', 'false');
  });
});
