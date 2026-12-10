import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { MOCK_IMAGES } from '../helpers/images';
import { mock } from '../helpers/ipc';
import {
  attachSyntheticRough,
  drawViewBoxStroke,
  findSketchRelPaths,
  readMockSketch,
  readPaperAspectParity,
  zoomAndPanSketch,
} from '../helpers/sketch';
import { ui } from '../helpers/ui';

async function createComic(page: Page, title = 'Name Pad Ink') {
  await page.goto('/');
  const u = ui(page);
  await expect(u.welcome).toBeVisible();
  await page.getByTestId('welcome-template-comic').click();
  await u.welcomeTitle.fill(title);
  await mock.dialog(page, '/home/writer/kalem-projects');
  await u.welcomeCreate.click();
  await expect(u.write).toBeVisible();
  await u.node('Chapter 1').click();
  await expect(page.getByTestId('storyboard-bar')).toBeVisible();
  await expect(page.getByTestId('storyboard-board')).toBeVisible();
  return u;
}

test.describe('Storyboard Canvas C2 desktop workflows', () => {
  test('all 5 preview surfaces, zero 403s, key isolation, synthetic pointer streams, Dim paper, PDF/PNG export, and axe', async ({ page }) => {
    const failedAssets: string[] = [];
    page.on('response', (res) => {
      if (res.url().includes('kalem-asset') && res.status() >= 400) {
        failedAssets.push(`${res.status()} ${res.url()}`);
      }
    });

    await createComic(page, 'Five Surfaces');
    await expect(page.getByTestId('storyboard-board')).toBeVisible();

    const initialCards = await page.locator('[data-testid^="storyboard-card-"]').count();
    await page.getByTestId('inspector-sketch-btn').click();
    await expect(page.getByTestId('sketch-sheet')).toBeVisible();
    const aspect = await readPaperAspectParity(page);
    expect(aspect.rectWidth).toBeGreaterThan(50);
    expect(aspect.diff).toBeLessThan(0.02);

    await page.getByTestId('sketch-tool-pen').click();
    await page.keyboard.down('Space');
    await expect(page.getByTestId('sketch-stage')).toHaveClass(/is-pan/);
    await page.keyboard.up('Space');
    await expect(page.getByTestId('sketch-stage')).not.toHaveClass(/is-pan/);

    await page.keyboard.press('b');
    await expect(page.getByTestId('sketch-tool-box')).toHaveAttribute('aria-pressed', 'true');
    await page.keyboard.press('k');
    await expect(page.getByTestId('sketch-tool-knife')).toHaveAttribute('aria-pressed', 'true');
    await page.keyboard.press('e');
    await expect(page.getByTestId('sketch-tool-eraser')).toHaveAttribute('aria-pressed', 'true');
    await page.keyboard.press('p');
    await expect(page.getByTestId('sketch-tool-pen')).toHaveAttribute('aria-pressed', 'true');
    await page.keyboard.press('4');
    await expect(page.getByTestId('sketch-color-red')).toHaveAttribute('aria-pressed', 'true');
    await page.keyboard.press('2');
    await expect(page.getByTestId('sketch-color-blue')).toHaveAttribute('aria-pressed', 'true');
    await page.keyboard.press(']');
    await expect(page.getByTestId('sketch-size-bold')).toHaveAttribute('aria-pressed', 'true');
    await page.keyboard.press('[');
    await expect(page.getByTestId('sketch-size-med')).toHaveAttribute('aria-pressed', 'true');
    await page.keyboard.press('l');
    await expect(page.getByTestId('sketch-layer-ink')).toHaveAttribute('aria-pressed', 'true');
    await page.keyboard.press('l');
    await expect(page.getByTestId('sketch-layer-rough')).toHaveAttribute('aria-pressed', 'true');
    await page.keyboard.press('?');
    await expect(page.getByTestId('sketch-help-popover')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('sketch-help-popover')).toHaveCount(0);
    await page.getByTestId('sketch-rough-opacity-btn').click();
    await expect(page.getByTestId('sketch-rough-opacity-pop')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('sketch-rough-opacity-pop')).toHaveCount(0);
    await page.keyboard.press('g');
    await page.getByTestId('sketch-view-btn').click();
    await expect(page.getByTestId('sketch-guides-toggle')).toHaveAttribute('aria-checked', 'false');
    await page.keyboard.press('g');
    await expect(page.getByTestId('sketch-guides-toggle')).toHaveAttribute('aria-checked', 'true');
    await page.keyboard.press('Escape');

    await page.evaluate(() => {
      const stage = document.querySelector<HTMLElement>('[data-testid="sketch-stage"]')!;
      stage.dispatchEvent(
        new PointerEvent('pointermove', {
          pointerId: 2,
          pointerType: 'pen',
          buttons: 0,
          pressure: 0,
          clientX: 300,
          clientY: 300,
          bubbles: true,
        }),
      );
    });

    await drawViewBoxStroke(
      page,
      [
        { vx: 180, vy: 220, pressure: 0.25 },
        { vx: 420, vy: 260, pressure: 0.85 },
      ],
      { pointerType: 'pen', pointerId: 3, upPressure: 0 },
    );

    await expect(page.getByTestId('sketch-sheet')).toHaveAttribute('data-pen-mode', 'true');

    await drawViewBoxStroke(
      page,
      [
        { vx: 500, vy: 500 },
        { vx: 600, vy: 520 },
      ],
      { pointerType: 'touch', pointerId: 4 },
    );

    await drawViewBoxStroke(
      page,
      [
        { vx: 180, vy: 400, pressure: 0.6 },
        { vx: 380, vy: 420, pressure: 0.6 },
      ],
      { pointerType: 'pen', pointerId: 5, cancel: true },
    );

    await drawViewBoxStroke(
      page,
      [
        { vx: 180, vy: 600, pressure: 0.5 },
        { vx: 520, vy: 600, pressure: 0.8 },
      ],
      { pointerType: 'pen', pointerId: 6 },
    );

    await drawViewBoxStroke(
      page,
      [
        { vx: 300, vy: 600, pressure: 0.5 },
        { vx: 360, vy: 600, pressure: 0.5 },
      ],
      { pointerType: 'pen', pointerId: 7, buttons: 32, button: 5 },
    );

    await page.getByTestId('sketch-view-btn').click();
    await page.getByTestId('sketch-dim-paper').click();
    await expect(page.getByTestId('sketch-sheet')).toHaveAttribute('data-dim-paper', 'true');
    await page.keyboard.press('Escape');

    await page.getByTestId('sketch-tool-box').click();
    await drawViewBoxStroke(page, [
      { vx: 115, vy: 115 },
      { vx: 885, vy: 700 },
    ]);

    await page.getByTestId('sketch-tool-knife').click();
    await drawViewBoxStroke(page, [
      { vx: 90, vy: 400 },
      { vx: 910, vy: 402 },
    ]);

    await page.keyboard.press('ControlOrMeta+z');

    await drawViewBoxStroke(page, [
      { vx: 90, vy: 280 },
      { vx: 910, vy: 520 },
    ]);

    await page.getByTestId('sketch-script-toggle').click();
    await expect(page.getByTestId('sketch-script-panel')).toBeVisible();
    const skPanel0 = page.getByTestId('sketch-script-panel').getByTestId('panel-textarea-0');
    await skPanel0.fill('Opening beat from Sketch drawer.');
    await skPanel0.blur();
    await expect.poll(() => mock.body(page, 'Chapter 1')).toContain('Opening beat from Sketch drawer.');
    await skPanel0.click();
    await skPanel0.fill('Temporary typo.\n');
    await page.keyboard.press('ControlOrMeta+z');
    await expect(skPanel0).toHaveValue('Opening beat from Sketch drawer.');
    await skPanel0.fill('### Panel\nInvalid split');
    await page.keyboard.press('ControlOrMeta+z');
    await expect(skPanel0).toHaveValue('Opening beat from Sketch drawer.');
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('sketch-sheet')).toBeVisible();
    await expect(skPanel0).not.toBeFocused();

    expect(await axe(page)).toEqual([]);

    await page.getByTestId('sketch-more-btn').click();
    await page.getByTestId('sketch-export-drawing').click();
    const drawDlg = page.getByTestId('drawing-export-dialog');
    await expect(drawDlg).toBeVisible();
    await expect(page.getByTestId('drawing-export-scope-page')).toHaveAttribute('aria-checked', 'true');
    expect(await axe(page, '[data-testid="drawing-export-dialog"]')).toEqual([]);
    await page.keyboard.press('Escape');
    await expect(drawDlg).toHaveCount(0);
    await expect(page.getByTestId('sketch-sheet')).toBeVisible();

    await page.getByTestId('sketch-more-btn').click();
    await page.getByTestId('sketch-export-drawing').click();
    await expect(drawDlg).toBeVisible();
    await mock.dialog(page, '/tmp/kalem-export-parent/p01.psd');
    await page.getByTestId('drawing-export-confirm').click();
    await expect(drawDlg).toHaveCount(0);
    await expect(page.getByTestId('sketch-sheet')).toBeVisible();

    await skPanel0.click();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('sketch-sheet')).toBeVisible();
    await expect(skPanel0).not.toBeFocused();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('sketch-sheet')).toHaveCount(0);
    await expect(page.getByTestId('panel-page-notes')).toHaveCount(0);
    await expect(page.getByTestId('panel-textarea-0')).toHaveValue('Opening beat from Sketch drawer.');

    expect(await page.locator('[data-testid^="storyboard-card-"]').count()).toBe(initialCards);

    const paths = await findSketchRelPaths(page, 'Chapter 1');
    expect(paths).toHaveLength(1);
    const saved = await readMockSketch(page, paths[0]);
    expect(saved).not.toBeNull();
    expect(saved!.strokes).toHaveLength(1);
    expect(saved!.frames).toHaveLength(2);
    expect(saved!.frames.every((f) => f.layer === 'ink')).toBe(true);
    expect(saved!.frames.every((f) => (f.poly?.length ?? 0) >= 3)).toBe(true);
    expect(saved!.strokes[0].pts[saved!.strokes[0].pts.length - 1][2]).toBeGreaterThan(100);

    await expect(page.getByTestId('card-sketch-thumb-0')).toBeVisible();

    await page.getByTestId('storyboard-export-btn').click();
    await page.getByTestId('storyboard-export-drawing-btn').click();
    const chapterDrawDlg = page.getByTestId('drawing-export-dialog');
    await expect(chapterDrawDlg).toBeVisible();
    await expect(page.getByTestId('drawing-export-scope-chapter')).toHaveAttribute('aria-checked', 'true');
    await expect(page.getByTestId('drawing-export-confirm')).toContainText(/Export \d+ page/);
    await page.getByTestId('drawing-export-format-png').click();
    await expect(page.getByTestId('drawing-export-empty-skipped')).toBeVisible();
    await page.getByTestId('drawing-export-format-psd').click();
    expect(await axe(page, '[data-testid="drawing-export-dialog"]')).toEqual([]);
    await mock.dialog(page, '/tmp/kalem-chapter-export');
    await page.getByTestId('drawing-export-confirm').click();
    await expect(chapterDrawDlg).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'Show in folder' }).last()).toBeVisible();

    await page.getByTestId('storyboard-mode-read').click();
    await expect(page.getByTestId('read-sketch-thumb-0')).toBeVisible();

    await page.getByTestId('read-close').click();
    await page.getByTestId('studio-full-script').click();
    await expect(page.getByTestId('margin-sketch-thumb')).toBeVisible();
    await expect(page.getByTestId('comic-rough-chip')).toBeVisible();
    const firstChipVer = await page.getByTestId('comic-rough-chip').getAttribute('data-sketch-version');
    expect(firstChipVer).toBeTruthy();

    await page.getByTestId('storyboard-export-btn').click();
    await page.getByTestId('storyboard-pdf-btn').click();
    await expect(page.getByTestId('comic-pdf-dialog')).toBeVisible();
    await page.getByTestId('comic-pdf-mode').click();
    await page.getByRole('option', { name: /Rough storyboard/i }).click();
    await expect(page.getByTestId('comic-pdf-include-underlay')).toBeVisible();
    await page.getByTestId('comic-pdf-include-underlay').check();
    await page.getByTestId('comic-pdf-dialog').getByRole('button', { name: 'Close' }).click();

    expect(failedAssets).toEqual([]);
  });

  test('underlay trace + clear, 2-up spread merge + split, and conflict combine banner + History ConflictsTab', async ({ page }) => {
    await createComic(page, 'Merge And Conflict');
    await attachSyntheticRough(page, 'Chapter 1', 0, MOCK_IMAGES.lanterns.b64);

    await expect(page.getByTestId('storyboard-board')).toBeVisible();
    await page.getByTestId('inspector-sketch-btn').click();
    await expect(page.getByTestId('sketch-underlay-prompt')).toBeVisible();
    await page.getByTestId('sketch-trace-underlay').click();
    await expect(page.getByTestId('sketch-sheet')).toBeVisible();
    await expect(page.getByTestId('sketch-underlay-controls')).toBeVisible();

    await drawViewBoxStroke(page, [
      { vx: 200, vy: 200 },
      { vx: 400, vy: 300 },
    ]);
    await page.getByTestId('sketch-done').click();
    await expect(page.getByTestId('sketch-sheet')).toHaveCount(0);

    let body = await mock.body(page, 'Chapter 1');
    expect(body).toContain('![rough underlay](');

    await page.getByTestId('inspector-sketch-btn').click();
    await page.getByTestId('sketch-more-btn').click();
    await expect(page.getByTestId('sketch-underlay-clear')).toBeVisible();
    await page.getByTestId('sketch-underlay-clear').click();
    await page.getByTestId('sketch-done').click();

    body = await mock.body(page, 'Chapter 1');
    expect(body).not.toContain('![rough underlay](');

    await page.getByTestId('storyboard-add-page-ghost').click();
    await expect(page.getByTestId('storyboard-card-2')).toBeVisible();

    await page.getByTestId('storyboard-card-1').click();
    await page.getByTestId('inspector-sketch-btn').click();
    await drawViewBoxStroke(page, [
      { vx: 300, vy: 500 },
      { vx: 500, vy: 520 },
    ]);
    await page.getByTestId('sketch-done').click();

    await page.getByTestId('storyboard-card-2').click();
    await page.getByTestId('inspector-sketch-btn').click();
    await drawViewBoxStroke(page, [
      { vx: 200, vy: 400 },
      { vx: 450, vy: 450 },
    ]);
    await page.getByTestId('sketch-done').click();

    await page.getByTestId('storyboard-card-2').click();
    await page.getByTestId('inspector-more-btn').click();
    await page.getByTestId('inspector-merge-spread').click();
    await expect.poll(async () => (await mock.body(page, 'Chapter 1')) ?? '').toContain('## Spread');
    const pathsAfterMerge = await findSketchRelPaths(page, 'Chapter 1');
    expect(pathsAfterMerge.length).toBeGreaterThanOrEqual(4);
    const mergedDoc = await readMockSketch(page, pathsAfterMerge[1]);
    expect(mergedDoc?.kind).toBe('spread');
    expect(mergedDoc?.vb[0]).toBe(2000);
    expect(mergedDoc?.strokes.length).toBe(2);

    await page.getByTestId('storyboard-card-1').click();
    await page.getByTestId('inspector-sketch-btn').click();
    await expect(page.getByTestId('sketch-sheet')).toBeVisible();
    const spreadAspect = await readPaperAspectParity(page);
    expect(spreadAspect.vbRatio).toBeCloseTo(2000 / 1414, 3);
    expect(spreadAspect.diff).toBeLessThan(0.02);
    await page.getByTestId('sketch-done').click();
    await expect(page.getByTestId('sketch-sheet')).toHaveCount(0);

    await page.getByTestId('inspector-more-btn').click();
    await page.getByTestId('inspector-split-spread').click();
    await expect.poll(async () => (await mock.body(page, 'Chapter 1')) ?? '').not.toContain('## Spread');

    const p0Path = (await findSketchRelPaths(page, 'Chapter 1'))[0];
    await page.evaluate((rel) => {
      const cur = window.__kalemMock!.backend.getSketch(rel)!;
      window.__kalemMock!.backend.plantSketchConflict(rel, {
        ...cur,
        strokes: [
          {
            id: 's-0194f1a2b300ffffffffffff',
            layer: 'ink',
            color: 'red',
            size: 'bold',
            pts: [[600, 600, 200], [700, 650, 200]],
          },
        ],
      });
    }, p0Path);

    const u = ui(page);
    await u.viewTabs.getByRole('tab', { name: 'History' }).click();
    await page.getByTestId('history-tab-conflicts').click();
    await page.getByTestId('conflict-row').first().click();
    await expect(page.getByTestId('conflict-sketch-compare')).toBeVisible();
    await expect(page.getByTestId('conflict-summary')).toHaveCount(0);
    await expect(page.getByTestId('conflict-merge-text')).toHaveCount(0);
    await page.getByTestId('conflict-sketch-combine').click();
    await expect(page.getByTestId('conflict-empty')).toBeVisible();
    const combined = await readMockSketch(page, p0Path);
    expect(combined?.strokes.length).toBe(2);
  });
});

