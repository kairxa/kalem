import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import {
  ILLUSTRATED_CAPTION,
  LANTERNS_ASSET,
  MISSING_ASSET,
  MOCK_IMAGES,
  caretLineText,
  columnWidth,
  contentLineHeight,
  dragOverFiles,
  dropFiles,
  fileOf,
  paragraphAt,
  pasteFiles,
  pasteText,
  rectOf,
  relativeAsset,
  sceneBody,
} from '../helpers/images';
import { callsSince, ipcCalls, ipcMark, mock, nodeIn, readIpcLog, waitForIpc } from '../helpers/ipc';
import { openSample, openScene, pointOfText, sceneWith, setCaret, ui } from '../helpers/ui';

const SCENE = 'Lanterns on the Water';
const AUTOSAVE_WAIT = 3_000;
const PRESS = { delay: 15 };

test.use({ mockConfig: { seed: 'illustrated', settings: { hintsSeen: ['bubble'] } } });

const CAPTION_LINE = `![${ILLUSTRATED_CAPTION}](../../../${LANTERNS_ASSET})`;
const MISSING_LINE = `![](../../../${MISSING_ASSET})`;

async function openLanterns(page: Page) {
  await openSample(page);
  const u = await openScene(page, SCENE);
  await expect(u.image.widget).toHaveCount(2);
  return u;
}

const onDisk = (page: Page, body: string) => expect.poll(() => mock.body(page, SCENE), { timeout: 6_000, message: 'the scene on disk' }).toBe(body);

const seedBody = (page: Page) => sceneBody(page, SCENE);

const lanterns = (page: Page) => ui(page).image.widget.nth(0);
const gone = (page: Page) => ui(page).image.widget.nth(1);

