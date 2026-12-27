import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { SAMPLE_TITLE } from '../../src/dev/mock-backend';
import { SHOW_PLACES } from '../../src/lib/help/show';
import { axe } from '../helpers/axe';
import { expectRinged, recordRings, walkHelpShowPlaces } from '../helpers/helpWalk';
import { mock, waitForIpc } from '../helpers/ipc';
import { gotoWelcome, openEntry, openSample, openScene, openSettings } from '../helpers/ui';

const boldEntry = (page: Page) => page.locator('[data-testid="help-entry"][data-slug="make-text-bold"]');

async function newBook(page: Page) {
  const u = await gotoWelcome(page);
  await mock.dialog(page, '/home/writer/kalem-projects');
  await u.welcomeTitle.fill('Buku Baru');
  await u.welcomeCreate.click();
  await expect(u.tree).toBeVisible();
  return u;
}

test("Settings' Help tab opens the Help page", async ({ page }) => {
  const u = await openSample(page);
  await page.getByTestId('settings-open').click();
  await expect(u.settingsSheet).toBeVisible();
  await page.getByTestId('settings-tab-help').click();
  await expect(page.getByTestId('settings-page')).toHaveAttribute('data-page', 'help');
  const help = page.getByTestId('help-page');
  await expect(help).toBeVisible();
  await expect(help).toContainText('New to Kalem? The guide is a small book that teaches Kalem as you read it.');
  await expect(page.getByTestId('help-guide-open')).toHaveText('Open the guide');
  await expect(page.getByTestId('help-search')).toHaveAttribute('placeholder', 'How do I…?');
  await expect(page.getByTestId('settings-tabs').locator('[role="tab"]')).toHaveText(['General', 'Sync', 'Help', 'About']);
});

test('searching "bold" finds the formatting and font help; nonsense shows the empty line', async ({ page }) => {
  await openSample(page);
  await openSettings(page, 'help');
  const search = page.getByTestId('help-search');
  const entries = page.getByTestId('help-entry');
  const count = page.getByTestId('help-count');
  await expect(entries).toHaveCount(42);
  await expect(count).toHaveText('42 answers.');
  await search.fill('bold');
  await expect(entries).toHaveCount(4);
  await expect(boldEntry(page)).toBeVisible();
  await expect(count).toHaveText('4 answers.');
  await search.fill('How do I bold text?');
  await expect(entries).toHaveCount(2);
  await search.fill('how do i');
  await expect(entries).toHaveCount(42);
  await search.fill('xyzzy-plugh');
  await expect(entries).toHaveCount(0);
  await expect(page.getByTestId('help-empty')).toContainText('No answers for that. Try other words.');
  await search.fill('');
  await expect(entries).toHaveCount(42);
});

test('Tab from the search reaches the entries, Shift+Tab comes back', async ({ page }) => {
  await openSample(page);
  await openSettings(page, 'help');
  const search = page.getByTestId('help-search');
  await search.focus();
  await page.keyboard.press('Tab');
  const first = page.getByTestId('help-entry').first().locator('summary');
  await expect(first).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(search).toBeFocused();
});

test('Esc in the search clears the query first, then closes the sheet', async ({ page }) => {
  const u = await openSample(page);
  await openSettings(page, 'help');
  const search = page.getByTestId('help-search');
  await search.fill('bold');
  await expect(page.getByTestId('help-entry')).toHaveCount(4);
  await search.press('Escape');
  await expect(search).toHaveValue('');
  await expect(page.getByTestId('help-entry')).toHaveCount(42);
  await expect(u.settingsSheet).toBeVisible();
  await search.press('Escape');
  await expect(u.settingsSheet).toBeHidden();
});

test('an entry opens and shows its answer, where and shortcut', async ({ page }) => {
  await openSample(page);
  await openSettings(page, 'help');
  const bold = boldEntry(page);
  await expect(bold).toHaveJSProperty('open', false);
  await expect(bold.locator('p').first()).toBeHidden();
  await bold.locator('summary').click();
  await expect(bold).toHaveJSProperty('open', true);
  await expect(bold).toContainText('Select the text and press Ctrl+B. For italics, press Ctrl+I.');
  await expect(bold).toContainText('Where: Format menu, or the bubble on selected text');
  await expect(bold.locator('kbd')).toHaveText('Ctrl B');
});

test('Open the guide opens the Learn Kalem project', async ({ page }) => {
  const u = await openSample(page);
  await openSettings(page, 'help');
  await page.getByTestId('help-guide-open').click();
  const call = await waitForIpc(page, 'guide_open');
  expect(call.args).toMatchObject({ lang: 'en' });
  await expect(u.settingsSheet).toBeHidden();
  await expect(u.welcome).toBeHidden();
  await expect(page.getByTestId('crumb')).toContainText('Learn Kalem');
});

test('Open the guide lands on "Start here" with the keys in the editor', async ({ page }) => {
  const u = await openSample(page);
  await openSettings(page, 'help');
  await page.getByTestId('help-guide-open').click();
  await waitForIpc(page, 'guide_open');
  await expect(u.settingsSheet).toBeHidden();
  await expect(page.getByTestId('crumb')).toContainText('Learn Kalem');
  await expect(u.node('Writing')).toBeVisible();
  await expect(u.node('Start here')).toBeVisible();
  await expect(u.sceneTitle).toHaveText('Start here');
  await expect(u.editor).toBeFocused();
});

