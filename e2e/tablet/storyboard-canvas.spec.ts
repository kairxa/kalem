import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { MOCK_IMAGES } from '../helpers/images';
import { mock } from '../helpers/ipc';
import { openMobileComicScene } from '../helpers/mobile';
import {
  attachSyntheticRough,
  drawViewBoxStroke,
  findSketchRelPaths,
  readMockSketch,
  readPaperAspectParity,
  zoomAndPanSketch,
} from '../helpers/sketch';
import { ui } from '../helpers/ui';

test.describe('Tablet 2x DPR Storyboard Canvas crosshair & isolation', () => {
  test.use({ deviceScaleFactor: 2 });

  test('crosshair alignment at 1x and 2.5x, desktop PNG export hidden, touch pinch cancel, and axe', async ({ page }) => {
    await page.goto('/');
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
    const u = ui(page);
    await expect(u.welcome).toBeVisible();
    await page.getByTestId('welcome-template-comic').click();
    await u.welcomeTitle.fill('Tablet Sketch');
    await mock.dialog(page, '/home/writer/kalem-projects');
    await u.welcomeCreate.click();
    await openMobileComicScene(page, 'Chapter 1');

    await attachSyntheticRough(page, 'Chapter 1', 0, MOCK_IMAGES.lanterns.b64);
    await page.getByTestId('storyboard-mode-read').click();
    await page.getByTestId('read-sketch-0').click();
    await page.getByTestId('sketch-trace-underlay').click();
    await expect(page.getByTestId('sketch-sheet')).toBeVisible();
    await expect(page.getByTestId('sketch-export-drawing')).toHaveCount(0);
    const aspect = await readPaperAspectParity(page);
    expect(aspect.rectWidth).toBeGreaterThan(50);
    expect(aspect.diff).toBeLessThan(0.02);

    await page.evaluate(() => {
      const stage = document.querySelector<HTMLElement>('[data-testid="sketch-stage"]')!;
      stage.dispatchEvent(
        new PointerEvent('pointerdown', {
          pointerId: 11,
          pointerType: 'touch',
          buttons: 1,
          clientX: 250,
          clientY: 300,
          bubbles: true,
        }),
      );
      stage.dispatchEvent(
        new PointerEvent('pointerdown', {
          pointerId: 12,
          pointerType: 'touch',
          buttons: 1,
          clientX: 350,
          clientY: 300,
          bubbles: true,
        }),
      );
      stage.dispatchEvent(
        new PointerEvent('pointerup', {
          pointerId: 11,
          pointerType: 'touch',
          buttons: 0,
          clientX: 250,
          clientY: 300,
          bubbles: true,
        }),
      );
      stage.dispatchEvent(
        new PointerEvent('pointerup', {
          pointerId: 12,
          pointerType: 'touch',
          buttons: 0,
          clientX: 350,
          clientY: 300,
          bubbles: true,
        }),
      );
    });

    await drawViewBoxStroke(
      page,
      [
        { vx: 150, vy: 200 },
        { vx: 850, vy: 1200 },
      ],
      { pointerType: 'touch', pointerId: 15 },
    );

    await zoomAndPanSketch(page, 2.5, 30, -25);

    await drawViewBoxStroke(
      page,
      [
        { vx: 250, vy: 400 },
        { vx: 750, vy: 900 },
      ],
      { pointerType: 'pen', pointerId: 16 },
    );

    expect(await axe(page)).toEqual([]);

    await page.getByTestId('sketch-more-btn').click();
    await page.getByTestId('sketch-share-page').click();
    await expect(page.getByTestId('sketch-share-sheet')).toBeVisible();
    expect(await axe(page, '[data-testid="sketch-share-sheet"]')).toEqual([]);
    await page.getByTestId('sketch-share-confirm').click();
    await expect(page.getByTestId('sketch-share-sheet')).toHaveCount(0);
    await expect(page.getByTestId('sketch-sheet')).toBeVisible();

    await page.getByTestId('sketch-done').click();
    await expect(page.getByTestId('sketch-sheet')).toHaveCount(0);
    await expect(page.getByTestId('read-counter')).toContainText('1 /');

    const paths = await findSketchRelPaths(page, 'Chapter 1');
    const saved = await readMockSketch(page, paths[0]);
    expect(saved?.strokes).toHaveLength(2);
    expect(Math.abs(saved!.strokes[0].pts[0][0] - 150)).toBeLessThanOrEqual(1);
    expect(Math.abs(saved!.strokes[0].pts[0][1] - 200)).toBeLessThanOrEqual(1);
    expect(Math.abs(saved!.strokes[1].pts[0][0] - 250)).toBeLessThanOrEqual(1);
    expect(Math.abs(saved!.strokes[1].pts[0][1] - 400)).toBeLessThanOrEqual(1);
    expect(Math.abs(saved!.strokes[1].pts[saved!.strokes[1].pts.length - 1][0] - 750)).toBeLessThanOrEqual(1);
    expect(Math.abs(saved!.strokes[1].pts[saved!.strokes[1].pts.length - 1][1] - 900)).toBeLessThanOrEqual(1);
  });
});
