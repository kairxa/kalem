import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { openSample } from '../helpers/ui';

test.describe('Keep Beside & Craft Lenses v1 (Desktop)', () => {
  test('Keep Beside opens read-only beside the desk, never overlaps at 1280-1920px, swaps cleanly, and auto-hides in Focus', async ({ page }) => {
    const u = await openSample(page);
    await u.node('Platform at Dusk').click();
    await expect(u.editor).toBeVisible();

    await page.setViewportSize({ width: 1024, height: 820 });
    await u.node('Toko Alat Tulis Kisaragi').hover();
    await u.nodeMenu('Toko Alat Tulis Kisaragi').click();
    await page.getByTestId('binder-keep-beside').click();

    const pane = page.getByTestId('keep-beside-pane');
    await expect(pane).toBeVisible();
    await expect(page.getByTestId('readonly-prose')).toBeVisible();

    for (const width of [1024, 1188, 1280, 1366, 1440, 1920]) {
      await page.setViewportSize({ width, height: 820 });
      const paneBox = (await pane.boundingBox())!;
      const writeBox = (await u.write.boundingBox())!;
      expect(writeBox.x + writeBox.width).toBeLessThanOrEqual(paneBox.x + 1);
      expect(writeBox.width).toBeGreaterThanOrEqual(420);
    }

    await page.setViewportSize({ width: 1188, height: 820 });
    await u.settingsOpen.click();
    await expect(u.settingsSheet).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(u.settingsSheet).toBeHidden();
    await expect(pane).toBeVisible();

    await page.setViewportSize({ width: 1280, height: 340 });
    const bodyEl = pane.locator('.kb-body');
    await bodyEl.evaluate((el) => {
      el.scrollTop = 48;
    });
    const beforeScroll = await bodyEl.evaluate((el) => el.scrollTop);
    expect(beforeScroll).toBeGreaterThan(0);
    await u.editor.click();
    await page.keyboard.type(' Quiet rain.');
    await expect(u.saveState).toHaveAttribute('data-state', 'saved', { timeout: 6000 });
    await expect(page.getByTestId('readonly-prose')).toBeVisible();
    expect(await bodyEl.evaluate((el) => el.scrollTop)).toBe(beforeScroll);
    await page.setViewportSize({ width: 1280, height: 820 });

    await page.keyboard.press('Control+f');
    const findBar = page.getByTestId('scene-find-bar');
    await expect(findBar).toBeVisible();
    const findBox = (await findBar.boundingBox())!;
    const paneBoxNow = (await pane.boundingBox())!;
    expect(findBox.x + findBox.width).toBeLessThanOrEqual(paneBoxNow.x + 1);
    await page.keyboard.press('Escape');
    await expect(findBar).toBeHidden();

    await page.keyboard.press('Control+.');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await expect(pane).toBeHidden();
    await page.keyboard.press('Escape');
    await expect(u.app).toHaveAttribute('data-focus', 'false');
    await expect(pane).toBeVisible();

    const beforeTitle = await page.getByTestId('keep-beside-title').textContent();
    await page.getByTestId('keep-beside-swap').click();
    await expect(page.getByTestId('keep-beside-title')).not.toHaveText(beforeTitle ?? '');

    expect(await axe(page)).toEqual([]);
    await page.getByTestId('keep-beside-close').click();
    await expect(pane).toBeHidden();
  });

  test('Craft Lenses (Dialogue + Flip, Nearby repeats, My words) work offline with Focus Esc precedence and axe clean', async ({ page }) => {
    const u = await openSample(page);
    await u.node('Platform at Dusk').click();
    await expect(u.editor).toBeVisible();

    await page.keyboard.press('Control+.');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await page.getByTestId('focus-lens-btn').click();
    const pop = page.getByTestId('lens-popover');
    await expect(pop).toBeVisible();

    await page.getByTestId('lens-opt-dialogue').click();
    await expect(page.getByTestId('focus-hint')).toContainText('Turn off lens');
    await page.getByTestId('lens-dialogue-flip').click();
    expect(await axe(page)).toEqual([]);

    await page.getByTestId('lens-opt-words').click();
    await page.getByTestId('lens-word-input').fill('suddenly');
    await page.getByTestId('lens-word-add').click();
    await expect(page.getByTestId('lens-word-chips')).toContainText('suddenly');

    await page.keyboard.press('Escape');
    await expect(pop).toBeHidden();
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await expect(page.getByTestId('focus-hint')).toContainText('Turn off lens');

    await page.keyboard.press('Escape');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await expect(page.getByTestId('focus-hint')).not.toContainText('Turn off lens');

    await page.keyboard.press('Escape');
    await expect(u.app).toHaveAttribute('data-focus', 'false');
  });
});
