import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { openMobileContents, openMobileSample, openMobileScene } from '../helpers/mobile';

type MobileWindow = Window & {
  __kalemAndroidBack?: {
    press: () => boolean;
    isRegistered: () => boolean;
  };
};

async function pressBack(page: Page): Promise<boolean> {
  return page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);
}

async function expectNoHorizontalOverflow(page: Page, containerSelector?: string): Promise<void> {
  const result = await page.evaluate((sel) => {
    const docOverflow = document.documentElement.scrollWidth - window.innerWidth;
    let containerOverflow = 0;
    if (sel) {
      const el = document.querySelector<HTMLElement>(sel);
      if (el) containerOverflow = el.scrollWidth - el.clientWidth;
    }
    return { docOverflow, containerOverflow };
  }, containerSelector ?? null);
  expect(result.docOverflow, `document horizontal overflow (${containerSelector ?? 'page'})`).toBeLessThanOrEqual(1);
  expect(result.containerOverflow, `container horizontal overflow (${containerSelector ?? 'page'})`).toBeLessThanOrEqual(1);
}

async function expectMinTouchTarget(page: Page, selector: string, label: string): Promise<void> {
  const box = await page.locator(selector).first().boundingBox();
  expect(box, `${label} bounding box`).not.toBeNull();
  expect(box!.width, `${label} width >= 44px`).toBeGreaterThanOrEqual(43.5);
  expect(box!.height, `${label} height >= 44px`).toBeGreaterThanOrEqual(43.5);
}

