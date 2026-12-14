import { expect, test } from '../fixtures';
import { appCalls, callsSince, ipcMark, mock, nodeIn, waitForIpc } from '../helpers/ipc';
import { createScene, markedText, openHistory, openSample, openScene, showView, takeSnapshot, typeLate, ui } from '../helpers/ui';

const PD = 'Platform at Dusk';
const ROOFTOP = 'Before the rooftop rewrite';
const FIRST = 'First draft done';
const GIT_WORDS = /\b(git|commits?|tags?|branch(es)?|repository|repo|hash(es)?|checkout)\b/i;
const GIT_CAPS = /\b(HEAD|SHA)\b/;
const HEX = /\b[0-9a-f]{7,40}\b/i;

async function expectNoGit(page: import('@playwright/test').Page) {
  const text = [await ui(page).historyView.innerText(), ...(await ui(page).toasts.allInnerTexts())].join('\n');
  expect(text).not.toMatch(HEX);
  expect(text).not.toMatch(GIT_WORDS);
  expect(text).not.toMatch(GIT_CAPS);
  const names = await ui(page).historyView.locator('[aria-label], [title]').evaluateAll((els) =>
    els.map((e) => `${e.getAttribute('aria-label') ?? ''} ${e.getAttribute('title') ?? ''}`).join('\n'),
  );
  expect(names).not.toMatch(HEX);
  expect(names).not.toMatch(GIT_WORDS);
  expect(names).not.toMatch(GIT_CAPS);
}

test.describe('snapshots', () => {
  test('Ctrl+Shift+S: the sheet, Enter saves after a flush, a quiet toast, focus returns to the editor', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, PD);
    await u.editor.click();
    await page.keyboard.press('Control+End');
    await page.keyboard.type(' Unsaved words.');
    const mark = await ipcMark(page);
    await page.keyboard.press('Control+Shift+S');
    await expect(u.snapshotSheet).toBeVisible();
    await expect(u.snapshotTitle).toBeFocused();
    await page.keyboard.type('Before edit');
    await page.keyboard.press('Enter');
    const snap = await waitForIpc(page, 'history_snapshot', { since: mark });
    expect(snap.args).toEqual({ title: 'Before edit' });
    const cmds = (await appCalls(page, mark)).map((e) => e.cmd);
    expect(cmds.indexOf('doc_write')).toBeGreaterThanOrEqual(0);
    expect(cmds.indexOf('doc_write')).toBeLessThan(cmds.indexOf('history_snapshot'));
    await expect(u.snapshotSheet).toBeHidden();
    await expect(u.toasts.filter({ hasText: 'Snapshot saved' })).toBeVisible();
    await expect(u.toasts.filter({ hasText: 'Snapshot saved' })).not.toHaveAttribute('data-kind', 'error');
    await expect(u.editor).toBeFocused();
    const raw = await mock.history(page);
    expect(raw.at(-1)).toMatchObject({ kind: 'snapshot', title: 'Before edit', tag: 'snap/2026-10-22-2114' });
  });

  test('Esc cancels; Tab stays inside the sheet; a blank title is an untitled snapshot', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, PD);
    await u.editor.click();
    const mark = await ipcMark(page);
    await page.keyboard.press('Control+Shift+S');
    await expect(u.snapshotSheet).toBeVisible();
    for (let i = 0; i < 6; i++) {
      await page.keyboard.press('Tab');
      expect(await u.snapshotSheet.evaluate((el) => el.contains(document.activeElement))).toBe(true);
    }
    await page.keyboard.press('Escape');
    await expect(u.snapshotSheet).toBeHidden();
    await expect(u.editor).toBeFocused();
    expect(await callsSince(page, 'history_snapshot', mark)).toHaveLength(0);
    await showView(page, 'history');
    await u.snapshotTake.click();
    await expect(u.snapshotTitle).toBeFocused();
    await u.snapshotSave.click();
    const call = await waitForIpc(page, 'history_snapshot', { since: mark });
    expect(call.args).toEqual({ title: null });
    await expect(u.versionsOf('snapshot').first()).toContainText('Untitled snapshot');
    await expect(u.snapshotTake).toBeFocused();
  });
});

test.describe('snapshots in focus mode', () => {
  test('Ctrl+Shift+S works in focus mode: the sheet, a snapshot, focus back in the editor, still in focus mode', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, PD);
    await u.editor.click();
    await page.keyboard.press('Control+Period');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await page.keyboard.press('Control+Shift+S');
    await expect(u.snapshotSheet).toBeVisible();
    await expect(u.snapshotTitle).toBeFocused();
    await page.keyboard.type('Before a risky rewrite');
    const mark = await ipcMark(page);
    await page.keyboard.press('Enter');
    await waitForIpc(page, 'history_snapshot', { since: mark });
    await expect(u.snapshotSheet).toBeHidden();
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await expect(u.editor).toBeFocused();
    expect((await mock.history(page)).at(-1)).toMatchObject({ kind: 'snapshot', title: 'Before a risky rewrite' });
  });
});

