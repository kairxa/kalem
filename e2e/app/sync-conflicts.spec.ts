import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { t, ts } from '../helpers/i18n';
import { callsSince, ipcMark, mock, nodeIn, waitForIpc } from '../helpers/ipc';
import { openSample, openScene, openSettings, showView } from '../helpers/ui';
import { CONFLICT_ARRIVAL } from '../../src/lib/ipc/types/events';

for (const lang of ['en', 'id'] as const) {
  for (const theme of ['dark', 'light'] as const) {
    test.describe(`Folder conflicts ${lang} ${theme}`, () => {
      test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang, theme },
        sync: { account: 'trial', conflict: 'sync-folder-orders', conflictArrival: 'initial' } } });

      for (const choice of ['theirs', 'mine'] as const) test(`lists exact orders and applies ${choice}`, async ({ page }) => {
        const u = await openSample(page);
        await expect(u.conflictsBadge).toBeVisible();
        await expect(page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.conflict.clash', { title: 'Chapter 1: The Last Ferry' }) })).toBeVisible();
        await u.spineHistory.click();
        const filter = page.getByTestId('conflict-source-filter');
        await expect(filter).toHaveText(ts(lang, 'sync.conflict.all'));
        await expect(filter).toHaveAccessibleName(ts(lang, 'sync.conflict.filter'));
        await filter.click();
        await page.getByRole('option', { name: 'Kalem Sync' }).click();
        await u.conflictRow('kalem-sync').click();
        const compare = page.getByTestId('conflict-order-compare');
        const binderFolder = nodeIn(await mock.tree(page), 'Chapter 1: The Last Ferry');
        const before = binderFolder.children.map((node) => node.title);
        const after = [...before].reverse();
        expect(before).not.toEqual(after);
        const orders = compare.getByTestId('conflict-order-list');
        await expect(orders.first().locator('..').getByRole('heading')).toHaveText(t(lang, 'conflict.mine'));
        await expect(orders.last().locator('..').getByRole('heading')).toHaveText(t(lang, 'conflict.theirs', { source: 'Kalem Sync' }));
        await expect(orders.first().getByRole('listitem')).toHaveText(before);
        await expect(orders.last().getByRole('listitem')).toHaveText(after);
        await expect(orders.last().getByRole('listitem').first()).toHaveAccessibleName(ts(lang, 'sync.conflict.position', {
          title: after[0], position: 1, total: after.length,
        }));
        await expect(u.conflictView).toContainText(ts(lang, 'sync.conflict.order'));
        await expect(compare.locator('pre, textarea, input')).toHaveCount(0);
        await expect(page.getByTestId('conflict-summary')).toHaveCount(0);
        await expect(u.conflictMerge).toHaveCount(0);
        expect(await axe(page, '[data-testid="conflict-view"]')).toEqual([]);
        const mark = await ipcMark(page);
        const take = choice === 'theirs';
        const action = take ? u.conflictTakeTheirs : u.conflictKeepMine;
        await action.click();
        const confirm = page.getByTestId(take ? 'conflict-take-theirs-confirm' : 'conflict-keep-mine-confirm');
        await expect(confirm).toBeFocused();
        if (take) await expect(u.conflictView).toContainText(ts(lang, 'sync.conflict.metadata'));
        expect(await callsSince(page, 'conflict_choose', mark)).toHaveLength(0);
        await page.keyboard.press('Escape');
        await expect(action).toBeFocused();
        await action.click();
        await confirm.click();
        const chosen = await waitForIpc(page, 'conflict_choose', { since: mark });
        expect(chosen.args).toMatchObject({ resolution: { kind: choice } });
        await expect(u.historyTab('conflicts')).toBeFocused();
        await expect(page.getByTestId('conflict-empty')).toBeVisible();
        await expect(compare).toHaveCount(0);
        await expect(u.toasts.filter({ hasText: t(lang, take ? 'conflict.tookTheirs' : 'conflict.keptMine') })).toBeVisible();
        const applied = nodeIn(await mock.tree(page), take ? 'Saved folder' : 'Chapter 1: The Last Ferry');
        expect(applied.children.map((node) => node.title)).toEqual(take ? after : before);
        const disk = await mock.disk(page);
        expect(disk[`${applied.path}/_folder.yaml`].includes('# saved position')).toBe(take);
      });
    });

    test.describe(`Saved earlier version ${lang} ${theme}`, () => {
      test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang, theme },
        sync: { account: 'trial', conflict: 'sync-copy-history-fallback', conflictArrival: 'fresh' } } });

      test('announces a saved earlier copy and Compare selects it by identity', async ({ page }) => {
        const u = await openSample(page);
        const title = 'Platform at Dusk';
        const toast = page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.conflict.earlierSaved', { title }) });
        await expect(toast).toBeVisible();
        await mock.dropConflictOf(page, 'Cap Pos', 'dropbox');
        await u.spineHistory.click();
        const filter = page.getByTestId('conflict-source-filter');
        await filter.click();
        await page.getByRole('option', { name: 'Kalem Sync' }).click();
        await expect(u.conflictRow('kalem-sync')).toBeVisible();
        await expect(u.conflictRow('dropbox')).toHaveCount(0);
        await toast.getByRole('button', { name: t(lang, 'toast.conflictCompare') }).click();
        const heading = page.getByTestId('conflict-heading');
        await expect(heading).toHaveText(title);
        await expect(heading).toBeFocused();
        await expect(filter).toHaveText(ts(lang, 'sync.conflict.all'));
        await expect(u.conflictRow('dropbox')).toBeVisible();
        await expect(u.conflictView.getByRole('heading', { name: ts(lang, 'sync.conflict.earlierColumn') })).toBeVisible();
        await u.conflictKeepMine.click();
        await expect(u.conflictView).toContainText(ts(lang, 'sync.conflict.keepSyncedAsk'));
        await page.getByTestId('conflict-keep-mine-confirm').click();
        await expect(page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.conflict.keptSynced') })).toBeVisible();
        await expect(u.conflictRow('dropbox')).toBeFocused();
        await expect(u.conflictRow('kalem-sync')).toHaveCount(0);
      });
    });
  }

  test.describe(`Unread conflict ${lang}`, () => {
    test.use({ mockConfig: { capabilities: { sync: true }, reopenAtStart: true, settings: { locale: lang },
      sync: { account: 'trial', conflict: 'sync-copy-history-fallback', conflictArrival: 'initial' } } });

    test('rehydrates a missed notice through idle, switching books and restart', async ({ page }) => {
      await page.clock.install();
      const u = await openSample(page);
      const title = 'Platform at Dusk';
      const toast = u.toasts.filter({ hasText: ts(lang, 'sync.conflict.earlierSaved', { title }) });
      await expect(toast).toBeVisible();
      await page.evaluate(() => {
        Object.defineProperty(document, 'hidden', { value: true, configurable: true });
        window.dispatchEvent(new Event('blur'));
      });
      await page.clock.fastForward(8_000);
      await expect(toast).toBeVisible();
      await page.evaluate(() => {
        Object.defineProperty(document, 'hidden', { value: false, configurable: true });
        window.dispatchEvent(new Event('focus'));
      });
      await page.clock.fastForward(8_000);
      await expect(toast).toBeVisible();

      await u.projectMenuOpen.click();
      await u.projectClose.click();
      await u.welcomeTitle.fill('Other Book');
      await mock.dialog(page, '/mock/books');
      await u.welcomeCreate.click();
      await expect(u.tree).toBeVisible();
      await expect(toast).toHaveCount(0);
      await u.projectMenuOpen.click();
      await u.projectClose.click();
      await u.recent('Kapal Lentera · The Lantern Ferry').click();
      await expect(toast).toBeVisible();
      await page.reload();
      await expect(toast).toBeVisible();

      const mark = await ipcMark(page);
      await toast.getByTestId('toast-dismiss').click();
      await waitForIpc(page, 'conflict_acknowledge', { since: mark });
      await expect(toast).toHaveCount(0);
      await page.reload();
      await expect(u.conflictsBadge).toHaveText('1');
      await expect(toast).toHaveCount(0);
      await u.spineHistory.click();
      await expect(u.conflictRow('kalem-sync')).toBeVisible();
    });

    test('Compare acknowledges only the copy it opens', async ({ page }) => {
      const u = await openSample(page);
      const title = 'Platform at Dusk';
      const toast = u.toasts.filter({ hasText: ts(lang, 'sync.conflict.earlierSaved', { title }) });
      await mock.dropConflictOf(page, 'Cap Pos', 'dropbox');
      const other = u.toasts.filter({ hasText: ts(lang, 'sync.conflict.saved', { title: 'Cap Pos' }) });
      const mark = await ipcMark(page);
      await toast.getByTestId('toast-action').click();
      await expect(page.getByTestId('conflict-heading')).toHaveText(title);
      await waitForIpc(page, 'conflict_acknowledge', { since: mark });
      await expect(toast).toHaveCount(0);
      await expect(other).toBeVisible();
      await expect(u.conflictRow('kalem-sync')).toBeVisible();
    });
  });

  test.describe(`Internal copies ${lang}`, () => {
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang },
      sync: { account: 'trial', conflict: 'sync-conflict-internal', conflictArrival: 'fresh' } } });

    test('keeps the badge and row without announcing the internal file', async ({ page }) => {
      const u = await openSample(page);
      await expect(u.conflictsBadge).toHaveText('1');
      await showView(page, 'history');
      await u.historyTab('conflicts').click();
      await expect(u.conflictRow('kalem-sync')).toBeVisible();
      await expect(page.getByTestId('toast-action')).toHaveCount(0);
      await mock.dropConflictOf(page, 'Platform at Dusk', 'syncthing');
      await expect(page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.conflict.saved', { title: 'Platform at Dusk' }) })).toBeVisible();
    });
  });
}

