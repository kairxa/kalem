import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { mock } from '../helpers/ipc';
import { openMobileComicScene } from '../helpers/mobile';
import { drawViewBoxStroke } from '../helpers/sketch';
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

test.describe('Phone Storyboard UX (Pages-first, Bottom Sheet, Script Quick-Insert, Read & Back)', () => {
  test('opens Pages-first on phone, supports 1-tap Sketch, bottom-sheet Panels, delete Undo, Layout modal, Script cues/chips/quick-insert, Read auto-close, and Back', async ({ page }) => {
    await page.goto('/');
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
    const u = ui(page);
    await expect(u.welcome).toBeVisible();
    await page.getByTestId('welcome-template-comic').click();
    await u.welcomeTitle.fill('Phone Ink');
    await mock.dialog(page, '/home/writer/kalem-projects');
    await u.welcomeCreate.click();
    await openMobileComicScene(page, 'Chapter 1');

    await expect(page.getByTestId('storyboard-bar')).toBeVisible();
    await expect(page.getByTestId('storyboard-board')).toBeVisible();
    await expect(page.getByTestId('phone-page-list')).toBeVisible();
    await expect(page.getByTestId('storyboard-mode-board')).toHaveAttribute('aria-pressed', 'true');
    await expect(page.getByTestId('storyboard-mode-script')).toHaveAttribute('aria-pressed', 'false');
    await expect(page.getByTestId('storyboard-mode-read')).toBeVisible();
    await expect(page.getByTestId('storyboard-more-btn')).toBeVisible();
    await expect(page.getByTestId('storyboard-pdf-btn')).toHaveCount(0);
    await expect(page.getByTestId('storyboard-refresh-btn')).toHaveCount(0);
    await expect(page.getByTestId('storyboard-companion')).toHaveCount(0);

    const overflow412 = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    expect(overflow412).toBeLessThanOrEqual(1);
    expect(await axe(page)).toEqual([]);

    await page.getByTestId('card-sketch-btn-0').click();
    await expect(page.getByTestId('sketch-sheet')).toBeVisible();
    await drawViewBoxStroke(
      page,
      [
        { vx: 180, vy: 220 },
        { vx: 700, vy: 340 },
      ],
      { pointerType: 'touch', pointerId: 11 },
    );
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('sketch-sheet')).toHaveCount(0);
    await expect(page.getByTestId('storyboard-board')).toBeVisible();

    await page.getByTestId('card-panels-btn-0').click();
    await expect(page.getByTestId('storyboard-inspector')).toBeVisible();
    await expect(page.getByTestId('inspector-drawer-close')).toBeFocused();
    await page.getByTestId('inspector-more-btn').click();
    const deletePairedBox = await page.getByTestId('inspector-delete-page').boundingBox();
    expect(deletePairedBox).not.toBeNull();
    expect(deletePairedBox!.y + deletePairedBox!.height).toBeLessThanOrEqual(839);
    await page.getByTestId('inspector-delete-page').click({ trial: true });
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('inspector-more-menu')).toHaveCount(0);
    await expect(page.getByTestId('storyboard-inspector')).toBeVisible();
    const p0 = page.getByTestId('panel-textarea-0');
    await p0.fill('[wide] SORA: Opening beat from phone.');
    await p0.blur();

    await page.getByTestId('studio-chapter-notes').click();
    await expect(page.getByTestId('mobile-margin-sheet')).toBeVisible();
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('mobile-margin-sheet')).toHaveCount(0);

    const initialCards = await page.locator('[data-testid^="storyboard-card-"]').count();
    await page.getByTestId('storyboard-add-blank-ghost').click();
    await expect(page.locator('[data-testid^="storyboard-card-"]')).toHaveCount(initialCards + 1);
    await page.getByTestId(`card-panels-btn-${initialCards}`).click();
    await expect(page.getByTestId('storyboard-inspector')).toBeVisible();
    await page.getByTestId('inspector-more-btn').click();
    await page.getByTestId('inspector-delete-page').click();
    await expect(page.locator('[data-testid^="storyboard-card-"]')).toHaveCount(initialCards);
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('storyboard-inspector')).toBeHidden();

    await page.getByTestId('storyboard-add-page-ghost').click();
    await expect(page.locator('[data-testid^="storyboard-card-"]')).toHaveCount(initialCards + 1);

    await page.getByTestId(`card-panels-btn-${initialCards}`).click();
    await expect(page.getByTestId('storyboard-inspector')).toBeVisible();
    await page.getByTestId('inspector-more-btn').click();
    await page.getByTestId('inspector-delete-page').click();
    await expect(page.locator('[data-testid^="storyboard-card-"]')).toHaveCount(initialCards);
    await page.getByTestId('toast-action').click();
    await expect(page.locator('[data-testid^="storyboard-card-"]')).toHaveCount(initialCards + 1);
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('storyboard-inspector')).toBeHidden();

    await page.getByTestId('storyboard-more-btn').click();
    await page.getByTestId('storyboard-layout-btn').click();
    await expect(page.getByTestId('storyboard-layout-popover')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('storyboard-layout-popover')).toHaveCount(0);
    await expect(page.getByTestId('storyboard-more-btn')).toBeFocused();

    await page.getByTestId('storyboard-more-btn').click();
    await page.getByTestId('storyboard-sheet-btn').click();
    await expect(page.getByTestId('chapter-sheet-dialog')).toBeVisible();
    await expect(page.getByTestId('sheet-copy-all')).toBeVisible();
    await expect(page.getByTestId('sheet-save-txt')).toHaveCount(0);
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('chapter-sheet-dialog')).toHaveCount(0);

    await page.getByTestId('storyboard-mode-script').click();
    await expect(u.editor).toBeVisible();
    await expect(page.getByTestId('script-quick-insert')).toBeVisible();
    const chip = page.getByTestId('comic-rough-chip').first();
    await expect(chip).toBeVisible();
    await expect(chip).not.toContainText('.ksketch.json');
    await expect(page.locator('.cm-comic-cue').first()).toContainText('[wide]');
    const cueLinks = await page.evaluate(() =>
      Array.from(document.querySelectorAll('.cm-md-link')).filter((el) => el.textContent?.includes('wide')).length,
    );
    expect(cueLinks).toBe(0);

    await chip.click();
    await expect(page.getByTestId('sketch-sheet')).toBeVisible();
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('sketch-sheet')).toHaveCount(0);
    await expect(u.editor).toBeVisible();

    const panelsBefore = (((await mock.body(page, 'Chapter 1')) ?? '').match(/^### Panel/gm) ?? []).length;
    await page.getByTestId('script-insert-panel').click();
    await expect.poll(async () => (((await mock.body(page, 'Chapter 1')) ?? '').match(/^### Panel/gm) ?? []).length).toBe(panelsBefore + 1);
    const pagesBefore = (((await mock.body(page, 'Chapter 1')) ?? '').match(/^## Page/gm) ?? []).length;
    await page.getByTestId('script-insert-page').click();
    await expect.poll(async () => (((await mock.body(page, 'Chapter 1')) ?? '').match(/^## Page/gm) ?? []).length).toBe(pagesBefore + 1);
    expect(await axe(page)).toEqual([]);

    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('storyboard-board')).toBeVisible();

    await page.getByTestId('card-panels-btn-0').click();
    await expect(page.getByTestId('storyboard-inspector')).toBeVisible();
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('storyboard-inspector')).toBeHidden();

    await page.getByTestId('storyboard-mode-read').click();
    await expect(page.getByTestId('storyboard-read')).toBeVisible();
    await expect(page.getByTestId('read-counter')).toContainText('1 /');
    await expect(page.getByTestId('read-dialogue-drawer-btn')).toBeVisible();
    await page.getByTestId('read-dialogue-drawer-btn').click();
    await expect(page.getByTestId('read-dialogue-drawer')).toBeVisible();

    await page.evaluate(() => {
      const el = document.querySelector('[data-testid="storyboard-read"]')!;
      const start = new Touch({ identifier: 1, target: el, clientX: 60, clientY: 200 });
      const end = new Touch({ identifier: 1, target: el, clientX: 240, clientY: 202 });
      el.dispatchEvent(new TouchEvent('touchstart', { touches: [start], changedTouches: [start], bubbles: true }));
      el.dispatchEvent(new TouchEvent('touchend', { touches: [], changedTouches: [end], bubbles: true }));
    });
    await expect(page.getByTestId('read-counter')).toContainText('2 /');
    await expect(page.getByTestId('read-dialogue-drawer-btn')).toHaveCount(0);
    await expect(page.getByTestId('read-dialogue-drawer')).toHaveCount(0);

    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('storyboard-read')).toHaveCount(0);
    await expect(page.getByTestId('storyboard-board')).toBeVisible();
  });
});
