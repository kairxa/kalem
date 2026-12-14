import { readFileSync } from 'node:fs';
import type { Locator } from '@playwright/test';
import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { t, ts } from '../helpers/i18n';
import { callsSince, ipcMark, mock, timers, waitForIpc } from '../helpers/ipc';
import { closeProject, gotoWelcome, openBoardView, openSample, openScene, openSettings } from '../helpers/ui';

const shots = process.env.KALEM_UI_BATCH_SHOTS;

async function baselines(bar: Locator, selectors: string[]): Promise<number[]> {
  return bar.evaluate(async (bar, selectors) => {
    await document.fonts.ready;
    return selectors.map((selector) => {
      const marker = document.createElement('span');
      marker.style.cssText = 'display:inline-block;width:0;height:0;vertical-align:baseline';
      bar.querySelector(selector)!.prepend(marker);
      const y = marker.getBoundingClientRect().bottom;
      marker.remove();
      return y;
    });
  }, selectors);
}

for (const locale of ['en', 'id'] as const) {
  for (const colorScheme of ['dark', 'light'] as const) {
    for (const deviceScaleFactor of [1, 1.25]) {
      test.describe(`${locale}, ${colorScheme}, ${deviceScaleFactor * 100}%`, () => {
        const theme = `utsuwa-${colorScheme}`;
        const previewCopy = { pill: 'Staging', account: '', off: '' };
        test.use({
          colorScheme,
          deviceScaleFactor,
          viewport: { width: 1920, height: 900 },
          mockConfig: {
            settings: { locale, theme },
            update: { version: '0.1.0-alpha.4' },
            capabilities: { sync: true, preview: { ready: true, en: previewCopy, id: previewCopy } },
            sync: { book: 'synced', account: 'trial', rootOpen: 'root-open-on', syncRoot: 'dropbox' },
          },
        });
        const suffix = `${locale}-${colorScheme}-${deviceScaleFactor * 100}`;

        test('03 Windows titlebar aligns Saved and Sync to the book title', async ({ page }, info) => {
          await page.addInitScript(() => { Object.assign(window, { __KALEM_OS: 'win' }); });
          await openSample(page);
          await openScene(page, 'Platform at Dusk');
          const bar = page.getByTestId('titlebar');
          await expect(bar.getByTestId('window-close')).toBeVisible();
          await expect(bar.getByTestId('titlebar-alpha')).toBeVisible();
          await expect(bar.getByTestId('titlebar-preview')).toBeVisible();
          await expect(bar.getByTestId('sync-state')).toBeVisible();
          const y = await baselines(bar, [
            '.mark', '.alpha', '.preview-pill', '.crumb strong', '.scene', '.save span', '[data-testid="sync-state"] .txt',
          ]);
          await info.attach('baselines in CSS px', { body: JSON.stringify(y), contentType: 'application/json' });
          expect(Math.max(...y) - Math.min(...y), String(y)).toBeLessThanOrEqual(0.5);
          if (shots) await bar.screenshot({ path: `${shots}/titlebar-${suffix}.png` });
        });

        if (deviceScaleFactor !== 1) return;

        test('05 every toast action fits at desktop and Android widths and wraps under long messages', async ({ page }) => {
          await openSample(page);
          const toast = page.getByTestId('toast').filter({ hasText: ts(locale, 'sync.root.open', { tool: 'Dropbox' }) });
          const action = toast.getByTestId('toast-action');
          await expect(action).toBeVisible();
          const labels = [
            t(locale, 'update.restartShort'), t(locale, 'toast.conflictCompare'), t(locale, 'compile.showInFolder'),
            t(locale, 'help.showMe'), t(locale, 'family.open'), t(locale, 'codex.openEntry'),
            ts(locale, 'sync.root.suppress'), ts(locale, 'sync.kit.showAction'),
            JSON.parse(readFileSync(new URL(`../../src/lib/ai/i18n/${locale}.json`, import.meta.url), 'utf8'))['ai.synopsis.undo'] as string,
          ];
          const checkLabels = () => toast.evaluate((toast, labels) => {
            const button = toast.querySelector<HTMLButtonElement>('[data-testid="toast-action"]')!;
            const original = button.textContent;
            const dismiss = toast.querySelector<HTMLButtonElement>('[data-testid="toast-dismiss"]')!;
            const issues = [];
            for (const label of labels) {
              button.textContent = label;
              const text = button.getBoundingClientRect();
              if (text.height > 22 || text.right > dismiss.getBoundingClientRect().left) issues.push(label);
            }
            button.textContent = original;
            return issues;
          }, labels);
          expect(await checkLabels()).toEqual([]);
          if (shots) await toast.screenshot({ path: `${shots}/toast-desktop-${suffix}.png` });
          await page.setViewportSize({ width: 360, height: 800 });
          await page.evaluate(() => { document.documentElement.dataset.platform = 'android'; });
          expect(await checkLabels()).toEqual([]);
          if (shots) await toast.screenshot({ path: `${shots}/toast-android-${suffix}.png` });

          await action.evaluate((button, text) => { button.textContent = text; },
            locale === 'en' ? "Don't warn again for this project" : 'Jangan ingatkan lagi untuk proyek ini');
          const layout = await toast.evaluate((el) => {
            const message = el.querySelector('p')!.getBoundingClientRect();
            const action = el.querySelector('[data-testid="toast-action"]')!.getBoundingClientRect();
            return { gap: action.top - message.bottom, height: action.height, right: action.right, edge: el.getBoundingClientRect().right };
          });
          expect(layout.gap).toBeGreaterThanOrEqual(0);
          expect(layout.height).toBeLessThanOrEqual(22);
          expect(layout.right).toBeLessThan(layout.edge);
          if (shots) await toast.screenshot({ path: `${shots}/toast-android-long-${suffix}.png` });
        });

        test('14 cloud warning uses the approved shorter action', async ({ page }) => {
          await openSample(page);
          const toast = page.getByTestId('toast').filter({ hasText: ts(locale, 'sync.root.open', { tool: 'Dropbox' }) });
          await expect(toast.getByTestId('toast-action')).toHaveText(locale === 'en' ? "Don't warn again" : 'Jangan ingatkan lagi');
        });

        test('06 question toast persists and Show me opens the question', async ({ page }) => {
          await openSample(page);
          await mock.syncPush(page, 'ask-bulk');
          const toast = page.getByTestId('toast').filter({ hasText: ts(locale, 'sync.pill.ask') });
          await expect(toast).toBeVisible();
          await page.evaluate(() => window.dispatchEvent(new Event('blur')));
          await page.clock.install();
          await page.clock.fastForward(120_000);
          await expect(toast).toBeVisible();
          if (shots) await toast.screenshot({ path: `${shots}/question-${suffix}.png` });
          await toast.getByTestId('toast-action').click();
          await expect(page.getByTestId('settings-page')).toHaveAttribute('data-page', 'sync');
          await expect(page.getByTestId('sync-bulk-delete-sheet')).toBeVisible();
          await expect(toast).toHaveCount(0);
        });
      });
    }
  }
}