test.describe('the History view', () => {
  test('Ctrl+4: kicker, the scene title, scope and tabs; snapshots prominent, checkpoints folded by day', async ({ page }) => {
    const u = await openHistory(page, PD);
    await expect(u.historyView).toContainText('History');
    await expect(u.historyView.getByRole('heading', { level: 1 })).toHaveText(PD);
    await expect(u.historyScope('scene')).toBeChecked();
    await expect(u.historyTab('versions')).toHaveAttribute('aria-selected', 'true');
    await expect(u.historyTab('writing')).toHaveText(/Writing/);
    await expect(u.historyTab('conflicts')).toHaveText(/Conflicts/);
    await expect(u.versionsOf('snapshot')).toHaveCount(2);
    await expect(u.versionsOf('snapshot').nth(0)).toContainText(ROOFTOP);
    await expect(u.versionsOf('snapshot').nth(1)).toContainText(FIRST);
    await expect(u.versionDays).toHaveCount(3);
    await expect(u.versionDayToggle.nth(0)).toContainText('1 checkpoint');
    await expect(u.versionDayToggle.nth(1)).toContainText('3 checkpoints');
    await expect(u.versionDayToggle.nth(2)).toContainText('2 checkpoints');
    await expect(u.versionsOf('checkpoint')).toHaveCount(0);
    await u.versionDayToggle.nth(1).click();
    await expect(u.versionDayToggle.nth(1)).toHaveAttribute('aria-expanded', 'true');
    await expect(u.versionsOf('checkpoint')).toHaveCount(3);
    await expect(u.versionRows.and(page.locator('[data-reason="interval"]'))).toHaveCount(1);
    const v = (await page.evaluate(() => window.__kalemMock!.backend.handle('history_list', { id: window.__kalemMock!.findId('Platform at Dusk') }))) as {
      title: string | null;
      delta: { words: number };
    }[];
    const rooftop = v.find((x) => x.title === ROOFTOP)!;
    await expect(u.versionsOf('snapshot').nth(0)).toContainText(`+${rooftop.delta.words} words`);
    await expectNoGit(page);
    await expect(page.locator('[data-testid="editor-host"]')).toHaveCount(1);
  });

  test('project scope: every version, 4 checkpoints on 20 Oct; the scene scope is disabled with no scene open', async ({ page }) => {
    const u = await openSample(page);
    await showView(page, 'history');
    await expect(u.historyScope('scene')).toBeDisabled();
    await expect(u.historyScope('project')).toBeChecked();
    await expect(u.historyView.getByRole('heading', { level: 1 })).toHaveText('Kapal Lentera · The Lantern Ferry');
    await expect(u.versionsOf('snapshot')).toHaveCount(2);
    await expect(u.versionDayToggle.filter({ hasText: '4 checkpoints' })).toHaveCount(1);
    await expect(u.versionDayToggle.filter({ hasText: '2 checkpoints' })).toHaveCount(2);
    await expectNoGit(page);
  });

  test('the spine History tile opens it; COMMITTED refreshes the list and keeps the selection', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, PD);
    await u.spineHistory.click();
    await expect(u.app).toHaveAttribute('data-view', 'history');
    await u.versionsOf('snapshot').filter({ hasText: FIRST }).click();
    await expect(u.compareView).toBeVisible();
    const before = await u.versionsOf('snapshot').count();
    const id = (await mock.findId(page, PD))!;
    const body = (await mock.disk(page))[nodeIn(await mock.tree(page), PD).path].split('\n---\n')[1];
    await mock.externalEdit(page, id, `${body}A line from outside.\n`);
    await mock.advanceClock(page, 5 * 60_000);
    await expect(u.versionDayToggle.first()).toContainText('2 checkpoints');
    await expect(u.versionsOf('snapshot').filter({ hasText: FIRST })).toHaveAttribute('aria-current', 'true');
    await expect(u.versionsOf('snapshot')).toHaveCount(before);
    await expect(u.compareView).toBeVisible();
  });

  test('keyboard: the list is one tab stop, arrows move, Enter chooses', async ({ page }) => {
    const u = await openHistory(page, PD);
    await expect(u.historyList.locator('[tabindex="0"]')).toHaveCount(1);
    await u.historyTab('versions').focus();
    for (let i = 0; i < 4 && !(await u.historyList.evaluate((el) => el.contains(document.activeElement))); i++) await page.keyboard.press('Tab');
    await expect(u.versionsOf('snapshot').filter({ hasText: ROOFTOP })).toBeFocused();
    await page.keyboard.press('ArrowUp');
    await expect(u.versionDayToggle.nth(0)).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await expect(u.versionsOf('snapshot').filter({ hasText: ROOFTOP })).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await expect(u.versionDayToggle.nth(1)).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(u.versionDayToggle.nth(1)).toHaveAttribute('aria-expanded', 'true');
    await page.keyboard.press('ArrowDown');
    await expect(u.versionsOf('checkpoint').first()).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(u.versionsOf('checkpoint').first()).toHaveAttribute('aria-current', 'true');
    await expect(u.compareView).toBeVisible();
    await expect(u.historyList.locator('[tabindex="0"]')).toHaveCount(1);
    await page.keyboard.press('End');
    await expect(u.versionDayToggle.last()).toBeFocused();
    await page.keyboard.press('Home');
    await expect(u.versionDayToggle.first()).toBeFocused();
  });
});

