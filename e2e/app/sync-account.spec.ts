import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { ts } from '../helpers/i18n';
import { callsSince, ipcMark, mock, timers } from '../helpers/ipc';
import { openSample, openSettings } from '../helpers/ui';

const SYNC_SEED = { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial' } } as const;

const day =
  (lang: 'en' | 'id') =>
  (millis: number): string =>
    new Intl.DateTimeFormat(lang === 'en' ? 'en-GB' : 'id-ID', {
      day: 'numeric',
      month: 'short',
      year: 'numeric',
      timeZone: 'Asia/Jakarta',
    }).format(new Date(millis));

const isoDay =
  (lang: 'en' | 'id') =>
  (iso: string): string => {
    const [y, m, d] = iso.split('-').map(Number);
    return new Intl.DateTimeFormat(lang === 'en' ? 'en-GB' : 'id-ID', {
      day: 'numeric',
      month: 'short',
      year: 'numeric',
      timeZone: 'Asia/Jakarta',
    }).format(new Date(Date.UTC(y, m - 1, d, 12)));
  };

const TRIAL_UNTIL = 1801036800000;
const DAY_MS = 86_400_000;
const TRIAL_DELETE_ON = 1802246400000;
const PAID_UNTIL = 1796112000000;
const READ_ONLY_DELETE_ON = 1803888000000;

test.describe('sync account', () => {
  for (const lang of ['en', 'id'] as const) {
    test.describe(lang, () => {
      test.use({ mockConfig: { ...SYNC_SEED, settings: { locale: lang } } });

      test('L4 trial reminder is silent on day 5, shows on day 12, then 402 keeps copies readable', async ({ page }) => {
        await page.clock.setFixedTime(TRIAL_UNTIL - 9 * DAY_MS);
        const u = await openSample(page);
        const pill = page.getByTestId('sync-state');
        await expect(pill).toHaveAttribute('data-kind', 'synced');
        expect(await axe(page, '[data-testid="sync-state"]')).toEqual([]);
        await openSettings(page, 'sync');
        const account = page.getByTestId('sync-account');
        const trialDay = day(lang)(TRIAL_UNTIL);
        const reminder = ts(lang, 'sync.account.trialEnding', { day: trialDay });
        const ended = ts(lang, 'sync.account.trialEndedHistory', {
          day: trialDay, deleteDay: day(lang)(TRIAL_UNTIL + 14 * DAY_MS),
        });
        await expect(account).toContainText(ts(lang, 'sync.account.trialUntil', { day: trialDay }));
        await expect(account).toContainText(ts(lang, 'sync.account.usage', { used: '0 B', limit: '100 MB' }));
        await expect(account).not.toContainText(reminder);
        await expect(account).not.toContainText(ts(lang, 'sync.account.trialEndingToday'));
        await expect.poll(() => timers.pending(page, 'sync.trialReminder')).toBe(1);
        expect(await axe(page, '[data-testid="sync-account"]')).toEqual([]);

        await page.clock.setFixedTime(TRIAL_UNTIL - 2 * DAY_MS);
        expect(await timers.flush(page, 'sync.trialReminder')).toBe(1);
        await expect(account.getByText(reminder, { exact: true })).toBeVisible();
        await expect(pill).toHaveAttribute('data-kind', 'synced');
        await expect(page.getByTestId('sync-banner')).toHaveCount(0);
        await expect(page.getByTestId('sync-announce')).toBeEmpty();
        expect(await axe(page, '[data-testid="sync-account"]')).toEqual([]);

        await page.keyboard.press('Escape');
        await expect(u.settingsSheet).toBeHidden();
        await page.clock.setFixedTime(TRIAL_UNTIL + DAY_MS);
        await mock.syncPush(page, 'stop-402', { expiredTrialUntil: TRIAL_UNTIL });
        await expect(pill).toHaveAttribute('data-kind', 'payment');
        await expect(pill).toHaveAttribute('data-tone', 'bad');
        await expect(pill).toHaveText(ts(lang, 'sync.stop.paymentPill'));
        expect(await axe(page, '[data-testid="sync-state"]')).toEqual([]);
        await openSettings(page, 'sync');
        const stop = page.getByTestId('sync-stop-payment');
        await expect(stop).toContainText(ts(lang, 'sync.stop.paymentStill'));
        await expect(stop.getByTestId('sync-402-redeem')).toBeVisible();
        await expect(account).toContainText(ended);
        await expect(account).not.toContainText(reminder);
        expect(await axe(page, '[data-testid="sync-account"], [data-testid="sync-stop-payment"]')).toEqual([]);
      });

      test('trial: the login line, the state, its dates, and usage', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-account');
        await expect(section.getByRole('heading')).toHaveText(ts(lang, 'sync.account.heading'));
        await expect(section).toContainText(ts(lang, 'sync.account.signedInUsername'));
        await expect(section.locator('p.state')).toHaveText(ts(lang, 'sync.account.stateTrial'));
        await expect(section).toContainText(ts(lang, 'sync.account.trialUntil', { day: day(lang)(TRIAL_UNTIL) }));
        await expect(section).toContainText(ts(lang, 'sync.account.deleteOn', { day: day(lang)(TRIAL_DELETE_ON) }));
        await expect(section).toContainText(
          ts(lang, 'sync.account.usage', { used: '0 B', limit: '100 MB' }),
        );
        await expect(section).not.toContainText(ts(lang, 'sync.account.paidUntil', { day: '' }).slice(0, 8));
        expect(await axe(page, '[data-testid="sync-account"]')).toEqual([]);
      });

      test('held: the account notice line reuses the stop line', async ({ page }) => {
        await openSample(page);
        await mock.syncPush(page, 'stop-held');
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-account');
        await expect(section).toContainText(ts(lang, 'sync.stop.heldPill'));
      });

      test('a view pushed after open changes the block, with no new fetch', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-account');
        await expect(section.locator('p.state')).toHaveText(ts(lang, 'sync.account.stateTrial'));
        const mark = await ipcMark(page);
        await mock.syncPush(page, 'stop-held');
        await expect(section).toContainText(ts(lang, 'sync.stop.heldPill'));
        await expect(section.locator('p.state')).toHaveText(ts(lang, 'sync.account.stateReadOnly'));
        expect(await callsSince(page, 'sync_account', mark)).toHaveLength(0);
      });

      test('a pushed breach notice reads its formatted day', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-account');
        await expect(section.locator('p.state')).toHaveText(ts(lang, 'sync.account.stateTrial'));
        await mock.syncPush(page, 'stop-426', { notice: { code: 'breach_warning', day: '2027-01-05', act_by: '2027-02-01' } });
        await expect(section).toContainText(
          ts(lang, 'sync.account.noticeBreach', { act_by: isoDay(lang)('2027-02-01') }),
        );
        await expect(section).not.toContainText('2027-02-01');
      });

      test('a pushed heavy_use notice reads its formatted day', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-account');
        await expect(section.locator('p.state')).toHaveText(ts(lang, 'sync.account.stateTrial'));
        await mock.syncPush(page, 'stop-426', { notice: { code: 'heavy_use', day: '2054-11-02', act_by: '2054-11-15' } });
        await expect(section).toContainText(
          ts(lang, 'sync.account.noticeHeavyUse', { act_by: isoDay(lang)('2054-11-15') }),
        );
        await expect(section).not.toContainText('2054-11-15');
      });

      test('offline, stopped, and keychain forms stand under the rows, each with a retry that clears', async ({ page }) => {
        await openSample(page);
        for (const [variant, key] of [
          ['offline', 'sync.account.offline'],
          ['stopped', 'sync.account.stopped'],
          ['keys_unavailable', 'sync.keys.unavailable'],
        ] as const) {
          await mock.syncAnswer(page, 'sync_account', variant);
          await openSettings(page, 'sync');
          const section = page.getByTestId('sync-account');
          await expect(section.locator('p.state')).toHaveText(ts(lang, 'sync.account.stateTrial'));
          await expect(section).toContainText(ts(lang, key));
          expect(await axe(page, '[data-testid="sync-account"]'), variant).toEqual([]);
          await section.getByTestId('sync-account-retry').click();
          await expect(section).not.toContainText(ts(lang, key));
          await expect(section.locator('p.state')).toHaveText(ts(lang, 'sync.account.stateTrial'));
          await page.keyboard.press('Escape');
        }
      });

      test('a view with unavailable keeps the rows and shows the form, then clears', async ({ page }) => {
        await openSample(page);
        for (const [variant, key] of [
          ['offline_with_view', 'sync.account.offline'],
          ['stopped_with_view', 'sync.account.stopped'],
        ] as const) {
          await mock.syncAnswer(page, 'sync_account', variant);
          await openSettings(page, 'sync');
          const section = page.getByTestId('sync-account');
          await expect(section.locator('p.state')).toHaveText(ts(lang, 'sync.account.stateTrial'));
          await expect(section).toContainText(ts(lang, key));
          await section.getByTestId('sync-account-retry').click();
          await expect(section).not.toContainText(ts(lang, key));
          await page.keyboard.press('Escape');
        }
      });

      test('present false reads the signed-out blurb, and the next sign-in refetches', async ({ page }) => {
        await openSample(page);
        await mock.syncAnswer(page, 'sync_account', 'signed_out');
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-signedout')).toBeVisible();
        await expect(page.getByTestId('sync-account')).toHaveCount(0);
        await mock.syncPush(page, 'keys-signed_out');
        await mock.syncPush(page, 'stop-held');
        await expect(page.getByTestId('sync-account').locator('p.state')).toHaveText(ts(lang, 'sync.account.stateReadOnly'));
      });

      test('a stale reply that lands after a re-sign-in is dropped, never resurrected', async ({ page }) => {
        await openSample(page);
        await mock.syncAnswer(page, 'sync_account', 'signed_out');
        await mock.syncHold(page, 'sync_account');
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await expect(page.getByTestId('sync-signedout')).toBeVisible();
        await mock.syncPush(page, 'stop-held');
        await expect(page.getByTestId('sync-account').locator('p.state')).toHaveText(ts(lang, 'sync.account.stateReadOnly'));
        const mark = await ipcMark(page);
        await mock.syncRelease(page);
        await expect(page.getByTestId('sync-account').locator('p.state')).toHaveText(ts(lang, 'sync.account.stateReadOnly'));
        await expect(page.getByTestId('sync-signedout')).toHaveCount(0);
        const calls = await callsSince(page, 'sync_account', mark);
        expect(calls.map((c) => (c.result as { present: boolean }).present)).toEqual([false, true]);
      });

      test('the snapshot view shows at once, even with the fetch in flight', async ({ page }) => {
        await openSample(page);
        await mock.syncHold(page, 'sync_account');
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-account');
        await expect(section.locator('p.state')).toHaveText(ts(lang, 'sync.account.stateTrial'));
        await expect(section).not.toContainText(ts(lang, 'sync.generic.loading'));
        await mock.syncRelease(page);
      });

      test('Loading reads while the fetch is in flight, never an invented date', async ({ page }) => {
        await openSample(page);
        await mock.syncHold(page, 'sync_account');
        await mock.syncPush(page, 'limits-quota');
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-account');
        await expect(section).toContainText(ts(lang, 'sync.generic.loading'));
        await expect(section).not.toContainText(ts(lang, 'sync.account.stateTrial'));
        await mock.syncRelease(page);
        await expect(section.locator('p.state')).toHaveText(ts(lang, 'sync.account.stateTrial'));
      });

      test('a rejected fetch reads unreachable, with a retry that lands', async ({ page, guard }) => {
        guard.allow(/sync_account rejected: .*"kind":"io"/);
        await openSample(page);
        await mock.syncAnswer(page, 'sync_account', 'reject');
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-account');
        await expect(section).toContainText(ts(lang, 'sync.generic.unreachable'));
        await section.getByTestId('sync-account-retry').click();
        await expect(section.locator('p.state')).toHaveText(ts(lang, 'sync.account.stateTrial'));
      });

      test('null kit: the neutral line and the Make-a-new-kit button', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-kit');
        await expect(section.getByRole('heading')).toHaveText(ts(lang, 'sync.kit.heading'));
        await expect(section).toContainText(ts(lang, 'sync.kit.none'));
        await expect(section.getByTestId('sync-kit-make')).toHaveText(ts(lang, 'sync.kit.makeNew'));
        expect(await axe(page, '[data-testid="sync-kit"]')).toEqual([]);
      });

      test('Keys row: the system keychain', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-keys');
        await expect(section.getByRole('heading')).toHaveText(ts(lang, 'sync.keys.heading'));
        await expect(section).toContainText(ts(lang, 'sync.keys.keychain'));
        expect(await axe(page, '[data-testid="sync-keys"]')).toEqual([]);
      });

      test('sizes: Book and History on this device', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-storage');
        await expect(section.getByRole('heading', { level: 4 })).toHaveText(ts(lang, 'sync.storage.heading'));
        await expect(section).toContainText(
          ts(lang, 'sync.storage.sizes', { book: '424.2 KB', history: '1 MB' }),
        );
        expect(await axe(page, '[data-testid="sync-storage"]')).toEqual([]);
      });

      test('one account fetch per open, none for the kit, keys, or sizes rows', async ({ page }) => {
        await openSample(page);
        const mark = await ipcMark(page);
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-account')).toContainText(ts(lang, 'sync.account.stateTrial'));
        await expect(page.getByTestId('sync-storage')).toContainText(ts(lang, 'sync.storage.heading'));
        expect(await callsSince(page, 'sync_account', mark)).toHaveLength(1);
      });

      test('a rejected sizes load reads unreachable, with a retry that lands', async ({ page, guard }) => {
        guard.allow(/sync_sizes rejected: .*"kind":"io"/);
        await openSample(page);
        await mock.syncAnswer(page, 'sync_sizes', 'reject');
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-storage');
        await expect(section).toContainText(ts(lang, 'sync.generic.unreachable'));
        await section.getByTestId('sync-storage-retry').click();
        await expect(section).toContainText(
          ts(lang, 'sync.storage.sizes', { book: '424.2 KB', history: '1 MB' }),
        );
      });
    });

    test.describe(`${lang} read_only`, () => {
      test.use({ mockConfig: { capabilities: { sync: true }, sync: { book: 'synced', account: 'read_only' }, settings: { locale: lang } } });

      test('read_only: paid time, no invented trial date, and the bigger usage', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-account');
        await expect(section.locator('p.state')).toHaveText(ts(lang, 'sync.account.stateReadOnly'));
        await expect(section).toContainText(ts(lang, 'sync.account.paidUntil', { day: day(lang)(PAID_UNTIL) }));
        await expect(section).toContainText(ts(lang, 'sync.account.deleteOn', { day: day(lang)(READ_ONLY_DELETE_ON) }));
        await expect(section).toContainText(
          ts(lang, 'sync.account.usage', { used: '1.2 KB', limit: '5 GB' }),
        );
        await expect(section).not.toContainText(ts(lang, 'sync.account.trialUntil', { day: '' }).slice(0, 8));
      });
    });

    test.describe(`${lang} kit pending`, () => {
      for (const theme of ['dark', 'light'] as const) {
        test.describe(theme, () => {
          test.use({
            mockConfig: {
              capabilities: { sync: true },
              sync: { book: 'synced', account: 'trial', kitPending: true },
              settings: theme === 'light' ? { locale: lang, theme: 'light' } : { locale: lang },
            },
          });

          test('pending: the gate, and no Make-a-new-kit button (3a-3)', async ({ page }) => {
            await openSample(page);
            await openSettings(page, 'sync');
            const section = page.getByTestId('sync-kit');
            await expect(section.getByTestId('sync-kit-gate')).toBeVisible();
            await expect(section.getByTestId('sync-kit-paper')).toBeVisible();
            await expect(section.getByTestId('sync-kit-make')).toHaveCount(0);
            expect(await axe(page, '[data-testid="sync-kit"]')).toEqual([]);
          });
        });
      }
    });

    test.describe(`${lang} kit saved`, () => {
      for (const theme of ['dark', 'light'] as const) {
        test.describe(theme, () => {
          test.use({
            mockConfig: {
              capabilities: { sync: true },
              sync: { book: 'synced', account: 'trial', kitSaved: true },
              settings: theme === 'light' ? { locale: lang, theme: 'light' } : { locale: lang },
            },
          });

          test('saved: the day it names, with the button', async ({ page }) => {
            await openSample(page);
            await openSettings(page, 'sync');
            const section = page.getByTestId('sync-kit');
            await expect(section).toContainText(ts(lang, 'sync.kit.savedOn', { day: isoDay(lang)('2027-01-15') }));
            await expect(section.getByTestId('sync-kit-make')).toHaveCount(1);
            expect(await axe(page, '[data-testid="sync-kit"]')).toEqual([]);
          });
        });
      }
    });

    test.describe(`${lang} prompt store`, () => {
      test.use({
        mockConfig: { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial', keysStore: 'prompt' }, settings: { locale: lang } },
      });

      test('Keys row: asked at each start', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-keys')).toContainText(ts(lang, 'sync.keys.prompt'));
      });
    });

    for (const [sizes, key, vars] of [
      ['no-book', 'sync.storage.bookUnknown', { history: '1 MB' }],
      ['no-history', 'sync.storage.localHistoryUnknown', { book: '424.2 KB' }],
      ['none', 'sync.storage.unknown', {}],
    ] as const) {
      test.describe(`${lang} sizes ${sizes}`, () => {
        for (const theme of ['dark', 'light'] as const) {
          test.describe(theme, () => {
            test.use({
              mockConfig: {
                capabilities: { sync: true },
                sync: { book: 'synced', account: 'trial', sizes },
                settings: theme === 'light' ? { locale: lang, theme: 'light' } : { locale: lang },
              },
            });

            test(`sizes ${sizes}: the unknown form, never "0 B"`, async ({ page }) => {
              await openSample(page);
              await openSettings(page, 'sync');
              const section = page.getByTestId('sync-storage');
              const local = section.getByTestId('sync-storage-local');
              await expect(local).toContainText(ts(lang, key, vars));
              await expect(local).not.toContainText('0 B');
              expect(await axe(page, '[data-testid="sync-storage"]')).toEqual([]);
            });
          });
        }
      });
    }

    test.describe(`${lang} stop 401`, () => {
      test.use({ mockConfig: { capabilities: { sync: true }, sync: { stop: '401' }, settings: { locale: lang } } });

      test('the stopped form alone, and the lane refused under it', async ({ page, guard }) => {
        guard.allow(/sync_devices rejected: .*"kind":"busy"/);
        guard.allow(/sync_billing rejected: .*"kind":"busy"/);
        guard.allow(/sync_books rejected: .*"kind":"busy"/);
        guard.allow(/sync_redeem rejected: .*"kind":"busy"/);
        guard.allow(/sync_portal_open rejected: .*"kind":"busy"/);
        await openSample(page);
        await openSettings(page, 'sync');
        const account = page.getByTestId('sync-account');
        await expect(account).toContainText(ts(lang, 'sync.account.stopped'));
        await expect(account.locator('p.state')).toHaveCount(0);
        await expect(page.getByTestId('sync-devices')).toContainText(ts(lang, 'sync.generic.unreachable'));
        await expect(page.getByTestId('sync-billing')).toContainText(ts(lang, 'sync.generic.unreachable'));
        const form = page.getByTestId('sync-redeem');
        await form.getByTestId('sync-redeem-code').fill('KALEM-VALID-1');
        await form.getByTestId('sync-redeem-go').click();
        await expect(form.getByTestId('sync-redeem-note')).toHaveText(ts(lang, 'sync.generic.unreachable'));
        await page.getByTestId('sync-portal-open').click();
        await expect(page.getByTestId('sync-billing-line')).toHaveText(ts(lang, 'sync.generic.unreachable'));
      });

      test('sign-out under a stop lands locally with the token unrevoked', async ({ page, guard }) => {
        guard.allow(/sync_devices rejected: .*"kind":"busy"/);
        guard.allow(/sync_billing rejected: .*"kind":"busy"/);
        guard.allow(/sync_books rejected: .*"kind":"busy"/);
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await expect(page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.signout.notRevoked') })).toBeVisible();
        await expect(page.getByTestId('sync-signedout')).toBeVisible();
      });
    });

    test.describe(`light ${lang}`, () => {
      test.use({ mockConfig: { ...SYNC_SEED, settings: { locale: lang, theme: 'light' } } });

      test('axe over the account blocks', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-account').locator('p.state')).toHaveText(ts(lang, 'sync.account.stateTrial'));
        await expect(page.getByTestId('sync-device-row')).toHaveCount(2);
        await expect(page.getByTestId('sync-billing-row')).toHaveCount(2);
        for (const section of ['sync-account', 'sync-kit', 'sync-devices', 'sync-billing', 'sync-storage', 'sync-keys', 'sync-signout']) {
          await expect(page.getByTestId(section)).toBeVisible();
          expect(await axe(page, `[data-testid="${section}"]`), section).toEqual([]);
        }
      });

      test('axe over the offline form under the rows', async ({ page }) => {
        await openSample(page);
        await mock.syncAnswer(page, 'sync_account', 'offline');
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-account');
        await expect(section.locator('p.state')).toHaveText(ts(lang, 'sync.account.stateTrial'));
        await expect(section).toContainText(ts(lang, 'sync.account.offline'));
        expect(await axe(page, '[data-testid="sync-account"]')).toEqual([]);
      });
    });
  }
});
