import type { Page } from '@playwright/test';
import { expect, test } from '../fixtures';
import { callsSince, ipcMark, mock, timers, waitForIpc } from '../helpers/ipc';
import { cmDoc, openEntry, openSample, openScene, openSearch, setCaret, showView } from '../helpers/ui';

const A = 'Platform at Dusk';
const B = 'Lanterns on the Water';
const C = 'Cap Pos';
const LATENCY = 800;
const MSG = 'Held text. ';

async function slowOpen(page: Page) {
  const u = await openSample(page);
  await openScene(page, A);
  await expect(u.editor).toBeFocused();
  const original = await cmDoc(page);
  await page.clock.install();
  await page.clock.pauseAt(new Date(await page.evaluate(() => Date.now() + 1000)));
  await timers.hold(page, 'editor.autosave');
  await mock.latency(page, LATENCY);
  return { u, original, mark: await ipcMark(page) };
}

async function finishRead(page: Page) {
  await mock.latency(page, 0);
  await page.clock.runFor(LATENCY);
}

test('typing during a binder click goes to the new scene and can be undone', async ({ page }) => {
  const { u, original, mark } = await slowOpen(page);
  const row = u.node(B);
  await row.click();
  await expect(row).toBeFocused();
  await page.keyboard.type(MSG);
  await expect(u.sceneTitle).toHaveText(A);
  expect(await cmDoc(page)).toBe(original);
  expect(await callsSince(page, 'doc_read', mark)).toEqual([]);
  await finishRead(page);
  await expect(u.sceneTitle).toHaveText(B);
  await expect(u.editor).toBeFocused();
  expect(await cmDoc(page)).toMatch(/^## Held text\. The Harbour at Night/);
  expect(await timers.flush(page, 'editor.autosave')).toBe(1);
  const write = await waitForIpc(page, 'doc_write', { since: mark });
  expect(write.args).toMatchObject({ id: await mock.findId(page, B), body: await cmDoc(page) });
  await page.keyboard.press('Control+z');
  expect(await cmDoc(page)).not.toContain(MSG);
});

test('an open with the old editor focused sends no changes or writes to that scene', async ({ page }) => {
  const { u, original, mark } = await slowOpen(page);
  const b = await mock.findId(page, B);
  const disk = await mock.disk(page);
  const aPath = await u.node(A).getAttribute('data-path');
  expect(aPath && disk[aPath]).toContain(original);

  await u.node(B).evaluate((row: HTMLElement) => row.click());
  await expect(u.editor).toBeFocused();
  await page.keyboard.insertText(MSG);
  expect(await cmDoc(page)).toBe(original);
  await finishRead(page);
  await expect(u.sceneTitle).toHaveText(B);
  expect(await cmDoc(page)).toMatch(/^## Held text\. The Harbour at Night/);
  expect(await timers.flush(page, 'editor.autosave')).toBe(1);
  await waitForIpc(page, 'doc_write', { since: mark });
  expect((await callsSince(page, 'doc_write', mark)).map((entry) => entry.args)).toEqual([
    expect.objectContaining({ id: b, body: await cmDoc(page) }),
  ]);
  expect((await mock.disk(page))[aPath!]).toBe(disk[aPath!]);
  await openScene(page, A);
  expect(await cmDoc(page)).toBe(original);
});

for (const mode of ['never', 'active-line'] as const) {
  test.describe(`${mode} mode: mixed keys`, () => {
    test.use({ mockConfig: { settings: { formattingMarks: mode } } });
    test('Enter, Backspace and Delete replay between typed characters in order', async ({ page }) => {
      const { u, mark } = await slowOpen(page);
      await u.node(B).click();
      await page.keyboard.type('ab');
      await page.keyboard.press('Backspace');
      await page.keyboard.press('Enter');
      await page.keyboard.type('cd');
      await page.keyboard.press('Backspace');
      await page.keyboard.type('e');
      await page.keyboard.press('Delete');
      await finishRead(page);
      const read = await waitForIpc(page, 'doc_read', { since: mark });
      const { body } = read.result as { body: string };
      await expect(u.sceneTitle).toHaveText(B);
      const expected = mode === 'never' ? '## a\n\nce' + body.slice(4) : 'a\n\nce' + body.slice(1);
      expect(await cmDoc(page)).toBe(expected);
    });
  });
}

test('text follows a newer open even when the first read finishes first', async ({ page }) => {
  const { u, mark } = await slowOpen(page);
  const b = await mock.findId(page, B);
  const c = await mock.findId(page, C);
  await u.node(B).click();
  await page.keyboard.type('First ');
  await page.clock.runFor(LATENCY / 2);
  await u.node(C).click();
  await page.keyboard.type('second. ');
  await page.clock.runFor(LATENCY / 2);
  await waitForIpc(page, 'doc_read', { since: mark, match: (entry) => (entry.args as { id: string }).id === b });
  await expect(u.sceneTitle).toHaveText(A);
  await finishRead(page);
  await expect(u.sceneTitle).toHaveText(C);
  expect(await cmDoc(page)).toMatch(/^First second\. /);
  expect(await timers.flush(page, 'editor.autosave')).toBe(1);
  const write = await waitForIpc(page, 'doc_write', { since: mark });
  expect(write.args).toMatchObject({ id: c, body: await cmDoc(page) });
  await openScene(page, B);
  expect(await cmDoc(page)).not.toContain('First ');
});

test('Escape cancels the held text without cancelling the scene open', async ({ page }) => {
  const { u, mark } = await slowOpen(page);
  await u.node(B).click();
  await page.keyboard.type(MSG);
  await page.keyboard.press('Escape');
  await finishRead(page);
  await expect(u.sceneTitle).toHaveText(B);
  await expect(u.editor).toBeFocused();
  const read = await waitForIpc(page, 'doc_read', { since: mark });
  expect(await cmDoc(page)).toBe((read.result as { body: string }).body);
  expect(await timers.flush(page, 'editor.autosave')).toBe(0);
});

for (const away of ['Tab', 'another control'] as const) {
  test(`moving focus with ${away} cancels the held text`, async ({ page }) => {
    const { u, mark } = await slowOpen(page);
    const row = u.node(B);
    await row.click();
    await page.keyboard.type(MSG);
    if (away === 'Tab') await page.keyboard.press('Tab');
    else await u.newFolder.focus();
    await expect(row).not.toBeFocused();
    await finishRead(page);
    await expect(u.sceneTitle).toHaveText(B);
    const read = await waitForIpc(page, 'doc_read', { since: mark });
    expect(await cmDoc(page)).toBe((read.result as { body: string }).body);
    expect(await timers.flush(page, 'editor.autosave')).toBe(0);
  });
}

test('Ctrl+S still flushes the old buffer during a scene read and contributes no text', async ({ page }) => {
  const { u, original, mark } = await slowOpen(page);
  await page.keyboard.type('Old edit. ');
  await u.node(B).click();
  await page.keyboard.type(MSG);
  await mock.latency(page, 0);
  await page.keyboard.press('Control+s');
  const aWrite = await waitForIpc(page, 'doc_write', { since: mark });
  expect(aWrite.args).toMatchObject({ id: await mock.findId(page, A), body: 'Old edit. ' + original });
  expect(await callsSince(page, 'doc_read', mark)).toEqual([]);
  await finishRead(page);
  const read = await waitForIpc(page, 'doc_read', { since: mark });
  await expect(u.sceneTitle).toHaveText(B);
  expect(await cmDoc(page)).toBe('## ' + MSG + (read.result as { body: string }).body.slice(3));
});

test('Ctrl+1 switches to Write during a board open and cancels the held text', async ({ page }) => {
  const { u, mark } = await slowOpen(page);
  await showView(page, 'corkboard');
  await u.card(B).press('Enter');
  await page.keyboard.type(MSG);
  await page.keyboard.press('Control+1');
  await expect(u.app).toHaveAttribute('data-view', 'write');
  await expect(u.sceneTitle).toHaveText(A);
  await finishRead(page);
  await expect(u.sceneTitle).toHaveText(B);
  const read = await waitForIpc(page, 'doc_read', { since: mark });
  expect(await cmDoc(page)).toBe((read.result as { body: string }).body);
});

test('paste and mobile beforeinput hold plain text without keydown', async ({ page }) => {
  const { u, mark } = await slowOpen(page);
  await page.evaluate(() => { document.documentElement.dataset.platform = 'android'; });
  const row = u.node(B);
  await row.click();
  await row.evaluate((target) => {
    const data = new DataTransfer();
    data.setData('text/plain', '"pasted" ');
    target.dispatchEvent(new ClipboardEvent('paste', { bubbles: true, cancelable: true, clipboardData: data }));
    target.dispatchEvent(new InputEvent('beforeinput', {
      bubbles: true, cancelable: true, inputType: 'insertText', data: 'tapped ',
    }));
  });
  await finishRead(page);
  await expect(u.sceneTitle).toHaveText(B);
  const read = await waitForIpc(page, 'doc_read', { since: mark });
  expect(await cmDoc(page)).toBe('## "pasted" tapped ' + (read.result as { body: string }).body.slice(3));
});

test('Chromium IME holds only the committed composition in the destination', async ({ page, context }) => {
  const { u, original, mark } = await slowOpen(page);
  await u.node(B).evaluate((row: HTMLElement) => row.click());
  await expect(u.editor).toBeFocused();
  const cdp = await context.newCDPSession(page);
  await cdp.send('Input.imeSetComposition', { text: 'あ', selectionStart: 1, selectionEnd: 1 });
  await cdp.send('Input.imeSetComposition', { text: 'あかり', selectionStart: 3, selectionEnd: 3 });
  await page.keyboard.insertText('灯り');
  expect(await cmDoc(page)).toBe(original);
  await finishRead(page);
  await expect(u.sceneTitle).toHaveText(B);
  const read = await waitForIpc(page, 'doc_read', { since: mark });
  expect(await cmDoc(page)).toBe('## 灯り' + (read.result as { body: string }).body.slice(3));
});

test('compositionend holds the IME result once before any input after it', async ({ page }) => {
  const { u, mark } = await slowOpen(page);
  const row = u.node(B);
  await row.click();
  await row.evaluate((target) => {
    const composition = { bubbles: true, cancelable: true };
    target.dispatchEvent(new CompositionEvent('compositionstart', composition));
    target.dispatchEvent(new InputEvent('beforeinput', {
      ...composition, isComposing: true, inputType: 'insertCompositionText', data: 'あかり',
    }));
    target.dispatchEvent(new CompositionEvent('compositionend', { ...composition, data: '灯り' }));
    target.dispatchEvent(new InputEvent('beforeinput', {
      ...composition, inputType: 'insertFromComposition', data: '灯り',
    }));
  });
  await page.keyboard.type(' next ');
  await finishRead(page);
  await expect(u.sceneTitle).toHaveText(B);
  const read = await waitForIpc(page, 'doc_read', { since: mark });
  expect(await cmDoc(page)).toBe('## 灯り next ' + (read.result as { body: string }).body.slice(3));
});

test('Android Chromium insertText reaches the destination with no keydown', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'userAgent', { value: navigator.userAgent + ' Android' });
  });
  const { u, original, mark } = await slowOpen(page);
  await page.evaluate(() => { document.documentElement.dataset.platform = 'android'; });
  await u.node(B).evaluate((row: HTMLElement) => row.click());
  await expect(u.editor).toBeFocused();
  await page.keyboard.insertText('画面入力 ');
  expect(await cmDoc(page)).toBe(original);
  await finishRead(page);
  await expect(u.sceneTitle).toHaveText(B);
  const read = await waitForIpc(page, 'doc_read', { since: mark });
  expect(await cmDoc(page)).toBe('## 画面入力 ' + (read.result as { body: string }).body.slice(3));
});

