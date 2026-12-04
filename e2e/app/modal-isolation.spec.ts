import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { openSample } from '../helpers/ui';

async function visibleModalCount(page: Page): Promise<number> {
  return page.locator('[aria-modal="true"]').evaluateAll((els) =>
    els.filter((el) => {
      const s = getComputedStyle(el);
      const r = el.getBoundingClientRect();
      return s.display !== 'none' && s.visibility !== 'hidden' && r.width > 0 && r.height > 0;
    }).length,
  );
}

async function assertTitlebarInert(page: Page, expected: boolean) {
  for (const id of ['view-tabs', 'compile-open', 'settings-open']) {
    const inert = await page.getByTestId(id).evaluate((el) => !!el.closest('[inert]'));
    expect(inert, `${id} inert=${expected}`).toBe(expected);
  }
}

test.describe('view-local modal isolation and titlebar focus guard', () => {
  test.beforeEach(async ({ page }) => {
    await openSample(page);
  });

  test('Timeline CalendarSheet blocks Titlebar actions, global shortcuts, and never zombie-reopens', async ({ page }) => {
    await page.keyboard.press('Control+Shift+T');
    await expect(page.getByTestId('timeline-cal-trigger')).toBeVisible();
    await page.getByTestId('timeline-cal-trigger').click();
    await expect(page.getByTestId('timeline-calendar-sheet')).toBeVisible();

    await assertTitlebarInert(page, true);
    for (const id of ['window-min', 'window-max', 'window-close']) {
      await expect(page.getByTestId(id)).toHaveAttribute('tabindex', '-1');
    }
    await page.getByTestId('window-max').click();
    expect(await page.getByTestId('timeline-calendar-sheet').evaluate((el) => el.contains(document.activeElement))).toBe(true);

    await page.keyboard.press('Control+Comma');
    await page.keyboard.press('Control+1');
    await page.keyboard.press('Control+Shift+S');
    expect(await visibleModalCount(page)).toBe(1);
    await expect(page.getByTestId('settings-sheet')).toHaveCount(0);
    await expect(page.getByTestId('snapshot-sheet')).toHaveCount(0);
    await expect(page.getByTestId('timeline-calendar-sheet')).toBeVisible();

    await page.keyboard.press('Escape');
    await expect(page.getByTestId('timeline-calendar-sheet')).toHaveCount(0);
    await assertTitlebarInert(page, false);

    await page.getByTestId('view-tab-write').click();
    await expect(page.getByTestId('view-tab-write')).toHaveAttribute('aria-selected', 'true');
    await page.keyboard.press('Control+Shift+T');
    await expect(page.getByTestId('timeline-cal-trigger')).toBeVisible();
    await expect(page.getByTestId('timeline-calendar-sheet')).toHaveCount(0);
  });

  test('Plot StructureSheet and GuideSheet block modal stacking and room switching', async ({ page }) => {
    await page.keyboard.press('Control+5');
    await expect(page.getByTestId('plot-structure')).toBeVisible();

    await page.getByTestId('plot-structure').click();
    await page.locator('[role="option"][data-value="custom"]').click();
    await expect(page.getByTestId('structure-sheet')).toBeVisible();
    await assertTitlebarInert(page, true);

    await page.keyboard.press('Control+Comma');
    await page.keyboard.press('Control+1');
    expect(await visibleModalCount(page)).toBe(1);
    await expect(page.getByTestId('settings-sheet')).toHaveCount(0);
    await expect(page.getByTestId('structure-sheet')).toBeVisible();

    await page.keyboard.press('Escape');
    await expect(page.getByTestId('structure-sheet')).toHaveCount(0);
    await assertTitlebarInert(page, false);

    await page.getByTestId('plot-guide-open').click();
    await expect(page.getByTestId('plot-guide')).toBeVisible();
    await assertTitlebarInert(page, true);

    await page.keyboard.press('Control+Comma');
    await page.keyboard.press('Control+1');
    expect(await visibleModalCount(page)).toBe(1);
    await expect(page.getByTestId('settings-sheet')).toHaveCount(0);

    await page.keyboard.press('Escape');
    await expect(page.getByTestId('plot-guide')).toHaveCount(0);
    await assertTitlebarInert(page, false);

    await page.keyboard.press('Control+1');
    await expect(page.getByTestId('view-tab-write')).toHaveAttribute('aria-selected', 'true');
    await page.keyboard.press('Control+5');
    await expect(page.getByTestId('plot-structure')).toBeVisible();
    await expect(page.getByTestId('plot-guide')).toHaveCount(0);
  });

  test('Codex PinBoard and FamilyTree modals trap focus and block competing modals', async ({ page }) => {
    await page.getByTestId('codex-browse').click();
    await page.getByTestId('codex-tab-pinboard').click();
    await page.getByTestId('pb-new-board').click();
    const pbModal = page.getByTestId('pb-board-modal');
    await expect(pbModal).toBeVisible();
    await assertTitlebarInert(page, true);

    await expect.poll(() => pbModal.evaluate((el) => el.contains(document.activeElement))).toBe(true);
    await page.keyboard.press('Control+Comma');
    await page.keyboard.press('Control+1');
    expect(await visibleModalCount(page)).toBe(1);
    await expect(page.getByTestId('settings-sheet')).toHaveCount(0);

    await page.keyboard.press('Escape');
    await expect(pbModal).toHaveCount(0);
    await assertTitlebarInert(page, false);

    await page.getByTestId('codex-tab-family').click();
    await page.getByTestId('ft-link-open').click();
    const ftModal = page.getByTestId('ft-link-modal');
    await expect(ftModal).toBeVisible();
    await assertTitlebarInert(page, true);
    await expect.poll(() => ftModal.evaluate((el) => el.contains(document.activeElement))).toBe(true);
    await page.keyboard.press('Control+Comma');
    await page.keyboard.press('Control+1');
    expect(await visibleModalCount(page)).toBe(1);
    await expect(page.getByTestId('settings-sheet')).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(ftModal).toHaveCount(0);
    await assertTitlebarInert(page, false);
  });

  test('Titlebar window-max stays out of tab order and preserves SettingsSheet focus', async ({ page }) => {
    const settings = page.getByTestId('settings-sheet');
    await page.keyboard.press('Control+Comma');
    await expect(settings).toBeVisible();

    for (const id of ['window-min', 'window-max', 'window-close']) {
      await expect(page.getByTestId(id)).toHaveAttribute('tabindex', '-1');
    }

    await page.getByTestId('window-max').click();
    const stillInSettings = await settings.evaluate((el) => el.contains(document.activeElement));
    expect(stillInSettings).toBe(true);

    await page.keyboard.press('Escape');
    await expect(settings).toHaveCount(0);
  });
});
