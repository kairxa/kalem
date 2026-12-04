import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { ts } from '../helpers/i18n';
import { callsSince, ipcMark, mock, timers } from '../helpers/ipc';
import { expectKitRequiresTypeBack, typeBack } from '../helpers/sync-kit';
import { openSample, openSettings } from '../helpers/ui';

const SIGNED_IN = { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial' } } as const;

test.describe('sync recover', () => {
  for (const lang of ['en', 'id'] as const) {
    test.describe(lang, () => {
      test.use({ mockConfig: { ...SIGNED_IN, settings: { locale: lang } } });

      test('begin with any key format and finish into a new kit gate', async ({ page, context }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-kit-make').click();
        const rotate = page.getByTestId('sync-rotate-sheet');
        await rotate.getByTestId('sync-password-field').fill('hujan-gerimis-pagi-42');
        await rotate.getByTestId('sync-password-action').click();
        await expect(page.getByTestId('sync-kit-paper')).toBeVisible();
        const oldKit = (await mock.syncKitText(page))!;
        await typeBack(page);
        await expect(page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.kit.savedToast') })).toBeVisible();
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await expect(page.getByTestId('sync-signedout')).toBeVisible();
        await page.getByTestId('sync-recover-open').click();
        const flow = page.getByTestId('sync-recover');
        const mark = await ipcMark(page);
        await flow.getByTestId('sync-recover-login').fill('layang-layang');
        await context.grantPermissions(['clipboard-read', 'clipboard-write']);
        const key = flow.getByTestId('sync-recover-key');
        for (const separator of ['-', ' ', '', '\n']) {
          const text = oldKit.replaceAll('-', separator);
          await page.evaluate((value) => navigator.clipboard.writeText(value), text);
          await key.fill('');
          await key.press('Control+v');
          await flow.getByTestId('sync-recover-continue').click();
          await expect(flow.getByTestId('sync-recover-password-head')).toBeFocused();
          if (separator !== '\n') await flow.getByTestId('sync-recover-back').click();
        }
        await expect(flow.getByTestId('sync-recover-password-head')).toBeVisible();
        await expect(flow.getByTestId('sync-recover-password-head')).toBeFocused();
        await expect(flow.getByTestId('sync-recover-pass-words-label')).toHaveText(ts(lang, 'sync.field.newPassword'));
        await expect(flow).toContainText(ts(lang, 'sync.recover.signedOutNote'));
        await expect(flow).toContainText(ts(lang, 'sync.password.noReset'));
        await expect(flow.getByTestId('sync-recover-pass-meter')).toHaveText(ts(lang, 'sync.strength.strong'));
        expect(await axe(page, '[data-testid="sync-recover"]')).toEqual([]);
        await flow.getByTestId('sync-recover-continue').click();
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
        await expect(page.getByTestId('sync-kit-gate')).toBeFocused();
        const fresh = await mock.syncKitText(page);
        expect(fresh).not.toBeNull();
        expect(fresh).not.toBe(oldKit);
        for (const call of await callsSince(page, 'sync_recover_begin', mark)) {
          expect(call.args).toEqual({ login: '[redacted]', recoveryKey: '[redacted]' });
        }
        for (const call of await callsSince(page, 'sync_recover_finish', mark)) {
          expect(call.args).toEqual({ newPassword: '[redacted]' });
        }
        const scores = await callsSince(page, 'sync_strength', mark);
        expect(scores.length).toBeGreaterThanOrEqual(1);
        for (const call of scores) {
          expect(call.args).toEqual({ login: '[redacted]', password: '[redacted]' });
        }
        await expectKitRequiresTypeBack(page, lang);
      });

      test('a typo and a miss read their lines, with no step taken', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await page.getByTestId('sync-recover-open').click();
        const flow = page.getByTestId('sync-recover');
        await flow.getByTestId('sync-recover-login').fill('layang-layang');
        await flow.getByTestId('sync-recover-key').fill('typo');
        await flow.getByTestId('sync-recover-continue').click();
        await expect(flow.getByTestId('sync-recover-line')).toHaveText(ts(lang, 'sync.recover.keyTypo'));
        await flow.getByTestId('sync-recover-key').fill('ZZZZ-ZZZZ-ZZZZ-ZZZZ-ZZZZ-ZZZZ-ZZZZ');
        await flow.getByTestId('sync-recover-continue').click();
        await expect(flow.getByTestId('sync-recover-line')).toHaveText(ts(lang, 'sync.flow.badLoginKey'));
        await expect(flow.getByTestId('sync-recover-heading')).toBeVisible();
      });

      test('an empty own password never finishes', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-kit-make').click();
        const rotate = page.getByTestId('sync-rotate-sheet');
        await rotate.getByTestId('sync-password-field').fill('hujan-gerimis-pagi-42');
        await rotate.getByTestId('sync-password-action').click();
        const oldKit = (await mock.syncKitText(page))!;
        await typeBack(page);
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await page.getByTestId('sync-recover-open').click();
        const flow = page.getByTestId('sync-recover');
        await flow.getByTestId('sync-recover-login').fill('layang-layang');
        await flow.getByTestId('sync-recover-key').fill(oldKit);
        await flow.getByTestId('sync-recover-continue').click();
        await expect(flow.getByTestId('sync-recover-password-head')).toBeVisible();
        await flow.getByTestId('sync-recover-pass-write-own').click();
        const mark = await ipcMark(page);
        await expect(flow.getByTestId('sync-recover-continue')).toHaveAttribute('aria-disabled', 'true');
        await flow.getByTestId('sync-recover-continue').click({ force: true });
        await expect(flow.getByTestId('sync-recover-line')).toHaveText(ts(lang, 'sync.strength.tooWeak'));
        await expect(flow.getByTestId('sync-recover-password-head')).toBeVisible();
        expect(await callsSince(page, 'sync_recover_finish', mark)).toHaveLength(0);
      });

      test('a double press on finish sends one call', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-kit-make').click();
        const rotate = page.getByTestId('sync-rotate-sheet');
        await rotate.getByTestId('sync-password-field').fill('hujan-gerimis-pagi-42');
        await rotate.getByTestId('sync-password-action').click();
        const oldKit = (await mock.syncKitText(page))!;
        await typeBack(page);
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await page.getByTestId('sync-recover-open').click();
        const flow = page.getByTestId('sync-recover');
        await flow.getByTestId('sync-recover-login').fill('layang-layang');
        await flow.getByTestId('sync-recover-key').fill(oldKit);
        await flow.getByTestId('sync-recover-continue').click();
        await expect(flow.getByTestId('sync-recover-password-head')).toBeVisible();
        await timers.hold(page, 'sync.strength');
        await flow.getByTestId('sync-recover-pass-write-own').click();
        await flow.getByTestId('sync-recover-pass-field').fill('hujan-gerimis-pagi-42');
        await mock.syncHold(page, 'sync_strength');
        const mark = await ipcMark(page);
        await flow.getByTestId('sync-recover-continue').click();
        await flow.getByTestId('sync-recover-continue').click();
        await mock.syncRelease(page);
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
        expect(await callsSince(page, 'sync_recover_finish', mark)).toHaveLength(1);
      });

      test('Back waits while beginning', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await page.getByTestId('sync-recover-open').click();
        const flow = page.getByTestId('sync-recover');
        await mock.syncHold(page, 'sync_recover_begin');
        await flow.getByTestId('sync-recover-login').fill('layang-layang');
        await flow.getByTestId('sync-recover-key').fill('AAAA-AAAA-AAAA-AAAA-AAAA-AAAA-AAAA');
        await flow.getByTestId('sync-recover-continue').click();
        await expect(flow).toContainText(ts(lang, 'sync.busy.checking'));
        await expect(flow.getByTestId('sync-recover-back')).toHaveAttribute('aria-disabled', 'true');
        await flow.getByTestId('sync-recover-back').click({ force: true });
        await expect(flow.getByTestId('sync-recover-heading')).toBeVisible();
        await mock.syncRelease(page);
        await expect(flow.getByTestId('sync-recover-line')).toHaveText(ts(lang, 'sync.flow.badLoginKey'));
      });

      test('a weak new password refuses on submit', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-kit-make').click();
        const rotate = page.getByTestId('sync-rotate-sheet');
        await rotate.getByTestId('sync-password-field').fill('hujan-gerimis-pagi-42');
        await rotate.getByTestId('sync-password-action').click();
        const oldKit = (await mock.syncKitText(page))!;
        await typeBack(page);
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await page.getByTestId('sync-recover-open').click();
        const flow = page.getByTestId('sync-recover');
        await flow.getByTestId('sync-recover-login').fill('layang-layang');
        await flow.getByTestId('sync-recover-key').fill(oldKit);
        await flow.getByTestId('sync-recover-continue').click();
        await expect(flow.getByTestId('sync-recover-password-head')).toBeVisible();
        await flow.getByTestId('sync-recover-pass-write-own').click();
        await flow.getByTestId('sync-recover-pass-field').fill('aa');
        await expect(flow.getByTestId('sync-recover-pass-meter')).toHaveText(ts(lang, 'sync.strength.weak'));
        await flow.getByTestId('sync-recover-continue').click();
        await expect(flow.getByTestId('sync-recover-line')).toHaveText(ts(lang, 'sync.strength.tooWeak'));
        await expect(flow.getByTestId('sync-recover-password-head')).toBeVisible();
      });

      test('a password refused behind the meter holds the password step, ticket kept', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-kit-make').click();
        const rotate = page.getByTestId('sync-rotate-sheet');
        await rotate.getByTestId('sync-password-field').fill('hujan-gerimis-pagi-42');
        await rotate.getByTestId('sync-password-action').click();
        const oldKit = (await mock.syncKitText(page))!;
        await typeBack(page);
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await page.getByTestId('sync-recover-open').click();
        const flow = page.getByTestId('sync-recover');
        await flow.getByTestId('sync-recover-login').fill('layang-layang');
        await flow.getByTestId('sync-recover-key').fill(oldKit);
        await flow.getByTestId('sync-recover-continue').click();
        await expect(flow.getByTestId('sync-recover-pass-meter')).toBeVisible();
        await mock.syncAnswer(page, 'sync_recover_finish', 'too_weak');
        await flow.getByTestId('sync-recover-continue').click();
        await expect(flow.getByTestId('sync-recover-line')).toHaveText(ts(lang, 'sync.strength.tooWeak'));
        await expect(flow.getByTestId('sync-recover-password-head')).toBeVisible();
        await flow.getByTestId('sync-recover-continue').click();
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
      });

      test('a spent ticket restarts the recovery with the key cleared', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-kit-make').click();
        const rotate = page.getByTestId('sync-rotate-sheet');
        await rotate.getByTestId('sync-password-field').fill('hujan-gerimis-pagi-42');
        await rotate.getByTestId('sync-password-action').click();
        const oldKit = (await mock.syncKitText(page))!;
        await typeBack(page);
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await page.getByTestId('sync-recover-open').click();
        const flow = page.getByTestId('sync-recover');
        await flow.getByTestId('sync-recover-login').fill('layang-layang');
        await flow.getByTestId('sync-recover-key').fill(oldKit);
        await flow.getByTestId('sync-recover-continue').click();
        await expect(flow.getByTestId('sync-recover-pass-meter')).toBeVisible();
        await mock.syncAnswer(page, 'sync_recover_finish', 'ticket');
        await flow.getByTestId('sync-recover-continue').click();
        await expect(flow.getByTestId('sync-recover-heading')).toBeVisible();
        await expect(flow.getByTestId('sync-recover-line')).toHaveText(ts(lang, 'sync.recover.ticketGone'));
        await expect(flow.getByTestId('sync-recover-key')).toHaveValue('');
        await expect(flow.getByTestId('sync-recover-login')).toHaveValue('layang-layang');
        await flow.getByTestId('sync-recover-key').fill(oldKit);
        await flow.getByTestId('sync-recover-continue').click();
        await expect(flow.getByTestId('sync-recover-password-head')).toBeVisible();
      });

      test('an unclear finish shows its line alone: no gate, no paper', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-kit-make').click();
        const rotate = page.getByTestId('sync-rotate-sheet');
        await rotate.getByTestId('sync-password-field').fill('hujan-gerimis-pagi-42');
        await rotate.getByTestId('sync-password-action').click();
        const oldKit = (await mock.syncKitText(page))!;
        await typeBack(page);
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await page.getByTestId('sync-recover-open').click();
        const flow = page.getByTestId('sync-recover');
        await flow.getByTestId('sync-recover-login').fill('layang-layang');
        await flow.getByTestId('sync-recover-key').fill(oldKit);
        await flow.getByTestId('sync-recover-continue').click();
        await expect(flow.getByTestId('sync-recover-pass-meter')).toBeVisible();
        await mock.syncAnswer(page, 'sync_recover_finish', 'unknown');
        await flow.getByTestId('sync-recover-continue').click();
        await expect(flow.getByTestId('sync-recover-line')).toHaveText(ts(lang, 'sync.recover.finishUnknown'));
        await expect(flow.getByTestId('sync-recover-line')).toHaveAttribute('role', 'alert');
        await expect(page.getByTestId('sync-kit-paper')).toHaveCount(0);
        await expect(page.getByTestId('sync-kit-gate')).toHaveCount(0);
        expect(await axe(page, '[data-testid="sync-recover"]')).toEqual([]);
        await flow.getByTestId('sync-recover-back').click();
        await page.getByTestId('sync-signin-open').click();
        const signin = page.getByTestId('sync-signin');
        await signin.getByTestId('sync-signin-login').fill('layang-layang');
        await signin.getByTestId('sync-signin-password').fill('abacus lantern harbour ferry tide');
        await signin.getByTestId('sync-signin-submit').click();
        await expect(page.getByTestId('sync-account')).toBeVisible();
        await expect(page.getByTestId('sync-kit')).toContainText(ts(lang, 'sync.kit.none'));
        await expect(page.getByTestId('sync-kit-gate')).toHaveCount(0);
      });

      test('failed begins map their kind', async ({ page, guard }) => {
        guard.allow(/sync_recover_begin rejected: .*"kind":"(busy|io|internal)"/);
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await page.getByTestId('sync-recover-open').click();
        const flow = page.getByTestId('sync-recover');
        await flow.getByTestId('sync-recover-login').fill('layang-layang');
        await flow.getByTestId('sync-recover-key').fill('AAAA-AAAA-AAAA-AAAA-AAAA-AAAA-AAAA');
        for (const [kind, key] of [
          ['busy', 'sync.flow.busy'],
          ['io', 'sync.flow.io'],
          ['internal', 'sync.generic.unreachable'],
        ] as const) {
          await mock.syncFail(page, 'sync_recover_begin', kind);
          await flow.getByTestId('sync-recover-continue').click();
          await expect(flow.getByTestId('sync-recover-line')).toHaveText(ts(lang, key));
        }
        await expect(flow.getByTestId('sync-recover-heading')).toBeVisible();
      });

      test('a refused or failed finish maps; unsaved keys open the sheet', async ({ page, guard }) => {
        guard.allow(/sync_recover_finish rejected: .*"kind":"(busy|io|internal)"/);
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-kit-make').click();
        const rotate = page.getByTestId('sync-rotate-sheet');
        await rotate.getByTestId('sync-password-field').fill('hujan-gerimis-pagi-42');
        await rotate.getByTestId('sync-password-action').click();
        const oldKit = (await mock.syncKitText(page))!;
        await typeBack(page);
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await page.getByTestId('sync-recover-open').click();
        const flow = page.getByTestId('sync-recover');
        await flow.getByTestId('sync-recover-login').fill('layang-layang');
        await flow.getByTestId('sync-recover-key').fill(oldKit);
        await flow.getByTestId('sync-recover-continue').click();
        await expect(flow.getByTestId('sync-recover-pass-meter')).toBeVisible();
        await mock.syncAnswer(page, 'sync_recover_finish', 'keys_unavailable');
        await flow.getByTestId('sync-recover-continue').click();
        await expect(flow.getByTestId('sync-recover-line')).toHaveText(ts(lang, 'sync.keys.unavailable'));
        for (const [kind, key] of [
          ['busy', 'sync.flow.busy'],
          ['io', 'sync.flow.io'],
          ['internal', 'sync.generic.unreachable'],
        ] as const) {
          await mock.syncFail(page, 'sync_recover_finish', kind);
          await flow.getByTestId('sync-recover-continue').click();
          await expect(flow.getByTestId('sync-recover-line')).toHaveText(ts(lang, key));
        }
        await mock.syncFailKeys(page, 1);
        await flow.getByTestId('sync-recover-continue').click();
        const sheet = page.getByTestId('sync-keys-sheet');
        await expect(sheet).toBeVisible();
        await expect(sheet).toContainText(ts(lang, 'sync.keys.giveUpSignup'));
        expect(await axe(page, '[data-testid="sync-keys-sheet"]')).toEqual([]);
        await sheet.getByTestId('sync-keys-retry').click();
        await expect(sheet).toHaveCount(0);
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
      });
    });

    test.describe(`light ${lang}`, () => {
      test.use({ mockConfig: { ...SIGNED_IN, settings: { locale: lang, theme: 'light' } } });

      test('axe over begin and the new password', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-kit-make').click();
        const rotate = page.getByTestId('sync-rotate-sheet');
        await rotate.getByTestId('sync-password-field').fill('hujan-gerimis-pagi-42');
        await rotate.getByTestId('sync-password-action').click();
        const oldKit = (await mock.syncKitText(page))!;
        await typeBack(page);
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await page.getByTestId('sync-recover-open').click();
        const flow = page.getByTestId('sync-recover');
        await expect(flow.getByTestId('sync-recover-heading')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-recover"]')).toEqual([]);
        await flow.getByTestId('sync-recover-login').fill('layang-layang');
        await flow.getByTestId('sync-recover-key').fill(oldKit);
        await flow.getByTestId('sync-recover-continue').click();
        await expect(flow.getByTestId('sync-recover-pass-meter')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-recover"]')).toEqual([]);
      });

      test('axe over the unclear end step', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-kit-make').click();
        const rotate = page.getByTestId('sync-rotate-sheet');
        await rotate.getByTestId('sync-password-field').fill('hujan-gerimis-pagi-42');
        await rotate.getByTestId('sync-password-action').click();
        const oldKit = (await mock.syncKitText(page))!;
        await typeBack(page);
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await page.getByTestId('sync-recover-open').click();
        const flow = page.getByTestId('sync-recover');
        await flow.getByTestId('sync-recover-login').fill('layang-layang');
        await flow.getByTestId('sync-recover-key').fill(oldKit);
        await flow.getByTestId('sync-recover-continue').click();
        await expect(flow.getByTestId('sync-recover-pass-meter')).toBeVisible();
        await mock.syncAnswer(page, 'sync_recover_finish', 'unknown');
        await flow.getByTestId('sync-recover-continue').click();
        await expect(flow.getByTestId('sync-recover-line')).toHaveText(ts(lang, 'sync.recover.finishUnknown'));
        expect(await axe(page, '[data-testid="sync-recover"]')).toEqual([]);
      });
    });
  }
});
