import type { Page } from '@playwright/test';

import { ANNOTATED_BODY } from '../../src/dev/mock-annotated';
import { expect, test } from '../fixtures';
import { appCalls, callsSince, ipcMark, mock, timers, waitForIpc } from '../helpers/ipc';
import { pickOption } from '../helpers/select';
import { cmSelection, openSample, openScene, openSearch, showView, typeLate } from '../helpers/ui';

const PD = 'Platform at Dusk';
const LW = 'Lanterns on the Water';

async function mdFiles(page: Page): Promise<Record<string, string>> {
  const disk = await mock.disk(page);
  return Object.fromEntries(Object.entries(disk).filter(([k]) => k.endsWith('.md') && !k.startsWith('codex/')));
}

async function typeQuery(page: Page, text: string, cmd: 'search' | 'replace_preview' = 'search') {
  const mark = await ipcMark(page);
  await page.keyboard.type(text, { delay: 30 });
  return waitForIpc(page, cmd, { since: mark });
}

test('Ctrl+Shift+F: the panel takes the Contents place; one search once the typing pauses; grouped in binder order', async ({ page }) => {
  const u = await openSample(page);
  await expect(u.contents).toBeVisible();
  const u2 = await openSearch(page);
  await expect(u2.search.panel).toBeVisible();
  await timers.hold(page, 'search.debounce');
  const mark = await ipcMark(page);
  await page.keyboard.type('ferry', { delay: 60 });
  expect(await timers.pending(page, 'search.debounce'), 'one search armed for the whole word').toBe(1);
  expect(await callsSince(page, 'search', mark)).toHaveLength(0);
  await timers.flush(page, 'search.debounce');
  const call = await waitForIpc(page, 'search', { since: mark });
  expect(await timers.pending(page, 'search.debounce')).toBe(0);
  expect(await callsSince(page, 'search', mark)).toHaveLength(1);
  await timers.release(page, 'search.debounce');
  expect(call.args).toEqual({ query: { text: 'ferry', regex: false, case: false, whole_word: false, fields: [], scope: { kind: 'manuscript' } } });
  await expect(u.search.summary).toHaveText('2 matches in 2 scenes');
  await expect(u.search.docs).toHaveCount(2);
  await expect(u.search.docs.locator('.tt')).toHaveText([PD, LW]);
  await expect(u.search.hits.nth(0)).toContainText('The last ferry was a lantern');
  await expect(u.search.hits.nth(0).locator('mark')).toHaveText('ferry');
  const pdBody = Object.entries(await mdFiles(page)).find(([k]) => k.includes(PD))![1].split('\n---\n')[1];
  const at = pdBody.indexOf('ferry');
  await expect(u.search.hits.nth(0)).toHaveAttribute('data-start', String(at));
  await expect(u.search.hits.nth(0)).toHaveAttribute('data-end', String(at + 5));
  await page.getByTestId('search-close').click();
  await expect(u.search.panel).toBeHidden();
  await expect(u.node(PD)).toBeVisible();
  await u.spineSearch.click();
  await expect(u.search.panel).toBeVisible();
  await expect(u.search.input).toBeFocused();
});

test('keyboard only: ↓ into the hits, Enter opens the scene with exactly [start, end) selected; Esc gives the keys back', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, PD);
  await openSearch(page);
  await typeQuery(page, 'ferry');
  await page.keyboard.press('ArrowDown');
  await expect(u.search.hits.nth(0)).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(u.search.hits.nth(1)).toBeFocused();
  await expect(u.search.panel.locator('[data-testid="search-hit"][tabindex="0"]')).toHaveCount(1);
  const start = Number(await u.search.hits.nth(1).getAttribute('data-start'));
  const end = Number(await u.search.hits.nth(1).getAttribute('data-end'));
  await page.keyboard.press('Enter');
  await expect(u.app).toHaveAttribute('data-view', 'write');
  await expect(u.sceneTitle).toHaveText(LW);
  await expect.poll(() => cmSelection(page)).toEqual({ from: start, to: end, text: 'ferry' });
  await u.search.hits.nth(1).focus();
  await page.keyboard.press('Escape');
  await expect(u.editor).toBeFocused();
  await expect(u.search.panel).toBeVisible();
});

