import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { ts } from '../helpers/i18n';
import { callsSince, ipcMark, mock } from '../helpers/ipc';
import { openSample, openSettings } from '../helpers/ui';

const SYNC_SEED = { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial' } } as const;

test.describe('sync signout', () => {
  for (const lang of ['en', 'id'] as const) {
    test.describe(lang, () => {
      test.use({ mockConfig: { ...SYNC_SEED, settings: { locale: lang } } });

      test('the confirm names what stays, never everything; Cancel signs nothing out', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-signout');
        const mark = await ipcMark(page);
        const button = section.getByTestId('sync-signout-button');
        await button.click();
        const sheet = page.getByTestId('confirm-sheet');
        await expect(sheet.getByTestId('confirm-title')).toHaveText(ts(lang, 'sync.signout.title'));
        await expect(sheet.getByTestId('confirm-note')).toHaveText(ts(lang, 'sync.signout.note'));
        await expect(sheet.getByTestId('confirm-ok')).toHaveText(ts(lang, 'sync.signout.button'));
        await expect(sheet.getByTestId('confirm-ok')).not.toHaveClass(/danger/);
        expect(await axe(page, '[data-testid="confirm-sheet"]')).toEqual([]);
        await sheet.getByTestId('confirm-cancel').click();
        await expect(page.getByTestId('sync-account')).toBeVisible();
        expect(await callsSince(page, 'sync_signout', mark)).toHaveLength(0);
        await expect(button).toBeFocused();
        expect(await axe(page, '[data-testid="sync-signout"]')).toEqual([]);
      });

      test('Esc closes the confirm with nothing sent, and returns the focus', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-signout');
        const button = section.getByTestId('sync-signout-button');
        const mark = await ipcMark(page);
        await button.click();
        await expect(page.getByTestId('confirm-sheet')).toBeVisible();
        await page.keyboard.press('Escape');
        await expect(page.getByTestId('confirm-sheet')).toHaveCount(0);
        expect(await callsSince(page, 'sync_signout', mark)).toHaveLength(0);
        await expect(button).toBeFocused();
      });

      test('sign-out toasts done and shows the signed-out page', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const mark = await ipcMark(page);
        await page.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        const toast = page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.signout.done') });
        await expect(toast).toBeVisible();
        await expect(page.getByTestId('sync-signedout')).toBeVisible();
        await expect(page.getByTestId('sync-signedout')).toContainText(ts(lang, 'sync.signedOut.line1'));
        expect(await callsSince(page, 'sync_signout', mark)).toHaveLength(1);
        await expect(page.locator('#sync-settings-heading')).toBeFocused();
      });

      test('not revoked names the other device; keys left names the keychain; both stack', async ({ page }) => {
        await openSample(page);
        for (const [arm, text] of [
          ['not_revoked', ts(lang, 'sync.signout.notRevoked')],
          ['keys_left', ts(lang, 'sync.signout.keysLeft')],
          ['not_revoked_keys_left', `${ts(lang, 'sync.signout.notRevoked')} ${ts(lang, 'sync.signout.keysLeftClause')}`],
        ] as const) {
          await mock.syncAnswer(page, 'sync_signout', arm);
          await openSettings(page, 'sync');
          await page.getByTestId('sync-signout-button').click();
          await page.getByTestId('confirm-ok').click();
          await expect(page.getByTestId('toast').filter({ hasText: text })).toBeVisible();
          await expect(page.getByTestId('sync-signedout')).toBeVisible();
          await page.keyboard.press('Escape');
          await mock.syncPush(page, 'synced');
        }
      });

      test('keys_unavailable and a rejection read inline, still signed in', async ({ page, guard }) => {
        guard.allow(/sync_signout rejected: .*"kind":"busy"/);
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-signout');
        await mock.syncAnswer(page, 'sync_signout', 'keys_unavailable');
        await section.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await expect(section.getByTestId('sync-signout-line')).toHaveText(ts(lang, 'sync.keys.unavailable'));
        await expect(page.getByTestId('sync-account')).toBeVisible();
        await mock.syncAnswer(page, 'sync_signout', 'reject');
        await section.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await expect(section.getByTestId('sync-signout-line')).toHaveText(ts(lang, 'sync.generic.unreachable'));
        await expect(page.getByTestId('sync-account')).toBeVisible();
      });

      test('Signing out reads under the button; a second press while busy asks nothing', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-signout');
        const mark = await ipcMark(page);
        const announce = section.getByTestId('sync-signout-announce');
        await expect(announce).toHaveText('');
        await mock.syncHold(page, 'sync_signout');
        await section.getByTestId('sync-signout-button').click();
        await page.getByTestId('confirm-ok').click();
        await expect(section).toContainText(ts(lang, 'sync.busy.signingOut'));
        await expect(announce).toContainText(ts(lang, 'sync.busy.signingOut'));
        await section.getByTestId('sync-signout-button').click({ force: true });
        await expect(page.getByTestId('confirm-sheet')).toHaveCount(0);
        await mock.syncRelease(page);
        await expect(page.getByTestId('sync-signedout')).toBeVisible();
        expect(await callsSince(page, 'sync_signout', mark)).toHaveLength(1);
      });
    });

    test.describe(`${lang} kit pending`, () => {
      test.use({
        mockConfig: { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial', kitPending: true }, settings: { locale: lang } },
      });

      test('a kit pending shows the one line and jumps to the gate, with no confirm and no call', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-signout');
        const mark = await ipcMark(page);
        await section.getByTestId('sync-signout-button').click();
        await expect(section.getByTestId('sync-signout-line')).toHaveText(ts(lang, 'sync.signout.kitPending'));
        await expect(page.getByTestId('confirm-sheet')).toHaveCount(0);
        expect(await callsSince(page, 'sync_signout', mark)).toHaveLength(0);
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
        await expect(page.getByTestId('sync-kit-gate')).toBeFocused();
        await expect(page.getByTestId('sync-account')).toBeVisible();
      });
    });

    test.describe(`light ${lang}`, () => {
      test.use({ mockConfig: { ...SYNC_SEED, settings: { locale: lang, theme: 'light' } } });

      test('axe over sign-out', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-signout-button')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-signout"]')).toEqual([]);
      });

      test('axe over the sign-out confirm', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signout-button').click();
        await expect(page.getByTestId('confirm-sheet')).toBeVisible();
        expect(await axe(page, '[data-testid="confirm-sheet"]')).toEqual([]);
      });
    });
  }
});
