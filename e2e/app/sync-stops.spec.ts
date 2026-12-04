import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { ts } from '../helpers/i18n';
import { callsSince, ipcMark, mock, timers } from '../helpers/ipc';
import { openSample, openSettings } from '../helpers/ui';

const SYNC_SEED = { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial' } } as const;

test.describe('sync stops', () => {
  for (const lang of ['en', 'id'] as const) {
    test.describe(lang, () => {
      test.use({ mockConfig: { ...SYNC_SEED, settings: { locale: lang } } });

      test('426: the pill line, the screen, the version, the download text, and what clears it', async ({ page, guard }) => {
        guard.allow(/sync_devices rejected: .*"kind":"busy"/);
        guard.allow(/sync_billing rejected: .*"kind":"busy"/);
        guard.allow(/sync_books rejected: .*"kind":"busy"/);
        await openSample(page);
        await mock.syncPush(page, 'stop-426');
        await expect(page.getByTestId('sync-state')).toHaveText(ts(lang, 'sync.stop.updatePill'));
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-stop-update');
        await expect(section).toBeVisible();
        await expect(section.getByRole('heading')).toHaveText(ts(lang, 'sync.stop.updatePill'));
        await expect(section).toContainText(ts(lang, 'sync.stop.updateScreen'));
        await expect(section).toContainText(ts(lang, 'sync.stop.updateVersion', { version: '0.1.0' }));
        await expect(section).toContainText(ts(lang, 'sync.stop.updateDownload'));
        await expect(section).toContainText(`${ts(lang, 'sync.clears.label')} ${ts(lang, 'sync.clears.update')}`);
        await expect(section.getByTestId('sync-retry')).toHaveCount(0);
        expect(await axe(page, '[data-testid="sync-stop-update"]')).toEqual([]);
      });

      test('401: the sign-in screen with its form (3a-3)', async ({ page, guard }) => {
        guard.allow(/sync_devices rejected: .*"kind":"busy"/);
        guard.allow(/sync_billing rejected: .*"kind":"busy"/);
        guard.allow(/sync_books rejected: .*"kind":"busy"/);
        await openSample(page);
        await mock.syncPush(page, 'stop-401');
        await expect(page.getByTestId('sync-state')).toHaveText(ts(lang, 'sync.stop.authPill'));
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-stop-auth');
        await expect(section).toContainText(ts(lang, 'sync.stop.authScreen'));
        await expect(section).toContainText(`${ts(lang, 'sync.clears.label')} ${ts(lang, 'sync.clears.signin')}`);
        await expect(section.getByTestId('sync-retry')).toHaveCount(0);
        await expect(section.getByTestId('sync-signin-login')).toBeVisible();
        await expect(section.getByTestId('sync-signin-submit')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-stop-auth"]')).toEqual([]);
      });

      test('401, account deleted: the day it names, with the untouched files', async ({ page, guard }) => {
        guard.allow(/sync_devices rejected: .*"kind":"busy"/);
        guard.allow(/sync_billing rejected: .*"kind":"busy"/);
        guard.allow(/sync_books rejected: .*"kind":"busy"/);
        await openSample(page);
        await mock.syncPush(page, 'stop-401-deleted');
        await expect(page.getByTestId('sync-state')).toHaveText(ts(lang, 'sync.stop.authPill'));
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-stop-auth');
        const day = new Intl.DateTimeFormat(lang === 'en' ? 'en-GB' : 'id-ID', { day: 'numeric', month: 'short', year: 'numeric', timeZone: 'Asia/Jakarta' }).format(
          new Date(1799913600000),
        );
        await expect(section).toContainText(ts(lang, 'sync.stop.authDeleted', { day }));
        await expect(section).toContainText(`${ts(lang, 'sync.clears.label')} ${ts(lang, 'sync.clears.signinOther')}`);
        await expect(section.getByTestId('sync-signin-login')).toBeVisible();
        await expect(section.getByTestId('sync-signin-submit')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-stop-auth"]')).toEqual([]);
      });

      test('402: payment, what still works, what clears it, Subscribe, and Redeem (3a-2)', async ({ page }) => {
        await openSample(page);
        await mock.syncPush(page, 'stop-402');
        await expect(page.getByTestId('sync-state')).toHaveText(ts(lang, 'sync.stop.paymentPill'));
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-stop-payment');
        await expect(section).toContainText(ts(lang, 'sync.stop.paymentStill'));
        await expect(section).toContainText(`${ts(lang, 'sync.clears.label')} ${ts(lang, 'sync.clears.payment')}`);
        await expect(section.getByTestId('sync-402-subscribe')).toHaveText(ts(lang, 'sync.billing.subscribe'));
        await expect(section.getByTestId('sync-402-redeem')).toHaveText(ts(lang, 'sync.billing.redeem'));
        await expect(section.getByTestId('sync-retry')).toHaveCount(0);
        expect(await axe(page, '[data-testid="sync-stop-payment"]')).toEqual([]);
      });

      test('held: the screen, what still works, and the one way out (no Retry)', async ({ page }) => {
        await openSample(page);
        await mock.syncPush(page, 'stop-held');
        await expect(page.getByTestId('sync-state')).toHaveText(ts(lang, 'sync.stop.heldPill'));
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-stop-held');
        await expect(section).toContainText(ts(lang, 'sync.stop.heldScreen'));
        await expect(section).toContainText(ts(lang, 'sync.stop.heldStill'));
        await expect(section).toContainText(`${ts(lang, 'sync.clears.label')} ${ts(lang, 'sync.clears.message')}`);
        await expect(section.getByTestId('sync-retry')).toHaveCount(0);
        expect(await axe(page, '[data-testid="sync-stop-held"]')).toEqual([]);
      });

      test('410: Retry sends sync_retry, busies until the next snapshot, and works by keyboard', async ({ page }) => {
        const now = new Date();
        await page.clock.setFixedTime(now);
        await openSample(page);
        await mock.syncPush(page, 'stop-410');
        await expect(page.getByTestId('sync-state')).toHaveText(ts(lang, 'sync.stop.paused410Pill'));
        await mock.syncHold(page, 'sync_account');
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-stop-410');
        await expect(section).toContainText(ts(lang, 'sync.stop.paused410Screen'));
        await expect(section).toContainText(`${ts(lang, 'sync.clears.label')} ${ts(lang, 'sync.clears.retryStart')}`);
        const retry = section.getByTestId('sync-retry');
        const announce = page.getByTestId('sync-retry-announce');
        await expect(retry).toHaveText(ts(lang, 'sync.retry'));
        await expect(announce).toHaveText('');
        await expect(page.getByTestId('sync-status')).toHaveCount(0);
        await expect(section.locator('p.hint')).toHaveCSS('font-size', '12px');
        await retry.focus();
        const mark = await ipcMark(page);
        await page.keyboard.press('Enter');
        expect(await callsSince(page, 'sync_retry', mark)).toHaveLength(1);
        await expect(retry).toBeFocused();
        await expect(retry).toHaveAttribute('aria-disabled', 'true');
        await expect(retry).toHaveText(ts(lang, 'sync.retrying'));
        await expect(announce).toHaveText(ts(lang, 'sync.retrying'));
        await mock.syncPush(page, 'stop-410');
        expect(await timers.flush(page, 'sync.retryBusy')).toBe(1);
        await expect(retry).toHaveAttribute('aria-disabled', 'false');
        await expect(retry).toHaveText(ts(lang, 'sync.retry'));
        await expect(announce).toHaveText('');
        expect(await axe(page, '[data-testid="sync-stop-410"]')).toEqual([]);
        await mock.syncRelease(page);
        await page.clock.setFixedTime(new Date(now.getTime() + 60_000));
        const mark2 = await ipcMark(page);
        await retry.click();
        expect(await callsSince(page, 'sync_retry', mark2)).toHaveLength(1);
        await expect(retry).toHaveAttribute('aria-disabled', 'true');
        await mock.syncPush(page, 'limits-day');
        const dayRetry = page.getByTestId('sync-stop-day').getByTestId('sync-retry');
        await expect(dayRetry).toHaveText(ts(lang, 'sync.retry'));
        await expect(dayRetry).toHaveAttribute('aria-disabled', 'false');
        await expect(announce).toHaveText('');
      });

      test('day budget: the local time it names, with Retry (midnight is 07.00 in Jakarta)', async ({ page }) => {
        await openSample(page);
        await mock.syncPush(page, 'limits-day');
        await expect(page.getByTestId('sync-state')).toHaveText(ts(lang, 'sync.stop.dayPill'));
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-stop-day');
        const time = new Intl.DateTimeFormat(lang === 'en' ? 'en-GB' : 'id-ID', { hour: '2-digit', minute: '2-digit', timeZone: 'Asia/Jakarta' }).format(
          new Date(1800057600000),
        );
        expect(time).toBe(lang === 'en' ? '07:00' : '07.00');
        await expect(section).toContainText(ts(lang, 'sync.stop.dayScreen', { time }));
        await expect(section).toContainText(`${ts(lang, 'sync.clears.label')} ${ts(lang, 'sync.clears.midnight')}`);
        await expect(section.getByTestId('sync-retry')).toHaveText(ts(lang, 'sync.retry'));
        expect(await axe(page, '[data-testid="sync-stop-day"]')).toEqual([]);
      });

      test('service not answering: no action, nothing to do but wait', async ({ page }) => {
        await openSample(page);
        await mock.syncPush(page, 'offline');
        await expect(page.getByTestId('sync-state')).toHaveText(ts(lang, 'sync.pill.offline'));
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-stop-offline');
        await expect(section).toContainText(ts(lang, 'sync.stop.noAnswerScreen'));
        await expect(section).toContainText(ts(lang, 'sync.stop.noAnswerClears'));
        await expect(section.getByRole('button')).toHaveCount(0);
        expect(await axe(page, '[data-testid="sync-stop-offline"]')).toEqual([]);
      });

      test('unsaved state: the disk word, with Retry', async ({ page }) => {
        await openSample(page);
        await mock.syncPush(page, 'persist-full');
        await expect(page.getByTestId('sync-state')).toHaveText(ts(lang, 'sync.stop.statePill'));
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-stop-state');
        await expect(section).toContainText(ts(lang, 'sync.stop.stateScreen', { error: ts(lang, 'sync.stop.stateErrFull') }));
        await expect(section).toContainText(`${ts(lang, 'sync.clears.label')} ${ts(lang, 'sync.clears.disk')}`);
        const mark = await ipcMark(page);
        await section.getByTestId('sync-retry').click();
        expect(await callsSince(page, 'sync_retry', mark)).toHaveLength(1);
        expect(await axe(page, '[data-testid="sync-stop-state"]')).toEqual([]);
      });

      test('reads parked: the update pair with the download text', async ({ page }) => {
        await openSample(page);
        await mock.syncPush(page, 'pause-no_resend');
        await expect(page.getByTestId('sync-state')).toHaveText(ts(lang, 'sync.stop.noResendPill'));
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-stop-noresend');
        await expect(section).toContainText(ts(lang, 'sync.row.needsUpdate'));
        await expect(section).toContainText(ts(lang, 'sync.stop.updateDownload'));
        await expect(section).toContainText(`${ts(lang, 'sync.clears.label')} ${ts(lang, 'sync.clears.update')}`);
        expect(await axe(page, '[data-testid="sync-stop-noresend"]')).toEqual([]);
      });

      test('refused flush: pill, two-line message, axe, and Reopen book closes and opens the book', async ({ page }) => {
        await openSample(page);
        const root = await page.evaluate(() => window.__kalemMock!.app.project.info!.root);
        await mock.syncPush(page, 'syncing', { book: { flush_refused: true } });
        const pill = page.getByTestId('sync-state');
        await expect(pill).toHaveText(ts(lang, 'sync.stop.flushRefusedPill'));
        await expect(pill).toHaveAttribute('data-tone', 'bad');
        await expect(pill).toHaveAttribute('data-kind', 'flushRefused');
        await expect(pill).toHaveAccessibleDescription(ts(lang, 'sync.stop.flushRefusedScreen'));
        expect(await axe(page, '[data-testid="sync-state"]')).toEqual([]);

        await pill.click();
        const section = page.getByTestId('sync-stop-flush-refused');
        await expect(section).toBeVisible();
        await expect(section.getByRole('heading')).toHaveText(ts(lang, 'sync.stop.flushRefusedPill'));
        await expect(section).toContainText(ts(lang, 'sync.stop.flushRefusedScreen'));
        await expect(section).toContainText(ts(lang, 'sync.stop.flushRefusedBackup'));
        const reopen = section.getByTestId('sync-reopen-book');
        await expect(reopen).toHaveText(ts(lang, 'sync.stop.reopenBook'));
        expect(await axe(page, '[data-testid="sync-stop-flush-refused"]')).toEqual([]);

        const mark = await ipcMark(page);
        await reopen.click();
        await expect(section).toHaveCount(0);
        const closes = await callsSince(page, 'project_close', mark);
        const opens = await callsSince(page, 'project_open', mark);
        expect(closes).toHaveLength(1);
        expect(opens).toHaveLength(1);
        expect((opens[0].args as { path: string }).path).toBe(root);
        await expect(pill).not.toHaveAttribute('data-kind', 'flushRefused');
      });

      test('no engine word reaches a stop screen; no link leaves Settings', async ({ page, guard }) => {
        guard.allow(/sync_devices rejected: .*"kind":"busy"/);
        guard.allow(/sync_billing rejected: .*"kind":"busy"/);
        guard.allow(/sync_books rejected: .*"kind":"busy"/);
        await openSample(page);
        await openSettings(page, 'sync');
        const seen: string[] = [];
        for (const [name, section] of [
          ['stop-426', 'sync-stop-update'],
          ['stop-401', 'sync-stop-auth'],
          ['stop-401-deleted', 'sync-stop-auth'],
          ['stop-402', 'sync-stop-payment'],
          ['stop-held', 'sync-stop-held'],
          ['stop-410', 'sync-stop-410'],
          ['limits-day', 'sync-stop-day'],
          ['offline', 'sync-stop-offline'],
          ['persist-full', 'sync-stop-state'],
          ['pause-no_resend', 'sync-stop-noresend'],
        ] as const) {
          await mock.syncPush(page, name);
          const el = page.getByTestId(section);
          await expect(el).toBeVisible();
          seen.push((await el.textContent()) ?? '');
        }
        const text = seen.join('\n');
        for (const word of ['relist', 'vault', 'ticket', 'lane', 'held', 'state']) expect(text, word).not.toContain(word);
        await expect(page.locator('#settings-sheet a[href]')).toHaveCount(0);
      });
    });

    test.describe(`light ${lang}`, () => {
      test.use({ mockConfig: { ...SYNC_SEED, settings: { locale: lang, theme: 'light' } } });

      test('axe over every stop', async ({ page, guard }) => {
        guard.allow(/sync_devices rejected: .*"kind":"busy"/);
        guard.allow(/sync_billing rejected: .*"kind":"busy"/);
        guard.allow(/sync_books rejected: .*"kind":"busy"/);
        await openSample(page);
        await openSettings(page, 'sync');
        for (const [name, section] of [
          ['stop-426', 'sync-stop-update'],
          ['stop-401', 'sync-stop-auth'],
          ['stop-402', 'sync-stop-payment'],
          ['stop-held', 'sync-stop-held'],
          ['stop-410', 'sync-stop-410'],
          ['limits-day', 'sync-stop-day'],
          ['offline', 'sync-stop-offline'],
          ['persist-full', 'sync-stop-state'],
          ['pause-no_resend', 'sync-stop-noresend'],
        ] as const) {
          await mock.syncPush(page, name);
          await expect(page.getByTestId(section)).toBeVisible();
          expect(await axe(page, `[data-testid="${section}"]`), name).toEqual([]);
        }
        await mock.syncPush(page, 'synced', { book: { flush_refused: true } });
        await expect(page.getByTestId('sync-stop-flush-refused')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-stop-flush-refused"]'), 'flush-refused').toEqual([]);
      });
    });
  }
});