test('alpha.2 U12: the open scene marks its matches, the opened hit underlined; the marks follow the flags and go when the panel closes', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, LW);
  await openSearch(page);
  await typeQuery(page, 'ferry');
  const marks = page.locator('.cm-content .cm-search-hit');
  await expect(marks.first()).toBeVisible();
  expect(await marks.count()).toBeGreaterThan(0);
  for (const t of await marks.allTextContents()) expect(t.toLowerCase()).toBe('ferry');
  await expect(page.locator('.cm-content .cm-search-current')).toHaveCount(0);
  await u.search.hits.first().click();
  await expect(page.locator('.cm-content .cm-search-current')).toHaveCount(1);
  await expect(page.locator('.cm-content .cm-search-current')).toHaveText(/ferry/i);
  await expect(u.app).toHaveAttribute('data-view', 'write');
  await page.keyboard.press('End');
  await page.keyboard.type(' Ferry');
  await expect(marks.filter({ hasText: /^Ferry$/ })).toHaveCount(1);
  const all = await marks.count();
  await u.search.case.click();
  await expect(marks.filter({ hasText: /^Ferry$/ })).toHaveCount(0);
  await expect(marks).toHaveCount(all - 1);
  for (const t of await marks.allTextContents()) expect(t).toBe('ferry');
  await u.search.case.click();
  await expect(marks).toHaveCount(all);
  await u.search.regex.click();
  await u.search.input.fill('f\\w+y');
  await expect(marks).toHaveCount(all);
  await page.getByTestId('search-close').click();
  await expect(u.search.panel).toBeHidden();
  await expect(marks).toHaveCount(0);
});

test('toggles (aria-pressed), whole word and case change the hits; a bad regex is checked first and shown inline', async ({ page }) => {
  const u = await openSample(page);
  await openSearch(page);
  await typeQuery(page, 'lantern');
  await expect(u.search.summary).toHaveText('2 matches in 2 scenes');
  let mark = await ipcMark(page);
  await u.search.word.click();
  await expect(u.search.word).toHaveAttribute('aria-pressed', 'true');
  await waitForIpc(page, 'search', { since: mark, match: (e) => (e.args as { query: { whole_word: boolean } }).query.whole_word });
  await expect(u.search.summary).toHaveText('1 match in 1 scene');
  await u.search.word.click();
  await expect(u.search.word).toHaveAttribute('aria-pressed', 'false');
  await u.search.input.fill('KAI');
  mark = await ipcMark(page);
  await u.search.case.click();
  await expect(u.search.case).toHaveAttribute('aria-pressed', 'true');
  await waitForIpc(page, 'search', { since: mark });
  await expect(u.search.summary).toHaveText('No matches.');
  await u.search.case.click();
  await expect(u.search.summary).not.toHaveText('No matches.');
  mark = await ipcMark(page);
  await u.search.regex.click();
  await expect(u.search.regex).toHaveAttribute('aria-pressed', 'true');
  await waitForIpc(page, 'search', { since: mark, match: (e) => (e.args as { query: { regex: boolean } }).query.regex });
  await u.search.input.click();
  await u.search.input.press('Control+a');
  mark = await ipcMark(page);
  await typeQuery(page, '(fer', 'regex_check' as 'search');
  await expect(u.search.error).toBeVisible();
  await expect(u.search.input).toHaveAttribute('aria-invalid', 'true');
  expect(await timers.pending(page, 'search.debounce')).toBe(0);
  expect(await callsSince(page, 'search', mark)).toHaveLength(0);
  await page.keyboard.type('ry)\\b');
  await waitForIpc(page, 'search', { since: mark });
  await expect(u.search.error).toBeHidden();
  await expect(u.search.summary).toHaveText('2 matches in 2 scenes');
});

