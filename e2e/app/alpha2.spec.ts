import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { ipcCalls, mock, timers, waitForIpc } from '../helpers/ipc';
import { cmDoc, gotoWelcome, openSample, ui } from '../helpers/ui';
import { SAMPLE_ROOT, SAMPLE_TITLE } from '../../src/dev/mock-backend';

async function watchWelcome(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const w = window as unknown as { __welcomeSeen?: boolean };
    w.__welcomeSeen = false;
    new MutationObserver(() => {
      if (document.querySelector('[data-testid="welcome"]')) w.__welcomeSeen = true;
    }).observe(document, { childList: true, subtree: true });
  });
}
const welcomeSeen = (page: Page) => page.evaluate(() => (window as unknown as { __welcomeSeen?: boolean }).__welcomeSeen);
const toast = (page: Page, text: string | RegExp) => page.locator('[data-testid="toast"]').filter({ hasText: text });
const reopenState = (page: Page) => page.evaluate(() => window.__kalemMock!.reopen.get());

test.describe('reopen the last project at start', () => {
  test.use({ mockConfig: { reopenAtStart: true } });

  test('quit with a project open: the next start opens it, with no Welcome in between, and says it is done', async ({ page }) => {
    await openSample(page);
    expect(await reopenState(page)).toEqual({ last: SAMPLE_ROOT, trying: null });
    await watchWelcome(page);
    await page.reload();
    const u = ui(page);
    await expect(u.tree).toBeVisible();
    await expect(u.node('Platform at Dusk')).toBeVisible();
    expect(await welcomeSeen(page)).toBe(false);
    expect((await ipcCalls(page, 'project_open')).map((c) => c.args)).toEqual([{ path: SAMPLE_ROOT }]);
    await expect.poll(async () => (await ipcCalls(page, 'project_startup_done')).map((c) => c.args)).toEqual([{ opened: true }]);
    expect(await reopenState(page)).toEqual({ last: SAMPLE_ROOT, trying: null });
    await expect(page.locator('[data-testid="toast"]')).toHaveCount(0);
  });

  test('Close project, then quit: the next start shows Welcome', async ({ page }) => {
    const u = await openSample(page);
    await u.projectMenuOpen.click();
    await u.projectClose.click();
    await expect(u.welcome).toBeVisible();
    expect(await reopenState(page)).toEqual({ last: null, trying: null });
    await page.reload();
    await expect(u.welcome).toBeVisible();
    expect(await ipcCalls(page, 'project_open')).toEqual([]);
  });

  test('turned off in Settings › General: Welcome, and Kalem doesn\'t even ask', async ({ page }) => {
    const u = await openSample(page);
    await page.keyboard.press('Control+,');
    await expect(u.settingsSheet).toBeVisible();
    const box = page.getByTestId('settings-reopen-last');
    await box.scrollIntoViewIfNeeded();
    await expect(box).toBeChecked();
    await box.uncheck();
    await page.keyboard.press('Escape');
    await page.reload();
    await expect(u.welcome).toBeVisible();
    expect(await ipcCalls(page, 'project_startup')).toEqual([]);
    expect(await ipcCalls(page, 'project_open')).toEqual([]);
  });

  test('Kalem closed while it last reopened the project: Welcome with a note, once; the start after is quiet', async ({ page }) => {
    await gotoWelcome(page);
    await page.evaluate((root) => window.__kalemMock!.reopen.set({ last: root, trying: root }), SAMPLE_ROOT);
    await page.reload();
    const u = ui(page);
    await expect(u.welcome).toBeVisible();
    await expect(toast(page, `Kalem closed while reopening “${SAMPLE_TITLE}” last time, so it started here instead.`)).toHaveAttribute('data-kind', 'warn');
    expect(await ipcCalls(page, 'project_open')).toEqual([]);
    await page.reload();
    await expect(u.welcome).toBeVisible();
    await expect(page.locator('[data-testid="toast"]')).toHaveCount(0);
  });

  test.describe('with the updater on', () => {
    test.use({ mockConfig: { reopenAtStart: true, update: { on: true, version: '0.1.0', note_seen: true } } });
    test('after Restart to update, the restart\'s own reopen is the only one: a gone folder leaves Welcome with no second try', async ({ page, guard }) => {
      guard.allow(/project_open rejected.*\/gone\/project/);
      await openSample(page);
      await page.evaluate(() => window.__kalemMock!.update.restart({ from: '0.1.0-alpha.1', to: '0.1.0', reopen: '/gone/project' }));
      await page.reload();
      await expect(ui(page).welcome).toBeVisible();
      expect(await ipcCalls(page, 'project_startup')).toEqual([]);
      await expect(toast(page, /wasn't reopened|couldn't be reopened/)).toHaveCount(0);
    });
  });

  test('the folder is gone: Welcome with a note naming it', async ({ page }) => {
    await gotoWelcome(page);
    await page.evaluate(() => window.__kalemMock!.reopen.set({ last: '/home/writer/kalem-projects/Moved Away', trying: null }));
    await page.reload();
    await expect(ui(page).welcome).toBeVisible();
    await expect(toast(page, '“Moved Away” wasn\'t reopened: its folder wasn\'t found.')).toBeVisible();
    expect(await reopenState(page)).toEqual({ last: null, trying: null });
  });
});