test.describe('Desktop 1.25x DPR crosshair alignment', () => {
  test.use({ deviceScaleFactor: 1.25, viewport: { width: 1280, height: 800 } });

  test('lands strokes within +/- 1 viewBox unit at 1x fit and 2.5x zoomed+panned', async ({ page }) => {
    await createComic(page, 'Desktop Crosshair');
    await attachSyntheticRough(page, 'Chapter 1', 0, MOCK_IMAGES.lanterns.b64);

    await expect(page.getByTestId('storyboard-board')).toBeVisible();
    await page.getByTestId('inspector-sketch-btn').click();
    await page.getByTestId('sketch-trace-underlay').click();
    await expect(page.getByTestId('sketch-base-canvas')).toBeVisible();
    const aspect = await readPaperAspectParity(page);
    expect(aspect.diff).toBeLessThan(0.02);

    await drawViewBoxStroke(page, [
      { vx: 150, vy: 200 },
      { vx: 850, vy: 1200 },
    ]);

    await zoomAndPanSketch(page, 2.5, 45, -30);

    await drawViewBoxStroke(page, [
      { vx: 250, vy: 400 },
      { vx: 750, vy: 900 },
    ]);

    await page.getByTestId('sketch-done').click();
    const paths = await findSketchRelPaths(page, 'Chapter 1');
    const saved = await readMockSketch(page, paths[0]);
    expect(saved?.strokes).toHaveLength(2);
    expect(Math.abs(saved!.strokes[0].pts[0][0] - 150)).toBeLessThanOrEqual(1);
    expect(Math.abs(saved!.strokes[0].pts[0][1] - 200)).toBeLessThanOrEqual(1);
    expect(Math.abs(saved!.strokes[0].pts[saved!.strokes[0].pts.length - 1][0] - 850)).toBeLessThanOrEqual(1);
    expect(Math.abs(saved!.strokes[0].pts[saved!.strokes[0].pts.length - 1][1] - 1200)).toBeLessThanOrEqual(1);

    expect(Math.abs(saved!.strokes[1].pts[0][0] - 250)).toBeLessThanOrEqual(1);
    expect(Math.abs(saved!.strokes[1].pts[0][1] - 400)).toBeLessThanOrEqual(1);
    expect(Math.abs(saved!.strokes[1].pts[saved!.strokes[1].pts.length - 1][0] - 750)).toBeLessThanOrEqual(1);
    expect(Math.abs(saved!.strokes[1].pts[saved!.strokes[1].pts.length - 1][1] - 900)).toBeLessThanOrEqual(1);
  });
});
