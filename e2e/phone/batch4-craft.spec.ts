import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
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

test.describe('Phone Batch 4: Cuttings Sheet, Chapter Flow, Split Modal & No Read-Aloud', () => {
  test('taps controls inside phone Cuttings sheet, deletes & undoes above sheet, opens Split & Chapter Flow, hides Read-Aloud', async ({ page }) => {
    const u = await openMobileSample(page);
    await expect(u.editor).toBeVisible();
    await expect(page.getByTestId('read-aloud-bar')).toHaveCount(0);

    await u.editor.click();
    await page.keyboard.press('Control+a');
    await page.getByTestId('mobile-fmt-more').click();
    await page.getByRole('menuitem', { name: 'Copy to Cuttings' }).click();
    await page.keyboard.press('ArrowRight');

    const openCuttingsToastBtn = page.getByTestId('toast').getByRole('button', { name: 'Open Cuttings' }).first();
    await expect(openCuttingsToastBtn).toBeVisible();
    await openCuttingsToastBtn.click();

    const drawer = page.getByTestId('cuttings-drawer');
    await expect(drawer).toBeVisible();
    await expect(page.getByTestId('toast').filter({ hasText: /Widen the window/ })).toHaveCount(0);
    await expect(page.getByTestId('cutting-item')).toHaveCount(1);
    await page.getByTestId('cuttings-close').click();
    await expect(drawer).toBeHidden();

    await openMobileContents(page);
    await expect(page.getByTestId('mobile-cuttings-open')).toBeVisible();
    await expect(page.getByTestId('mobile-split-open')).toBeVisible();
    await page.getByTestId('mobile-cuttings-open').click();

    await expect(drawer).toBeVisible();
    await expect(page.getByTestId('cutting-item')).toHaveCount(1);

    await page.getByTestId('cuttings-tab-scene').click();
    await page.getByTestId('cuttings-tab-all').click();
    await page.getByTestId('cutting-delete').first().click();
    await expect(page.getByTestId('cutting-item')).toHaveCount(0);

    const undoBtn = page.getByTestId('toast').getByRole('button', { name: 'Undo' }).first();
    await expect(undoBtn).toBeVisible();
    await undoBtn.click();
    await expect(page.getByTestId('cutting-item')).toHaveCount(1);

    await page.getByTestId('cutting-insert').first().click();
    await expect(drawer).toBeHidden();

    await openMobileContents(page);
    await page.getByTestId('mobile-cuttings-open').click();
    await expect(drawer).toBeVisible();

    const closeBox = (await page.getByTestId('cuttings-close').boundingBox())!;
    expect(closeBox.height).toBeGreaterThanOrEqual(44);
    expect(closeBox.width).toBeGreaterThanOrEqual(44);

    for (const vp of [
      { width: 360, height: 800 },
      { width: 320, height: 568 },
      { width: 844, height: 390 },
    ]) {
      await page.setViewportSize(vp);
      const overflow = await page.evaluate(
        () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
      );
      expect(overflow).toBeLessThanOrEqual(1);
    }
    await page.setViewportSize({ width: 360, height: 800 });
    expect(await axe(page)).toEqual([]);

    await page.getByTestId('cuttings-close').click();
    await expect(drawer).toBeHidden();

    await page.setViewportSize({ width: 360, height: 800 });
    await openMobileContents(page);
    const portraitScroller = (await page.locator('[data-testid="contents"] [data-sortable-scroll]').boundingBox())!;
    const activeSceneRow = page.locator('[data-testid="binder-node"].is-open').first();
    await expect(activeSceneRow).toBeVisible();
    const activeSceneBox = (await activeSceneRow.boundingBox())!;
    expect(activeSceneBox.y).toBeGreaterThanOrEqual(portraitScroller.y);
    expect(activeSceneBox.y + activeSceneBox.height).toBeLessThanOrEqual(portraitScroller.y + portraitScroller.height + 1);
    await page.getByTestId('mobile-contents-close').click();

    await page.setViewportSize({ width: 844, height: 390 });
    await openMobileContents(page);
    const scrollerBox = (await page.locator('[data-testid="contents"] [data-sortable-scroll]').boundingBox())!;
    const firstNode = page.getByTestId('binder-node').first();
    await expect(firstNode).toBeVisible();
    const nodeBox = (await firstNode.boundingBox())!;
    expect(nodeBox.y).toBeGreaterThanOrEqual(scrollerBox.y);
    expect(nodeBox.y + nodeBox.height).toBeLessThanOrEqual(scrollerBox.y + scrollerBox.height + 1);
    await page.locator('[data-testid="contents-jump"] button', { hasText: 'Trash' }).click();
    await page.locator('[data-testid="contents-jump"] button', { hasText: 'Manuscript' }).click();
    const afterJumpBox = (await firstNode.boundingBox())!;
    expect(afterJumpBox.y).toBeGreaterThanOrEqual(scrollerBox.y);
    expect(afterJumpBox.y + afterJumpBox.height).toBeLessThanOrEqual(scrollerBox.y + scrollerBox.height + 1);
    await page.getByTestId('mobile-contents-close').click();
    await page.setViewportSize({ width: 360, height: 800 });

    const flowBtn = page.getByTestId('write-chapter-flow-btn');
    await expect(flowBtn).toBeVisible();
    const flowBtnBox = (await flowBtn.boundingBox())!;
    expect(flowBtnBox.height).toBeGreaterThanOrEqual(44);
    await flowBtn.click();

    const flow = page.getByTestId('chapter-flow-view');
    await expect(flow).toBeVisible();
    await expect(page.getByTestId('chapter-flow-read-aloud')).toHaveCount(0);
    expect(await axe(page)).toEqual([]);

    expect(await pressBack(page)).toBe(true);
    await expect(flow).toBeHidden();
  });
});