test('opening the guide from focus mode leaves focus mode', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await page.keyboard.press('Control+.');
  await expect(u.app).toHaveAttribute('data-focus', 'true');
  await openSettings(page, 'help');
  await page.getByTestId('help-guide-open').click();
  await waitForIpc(page, 'guide_open');
  await expect(u.app).toHaveAttribute('data-focus', 'false');
  await expect(u.sceneTitle).toHaveText('Start here');
  await expect(u.editor).toBeFocused();
});

test('typing in a scene then opening the guide keeps the typed text', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await u.editor.click();
  await expect(u.editor).toBeFocused();
  await page.keyboard.type(' Kalem keeps this.', { delay: 10 });
  await openSettings(page, 'help');
  await page.getByTestId('help-guide-open').click();
  await waitForIpc(page, 'guide_open');
  await expect(page.getByTestId('crumb')).toContainText('Learn Kalem');
  await u.projectMenuOpen.click();
  await u.projectClose.click();
  await expect(u.welcome).toBeVisible();
  await u.recent(SAMPLE_TITLE).click();
  await expect(u.tree).toBeVisible();
  await openScene(page, 'Platform at Dusk');
  await expect(u.editor).toContainText('Kalem keeps this.');
});

test('a guide that fails to open reports the error and keeps the sheet open', async ({ page, guard }) => {
  guard.allow(/guide_open rejected/);
  const u = await openSample(page);
  await openSettings(page, 'help');
  await mock.failNext(page, 'guide_open', 'io', 'disk full');
  await page.getByTestId('help-guide-open').click();
  const toast = u.toasts.filter({ hasText: 'Your disk is full. Free up space and try again.' });
  await expect(toast).toBeVisible();
  await expect(u.settingsSheet).toBeVisible();
  await toast.getByTestId('toast-dismiss').click();
  await expect(toast).toHaveCount(0);
});

test.describe('Indonesian UI', () => {
  test.use({ mockConfig: { settings: { locale: 'id' } } });

  test('Open the guide opens Belajar Kalem', async ({ page }) => {
    const u = await gotoWelcome(page);
    await openSettings(page, 'help');
    await expect(page.getByTestId('settings-tab-help')).toHaveText('Bantuan');
    await expect(page.getByTestId('help-search')).toHaveAttribute('placeholder', 'Bagaimana cara…?');
    await expect(page.getByTestId('help-guide-open')).toHaveText('Buka panduan');
    await boldEntry(page).locator('summary').click();
    await expect(boldEntry(page).getByTestId('help-show')).toHaveText('Tunjukkan');
    await page.getByTestId('help-guide-open').click();
    const call = await waitForIpc(page, 'guide_open');
    expect(call.args).toMatchObject({ lang: 'id' });
    await expect(u.settingsSheet).toBeHidden();
    await expect(page.getByTestId('crumb')).toContainText('Belajar Kalem');
  });
});

for (const lang of ['en', 'id'] as const) {
  for (const sync of [false, true]) {
    test.describe(`Help ${lang}, Sync ${sync ? 'on' : 'off'}`, () => {
      test.use({ mockConfig: { capabilities: { sync }, settings: { locale: lang } } });

      test('Show me walks every entry with a place, rings and focuses the target, and announces the jump', async ({ page }) => {
        test.setTimeout(240_000);
        await openSample(page);
        if (sync) {
          await mock.syncPush(page, 'synced');
          await expect(page.getByTestId('sync-state')).toBeVisible();
        }
        await walkHelpShowPlaces(page, {
          lang,
          sync,
          compact: null,
          platform: 'linux',
          checkAxeOnL4: true,
          openHelp: async () => {
            await openSettings(page, 'help');
          },
        });
      });
    });
  }
}

test('in an empty book, scene-needing places stay disabled with a hint; the rest still show', async ({ page }) => {
  await newBook(page);
  await openSettings(page, 'help');
  const bold = boldEntry(page);
  await bold.locator('summary').click();
  const needsScene = bold.getByTestId('help-show');
  await expect(needsScene).toHaveAttribute('data-place', 'format');
  await expect(needsScene).toBeDisabled();
  await expect(bold).toContainText('Write a scene first');
  const track = page.locator('[data-testid="help-entry"][data-slug="track-draft-status"]');
  await track.locator('summary').click();
  await expect(track.getByTestId('help-show')).toBeDisabled();
  await expect(track).toContainText('Write a scene first');
  const boards = page.locator('[data-testid="help-entry"][data-slug="see-chapters-at-once"]');
  await boards.locator('summary').click();
  const show = boards.getByTestId('help-show');
  await expect(show).toBeEnabled();
  await recordRings(page);
  await show.click();
  await expectRinged(page.getByTestId('spine-board'));
});

