import { LANTERNS_BODY } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { diskFile, waitForIpc, ipcMark } from '../helpers/ipc';
import { caretAfter, lineText, openSample, openScene } from '../helpers/ui';

const SCENE = 'Lanterns on the Water';
const body = async (page: Parameters<typeof diskFile>[0]) =>
  (await diskFile(page, `/${SCENE}.md`))!.replace(/^---\n[\s\S]*?\n---\n/, '');

test.use({ mockConfig: { settings: { formattingMarks: 'active-line' } } });

test.beforeEach(async ({ page }) => {
  await openSample(page);
  await openScene(page, SCENE);
});

test('lines away from the caret show no markup characters', async ({ page }) => {
  expect(await lineText(page, 'seven')).toBe(
    "Mara counted the lanterns: seven, then eight, then nine none. The map in her pocket was Kai's old chart, soft as cloth along the folds.",
  );
  expect(await lineText(page, 'Somewhere')).toBe('The harbour smelled of salt and kerosene. Somewhere out there, a bell.');
  expect(await lineText(page, 'Every light')).toBe('Every light on the water is somebody waiting.');
  const bullet = page.locator('.cm-line', { hasText: 'a cup of cold tea' });
  await expect(bullet.locator('.cm-md-bullet')).toHaveCount(1);
  expect(await bullet.textContent()).not.toMatch(/^- /);
  const sceneBreak = page.locator('[data-testid="editor-host"] .cm-scene-break');
  await expect(sceneBreak).toHaveCount(1);
  expect(await sceneBreak.getAttribute('aria-label') ?? (await sceneBreak.getAttribute('title'))).toBeTruthy();
  for (const t of await page.locator('[data-testid="editor-host"] .cm-line').allTextContents()) {
    if (t.includes('The Harbour at Night')) continue;
    expect(t, 'markup leaked into an inactive line').not.toMatch(/\*\*|~~|\]\(|^#|^>/);
  }
});

test('the clicked word shows its markup as .cm-md-mark (only that construct, U10) and the caret stays on it', async ({ page }) => {
  const line = page.locator('[data-testid="editor-host"] .cm-line', { hasText: 'Mara counted' });
  const box = await line.evaluate((el) => {
    const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    for (let n = walker.nextNode(); n; n = walker.nextNode()) {
      const at = n.textContent!.indexOf('seven');
      if (at < 0) continue;
      const r = document.createRange();
      r.setStart(n, at + 2);
      r.setEnd(n, at + 3);
      const b = r.getBoundingClientRect();
      return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
    }
    throw new Error('no "seven"');
  });
  await page.mouse.click(box.x, box.y);
  await expect(line).toContainText('**seven**');
  await expect(line).toContainText("Kai's old chart");
  await expect(line).not.toContainText('](');
  await expect(line.locator('.cm-md-mark').first()).toBeVisible();
  expect(await lineText(page, 'The Harbour')).toBe('The Harbour at Night');

  await page.keyboard.type('Q');
  await expect(line).toContainText(/\*\*s\w*Q\w*n\*\*/);
  await page.keyboard.press('Control+z');
  await expect(line).toContainText('**seven**');
});

test('typed **x** hides once the caret leaves; Undo restores the exact bytes', async ({ page }) => {
  const u = await openScene(page, SCENE);
  await u.editor.click();
  await page.keyboard.press('Control+End');
  await page.keyboard.press('Enter');
  await page.keyboard.type('**x**');
  await expect(page.locator('[data-testid="editor-host"] .cm-line').filter({ hasText: /^\*\*x\*\*$/ })).toHaveCount(1);
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('ArrowUp');
  const typed = page.locator('[data-testid="editor-host"] .cm-line').filter({ hasText: /^x$/ });
  await expect(typed).toHaveCount(1);
  await expect.poll(() => body(page), { message: 'autosave of **x**' }).toBe(`${LANTERNS_BODY}\n**x**`);

  const mark = await ipcMark(page);
  for (let i = 0; i < 6; i++) await page.keyboard.press('Control+z');
  await expect(typed).toHaveCount(0);
  await waitForIpc(page, 'doc_write', { since: mark });
  await expect.poll(() => body(page)).toBe(LANTERNS_BODY);
});

test('a multi-line selection shows the markup on every line it touches', async ({ page }) => {
  await caretAfter(page, 'Somewhere');
  await page.keyboard.press('Shift+ArrowDown');
  await page.keyboard.press('Shift+ArrowDown');
  await expect(page.locator('[data-testid="editor-host"] .cm-line', { hasText: 'Somewhere' })).toContainText('*Somewhere*');
  await expect(page.locator('[data-testid="editor-host"] .cm-line', { hasText: 'seven' })).toContainText('**seven**');
  expect(await lineText(page, 'Every light')).toBe('Every light on the water is somebody waiting.');
});
