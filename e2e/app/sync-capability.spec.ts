import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { t } from '../helpers/i18n';
import { ipcCalls, mock, waitForIpc } from '../helpers/ipc';
import { openSample, openScene, openSettings, showView } from '../helpers/ui';
import { preview } from '../helpers/sync-preview';

const syncMarkers = [
  'sync-different-book',
  'data-testid="sync-state"',
  'data-testid="settings-sync"',
  'sync.rows.heading',
  'data-testid="sync-banner"',
  'data-testid="sync-notices"',
  'data-testid="sync-report-offer"',
  'sync.notices.readMore',
  'data-testid="sync-books"',
  'sync-book-delete-sheet',
  'sync-book-join-sheet',
  'sync-book-confirm',
  'sync.books.firstMany',
  'sync.books.downloading',
  'sync.ask.stillSending',
  'sync-first-checkpoint',
  'sync-wrong-book-sheet',
  'sync.conflict.earlierSaved',
  'sync.root.suppress',
];

async function syncChunkLoaded(page: Page): Promise<boolean> {
  const names = await page.evaluate(() => performance.getEntriesByType('resource').map((e) => e.name));
  return names.some((n) => n.includes('SyncSettings'));
}

async function syncBytesLoaded(page: Page): Promise<string[]> {
  return page.evaluate(async (markers) => {
    const names = [...performance.getEntriesByType('resource')]
      .map((e) => e.name)
      .filter((n) => n.startsWith(location.origin) && /\.(js|ts|svelte|json)($|\?)/.test(n));
    const hits: string[] = [];
    for (const url of names) {
      const text = await (await fetch(url)).text();
      for (const m of markers) if (text.includes(m)) hits.push(`${url} :: ${m}`);
    }
    return hits;
  }, syncMarkers);
}

async function unboundedResources(page: Page): Promise<void> {
  await page.addInitScript(() => performance.setResourceTimingBufferSize(10_000));
}

