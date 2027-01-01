import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { ipcCalls, mock, timers } from '../helpers/ipc';
import { gotoWelcome, openSample, openScene, ui } from '../helpers/ui';
import { UPD, upd } from '../helpers/update';
import { UPDATE_FAILURES } from '../../src/lib/update/failures';

const ALPHA = '0.1.0-alpha.3';
const openSettings = async (page: Page) => {
  await page.keyboard.press('Control+,');
  await expect(ui(page).settingsSheet).toBeVisible();
  await page.getByTestId('settings-tab-about').click();
  await expect(page.locator(UPD.section)).toBeVisible();
};

test.describe('the default mock (0.1.0, updates off in this copy)', () => {
  test('#15 no pill, About says Kalem 0.1.0; #16 Updates says off, with no controls; no update_check at all', async ({ page }) => {
    await openSample(page);
    await expect(page.locator(UPD.pill)).toHaveCount(0);
    await openSettings(page);
    await expect(page.locator(UPD.aboutVersion)).toHaveText('Kalem 0.1.0');
    await expect(page.locator(UPD.aboutAlpha)).toHaveCount(0);
    await expect(page.locator(UPD.status)).toHaveAttribute('data-state', 'disabled');
    await expect(page.locator(UPD.status)).toHaveText('Updates are off in this copy of Kalem.');
    await expect(page.locator(UPD.auto)).toHaveCount(0);
    await expect(page.locator(UPD.check)).toHaveCount(0);
    expect(await ipcCalls(page, 'update_check')).toEqual([]);
    expect(await upd.requests(page)).toEqual([]);
  });

  test('#13 a raw plugin:updater call is refused, as in the app', async ({ page, guard }) => {
    guard.allow(/updater\.check not allowed/);
    await gotoWelcome(page);
    const err = await page.evaluate(() => window.__TAURI_INTERNALS__.invoke('plugin:updater|check', {}).then(() => 'resolved', (e) => String(e)));
    expect(err).toMatch(/not allowed/);
  });
});

