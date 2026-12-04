import { SAMPLE_PROJECT_ID } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { t, ts } from '../helpers/i18n';
import { callsSince, ipcMark, mock, timers, waitForIpc } from '../helpers/ipc';
import { openSample, openScene, openSettings } from '../helpers/ui';

for (const lang of ['en', 'id'] as const) {
  for (const theme of ['dark', 'light'] as const) {
    test.describe(`First sync ${lang} ${theme}`, () => {
      test.use({ mockConfig: {
        capabilities: { sync: true },
        settings: { locale: lang, theme },
        sync: { account: 'trial', firstSyncAfterJoin: true, books: [{ title: 'Lanterns', projectId: SAMPLE_PROJECT_ID, here: null, on: false }] },
      } });

      test('discovery reopens and defers the decision to the writer', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-book-on').click();
        const join = page.getByTestId('sync-book-join-sheet');
        await expect(join.getByRole('heading')).toHaveText(ts(lang, 'sync.books.joinTitle', { title: 'Lanterns' }));
        const mark = await ipcMark(page);
        await join.getByTestId('sync-book-confirm').click();
        await waitForIpc(page, 'project_open', { since: mark });
        const sheet = page.getByTestId('sync-first-sync-sheet');
        const keep = sheet.getByTestId('sync-choice-keep_both');
        await expect(sheet).toContainText(ts(lang, 'sync.first.oneSided'));
        await expect(keep).toHaveAccessibleDescription(`${ts(lang, 'sync.first.keepBody')} ${ts(lang, 'sync.first.sameName')}`);
        await expect(sheet.getByTestId('sync-choice-use_this')).toHaveAccessibleDescription(ts(lang, 'sync.first.thisBody'));
        await expect(keep).toHaveText(ts(lang, 'sync.first.keepBoth'));
        await expect(keep).toBeFocused();
        await expect(sheet.getByTestId('sync-first-cover')).toHaveText(ts(lang, 'sync.first.historyOff'));
        await expect(sheet.getByTestId('sync-first-checkpoint')).toHaveCount(0);
        await expect(sheet.getByTestId('sync-choice-use_synced')).toHaveCount(0);
        expect(await axe(page, '[data-testid="sync-first-sync-sheet"]')).toEqual([]);
        await page.keyboard.press('Shift+Tab');
        await expect(sheet.getByTestId('sync-book-cancel')).toBeFocused();
        await page.keyboard.press('Tab');
        await expect(keep).toBeFocused();
        await page.keyboard.press('Escape');
        const reopen = page.getByTestId('sync-question-reopen');
        await expect(reopen).toBeFocused();
        await expect(sheet).toHaveCount(0);
        expect((await callsSince(page, 'sync_answer', mark)).map((x) => (x.args as { choice?: string })?.choice)).toEqual(['join']);
        await reopen.click();
        await expect(keep).toBeFocused();
        await keep.press('Enter');
        await expect(page.getByTestId('sync-question-line')).toHaveText(ts(lang, 'sync.first.keptBoth'));
        await expect(page.getByTestId('sync-books').getByRole('heading', { level: 4 })).toBeFocused();
      });

      if (theme === 'dark') test('a refused seeded reopen sends no first-sync answer', async ({ page, guard }) => {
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
        await openSettings(page, 'sync');
        await page.getByTestId('sync-book-on').click();
        const join = page.getByTestId('sync-book-join-sheet');
        await expect(join).toBeVisible();
        const mark = await ipcMark(page);
        await join.getByTestId('sync-book-confirm').click();
        await expect(page.getByTestId('sync-books-line')).toHaveText(t(lang, 'toast.closeRefused', { titles: '“Platform at Dusk”' }), { timeout: 15_000 });
        await expect(page.getByTestId('sync-book-open-retry')).toBeVisible();
        await expect(page.getByTestId('sync-first-sync-sheet')).toHaveCount(0);
        expect(await callsSince(page, 'project_open', mark)).toHaveLength(0);
        expect((await callsSince(page, 'sync_answer', mark)).map(({ args }) => (args as { choice: string }).choice)).toEqual(['join']);
      });

      test('only verified cover offers the synced copy and its checkpoint', async ({ page }) => {
        await openSample(page);
        await mock.syncPush(page, 'ask-first-covered');
        await openSettings(page, 'sync');
        const sheet = page.getByTestId('sync-first-sync-sheet');
        const synced = sheet.getByTestId('sync-choice-use_synced');
        const checkpoint = sheet.getByTestId('sync-first-checkpoint');
        await expect(synced).toHaveText(ts(lang, 'sync.first.useSynced'));
        await expect(synced).toHaveCSS('border-top-width', '1px');
        await expect(sheet.getByTestId('sync-choice-use_this')).toHaveCSS('border-top-width', '1px');
        await expect(sheet.getByTestId('sync-choice-keep_both')).toHaveClass(/btn-action/);
        await expect(synced).not.toHaveClass(/btn-action/);
        await expect(checkpoint).toHaveText(ts(lang, 'sync.first.checkpoint'));
        await expect(synced).toHaveAccessibleDescription(`${ts(lang, 'sync.first.syncedBody')} ${ts(lang, 'sync.first.checkpoint')}`);
        await mock.syncPush(page, 'ask-first-covered', { firstSyncCount: 3, firstSyncOversize: 2 });
        await expect(sheet.getByRole('heading')).toHaveText(ts(lang, 'sync.first.many', { n: 3 }));
        await expect(sheet.getByTestId('sync-first-cover')).toHaveText(ts(lang, 'sync.first.oversizeMany', { m: 2 }));
        for (const [fixture, copy] of [
          ['ask-first-history-off', 'sync.first.historyOff'],
          ['ask-first-oversize', 'sync.first.oversizeOne'],
          ['ask-first-unverified', 'sync.first.unverified'],
        ] as const) {
          await mock.syncPush(page, fixture);
          await expect(sheet.getByTestId('sync-first-cover')).toHaveText(ts(lang, copy));
          await expect(sheet.getByTestId('sync-choice-keep_both')).toBeFocused();
          await expect(synced).toHaveCount(0);
          await expect(checkpoint).toHaveCount(0);
        }
        const mark = await ipcMark(page);
        await sheet.getByTestId('sync-choice-use_this').click();
        await expect(page.getByTestId('sync-question-line')).toHaveText(ts(lang, 'sync.first.usedThis'));
        expect((await callsSince(page, 'sync_answer', mark)).map((x) => (x.args as { choice?: string })?.choice)).toEqual(['use_this']);
        await mock.syncPush(page, 'ask-first-covered');
        await expect(checkpoint).toHaveText(ts(lang, 'sync.first.checkpoint'));
        await synced.click();
        await expect(page.getByTestId('sync-question-line')).toHaveText(ts(lang, 'sync.first.usedSynced'));
        expect((await callsSince(page, 'sync_answer', mark)).map((x) => (x.args as { choice?: string })?.choice)).toEqual(['use_this', 'use_synced']);
      });
    });
  }
}