test('a failed scene read reports its error and applies no held text anywhere', async ({ page, guard }) => {
  const { u, original, mark } = await slowOpen(page);
  const message = 'injected scene read failure';
  guard.allow(new RegExp(message));
  await mock.failNext(page, 'doc_read', 'io', message);
  await u.node(B).click();
  await page.keyboard.type(MSG);
  await finishRead(page);
  await expect(page.getByTestId('toast').filter({ hasText: message })).toBeVisible();
  await expect(u.sceneTitle).toHaveText(A);
  expect(await cmDoc(page)).toBe(original);
  await openScene(page, C);
  expect(await cmDoc(page)).not.toContain(MSG);
  expect(await timers.flush(page, 'editor.autosave')).toBe(0);
  expect(await callsSince(page, 'doc_write', mark)).toEqual([]);
});

test('New scene holds input from creation through the read and focuses the new body', async ({ page }) => {
  const { u, original, mark } = await slowOpen(page);
  await u.newScene.click();
  await page.keyboard.type('While creating. ');
  expect(await callsSince(page, 'node_create', mark)).toEqual([]);
  await page.clock.runFor(LATENCY);
  const made = await waitForIpc(page, 'node_create', { since: mark });
  expect(await cmDoc(page)).toBe(original);
  await page.keyboard.type('While loading.');
  expect(await callsSince(page, 'doc_read', mark)).toEqual([]);
  await finishRead(page);
  await expect(u.editor).toBeFocused();
  expect(await cmDoc(page)).toBe('While creating. While loading.');
  expect(await timers.flush(page, 'editor.autosave')).toBe(1);
  const write = await waitForIpc(page, 'doc_write', { since: mark });
  expect(write.args).toMatchObject({ id: (made.result as { id: string }).id, body: await cmDoc(page) });
});