test.describe('compare', () => {
  test("a snapshot → now, inline by default; side by side; characters; the header's counts", async ({ page }) => {
    const u = await openHistory(page, PD);
    const mark = await ipcMark(page);
    await u.versionsOf('snapshot').filter({ hasText: ROOFTOP }).click();
    await expect(u.compareView).toBeVisible();
    await expect(u.compareView).toHaveAttribute('data-layout', 'inline');
    await expect(u.compareView).toHaveAttribute('data-granularity', 'word');
    const call = await waitForIpc(page, 'history_compare', { since: mark });
    expect(call.args).toMatchObject({ to: null, granularity: 'word' });
    await expect(u.compareIns).toHaveText([', and the smell of fried tofu drifted after the closing hour like a rumour', ', and stayed']);
    await expect(u.compareDel).toHaveCount(0);
    await expect(u.compareView.getByTestId('compare-lead')).toHaveText('Since then:');
    await expect(u.compareView).toContainText('+16');
    await expect(u.compareView.getByTestId('compare-removed')).toHaveCount(0);
    const inline = await markedText(u.compareView.locator('.diff').first());
    expect(inline).toContain('one by one[+, and the smell of fried tofu drifted after the closing hour like a rumour].');
    await u.compareLayout.click();
    await expect(u.compareView).toHaveAttribute('data-layout', 'side');
    await expect(u.compareView.locator('[data-side="old"] ins')).toHaveCount(0);
    await expect(u.compareView.locator('[data-side="new"] ins')).toHaveCount(2);
    await u.compareGranularityOpt('word').click();
    await expect(u.compareView).toHaveAttribute('data-granularity', 'word');
    await u.compareGranularityOpt('char').click();
    await expect(u.compareView).toHaveAttribute('data-granularity', 'char');
    await u.compareGranularityOpt('char').click();
    await expect(u.compareView).toHaveAttribute('data-granularity', 'char');
    await waitForIpc(page, 'history_compare', { since: mark, match: (e) => (e.args as { granularity: string }).granularity === 'char' });
    await expectNoGit(page);
  });

  test('JA exit case: a scene typed in Japanese, snapshotted and edited shows 駅の and 静かに in char mode', async ({ page }) => {
    const u = await openSample(page);
    await createScene(page, '駅');
    await u.editor.click();
    await page.keyboard.insertText('雨がホームの屋根を叩いた。');
    await waitForIpc(page, 'doc_write', { match: (e) => (e.args as { body: string }).body.includes('叩いた') });
    await takeSnapshot(page, '駅の前');
    await u.editor.click();
    await page.keyboard.press('Control+a');
    await page.keyboard.insertText('雨が駅のホームの屋根を静かに叩いた。');
    await showView(page, 'history');
    await u.versionsOf('snapshot').filter({ hasText: '駅の前' }).click();
    await expect(u.compareView).toBeVisible();
    await u.compareGranularityOpt('char').click();
    await expect(u.compareView).toHaveAttribute('data-granularity', 'char');
    await expect(u.compareIns).toHaveText(['駅の', '静かに']);
    await expect(u.compareDel).toHaveCount(0);
    expect(await markedText(u.compareView.locator('.diff').first())).toBe('雨が[+駅の]ホームの屋根を[+静かに]叩いた。');
  });

  test('project scope: the scenes that changed since a version, then/now counts, choosing one compares it', async ({ page }) => {
    const u = await openSample(page);
    await showView(page, 'history');
    await u.versionsOf('snapshot').filter({ hasText: FIRST }).click();
    await expect(u.versionChanges).toBeVisible();
    const rows = u.versionChanges.getByRole('button');
    await expect(rows).toHaveText([/^Platform at Dusk/, /^Toko Alat Tulis Kisaragi/, /^Lanterns on the Water/, /^Cap Pos/]);
    await expect(u.compareView).toBeVisible();
    await expect(rows.nth(0)).toHaveAttribute('aria-current', 'true');
    const mark = await ipcMark(page);
    await rows.nth(3).click();
    const call = await waitForIpc(page, 'history_compare', { since: mark });
    expect((call.args as { id: string }).id).toBe(await mock.findId(page, 'Cap Pos'));
    await expect(u.compareIns.last()).toContainText('Ia tahu siapa yang menggambarnya.');
    await expectNoGit(page);
  });
});

