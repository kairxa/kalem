import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { ts } from '../helpers/i18n';
import { appCalls, callsSince, diskFile, ipcMark, mock, timers } from '../helpers/ipc';
import { openSample, openSettings } from '../helpers/ui';

const SIGNED_IN = { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial' } } as const;
const READ_ONLY = { capabilities: { sync: true }, sync: { book: 'synced', account: 'read_only' } } as const;

test.describe('sync password', () => {
  for (const lang of ['en', 'id'] as const) {
    test.describe(lang, () => {
      test.use({ mockConfig: { ...SIGNED_IN, settings: { locale: lang } } });

      test('a wrong current password refuses; the right one changes and toasts', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const mark = await ipcMark(page);
        await page.getByTestId('sync-password-change-open').click();
        const sheet = page.getByTestId('sync-password-sheet');
        await expect(sheet).toBeVisible();
        await expect(sheet.getByTestId('sync-password-current')).toBeFocused();
        expect(await axe(page, '[data-testid="sync-password-sheet"]')).toEqual([]);
        await sheet.getByTestId('sync-password-current').fill('salah-sandi-99');
        await sheet.getByTestId('sync-password-action').click();
        await expect(sheet.getByTestId('sync-password-line')).toHaveText(ts(lang, 'sync.flow.badPassword'));
        await expect(sheet).toContainText(ts(lang, 'sync.password.noReset'));
        await expect(sheet.getByTestId('sync-password-new-words-label')).toHaveText(ts(lang, 'sync.field.newPassword'));
        const currentShow = sheet.getByTestId('sync-password-show-current');
        expect(await currentShow.getAttribute('aria-controls')).toBe(
          await sheet.getByTestId('sync-password-current').getAttribute('id'),
        );
        await sheet.getByTestId('sync-password-current').fill('hujan-gerimis-pagi-42');
        await sheet.getByTestId('sync-password-action').click();
        await expect(sheet).toHaveCount(0);
        await expect(page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.passwordChange.done') })).toBeVisible();
        await expect(page.getByTestId('sync-password-change-open')).toBeFocused();
        const calls = await callsSince(page, 'sync_password_change', mark);
        expect(calls).toHaveLength(2);
        expect(calls[1].args).toEqual({
          currentPassword: '[redacted]',
          newPassword: '[redacted]',
          signOutOthers: false,
        });
        const scores = await callsSince(page, 'sync_strength', mark);
        expect(scores.length).toBeGreaterThanOrEqual(1);
        for (const call of scores) {
          expect(call.args).toEqual({ login: '[redacted]', password: '[redacted]' });
        }
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await page.getByTestId('sync-signin-open').click();
        const form = page.getByTestId('sync-signin');
        await form.getByTestId('sync-signin-login').fill('layang-layang');
        await form.getByTestId('sync-signin-password').fill('hujan-gerimis-pagi-42');
        await form.getByTestId('sync-signin-submit').click();
        await expect(form.getByTestId('sync-signin-line')).toHaveText(ts(lang, 'sync.flow.badLoginPassword'));
        await form.getByTestId('sync-signin-password').fill('abacus lantern harbour ferry tide');
        await form.getByTestId('sync-signin-submit').click();
        await expect(page.getByTestId('sync-account')).toBeVisible();
      });

      test('an empty new password never changes: the action waits, a press sends nothing', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-password-change-open').click();
        const sheet = page.getByTestId('sync-password-sheet');
        await expect(sheet).toBeVisible();
        const mark = await ipcMark(page);
        await sheet.getByTestId('sync-password-current').fill('hujan-gerimis-pagi-42');
        await sheet.getByTestId('sync-password-new-write-own').click();
        await expect(sheet.getByTestId('sync-password-new-field')).toBeVisible();
        await expect(sheet.getByTestId('sync-password-action')).toHaveAttribute('aria-disabled', 'true');
        await sheet.getByTestId('sync-password-action').click({ force: true });
        await expect(sheet).toBeVisible();
        expect(await callsSince(page, 'sync_password_change', mark)).toHaveLength(0);
      });

      test('a new password the scorer cannot score refuses with no call', async ({ page, guard }) => {
        guard.allow(/sync_strength rejected: .*"kind":"io"/);
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-password-change-open').click();
        const sheet = page.getByTestId('sync-password-sheet');
        await expect(sheet.getByTestId('sync-password-new-words')).toBeVisible();
        await timers.hold(page, 'sync.strength');
        const mark = await ipcMark(page);
        await sheet.getByTestId('sync-password-current').fill('hujan-gerimis-pagi-42');
        await sheet.getByTestId('sync-password-new-write-own').click();
        await sheet.getByTestId('sync-password-new-field').fill('lentera malam hari tenang-desc');
        await mock.syncFail(page, 'sync_strength', 'io');
        await mock.syncFail(page, 'sync_strength', 'io');
        await sheet.getByTestId('sync-password-action').click();
        await expect(sheet.getByTestId('sync-password-line')).toHaveText(ts(lang, 'sync.strength.tooWeak'));
        expect(await callsSince(page, 'sync_password_change', mark)).toHaveLength(0);
      });

      test('sign-out-others crosses as checked; a weak new password refuses', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-password-change-open').click();
        const sheet = page.getByTestId('sync-password-sheet');
        const mark = await ipcMark(page);
        await sheet.getByTestId('sync-password-current').fill('hujan-gerimis-pagi-42');
        await sheet.getByTestId('sync-password-new-write-own').click();
        await sheet.getByTestId('sync-password-new-field').fill('aa');
        await expect(sheet.getByTestId('sync-password-new-meter')).toHaveText(ts(lang, 'sync.strength.weak'));
        await sheet.getByTestId('sync-password-action').click();
        await expect(sheet.getByTestId('sync-password-line')).toHaveText(ts(lang, 'sync.strength.tooWeak'));
        expect(await callsSince(page, 'sync_password_change', mark)).toHaveLength(0);
        await sheet.getByTestId('sync-password-new-field').fill('lentera malam hari tenang-desc');
        await sheet.getByTestId('sync-password-others').check();
        await expect(sheet).toContainText(ts(lang, 'sync.passwordChange.signOutNote'));
        await sheet.getByTestId('sync-password-action').click();
        await expect(sheet).toHaveCount(0);
        const calls = await callsSince(page, 'sync_password_change', mark);
        expect(calls).toHaveLength(1);
        expect(calls[0].args).toMatchObject({ signOutOthers: true });
      });

      test('a new password too close to the login refuses behind the meter', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-password-change-open').click();
        const sheet = page.getByTestId('sync-password-sheet');
        const mark = await ipcMark(page);
        await sheet.getByTestId('sync-password-current').fill('hujan-gerimis-pagi-42');
        await sheet.getByTestId('sync-password-new-write-own').click();
        await sheet.getByTestId('sync-password-new-field').fill('layang-layang 123');
        await expect(sheet.getByTestId('sync-password-new-meter')).toHaveText(ts(lang, 'sync.strength.strong'));
        await sheet.getByTestId('sync-password-action').click();
        await expect(sheet.getByTestId('sync-password-line')).toHaveText(ts(lang, 'sync.flow.tooCloseToLogin'));
        expect(await callsSince(page, 'sync_password_change', mark)).toHaveLength(1);
      });

      test('a refused or failed change maps its kind', async ({ page, guard }) => {
        guard.allow(/sync_password_change rejected: .*"kind":"(busy|io|internal)"/);
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-password-change-open').click();
        const sheet = page.getByTestId('sync-password-sheet');
        await sheet.getByTestId('sync-password-current').fill('hujan-gerimis-pagi-42');
        await mock.syncAnswer(page, 'sync_password_change', 'kdf_refused');
        await sheet.getByTestId('sync-password-action').click();
        await expect(sheet.getByTestId('sync-password-line')).toHaveText(ts(lang, 'sync.flow.kdfRefused'));
        await mock.syncAnswer(page, 'sync_password_change', 'keys_unavailable');
        await sheet.getByTestId('sync-password-action').click();
        await expect(sheet.getByTestId('sync-password-line')).toHaveText(ts(lang, 'sync.keys.unavailable'));
        for (const [kind, key] of [
          ['busy', 'sync.flow.busy'],
          ['io', 'sync.flow.io'],
          ['internal', 'sync.generic.unreachable'],
        ] as const) {
          await mock.syncFail(page, 'sync_password_change', kind);
          await sheet.getByTestId('sync-password-action').click();
          await expect(sheet.getByTestId('sync-password-line')).toHaveText(ts(lang, key));
        }
      });

      test('Esc and Cancel close the sheet with nothing sent, blank on reopen', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const opener = page.getByTestId('sync-password-change-open');
        const mark = await ipcMark(page);
        await opener.click();
        await expect(page.getByTestId('sync-password-sheet')).toBeVisible();
        await page.getByTestId('sync-password-current').fill('hujan-gerimis-pagi-42');
        await page.keyboard.press('Escape');
        await expect(page.getByTestId('sync-password-sheet')).toHaveCount(0);
        await expect(opener).toBeFocused();
        await opener.click();
        await page.getByTestId('sync-password-cancel').click();
        await expect(page.getByTestId('sync-password-sheet')).toHaveCount(0);
        await expect(opener).toBeFocused();
        expect(await callsSince(page, 'sync_password_change', mark)).toHaveLength(0);
        await opener.click();
        await expect(page.getByTestId('sync-password-current')).toHaveValue('');
        await expect(page.getByTestId('sync-password-new-words')).toBeVisible();
      });

      test('delete asks, refuses wrong, and deletes right with the books untouched', async ({ page }) => {
        const u = await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-delete-open').click();
        const sheet = page.getByTestId('sync-delete-sheet');
        await expect(sheet).toBeVisible();
        await expect(sheet).toContainText(ts(lang, 'sync.delete.body'));
        await expect(sheet).toContainText(ts(lang, 'sync.delete.ask'));
        await expect(sheet.getByText(ts(lang, 'sync.delete.onlyInSync'))).toHaveCount(0);
        await expect(sheet.getByTestId('sync-password-action')).toHaveClass(/danger/);
        const described = ((await sheet.getAttribute('aria-describedby')) ?? '').split(' ');
        expect(described.length).toBeGreaterThanOrEqual(2);
        expect(await sheet.evaluate((el, id) => el.querySelector(`#${CSS.escape(id)}`)?.textContent, described[0]!)).toContain(
          ts(lang, 'sync.delete.body'),
        );
        const show = sheet.getByTestId('sync-password-show');
        expect(await show.getAttribute('aria-controls')).toBe(await sheet.getByTestId('sync-password-field').getAttribute('id'));
        expect(await axe(page, '[data-testid="sync-delete-sheet"]')).toEqual([]);
        const mark = await ipcMark(page);
        const before = await diskFile(page, '/Platform at Dusk.md');
        expect(before?.length).toBeGreaterThan(0);
        await sheet.getByTestId('sync-password-field').fill('salah-sandi-99');
        await sheet.getByTestId('sync-password-action').click();
        await expect(sheet.getByTestId('sync-password-line')).toHaveText(ts(lang, 'sync.flow.badPassword'));
        await sheet.getByTestId('sync-password-field').fill('hujan-gerimis-pagi-42');
        await sheet.getByTestId('sync-password-action').click();
        await expect(sheet).toHaveCount(0);
        await expect(page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.delete.done') })).toBeVisible();
        await expect(page.getByTestId('sync-signedout')).toBeVisible();
        await expect(page.locator('#sync-settings-heading')).toBeFocused();
        const calls = await callsSince(page, 'sync_account_delete', mark);
        expect(calls).toHaveLength(2);
        expect(calls[1].args).toEqual({ password: '[redacted]' });
        expect(await diskFile(page, '/Platform at Dusk.md')).toBe(before);
        const rest = (await appCalls(page, mark)).map((c) => c.cmd);
        expect(rest).not.toContain('project_close');
        expect(rest).not.toContain('sync_disable');
        await page.keyboard.press('Escape');
        await expect(u.node('Platform at Dusk')).toBeVisible();
      });

      test('a refused or failed delete maps its kind', async ({ page, guard }) => {
        guard.allow(/sync_account_delete rejected: .*"kind":"(busy|io|internal)"/);
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-delete-open').click();
        const sheet = page.getByTestId('sync-delete-sheet');
        await sheet.getByTestId('sync-password-field').fill('hujan-gerimis-pagi-42');
        await mock.syncAnswer(page, 'sync_account_delete', 'kdf_refused');
        await sheet.getByTestId('sync-password-action').click();
        await expect(sheet.getByTestId('sync-password-line')).toHaveText(ts(lang, 'sync.flow.kdfRefused'));
        await mock.syncAnswer(page, 'sync_account_delete', 'keys_unavailable');
        await sheet.getByTestId('sync-password-action').click();
        await expect(sheet.getByTestId('sync-password-line')).toHaveText(ts(lang, 'sync.keys.unavailable'));
        for (const [kind, key] of [
          ['busy', 'sync.flow.busy'],
          ['io', 'sync.flow.io'],
          ['internal', 'sync.generic.unreachable'],
        ] as const) {
          await mock.syncFail(page, 'sync_account_delete', kind);
          await sheet.getByTestId('sync-password-action').click();
          await expect(sheet.getByTestId('sync-password-line')).toHaveText(ts(lang, key));
        }
      });
    });

    test.describe(`${lang} vaults`, () => {
      test.use({ mockConfig: { ...READ_ONLY, settings: { locale: lang } } });

      test('with vaults on the account the sheet names the only-in-Sync case', async ({ page, guard }) => {
        guard.allow(/sync_devices rejected: .*"kind":"busy"/);
        guard.allow(/sync_billing rejected: .*"kind":"busy"/);
        guard.allow(/sync_books rejected: .*"kind":"busy"/);
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-delete-open').click();
        const sheet = page.getByTestId('sync-delete-sheet');
        await expect(sheet).toBeVisible();
        await expect(sheet).toContainText(ts(lang, 'sync.delete.onlyInSync'));
        await sheet.getByTestId('sync-password-cancel').click();
        await expect(sheet).toHaveCount(0);
      });

      test('with the view unknown the sheet warns anyway', async ({ page, guard }) => {
        guard.allow(/sync_devices rejected: .*"kind":"busy"/);
        guard.allow(/sync_billing rejected: .*"kind":"busy"/);
        guard.allow(/sync_books rejected: .*"kind":"busy"/);
        await openSample(page);
        await mock.syncPush(page, 'stop-401');
        await openSettings(page, 'sync');
        await page.getByTestId('sync-delete-open').click();
        const sheet = page.getByTestId('sync-delete-sheet');
        await expect(sheet).toBeVisible();
        await expect(sheet).toContainText(ts(lang, 'sync.delete.onlyInSync'));
        await sheet.getByTestId('sync-password-cancel').click();
        await expect(sheet).toHaveCount(0);
      });
    });

    test.describe(`light ${lang}`, () => {
      test.use({ mockConfig: { ...SIGNED_IN, settings: { locale: lang, theme: 'light' } } });

      test('axe over the change and delete sheets', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-password-change-open').click();
        await expect(page.getByTestId('sync-password-sheet')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-password-sheet"]')).toEqual([]);
        await page.getByTestId('sync-password-cancel').click();
        await page.getByTestId('sync-delete-open').click();
        await expect(page.getByTestId('sync-delete-sheet')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-delete-sheet"]')).toEqual([]);
      });
    });
  }
});