test.describe('Phone Wave 2 rooms parity (Plot Grid & Outliner)', () => {
  test('Plot Grid renders phone-native vertical layout at 360px and 320px, filters plotlines, toggles synopses, places beats, opens scenes, and pops on Back', async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 740 });
    const u = await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');

    await openMobileContents(page);
    await page.getByTestId('mobile-view-row').getByTestId('view-tab-plot').click();

    await expect(page.getByTestId('mobile-not-yet')).toHaveCount(0);
    await expect(page.getByTestId('plot-view')).toBeVisible();
    await expect(page.getByTestId('plot-phone')).toBeVisible();
    await expect(page.getByTestId('plot-grid')).toHaveCount(0);
    await expect(page.getByTestId('plot-phone-chapter').first()).toBeVisible();
    await expect(page.getByTestId('plot-phone-card').first()).toBeVisible();
    await expectNoHorizontalOverflow(page, '[data-testid="plot-phone"]');

    const spineBox = await page.getByTestId('mobile-spine').boundingBox();
    const plotBox = await page.getByTestId('plot-view').boundingBox();
    expect(plotBox!.y + plotBox!.height).toBeLessThanOrEqual(spineBox!.y + 1);

    await expectMinTouchTarget(page, '[data-testid="plot-synopses"]', 'plot-synopses');
    await expectMinTouchTarget(page, '[data-testid="plot-phone-pacing"]', 'plot-phone-pacing');
    await expectMinTouchTarget(page, '[data-testid="plot-add-column"]', 'plot-add-column');
    await expectMinTouchTarget(page, '[data-testid="plot-add-plotline"]', 'plot-add-plotline');
    await expectMinTouchTarget(page, '[data-testid="plot-phone-add-scene"]', 'plot-phone-add-scene');
    await expectMinTouchTarget(page, '[data-testid="plot-phone-card-open"]', 'plot-phone-card-open');
    await expectMinTouchTarget(page, '[data-testid="plot-phone-card-menu"]', 'plot-phone-card-menu');

    const totalCards = await page.getByTestId('plot-phone-card').count();
    expect(totalCards).toBeGreaterThanOrEqual(2);

    const chips = page.getByTestId('plot-phone-chips');
    if (await chips.isVisible()) {
      const firstChip = chips.getByTestId('plot-chip').first();
      await firstChip.click();
      await expect(firstChip).toHaveAttribute('aria-pressed', 'true');
      await expectNoHorizontalOverflow(page, '[data-testid="plot-phone"]');
      await chips.getByTestId('plot-chip-all').click();
      await expect(chips.getByTestId('plot-chip-all')).toHaveAttribute('aria-pressed', 'true');
      await expect(page.getByTestId('plot-phone-card')).toHaveCount(totalCards);
    }

    const synBtn = page.getByTestId('plot-synopses');
    const wasSyn = (await synBtn.getAttribute('aria-pressed')) === 'true';
    await synBtn.click();
    await expect(synBtn).toHaveAttribute('aria-pressed', wasSyn ? 'false' : 'true');
    if (!wasSyn) {
      await expect(page.getByTestId('plot-card-synopsis').first()).toBeVisible();
    } else {
      await synBtn.click();
      await expect(page.getByTestId('plot-card-synopsis').first()).toBeVisible();
    }
    await expectNoHorizontalOverflow(page, '[data-testid="plot-phone"]');

    await page.getByTestId('plot-structure').click();
    await page.getByRole('option', { name: 'Save the Cat' }).click();
    await expect(page.getByTestId('plot-phone-pacing-bar')).toBeVisible();
    await page.getByTestId('plot-phone-pacing-bar').click();
    await expect(page.getByTestId('plot-phone-pacing-sheet')).toBeVisible();
    await expect(page.getByTestId('plot-beat').first()).toBeVisible();
    await expectNoHorizontalOverflow(page, '[data-testid="plot-phone-pacing-sheet"]');

    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('plot-phone-pacing-sheet')).toHaveCount(0);
    await expect(page.getByTestId('plot-view')).toBeVisible();

    await page.getByTestId('plot-phone-pacing').click();
    await expect(page.getByTestId('plot-phone-pacing-sheet')).toBeVisible();
    const unplacedBeat = page.locator('[data-testid="plot-beat"][data-placed="false"] [data-testid="plot-beat-row"]').first();
    await unplacedBeat.click();
    await expect(page.getByTestId('plot-phone-pacing-sheet')).toHaveCount(0);
    await expect(page.getByTestId('plot-arm')).toBeVisible();

    const firstCard = page.getByTestId('plot-phone-card').first();
    await firstCard.getByTestId('plot-phone-card-open').click();
    await expect(page.getByTestId('plot-arm')).toHaveCount(0);
    await expect(firstCard.getByTestId('plot-card-beat')).toBeVisible();

    await firstCard.getByTestId('plot-phone-card-menu').click();
    await expect(page.getByTestId('plot-card-menu')).toBeVisible();
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('plot-card-menu')).toHaveCount(0);
    await expect(page.getByTestId('plot-view')).toBeVisible();

    const inspectCard = page.getByTestId('plot-phone-card').filter({ hasText: 'Platform at Dusk' }).first();
    await inspectCard.getByTestId('plot-phone-card-menu').click();
    await page.getByTestId('plot-card-menu').getByRole('menuitem', { name: 'Inspect' }).click();
    await expect(page.getByTestId('plot-phone-inspector-sheet')).toBeVisible();
    await expect(page.getByTestId('plot-phone')).toHaveAttribute('inert', '');
    await page.getByTestId('plot-inspector-synopsis').fill('Ferry fog rolls past the lantern pier.');
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('plot-phone-inspector-sheet')).toHaveCount(0);
    await inspectCard.getByTestId('plot-phone-card-menu').click();
    await page.getByTestId('plot-card-menu').getByRole('menuitem', { name: 'Inspect' }).click();
    await expect(page.getByTestId('plot-inspector-synopsis')).toHaveValue('Ferry fog rolls past the lantern pier.');
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('plot-phone-inspector-sheet')).toHaveCount(0);

    await page.setViewportSize({ width: 320, height: 740 });
    await expectNoHorizontalOverflow(page, '[data-testid="plot-phone"]');
    await page.setViewportSize({ width: 360, height: 740 });

    const targetCard = page.getByTestId('plot-phone-card').filter({ hasText: 'Platform at Dusk' }).first();
    await targetCard.getByTestId('plot-phone-card-open').click();
    await expect(u.editor).toBeVisible();
    await expect(u.sceneTitle).toHaveText('Platform at Dusk');

    await openMobileContents(page);
    await page.getByTestId('mobile-view-row').getByTestId('view-tab-plot').click();
    await expect(page.getByTestId('plot-view')).toBeVisible();
    expect(await pressBack(page)).toBe(true);
    await expect(u.app).toHaveAttribute('data-view', 'write');
  });

  test('Outliner renders compact mobile cards at 360px and 320px, expands details for inline edit, dismisses popovers and returns on Back', async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 740 });
    const u = await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');

    await openMobileContents(page);
    await page.getByTestId('mobile-view-row').getByTestId('view-tab-outliner').click();

    await expect(page.getByTestId('mobile-not-yet')).toHaveCount(0);
    await expect(page.getByTestId('outliner')).toBeVisible();
    await expect(page.getByTestId('outliner-mobile-list')).toBeVisible();
    await expect(page.getByTestId('outliner-grid')).toHaveCount(0);
    await expect(page.getByTestId('outliner-row').first()).toBeVisible();
    await expect(page.getByTestId('outliner-row-words').first()).toBeVisible();
    await expectNoHorizontalOverflow(page, '[data-testid="outliner"]');

    const spineBox = await page.getByTestId('mobile-spine').boundingBox();
    const outlinerBox = await page.getByTestId('outliner').boundingBox();
    expect(outlinerBox!.y + outlinerBox!.height).toBeLessThanOrEqual(spineBox!.y + 1);

    await expectMinTouchTarget(page, '[data-testid="outliner-columns"]', 'outliner-columns');
    await expectMinTouchTarget(page, '[data-testid="outliner-mobile-open"]', 'outliner-mobile-open');
    await expectMinTouchTarget(page, '[data-testid="outliner-row-expand"]', 'outliner-row-expand');

    const firstRow = page.getByTestId('outliner-row').filter({ hasText: 'Platform at Dusk' }).first();
    await firstRow.getByTestId('outliner-row-expand').click();
    await expect(firstRow.getByTestId('outliner-row-drawer')).toBeVisible();
    await expectNoHorizontalOverflow(page, '[data-testid="outliner"]');

    const synEdit = firstRow.locator('[data-testid="outliner-drawer-edit"][data-col="synopsis"]');
    await synEdit.click();
    await expect(firstRow.getByTestId('outliner-editor')).toBeVisible();
    await firstRow.locator('[data-testid="outliner-editor"] textarea').fill('Harbour fog lifts at dusk.');
    expect(await pressBack(page)).toBe(true);
    await expect(firstRow.getByTestId('outliner-editor')).toHaveCount(0);
    await expect(firstRow.locator('[data-testid="outliner-drawer-edit"][data-col="synopsis"]')).toContainText('Harbour fog lifts at dusk.');
    await expect(page.getByTestId('outliner')).toBeVisible();

    await page.getByTestId('outliner-mobile-add-scene').first().click();
    await page.getByTestId('outliner-mobile-scene-input').fill('Draft scene title');
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('outliner-mobile-scene-form')).toHaveCount(0);
    await expect(page.getByTestId('outliner')).toBeVisible();
    await page.getByTestId('outliner-mobile-add-scene').first().click();
    await expect(page.getByTestId('outliner-mobile-scene-input')).toHaveValue('Draft scene title');
    await page.getByTestId('outliner-mobile-scene-form').getByRole('button', { name: 'Cancel' }).click();
    await expect(page.getByTestId('outliner-mobile-scene-form')).toHaveCount(0);

    await page.getByTestId('outliner-columns').click();
    await expect(page.getByTestId('outliner-columns-menu')).toBeVisible();
    await expectNoHorizontalOverflow(page);
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('outliner-columns-menu')).toHaveCount(0);

    await page.getByTestId('outliner-columns').click();
    await page.getByTestId('field-new').click();
    await expect(page.getByTestId('field-form')).toBeVisible();
    await page.getByTestId('field-form-name').fill('Weather');
    await expectNoHorizontalOverflow(page);
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('field-form')).toHaveCount(0);
    await expect(page.getByTestId('outliner')).toBeVisible();
    await page.getByTestId('outliner-columns').click();
    await page.getByTestId('field-new').click();
    await expect(page.getByTestId('field-form-name')).toHaveValue('Weather');
    await page.getByTestId('field-form-cancel').click();
    await expect(page.getByTestId('field-form')).toHaveCount(0);

    await page.setViewportSize({ width: 320, height: 740 });
    await expectNoHorizontalOverflow(page, '[data-testid="outliner"]');
    await page.setViewportSize({ width: 360, height: 740 });

    await firstRow.getByTestId('outliner-mobile-open').click();
    await expect(u.editor).toBeVisible();
    await expect(u.sceneTitle).toHaveText('Platform at Dusk');

    await openMobileContents(page);
    await page.getByTestId('mobile-view-row').getByTestId('view-tab-outliner').click();
    await expect(page.getByTestId('outliner')).toBeVisible();
    expect(await pressBack(page)).toBe(true);
    await expect(u.app).toHaveAttribute('data-view', 'write');
  });

  test('tapping a scene in Contents while in Corkboard, Outliner, or History opens Write and closes Contents', async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 740 });
    const u = await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');

    for (const [tab, targetScene] of [
      ['corkboard', 'Platform at Dusk'],
      ['outliner', 'Platform at Dusk'],
      ['history', 'Toko Alat Tulis Kisaragi'],
    ] as const) {
      await openMobileContents(page);
      await page.getByTestId('mobile-view-row').getByTestId(`view-tab-${tab}`).click();
      await expect(u.app).toHaveAttribute('data-view', tab);

      await openMobileContents(page);
      await u.node(targetScene).click();
      await expect(page.getByTestId('contents')).toBeHidden();
      await expect(u.app).toHaveAttribute('data-view', 'write');
      await expect(u.sceneTitle).toHaveText(targetScene);
      await expect(u.editor).toBeVisible();
    }
  });

  test.describe('Indonesian light theme phone layout parity (390×844)', () => {
    test.use({ mockConfig: { settings: { locale: 'id', theme: 'light' } } });

    test('Plot Grid and Outliner render in Indonesian light theme with zero horizontal overflow', async ({ page }) => {
      await page.setViewportSize({ width: 390, height: 844 });
      await openMobileSample(page);

      await openMobileContents(page);
      await page.getByTestId('mobile-view-row').getByTestId('view-tab-plot').click();
      await expect(page.getByTestId('mobile-not-yet')).toHaveCount(0);
      await expect(page.getByTestId('plot-phone')).toBeVisible();
      await expect(page.getByTestId('plot-synopses')).toContainText('Sinopsis');
      await expectNoHorizontalOverflow(page, '[data-testid="plot-phone"]');

      await openMobileContents(page);
      await page.getByTestId('mobile-view-row').getByTestId('view-tab-outliner').click();
      await expect(page.getByTestId('mobile-not-yet')).toHaveCount(0);
      await expect(page.getByTestId('outliner-mobile-list')).toBeVisible();
      await expect(page.getByTestId('outliner-columns')).toContainText('Kolom');
      await expect(page.getByTestId('outliner-sort-default')).toContainText('Urutan naskah');
      await expectNoHorizontalOverflow(page, '[data-testid="outliner"]');
    });
  });
});