test('01 context menu uses the row actions and preserves text editing', async ({ page }) => {
  const u = await openSample(page);
  const row = u.node('Platform at Dusk');
  const menu = page.getByTestId('binder-menu');
  await row.getByTestId('binder-node-menu').click();
  const actions = await menu.locator('[role^=menuitem]').allTextContents();
  await page.keyboard.press('Escape');
  await row.click({ button: 'right' });
  await expect(menu).toBeVisible();
  expect(await menu.locator('[role^=menuitem]').allTextContents()).toEqual(actions);
  await expect(menu.locator('[role^=menuitem]').first()).toBeFocused();
  await page.keyboard.press('Escape');
  await row.press('Shift+F10');
  await expect(menu).toBeVisible();
  await page.keyboard.press('Escape');
  await row.press('ContextMenu');
  await expect(menu).toBeVisible();
  await page.keyboard.press('Escape');

  const nativeMenu = (target: Locator) => target.evaluate((el) => el.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true })));
  expect(await nativeMenu(u.tree)).toBe(false);
  await row.press('F2');
  await expect(u.renameInput).toBeFocused();
  expect(await nativeMenu(u.renameInput)).toBe(true);
  await u.renameInput.press('Escape');

  await openScene(page, 'Platform at Dusk');
  await openBoardView(page, 'corkboard');
  await u.card('Platform at Dusk').click({ button: 'right' });
  await expect(u.cardMenuList).toBeVisible();
  await expect(u.cardMenuList.locator('[role^=menuitem]').first()).toBeFocused();
});