test.describe('the widget (#5)', () => {
  test.use({ mockConfig: { seed: 'illustrated', settings: { hintsSeen: ['bubble'], formattingMarks: 'active-line' } } });
  test('draws the lanterns image with its caption, at the column width and 16:9, no taller than 60% of the window', async ({ page }) => {
    const u = await openLanterns(page);
    const fig = lanterns(page);
    await expect(fig).toHaveAttribute('data-asset', /^_assets\/lanterns-[0-9a-f]{12}\.png$/);
    await expect(fig).toHaveAttribute('data-asset', LANTERNS_ASSET);
    await expect(fig).toHaveAttribute('data-state', 'loaded');
    await expect(fig).toHaveAttribute('data-selected', 'false');
    const img = fig.getByTestId('editor-image-img');
    await expect(img).toHaveAttribute('src', /^data:image\/png/);
    await expect(img).toHaveJSProperty('naturalWidth', 1600);
    await expect(fig.getByTestId('editor-image-caption')).toHaveText(ILLUSTRATED_CAPTION);
    const column = await columnWidth(page);
    const box = await rectOf(img);
    expect(Math.abs(box.width - column), `img ${box.width} vs column ${column}`).toBeLessThanOrEqual(1);
    expect(Math.abs(box.height - (box.width * 9) / 16)).toBeLessThanOrEqual(1);
    expect(box.height).toBeLessThanOrEqual(0.6 * 900);
    await expect(u.image.missing).toHaveCount(1);
  });

  test('draws a pasted 64 × 48 image at its own size, not stretched to the column', async ({ page }) => {
    await openLanterns(page);
    const body = await seedBody(page);
    await setCaret(page, paragraphAt(body, 0).end);
    await pasteFiles(page, [fileOf('small')]);
    const small = page.locator('[data-testid="editor-image"][data-asset^="_assets/small-"]');
    await expect(small.first()).toHaveAttribute('data-state', 'loaded');
    const box = await rectOf(small.first().getByTestId('editor-image-img'));
    expect(Math.abs(box.width - 64)).toBeLessThanOrEqual(0.5);
    expect(Math.abs(box.height - 48)).toBeLessThanOrEqual(0.5);
  });

  test('a tall 400 × 2000 scan is capped at 60% of the window, narrower than the column, its aspect kept', async ({ page }) => {
    await openLanterns(page);
    const body = await seedBody(page);
    await setCaret(page, paragraphAt(body, 0).end);
    await pasteFiles(page, [fileOf('tall')]);
    const tall = page.locator('[data-testid="editor-image"][data-asset^="_assets/tall-"]').first();
    await expect(tall).toHaveAttribute('data-state', 'loaded');
    const img = tall.getByTestId('editor-image-img');
    await expect(img).toHaveJSProperty('naturalHeight', 2000);
    const box = await rectOf(img);
    const vh = await page.evaluate(() => window.innerHeight);
    const column = await columnWidth(page);
    expect(box.height, `height ${box.height} vs 60vh ${0.6 * vh}`).toBeLessThanOrEqual(0.6 * vh + 1);
    expect(box.height).toBeGreaterThanOrEqual(0.6 * vh - 1);
    expect(box.width).toBeLessThan(column);
    expect(Math.abs(box.width - (box.height * 400) / 2000), `width ${box.width} for height ${box.height}`).toBeLessThanOrEqual(1);
  });

  test('active-line: the source shows above the image on the caret line and the image does not move or shrink', async ({ page }) => {
    const u = await openLanterns(page);
    const body = await seedBody(page);
    expect(body.split('\n\n')[2]).toBe(CAPTION_LINE);
    expect(body.split('\n\n')[7]).toBe(MISSING_LINE);
    await u.line('She didn’t turn.').first().click();
    const firstLine = u.lines.first();
    const before = { fig: await rectOf(lanterns(page)), img: await rectOf(lanterns(page).getByTestId('editor-image-img')), line: await rectOf(firstLine) };
    await expect(page.locator('.cm-content')).not.toContainText('![Lanterns');
    for (let i = 0; i < 6 && !(await caretLineText(page)).startsWith('![Lanterns'); i++) await page.keyboard.press('ArrowUp');
    expect(await caretLineText(page)).toBe(CAPTION_LINE);
    await expect(u.line('![Lanterns')).toBeVisible();
    const after = { fig: await rectOf(lanterns(page)), img: await rectOf(lanterns(page).getByTestId('editor-image-img')), line: await rectOf(firstLine) };
    expect(Math.abs(after.img.height - before.img.height)).toBeLessThanOrEqual(1);
    expect(Math.abs(after.img.width - before.img.width)).toBeLessThanOrEqual(1);
    const lh = await contentLineHeight(page);
    const moved = after.fig.top - after.line.top - (before.fig.top - before.line.top);
    expect(Math.abs(moved - lh), `figure moved ${moved}, one text line is ${lh}`).toBeLessThanOrEqual(2);
    await expect(lanterns(page)).toHaveAttribute('data-state', 'loaded');
  });

  test('a click on the image selects it (active-line)', async ({ page }) => {
    await openLanterns(page);
    await lanterns(page).getByTestId('editor-image-img').click();
    await expect(lanterns(page)).toHaveAttribute('data-selected', 'true');
  });

  test('a click back on the caret\'s own place lets go of the image: the next Backspace deletes one letter, not the image', async ({ page }) => {
    const u = await openLanterns(page);
    const body = await seedBody(page);
    const end = paragraphAt(body, 0).end;
    await setCaret(page, end);
    await expect
      .poll(() =>
        page.evaluate((pos) => {
          type View = { coordsAtPos(p: number): { left: number; top: number } | null };
          const view = (document.querySelector('[data-testid="editor-host"] .cm-content') as unknown as { cmTile: { root: { view: View } } }).cmTile.root.view;
          const at = view.coordsAtPos(pos);
          const r = document.querySelector('.cm-cursor-primary')?.getBoundingClientRect();
          return !!at && !!r && Math.abs(r.left - at.left) < 2 && Math.abs(r.top - at.top) < 4;
        }, end),
      )
      .toBe(true);
    const caret = (await page.locator('.cm-cursor-primary').boundingBox())!;
    await lanterns(page).getByTestId('editor-image-img').click();
    await expect(lanterns(page)).toHaveAttribute('data-selected', 'true');
    await page.mouse.click(caret.x + 1, caret.y + caret.height / 2);
    await expect(lanterns(page)).toHaveAttribute('data-selected', 'false');
    await page.keyboard.press('Backspace');
    await onDisk(page, body.slice(0, end - 1) + body.slice(end));
    await expect(u.image.widget).toHaveCount(2);
  });

  test('a paragraph with an image inside it keeps its source and gets no figure', async ({ page }) => {
    const u = await openLanterns(page);
    const body = await seedBody(page);
    const id = (await mock.findId(page, SCENE))!;
    const parts = body.split('\n\n');
    parts.splice(1, 0, `Text ![x](../../../${LANTERNS_ASSET}) more.`);
    await mock.externalEdit(page, id, parts.join('\n\n'));
    await expect(u.line('Text ![x](')).toBeVisible();
    await expect(u.image.widget).toHaveCount(2);
  });

  test('opening and scrolling alone send no doc_write', async ({ page }) => {
    const u = await openLanterns(page);
    const mark = await ipcMark(page);
    await u.editor.hover();
    await page.mouse.wheel(0, 700);
    await page.mouse.wheel(0, -700);
    await page.waitForTimeout(AUTOSAVE_WAIT);
    expect(await callsSince(page, 'doc_write', mark)).toEqual([]);
    expect(await mock.body(page, SCENE)).toBe(await seedBody(page));
  });
});

