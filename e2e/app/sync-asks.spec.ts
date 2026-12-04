import { SAMPLE_PROJECT_ID, SAMPLE_ROOT } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { t, ts } from '../helpers/i18n';
import { callsSince, ipcMark, mock, timers, waitForIpc } from '../helpers/ipc';
import { openSample, openScene, openSettings } from '../helpers/ui';

for (const lang of ['en', 'id'] as const) {
  for (const theme of ['dark', 'light'] as const) {
    test.describe(`Sync questions ${lang} ${theme}`, () => {
      test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang, theme }, sync: { account: 'trial' } } });

      test('holds one submission through a delayed outcome and Settings close', async ({ page }) => {
        await openSample(page);
        const u = await openScene(page, 'Platform at Dusk');
        await mock.syncPush(page, 'ask-missing-named');
        const pill = page.getByTestId('sync-state');
        const mark = await ipcMark(page);
        await expect(pill).toHaveText(ts(lang, 'sync.pill.ask'));
        await expect(pill).not.toHaveAccessibleName(/Perjalanan/);
        await pill.click();
        const sheet = page.getByTestId('sync-remote-missing-sheet');
        await expect(sheet).toContainText('Perjalanan');
        await expect(sheet.locator('dt')).toHaveText(ts(lang, 'sync.missing.file'));
        const upload = sheet.getByTestId('sync-choice-reupload');
        await expect(upload).toBeFocused();
        expect(await axe(page, '[data-testid="sync-remote-missing-sheet"]')).toEqual([]);
        await page.evaluate(() => window.__kalemMock!.sync.holdWorker('sync_answer'));
        await page.keyboard.press('Enter');
        const sent = await waitForIpc(page, 'sync_answer', { since: mark });
        expect(sent.args).toMatchObject({ id: { kind: 'remote_missing', key: '[redacted]' }, choice: 'reupload' });
        await page.keyboard.press('Enter');
        await expect(sheet.getByRole('status')).toHaveText(ts(lang, 'sync.ask.sending'));
        await timers.flush(page, 'sync.answerFeedback');
        await expect(sheet.getByRole('status')).toHaveText(ts(lang, 'sync.ask.stillSending'));
        await expect(upload).toBeFocused();
        expect(await callsSince(page, 'sync_answer', mark)).toHaveLength(1);
        await page.keyboard.press('Escape');
        await expect(page.getByTestId('sync-question-reopen')).toBeFocused();
        await page.getByTestId('settings-close').click();
        await u.editor.focus();
        await expect(u.editor).toBeFocused();
        await page.evaluate(() => window.__kalemMock!.sync.releaseWorker());
        await expect(page.getByTestId('sync-answer-announce')).toHaveText(ts(lang, 'sync.missing.uploaded'));
        await expect(u.editor).toBeFocused();
        await expect(sheet).toHaveCount(0);
        const logs = await page.evaluate(() => JSON.stringify(window.__kalemIpcLog));
        expect(logs).toContain('[redacted]');
        expect(logs).not.toContain('Perjalanan');
      });

      test('bulk buttons show count and scoped titles, and the missing question can return', async ({ page }) => {
        await openSample(page);
        const pill = page.getByTestId('sync-state');
        await mock.syncPush(page, 'ask-bulk');
        await pill.click();
        const bulk = page.getByTestId('sync-bulk-delete-sheet');
        await expect(bulk.getByRole('heading')).toHaveText(ts(lang, 'sync.bulk.items', { items: ts(lang, 'sync.bulk.scenes', { n: 6 }) }));
        await expect(bulk.getByTestId('sync-bulk-titles').getByRole('listitem')).toHaveCount(6);
        await mock.syncPush(page, 'ask-bulk', { bulkTitleLimit: 2 });
        await expect(bulk.getByTestId('sync-bulk-titles').getByRole('listitem')).toHaveCount(2);
        await expect(bulk).toContainText(ts(lang, 'sync.bulk.partial', { shown: 2, n: 6 }));
        const keep = bulk.getByTestId('sync-choice-keep_them');
        await expect(keep).toBeFocused();
        await expect(keep).toHaveAccessibleDescription(ts(lang, 'sync.bulk.keepBody'));
        expect(await axe(page, '[data-testid="sync-bulk-delete-sheet"]')).toEqual([]);
        await keep.click();
        await expect(page.getByTestId('sync-question-line')).toHaveText(ts(lang, 'sync.bulk.kept'));
        await mock.syncPush(page, 'ask-bulk-reopened-nameless');
        await expect(bulk.getByRole('heading')).toHaveText(ts(lang, 'sync.bulk.items', { items: ts(lang, 'sync.bulk.scenes', { n: 6 }) }));
        await expect(bulk.getByTestId('sync-bulk-titles')).toHaveCount(0);
        await bulk.getByTestId('sync-choice-delete_them').click();
        await expect(page.getByTestId('sync-question-line')).toHaveText(ts(lang, 'sync.bulk.deleted'));
        await mock.syncPush(page, 'ask-missing-nameless');
        const missing = page.getByTestId('sync-remote-missing-sheet');
        await expect(missing.getByRole('heading')).toHaveText(ts(lang, 'sync.missing.title'));
        await expect(missing.locator('dl')).toHaveCount(0);
        const dismiss = missing.getByTestId('sync-choice-dismiss');
        await expect(dismiss).toHaveAccessibleDescription(ts(lang, 'sync.missing.dismissBody'));
        await dismiss.click();
        await expect(page.getByTestId('sync-question-line')).toHaveText(ts(lang, 'sync.missing.dismissed'));
        await page.evaluate(() => window.__kalemMock!.sync.respawn(true));
        await expect(missing.getByRole('heading')).toHaveText(ts(lang, 'sync.missing.title'));
      });

      if (theme === 'dark') test('distinguishes enqueue failure and scopes the stale line to the replacement question', async ({ page, guard }) => {
        await openSample(page);
        await mock.syncPush(page, 'ask-missing-named');
        await page.getByTestId('sync-state').click();
        const missing = page.getByTestId('sync-remote-missing-sheet');
        const upload = missing.getByTestId('sync-choice-reupload');
        await expect(upload).toBeFocused();
        const mark = await ipcMark(page);
        guard.allow(/sync_answer rejected: .*"kind":"io"/);
        await page.evaluate(() => window.__kalemMock!.sync.failNext('sync_answer', 'io', 'test enqueue'));
        await upload.press('Enter');
        await expect(missing.getByRole('status')).toHaveText(ts(lang, 'sync.ask.sendFailed'));
        await expect(upload).toBeFocused();
        await page.evaluate(() => window.__kalemMock!.sync.holdWorker('sync_answer'));
        await upload.press('Enter');
        await waitForIpc(page, 'sync_answer', { since: mark, match: (entry) => (entry.args as { submission?: number })?.submission === 2 });
        await mock.syncPush(page, 'ask-bulk');
        const bulk = page.getByTestId('sync-bulk-delete-sheet');
        await expect(bulk.getByTestId('sync-choice-keep_them')).toBeFocused();
        await expect(missing).toHaveCount(0);
        await page.evaluate(() => window.__kalemMock!.sync.releaseWorker());
        await expect(bulk.getByRole('status')).toHaveText(ts(lang, 'sync.ask.stale'));
        await expect(bulk.getByTestId('sync-choice-keep_them')).toHaveAttribute('aria-disabled', 'false');
        await expect(bulk.getByTestId('sync-choice-keep_them')).toBeFocused();
        await mock.syncPush(page, 'ask-missing-nameless');
        await expect(upload).toBeFocused();
        await expect(missing.getByRole('status')).toBeEmpty();
      });

      test('wrong-book cancel is quiet and an enable refusal is retryable', async ({ page, guard }) => {
        await openSample(page);
        await mock.syncPush(page, 'ask-different-book');
        await page.getByTestId('sync-state').click();
        const sheet = page.getByTestId('sync-wrong-book-sheet');
        await expect(sheet.getByRole('heading')).toHaveText(ts(lang, 'sync.wrong.title'));
        expect(await axe(page, '[data-testid="sync-wrong-book-sheet"]')).toEqual([]);
        await expect(sheet.getByTestId('sync-book-cancel')).toBeFocused();
        const mark = await ipcMark(page);
        await page.keyboard.press('Escape');
        await expect(page.getByTestId('sync-question-reopen')).toBeFocused();
        await expect(sheet).toHaveCount(0);
        expect(await callsSince(page, 'sync_enable', mark)).toHaveLength(0);
        await page.getByTestId('sync-question-reopen').click();
        await expect(sheet).toHaveAccessibleDescription(`${ts(lang, 'sync.wrong.body')} ${ts(lang, 'sync.wrong.joinBody')}`);
        const confirm = sheet.getByTestId('sync-book-confirm');
        await expect(confirm).toHaveText(ts(lang, 'sync.wrong.join'));
        const failures = [
          [{ kind: 'failed', error: 'conflict' }, 'sync.books.enableConflict'],
          [{ kind: 'failed', error: 'invalid' }, 'sync.books.enableInvalid'],
          [{ kind: 'failed', error: 'busy' }, 'sync.books.paused'],
          [{ kind: 'failed', error: 'io' }, 'sync.books.enableIo'],
          [{ kind: 'failed', error: 'no_project' }, 'sync.books.enableIo'],
          [{ kind: 'elsewhere' }, 'sync.books.elsewhere'],
        ] as const;
        for (const [outcome, message] of failures) {
          await page.evaluate((next) => window.__kalemMock!.sync.enableOutcome(next), outcome);
          await confirm.click();
          await expect(sheet.getByRole('status')).toHaveText(ts(lang, message));
          await expect(confirm).toBeFocused();
        }
        guard.allow(/sync_enable rejected: .*"kind":"conflict"|project_open.*test reopen failure/);
        await page.evaluate(() => window.__kalemMock!.sync.failNext('sync_enable', 'conflict', 'test enable failure'));
        await confirm.click();
        await expect(sheet.getByRole('status')).toHaveText(ts(lang, 'sync.books.enableConflict'));
        const failed = await waitForIpc(page, 'sync_enable', {
          since: mark, allowError: true, match: (entry) => entry.error !== undefined,
        });
        expect(failed.error).toMatchObject({ kind: 'conflict' });
        await mock.failNext(page, 'project_open', 'io', 'test reopen failure');
        await confirm.click();
        await expect(sheet.getByRole('status')).toHaveText(ts(lang, 'sync.books.reopenFailed'));
        await expect(confirm).toHaveText(t(lang, 'clip.retry'));
        await expect(confirm).toBeFocused();
        await expect(sheet).not.toContainText(ts(lang, 'sync.wrong.off'));
        expect(await callsSince(page, 'sync_enable', mark)).toHaveLength(failures.length + 1);
        await confirm.click();
        await waitForIpc(page, 'project_open', { since: mark });
        await expect(page.getByTestId('sync-book-open')).toBeVisible();
        await expect(sheet).toHaveCount(0);
        expect(await callsSince(page, 'sync_enable', mark)).toHaveLength(failures.length + 1);
      });
    });
  }
}