test.describe('Sync questions and waiting', () => {
  test.use({ mockConfig: { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial' }, settings: { locale: 'en' } } });

  test('02 Books refetches on entry and focus at most once per ten seconds', async ({ page }) => {
    await page.clock.install();
    await openSample(page);
    const mark = await ipcMark(page);
    await openSettings(page, 'sync');
    await waitForIpc(page, 'sync_books', { since: mark });
    const focus = () => page.evaluate(() => window.dispatchEvent(new Event('focus')));
    await focus();
    expect(await callsSince(page, 'sync_books', mark)).toHaveLength(1);
    await page.clock.fastForward(10_000);
    await focus();
    await expect.poll(async () => (await callsSince(page, 'sync_books', mark)).length).toBe(2);
    await focus();
    expect(await callsSince(page, 'sync_books', mark)).toHaveLength(2);
    await page.getByTestId('settings-tab-general').click();
    await page.clock.fastForward(10_000);
    await focus();
    expect(await callsSince(page, 'sync_books', mark)).toHaveLength(2);
    await page.getByTestId('settings-tab-sync').click();
    await expect.poll(async () => (await callsSince(page, 'sync_books', mark)).length).toBe(3);
  });

  test('11 network wait counts down and offers Retry', async ({ page }) => {
    await page.clock.install();
    await openSample(page);
    await mock.syncPush(page, 'synced', { backoffMs: 125_000 });
    await openSettings(page, 'sync');
    const wait = page.getByTestId('sync-backoff-line');
    await expect(wait).toHaveText('Kalem Sync will try again in 3 minutes.');
    await page.clock.fastForward(6_000);
    await expect(wait).toHaveText('Kalem Sync will try again in 2 minutes.');
    const mark = await ipcMark(page);
    await page.getByTestId('sync-retry').click();
    await waitForIpc(page, 'sync_retry', { since: mark });
    await mock.syncPush(page, 'synced');
    await expect(wait).toHaveCount(0);
  });

  test('12 Retry inside the governor window shows feedback in the polite status', async ({ page }) => {
    await page.clock.setFixedTime(new Date());
    await openSample(page);
    await mock.syncPush(page, 'stop-410');
    await openSettings(page, 'sync');
    const retry = page.getByTestId('sync-retry');
    const mark = await ipcMark(page);
    await retry.click();
    await waitForIpc(page, 'sync_retry', { since: mark });
    await timers.flush(page, 'sync.retryBusy');
    await retry.click();
    const announce = page.getByTestId('sync-retry-announce');
    await expect(announce).toHaveAttribute('role', 'status');
    await expect(announce).toHaveText('Sync just tried. You can try again in a minute.');
    await expect(announce).not.toHaveClass(/visually-hidden/);
  });

  test('14 wrong-book action names the separate book', async ({ page }) => {
    await openSample(page);
    await mock.syncPush(page, 'ask-different-book');
    await openSettings(page, 'sync');
    await expect(page.getByTestId('sync-wrong-book-sheet').getByTestId('sync-book-confirm'))
      .toHaveText('Sync it as a separate book');
  });

  test('13 bulk delete counts scenes and folders and falls back for mixed files', async ({ page }) => {
    await openSample(page);
    await mock.syncPush(page, 'ask-bulk', { bulkCounts: { scenes: 5, folders: 1 }, bulkTitleLimit: 2 });
    await openSettings(page, 'sync');
    const question = page.getByTestId('sync-bulk-delete-sheet');
    await expect(question.getByRole('heading')).toHaveText('Delete 5 scenes and 1 folder on every device?');
    await expect(question).toContainText('Showing 2 of 6.');
    await mock.syncPush(page, 'ask-bulk', { bulkCounts: null });
    await expect(question.getByRole('heading')).toHaveText('Delete 6 files on every device?');
  });
});

test('04 clicking titlebar tools closes Settings and preserves its keyboard trap', async ({ page }) => {
  const u = await openSample(page);
  await openSettings(page);
  const sheet = u.settingsSheet;
  for (let i = 0; i < 8; i++) {
    await page.keyboard.press(i < 4 ? 'Tab' : 'Shift+Tab');
    await expect(sheet.locator(':focus')).toHaveCount(1);
  }
  expect(await axe(page)).toEqual([]);
  await page.getByTestId('compile-open').click();
  await expect(sheet).toHaveCount(0);
  await expect(page.getByTestId('compile-sheet')).toBeVisible();
  await page.keyboard.press('Escape');
  await openSettings(page);
  await page.getByTestId('focus-toggle').click();
  await expect(sheet).toHaveCount(0);
  await expect(page.getByTestId('app')).toHaveAttribute('data-focus', 'true');
  await page.keyboard.press('Escape');
  await openSettings(page);
  await page.getByTestId('settings-open').click();
  await expect(sheet).toHaveCount(0);
  await openSettings(page);
  await closeProject(page);
  await expect(sheet).toHaveCount(0);
  await expect(u.welcome).toBeVisible();
});

test('10 scene file names follow titles by default and can be managed manually', async ({ page }) => {
  const u = await openSample(page);
  const setting = page.getByTestId('settings-file-names-follow-titles');
  await openSettings(page);
  await expect(setting).toBeChecked();
  await u.settingsSheet.getByTestId('settings-close').click();
  const row = u.node('Platform at Dusk');
  await row.getByTestId('binder-node-menu').click();
  await expect(page.getByTestId('binder-menu-rename-file')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await row.press('F2');
  await u.renameInput.fill('New platform');
  await u.renameInput.press('Enter');
  await expect(u.node('New platform')).toHaveAttribute('data-path', /\/New platform\.md$/);
  await openSettings(page);
  await setting.uncheck();
  await u.settingsSheet.getByTestId('settings-close').click();
  await u.node('New platform').press('F2');
  await u.renameInput.fill('Final platform');
  await u.renameInput.press('Enter');
  const renamed = u.node('Final platform');
  await expect(renamed).toHaveAttribute('data-path', /\/New platform\.md$/);
  await renamed.getByTestId('binder-node-menu').click();
  await page.getByTestId('binder-menu-rename-file').click();
  await expect(renamed).toHaveAttribute('data-path', /\/Final platform\.md$/);

  await gotoWelcome(page);
  await openSettings(page);
  await expect(setting).not.toBeChecked();
});
