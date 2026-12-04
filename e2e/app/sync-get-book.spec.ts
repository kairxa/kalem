import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { ts } from '../helpers/i18n';
import { callsSince, ipcMark, mock, timers, waitForIpc } from '../helpers/ipc';
import { openSample, openSettings } from '../helpers/ui';

const destination = '/mock/books/download';

for (const lang of ['en', 'id'] as const) {
  for (const theme of ['dark', 'light'] as const) {
    test.describe(`Get a book ${lang} ${theme}`, () => {
      test.use({ mockConfig: {
        capabilities: { sync: true },
        settings: { locale: lang, theme },
        sync: { account: 'trial', books: [
          { title: 'Lanterns', here: null, on: false },
          { title: 'Elsewhere on this device', here: '/mock/books/local', on: true },
          { title: null, here: null, on: false, unreadable: 'update_kalem' },
        ] },
      } });

      test('keeps the open row offline and whole-book deletion in Books', async ({ page }) => {
        await openSample(page);
        await page.evaluate(() => window.__kalemMock!.sync.answer('sync_books', 'partial'));
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-books');
        const row = section.getByTestId('sync-book-open');
        await expect(row).toContainText('Kapal Lentera');
        const retry = section.getByTestId('sync-books-retry');
        await expect(retry).toBeVisible();
        expect(await axe(page, '[data-testid="sync-books"]')).toEqual([]);
        await mock.syncPush(page, 'offline');
        await expect(section.getByTestId('sync-books-list-line')).toHaveText(ts(lang, 'sync.books.offline'));
        await expect(retry).toHaveCount(0);
        expect(await axe(page, '[data-testid="sync-books"]')).toEqual([]);
        await mock.syncPush(page, 'limits-quota');
        const quota = page.locator('[data-testid="sync-row"][data-kind="quota"]');
        await expect(quota).toBeVisible();
        await expect(quota.getByTestId('sync-row-delete-book')).toHaveCount(0);
        await expect(section.getByTestId('sync-book-delete')).toHaveCount(3);
        await expect(section.getByTestId('sync-book-row')).toHaveCount(3);
      });

      test('keeps partial results, retries, refuses a used folder, and only opens when ready', async ({ page }) => {
        await openSample(page);
        await page.evaluate(() => window.__kalemMock!.sync.answer('sync_books', 'partial'));
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-books');
        await expect(section.getByTestId('sync-books-list-line')).toHaveText(ts(lang, 'sync.books.partial'));
        await expect(section.getByTestId('sync-book-row')).toHaveCount(1);
        await section.getByTestId('sync-books-retry').click();
        await expect(section.getByTestId('sync-book-row').filter({ hasText: 'Elsewhere on this device' })).toContainText(ts(lang, 'sync.books.whileOpen'));
        const newer = section.getByTestId('sync-book-row').filter({ hasText: ts(lang, 'sync.books.newer') });
        await expect(newer.locator('p')).toHaveText([ts(lang, 'sync.books.newer')]);
        await expect(newer.getByTestId('sync-book-delete')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-books"]')).toEqual([]);
        const remote = section.getByTestId('sync-book-row').filter({ hasText: 'Lanterns' });
        const choose = remote.getByTestId('sync-book-folder');
        await expect(remote).toContainText(ts(lang, 'sync.books.notHere'));
        await expect(choose).toHaveText(ts(lang, 'sync.books.chooseFolder'));
        await expect(section.getByTestId('sync-book-folder')).toHaveCount(1);
        const mark = await ipcMark(page);
        await mock.dialog(page, null);
        await choose.focus();
        await choose.press('Enter');
        await waitForIpc(page, 'plugin:dialog|open', { since: mark });
        await expect(choose).toBeFocused();
        expect(await callsSince(page, 'sync_fetch_book', mark)).toHaveLength(0);
        await mock.dialog(page, '/home/writer/kalem-projects/Kapal Lentera');
        await choose.click();
        await expect(section.getByTestId('sync-books-line')).toHaveText(ts(lang, 'sync.books.emptyFolder'));
        expect(await callsSince(page, 'project_open', mark)).toHaveLength(0);
        await expect(choose).toBeFocused();
        await page.evaluate(() => window.__kalemMock!.sync.fetchOutcome({ kind: 'elsewhere' }));
        await mock.dialog(page, destination);
        await choose.click();
        await expect(section.getByTestId('sync-books-line')).toHaveText(ts(lang, 'sync.books.elsewhere'));
        expect(await callsSince(page, 'project_open', mark)).toHaveLength(0);
        await mock.dialog(page, destination);
        await page.evaluate(() => window.__kalemMock!.sync.holdSync('sync_fetch_book'));
        await choose.click();
        await expect(section.getByTestId('sync-books-line')).toHaveText(ts(lang, 'sync.books.downloading', { title: 'Lanterns' }));
        expect(await callsSince(page, 'project_open', mark)).toHaveLength(0);
        await timers.flush(page, 'sync.booksCall');
        await expect(section.getByTestId('sync-books-line')).toHaveText(ts(lang, 'sync.books.fetchIo'));
        await expect(choose).toHaveAttribute('aria-disabled', 'true');
        await page.evaluate(() => window.__kalemMock!.sync.releaseSync());
        const row = section.getByTestId('sync-book-open');
        await expect(row).toContainText('Lanterns');
        await expect(row).toBeFocused();
        await expect(section.getByTestId('sync-books-line')).toHaveText('');
        expect((await callsSince(page, 'project_open', mark)).map((call) => call.args)).toEqual([{ path: destination }]);
        const fetch = await callsSince(page, 'sync_fetch_book', mark);
        expect(fetch).toHaveLength(3);
        expect((await mock.syncNamedCalls(page, 'sync_fetch_book'))[2]).toEqual({ book: expect.stringMatching(/^b/), folder: destination });
      });
      test('reports fetch failures and opens a ready download while Settings is closed', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-books');
        const mark = await ipcMark(page);
        const choose = section.getByTestId('sync-book-row').filter({ hasText: 'Lanterns' }).getByTestId('sync-book-folder');
        for (const [error, key] of [
          ['not_found', 'fetchNotFound'], ['invalid', 'fetchInvalid'], ['busy', 'paused'], ['format', 'damaged'], ['io', 'fetchIo'],
        ] as const) {
          const attempt = await ipcMark(page);
          await page.evaluate((kind) => window.__kalemMock!.sync.fetchOutcome({ kind: 'failed', error: kind }), error);
          await mock.dialog(page, destination);
          await choose.click();
          await expect(section.getByTestId('sync-books-line')).toHaveText(ts(lang, `sync.books.${key}`));
          await expect(choose).toHaveAttribute('aria-disabled', 'false');
          if (error === 'not_found') await waitForIpc(page, 'sync_books', { since: attempt });
        }
        expect(await callsSince(page, 'project_open', mark)).toHaveLength(0);
        await mock.dialog(page, destination);
        await page.evaluate(() => window.__kalemMock!.sync.holdSync('sync_fetch_book'));
        await choose.click();
        await expect(section.getByTestId('sync-books-line')).toHaveText(ts(lang, 'sync.books.downloading', { title: 'Lanterns' }));
        await page.getByTestId('settings-close').click();
        await expect(section).toHaveCount(0);
        await page.evaluate(() => window.__kalemMock!.sync.releaseSync());
        await waitForIpc(page, 'project_open', { since: mark, match: (call) => (call.args as { path: string }).path === destination });
        await openSettings(page, 'sync');
        await expect(section.getByTestId('sync-book-open')).toContainText('Lanterns');
        await expect(section.getByTestId('sync-books-line')).toHaveText('');
        expect(await callsSince(page, 'project_open', mark)).toHaveLength(1);
      });
      test('recovers a list refusal and shows the empty Books list', async ({ page }) => {
        await openSample(page);
        await page.evaluate(() => {
          const sync = window.__kalemMock!.sync;
          sync.dropBook('Lanterns');
          sync.dropBook('Elsewhere on this device');
          sync.dropBook(null);
          sync.answer('sync_books', 'keys_unavailable');
        });
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-books');
        await expect(section.getByTestId('sync-books-list-line')).toHaveText(ts(lang, 'sync.keys.unavailable'));
        await section.getByTestId('sync-books-retry').click();
        await expect(section.getByText(ts(lang, 'sync.books.empty'))).toBeVisible();
        await expect(section.getByTestId('sync-book-folder')).toHaveCount(0);
      });
    });
  }
}
