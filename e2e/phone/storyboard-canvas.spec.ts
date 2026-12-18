import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { MOCK_IMAGES } from '../helpers/images';
import { mock } from '../helpers/ipc';
import { openMobileComicScene, openMobileSettings } from '../helpers/mobile';
import {
  attachSyntheticRough,
  drawViewBoxStroke,
  findSketchRelPaths,
  readMockSketch,
  readPaperAspectParity,
  zoomAndPanSketch,
} from '../helpers/sketch';
import { ui } from '../helpers/ui';

type MobileWindow = Window & {
  __kalemAndroidBack?: {
    press: () => boolean;
    isRegistered: () => boolean;
  };
  __kalemOnImeInset?: (imePx: number, nativeResized?: boolean, fullHeightDp?: number) => void;
};

async function pressBack(page: Page): Promise<boolean> {
  return page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);
}

test.describe('Phone 2.75x DPR Storyboard Canvas crosshair, swipe isolation, & Android Back', () => {
  test.use({ deviceScaleFactor: 2.75 });

  test('crosshair alignment at 1x and 2.5x, Read swipe isolation, Android Back flush & conflict stay-open, and axe', async ({ page, guard }) => {
    await page.goto('/');
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
    const u = ui(page);
    await expect(u.welcome).toBeVisible();
    await page.getByTestId('welcome-template-comic').click();
    await u.welcomeTitle.fill('Phone Sketch');
    await mock.dialog(page, '/home/writer/kalem-projects');
    await u.welcomeCreate.click();
    await openMobileComicScene(page, 'Chapter 1');

    await attachSyntheticRough(page, 'Chapter 1', 0, MOCK_IMAGES.lanterns.b64);
    await page.getByTestId('storyboard-mode-read').click();
    await expect(page.getByTestId('read-counter')).toContainText('1 /');
    await page.getByTestId('read-sketch-0').click();
    await page.getByTestId('sketch-trace-underlay').click();
    await expect(page.getByTestId('sketch-sheet')).toBeVisible();
    await expect(page.getByTestId('sketch-phone-pill')).toBeVisible();
    await expect(page.getByTestId('sketch-export-drawing')).toHaveCount(0);
    const aspect = await readPaperAspectParity(page);
    expect(aspect.rectWidth).toBeGreaterThan(50);
    expect(aspect.diff).toBeLessThan(0.02);

    await drawViewBoxStroke(
      page,
      [
        { vx: 150, vy: 200 },
        { vx: 850, vy: 1200 },
      ],
      { pointerType: 'touch', pointerId: 21 },
    );

    await zoomAndPanSketch(page, 2.5, 20, -20);

    await drawViewBoxStroke(
      page,
      [
        { vx: 250, vy: 400 },
        { vx: 750, vy: 900 },
      ],
      { pointerType: 'touch', pointerId: 22 },
    );

    expect(await axe(page)).toEqual([]);

    await page.getByTestId('sketch-more-btn').click();
    await page.getByTestId('sketch-share-page').click();
    await expect(page.getByTestId('sketch-share-sheet')).toBeVisible();
    expect(await axe(page, '[data-testid="sketch-share-sheet"]')).toEqual([]);
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('sketch-share-sheet')).toHaveCount(0);
    await expect(page.getByTestId('sketch-sheet')).toBeVisible();

    await page.getByTestId('sketch-more-btn').click();
    await page.getByTestId('sketch-share-page').click();
    await page.getByTestId('sketch-share-confirm').click();
    await expect(page.getByTestId('sketch-share-sheet')).toHaveCount(0);

    await page.getByTestId('sketch-phone-layer').click();
    await expect(page.getByTestId('sketch-phone-layer-sheet')).toBeVisible();
    await page.getByTestId('sketch-phone-opacity-50').click();
    await page.getByTestId('sketch-phone-pen-mode').click();
    await expect(page.getByTestId('sketch-sheet')).toHaveAttribute('data-pen-mode', 'true');
    await page.getByTestId('sketch-phone-pen-mode').click();
    await expect(page.getByTestId('sketch-sheet')).toHaveAttribute('data-pen-mode', 'false');
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('sketch-phone-layer-sheet')).toHaveCount(0);
    await expect(page.getByTestId('sketch-sheet')).toBeVisible();

    await page.getByTestId('sketch-script-toggle').click();
    await expect(page.getByTestId('sketch-script-panel')).toBeVisible();
    const panelActsOpacity = await page.evaluate(() =>
      getComputedStyle(document.querySelector('[data-testid="sketch-script-panel"] .pn-acts')!).opacity,
    );
    expect(panelActsOpacity).toBe('1');
    const phonePanelTa = page.getByTestId('sketch-script-panel').getByTestId('panel-textarea-0');
    await phonePanelTa.fill('REN: Phone sketch note.');
    await phonePanelTa.focus();
    await page.evaluate(() => (window as MobileWindow).__kalemOnImeInset?.(300, false));
    await expect(page.getByTestId('sketch-phone-pill')).toBeHidden();
    const sheetBottom = await page.evaluate(() => document.querySelector('[data-testid="sketch-sheet"]')!.getBoundingClientRect().bottom);
    expect(sheetBottom).toBeLessThanOrEqual(839 - 295);
    await page.evaluate(() => (window as MobileWindow).__kalemOnImeInset?.(0, false));
    await expect(page.getByTestId('sketch-phone-pill')).toBeVisible();
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('sketch-script-panel')).toHaveCount(0);
    await expect(page.getByTestId('sketch-sheet')).toBeVisible();

    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('sketch-sheet')).toHaveCount(0);
    await expect(page.getByTestId('read-counter')).toContainText('1 /');
    await expect
      .poll(() =>
        page.evaluate(() => {
          const b = window.__kalemMock!.backend;
          const id = b.findId('Chapter 1');
          return id ? (b.docBody(id) ?? '') : '';
        }),
      )
      .toContain('Phone sketch note.');

    const paths = await findSketchRelPaths(page, 'Chapter 1');
    expect(paths).toHaveLength(1);
    const saved = await readMockSketch(page, paths[0]);
    expect(saved?.strokes).toHaveLength(2);
    expect(Math.abs(saved!.strokes[0].pts[0][0] - 150)).toBeLessThanOrEqual(1);
    expect(Math.abs(saved!.strokes[0].pts[0][1] - 200)).toBeLessThanOrEqual(1);
    expect(Math.abs(saved!.strokes[1].pts[0][0] - 250)).toBeLessThanOrEqual(1);
    expect(Math.abs(saved!.strokes[1].pts[0][1] - 400)).toBeLessThanOrEqual(1);
    expect(Math.abs(saved!.strokes[1].pts[saved!.strokes[1].pts.length - 1][0] - 750)).toBeLessThanOrEqual(1);
    expect(Math.abs(saved!.strokes[1].pts[saved!.strokes[1].pts.length - 1][1] - 900)).toBeLessThanOrEqual(1);

    await page.getByTestId('read-sketch-0').click();
    await expect(page.getByTestId('sketch-sheet')).toBeVisible();
    await expect(page.getByTestId('sketch-base-canvas')).toBeVisible();

    await drawViewBoxStroke(
      page,
      [
        { vx: 200, vy: 700 },
        { vx: 300, vy: 750 },
      ],
      { pointerType: 'touch', pointerId: 23 },
    );

    await page.evaluate((rel) => {
      const cur = window.__kalemMock!.backend.getSketch(rel)!;
      window.__kalemMock!.backend.externalSketchEdit(rel, {
        ...cur,
        strokes: [
          ...cur.strokes,
          {
            id: 's-0194f1a2b300eeeeeeeeeeee',
            layer: 'ink',
            color: 'red',
            size: 'med',
            pts: [[400, 400, 128]],
          },
        ],
      });
    }, paths[0]);

    guard.allow(/storyboard_sketch_save rejected.*conflict/);
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('sketch-sheet')).toBeVisible();
    await expect(page.getByTestId('sketch-conflict-banner')).toBeVisible();

    await page.getByTestId('sketch-combine-btn').click();
    await expect(page.getByTestId('sketch-conflict-banner')).toHaveCount(0);
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('sketch-sheet')).toHaveCount(0);
    const merged = await readMockSketch(page, paths[0]);
    expect(merged?.strokes.length).toBe(4);
  });

  test('keeps SketchSheet top bar and Share button inside 360px compact phone viewport in EN and ID', async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 740 });
    await page.goto('/');
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
    const u = ui(page);
    await expect(u.welcome).toBeVisible();
    await page.getByTestId('welcome-template-comic').click();
    await u.welcomeTitle.fill('Compact Phone');
    await mock.dialog(page, '/home/writer/kalem-projects');
    await u.welcomeCreate.click();
    await openMobileComicScene(page, 'Chapter 1');

    const checkTopBar = async () => {
      await page.getByTestId('storyboard-mode-read').click();
      await page.getByTestId('read-sketch-0').click();
      await expect(page.getByTestId('sketch-sheet')).toBeVisible();
      await drawViewBoxStroke(
        page,
        [
          { vx: 180, vy: 240 },
          { vx: 680, vy: 340 },
        ],
        { pointerType: 'touch', pointerId: 31 },
      );
      const panelsBox = await page.getByTestId('sketch-script-toggle').boundingBox();
      const moreBtn = page.getByTestId('sketch-more-btn');
      const moreBox = await moreBtn.boundingBox();
      expect(panelsBox).not.toBeNull();
      expect(moreBox).not.toBeNull();
      expect(moreBox!.x).toBeGreaterThanOrEqual(panelsBox!.x + panelsBox!.width - 0.5);
      expect(moreBox!.x + moreBox!.width).toBeLessThanOrEqual(360.5);
      expect(moreBox!.height).toBeGreaterThanOrEqual(44);
      await moreBtn.click();
      await page.getByTestId('sketch-share-page').click();
      await expect(page.getByTestId('sketch-share-sheet')).toBeVisible();
      expect(await pressBack(page)).toBe(true);
      await expect(page.getByTestId('sketch-share-sheet')).toHaveCount(0);
      expect(await pressBack(page)).toBe(true);
      await expect(page.getByTestId('sketch-sheet')).toHaveCount(0);
      expect(await pressBack(page)).toBe(true);
      await expect(page.getByTestId('storyboard-read')).toHaveCount(0);
    };

    await checkTopBar();
    await openMobileSettings(page, 'general');
    const idRadio = u.choice('language', 'id');
    await idRadio.scrollIntoViewIfNeeded();
    await idRadio.check();
    await expect(page.locator('html')).toHaveAttribute('lang', 'id');
    expect(await pressBack(page)).toBe(true);
    await expect(u.settingsSheet).toBeHidden();
    if (await page.getByTestId('mobile-contents-scrim').isVisible()) {
      expect(await pressBack(page)).toBe(true);
      await expect(page.getByTestId('mobile-contents-scrim')).toBeHidden();
    }
    await checkTopBar();
  });
});