for (const lang of ['en', 'id'] as const) {
  test.describe(`Reopened wrong book ${lang}`, () => {
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang }, sync: { account: 'trial' } } });

    test('offers recovery for both the binding mismatch and the sealed-ID refusal', async ({ page }) => {
      await openSample(page);
      const sheet = page.getByTestId('sync-wrong-book-sheet');
      const mark = await ipcMark(page);
      for (const fixture of ['ask-different-book-reopened', 'ask-different-book-sealed']) {
        await mock.syncPush(page, fixture);
        await page.getByTestId('sync-state').click();
        await expect(sheet).toContainText(ts(lang, 'sync.wrong.off'));
        await expect(sheet.getByTestId('sync-book-cancel')).toBeFocused();
        await page.keyboard.press('Escape');
        await expect(page.getByTestId('sync-question-reopen')).toBeFocused();
        await expect(sheet).toHaveCount(0);
        await page.getByTestId('settings-close').click();
      }
      expect(await callsSince(page, 'sync_answer', mark)).toHaveLength(0);
      expect(await callsSince(page, 'sync_enable', mark)).toHaveLength(0);
      await page.getByTestId('sync-state').click();
      await sheet.getByTestId('sync-book-confirm').click();
      await waitForIpc(page, 'project_open', { since: mark });
      await expect(page.getByTestId('sync-book-off')).toBeVisible();
      await expect(sheet).toHaveCount(0);
    });
  });
}