test('scopes: a collection, a folder chosen in Contents; titles and synopses as fields', async ({ page }) => {
  const u = await openSample(page);
  await u.node('Bab 2: Surat Garam').click();
  await openSearch(page);
  await typeQuery(page, 'surat');
  await expect(u.search.summary).toHaveText('1 match in 1 scene');
  let mark = await ipcMark(page);
  await pickOption(page, u.search.scope, { label: 'Folder: Bab 2: Surat Garam' });
  const folderCall = await waitForIpc(page, 'search', { since: mark });
  expect((folderCall.args as { query: { scope: unknown } }).query.scope).toEqual({ kind: 'folders', ids: [await mock.findId(page, 'Bab 2: Surat Garam')] });
  mark = await ipcMark(page);
  await pickOption(page, u.search.scope, { label: 'Collection: Needs revision' });
  const colCall = await waitForIpc(page, 'search', { since: mark });
  expect((colCall.args as { query: { scope: unknown } }).query.scope).toEqual({ kind: 'collection', id: 'needsrev' });
  await u.search.input.fill('');
  await pickOption(page, u.search.scope, 'manuscript');
  await u.search.input.click();
  await expect(u.search.input).toBeFocused();
  await typeQuery(page, 'ferry');
  mark = await ipcMark(page);
  await u.search.title.check();
  await u.search.synopsis.check();
  await waitForIpc(page, 'search', { since: mark, match: (e) => (e.args as { query: { fields: string[] } }).query.fields.join() === 'title,synopsis,body' });
  const lw = u.search.doc((await mock.findId(page, LW))!);
  await expect(lw.locator('[data-field="synopsis"]')).toHaveCount(1);
  await u.search.input.fill('');
  await u.search.input.click();
  await typeQuery(page, 'Water');
  const titleHit = u.search.doc((await mock.findId(page, LW))!).locator('[data-field="title"]');
  await expect(titleHit).toHaveCount(1);
  await titleHit.click();
  const input = page.getByTestId('scene-title-input');
  await expect(input).toBeFocused();
  expect(await input.evaluate((el: HTMLTextAreaElement | HTMLInputElement) => el.value.slice(el.selectionStart!, el.selectionEnd!))).toBe('Water');
  await page.keyboard.press('Escape');
});