for (const lang of ['en', 'id'] as const) {
  test.describe(`capability off (the default) ${lang}`, () => {
    test.use({ mockConfig: { settings: { locale: lang }, sync: { account: 'trial', notices: [{ id: 'capability-off-change', severity: 'change', effective_on: 2 }] } } });
    test('shows the Sync coming-soon notice, and no Sync slot, chunk or Help entry', async ({ page }) => {
      await unboundedResources(page);
      const u = await openSample(page);
      expect(await ipcCalls(page, 'app_capabilities')).toHaveLength(1);
      await expect(page.getByTestId('crumb')).toBeVisible();
      await expect(page.getByTestId('titlebar-preview')).toHaveCount(0);
      await expect(page.getByTestId('sync-state')).toHaveCount(0);
      await page.getByTestId('settings-open').click();
      await expect(u.settingsSheet).toBeVisible();
      await expect(page.getByTestId('settings-tabs').locator('[role="tab"]')).toHaveText(['pageGeneral', 'pageSync', 'pageHelp', 'pageAbout'].map((key) => t(lang, `settings.${key}`)));
      await page.getByTestId('settings-tab-sync').click();
      await expect(page.getByTestId('settings-sync-coming-soon')).toBeVisible();
      await expect(page.getByTestId('settings-sync')).toHaveCount(0);
      expect(await syncChunkLoaded(page)).toBe(false);
      await page.getByTestId('settings-tab-help').click();
      await expect(page.getByTestId('help-entry')).toHaveCount(37);
      await expect(page.locator('[data-testid="help-entry"][data-slug^="sync-"]')).toHaveCount(0);
      await expect(page.getByTestId('sync-banner')).toHaveCount(0);
      expect(await ipcCalls(page, 'sync_status')).toHaveLength(0);
      expect(await ipcCalls(page, 'sync_notices')).toHaveLength(0);
      expect(await ipcCalls(page, 'sync_root_check')).toHaveLength(0);
      expect(await ipcCalls(page, 'sync_root_warning')).toHaveLength(0);
      await u.settingsSheet.getByTestId('settings-close').click();
      await mock.dropConflictOf(page, 'Platform at Dusk', 'syncthing');
      await showView(page, 'history');
      await u.historyTab('conflicts').click();
      await u.conflictRow('syncthing').click();
      await expect(u.conflictMerge).toBeVisible();
      await expect(page.getByTestId('conflict-source-filter')).toHaveCount(0);
      expect(await ipcCalls(page, 'conflict_read')).toHaveLength(1);
      expect(await ipcCalls(page, 'conflict_compare')).toHaveLength(0);
      expect(await syncBytesLoaded(page)).toEqual([]);
    });
  });

  for (const ready of [false, true]) {
    test.describe(`local Sync build ${lang} with header ${ready}`, () => {
      test.use({ mockConfig: {
        capabilities: { sync: true, preview: preview(ready) },
        settings: { locale: lang },
        update: { version: '0.1.0-alpha.4' },
        sync: ready ? { account: 'trial', book: 'synced', checkout: true } : undefined,
      } });
      test('labels the title bar and the account, and limits the Sync actions', async ({ page }) => {
        await openSample(page);
        const titleBar = page.getByTestId('titlebar');
        await expect(titleBar.getByTestId('titlebar-alpha')).toBeVisible();
        await expect(titleBar.getByTestId('titlebar-preview')).toHaveText('Staging');
        await expect(titleBar.getByTestId('titlebar-alpha').locator('xpath=following-sibling::*[1]')).toHaveAttribute('data-testid', 'titlebar-preview');
        await openScene(page, 'Platform at Dusk');
        for (const width of [1440, 1024]) {
          await page.setViewportSize({ width, height: 900 });
          await expect(titleBar.getByTestId('save-state')).toBeVisible();
          await expect(titleBar.getByTestId('view-tabs')).toBeVisible();
          await expect.poll(() => titleBar.evaluate((bar) => {
            const save = bar.querySelector('[data-testid="save-state"]')!.getBoundingClientRect();
            const sync = bar.querySelector('[data-testid="sync-state"]')?.getBoundingClientRect();
            const tabs = bar.querySelector('[data-testid="view-tabs"]')!.getBoundingClientRect();
            return tabs.left - Math.max(save.right, sync?.right ?? 0);
          })).toBeGreaterThanOrEqual(0);
        }
        await openSettings(page, 'sync');
        const account = ready ? page.getByTestId('sync-account') : page.getByTestId('settings-sync');
        await expect(account.getByTestId('sync-preview-account')).toHaveText(lang === 'en'
          ? 'This build uses the staging server, not your real Sync account.'
          : 'Build ini memakai server staging, bukan akun Sync-mu yang asli.');
        if (ready) {
          await waitForIpc(page, 'sync_account');
          await expect(page.getByTestId('sync-account')).toBeVisible();
          await expect(page.getByTestId('sync-redeem')).toBeVisible();
          await expect(page.getByTestId('sync-checkout-open')).toHaveCount(0);
          await expect(page.getByTestId('sync-preview-off')).toHaveCount(0);
        } else {
          await expect(page.getByTestId('sync-preview-off')).toHaveText(lang === 'en'
            ? 'Staging needs its header file, so Sync stays off.'
            : 'Staging perlu file header-nya, jadi Sync tetap mati.');
          await expect(page.getByTestId('settings-sync').getByRole('button')).toHaveCount(0);
          expect(await ipcCalls(page, 'sync_status')).toHaveLength(0);
        }
      });
    });
  }

  test.describe(`capability on ${lang}`, () => {
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang } } });

    test('with no synced book the pill renders nothing; the Sync tab shows the frame', async ({ page }) => {
      await unboundedResources(page);
      await openSample(page);
      expect(await ipcCalls(page, 'app_capabilities')).toHaveLength(1);
      await waitForIpc(page, 'sync_status');
      await expect(page.getByTestId('sync-announce')).toHaveCount(1);
      await expect(page.getByTestId('sync-banner-announce')).toHaveCount(1);
      await expect(page.getByTestId('sync-state')).toHaveCount(0);
      expect(await syncChunkLoaded(page)).toBe(false);
      await openSettings(page, 'sync');
      await expect(page.getByTestId('settings-sync')).toBeVisible();
      await expect(page.getByTestId('settings-sync').locator('h3')).toHaveText('Sync');
      expect(await syncChunkLoaded(page)).toBe(true);
      await page.getByTestId('settings-tab-help').click();
      const help = page.getByTestId('help-page');
      await expect(help.locator('[data-slug="sync-history"] summary')).toBeVisible();
      const entry = help.locator('[data-slug="sync-status"]');
      await entry.locator('summary').click();
      const show = entry.getByTestId('help-show');
      await expect(show).toBeVisible();
      await expect(show).toBeDisabled();
      await expect(entry.getByTestId('help-show-pill-first')).toHaveText(
        lang === 'id' ? 'Nyalakan Sync untuk buku ini dulu.' : 'Turn on Sync for this book first.',
      );
      await expect(help.locator('[data-slug="sync-sign-up"] summary')).toBeVisible();
    });

    test('with a synced book the pill button sits in the crumb', async ({ page }) => {
      await unboundedResources(page);
      await openSample(page);
      await mock.syncPush(page, 'synced');
      const pill = page.getByTestId('sync-state');
      await expect(pill).toHaveCount(1);
      expect(await pill.evaluate((el) => el.closest('[data-testid="crumb"]') !== null)).toBe(true);
      expect(await pill.evaluate((el) => el.tagName)).toBe('BUTTON');
    });

    test('the byte probe detects every marker on the enabled surfaces', async ({ page }) => {
      await unboundedResources(page);
      await openSample(page);
      await waitForIpc(page, 'sync_status');
      await page.evaluate(() => window.__kalemMock!.sync.publishNotice({
        id: 'capability-on-change', severity: 'change', effective_on: 2, has_link: true,
      }));
      await mock.syncPush(page, 'stop-410');
      await expect(page.getByTestId('sync-banner')).toBeVisible();
      await openSettings(page, 'sync');
      await expect(page.getByTestId('sync-notices')).toBeVisible();
      await expect(page.getByTestId('sync-books')).toBeVisible();
      await expect(page.getByTestId('sync-report-offer')).toBeVisible();
      await page.getByTestId('settings-tab-help').click();
      await expect(page.getByTestId('help-page')).toBeVisible();
      const hits = await syncBytesLoaded(page);
      for (const marker of syncMarkers) {
        expect(hits.some((hit) => hit.endsWith(` :: ${marker}`)), marker).toBe(true);
      }
    });

    for (const [name, sync] of [
      ['not-started', { run: 'off', offReason: 'not_started', book: 'synced', account: 'trial' }],
      ['off-unbound', { run: 'off', book: 'none', account: 'out' }],
    ] as const) {
      test.describe(`launch ${name}`, () => {
        test.use({ mockConfig: { capabilities: { sync: true }, sync: { ...sync }, settings: { locale: lang } } });

        test('renders no pill across a reload', async ({ page }) => {
          const u = await openSample(page);
          await waitForIpc(page, 'sync_status');
          await expect(page.getByTestId('sync-state')).toHaveCount(0);
          await page.reload();
          await u.recentItems.first().click();
          await waitForIpc(page, 'sync_status');
          await expect(page.getByTestId('sync-state')).toHaveCount(0);
        });
      });
    }
  });
}
