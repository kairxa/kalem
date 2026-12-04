import { expect, test } from '../fixtures';
import { ts } from '../helpers/i18n';
import { mock } from '../helpers/ipc';
import { openSample, settled } from '../helpers/ui';
import { shot } from './shot';

for (const theme of ['dark', 'light'] as const) {
  test.describe(`Sync decisions ${theme}`, () => {
    const locale = theme === 'dark' ? 'en' : 'id';
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { theme, locale },
      sync: { account: 'trial', rootOpen: 'root-open-on', syncRoot: 'dropbox', conflict: 'sync-folder-orders' } } });

    test('captures each decision, folder comparison and the open warning', async ({ page }) => {
      const u = await openSample(page);
      const capture = async (id: number, name: string) => {
        await page.mouse.move(0, 0);
        await settled(page);
        await shot(page, `${id}-${name}-${theme}`);
      };
      const toast = page.getByTestId('toast').filter({ hasText: ts(locale, 'sync.root.open', { tool: 'Dropbox' }) });
      await expect(toast).toBeVisible();
      await capture(205, 'sync-open-warning');
      await toast.getByTestId('toast-dismiss').click();
      const pill = page.getByTestId('sync-state');
      for (const [id, fixture, sheet, name] of [
        [206, 'ask-first-covered', 'sync-first-sync-sheet', 'sync-first'],
        [208, 'ask-first-unverified', 'sync-first-sync-sheet', 'sync-first-waiting'],
        [209, 'ask-bulk', 'sync-bulk-delete-sheet', 'sync-bulk'],
        [210, 'ask-missing-named', 'sync-remote-missing-sheet', 'sync-missing'],
        [211, 'ask-different-book', 'sync-wrong-book-sheet', 'sync-wrong-book'],
        [212, 'ask-different-book-reopened', 'sync-wrong-book-sheet', 'sync-wrong-book-off'],
      ] as const) {
        await mock.syncPush(page, fixture);
        await expect(pill).toHaveText(ts(locale, 'sync.pill.ask'));
        await pill.click();
        await expect(page.getByTestId(sheet).getByRole('heading')).toBeVisible();
        await capture(id, name);
        if (fixture === 'ask-first-covered') {
          await page.evaluate(() => window.__kalemMock!.sync.holdWorker('sync_answer'));
          await page.getByTestId('sync-choice-keep_both').click();
          await expect(page.getByTestId(sheet).getByRole('status')).toHaveText(ts(locale, 'sync.ask.sending'));
          await capture(207, 'sync-first-sending');
        }
        await page.keyboard.press('Escape');
        await page.getByTestId('settings-close').click();
        if (fixture === 'ask-first-covered') await page.evaluate(() => window.__kalemMock!.sync.releaseWorker());
      }
      await mock.syncPush(page, 'synced');
      await u.spineHistory.click();
      await u.conflictRow('kalem-sync').click();
      await expect(page.getByTestId('conflict-order-compare')).toBeVisible();
      await capture(213, 'sync-folder-order');
      await page.getByTestId('conflict-source-filter').click();
      await expect(page.getByRole('option', { name: 'Kalem Sync' })).toBeVisible();
      await capture(214, 'sync-conflict-filter');
    });
  });
}

for (const [fixture, notice, id] of [
  ['sync-clash-visible', 'sync.conflict.clash', 215],
  ['sync-copy-history-fallback', 'sync.conflict.earlierSaved', 216],
] as const) {
  test.describe(`Sync conflict review ${fixture}`, () => {
    test.use({ mockConfig: { capabilities: { sync: true }, sync: { account: 'trial', conflict: fixture, conflictArrival: 'fresh' } } });

    test('captures the conflict toast and its earlier version comparison', async ({ page }) => {
      await openSample(page);
      const toast = page.getByTestId('toast').filter({ hasText: ts('en', notice, { title: 'Platform at Dusk' }) });
      await expect(toast).toBeVisible();
      await settled(page);
      await shot(page, `${id}-${fixture}-toast`);
      if (fixture === 'sync-copy-history-fallback') {
        await toast.getByTestId('toast-action').click();
        await expect(page.getByTestId('conflict-heading')).toBeVisible();
        await settled(page);
        await shot(page, '217-sync-earlier-version-compare');
      }
    });
  });
}