test('Replace all: confirm, flush first, the before_replace checkpoint holds the old text, open buffers reload; Undo restores every byte', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, PD);
  await timers.hold(page, 'editor.autosave');
  await u.editor.click();
  await page.keyboard.press('Control+End');
  await page.keyboard.type(' The ferry left.');
  await openSearch(page);
  const searchMark = await ipcMark(page);
  await typeQuery(page, 'ferry');
  const order = (await appCalls(page, searchMark)).map((e) => e.cmd);
  expect(order.indexOf('doc_write')).toBeGreaterThanOrEqual(0);
  expect(order.indexOf('doc_write')).toBeLessThan(order.indexOf('search'));
  expect(await timers.pending(page, 'editor.autosave')).toBe(0);
  await timers.release(page, 'editor.autosave');
  await expect(u.search.summary).toHaveText('3 matches in 2 scenes');
  const before = await mdFiles(page);
  await u.search.replace.click();
  await typeQuery(page, 'boat', 'replace_preview');
  await expect(u.search.hits.locator('del')).toHaveText(['ferry', 'ferry', 'ferry']);
  await expect(u.search.hits.locator('ins')).toHaveText(['boat', 'boat', 'boat']);
  const mark = await ipcMark(page);
  await u.search.replaceAll.click();
  await expect(u.search.confirm).toHaveText('Replace 3 matches in 2 scenes?');
  expect(await callsSince(page, 'replace_apply', mark)).toHaveLength(0);
  await typeLate(page, ' Late words.');
  await u.search.confirm.click();
  const apply = await waitForIpc(page, 'replace_apply', { since: mark });
  const cmds = (await appCalls(page, mark)).map((e) => e.cmd);
  expect(cmds.indexOf('doc_write')).toBeGreaterThanOrEqual(0);
  expect(cmds.indexOf('doc_write')).toBeLessThan(cmds.indexOf('replace_apply'));
  expect(apply.args).toMatchObject({ replacement: 'boat', hits: null });
  const res = apply.result as { replaced: number; checkpoint: { id: string; reason: string }; version: { kind: string } };
  expect(res.replaced).toBe(3);
  expect(res.checkpoint.reason).toBe('before_replace');
  expect(res.version.kind).toBe('replace');
  const raw = await mock.history(page);
  expect(raw.slice(-2).map((v) => [v.kind, v.reason])).toEqual([
    ['checkpoint', 'before_replace'],
    ['replace', null],
  ]);
  const old = (await page.evaluate(
    ([d, from, to]) => window.__kalemMock!.backend.handle('history_compare', { id: d, from, to, granularity: 'word' }),
    [(await mock.findId(page, PD))!, raw.at(-2)!.id, raw.at(-1)!.id] as const,
  )) as { ops: { kind: string; text: string }[] };
  expect(old.ops.filter((o) => o.kind === 'delete').map((o) => o.text)).toEqual(['ferry', 'ferry']);
  expect(old.ops.filter((o) => o.kind !== 'insert').map((o) => o.text).join('')).toContain('The ferry left. Late words.');
  const after = await mdFiles(page);
  for (const [k, v] of Object.entries(after)) {
    if (k.includes(PD) || k.includes(LW)) expect(v).toContain('boat');
    expect(v.split('\n---\n')[1] ?? '').not.toMatch(/ferry/);
  }
  await expect(u.editor).toContainText('The boat left.');
  await expect(u.search.summary).toHaveText('No matches.');
  await expect(u.search.undo).toBeVisible();
  const undoMark = await ipcMark(page);
  await u.search.undo.click();
  const restore = await waitForIpc(page, 'history_restore', { since: undoMark });
  expect(restore.args).toEqual({ id: null, version: res.checkpoint.id });
  await expect(u.toasts.filter({ hasText: 'The replace was undone.' })).toBeVisible();
  const pdKey = Object.keys(before).find((k) => k.includes(PD))!;
  expect(await mdFiles(page)).toEqual({ ...before, [pdKey]: before[pdKey].replace('The ferry left.', 'The ferry left. Late words.') });
  expect((await mock.history(page)).at(-1)!.kind).toBe('restore');
  await expect(u.editor).toContainText('The ferry left.');
  await expect(u.search.summary).toHaveText('3 matches in 2 scenes');
  await u.editor.click();
  await page.keyboard.press('Control+End');
  await page.keyboard.type(' Again.');
  const w = await waitForIpc(page, 'doc_write', { since: undoMark, match: (e) => (e.args as { body: string }).body.includes('Again.') });
  expect((w.result as { kind: string }).kind).toBe('written');
});

test('Replace on one hit changes that match only', async ({ page }) => {
  const u = await openSample(page);
  await openSearch(page);
  await typeQuery(page, 'ferry');
  await u.search.replace.click();
  await typeQuery(page, 'boat', 'replace_preview');
  const before = await mdFiles(page);
  const mark = await ipcMark(page);
  await u.search.replaceOne.nth(1).click();
  const apply = await waitForIpc(page, 'replace_apply', { since: mark });
  const lwId = (await mock.findId(page, LW))!;
  expect((apply.args as { hits: { doc: string }[] }).hits).toEqual([{ doc: lwId, field: 'body', start: expect.any(Number), end: expect.any(Number) }]);
  const after = await mdFiles(page);
  const changed = Object.keys(after).filter((k) => after[k] !== before[k]);
  expect(changed).toHaveLength(1);
  expect(changed[0]).toContain(LW);
  expect(after[changed[0]]).toContain('When the boat horn sounded');
  await expect(u.search.summary).toHaveText('1 match in 1 scene');
});