test.describe('the widget, never mode (#5)', () => {
  test.use({ mockConfig: { seed: 'illustrated', settings: { hintsSeen: ['bubble'], formattingMarks: 'never' } } });

  test('shows no Markdown for the image; ArrowDown and ArrowUp pass it in one press each', async ({ page }) => {
    await openLanterns(page);
    const body = await seedBody(page);
    await expect(page.locator('.cm-content')).not.toContainText('](');
    await setCaret(page, paragraphAt(body, 1).end);
    await page.keyboard.press('ArrowDown');
    expect(await caretLineText(page)).toMatch(/^“You’re holding it wrong/);
    await page.keyboard.press('ArrowUp');
    expect(await caretLineText(page)).toMatch(/^Below her, the harbour/);
  });

  test('Backspace after the image selects it, a second Backspace removes it with one blank line, one Ctrl+Z gives it back', async ({ page }) => {
    await openLanterns(page);
    const body = await seedBody(page);
    const mark = await ipcMark(page);
    await setCaret(page, paragraphAt(body, 3).start);
    await expect(page.getByTestId('editor-host').locator('.cm-content')).toBeFocused();
    await page.keyboard.press('Backspace');
    await expect(lanterns(page)).toHaveAttribute('data-selected', 'true');
    await page.waitForTimeout(AUTOSAVE_WAIT);
    expect(await callsSince(page, 'doc_write', mark)).toEqual([]);
    expect(await mock.body(page, SCENE)).toBe(body);
    await page.keyboard.press('Backspace');
    const parts = body.split('\n\n');
    parts.splice(2, 1);
    await onDisk(page, parts.join('\n\n'));
    await expect(ui(page).image.widget).toHaveCount(1);
    await page.keyboard.press('Control+z');
    await onDisk(page, body);
    await expect(ui(page).image.widget).toHaveCount(2);
  });

  test('a click on the image selects it', async ({ page }) => {
    await openLanterns(page);
    await lanterns(page).getByTestId('editor-image-img').click();
    await expect(lanterns(page)).toHaveAttribute('data-selected', 'true');
  });
});

test.describe('missing, outside, broken (#6)', () => {
  test('a file that is not in _assets shows the placeholder at once and is never requested', async ({ page }) => {
    const u = await openLanterns(page);
    const fig = gone(page);
    await expect(fig).toHaveAttribute('data-asset', MISSING_ASSET);
    await expect(fig).toHaveAttribute('data-state', 'missing');
    await expect(fig.getByTestId('editor-image-img')).toHaveCount(0);
    await expect(u.image.missing).toContainText('Image not found');
    await expect(u.image.missing).toContainText('gone-000000000000.png');
    const calls = await mock.assetSrcCalls(page);
    expect(calls).toContain(LANTERNS_ASSET);
    expect(calls.filter((c) => c.includes('gone-000000000000'))).toEqual([]);
  });

  test('a remote URL and an absolute path show "Not in this project" and are never fetched', async ({ page }) => {
    const u = await openLanterns(page);
    const requested: string[] = [];
    page.on('request', (r) => requested.push(r.url()));
    const body = await seedBody(page);
    const id = (await mock.findId(page, SCENE))!;
    const parts = body.split('\n\n');
    parts.splice(1, 0, '![](https://example.com/x.png)', '![](/etc/x.png)');
    await mock.externalEdit(page, id, parts.join('\n\n'));
    const outside = u.image.widget.and(page.locator('[data-state="outside"]'));
    await expect(outside).toHaveCount(2);
    for (const fig of await outside.all()) {
      await expect(fig.getByTestId('editor-image-missing')).toContainText('Not in this project');
      await expect(fig.getByTestId('editor-image-img')).toHaveCount(0);
    }
    expect(requested.filter((r) => r.includes('example.com'))).toEqual([]);
    const calls = await mock.assetSrcCalls(page);
    expect(calls.filter((c) => c.includes('example.com') || c.includes('/etc/'))).toEqual([]);
  });

  test('an image that does not decode falls back to the placeholder with no console error', async ({ page }) => {
    await openSample(page);
    await mock.corruptAsset(page, LANTERNS_ASSET);
    const u = await openScene(page, SCENE);
    await expect(u.image.widget).toHaveCount(2);
    await expect(lanterns(page)).toHaveAttribute('data-state', 'error', { timeout: 2_000 });
    await expect(lanterns(page).getByTestId('editor-image-missing')).toBeVisible({ timeout: 2_000 });
  });

  test('a file that arrives swaps the placeholder for the image within a second; removing it brings the placeholder back', async ({ page }) => {
    await openLanterns(page);
    await gone(page).scrollIntoViewIfNeeded();
    await expect(gone(page)).toHaveAttribute('data-state', 'missing');
    const t0 = Date.now();
    await mock.externalAsset(page, MISSING_ASSET, MOCK_IMAGES.small);
    await expect(gone(page)).toHaveAttribute('data-state', 'loaded', { timeout: 3_000 });
    expect(Date.now() - t0).toBeLessThan(1000);
    await expect(gone(page).getByTestId('editor-image-img')).toHaveJSProperty('naturalWidth', 64);
    await mock.externalAsset(page, MISSING_ASSET, null);
    await expect(gone(page)).toHaveAttribute('data-state', 'missing');
  });

  test('a scene that is not on the desk picks the arrived file up when it is shown again', async ({ page }) => {
    await openLanterns(page);
    await openScene(page, 'Platform at Dusk');
    await mock.externalAsset(page, MISSING_ASSET, MOCK_IMAGES.small);
    await openScene(page, SCENE);
    await expect(gone(page)).toHaveAttribute('data-state', 'loaded');
  });
});

