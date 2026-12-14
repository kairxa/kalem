import { SAMPLE_PROJECT_ID, SAMPLE_ROOT, SAMPLE_TITLE } from '../../src/dev/mock-backend';
import { SYNC_STATUS } from '../../src/lib/ipc/types/events';
import type { SyncSnapshot } from '../../src/lib/ipc/types/SyncSnapshot';
import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { t, ts } from '../helpers/i18n';
import { callsSince, ipcMark, mock, timers, waitForIpc } from '../helpers/ipc';
import { createScene, frames, gotoWelcome, openSample, openScene, openSettings } from '../helpers/ui';

for (const lang of ['en', 'id'] as const) {
  for (const theme of ['dark', 'light'] as const) {
    test.describe(`Books ${lang} ${theme}`, () => {
      test.use({ mockConfig: {
        capabilities: { sync: true },
        settings: { locale: lang, theme },
        sync: { account: 'trial', syncRoot: 'dropbox', books: [{ title: 'Lanterns', here: null, on: false }] },
      } });

      test('warns before enabling, waits for the worker, and confirms stop', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-books');
        const row = section.getByTestId('sync-book-open');
        const mark = await ipcMark(page);
        const turnOn = row.getByTestId('sync-book-on');
        await expect(turnOn).toHaveText(ts(lang, 'sync.books.turnOn'));
        expect(await axe(page, '[data-testid="sync-books"]')).toEqual([]);
        await turnOn.click();
        const root = page.getByTestId('sync-book-root-sheet');
        await expect(root).toContainText(ts(lang, 'sync.books.rootWarning'));
        await expect(root.getByRole('heading')).toHaveText(ts(lang, 'sync.books.rootTitle', { tool: 'Dropbox' }));
        await expect(root).toHaveAccessibleDescription(ts(lang, 'sync.books.rootWarning'));
        await expect(root.getByTestId('sync-book-cancel')).toBeFocused();
        expect(await axe(page, '[data-testid="sync-book-root-sheet"]')).toEqual([]);
        expect(await callsSince(page, 'sync_enable', mark)).toHaveLength(0);
        await root.getByTestId('sync-book-confirm').click();
        const upload = page.getByTestId('sync-book-upload-sheet');
        await expect(upload.getByRole('heading')).toHaveText(ts(lang, 'sync.books.firstTitle'));
        await expect(upload).toHaveAccessibleDescription(ts(lang, 'sync.books.firstMany', { n: 5 }));
        await expect(upload).toContainText(ts(lang, 'sync.books.firstMany', { n: 5 }));
        expect(await axe(page, '[data-testid="sync-book-upload-sheet"]')).toEqual([]);
        const probe = await callsSince(page, 'sync_enable', mark);
        expect(await mock.syncNamedCalls(page, 'sync_enable')).toEqual([
          { root: SAMPLE_ROOT, request: expect.any(String), allowUpload: false },
        ]);

        await page.evaluate(() => window.__kalemMock!.sync.holdSync('sync_enable'));
        await upload.getByTestId('sync-book-confirm').click();
        await expect(section.getByTestId('sync-books-line')).toHaveText(ts(lang, 'sync.books.turningOn'));
        await expect(turnOn).toBeFocused();
        await turnOn.click({ force: true });
        await timers.flush(page, 'sync.booksCall');
        await expect(section.getByTestId('sync-books-line')).toHaveText(ts(lang, 'sync.books.turningOn'));
        await expect(turnOn).toHaveAttribute('aria-disabled', 'true');
        await turnOn.click({ force: true });
        await page.evaluate(() => window.__kalemMock!.sync.releaseSync());
        const turnOff = row.getByTestId('sync-book-off');
        await expect(turnOff).toHaveText(ts(lang, 'sync.books.turnOff'));
        await expect(turnOff).toHaveAttribute('aria-disabled', 'false');
        await expect(section.getByTestId('sync-books-line')).toHaveText('');
        await expect(row).toBeFocused();
        const started = await callsSince(page, 'sync_enable', mark);
        expect(started).toHaveLength(2);
        expect((await mock.syncNamedCalls(page, 'sync_enable'))[1]).toEqual({ root: SAMPLE_ROOT, request: expect.any(String), allowUpload: true });
        expect((started[1].args as { request: string }).request).not.toBe((probe[0].args as { request: string }).request);
        await turnOff.click();
        const stop = page.getByTestId('sync-book-stop-sheet');
        await expect(stop).toContainText(ts(lang, 'sync.books.stopBody'));
        await expect(stop).not.toContainText(ts(lang, 'sync.books.stopClosed'));
        expect(await axe(page, '[data-testid="sync-book-stop-sheet"]')).toEqual([]);
        expect(await callsSince(page, 'sync_disable', mark)).toHaveLength(0);
        await stop.getByTestId('sync-book-confirm').click();
        await expect(turnOn).toBeVisible();
        await expect(row.getByTestId('sync-book-state')).toHaveText(ts(lang, 'sync.books.off'));
        await expect(row).toBeFocused();
        await turnOn.click();
        await expect(root).toBeVisible();
        await root.getByTestId('sync-book-confirm').click();
        await expect(turnOff).toBeVisible();
        await expect(upload).toHaveCount(0);
        expect(await callsSince(page, 'sync_enable', mark)).toHaveLength(3);
      });

      test('unlocks Books when the first Stop reply comes from a respawned worker', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-books');
        await section.getByTestId('sync-book-on').click();
        await page.getByTestId('sync-book-root-sheet').getByTestId('sync-book-confirm').click();
        await page.getByTestId('sync-book-upload-sheet').getByTestId('sync-book-confirm').click();
        const off = section.getByTestId('sync-book-off');
        await expect(off).toHaveAttribute('aria-disabled', 'false');
        await page.evaluate(() => window.__kalemMock!.sync.respawn());
        await off.click();
        await page.getByTestId('sync-book-stop-sheet').getByTestId('sync-book-confirm').click();
        await expect(section.getByTestId('sync-book-on')).toHaveAttribute('aria-disabled', 'false');
        await expect(section.getByTestId('sync-books-line')).toHaveText('');
      });

      test('reports a worker stopping mid-job and releases the guard', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-books');
        await section.getByTestId('sync-book-on').click();
        await page.getByTestId('sync-book-root-sheet').getByTestId('sync-book-confirm').click();
        await expect(page.getByTestId('sync-book-upload-sheet')).toBeVisible();
        const mark = await ipcMark(page);
        await page.evaluate(() => window.__kalemMock!.sync.holdWorker('sync_enable'));
        await page.getByTestId('sync-book-upload-sheet').getByTestId('sync-book-confirm').click();
        await waitForIpc(page, 'sync_enable', { since: mark });
        await expect(section.getByTestId('sync-books-line')).toHaveText(ts(lang, 'sync.books.turningOn'));
        await page.evaluate(() => window.__kalemMock!.sync.stopWorker());
        await expect(page.getByTestId('sync-books-stopped-line')).toHaveText(ts(lang, 'sync.books.enableIo'));
        await page.evaluate(() => window.__kalemMock!.sync.respawn(true));
        await expect(section.getByTestId('sync-book-on')).toHaveAttribute('aria-disabled', 'false');
        await expect(section.getByTestId('sync-books-line')).toHaveText(ts(lang, 'sync.books.enableIo'));
      });

      test('reports enable failures and retries a refused reopen without re-enabling', async ({ page, guard }) => {
        guard.allow(/project_open rejected: .*injected io/);
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-books');
        const row = section.getByTestId('sync-book-open');
        const rootWarning = page.getByTestId('sync-book-root-sheet');
        const upload = page.getByTestId('sync-book-upload-sheet');
        const line = section.getByTestId('sync-books-line');
        const mark = await ipcMark(page);
        for (const [index, [error, key]] of [
          ['invalid', 'enableInvalid'], ['busy', 'paused'], ['io', 'enableIo'], ['conflict', 'enableConflict'],
        ].entries()) {
          await row.getByTestId('sync-book-on').click();
          await expect(rootWarning).toBeVisible();
          if (index === 0) {
            await rootWarning.getByTestId('sync-book-confirm').click();
            await expect(upload).toBeVisible();
          }
          await page.evaluate((kind) => window.__kalemMock!.sync.enableOutcome({ kind: 'failed', error: kind }),
            error as 'invalid' | 'busy' | 'io' | 'conflict');
          await (index === 0 ? upload : rootWarning).getByTestId('sync-book-confirm').click();
          await expect(line).toHaveText(ts(lang, `sync.books.${key}`));
        }
        await page.evaluate(() => window.__kalemMock!.sync.enableOutcome({ kind: 'elsewhere' }));
        await row.getByTestId('sync-book-on').click();
        await rootWarning.getByTestId('sync-book-confirm').click();
        await expect(line).toHaveText(ts(lang, 'sync.books.elsewhere'));
        await page.evaluate(() => window.__kalemMock!.sync.enableOutcome({ kind: 'reopen' }));
        await mock.failNext(page, 'project_open', 'io');
        await row.getByTestId('sync-book-on').click();
        await rootWarning.getByTestId('sync-book-confirm').click();
        await expect(line).toHaveText(ts(lang, 'sync.books.reopenFailed'));
        const retry = section.getByTestId('sync-book-open-retry');
        await expect(retry).toBeVisible();
        expect(await axe(page, '[data-testid="sync-books"]')).toEqual([]);
        await retry.click();
        await expect(row.getByTestId('sync-book-off')).toBeVisible();
        await expect(row).toBeFocused();
        expect(await callsSince(page, 'sync_enable', mark)).toHaveLength(7);
        await waitForIpc(page, 'project_open', { since: mark, allowError: true, match: (call) => !!call.error });
        expect(await callsSince(page, 'project_open', mark)).toHaveLength(1);
      });

      test('cancels root, upload and stop without consenting to upload', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const on = page.getByTestId('sync-book-on');
        const off = page.getByTestId('sync-book-off');
        const root = page.getByTestId('sync-book-root-sheet');
        const upload = page.getByTestId('sync-book-upload-sheet');
        const stop = page.getByTestId('sync-book-stop-sheet');
        const mark = await ipcMark(page);
        for (const key of ['click', 'Escape'] as const) {
          await on.click();
          await expect(root).toBeVisible();
          if (key === 'click') await root.getByTestId('sync-book-cancel').click();
          else await page.keyboard.press(key);
          await expect(root).toHaveCount(0);
          await expect(on).toBeFocused();
          await on.click();
          await root.getByTestId('sync-book-confirm').click();
          await expect(upload).toBeVisible();
          if (key === 'click') await upload.getByTestId('sync-book-cancel').click();
          else await page.keyboard.press(key);
          await expect(upload).toHaveCount(0);
          await expect(on).toBeFocused();
        }
        expect(await mock.syncNamedCalls(page, 'sync_enable')).toEqual([
          { root: SAMPLE_ROOT, request: expect.any(String), allowUpload: false },
          { root: SAMPLE_ROOT, request: expect.any(String), allowUpload: false },
        ]);
        await on.click();
        await root.getByTestId('sync-book-confirm').click();
        await upload.getByTestId('sync-book-confirm').click();
        for (const key of ['click', 'Escape'] as const) {
          await off.click();
          await expect(stop).toBeVisible();
          if (key === 'click') await stop.getByTestId('sync-book-cancel').click();
          else await page.keyboard.press(key);
          await expect(stop).toHaveCount(0);
          await expect(off).toBeFocused();
        }
        expect(await callsSince(page, 'sync_disable', mark)).toHaveLength(0);
      });

      test('reports a root refusal and a stop failure that arrives after Settings closes', async ({ page, guard }) => {
        guard.allow(/sync_root_check rejected/);
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-books');
        const line = section.getByTestId('sync-books-line');
        const on = section.getByTestId('sync-book-on');
        const mark = await ipcMark(page);
        await page.evaluate(() => window.__kalemMock!.sync.failNext('sync_root_check', 'io'));
        await on.click();
        await expect(line).toHaveText(ts(lang, 'sync.books.enableIo'));
        expect(await callsSince(page, 'sync_enable', mark)).toHaveLength(0);
        await on.click();
        await page.getByTestId('sync-book-root-sheet').getByTestId('sync-book-confirm').click();
        await page.getByTestId('sync-book-upload-sheet').getByTestId('sync-book-confirm').click();
        const off = section.getByTestId('sync-book-off');
        await off.click();
        await page.evaluate(() => {
          window.__kalemMock!.sync.disableFailure('io');
          window.__kalemMock!.sync.holdSync('sync_disable');
        });
        await page.getByTestId('sync-book-stop-sheet').getByTestId('sync-book-confirm').click();
        await expect(line).toHaveText(ts(lang, 'sync.books.turningOff'));
        await page.getByTestId('settings-close').click();
        await expect(section).toHaveCount(0);
        await openSettings(page, 'sync');
        await expect(line).toHaveText(ts(lang, 'sync.books.turningOff'));
        await page.getByTestId('settings-close').click();
        await expect(section).toHaveCount(0);
        await page.evaluate(() => window.__kalemMock!.sync.releaseSync());
        await waitForIpc(page, 'sync_disable', { since: mark });
        await openSettings(page, 'sync');
        await expect(line).toHaveText(ts(lang, 'sync.flow.io'));
        await expect(off).toHaveAttribute('aria-disabled', 'false');
      });

      test('uses the empty and single scene upload descriptions', async ({ page }) => {
        const u = await gotoWelcome(page);
        await mock.dialog(page, '/mock/books');
        await u.welcomeTitle.fill('New book');
        await u.welcomeCreate.click();
        await expect(u.tree).toBeVisible();
        const upload = page.getByTestId('sync-book-upload-sheet');
        for (const key of ['firstZero', 'firstOne'] as const) {
          await u.settingsOpen.click();
          await expect(u.settingsSheet).toBeVisible();
          const tab = page.getByTestId('settings-tab-sync');
          if ((await tab.getAttribute('aria-selected')) !== 'true') await tab.click();
          await page.getByTestId('sync-book-on').click();
          await page.getByTestId('sync-book-root-sheet').getByTestId('sync-book-confirm').click();
          await expect(upload).toHaveAccessibleDescription(ts(lang, `sync.books.${key}`));
          await upload.getByTestId('sync-book-cancel').click();
          await page.getByTestId('settings-close').click();
          if (key === 'firstZero') {
            await createScene(page, 'One scene');
          }
        }
      });

      test('reopens a book as soon as enable finishes with Settings closed', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-books');
        const mark = await ipcMark(page);
        await section.getByTestId('sync-book-on').click();
        await page.getByTestId('sync-book-root-sheet').getByTestId('sync-book-confirm').click();
        await expect(page.getByTestId('sync-book-upload-sheet')).toBeVisible();
        await page.evaluate(() => {
          window.__kalemMock!.sync.holdSync('sync_enable');
          window.__kalemMock!.sync.enableOutcome({ kind: 'reopen' });
        });
        await page.getByTestId('sync-book-upload-sheet').getByTestId('sync-book-confirm').click();
        await expect(section.getByTestId('sync-books-line')).toHaveText(ts(lang, 'sync.books.turningOn'));
        await page.getByTestId('settings-close').click();
        await expect(section).toHaveCount(0);
        await page.evaluate(() => window.__kalemMock!.sync.releaseSync());
        await waitForIpc(page, 'project_open', { since: mark });
        await openSettings(page, 'sync');
        await expect(section.getByTestId('sync-book-off')).toBeVisible();
        expect(await callsSince(page, 'project_open', mark)).toHaveLength(1);
      });

      test('tells the writer when reopening cannot secure a scene', async ({ page, guard }) => {
        guard.allow(/doc_write|recovery_save|injected|keeps retrying|terus mencoba/);
        const u = await openSample(page);
        await openScene(page, 'Platform at Dusk');
        await timers.hold(page, 'editor.autosave');
        await u.editor.click();
        await page.keyboard.type('Unsaved words.');
        await page.evaluate(() => {
          for (let i = 0; i < 50; i++) {
            window.__kalemMock!.failNext('doc_write', 'io');
            window.__kalemMock!.failNext('recovery_save', 'io');
          }
        });
        await openSettings(page, 'sync');
        const mark = await ipcMark(page);
        await page.getByTestId('sync-book-on').click();
        await page.getByTestId('sync-book-root-sheet').getByTestId('sync-book-confirm').click();
        await expect(page.getByTestId('sync-book-upload-sheet')).toBeVisible();
        await page.evaluate(() => window.__kalemMock!.sync.enableOutcome({ kind: 'reopen' }));
        await page.getByTestId('sync-book-upload-sheet').getByTestId('sync-book-confirm').click();
        await expect(page.getByTestId('sync-books-line')).toHaveText(t(lang, 'toast.closeRefused', { titles: '“Platform at Dusk”' }), { timeout: 15_000 });
        await expect(page.getByTestId('sync-book-open-retry')).toHaveAttribute('aria-disabled', 'false');
        expect(await callsSince(page, 'project_open', mark)).toHaveLength(0);
      });
    });

    test.describe(`Join ${lang} ${theme}`, () => {
      test.use({ mockConfig: {
        capabilities: { sync: true },
        settings: { locale: lang, theme },
        sync: { account: 'trial', books: [{ title: 'Lanterns', projectId: SAMPLE_PROJECT_ID, here: null, on: false }] },
      } });

      test('cancels a join quietly, then reopens on Join', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const row = page.getByTestId('sync-book-open');
        const sheet = page.getByTestId('sync-book-join-sheet');
        await row.getByTestId('sync-book-on').click();
        await expect(sheet.getByRole('heading')).toHaveText(ts(lang, 'sync.books.joinTitle', { title: 'Lanterns' }));
        await expect(page.getByTestId('sync-book-upload-sheet')).toHaveCount(0);
        expect(await mock.syncNamedCalls(page, 'sync_enable')).toEqual([
          { root: SAMPLE_ROOT, request: expect.any(String), allowUpload: false },
        ]);
        await expect(sheet).toHaveAccessibleDescription(`${ts(lang, 'sync.books.joinQuestion')} ${ts(lang, 'sync.books.joinBody')}`);
        await expect(page.getByTestId('sync-state')).toHaveText(ts(lang, 'sync.pill.ask'));
        await expect(page.getByTestId('sync-ask-announce')).toHaveText(ts(lang, 'sync.pill.ask'));
        await expect(page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.pill.ask') })).toBeVisible();
        expect(await axe(page, '[data-testid="sync-book-join-sheet"]')).toEqual([]);
        const mark = await ipcMark(page);
        await page.evaluate(() => window.__kalemMock!.sync.holdSync('sync_answer'));
        await page.keyboard.press('Escape');
        await expect(sheet.getByRole('status')).toBeEmpty();
        await timers.flush(page, 'sync.booksCall');
        await expect(sheet.getByRole('status')).toBeEmpty();
        await expect(page.getByTestId('sync-books-line')).toBeEmpty();
        await page.evaluate(() => window.__kalemMock!.sync.releaseSync());
        await expect(sheet).toHaveCount(0);
        expect((await callsSince(page, 'sync_answer', mark)).map((call) => call.args)).toEqual([
          { id: { kind: 'join_existing', handle: expect.any(String), question: expect.any(Number), worker_session: expect.any(Number) }, choice: 'cancel', question: expect.any(Number), submission: expect.any(Number), workerSession: expect.any(Number) },
        ]);
        await expect(row.getByTestId('sync-book-on')).toBeFocused();
        expect(await callsSince(page, 'project_open', mark)).toHaveLength(0);
        expect(await callsSince(page, 'sync_fetch_book', mark)).toHaveLength(0);
        await row.getByTestId('sync-book-on').click();
        await expect(sheet).toBeVisible();
        await sheet.getByTestId('sync-book-confirm').click();
        await waitForIpc(page, 'project_open', { since: mark });
        expect(await callsSince(page, 'project_open', mark)).toHaveLength(1);
      });

      test('cancels with the Join sheet button and restores focus', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const turnOn = page.getByTestId('sync-book-on');
        await turnOn.click();
        const sheet = page.getByTestId('sync-book-join-sheet');
        await expect(sheet).toBeVisible();
        const mark = await ipcMark(page);
        await page.evaluate(() => window.__kalemMock!.sync.holdSync('sync_answer'));
        await sheet.getByTestId('sync-book-cancel').click();
        await expect(sheet.getByRole('status')).toBeEmpty();
        await page.evaluate(() => window.__kalemMock!.sync.releaseSync());
        await expect(sheet).toHaveCount(0);
        await expect(turnOn).toBeFocused();
        await expect(page.getByTestId('sync-books-line')).toHaveText('');
        expect((await callsSince(page, 'sync_answer', mark)).map((call) => call.args)).toEqual([
          { id: { kind: 'join_existing', handle: expect.any(String), question: expect.any(Number), worker_session: expect.any(Number) }, choice: 'cancel', question: expect.any(Number), submission: expect.any(Number), workerSession: expect.any(Number) },
        ]);
      });

      test('keeps the other same-title vault downloadable after deleting the one on this device', async ({ page }) => {
        const u = await openSample(page);
        await page.evaluate((root) => {
          const sync = window.__kalemMock!.sync;
          sync.dropBook('Lanterns');
          sync.addBook({ title: 'Lanterns', here: null, on: false, unreadable: null, project_id: 'other' });
          sync.addBook({ title: 'Lanterns', here: root, on: false, unreadable: null, project_id: null });
        }, SAMPLE_ROOT);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-books');
        const open = section.getByTestId('sync-book-open');
        const other = section.getByTestId('sync-book-row').filter({ hasText: 'Lanterns' });
        await expect(other).toHaveCount(1);
        await open.getByTestId('sync-book-delete').click();
        const sheet = page.getByTestId('sync-book-delete-sheet');
        await expect(sheet).toContainText(ts(lang, 'sync.books.deleteHere'));
        await expect(sheet).not.toContainText(ts(lang, 'sync.books.deleteOnlyCopy'));
        await sheet.getByTestId('sync-password-field').fill('hujan-gerimis-pagi-42');
        await sheet.getByTestId('sync-password-action').click();
        await expect(section.getByTestId('sync-books-line')).toHaveText(ts(lang, 'sync.books.deletedHere'));
        await expect(other).toHaveCount(1);
        await expect(open.getByTestId('sync-book-delete')).toHaveCount(0);
        await expect(u.tree).toBeVisible();
        await other.getByTestId('sync-book-delete').click();
        await expect(sheet).toContainText(ts(lang, 'sync.books.deleteOnlyCopy'));
        await page.keyboard.press('Escape');
        await expect(other.getByTestId('sync-book-folder')).toBeVisible();
      });

      test('refuses a cancelled discovery handle after a new discovery', async ({ page }) => {
        const u = await openSample(page);
        const status = () => page.evaluate(() => window.__kalemMock!.app.call('sync_status') as Promise<SyncSnapshot>);
        await openSettings(page, 'sync');
        const turnOn = page.getByTestId('sync-book-on');
        const sheet = page.getByTestId('sync-book-join-sheet');
        const confirm = sheet.getByTestId('sync-book-confirm');
        await turnOn.click();
        await expect(confirm).toBeVisible();
        const first = (await status()).ask!;
        const mark = await ipcMark(page);
        await sheet.getByTestId('sync-book-cancel').click();
        const cancel = await waitForIpc(page, 'sync_answer', { since: mark });
        expect(cancel.args).toMatchObject({ id: first.id, choice: 'cancel' });
        await expect(turnOn).toBeFocused();
        await turnOn.click();
        await expect(confirm).toBeVisible();
        const current = await status();
        expect(current.ask!.id).not.toEqual(first.id);
        await page.evaluate(({ id, workerSession, question }) =>
          window.__kalemMock!.app.call('sync_answer', { id, workerSession, question, submission: 777, choice: 'join' }),
        { id: first.id, workerSession: current.worker_session, question: current.ask!.question });
        expect(await status()).toMatchObject({
          ask: current.ask, bound: false, answer_done: { submission: 777, result: 'refused_stale' },
        });
        await expect(confirm).toBeVisible();
        await confirm.click();
        await waitForIpc(page, 'project_open', { since: mark });
        await expect(u.tree).toBeVisible();
      });

      test('does not show a delayed discovery snapshot after Cancel', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const turnOn = page.getByTestId('sync-book-on');
        const sheet = page.getByTestId('sync-book-join-sheet');
        await turnOn.click();
        await expect(sheet).toBeVisible();
        const first = await page.evaluate(() => window.__kalemMock!.app.call('sync_status'));
        await sheet.getByTestId('sync-book-cancel').click();
        await expect(turnOn).toBeFocused();
        await page.evaluate(({ event, snapshot }) => window.__kalemMock!.emit(event, snapshot),
          { event: SYNC_STATUS, snapshot: first });
        await frames(page, 2);
        await expect(turnOn).toBeVisible();
        await expect(sheet).toHaveCount(0);
      });

      test('a second Turn on uses its own discovery after close and reopen', async ({ page }) => {
        const u = await openSample(page);
        await openSettings(page, 'sync');
        await page.evaluate(() => window.__kalemMock!.sync.holdWorker('sync_enable'));
        const mark = await ipcMark(page);
        await page.getByTestId('sync-book-on').click();
        await waitForIpc(page, 'sync_enable', { since: mark });
        await page.getByTestId('settings-close').click();
        await u.projectMenuOpen.click();
        await u.projectClose.click();
        await u.recent(SAMPLE_TITLE).click();
        await expect(u.tree).toBeVisible();
        await openSettings(page, 'sync');
        const turnOn = page.getByTestId('sync-book-on');
        const sheet = page.getByTestId('sync-book-join-sheet');
        await expect(turnOn).toHaveAttribute('aria-disabled', 'false');
        await expect(sheet).toHaveCount(0);
        await turnOn.click();
        await expect.poll(async () => (await callsSince(page, 'sync_enable', mark)).length).toBe(2);
        await page.evaluate(() => window.__kalemMock!.sync.releaseWorker());
        await expect(sheet.getByRole('heading')).toHaveText(ts(lang, 'sync.books.joinTitle', { title: 'Lanterns' }));
        await expect(page.getByTestId('sync-books-line')).toBeEmpty();
      });

      test('matches the unbound open copy by project ID among same-titled vaults', async ({ page }) => {
        const u = await openSample(page);
        await page.evaluate(({ title, id }) => {
          const sync = window.__kalemMock!.sync;
          sync.dropBook('Lanterns');
          sync.addBook({ title, here: null, on: false, unreadable: null, project_id: 'other-project' });
          sync.addBook({ title, here: null, on: false, unreadable: null, project_id: id });
        }, { title: SAMPLE_TITLE, id: SAMPLE_PROJECT_ID });
        const reopen = async () => {
          await page.getByTestId('settings-close').click();
          await u.projectMenuOpen.click();
        await u.projectClose.click();
          await u.recent(SAMPLE_TITLE).click();
          await expect(u.tree).toBeVisible();
          await openSettings(page, 'sync');
        };
        await openSettings(page, 'sync');
        await reopen();
        const section = page.getByTestId('sync-books');
        const open = section.getByTestId('sync-book-open');
        const other = section.getByTestId('sync-book-row');
        const sheet = page.getByTestId('sync-book-delete-sheet');
        await expect(other).toHaveCount(1);
        await expect(other).toContainText(SAMPLE_TITLE);
        await other.getByTestId('sync-book-delete').click();
        await expect(sheet).toContainText(ts(lang, 'sync.books.deleteOnlyCopy'));
        await page.keyboard.press('Escape');
        await open.getByTestId('sync-book-delete').click();
        await expect(sheet.getByTestId('sync-password-field')).toBeVisible();
        await expect(open.getByTestId('sync-book-on')).toBeVisible();
        await expect(open.getByTestId('sync-book-state')).toHaveCount(0);
        await expect(sheet).not.toContainText(ts(lang, 'sync.books.deleteOnlyCopy'));
        const mark = await ipcMark(page);
        await sheet.getByTestId('sync-password-field').fill('hujan-gerimis-pagi-42');
        await sheet.getByTestId('sync-password-action').click();
        await waitForIpc(page, 'sync_book_remove', { since: mark });
        await expect(other).toHaveCount(1);
        await expect(open.getByTestId('sync-book-on')).toBeVisible();
        await expect(open.getByTestId('sync-book-delete')).toHaveCount(0);
        await expect(other.getByTestId('sync-book-folder')).toBeVisible();
      });

      test('ignores a standing join after the project has closed and reopened', async ({ page }) => {
        const u = await openSample(page);
        await openSettings(page, 'sync');
        const sheet = page.getByTestId('sync-book-join-sheet');
        await page.evaluate(() => window.__kalemMock!.sync.holdSync('sync_enable'));
        await page.getByTestId('sync-book-on').click();
        const mark = await ipcMark(page);
        await page.getByTestId('settings-close').click();
        await page.evaluate(() => window.__kalemMock!.sync.releaseSync());
        await expect(page.getByTestId('sync-ask-announce')).toHaveText(ts(lang, 'sync.pill.ask'));
        await u.projectMenuOpen.click();
        await u.projectClose.click();
        await u.recent('Kapal Lentera').click();
        await expect(u.tree).toBeVisible();
        await expect(page.getByTestId('sync-ask-announce')).toHaveText('');
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-book-on')).toBeVisible();
        await expect(sheet).toHaveCount(0);
        expect(await callsSince(page, 'sync_answer', mark)).toHaveLength(0);
      });
    });

    test.describe(`Join a bound vault ${lang} ${theme}`, () => {
      test.use({ mockConfig: {
        capabilities: { sync: true },
        settings: { locale: lang, theme },
        sync: { account: 'trial', books: [
          { title: 'Lanterns', projectId: SAMPLE_PROJECT_ID, here: '/mock/books/local', on: true },
        ] },
      } });

      for (const [outcome, key] of [['elsewhere', 'elsewhere'], ['failed', 'enableIo']] as const) {
        test(`keeps the other folder listed when Join answers ${outcome}`, async ({ page }) => {
          await openSample(page);
          await openSettings(page, 'sync');
          const section = page.getByTestId('sync-books');
          const open = section.getByTestId('sync-book-open');
          const other = section.getByTestId('sync-book-row').filter({ hasText: 'Lanterns' });
          const sheet = page.getByTestId('sync-book-join-sheet');
          await expect(other.getByTestId('sync-book-stop')).toBeVisible();
          const mark = await ipcMark(page);
          if (outcome === 'failed') await page.evaluate(() => window.__kalemMock!.sync.joinFailure('io'));
          await open.getByTestId('sync-book-on').click();
          await sheet.getByTestId('sync-book-confirm').click();
          await expect(section.getByTestId('sync-books-line')).toHaveText(ts(lang, `sync.books.${key}`));
          await expect(other.getByTestId('sync-book-stop')).toHaveAttribute('aria-disabled', 'false');
          await expect(open.getByTestId('sync-book-delete')).toHaveCount(0);
          expect(await callsSince(page, 'project_open', mark)).toHaveLength(0);
          expect((await callsSince(page, 'sync_answer', mark)).map((call) => call.args)).toEqual([
          { id: { kind: 'join_existing', handle: expect.any(String), question: expect.any(Number), worker_session: expect.any(Number) }, choice: 'join', question: expect.any(Number), submission: expect.any(Number), workerSession: expect.any(Number) },
          ]);
        });
      }
    });
  }
}