test.describe('restore', () => {
  test('with the editor open: asks first, flushes, one undoable edit, the next save is written', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, PD);
    const id = (await mock.findId(page, PD))!;
    const pdCount = async () => (await u.count(PD).innerText()).trim();
    const countBefore = await pdCount();
    await u.editor.click();
    await page.keyboard.press('Control+End');
    await page.keyboard.type('Typed just before the click.');
    await showView(page, 'history');
    await u.versionsOf('snapshot').filter({ hasText: FIRST }).click();
    await expect(u.compareView).toBeVisible();
    const mark = await ipcMark(page);
    await u.restoreVersion.click();
    await expect(u.restoreConfirm).toBeVisible();
    expect(await callsSince(page, 'history_restore', mark)).toHaveLength(0);
    await typeLate(page, ' And a late line.');
    await u.restoreConfirm.click();
    const restore = await waitForIpc(page, 'history_restore', { since: mark });
    expect(restore.args).toMatchObject({ id });
    const cmds = (await appCalls(page, mark)).map((e) => e.cmd);
    expect(cmds.indexOf('doc_write')).toBeGreaterThanOrEqual(0);
    expect(cmds.indexOf('doc_write')).toBeLessThan(cmds.indexOf('history_restore'));
    const raw = await mock.history(page);
    const [cp, rv] = raw.slice(-2);
    expect(cp).toMatchObject({ kind: 'checkpoint', reason: 'before_restore' });
    expect(rv).toMatchObject({ kind: 'restore', title: FIRST, parent: cp.id });
    const old = (await page.evaluate(
      ([d, from]) => window.__kalemMock!.backend.handle('history_compare', { id: d, from, to: null, granularity: 'word' }),
      [id, cp.id] as const,
    )) as { ops: { kind: string; text: string }[] };
    expect(old.ops.filter((o) => o.kind !== 'insert').map((o) => o.text).join('')).toContain('Typed just before the click. And a late line.');
    await expect(u.versionDayToggle.first()).toContainText('3 versions');
    await u.versionDayToggle.first().click();
    await expect(u.versionsOf('restore')).toContainText(`Restored to “${FIRST}”`);
    await showView(page, 'write');
    await expect(u.editor).toContainText('Mara checked the timetable again.');
    await expect(u.editor).not.toContainText('Typed just before the click.');
    await expect.poll(pdCount).not.toBe(countBefore);
    expect(await callsSince(page, 'binder_tree', mark)).toHaveLength(0);
    await u.editor.click();
    await page.keyboard.press('Control+z');
    await expect(u.editor).toContainText('Typed just before the click.');
    const save = await waitForIpc(page, 'doc_write', {
      since: mark,
      match: (e) => (e.args as { body: string }).body.includes('Typed just before the click.') && (e.result as { kind: string }).kind === 'written',
    });
    expect((save.result as { kind: string }).kind).toBe('written');
    const disk = await mock.disk(page);
    expect(Object.keys(disk).filter((k) => k.startsWith('.kalem/conflicts/') || k.startsWith('.kalem/recovery/'))).toEqual([]);
    const writes = (await callsSince(page, 'doc_write', mark)).map((e) => (e.result as { kind: string }).kind);
    expect(writes).not.toContain('conflict');
  });

  test('the whole project: every open buffer takes the restored text', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Cap Pos');
    await u.editor.click();
    await page.keyboard.press('Control+End');
    await page.keyboard.type('Satu baris baru.');
    await showView(page, 'history');
    await expect(u.historyScope('scene')).toBeChecked();
    await u.historyScope('project').check();
    await u.versionsOf('snapshot').filter({ hasText: ROOFTOP }).click();
    await u.restoreVersion.click();
    await u.restoreConfirm.click();
    const r = await waitForIpc(page, 'history_restore');
    expect(r.args).toMatchObject({ id: null });
    await showView(page, 'write');
    await expect(u.editor).not.toContainText('Ia tahu siapa yang menggambarnya.');
    await expect(u.editor).not.toContainText('Satu baris baru.');
    await u.editor.click();
    await page.keyboard.press('Control+End');
    await page.keyboard.type(' Lagi.');
    const w = await waitForIpc(page, 'doc_write', { since: await ipcMark(page) - 50, match: (e) => (e.args as { body: string }).body.includes('Lagi.') });
    expect((w.result as { kind: string }).kind).toBe('written');
  });
});

