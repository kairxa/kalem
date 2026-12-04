import { SAMPLE_ROOT } from '../../src/dev/mock-backend';
import type { SyncSnapshot } from '../../src/lib/ipc/types/SyncSnapshot';
import { SYNC_STATUS } from '../../src/lib/ipc/types/events';
import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { ts } from '../helpers/i18n';
import { ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { frames, openSample, openSettings } from '../helpers/ui';

const OBSERVED_AT = Date.UTC(2027, 0, 15, 8, 30);
const STORAGE = '[data-testid="sync-storage"]';
const SECOND_ROOT = '/home/writer/kalem-projects/Second';
const SECOND_TITLE = 'Second Book';

for (const lang of ['en', 'id'] as const) {
  test.describe(`L4 storage ${lang}`, () => {
    test.use({ mockConfig: {
      capabilities: { sync: true },
      settings: { locale: lang },
      sync: { account: 'trial', book: 'synced' },
    } });

    test('shows hosted total, estimate, and History lower bound separately from disk sizes', async ({ page }) => {
      await openSample(page);
      await openSettings(page, 'sync');
      await mock.syncPush(page, 'synced', { book: {
        book_bytes: 24_000_000,
        hosted_usage: { bytes: 80_000_000, objects: 50, observed_at: OBSERVED_AT },
        history_inventory: { freshness: 'complete', confirmed: true, bytes: 12_000_000 },
      } });

      const storage = page.getByTestId('sync-storage');
      const local = page.getByTestId('sync-storage-local');
      const time = new Intl.DateTimeFormat(lang === 'en' ? 'en-GB' : 'id-ID', {
        dateStyle: 'medium', timeStyle: 'short', timeZone: 'Asia/Jakarta',
      }).format(OBSERVED_AT);
      const diskSizes = ts(lang, 'sync.storage.sizes', { book: '424.2 KB', history: '1 MB' });
      const online = [
        ts(lang, 'sync.storage.onlineTotal', { total: '80 MB', time }),
        ts(lang, 'sync.storage.bookEstimate', { book: '24 MB' }),
        ts(lang, 'sync.storage.historyAtLeast', { history: '12 MB' }),
        ts(lang, 'sync.storage.basisNote'),
      ];
      await expect(storage.getByRole('heading', { name: ts(lang, 'sync.storage.onlineHeading') })).toBeVisible();
      await expect(storage.locator(':scope > p')).toContainText(online);
      await expect(local.getByRole('heading')).toHaveText(ts(lang, 'sync.storage.localHeading'));
      await expect(local.locator('p')).toHaveText(diskSizes);
      await expect(storage.locator(':scope > p').filter({ hasText: diskSizes })).toHaveCount(0);
      expect(await axe(page, STORAGE)).toEqual([]);
    });

    for (const [freshness, confirmed, bytes, key] of [
      ['cached', true, 12_000_000, 'sync.storage.historyAtLeastCached'],
      ['unknown', false, null, 'sync.storage.historyUnknown'],
      ['complete', false, 0, 'sync.storage.historyNone'],
    ] as const) {
      test(`renders the ${freshness === 'complete' ? 'zero-version' : freshness} History basis`, async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await mock.syncPush(page, 'synced', { book: { history_inventory: { freshness, confirmed, bytes } } });
        const storage = page.getByTestId('sync-storage');
        await expect(storage.getByText(ts(lang, 'sync.storage.onlineTotalUnknown'), { exact: true })).toBeVisible();
        await expect(storage.getByText(ts(lang, key, { history: '12 MB' }), { exact: true })).toBeVisible();
        await expect(storage.getByTestId('sync-storage-local')).toContainText(
          ts(lang, 'sync.storage.sizes', { book: '424.2 KB', history: '1 MB' }),
        );
        expect(await axe(page, STORAGE)).toEqual([]);
      });
    }

    test('keeps Book B’s figures when Book A’s local reply and snapshot arrive late', async ({ page }) => {
      await openSample(page);
      await page.evaluate(async ({ first, second, title }) => {
        const { project } = window.__kalemMock!.app;
        await project.create(second, title);
        await project.open(first);
      }, { first: SAMPLE_ROOT, second: SECOND_ROOT, title: SECOND_TITLE });

      const lateSizes = { book: 900_000, history: 950_000 };
      await mock.syncPush(page, 'synced', { book: {
        book_bytes: 25_000_000,
        hosted_usage: { bytes: 75_000_000, objects: 10, observed_at: OBSERVED_AT },
        history_inventory: { freshness: 'complete', confirmed: true, bytes: 15_000_000 },
      } });
      const first = await page.evaluate(() => window.__kalemMock!.app.call<SyncSnapshot>('sync_status'));
      await page.evaluate((reply) => window.__kalemMock!.sync.holdNextSizes(reply), lateSizes);
      const mark = await ipcMark(page);
      await openSettings(page, 'sync');
      const storage = page.getByTestId('sync-storage');
      const local = page.getByTestId('sync-storage-local');
      await expect(storage).toContainText('75 MB');
      await expect(local).toContainText(ts(lang, 'sync.generic.loading'));

      const oldFigures = ['75 MB', '25 MB', '15 MB', '900 KB', '950 KB'];
      const rendered = await page.evaluateHandle(({ title, figures }) => {
        const leaks: string[] = [];
        const observer = new MutationObserver(() => {
          const book = document.querySelector('[data-testid="sync-book-open"]');
          const storage = document.querySelector('[data-testid="sync-storage"]');
          if (!book?.textContent?.includes(title) || !storage) return;
          for (const figure of figures) {
            if (storage.textContent?.includes(figure)) leaks.push(figure);
          }
        });
        observer.observe(document.body, { subtree: true, childList: true, characterData: true });
        return { leaks, observer };
      }, { title: SECOND_TITLE, figures: oldFigures });

      await page.evaluate((root) => window.__kalemMock!.app.project.open(root), SECOND_ROOT);
      await expect(page.getByTestId('sync-book-open')).toContainText(SECOND_TITLE);
      await expect(storage).toContainText(ts(lang, 'sync.storage.onlineTotalUnknown'));
      await expect(local).toContainText(ts(lang, 'sync.storage.unknown'));

      await mock.syncPush(page, 'synced', { book: {
        book_bytes: 30_000_000,
        hosted_usage: { bytes: 80_000_000, objects: 15, observed_at: OBSERVED_AT },
        history_inventory: { freshness: 'complete', confirmed: true, bytes: 20_000_000 },
      } });
      const b = await waitForIpc(page, 'sync_sizes', { since: mark });
      expect(b.result).toEqual({ book: 424_242, history: 1_048_576 });
      const diskSizes = ts(lang, 'sync.storage.sizes', { book: '424.2 KB', history: '1 MB' });
      await expect(local).toContainText(diskSizes);
      await expect(storage).toContainText('80 MB');

      await mock.syncRelease(page);
      await waitForIpc(page, 'sync_sizes', { since: mark, match: (entry) =>
        (entry.result as typeof lateSizes | null)?.book === lateSizes.book,
      });
      await mock.emit(page, SYNC_STATUS, first);
      await frames(page);
      await expect(local).toContainText(diskSizes);
      await expect(storage).toContainText('80 MB');
      await expect(storage).toContainText('30 MB');
      await expect(storage).toContainText('20 MB');
      for (const figure of oldFigures) await expect(storage).not.toContainText(figure);
      expect(await rendered.evaluate(({ leaks, observer }) => {
        observer.disconnect();
        return leaks;
      })).toEqual([]);
      await rendered.dispose();
      expect(await axe(page, STORAGE)).toEqual([]);
    });
  });
}
