import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { mock } from '../helpers/ipc';
import { openSample, openSettings } from '../helpers/ui';

async function visibleModalCount(page: Page): Promise<number> {
  return page.locator('[aria-modal="true"]').evaluateAll((els) =>
    els.filter((el) => {
      const s = getComputedStyle(el);
      const r = el.getBoundingClientRect();
      return s.display !== 'none' && s.visibility !== 'hidden' && r.width > 0 && r.height > 0;
    }).length,
  );
}

async function assertTitlebarInert(page: Page, expected: boolean) {
  for (const id of ['project-menu-open', 'compile-open', 'help-open', 'settings-open']) {
    const inert = await page.getByTestId(id).evaluate((el) => !!el.closest('[inert]'));
    expect(inert, `${id} inert=${expected}`).toBe(expected);
  }
}

test.describe('view-local modal isolation and titlebar focus guard', () => {
  test.beforeEach(async ({ page }) => {
    await openSample(page);
  });

  test('Timeline CalendarSheet blocks Titlebar actions, global shortcuts, and never zombie-reopens', async ({ page }) => {
    await page.keyboard.press('Control+Shift+T');
    await expect(page.getByTestId('timeline-cal-trigger')).toBeVisible();
    await page.getByTestId('timeline-cal-trigger').click();
    await expect(page.getByTestId('timeline-calendar-sheet')).toBeVisible();

    await assertTitlebarInert(page, true);
    for (const id of ['window-min', 'window-max', 'window-close']) {
      await expect(page.getByTestId(id)).toHaveAttribute('tabindex', '-1');
    }
    await page.getByTestId('window-max').click();
    expect(await page.getByTestId('timeline-calendar-sheet').evaluate((el) => el.contains(document.activeElement))).toBe(true);

    await page.keyboard.press('Control+Comma');
    await page.keyboard.press('Control+1');
    await page.keyboard.press('Control+Shift+S');
    expect(await visibleModalCount(page)).toBe(1);
    await expect(page.getByTestId('settings-sheet')).toHaveCount(0);
    await expect(page.getByTestId('snapshot-sheet')).toHaveCount(0);
    await expect(page.getByTestId('timeline-calendar-sheet')).toBeVisible();

    await page.keyboard.press('Escape');
    await expect(page.getByTestId('timeline-calendar-sheet')).toHaveCount(0);
    await assertTitlebarInert(page, false);

    await page.getByTestId('spine-write').click();
    await expect(page.getByTestId('spine-write')).toHaveAttribute('aria-current', 'page');
    await page.keyboard.press('Control+Shift+T');
    await expect(page.getByTestId('timeline-cal-trigger')).toBeVisible();
    await expect(page.getByTestId('timeline-calendar-sheet')).toHaveCount(0);
  });

  test('Plot StructureSheet and GuideSheet block modal stacking and room switching', async ({ page }) => {
    await page.keyboard.press('Control+5');
    await expect(page.getByTestId('plot-structure')).toBeVisible();

    await page.getByTestId('plot-structure').click();
    await page.locator('[role="option"][data-value="custom"]').click();
    await expect(page.getByTestId('structure-sheet')).toBeVisible();
    await assertTitlebarInert(page, true);

    await page.keyboard.press('Control+Comma');
    await page.keyboard.press('Control+1');
    expect(await visibleModalCount(page)).toBe(1);
    await expect(page.getByTestId('settings-sheet')).toHaveCount(0);
    await expect(page.getByTestId('structure-sheet')).toBeVisible();

    await page.keyboard.press('Escape');
    await expect(page.getByTestId('structure-sheet')).toHaveCount(0);
    await assertTitlebarInert(page, false);

    await page.getByTestId('plot-guide-open').click();
    await expect(page.getByTestId('plot-guide')).toBeVisible();
    await assertTitlebarInert(page, true);

    await page.keyboard.press('Control+Comma');
    await page.keyboard.press('Control+1');
    expect(await visibleModalCount(page)).toBe(1);
    await expect(page.getByTestId('settings-sheet')).toHaveCount(0);

    await page.keyboard.press('Escape');
    await expect(page.getByTestId('plot-guide')).toHaveCount(0);
    await assertTitlebarInert(page, false);

    await page.keyboard.press('Control+1');
    await expect(page.getByTestId('spine-write')).toHaveAttribute('aria-current', 'page');
    await page.keyboard.press('Control+5');
    await expect(page.getByTestId('plot-structure')).toBeVisible();
    await expect(page.getByTestId('plot-guide')).toHaveCount(0);
  });

  test('Codex PinBoard and FamilyTree modals trap focus and block competing modals', async ({ page }) => {
    await page.getByTestId('codex-browse').click();
    await page.getByTestId('codex-tab-pinboard').click();
    await page.getByTestId('pb-new-board').click();
    const pbModal = page.getByTestId('pb-board-modal');
    await expect(pbModal).toBeVisible();
    await assertTitlebarInert(page, true);

    await expect.poll(() => pbModal.evaluate((el) => el.contains(document.activeElement))).toBe(true);
    await page.keyboard.press('Control+Comma');
    await page.keyboard.press('Control+1');
    expect(await visibleModalCount(page)).toBe(1);
    await expect(page.getByTestId('settings-sheet')).toHaveCount(0);

    await page.keyboard.press('Escape');
    await expect(pbModal).toHaveCount(0);
    await assertTitlebarInert(page, false);

    await page.getByTestId('codex-tab-family').click();
    await page.getByTestId('ft-link-open').click();
    const ftModal = page.getByTestId('ft-link-modal');
    await expect(ftModal).toBeVisible();
    await assertTitlebarInert(page, true);
    await expect.poll(() => ftModal.evaluate((el) => el.contains(document.activeElement))).toBe(true);
    await page.keyboard.press('Control+Comma');
    await page.keyboard.press('Control+1');
    expect(await visibleModalCount(page)).toBe(1);
    await expect(page.getByTestId('settings-sheet')).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(ftModal).toHaveCount(0);
    await assertTitlebarInert(page, false);
  });

  test('Titlebar window-max stays out of tab order and preserves SettingsSheet focus', async ({ page }) => {
    const settings = page.getByTestId('settings-sheet');
    await page.keyboard.press('Control+Comma');
    await expect(settings).toBeVisible();

    for (const id of ['window-min', 'window-max', 'window-close']) {
      await expect(page.getByTestId(id)).toHaveAttribute('tabindex', '-1');
    }

    await page.getByTestId('window-max').click();
    const stillInSettings = await settings.evaluate((el) => el.contains(document.activeElement));
    expect(stillInSettings).toBe(true);

    await page.keyboard.press('Escape');
    await expect(settings).toHaveCount(0);
  });
});

