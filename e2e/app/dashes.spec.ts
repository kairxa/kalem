import { expect, test } from '../fixtures';
import { mock } from '../helpers/ipc';
import { cmDoc, createScene, openSample, openWriting } from '../helpers/ui';

const PRESS = { delay: 15 };

test.describe('smart dashes', () => {
  test('"--" typed becomes an em dash, one Ctrl+Z gives "--" back, a scene break stays', async ({ page }) => {
    const u = await openSample(page);
    await createScene(page, 'Dashes');
    await u.editor.click();
    await page.keyboard.type('She paused--then went on.', PRESS);
    expect(await cmDoc(page)).toBe('She paused—then went on.');
    await page.keyboard.type(' Wait--', PRESS);
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).toBe('She paused—then went on. Wait--');
    await page.keyboard.press('Backspace');
    await page.keyboard.press('Backspace');
    await page.keyboard.press('Enter');
    await page.keyboard.type('---', PRESS);
    expect(await cmDoc(page)).toBe('She paused—then went on. Wait\n\n---');
    await expect.poll(() => mock.body(page, 'Dashes'), { timeout: 6_000 }).toBe('She paused—then went on. Wait\n\n---');
  });

  test('off in Settings › Writing: "--" stays; the choice is saved on this device', async ({ page }) => {
    const u = await openSample(page);
    await createScene(page, 'No Dashes');
    await openWriting(page);
    const box = page.getByTestId('settings-smart-dashes');
    await expect(box).toBeChecked();
    await box.uncheck();
    await page.keyboard.press('Escape');
    await expect(u.settingsSheet).toBeHidden();
    await u.editor.click();
    await page.keyboard.type('A--B', PRESS);
    expect(await cmDoc(page)).toBe('A--B');
    await expect.poll(async () => (await mock.store(page)) as Record<string, unknown>).toMatchObject({ smartDashes: false });
  });
});