test('Undo is withdrawn when the panel closes, and refused once anything was written after the replace', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, PD);
  await openSearch(page);
  await typeQuery(page, 'ferry');
  await u.search.replace.click();
  await typeQuery(page, 'boat', 'replace_preview');
  await u.search.replaceAll.click();
  await u.search.confirm.click();
  await expect(u.search.undo).toBeVisible();
  await page.getByTestId('search-close').click();
  await u.spineSearch.click();
  await expect(u.search.undo).toHaveCount(0);
  await u.search.input.fill('lantern');
  await u.search.replace.fill('lamp');
  await waitForIpc(page, 'replace_preview', { since: (await ipcMark(page)) - 20, match: (e) => (e.args as { replacement: string }).replacement === 'lamp' });
  await u.search.replaceAll.click();
  await u.search.confirm.click();
  await expect(u.search.undo).toBeVisible();
  await u.editor.click();
  await page.keyboard.press('Control+End');
  await page.keyboard.type(' Written after the replace.');
  await waitForIpc(page, 'doc_write', { match: (e) => (e.args as { body: string }).body.includes('Written after the replace.') });
  const mark = await ipcMark(page);
  await u.search.undo.click();
  await expect(u.toasts.filter({ hasText: 'Undo is no longer offered' })).toBeVisible();
  expect(await callsSince(page, 'history_restore', mark)).toHaveLength(0);
  await expect(u.editor).toContainText('Written after the replace.');
  await expect(u.search.undo).toHaveCount(0);
});

test('an empty replacement deletes the matches (replace mode starts in the replace field)', async ({ page }) => {
  const u = await openSample(page);
  await openSearch(page);
  await typeQuery(page, 'ferry ');
  await expect(u.search.replaceAll).toHaveCount(0);
  const mark = await ipcMark(page);
  await u.search.replace.click();
  await waitForIpc(page, 'replace_preview', { since: mark });
  await expect(u.search.hits.locator('del').first()).toHaveText('ferry ');
  await u.search.replaceAll.click();
  await u.search.confirm.click();
  const apply = await waitForIpc(page, 'replace_apply', { since: mark });
  expect(apply.args).toMatchObject({ replacement: '', hits: null });
  for (const v of Object.values(await mdFiles(page))) expect(v.split('\n---\n')[1] ?? '').not.toContain('ferry ');
});

test('a hit after an edit above it still selects the match (results re-run on save; unsaved typing is saved first)', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, PD);
  await openSearch(page);
  await typeQuery(page, 'ferry');
  await u.editor.click();
  await page.keyboard.press('Control+Home');
  const mark = await ipcMark(page);
  await page.keyboard.type('Morning came slowly. ');
  await waitForIpc(page, 'doc_write', { since: mark });
  await waitForIpc(page, 'search', { since: mark });
  await u.search.hits.first().click();
  await expect.poll(() => cmSelection(page).then((s) => s.text)).toBe('ferry');
  await u.editor.click();
  await page.keyboard.press('Control+Home');
  await page.keyboard.type('Rain. ');
  await u.search.hits.first().click();
  await expect.poll(() => cmSelection(page).then((s) => s.text)).toBe('ferry');
});

test('Esc in the panel from History gives the keys back to History, not the hidden editor', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, PD);
  await showView(page, 'history');
  await openSearch(page);
  await typeQuery(page, 'ferry');
  await page.keyboard.press('Escape');
  await expect(u.search.input).not.toBeFocused();
  await page.keyboard.type('ZZZ');
  await expect(u.search.input).toHaveValue('ferry');
  expect(await u.historyView.evaluate((el) => el.contains(document.activeElement))).toBe(true);
});

