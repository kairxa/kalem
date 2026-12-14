import type { MockNotice } from '../../src/dev/mock-sync';
import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { t, ts } from '../helpers/i18n';
import { callsSince, ipcCalls, ipcMark, mock, timers, waitForIpc } from '../helpers/ipc';
import { openSample, openSettings, showView, ui } from '../helpers/ui';

const HOUR = 3_600_000;
const DAY = 86_400_000;
const MOCK_T0 = 1_800_000_000_000;
const info = { id: 'service info', severity: 'info', effective_on: 1, has_link: true } satisfies MockNotice;
const change = { id: 'service-change', severity: 'change', effective_on: 2, has_link: true } satisfies MockNotice;
const urgent = { id: 'service-urgent', severity: 'urgent', effective_on: 1, has_link: true } satisfies MockNotice;
const noLink = { id: 'unlinked', severity: 'info', effective_on: 1, has_link: false } satisfies MockNotice;
const seed = { capabilities: { sync: true }, sync: { account: 'trial' as const, notices: [info] } };

test.use({ timezoneId: 'Asia/Jakarta' });
test.beforeEach(async ({ page }) => { await page.clock.setFixedTime(MOCK_T0); });

for (const lang of ['en', 'id'] as const) {
  for (const theme of ['dark', 'light'] as const) {
    test.describe(`notices ${lang} ${theme}`, () => {
      test.use({ mockConfig: { ...seed, settings: { locale: lang, theme } } });

      test('info lists with both days; Read more sends the id and keeps focus', async ({ page }) => {
        await openSample(page);
        await waitForIpc(page, 'sync_notices');
        const banner = page.getByTestId('sync-banner');
        await expect(page.getByTestId('sync-banner-announce')).toBeAttached();
        await expect(banner).toHaveCount(0);
        const mark = await ipcMark(page);
        await openSettings(page, 'sync');
        const list = page.getByTestId('sync-notices');
        const row = list.getByTestId('sync-notice-row');
        await expect(row).toHaveCount(1);
        const date = (offset: number) => new Intl.DateTimeFormat(lang === 'en' ? 'en-GB' : 'id-ID', {
          day: 'numeric', month: 'short', year: 'numeric', timeZone: 'Asia/Jakarta',
        }).format(MOCK_T0 + DAY * offset);
        await expect(row).toContainText(ts(lang, 'sync.notices.published', { day: date(-1) }));
        await expect(row).toContainText(ts(lang, 'sync.notices.effective', { day: date(1) }));
        expect(await callsSince(page, 'sync_notices', mark)).toHaveLength(1);
        const read = row.getByTestId('sync-notice-open');
        const heading = list.getByRole('heading', { level: 4 });
        await expect(heading).toHaveCSS('text-transform', 'uppercase');
        await expect(heading).toHaveCSS('font-size', '12px');
        await expect(row.getByRole('heading')).toHaveCSS('font-size', '13px');
        await expect(read).toHaveCSS('border-radius', '6px');
        await expect(row.getByTestId('sync-notice-dismiss')).toHaveCSS('border-radius', '6px');
        const title = (await row.getByRole('heading').textContent())!;
        await expect(read).toHaveAccessibleDescription(title);
        await expect(row.getByTestId('sync-notice-dismiss')).toHaveAccessibleDescription(title);
        const line = row.getByTestId('sync-notice-open-line');
        await mock.syncHold(page, 'sync_notice_open');
        await read.click();
        await expect(line).toHaveText(ts(lang, 'sync.busy.opening'));
        await expect(read).toHaveAttribute('aria-disabled', 'true');
        await read.click({ force: true });
        await mock.syncRelease(page);
        await expect(line).toHaveText(ts(lang, 'sync.openers.opened'));
        await expect(read).toBeFocused();
        expect((await callsSince(page, 'sync_notice_open', mark)).map(({ args }) => args)).toEqual([{ id: info.id }]);
        await expect(row.locator('a[href]')).toHaveCount(0);
        for (const [answer, key] of [['refused', 'sync.openers.refused'], ['unknown', 'sync.notices.unknown']] as const) {
          await mock.syncAnswer(page, 'sync_notice_open', answer);
          await read.click();
          await expect(line).toHaveText(ts(lang, key));
        }
        await mock.syncHold(page, 'sync_notice_open');
        await read.click();
        await expect(read).toHaveAttribute('aria-disabled', 'true');
        expect(await timers.flush(page, 'sync.noticeCall')).toBe(1);
        await expect(line).toHaveText(ts(lang, 'sync.generic.unreachable'));
        await expect(read).toHaveAttribute('aria-busy', 'false');
        await read.click();
        await mock.syncRelease(page);
        await expect(line).toHaveText(ts(lang, 'sync.openers.opened'));
        expect((await callsSince(page, 'sync_notice_open', mark)).length).toBe(4);
        await expect(read).toBeFocused();
        expect(await axe(page, '[data-testid="sync-notices"]')).toEqual([]);
      });

      test('a sign-out drops the held notices reply', async ({ page }) => {
        await openSample(page);
        await waitForIpc(page, 'sync_notices');
        await mock.syncHold(page, 'sync_notices');
        await page.evaluate(({ notice, hour }) => {
          const sync = window.__kalemMock!.sync;
          sync.publishNotice(notice);
          sync.advanceNoticeClock(hour);
        }, { notice: change, hour: HOUR });
        const mark = await ipcMark(page);
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-notice-row')).toHaveCount(1);
        await expect.poll(() => timers.pending(page, 'sync.noticeCall')).toBe(1);
        await mock.syncPush(page, 'keys-signed_out');
        await expect(page.getByTestId('sync-signedout')).toBeVisible();
        await mock.syncRelease(page);
        await waitForIpc(page, 'sync_notices', { since: mark });
        await expect(page.getByTestId('sync-notices')).toHaveCount(0);
        await expect(page.getByTestId('sync-banner')).toHaveCount(0);
        await mock.syncHold(page, 'sync_notices');
        await mock.syncPush(page, 'synced');
        const list = page.getByTestId('sync-notices');
        await expect(list.getByTestId('sync-notices-line')).toHaveText(ts(lang, 'sync.generic.loading'));
        await expect(list.getByTestId('sync-notice-row')).toHaveCount(0);
        await mock.syncRelease(page);
        await expect(list.getByTestId('sync-notice-row')).toHaveCount(2);
      });

      test('publishing reaches Settings and the banner; failed dismissal restores the row', async ({ page, guard }) => {
        guard.allow(/sync_notice_dismiss rejected: .*"kind":"io"/);
        await openSample(page);
        await waitForIpc(page, 'sync_notices');
        await page.evaluate(({ notice, hour }) => {
          const sync = window.__kalemMock!.sync;
          sync.publishNotice(notice);
          sync.advanceNoticeClock(hour);
        }, { notice: change, hour: HOUR });
        await openSettings(page, 'sync');
        const list = page.getByTestId('sync-notices');
        const row = list.locator(`[data-id="${change.id}"]`);
        await expect(row).toBeVisible();
        await mock.syncFail(page, 'sync_notice_dismiss', 'io');
        await row.getByTestId('sync-notice-dismiss').click();
        await expect(list.getByTestId('sync-notices-line')).toHaveText(ts(lang, 'sync.flow.io'));
        await expect(row).toBeVisible();
        await expect(list.getByRole('heading', { level: 4 })).toBeFocused();
        await page.keyboard.press('Escape');
        const banner = page.getByRole('region', { name: ts(lang, 'sync.notices.region') });
        await expect(banner).toBeVisible();
        await expect(banner.locator('strong')).toHaveCSS('font-weight', '500');
        await expect(page.getByTestId('sync-banner-announce')).toContainText(ts(lang, 'sync.notices.region'));
        expect(await axe(page, '[data-testid="sync-banner"]')).toEqual([]);
        const open = banner.getByTestId('sync-notice-open');
        const openMark = await ipcMark(page);
        await open.click();
        await expect(banner.getByTestId('sync-notice-open-line')).toHaveText(ts(lang, 'sync.openers.opened'));
        await expect(open).toBeFocused();
        expect((await callsSince(page, 'sync_notice_open', openMark)).map(({ args }) => args)).toEqual([{ id: change.id }]);
        await page.keyboard.press('Tab');
        await expect(banner.getByTestId('sync-banner-dismiss')).toBeFocused();
        const desk = page.locator('main[data-page]');
        async function checkBounds() {
          const [noticeBox, deskBox] = await Promise.all([banner.boundingBox(), desk.boundingBox()]);
          expect(noticeBox!.y + noticeBox!.height).toBeLessThanOrEqual(deskBox!.y);
        }
        await expect(page.getByTestId('write-view')).toBeVisible();
        await checkBounds();
        for (const view of ['corkboard', 'history'] as const) {
          await showView(page, view);
          await checkBounds();
        }
        await ui(page).projectMenuOpen.click();
        await ui(page).projectClose.click();
        await expect(ui(page).welcome).toBeVisible();
        await checkBounds();
        const mark = await ipcMark(page);
        await banner.getByTestId('sync-banner-dismiss').click();
        await expect(banner).toHaveCount(0);
        await expect(ui(page).settingsOpen).toBeFocused();
        expect((await callsSince(page, 'sync_notice_dismiss', mark)).map(({ args }) => args)).toEqual([{ id: change.id }]);
      });
    });

    test.describe(`urgent ${lang} ${theme}`, () => {
      test.use({ mockConfig: { ...seed, sync: { ...seed.sync, notices: [urgent] }, settings: { locale: lang, theme } } });
      test('Hide lasts for the launch and the effective day ends the banner', async ({ page }) => {
        await openSample(page);
        const banner = page.getByTestId('sync-banner');
        const hide = banner.getByTestId('sync-banner-dismiss');
        await expect(hide).toHaveText(ts(lang, 'sync.notices.hide'));
        await expect(banner.getByTestId('sync-notice-open')).toHaveText(ts(lang, 'sync.notices.readMore'));
        expect(await axe(page, '[data-testid="sync-banner"]')).toEqual([]);
        await ui(page).focusToggle.click();
        await expect(page.getByTestId('app')).toHaveAttribute('data-focus', 'true');
        await expect(banner).toHaveCount(0);
        await page.keyboard.press('Escape');
        await expect(hide).toBeVisible();
        await hide.click();
        await expect(banner).toHaveCount(0);
        await expect(ui(page).settingsOpen).toBeFocused();
        expect(await ipcCalls(page, 'sync_notice_dismiss')).toHaveLength(0);
        await page.reload();
        await expect(hide).toBeVisible();
        const effectiveDay = new Date(MOCK_T0 + DAY).toISOString().slice(0, 10);
        await page.clock.setFixedTime(new Date(`${effectiveDay}T00:15:00+07:00`));
        expect(await timers.flush(page, 'sync.noticeDay')).toBe(1);
        await expect(banner).toHaveCount(0);
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-notice-row')).toHaveCount(1);
      });
    });

    test.describe(`dismissal ${lang} ${theme}`, () => {
      test.use({ mockConfig: { ...seed, sync: { ...seed.sync, notices: [change] }, settings: { locale: lang, theme } } });
      test('Dismiss removes the last row and persists across reload', async ({ page }) => {
        await openSample(page);
        const banner = page.getByTestId('sync-banner');
        await expect(banner).toBeVisible();
        await openSettings(page, 'sync');
        const list = page.getByTestId('sync-notices');
        const dismiss = list.getByRole('button', { name: t(lang, 'toast.dismiss') });
        const line = list.getByTestId('sync-notices-line');
        await mock.syncHold(page, 'sync_notice_dismiss');
        await dismiss.focus();
        await dismiss.press('Enter');
        const heading = list.getByRole('heading');
        await expect(heading).toBeFocused();
        await expect(heading).toHaveCSS('outline-style', 'none');
        await expect(line).toHaveText(ts(lang, 'sync.notices.empty'));
        expect(await timers.flush(page, 'sync.noticeCall')).toBe(1);
        await expect(line).toHaveText(ts(lang, 'sync.generic.unreachable'));
        await expect(list.getByTestId('sync-notice-row')).toHaveCount(0);
        await mock.syncRelease(page);
        await expect(line).toHaveText(ts(lang, 'sync.notices.empty'));
        await expect(banner).toHaveCount(0);
        await page.reload();
        await waitForIpc(page, 'sync_notices');
        await expect(page.getByTestId('sync-banner-announce')).toBeAttached();
        await expect(banner).toHaveCount(0);
        await openSettings(page, 'sync');
        await expect(list.getByTestId('sync-notices-line')).toHaveText(ts(lang, 'sync.notices.empty'));
      });
    });
  }

  test.describe(`focus refresh ${lang}`, () => {
    test.use({ mockConfig: { ...seed, settings: { locale: lang } } });

    test('focus checks for publication only while signed in', async ({ page }) => {
      await openSample(page);
      const banner = page.getByTestId('sync-banner');
      const focus = () => page.evaluate(() => window.dispatchEvent(new Event('focus')));
      await waitForIpc(page, 'sync_notices');
      await expect(page.getByTestId('sync-banner-announce')).toBeAttached();
      await expect(banner).toHaveCount(0);
      await page.evaluate((n) => window.__kalemMock!.sync.publishNotice(n), change);
      let mark = await ipcMark(page);
      await focus();
      await waitForIpc(page, 'sync_notices', { since: mark });
      await expect(banner).toHaveCount(0);
      await page.evaluate((hour) => window.__kalemMock!.sync.advanceNoticeClock(hour), HOUR);
      await focus();
      await expect(banner).toBeVisible();

      await openSettings(page, 'sync');
      await mock.syncPush(page, 'keys-signed_out');
      await expect(page.getByTestId('sync-signedout')).toBeVisible();
      await expect(banner).toHaveCount(0);
      mark = await ipcMark(page);
      await focus();
      expect(await callsSince(page, 'sync_notices', mark)).toHaveLength(0);
      expect(await timers.pending(page, 'sync.noticeDay')).toBe(0);
    });

    test('a held load can finish after the slow line', async ({ page }) => {
      await openSample(page);
      await waitForIpc(page, 'sync_notices');
      await page.evaluate(({ notice, hour }) => {
        const sync = window.__kalemMock!.sync;
        sync.publishNotice(notice);
        sync.advanceNoticeClock(hour);
      }, { notice: noLink, hour: HOUR });
      await mock.syncHold(page, 'sync_notices');
      await openSettings(page, 'sync');
      const list = page.getByTestId('sync-notices');
      const line = list.getByTestId('sync-notices-line');
      await expect.poll(() => timers.pending(page, 'sync.noticeCall')).toBe(1);
      expect(await timers.flush(page, 'sync.noticeCall')).toBe(1);
      await expect(line).toHaveText(ts(lang, 'sync.generic.unreachable'));
      await mock.syncRelease(page);
      const unlinked = list.locator(`[data-id="${noLink.id}"]`);
      await expect(unlinked.getByTestId('sync-notice-dismiss')).toBeVisible();
      await expect(list.getByTestId('sync-notice-open')).toHaveCount(1);
      await expect(unlinked.getByTestId('sync-notice-open')).toHaveCount(0);
      await expect(line).toBeEmpty();
    });

    for (const [kind, message, key] of [
      ['busy', 'injected busy', 'sync.flow.busy'],
      ['io', "Sync's notices can't be saved right now", 'sync.flow.io'],
      ['io', 'injected transport', 'sync.generic.unreachable'],
    ] as const) {
      test(`a load failure reads ${key}`, async ({ page, guard }) => {
        guard.allow(/sync_notices rejected/);
        await openSample(page);
        await waitForIpc(page, 'sync_notices');
        await mock.syncFail(page, 'sync_notices', kind, message);
        await openSettings(page, 'sync');
        const list = page.getByTestId('sync-notices');
        await expect(list.getByTestId('sync-notices-line')).toHaveText(ts(lang, key));
        if (kind === 'busy') expect(await axe(page, '[data-testid="sync-notices"]')).toEqual([]);
      });
    }
  });

  test.describe(`notice day refresh ${lang}`, () => {
    test.use({ mockConfig: { ...seed, sync: { ...seed.sync, notices: [urgent] }, settings: { locale: lang } } });
    for (const event of ['focus', 'visibilitychange'] as const) {
      test(`${event} refreshes the date without waiting for midnight's timer`, async ({ page }) => {
        await openSample(page);
        const banner = page.getByTestId('sync-banner');
        await expect(banner).toBeVisible();
        expect(await timers.pending(page, 'sync.noticeDay')).toBe(1);
        const effectiveDay = new Date(MOCK_T0 + DAY).toISOString().slice(0, 10);
        await page.clock.setFixedTime(new Date(`${effectiveDay}T00:15:00+07:00`));
        await expect(banner).toBeVisible();
        await page.evaluate((name) => (name === 'focus' ? window : document).dispatchEvent(new Event(name)), event);
        await expect(banner).toHaveCount(0);
        expect(await timers.pending(page, 'sync.noticeDay')).toBe(1);
      });
    }
  });

  test.describe(`signed out ${lang}`, () => {
    test.use({ mockConfig: { ...seed, sync: { account: 'out', notices: [change] }, settings: { locale: lang } } });
    test('the choice does not fetch; Sign up still fetches its notices', async ({ page }) => {
      await openSample(page);
      await openSettings(page, 'sync');
      const choice = page.getByTestId('sync-signedout');
      await expect(choice.getByTestId('sync-signup-open')).toBeVisible();
      await expect(page.getByTestId('sync-banner')).toHaveCount(0);
      expect(await ipcCalls(page, 'sync_notices')).toHaveLength(0);
      await choice.getByTestId('sync-signup-open').click();
      await waitForIpc(page, 'sync_notices');
      await expect(choice.getByTestId('sync-signup-legal')).toBeVisible();
      await expect(page.getByTestId('sync-banner')).toHaveCount(0);
    });
  });
}
