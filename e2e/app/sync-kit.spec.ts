import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { ts } from '../helpers/i18n';
import { callsSince, ipcMark, mock } from '../helpers/ipc';
import { expectKitRequiresTypeBack, requestedKitGroup, typeBack } from '../helpers/sync-kit';
import { expectNoKitLeak } from '../helpers/kit-leak';
import { openSample, openScene, openSettings, ui } from '../helpers/ui';

const PENDING = {
  capabilities: { sync: true },
  sync: { book: 'synced', account: 'trial', kitPending: true },
} as const;
const SIGNED_IN = { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial' } } as const;

for (const theme of ['dark', 'light'] as const) {
  test.describe(`Make a new kit in ${theme}`, () => {
    test.use({ mockConfig: { ...SIGNED_IN, settings: { locale: 'en', theme } } });

    for (const platform of ['desktop', 'android'] as const) {
      test(`the kit sheet leaves space above its actions on ${platform}`, async ({ page }) => {
        if (platform === 'android') await page.setViewportSize({ width: 360, height: 800 });
        await openSample(page);
        const root = page.locator('html');
        await expect(root).toHaveAttribute('data-theme', theme);
        if (platform === 'android') await root.evaluate((el) => el.setAttribute('data-platform', 'android'));
        await openSettings(page, 'sync');
        await page.getByTestId('sync-kit-make').click();
        const sheet = page.getByTestId('sync-rotate-sheet');
        await expect(sheet.getByTestId('sync-password-field')).toBeFocused();
        const actions = sheet.locator('.sheet-actions');
        const { actual, standard } = await actions.evaluate((el) => {
          const fieldRow = el.parentElement!.querySelector('.row')!;
          return {
            actual: el.getBoundingClientRect().top - fieldRow.getBoundingClientRect().bottom,
            standard: parseFloat(getComputedStyle(el).columnGap),
          };
        });
        expect(standard).toBeGreaterThan(0);
        expect(actual).toBeCloseTo(standard);
        await expect(sheet.getByTestId('sync-password-action')).toBeInViewport();
      });
    }
  });
}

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

test.describe('sync kit', () => {
  for (const lang of ['en', 'id'] as const) {
    test.describe(lang, () => {
      test.use({ mockConfig: { ...PENDING, settings: { locale: lang } } });

      test('restart with a kit pending re-offers it; Show the kit lands on the gate', async ({ page }) => {
        await openSample(page);
        const toast = page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.kit.unsaved') });
        await expect(toast).toBeVisible();
        await expect(toast.getByTestId('toast-action')).toHaveText(ts(lang, 'sync.kit.showAction'));
        await toast.getByTestId('toast-action').click();
        await expect(page.getByTestId('settings-sync')).toBeVisible();
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
        await expect(page.getByTestId('sync-kit-gate')).toBeFocused();
        await expect(page.getByTestId('sync-kit-paper')).toBeVisible();
        expect(/^[0-9A-Z]{4}(?:-[0-9A-Z]{4}){6}$/.test(await page.getByTestId('sync-kit-key').innerText())).toBe(true);
        await expect(page.getByTestId('sync-kit-warning')).toHaveText(ts(lang, 'sync.kit.gateWarning'));
        await expectNoKitLeak(page, (await mock.syncKitText(page))!);
        expect(await axe(page, '[data-testid="sync-kit"]')).toEqual([]);
        await expectKitRequiresTypeBack(page, lang);
      });

      test('the offer waits while Settings › Sync shows the gate, and returns on close', async ({ page }) => {
        await openSample(page);
        const toast = page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.kit.unsaved') });
        await expect(toast).toBeVisible();
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
        await expect(toast).toHaveCount(0);
        await page.keyboard.press('Escape');
        await expect(page.getByTestId('settings-sync')).toHaveCount(0);
        await expect(page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.kit.unsaved') })).toBeVisible();
      });

      test('Show the kit blocked by a modal asks nothing of a later gate', async ({ page }) => {
        await openSample(page);
        await openScene(page, 'Platform at Dusk');
        const toast = page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.kit.unsaved') });
        await expect(toast).toBeVisible();
        await page.keyboard.press('Control+Shift+S');
        await expect(ui(page).snapshotSheet).toBeVisible();
        await toast.getByTestId('toast-action').click({ force: true });
        await expect(page.getByTestId('settings-sync')).toHaveCount(0);
        await ui(page).snapshotTitle.click();
        await page.keyboard.press('Escape');
        await expect(ui(page).snapshotSheet).toBeHidden();
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
        await expect(page.getByTestId('sync-kit-gate')).not.toBeFocused();
      });

      test('Show the kit from another Settings page switches to the gate', async ({ page }) => {
        await openSample(page);
        const toast = page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.kit.unsaved') });
        await expect(toast).toBeVisible();
        await openSettings(page, 'general');
        await expect(toast).toBeVisible();
        await toast.getByTestId('toast-action').click();
        await expect(page.getByTestId('settings-sync')).toBeVisible();
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
        await expect(page.getByTestId('sync-kit-gate')).toBeFocused();
      });

      test('closing Settings with the kit still pending re-raises the offer', async ({ page }) => {
        await openSample(page);
        const toast = page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.kit.unsaved') });
        await expect(toast).toBeVisible();
        await toast.getByTestId('toast-dismiss').click();
        await expect(toast).toHaveCount(0);
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
        await page.keyboard.press('Escape');
        await expect(page.getByTestId('settings-sync')).toHaveCount(0);
        await expect(page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.kit.unsaved') })).toBeVisible();
      });

      test('typing back the wrong group refuses; the right group saves the kit', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
        const { index, groups } = await requestedKitGroup(page);
        const field = page.getByTestId('sync-kit-typeback');
        await expect(field).toHaveAccessibleName(ts(lang, 'sync.kit.typeGroup', { n: index + 1 }));
        await expect(field).toHaveAccessibleDescription(ts(lang, 'sync.kit.typeHint'));
        await expect(page.getByText(ts(lang, 'sync.kit.typeHint'), { exact: true })).toBeVisible();
        const wrong = groups.find((group) => group !== groups[index]);
        expect(wrong !== undefined).toBe(true);
        await field.fill(wrong!);
        await field.press('Enter');
        const gate = page.getByTestId('sync-kit');
        await expect(gate.getByTestId('sync-kit-line')).toHaveText(ts(lang, 'sync.kit.groupMismatch'));
        await expect(page.getByTestId('sync-kit-paper')).toBeVisible();
        const typed = [...groups[index].toLowerCase().replaceAll('0', 'o').replaceAll('1', 'l')].join(' - ');
        await field.fill(typed);
        await expect(gate.getByTestId('sync-kit-gate')).toBeVisible();
        await field.press('Enter');
        await expect(page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.kit.savedToast') })).toBeVisible();
        await expect(page.getByTestId('sync-kit-gate')).toHaveCount(0);
        await expect(gate).toContainText(ts(lang, 'sync.kit.savedOn', { day: isoDay(lang)('2027-01-15') }));
      });

      test('Save asks where, writes through Rust, and toasts the name; a cancel sends nothing', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-kit-paper')).toBeVisible();
        await expect(page.getByTestId('sync-kit-save-warning')).toHaveText(ts(lang, 'sync.kit.saveWarning'));
        const mark = await ipcMark(page);
        await mock.dialog(page, null);
        await page.getByTestId('sync-kit-save').click();
        await expect(page.getByTestId('sync-kit-paper')).toBeVisible();
        expect(await callsSince(page, 'sync_kit_save', mark)).toHaveLength(0);
        expect(await mock.syncSavedKits(page)).toEqual([]);
        await mock.dialog(page, '/tmp/kit-rampai.txt');
        await page.getByTestId('sync-kit-save').click();
        await expect(page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.kit.fileSaved', { name: 'kit-rampai.txt' }) })).toBeVisible();
        const dialogs = await callsSince(page, 'plugin:dialog|save', mark);
        expect(dialogs.length).toBeGreaterThanOrEqual(1);
        for (const d of dialogs) {
          const args = d.args as { options?: { defaultPath?: unknown }; defaultPath?: unknown };
          expect(args.options?.defaultPath ?? args.defaultPath).toBeUndefined();
        }
        expect(await callsSince(page, 'sync_kit_save', mark)).toHaveLength(1);
        expect(await mock.syncSavedKits(page)).toEqual([{ path: '/tmp/kit-rampai.txt' }]);
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
        await expectNoKitLeak(page, (await mock.syncKitText(page))!);
        const print = page.getByTestId('sync-kit-print');
        await expect(print).toHaveText(ts(lang, 'sync.kit.print'));
        await page.evaluate(() => {
          (window as unknown as { __printed?: boolean }).__printed = false;
          window.print = () => {
            (window as unknown as { __printed?: boolean }).__printed = true;
          };
        });
        await print.click();
        await expect
          .poll(() => page.evaluate(() => (window as unknown as { __printed?: boolean }).__printed))
          .toBe(true);
      });

      test('the displayed, copied, and printed key match the dashed kit', async ({ page, context }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-kit-paper')).toBeVisible();
        const expected = (await mock.syncKitText(page))!;
        const key = page.getByTestId('sync-kit-key');
        expect((await key.innerText()) === expected).toBe(true);
        await context.grantPermissions(['clipboard-read', 'clipboard-write']);
        await key.evaluate((el) => {
          const selection = window.getSelection()!;
          const range = document.createRange();
          range.selectNodeContents(el);
          selection.removeAllRanges();
          selection.addRange(range);
        });
        await page.keyboard.press('Control+c');
        await expect.poll(() => page.evaluate(async (dashed) => (await navigator.clipboard.readText()) === dashed, expected)).toBe(true);
        await page.evaluate(() => {
          document.documentElement.dataset.glass = 'on';
        });
        const sheet = page.locator('[data-chrome="sheet"]').first();
        await expect.poll(() => sheet.evaluate((el) => getComputedStyle(el).backdropFilter)).not.toBe('none');
        await page.evaluate(() => {
          window.print = () => {};
        });
        await page.getByTestId('sync-kit-print').click();
        await expect(page.locator('body.print-kit')).toHaveCount(1);
        await page.emulateMedia({ media: 'print' });
        await expect(page.getByTestId('sync-kit-paper')).toBeVisible();
        await expect(key).toBeVisible();
        expect((await key.innerText()) === expected).toBe(true);
        await expect(page.locator('#sync-settings-heading')).toBeHidden();
        await expect.poll(() => sheet.evaluate((el) => getComputedStyle(el).backdropFilter)).toBe('none');
        await expect.poll(() => sheet.evaluate((el) => getComputedStyle(el).overflowY)).toBe('visible');
      });

      test('a save that fails reads its line, and the kit stays waiting', async ({ page, guard }) => {
        guard.allow(/sync_kit_save rejected: .*"kind":"io"/);
        await openSample(page);
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-kit-paper')).toBeVisible();
        await mock.dialog(page, '/tmp/kit-rampai.txt');
        await mock.syncFail(page, 'sync_kit_save', 'io');
        await page.getByTestId('sync-kit-save').click();
        await expect(page.getByTestId('sync-kit-save-line')).toHaveText(ts(lang, 'sync.kit.saveFailed'));
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
      });

      test('nothing waiting, unreadable, and unconfirmed kits read their lines', async ({ page, guard }) => {
        guard.allow(/sync_kit rejected: .*"kind":"io"/);
        await openSample(page);
        await mock.syncAnswer(page, 'sync_kit', 'none');
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
        await expect(page.getByTestId('sync-kit-line')).toHaveText(ts(lang, 'sync.kit.noneWaiting'));
        await expect(page.getByTestId('sync-kit-paper')).toHaveCount(0);
        await page.keyboard.press('Escape');
        await mock.syncFail(page, 'sync_kit', 'io');
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-kit-line')).toHaveText(ts(lang, 'sync.kit.readFailed'));
        await page.getByTestId('sync-kit-retry').click();
        await expect(page.getByTestId('sync-kit-paper')).toBeVisible();
        await page.keyboard.press('Escape');
        await mock.syncAnswer(page, 'sync_kit', 'unconfirmed');
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-kit-line')).toHaveText(ts(lang, 'sync.kit.unconfirmed'));
        await expect(page.getByTestId('sync-kit-make')).toHaveText(ts(lang, 'sync.kit.makeNew'));
        await expect(page.getByTestId('sync-kit-paper')).toHaveCount(0);
      });

      test('a confirm that fails keeps the gate with its line', async ({ page, guard }) => {
        guard.allow(/sync_kit_done rejected: .*"kind":"io"/);
        await openSample(page);
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
        await mock.syncFail(page, 'sync_kit_done', 'io');
        await typeBack(page);
        await expect(page.getByTestId('sync-kit-line')).toHaveText(ts(lang, 'sync.kit.confirmFailed'));
        const field = page.getByTestId('sync-kit-typeback');
        await expect(field).toBeFocused();
        await expect(field).not.toHaveValue('');
        await field.press('Enter');
        await expect(page.getByTestId('toast').filter({ hasText: ts(lang, 'sync.kit.savedToast') })).toBeVisible();
      });

      test('rotating with a kit waiting reads save-first', async ({ page }) => {
        await openSample(page);
        await mock.syncAnswer(page, 'sync_kit', 'unconfirmed');
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-kit-line')).toHaveText(ts(lang, 'sync.kit.unconfirmed'));
        await page.getByTestId('sync-kit-make').click();
        const sheet = page.getByTestId('sync-rotate-sheet');
        await sheet.getByTestId('sync-password-field').fill('hujan-gerimis-pagi-42');
        await sheet.getByTestId('sync-password-action').click();
        await expect(sheet.getByTestId('sync-password-line')).toHaveText(ts(lang, 'sync.rotate.pending'));
        await sheet.getByTestId('sync-password-cancel').click();
        await expect(page.getByTestId('sync-kit-line')).toHaveText(ts(lang, 'sync.kit.unconfirmed'));
        await expect(page.getByTestId('sync-kit-paper')).toHaveCount(0);
      });
    });

    test.describe(`${lang} signed in`, () => {
      test.use({ mockConfig: { ...SIGNED_IN, settings: { locale: lang } } });

      test('Make a new kit: the wrong password refuses, the right one gates the new kit', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const block = page.getByTestId('sync-kit');
        const mark = await ipcMark(page);
        await block.getByTestId('sync-kit-make').click();
        const sheet = page.getByTestId('sync-rotate-sheet');
        await expect(sheet).toBeVisible();
        await expect(sheet.getByTestId('sync-password-field')).toBeFocused();
        expect(await axe(page, '[data-testid="sync-rotate-sheet"]')).toEqual([]);
        const before = await mock.syncKitText(page);
        await sheet.getByTestId('sync-password-field').fill('salah-sandi-99');
        await sheet.getByTestId('sync-password-action').click();
        await expect(sheet.getByTestId('sync-password-line')).toHaveText(ts(lang, 'sync.flow.badPassword'));
        await sheet.getByTestId('sync-password-field').fill('hujan-gerimis-pagi-42');
        await sheet.getByTestId('sync-password-action').click();
        await expect(sheet).toHaveCount(0);
        expect((await callsSince(page, 'sync_recovery_rotate', mark)).map((c) => c.args)).toEqual([
          { password: '[redacted]' },
          { password: '[redacted]' },
        ]);
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
        await expect(page.getByTestId('sync-kit-gate')).toBeFocused();
        const after = await mock.syncKitText(page);
        expect(after).not.toBeNull();
        expect(after).not.toBe(before);
        await expectNoKitLeak(page, after!);
        await expectKitRequiresTypeBack(page, lang);
      });

      test('Esc and Cancel close the sheet with nothing sent, and return the focus', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const block = page.getByTestId('sync-kit');
        const mark = await ipcMark(page);
        const opener = block.getByTestId('sync-kit-make');
        await opener.click();
        await expect(page.getByTestId('sync-rotate-sheet')).toBeVisible();
        await page.keyboard.press('Escape');
        await expect(page.getByTestId('sync-rotate-sheet')).toHaveCount(0);
        await expect(opener).toBeFocused();
        await opener.click();
        await page.getByTestId('sync-password-cancel').click();
        await expect(page.getByTestId('sync-rotate-sheet')).toHaveCount(0);
        await expect(opener).toBeFocused();
        expect(await callsSince(page, 'sync_recovery_rotate', mark)).toHaveLength(0);
        await opener.click();
        await expect(page.getByTestId('sync-password-field')).toHaveValue('');
      });

      test('an unclear remake keeps the new kit offered with its line', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-kit-make').click();
        const sheet = page.getByTestId('sync-rotate-sheet');
        await expect(sheet).toBeVisible();
        await mock.syncAnswer(page, 'sync_recovery_rotate', 'unknown');
        await sheet.getByTestId('sync-password-field').fill('hujan-gerimis-pagi-42');
        await sheet.getByTestId('sync-password-action').click();
        await expect(sheet.getByTestId('sync-password-line')).toHaveText(ts(lang, 'sync.rotate.unknown'));
        await sheet.getByTestId('sync-password-cancel').click();
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
        await expect(page.getByTestId('sync-kit-paper')).toBeVisible();
      });

      test('a refused or failed rotate maps its kind', async ({ page, guard }) => {
        guard.allow(/sync_recovery_rotate rejected: .*"kind":"(busy|io|internal)"/);
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-kit-make').click();
        const sheet = page.getByTestId('sync-rotate-sheet');
        await expect(sheet).toBeVisible();
        for (const [kind, key] of [
          ['busy', 'sync.flow.busy'],
          ['io', 'sync.flow.io'],
          ['internal', 'sync.generic.unreachable'],
        ] as const) {
          await mock.syncFail(page, 'sync_recovery_rotate', kind);
          await sheet.getByTestId('sync-password-field').fill('hujan-gerimis-pagi-42');
          await sheet.getByTestId('sync-password-action').click();
          await expect(sheet.getByTestId('sync-password-line')).toHaveText(ts(lang, key));
        }
        await sheet.getByTestId('sync-password-action').click();
        await expect(sheet).toHaveCount(0);
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
      });
    });

    test.describe(`light ${lang}`, () => {
      test.use({ mockConfig: { ...PENDING, settings: { locale: lang, theme: 'light' } } });

      test('axe over the gate', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-kit"]')).toEqual([]);
      });
    });

    test.describe(`light ${lang} signed in`, () => {
      test.use({ mockConfig: { ...SIGNED_IN, settings: { locale: lang, theme: 'light' } } });

      test('axe over the rotate sheet', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-kit-make').click();
        await expect(page.getByTestId('sync-rotate-sheet')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-rotate-sheet"]')).toEqual([]);
      });
    });
  }
});
