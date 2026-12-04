import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { callsSince, ipcMark, mock } from '../helpers/ipc';
import { gotoWelcome, openSample, openSettings } from '../helpers/ui';
import { UPD } from '../helpers/update';

const ALPHA = '0.1.0-alpha.1';
const R = {
  sheet: '[data-testid="report-sheet"]',
  story: '[data-testid="report-story"]',
  email: '[data-testid="report-email"]',
  noAi: '[data-testid="report-no-ai"]',
  send: '[data-testid="report-send"]',
  sent: '[data-testid="report-sent"]',
  ref: '[data-testid="report-ref"]',
  failed: '[data-testid="report-failed"]',
  copy: '[data-testid="report-copy"]',
  details: '[data-testid="report-details"]',
  errors: '[data-testid="report-errors"]',
  shotInput: '[data-testid="report-shot-input"]',
  shotPreview: '[data-testid="report-shot-preview"]',
  shotRemove: '[data-testid="report-shot-remove"]',
  shotError: '[data-testid="report-shot-error"]',
  privacy: '[data-testid="report-privacy"]',
  about: '[data-testid="about-report"]',
  help: '[data-testid="help-report"]',
  crashCheck: '[data-testid="report-crash-log-check"]',
  crashPreview: '[data-testid="report-crash-log-preview"]',
} as const;

const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==', 'base64');

const sent = (page: Page) => page.evaluate(() => window.__kalemMock!.report.sent());

test.use({ mockConfig: { update: { on: true, version: ALPHA, note_seen: true } } });