test.describe('the gear and the Settings pages', () => {
  const pageOf = (page: Page) => page.getByTestId('settings-page');

  test('the gear opens Settings at once (no menu): General first, then the tab used last; the gear and Ctrl+, close an open sheet', async ({ page }) => {
    const u = await openSample(page);
    const gear = page.getByTestId('settings-open');
    await gear.click();
    await expect(u.settingsSheet).toBeVisible();
    await expect(page.getByTestId('settings-menu')).toHaveCount(0);
    await expect(pageOf(page)).toHaveAttribute('data-page', 'general');
    await expect(page.getByTestId('settings-writing')).toBeVisible();
    await page.getByTestId('settings-tab-about').click();
    await expect(page.getByTestId('settings-about')).toBeVisible();
    await expect(page.getByTestId('settings-writing')).toHaveCount(0);
    await page.getByTestId('settings-tab-about').focus();
    await page.keyboard.press('Escape');
    await expect(u.settingsSheet).toBeHidden();
    await expect(gear).toBeFocused();
    await gear.click();
    await expect(pageOf(page)).toHaveAttribute('data-page', 'about');
    await gear.click();
    await expect(u.settingsSheet).toBeHidden();
    await page.keyboard.press('Control+,');
    await expect(pageOf(page)).toHaveAttribute('data-page', 'about');
    await page.keyboard.press('Control+,');
    await expect(u.settingsSheet).toBeHidden();
  });

  test('keyboard: Enter on the gear opens the sheet; the tabs switch with ←/→; Esc, then Enter reopens the tab used last', async ({ page }) => {
    const u = await openSample(page);
    const gear = page.getByTestId('settings-open');
    await gear.focus();
    await page.keyboard.press('Enter');
    await expect(u.settingsSheet).toBeVisible();
    await expect(pageOf(page)).toHaveAttribute('data-page', 'general');
    await page.getByTestId('settings-tab-general').focus();
    await page.keyboard.press('ArrowRight');
    await expect(pageOf(page)).toHaveAttribute('data-page', 'sync');
    await expect(page.getByTestId('settings-tab-sync')).toBeFocused();
    await expect(page.getByTestId('settings-tab-sync')).toHaveAttribute('aria-selected', 'true');
    await page.keyboard.press('ArrowRight');
    await expect(pageOf(page)).toHaveAttribute('data-page', 'help');
    await expect(page.getByTestId('settings-tab-help')).toBeFocused();
    await expect(page.getByTestId('settings-tab-help')).toHaveAttribute('aria-selected', 'true');
    await page.keyboard.press('ArrowRight');
    await expect(pageOf(page)).toHaveAttribute('data-page', 'about');
    await expect(page.getByTestId('settings-tab-about')).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(u.settingsSheet).toBeHidden();
    await expect(gear).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(pageOf(page)).toHaveAttribute('data-page', 'about');
    await page.keyboard.press('Escape');
    await expect(u.settingsSheet).toBeHidden();
  });

  test('from Welcome too; Esc and a click outside close the sheet', async ({ page }) => {
    const u = await gotoWelcome(page);
    const gear = page.getByTestId('settings-open');
    await gear.click();
    await expect(u.settingsSheet).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(u.settingsSheet).toBeHidden();
    await expect(gear).toBeFocused();
    await gear.click();
    await expect(u.settingsSheet).toBeVisible();
    await page.getByTestId('settings-scrim').click({ position: { x: 20, y: 200 } });
    await expect(u.settingsSheet).toBeHidden();
  });

  test('a new page starts at its top', async ({ page }) => {
    await openSample(page);
    await page.keyboard.press('Control+,');
    const panel = pageOf(page);
    await panel.evaluate((el) => (el.scrollTop = el.scrollHeight));
    expect(await panel.evaluate((el) => el.scrollTop)).toBeGreaterThan(200);
    await page.getByTestId('settings-tab-about').dispatchEvent('click');
    await expect(panel).toHaveAttribute('data-page', 'about');
    await expect.poll(() => panel.evaluate((el) => el.scrollTop)).toBe(0);
  });

  test('axe: each page of the sheet', async ({ page }) => {
    await openSample(page);
    await page.getByTestId('settings-open').click();
    expect(await axe(page, '[data-testid="settings-sheet"]')).toEqual([]);
    await page.getByTestId('settings-tab-sync').click();
    await expect(page.getByTestId('settings-sync-coming-soon')).toBeVisible();
    expect(await axe(page, '[data-testid="settings-sheet"]')).toEqual([]);
    await page.getByTestId('settings-tab-help').click();
    await expect(page.getByTestId('help-page')).toBeVisible();
    expect(await axe(page, '[data-testid="settings-sheet"]')).toEqual([]);
    await page.getByTestId('settings-tab-about').click();
    expect(await axe(page, '[data-testid="settings-sheet"]')).toEqual([]);
  });
});

