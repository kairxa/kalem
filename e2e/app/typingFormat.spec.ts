import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { mock } from '../helpers/ipc';
import { cmDoc, openSample, sceneWith, setCaret, setFormattingMarks } from '../helpers/ui';

const TITLE = 'Typing';
const PRESS = { delay: 15 };

test.use({ mockConfig: { settings: { hintsSeen: ['bubble'] } } });

async function onDisk(page: Page, body: string) {
  await expect.poll(() => mock.body(page, TITLE), { timeout: 6_000, message: 'the body on disk' }).toBe(body);
}

const shown = (page: Page) => page.locator('[data-testid="editor-host"] .cm-content').innerText();

const caretTransform = (page: Page) =>
  page.evaluate(() => {
    const c = document.querySelector('[data-testid="editor-host"] .cm-cursor');
    return c ? getComputedStyle(c).transform : null;
  });

const editorRoot = (page: Page) => page.locator('[data-testid="editor-host"] .cm-editor');

for (const mode of ['never', 'active-line'] as const) {
  test.describe(`formatting marks: ${mode}`, () => {
    test('Ctrl+I at a bare caret slants the caret; typing is italic; Ctrl+I again stops it', async ({ page }) => {
      const u = await openSample(page);
      await sceneWith(page, TITLE, 'She said');
      await setFormattingMarks(page, mode);
      await setCaret(page, 8);
      await expect(u.editor).toBeFocused();
      await page.keyboard.press('Control+i');
      expect(await cmDoc(page)).toBe('She said');
      await expect(editorRoot(page)).toHaveAttribute('data-typing', 'italic');
      expect(await caretTransform(page)).not.toBe('none');
      await page.keyboard.type(' soft', PRESS);
      expect(await cmDoc(page)).toBe('She said *soft*');
      await expect(page.locator('[data-testid="editor-host"] .cm-md-em')).toHaveText(mode === 'never' ? 'soft' : '*soft*');
      await page.keyboard.press('Control+i');
      await expect(editorRoot(page)).not.toHaveAttribute('data-typing', /italic/);
      expect(await caretTransform(page)).toBe('none');
      await page.keyboard.type(' rain.', PRESS);
      expect(await cmDoc(page)).toBe('She said *soft* rain.');
      await onDisk(page, 'She said *soft* rain.');
      if (mode === 'never') expect(await shown(page)).toBe('She said soft rain.');
    });
  });
}

test.describe('formatting marks: never', () => {
  test('no `*` shows at any point while typing an italic phrase with a space in it', async ({ page }) => {
    const u = await openSample(page);
    await sceneWith(page, TITLE, 'Then');
    await setFormattingMarks(page, 'never');
    await setCaret(page, 4);
    await expect(u.editor).toBeFocused();
    await page.keyboard.type(' ', PRESS);
    await page.keyboard.press('Control+i');
    for (const ch of 'she sang') {
      await page.keyboard.type(ch);
      expect(await shown(page)).not.toContain('*');
    }
    expect(await cmDoc(page)).toBe('Then *she sang*');
    await onDisk(page, 'Then *she sang*');
  });

  test('Ctrl+B on an empty line writes no scene break; typing gives **Bold**', async ({ page }) => {
    const u = await openSample(page);
    await sceneWith(page, TITLE, 'One\n\n');
    await setFormattingMarks(page, 'never');
    await setCaret(page, 5);
    await expect(u.editor).toBeFocused();
    await page.keyboard.press('Control+b');
    expect(await cmDoc(page)).toBe('One\n\n');
    await expect(page.locator('[data-testid="editor-host"] .cm-scene-break')).toHaveCount(0);
    await expect(editorRoot(page)).toHaveAttribute('data-typing', 'bold');
    await page.keyboard.type('Bold', PRESS);
    expect(await cmDoc(page)).toBe('One\n\n**Bold**');
    await onDisk(page, 'One\n\n**Bold**');
    expect(await shown(page)).not.toContain('*');
  });

  test('one Ctrl+Z takes the typed word and its marks back', async ({ page }) => {
    const u = await openSample(page);
    await sceneWith(page, TITLE, 'Go ');
    await setFormattingMarks(page, 'never');
    await setCaret(page, 3);
    await expect(u.editor).toBeFocused();
    await page.keyboard.press('Control+b');
    await page.keyboard.type('now', PRESS);
    expect(await cmDoc(page)).toBe('Go **now**');
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).toBe('Go ');
    await onDisk(page, 'Go ');
  });
});
