import AxeBuilder from '@axe-core/playwright';
import { expect, test } from '../fixtures';
import { openSample, openScene, openSettings } from '../helpers/ui';

test('Quick Switcher opens with Ctrl+P, jumps to scenes and commands, switches modes, and passes axe', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');

  await page.keyboard.press('Control+p');
  const dialog = page.getByTestId('quick-switcher');
  const input = page.getByTestId('quick-switcher-input');
  await expect(dialog).toBeVisible();
  await expect(input).toBeFocused();

  const axe = await new AxeBuilder({ page }).include('[data-testid="quick-switcher"]').analyze();
  expect(axe.violations).toEqual([]);

  await input.fill('xyzzy-no-match');
  await expect(page.getByTestId('quick-switcher-empty')).toBeVisible();
  await expect(input).not.toHaveAttribute('aria-activedescendant');

  await page.keyboard.press('Control+Shift+p');
  await expect(input).toHaveValue('>');
  const firstItem = page.getByTestId('quick-switcher-item').first();
  await expect(firstItem).toHaveAttribute('data-kind', 'command');

  await page.keyboard.press('Control+Shift+p');
  await expect(dialog).toBeHidden();

  await page.keyboard.press('Control+p');
  await expect(dialog).toBeVisible();
  await input.fill('Lanterns on the Water');
  await page.keyboard.press('Enter');
  await expect(dialog).toBeHidden();
  await expect(u.sceneTitle).toHaveText('Lanterns on the Water');

  await openSettings(page, 'general');
  await page.keyboard.press('Control+p');
  await expect(dialog).toBeHidden();
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('settings-dialog')).toBeHidden();

  await page.keyboard.press('Control+p');
  await expect(dialog).toBeVisible();
  await page.evaluate(() => {
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'p', code: 'KeyP', ctrlKey: true, repeat: true, bubbles: true, cancelable: true }));
  });
  await expect(dialog).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();

  await page.keyboard.press('Control+Shift+p');
  await input.fill('>Outliner');
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('outliner-row').first()).toBeVisible();
});
