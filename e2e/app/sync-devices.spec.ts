import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { ts } from '../helpers/i18n';
import { callsSince, ipcMark, mock } from '../helpers/ipc';
import { openSample, openSettings } from '../helpers/ui';

const SYNC_SEED = { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial' } } as const;

const THIS_LABEL = 'Harbour desk';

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

test.describe('sync devices', () => {
  for (const lang of ['en', 'id'] as const) {
    test.describe(lang, () => {
      test.use({ mockConfig: { ...SYNC_SEED, settings: { locale: lang } } });

      test('rows: This device marked, the unnamed fallback, and the detail lines', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-devices');
        await expect(section.getByRole('heading')).toHaveText(ts(lang, 'sync.devices.heading'));
        const rows = section.getByTestId('sync-device-row');
        await expect(rows).toHaveCount(2);
        const mine = rows.filter({ hasText: THIS_LABEL });
        await expect(mine).toContainText(ts(lang, 'sync.devices.thisDevice'));
        await expect(mine).toContainText(
          ts(lang, 'sync.devices.detail', {
            platform: ts(lang, 'sync.devices.platformLinux'),
            added: isoDay(lang)('2027-01-04'),
            seen: isoDay(lang)('2027-01-05'),
          }),
        );
        const other = rows.filter({ hasText: ts(lang, 'sync.devices.unnamed') });
        await expect(other).toHaveCount(1);
        await expect(other).toContainText(ts(lang, 'sync.devices.platformWindows'));
        const nameId = await mine.locator('p.name').getAttribute('id');
        await expect(mine.getByTestId('sync-device-rename')).toHaveAttribute('aria-describedby', nameId!);
        await expect(mine.getByTestId('sync-device-remove')).toHaveAttribute('aria-describedby', nameId!);
        expect(await axe(page, '[data-testid="sync-devices"]')).toEqual([]);
      });

      test('rename sends the row id with the new label, then shows it', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-devices');
        const row = section.getByTestId('sync-device-row').filter({ hasText: THIS_LABEL });
        const mark = await ipcMark(page);
        await row.getByTestId('sync-device-rename').click();
        await expect(row.getByTestId('sync-device-input')).toBeFocused();
        await row.getByTestId('sync-device-input').fill('Harbour laptop');
        await row.getByTestId('sync-device-save').click();
        const renamed = section.getByTestId('sync-device-row').filter({ hasText: 'Harbour laptop' });
        await expect(renamed).toBeVisible();
        const calls = await callsSince(page, 'sync_device_label', mark);
        expect(calls).toHaveLength(1);
        const listed = await callsSince(page, 'sync_devices', 0);
        const thisId = (listed[0].result as { devices: { id: string; this: boolean }[] }).devices.find((d) => d.this)!.id;
        expect(await mock.syncNamedCalls(page, 'sync_device_label')).toEqual([{ id: thisId, label: 'Harbour laptop' }]);
        await expect(renamed.getByTestId('sync-device-rename')).toBeFocused();
      });

      test('an emptied label saves and reads Unnamed, never blank', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-devices');
        const row = section.getByTestId('sync-device-row').filter({ hasText: THIS_LABEL });
        const id = await row.getAttribute('data-id');
        const mark = await ipcMark(page);
        await row.getByTestId('sync-device-rename').click();
        await row.getByTestId('sync-device-input').fill('');
        await row.getByTestId('sync-device-save').click();
        const calls = await callsSince(page, 'sync_device_label', mark);
        expect(calls).toHaveLength(1);
        expect(await mock.syncNamedCalls(page, 'sync_device_label')).toEqual([{ id, label: '' }]);
        const renamed = section.locator(`[data-testid="sync-device-row"][data-id="${id}"]`);
        await expect(renamed.locator('p.name')).toHaveText(ts(lang, 'sync.devices.unnamed'));
      });

      test('a label typed during the save is not written: the row shows the sent text', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-devices');
        const row = section.getByTestId('sync-device-row').filter({ hasText: THIS_LABEL });
        await row.getByTestId('sync-device-rename').click();
        await row.getByTestId('sync-device-input').fill('Harbour laptop');
        await mock.syncHold(page, 'sync_device_label');
        await row.getByTestId('sync-device-save').click();
        await expect(row).toContainText(ts(lang, 'sync.busy.saving'));
        await expect(row.getByTestId('sync-device-input')).toHaveAttribute('readonly', '');
        await row.getByTestId('sync-device-input').pressSequentially(' 2', { delay: 10 });
        await mock.syncRelease(page);
        await expect(section.getByTestId('sync-device-row').filter({ hasText: 'Harbour laptop' })).toBeVisible();
        await expect(section).not.toContainText('Harbour laptop 2');
      });

      test('a save that lands after another edit opened writes its own row and leaves the new edit', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-devices');
        const mine = section.getByTestId('sync-device-row').filter({ hasText: THIS_LABEL });
        const other = section.getByTestId('sync-device-row').filter({ hasText: ts(lang, 'sync.devices.unnamed') });
        await mine.getByTestId('sync-device-rename').click();
        await mine.getByTestId('sync-device-input').fill('Harbour laptop');
        await mock.syncHold(page, 'sync_device_label');
        await mine.getByTestId('sync-device-save').click();
        await expect(mine).toContainText(ts(lang, 'sync.busy.saving'));
        await other.getByTestId('sync-device-rename').click();
        await expect(other.getByTestId('sync-device-input')).toHaveAttribute('readonly', '');
        await mock.syncRelease(page);
        await expect(section.getByTestId('sync-device-row').filter({ hasText: 'Harbour laptop' })).toBeVisible();
        const input = other.getByTestId('sync-device-input');
        await expect(input).toBeVisible();
        await expect(input).not.toHaveAttribute('readonly', '');
        await input.fill('Harbour spare');
        await other.getByTestId('sync-device-save').click();
        await expect(section.getByTestId('sync-device-row').filter({ hasText: 'Harbour spare' })).toBeVisible();
      });

      test('Cancel during a save keeps the edit until the reply lands', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-devices');
        const row = section.getByTestId('sync-device-row').filter({ hasText: THIS_LABEL });
        await row.getByTestId('sync-device-rename').click();
        await row.getByTestId('sync-device-input').fill('Harbour laptop');
        await mock.syncHold(page, 'sync_device_label');
        await row.getByTestId('sync-device-save').click();
        await expect(row).toContainText(ts(lang, 'sync.busy.saving'));
        await expect(row.getByTestId('sync-device-cancel')).toHaveAttribute('aria-disabled', 'true');
        await row.getByTestId('sync-device-cancel').click({ force: true });
        await expect(row.getByTestId('sync-device-input')).toBeVisible();
        await expect(row).toContainText(ts(lang, 'sync.busy.saving'));
        await mock.syncRelease(page);
        await expect(section.getByTestId('sync-device-row').filter({ hasText: 'Harbour laptop' })).toBeVisible();
      });

      test('saving an unchanged name sends nothing and closes', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const row = page.getByTestId('sync-device-row').filter({ hasText: THIS_LABEL });
        const mark = await ipcMark(page);
        await row.getByTestId('sync-device-rename').click();
        await row.getByTestId('sync-device-save').click();
        await expect(row.getByTestId('sync-device-rename')).toBeVisible();
        expect(await callsSince(page, 'sync_device_label', mark)).toHaveLength(0);
      });

      test('Cancel closes the edit and keeps the old label', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const row = page.getByTestId('sync-device-row').filter({ hasText: THIS_LABEL });
        const mark = await ipcMark(page);
        await row.getByTestId('sync-device-rename').click();
        await row.getByTestId('sync-device-input').fill('Harbour laptop');
        await row.getByTestId('sync-device-cancel').click();
        await expect(row).toContainText(THIS_LABEL);
        expect(await callsSince(page, 'sync_device_label', mark)).toHaveLength(0);
        await expect(row.getByTestId('sync-device-rename')).toBeFocused();
      });

      test('a removed-then-saved label reads gone (another device removed it)', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-devices');
        const row = section.getByTestId('sync-device-row').filter({ hasText: THIS_LABEL });
        await row.getByTestId('sync-device-rename').click();
        await row.getByTestId('sync-device-input').fill('Harbour laptop');
        const listed = await callsSince(page, 'sync_devices', 0);
        const thisId = (listed[0].result as { devices: { id: string; this: boolean }[] }).devices.find((d) => d.this)!.id;
        await mock.syncDropDevice(page, thisId);
        await row.getByTestId('sync-device-save').click();
        await expect(row.getByTestId('sync-device-error')).toHaveText(ts(lang, 'sync.devices.gone'));
      });

      test('a too-long label refuses inline and keeps the edit open', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const row = page.getByTestId('sync-device-row').filter({ hasText: THIS_LABEL });
        await row.getByTestId('sync-device-rename').click();
        await row.getByTestId('sync-device-input').fill('x'.repeat(950));
        await row.getByTestId('sync-device-save').click();
        await expect(row.getByTestId('sync-device-error')).toHaveText(ts(lang, 'sync.devices.tooLong'));
        await expect(row.getByTestId('sync-device-input')).toHaveValue('x'.repeat(950));
      });

      test('double Enter sends one label call, with Saving under the control', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-devices');
        const row = section.getByTestId('sync-device-row').filter({ hasText: THIS_LABEL });
        await row.getByTestId('sync-device-rename').click();
        await row.getByTestId('sync-device-input').fill('Harbour laptop');
        const announce = section.getByTestId('sync-devices-announce');
        await expect(announce).toHaveText('');
        const mark = await ipcMark(page);
        await mock.syncHold(page, 'sync_device_label');
        await row.getByTestId('sync-device-input').press('Enter');
        await row.getByTestId('sync-device-input').press('Enter');
        await expect(row).toContainText(ts(lang, 'sync.busy.saving'));
        await expect(announce).toContainText(ts(lang, 'sync.busy.saving'));
        await expect(row.getByTestId('sync-device-save')).toHaveAttribute('aria-disabled', 'true');
        await mock.syncRelease(page);
        await expect(section.getByTestId('sync-device-row').filter({ hasText: 'Harbour laptop' })).toBeVisible();
        await expect(announce).toHaveText('');
        expect(await callsSince(page, 'sync_device_label', mark)).toHaveLength(1);
      });

      test('remove asks with the U-E4-1 note, then drops the row', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-devices');
        const row = section.getByTestId('sync-device-row').filter({ hasText: ts(lang, 'sync.devices.unnamed') });
        const mark = await ipcMark(page);
        await row.getByTestId('sync-device-remove').click();
        const sheet = page.getByTestId('confirm-sheet');
        await expect(sheet.getByTestId('confirm-title')).toHaveText(ts(lang, 'sync.devices.removeTitle'));
        await expect(sheet.getByTestId('confirm-note')).toHaveText(ts(lang, 'sync.devices.removeNote'));
        await expect(sheet.getByTestId('confirm-ok')).toHaveText(ts(lang, 'sync.devices.remove'));
        await expect(sheet.getByTestId('confirm-ok')).toHaveClass(/danger/);
        expect(await axe(page, '[data-testid="confirm-sheet"]')).toEqual([]);
        await sheet.getByTestId('confirm-ok').click();
        await expect(section.getByTestId('sync-device-row')).toHaveCount(1);
        const calls = await callsSince(page, 'sync_device_remove', mark);
        expect(calls).toHaveLength(1);
        const listed = await callsSince(page, 'sync_devices', 0);
        const otherId = (listed[0].result as { devices: { id: string; this: boolean }[] }).devices.find((d) => !d.this)!.id;
        expect(calls[0].args).toEqual({ id: otherId });
        await expect(section.getByRole('heading')).toBeFocused();
      });

      test('remove Cancel keeps the row and sends nothing', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-devices');
        const row = section.getByTestId('sync-device-row').filter({ hasText: ts(lang, 'sync.devices.unnamed') });
        const mark = await ipcMark(page);
        const remove = row.getByTestId('sync-device-remove');
        await remove.click();
        await expect(page.getByTestId('confirm-sheet')).toBeVisible();
        await page.getByTestId('confirm-cancel').click();
        await expect(section.getByTestId('sync-device-row')).toHaveCount(2);
        expect(await callsSince(page, 'sync_device_remove', mark)).toHaveLength(0);
        await expect(remove).toBeFocused();
      });

      test('remove Esc keeps the row and returns the focus', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-devices');
        const row = section.getByTestId('sync-device-row').filter({ hasText: ts(lang, 'sync.devices.unnamed') });
        const mark = await ipcMark(page);
        const remove = row.getByTestId('sync-device-remove');
        await remove.click();
        await expect(page.getByTestId('confirm-sheet')).toBeVisible();
        await page.keyboard.press('Escape');
        await expect(page.getByTestId('confirm-sheet')).toHaveCount(0);
        await expect(section.getByTestId('sync-device-row')).toHaveCount(2);
        expect(await callsSince(page, 'sync_device_remove', mark)).toHaveLength(0);
        await expect(remove).toBeFocused();
      });

      test('Removing reads under the row while the call runs', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-devices');
        const row = section.getByTestId('sync-device-row').filter({ hasText: ts(lang, 'sync.devices.unnamed') });
        const announce = section.getByTestId('sync-devices-announce');
        await expect(announce).toHaveText('');
        await mock.syncHold(page, 'sync_device_remove');
        await row.getByTestId('sync-device-remove').click();
        await page.getByTestId('confirm-ok').click();
        await expect(row).toContainText(ts(lang, 'sync.busy.removing'));
        await expect(announce).toContainText(ts(lang, 'sync.busy.removing'));
        for (const button of await section.getByTestId('sync-device-remove').all())
          await expect(button).toHaveAttribute('aria-disabled', 'true');
        await expect(row.getByTestId('sync-device-remove')).toHaveAttribute('aria-busy', 'true');
        await mock.syncRelease(page);
        await expect(section.getByTestId('sync-device-row')).toHaveCount(1);
        await expect(announce).toHaveText('');
      });

      test('remove this device runs the sign-out confirm, then signs out', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const row = page.getByTestId('sync-device-row').filter({ hasText: THIS_LABEL });
        const remove = row.getByTestId('sync-device-remove');
        const mark = await ipcMark(page);
        await remove.click();
        await expect(page.getByTestId('confirm-sheet')).toBeVisible();
        await page.getByTestId('confirm-cancel').click();
        await expect(remove).toBeFocused();
        await remove.click();
        await page.keyboard.press('Escape');
        await expect(remove).toBeFocused();
        expect(await callsSince(page, 'sync_device_remove', mark)).toHaveLength(0);
        await remove.click();
        const sheet = page.getByTestId('confirm-sheet');
        await expect(sheet.getByTestId('confirm-title')).toHaveText(ts(lang, 'sync.signout.title'));
        await expect(sheet.getByTestId('confirm-note')).toHaveText(ts(lang, 'sync.signout.note'));
        await expect(sheet.getByTestId('confirm-ok')).toHaveText(ts(lang, 'sync.signout.button'));
        await expect(sheet.getByTestId('confirm-ok')).not.toHaveClass(/danger/);
        await sheet.getByTestId('confirm-ok').click();
        await expect(page.getByTestId('sync-signedout')).toBeVisible();
        await expect(page.getByTestId('sync-signedout')).toContainText(ts(lang, 'sync.signedOut.line1'));
        await expect(page.locator('#sync-settings-heading')).toBeFocused();
      });

      test('axe over the open rename form', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const row = page.getByTestId('sync-device-row').filter({ hasText: THIS_LABEL });
        await row.getByTestId('sync-device-rename').click();
        await expect(row.getByTestId('sync-device-input')).toBeFocused();
        expect(await axe(page, '[data-testid="sync-devices"]')).toEqual([]);
      });

      test('keys_unavailable on the list, the label, and the remove', async ({ page }) => {
        await openSample(page);
        await mock.syncAnswer(page, 'sync_devices', 'keys_unavailable');
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-devices');
        await expect(section).toContainText(ts(lang, 'sync.keys.unavailable'));
        await section.getByTestId('sync-devices-retry').click();
        await expect(section.getByTestId('sync-device-row')).toHaveCount(2);
        const row = section.getByTestId('sync-device-row').filter({ hasText: THIS_LABEL });
        await row.getByTestId('sync-device-rename').click();
        await row.getByTestId('sync-device-input').fill('Harbour laptop');
        await mock.syncAnswer(page, 'sync_device_label', 'keys_unavailable');
        await row.getByTestId('sync-device-save').click();
        await expect(row.getByTestId('sync-device-error')).toHaveText(ts(lang, 'sync.keys.unavailable'));
        await row.getByTestId('sync-device-cancel').click();
        const other = section.getByTestId('sync-device-row').filter({ hasText: ts(lang, 'sync.devices.unnamed') });
        await mock.syncAnswer(page, 'sync_device_remove', 'keys_unavailable');
        await other.getByTestId('sync-device-remove').click();
        await page.getByTestId('confirm-ok').click();
        await expect(other.getByTestId('sync-device-error')).toHaveText(ts(lang, 'sync.keys.unavailable'));
        await expect(section.getByTestId('sync-device-row')).toHaveCount(2);
      });

      test('a rejected list load reads unreachable, with a retry that lands', async ({ page, guard }) => {
        guard.allow(/sync_devices rejected: .*"kind":"io"/);
        await openSample(page);
        await mock.syncAnswer(page, 'sync_devices', 'reject');
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-devices');
        await expect(section).toContainText(ts(lang, 'sync.generic.unreachable'));
        await section.getByTestId('sync-devices-retry').click();
        await expect(section.getByTestId('sync-device-row')).toHaveCount(2);
      });
    });

    test.describe(`${lang} empty`, () => {
      test.use({
        mockConfig: { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial', devices: 0 }, settings: { locale: lang } },
      });

      test('no devices reads the empty line', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-devices');
        await expect(section).toContainText(ts(lang, 'sync.devices.empty'));
        await expect(section.getByTestId('sync-device-row')).toHaveCount(0);
      });
    });

    test.describe(`${lang} kit pending`, () => {
      test.use({
        mockConfig: { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial', kitPending: true }, settings: { locale: lang } },
      });

      test('remove this device with a kit pending shows the one line and jumps to the gate, with no confirm and no call', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const row = page.getByTestId('sync-device-row').filter({ hasText: THIS_LABEL });
        const mark = await ipcMark(page);
        await row.getByTestId('sync-device-remove').click();
        await expect(row.getByTestId('sync-device-error')).toHaveText(ts(lang, 'sync.signout.kitPending'));
        await expect(page.getByTestId('confirm-sheet')).toHaveCount(0);
        expect(await callsSince(page, 'sync_device_remove', mark)).toHaveLength(0);
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
        await expect(page.getByTestId('sync-kit-gate')).toBeFocused();
        await expect(page.getByTestId('sync-account')).toBeVisible();
      });
    });

    test.describe(`light ${lang}`, () => {
      test.use({ mockConfig: { ...SYNC_SEED, settings: { locale: lang, theme: 'light' } } });

      test('axe over devices', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-device-row')).toHaveCount(2);
        expect(await axe(page, '[data-testid="sync-devices"]')).toEqual([]);
      });

      test('axe over the open rename form and the remove confirm', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const row = page.getByTestId('sync-device-row').filter({ hasText: THIS_LABEL });
        await row.getByTestId('sync-device-rename').click();
        await expect(row.getByTestId('sync-device-input')).toBeFocused();
        expect(await axe(page, '[data-testid="sync-devices"]')).toEqual([]);
        await row.getByTestId('sync-device-cancel').click();
        const other = page.getByTestId('sync-device-row').filter({ hasText: ts(lang, 'sync.devices.unnamed') });
        await other.getByTestId('sync-device-remove').click();
        await expect(page.getByTestId('confirm-sheet')).toBeVisible();
        expect(await axe(page, '[data-testid="confirm-sheet"]')).toEqual([]);
      });
    });
  }
});
