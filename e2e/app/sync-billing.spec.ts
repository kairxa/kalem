import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { ts } from '../helpers/i18n';
import { callsSince, ipcMark, mock } from '../helpers/ipc';
import { openSample, openSettings } from '../helpers/ui';

const SYNC_SEED = { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial' } } as const;

const VALID = 'KALEM-VALID-1';
const USED = 'KALEM-USED-1';
const NOT_APPLICABLE = 'KALEM-NOTA-1';
const TRIAL = 'KALEM-TRIAL-1';
const PAID_DAY = 1807776000000;
const TRIAL_DAY = 1802592000000;
const ACTIVE_UNTIL = 1796100000000;
const REFUNDED_UNTIL = 1793500000000;
const REFUNDED_ENDED = 1793000000000;

const day =
  (lang: 'en' | 'id') =>
  (millis: number): string =>
    new Intl.DateTimeFormat(lang === 'en' ? 'en-GB' : 'id-ID', {
      day: 'numeric',
      month: 'short',
      year: 'numeric',
      timeZone: 'Asia/Jakarta',
    }).format(new Date(millis));

test.describe('sync billing', () => {
  for (const lang of ['en', 'id'] as const) {
    test.describe(lang, () => {
      test.use({ mockConfig: { ...SYNC_SEED, settings: { locale: lang } } });

      test('unknown, used, and inapplicable codes read their lines and keep the draft', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const form = page.getByTestId('sync-redeem');
        await expect(form.getByRole('heading')).toHaveText(ts(lang, 'sync.billing.redeemTitle'));
        for (const [code, key] of [
          ['KALEM-nope', 'sync.billing.codeUnknown'],
          [USED, 'sync.billing.codeUsed'],
          [NOT_APPLICABLE, 'sync.billing.codeNotApplicable'],
        ] as const) {
          await form.getByTestId('sync-redeem-code').fill(code);
          await form.getByTestId('sync-redeem-go').click();
          await expect(form.getByTestId('sync-redeem-note')).toHaveText(ts(lang, key));
          await expect(form.getByTestId('sync-redeem-code')).toHaveValue(code);
        }
      });

      test('a months code lands paid time, feeds the account block, and redacts the code', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const form = page.getByTestId('sync-redeem');
        const mark = await ipcMark(page);
        await form.getByTestId('sync-redeem-code').fill(VALID);
        await form.getByTestId('sync-redeem-go').click();
        await expect(form.getByTestId('sync-redeem-note')).toHaveText(ts(lang, 'sync.billing.redeemed', { day: day(lang)(PAID_DAY) }));
        await expect(form.getByTestId('sync-redeem-code')).toHaveValue('');
        const block = page.getByTestId('sync-account');
        await expect(block.locator('p.state')).toHaveText(ts(lang, 'sync.account.stateActive'));
        await expect(block).toContainText(ts(lang, 'sync.account.paidUntil', { day: day(lang)(PAID_DAY) }));
        await expect(block).toContainText(ts(lang, 'sync.account.codeUntil', { day: day(lang)(PAID_DAY) }));
        await expect(block).not.toContainText(ts(lang, 'sync.account.deleteOn', { day: '' }).slice(0, 8));
        const calls = await callsSince(page, 'sync_redeem', mark);
        expect(calls).toHaveLength(1);
        expect(calls[0].args).toEqual({ code: '[redacted]' });
      });

      test('a redeem that lands while the block reads offline replaces the offline form', async ({ page }) => {
        await openSample(page);
        await mock.syncAnswer(page, 'sync_account', 'offline');
        await openSettings(page, 'sync');
        const block = page.getByTestId('sync-account');
        await expect(block.locator('p.state')).toHaveText(ts(lang, 'sync.account.stateTrial'));
        await expect(block).toContainText(ts(lang, 'sync.account.offline'));
        const form = page.getByTestId('sync-redeem');
        await form.getByTestId('sync-redeem-code').fill(VALID);
        await form.getByTestId('sync-redeem-go').click();
        await expect(form.getByTestId('sync-redeem-note')).toContainText(ts(lang, 'sync.billing.redeemed', { day: '' }).slice(0, 11));
        await expect(block).not.toContainText(ts(lang, 'sync.account.offline'));
        await expect(block).toContainText(ts(lang, 'sync.account.paidUntil', { day: day(lang)(PAID_DAY) }));
      });

      test('a trial code lands trial days only', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const form = page.getByTestId('sync-redeem');
        await form.getByTestId('sync-redeem-code').fill(TRIAL);
        await form.getByTestId('sync-redeem-go').click();
        await expect(form.getByTestId('sync-redeem-note')).toHaveText(
          ts(lang, 'sync.billing.redeemedTrial', { day: day(lang)(TRIAL_DAY) }),
        );
        await expect(page.getByTestId('sync-account')).toContainText(ts(lang, 'sync.account.trialUntil', { day: day(lang)(TRIAL_DAY) }));
      });

      test('double Enter sends one redeem call, with Redeeming under the control', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const form = page.getByTestId('sync-redeem');
        await form.getByTestId('sync-redeem-code').fill(VALID);
        const announce = page.getByTestId('sync-redeem-announce');
        await expect(announce).toHaveText('');
        const mark = await ipcMark(page);
        await mock.syncHold(page, 'sync_redeem');
        await form.getByTestId('sync-redeem-code').press('Enter');
        await form.getByTestId('sync-redeem-code').press('Enter');
        await expect(form).toContainText(ts(lang, 'sync.busy.redeeming'));
        await expect(announce).toContainText(ts(lang, 'sync.busy.redeeming'));
        await mock.syncRelease(page);
        await expect(form.getByTestId('sync-redeem-note')).toContainText(ts(lang, 'sync.billing.redeemed', { day: '' }).slice(0, 11));
        await expect(announce).toContainText(ts(lang, 'sync.billing.redeemed', { day: '' }).slice(0, 11));
        expect(await callsSince(page, 'sync_redeem', mark)).toHaveLength(1);
      });

      test('keys_unavailable and a rejection read inline, retry is another press', async ({ page, guard }) => {
        guard.allow(/sync_redeem rejected: .*"kind":"io"/);
        await openSample(page);
        await openSettings(page, 'sync');
        const form = page.getByTestId('sync-redeem');
        await form.getByTestId('sync-redeem-code').fill(VALID);
        await mock.syncAnswer(page, 'sync_redeem', 'keys_unavailable');
        await form.getByTestId('sync-redeem-go').click();
        await expect(form.getByTestId('sync-redeem-note')).toHaveText(ts(lang, 'sync.keys.unavailable'));
        expect(await axe(page, '[data-testid="sync-redeem"]')).toEqual([]);
        await mock.syncAnswer(page, 'sync_redeem', 'reject');
        await form.getByTestId('sync-redeem-go').click();
        await expect(form.getByTestId('sync-redeem-note')).toHaveText(ts(lang, 'sync.generic.unreachable'));
        await form.getByTestId('sync-redeem-go').click();
        await expect(form.getByTestId('sync-redeem-note')).toContainText(ts(lang, 'sync.billing.redeemed', { day: '' }).slice(0, 11));
      });

      test('rows: the status as given, until, and the ended line', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-billing');
        const rows = section.getByTestId('sync-billing-row');
        await expect(rows).toHaveCount(2);
        await expect(rows.nth(0)).toContainText(ts(lang, 'sync.billing.statusActive'));
        await expect(rows.nth(0)).toContainText(ts(lang, 'sync.billing.rowPaidUntil', { day: day(lang)(ACTIVE_UNTIL) }));
        await expect(rows.nth(1)).toContainText(ts(lang, 'sync.billing.statusRefunded'));
        await expect(rows.nth(1)).toContainText(ts(lang, 'sync.billing.rowEnded', { day: day(lang)(REFUNDED_ENDED) }));
        await expect(rows.nth(1)).toContainText(ts(lang, 'sync.billing.rowOriginalUntil', { day: day(lang)(REFUNDED_UNTIL) }));
        expect(await axe(page, '[data-testid="sync-billing"]')).toEqual([]);
      });

      test('keys_unavailable and a rejection on the rows, each with a retry that lands', async ({ page, guard }) => {
        guard.allow(/sync_billing rejected: .*"kind":"io"/);
        await openSample(page);
        await mock.syncAnswer(page, 'sync_billing', 'keys_unavailable');
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-billing');
        await expect(section).toContainText(ts(lang, 'sync.keys.unavailable'));
        await section.getByTestId('sync-billing-retry').click();
        await expect(section.getByTestId('sync-billing-row')).toHaveCount(2);
        await page.keyboard.press('Escape');
        await mock.syncAnswer(page, 'sync_billing', 'reject');
        await openSettings(page, 'sync');
        await expect(section).toContainText(ts(lang, 'sync.generic.unreachable'));
        await section.getByTestId('sync-billing-retry').click();
        await expect(section.getByTestId('sync-billing-row')).toHaveCount(2);
      });

      test('Manage billing opens the portal: announced, recorded, and no URL crosses', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-billing');
        const announce = section.getByTestId('sync-portal-announce');
        await expect(announce).toHaveText('');
        const mark = await ipcMark(page);
        await section.getByTestId('sync-portal-open').click();
        await expect(announce).toHaveText(ts(lang, 'sync.openers.opened'));
        expect(await mock.syncOpened(page)).toEqual(['sync_portal_open']);
        const calls = await callsSince(page, 'sync_portal_open', mark);
        expect(calls).toHaveLength(1);
        expect(calls[0].args ?? {}).toEqual({});
      });

      test('portal refused, keys_unavailable, and Opening', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-billing');
        const announce = section.getByTestId('sync-portal-announce');
        await mock.syncAnswer(page, 'sync_portal_open', 'refused');
        await section.getByTestId('sync-portal-open').click();
        await expect(section.getByTestId('sync-billing-line')).toHaveText(ts(lang, 'sync.openers.refused'));
        await expect(announce).toHaveText(ts(lang, 'sync.openers.refused'));
        await mock.syncAnswer(page, 'sync_portal_open', 'keys_unavailable');
        await section.getByTestId('sync-portal-open').click();
        await expect(section.getByTestId('sync-billing-line')).toHaveText(ts(lang, 'sync.keys.unavailable'));
        await mock.syncHold(page, 'sync_portal_open');
        await section.getByTestId('sync-portal-open').click();
        await expect(section).toContainText(ts(lang, 'sync.busy.opening'));
        await mock.syncRelease(page);
        await expect(announce).toHaveText(ts(lang, 'sync.openers.opened'));
      });

      test('Subscribe opens checkout; a hidden answer re-reads the offer, then opens', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-billing');
        const subscribe = section.getByTestId('sync-checkout-open');
        await expect(subscribe).toHaveText(ts(lang, 'sync.billing.subscribe'));
        await expect(section.getByTestId('sync-checkout-announce')).toHaveText('');
        const mark = await ipcMark(page);
        await mock.syncAnswer(page, 'sync_checkout_open', 'hidden');
        await subscribe.click();
        await expect(section.getByTestId('sync-billing-line')).toHaveText(ts(lang, 'sync.billing.checkoutHidden'));
        await expect(section.getByTestId('sync-checkout-announce')).toHaveText(ts(lang, 'sync.billing.checkoutHidden'));
        expect(await callsSince(page, 'sync_account', mark)).toHaveLength(1);
        await expect(subscribe).toBeVisible();
        await expect(subscribe).toBeFocused();
        await subscribe.click();
        await expect(section.getByTestId('sync-checkout-announce')).toHaveText(ts(lang, 'sync.openers.opened'));
        expect(await mock.syncOpened(page)).toEqual(['sync_checkout_open', 'sync_checkout_open']);
      });

      test('Subscribe refused reads its line', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-billing');
        await mock.syncAnswer(page, 'sync_checkout_open', 'refused');
        await section.getByTestId('sync-checkout-open').click();
        await expect(section.getByTestId('sync-billing-line')).toHaveText(ts(lang, 'sync.openers.refused'));
        await expect(section.getByTestId('sync-checkout-announce')).toHaveText(ts(lang, 'sync.openers.refused'));
      });

      test('quota jumps land on Subscribe and the redeem field', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await mock.syncPush(page, 'limits-quota');
        const row = page.getByTestId('sync-row').filter({ hasText: ts(lang, 'sync.row.quota') });
        const lineId = await row.locator('p').first().getAttribute('id');
        await expect(row.getByTestId('sync-row-subscribe')).toHaveAttribute('aria-describedby', lineId!);
        await expect(row.getByTestId('sync-row-redeem')).toHaveAttribute('aria-describedby', lineId!);
        const jump = row.getByTestId('sync-row-subscribe');
        await jump.click();
        await expect(page.getByTestId('sync-checkout-open')).toBeFocused();
        await row.getByTestId('sync-row-redeem').click();
        await expect(page.getByTestId('sync-redeem-code')).toBeFocused();
      });

      test('near-cap carries the same two jumps', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await mock.syncPush(page, 'limits-near-cap');
        const row = page.getByTestId('sync-row').filter({ hasText: ts(lang, 'sync.row.nearCap') });
        await expect(row.getByTestId('sync-row-subscribe')).toHaveText(ts(lang, 'sync.billing.subscribe'));
        await row.getByTestId('sync-row-redeem').click();
        await expect(page.getByTestId('sync-redeem-code')).toBeFocused();
      });
    });

    test.describe(`${lang} empty billing`, () => {
      test.use({
        mockConfig: { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial', billing: 0 }, settings: { locale: lang } },
      });

      test('no subscriptions reads the empty line', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-billing');
        await expect(section).toContainText(ts(lang, 'sync.billing.empty'));
        await expect(section.getByTestId('sync-billing-row')).toHaveCount(0);
      });
    });

    test.describe(`${lang} no customer`, () => {
      test.use({
        mockConfig: { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial', customer: false }, settings: { locale: lang } },
      });

      test('Manage billing with no customer reads its line', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-billing');
        await section.getByTestId('sync-portal-open').click();
        await expect(section.getByTestId('sync-billing-line')).toHaveText(ts(lang, 'sync.billing.noCustomer'));
      });
    });

    test.describe(`${lang} read_only`, () => {
      test.use({
        mockConfig: { capabilities: { sync: true }, sync: { book: 'synced', account: 'read_only' }, settings: { locale: lang } },
      });

      test('a months code activates read_only: Paid, the paid and code rows, no delete row', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const block = page.getByTestId('sync-account');
        await expect(block.locator('p.state')).toHaveText(ts(lang, 'sync.account.stateReadOnly'));
        const form = page.getByTestId('sync-redeem');
        await form.getByTestId('sync-redeem-code').fill(VALID);
        await form.getByTestId('sync-redeem-go').click();
        await expect(form.getByTestId('sync-redeem-note')).toHaveText(ts(lang, 'sync.billing.redeemed', { day: day(lang)(PAID_DAY) }));
        await expect(block.locator('p.state')).toHaveText(ts(lang, 'sync.account.stateActive'));
        await expect(block).toContainText(ts(lang, 'sync.account.paidUntil', { day: day(lang)(PAID_DAY) }));
        await expect(block).toContainText(ts(lang, 'sync.account.codeUntil', { day: day(lang)(PAID_DAY) }));
        await expect(block).not.toContainText(ts(lang, 'sync.account.deleteOn', { day: '' }).slice(0, 8));
        await expect(block).not.toContainText(ts(lang, 'sync.account.trialUntil', { day: '' }).slice(0, 8));
      });
    });

    test.describe(`${lang} no checkout`, () => {
      test.use({
        mockConfig: { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial', checkout: false }, settings: { locale: lang } },
      });

      test('Subscribe hides without the offer (Manage billing stays)', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const section = page.getByTestId('sync-billing');
        await expect(section.getByTestId('sync-portal-open')).toBeVisible();
        await expect(section.getByTestId('sync-checkout-open')).toHaveCount(0);
      });

      test('quota rows offer only Redeem without the offer', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await mock.syncPush(page, 'limits-quota');
        const row = page.getByTestId('sync-row').filter({ hasText: ts(lang, 'sync.row.quota') });
        await expect(row.getByTestId('sync-row-redeem')).toHaveText(ts(lang, 'sync.billing.redeem'));
        await expect(row.getByTestId('sync-row-subscribe')).toHaveCount(0);
      });
    });

    test.describe(`${lang} 402`, () => {
      test.use({ mockConfig: { capabilities: { sync: true }, sync: { stop: '402' }, settings: { locale: lang } } });

      test("the 402 screen's Subscribe opens checkout; its Redeem jumps to the form", async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const screen = page.getByTestId('sync-stop-payment');
        await expect(screen.getByTestId('sync-402-announce')).toHaveText('');
        const mark = await ipcMark(page);
        await screen.getByTestId('sync-402-subscribe').click();
        await expect(screen.getByTestId('sync-402-announce')).toHaveText(ts(lang, 'sync.openers.opened'));
        expect(await mock.syncOpened(page)).toEqual(['sync_checkout_open']);
        expect((await callsSince(page, 'sync_checkout_open', mark)).map((c) => c.args ?? {})).toEqual([{}]);
        await screen.getByTestId('sync-402-redeem').click();
        await expect(page.getByTestId('sync-redeem-code')).toBeFocused();
      });

      test("a hidden answer on the 402 screen re-reads, announces, and keeps the focus", async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const screen = page.getByTestId('sync-stop-payment');
        const subscribe = screen.getByTestId('sync-402-subscribe');
        await expect(screen.getByTestId('sync-402-announce')).toHaveText('');
        const mark = await ipcMark(page);
        await mock.syncAnswer(page, 'sync_checkout_open', 'hidden');
        await subscribe.click();
        await expect(screen.getByTestId('sync-402-line')).toHaveText(ts(lang, 'sync.billing.checkoutHidden'));
        await expect(screen.getByTestId('sync-402-announce')).toHaveText(ts(lang, 'sync.billing.checkoutHidden'));
        expect(await callsSince(page, 'sync_account', mark)).toHaveLength(1);
        await expect(subscribe).toBeVisible();
        await expect(subscribe).toBeFocused();
      });

      test('a landed code lifts the 402 and activates the block', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-stop-payment')).toBeVisible();
        await expect(page.getByTestId('sync-account').locator('p.state')).toHaveText(ts(lang, 'sync.account.stateReadOnly'));
        const form = page.getByTestId('sync-redeem');
        await form.getByTestId('sync-redeem-code').fill(VALID);
        await form.getByTestId('sync-redeem-go').click();
        await expect(form.getByTestId('sync-redeem-note')).toHaveText(ts(lang, 'sync.billing.redeemed', { day: day(lang)(PAID_DAY) }));
        await expect(page.getByTestId('sync-stop-payment')).toHaveCount(0);
        await expect(page.getByTestId('sync-account').locator('p.state')).toHaveText(ts(lang, 'sync.account.stateActive'));
      });
    });

    test.describe(`${lang} 402 no checkout`, () => {
      test.use({ mockConfig: { capabilities: { sync: true }, sync: { stop: '402', checkout: false }, settings: { locale: lang } } });

      test("the 402 screen hides Subscribe without the offer (Redeem stays)", async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const screen = page.getByTestId('sync-stop-payment');
        await expect(screen.getByTestId('sync-402-redeem')).toBeVisible();
        await expect(screen.getByTestId('sync-402-subscribe')).toHaveCount(0);
      });
    });

    test.describe(`light ${lang}`, () => {
      test.use({ mockConfig: { ...SYNC_SEED, settings: { locale: lang, theme: 'light' } } });

      test('axe over billing', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-billing-row')).toHaveCount(2);
        expect(await axe(page, '[data-testid="sync-billing"]')).toEqual([]);
        await mock.syncPush(page, 'stop-402');
        await expect(page.getByTestId('sync-402-subscribe')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-stop-payment"]')).toEqual([]);
      });

      test('axe over the redeem error', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const form = page.getByTestId('sync-redeem');
        await form.getByTestId('sync-redeem-code').fill(VALID);
        await mock.syncAnswer(page, 'sync_redeem', 'keys_unavailable');
        await form.getByTestId('sync-redeem-go').click();
        await expect(form.getByTestId('sync-redeem-note')).toHaveText(ts(lang, 'sync.keys.unavailable'));
        expect(await axe(page, '[data-testid="sync-redeem"]')).toEqual([]);
      });
    });
  }
});

for (const locale of ['en', 'id'] as const) {
  for (const theme of ['dark', 'light'] as const) {
    test.describe(`section divider in ${locale} ${theme}`, () => {
      test.use({ mockConfig: { ...SYNC_SEED, settings: { locale, theme } } });

      test('draws one divider between Devices and Billing', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const lastDevice = page.getByTestId('sync-device-row').last();
        const billing = page.getByTestId('sync-billing');
        await expect(lastDevice).toBeVisible();
        await expect(billing.getByRole('heading').first()).toBeVisible();
        const bottom = await lastDevice.evaluate((row) => getComputedStyle(row).borderBottomWidth);
        const top = await billing.evaluate((section) => getComputedStyle(section).borderTopWidth);
        expect([bottom, top].filter((width) => Number.parseFloat(width) > 0)).toEqual(['1px']);
      });
    });
  }
}