for (const lang of ['en', 'id'] as const) {
  test.describe(`Guarded conflict decisions ${lang}`, () => {
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang },
      sync: { account: 'trial', conflict: 'sync-clash-visible', conflictArrival: 'fresh' } } });

    test('defers Compare during Settings and reports a vanished copy', async ({ page }) => {
      const u = await openSample(page);
      const toast = page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.conflict.clash', { title: 'Platform at Dusk' }) });
      await expect(toast).toBeVisible();
      await openSettings(page);
      await toast.getByTestId('toast-action').evaluate((button: HTMLButtonElement) => button.click());
      await expect(u.settingsSheet).toBeVisible();
      await expect(page.getByTestId('conflict-view')).toHaveCount(0);
      await page.evaluate(async () => {
        const { app } = window.__kalemMock!;
        const instance = app.project.openContext!.instance;
        const list = await app.ipc.conflictsOpen(instance);
        const id = list.conflicts[0].id;
        const comparison = await app.ipc.conflictCompare(instance, id, 'word');
        await app.ipc.conflictChoose(instance, id, comparison.revision, { kind: 'mine' });
      });
      await u.settingsSheet.getByTestId('settings-close').click();
      await expect(page.getByTestId('conflict-feedback')).toHaveText(ts(lang, 'sync.conflict.gone'));
      await expect(u.historyTab('conflicts')).toBeFocused();
      await expect(page.getByTestId('conflict-empty')).toBeVisible();
      await expect(u.conflictView).toHaveCount(0);
    });

    test('rejects an older comparison and keeps a merge draft on failure', async ({ page }) => {
      const u = await openSample(page);
      await u.spineHistory.click();
      await u.conflictRow('kalem-sync').click();
      await expect(u.conflictTakeTheirs).toBeVisible();
      const scene = (await mock.findId(page, 'Platform at Dusk'))!;
      await mock.externalEdit(page, scene, 'Edited after compare.');
      await u.conflictTakeTheirs.click();
      await page.getByTestId('conflict-take-theirs-confirm').click();
      await expect(page.getByTestId('conflict-feedback')).toHaveText(ts(lang, 'sync.conflict.stale'));
      await expect(u.conflictRow('kalem-sync')).toHaveAttribute('aria-current', 'true');
      await expect(u.conflictView).toContainText('Edited after compare.');
      await u.conflictMerge.click();
      await expect(u.conflictMergeText).toBeFocused();
      const draft = 'A manual draft still here.';
      await u.conflictMergeText.fill(draft);
      await mock.failNextWrite(page, 1);
      await u.conflictMergeSave.click();
      await expect(page.getByTestId('conflict-merge-error')).toHaveText(ts(lang, 'sync.conflict.failed'));
      await expect(u.conflictMergeText).toHaveValue(draft);
      await expect(u.conflictMergeSave).toBeFocused();
    });

    test('can explicitly take the saved copy after a different replacement was prepared', async ({ page }) => {
      const u = await openSample(page);
      await u.spineHistory.click();
      await u.conflictRow('kalem-sync').click();
      await u.conflictMerge.click();
      await u.conflictMergeText.fill('Prepared merge, never applied.');
      await mock.failNextWrite(page, 1);
      await u.conflictMergeSave.click();
      await expect(u.conflictMergeText).toHaveValue('Prepared merge, never applied.');
      await expect(page.getByTestId('conflict-merge-error')).toHaveText(ts(lang, 'sync.conflict.failed'));
      await u.conflictView.getByRole('button', { name: t(lang, 'conflict.mergeCancel'), exact: true }).click();
      const mark = await ipcMark(page);
      await u.conflictTakeTheirs.click();
      await expect(page.getByTestId('conflict-prepared-before-choice')).toHaveText(ts(lang, 'sync.conflict.prepared', { choice: t(lang, 'conflict.merge') }));
      expect(await callsSince(page, 'conflict_choose', mark)).toHaveLength(0);
      await page.getByTestId('conflict-take-theirs-confirm').click();
      expect((await waitForIpc(page, 'conflict_choose', { since: mark })).args).toMatchObject({ resolution: { kind: 'theirs' } });
      await expect(u.toasts.filter({ hasText: t(lang, 'conflict.tookTheirs') })).toBeVisible();
      const applied = nodeIn(await mock.tree(page), 'Platform at Dusk');
      expect((await mock.disk(page))[applied.path]).toContain('Saved version.');
    });

    test('Finish it sends the exact prepared merge and focuses the tab', async ({ page }) => {
      const u = await openSample(page);
      await u.spineHistory.click();
      await u.conflictRow('kalem-sync').click();
      await u.conflictMerge.click();
      const prepared = 'Prepared merge text.';
      await u.conflictMergeText.fill(prepared);
      await mock.failNextWrite(page, 1);
      await u.conflictMergeSave.click();
      await expect(page.getByTestId('conflict-merge-error')).toHaveText(ts(lang, 'sync.conflict.failed'));
      await u.conflictMergeText.fill('A different unsaved draft.');
      await expect(u.conflictMergeText).toHaveValue('A different unsaved draft.');
      await expect(page.getByTestId('conflict-discard-prepared')).toHaveCount(0);
      await expect(page.getByTestId('conflict-finish-prepared')).toHaveCount(0);
      await u.conflictView.getByRole('button', { name: t(lang, 'conflict.mergeCancel'), exact: true }).click();
      await expect(page.getByTestId('conflict-prepared')).toHaveText(
        ts(lang, 'sync.conflict.prepared', { choice: t(lang, 'conflict.merge') }),
      );
      const finish = page.getByTestId('conflict-finish-prepared');
      await expect(finish).toHaveText(ts(lang, 'sync.conflict.finishPrepared'));
      const mark = await ipcMark(page);
      await finish.click();
      const sent = await waitForIpc(page, 'conflict_choose', { since: mark });
      expect(sent.args).toMatchObject({ preparedOnly: true, resolution: { kind: 'merged', text: prepared } });
      await expect(u.historyTab('conflicts')).toBeFocused();
      const applied = nodeIn(await mock.tree(page), 'Platform at Dusk');
      expect((await mock.disk(page))[applied.path]).toContain(prepared);
    });

    test('a stale Finish leaves only Discard for the prepared plan', async ({ page }) => {
      const u = await openSample(page);
      await u.spineHistory.click();
      const row = u.conflictRow('kalem-sync');
      await row.click();
      await mock.failNextWrite(page, 1);
      await u.conflictTakeTheirs.click();
      await page.getByTestId('conflict-take-theirs-confirm').click();
      await expect(page.getByTestId('conflict-feedback')).toHaveText(ts(lang, 'sync.conflict.failed'));
      await page.keyboard.press('Escape');
      const finish = page.getByTestId('conflict-finish-prepared');
      await expect(finish).toBeVisible();
      const scene = nodeIn(await mock.tree(page), 'Platform at Dusk');
      await mock.externalEdit(page, scene.id, 'New local words after preparation.');
      await finish.click();

      const discard = page.getByTestId('conflict-discard-prepared');
      await expect(discard).toBeFocused();
      await expect(page.getByTestId('conflict-prepared')).toHaveText(ts(lang, 'sync.conflict.stale'));
      await expect(finish).toHaveCount(0);
      await row.click();
      await expect(discard).toBeVisible();
      await expect(finish).toHaveCount(0);
      expect((await mock.disk(page))[scene.path]).toContain('New local words after preparation.');
    });

    test('shows cleanup separately after applying replacement', async ({ page }) => {
      const u = await openSample(page);
      await u.spineHistory.click();
      await u.conflictRow('kalem-sync').click();
      await expect(u.conflictTakeTheirs).toBeVisible();
      await mock.failNextWrite(page, 2);
      await u.conflictTakeTheirs.click();
      await page.getByTestId('conflict-take-theirs-confirm').click();
      const retry = page.getByTestId('conflict-cleanup-retry');
      await expect(retry).toBeFocused();
      await expect(page.getByTestId('conflict-feedback')).toHaveText(ts(lang, 'sync.conflict.cleanup'));
      await expect(u.conflictRow('kalem-sync')).toBeVisible();
      const applied = await mock.disk(page);
      expect(Object.entries(applied).some(([path, bytes]) => path.startsWith('manuscript/') && bytes.includes('Saved version.'))).toBe(true);
      await retry.click();
      await expect(page.getByTestId('conflict-empty')).toBeVisible();
      await expect(retry).toHaveCount(0);
    });
  });
}