for (const lang of ['en', 'id'] as const) {
  test.describe(`First sync lifecycle ${lang}`, () => {
    test.use({ mockConfig: { reopenAtStart: true, capabilities: { sync: true }, settings: { locale: lang }, sync: { account: 'trial' } } });

    test('restarts the app and first renders an unanswered comparison without its previous cover', async ({ page }) => {
      const u = await openSample(page);
      await mock.syncPush(page, 'ask-first-covered');
      const pill = page.getByTestId('sync-state');
      await pill.click();
      const sheet = page.getByTestId('sync-first-sync-sheet');
      const useSynced = sheet.getByTestId('sync-choice-use_synced');
      await expect(useSynced).toBeVisible();
      await page.keyboard.press('Escape');
      await expect(page.getByTestId('sync-question-reopen')).toBeFocused();
      await u.settingsSheet.getByTestId('settings-close').click();
      const forbidden = '[data-testid="sync-choice-use_synced"], [data-testid="sync-first-checkpoint"]';
      await page.addInitScript((selector) => {
        const seen: string[] = [];
        Object.assign(window, { firstRenderChoices: seen });
        new MutationObserver((records) => {
          for (const record of records) for (const node of record.addedNodes) {
            if (node instanceof Element && (node.matches(selector) || node.querySelector(selector))) seen.push(node.outerHTML);
          }
        }).observe(document, { childList: true, subtree: true });
      }, forbidden);
      await page.reload();
      await expect(u.tree).toBeVisible();
      await expect(pill).toHaveText(ts(lang, 'sync.pill.ask'));
      await pill.click();
      await expect(sheet.getByTestId('sync-first-cover')).toHaveText(ts(lang, 'sync.first.unverified'));
      await expect(sheet.getByTestId('sync-choice-keep_both')).toBeFocused();
      await expect(useSynced).toHaveCount(0);
      await expect(sheet.getByTestId('sync-first-checkpoint')).toHaveCount(0);
      expect(await page.evaluate(() => (window as Window & { firstRenderChoices?: string[] }).firstRenderChoices)).toEqual([]);
      expect(await callsSince(page, 'sync_answer', 0)).toHaveLength(0);
    });
  });
}

for (const lang of ['en', 'id'] as const) {
  test.describe(`First sync changing cover ${lang}`, () => {
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: lang }, sync: { account: 'trial' } } });

    test('moves focus to the safe choice when the worker withdraws cover for the same question', async ({ page }) => {
      await openSample(page);
      await mock.syncPush(page, 'ask-first-covered');
      await openSettings(page, 'sync');
      const sheet = page.getByTestId('sync-first-sync-sheet');
      const synced = sheet.getByTestId('sync-choice-use_synced');
      await synced.focus();
      await expect(synced).toBeFocused();
      await mock.syncPush(page, 'ask-first-covered', { firstSyncOversize: 2 });
      await expect(sheet.getByTestId('sync-choice-keep_both')).toBeFocused();
      await expect(synced).toHaveCount(0);
    });

    test('refuses a synced replacement when cover changes between display and answer', async ({ page }) => {
      await openSample(page);
      await mock.syncPush(page, 'ask-first-covered');
      await openSettings(page, 'sync');
      const sheet = page.getByTestId('sync-first-sync-sheet');
      const synced = sheet.getByTestId('sync-choice-use_synced');
      await expect(synced).toBeVisible();
      await page.evaluate(() => window.__kalemMock!.sync.changeCoverBeforeAnswer({ kind: 'unverified' }));
      await synced.click();
      await expect(sheet.getByRole('status')).toHaveText(ts(lang, 'sync.ask.refused'));
      await expect(sheet.getByTestId('sync-first-cover')).toHaveText(ts(lang, 'sync.first.unverified'));
      await expect(sheet.getByTestId('sync-choice-keep_both')).toBeFocused();
      await expect(synced).toHaveCount(0);
    });
  });
}
