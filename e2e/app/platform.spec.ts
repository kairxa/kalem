import { expect, test } from '../fixtures';
import { openScene, openSample } from '../helpers/ui';

test.describe('as on Windows and Linux (the default)', () => {
  test('Ctrl labels, Control hints, the window buttons', async ({ page }) => {
    const u = await openSample(page);
    await expect(page.locator('html')).not.toHaveAttribute('data-platform', 'mac');
    await expect(page.getByTestId('window-close')).toBeVisible();
    await expect(u.contentsToggle).toHaveAttribute('title', /Ctrl\+\\/);
    await expect(page.getByTestId('view-tab-write')).toHaveAttribute('aria-keyshortcuts', 'Control+1');
  });

  test('narrow 720x480 desktop window never renders the Android mobile shell', async ({ page }) => {
    await page.setViewportSize({ width: 720, height: 480 });
    await openSample(page);
    await expect(page.locator('html')).not.toHaveAttribute('data-platform', 'android');
    await expect(page.getByTestId('mobile-spine')).toHaveCount(0);
    await expect(page.getByTestId('titlebar')).toBeVisible();
  });
});

test.describe('as on macOS', () => {
  test.beforeEach(async ({ page }) => {
    await page.addInitScript(() => {
      (window as unknown as { __KALEM_OS: string }).__KALEM_OS = 'mac';
    });
  });

  test('⌘ labels, Meta hints, no window buttons, room for the traffic lights', async ({ page }) => {
    const u = await openSample(page);
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'mac');
    await expect(page.getByTestId('window-close')).toHaveCount(0);
    await expect(page.getByTestId('window-min')).toHaveCount(0);
    const lead = await page.locator('[data-testid="titlebar"] .lead').evaluate((el) => parseFloat(getComputedStyle(el).paddingLeft));
    expect(lead).toBeGreaterThanOrEqual(70);
    await expect(u.contentsToggle).toHaveAttribute('title', /⌘\\/);
    await expect(u.contentsToggle).not.toHaveAttribute('title', /Ctrl/);
    await expect(page.getByTestId('view-tab-write')).toHaveAttribute('aria-keyshortcuts', 'Meta+1');
  });

  test('the Format menu shows ⌘ shortcuts', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await page.getByTestId('format-menu-open').click();
    const menu = page.getByTestId('format-menu');
    await expect(menu).toContainText('⌘B');
    await expect(menu).toContainText('⇧⌘X');
    await expect(menu).toContainText('⌥⌘M');
    await expect(menu).not.toContainText('Ctrl');
  });
});
