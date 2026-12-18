import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { openMobileComicScene } from '../helpers/mobile';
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

async function createComicProject(page: Page, title: string): Promise<void> {
  await page.goto('/');
  await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
  const u = ui(page);
  await expect(u.welcome).toBeVisible();
  await page.getByTestId('welcome-template-comic').click();
  await u.welcomeTitle.fill(title);
  await mock.dialog(page, '/home/writer/kalem-projects');
  await u.welcomeCreate.click();
}

test.describe('Tablet Storyboard parity (Portrait Pages + Landscape Side-by-Side Comic Studio)', () => {
  test('portrait tablet opens in Pages with 2-up spreads, slide-over Inspector, Layout, Script quick-insert, and Back', async ({ page }, testInfo) => {
    test.skip(testInfo.project.name !== 'tablet', 'portrait tablet project only');
    await createComicProject(page, 'Tablet Portrait Ink');
    const u = await openMobileComicScene(page, 'Chapter 1');

    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet');
    await expect(page.getByTestId('storyboard-bar')).toBeVisible();
    await expect(page.getByTestId('storyboard-board')).toBeVisible();
    await expect(page.getByTestId('storyboard-mode-board')).toHaveAttribute('aria-pressed', 'true');
    await expect(page.getByTestId('storyboard-mode-script')).toBeVisible();
    await expect(page.getByTestId('storyboard-layout-btn')).toBeVisible();
    await expect(page.getByTestId('storyboard-pdf-btn')).toHaveCount(0);
    await expect(page.getByTestId('storyboard-refresh-btn')).toHaveCount(0);
    await expect(page.getByTestId('card-sketch-btn-0')).toBeVisible();

    await page.getByTestId('storyboard-card-0').locator('.card-select').click();
    await expect(page.getByTestId('storyboard-inspector')).toBeVisible();
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('storyboard-inspector')).toBeHidden();

    await page.getByTestId('storyboard-mode-script').click();
    await expect(u.editor).toBeVisible();
    await expect(page.getByTestId('script-quick-insert')).toBeVisible();
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('storyboard-board')).toBeVisible();

    await page.getByTestId('storyboard-mode-read').click();
    await expect(page.getByTestId('storyboard-read')).toBeVisible();
    await page.getByTestId('read-next').click();
    await expect(page.getByTestId('read-counter')).toContainText('2 /');

    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('storyboard-read')).toHaveCount(0);
    await expect(page.getByTestId('storyboard-board')).toBeVisible();
    expect(await axe(page)).toEqual([]);
  });

  test('landscape tablet opens side-by-side Comic Studio with live Panel cards, touch targets, IME resilience, rotation fallback, and axe', async ({ page }, testInfo) => {
    test.skip(testInfo.project.name !== 'tablet-landscape', 'landscape tablet project only');
    await createComicProject(page, 'Tablet Studio Ink');
    const u = await openMobileComicScene(page, 'Chapter 1');

    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet-land');
    await expect(page.getByTestId('storyboard-board')).toBeVisible();
    await expect(page.getByTestId('storyboard-inspector')).toBeVisible();
    await expect(page.getByTestId('panel-notes-editor')).toBeVisible();
    await expect(u.editor).toBeHidden();
    await expect(page.getByTestId('storyboard-drawer-toggle')).toBeHidden();

    const sideBySide = await page.evaluate(() => {
      const main = document.querySelector<HTMLElement>('[data-testid="storyboard-board"] .sb-main')!.getBoundingClientRect();
      const insp = document.querySelector<HTMLElement>('[data-testid="storyboard-inspector"]')!.getBoundingClientRect();
      return { mainRight: main.right, inspLeft: insp.left, inspWidth: insp.width };
    });
    expect(sideBySide.inspWidth).toBeGreaterThanOrEqual(300);
    expect(sideBySide.mainRight).toBeLessThanOrEqual(sideBySide.inspLeft + 2);

    const card0 = page.getByTestId('storyboard-card-0');
    await expect(card0).toHaveAttribute('draggable', 'false');
    const utsuwa = await page.evaluate(() => {
      const boardCard = getComputedStyle(document.querySelector('[data-testid="storyboard-card-0"]')!);
      const panelCard = getComputedStyle(document.querySelector('[data-testid="panel-card-0"]')!);
      return {
        boardShadow: boardCard.boxShadow,
        boardBorders: [boardCard.borderTopWidth, boardCard.borderRightWidth, boardCard.borderBottomWidth, boardCard.borderLeftWidth],
        panelShadow: panelCard.boxShadow,
        panelBorders: [panelCard.borderTopWidth, panelCard.borderRightWidth, panelCard.borderBottomWidth, panelCard.borderLeftWidth],
      };
    });
    expect(utsuwa.boardShadow).toBe('none');
    expect(utsuwa.boardBorders).toEqual(['1px', '1px', '1px', '1px']);
    expect(utsuwa.panelShadow).toBe('none');
    expect(utsuwa.panelBorders).toEqual(['1px', '1px', '1px', '1px']);

    await expect(page.getByTestId('storyboard-pdf-btn')).toHaveCount(0);
    await expect(page.getByTestId('storyboard-export-pngs-btn')).toHaveCount(0);
    await expect(page.getByTestId('storyboard-refresh-btn')).toHaveCount(0);

    await page.getByTestId('inspector-more-btn').click();
    await expect(page.getByTestId('inspector-more-menu')).toBeVisible();
    await expect(page.getByTestId('inspector-attach-rough')).toHaveCount(0);
    await expect(page.getByTestId('inspector-move-down')).toBeVisible();
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('inspector-more-menu')).toHaveCount(0);

    const touchMetrics = await page.evaluate(() => {
      const acts = document.querySelector<HTMLElement>('[data-testid="panel-card-0"] .pn-acts')!;
      const down = document.querySelector<HTMLElement>('[data-testid="panel-move-down-0"]')!.getBoundingClientRect();
      const del = document.querySelector<HTMLElement>('[data-testid="panel-delete-0"]')!.getBoundingClientRect();
      const barBtn = document.querySelector<HTMLElement>('[data-testid="storyboard-mode-read"]')!.getBoundingClientRect();
      const nextBtn = document.querySelector<HTMLElement>('[data-testid="inspector-next-page"]')!.getBoundingClientRect();
      return {
        actsOpacity: getComputedStyle(acts).opacity,
        downWidth: down.width,
        downRight: down.right,
        delLeft: del.left,
        barBtnH: barBtn.height,
        nextBtnW: nextBtn.width,
        nextBtnH: nextBtn.height,
      };
    });
    expect(touchMetrics.actsOpacity).toBe('1');
    expect(touchMetrics.downWidth).toBeGreaterThanOrEqual(44);
    expect(touchMetrics.downRight).toBeLessThanOrEqual(touchMetrics.delLeft + 0.5);
    expect(touchMetrics.barBtnH).toBeGreaterThanOrEqual(44);
    expect(touchMetrics.nextBtnW).toBeGreaterThanOrEqual(44);
    expect(touchMetrics.nextBtnH).toBeGreaterThanOrEqual(44);

    const labelInput = page.getByTestId('inspector-page-label');
    await labelInput.fill('Opening Roof');

    const p0 = page.getByTestId('panel-textarea-0');
    await p0.fill('REN: Tablet studio dialogue.');

    await page.getByTestId('storyboard-sheet-btn').click();
    await expect(page.getByTestId('chapter-sheet-dialog')).toBeVisible();
    await expect(page.getByTestId('sheet-body')).toContainText('Opening Roof');
    await expect(page.getByTestId('sheet-body')).toContainText('Tablet studio dialogue.');
    await expect(page.getByTestId('sheet-save-txt')).toHaveCount(0);
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('chapter-sheet-dialog')).toHaveCount(0);

    const beforeCount = await page.locator('[data-testid^="panel-card-"]').count();
    await page.getByTestId('inspector-add-panel').click();
    await expect(page.locator('[data-testid^="panel-card-"]')).toHaveCount(beforeCount + 1);
    const addedCount = beforeCount + 1;
    const lastIdx = addedCount - 1;
    await page.getByTestId(`panel-textarea-${lastIdx}`).fill('KAI: Second beat.');
    await page.getByTestId(`panel-textarea-${lastIdx}`).blur();
    await page.getByTestId(`panel-delete-${lastIdx}`).click();
    await expect(page.locator('[data-testid^="panel-card-"]')).toHaveCount(addedCount - 1);
    await page.getByTestId('toast-action').click();
    await expect(page.locator('[data-testid^="panel-card-"]')).toHaveCount(addedCount);

    await page.getByTestId('storyboard-layout-btn').click();
    await expect(page.getByTestId('storyboard-layout-popover')).toBeVisible();
    const fmtTriggerH = await page.evaluate(
      () => document.querySelector<HTMLElement>('[data-testid="storyboard-format-select"]')!.getBoundingClientRect().height,
    );
    expect(fmtTriggerH).toBeGreaterThanOrEqual(44);
    await page.getByTestId('storyboard-page-target').fill('20');
    await page.getByTestId('storyboard-page-target').blur();
    await expect(page.getByTestId('storyboard-page-meter')).toContainText('20');
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('storyboard-layout-popover')).toHaveCount(0);

    const lastTa = page.getByTestId(`panel-textarea-${lastIdx}`);
    await lastTa.focus();
    await page.setViewportSize({ width: 1318, height: 505 });
    await page.evaluate(() => (window as MobileWindow).__kalemOnImeInset?.(320, true, 825));
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet-land');
    await expect(page.locator('html')).toHaveAttribute('data-kb', 'open');
    await expect(page.getByTestId('storyboard-board')).toBeVisible();
    await expect(page.getByTestId('studio-full-script')).toBeHidden();
    const wrapScrollTop = await page.evaluate(
      () => document.querySelector<HTMLElement>('[data-testid="storyboard-board"]')!.scrollTop,
    );
    expect(wrapScrollTop).toBe(0);

    await page.evaluate(() => (window as MobileWindow).__kalemOnImeInset?.(0, true, 825));
    await page.getByTestId('storyboard-card-1').click();
    await page.setViewportSize({ width: 1318, height: 825 });
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet-land');
    await expect(page.getByTestId('storyboard-board')).toBeVisible();

    await page.getByTestId('storyboard-card-0').click();
    await p0.fill('REN: Hide flush survives.');
    const hideMark = await ipcMark(page);
    await page.evaluate(() => {
      Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => 'hidden' });
      document.dispatchEvent(new Event('visibilitychange'));
      Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => 'visible' });
    });
    await waitForIpc(page, 'project_flush', { since: hideMark });
    const savedOnHide = await page.evaluate(() => {
      const b = window.__kalemMock!.backend;
      const id = b.findId('Chapter 1');
      return id ? (b.docBody(id) ?? '') : '';
    });
    expect(savedOnHide).toContain('Hide flush survives.');

    await u.contentsToggle.click();
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
    await expect
      .poll(() =>
        page.evaluate(() => {
          const main = document.querySelector<HTMLElement>('[data-testid="storyboard-board"] .sb-main')!.getBoundingClientRect();
          const insp = document.querySelector<HTMLElement>('[data-testid="storyboard-inspector"]')!.getBoundingClientRect();
          return insp.width >= 400 && main.right <= insp.left + 2;
        }),
      )
      .toBe(true);
    await u.contentsToggle.click();
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'true');

    await page.getByTestId('studio-full-script').click();
    await expect(u.editor).toBeVisible();
    await expect(page.getByTestId('storyboard-mode-board')).toBeVisible();
    await expect(page.getByTestId('margin-sketch-btn')).toBeVisible();
    await expect(page.getByTestId('margin-attach-btn')).toHaveCount(0);

    await page.getByTestId('storyboard-mode-board').click();
    await expect(page.getByTestId('storyboard-board')).toBeVisible();

    await page.getByTestId('storyboard-mode-read').click();
    await expect(page.getByTestId('storyboard-read')).toBeVisible();
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('storyboard-read')).toHaveCount(0);
    await expect(page.getByTestId('storyboard-board')).toBeVisible();

    await page.getByTestId('inspector-sketch-btn').click();
    await expect(page.getByTestId('sketch-sheet')).toBeVisible();
    await page.getByTestId('sketch-script-toggle').click();
    await expect(page.getByTestId('sketch-script-panel')).toBeVisible();
    await page.getByTestId('sketch-script-panel').getByTestId('panel-textarea-0').fill('REN: Edited in Sketch.');
    expect(await pressBack(page)).toBe(true);
    await expect(page.getByTestId('sketch-sheet')).toHaveCount(0);
    await expect(page.getByTestId('storyboard-board')).toBeVisible();
    await expect(page.getByTestId('panel-textarea-0')).toHaveValue('REN: Edited in Sketch.');

    expect(await axe(page)).toEqual([]);

    await page.setViewportSize({ width: 825, height: 1318 });
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet');
    await expect(page.getByTestId('storyboard-board')).toBeVisible();

    await page.setViewportSize({ width: 960, height: 600 });
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet');
    await expect(page.getByTestId('storyboard-board')).toBeVisible();
    await expect(page.getByTestId('storyboard-inspector')).toBeVisible();
    await expect(page.getByTestId('storyboard-drawer-toggle')).toBeHidden();

    await page.setViewportSize({ width: 1318, height: 825 });
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet-land');
    await expect(page.getByTestId('storyboard-board')).toBeVisible();
  });
});
