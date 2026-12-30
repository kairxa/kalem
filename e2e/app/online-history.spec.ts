import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { ts } from '../helpers/i18n';
import { mock } from '../helpers/ipc';
import { openHistory, openSample, openSettings } from '../helpers/ui';

test.describe('Online History (Sync off)', () => {
  test.use({ mockConfig: { capabilities: { sync: false } } });

  test('hides the Online tab when Sync is unavailable', async ({ page }) => {
    await openSample(page);
    await openHistory(page);
    await expect(page.getByTestId('history-view')).toBeVisible();
    await expect(page.getByTestId('history-tab-versions')).toBeVisible();
    await expect(page.getByTestId('history-tab-online')).toHaveCount(0);
  });
});

test.describe('Online History (Desktop)', () => {
  test.use({
    mockConfig: {
      capabilities: { sync: true },
      sync: { account: 'trial', book: 'synced' },
    },
  });

  test('browses, filters, compares, restores, and opens from Sync settings with zero axe issues', async ({ page }) => {
    await openSample(page);
    await mock.syncPush(page, 'synced', {
      book: {
        history_inventory: { freshness: 'complete', confirmed: true, bytes: 3160 },
        history_publication: { enabled: true },
      },
    });

    await openSettings(page, 'sync');
    const openOnline = page.getByTestId('sync-history-open');
    await expect(openOnline).toBeVisible();
    await openOnline.click();

    await expect(page.getByTestId('history-view')).toBeVisible();
    await expect(page.getByTestId('online-history-tab')).toBeVisible();

    const rows = page.getByTestId('online-version-row');
    await expect(rows.first()).toBeVisible();
    expect(await rows.count()).toBeGreaterThanOrEqual(2);
    expect(await axe(page, '[data-testid="online-history-tab"]')).toEqual([]);

    await rows.first().click();
    await expect(page.getByTestId('online-history-files')).toBeVisible();
    await expect(page.getByTestId('compare-view')).toBeVisible();
    expect(await axe(page, '[data-testid="online-history-tab"]')).toEqual([]);

    await page.getByTestId('online-history-other-toggle').click();
    await page.locator('[data-archive-path="codex/nadia.md"]').click();
    await expect(page.getByTestId('online-history-readonly-note')).toBeVisible();
    await expect(page.getByTestId('online-restore-replace')).toHaveCount(0);
    await page.evaluate(() => {
      Object.defineProperty(navigator, 'clipboard', {
        value: {
          writeText: async (text: string) => {
            (window as unknown as { __copiedOnlineText?: string }).__copiedOnlineText = text;
          },
        },
        configurable: true,
      });
    });
    await page.getByTestId('online-history-copy').click();
    await expect.poll(() =>
      page.evaluate(() => (window as unknown as { __copiedOnlineText?: string }).__copiedOnlineText),
    ).toBe('Archivist who keeps the ferry logs.');

    await page.locator('[data-archive-path="manuscript/deleted-epilogue.md"]').click();
    await expect(page.getByTestId('online-restore-replace')).toHaveCount(0);
    await expect(page.getByTestId('online-history-large-preview')).toContainText('Months later, the lantern still hung');
    await page.getByTestId('online-restore-new').click();
    await expect(page.getByTestId('online-restore-confirm-box')).toBeVisible();
    await page.getByTestId('online-restore-confirm').click();
    await expect(page.getByTestId('online-restore-confirm-box')).toBeHidden();
    await expect(page.getByText(ts('en', 'sync.onlineHistory.savedAsNew'))).toBeVisible();

    await page.locator('[data-archive-path="manuscript/scene-1.md"]').click();
    await expect(page.getByTestId('online-restore-replace')).toBeVisible();
    await page.getByTestId('online-restore-replace').click();
    await page.getByTestId('online-restore-confirm').click();
    await expect(page.getByText(ts('en', 'sync.onlineHistory.restoredScene'))).toBeVisible();
  });
});