test('Enter in the binder opens for typing and arrow navigation keeps focus in the binder', async ({ page }) => {
  const { u } = await slowOpen(page);
  const row = u.node(B);
  await row.press('Enter');
  await page.keyboard.type(MSG);
  await finishRead(page);
  await expect(u.sceneTitle).toHaveText(B);
  await expect(u.editor).toBeFocused();
  expect(await cmDoc(page)).toMatch(/^## Held text\. The Harbour at Night/);

  await mock.latency(page, LATENCY);
  await row.press('ArrowUp');
  const previous = 'Toko Alat Tulis Kisaragi';
  await expect(u.node(previous)).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.type('Keep the binder keys.');
  await finishRead(page);
  await expect(u.sceneTitle).toHaveText(previous);
  await expect(u.node(previous)).toBeFocused();
  expect(await cmDoc(page)).not.toContain('Keep the binder keys.');
});

test('search results replay at the selected hit', async ({ page }) => {
  const { u } = await slowOpen(page);
  await mock.latency(page, 0);
  await openSearch(page);
  await page.keyboard.type('ferry');
  await timers.flush(page, 'search.debounce');
  const hit = u.search.hits.nth(1);
  await expect(hit).toContainText('ferry');
  const from = Number(await hit.getAttribute('data-start'));
  const to = Number(await hit.getAttribute('data-end'));
  const mark = await ipcMark(page);
  await mock.latency(page, LATENCY);
  await hit.click();
  await page.keyboard.type(MSG);
  await finishRead(page);
  await expect(u.sceneTitle).toHaveText(B);
  await expect(u.editor).toBeFocused();
  const read = await waitForIpc(page, 'doc_read', { since: mark });
  const { body } = read.result as { body: string };
  expect(await cmDoc(page)).toBe(body.slice(0, from) + MSG + body.slice(to));
});

test('a Codex mention jump replays at the linked selection', async ({ page }) => {
  const { u } = await slowOpen(page);
  await mock.latency(page, 0);
  await openEntry(page, 'Kai Asano');
  const link = u.appearsRow((await mock.findId(page, B))!);
  await expect(link).toBeVisible();
  const mark = await ipcMark(page);
  await mock.latency(page, LATENCY);
  await link.click();
  await page.keyboard.type(MSG);
  await finishRead(page);
  await expect(u.sceneTitle).toHaveText(B);
  await expect(u.editor).toBeFocused();
  const read = await waitForIpc(page, 'doc_read', { since: mark });
  const { body } = read.result as { body: string };
  expect(await cmDoc(page)).toBe(body.replace('Kai', MSG));
});

for (const view of ['corkboard', 'outliner'] as const) {
  test(`${view} open holds input through the switch to Write`, async ({ page }) => {
    const { u } = await slowOpen(page);
    await showView(page, view);
    if (view === 'corkboard') {
      await u.card(B).press('Enter');
    } else {
      await u.cell((await mock.findId(page, B))!, 'synopsis').click();
      await page.keyboard.press('Control+Enter');
    }
    await page.keyboard.type(MSG);
    await finishRead(page);
    await expect(u.sceneTitle).toHaveText(B);
    await expect(u.editor).toBeFocused();
    expect(await cmDoc(page)).toMatch(/^## Held text\. The Harbour at Night/);
  });
}

test('clicking Spine Write from a Codex entry holds early typing for an uncached fallback scene', async ({ page }) => {
  const u = await openSample(page);
  await openEntry(page, 'Kai Asano');
  await expect(u.editor).toBeFocused();
  const entryBefore = await cmDoc(page);
  await page.clock.install();
  await page.clock.pauseAt(new Date(await page.evaluate(() => Date.now() + 1000)));
  await timers.hold(page, 'editor.autosave');
  await mock.latency(page, LATENCY);
  await u.spineRoom('write').click();
  await page.keyboard.type(MSG);
  expect(await cmDoc(page)).toBe(entryBefore);
  await finishRead(page);
  await expect(u.sceneTitle).toHaveText(A);
  await expect(u.editor).toBeFocused();
  expect(await cmDoc(page)).toMatch(/^Held text\. /);
  await openEntry(page, 'Kai Asano');
  expect(await cmDoc(page)).toBe(entryBefore);
});

test('a cached scene is shown before its disk revalidation returns', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, B);
  await setCaret(page, 6);
  const body = await cmDoc(page);
  await openScene(page, A);
  await page.clock.install();
  await page.clock.pauseAt(new Date(await page.evaluate(() => Date.now() + 1000)));
  await mock.latency(page, LATENCY);
  const mark = await ipcMark(page);
  await u.node(B).click();
  await expect(u.sceneTitle).toHaveText(B);
  expect(await cmDoc(page)).toBe(body);
  expect(await callsSince(page, 'doc_read', mark)).toEqual([]);
  await finishRead(page);
  await expect(u.editor).toBeFocused();
  await page.keyboard.type('!');
  expect(await cmDoc(page)).toBe(body.slice(0, 6) + '!' + body.slice(6));
});
