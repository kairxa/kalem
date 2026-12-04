import { expect, test } from '../fixtures';
import { mock } from '../helpers/ipc';
import { cmDoc, createScene, openSample, openWriting } from '../helpers/ui';

const PRESS = { delay: 15 };

test.describe('curly quotes', () => {
  test('quotes typed curl, one Ctrl+Z gives the straight one back, and the file has them', async ({ page }) => {
    const u = await openSample(page);
    await createScene(page, 'Quotes');
    await u.editor.click();
    await page.keyboard.type(`"Don't," she said. "I was going to--"`, PRESS);
    expect(await cmDoc(page)).toBe('“Don’t,” she said. “I was going to—”');
    await page.keyboard.type(' "', PRESS);
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).toBe('“Don’t,” she said. “I was going to—” "');
    await page.keyboard.press('Backspace');
    await page.keyboard.type('`say "hi"`', PRESS);
    const doc = '“Don’t,” she said. “I was going to—” `say "hi"`';
    expect(await cmDoc(page)).toBe(doc);
    await expect.poll(() => mock.body(page, 'Quotes'), { timeout: 6_000 }).toBe(doc);
  });

  test('off in Settings › Writing: quotes stay straight; the choice is saved on this device', async ({ page }) => {
    const u = await openSample(page);
    await createScene(page, 'Straight');
    await openWriting(page);
    const box = page.getByTestId('settings-smart-quotes');
    await expect(box).toBeChecked();
    await box.uncheck();
    await page.keyboard.press('Escape');
    await expect(u.settingsSheet).toBeHidden();
    await u.editor.click();
    await page.keyboard.type(`"It's"`, PRESS);
    expect(await cmDoc(page)).toBe(`"It's"`);
    await expect.poll(async () => (await mock.store(page)) as Record<string, unknown>).toMatchObject({ smartQuotes: false });
  });
});