test.describe('opening a project in a folder that downloads its files (a streamed cloud folder)', () => {
  const line = (page: Page) => page.getByTestId('welcome-opening');
  const slow = (page: Page) => page.getByTestId('welcome-opening-slow');
  const SLOW = 'In a synced folder? The first open takes a while. Your project is safe.';

  async function watchLine(page: Page): Promise<() => Promise<boolean>> {
    await page.evaluate(() => {
      const w = window as unknown as { __lineSeen?: boolean };
      w.__lineSeen = false;
      new MutationObserver(() => {
        if (document.querySelector('[data-testid="welcome-opening"]')) w.__lineSeen = true;
      }).observe(document.body, { childList: true, subtree: true });
    });
    return () => page.evaluate(() => (window as unknown as { __lineSeen?: boolean }).__lineSeen === true);
  }

  test('"Opening…", then how far it got (never going back), then a word for synced folders; a failed open clears it all', async ({ page, guard }) => {
    guard.allow(/stopped answering/);
    const u = await openSample(page);
    await u.projectMenuOpen.click();
    await u.projectClose.click();
    await expect(u.welcome).toBeVisible();
    await page.evaluate(() => window.__kalemMock!.holdOpen());
    await page.getByTestId('recent-item').first().click();
    await expect(page.getByTestId('welcome-open')).toBeDisabled();
    await expect(line(page)).toHaveText('Opening…');
    await page.evaluate(() => {
      window.__kalemMock!.openProgress(1200, 3400);
      window.__kalemMock!.openProgress(1100, 3400);
    });
    await expect(line(page)).toHaveText("Getting the project's files: 1,200 of 3,400…");
    const bar = page.getByRole('progressbar', { name: "Getting the project's files" });
    await expect(bar).toHaveAttribute('aria-valuenow', '1200');
    await expect(bar).toHaveAttribute('aria-valuemax', '3400');
    expect(await timers.flush(page, 'project.openSlow')).toBe(1);
    await expect(slow(page)).toContainText(SLOW);
    await expect(slow(page)).toContainText('Available offline');
    await expect(slow(page)).toHaveAttribute('role', 'status');
    expect(await axe(page, '[data-testid="welcome"]')).toEqual([]);
    await page.evaluate(() => window.__kalemMock!.releaseOpen(true));
    await expect(toast(page, /stopped answering/)).toBeVisible();
    await expect(line(page)).toHaveCount(0);
    await expect(slow(page)).toHaveText('');
    await expect(page.getByTestId('welcome-open')).toBeEnabled();
    await timers.hold(page, 'project.openShow');
    const seen = await watchLine(page);
    await page.getByTestId('recent-item').first().click();
    await expect(u.tree).toBeVisible();
    expect(await timers.pending(page, 'project.openShow')).toBe(0);
    expect(await seen()).toBe(false);
  });

  test.describe('at start', () => {
    test.use({ mockConfig: { reopenAtStart: true } });

    test('a reopen with progress shows Welcome with the line instead of an empty window, then the project', async ({ page }) => {
      await openSample(page);
      await page.evaluate(() => window.__kalemMock!.holdOpen());
      await page.reload();
      const u = ui(page);
      await expect.poll(async () => (await ipcCalls(page, 'project_startup')).length).toBe(1);
      await expect(u.welcome).toHaveCount(0);
      await page.evaluate(() => window.__kalemMock!.openProgress(40, 300));
      await expect(line(page)).toHaveText("Getting the project's files: 40 of 300…");
      await expect(page.getByTestId('welcome-open')).toBeDisabled();
      await page.evaluate(() => window.__kalemMock!.releaseOpen());
      await expect(u.tree).toBeVisible();
      await expect(u.welcome).toHaveCount(0);
      await expect.poll(async () => (await ipcCalls(page, 'project_startup_done')).map((c) => c.args)).toEqual([{ opened: true }]);
    });

    test('a reopen slow with no progress (after the files: the history, the watcher) shows Welcome after 3 s, saying so', async ({ page }) => {
      await openSample(page);
      await page.evaluate(() => window.__kalemMock!.holdOpen());
      await page.reload();
      const u = ui(page);
      await expect.poll(async () => (await ipcCalls(page, 'project_startup')).length).toBe(1);
      await expect(u.welcome).toHaveCount(0);
      await page.evaluate(() => {
        const w = window as unknown as { __regionFirst?: string | null };
        w.__regionFirst = null;
        const ob = new MutationObserver(() => {
          const r = document.querySelector('[data-testid="welcome-opening-slow"]');
          if (r && w.__regionFirst === null) {
            w.__regionFirst = r.textContent ?? '';
            ob.disconnect();
          }
        });
        ob.observe(document.body, { childList: true, subtree: true });
      });
      await expect(slow(page)).toContainText(SLOW, { timeout: 6000 });
      expect((await page.evaluate(() => (window as unknown as { __regionFirst?: string | null }).__regionFirst))?.trim()).toBe('');
      await expect(line(page)).toHaveText('Opening…');
      await page.evaluate(() => window.__kalemMock!.releaseOpen());
      await expect(u.tree).toBeVisible();
    });

    test('a slow reopen that fails: Welcome stays put (what was typed stays), with the note', async ({ page, guard }) => {
      guard.allow(/stopped answering/);
      await openSample(page);
      await page.evaluate(() => window.__kalemMock!.holdOpen());
      await page.reload();
      const u = ui(page);
      await expect.poll(async () => (await ipcCalls(page, 'project_startup')).length).toBe(1);
      await page.evaluate(() => window.__kalemMock!.openProgress(40, 300));
      await expect(line(page)).toBeVisible();
      await page.getByTestId('welcome-title').fill('A new book');
      await page.evaluate(() => {
        const w = window as unknown as { __welcomeGone?: boolean };
        w.__welcomeGone = false;
        new MutationObserver(() => {
          if (!document.querySelector('[data-testid="welcome"]')) w.__welcomeGone = true;
        }).observe(document.body, { childList: true, subtree: true });
      });
      await page.evaluate(() => window.__kalemMock!.releaseOpen(true));
      await expect(toast(page, `“${SAMPLE_TITLE}” couldn't be reopened`)).toBeVisible();
      await expect(line(page)).toHaveCount(0);
      expect(await page.evaluate(() => (window as unknown as { __welcomeGone?: boolean }).__welcomeGone)).toBe(false);
      await expect(page.getByTestId('welcome-title')).toHaveValue('A new book');
      await expect(page.getByTestId('welcome-open')).toBeEnabled();
      await expect(u.welcome).toBeVisible();
    });
  });
});

