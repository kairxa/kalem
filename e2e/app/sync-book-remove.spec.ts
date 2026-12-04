import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { ts } from '../helpers/i18n';
import { callsSince, diskFile, ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { openSample, openSettings } from '../helpers/ui';

for (const lang of ['en', 'id'] as const) {
  for (const theme of ['dark', 'light'] as const) {
    test.describe(`Remove from Sync ${lang} ${theme}`, () => {
      test.use({ mockConfig: {
        capabilities: { sync: true },
        settings: { locale: lang, theme },
        sync: { account: 'trial', otherAccount: true, books: [
          { title: 'Only on Sync', here: null, on: false },
          { title: 'Other folder', here: '/mock/books/local', on: true },
        ] },
      } });

      test('sends the listed root to stop, verifies the password, and can switch accounts', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-books');
        const local = section.getByTestId('sync-book-row').filter({ hasText: 'Other folder' });
        const mark = await ipcMark(page);
        const bookFile = await diskFile(page, 'kalem.yaml');
        expect(bookFile).toContain('Kapal Lentera');
        await local.getByTestId('sync-book-stop').click();
        const stop = page.getByTestId('sync-book-stop-sheet');
        await expect(stop).toContainText(ts(lang, 'sync.books.stopTitle'));
        await expect(stop).toHaveAccessibleDescription(ts(lang, 'sync.books.stopClosed'));
        await expect(stop).not.toContainText(ts(lang, 'sync.books.stopBody'));
        await page.evaluate(() => window.__kalemMock!.sync.holdWorker('sync_disable'));
        await stop.getByTestId('sync-book-confirm').click();
        await expect(section.getByTestId('sync-books-line')).toHaveText(ts(lang, 'sync.books.turningOff'));
        await waitForIpc(page, 'sync_disable', { since: mark });
        await mock.syncPush(page, 'ask-bulk');
        await expect(page.getByTestId('sync-ask-announce')).toHaveText(ts(lang, 'sync.pill.ask'));
        await expect(local.getByTestId('sync-book-stop')).toHaveAttribute('aria-disabled', 'true');
        await expect(page.getByTestId('sync-bulk-delete-sheet')).toHaveCount(0);
        await mock.syncPush(page, 'syncing');
        await page.evaluate(() => window.__kalemMock!.sync.releaseWorker());
        await expect(local).toContainText(ts(lang, 'sync.books.off'));
        await expect(local.getByTestId('sync-book-delete')).toHaveAttribute('aria-disabled', 'false');
        await expect(section.getByTestId('sync-book-open')).toBeFocused();
        await mock.syncPush(page, 'keys-other_account');
        expect(await mock.syncNamedCalls(page, 'sync_disable')).toEqual([{ root: '/mock/books/local', request: expect.any(String) }]);

        const remote = section.getByTestId('sync-book-row').filter({ hasText: 'Only on Sync' });
        await remote.getByTestId('sync-book-delete').click();
        const sheet = page.getByTestId('sync-book-delete-sheet');
        await expect(sheet).toContainText(ts(lang, 'sync.books.deleteOnlyCopy'));
        await expect(sheet).not.toContainText(ts(lang, 'sync.books.deleteHere'));
        await expect(sheet).toContainText(ts(lang, 'sync.books.deleteWhy'));
        const password = sheet.getByTestId('sync-password-field');
        await expect(password).toBeFocused();
        expect(await axe(page, '[data-testid="sync-book-delete-sheet"]')).toEqual([]);
        const submit = sheet.getByTestId('sync-password-action');
        await submit.click({ force: true });
        expect(await callsSince(page, 'sync_book_remove', mark)).toHaveLength(0);
        await password.fill('wrong');
        await submit.click();
        await expect(sheet.getByTestId('sync-password-line')).toHaveText(ts(lang, 'sync.flow.badPassword'));
        expect(await axe(page, '[data-testid="sync-book-delete-sheet"]')).toEqual([]);
        await password.fill('hujan-gerimis-pagi-42');
        await submit.click();
        await expect(section.getByTestId('sync-books-line')).toHaveText(ts(lang, 'sync.books.deleted'));
        await expect(remote).toHaveCount(0);
        await expect(section.locator('h4')).toBeFocused();
        const removal = await callsSince(page, 'sync_book_remove', mark);
        expect(removal).toHaveLength(2);
        expect(removal[1].args).toEqual({ handle: expect.stringMatching(/^b/), password: '[redacted]' });

        expect(await diskFile(page, 'kalem.yaml')).toEqual(bookFile);
        const row = section.getByTestId('sync-book-open');
        await row.getByTestId('sync-book-switch').click();
        const switching = page.getByTestId('sync-book-switch-sheet');
        await expect(switching.getByRole('heading')).toHaveText(ts(lang, 'sync.keys.otherAccount'));
        await expect(switching).toHaveAccessibleDescription(ts(lang, 'sync.books.switchBody'));
        expect(await axe(page, '[data-testid="sync-book-switch-sheet"]')).toEqual([]);
        expect(await callsSince(page, 'sync_enable', mark)).toHaveLength(0);
        const switchButton = row.getByTestId('sync-book-switch');
        for (const close of ['click', 'Escape'] as const) {
          if (close === 'click') await switching.getByTestId('sync-book-cancel').click();
          else await page.keyboard.press(close);
          await expect(switching).toHaveCount(0);
          await expect(switchButton).toBeFocused();
          expect(await callsSince(page, 'sync_enable', mark)).toHaveLength(0);
          await switchButton.click();
          await expect(switching).toBeVisible();
        }
        await switching.getByTestId('sync-book-confirm').click();
        await expect(row.getByTestId('sync-book-off')).toBeVisible();
        expect(await callsSince(page, 'sync_enable', mark)).toHaveLength(1);

        await row.getByTestId('sync-book-delete').click();
        await expect(sheet).toContainText(ts(lang, 'sync.books.deleteHere'));
        await expect(sheet).not.toContainText(ts(lang, 'sync.books.deleteClosed'));
        await expect(sheet).not.toContainText(ts(lang, 'sync.books.deleteOnlyCopy'));
        await password.fill('hujan-gerimis-pagi-42');
        await submit.click();
        await expect(section.getByTestId('sync-books-line')).toHaveText(ts(lang, 'sync.books.deletedHere'));
        await expect(section.locator('h4')).toBeFocused();
        await expect(row.getByTestId('sync-book-on')).toBeVisible();
        expect(await diskFile(page, 'kalem.yaml')).toEqual(bookFile);
      });
      test('uses neutral copy for a closed binding and handles delete refusals', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-books');
        const local = section.getByTestId('sync-book-row').filter({ hasText: 'Other folder' });
        const sheet = page.getByTestId('sync-book-delete-sheet');
        const mark = await ipcMark(page);
        await local.getByTestId('sync-book-delete').click();
        await expect(sheet).toContainText(ts(lang, 'sync.books.deleteWhy'));
        await expect(sheet).toContainText(ts(lang, 'sync.books.deleteClosed'));
        await expect(sheet).not.toContainText(ts(lang, 'sync.books.deleteHere'));
        await expect(sheet).not.toContainText(ts(lang, 'sync.books.deleteOnlyCopy'));
        const password = sheet.getByTestId('sync-password-field');
        const submit = sheet.getByTestId('sync-password-action');
        await password.fill('hujan-gerimis-pagi-42');
        for (const [arm, key] of [['kdf_refused', 'sync.flow.kdfRefused'], ['keys_unavailable', 'sync.keys.unavailable']] as const) {
          await page.evaluate((variant) => window.__kalemMock!.sync.answer('sync_book_remove', variant), arm);
          await submit.click();
          await expect(sheet.getByTestId('sync-password-line')).toHaveText(ts(lang, key));
        }
        await page.evaluate(() => window.__kalemMock!.sync.holdSync('sync_book_remove'));
        await submit.click();
        await expect(submit).toHaveAttribute('aria-disabled', 'true');
        await submit.click({ force: true });
        await page.evaluate(() => window.__kalemMock!.sync.releaseSync());
        await expect(section.getByTestId('sync-books-line')).toHaveText(ts(lang, 'sync.books.deleted'));
        expect(await callsSince(page, 'sync_book_remove', mark)).toHaveLength(3);
      });
      test('returns focus to Books when the delete opener disappeared', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-books');
        const remote = section.getByTestId('sync-book-row').filter({ hasText: 'Only on Sync' });
        await remote.getByTestId('sync-book-delete').click();
        const sheet = page.getByTestId('sync-book-delete-sheet');
        await expect(sheet).toBeVisible();
        await mock.syncPush(page, 'offline');
        await expect(section.getByTestId('sync-books-list-line')).toHaveText(ts(lang, 'sync.books.offline'));
        await page.evaluate(() => window.__kalemMock!.sync.dropBook('Only on Sync'));
        await mock.syncPush(page, 'synced');
        await expect(remote).toHaveCount(0);
        await page.keyboard.press('Escape');
        await expect(sheet).toHaveCount(0);
        await expect(section.getByTestId('sync-book-open')).toBeFocused();
      });
      test('reports a gone vault and an unknown handle', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-books');
        const row = section.getByTestId('sync-book-row').filter({ hasText: 'Only on Sync' });
        const sheet = page.getByTestId('sync-book-delete-sheet');
        for (const [reply, key] of [['unknown', 'deleteUnknown'], ['gone', 'gone']] as const) {
          await row.getByTestId('sync-book-delete').click();
          await expect(sheet).toBeVisible();
          await page.evaluate((arm) => window.__kalemMock!.sync.answer('sync_book_remove', arm), reply);
          await sheet.getByTestId('sync-password-field').fill('hujan-gerimis-pagi-42');
          await sheet.getByTestId('sync-password-action').click();
          await expect(section.getByTestId('sync-books-line')).toHaveText(ts(lang, `sync.books.${key}`));
          await expect(sheet).toHaveCount(0);
        }
        await expect(row).toHaveCount(0);
        await expect(section.getByRole('heading', { name: ts(lang, 'sync.books.heading') })).toBeFocused();
      });
    });
  }
}