test.describe('restore: review fixes', () => {
  test('a whole-project restore closes the scene it removed: no save, no recovery copy, no error', async ({ page }) => {
    const u = await openSample(page);
    await createScene(page, 'Brand New');
    await u.editor.click();
    await page.keyboard.type('Words in a brand new scene.');
    await showView(page, 'history');
    await u.historyScope('project').check();
    await u.versionsOf('snapshot').filter({ hasText: ROOFTOP }).click();
    await expect(u.historyView.getByTestId('version-changes')).toBeVisible();
    const mark = await ipcMark(page);
    await u.restoreVersion.click();
    await u.restoreConfirm.click();
    await waitForIpc(page, 'history_restore', { since: mark });
    await expect(u.toasts.filter({ hasText: 'Restored' })).toBeVisible();
    await showView(page, 'write');
    await expect(u.editor).not.toContainText('Words in a brand new scene.');
    expect(JSON.stringify(await mock.tree(page))).not.toContain('Brand New');
    await page.waitForTimeout(2500);
    const writes = await callsSince(page, 'doc_write', mark);
    expect(writes.filter((w) => (w.args as { body: string }).body.includes('brand new scene') && !!w.error)).toEqual([]);
    const disk = await mock.disk(page);
    expect(Object.keys(disk).filter((k) => k.startsWith('.kalem/recovery/'))).toEqual([]);
    await expect(u.toasts.filter({ hasText: /Couldn.t save/ })).toHaveCount(0);
  });

  test("a snapshot older than the scene: says the scene didn't exist yet, and offers no restore", async ({ page }) => {
    const u = await openSample(page);
    await createScene(page, 'Brand New');
    await u.editor.click();
    await page.keyboard.type('Fresh words.');
    await showView(page, 'history');
    await expect(u.historyScope('scene')).toBeChecked();
    await u.versionsOf('snapshot').filter({ hasText: FIRST }).click();
    await expect(page.getByTestId('restore-absent')).toHaveText("This scene didn't exist yet in this version.");
    await expect(u.restoreVersion).toHaveCount(0);
  });

  test('restoring a checkpoint inside an open fold keeps the fold open and the selection in sight', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, PD);
    await u.editor.click();
    await page.keyboard.press('Control+End');
    await page.keyboard.type(' One more line.');
    await waitForIpc(page, 'doc_write');
    await mock.advanceClock(page, 6 * 60_000);
    await showView(page, 'history');
    await expect(u.versionDayToggle.first()).toContainText('2 checkpoints');
    await u.versionDayToggle.first().click();
    await u.versionsOf('checkpoint').nth(1).click();
    await expect(u.compareView).toBeVisible();
    await u.restoreVersion.click();
    await u.restoreConfirm.click();
    await expect(u.toasts.filter({ hasText: 'Restored' })).toBeVisible();
    await expect(u.versionDayToggle.first()).toHaveAttribute('aria-expanded', 'true');
    await expect(u.historyList.locator('[aria-current="true"]')).toHaveCount(1);
    await expect(u.versionsOf('restore')).toHaveCount(1);
  });
});

test.describe('Indonesian', () => {
  test.use({ mockConfig: { settings: { locale: 'id' } } });
  test('the History view in Bahasa Indonesia', async ({ page }) => {
    const u = await openHistory(page, PD);
    await expect(u.historyView).toContainText('Riwayat');
    await expect(u.historyTab('versions')).toHaveText(/Versi/);
    await expect(u.historyTab('writing')).toHaveText(/Tulisan/);
    await expect(u.historyTab('conflicts')).toHaveText(/Konflik/);
    await expect(u.versionDayToggle.nth(1)).toContainText('3 titik simpan');
    await u.versionsOf('snapshot').filter({ hasText: ROOFTOP }).click();
    await expect(u.restoreVersion).toContainText('Pulihkan');
    await expect(u.compareView).toContainText('kata');
    await expectNoGit(page);
  });
});