for (const lang of ['en', 'id'] as const) {
  test.describe(`Question priority ${lang}`, () => {
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang }, sync: { account: 'trial' } } });

    test('retires a pending answer on worker restart and gives 426 priority', async ({ page }) => {
      await openSample(page);
      await mock.syncPush(page, 'ask-missing-named');
      await page.getByTestId('sync-state').click();
      const sheet = page.getByTestId('sync-remote-missing-sheet');
      const upload = sheet.getByTestId('sync-choice-reupload');
      await expect(upload).toBeFocused();
      const mark = await ipcMark(page);
      await page.evaluate(() => window.__kalemMock!.sync.holdWorker('sync_answer'));
      await upload.press('Enter');
      const sent = await waitForIpc(page, 'sync_answer', { since: mark });
      await expect(sheet.getByRole('status')).toHaveText(ts(lang, 'sync.ask.sending'));
      await page.evaluate(() => window.__kalemMock!.sync.respawn(true));
      await expect(upload).toHaveAttribute('aria-disabled', 'false');
      await expect(upload).toBeFocused();
      await expect(sheet.getByRole('status')).toBeEmpty();
      await upload.press('Enter');
      await expect(page.getByTestId('sync-question-line')).toHaveText(ts(lang, 'sync.missing.uploaded'));
      const calls = await callsSince(page, 'sync_answer', mark);
      expect(calls).toHaveLength(2);
      expect(calls[1].args).not.toMatchObject({
        workerSession: (sent.args as { workerSession?: number }).workerSession,
      });

      await mock.syncPush(page, 'ask-bulk');
      const bulk = page.getByTestId('sync-bulk-delete-sheet');
      await expect(bulk.getByTestId('sync-choice-keep_them')).toBeFocused();
      await mock.syncPush(page, 'stop-426');
      await expect(page.getByTestId('sync-stop-update')).toContainText(ts(lang, 'sync.stop.updateScreen'));
      await expect(bulk).toHaveCount(0);
      await expect(page.getByTestId('sync-books').getByRole('heading', { level: 4 })).toBeFocused();
      expect(await callsSince(page, 'sync_answer', mark)).toHaveLength(2);
    });
  });
}

