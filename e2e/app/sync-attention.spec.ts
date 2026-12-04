import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { t, ts } from '../helpers/i18n';
import { callsSince, ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { cmSelection, openSample, openScene, openSettings, setCaret } from '../helpers/ui';

const SYNC_SEED = { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial' } } as const;
const SCENE = 'Platform at Dusk';
const OTHER = 'Cap Pos';
const FOLDER = 'Chapter 1: The Last Ferry';

const KEY_ROWS: [string, string][] = [
  ['held_rewrite', 'sync.row.heldRewrite'],
  ['held_rewrite_own', 'sync.row.heldRewriteOwn'],
  ['broken_local', 'sync.row.brokenLocal'],
  ['unparseable', 'sync.row.brokenLocal'],
  ['unsafe_name', 'sync.row.unsafeName'],
  ['renamed_to_free', 'sync.row.renamedToFree'],
  ['case_folder', 'sync.row.caseFolder'],
  ['held_normaliser', 'sync.row.heldNormaliser'],
  ['locked_path', 'sync.row.lockedPath'],
  ['unreadable_file', 'sync.row.unreadable'],
  ['frozen_behind_held', 'sync.row.waitBehind'],
  ['occupied_target', 'sync.row.waitBehind'],
  ['claim_waits_held', 'sync.row.waitBehind'],
  ['merge_waits_held', 'sync.row.waitBehind'],
  ['rename_waits_held', 'sync.row.waitBehind'],
  ['unplaced', 'sync.row.unplaced'],
  ['deferred', 'sync.row.unplaced'],
  ['shadowed', 'sync.row.unplaced'],
  ['unopenable', 'sync.row.unopenable'],
  ['blob_parked', 'sync.row.parked413'],
  ['stash_to_kept', 'sync.row.stashKept'],
  ['failed_apply', 'sync.row.failedApply'],
  ['needs_update', 'sync.row.needsUpdate'],
  ['folder_merge', 'sync.row.folderMerge'],
];

test.describe('sync attention', () => {
  for (const lang of ['en', 'id'] as const) {
    test.describe(lang, () => {
      test.use({ mockConfig: { ...SYNC_SEED, settings: { locale: lang } } });

      test('L4 normal use is silent and near cap stays in Attention without a delete action', async ({ page }) => {
        await openSample(page);
        const pill = page.getByTestId('sync-state');
        await expect(pill).toHaveAttribute('data-kind', 'synced');
        await expect(pill).toHaveAttribute('data-tone', 'ok');
        await expect(page.getByTestId('sync-banner')).toHaveCount(0);
        await expect(page.getByTestId('sync-announce')).toBeEmpty();
        expect(await axe(page, '[data-testid="sync-state"]')).toEqual([]);

        await openSettings(page, 'sync');
        const attention = page.getByTestId('sync-attention');
        const rows = attention.getByTestId('sync-row');
        await expect(attention).toContainText(ts(lang, 'sync.rows.empty'));
        await expect(rows).toHaveCount(0);
        expect(await axe(page, '[data-testid="sync-attention"]')).toEqual([]);

        await mock.syncPush(page, 'limits-near-cap');
        await expect(rows).toHaveCount(1);
        await expect(rows).toHaveAttribute('data-kind', 'near_cap');
        await expect(rows).toContainText(ts(lang, 'sync.row.nearCap'));
        await expect(rows.getByRole('button')).toHaveText([
          ts(lang, 'sync.billing.subscribe'), ts(lang, 'sync.billing.redeem'),
        ]);
        await expect(page.getByTestId('sync-book-open').getByTestId('sync-book-delete')).toBeVisible();
        await expect(pill).toHaveAttribute('data-kind', 'synced');
        await expect(pill).toHaveAttribute('data-tone', 'ok');
        await expect(page.getByTestId('sync-banner')).toHaveCount(0);
        expect(await axe(page, '[data-testid="sync-attention"]')).toEqual([]);
      });

      for (const [resource, firstBlocked, key] of [
        ['bytes', false, 'sync.history.reserveBytes'],
        ['objects', false, 'sync.history.reserveObjects'],
        ['writes', false, 'sync.history.reserveWrites'],
        ['bytes', true, 'sync.history.firstBlocked'],
      ] as const) {
        test(`L4 ${firstBlocked ? 'blocked first upload' : `${resource} reserve pause`} leaves live Sync healthy`, async ({ page }) => {
          const now = Date.UTC(2027, 0, 15, 8);
          await page.clock.setFixedTime(now);
          await openSample(page);
          const until = resource === 'writes' ? now + 60_000 : null;
          await mock.syncPush(page, 'synced', { book: {
            history_publication: { enabled: true, reserve: { resource, until }, first_blocked: firstBlocked },
            history_inventory: firstBlocked
              ? { freshness: 'complete', confirmed: false, bytes: 0 }
              : { freshness: 'complete', confirmed: true, bytes: 5_000_000 },
          } });
          const pill = page.getByTestId('sync-state');
          await expect(pill).toHaveAttribute('data-kind', 'synced');
          await expect(pill).toHaveAttribute('data-tone', 'ok');
          await expect(page.getByTestId('sync-banner')).toHaveCount(0);
          await expect(page.getByTestId('sync-announce')).toBeEmpty();
          expect(await axe(page, '[data-testid="sync-state"]')).toEqual([]);

          await openSettings(page, 'sync');
          const row = page.getByTestId('sync-row');
          const time = new Intl.DateTimeFormat(lang === 'en' ? 'en-GB' : 'id-ID', {
            hour: '2-digit', minute: '2-digit', timeZone: 'Asia/Jakarta',
          }).format(until ?? now);
          await expect(row).toHaveAttribute('data-kind', 'history_reserve');
          await expect(row).toContainText(ts(lang, key, { time }));
          if (resource === 'writes') {
            await expect(row.getByTestId('sync-row-retry')).toHaveCount(0);
          } else {
            await expect(row.getByTestId('sync-row-retry')).toBeVisible();
            await expect(row.getByTestId('sync-row-redeem')).toBeVisible();
          }
          await expect(page.getByTestId('sync-history-status')).toHaveText(ts(lang, 'sync.history.pausePill'));
          await expect(page.getByTestId('sync-stops').locator('section')).toHaveCount(0);
          expect(await axe(page, '[data-testid="sync-attention"], [data-testid="sync-books"]')).toEqual([]);
          if (firstBlocked) {
            await expect(page.getByTestId('sync-storage')).toContainText(ts(lang, 'sync.storage.historyNone'));
            expect(await axe(page, '[data-testid="sync-storage"]')).toEqual([]);
          }
        });
      }

      test('every row-homed kind renders its line; log-only kinds show nothing', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const list = page.getByTestId('sync-attention');
        await expect(list.getByRole('heading')).toHaveText(ts(lang, 'sync.rows.heading'));
        await expect(list).toContainText(ts(lang, 'sync.rows.empty'));
        const emptyColor = await list.locator('p.empty').evaluate((el) => getComputedStyle(el).color);
        for (const [kind, key] of KEY_ROWS) {
          await mock.syncNotice(page, kind, key === 'sync.row.stashKept' || key === 'sync.row.needsUpdate' || key === 'sync.row.folderMerge' ? null : SCENE);
          const row = page.locator(`[data-testid="sync-row"][data-kind="${kind}"]`);
          await expect(row, kind).toContainText(ts(lang, key, { file: SCENE }));
        }
        await mock.syncNotice(page, 'case_twins', SCENE);
        const twins = page.locator('[data-testid="sync-row"][data-kind="case_twins"]');
        await expect(twins).toContainText(ts(lang, 'sync.row.caseTwinsNoname'));
        await expect(twins.getByTestId('sync-row-open')).toBeVisible();
        for (const kind of ['parked_sends_nothing', 'old_copy', 'kept_synced', 'stale_version', 'lost_write_resend', 'different_book', 'remote_lost_object', 'first_sync_info']) {
          await mock.syncNotice(page, kind, SCENE);
        }
        await expect(page.getByTestId('sync-row')).toHaveCount(KEY_ROWS.length + 1);
        const kinds = await page.getByTestId('sync-row').evaluateAll((rows) => rows.map((r) => r.getAttribute('data-kind')));
        for (const kind of ['parked_sends_nothing', 'different_book', 'first_sync_info']) expect(kinds, kind).not.toContain(kind);
        const rowColor = await page.locator('[data-testid="sync-row"] p').first().evaluate((el) => getComputedStyle(el).color);
        expect(emptyColor).not.toBe(rowColor);
      });

      test('same-titled and nameless doubles, and a key failed_apply beside a round one, all render', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await mock.syncNotice(page, 'broken_local', SCENE);
        await mock.syncNotice(page, 'broken_local', SCENE);
        await mock.syncNotice(page, 'frozen_behind_held', null);
        await mock.syncNotice(page, 'frozen_behind_held', null);
        await mock.syncNotice(page, 'failed_apply', SCENE);
        await mock.syncNotice(page, 'failed_apply', null);
        const rows = page.getByTestId('sync-row');
        await expect(rows).toHaveCount(6);
        for (let i = 0; i < 6; i++) await expect(rows.nth(i)).toBeVisible();
      });

      test('round rows take the no-name form; the parked-reads row carries the download', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await mock.syncNotice(page, 'failed_apply', null);
        await mock.syncNotice(page, 'writes_parked413', null);
        await mock.syncNotice(page, 'reads_parked_update', null);
        await mock.syncNotice(page, 'edge_paused', null);
        await mock.syncNotice(page, 'relist_pause', null);
        const rows = page.getByTestId('sync-row');
        await expect(rows).toHaveCount(3);
        await expect(rows.nth(0)).toContainText(ts(lang, 'sync.row.failedApplyNoname'));
        await expect(rows.nth(1)).toContainText(ts(lang, 'sync.row.parked413Noname'));
        await expect(rows.nth(2)).toContainText(ts(lang, 'sync.row.needsUpdate'));
        await expect(rows.nth(2)).toContainText(ts(lang, 'sync.stop.updateDownload'));
        const kinds = await rows.evaluateAll((els) => els.map((r) => r.getAttribute('data-kind')));
        expect(kinds).not.toContain('edge_paused');
        expect(kinds).not.toContain('relist_pause');
      });

      test('a null name takes the no-name form with no action', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await mock.syncNotice(page, 'unreadable_file', null);
        const row = page.getByTestId('sync-row');
        await expect(row).toContainText(ts(lang, 'sync.row.unreadableNoname'));
        await expect(row.getByRole('button')).toHaveCount(0);
      });

      test('a named row without a scene id takes the no-action form', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await mock.syncNotice(page, 'case_folder', 'Research file');
        const row = page.getByTestId('sync-row');
        await expect(row).toContainText(ts(lang, 'sync.row.caseFolder', { file: 'Research file' }));
        await expect(row.getByRole('button')).toHaveCount(0);
      });

      test('a folder title and a trashed scene take the no-action form', async ({ page }) => {
        const u = await openSample(page);
        await mock.syncNotice(page, 'held_rewrite', SCENE);
        await mock.syncNotice(page, 'case_folder', FOLDER);
        await openSettings(page, 'sync');
        const rows = page.getByTestId('sync-row');
        await expect(rows).toHaveCount(2);
        const folder = rows.filter({ hasText: ts(lang, 'sync.row.caseFolder', { file: FOLDER }) });
        await expect(folder.getByRole('button')).toHaveCount(0);
        const held = page.locator('[data-testid="sync-row"][data-kind="held_rewrite"]');
        await expect(held.getByTestId('sync-row-review')).toBeVisible();
        await page.keyboard.press('Escape');
        await expect(u.settingsSheet).toBeHidden();
        await u.node(SCENE).hover();
        await page.getByTestId('binder-tree').getByRole('button', { name: t(lang, 'binder.actions', { title: SCENE }) }).click();
        await u.menuItem(t(lang, 'binder.moveToTrash')).click();
        await openSettings(page, 'sync');
        await expect(held.getByTestId('sync-row-review')).toHaveCount(0);
        await expect(held.getByTestId('sync-row-retry')).toHaveCount(1);
      });

      test('Review the file opens the scene at its start, with the keys and the selection', async ({ page }) => {
        const u = await openSample(page);
        await openScene(page, OTHER);
        await mock.syncNotice(page, 'held_rewrite', SCENE);
        await openSettings(page, 'sync');
        const row = page.getByTestId('sync-row');
        const lineId = await row.locator('p').first().getAttribute('id');
        await expect(row.getByTestId('sync-row-review')).toHaveAttribute('aria-describedby', lineId!);
        await row.getByTestId('sync-row-review').click();
        await expect(u.settingsSheet).toBeHidden();
        await expect(page.getByTestId('crumb-scene')).toHaveText(SCENE);
        expect(await cmSelection(page)).toMatchObject({ from: 0, to: 0 });
        await expect(page.locator('.cm-content')).toBeFocused();
        await expect(u.node(SCENE)).toHaveAttribute('aria-selected', 'true');
        await expect(u.node(OTHER)).toHaveAttribute('aria-selected', 'false');
      });

      test('Open the file opens the scene and keeps the caret, with the selection', async ({ page }) => {
        const u = await openSample(page);
        await openScene(page, SCENE);
        await setCaret(page, 50, 50);
        await openScene(page, OTHER);
        await mock.syncNotice(page, 'unplaced', SCENE);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-row-open').click();
        await expect(u.settingsSheet).toBeHidden();
        await expect(page.getByTestId('crumb-scene')).toHaveText(SCENE);
        expect(await cmSelection(page)).toMatchObject({ from: 50, to: 50 });
        await expect(page.locator('.cm-content')).toBeFocused();
        await expect(u.node(SCENE)).toHaveAttribute('aria-selected', 'true');
        await expect(u.node(OTHER)).toHaveAttribute('aria-selected', 'false');
      });

      test('first-sync protection failure explains the hold and offers Retry sync', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await mock.syncNotice(page, 'first_sync_protection', null);
        const row = page.getByTestId('sync-row').filter({ hasText: ts(lang, 'sync.first.protectionFailed') });
        const retry = row.getByTestId('sync-row-retry');
        await expect(retry).toHaveText(ts(lang, 'sync.retry'));
        const mark = await ipcMark(page);
        await retry.click();
        await waitForIpc(page, 'sync_retry', { since: mark });
        await mock.syncPush(page, 'synced');
        await expect(row).toHaveCount(0);
      });

      test('row Retry sends sync_retry and busies until the next snapshot', async ({ page }) => {
        await page.clock.install();
        await openSample(page);
        await openSettings(page, 'sync');
        await mock.syncNotice(page, 'held_normaliser', SCENE);
        const row = page.getByTestId('sync-row');
        const retry = row.getByTestId('sync-row-retry');
        await expect(retry).toHaveText(ts(lang, 'sync.retry'));
        const line = ts(lang, 'sync.row.heldNormaliser', { file: SCENE });
        await expect(row).toContainText(line);
        await page.clock.fastForward(60_000);
        await expect(row).toContainText(line);
        const mark = await ipcMark(page);
        await retry.click();
        expect(await callsSince(page, 'sync_retry', mark)).toHaveLength(1);
        await expect(retry).toHaveAttribute('aria-disabled', 'true');
        await expect(retry).toHaveText(ts(lang, 'sync.retrying'));
        await mock.syncPush(page, 'synced');
        await expect(retry).toBeHidden();
      });

      test('the repaired file toasts once per standing, and its action opens Settings › Sync', async ({ page }) => {
        const u = await openSample(page);
        await mock.syncPush(page, 'synced', { lastSettledMsAgo: 1_000 });
        const line = ts(lang, 'sync.row.repairedToast', { file: SCENE });
        const toast = page.getByTestId('toast').filter({ hasText: line });
        await mock.syncNotice(page, 'repaired_from_vault', SCENE);
        await expect(toast).toBeVisible();
        await expect(toast.getByTestId('toast-action')).toHaveText(t(lang, 'help.showMe'));
        await mock.syncNotice(page, 'broken_local', SCENE);
        await expect(page.getByTestId('sync-state')).toHaveText(
          `${ts(lang, 'sync.pill.syncedAgo', { ago: ts(lang, 'sync.ago.justNow') })} · ${ts(lang, 'sync.rows.countOne')}`,
        );
        await expect(toast).toHaveCount(1);
        await toast.getByTestId('toast-action').click();
        await expect(u.settingsSheet).toBeVisible();
        await expect(page.getByTestId('settings-page')).toHaveAttribute('data-page', 'sync');
        await page.keyboard.press('Escape');
        await mock.syncPush(page, 'synced');
        await mock.syncNotice(page, 'repaired_from_vault', SCENE);
        await expect(page.getByTestId('toast').filter({ hasText: line })).toBeVisible();
      });

      test('closing Settings after the opener is gone lands on the pill', async ({ page }) => {
        await openSample(page);
        await mock.syncPush(page, 'synced', { lastSettledMsAgo: 1_000 });
        await expect(page.getByTestId('sync-state')).toBeVisible();
        await mock.syncNotice(page, 'repaired_from_vault', SCENE);
        const line = ts(lang, 'sync.row.repairedToast', { file: SCENE });
        const toast = page.getByTestId('toast').filter({ hasText: line });
        await expect(toast).toBeVisible();
        await toast.getByTestId('toast-action').click();
        await expect(page.getByTestId('settings-page')).toHaveAttribute('data-page', 'sync');
        await page.keyboard.press('Escape');
        await expect(page.getByTestId('sync-state')).toBeFocused();
      });

      test('quota and near-cap read their rows', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await mock.syncPush(page, 'limits-quota');
        await expect(page.getByTestId('sync-row')).toContainText(ts(lang, 'sync.row.quota'));
        await mock.syncPush(page, 'limits-near-cap');
        await expect(page.getByTestId('sync-row')).toContainText(ts(lang, 'sync.row.nearCap'));
      });

      test('axe is green on the list, rows and empty state', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-attention')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-attention"]')).toEqual([]);
        await mock.syncNotice(page, 'held_rewrite', SCENE);
        await mock.syncNotice(page, 'failed_apply', null);
        await expect(page.getByTestId('sync-row')).toHaveCount(2);
        expect(await axe(page, '[data-testid="sync-attention"]')).toEqual([]);
      });

      test.describe(`light ${lang}`, () => {
        test.use({ mockConfig: { ...SYNC_SEED, settings: { locale: lang, theme: 'light' } } });

        test('axe over the list, rows and empty state', async ({ page }) => {
          await openSample(page);
          await openSettings(page, 'sync');
          await expect(page.getByTestId('sync-attention')).toBeVisible();
          expect(await axe(page, '[data-testid="sync-attention"]')).toEqual([]);
          await mock.syncNotice(page, 'held_rewrite', SCENE);
          await mock.syncNotice(page, 'failed_apply', null);
          await expect(page.getByTestId('sync-row')).toHaveCount(2);
          expect(await axe(page, '[data-testid="sync-attention"]')).toEqual([]);
        });
      });
    });
  }
});
