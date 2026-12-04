import { expect, test } from '../fixtures';
import { openMobileContents, openMobileSample, openMobileScene } from '../helpers/mobile';
import { childTitles, selectText } from '../helpers/ui';

test.describe('Android tablet layouts', () => {
  test('portrait tablet renders 5-view bottom spine, sheets, under-line Codex card, and full History with snapshots', async ({ page }, testInfo) => {
    test.skip(testInfo.project.name !== 'tablet', 'portrait tablet project only');
    const u = await openMobileSample(page);
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet');
    await expect(page.getByTestId('titlebar')).toHaveCount(0);
    await expect(page.getByTestId('tablet-spine-views')).toBeVisible();

    for (const view of ['write', 'corkboard', 'outliner', 'plot', 'names', 'plan', 'history']) {
      await expect(page.getByTestId(`view-tab-${view}`)).toBeVisible();
    }

    await openMobileScene(page, 'Platform at Dusk');
    const mention = page.locator('[data-testid="editor-host"] .cm-codex-mention').first();
    await expect(mention).toBeVisible();
    await mention.tap();
    const card = page.getByTestId('mobile-codex-card');
    await expect(card).toBeVisible();
    await page.waitForTimeout(900);
    await expect(card).toBeVisible();
    await expect(page.getByTestId('codex-hover')).toHaveCount(0);
    await expect(card).toHaveAttribute('data-placement', 'under-line');
    await page.getByTestId('mobile-codex-close').tap();

    await page.getByTestId('mobile-margin-toggle').tap();
    await expect(page.getByTestId('mobile-margin-sheet')).toBeVisible();
    await expect(page.getByTestId('notes-inline-toggle')).toBeVisible();
    await page.getByTestId('mobile-margin-close').tap();

    await page.getByTestId('view-tab-names').tap();
    await expect(page.getByTestId('names-view')).toBeVisible();

    await page.getByTestId('view-tab-plan').tap();
    await expect(page.getByTestId('plan-view')).toBeVisible();

    await page.getByTestId('view-tab-history').tap();
    await expect(page.getByTestId('history-view')).toBeVisible();
    await expect(page.getByTestId('tablet-history-readonly')).toHaveCount(0);
    await expect(page.getByTestId('snapshot-take')).toBeVisible();
    await expect(page.getByTestId('history-tab-conflicts')).toBeVisible();
    await page.getByTestId('snapshot-take').tap();
    await expect(page.getByTestId('snapshot-sheet')).toBeVisible();
    await page.getByTestId('snapshot-title').fill('Tablet portrait check');
    await page.getByTestId('snapshot-save').tap();
    await expect(page.getByTestId('snapshot-sheet')).toBeHidden();
    await expect(page.getByTestId('version-row').filter({ hasText: 'Tablet portrait check' }).first()).toBeVisible();

    await page.getByTestId('view-tab-outliner').tap();
    await expect(page.getByTestId('mobile-not-yet')).toHaveCount(0);
    await expect(page.getByTestId('outliner')).toBeVisible();
    await expect(page.getByTestId('outliner-mobile-list')).toBeVisible();
    await expect(page.getByTestId('outliner-grid')).toHaveCount(0);
    const outlinerOverflow = await page.evaluate(() => {
      const el = document.querySelector<HTMLElement>('[data-testid="outliner"]');
      return {
        doc: document.documentElement.scrollWidth - window.innerWidth,
        view: el ? el.scrollWidth - el.clientWidth : 0,
      };
    });
    expect(outlinerOverflow.doc).toBeLessThanOrEqual(1);
    expect(outlinerOverflow.view).toBeLessThanOrEqual(1);

    await page.getByTestId('view-tab-corkboard').tap();
    await expect(u.corkboard).toBeVisible();
    await expect(page.locator('[data-testid="card"] [data-sortable-handle]').first()).toBeVisible();
    await u.card('Platform at Dusk').getByTestId('card-title').tap();
    await expect(u.sceneTitle).toHaveText('Platform at Dusk');
    await expect(u.editor).toBeVisible();
  });

  test.describe('portrait tablet Research files', () => {
    test.use({ mockConfig: { seed: 'research' } });

    test('portrait tablet opens Research PDF and image natively without horizontal overflow', async ({ page }, testInfo) => {
      test.skip(testInfo.project.name !== 'tablet', 'portrait tablet project only');
      await openMobileSample(page);
      await openMobileContents(page);
      await page.getByTestId('research-row').filter({ hasText: 'Ferry timetable 1989' }).tap();
      await expect(page.getByTestId('mobile-not-yet')).toHaveCount(0);
      await expect(page.getByTestId('research-view')).toBeVisible();
      await expect(page.getByTestId('research-pdf')).toBeVisible();
      await expect(page.locator('[data-testid="research-pdf-page"][data-rendered="true"]').first()).toBeVisible();
      const pdfOverflow = await page.evaluate(() => ({
        doc: document.documentElement.scrollWidth - window.innerWidth,
        pdf: (() => {
          const el = document.querySelector<HTMLElement>('[data-testid="research-pdf"]');
          return el ? el.scrollWidth - el.clientWidth : 0;
        })(),
      }));
      expect(pdfOverflow.doc).toBeLessThanOrEqual(1);
      expect(pdfOverflow.pdf).toBeLessThanOrEqual(1);

      await openMobileContents(page);
      await page.getByTestId('research-row').filter({ hasText: 'Shiomi map' }).tap();
      await expect(page.getByTestId('research-image')).toBeVisible();
      const imgOverflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
      expect(imgOverflow).toBeLessThanOrEqual(1);
    });
  });

  test('portrait tablet touch drag handle reorders scenes in Contents', async ({ page }, testInfo) => {
    test.skip(testInfo.project.name !== 'tablet', 'portrait tablet project only');
    await openMobileSample(page);
    await openMobileContents(page);
    const before = await childTitles(page, 'Chapter 1: The Last Ferry');
    expect(before.length).toBeGreaterThanOrEqual(2);

    const firstHandle = page.getByRole('treeitem').filter({ hasText: before[0] }).locator('[data-sortable-handle]');
    const secondRow = page.getByRole('treeitem').filter({ hasText: before[1] });
    const a = (await firstHandle.boundingBox())!;
    const b = (await secondRow.boundingBox())!;

    await page.mouse.move(a.x + a.width / 2, a.y + a.height / 2);
    await page.mouse.down();
    await page.mouse.move(b.x + b.width / 2, b.y + b.height - 2, { steps: 10 });
    await page.mouse.up();

    await expect.poll(() => childTitles(page, 'Chapter 1: The Last Ferry')).not.toEqual(before);
  });

  test('landscape tablet renders near-desktop desk without window buttons and adapts on DeX resize', async ({ page }, testInfo) => {
    test.skip(testInfo.project.name !== 'tablet-landscape', 'landscape tablet project only');
    const u = await openMobileSample(page);
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet-land');
    await expect(page.getByTestId('titlebar')).toBeVisible();
    await expect(page.getByTestId('window-close')).toHaveCount(0);
    await expect(page.getByTestId('mobile-spine')).toHaveCount(0);
    await expect(u.tree).toBeVisible();

    await u.node('Platform at Dusk').tap();
    await expect(u.sceneTitle).toHaveText('Platform at Dusk');

    await selectText(page, 'Rain');
    const bubble = page.getByTestId('format-bubble');
    await expect(bubble).toBeVisible();
    await expect(bubble).toHaveClass(/below/);
    const bubbleBox = await bubble.boundingBox();
    const deskBox = await page.getByTestId('write-view').boundingBox();
    expect(bubbleBox).not.toBeNull();
    expect(deskBox).not.toBeNull();
    expect(bubbleBox!.x).toBeGreaterThanOrEqual(deskBox!.x);
    await expect(page.getByTestId('format-hint')).toHaveCount(0);
    const boldBox = await page.getByTestId('format-bold').boundingBox();
    expect(boldBox).not.toBeNull();
    expect(boldBox!.width).toBeGreaterThanOrEqual(44);
    expect(boldBox!.height).toBeGreaterThanOrEqual(44);
    await page.keyboard.press('Escape');
    await page.keyboard.press('ArrowRight');

    await page.keyboard.press('Control+2');
    await expect(u.corkboard).toBeVisible();
    await page.keyboard.press('Control+1');
    await expect(u.editor).toBeVisible();

    await page.keyboard.press('Control+.');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await page.keyboard.press('Escape');
    await expect(u.app).toHaveAttribute('data-focus', 'false');

    await page.setViewportSize({ width: 825, height: 1318 });
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet');
    await expect(page.getByTestId('mobile-spine')).toBeVisible();
    await expect(u.sceneTitle).toHaveText('Platform at Dusk');

    await page.setViewportSize({ width: 1318, height: 825 });
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet-land');
    await expect(page.getByTestId('titlebar')).toBeVisible();
    await expect(u.sceneTitle).toHaveText('Platform at Dusk');
  });

  test.describe('Narrow tablet Indonesian spine with Sync (600px)', () => {
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: 'id' }, sync: { book: 'synced', account: 'trial' } } });

    test('keeps Saved and Sync uncollapsed beside the horizontally scrollable view tabs at 600px', async ({ page }, testInfo) => {
      test.skip(testInfo.project.name !== 'tablet', 'portrait tablet project only');
      await page.setViewportSize({ width: 600, height: 960 });
      await openMobileSample(page);
      await openMobileScene(page, 'Platform at Dusk');
      await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet');

      const spine = page.getByTestId('mobile-spine');
      const save = spine.getByTestId('save-state');
      const sync = spine.getByTestId('sync-state');
      const focus = spine.getByTestId('focus-toggle');
      await expect(save).toBeVisible();
      await expect(sync).toBeVisible();

      const saveBox = (await save.boundingBox())!;
      const syncBox = (await sync.boundingBox())!;
      const focusBox = (await focus.boundingBox())!;
      expect(saveBox.width).toBeGreaterThan(24);
      expect(syncBox.width).toBeGreaterThan(36);
      expect(saveBox.x + saveBox.width).toBeLessThanOrEqual(focusBox.x + 1);
      expect(syncBox.x + syncBox.width).toBeLessThanOrEqual(focusBox.x + 1);
      expect(focusBox.x + focusBox.width).toBeLessThanOrEqual(600);

      await spine.getByTestId('view-tab-outliner').tap();
      await expect(page.getByTestId('mobile-not-yet')).toHaveCount(0);
      await expect(page.getByTestId('outliner-mobile-list')).toBeVisible();
      const narrowOverflow = await page.evaluate(() => {
        const el = document.querySelector<HTMLElement>('[data-testid="outliner"]');
        return {
          doc: document.documentElement.scrollWidth - window.innerWidth,
          view: el ? el.scrollWidth - el.clientWidth : 0,
        };
      });
      expect(narrowOverflow.doc).toBeLessThanOrEqual(1);
      expect(narrowOverflow.view).toBeLessThanOrEqual(1);
    });
  });
});