test.describe('Sync modal sub-sheets isolation', () => {
  test.use({ mockConfig: { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial', syncRoot: 'dropbox' } } });

  test('non-dismissible KeysSheet locks Titlebar (including settings-open) and ignores scrim-click + Escape', async ({ page }) => {
    await openSample(page);
    await openSettings(page, 'sync');
    await page.getByTestId('sync-signout-button').click();
    await page.getByTestId('confirm-ok').click();
    await page.getByTestId('sync-signin-open').click();
    const form = page.getByTestId('sync-signin');
    await form.getByTestId('sync-signin-login').fill('layang-layang');
    await form.getByTestId('sync-signin-password').fill('hujan-gerimis-pagi-42');
    await mock.syncFailKeys(page, 1);
    await form.getByTestId('sync-signin-submit').click();

    const keysSheet = page.getByTestId('sync-keys-sheet');
    await expect(keysSheet).toBeVisible();
    await expect(keysSheet).toHaveAttribute('data-modal-locked', 'true');
    await assertTitlebarInert(page, true);
    expect(await page.getByTestId('project-menu-open').evaluate((el) => !!el.closest('[inert]'))).toBe(true);

    await page.mouse.click(200, 300);
    await page.keyboard.press('Escape');
    await page.keyboard.press('Control+1');
    await page.keyboard.press('Control+Comma');
    await expect(keysSheet).toBeVisible();
    await expect(page.getByTestId('settings-sheet')).toBeVisible();

    await keysSheet.getByTestId('sync-keys-retry').click();
    await expect(keysSheet).toHaveCount(0);
    await expect(page.getByTestId('settings-sheet')).toBeVisible();
    expect(await page.getByTestId('settings-open').evaluate((el) => !!el.closest('[inert]'))).toBe(false);
  });

  test('busy PasswordSheet locks settings-open and resists scrim-click + Escape until settled', async ({ page }) => {
    await openSample(page);
    await openSettings(page, 'sync');
    await page.getByTestId('sync-password-change-open').click();
    const sheet = page.getByTestId('sync-password-sheet');
    await expect(sheet).toBeVisible();

    for (const id of ['project-menu-open', 'compile-open']) {
      expect(await page.getByTestId(id).evaluate((el) => !!el.closest('[inert]'))).toBe(true);
    }
    expect(await page.getByTestId('settings-open').evaluate((el) => !!el.closest('[inert]'))).toBe(false);

    await mock.syncHold(page, 'sync_password_change');
    await sheet.getByTestId('sync-password-current').fill('hujan-gerimis-pagi-42');
    await sheet.getByTestId('sync-password-action').click();
    await expect(sheet).toHaveAttribute('data-modal-locked', 'true');
    await assertTitlebarInert(page, true);

    await page.mouse.click(200, 300);
    await page.keyboard.press('Escape');
    await page.keyboard.press('Control+2');
    await expect(sheet).toBeVisible();
    await expect(page.getByTestId('settings-sheet')).toBeVisible();

    await mock.syncRelease(page);
    await expect(sheet).toHaveCount(0);
    await expect(page.getByTestId('settings-sheet')).toBeVisible();
    expect(await page.getByTestId('settings-open').evaluate((el) => !!el.closest('[inert]'))).toBe(false);
  });

  test('BookSheet keeps Titlebar controls inert while open', async ({ page }) => {
    await openSample(page);
    await openSettings(page, 'sync');
    await page.getByTestId('sync-book-open').getByTestId('sync-book-off').click();
    const sheet = page.getByTestId('sync-book-stop-sheet');
    await expect(sheet).toBeVisible();

    for (const id of ['project-menu-open', 'compile-open']) {
      expect(await page.getByTestId(id).evaluate((el) => !!el.closest('[inert]'))).toBe(true);
    }

    await page.keyboard.press('Escape');
    await expect(sheet).toHaveCount(0);
    await expect(page.getByTestId('settings-sheet')).toBeVisible();
    expect(await page.getByTestId('project-menu-open').evaluate((el) => !!el.closest('[inert]'))).toBe(false);
  });
});