test.describe('the caption (#7)', () => {
  for (const marks of ['active-line', 'never'] as const) {
    test.describe(marks, () => {
      test.use({ mockConfig: { seed: 'illustrated', settings: { hintsSeen: ['bubble'], formattingMarks: marks } } });

      test('a click opens the input with the caption selected; typing replaces it; Enter writes the escaped alt as one undo step and returns to the text', async ({ page }) => {
        const u = await openLanterns(page);
        const body = await seedBody(page);
        await lanterns(page).getByTestId('editor-image-caption').click();
        await expect(u.image.captionInput).toBeFocused();
        await expect(u.image.captionInput).toHaveValue(ILLUSTRATED_CAPTION);
        expect(await u.image.captionInput.evaluate((el: HTMLInputElement) => [el.selectionStart, el.selectionEnd])).toEqual([0, ILLUSTRATED_CAPTION.length]);
        await expect(u.format.bubble).toBeHidden();
        await page.keyboard.type('Lanterns [at] dusk', PRESS);
        await expect(u.image.captionInput).toHaveValue('Lanterns [at] dusk');
        await expect(u.format.bubble).toBeHidden();
        await page.keyboard.press('Enter');
        const changed = body.replace(CAPTION_LINE, `![Lanterns \\[at\\] dusk](../../../${LANTERNS_ASSET})`);
        await onDisk(page, changed);
        await expect(u.image.captionInput).toHaveCount(0);
        expect(await page.evaluate(() => !!document.activeElement?.closest('.cm-content'))).toBe(true);
        await page.keyboard.press('Control+z');
        await onDisk(page, body);
      });

      test('Escape cancels: the bytes stay and nothing is written', async ({ page }) => {
        const u = await openLanterns(page);
        const body = await seedBody(page);
        const mark = await ipcMark(page);
        await lanterns(page).getByTestId('editor-image-caption').click();
        await expect(u.image.captionInput).toBeFocused();
        await page.keyboard.type('xyz', PRESS);
        await page.keyboard.press('Escape');
        await expect(u.image.captionInput).toHaveCount(0);
        await expect(lanterns(page).getByTestId('editor-image-caption')).toHaveText(ILLUSTRATED_CAPTION);
        await page.waitForTimeout(AUTOSAVE_WAIT);
        expect(await callsSince(page, 'doc_write', mark)).toEqual([]);
        expect(await mock.body(page, SCENE)).toBe(body);
      });

      test('leaving the input for a paragraph commits what was typed', async ({ page }) => {
        const u = await openLanterns(page);
        const body = await seedBody(page);
        await lanterns(page).getByTestId('editor-image-caption').click();
        await page.keyboard.type('Dusk', PRESS);
        await u.line('She didn’t turn.').first().click();
        await onDisk(page, body.replace(CAPTION_LINE, `![Dusk](../../../${LANTERNS_ASSET})`));
      });

      test('clearing the caption writes an empty alt and the placeholder text shows', async ({ page }) => {
        const u = await openLanterns(page);
        const body = await seedBody(page);
        await lanterns(page).getByTestId('editor-image-caption').click();
        await page.keyboard.press('Backspace');
        await page.keyboard.press('Enter');
        await onDisk(page, body.replace(CAPTION_LINE, `![](../../../${LANTERNS_ASSET})`));
        await expect(lanterns(page).getByTestId('editor-image-caption')).toHaveText('Add a caption');
        await expect(u.image.captionInput).toHaveCount(0);
      });

      test('Enter on the focused caption button opens the input (keyboard only)', async ({ page }) => {
        const u = await openLanterns(page);
        await lanterns(page).getByTestId('editor-image-caption').focus();
        await page.keyboard.press('Enter');
        await expect(u.image.captionInput).toBeFocused();
      });
    });
  }

  test('an empty caption shows "Add a caption" in the dim ink (--ink-3)', async ({ page }) => {
    await openLanterns(page);
    const caption = gone(page).getByTestId('editor-image-caption');
    await expect(caption).toHaveText('Add a caption');
    const [actual, wanted] = await caption.evaluate((el) => {
      const probe = document.createElement('span');
      probe.style.color = 'var(--ink-3)';
      document.body.append(probe);
      const want = getComputedStyle(probe).color;
      probe.remove();
      return [getComputedStyle(el).color, want];
    });
    expect(actual).toBe(wanted);
    const ink2 = await caption.evaluate(() => {
      const probe = document.createElement('span');
      probe.style.color = 'var(--ink)';
      document.body.append(probe);
      const c = getComputedStyle(probe).color;
      probe.remove();
      return c;
    });
    expect(actual, 'the dim ink differs from the full ink').not.toBe(ink2);
  });
});