for (const lang of ['en', 'id'] as const) {
  test.describe(`Excluded binding ${lang}`, () => {
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang },
      sync: { account: 'trial', books: [{ title: 'Another book', here: SAMPLE_ROOT, on: true }] } } });

    test('does not offer to remove the excluded book from the open row', async ({ page }) => {
      await openSample(page);
      await openSettings(page, 'sync');
      const row = page.getByTestId('sync-book-open');
      const remove = row.getByTestId('sync-book-delete');
      await expect(remove).toBeVisible();
      await mock.syncPush(page, 'ask-different-book');
      const sheet = page.getByTestId('sync-wrong-book-sheet');
      await expect(sheet.getByRole('heading')).toHaveText(ts(lang, 'sync.wrong.title'));
      await page.keyboard.press('Escape');
      await expect(row.getByTestId('sync-question-reopen')).toBeFocused();
      await expect(remove).toHaveCount(0);
      await row.getByTestId('sync-book-off').click();
      const stop = page.getByTestId('sync-book-stop-sheet');
      await expect(stop).toBeVisible();
      await stop.getByTestId('sync-book-confirm').click();
      await waitForIpc(page, 'sync_disable');
    });
  });
}

for (const lang of ['en', 'id'] as const) {
  test.describe(`Ask context ${lang}`, () => {
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang }, sync: { account: 'trial' } } });

    test('keeps an in-place recovery sheet through a refused reopen', async ({ page, guard }) => {
      guard.allow(/project_open.*the folder stopped answering/);
      await openSample(page);
      await mock.syncPush(page, 'ask-different-book');
      await openSettings(page, 'sync');
      const sheet = page.getByTestId('sync-wrong-book-sheet');
      const confirm = sheet.getByTestId('sync-book-confirm');
      await page.evaluate(() => window.__kalemMock!.holdOpen());
      await confirm.click();
      await expect(sheet.getByRole('status')).toHaveText(ts(lang, 'sync.books.reopening'));
      await expect(confirm).toBeFocused();
      await expect(page.getByTestId('sync-book-open').getByTestId('sync-book-delete')).toHaveCount(0);
      await page.evaluate(() => window.__kalemMock!.releaseOpen(true));
      await expect(sheet.getByRole('status')).toHaveText(ts(lang, 'sync.books.reopenFailed'));
      await expect(confirm).toBeFocused();
      await expect(confirm).toHaveText(t(lang, 'clip.retry'));
      await expect(sheet).not.toContainText(ts(lang, 'sync.wrong.off'));
      await expect(sheet.getByRole('heading')).toHaveText(ts(lang, 'sync.books.heading'));
    });

    test('keeps Retry in the recovery sheet when a dirty scene cannot be backed up', async ({ page, guard }) => {
      guard.allow(/doc_write|recovery_save|injected|keeps retrying|terus mencoba/);
      await openSample(page);
      const u = await openScene(page, 'Platform at Dusk');
      await timers.hold(page, 'editor.autosave');
      await u.editor.click();
      await page.keyboard.type('Unsaved words.');
      await page.evaluate(() => {
        for (let i = 0; i < 50; i++) {
          window.__kalemMock!.failNext('doc_write', 'io');
          window.__kalemMock!.failNext('recovery_save', 'io');
        }
      });
      await mock.syncPush(page, 'ask-different-book');
      await openSettings(page, 'sync');
      const sheet = page.getByTestId('sync-wrong-book-sheet');
      const confirm = sheet.getByTestId('sync-book-confirm');
      const mark = await ipcMark(page);
      await confirm.click();
      await expect(sheet.getByRole('status')).toHaveText(t(lang, 'toast.closeRefused', { titles: '“Platform at Dusk”' }), { timeout: 15_000 });
      await expect(confirm).toHaveText(t(lang, 'clip.retry'));
      await expect(confirm).toBeFocused();
      expect(await callsSince(page, 'project_open', mark)).toHaveLength(0);
      await page.evaluate(() => { window.__kalemMock!.backend.failures = []; });
      await confirm.click();
      await waitForIpc(page, 'project_open', { since: mark });
      await expect(page.getByTestId('sync-book-off')).toBeVisible();
      await expect(sheet).toHaveCount(0);
      expect(await callsSince(page, 'sync_enable', mark)).toHaveLength(1);
      await expect.poll(async () => Object.values(await mock.disk(page)).some((bytes) => bytes.includes('Unsaved words.'))).toBe(true);
    });

    test('returns focus to Books when a set-aside question ends with Settings open', async ({ page }) => {
      await openSample(page);
      await mock.syncPush(page, 'ask-missing-named');
      await openSettings(page, 'sync');
      await page.evaluate(() => window.__kalemMock!.sync.holdWorker('sync_answer'));
      await page.getByTestId('sync-choice-reupload').click();
      await waitForIpc(page, 'sync_answer');
      await page.keyboard.press('Escape');
      const reopen = page.getByTestId('sync-question-reopen');
      await expect(reopen).toBeFocused();
      await page.evaluate(() => window.__kalemMock!.sync.releaseWorker());
      await expect(page.getByTestId('sync-question-line')).toHaveText(ts(lang, 'sync.missing.uploaded'));
      await expect(page.getByTestId('sync-books').getByRole('heading', { level: 4 })).toBeFocused();
      await expect(reopen).toHaveCount(0);
      await mock.syncPush(page, 'ask-bulk');
      await page.keyboard.press('Escape');
      await expect(reopen).toBeFocused();
      await expect(page.getByTestId('sync-question-line')).toBeEmpty();
    });

    test('keeps a set-aside engine question closed after an unrelated open fails', async ({ page, guard }) => {
      guard.allow(/project_open.*unrelated open/);
      await openSample(page);
      await mock.syncPush(page, 'ask-missing-named');
      await openSettings(page, 'sync');
      const sheet = page.getByTestId('sync-remote-missing-sheet');
      await expect(sheet).toBeVisible();
      await page.keyboard.press('Escape');
      const reopen = page.getByTestId('sync-question-reopen');
      await expect(reopen).toBeFocused();
      await mock.failNext(page, 'project_open', 'io', 'unrelated open');
      await page.evaluate((root) => window.__kalemMock!.app.project.open(root, { quiet: true }), SAMPLE_ROOT);
      await expect(reopen).toBeVisible();
      await expect(sheet).toHaveCount(0);
      await reopen.click();
      await expect(sheet.getByTestId('sync-choice-reupload')).toBeFocused();
      expect(await callsSince(page, 'sync_answer', 0)).toHaveLength(0);
    });

    test('retires an old answer and ignores its standing question after switching books', async ({ page }) => {
      await openSample(page);
      await page.evaluate(async (root) => {
        const { project } = window.__kalemMock!.app;
        await project.create('/home/writer/kalem-projects/Second', 'Second');
        await project.open(root);
      }, SAMPLE_ROOT);
      await mock.syncPush(page, 'ask-missing-named');
      await openSettings(page, 'sync');
      await page.evaluate(() => window.__kalemMock!.sync.holdWorker('sync_answer'));
      await page.getByTestId('sync-choice-reupload').click();
      await waitForIpc(page, 'sync_answer');
      await page.evaluate(async () => {
        const { app, sync } = window.__kalemMock!;
        sync.retainAskOnNextOpen();
        await app.project.open('/home/writer/kalem-projects/Second');
      });
      await expect(page.getByTestId('sync-book-open')).toContainText('Second');
      await expect(page.getByTestId('sync-remote-missing-sheet')).toHaveCount(0);
      await page.evaluate(() => window.__kalemMock!.sync.releaseWorker());
      await mock.syncPush(page, 'ask-bulk');
      await expect(page.getByTestId('sync-choice-keep_them')).toBeFocused();
      await expect(page.getByTestId('sync-bulk-delete-sheet').getByRole('status')).toBeEmpty();
      expect(await callsSince(page, 'sync_answer', 0)).toHaveLength(1);
    });
  });
}