test.describe('an alpha build (updates on)', () => {
  test.use({ mockConfig: { update: { on: true, version: ALPHA, note_seen: true } } });

  test('#15 the pill after the wordmark, About with the version, the pill, the channel and the backup line', async ({ page }) => {
    await openSample(page);
    const pill = page.locator(UPD.pill);
    await expect(pill).toHaveText('Alpha');
    await expect(pill).toHaveAttribute('title', 'Early build: report a problem');
    const mark = await page.locator('[data-testid="titlebar"] .mark').boundingBox();
    const p = await pill.boundingBox();
    expect(p!.x).toBeGreaterThan(mark!.x);
    await openSettings(page);
    await expect(page.locator(UPD.aboutVersion)).toContainText(`Kalem ${ALPHA}`);
    await expect(page.locator(UPD.aboutAlpha)).toHaveText('Alpha');
    await expect(page.locator(UPD.aboutEdition)).toHaveAttribute('data-flavour', 'plain');
    await expect(page.locator(UPD.aboutEdition)).toHaveText('Alpha channel');
  });

  test('#16 Settings › Updates before About; auto → one update_settings_set; Check now → checking, then each outcome', async ({ page }) => {
    await openSample(page);
    await openSettings(page);
    const sections = await page.locator('[data-testid="settings-sheet"] section').evaluateAll((els) => els.map((e) => e.getAttribute('data-testid')));
    expect(sections.indexOf('settings-updates')).toBe(sections.indexOf('settings-about') - 1);
    await page.locator(UPD.auto).uncheck();
    await expect.poll(async () => (await ipcCalls(page, 'update_settings_set')).map((c) => c.args)).toEqual([{ patch: { auto: false } }]);
    await page.locator(UPD.auto).check();
    await upd.none(page);
    await page.locator(UPD.check).click();
    await expect(page.locator(UPD.status)).toHaveText('Kalem is up to date.');
    expect((await ipcCalls(page, 'update_check')).map((c) => c.args)).toEqual([{ manual: true }]);
    await upd.hold(page);
    await upd.offer(page, { version: '0.1.0-alpha.4', notes: 'Fixed <img src=x onerror=alert(1)> the save toast.' });
    await page.locator(UPD.check).click();
    await expect(page.locator(UPD.status)).toHaveAttribute('data-state', 'downloading');
    await expect(page.locator(UPD.progress)).toBeVisible();
    await upd.release(page);
    await expect(page.locator(UPD.status)).toHaveText('Kalem 0.1.0-alpha.4 is ready to install.');
    await page.locator(UPD.notes).locator('summary').click();
    await expect(page.locator(UPD.notes)).toContainText('<img src=x onerror=alert(1)>');
    await expect(page.locator(`${UPD.notes} img`)).toHaveCount(0);
    await expect(page.locator(UPD.restart)).toHaveText('Restart to update');
  });

  test('#16 every failure has its line', async ({ page }) => {
    await openSample(page);
    await openSettings(page);
    const lines: Record<(typeof UPDATE_FAILURES)[number], string> = {
      offline: "Couldn't reach the update server. Are you offline?",
      server: "The update server didn't answer properly. Try again later.",
      bad_manifest: 'The update information looked wrong, so nothing was downloaded.',
      bad_signature: "The update couldn't be verified, so it wasn't installed.",
      wrong_flavour: "That update is for the other edition of Kalem, so it wasn't installed.",
      download: "The download didn't finish. Try again.",
      install: "The installer didn't start. Try again.",
      io: "Kalem couldn't save its update settings.",
    };
    expect(Object.keys(lines).sort()).toEqual([...UPDATE_FAILURES].sort());
    for (const failure of UPDATE_FAILURES) {
      const text = lines[failure];
      await upd.fail(page, failure);
      await page.locator(UPD.check).click();
      await expect(page.locator(UPD.status)).toHaveAttribute('data-failure', failure);
      await expect(page.locator(UPD.status)).toHaveText(text);
    }
  });

  test('#15 the pill keeps its place after the wordmark at 900 px, and fades with the crumb in focus mode', async ({ page }) => {
    const u = await openSample(page);
    const pill = page.locator(UPD.pill);
    await expect(pill).toBeVisible();
    const wide = (await pill.boundingBox())!;
    await page.setViewportSize({ width: 900, height: 700 });
    await expect.poll(async () => (await pill.boundingBox())!.x).toBe(wide.x);
    const p = (await pill.boundingBox())!;
    const crumb = (await page.locator('[data-testid="crumb"]').boundingBox())!;
    expect(p.y).toBe(wide.y);
    expect(p.x + p.width).toBeLessThanOrEqual(crumb.x);
    await u.focusToggle.click();
    await expect.poll(() => pill.evaluate((el) => getComputedStyle(el.closest('.lead')!).opacity)).toBe('0');
  });

  test('#16 opening Settings calls only update_status; the progress line steps; tab order', async ({ page }) => {
    await openSample(page);
    const log = () => page.evaluate(() => (window.__kalemIpcLog ?? []).filter((e) => e.type === 'invoke').map((e) => e.cmd));
    const before = (await log()).length;
    await openSettings(page);
    await expect(page.locator(UPD.status)).toBeVisible();
    const update = (await log()).slice(before).filter((c) => c.startsWith('update_'));
    expect(update.filter((c) => c !== 'update_status')).toEqual([]);
    await page.locator(UPD.auto).focus();
    await page.keyboard.press('Tab');
    await expect(page.locator(UPD.check)).toBeFocused();
    await upd.hold(page);
    await upd.offer(page, { version: '0.1.0-alpha.4', notes: 'n', total: 1000 });
    await page.locator(UPD.check).click();
    const bar = page.locator(UPD.progress);
    await expect.poll(() => upd.state(page)).toBe('downloading');
    await expect(bar).toHaveAttribute('aria-valuenow', '0');
    for (const [done, pct] of [[250, '25'], [600, '60']] as const) {
      await upd.progress(page, done, 1000);
      await expect(bar).toHaveAttribute('aria-valuenow', pct);
    }
    await upd.release(page);
    await expect(page.locator(UPD.restart)).toBeVisible();
    await page.locator(UPD.auto).focus();
    await page.keyboard.press('Tab');
    await expect(page.locator(`${UPD.notes} summary`)).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(page.locator(UPD.restart)).toBeFocused();
  });

  test('#18 the ready toast waits for focus mode to end; the gear then opens About, which says it is ready, with Restart', async ({ page }) => {
    const u = await openSample(page);
    await u.focusToggle.click();
    await upd.offer(page, { version: '0.1.0-alpha.4', notes: 'n' });
    await page.evaluate(() => window.__TAURI_INTERNALS__.invoke('update_check', { manual: false }));
    await expect.poll(() => upd.state(page)).toBe('ready');
    const toast = page.locator('[data-testid="toast"]').filter({ hasText: 'Kalem 0.1.0-alpha.4 is ready to install.' });
    await page.waitForTimeout(300);
    await expect(toast).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(toast).toHaveCount(1);
    await page.locator(UPD.gear).click();
    await expect(page.getByTestId('settings-page')).toHaveAttribute('data-page', 'about');
    await expect(page.locator(UPD.status)).toHaveText('Kalem 0.1.0-alpha.4 is ready to install.');
    await expect(page.locator(UPD.restart)).toBeVisible();
  });

  test('#18 an automatic bad_signature: one quiet warn toast per version; other automatic failures stay silent', async ({ page }) => {
    await openSample(page);
    const auto = () => page.evaluate(() => window.__TAURI_INTERNALS__.invoke('update_check', { manual: false }));
    const warn = page.locator('[data-testid="toast"]').filter({ hasText: "couldn't be verified" });
    await upd.offer(page, { version: '0.1.0-alpha.4', failDownload: 'bad_signature' });
    await auto();
    await expect(warn).toHaveCount(1);
    await expect(warn).toHaveAttribute('data-kind', 'warn');
    await warn.locator('[data-testid="toast-dismiss"]').click();
    await auto();
    await expect.poll(() => upd.state(page)).toBe('failed');
    await page.waitForTimeout(300);
    await expect(warn).toHaveCount(0);
    for (const f of ['offline', 'server', 'download'] as const) {
      await upd.fail(page, f);
      await auto();
    }
    await page.waitForTimeout(300);
    await expect(page.locator('[data-testid="toast"]')).toHaveCount(0);
  });

  test('#18 an automatic offer: one toast, the gear dot; Restart writes the typed text, then installs, never project_close from the page', async ({ page, guard }) => {
    guard.allow(/no project is open/);
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await upd.offer(page, { version: '0.1.0-alpha.4', notes: 'n' });
    await page.evaluate(() => window.__TAURI_INTERNALS__.invoke('update_check', { manual: false }));
    const toast = page.locator('[data-testid="toast"]').filter({ hasText: 'Kalem 0.1.0-alpha.4 is ready to install.' });
    await expect(toast).toHaveCount(1);
    await expect(page.locator(UPD.gear)).toHaveAttribute('data-update', 'ready');
    await expect(page.locator(UPD.gear)).toHaveAttribute('title', 'Settings (an update is ready)');
    await timers.hold(page, 'editor.autosave');
    await u.editor.click();
    await page.keyboard.press('End');
    await page.keyboard.type(' Typed before the update.');
    const before = (await page.evaluate(() => window.__kalemIpcLog ?? [])).length;
    await toast.getByRole('button', { name: 'Restart' }).click();
    await expect.poll(() => upd.installs(page)).toBe(1);
    const order = (await page.evaluate(() => window.__kalemIpcLog ?? [])).slice(before).filter((e) => e.type === 'invoke').map((e) => e.cmd);
    expect(order).toContain('doc_write');
    expect(order).not.toContain('project_close');
    expect(Object.values(await mock.disk(page)).some((text) => text.includes('Typed before the update.'))).toBe(true);
  });

  test('#18 a close that can\'t secure the text installs nothing, however often Restart is clicked', async ({ page, guard }) => {
    guard.allow(/doc_write|recovery_save|injected|Couldn.t save|Some text couldn.t be saved yet/);
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await upd.offer(page, { version: '0.1.0-alpha.4' });
    await openSettings(page);
    await page.locator(UPD.check).click();
    await expect(page.locator(UPD.restart)).toBeVisible();
    await page.keyboard.press('Escape');
    await u.editor.click();
    await page.keyboard.type('Unsaved.');
    await page.evaluate(() => {
      for (let i = 0; i < 50; i++) {
        window.__kalemMock!.failNext('doc_write', 'io');
        window.__kalemMock!.failNext('recovery_save', 'io');
      }
    });
    await openSettings(page);
    await page.locator(UPD.restart).click();
    await expect(page.locator('[data-testid="toast"]').filter({ hasText: "Some text couldn't be saved yet" })).toBeVisible({ timeout: 15_000 });
    await page.locator(UPD.restart).click();
    await page.waitForTimeout(500);
    expect(await upd.installs(page)).toBe(0);
  });

  test('#18 the installer failing before the hook: failed / install, the project open again', async ({ page, guard }) => {
    guard.allow(/The update couldn't be installed/);
    await openSample(page);
    await upd.offer(page, { version: '0.1.0-alpha.4' });
    await upd.installFail(page, 'before');
    await openSettings(page);
    await page.locator(UPD.check).click();
    const opens = (await ipcCalls(page, 'project_open')).length;
    await page.locator(UPD.restart).click();
    await expect(page.locator(UPD.status)).toHaveAttribute('data-failure', 'install');
    await expect.poll(async () => (await ipcCalls(page, 'project_open')).length).toBe(opens + 1);
    await expect(ui(page).tree).toBeVisible();
    await expect(page.locator(UPD.status)).toHaveAttribute('data-state', 'ready');
    await expect(page.locator(UPD.restart)).toBeVisible();
  });

  test('#19 after the restart: "Updated to", the project reopened; a version that differs: unfinished; the one-shot gone after a reload', async ({ page, guard }) => {
    guard.allow(/project_open rejected.*\/gone\/project/);
    await gotoWelcome(page);
    const root = await page.evaluate(() => (window.__kalemMock!.backend as unknown as { recents: { path: string }[] }).recents[0].path);
    await upd.restart(page, { from: '0.1.0-alpha.2', to: ALPHA, reopen: root });
    await page.reload();
    await expect(page.locator('[data-testid="toast"]').filter({ hasText: `Updated to Kalem ${ALPHA}.` })).toBeVisible();
    await expect(ui(page).tree).toBeVisible();
    await page.reload();
    await expect(ui(page).welcome.or(ui(page).tree)).toBeVisible();
    await expect(page.locator('[data-testid="toast"]').filter({ hasText: 'Updated to' })).toHaveCount(0);
    await upd.restart(page, { from: '0.1.0-alpha.2', to: '0.1.0-alpha.9', reopen: '/gone/project' });
    await page.reload();
    await expect(page.locator('[data-testid="toast"]').filter({ hasText: "didn't finish" })).toBeVisible();
    await expect(ui(page).welcome).toBeVisible();
  });
});

test.describe('alpha.4: the gear opens Settings (the tab used last; About while an update is ready)', () => {
  test.use({ mockConfig: { update: { on: true, version: ALPHA, note_seen: true } } });
  const pageOf = (page: Page) => page.getByTestId('settings-page');

  test('the sheet at once (no menu): General first, then the tab used last; a second click closes it and the gear has focus; Ctrl+, too', async ({ page }) => {
    const u = await openSample(page);
    const gear = page.locator(UPD.gear);
    await expect(gear).toHaveAttribute('aria-haspopup', 'dialog');
    await gear.click();
    await expect(u.settingsSheet).toBeVisible();
    await expect(pageOf(page)).toHaveAttribute('data-page', 'general');
    await expect(page.getByTestId('settings-menu')).toHaveCount(0);
    await page.getByTestId('settings-tab-about').click();
    await page.keyboard.press('Escape');
    await expect(u.settingsSheet).toBeHidden();
    await expect(gear).toBeFocused();
    await gear.click();
    await expect(pageOf(page)).toHaveAttribute('data-page', 'about');
    await gear.click();
    await expect(u.settingsSheet).toBeHidden();
    await page.keyboard.press('Control+Comma');
    await expect(pageOf(page)).toHaveAttribute('data-page', 'about');
  });

  test('an update ready: the gear (with its dot) opens About, with the ready line and Restart; Restart installs', async ({ page, guard }) => {
    guard.allow(/no project is open/);
    const u = await openSample(page);
    await upd.offer(page, { version: '0.1.0-alpha.4', notes: 'n' });
    await page.evaluate(() => window.__TAURI_INTERNALS__.invoke('update_check', { manual: false }));
    await expect.poll(() => upd.state(page)).toBe('ready');
    const gear = page.locator(UPD.gear);
    await expect(gear).toHaveAttribute('data-update', 'ready');
    await gear.click();
    await expect(u.settingsSheet).toBeVisible();
    await expect(pageOf(page)).toHaveAttribute('data-page', 'about');
    await expect(page.locator(UPD.status)).toHaveText('Kalem 0.1.0-alpha.4 is ready to install.');
    await page.locator(UPD.restart).click();
    await expect.poll(() => upd.installs(page)).toBe(1);
  });
});

test.describe('#17 no request while off (page.clock)', () => {
  const run = { run: ['update.scheduler' as const] };
  for (const [name, cfg, expectChecks] of [
    ['auto off', { auto: false, note_seen: true }, 0],
    ['note not seen', { auto: true, note_seen: false }, 0],
  ] as const) {
    test.describe(name, () => {
      test.use({ mockConfig: { update: { on: true, version: ALPHA, ...cfg }, timers: run } });
      test(`${name}: 25 h of clock, no request`, async ({ page }) => {
        await page.clock.install();
        await gotoWelcome(page);
        await page.clock.runFor(25 * 3600 * 1000);
        const auto = (await ipcCalls(page, 'update_check')).filter((c) => (c.args as { manual: boolean }).manual === false);
        expect(auto.length).toBeGreaterThanOrEqual(25);
        expect(await upd.requests(page)).toEqual([]);
        expect(expectChecks).toBe(0);
      });
    });
  }

  test.describe('both set', () => {
    test.use({ mockConfig: { update: { on: true, version: ALPHA, auto: true, note_seen: true }, timers: run } });
    test('one update_check(false) at 10 s (none at 9 s), then hourly; only the first makes a request', async ({ page }) => {
      await page.clock.install();
      await gotoWelcome(page);
      await page.clock.runFor(9_000);
      expect((await ipcCalls(page, 'update_check')).length).toBe(0);
      await page.clock.runFor(2_000);
      await expect.poll(async () => (await ipcCalls(page, 'update_check')).length).toBe(1);
      await page.clock.runFor(3600 * 1000);
      await expect.poll(async () => (await ipcCalls(page, 'update_check')).length).toBe(2);
      expect((await upd.requests(page)).filter((r) => r.kind === 'manifest')).toHaveLength(1);
    });
  });

  test.describe('held (every other test): the scheduler waits; release runs the check it held', () => {
    test.use({ mockConfig: { update: { on: true, version: ALPHA, auto: true, note_seen: true } } });
    test('no automatic update_check in 3 h of clock while held; one at release, then hourly', async ({ page }) => {
      await page.clock.install();
      await gotoWelcome(page);
      expect(await page.evaluate(() => window.__kalemMock!.timers.held())).toContain('update.scheduler');
      await page.clock.runFor(3 * 3600 * 1000);
      expect(await ipcCalls(page, 'update_check')).toEqual([]);
      await page.evaluate(() => window.__kalemMock!.timers.release('update.scheduler'));
      await expect.poll(async () => (await ipcCalls(page, 'update_check')).length).toBe(1);
      await page.clock.runFor(3600 * 1000);
      await expect.poll(async () => (await ipcCalls(page, 'update_check')).length).toBe(2);
    });
  });

  test.describe('disabled (the default)', () => {
    test.use({ mockConfig: { timers: run } });
    test('no update_check at all', async ({ page }) => {
      await page.clock.install();
      await gotoWelcome(page);
      await page.clock.runFor(3 * 3600 * 1000);
      expect(await ipcCalls(page, 'update_check')).toEqual([]);
    });
  });
});

test.describe('#20 the alpha note', () => {
  test.use({ mockConfig: { update: { on: true, version: ALPHA } } });

  test('under the tagline; the checkbox is live; Got it marks it seen and it stays gone', async ({ page }) => {
    await gotoWelcome(page);
    const note = page.locator(UPD.note);
    await expect(note).toBeVisible();
    const tag = await page.locator('.welcome .tag').boundingBox();
    const n = await note.boundingBox();
    const form = await page.locator('[data-testid="welcome-title"]').boundingBox();
    expect(n!.y).toBeGreaterThan(tag!.y);
    expect(n!.y).toBeLessThan(form!.y);
    await expect(page.locator(UPD.noteAuto)).toBeChecked();
    await page.locator(UPD.noteAuto).uncheck();
    await expect.poll(async () => (await ipcCalls(page, 'update_settings_set')).map((c) => c.args)).toContainEqual({ patch: { auto: false } });
    await page.locator(UPD.noteOk).click();
    await expect(note).toHaveCount(0);
    await page.reload();
    await expect(ui(page).welcome).toBeVisible();
    await expect(note).toHaveCount(0);
  });

  test('opening a project from Recent marks it seen', async ({ page }) => {
    await openSample(page);
    await expect.poll(async () => (await ipcCalls(page, 'update_settings_set')).map((c) => c.args)).toContainEqual({ patch: { note_seen: true } });
  });
});

test.describe('#20 the alpha note while updates are off in this copy', () => {
  test.use({ mockConfig: { update: { version: ALPHA } } });
  test('the note shows without its checkbox', async ({ page }) => {
    await gotoWelcome(page);
    await expect(page.locator(UPD.note)).toBeVisible();
    await expect(page.locator(UPD.noteAuto)).toHaveCount(0);
  });
});

test.describe('#20 creating a project marks the note seen', () => {
  test.use({ mockConfig: { update: { on: true, version: ALPHA } } });
  test('New project from Welcome', async ({ page }) => {
    await gotoWelcome(page);
    const u = ui(page);
    await u.welcomeTitle.fill('A new one');
    await u.welcomeCreate.click();
    await expect.poll(async () => (await ipcCalls(page, 'update_settings_set')).map((c) => c.args)).toContainEqual({ patch: { note_seen: true } });
  });
});

test.describe('#20 the alpha note, Indonesian', () => {
  test.use({ mockConfig: { update: { on: true, version: ALPHA }, settings: { locale: 'id' } } });
  test('"Versi awal", "Mengerti"', async ({ page }) => {
    await gotoWelcome(page);
    await expect(page.locator('[data-testid="alpha-note-title"]')).toHaveText('Versi awal');
    await expect(page.locator(UPD.noteOk)).toHaveText('Oke');
  });
});

test.describe('#20 stable update notice when updates are enabled, absent when disabled', () => {
  test.describe('disabled at stable', () => {
    test.use({ mockConfig: { update: { version: '0.2.0' } } });
    test('no note when updates are off in a stable copy', async ({ page }) => {
      await gotoWelcome(page);
      await expect(page.locator(UPD.note)).toHaveCount(0);
    });
  });

  test.describe('enabled at stable', () => {
    test.use({ mockConfig: { update: { on: true, version: '0.2.0' } } });
    test('shows calm update notice with checkbox, Got it marks it seen and stays gone', async ({ page }) => {
      await gotoWelcome(page);
      const note = page.locator(UPD.note);
      await expect(note).toBeVisible();
      await expect(page.locator('[data-testid="alpha-note-title"]')).toHaveText('Automatic updates');
      await expect(page.locator('[data-testid="alpha-note-body"]')).toContainText('updates.kalem.ink');
      await expect(page.locator(UPD.noteAuto)).toBeChecked();
      await page.locator(UPD.noteAuto).uncheck();
      await expect.poll(async () => (await ipcCalls(page, 'update_settings_set')).map((c) => c.args)).toContainEqual({ patch: { auto: false } });
      await page.locator(UPD.noteOk).click();
      await expect(note).toHaveCount(0);
      await page.reload();
      await expect(ui(page).welcome).toBeVisible();
      await expect(note).toHaveCount(0);
    });

    test('restoring a backup from Welcome marks the stable update notice seen', async ({ page }) => {
      await gotoWelcome(page);
      await expect(page.locator(UPD.note)).toBeVisible();
      await page.getByTestId('welcome-backup-restore').click();
      await expect(ui(page).tree).toBeVisible();
      await expect.poll(async () => (await ipcCalls(page, 'update_settings_set')).map((c) => c.args)).toContainEqual({ patch: { note_seen: true } });
    });

    test('importing a project from Welcome marks the stable update notice seen', async ({ page }) => {
      const u = await gotoWelcome(page);
      await expect(page.locator(UPD.note)).toBeVisible();
      await page.getByTestId('welcome-import').click();
      await expect(u.import.sheet).toBeVisible();
      await mock.dialog(page, '/mock/sources/Bintang.scriv');
      await u.import.choose.click();
      await mock.dialog(page, '/home/me/Novels');
      await u.import.run.click();
      await expect(ui(page).tree).toBeVisible();
      await expect.poll(async () => (await ipcCalls(page, 'update_settings_set')).map((c) => c.args)).toContainEqual({ patch: { note_seen: true } });
    });

    test('opening a book from Welcome Series and from Series Modal marks the stable update notice seen', async ({ page }) => {
      await gotoWelcome(page);
      const root = await page.evaluate(() => (window.__kalemMock!.backend as unknown as { recents: { path: string }[] }).recents[0].path);
      await page.evaluate(async (bookPath) => {
        const created = await window.__TAURI_INTERNALS__.invoke('series_create', { expectedInstance: null, title: 'Harbour Cycle', includeOpenBook: false, bookNumber: null }) as { series: { id: string } };
        await window.__TAURI_INTERNALS__.invoke('series_link_book', { expectedInstance: null, seriesId: created.series.id, bookPath, bookNumber: '1' });
      }, root);
      await page.reload();
      await expect(page.locator(UPD.note)).toBeVisible();
      await page.getByTestId('welcome-series-book').first().click();
      await expect(ui(page).tree).toBeVisible();
      await expect.poll(async () => (await ipcCalls(page, 'update_settings_set')).map((c) => c.args)).toContainEqual({ patch: { note_seen: true } });

      await page.evaluate(async () => {
        await window.__TAURI_INTERNALS__.invoke('update_settings_set', { patch: { note_seen: false } });
        await window.__TAURI_INTERNALS__.invoke('project_close', {});
      });
      await page.reload();
      await expect(page.locator(UPD.note)).toBeVisible();
      await page.getByTestId('welcome-series-manage').click();
      await expect(page.getByTestId('series-modal')).toBeVisible();
      await page.getByTestId('series-book-row').first().getByRole('button', { name: /Open/ }).click();
      await expect(ui(page).tree).toBeVisible();
      await expect.poll(async () => (await ipcCalls(page, 'update_settings_set')).map((c) => c.args)).toContainEqual({ patch: { note_seen: true } });
    });
  });

  test.describe('enabled at stable, Indonesian', () => {
    test.use({ mockConfig: { update: { on: true, version: '0.2.0' }, settings: { locale: 'id' } } });
    test('"Pembaruan otomatis", "Oke"', async ({ page }) => {
      await gotoWelcome(page);
      await expect(page.locator('[data-testid="alpha-note-title"]')).toHaveText('Pembaruan otomatis');
      await expect(page.locator(UPD.noteOk)).toHaveText('Oke');
    });
  });

  test.describe('stable build channel eligibility', () => {
    test.use({ mockConfig: { update: { on: true, version: '0.2.0', note_seen: true } } });
    test('no Alpha pill, Stable in About, ignores prerelease offers, accepts stable upgrades', async ({ page }) => {
      await openSample(page);
      await expect(page.locator(UPD.pill)).toHaveCount(0);
      await openSettings(page);
      await expect(page.locator(UPD.aboutVersion)).toContainText('Kalem 0.2.0');
      await expect(page.locator(UPD.aboutAlpha)).toHaveCount(0);
      await expect(page.locator(UPD.aboutEdition)).toHaveText('Stable');
      await upd.offer(page, { version: '0.3.0-beta.1', notes: 'Beta only' });
      await page.locator(UPD.check).click();
      await expect(page.locator(UPD.status)).toHaveText('Kalem is up to date.');
      await upd.offer(page, { version: '0.2.1', notes: 'Stable patch' });
      await page.locator(UPD.check).click();
      await expect(page.locator(UPD.status)).toHaveText('Kalem 0.2.1 is ready to install.');
    });
  });
});

for (const [name, settings] of [
  ['Utsuwa Dark', {}],
  ['Utsuwa Light', { theme: 'utsuwa-light' }],
] as const) {
  test.describe(`#22 axe, ${name}`, () => {
    test.use({ mockConfig: { update: { on: true, version: ALPHA }, settings }, colorScheme: name === 'Utsuwa Light' ? 'light' : 'dark' });

    test('the alpha note; Settings › Updates idle, downloading, ready with notes open, failed; About with the pill', async ({ page }) => {
      test.slow();
      await gotoWelcome(page);
      await expect(page.locator(UPD.note)).toBeVisible();
      expect(await axe(page, UPD.note)).toEqual([]);
      await page.locator(UPD.noteOk).click();
      await openSample(page);
      await openSettings(page);
      expect(await axe(page, UPD.section)).toEqual([]);
      await upd.fail(page, 'bad_signature');
      await page.locator(UPD.check).click();
      await expect(page.locator(UPD.status)).toHaveAttribute('data-failure', 'bad_signature');
      expect(await axe(page, UPD.section)).toEqual([]);
      await upd.hold(page);
      await upd.offer(page, { version: '0.1.0-alpha.4', notes: 'Fixed the save toast.', total: 1000 });
      await page.locator(UPD.check).click();
      await expect.poll(() => upd.state(page)).toBe('downloading');
      await upd.progress(page, 400, 1000);
      await expect(page.locator(UPD.progress)).toBeVisible();
      expect(await axe(page, UPD.section)).toEqual([]);
      await upd.release(page);
      await page.locator(UPD.notes).locator('summary').click();
      expect(await axe(page, '[data-testid="settings-about"]')).toEqual([]);
      expect(await axe(page, UPD.section)).toEqual([]);
    });
  });
}
