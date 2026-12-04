import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { mock } from '../helpers/ipc';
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

test.describe('Phone Wave 1 rooms parity (Corkboard, Names, History + Snapshots, Plan, Research)', () => {
  test('Corkboard stacks single-column on 360px phone, opens scenes and card menu, and pops on Back', async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 740 });
    const u = await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');

    await openMobileContents(page);
    await page.getByTestId('mobile-view-row').getByTestId('view-tab-corkboard').click();

    await expect(page.getByTestId('mobile-not-yet')).toHaveCount(0);
    await expect(u.corkboard).toBeVisible();
    await expect(page.getByTestId('board-band-title').first()).toBeVisible();
    await expectNoHorizontalOverflow(page, '[data-testid="corkboard"]');

    const cardBoxes = await page.locator('[data-testid="card"]').evaluateAll((els) =>
      els.slice(0, 3).map((e) => {
        const r = e.getBoundingClientRect();
        return { x: Math.round(r.x), y: Math.round(r.y), width: Math.round(r.width) };
      }),
    );
    expect(cardBoxes.length).toBeGreaterThanOrEqual(2);
    expect(cardBoxes[0].x).toBe(cardBoxes[1].x);
    expect(cardBoxes[1].y).toBeGreaterThan(cardBoxes[0].y);

    const spineBox = await page.getByTestId('mobile-spine').boundingBox();
    const boardBox = await u.corkboard.boundingBox();
    expect(boardBox!.y + boardBox!.height).toBeLessThanOrEqual(spineBox!.y + 1);

    await page.locator('[data-testid="card"] [data-testid="card-menu"]').first().click();
    await expect(page.getByTestId('card-menu-list')).toBeVisible();
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('card-menu-list')).toHaveCount(0);

    expect(await pressBack(page)).toBe(true);
    await expect(u.editor).toBeVisible();

    await openMobileContents(page);
    await page.getByTestId('mobile-view-row').getByTestId('view-tab-corkboard').click();
    await expect(u.corkboard).toBeVisible();
    await u.card('Platform at Dusk').getByTestId('card-title').click();
    await expect(u.sceneTitle).toHaveText('Platform at Dusk');
    await expect(u.editor).toBeVisible();
  });

  test('Names opens natively from Contents and Codex with >=44px targets and zero overflow', async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 740 });
    const u = await openMobileSample(page);

    await openMobileContents(page);
    await page.getByTestId('names-open').click();

    await expect(page.getByTestId('mobile-not-yet')).toHaveCount(0);
    await expect(page.getByTestId('names-view')).toBeVisible();
    await expect(page.getByTestId('name-row').first()).toBeVisible();
    await expectNoHorizontalOverflow(page, '[data-testid="names-view"] .scroller');

    await expectMinTouchTarget(page, '[data-testid="name-copy"]', 'name-copy');
    await expectMinTouchTarget(page, '[data-testid="name-star"]', 'name-star');
    await expectMinTouchTarget(page, '[data-testid="name-create-entry"]', 'name-create-entry');
    await expectMinTouchTarget(page, '[data-testid="name-more"]', 'name-more');

    const firstRow = page.getByTestId('name-row').first();
    const display = (await firstRow.getAttribute('data-display')) ?? '';
    expect(display).toBeTruthy();
    await firstRow.getByTestId('name-star').click();
    await expect(firstRow.getByTestId('name-star')).toHaveAttribute('aria-pressed', 'true');
    await expect(page.getByTestId('shortlist-row').filter({ hasText: display })).toHaveCount(1);

    await firstRow.getByTestId('name-copy').click();
    await expect(page.getByTestId('toast').first()).toBeVisible();

    expect(await pressBack(page)).toBe(true);
    await expect(u.app).toHaveAttribute('data-view', 'write');
  });

  test('History phone drill-down, manual Snapshot, Restore confirmation, Conflicts tab, and Back order', async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 740 });
    const u = await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');

    await openMobileContents(page);
    await page.getByTestId('mobile-snapshot-open').click();
    await expect(page.getByTestId('mobile-not-yet')).toHaveCount(0);
    await expect(page.getByTestId('snapshot-sheet')).toBeVisible();
    await expectNoHorizontalOverflow(page, '[data-testid="snapshot-sheet"]');
    await page.getByTestId('snapshot-title').fill('From phone Contents');
    await page.getByTestId('snapshot-save').click();
    await expect(page.getByTestId('snapshot-sheet')).toBeHidden();

    await openMobileContents(page);
    await page.getByTestId('mobile-view-row').getByTestId('view-tab-history').click();
    await expect(page.getByTestId('mobile-not-yet')).toHaveCount(0);
    await expect(page.getByTestId('history-view')).toBeVisible();
    await expect(page.getByTestId('snapshot-take')).toBeVisible();
    await expect(page.getByTestId('history-list')).toBeVisible();
    await expect(page.getByTestId('history-back-list')).toHaveCount(0);
    await expectNoHorizontalOverflow(page, '[data-testid="history-view"]');

    await page.getByTestId('snapshot-take').click();
    await expect(page.getByTestId('snapshot-sheet')).toBeVisible();
    await page.getByTestId('snapshot-title').fill('Phone rooftop draft');
    await page.getByTestId('snapshot-save').click();
    await expect(page.getByTestId('snapshot-sheet')).toBeHidden();

    const snapRow = page.getByTestId('version-row').filter({ hasText: 'Phone rooftop draft' }).first();
    await expect(snapRow).toBeVisible();
    await snapRow.click();

    await expect(page.getByTestId('history-back-list')).toBeVisible();
    await expectMinTouchTarget(page, '[data-testid="history-back-list"]', 'history-back-list');
    await expect(page.getByTestId('compare-view')).toBeVisible();
    await expect(page.getByTestId('history-list')).toBeHidden();
    await expectNoHorizontalOverflow(page, '[data-testid="history-view"]');

    await page.getByTestId('restore-version').click();
    await expect(page.getByTestId('restore-confirm')).toBeVisible();

    await page.getByTestId('history-tab-writing').click();
    await page.getByTestId('history-tab-versions').click();
    await expect(page.getByTestId('restore-confirm')).toHaveCount(0);

    await page.getByTestId('restore-version').click();
    await expect(page.getByTestId('restore-confirm')).toBeVisible();

    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('restore-confirm')).toHaveCount(0);
    await expect(page.getByTestId('history-back-list')).toBeVisible();

    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('history-back-list')).toHaveCount(0);
    await expect(page.getByTestId('history-list')).toBeVisible();

    await page.getByTestId('history-tab-conflicts').click();
    await expect(page.getByTestId('conflict-empty')).toBeVisible();
    await expectNoHorizontalOverflow(page, '[data-testid="history-view"]');

    await mock.dropConflictOf(page, 'Platform at Dusk', 'syncthing');
    await expect(page.getByTestId('conflict-row').first()).toBeVisible();
    await page.getByTestId('conflict-row').first().click();
    await expect(page.getByTestId('conflict-back-list')).toBeVisible();
    await page.getByTestId('conflict-merge').click();
    await page.getByTestId('conflict-merge-text').fill('Saved phone merge draft');

    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('conflict-back-list')).toHaveCount(0);
    await page.getByTestId('conflict-row').first().click();
    await expect(page.getByTestId('conflict-merge-text')).toHaveValue('Saved phone merge draft');
    await page.getByRole('button', { name: 'Cancel' }).click();
    await expect(page.getByTestId('conflict-merge-text')).toHaveCount(0);

    expect(await pressBack(page)).toBe(true);
    expect(await pressBack(page)).toBe(true);
    await expect(u.app).toHaveAttribute('data-view', 'write');
  });

  test('Plan renders all 7 Snowflake steps on 360px phone without horizontal overflow and pops on Back', async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 740 });
    const u = await openMobileSample(page);

    await openMobileContents(page);
    await page.getByTestId('mobile-view-row').getByTestId('view-tab-plan').click();

    await expect(page.getByTestId('mobile-not-yet')).toHaveCount(0);
    await expect(page.getByTestId('plan-view')).toBeVisible();
    await expect(page.getByTestId('plan-rail')).toBeVisible();

    for (let step = 1; step <= 7; step++) {
      await page.locator(`[data-testid="plan-step"][data-step="${step}"]`).click();
      await expect(page.getByTestId('plan-panel')).toHaveAttribute('data-step', String(step));
      await expectNoHorizontalOverflow(page, '[data-testid="plan-view"] .scroller');
    }

    await expectMinTouchTarget(page, '[data-testid="plan-back"]', 'plan-back');
    await page.getByTestId('plan-back').click();
    await expect(page.getByTestId('plan-panel')).toHaveAttribute('data-step', '6');

    expect(await pressBack(page)).toBe(true);
    await expect(u.app).toHaveAttribute('data-view', 'write');
  });

  test.describe('Research files (PDF, image, Markdown note) on phone', () => {
    test.use({ mockConfig: { seed: 'research' } });

    test('opens PDF, image, and Markdown note cleanly at 360px without horizontal overflow', async ({ page }) => {
      await page.setViewportSize({ width: 360, height: 740 });
      const u = await openMobileSample(page);

      await openMobileContents(page);
      await page.getByTestId('research-row').filter({ hasText: 'Ferry timetable 1989' }).click();
      await expect(page.getByTestId('mobile-not-yet')).toHaveCount(0);
      await expect(page.getByTestId('research-view')).toBeVisible();
      await expect(page.getByTestId('research-pdf')).toBeVisible();
      await expect(page.locator('[data-testid="research-pdf-page"][data-rendered="true"]').first()).toBeVisible();
      await expectNoHorizontalOverflow(page, '[data-testid="research-pdf"]');

      await openMobileContents(page);
      await page.getByTestId('research-row').filter({ hasText: 'Shiomi map' }).click();
      await expect(page.getByTestId('research-image')).toBeVisible();
      await expectNoHorizontalOverflow(page, '[data-testid="research-view"] .sheet');

      await openMobileContents(page);
      await page.getByTestId('research-row').filter({ hasText: 'Lantern festival notes' }).click();
      await expect(u.app).toHaveAttribute('data-view', 'write');
      await expect(u.sceneTitle).toHaveText('Lantern festival notes');

      await openMobileContents(page);
      const chooserPromise = page.waitForEvent('filechooser');
      await page.getByTestId('research-add').click();
      await page.getByTestId('research-add-files').click();
      const chooser = await chooserPromise;
      await chooser.setFiles({
        name: 'harbour-note.md',
        mimeType: 'text/markdown',
        buffer: Buffer.from('# Harbour note\nLanterns along the pier.\n'),
      });
      await expect(page.getByTestId('research-row').filter({ hasText: 'harbour-note' })).toBeVisible();

      await page.getByTestId('mobile-view-row').getByTestId('view-tab-research').click();
      await expect(page.getByTestId('research-view')).toBeVisible();
      expect(await pressBack(page)).toBe(true);
      await expect(u.app).toHaveAttribute('data-view', 'write');
    });
  });

  test.describe('Indonesian light theme phone layout parity (390×844)', () => {
    test.use({ mockConfig: { seed: 'research', settings: { locale: 'id', theme: 'light' } } });

    test('all 5 Wave 1 rooms render in Indonesian light theme with zero horizontal overflow', async ({ page }) => {
      await page.setViewportSize({ width: 390, height: 844 });
      await openMobileSample(page);

      for (const room of ['corkboard', 'names', 'history', 'plan', 'research'] as const) {
        await openMobileContents(page);
        await page.getByTestId('mobile-view-row').getByTestId(`view-tab-${room}`).click();
        await expect(page.getByTestId('mobile-not-yet')).toHaveCount(0);
        await expectNoHorizontalOverflow(page);
      }

      await expect(page.getByTestId('research-view')).toBeVisible();
      await openMobileContents(page);
      await page.getByTestId('mobile-view-row').getByTestId('view-tab-history').click();
      await expect(page.getByTestId('history-view')).toBeVisible();
      await page.getByTestId('snapshot-take').click();
      await expect(page.getByTestId('snapshot-sheet')).toBeVisible();
      await page.getByTestId('snapshot-title').fill('Draf dermaga');
      await page.getByTestId('snapshot-save').click();
      await expect(page.getByTestId('snapshot-sheet')).toBeHidden();
      await page.getByTestId('version-row').filter({ hasText: 'Draf dermaga' }).first().click();
      await expect(page.getByTestId('history-back-list')).toContainText('Kembali ke Riwayat');
      await expectNoHorizontalOverflow(page);
    });
  });
});