for (const lang of ['en', 'id'] as const) {
  test.describe(`Wrong-book discovery ${lang}`, () => {
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang },
      sync: { account: 'trial', books: [
        { title: 'Excluded book', here: SAMPLE_ROOT, on: true },
        { title: 'Shared book', projectId: SAMPLE_PROJECT_ID, here: null, on: false },
      ] } } });

    test('Escape answers discovery once and Join recovers without enabling twice', async ({ page }) => {
      await openSample(page);
      await mock.syncPush(page, 'ask-different-book');
      await openSettings(page, 'sync');
      const wrong = page.getByTestId('sync-wrong-book-sheet');
      const discovery = page.getByTestId('sync-book-join-sheet');
      const mark = await ipcMark(page);
      await wrong.getByTestId('sync-book-confirm').click();
      await expect(discovery.getByRole('heading')).toHaveText(ts(lang, 'sync.books.joinTitle', { title: 'Shared book' }));
      await page.keyboard.press('Escape');
      await expect(wrong.getByTestId('sync-book-cancel')).toBeFocused();
      const cancel = await waitForIpc(page, 'sync_answer', { since: mark });
      expect(cancel.args).toMatchObject({ choice: 'cancel', question: expect.any(Number), submission: expect.any(Number) });
      await wrong.getByTestId('sync-book-confirm').click();
      await discovery.getByTestId('sync-book-confirm').click();
      await waitForIpc(page, 'project_open', { since: mark });
      await expect(page.getByTestId('sync-book-off')).toBeVisible();
      await expect(wrong).toHaveCount(0);
      const answers = await callsSince(page, 'sync_answer', mark);
      expect(answers.map(({ args }) => (args as { choice: string }).choice)).toEqual(['cancel', 'join']);
      expect(await callsSince(page, 'sync_enable', mark)).toHaveLength(2);
      const books = await page.evaluate(() => window.__kalemMock!.app.call('sync_books'));
      expect(books).toMatchObject({ books: expect.arrayContaining([expect.objectContaining({ title: 'Excluded book', here: null, on: false })]) });
    });
  });

  test.describe(`Wrong binding found at open ${lang}`, () => {
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang },
      sync: { account: 'trial', books: [{ title: 'Excluded book', here: SAMPLE_ROOT, on: true, projectId: 'other' }] } } });

    test('reopens directly into the new book after a plain recovery Join', async ({ page }) => {
      await openSample(page);
      await openSettings(page, 'sync');
      const sheet = page.getByTestId('sync-wrong-book-sheet');
      await expect(sheet).toContainText(ts(lang, 'sync.wrong.off'));
      const mark = await ipcMark(page);
      const before = await mock.disk(page);
      await sheet.getByTestId('sync-book-confirm').click();
      await waitForIpc(page, 'project_open', { since: mark });
      await expect(page.getByTestId('sync-book-off')).toBeVisible();
      await expect(sheet).toHaveCount(0);
      expect(await mock.disk(page)).toEqual(before);
      expect(await callsSince(page, 'sync_answer', mark)).toHaveLength(0);
    });
  });

  test.describe(`Failed download beside a paused book ${lang}`, () => {
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang },
      sync: { account: 'trial', books: [{ title: 'Downloadable', here: null, on: false }] } } });

    test('keeps the question aside and leaves the downloaded book retry inline', async ({ page, guard }) => {
      await openSample(page);
      await mock.syncPush(page, 'ask-different-book');
      await openSettings(page, 'sync');
      const sheet = page.getByTestId('sync-wrong-book-sheet');
      await expect(sheet).toBeVisible();
      await page.keyboard.press('Escape');
      const reopen = page.getByTestId('sync-question-reopen');
      await expect(reopen).toBeFocused();
      guard.allow(/project_open.*download open/);
      await mock.failNext(page, 'project_open', 'io', 'download open');
      await mock.dialog(page, '/home/writer/kalem-projects/Downloadable');
      await page.getByTestId('sync-book-row').filter({ hasText: 'Downloadable' }).getByTestId('sync-book-folder').click();
      await expect(page.getByTestId('sync-book-open-retry')).toBeVisible();
      await expect(sheet).toHaveCount(0);
      await reopen.click();
      await expect(sheet.getByTestId('sync-book-confirm')).toHaveText(ts(lang, 'sync.wrong.join'));
    });
  });
}
