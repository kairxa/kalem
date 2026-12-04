import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { ts } from '../helpers/i18n';
import { callsSince, ipcMark, mock, timers, waitForIpc } from '../helpers/ipc';
import { typeBack } from '../helpers/sync-kit';
import { openSample, openSettings } from '../helpers/ui';

const FLOW = { capabilities: { sync: true } } as const;
const SIGNED_IN = { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial' } } as const;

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

test.describe('sync signin', () => {
  test.describe('worker startup', () => {
    test.use({ mockConfig: { ...FLOW, sync: { run: 'off', offReason: 'not_started' } } });

    test('sign-in opens only after the worker is running', async ({ page }) => {
      await openSample(page);
      await waitForIpc(page, 'sync_status');
      await openSettings(page, 'sync');
      const settings = page.getByTestId('settings-sync');
      await expect(settings).toBeVisible();
      await expect(settings.getByTestId('sync-signin-open')).toHaveCount(0);

      await mock.syncPush(page, 'keys-signed_out');
      await settings.getByTestId('sync-signin-open').click();
      await expect(settings.getByTestId('sync-signin')).toBeVisible();
    });
  });

  for (const lang of ['en', 'id'] as const) {
    test.describe(lang, () => {
      test.use({ mockConfig: { ...FLOW, settings: { locale: lang } } });

      test('a wrong password refuses; the right one signs in, redacted', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const up = page.getByTestId('sync-signup');
        await up.getByTestId('sync-signup-continue').click();
        await up.getByTestId('sync-signup-username').fill('bunga-rampai');
        await up.getByTestId('sync-signup-continue').click();
        await expect(up.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await up.getByTestId('sync-signup-continue').click();
        await up.getByTestId('sync-signup-continue').click();
        await expect(up.getByTestId('sync-signup-waiting')).toBeVisible();
        await mock.syncPassChallenge(page);
        await timers.flush(page, 'sync.challengePoll');
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
        await typeBack(page);
        await expect(page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.kit.savedToast') })).toBeVisible();
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await expect(page.getByTestId('sync-signedout')).toBeVisible();
        await page.getByTestId('sync-signin-open').click();
        const form = page.getByTestId('sync-signin');
        const mark = await ipcMark(page);
        await form.getByTestId('sync-signin-login').fill('bunga-rampai');
        await form.getByTestId('sync-signin-password').fill('salah-sandi-99');
        await form.getByTestId('sync-signin-submit').click();
        await expect(form.getByTestId('sync-signin-line')).toHaveText(ts(lang, 'sync.flow.badLoginPassword'));
        expect(await axe(page, '[data-testid="sync-signedout"]')).toEqual([]);
        await form.getByTestId('sync-signin-password').fill('abacus lantern harbour ferry tide');
        await form.getByTestId('sync-signin-submit').click();
        await expect(page.getByTestId('sync-account')).toBeVisible();
        await expect(page.locator('#sync-settings-heading')).toBeFocused();
        for (const call of await callsSince(page, 'sync_signin', mark)) {
          expect(call.args).toEqual({ login: '[redacted]', password: '[redacted]' });
        }
      });

      test('a spaced number signs in stripped', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const up = page.getByTestId('sync-signup');
        await up.getByTestId('sync-signup-continue').click();
        await up.getByTestId('sync-signup-number-kind').check();
        const number = (await up.getByTestId('sync-signup-number').textContent())!;
        await up.getByTestId('sync-signup-continue').click();
        await expect(up.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await up.getByTestId('sync-signup-continue').click();
        await up.getByTestId('sync-signup-continue').click();
        await expect(up.getByTestId('sync-signup-waiting')).toBeVisible();
        await mock.syncPassChallenge(page);
        await timers.flush(page, 'sync.challengePoll');
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
        await typeBack(page);
        await expect(page.getByTestId('sync-account')).toBeVisible();
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await expect(page.getByTestId('sync-signedout')).toBeVisible();
        await page.getByTestId('sync-signin-open').click();
        const form = page.getByTestId('sync-signin');
        await form.getByTestId('sync-signin-login').fill(number);
        await form.getByTestId('sync-signin-password').fill('abacus lantern harbour ferry tide');
        await form.getByTestId('sync-signin-submit').click();
        await expect(page.getByTestId('sync-account')).toBeVisible();
      });

      test('the recover entry opens the recovery flow', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signin-open').click();
        const form = page.getByTestId('sync-signin');
        await expect(form.getByTestId('sync-signin-login')).toBeFocused();
        const show = form.getByTestId('sync-signin-show');
        expect(await show.getAttribute('aria-controls')).toBe(await form.getByTestId('sync-signin-password').getAttribute('id'));
        const showFor = await show.getAttribute('aria-describedby');
        expect(await form.evaluate((el, id) => el.querySelector(`#${CSS.escape(id!)}`)?.textContent, showFor)).toContain(
          ts(lang, 'sync.field.password'),
        );
        await expect(form.getByTestId('sync-signin-recover')).toHaveText(ts(lang, 'sync.signin.recover'));
        await form.getByTestId('sync-signin-back').click();
        await expect(page.getByTestId('sync-signin-open')).toBeFocused();
        await page.getByTestId('sync-signin-open').click();
        await form.getByTestId('sync-signin-recover').click();
        await expect(page.getByTestId('sync-recover-heading')).toBeVisible();
        await expect(page.getByTestId('sync-recover-heading')).toBeFocused();
      });
    });

    test.describe(`${lang} limit`, () => {
      test.use({ mockConfig: { ...FLOW, settings: { locale: lang } } });

      test('at the limit the picker replaces with one id and no second password', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signin-open').click();
        const form = page.getByTestId('sync-signin');
        const mark = await ipcMark(page);
        await form.getByTestId('sync-signin-login').fill('limit-reader');
        await form.getByTestId('sync-signin-password').fill('hujan-deras-malam-43');
        await form.getByTestId('sync-signin-submit').click();
        const sheet = page.getByTestId('sync-limit-sheet');
        await expect(sheet).toBeVisible();
        await expect(sheet.getByTestId('sync-limit-heading')).toHaveText(ts(lang, 'sync.limit.heading'));
        await expect(sheet).toContainText(ts(lang, 'sync.limit.line'));
        const rows = sheet.getByTestId('sync-limit-row');
        await expect(rows).toHaveCount(2);
        await expect(rows.first()).toContainText(
          ts(lang, 'sync.devices.detail', {
            platform: ts(lang, 'sync.devices.platformLinux'),
            added: isoDay(lang)('2027-01-04'),
            seen: isoDay(lang)('2027-01-05'),
          }),
        );
        expect(await axe(page, '[data-testid="sync-limit-sheet"]')).toEqual([]);
        await expect(sheet.getByTestId('sync-limit-replace')).toHaveAttribute('aria-disabled', 'true');
        await sheet.getByTestId('sync-limit-replace').click({ force: true });
        await expect(sheet).toBeVisible();
        expect(await callsSince(page, 'sync_signin_replace', mark)).toHaveLength(0);
        await rows.nth(1).getByTestId('sync-limit-pick').check();
        await sheet.getByTestId('sync-limit-replace').click();
        await expect(sheet).toHaveCount(0);
        await expect(page.getByTestId('sync-account')).toBeVisible();
        const replace = await callsSince(page, 'sync_signin_replace', mark);
        expect(replace).toHaveLength(1);
        expect(Object.keys(replace[0].args ?? {})).toEqual(['id']);
      });

      test('Cancel abandons the replace with nothing sent, and returns the focus', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signin-open').click();
        const form = page.getByTestId('sync-signin');
        const mark = await ipcMark(page);
        await form.getByTestId('sync-signin-login').fill('limit-reader');
        await form.getByTestId('sync-signin-password').fill('hujan-deras-malam-43');
        await form.getByTestId('sync-signin-submit').click();
        const sheet = page.getByTestId('sync-limit-sheet');
        await expect(sheet).toBeVisible();
        await sheet.getByTestId('sync-limit-cancel').click();
        await expect(sheet).toHaveCount(0);
        await expect(form.getByTestId('sync-signin-submit')).toBeFocused();
        expect(await callsSince(page, 'sync_signin_replace', mark)).toHaveLength(0);
        await form.getByTestId('sync-signin-submit').click();
        await expect(sheet).toBeVisible();
        await page.keyboard.press('Escape');
        await expect(sheet).toHaveCount(0);
        expect(await callsSince(page, 'sync_signin_replace', mark)).toHaveLength(0);
      });

      test('an expired hold reads sign in again', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signin-open').click();
        const form = page.getByTestId('sync-signin');
        await form.getByTestId('sync-signin-login').fill('limit-reader');
        await form.getByTestId('sync-signin-password').fill('hujan-deras-malam-43');
        await form.getByTestId('sync-signin-submit').click();
        const sheet = page.getByTestId('sync-limit-sheet');
        await expect(sheet).toBeVisible();
        await sheet.getByTestId('sync-limit-pick').first().check();
        await mock.syncExpireLimit(page);
        await sheet.getByTestId('sync-limit-replace').click();
        await expect(sheet).toHaveCount(0);
        await expect(form.getByTestId('sync-signin-line')).toHaveText(ts(lang, 'sync.signin.limitExpired'));
      });

      test('a fresh list mid-pick restarts the question, with no second password', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signin-open').click();
        const form = page.getByTestId('sync-signin');
        const mark = await ipcMark(page);
        await form.getByTestId('sync-signin-login').fill('limit-reader');
        await form.getByTestId('sync-signin-password').fill('hujan-deras-malam-43');
        await form.getByTestId('sync-signin-submit').click();
        const sheet = page.getByTestId('sync-limit-sheet');
        await expect(sheet).toBeVisible();
        await expect(sheet.getByTestId('sync-limit-row')).toHaveCount(2);
        await sheet.getByTestId('sync-limit-pick').first().check();
        await mock.syncAnswer(page, 'sync_signin_replace', 'device_limit');
        await sheet.getByTestId('sync-limit-replace').click();
        await expect(sheet.getByTestId('sync-limit-row')).toHaveCount(1);
        await expect(sheet.getByTestId('sync-limit-replace')).toHaveAttribute('aria-disabled', 'true');
        await sheet.getByTestId('sync-limit-pick').check();
        await sheet.getByTestId('sync-limit-replace').click();
        await expect(sheet).toHaveCount(0);
        await expect(page.getByTestId('sync-account')).toBeVisible();
        expect(await callsSince(page, 'sync_signin', mark)).toHaveLength(1);
        expect(await callsSince(page, 'sync_signin_replace', mark)).toHaveLength(2);
      });
    });

    test.describe(`${lang} keys`, () => {
      test.use({ mockConfig: { ...SIGNED_IN, settings: { locale: lang } } });

      test('refused and failed sign-ins read their lines', async ({ page, guard }) => {
        guard.allow(/sync_signin rejected: .*"kind":"(busy|io|internal)"/);
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await expect(page.getByTestId('sync-signedout')).toBeVisible();
        await page.getByTestId('sync-signin-open').click();
        const form = page.getByTestId('sync-signin');
        await form.getByTestId('sync-signin-login').fill('layang-layang');
        await form.getByTestId('sync-signin-password').fill('hujan-gerimis-pagi-42');
        await mock.syncAnswer(page, 'sync_signin', 'kdf_refused');
        await form.getByTestId('sync-signin-submit').click();
        await expect(form.getByTestId('sync-signin-line')).toHaveText(ts(lang, 'sync.flow.kdfRefused'));
        await mock.syncAnswer(page, 'sync_signin', 'keys_unavailable');
        await form.getByTestId('sync-signin-submit').click();
        await expect(form.getByTestId('sync-signin-line')).toHaveText(ts(lang, 'sync.keys.unavailable'));
        for (const [kind, key] of [
          ['busy', 'sync.flow.busy'],
          ['io', 'sync.flow.io'],
          ['internal', 'sync.generic.unreachable'],
        ] as const) {
          await mock.syncFail(page, 'sync_signin', kind);
          await form.getByTestId('sync-signin-submit').click();
          await expect(form.getByTestId('sync-signin-line')).toHaveText(ts(lang, key));
        }
        await expect(page.getByTestId('sync-signedout')).toBeVisible();
      });

      test('a second submit while busy sends one call', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await page.getByTestId('sync-signin-open').click();
        const form = page.getByTestId('sync-signin');
        const mark = await ipcMark(page);
        await mock.syncHold(page, 'sync_signin');
        await form.getByTestId('sync-signin-login').fill('layang-layang');
        await form.getByTestId('sync-signin-password').fill('hujan-gerimis-pagi-42');
        await form.getByTestId('sync-signin-submit').click();
        await expect(form).toContainText(ts(lang, 'sync.busy.signingIn'));
        await form.getByTestId('sync-signin-submit').click({ force: true });
        await mock.syncRelease(page);
        await expect(page.getByTestId('sync-account')).toBeVisible();
        expect(await callsSince(page, 'sync_signin', mark)).toHaveLength(1);
      });

      test('Back and the recover entry wait while signing in', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await page.getByTestId('sync-signin-open').click();
        const form = page.getByTestId('sync-signin');
        await mock.syncHold(page, 'sync_signin');
        await form.getByTestId('sync-signin-login').fill('layang-layang');
        await form.getByTestId('sync-signin-password').fill('hujan-gerimis-pagi-42');
        await form.getByTestId('sync-signin-submit').click();
        await expect(form).toContainText(ts(lang, 'sync.busy.signingIn'));
        await expect(form.getByTestId('sync-signin-back')).toHaveAttribute('aria-disabled', 'true');
        await expect(form.getByTestId('sync-signin-recover')).toHaveAttribute('aria-disabled', 'true');
        await form.getByTestId('sync-signin-back').click({ force: true });
        await form.getByTestId('sync-signin-recover').click({ force: true });
        await expect(form.getByTestId('sync-signin-login')).toBeVisible();
        await expect(page.getByTestId('sync-recover-heading')).toHaveCount(0);
        await mock.syncRelease(page);
        await expect(page.getByTestId('sync-account')).toBeVisible();
      });

      test("unsaved keys open the sheet with the sign-in form; retry lands, discard doesn't orphan", async ({
        page,
      }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await expect(page.getByTestId('sync-signedout')).toBeVisible();
        await page.getByTestId('sync-signin-open').click();
        const form = page.getByTestId('sync-signin');
        await form.getByTestId('sync-signin-login').fill('layang-layang');
        await form.getByTestId('sync-signin-password').fill('hujan-gerimis-pagi-42');
        await mock.syncFailKeys(page, 1);
        await form.getByTestId('sync-signin-submit').click();
        const sheet = page.getByTestId('sync-keys-sheet');
        await expect(sheet).toBeVisible();
        await expect(sheet).toContainText(ts(lang, 'sync.keys.giveUpSignin'));
        await sheet.getByTestId('sync-keys-retry').click();
        await expect(sheet).toHaveCount(0);
        await expect(page.getByTestId('sync-account')).toBeVisible();
        await expect(page.getByTestId('sync-kit-gate')).toHaveCount(0);
        await expect(page.getByTestId('sync-kit')).toContainText(ts(lang, 'sync.kit.none'));
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await page.getByTestId('sync-signin-open').click();
        await form.getByTestId('sync-signin-login').fill('layang-layang');
        await form.getByTestId('sync-signin-password').fill('hujan-gerimis-pagi-42');
        await mock.syncFailKeys(page, 1);
        await form.getByTestId('sync-signin-submit').click();
        await expect(sheet).toBeVisible();
        await sheet.getByTestId('sync-keys-giveup').click();
        await expect(sheet).toHaveCount(0);
        await expect(form.getByTestId('sync-signin-line')).toHaveText(ts(lang, 'sync.keys.discarded'));
      });

      test('a hold raised after its form unmounted still shows its sheet on reopen', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await page.getByTestId('sync-signin-open').click();
        const form = page.getByTestId('sync-signin');
        await mock.syncHold(page, 'sync_signin');
        await mock.syncFailKeys(page, 1);
        await form.getByTestId('sync-signin-login').fill('layang-layang');
        await form.getByTestId('sync-signin-password').fill('hujan-gerimis-pagi-42');
        await form.getByTestId('sync-signin-submit').click();
        await expect(form).toContainText(ts(lang, 'sync.busy.signingIn'));
        await page.keyboard.press('Escape');
        await expect(page.getByTestId('settings-sync')).toHaveCount(0);
        await mock.syncRelease(page);
        await openSettings(page, 'sync');
        const sheet = page.getByTestId('sync-keys-sheet');
        await expect(sheet).toBeVisible();
        await expect(sheet.getByTestId('sync-keys-retry')).toBeVisible();
        await expect(sheet.getByTestId('sync-keys-giveup')).toBeVisible();
        await sheet.getByTestId('sync-keys-retry').click();
        await expect(sheet).toHaveCount(0);
        await expect(page.getByTestId('sync-account')).toBeVisible();
        await expect(page.getByTestId('sync-kit-gate')).toHaveCount(0);
      });
    });

    test.describe(`${lang} 401`, () => {
      test.use({ mockConfig: { ...FLOW, settings: { locale: lang } } });

      test('the 401 screen signs in under its line, with no Back and no recover entry', async ({ page, guard }) => {
        guard.allow(/sync_devices rejected: .*"kind":"busy"/);
        guard.allow(/sync_billing rejected: .*"kind":"busy"/);
        guard.allow(/sync_books rejected: .*"kind":"busy"/);
        await openSample(page);
        await mock.syncPush(page, 'stop-401');
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-stop-auth');
        await expect(section).toContainText(ts(lang, 'sync.stop.authScreen'));
        const form = section.getByTestId('sync-signin');
        await expect(form.getByTestId('sync-signin-login')).toBeVisible();
        await expect(form.getByTestId('sync-signin-back')).toHaveCount(0);
        await expect(form.getByTestId('sync-signin-recover')).toHaveCount(0);
        await form.getByTestId('sync-signin-login').fill('layang-layang');
        await form.getByTestId('sync-signin-password').fill('hujan-gerimis-pagi-42');
        await form.getByTestId('sync-signin-submit').click();
        await expect(page.getByTestId('sync-account')).toBeVisible();
        await expect(page.locator('#sync-settings-heading')).toBeFocused();
        expect(await axe(page, '[data-testid="sync-stop-auth"]')).toEqual([]);
      });

      test('the deleted screen keeps the form under the day it names', async ({ page, guard }) => {
        guard.allow(/sync_devices rejected: .*"kind":"busy"/);
        guard.allow(/sync_billing rejected: .*"kind":"busy"/);
        guard.allow(/sync_books rejected: .*"kind":"busy"/);
        await openSample(page);
        await mock.syncPush(page, 'stop-401-deleted');
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-stop-auth');
        await expect(section.getByTestId('sync-signin-login')).toBeVisible();
        await expect(section.getByTestId('sync-signin-submit')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-stop-auth"]')).toEqual([]);
      });
    });

    test.describe(`light ${lang}`, () => {
      test.use({ mockConfig: { ...FLOW, settings: { locale: lang, theme: 'light' } } });

      test('axe over the form and the picker', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signin-open').click();
        const form = page.getByTestId('sync-signin');
        await expect(form.getByTestId('sync-signin-login')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-signedout"]')).toEqual([]);
        await form.getByTestId('sync-signin-login').fill('limit-reader');
        await form.getByTestId('sync-signin-password').fill('hujan-deras-malam-43');
        await form.getByTestId('sync-signin-submit').click();
        await expect(page.getByTestId('sync-limit-sheet')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-limit-sheet"]')).toEqual([]);
      });
    });

    test.describe(`light ${lang} keys`, () => {
      test.use({ mockConfig: { ...SIGNED_IN, settings: { locale: lang, theme: 'light' } } });

      test('axe over the keys sheet in the sign-in form', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await page.getByTestId('sync-signin-open').click();
        const form = page.getByTestId('sync-signin');
        await form.getByTestId('sync-signin-login').fill('layang-layang');
        await form.getByTestId('sync-signin-password').fill('hujan-gerimis-pagi-42');
        await mock.syncFailKeys(page, 1);
        await form.getByTestId('sync-signin-submit').click();
        await expect(page.getByTestId('sync-keys-sheet')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-keys-sheet"]')).toEqual([]);
      });
    });
  }
});
