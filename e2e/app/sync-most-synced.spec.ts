import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { ts } from '../helpers/i18n';
import { mock } from '../helpers/ipc';
import { openSample, openSettings } from '../helpers/ui';

const SYNC_SEED = { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial' } } as const;

for (const lang of ['en', 'id'] as const) {
  test.describe(`sync most-synced list (${lang})`, () => {
    test.use({ mockConfig: { ...SYNC_SEED, settings: { locale: lang } } });

    test('shows under the heavy_use notice in Account and always in Storage, with 7-day fallback and empty state', async ({ page }) => {
      await openSample(page);
      await openSettings(page, 'sync');

      const account = page.getByTestId('sync-account');
      const storage = page.getByTestId('sync-storage');

      await expect(account.getByTestId('sync-account-most-synced')).toHaveCount(0);
      const storageList = storage.getByTestId('sync-storage-most-synced');
      await expect(storageList).toBeVisible();
      await expect(storageList.getByRole('heading')).toHaveText(ts(lang, 'sync.mostSynced.heading'));
      await expect(storageList.locator('li')).toHaveCount(3);
      await expect(storageList).toContainText(
        ts(lang, 'sync.mostSynced.item', { book: 'Kapal Lentera · The Lantern Ferry', file: 'Harbor Arrival' }),
      );
      await expect(storageList).toContainText(ts(lang, 'sync.mostSynced.todayMany', { n: '14' }));
      expect(await axe(page, '[data-testid="sync-storage"]')).toEqual([]);

      await mock.syncPush(page, 'stop-402', {
        notice: { code: 'heavy_use', day: '2054-11-02', act_by: '2054-11-15' },
      });
      const accountList = account.getByTestId('sync-account-most-synced');
      await expect(accountList).toBeVisible();
      await expect(accountList.getByRole('heading')).toHaveText(ts(lang, 'sync.mostSynced.heading'));
      await expect(accountList.locator('li')).toHaveCount(3);
      await expect(accountList).toContainText(
        ts(lang, 'sync.mostSynced.item', { book: 'Kapal Lentera · The Lantern Ferry', file: 'Harbor Arrival' }),
      );
      await expect(accountList).toContainText(ts(lang, 'sync.mostSynced.todayMany', { n: '14' }));
      expect(await axe(page, '[data-testid="sync-account"]')).toEqual([]);

      await page.keyboard.press('Escape');
      await mock.syncMostSynced(page, {
        today: [],
        week: [
          { book: 'Second Novel', file: 'Looping Note', count: 31 },
          { book: 'Kapal Lentera · The Lantern Ferry', file: 'The Pier at Dawn', count: 1 },
        ],
      });
      await openSettings(page, 'sync');
      await expect(account.getByTestId('sync-account-most-synced')).toContainText(
        ts(lang, 'sync.mostSynced.item', { book: 'Second Novel', file: 'Looping Note' }),
      );
      await expect(account.getByTestId('sync-account-most-synced')).toContainText(
        ts(lang, 'sync.mostSynced.weekMany', { n: '31' }),
      );
      await expect(account.getByTestId('sync-account-most-synced')).toContainText(
        ts(lang, 'sync.mostSynced.weekOne'),
      );
      await expect(storage.getByTestId('sync-storage-most-synced')).toContainText(
        ts(lang, 'sync.mostSynced.item', { book: 'Kapal Lentera · The Lantern Ferry', file: 'The Pier at Dawn' }),
      );
      await expect(storage.getByTestId('sync-storage-most-synced')).not.toContainText('Looping Note');
      await expect(storage.getByTestId('sync-storage-most-synced')).not.toContainText('Second Novel');

      await page.keyboard.press('Escape');
      await mock.syncMostSynced(page, { today: [], week: [] });
      await openSettings(page, 'sync');
      await expect(account.getByTestId('sync-account-most-synced')).toHaveCount(0);
      await expect(storage.getByTestId('sync-storage-most-synced')).toContainText(ts(lang, 'sync.mostSynced.empty'));
      expect(await axe(page, '[data-testid="sync-storage"]')).toEqual([]);
    });
  });
}