for (const lang of ['en', 'id'] as const) {
  test.describe(`L4 online History ${lang}`, () => {
    test.use({ mockConfig: {
      capabilities: { sync: true },
      settings: { locale: lang },
      sync: { account: 'trial', book: 'synced' },
    } });

    test('defaults Off and requires consent to turn on or off', async ({ page }) => {
      await openSample(page);
      await openSettings(page, 'sync');
      const history = page.getByTestId('sync-online-history');
      const toggle = history.getByRole('switch', { name: ts(lang, 'sync.history.heading') });
      await expect(toggle).toHaveAttribute('aria-checked', 'false');
      await expect(history).toContainText(ts(lang, 'sync.history.localOnlyNote'));
      expect(await axe(page, '[data-testid="sync-books"]')).toEqual([]);

      const mark = await ipcMark(page);
      const consent = page.getByTestId('sync-history-on-sheet');
      await toggle.click();
      await expect(consent).toHaveAccessibleName(ts(lang, 'sync.history.enableTitle'));
      await expect(consent).toHaveAccessibleDescription(ts(lang, 'sync.history.enableBody'));
      await expect(consent).toContainText(ts(lang, 'sync.history.resumeNote'));
      await expect(consent.getByTestId('sync-book-cancel')).toBeFocused();
      expect(await axe(page, '[data-testid="sync-history-on-sheet"]')).toEqual([]);
      expect(await callsSince(page, 'sync_history_consent', mark)).toHaveLength(0);
      await consent.getByRole('button', { name: ts(lang, 'sync.history.enableAction') }).click();
      const enable = await waitForIpc(page, 'sync_history_consent', { since: mark });
      expect(enable.args).toMatchObject({ on: true, bindingNonce: expect.any(String) });
      await expect(consent).toBeHidden();
      await expect(toggle).toBeFocused();
      await expect(toggle).toHaveAttribute('aria-checked', 'true');
      expect(await axe(page, '[data-testid="sync-books"]')).toEqual([]);

      await toggle.click();
      const turnOff = page.getByTestId('sync-history-off-sheet');
      await expect(turnOff).toHaveAccessibleName(ts(lang, 'sync.history.disableTitle'));
      await expect(turnOff).toHaveAccessibleDescription(ts(lang, 'sync.history.disableBody'));
      await expect(turnOff.getByTestId('sync-book-cancel')).toBeFocused();
      expect(await axe(page, '[data-testid="sync-history-off-sheet"]')).toEqual([]);
      expect(await callsSince(page, 'sync_history_consent', mark)).toHaveLength(1);
      await turnOff.getByRole('button', { name: ts(lang, 'sync.history.disableAction') }).click();
      const disable = await waitForIpc(page, 'sync_history_consent', { since: mark, match: (entry) =>
        (entry.args as { on: boolean }).on === false,
      });
      expect(disable.args).toEqual({ ...enable.args as object, on: false });
      await expect(turnOff).toBeHidden();
      await expect(toggle).toBeFocused();
      await expect(toggle).toHaveAttribute('aria-checked', 'false');
    });

    test('offers Start History again from this device when online History is damaged', async ({ page }) => {
      await openSample(page);
      await openSettings(page, 'sync');
      await mock.syncPush(page, 'synced', { book: { history_wait: 'damaged', history_restart: true } });
      const pill = page.getByTestId('sync-state');
      await expect(pill).toContainText(ts(lang, 'sync.history.damagedPill'));
      await expect(pill).toHaveAttribute('data-tone', 'warn');
      const row = page.getByTestId('sync-row');
      const action = row.getByRole('button', { name: ts(lang, 'sync.history.restartAction') });
      const sheet = page.getByTestId('sync-history-restart-sheet');
      await expect(row).toHaveAttribute('data-kind', 'history_damaged');
      await expect(row).toContainText(ts(lang, 'sync.history.damaged'));
      await expect(action).toHaveAccessibleDescription(ts(lang, 'sync.history.damaged'));
      expect(await axe(page, '[data-testid="sync-attention"]')).toEqual([]);

      const mark = await ipcMark(page);
      await action.click();
      await expect(sheet).toHaveAccessibleName(ts(lang, 'sync.history.restartAction'));
      await expect(sheet).toHaveAccessibleDescription(ts(lang, 'sync.history.restartBody'));
      await expect(sheet.getByTestId('sync-book-cancel')).toBeFocused();
      expect(await axe(page, '[data-testid="sync-history-restart-sheet"]')).toEqual([]);
      await page.keyboard.press('Escape');
      await expect(action).toBeFocused();
      expect(await callsSince(page, 'sync_restart_history', mark)).toHaveLength(0);
      await action.click();
      await sheet.getByTestId('sync-book-confirm').click();
      const call = await waitForIpc(page, 'sync_restart_history', { since: mark });
      expect(call.args).toEqual({ bindingNonce: expect.any(String) });
      expect(await callsSince(page, 'sync_enable', mark)).toHaveLength(0);
      await expect(sheet).toBeHidden();
    });

    test('keeps loading copy across a long healthy Books scan without showing unreachable', async ({ page }) => {
      await openSample(page);
      await page.evaluate(() => window.__kalemMock!.sync.holdSync('sync_books'));
      await openSettings(page, 'sync');
      const section = page.getByTestId('sync-books');
      await expect(section.getByTestId('sync-books-list-line')).toHaveText(ts(lang, 'sync.generic.loading'));
      expect(await timers.pending(page, 'sync.booksCall')).toBe(0);
      await expect(section.getByTestId('sync-books-retry')).toHaveCount(0);
      await page.evaluate(() => window.__kalemMock!.sync.releaseSync());
      await expect(section.getByTestId('sync-books-list-line')).toHaveText('');
      await expect(section.getByTestId('sync-book-row').first()).toBeVisible();
    });
  });
}