for (const lang of ['en', 'id'] as const) {
  test.describe(`Unreadable order ${lang}`, () => {
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang },
      sync: { account: 'trial', conflict: 'sync-folder-bad-order' } } });

    test('keeps the unreadable saved order in recovery', async ({ page }) => {
      const u = await openSample(page);
      await u.spineHistory.click();
      await u.conflictRow('kalem-sync').click();
      await expect(u.conflictView).toContainText(ts(lang, 'sync.conflict.invalidOrder'));
      const recover = u.conflictKeepMine;
      await expect(recover).toHaveText(ts(lang, 'sync.conflict.recover'));
      await expect(u.conflictTakeTheirs).toHaveCount(0);
      await expect(u.conflictMerge).toHaveCount(0);
      const before = await mock.disk(page);
      const saved = Object.entries(before).find(([path]) =>
        path.startsWith('.kalem/conflicts/') && !path.endsWith('.json'))![1];
      await recover.click();
      await expect(u.conflictView).toContainText(ts(lang, 'sync.conflict.recoverAsk'));
      await page.getByTestId('conflict-keep-mine-confirm').click();
      await expect(page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.conflict.recovered') })).toBeVisible();
      await expect(page.getByTestId('conflict-empty')).toBeVisible();
      const after = await mock.disk(page);
      expect(Object.entries(after).some(([path, bytes]) => path.startsWith('.kalem/recovery/') && bytes === saved)).toBe(true);
      expect(Object.entries(after).filter(([path]) => path.startsWith('manuscript/')))
        .toEqual(Object.entries(before).filter(([path]) => path.startsWith('manuscript/')));
    });
  });
}