test.describe('Report a problem', () => {
  test('the Alpha pill opens it on Welcome; Esc closes, the draft stays, focus back on the pill', async ({ page }) => {
    await gotoWelcome(page);
    const pill = page.locator(UPD.pill);
    await expect(pill).toHaveAccessibleName('Early build: report a problem');
    await pill.click();
    const sheet = page.locator(R.sheet);
    await expect(sheet).toBeVisible();
    await expect(page.locator(R.story)).toBeFocused();
    await expect(page.locator(R.send)).toBeDisabled();
    await page.locator(R.story).fill('The caret jumps after undo.');
    await page.keyboard.press('Escape');
    await expect(sheet).toBeHidden();
    await expect(pill).toBeFocused();
    await pill.click();
    await expect(page.locator(R.story)).toHaveValue('The caret jumps after undo.');
  });

  test('Settings › About › Report a problem… takes Settings’ place', async ({ page }) => {
    await openSample(page);
    await openSettings(page, 'about');
    await page.locator(R.about).click();
    await expect(page.locator('[data-testid="settings-sheet"]')).toBeHidden();
    await expect(page.locator(R.sheet)).toBeVisible();
  });

  test('Settings › Help › Report a problem… returns to Help on close, and unexpected error toasts open Report with context', async ({ page, guard }) => {
    guard.allow(/boom from disk|The disk is full/);
    await openSample(page);
    await openSettings(page, 'help');
    await page.locator(R.help).click();
    await expect(page.locator('[data-testid="settings-sheet"]')).toBeHidden();
    await expect(page.locator(R.sheet)).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.locator(R.sheet)).toBeHidden();
    await expect(page.locator('[data-testid="settings-sheet"]')).toBeVisible();
    await expect(page.locator(R.help)).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(page.locator('[data-testid="settings-sheet"]')).toBeHidden();

    await mock.failNext(page, 'node_create', 'io', 'The disk is full');
    await page.getByTestId('new-scene').click();
    const expectedToast = page.locator('[data-testid="toast"][data-kind="error"]').last();
    await expect(expectedToast).toBeVisible();
    await expect(expectedToast.getByTestId('toast-action')).toHaveCount(0);

    await mock.failNext(page, 'node_create', 'io', 'boom from disk');
    await page.getByTestId('new-scene').click();
    const toast = page.locator('[data-testid="toast"][data-kind="error"]').last();
    await expect(toast).toBeVisible();
    await toast.getByTestId('toast-action').click();
    await expect(page.locator(R.sheet)).toBeVisible();
    await expect(page.getByTestId('report-context')).toContainText('node_create:io');
  });

  test('local crash log is opt-in, previewable, and only sent when checked', async ({ page }) => {
    await gotoWelcome(page);
    const logText = 'ts=1700000000 version=0.1.0-alpha.1 at=src-tauri/src/core/report.rs:42:7 kind=slice_bounds';
    await page.evaluate((text) => window.__kalemMock!.report.crashLog(text), logText);
    await page.locator(UPD.pill).click();
    await expect(page.locator(R.crashCheck)).not.toBeChecked();
    await page.locator(R.crashPreview).locator('summary').click();
    await expect(page.locator(R.crashPreview)).toContainText('src-tauri/src/core/report.rs:42:7');
    await page.locator(R.story).fill('Without crash log.');
    await page.locator(R.send).click();
    await expect(page.locator(R.sent)).toBeVisible();
    let drafts = await sent(page);
    expect(drafts[0].crash_log).toBeUndefined();

    await page.keyboard.press('Escape');
    await page.locator(UPD.pill).click();
    await page.locator(R.crashCheck).check();
    await page.locator(R.story).fill('With crash log.');
    await page.locator(R.send).click();
    await expect(page.locator(R.sent)).toBeVisible();
    drafts = await sent(page);
    expect(drafts[1].crash_log).toBe(logText);
  });

  test('Send: one report_send with the story, email, the AI opt-out, language, window and recent error kinds; the thank-you; a fresh draft next time', async ({ page, guard }) => {
    guard.allow(/secret\.ttf is unreadable/);
    await openSample(page);
    await mock.failNext(page, 'fonts_list', 'io', 'C:\\Users\\writer\\secret.ttf is unreadable');
    await openSettings(page, 'about');
    await page.locator(R.about).click();
    await page.locator(R.details).locator('summary').click();
    await expect(page.locator(R.errors)).toHaveText('fonts_list:io');
    await expect(page.locator(R.details)).toContainText(ALPHA);
    await expect(page.locator(R.privacy)).toContainText('An AI model helps sort it');
    await page.locator(R.story).fill('  Compile to PDF fails after renaming a chapter.  ');
    await page.locator(R.email).fill('writer@example.com');
    await page.locator(R.noAi).check();
    const mark = await ipcMark(page);
    await page.locator(R.send).click();
    await expect(page.locator(R.sent)).toBeVisible();
    await expect(page.locator(R.ref)).toHaveText('Reference: r3f8a2c91d');
    await expect(page.locator(R.sent).getByRole('button')).toBeFocused();
    expect(await callsSince(page, 'report_send', mark)).toHaveLength(1);
    const [draft] = await sent(page);
    expect(draft).toMatchObject({ story: '  Compile to PDF fails after renaming a chapter.  ', email: 'writer@example.com', no_ai: true, locale: 'en', recent_errors: ['fonts_list:io'] });
    expect(draft.window).toMatch(/^\d+x\d+$/);
    expect(JSON.stringify(draft)).not.toContain('secret.ttf');
    expect(draft.screenshot).toBeUndefined();
    await page.keyboard.press('Escape');
    await expect(page.locator('[data-testid="settings-sheet"]')).toBeVisible();
    await page.locator(R.about).click();
    await expect(page.locator(R.story)).toHaveValue('');
    await expect(page.locator(R.noAi)).not.toBeChecked();
  });

  test('a failed send keeps the draft, says why, offers Copy report; the next try can succeed', async ({ page, context }) => {
    await context.grantPermissions(['clipboard-read', 'clipboard-write']);
    await gotoWelcome(page);
    await page.evaluate(() => window.__kalemMock!.report.answer({ kind: 'failed', failure: 'offline' }));
    await page.locator(UPD.pill).click();
    await page.locator(R.story).fill('It froze when I pasted.');
    await page.locator(R.send).click();
    const failed = page.locator(R.failed);
    await expect(failed).toHaveAttribute('data-failure', 'offline');
    await expect(failed).toContainText('couldn’t reach the report server');
    await expect(page.locator(R.story)).toHaveValue('It froze when I pasted.');
    await page.locator(R.copy).click();
    await expect(page.locator(R.copy)).toHaveText('Copied.');
    const copied = await page.evaluate(() => navigator.clipboard.readText());
    expect(copied).toContain('It froze when I pasted.');
    expect(copied).toContain(`Version: ${ALPHA}`);
    for (const failure of ['rate', 'rejected', 'unavailable'] as const) {
      await page.evaluate((f) => window.__kalemMock!.report.answer({ kind: 'failed', failure: f }), failure);
      await page.locator(R.send).click();
      await expect(failed).toHaveAttribute('data-failure', failure);
    }
    await page.evaluate(() => window.__kalemMock!.report.answer({ kind: 'sent', id: 'second1234' }));
    await page.locator(R.send).click();
    await expect(page.locator(R.ref)).toHaveText('Reference: second1234');
    expect((await sent(page)).length).toBe(5);
  });

  test('sending holds the button; Ctrl+Enter sends; a bad email is caught before sending', async ({ page }) => {
    await gotoWelcome(page);
    await page.evaluate(() => window.__kalemMock!.report.hold());
    await page.locator(UPD.pill).click();
    await page.locator(R.story).fill('x');
    await page.locator(R.email).fill('not an address');
    await page.locator(R.story).focus();
    await expect(page.locator(R.email)).toHaveAttribute('aria-invalid', 'true');
    await expect(page.locator(R.send)).toBeDisabled();
    await page.locator(R.email).fill('');
    await page.locator(R.send).click();
    await expect(page.locator(R.send)).toHaveText('Sending…');
    await expect(page.locator(R.send)).toBeDisabled();
    await expect(page.locator(R.send)).toBeFocused();
    await expect(page.locator(R.story)).toHaveAttribute('readonly', '');
    await page.keyboard.press('Tab');
    expect(await page.evaluate(() => document.querySelector('[data-testid="report-sheet"]')?.contains(document.activeElement) ?? false)).toBe(true);
    await page.keyboard.press('Escape');
    await expect(page.locator(R.sheet)).toHaveCount(0);
    await page.locator(UPD.pill).click();
    await expect(page.locator(R.send)).toHaveText('Sending…');
    await expect(page.locator(R.story)).toHaveAttribute('readonly', '');
    await page.evaluate(() => window.__kalemMock!.report.release());
    await expect(page.locator(R.sent)).toBeVisible();
    await page.locator(R.sent).getByRole('button', { name: 'Close' }).click();
    await page.locator(UPD.pill).click();
    await page.locator(R.story).fill('ctrl enter send');
    await page.locator(R.story).press('Control+Enter');
    await expect(page.locator(R.sent)).toBeVisible();
  });

  test('a screenshot: chosen, previewed, sent as PNG; Remove takes it out; something that is not a picture says so', async ({ page }) => {
    await gotoWelcome(page);
    await page.locator(UPD.pill).click();
    await page.locator(R.shotInput).setInputFiles({ name: 'shot.png', mimeType: 'image/png', buffer: PNG });
    await expect(page.locator(R.shotPreview)).toBeVisible();
    await page.locator(R.shotRemove).click();
    await expect(page.locator(R.shotPreview)).toHaveCount(0);
    await page.locator(R.shotInput).setInputFiles({ name: 'notes.webp', mimeType: 'image/webp', buffer: Buffer.from('not a picture') });
    await expect(page.locator(R.shotError)).toBeVisible();
    await page.locator(R.shotInput).setInputFiles({ name: 'shot.png', mimeType: 'image/png', buffer: PNG });
    await expect(page.locator(R.shotError)).toHaveCount(0);
    await page.locator(R.story).fill('See the picture.');
    await page.locator(R.send).click();
    await expect(page.locator(R.sent)).toBeVisible();
    const [draft] = await sent(page);
    expect(draft.screenshot).toEqual({ media_type: 'image/png', data: PNG.toString('base64') });
  });

  test('disclosure precedes Send even with details expanded; background outcome survives close; sticky header keeps focus clear', async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 520 });
    await gotoWelcome(page);
    await page.locator(UPD.pill).click();
    await page.locator(R.story).fill('tall form');
    await page.locator(R.details).locator('summary').click();
    await page.evaluate(() => { document.querySelector('[data-testid="report-sheet"]')!.scrollTop = 0; });
    await page.locator(R.story).focus();
    await page.locator(R.story).press('Control+Enter');
    expect(await sent(page)).toHaveLength(0);
    await expect(page.locator(R.send)).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    const cover = await page.evaluate(() => {
      const h = document.querySelector('[data-testid="report-sheet"] .head')!.getBoundingClientRect();
      const a = document.activeElement!.getBoundingClientRect();
      return Math.max(0, Math.round(h.bottom - a.top));
    });
    expect(cover).toBe(0);

    await page.evaluate(() => {
      window.__kalemMock!.report.answer({ kind: 'failed', failure: 'offline' });
      window.__kalemMock!.report.hold();
    });
    await page.locator(R.send).click();
    await expect(page.locator(R.send)).toHaveText('Sending…');
    await page.keyboard.press('Escape');
    await expect(page.locator(R.sheet)).toHaveCount(0);
    await page.evaluate(() => window.__kalemMock!.report.release());
    await page.locator(UPD.pill).click();
    await expect(page.locator(R.failed)).toBeVisible();
    await expect(page.locator(R.copy)).toBeVisible();
  });

  test('axe finds nothing, in both themes, with the details open and after a failure', async ({ page }) => {
    await gotoWelcome(page);
    await page.evaluate(() => window.__kalemMock!.report.answer({ kind: 'failed', failure: 'unavailable' }));
    await page.locator(UPD.pill).click();
    await page.locator(R.details).locator('summary').click();
    expect(await axe(page, R.sheet)).toEqual([]);
    await page.locator(R.story).fill('x');
    await page.locator(R.send).click();
    await expect(page.locator(R.failed)).toBeVisible();
    expect(await axe(page, R.sheet)).toEqual([]);
    await page.emulateMedia({ colorScheme: 'light' });
    expect(await axe(page, R.sheet)).toEqual([]);
  });
});
