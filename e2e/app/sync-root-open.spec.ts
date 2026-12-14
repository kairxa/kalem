import { SAMPLE_ROOT, SAMPLE_TITLE } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { ts } from '../helpers/i18n';
import { callsSince, ipcMark, waitForIpc } from '../helpers/ipc';
import { openSample, openSettings } from '../helpers/ui';

for (const lang of ['en', 'id'] as const) {
  test.describe(`Open warning ${lang}`, () => {
    test.use({ mockConfig: { capabilities: { sync: true }, reopenAtStart: true, settings: { locale: lang },
      sync: { account: 'trial', rootOpen: 'root-open-on', syncRoot: 'dropbox' } } });

    test('shows once per launch, saves the dismissal and retries a failed save', async ({ page, guard }) => {
      const u = await openSample(page);
      const toast = page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.root.open', { tool: 'Dropbox' }) });
      await expect(toast).toBeVisible();
      await toast.getByTestId('toast-dismiss').click();
      await expect(toast).toHaveCount(0);
      await u.projectMenuOpen.click();
      await u.projectClose.click();
      await u.recent(SAMPLE_TITLE).click();
      await expect(u.tree).toBeVisible();
      await expect(toast).toHaveCount(0);
      await page.reload();
      await expect(u.tree).toBeVisible();
      await expect(toast).toBeVisible();
      const suppress = toast.getByTestId('toast-action');
      await expect(suppress).toHaveText(ts(lang, 'sync.root.suppress'));
      guard.allow(/root_warning|save warning/);
      await page.evaluate(() => window.__kalemMock!.sync.failNext('sync_root_warning', 'io', 'save warning'));
      await suppress.click();
      await expect(page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.root.saveFailed') })).toBeVisible();
      await expect(suppress).toBeFocused();
      const mark = await ipcMark(page);
      await suppress.click();
      await waitForIpc(page, 'sync_root_warning', { since: mark, match: (call) => (call.args as { suppress?: boolean })?.suppress === true });
      await expect(toast).toHaveCount(0);
      await expect(page.getByTestId('settings-open')).toBeFocused();
      await page.reload();
      await expect(u.tree).toBeVisible();
      await waitForIpc(page, 'sync_root_warning', { match: (call) => (call.result as { suppressed?: boolean })?.suppressed === true });
      await expect(toast).toHaveCount(0);
      await page.evaluate(() => window.__kalemMock!.app.project.create('/home/writer/kalem-projects/Second', 'Second'));
      await expect(u.tree).toBeVisible();
      await expect(toast).toBeVisible();
      await page.evaluate((root) => window.__kalemMock!.app.project.open(root), SAMPLE_ROOT);
      await expect(u.node('Platform at Dusk')).toBeVisible();
      await expect(toast).toHaveCount(0);
    });

    test('a delayed warning waits behind Settings and expires on switch', async ({ page }) => {
      await page.goto('/');
      await waitForIpc(page, 'sync_status');
      await page.evaluate(() => window.__kalemMock!.sync.holdSync('sync_root_check'));
      const mark = await ipcMark(page);
      await page.evaluate((root) => window.__kalemMock!.app.project.open(root), SAMPLE_ROOT);
      await waitForIpc(page, 'sync_root_warning', { since: mark });
      await openSettings(page);
      await page.evaluate(() => window.__kalemMock!.sync.releaseSync());
      await waitForIpc(page, 'sync_root_check', { since: mark });
      const toast = page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.root.open', { tool: 'Dropbox' }) });
      await expect(page.getByTestId('settings-sheet')).toBeVisible();
      await expect(toast).toHaveCount(0);
      await page.getByTestId('settings-close').click();
      await expect(toast).toBeVisible();
      await page.evaluate(() => window.__kalemMock!.app.project.close());
      await expect(page.getByTestId('welcome')).toBeVisible();
      await expect(toast).toHaveCount(0);
    });

  });
  test.describe(`Off book ${lang}`, () => {
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang },
      sync: { account: 'trial', rootOpen: 'root-open-off', syncRoot: 'dropbox',
        books: [{ title: SAMPLE_TITLE, here: SAMPLE_ROOT, on: false }] } } });

    test('an off book enabled in place only shows the enable confirmation', async ({ page }) => {
      const u = await openSample(page);
      const mark = await ipcMark(page);
      await openSettings(page, 'sync');
      await page.getByTestId('sync-book-on').click();
      const confirmation = page.getByTestId('sync-book-root-sheet');
      await expect(confirmation).toContainText(ts(lang, 'sync.books.rootWarning'));
      await confirmation.getByTestId('sync-book-confirm').click();
      await waitForIpc(page, 'sync_enable', { since: mark });
      await expect(page.getByTestId('sync-book-upload-sheet')).toHaveCount(0);
      await expect(page.getByTestId('sync-book-off')).toBeVisible();
      await u.settingsSheet.getByTestId('settings-close').click();
      await expect(u.tree).toBeVisible();
      expect(await callsSince(page, 'sync_root_check', mark)).toHaveLength(1);
      await expect(page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.root.open', { tool: 'Dropbox' }) })).toHaveCount(0);
    });
  });
}