for (const lang of ['en', 'id'] as const) {
  test.describe(`Conflict choices and refusals ${lang}`, () => {
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang },
      sync: { account: 'trial', conflict: 'sync-folder-orders' } } });

    test('a prepared replacement can be explicitly replaced by Keep mine', async ({ page }) => {
      const u = await openSample(page);
      await u.spineHistory.click();
      await u.conflictRow('kalem-sync').click();
      const folder = nodeIn(await mock.tree(page), 'Chapter 1: The Last Ferry');
      const path = `${folder.path}/_folder.yaml`;
      const before = (await mock.disk(page))[path];
      await mock.failNextWrite(page, 1);
      await u.conflictTakeTheirs.click();
      await page.getByTestId('conflict-take-theirs-confirm').click();
      await expect(page.getByTestId('conflict-feedback')).toHaveText(ts(lang, 'sync.conflict.failed'));
      await page.keyboard.press('Escape');
      await expect(page.getByTestId('conflict-prepared')).toContainText(t(lang, 'conflict.takeTheirs'));
      const mark = await ipcMark(page);
      await u.conflictKeepMine.click();
      await expect(page.getByTestId('conflict-prepared-before-choice')).toContainText(t(lang, 'conflict.takeTheirs'));
      expect(await callsSince(page, 'conflict_choose', mark)).toHaveLength(0);
      await page.getByTestId('conflict-keep-mine-confirm').click();
      expect((await waitForIpc(page, 'conflict_choose', { since: mark })).args).toMatchObject({ resolution: { kind: 'mine' } });
      await expect(u.toasts.filter({ hasText: t(lang, 'conflict.keptMine') })).toBeVisible();
      expect((await mock.disk(page))[path]).toBe(before);
    });

    test('Discard returns focus to the choices and leaves both copies available', async ({ page }) => {
      const u = await openSample(page);
      await u.spineHistory.click();
      await u.conflictRow('kalem-sync').click();
      const folder = nodeIn(await mock.tree(page), 'Chapter 1: The Last Ferry');
      const path = `${folder.path}/_folder.yaml`;
      const before = (await mock.disk(page))[path];
      await mock.failNextWrite(page, 1);
      await u.conflictTakeTheirs.click();
      await page.getByTestId('conflict-take-theirs-confirm').click();
      await expect(page.getByTestId('conflict-feedback')).toHaveText(ts(lang, 'sync.conflict.failed'));
      await page.keyboard.press('Escape');
      await u.conflictKeepMine.click();
      await expect(page.getByTestId('conflict-prepared-before-choice')).toHaveText(
        ts(lang, 'sync.conflict.prepared', { choice: t(lang, 'conflict.takeTheirs') }),
      );
      const discard = page.getByTestId('conflict-discard-prepared');
      await expect(discard).toHaveText(ts(lang, 'sync.conflict.discardPrepared'));
      const mark = await ipcMark(page);
      await discard.click();
      const sent = await waitForIpc(page, 'conflict_discard', { since: mark });
      expect(sent.args).toMatchObject({ resolution: { kind: 'theirs' } });
      await expect(u.conflictKeepMine).toBeFocused();
      await expect(u.conflictTakeTheirs).toBeVisible();
      await expect(page.getByTestId('conflict-prepared')).toHaveCount(0);
      await expect(page.getByTestId('conflict-prepared-before-choice')).toHaveCount(0);
      expect(await callsSince(page, 'conflict_choose', mark)).toHaveLength(0);
      expect((await mock.disk(page))[path]).toBe(before);
      const row = u.conflictRow('kalem-sync');
      const id = (await row.getAttribute('data-conflict-id'))!;
      await row.click();
      await expect(u.conflictKeepMine).toBeVisible();
      await expect(page.getByTestId('conflict-prepared')).toHaveCount(0);
      const later = await page.evaluate(async (id) => {
        const { ipc, project } = window.__kalemMock!.app;
        const instance = project.openContext!.instance;
        const comparison = await ipc.conflictCompare(instance, id, 'word');
        return ipc.conflictChoose(instance, id, comparison.revision, { kind: 'theirs' }, true);
      }, id);
      expect(later).toMatchObject({ kind: 'refused', reason: 'stale' });

    });

    test('Discard keeps focus when the call fails or the row disappears', async ({ page, guard }) => {
      const u = await openSample(page);
      await u.spineHistory.click();
      const row = u.conflictRow('kalem-sync');
      await row.click();
      await mock.failNextWrite(page, 1);
      await u.conflictTakeTheirs.click();
      await page.getByTestId('conflict-take-theirs-confirm').click();
      await expect(page.getByTestId('conflict-feedback')).toHaveText(ts(lang, 'sync.conflict.failed'));
      await page.keyboard.press('Escape');
      const discard = page.getByTestId('conflict-discard-prepared');
      await expect(discard).toBeVisible();
      guard.allow(/conflict_discard rejected:.*(?:test Discard failure|no such conflict:)/);
      await mock.failNext(page, 'conflict_discard', 'io', 'test Discard failure');
      await discard.click();
      await expect(page.getByTestId('conflict-heading')).toBeFocused();
      await expect(discard).toBeVisible();

      const id = (await row.getAttribute('data-conflict-id'))!;
      const before = await page.evaluate(async () => {
        const { app } = window.__kalemMock!;
        return app.ipc.conflictsOpen(app.project.openContext!.instance);
      });
      await mock.latency(page, 400);
      const mark = await ipcMark(page);
      await discard.click();
      await expect(u.historyTab('conflicts')).toBeFocused();
      await page.evaluate((id) => {
        window.__kalemMock!.backend.open!.conflicts.delete(`.kalem/conflicts/${id}`);
      }, id);
      await mock.emit(page, CONFLICT_ARRIVAL, {
        list: { ...before, sequence: before.sequence + 1, conflicts: [] },
        fresh: [],
      });
      await expect(page.getByTestId('conflict-empty')).toBeVisible();
      const failed = await waitForIpc(page, 'conflict_discard', { since: mark, allowError: true });
      expect(failed.error).toMatchObject({ kind: 'not_found' });
      await expect(u.historyTab('conflicts')).toBeFocused();
    });

    test('an unsafe refusal dismisses the confirmation and keeps recovery focused', async ({ page }) => {
      const u = await openSample(page);
      await u.spineHistory.click();
      await u.conflictRow('kalem-sync').click();
      await u.conflictTakeTheirs.click();
      await page.keyboard.press('Escape');
      await expect(u.conflictTakeTheirs).toBeFocused();
      await u.conflictTakeTheirs.click();
      const confirm = page.getByTestId('conflict-take-theirs-confirm');
      await expect(confirm).toBeFocused();
      await page.evaluate(() => window.__kalemMock!.backend.makeConflictTargetUnsafe());
      await confirm.click();
      await expect(page.getByTestId('conflict-feedback')).toHaveText(ts(lang, 'sync.conflict.unsafe'));
      await expect(u.conflictKeepMine).toHaveText(ts(lang, 'sync.conflict.recover'));
      await expect(u.conflictKeepMine).toBeFocused();
      await expect(confirm).toHaveCount(0);
    });

    test('a missing folder file deferred by first sync offers recovery with the first-sync line', async ({ page }) => {
      const u = await openSample(page);
      const folder = nodeIn(await mock.tree(page), 'Chapter 1: The Last Ferry');
      await page.evaluate((path) => window.__kalemMock!.backend.holdMissingFolderFile(path), `${folder.path}/_folder.yaml`);
      await u.spineHistory.click();
      const mark = await ipcMark(page);
      await u.conflictRow('kalem-sync').click();
      const read = await waitForIpc(page, 'conflict_compare', { since: mark });
      expect(read.result).toMatchObject({ saved_refusal: 'deferred', folder: { current: { kind: 'missing' } } });
      await expect(u.conflictView).toContainText(ts(lang, 'sync.conflict.firstPending'));
      await expect(u.conflictKeepMine).toHaveText(ts(lang, 'sync.conflict.recover'));
      await expect(u.conflictTakeTheirs).toHaveCount(0);
    });

    test('reports a read error before any choice is made', async ({ page, guard }) => {
      const u = await openSample(page);
      await u.spineHistory.click();
      guard.allow(/conflict_compare.*test compare read/);
      await mock.failNext(page, 'conflict_compare', 'io', 'test compare read');
      await u.conflictRow('kalem-sync').click();
      await expect(page.getByTestId('conflict-feedback')).toHaveText(t(lang, 'theme.problem.unreadable'));
      await expect(u.conflictView).toHaveCount(0);
    });
  });

  test.describe(`M3 with Sync enabled ${lang}`, () => {
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang }, sync: { account: 'trial' } } });

    test('invalid YAML keeps the merge draft and shows the M3 guidance', async ({ page }) => {
      const u = await openSample(page);
      await mock.dropConflict(page, 'kalem.sync-conflict-20261022-101500-ABCDEFG.yaml', 'title: Copy');
      await u.spineHistory.click();
      await u.conflictRow('syncthing').click();
      await u.conflictMerge.click();
      await u.conflictMergeText.fill('fields: {');
      await u.conflictMergeSave.click();
      await expect(page.getByTestId('conflict-merge-error')).toHaveText(t(lang, 'conflict.invalid'));
      await expect(u.conflictMergeText).toHaveValue('fields: {');
    });

    test('a conflicting save still shows the persistent M3 toast', async ({ page }) => {
      await page.clock.install();
      const u = await openSample(page);
      await openScene(page, 'Platform at Dusk');
      await mock.conflictNext(page);
      await u.editor.click();
      await page.keyboard.press('Control+End');
      await page.keyboard.type(' Mine.');
      await page.clock.fastForward(10_000);
      const toast = u.toasts.filter({ hasText: t(lang, 'toast.conflict') });
      await expect(toast).toBeVisible();
      await page.clock.fastForward(60_000);
      await expect(toast).toBeVisible();
      await toast.getByRole('button', { name: t(lang, 'toast.conflictCompare') }).click();
      await expect(page.getByTestId('conflict-heading')).toHaveText('Platform at Dusk');
    });
  });
}

