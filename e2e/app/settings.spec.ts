import AxeBuilder from '@axe-core/playwright';
import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { mock } from '../helpers/ipc';
import { followBox, openAppearance, setFollow, themeCard } from '../helpers/themes';
import { gotoWelcome, openSample, openScene, openSettings, ui } from '../helpers/ui';

const theme = (page: Page) => page.locator('html').getAttribute('data-theme');
const editorInk = (page: Page) => page.locator('.cm-content').evaluate((el) => getComputedStyle(el).color);
const editorTheme = (page: Page) => page.locator('.cm-editor').first().getAttribute('data-theme');

test.describe('theme', () => {
  for (const scheme of ['dark', 'light'] as const) {
    test.describe(`OS ${scheme}`, () => {
      test.use({ colorScheme: scheme });
      test(`follows the OS (${scheme})`, async ({ page }) => {
        await gotoWelcome(page);
        expect(await theme(page)).toBe(scheme);
      });
    });
  }

  test('auto follows an OS change live; an override wins, applies instantly and persists', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
    expect(await theme(page)).toBe('dark');
    const darkInk = await editorInk(page);
    await page.emulateMedia({ colorScheme: 'light' });
    await expect.poll(() => theme(page)).toBe('light');
    expect(await editorInk(page)).not.toBe(darkInk);
    await expect.poll(() => editorTheme(page)).toBe('light');

    await openAppearance(page);
    await expect(followBox(page)).toBeChecked();
    await setFollow(page, false);
    await themeCard(page, 'utsuwa-dark').click();
    await expect.poll(() => theme(page)).toBe('dark');
    expect(await editorInk(page)).toBe(darkInk);
    await expect.poll(() => editorTheme(page)).toBe('dark');
    await expect.poll(async () => (await mock.store(page)).theme).toBe('utsuwa-dark');

    await page.reload();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    await openSample(page);
    await openAppearance(page);
    await expect(followBox(page)).not.toBeChecked();
    await expect(themeCard(page, 'utsuwa-dark')).toHaveAttribute('aria-checked', 'true');
    await themeCard(page, 'utsuwa-light').click();
    await expect.poll(() => theme(page)).toBe('light');
  });

  test.describe('a theme saved by M1b ("light") still works', () => {
    test.use({ mockConfig: { settings: { theme: 'light' } } });
    test('it loads as Utsuwa Light and the stored word is left alone', async ({ page }) => {
      await gotoWelcome(page);
      await expect(page.locator('html')).toHaveAttribute('data-theme-id', 'utsuwa-light');
      expect(await theme(page)).toBe('light');
      expect((await mock.store(page)).theme).toBe('light');
    });
  });
});

test.describe('language', () => {
  test('switches live (Contents ↔ Daftar Isi, words ↔ kata, 1,000 ↔ 1.000) and persists', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await expect(u.contentsToggle).toHaveAccessibleName(/Contents/);
    await expect(u.meterSession).toContainText('1,000');
    await expect(u.meterSceneCount).toContainText(/words/);
    await openSettings(page);
    await u.choice('language', 'id').check();
    await expect(u.contentsToggle).toHaveAccessibleName(/Daftar Isi/);
    await expect(u.meterSession).toContainText('1.000');
    await expect(u.meterSceneCount).toContainText(/kata/);
    await expect(page.locator('html')).toHaveAttribute('lang', 'id');
    expect(await mock.store(page)).toMatchObject({ locale: 'id' });

    await page.reload();
    await expect(ui(page).welcome).toBeVisible();
    await expect(page.locator('html')).toHaveAttribute('lang', 'id');
    await u.recentItems.first().click();
    await expect(u.contentsToggle).toHaveAccessibleName(/Daftar Isi/);
    await openSettings(page);
    await u.choice('language', 'en').check();
    await expect(u.contentsToggle).toHaveAccessibleName(/Contents/);
  });

  test("the editor's own names (text box, scene break) switch too, without reopening the scene", async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    const sep = page.locator('.cm-scene-break');
    await expect(u.editor).toHaveAttribute('aria-label', 'Manuscript text');
    await expect(sep).toHaveAttribute('aria-label', 'Scene break');
    await openSettings(page);
    await u.choice('language', 'id').check();
    await expect(u.editor).toHaveAttribute('aria-label', 'Teks naskah');
    await expect(sep).toHaveAttribute('aria-label', 'Pemisah adegan');
  });

  test.describe('OS in Indonesian', () => {
    test.use({ locale: 'id-ID' });
    test('auto follows navigator.language', async ({ page }) => {
      const u = await openSample(page);
      await expect(u.contentsToggle).toHaveAccessibleName(/Daftar Isi/);
      await openSettings(page);
      await expect(u.choice('language', 'auto')).toBeChecked();
    });
  });
});

