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

test.describe('Phone Author Notes & Copy for Web', () => {
  test('edits author notes in Margin, opens Copy for Web in portrait & landscape with 44px targets, zero axe, and Back dismisses it', async ({ page }) => {
    const u = await openMobileSample(page);
    await expect(u.editor).toBeVisible();

    await page.getByTestId('mobile-margin-toggle').click();
    const marginSheet = page.getByTestId('mobile-margin-sheet');
    await expect(marginSheet).toBeVisible();
    await marginSheet.getByTestId('margin-details-toggle').click();
    await marginSheet.getByTestId('author-notes-toggle').click();
    const beforeNote = marginSheet.getByTestId('author-note-before');
    await expect(beforeNote).toBeVisible();
    await beforeNote.fill('Read with hot coffee.');
    await beforeNote.blur();
    expect(await pressBack(page)).toBe(true);

    await openMobileContents(page);
    const webCopyBtn = page.getByTestId('mobile-web-copy-open');
    await expect(webCopyBtn).toBeVisible();
    const btnBox = (await webCopyBtn.boundingBox())!;
    expect(btnBox.height).toBeGreaterThanOrEqual(44);
    await webCopyBtn.click();

    const modal = page.getByTestId('web-copy-modal');
    await expect(modal).toBeVisible();
    await expect(page.getByTestId('web-copy-note-before-btn')).toBeVisible();
    await expect(page.getByTestId('web-copy-preview')).not.toBeEmpty();

    const closeBox = (await page.getByTestId('web-copy-close').boundingBox())!;
    expect(closeBox.width).toBeGreaterThanOrEqual(44);
    expect(closeBox.height).toBeGreaterThanOrEqual(44);
    const primaryBox = (await page.getByTestId('web-copy-primary').boundingBox())!;
    expect(primaryBox.height).toBeGreaterThanOrEqual(44);

    for (const vp of [
      { width: 320, height: 568 },
      { width: 360, height: 640 },
      { width: 844, height: 390 },
    ]) {
      await page.setViewportSize(vp);
      const overflows = await page.evaluate(() => {
        const doc = document.documentElement.scrollWidth - document.documentElement.clientWidth;
        const m = document.querySelector<HTMLElement>('[data-testid="web-copy-modal"]');
        const body = m?.querySelector<HTMLElement>('.body');
        return {
          doc,
          modal: m ? m.scrollWidth - m.clientWidth : 0,
          body: body ? body.scrollWidth - body.clientWidth : 0,
        };
      });
      expect(overflows.doc).toBeLessThanOrEqual(1);
      expect(overflows.modal).toBeLessThanOrEqual(1);
      expect(overflows.body).toBeLessThanOrEqual(1);
    }

    await page.setViewportSize({ width: 412, height: 839 });
    expect(await axe(page)).toEqual([]);

    expect(await pressBack(page)).toBe(true);
    await expect(modal).toBeHidden();
  });
});