for (const lang of ['en', 'id'] as const) {
  for (const [fixture, own] of [['sync-copy-first-local', true], ['legacy-sidecar', false]] as const) {
    test.describe(`Saved copy labels ${lang} ${fixture}`, () => {
      test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang },
        sync: { account: 'trial', conflict: fixture } } });

      for (const take of [true, false]) test(`uses the matching labels and result for ${take ? 'Take' : 'Keep'}`, async ({ page }) => {
        const u = await openSample(page);
        await u.spineHistory.click();
        await u.conflictRow('kalem-sync').click();
        for (const key of own ? ['syncedColumn', 'earlierColumn'] : ['bookColumn', 'savedColumn']) {
          await expect(u.conflictView.getByRole('heading', { name: ts(lang, `sync.conflict.${key}`) })).toBeVisible();
        }
        await expect(u.conflictView).toContainText(ts(lang, own ? 'sync.conflict.earlierIntro' : 'sync.conflict.savedIntro'));
        await expect(u.conflictKeepMine).toHaveText(ts(lang, own ? 'sync.conflict.keepSynced' : 'sync.conflict.keepBook'));
        await expect(u.conflictTakeTheirs).toHaveText(ts(lang, own ? 'sync.conflict.restoreEarlier' : 'sync.conflict.useSaved'));
        await (take ? u.conflictTakeTheirs : u.conflictKeepMine).click();
        const ask = take ? (own ? 'restoreEarlierAsk' : 'useSavedAsk') : (own ? 'keepSyncedAsk' : 'keepBookAsk');
        await expect(u.conflictView).toContainText(ts(lang, `sync.conflict.${ask}`));
        await page.getByTestId(take ? 'conflict-take-theirs-confirm' : 'conflict-keep-mine-confirm').click();
        const result = take ? (own ? 'restoredEarlier' : 'usedSaved') : (own ? 'keptSynced' : 'keptBook');
        await expect(u.toasts.filter({ hasText: ts(lang, `sync.conflict.${result}`) })).toBeVisible();
      });
    });
  }

  test.describe(`Unavailable folder child ${lang}`, () => {
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang },
      sync: { account: 'trial', conflict: 'sync-folder-missing-child' } } });
    test('shows a missing child at its saved position', async ({ page }) => {
      const u = await openSample(page);
      await u.spineHistory.click();
      await u.conflictRow('kalem-sync').click();
      const list = page.getByTestId('conflict-order-list').last().getByRole('listitem');
      const title = ts(lang, 'sync.conflict.itemUnavailable');
      const n = nodeIn(await mock.tree(page), 'Chapter 1: The Last Ferry').children.length + 1;
      await expect(list).toHaveCount(n);
      await expect(list.nth(1)).toHaveText(title);
      await expect(list.nth(1)).toHaveAccessibleName(ts(lang, 'sync.conflict.position', { title, position: 2, total: n }));
    });
  });
}

for (const lang of ['en', 'id'] as const) {
  test.describe(`Empty saved folder order ${lang}`, () => {
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang },
      sync: { account: 'trial', conflict: 'sync-folder-orders' } } });

    test('distinguishes an empty saved order from the current order', async ({ page }) => {
      const u = await openSample(page);
      await page.evaluate(() => {
        const { backend } = window.__kalemMock!;
        const copies = backend.open!.conflicts;
        for (const [path, bytes] of copies) {
          if (!path.endsWith('.json')) copies.set(path, bytes.replace(/^order:\n(?:  - .*\n)+/m, 'order: []\n'));
        }
      });
      await u.spineHistory.click();
      await u.conflictRow('kalem-sync').click();
      const compare = page.getByTestId('conflict-order-compare');
      await expect(compare.getByTestId('conflict-order-list').getByRole('listitem').first()).toBeVisible();
      await expect(compare.getByTestId('conflict-order-list')).toHaveCount(1);
      await expect(compare.getByText(ts(lang, 'sync.conflict.emptyOrder'))).toBeVisible();
    });
  });
}
