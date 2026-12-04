import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { ts } from '../helpers/i18n';
import { callsSince, ipcMark, mock, timers } from '../helpers/ipc';
import { expectNoKitLeak } from '../helpers/kit-leak';
import { expectKitRequiresTypeBack } from '../helpers/sync-kit';
import { openSample, openSettings } from '../helpers/ui';

const FLOW = { capabilities: { sync: true } } as const;
const OFFERED = 'abacus lantern harbour ferry tide';

test.describe('sync signup', () => {
  for (const lang of ['en', 'id'] as const) {
    test.describe(lang, () => {
      test.use({ mockConfig: { ...FLOW, settings: { locale: lang } } });

      test('the notices come first, with Continue gated until they load', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await expect(flow.getByTestId('sync-signup-legal')).toHaveText(ts(lang, 'sync.signup.legalHeading'));
        await expect(flow.getByTestId('sync-signup-legal')).toBeFocused();
        await expect(flow.getByTestId('sync-signup-continue')).toBeVisible();
        const notices = flow.locator('.notices li');
        await expect(notices).toHaveCount(2);
        await expect(flow.getByTestId('sync-signup-continue')).toHaveAttribute('aria-disabled', 'false');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-login')).toBeVisible();
        await expect(flow.getByTestId('sync-signup-login')).toBeFocused();
        expect(await axe(page, '[data-testid="sync-signedout"]')).toEqual([]);
      });

      test('CB6 legal copy and both links are available while notices load', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await mock.syncHold(page, 'sync_notices');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        const body = flow.getByTestId('sync-signup-legal-body');
        const terms = lang === 'id' ? 'ketentuan' : 'terms';
        const privacy = lang === 'id' ? 'Kebijakan privasi' : 'privacy policy';
        const base = lang === 'id' ? 'https://kalem.ink/id' : 'https://kalem.ink';
        await expect(body).toHaveText(lang === 'id'
          ? 'Membuat akun berarti kamu setuju dengan ketentuan Kalem Sync. Kebijakan privasi menjelaskan apa yang disimpan layanan ini dan apa yang tidak pernah dilihatnya.'
          : 'Creating an account means you agree to the Kalem Sync terms. The privacy policy says what the service keeps and what it never sees.');
        const mark = await ipcMark(page);
        for (const [document, name] of [['terms', terms], ['privacy', privacy]] as const) {
          const link = body.getByRole('link', { name, exact: true });
          await expect(link).toHaveAttribute('href', `${base}/${document}`);
          await link.focus();
          await link.press('Enter');
        }
        expect((await callsSince(page, 'sync_legal_open', mark)).map((c) => c.args)).toEqual([
          { document: 'terms', indonesian: lang === 'id' },
          { document: 'privacy', indonesian: lang === 'id' },
        ]);
        await expect(flow.getByTestId('sync-signup-continue')).toBeDisabled();
        await mock.syncRelease(page);
      });

      test('CB6 the 13+ line precedes server notices', async ({ page, guard }) => {
        guard.allow(/sync_notices rejected: .*"kind":"io"/);
        await openSample(page);
        await mock.syncFail(page, 'sync_notices', 'io');
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        const age = lang === 'id' ? 'Kalem Sync untuk usia 13 tahun ke atas.' : 'Kalem Sync is for people 13 or older.';
        await expect(flow.getByTestId('sync-signup-line')).toBeVisible();
        await expect(flow.getByTestId('sync-signup-legal-body')).toBeVisible();
        await expect(flow.getByTestId('sync-signup-age')).toHaveText(age);
        await flow.getByTestId('sync-signup-retry').click();
        await expect(flow.locator('[data-testid="sync-signup-age"] + .notices li')).toHaveCount(2);
        await expect(flow.getByTestId('sync-signup-age')).toHaveText(age);
      });

      test('CB6 Copy uses the displayed sign-in number and announces success', async ({ page, context }) => {
        await context.grantPermissions(['clipboard-read', 'clipboard-write']);
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-number-kind').check();
        const number = await flow.getByTestId('sync-signup-number').innerText();
        const button = flow.getByRole('button', { name: lang === 'id' ? 'Salin' : 'Copy', exact: true });
        const status = flow.getByRole('status').filter({ hasText: lang === 'id' ? 'Tersalin.' : 'Copied.' });
        await expect(status).toHaveCount(0);
        await timers.hold(page, 'sync.copyStatus');
        await button.focus();
        await button.press('Enter');
        await expect(status).toBeVisible();
        expect(await page.evaluate(async (expected) => await navigator.clipboard.readText() === expected, number)).toBe(true);
        await expect(button).toBeFocused();
        await flow.getByTestId('sync-signup-new-number').click();
        await expect(status).toHaveCount(0);
        await expect(flow.getByTestId('sync-signup-number')).not.toHaveText(number);
        const rerolled = await flow.getByTestId('sync-signup-number').innerText();
        await button.focus();
        await button.press('Enter');
        await expect(status).toBeVisible();
        expect(await page.evaluate(async (expected) => await navigator.clipboard.readText() === expected, rerolled)).toBe(true);
        await expect(button).toBeFocused();
        await timers.flush(page, 'sync.copyStatus');
        await expect(status).toHaveCount(0);
      });

      test('CB6 Copy uses the exact offered and masked password and announces success', async ({ page, context }) => {
        await context.grantPermissions(['clipboard-read', 'clipboard-write']);
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('reader');
        await flow.getByTestId('sync-signup-continue').click();
        const button = flow.getByRole('button', { name: lang === 'id' ? 'Salin' : 'Copy', exact: true });
        const status = flow.getByRole('status').filter({ hasText: lang === 'id' ? 'Tersalin.' : 'Copied.' });
        await expect(flow.getByTestId('sync-signup-pass-words')).toHaveText(OFFERED);
        await timers.hold(page, 'sync.copyStatus');
        const copy = async (expected: string) => {
          await expect(status).toHaveCount(0);
          await button.focus();
          await button.press('Enter');
          await expect(status).toBeVisible();
          expect(await page.evaluate(async (value) => await navigator.clipboard.readText() === value, expected)).toBe(true);
          await expect(button).toBeFocused();
          await timers.flush(page, 'sync.copyStatus');
          await expect(status).toHaveCount(0);
        };
        await copy(OFFERED);
        await timers.hold(page, 'sync.strength');
        await flow.getByTestId('sync-signup-pass-write-own').click();
        const field = flow.getByTestId('sync-signup-pass-field');
        await expect(field).toHaveAttribute('type', 'password');
        const masked = '  make-believe passphrase  ';
        await field.fill(masked);
        await copy(masked);
        await expect(field).toHaveAttribute('type', 'password');
      });

      test('Back waits while the terms load', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await mock.syncHold(page, 'sync_notices');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await expect(flow.getByTestId('sync-signup-legal')).toBeVisible();
        await expect(flow.getByTestId('sync-signup-back')).toHaveAttribute('aria-disabled', 'true');
        await flow.getByTestId('sync-signup-back').click({ force: true });
        await expect(flow.getByTestId('sync-signup-legal')).toBeVisible();
        await mock.syncRelease(page);
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-login')).toBeVisible();
      });

      test('terms that fail to load block Continue until the retry lands', async ({ page, guard }) => {
        guard.allow(/sync_notices rejected: .*"kind":"io"/);
        await openSample(page);
        await mock.syncFail(page, 'sync_notices', 'io');
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await expect(flow.getByTestId('sync-signup-line')).toHaveText(ts(lang, 'sync.signup.termsFailed'));
        await expect(flow.getByTestId('sync-signup-continue')).toHaveCount(0);
        await flow.getByTestId('sync-signup-retry').click();
        await expect(flow.getByTestId('sync-signup-continue')).toBeVisible();
        await expect(flow.getByTestId('sync-signup-line')).toHaveCount(0);
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-login')).toBeVisible();
      });

      test('both login kinds; a blank username goes nowhere', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-login')).toBeVisible();
        await expect(flow.getByTestId('sync-signup-continue')).toHaveAttribute('aria-disabled', 'true');
        await flow.getByTestId('sync-signup-continue').click({ force: true });
        await expect(flow.getByTestId('sync-signup-login')).toBeVisible();
        await expect(flow.getByTestId('sync-signup-password-head')).toHaveCount(0);
        await flow.getByTestId('sync-signup-username').fill('pena-biru');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-password-head')).toBeVisible();
        await flow.getByTestId('sync-signup-back').click();
        await expect(flow.getByTestId('sync-signup-username-hint')).toContainText(ts(lang, 'sync.signup.usernameHint'));
        await flow.getByTestId('sync-signup-use-number').click();
        await expect(flow.getByTestId('sync-signup-number-kind')).toBeFocused();
        const number = flow.getByTestId('sync-signup-number');
        await expect(number).toBeVisible();
        const firstNumber = await number.textContent();
        expect(firstNumber).toMatch(/^[0-9]{4} [0-9]{4} [0-9]{4} [0-9]{4}$/);
        await flow.getByTestId('sync-signup-new-number').click();
        await expect(number).not.toHaveText(firstNumber!);
        await expect(number).toHaveText(/^[0-9]{4} [0-9]{4} [0-9]{4} [0-9]{4}$/);
        await expect(flow).toContainText(ts(lang, 'sync.signup.numberNote'));
        await expect(flow).toContainText(ts(lang, 'sync.signup.numberMade'));
        expect(await axe(page, '[data-testid="sync-signedout"]')).toEqual([]);
      });

      test('Enter in the username advances once when Continue is enabled', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        const username = flow.getByTestId('sync-signup-username');
        await username.fill('  ');
        await expect(flow.getByTestId('sync-signup-continue')).toBeDisabled();
        await username.press('Enter');
        await expect(username).toBeFocused();
        await username.fill('pena-biru');
        await expect(flow.getByTestId('sync-signup-continue')).toBeEnabled();
        const since = await ipcMark(page);
        await username.press('Enter');
        await page.keyboard.press('Enter');
        await expect(flow.getByTestId('sync-signup-password-head')).toBeFocused();
        await expect(flow.getByTestId('sync-signup-pass-words')).toHaveText(OFFERED);
        expect(await callsSince(page, 'sync_passphrase', since)).toHaveLength(1);
      });

      test('the password heading stands alone and the field keeps its accessible name', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        const password = ts(lang, 'sync.field.password');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('pena-biru');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByRole('heading', { name: password, exact: true })).toBeVisible();
        await expect(flow.getByTestId('sync-signup-pass-words-label')).toHaveCSS('clip-path', 'inset(50%)');
        await flow.getByTestId('sync-signup-pass-write-own').click();
        await expect(flow.getByTestId('sync-signup-pass-field')).toHaveAccessibleName(password);
        await expect(flow.locator('label').filter({ hasText: password })).toHaveCSS('clip-path', 'inset(50%)');
      });

      test('the blurb hides during the flow, and Back returns it with the focus', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        const signedOut = page.getByTestId('sync-signedout');
        await expect(signedOut).toContainText(ts(lang, 'sync.signedOut.line1'));
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await expect(flow.getByTestId('sync-signup-legal')).toBeVisible();
        await expect(signedOut).not.toContainText(ts(lang, 'sync.signedOut.line1'));
        await expect(signedOut).not.toContainText(ts(lang, 'sync.signedOut.line2'));
        await flow.getByTestId('sync-signup-back').click();
        await expect(signedOut).toContainText(ts(lang, 'sync.signedOut.line1'));
        await expect(page.getByTestId('sync-signup-open')).toBeFocused();
      });

      test('five words by default, metered strong; New words asks again', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('reader');
        const mark = await ipcMark(page);
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-words')).toHaveText(OFFERED);
        await expect(flow).toContainText(ts(lang, 'sync.password.noReset'));
        await expect(flow.getByTestId('sync-signup-pass-meter')).toHaveText(ts(lang, 'sync.strength.strong'));
        await expect(flow.getByTestId('sync-signup-pass-announce')).toHaveText(ts(lang, 'sync.strength.strong'));
        expect(await callsSince(page, 'sync_passphrase', mark)).toHaveLength(1);
        for (const call of await callsSince(page, 'sync_strength', mark)) {
          expect(call.args).toEqual({ login: '[redacted]', password: '[redacted]' });
        }
        await flow.getByTestId('sync-signup-pass-new-words').click();
        await expect.poll(async () => (await callsSince(page, 'sync_passphrase', mark)).length).toBe(2);
        expect(await axe(page, '[data-testid="sync-signedout"]')).toEqual([]);
      });

      test('write your own: the switch, Show/Hide, and the meter words', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('reader');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-words')).toBeVisible();
        await flow.getByTestId('sync-signup-pass-write-own').click();
        const field = flow.getByTestId('sync-signup-pass-field');
        await expect(field).toBeVisible();
        await expect(field).toBeFocused();
        await field.fill('aa');
        await expect(flow.getByTestId('sync-signup-pass-meter')).toHaveText(ts(lang, 'sync.strength.weak'));
        await field.fill('lentera123');
        await expect(flow.getByTestId('sync-signup-pass-meter')).toHaveText(ts(lang, 'sync.strength.mid'));
        await expect(field).toHaveAttribute('type', 'password');
        await flow.getByTestId('sync-signup-pass-show').click();
        await expect(field).toHaveAttribute('type', 'text');
        await flow.getByTestId('sync-signup-pass-show').click();
        await expect(field).toHaveAttribute('type', 'password');
        const show = flow.getByTestId('sync-signup-pass-show');
        expect(await show.getAttribute('aria-controls')).toBe(await field.getAttribute('id'));
        const showFor = await show.getAttribute('aria-describedby');
        expect(
          await flow.evaluate((el, id) => el.querySelector(`#${CSS.escape(id!)}`)?.textContent, showFor),
        ).toContain(ts(lang, 'sync.field.password'));
        await flow.getByTestId('sync-signup-pass-five-words').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toHaveText(ts(lang, 'sync.strength.strong'));
      });

      test('a weak password refuses on submit; the debounce scores once per pause', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('reader');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-pass-write-own').click();
        await timers.hold(page, 'sync.strength');
        const mark = await ipcMark(page);
        await flow.getByTestId('sync-signup-pass-field').pressSequentially('abc');
        expect(await timers.pending(page, 'sync.strength')).toBe(1);
        expect(await callsSince(page, 'sync_strength', mark)).toHaveLength(0);
        await timers.flush(page, 'sync.strength');
        expect(await callsSince(page, 'sync_strength', mark)).toHaveLength(1);
        expect(await timers.pending(page, 'sync.strength')).toBe(0);
        await timers.release(page, 'sync.strength');
        await flow.getByTestId('sync-signup-pass-field').fill('aa');
        await expect(flow.getByTestId('sync-signup-pass-meter')).toHaveText(ts(lang, 'sync.strength.weak'));
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-line')).toHaveText(ts(lang, 'sync.strength.tooWeak'));
        await expect(flow.getByTestId('sync-signup-password-head')).toBeVisible();
      });

      test('an empty own password never passes: the button waits, a press refuses', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('reader');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-words')).toBeVisible();
        await flow.getByTestId('sync-signup-pass-write-own').click();
        const field = flow.getByTestId('sync-signup-pass-field');
        await expect(field).toBeVisible();
        const mark = await ipcMark(page);
        await expect(flow.getByTestId('sync-signup-continue')).toHaveAttribute('aria-disabled', 'true');
        await flow.getByTestId('sync-signup-continue').click({ force: true });
        await expect(flow.getByTestId('sync-signup-line')).toHaveText(ts(lang, 'sync.strength.tooWeak'));
        await expect(flow.getByTestId('sync-signup-password-head')).toBeVisible();
        await field.fill('   ');
        await expect(flow.getByTestId('sync-signup-continue')).toHaveAttribute('aria-disabled', 'true');
        await flow.getByTestId('sync-signup-continue').click({ force: true });
        await expect(flow.getByTestId('sync-signup-line')).toHaveText(ts(lang, 'sync.strength.tooWeak'));
        expect(await callsSince(page, 'sync_signup_start', mark)).toHaveLength(0);
        await timers.flush(page, 'sync.strength');
        expect(
          await page.evaluate(
            (s) => (window.__kalemIpcLog ?? []).slice(s).filter((e) => e.type === 'invoke' && e.cmd === 'sync_strength').length,
            mark,
          ),
        ).toBe(0);
        await field.fill('abacus lantern harbour ferry tide');
        await expect(flow.getByTestId('sync-signup-pass-meter')).toHaveText(ts(lang, 'sync.strength.strong'));
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-challenge-head')).toBeVisible();
      });

      test('Continue waits while the five words are still loading', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('reader');
        await mock.syncHold(page, 'sync_passphrase');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-password-head')).toBeVisible();
        await expect(flow.getByTestId('sync-signup-pass-words')).toHaveText('');
        await expect(flow.getByTestId('sync-signup-continue')).toHaveAttribute('aria-disabled', 'true');
        await flow.getByTestId('sync-signup-continue').click({ force: true });
        await expect(flow.getByTestId('sync-signup-line')).toHaveText(ts(lang, 'sync.strength.tooWeak'));
        await expect(flow.getByTestId('sync-signup-password-head')).toBeVisible();
        await mock.syncRelease(page);
        await expect(flow.getByTestId('sync-signup-pass-words')).toHaveText(OFFERED);
        await expect(flow.getByTestId('sync-signup-pass-meter')).toHaveText(ts(lang, 'sync.strength.strong'));
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-challenge-head')).toBeVisible();
      });

      test('the challenge waits, polls one at a time, and finishes into the gate', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('bunga-rampai');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toHaveText(ts(lang, 'sync.strength.strong'));
        const mark = await ipcMark(page);
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-challenge-head')).toHaveText(
          lang === 'id' ? 'Satu pengecekan singkat' : 'One quick check',
        );
        await expect(flow.getByTestId('sync-signup-browser-body')).toHaveText(lang === 'id'
          ? 'Browsermu akan membuka pengecekan singkat agar robot tidak bisa masuk. Kalau di sana sudah tertulis selesai, kembali ke sini.'
          : "Your browser opens a short check that keeps robots out. When it says you're done, come back here.");
        const browserButton = ts(lang, 'sync.signup.toBrowser');
        await expect(flow.getByText(browserButton, { exact: true })).toHaveCount(1);
        await expect(flow.getByRole('button', { name: browserButton, exact: true })).toBeVisible();
        expect(await axe(page, '[data-testid="sync-signedout"]')).toEqual([]);
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toHaveText(ts(lang, 'sync.signup.waiting'));
        expect(await callsSince(page, 'sync_signup_start', mark)).toHaveLength(1);
        expect(await callsSince(page, 'sync_challenge_poll', mark)).toHaveLength(0);
        expect(await timers.pending(page, 'sync.challengePoll')).toBe(1);
        await expect(flow.getByTestId('sync-signup-announce')).toHaveText(ts(lang, 'sync.openers.opened'));
        expect(await mock.syncOpened(page)).toEqual(['sync_challenge_open']);
        await timers.flush(page, 'sync.challengePoll');
        await expect.poll(async () => (await callsSince(page, 'sync_challenge_poll', mark)).length).toBe(1);
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await mock.syncPassChallenge(page);
        await timers.flush(page, 'sync.challengePoll');
        await expect.poll(async () => (await callsSince(page, 'sync_signup_finish', mark)).length).toBe(1);
        const finish = (await callsSince(page, 'sync_signup_finish', mark))[0];
        expect(finish.args).toEqual({ login: { kind: 'username', value: '[redacted]' }, password: '[redacted]' });
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
        await expect(page.getByTestId('sync-kit-paper')).toBeVisible();
        await expect(page.getByTestId('sync-kit-gate')).toBeFocused();
        expect(await axe(page, '[data-testid="sync-kit"]')).toEqual([]);
        await expectKitRequiresTypeBack(page, lang);
      });

      test('a second press while opening starts nothing twice', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('bunga-rampai');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-continue').click();
        const mark = await ipcMark(page);
        await mock.syncHold(page, 'sync_signup_start');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow).toContainText(ts(lang, 'sync.busy.opening'));
        await flow.getByTestId('sync-signup-continue').click({ force: true });
        await mock.syncRelease(page);
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        expect(await callsSince(page, 'sync_signup_start', mark)).toHaveLength(1);
      });

      test('an expired challenge restarts; opening again with none held reads the same', async ({ page, guard }) => {
        guard.allow(/sync_challenge_open rejected: .*"kind":"invalid"/);
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('bunga-rampai');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-continue').click();
        const mark = await ipcMark(page);
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await mock.syncExpireChallenge(page);
        await timers.flush(page, 'sync.challengePoll');
        await expect(flow.getByTestId('sync-signup-line')).toHaveText(ts(lang, 'sync.signup.challengeGone'));
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        expect(await callsSince(page, 'sync_signup_start', mark)).toHaveLength(2);
        await mock.syncExpireChallenge(page);
        await flow.getByTestId('sync-signup-open-again').click();
        await expect(flow.getByTestId('sync-signup-line')).toHaveText(ts(lang, 'sync.signup.challengeGone'));
      });

      test('Cancel leaves the wait; a refused opener says the page could not open', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('bunga-rampai');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await flow.getByTestId('sync-signup-cancel').click();
        await expect(flow.getByTestId('sync-signup-continue')).toBeVisible();
        await expect(flow.getByTestId('sync-signup-waiting')).toHaveCount(0);
        expect(await timers.pending(page, 'sync.challengePoll')).toBe(0);
        await mock.syncAnswer(page, 'sync_challenge_open', 'refused');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-line')).toHaveText(ts(lang, 'sync.openers.refused'));
        await expect(flow.getByTestId('sync-signup-continue')).toBeVisible();
      });

      test('Cancel with a poll in flight finishes nothing when the solve lands', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('bunga-rampai');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-continue').click();
        const mark = await ipcMark(page);
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await mock.syncHold(page, 'sync_challenge_poll');
        await timers.flush(page, 'sync.challengePoll');
        await mock.syncPassChallenge(page);
        await flow.getByTestId('sync-signup-cancel').click();
        await expect(flow.getByTestId('sync-signup-continue')).toBeVisible();
        await mock.syncRelease(page);
        await expect
          .poll(async () => (await callsSince(page, 'sync_signup_finish', mark)).length, { timeout: 3000 })
          .toBe(0);
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        expect(await callsSince(page, 'sync_signup_start', mark)).toHaveLength(2);
        expect(await callsSince(page, 'sync_signup_finish', mark)).toHaveLength(0);
      });

      test('closing Settings with a poll in flight polls and finishes nothing after', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('bunga-rampai');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-continue').click();
        const mark = await ipcMark(page);
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await mock.syncHold(page, 'sync_challenge_poll');
        await timers.flush(page, 'sync.challengePoll');
        await page.keyboard.press('Escape');
        await expect(page.getByTestId('settings-sync')).toHaveCount(0);
        await mock.syncPassChallenge(page);
        await mock.syncRelease(page);
        await expect
          .poll(async () => (await callsSince(page, 'sync_signup_finish', mark)).length, { timeout: 3000 })
          .toBe(0);
        expect(await callsSince(page, 'sync_challenge_poll', mark)).toHaveLength(1);
        await openSettings(page, 'sync');
        await expect(page.getByTestId('sync-signup-open')).toBeVisible();
      });

      test('a refused Open it again keeps the wait with Cancel', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('bunga-rampai');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await mock.syncAnswer(page, 'sync_challenge_open', 'refused');
        await flow.getByTestId('sync-signup-open-again').click();
        await expect(flow.getByTestId('sync-signup-line')).toHaveText(ts(lang, 'sync.openers.refused'));
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await expect(flow.getByTestId('sync-signup-cancel')).toBeVisible();
        await flow.getByTestId('sync-signup-cancel').click();
        await expect(flow.getByTestId('sync-signup-continue')).toBeVisible();
      });

      test('Open it again waits while the account is being created', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('bunga-rampai');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-continue').click();
        const mark = await ipcMark(page);
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await mock.syncHold(page, 'sync_signup_finish');
        await mock.syncPassChallenge(page);
        await timers.flush(page, 'sync.challengePoll');
        await expect(flow).toContainText(ts(lang, 'sync.busy.creatingAccount'));
        await expect(flow.getByTestId('sync-signup-open-again')).toHaveAttribute('aria-disabled', 'true');
        await flow.getByTestId('sync-signup-open-again').click({ force: true });
        expect(await mock.syncOpened(page)).toEqual(['sync_challenge_open']);
        await mock.syncRelease(page);
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
        expect(await callsSince(page, 'sync_signup_finish', mark)).toHaveLength(1);
      });

      test('a taken name keeps the challenge: the retry starts nothing again', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('taken-reader');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-continue').click();
        const mark = await ipcMark(page);
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await mock.syncPassChallenge(page);
        await timers.flush(page, 'sync.challengePoll');
        await expect(flow.getByTestId('sync-signup-line')).toHaveText(ts(lang, 'sync.signup.takenUsername'));
        await expect(flow.getByTestId('sync-signup-username')).toHaveValue('taken-reader');
        await flow.getByTestId('sync-signup-username').fill('bunga-rampai');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await timers.flush(page, 'sync.challengePoll');
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
        expect(await callsSince(page, 'sync_signup_start', mark)).toHaveLength(1);
        expect(await callsSince(page, 'sync_signup_finish', mark)).toHaveLength(2);
      });

      test('a taken number mints another, shown at once', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-number-kind').check();
        const shown = await flow.getByTestId('sync-signup-number').textContent();
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await mock.syncAnswer(page, 'sync_signup_finish', 'login_taken');
        await mock.syncPassChallenge(page);
        await timers.flush(page, 'sync.challengePoll');
        await expect(flow.getByTestId('sync-signup-line')).toHaveText(ts(lang, 'sync.signup.takenNumber'));
        const again = await flow.getByTestId('sync-signup-number').textContent();
        expect(again).toMatch(/^[0-9]{4} [0-9]{4} [0-9]{4} [0-9]{4}$/);
        expect(again).not.toBe(shown);
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await timers.flush(page, 'sync.challengePoll');
        await expect(page.getByTestId('sync-kit-paper')).toBeVisible();
        await expect(page.getByTestId('sync-kit-login')).toHaveText(again ?? '');
      });

      test('closed, refused, and unreadable finishes read their lines', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('bunga-rampai');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await mock.syncPassChallenge(page);
        for (const [arm, key] of [
          ['closing', 'sync.signup.closed'],
          ['kdf_refused', 'sync.flow.kdfRefused'],
          ['keys_unavailable', 'sync.keys.unavailable'],
        ] as const) {
          await mock.syncAnswer(page, 'sync_signup_finish', arm);
          await timers.flush(page, 'sync.challengePoll');
          await expect(flow.getByTestId('sync-signup-line')).toHaveText(ts(lang, key));
          const mark = await ipcMark(page);
          await flow.getByTestId('sync-signup-continue').click();
          await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
          expect(await callsSince(page, 'sync_signup_start', mark)).toHaveLength(0);
        }
        await timers.flush(page, 'sync.challengePoll');
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
      });

      test('a password refused behind the meter returns to the password step, challenge kept', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('bunga-rampai');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await mock.syncPassChallenge(page);
        await mock.syncAnswer(page, 'sync_signup_finish', 'too_weak');
        await timers.flush(page, 'sync.challengePoll');
        await expect(flow.getByTestId('sync-signup-password-head')).toBeVisible();
        await expect(flow.getByTestId('sync-signup-line')).toHaveText(ts(lang, 'sync.strength.tooWeak'));
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        const mark = await ipcMark(page);
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        expect(await callsSince(page, 'sync_signup_start', mark)).toHaveLength(0);
        await timers.flush(page, 'sync.challengePoll');
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
      });

      test('a failed finish maps busy, io, and the rest', async ({ page, guard }) => {
        guard.allow(/sync_signup_finish rejected: .*"kind":"(busy|io|internal)"/);
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('bunga-rampai');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await mock.syncPassChallenge(page);
        for (const [kind, key] of [
          ['busy', 'sync.flow.busy'],
          ['io', 'sync.flow.io'],
          ['internal', 'sync.generic.unreachable'],
        ] as const) {
          await mock.syncFail(page, 'sync_signup_finish', kind);
          await timers.flush(page, 'sync.challengePoll');
          await expect(flow.getByTestId('sync-signup-line')).toHaveText(ts(lang, key));
          await flow.getByTestId('sync-signup-continue').click();
          await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        }
        await timers.flush(page, 'sync.challengePoll');
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
      });

      test('unsaved keys open the sheet; Try again lands them', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('bunga-rampai');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await mock.syncFailKeys(page, 1);
        await mock.syncPassChallenge(page);
        await timers.flush(page, 'sync.challengePoll');
        const sheet = page.getByTestId('sync-keys-sheet');
        await expect(sheet).toBeVisible();
        await expect(sheet).toContainText(ts(lang, 'sync.keys.saveFailed'));
        await expect(sheet).toContainText(ts(lang, 'sync.keys.giveUpSignup'));
        await expect(sheet.getByTestId('sync-keys-retry')).toBeFocused();
        const described = await sheet.getAttribute('aria-describedby');
        expect(
          await sheet.evaluate((el, id) => el.querySelector(`#${CSS.escape(id!)}`)?.textContent, described),
        ).toContain(ts(lang, 'sync.keys.giveUpSignup'));
        expect(await axe(page, '[data-testid="sync-keys-sheet"]')).toEqual([]);
        await page.keyboard.press('Escape');
        await expect(sheet).toBeVisible();
        await sheet.getByTestId('sync-keys-retry').click();
        await expect(sheet.getByTestId('sync-keys-retry')).toHaveCount(0);
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
      });

      test('locked KeysSheet mid-hold blocks closing Settings via Titlebar and completes on retry', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('bunga-rampai');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await mock.syncFailKeys(page, 1);
        await mock.syncPassChallenge(page);
        await timers.flush(page, 'sync.challengePoll');
        const sheet = page.getByTestId('sync-keys-sheet');
        await expect(sheet).toBeVisible();
        await expect(page.getByTestId('settings-open')).toHaveAttribute('inert', '');
        await page.getByTestId('settings-open').click({ force: true });
        await expect(page.getByTestId('settings-sync')).toBeVisible();
        await expect(sheet).toBeVisible();
        await expect(sheet.getByTestId('sync-keys-retry')).toBeVisible();
        await expect(sheet.getByTestId('sync-keys-giveup')).toBeVisible();
        await sheet.getByTestId('sync-keys-retry').click();
        await expect(sheet).toHaveCount(0);
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
      });

      test('a hold Rust reaped reads the orphaned line, not nothing-waiting', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('bunga-rampai');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await mock.syncFailKeys(page, 1);
        await mock.syncPassChallenge(page);
        await timers.flush(page, 'sync.challengePoll');
        const sheet = page.getByTestId('sync-keys-sheet');
        await expect(sheet).toBeVisible();
        await mock.syncExpireHold(page);
        await sheet.getByTestId('sync-keys-retry').click();
        await expect(sheet).toHaveCount(0);
        await expect(flow.getByTestId('sync-signup-login')).toBeVisible();
        await expect(flow.getByTestId('sync-signup-line')).toHaveText(ts(lang, 'sync.keys.discardOrphaned'));
      });

      test('Give up discards the orphaned account with its line', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('bunga-rampai');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await mock.syncFailKeys(page, 1);
        await mock.syncPassChallenge(page);
        await timers.flush(page, 'sync.challengePoll');
        const sheet = page.getByTestId('sync-keys-sheet');
        await expect(sheet).toBeVisible();
        await sheet.getByTestId('sync-keys-giveup').click();
        await expect(sheet).toHaveCount(0);
        await expect(flow.getByTestId('sync-signup-login')).toBeVisible();
        await expect(flow.getByTestId('sync-signup-line')).toHaveText(ts(lang, 'sync.keys.discardOrphaned'));
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await mock.syncPassChallenge(page);
        await timers.flush(page, 'sync.challengePoll');
        await expect(flow.getByTestId('sync-signup-line')).toHaveText(ts(lang, 'sync.signup.takenUsername'));
        await flow.getByTestId('sync-signup-username').fill('kuntum-melati');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await timers.flush(page, 'sync.challengePoll');
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
      });

      test('no secret reaches the log or the DOM outside the paper', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('bunga-rampai');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await mock.syncPassChallenge(page);
        await timers.flush(page, 'sync.challengePoll');
        await expect(page.getByTestId('sync-kit-paper')).toBeVisible();
        const key = (await mock.syncKitText(page))!;
        expect(key).toMatch(/^[0-9A-Z]{4}(-[0-9A-Z]{4}){6}$/);
        expect((await page.getByTestId('sync-kit-key').innerText()) === key).toBe(true);
        await expectNoKitLeak(page, key);
        const log = await page.evaluate(() => JSON.stringify(window.__kalemIpcLog));
        expect(log).not.toContain('bunga-rampai');
        expect(log).not.toContain(OFFERED);
      });
    });

    test.describe(`${lang} meter failure`, () => {
      test.use({
        mockConfig: { ...FLOW, timers: { hold: ['sync.strength'] }, settings: { locale: lang } },
      });

      test('a scorer that fails once retries and lands', async ({ page, guard }) => {
        guard.allow(/sync_strength rejected: .*"kind":"io"/);
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('reader');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-words')).toHaveText(OFFERED);
        await expect(flow.getByTestId('sync-signup-pass-meter')).toHaveCount(0);
        const mark = await ipcMark(page);
        await mock.syncFail(page, 'sync_strength', 'io');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-challenge-head')).toBeVisible();
        expect(await callsSince(page, 'sync_strength', mark)).toHaveLength(1);
      });

      test('a scorer that fails twice refuses: no meter, no step', async ({ page, guard }) => {
        guard.allow(/sync_strength rejected: .*"kind":"io"/);
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('reader');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-words')).toHaveText(OFFERED);
        const mark = await ipcMark(page);
        await mock.syncFail(page, 'sync_strength', 'io');
        await mock.syncFail(page, 'sync_strength', 'io');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-line')).toHaveText(ts(lang, 'sync.strength.tooWeak'));
        await expect(flow.getByTestId('sync-signup-pass-meter')).toHaveCount(0);
        await expect(flow.getByTestId('sync-signup-password-head')).toBeVisible();
        expect(await callsSince(page, 'sync_strength', mark)).toHaveLength(0);
        expect(await callsSince(page, 'sync_signup_start', mark)).toHaveLength(0);
      });
    });

    test.describe(`${lang} blocked`, () => {
      test.use({
        mockConfig: { capabilities: { sync: true }, sync: { keychainOk: false }, settings: { locale: lang } },
      });

      test('a failed keychain probe blocks the page and shows the Linux hint below it', async ({ page }) => {
        await page.addInitScript(() => {
          (window as Window & { __KALEM_OS?: string }).__KALEM_OS = 'linux';
        });
        await openSample(page);
        await openSettings(page, 'sync');
        await expect(page.locator('html')).toHaveAttribute('data-platform', 'linux');
        const signedOut = page.getByTestId('sync-signedout');
        const mark = await ipcMark(page);
        await expect(signedOut.getByTestId('sync-blocked-line')).toHaveText(ts(lang, 'sync.signedOut.keychainBlocked'));
        await expect(signedOut.locator('[data-testid="sync-blocked-line"] + [data-testid="sync-keychain-linux"]'))
          .toHaveText(ts(lang, 'sync.signedOut.keychainLinux'));
        await expect(signedOut.getByTestId('sync-signup-open')).toHaveCount(0);
        await expect(signedOut.getByTestId('sync-signin-open')).toHaveCount(0);
        await expect(signedOut.getByTestId('sync-recover-open')).toHaveCount(0);
        expect(await callsSince(page, 'sync_signup_start', mark)).toHaveLength(0);
        expect(await axe(page, '[data-testid="sync-signedout"]')).toEqual([]);
      });

      for (const os of ['win', 'mac'] as const) {
        test(`a failed keychain probe shows no Linux hint on ${os}`, async ({ page }) => {
          await page.addInitScript((os) => {
            (window as Window & { __KALEM_OS?: string }).__KALEM_OS = os;
          }, os);
          await openSample(page);
          await openSettings(page, 'sync');
          await expect(page.locator('html')).toHaveAttribute('data-platform', os);
          const signedOut = page.getByTestId('sync-signedout');
          await expect(signedOut.getByTestId('sync-blocked-line')).toHaveText(ts(lang, 'sync.signedOut.keychainBlocked'));
          await expect(signedOut.getByTestId('sync-keychain-linux')).toHaveCount(0);
        });
      }
    });

    test.describe(`${lang} healthy keychain`, () => {
      test.use({ mockConfig: { ...FLOW, sync: { keychainOk: true }, settings: { locale: lang } } });

      test('a working Linux keychain shows the account actions without the hint', async ({ page }) => {
        await page.addInitScript(() => {
          (window as Window & { __KALEM_OS?: string }).__KALEM_OS = 'linux';
        });
        await openSample(page);
        await openSettings(page, 'sync');
        await expect(page.locator('html')).toHaveAttribute('data-platform', 'linux');
        const signedOut = page.getByTestId('sync-signedout');
        await expect(signedOut.getByTestId('sync-signup-open')).toBeVisible();
        await expect(signedOut.getByTestId('sync-blocked-line')).toHaveCount(0);
        await expect(signedOut.getByTestId('sync-keychain-linux')).toHaveCount(0);
      });
    });

    test.describe(`light ${lang}`, () => {
      test.use({ mockConfig: { ...FLOW, settings: { locale: lang, theme: 'light' } } });

      test('axe over the legal, login, password, wait, and gate', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await expect(flow.getByTestId('sync-signup-legal')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-signedout"]')).toEqual([]);
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-number-kind').check();
        await expect(flow.getByTestId('sync-signup-number')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-signedout"]')).toEqual([]);
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-signedout"]')).toEqual([]);
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-signedout"]')).toEqual([]);
        await mock.syncPassChallenge(page);
        await timers.flush(page, 'sync.challengePoll');
        await expect(page.getByTestId('sync-kit-gate')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-kit"]')).toEqual([]);
      });

      test('axe over the keys sheet', async ({ page }) => {
        await openSample(page);
        await openSettings(page, 'sync');
        await page.getByTestId('sync-signup-open').click();
        const flow = page.getByTestId('sync-signup');
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-username').fill('bunga-rampai');
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-pass-meter')).toBeVisible();
        await flow.getByTestId('sync-signup-continue').click();
        await flow.getByTestId('sync-signup-continue').click();
        await expect(flow.getByTestId('sync-signup-waiting')).toBeVisible();
        await mock.syncFailKeys(page, 1);
        await mock.syncPassChallenge(page);
        await timers.flush(page, 'sync.challengePoll');
        await expect(page.getByTestId('sync-keys-sheet')).toBeVisible();
        expect(await axe(page, '[data-testid="sync-keys-sheet"]')).toEqual([]);
      });
    });
  }
});