test.describe('U2: an empty book invites a start', () => {
  async function newBook(page: Page) {
    const u = await gotoWelcome(page);
    await mock.dialog(page, '/home/writer/kalem-projects');
    await u.welcomeTitle.fill('Buku Baru');
    await u.welcomeCreate.click();
    await expect(u.tree).toBeVisible();
    return u;
  }

  test('a new project: "An empty book…", Write the first scene puts the caret in a new scene that says "Begin here."', async ({ page }) => {
    await newBook(page);
    const empty = page.getByTestId('editor-empty-book');
    await expect(empty).toContainText('An empty book. Where would you like to begin?');
    await expect(page.getByTestId('editor-empty')).toHaveCount(0);
    await expect(page.getByText('Select a name in a scene and press Ctrl Shift E, or add one with +.')).toBeVisible();
    expect(await axe(page, '[data-testid="write-view"]')).toEqual([]);
    await page.evaluate(() => {
      const w = window as unknown as { __plainSeen?: boolean };
      w.__plainSeen = false;
      new MutationObserver(() => {
        if (document.querySelector('[data-testid="editor-empty"]')) w.__plainSeen = true;
      }).observe(document.body, { childList: true, subtree: true });
    });
    await mock.latency(page, 150);
    await page.getByTestId('empty-write-first').click();
    await expect(empty).toHaveCount(0);
    expect(await page.evaluate(() => (window as unknown as { __plainSeen?: boolean }).__plainSeen)).toBe(false);
    await mock.latency(page, 0);
    await expect(page.locator('.cm-placeholder')).toHaveText('Begin here.');
    await expect(page.locator('.cm-content')).toBeFocused();
    await page.keyboard.type('It began with the ferry.');
    expect(await cmDoc(page)).toBe('It began with the ferry.');
    await expect(page.locator('.cm-placeholder')).toHaveCount(0);
    expect((await ipcCalls(page, 'node_create')).length).toBe(1);
  });

  test('Plan it first opens the Plan view', async ({ page }) => {
    await newBook(page);
    await page.getByTestId('empty-plan-first').click();
    await expect(page.getByTestId('plan-view')).toBeVisible();
  });

  test('the empty book points to the guide, and it opens on "Start here"', async ({ page }) => {
    const u = await newBook(page);
    await expect(page.getByTestId('empty-guide')).toHaveText('New to Kalem? Open the guide');
    await page.getByTestId('empty-guide').click();
    const call = await waitForIpc(page, 'guide_open');
    expect(call.args).toMatchObject({ lang: 'en' });
    await expect(page.getByTestId('crumb')).toContainText('Learn Kalem');
    await expect(u.sceneTitle).toHaveText('Start here');
    await expect(u.editor).toBeFocused();
  });

  test('a book with scenes never shows it (Contents has scenes to choose)', async ({ page }) => {
    await openSample(page);
    await expect(ui(page).tree).toBeVisible();
    await expect(page.getByTestId('editor-empty-book')).toHaveCount(0);
  });
});

test.describe('Welcome: Recent first (alpha.2 U16)', () => {
  test('with recent projects, Recent comes before Create and Open', async ({ page }) => {
    await page.goto('/');
    const recent = page.getByTestId('welcome-recent');
    await expect(page.getByTestId('recent-item').first()).toBeVisible();
    const before = await recent.evaluate((r) => !!(r.compareDocumentPosition(document.querySelector('[data-testid="welcome-title"]')!) & Node.DOCUMENT_POSITION_FOLLOWING));
    expect(before).toBe(true);
    const rb = (await recent.boundingBox())!;
    const cb = (await page.getByTestId('welcome-title').boundingBox())!;
    expect(rb.y).toBeLessThan(cb.y);
  });

  test.describe('a first run', () => {
    test.use({ mockConfig: { seed: 'empty' } });
    test('no recent projects: Create first, then the empty Recent', async ({ page }) => {
      await page.goto('/');
      await expect(page.getByTestId('welcome-title')).toBeVisible();
      const cb = (await page.getByTestId('welcome-title').boundingBox())!;
      const rb = (await page.getByTestId('welcome-recent').boundingBox())!;
      expect(cb.y).toBeLessThan(rb.y);
    });
  });
});