test.describe('Insert image from the menus (#8)', () => {
  test.use({ mockConfig: { seed: 'mockup', settings: { hintsSeen: ['bubble'] } } });
  const PICKED = '/host/pics/Lantern Festival.png';

  async function setup(page: Page, title = 'Platform at Dusk') {
    await openSample(page);
    await mock.hostFile(page, PICKED, MOCK_IMAGES.lanterns);
    await mock.dialog(page, PICKED);
    const u = await openScene(page, title);
    const body = (await mock.body(page, title))!;
    return { u, body };
  }

  const insertViaEditorMenu = async (page: Page) => {
    await page.keyboard.press('Shift+F10');
    await expect(ui(page).format.editorMenu).toBeVisible();
    await ui(page).image.editorMenuItem.click();
  };

  test('asks the dialog (image filter, a file not a folder), imports the file, then writes the image paragraph after the caret paragraph', async ({ page }) => {
    const { u, body } = await setup(page);
    const node = nodeIn(await mock.tree(page), 'Platform at Dusk');
    expect(node.path.split('/').length - 1).toBe(3);
    const p1 = paragraphAt(body, 0);
    await setCaret(page, p1.start + 10);
    const mark = await ipcMark(page);
    await insertViaEditorMenu(page);
    await waitForIpc(page, 'doc_write', { since: mark });
    const assets = await mock.assets(page);
    const added = assets.find((a) => a.path.startsWith('_assets/lantern-festival-'));
    expect(added, 'the imported file is in _assets').toBeDefined();
    expect(added!.path).toMatch(/^_assets\/lantern-festival-[0-9a-f]{12}\.png$/);
    const ref = relativeAsset(node.path, added!.path);
    expect(ref).toBe(`../../../${added!.path}`);
    await expect.poll(() => mock.body(page, 'Platform at Dusk')).toBe(`${body.slice(0, p1.end)}\n\n![](${ref})${body.slice(p1.end)}`);
    const order = (await readIpcLog(page))
      .slice(mark)
      .filter((e) => e.type === 'invoke' && ['plugin:dialog|open', 'asset_import', 'doc_write'].includes(e.cmd))
      .map((e) => e.cmd);
    expect(order).toEqual(['plugin:dialog|open', 'asset_import', 'doc_write']);
    const dialogArgs = (await ipcCalls(page, 'plugin:dialog|open')).at(-1)!.args as { options?: { filters?: { extensions: string[] }[]; directory?: boolean }; filters?: { extensions: string[] }[]; directory?: boolean };
    const opts = dialogArgs.options ?? dialogArgs;
    expect(opts.filters?.[0].extensions).toEqual(['png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'tif', 'tiff']);
    expect(opts.directory).not.toBe(true);
    expect((await ipcCalls(page, 'asset_import')).at(-1)!.args).toEqual({ path: PICKED });
    await expect(u.image.captionInput).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(u.image.captionInput).toHaveCount(0);
    await page.keyboard.press('Control+z');
    await expect.poll(() => mock.body(page, 'Platform at Dusk')).toBe(body);
    expect((await mock.assets(page)).map((a) => a.path)).toContain(added!.path);
  });

  test('works from the Format menu too, and writes ../_assets/ for a scene directly in the manuscript', async ({ page }) => {
    await openSample(page);
    await mock.hostFile(page, PICKED, MOCK_IMAGES.lanterns);
    await mock.dialog(page, PICKED);
    const u = await sceneWith(page, 'Rooted', 'Alpha.\n\nBeta.\n', 'Manuscript');
    expect(nodeIn(await mock.tree(page), 'Rooted').path.split('/').length - 1).toBe(1);
    await setCaret(page, 3);
    await u.format.menuOpen.click();
    await expect(u.format.menu).toBeVisible();
    await u.format.menuItem('image').click();
    await expect.poll(async () => (await mock.assets(page)).length).toBe(1);
    const asset = (await mock.assets(page)).find((a) => a.path.startsWith('_assets/lantern-festival-'))!;
    await expect.poll(() => mock.body(page, 'Rooted')).toBe(`Alpha.\n\n![](../${asset.path})\n\nBeta.\n`);
  });

  test('a scene two folders deep (a top-level folder) writes ../../_assets/', async ({ page }) => {
    await openSample(page);
    await mock.hostFile(page, PICKED, MOCK_IMAGES.lanterns);
    await mock.dialog(page, PICKED);
    const u = await sceneWith(page, 'Two deep', 'Alpha.\n', 'Part One: Low Tide');
    await setCaret(page, 3);
    await page.keyboard.press('Shift+F10');
    await u.image.editorMenuItem.click();
    await expect.poll(async () => (await mock.assets(page)).length).toBe(1);
    const asset = (await mock.assets(page))[0];
    await expect.poll(() => mock.body(page, 'Two deep')).toBe(`Alpha.\n\n![](../../${asset.path})\n`);
  });

  test('a CRLF scene stays CRLF', async ({ page }) => {
    await openSample(page);
    await mock.hostFile(page, PICKED, MOCK_IMAGES.lanterns);
    await mock.dialog(page, PICKED);
    await sceneWith(page, 'Crlf', 'A\r\n\r\nB\r\n');
    await setCaret(page, 1);
    await insertViaEditorMenu(page);
    await expect.poll(async () => (await mock.assets(page)).length).toBe(1);
    const asset = (await mock.assets(page))[0];
    await expect.poll(() => mock.body(page, 'Crlf')).toBe(`A\r\n\r\n![](../../../${asset.path})\r\n\r\nB\r\n`);
  });

  test('the exact bytes for a caret in an empty paragraph, at the end of the text and in an empty scene', async ({ page }) => {
    await openSample(page);
    const cases: [string, string, number, (ref: string) => string][] = [
      ['Empty para', 'A\n\n\n\nB\n', 3, (r) => `A\n\n![](${r})\n\nB\n`],
      ['At end', 'A', 1, (r) => `A\n\n![](${r})`],
      ['Empty scene', '', 0, (r) => `![](${r})`],
    ];
    for (const [title, start, caret, want] of cases) {
      await mock.hostFile(page, PICKED, MOCK_IMAGES.lanterns);
      await mock.dialog(page, PICKED);
      await sceneWith(page, title, start);
      await setCaret(page, caret);
      await insertViaEditorMenu(page);
      await expect.poll(async () => (await mock.assets(page)).length).toBe(1);
      const a = (await mock.assets(page))[0];
      await expect.poll(() => mock.body(page, title), { message: title }).toBe(want(`../../../${a.path}`));
    }
  });

  test('a cancelled dialog does nothing', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
    const body = (await mock.body(page, 'Platform at Dusk'))!;
    await mock.dialog(page, null);
    await setCaret(page, 5);
    const mark = await ipcMark(page);
    await page.keyboard.press('Shift+F10');
    await ui(page).image.editorMenuItem.click();
    await page.waitForTimeout(500);
    expect(await ipcCalls(page, 'asset_import')).toEqual([]);
    expect(await callsSince(page, 'doc_write', mark)).toEqual([]);
    expect(await mock.body(page, 'Platform at Dusk')).toBe(body);
  });

  test('a file Kalem cannot use shows one error toast and changes nothing', async ({ page, guard }) => {
    guard.allow(/asset_import rejected/);
    guard.allow(/Kalem can't use this image/);
    await openSample(page);
    await mock.hostFile(page, '/host/drawing.svg', MOCK_IMAGES.drawing);
    await mock.dialog(page, '/host/drawing.svg');
    const u = await openScene(page, 'Platform at Dusk');
    const body = (await mock.body(page, 'Platform at Dusk'))!;
    await setCaret(page, 5);
    await insertViaEditorMenu(page);
    const toast = page.locator('[data-testid="toast"][data-kind="error"]');
    await expect(toast).toHaveCount(1);
    await expect(toast).toContainText("Kalem can't use this image");
    await page.waitForTimeout(AUTOSAVE_WAIT);
    expect(await mock.body(page, 'Platform at Dusk')).toBe(body);
    await expect(u.image.widget).toHaveCount(0);
    await expect(toast).toHaveCount(1);
  });

  test('a large file gets an info toast about history', async ({ page }) => {
    await openSample(page);
    await mock.hostFile(page, '/host/big.png', MOCK_IMAGES.wide, { large: true });
    await mock.dialog(page, '/host/big.png');
    await openScene(page, 'Platform at Dusk');
    await setCaret(page, 5);
    await insertViaEditorMenu(page);
    await expect(page.locator('[data-testid="toast"][data-kind="info"]')).toContainText(/history/i);
  });

  test('Insert image ends the insert group of the editor menu and of the Format menu (after Create Codex entry, Comment, Footnote), and is not in the bubble', async ({ page }) => {
    const { u } = await setup(page);
    await setCaret(page, 5);
    await page.keyboard.press('Shift+F10');
    await expect(u.format.editorMenu).toBeVisible();
    const ids = (sel: string) => page.locator(sel).evaluateAll((els) => els.map((e) => e.getAttribute('data-testid')));
    const INSERT = ['create-entry', 'comment', 'footnote', 'furigana', 'image', 'thesaurus'];
    const editorIds = await ids('[data-testid="editor-menu"] [data-testid^="editor-menu-"]');
    const edIdx = editorIds.indexOf('editor-menu-create-entry');
    expect(editorIds.slice(edIdx, edIdx + INSERT.length)).toEqual(INSERT.map((id) => `editor-menu-${id}`));
    await page.keyboard.press('Escape');
    await u.format.menuOpen.click();
    const formatIds = await ids('[data-testid="format-menu"] [data-testid^="format-menu-"]');
    const fmtIdx = formatIds.indexOf('format-menu-create-entry');
    expect(formatIds.slice(fmtIdx, fmtIdx + INSERT.length)).toEqual(INSERT.map((id) => `format-menu-${id}`));
    await page.keyboard.press('Escape');
    await page.getByTestId('editor-host').locator('.cm-content').focus();
    await page.keyboard.press('Control+a');
    await expect(u.format.bubble).toBeVisible();
    await expect(u.format.btn('image')).toHaveCount(0);
  });
});

test.describe('paste and drop (#9)', () => {
  test.use({ mockConfig: { seed: 'mockup', settings: { hintsSeen: ['bubble'] } } });

  async function open(page: Page) {
    await openSample(page);
    const u = await openScene(page, SCENE);
    const body = (await mock.body(page, SCENE))!;
    return { u, body };
  }
  const withImages = (body: string, after: number, refs: string[]) => {
    const parts = body.split('\n\n');
    parts.splice(after + 1, 0, ...refs.map((r) => `![](${r})`));
    return parts.join('\n\n');
  };
  const pathOf = async (page: Page, prefix: string) => (await mock.assets(page)).find((a) => a.path.startsWith(`_assets/${prefix}-`))!.path;

  test('pasting an image file calls asset_add once with its name and bytes and inserts the paragraph after the caret paragraph', async ({ page }) => {
    const { u, body } = await open(page);
    await setCaret(page, paragraphAt(body, 0).end - 5);
    await pasteFiles(page, [fileOf('lanterns', { name: 'Lanterns.png' })]);
    await expect.poll(async () => (await mock.assets(page)).length).toBe(1);
    const calls = await ipcCalls(page, 'asset_add');
    expect(calls).toHaveLength(1);
    const args = calls[0].args as { name: string; data: string };
    expect(args.name).toBe('Lanterns.png');
    expect(args.data.length).toBe(MOCK_IMAGES.lanterns.b64.length);
    expect(args.data).toBe(MOCK_IMAGES.lanterns.b64);
    const path = await pathOf(page, 'lanterns');
    await expect.poll(() => mock.body(page, SCENE)).toBe(withImages(body, 0, [`../../../${path}`]));
    await expect(u.image.widget).toHaveCount(1);
  });

  test('a clipboard image with no name is called pasted-image.png', async ({ page }) => {
    const { body } = await open(page);
    await setCaret(page, paragraphAt(body, 0).end);
    await pasteFiles(page, [fileOf('small', { name: '', type: 'image/png' })]);
    await waitForIpc(page, 'asset_add');
    expect(((await ipcCalls(page, 'asset_add'))[0].args as { name: string }).name).toBe('pasted-image.png');
    expect((await mock.assets(page))[0].path).toMatch(/^_assets\/pasted-image-[0-9a-f]{12}\.png$/);
  });

  test('pasting text still pastes text', async ({ page }) => {
    const { u, body } = await open(page);
    await setCaret(page, paragraphAt(body, 0).end);
    await pasteText(page, ' And more.');
    await expect(u.line('And more.')).toBeVisible();
    expect(await ipcCalls(page, 'asset_add')).toEqual([]);
  });

  test('text copied from Excel or OneNote, with a picture of it on the clipboard, pastes as text and adds no image', async ({ page }) => {
    const { u, body } = await open(page);
    await setCaret(page, paragraphAt(body, 0).end);
    await pasteFiles(page, [fileOf('small', { name: '', type: 'image/png' })], {
      'text/plain': ' Hello from Excel cells',
      'text/html': '<table><tr><td>Hello from Excel cells</td></tr></table>',
    });
    await expect(u.line('Hello from Excel cells')).toBeVisible();
    await expect(u.image.widget).toHaveCount(0);
    expect(await ipcCalls(page, 'asset_add')).toEqual([]);
    expect(await mock.assets(page)).toEqual([]);
  });

  test('dropping two images shows the drop cursor, inserts them in drop order after the paragraph under the pointer, and one undo removes both', async ({ page }) => {
    const { u, body } = await open(page);
    const at = await pointOfText(page, '“You’re holding it wrong,”');
    await dragOverFiles(page, [fileOf('small'), fileOf('wide')], at);
    await expect(u.image.dropCursor).toBeVisible();
    await dropFiles(page, [fileOf('small'), fileOf('wide')], at);
    await expect.poll(async () => (await mock.assets(page)).length).toBe(2);
    expect(((await ipcCalls(page, 'asset_add')).map((c) => (c.args as { name: string }).name))).toEqual(['small-64x48.png', 'wide-2400x1200.png']);
    const small = await pathOf(page, 'small');
    const wide = await pathOf(page, 'wide');
    const want = withImages(body, 2, [`../../../${small}`, `../../../${wide}`]);
    await expect.poll(() => mock.body(page, SCENE)).toBe(want);
    await expect(u.image.dropCursor).toBeHidden();
    await page.keyboard.press('Escape');
    await page.keyboard.press('Control+z');
    await expect.poll(() => mock.body(page, SCENE)).toBe(body);
  });

  test('a dropped text file is skipped with one toast; the image beside it goes in', async ({ page }) => {
    const { body } = await open(page);
    const at = await pointOfText(page, '“You’re holding it wrong,”');
    await dropFiles(page, [fileOf('notes'), fileOf('small')], at);
    await expect.poll(async () => (await mock.assets(page)).length).toBe(1);
    const toast = page.locator('[data-testid="toast"][data-kind="info"]');
    await expect(toast).toHaveCount(1);
    await expect(toast).toHaveText(/Only images can be dropped into the text\./);
    await expect.poll(() => mock.body(page, SCENE)).toBe(withImages(body, 2, [`../../../${await pathOf(page, 'small')}`]));
    expect(await ipcCalls(page, 'asset_add')).toHaveLength(1);
  });

  test('a file dropped outside the text never navigates the window', async ({ page }) => {
    const u = (await open(page)).u;
    const url = page.url();
    const binder = await rectOf(u.contents);
    const prevented = await dropFiles(page, [fileOf('small')], { x: binder.left + 20, y: binder.top + 40 });
    expect(prevented, 'the drop was cancelled, so the webview does not open the file').toBe(true);
    expect(page.url()).toBe(url);
    await expect(u.sceneTitle).toBeVisible();
    expect(await ipcCalls(page, 'asset_add')).toEqual([]);
  });

  test('the same file dropped twice makes two references to one file', async ({ page }) => {
    const { body } = await open(page);
    const at = await pointOfText(page, '“You’re holding it wrong,”');
    await dropFiles(page, [fileOf('small')], at);
    await expect.poll(async () => (await mock.assets(page)).length).toBe(1);
    await expect.poll(async () => (await mock.body(page, SCENE))!.split('![](').length).toBe(2);
    await page.keyboard.press('Escape');
    await dropFiles(page, [fileOf('small')], await pointOfText(page, '“You’re holding it wrong,”'));
    await expect.poll(async () => (await mock.body(page, SCENE))!.split('![](').length).toBe(3);
    expect(await mock.assets(page)).toHaveLength(1);
    const path = await pathOf(page, 'small');
    const text = (await mock.body(page, SCENE))!;
    expect(text.split(`](../../../${path})`).length - 1).toBe(2);
    expect(text.length).toBeGreaterThan(body.length);
  });

  test('while asset_add is held typing goes on, and the image lands after the paragraph it was pasted into', async ({ page }) => {
    const { body } = await open(page);
    await mock.holdAsset(page);
    await setCaret(page, paragraphAt(body, 0).end);
    await pasteFiles(page, [fileOf('lanterns', { name: 'Lanterns.png' })]);
    await setCaret(page, paragraphAt(body, 2).end);
    await expect(page.getByTestId('editor-host').locator('.cm-content')).toBeFocused();
    await page.keyboard.type('abc', PRESS);
    await mock.releaseAsset(page);
    await expect.poll(async () => (await mock.assets(page)).length).toBe(1);
    const path = await pathOf(page, 'lanterns');
    const parts = body.split('\n\n');
    parts[2] += 'abc';
    parts.splice(1, 0, `![](../../../${path})`);
    await expect.poll(() => mock.body(page, SCENE), { timeout: 8_000 }).toBe(parts.join('\n\n'));
  });
});

test.describe('Indonesian (#27)', () => {
  test.use({ mockConfig: { seed: 'illustrated', settings: { hintsSeen: ['bubble'], locale: 'id' } } });

  test('the placeholder, the empty caption and the menu item are in Indonesian', async ({ page }) => {
    const u = await openLanterns(page);
    await expect(u.image.missing).toContainText('Gambar tidak ditemukan');
    await expect(gone(page).getByTestId('editor-image-caption')).toHaveText('Tambah keterangan');
    await setCaret(page, 5);
    await page.keyboard.press('Shift+F10');
    await expect(u.image.editorMenuItem).toHaveText(/Sisipkan gambar/);
  });
});

for (const scheme of ['dark', 'light'] as const) {
  test.describe(`axe, ${scheme} (#28)`, () => {
    test.use({ colorScheme: scheme });

    test('the image widget: loaded, missing, selected and while its caption is edited', async ({ page }) => {
      const u = await openLanterns(page);
      expect(await axe(page, '[data-testid="editor-host"]'), 'loaded and missing').toEqual([]);
      await lanterns(page).getByTestId('editor-image-img').click();
      await expect(lanterns(page)).toHaveAttribute('data-selected', 'true');
      expect(await axe(page, '[data-testid="editor-host"]'), 'selected').toEqual([]);
      await lanterns(page).getByTestId('editor-image-caption').click();
      await expect(u.image.captionInput).toBeFocused();
      expect(await axe(page, '[data-testid="editor-host"]'), 'caption editing').toEqual([]);
    });
  });
}