for (const lang of ['en', 'id'] as const) {
  test.describe(`Scoped warning ${lang}`, () => {
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang },
      sync: { account: 'trial', rootOpen: 'root-open-on', rootOpenPath: SAMPLE_ROOT, syncRoot: 'dropbox' } } });

    test('drops a delayed reply after switching and leaves a failed check quiet', async ({ page, guard }) => {
      await page.goto('/');
      await waitForIpc(page, 'sync_status');
      await page.evaluate(() => window.__kalemMock!.sync.holdSync('sync_root_check'));
      const mark = await ipcMark(page);
      await page.evaluate((root) => window.__kalemMock!.app.project.open(root), SAMPLE_ROOT);
      await waitForIpc(page, 'sync_root_warning', { since: mark });
      const toast = page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.root.open', { tool: 'Dropbox' }) });
      await page.evaluate(() => window.__kalemMock!.app.project.create('/home/writer/kalem-projects/Second', 'Second'));
      await expect(page.getByTestId('crumb')).toContainText('Second');
      await page.evaluate(() => window.__kalemMock!.sync.releaseSync());
      await waitForIpc(page, 'sync_root_check', { since: mark });
      await expect(toast).toHaveCount(0);

      guard.allow(/sync_root_check rejected: .*"kind":"io"/);
      await page.evaluate(() => window.__kalemMock!.sync.failNext('sync_root_check', 'io', 'test root check'));
      const retry = await ipcMark(page);
      await page.evaluate((root) => window.__kalemMock!.app.project.open(root), SAMPLE_ROOT);
      await waitForIpc(page, 'sync_root_check', { since: retry, allowError: true });
      await expect(page.getByTestId('binder-tree')).toBeVisible();
      await expect(toast).toHaveCount(0);

      await page.evaluate((root) => window.__kalemMock!.app.project.open(root), SAMPLE_ROOT);
      await expect(toast).toBeVisible();
    });
  });
}

for (const lang of ['en', 'id'] as const) {
  for (const rootOpen of ['root-open-delayed', 'root-open-other'] as const) {
    test.describe(`Ineligible open warning ${rootOpen} ${lang}`, () => {
      test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang },
        sync: { account: 'trial', rootOpen } } });

      test('does not ask about a root whose open binding was off or mismatched', async ({ page }) => {
        const u = await openSample(page);
        await expect(u.node('Platform at Dusk')).toBeVisible();
        await page.evaluate(() => window.__kalemMock!.sync.releaseSync());
        expect(await callsSince(page, 'sync_root_check', 0)).toHaveLength(0);
        await expect(page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.root.open', { tool: 'Nextcloud' }) })).toHaveCount(0);
      });
    });
  }

  test.describe(`Delayed open check ${lang}`, () => {
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang },
      sync: { account: 'trial', rootOpen: 'root-open-on', rootOpenPath: SAMPLE_ROOT, syncRoot: 'dropbox' } } });

    test('drops a check whose open was replaced before it answered', async ({ page }) => {
      await page.goto('/');
      await waitForIpc(page, 'sync_status');
      await page.evaluate(() => window.__kalemMock!.sync.holdSync('sync_root_check'));
      await page.evaluate((root) => window.__kalemMock!.app.project.open(root), SAMPLE_ROOT);
      await waitForIpc(page, 'sync_root_warning');
      await page.evaluate(() => window.__kalemMock!.app.project.create('/home/writer/kalem-projects/Second', 'Second'));
      await openSettings(page, 'sync');
      await expect(page.getByTestId('sync-book-open')).toContainText('Second');
      await page.evaluate(() => window.__kalemMock!.sync.releaseSync());
      await waitForIpc(page, 'sync_root_check');
      await page.getByTestId('settings-close').click();
      await expect(page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.root.open', { tool: 'Dropbox' }) })).toHaveCount(0);
    });
  });
}