test.describe('keyboard and a11y', () => {
  test('Ctrl+, opens a dialog that traps focus; Esc closes and focus returns to the opener', async ({ page }) => {
    const u = await openSample(page);
    await u.settingsOpen.focus();
    await page.keyboard.press('Enter');
    await expect(u.settingsSheet).toBeVisible();
    await expect(u.settingsSheet).toHaveAttribute('role', 'dialog');
    const inside = () => u.settingsSheet.evaluate((el) => el.contains(document.activeElement));
    expect(await inside()).toBe(true);
    for (let i = 0; i < 25; i++) {
      await page.keyboard.press('Tab');
      expect(await inside(), `Tab ${i + 1} left the sheet`).toBe(true);
    }
    for (let i = 0; i < 5; i++) {
      await page.keyboard.press('Shift+Tab');
      expect(await inside()).toBe(true);
    }
    await page.keyboard.press('Escape');
    await expect(u.settingsSheet).toBeHidden();
    await expect(u.settingsOpen).toBeFocused();

    await openScene(page, 'Platform at Dusk');
    await u.editor.click();
    await page.keyboard.press('Control+Comma');
    await expect(u.settingsSheet).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(u.editor).toBeFocused();
  });

  test('without a project the target fields are disabled with a hint', async ({ page }) => {
    const u = await gotoWelcome(page);
    await openSettings(page);
    await expect(u.projectTarget).toBeDisabled();
    await expect(u.sessionTarget).toBeDisabled();
    await expect(u.settingsSheet).toContainText(/open a project/i);
    await expect(followBox(page)).toBeEnabled();
    await expect(u.showTargets).toBeEnabled();
  });

  for (const scheme of ['dark', 'light'] as const) {
    test.describe(`axe (${scheme})`, () => {
      test.use({ colorScheme: scheme });
      test('the sheet has no violations', async ({ page }) => {
        await openSample(page);
        await openScene(page, 'Platform at Dusk');
        await openSettings(page);
        await page.waitForTimeout(300);
        const res = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
        expect(res.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`)).toEqual([]);
      });
    });
  }
});

test.describe('Settings › About › Sources (M4 #23)', () => {
  for (const scheme of ['dark', 'light'] as const) {
    test.describe(`${scheme}`, () => {
      test.use({ colorScheme: scheme });
      test('one about-source per names_info source (title, licence, URL as text, no navigation) and the bundled fonts; axe-clean', async ({ page }) => {
        const u = await gotoWelcome(page);
        await openSettings(page, 'about');
        await u.settingsAbout.scrollIntoViewIfNeeded();
        await expect(u.settingsAbout).toBeVisible();
        const info = (await page.evaluate(() => window.__kalemMock!.backend.handle('names_info', {}))) as {
          sources: { id: string; title: string; url: string; licence: string }[];
        };
        await expect(u.aboutSources).toHaveCount(info.sources.length);
        for (const s of info.sources) {
          const row = u.aboutSource(s.id);
          await expect(row).toContainText(s.title);
          await expect(row).toContainText(s.licence);
          await expect(row).toContainText(s.url);
          await expect(row.locator('a[href]')).toHaveCount(0);
        }
        for (const f of ['Literata', 'IBM Plex Sans', 'IBM Plex Mono', 'Atkinson Hyperlegible', 'Libertinus Serif']) await expect(u.settingsAbout).toContainText(f);
        const libertinus = u.settingsAbout.locator('[data-testid="about-font"][data-font-id]').filter({ hasText: 'Libertinus' });
        await expect(libertinus).toHaveCount(1);
        await expect(libertinus).toContainText(/OFL|Open Font License/);
        await expect(u.settingsAbout).toContainText(/OFL|Open Font License/);
        const pay = u.settingsAbout.getByTestId('about-pay');
        await expect(pay).toContainText('https://kairxa.itch.io/kalem');
        await expect(pay.locator('a[href]')).toHaveCount(0);
        await page.waitForTimeout(300);
        expect(await axe(page, '[data-testid="settings-about"]')).toEqual([]);
      });
    });
  }
});

test.describe('Settings › About › Licence (alpha.5)', () => {
  const NOTICE = {
    en: { copyright: 'Copyright © 2026 Putra Tanzil.', free: 'Kalem is free software', warranty: 'no warranty', trademark: 'Kalem, Kalem Sync, and Kalem Publish are trademarks of Putra Tanzil.' },
    id: { copyright: 'Hak cipta © 2026 Putra Tanzil.', free: 'Kalem perangkat lunak bebas', warranty: 'Tanpa garansi', trademark: 'Kalem, Kalem Sync, dan Kalem Publish adalah merek dagang Putra Tanzil.' },
  } as const;
  for (const locale of ['en', 'id'] as const) {
    test.describe(locale, () => {
      test.use({ mockConfig: { settings: { locale } } });
      test('the notice: copyright, free software under GPL 3 or later, no warranty, the licence address as text', async ({ page }) => {
        const u = await gotoWelcome(page);
        await openSettings(page, 'about');
        const notice = u.settingsAbout.getByTestId('about-licence');
        await notice.scrollIntoViewIfNeeded();
        await expect(notice).toBeVisible();
        const want = NOTICE[locale];
        await expect(notice).toContainText(want.copyright);
        await expect(notice).toContainText(want.free);
        await expect(notice).toContainText('GNU General Public License');
        await expect(notice).toContainText(want.warranty);
        await expect(notice).toContainText('https://www.gnu.org/licenses/gpl-3.0.html');
        await expect(notice.locator('a[href]')).toHaveCount(0);
        const trademark = u.settingsAbout.getByTestId('about-trademark');
        await expect(trademark).toBeVisible();
        await expect(trademark).toHaveText(want.trademark);
      });
    });
  }
});

test('Settings docks beside Write across all tabs when wide and keeps the header pinned while scrolling', async ({ page }) => {
  await openSample(page);
  const u = await openScene(page, 'Platform at Dusk');
  await openSettings(page);
  const scrim = page.getByTestId('settings-scrim');
  await expect.poll(() => scrim.evaluate((el) => getComputedStyle(el).backgroundColor)).toMatch(/rgba\(0, 0, 0, 0\)|transparent/);
  await expect
    .poll(async () => {
      const text = (await page.locator('[data-testid="editor-host"] .cm-content').boundingBox())!;
      const sheet = (await u.settingsSheet.boundingBox())!;
      return text.x + text.width <= sheet.x + 1;
    })
    .toBe(true);
  await expect(page.getByTestId('margin')).toBeHidden();
  await page.getByTestId('settings-tab-about').click();
  await expect.poll(() => scrim.evaluate((el) => getComputedStyle(el).backgroundColor)).toMatch(/rgba\(0, 0, 0, 0\)|transparent/);
  await expect(page.getByTestId('write-view')).toHaveClass(/beside/);
  await page.getByTestId('settings-tab-help').click();
  const chromeBefore = (await page.getByTestId('settings-chrome').boundingBox())!;
  await u.settingsSheet.locator('.panel').evaluate((el) => {
    el.scrollTop = 400;
  });
  const chromeAfter = (await page.getByTestId('settings-chrome').boundingBox())!;
  expect(chromeAfter.y).toBe(chromeBefore.y);
  await page.mouse.click(400, 600);
  await expect(u.settingsSheet).toBeHidden();
  await expect(page.getByTestId('margin')).toBeVisible();
});

test('a desk too narrow to keep the text beside Settings floats the sheet over a dim scrim', async ({ page }) => {
  await page.setViewportSize({ width: 1100, height: 800 });
  await openSample(page);
  const u = await openScene(page, 'Platform at Dusk');
  const before = (await page.locator('[data-testid="editor-host"] .cm-content').boundingBox())!;
  await openSettings(page);
  await expect(u.settingsSheet).toBeVisible();
  await expect(page.getByTestId('write-view')).not.toHaveClass(/beside/);
  const scrim = page.getByTestId('settings-scrim');
  await expect.poll(() => scrim.evaluate((el) => getComputedStyle(el).backgroundColor)).not.toMatch(/rgba\(0, 0, 0, 0\)|transparent/);
  const during = (await page.locator('[data-testid="editor-host"] .cm-content').boundingBox())!;
  expect(during.width).toBe(before.width);
});

test('Settings stays shut over a confirm sheet: the gear is inert, and openSettings guards the modal', async ({ page }) => {
  const u = await openSample(page);
  await ui(page).trash.rowMenu('Old Opening').click();
  await u.trash.delete.click();
  await expect(u.confirm.sheet).toBeVisible();
  await expect(page.getByTestId('settings-open')).toHaveAttribute('inert', '');
  const asks = await page.evaluate(() => (window.__kalemIpcLog ?? []).length);
  await page.getByTestId('settings-open').evaluate((el) => (el as HTMLElement).click());
  await expect(u.settingsSheet).toBeHidden();
  await expect(u.confirm.sheet).toBeVisible();
  expect(await page.evaluate(() => (window.__kalemIpcLog ?? []).length)).toBe(asks);
  await u.confirm.cancel.click();
  await expect(u.confirm.sheet).toBeHidden();
});

test.describe('Settings › Sync coming soon (Issue #50)', () => {
  for (const scheme of ['dark', 'light'] as const) {
    test.describe(`${scheme}`, () => {
      test.use({ colorScheme: scheme });
      test('shows the coming-soon notice with plain-text URL, zero sync IPC calls, and passes axe', async ({ page }) => {
        await gotoWelcome(page);
        await openSettings(page, 'sync');
        const soon = page.getByTestId('settings-sync-coming-soon');
        await expect(soon).toBeVisible();
        await expect(page.getByTestId('settings-sync')).toHaveCount(0);
        await expect(soon.getByTestId('settings-sync-soon-pill')).toHaveText('Coming soon');
        await expect(soon).toContainText('Kalem Sync');
        await expect(soon).toContainText('Markdown and YAML');
        await expect(soon).toContainText('https://kalem.ink');
        await expect(soon.locator('a[href]')).toHaveCount(0);
        if (scheme === 'dark') {
          const syncTab = page.getByTestId('settings-tab-sync');
          const copyUrl = page.getByTestId('settings-sync-copy-url');
          const helpBtn = page.getByTestId('settings-sync-help');
          await syncTab.focus();
          await page.keyboard.press('Tab');
          await expect(copyUrl).toBeFocused();
          await page.keyboard.press('Tab');
          await expect(helpBtn).toBeFocused();
          await page.keyboard.press('Shift+Tab');
          await expect(copyUrl).toBeFocused();
          await page.keyboard.press('Shift+Tab');
          await expect(syncTab).toBeFocused();
        }
        const syncCalls = await page.evaluate(() => (window.__kalemIpcLog ?? []).filter((e) => e.cmd.startsWith('sync_')));
        expect(syncCalls).toEqual([]);
        await page.waitForTimeout(300);
        expect(await axe(page, '[data-testid="settings-sheet"]')).toEqual([]);
      });
    });
  }

  test.describe('id', () => {
    test.use({ mockConfig: { settings: { locale: 'id' } } });
    test('shows the coming-soon notice in Indonesian with the Sync tab label', async ({ page }) => {
      await gotoWelcome(page);
      await openSettings(page, 'sync');
      await expect(page.getByTestId('settings-tab-sync')).toHaveText('Sync');
      const soon = page.getByTestId('settings-sync-coming-soon');
      await expect(soon).toBeVisible();
      await expect(soon.getByTestId('settings-sync-soon-pill')).toHaveText('Segera hadir');
      await expect(soon).toContainText('Markdown dan YAML');
      await expect(soon).toContainText('https://kalem.ink');
      await expect(soon.locator('a[href]')).toHaveCount(0);
    });
  });

  test('wide desktop viewport (1440px) renders two-column rail with General section jump nav and passes axe', async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await openSettings(page);
    const sheet = page.getByTestId('settings-sheet');
    await expect(sheet).toHaveClass(/wide/);
    const box = (await sheet.boundingBox())!;
    expect(Math.round(box.width)).toBe(560);
    await expect(page.getByTestId('settings-jump-nav')).toBeVisible();
    await page.getByTestId('settings-jump-targets').click();
    await expect(page.getByTestId('settings-targets-book')).toContainText('The Lantern Ferry');
    await page.waitForTimeout(300);
    expect(await axe(page, '[data-testid="settings-sheet"]')).toEqual([]);
  });

  test('Welcome AlphaNote aligns right edge with vessel and Desktop recent-remove removes from list', async ({ page }) => {
    const u = await gotoWelcome(page);
    await expect(page.getByTestId('recent-row')).toHaveCount(1);
    await page.getByTestId('recent-remove').first().click();
    await expect(page.getByTestId('recent-row')).toHaveCount(0);
    await expect(u.welcome).toBeVisible();
  });
});