test('reopening Search after switching rooms and editing refreshes Replace All preview counts before replace can run', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, PD);
  await openSearch(page);
  await typeQuery(page, 'ferry');
  await u.search.replace.click();
  await typeQuery(page, 'boat', 'replace_preview');
  await expect(u.search.summary).toHaveText('2 matches in 2 scenes');

  await u.spineRoom('write').click();
  await expect(u.search.panel).toBeHidden();
  await u.editor.click();
  await page.keyboard.press('Control+End');
  const writeMark = await ipcMark(page);
  await page.keyboard.type(' Another ferry waited.');
  await waitForIpc(page, 'doc_write', { since: writeMark });

  const reopenMark = await ipcMark(page);
  await u.spineSearch.click();
  await waitForIpc(page, 'replace_preview', { since: reopenMark });
  await expect(u.search.summary).toHaveText('3 matches in 2 scenes');
  await u.search.replaceAll.click();
  await expect(u.search.confirm).toHaveText('Replace 3 matches in 2 scenes?');

  await page.keyboard.press('Control+Backslash');
  await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
  await u.editor.click();
  await page.keyboard.press('Control+End');
  const writeMark2 = await ipcMark(page);
  await page.keyboard.type(' Fourth ferry.');
  await waitForIpc(page, 'doc_write', { since: writeMark2 });

  const reopenMark2 = await ipcMark(page);
  await u.spineSearch.click();
  await waitForIpc(page, 'replace_preview', { since: reopenMark2 });
  await expect(u.search.summary).toHaveText('4 matches in 2 scenes');
  await u.search.replaceAll.click();
  await expect(u.search.confirm).toHaveText('Replace 4 matches in 2 scenes?');

  await page.keyboard.press('Control+Backslash');
  await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
  await timers.hold(page, 'editor.autosave');
  await u.editor.click();
  await page.keyboard.press('Control+End');
  await page.keyboard.type(' Fifth ferry.');
  const reopenMark3 = await ipcMark(page);
  await page.keyboard.press('Control+Backslash');
  await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'true');
  await waitForIpc(page, 'replace_preview', { since: reopenMark3 });
  await timers.release(page, 'editor.autosave');
  await expect(u.search.summary).toHaveText('5 matches in 2 scenes');
  await u.search.replaceAll.click();
  await expect(u.search.confirm).toHaveText('Replace 5 matches in 2 scenes?');
});

test.describe('many matches', () => {
  test.use({ mockConfig: { seed: 'perf' } });
  test('a truncated list never claims a count in the Replace all confirmation', async ({ page }) => {
    const u = await openSample(page);
    await openSearch(page);
    await typeQuery(page, 'e');
    await expect(u.search.summary).toContainText('narrow the search');
    await u.search.replace.click();
    await typeQuery(page, 'E', 'replace_preview');
    await u.search.replaceAll.click();
    await expect(u.search.confirm).toHaveText('Replace every match in the search scope? There are more than the 1,000 listed.');
    await page.keyboard.press('Escape');
    await expect(u.search.confirm).toHaveCount(0);
  });
});

test.describe('Indonesian', () => {
  test.use({ mockConfig: { settings: { locale: 'id' } } });
  test('the search panel in Bahasa Indonesia', async ({ page }) => {
    const u = await openSample(page);
    await openSearch(page);
    await expect(u.search.panel).toContainText('Pencarian');
    await expect(u.search.replace).toHaveAttribute('placeholder', 'Ganti dengan');
    await typeQuery(page, 'ferry');
    await expect(u.search.summary).toHaveText('2 hasil di 2 adegan');
    await u.search.replace.click();
    await typeQuery(page, 'kapal', 'replace_preview');
    await expect(u.search.replaceAll).toHaveText('Ganti semua');
  });
});

test.describe('M6a search finds words inside comments and footnotes', () => {
  test.use({ mockConfig: { seed: 'annotated' } });

  for (const [word, where] of [['timetable', 'a footnote definition'], ['echo', 'a comment']] as const) {
    test(`"${word}" (only in ${where}) is a hit at its offset in "${LW}"`, async ({ page }) => {
      const u = await openSample(page);
      await openSearch(page);
      await typeQuery(page, word);
      const doc = u.search.docs.filter({ has: page.locator('.tt', { hasText: LW }) });
      await expect(doc).toHaveCount(1);
      const at = ANNOTATED_BODY.indexOf(word);
      expect(at).toBeGreaterThan(0);
      const hit = doc.locator('[data-testid="search-hit"]').first();
      await expect(hit).toHaveAttribute('data-start', String(at));
      await expect(hit).toHaveAttribute('data-end', String(at + word.length));
      await expect(hit.locator('mark')).toHaveText(word);
    });
  }
});