test('with a Codex entry on the desk, the status-chip Show me opens the first scene first', async ({ page }) => {
  const u = await openSample(page);
  await openEntry(page, 'Kai Asano');
  await expect(page.getByTestId('entry-kicker')).toBeVisible();
  await openSettings(page, 'help');
  const track = page.locator('[data-testid="help-entry"][data-slug="track-draft-status"]');
  await track.locator('summary').click();
  await recordRings(page);
  await track.getByTestId('help-show').click();
  await expect(u.settingsSheet).toBeHidden();
  await expect(page.getByTestId('write-view')).toHaveAttribute('data-desk', 'scene');
  await expect(page.getByTestId('entry-kicker')).toHaveCount(0);
  const chip = page.getByTestId('status-chip');
  await expect(chip).toBeVisible();
  await expectRinged(chip);
  await expect(chip).toBeFocused();
});

test('with no project, the word-goal place stays disabled with a hint and the keys stay in the sheet', async ({ page }) => {
  await gotoWelcome(page);
  await openSettings(page, 'help');
  const goal = page.locator('[data-testid="help-entry"][data-slug="set-word-goal"]');
  await goal.locator('summary').click();
  const show = goal.getByTestId('help-show');
  await expect(show).toHaveAttribute('data-place', 'targets-setting');
  await expect(show).toBeDisabled();
  await expect(goal).toContainText('Open a project first');
  await goal.locator('summary').focus();
  await page.keyboard.press('Tab');
  const inside = await page.evaluate(() => !!document.querySelector('[data-testid="settings-sheet"]')?.contains(document.activeElement));
  expect(inside).toBe(true);
});

test('a Settings Show me rings the marks group, focuses its checked radio, and keeps the search query', async ({ page }) => {
  await openSample(page);
  await openSettings(page, 'help');
  await page.getByTestId('help-search').fill('marks');
  const marks = page.locator('[data-testid="help-entry"][data-slug="hide-marks"]');
  await expect(marks).toBeVisible();
  const n = await page.getByTestId('help-entry').count();
  await marks.locator('summary').click();
  await recordRings(page);
  await marks.getByTestId('help-show').click();
  await expect(page.getByTestId('settings-page')).toHaveAttribute('data-page', 'general');
  const group = page.locator('[data-testid="settings-formatting-marks"]');
  await expectRinged(group);
  await expect(page.locator('[data-testid="settings-formatting-marks"] input:checked')).toBeFocused();
  await page.getByTestId('settings-tab-help').click();
  await expect(page.getByTestId('settings-page')).toHaveAttribute('data-page', 'help');
  await expect(page.getByTestId('help-search')).toHaveValue('marks');
  await expect(page.getByTestId('help-entry')).toHaveCount(n);
});

test('Show me Compile after a title-bar Compile takes no stale opener', async ({ page }) => {
  const u = await openSample(page);
  await page.getByTestId('compile-open').click();
  await expect(u.compile.sheet).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(u.compile.sheet).toBeHidden();
  await expect(page.getByTestId('compile-open')).toBeFocused();
  await openSettings(page, 'help');
  const word = page.locator('[data-testid="help-entry"][data-slug="export-to-word"]');
  await word.locator('summary').click();
  await word.getByTestId('help-show').click();
  await expect(u.compile.sheet).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(u.compile.sheet).toBeHidden();
  await expect(page.getByTestId('compile-open')).not.toBeFocused();
});

test('with no project, places needing one stay disabled with a hint; Settings targets still show', async ({ page }) => {
  await gotoWelcome(page);
  await openSettings(page, 'help');
  const bold = boldEntry(page);
  await bold.locator('summary').click();
  const needsProject = bold.getByTestId('help-show');
  await expect(needsProject).toHaveAttribute('data-place', 'format');
  await expect(needsProject).toBeDisabled();
  await expect(bold).toContainText('Open a project first');
  const marks = page.locator('[data-testid="help-entry"][data-slug="hide-marks"]');
  await marks.locator('summary').click();
  const show = marks.getByTestId('help-show');
  await expect(show).toBeEnabled();
  await recordRings(page);
  await show.click();
  await expect(page.getByTestId('settings-page')).toHaveAttribute('data-page', 'general');
  const el = page.locator(SHOW_PLACES['marks-setting'].selector);
  await expect(el).toBeVisible();
  await expectRinged(el);
});

test("Welcome's guide line opens the guide too", async ({ page }) => {
  await gotoWelcome(page);
  await expect(page.getByTestId('welcome-guide')).toHaveText('New to Kalem? Open the guide');
  await page.getByTestId('welcome-guide').click();
  const call = await waitForIpc(page, 'guide_open');
  expect(call.args).toMatchObject({ lang: 'en' });
  await expect(page.getByTestId('crumb')).toContainText('Learn Kalem');
});

for (const scheme of ['dark', 'light'] as const) {
  test.describe(`axe (${scheme})`, () => {
    test.use({ colorScheme: scheme });
    test('the Help page has no violations', async ({ page }) => {
      await openSample(page);
      await openSettings(page, 'help');
      await expect(page.getByTestId('help-page')).toBeVisible();
      await page.waitForTimeout(300);
      expect(await axe(page, '[data-testid="help-page"]')).toEqual([]);
    });
  });
}
