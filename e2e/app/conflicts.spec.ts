import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { callsSince, ipcMark, mock, nodeIn, waitForIpc } from '../helpers/ipc';
import { closeProject, openSample, openScene, showView, typeLate } from '../helpers/ui';

const PD = 'Platform at Dusk';
const LAPTOP = 'A line written on the laptop.';

async function openConflicts(page: Page) {
  const u = await showView(page, 'history');
  await u.historyTab('conflicts').click();
  await expect(u.historyTab('conflicts')).toHaveAttribute('aria-selected', 'true');
  return u;
}

const paths = async (page: Page) => Object.keys(await mock.disk(page));

test('a copy from each client: never in the binder, moved with its sidecar, the badge counts, the list and the side-by-side view', async ({ page }) => {
  const u = await openSample(page);
  await mock.oneDrive(page, true);
  await expect(u.conflictsBadge).toHaveCount(0);
  const treeBefore = JSON.stringify(await mock.tree(page));
  const mark = await ipcMark(page);
  const st = await mock.dropConflictOf(page, PD, 'syncthing');
  expect(st).toMatchObject({ source: 'syncthing', kind: 'doc', title: PD });
  await expect(u.conflictsBadge).toHaveAttribute('aria-label', '1 sync conflict');
  await expect(u.conflictsBadge).toHaveText('1');
  await mock.dropConflictOf(page, 'Cap Pos', 'dropbox');
  await mock.dropConflictOf(page, 'Lanterns on the Water', 'onedrive');
  await expect(u.conflictsBadge).toHaveAttribute('aria-label', '3 sync conflicts');
  await expect(u.conflictsBadge).toHaveAttribute('data-count', '3');
  expect(JSON.stringify(await mock.tree(page))).toBe(treeBefore);
  const files = await paths(page);
  expect(files.filter((p) => /sync-conflict|conflicted copy|-LAPTOP7/.test(p) && !p.startsWith('.kalem/'))).toEqual([]);
  const moved = files.filter((p) => p.startsWith('.kalem/conflicts/'));
  expect(moved.filter((p) => !p.endsWith('.json'))).toHaveLength(3);
  expect(moved.filter((p) => p.endsWith('.json'))).toHaveLength(3);
  expect(moved.some((p) => /\.syncthing\.\d+\.theirs\.md$/.test(p))).toBe(true);
  expect(await callsSince(page, 'binder_tree', mark)).toHaveLength(0);
  await u.spineHistory.click();
  await expect(u.app).toHaveAttribute('data-view', 'history');
  await expect(u.historyTab('conflicts')).toHaveAttribute('aria-selected', 'true');
  await expect(u.conflictRows).toHaveCount(3);
  await expect(u.conflictRow('syncthing')).toContainText(PD);
  await expect(u.conflictRow('syncthing')).toContainText('Syncthing');
  await expect(u.conflictRow('dropbox')).toContainText('Cap Pos');
  await expect(u.conflictRow('dropbox')).toContainText('Dropbox');
  await expect(u.conflictRow('onedrive')).toContainText('Lanterns on the Water');
  await expect(u.conflictRow('onedrive')).toContainText('OneDrive');
  await u.conflictRow('syncthing').click();
  await expect(u.conflictView).toBeVisible();
  await expect(u.conflictView).toHaveAttribute('data-layout', 'side');
  await expect(u.conflictView.locator('ins')).toContainText(LAPTOP);
  await expect(u.conflictView.locator('del')).toHaveCount(0);
  await u.conflictRow('syncthing').focus();
  await page.keyboard.press('ArrowDown');
  await expect(u.conflictRow('dropbox')).toBeFocused();
  await expect(u.conflictView).toContainText('Cap Pos');
});

test('Keep mine asks first, then moves the copy to recovery: no version, the text stays, the badge counts down and goes', async ({ page }) => {
  const u = await openSample(page);
  await mock.dropConflictOf(page, PD, 'syncthing');
  await mock.dropConflictOf(page, 'Cap Pos', 'dropbox');
  const disk = await mock.disk(page);
  const versions = (await mock.history(page)).length;
  await openConflicts(page);
  await u.conflictRow('syncthing').click();
  const mark = await ipcMark(page);
  await u.conflictKeepMine.click();
  const confirm = page.getByTestId('conflict-keep-mine-confirm');
  await expect(confirm).toBeFocused();
  await expect(u.conflictView).toContainText('.kalem/recovery/');
  expect(await callsSince(page, 'conflict_resolve', mark)).toHaveLength(0);
  await page.keyboard.press('Escape');
  await expect(u.conflictKeepMine).toBeFocused();
  await u.conflictKeepMine.click();
  const theirs = Object.entries(await mock.disk(page)).find(([k]) => k.startsWith('.kalem/conflicts/') && k.includes('syncthing') && !k.endsWith('.json'))!;
  await confirm.click();
  const call = await waitForIpc(page, 'conflict_resolve', { since: mark });
  expect(call.args).toMatchObject({ resolution: { kind: 'mine' } });
  await expect(u.conflictsBadge).toHaveAttribute('aria-label', '1 sync conflict');
  await expect(u.conflictRows).toHaveCount(1);
  const after = await mock.disk(page);
  const pdPath = nodeIn(await mock.tree(page), PD).path;
  expect(after[pdPath]).toBe(disk[pdPath]);
  expect(Object.keys(after).filter((p) => p.startsWith('.kalem/conflicts/') && p.includes('syncthing'))).toEqual([]);
  expect(after[theirs[0].replace('.kalem/conflicts/', '.kalem/recovery/')]).toBe(theirs[1]);
  await expect(u.toasts.filter({ hasText: '.kalem/recovery/' })).toBeVisible();
  expect((await mock.history(page)).slice(versions).filter((v) => v.kind === 'resolve')).toEqual([]);
  await u.conflictRow('dropbox').click();
  await u.conflictKeepMine.click();
  await confirm.click();
  await expect(u.conflictsBadge).toHaveCount(0);
  await expect(page.getByTestId('conflict-empty')).toBeVisible();
});

test("Take theirs: a checkpoint first, theirs on disk with the scene's id, the open buffer reloads, a resolve version", async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, PD);
  const id = (await mock.findId(page, PD))!;
  await u.editor.click();
  await page.keyboard.press('Control+End');
  await page.keyboard.type(' Mine, typed just now.');
  await mock.dropConflictOf(page, PD, 'syncthing', `Rain drummed on the platform roof.\n\n${LAPTOP}\n`);
  await openConflicts(page);
  await u.conflictRow('syncthing').click();
  await expect(u.conflictView).toBeVisible();
  const mark = await ipcMark(page);
  await typeLate(page, ' And late.');
  await u.conflictTakeTheirs.click();
  await page.getByTestId('conflict-take-theirs-confirm').click();
  await waitForIpc(page, 'conflict_resolve', { since: mark });
  const cmds = (await callsSince(page, 'doc_write', mark)).length;
  expect(cmds).toBeGreaterThan(0);
  const order = (await page.evaluate(() => window.__kalemIpcLog!.map((e) => e.cmd))) as string[];
  expect(order.lastIndexOf('doc_write', order.lastIndexOf('conflict_resolve'))).toBeGreaterThan(-1);
  const raw = await mock.history(page);
  expect(raw.slice(-2).map((v) => [v.kind, v.reason])).toEqual([
    ['checkpoint', 'before_resolve'],
    ['resolve', null],
  ]);
  const cmp = (await page.evaluate(
    ([d, from]) => window.__kalemMock!.backend.handle('history_compare', { id: d, from, to: null, granularity: 'word' }),
    [id, raw.at(-2)!.id] as const,
  )) as { ops: { kind: string; text: string }[] };
  expect(cmp.ops.filter((o) => o.kind === 'delete').map((o) => o.text).join('')).toContain('Mine, typed just now. And late.');
  const pdPath = nodeIn(await mock.tree(page), PD).path;
  const file = (await mock.disk(page))[pdPath];
  expect(file).toContain(`id: ${id}`);
  expect(file).toContain(LAPTOP);
  expect((await paths(page)).filter((p) => p.startsWith('.kalem/conflicts/'))).toEqual([]);
  await expect(u.conflictsBadge).toHaveCount(0);
  await expect(u.toasts.filter({ hasText: "Took the other device's version." })).toBeVisible();
  await showView(page, 'write');
  await expect(u.editor).toContainText(LAPTOP);
  await expect(u.editor).not.toContainText('Mine, typed just now.');
  await u.editor.click();
  await page.keyboard.press('Control+End');
  await page.keyboard.type(' After.');
  const w = await waitForIpc(page, 'doc_write', { since: mark, match: (e) => (e.args as { body: string }).body.includes('After.') });
  expect((w.result as { kind: string }).kind).toBe('written');
});

test('Merge by hand: seeded with mine, theirs read-only beside it; Save writes it; bad YAML for kalem.yaml is refused inline', async ({ page, guard }) => {
  const u = await openSample(page);
  await mock.oneDrive(page, true);
  await mock.dropConflictOf(page, 'Cap Pos', 'onedrive', 'Surat itu tiba.\n');
  await openConflicts(page);
  await u.conflictRow('onedrive').click();
  await u.conflictMerge.click();
  await expect(u.conflictMergeText).toBeFocused();
  const mine = await u.conflictMergeText.inputValue();
  expect(mine).toContain('Ia tahu siapa yang menggambarnya.');
  await expect(u.conflictView.locator('pre')).toHaveText('Surat itu tiba.\n');
  await u.conflictMergeText.fill('Surat itu tiba, dihapus garam.\n');
  const mark = await ipcMark(page);
  await u.conflictMergeSave.click();
  const call = await waitForIpc(page, 'conflict_resolve', { since: mark });
  expect(call.args).toMatchObject({ resolution: { kind: 'merged', text: 'Surat itu tiba, dihapus garam.\n' } });
  const capPath = nodeIn(await mock.tree(page), 'Cap Pos').path;
  expect((await mock.disk(page))[capPath].split('\n---\n')[1]).toBe('Surat itu tiba, dihapus garam.\n');
  expect((await mock.history(page)).at(-1)!.kind).toBe('resolve');
  await expect(u.conflictsBadge).toHaveCount(0);

  const yaml = (await mock.disk(page))['kalem.yaml'];
  await mock.dropConflict(page, 'kalem.sync-conflict-20261022-101500-ABCDEFG.yaml', yaml.replace(/^title: .*$/m, 'title: "Kapal Lentera (laptop)"'));
  await expect(u.conflictsBadge).toHaveAttribute('aria-label', '1 sync conflict');
  await u.conflictRow('syncthing').click();
  await expect(u.conflictView).toContainText('Kapal Lentera (laptop)');
  await u.conflictMerge.click();
  await u.conflictMergeText.fill('title: [unclosed\n');
  guard.allow(/conflict_resolve rejected: .*"kind":"invalid"/);
  const bad = await ipcMark(page);
  await u.conflictMergeSave.click();
  await waitForIpc(page, 'conflict_resolve', { since: bad, allowError: true });
  await expect(page.getByTestId('conflict-merge-error')).toBeVisible();
  await expect(u.conflictMergeText).toHaveAttribute('aria-invalid', 'true');
  expect((await mock.disk(page))['kalem.yaml']).toBe(yaml);
  await expect(u.conflictsBadge).toHaveAttribute('aria-label', '1 sync conflict');
  await page.getByRole('button', { name: 'Cancel' }).click();
  await u.conflictTakeTheirs.click();
  await page.getByTestId('conflict-take-theirs-confirm').click();
  await expect(u.conflictsBadge).toHaveCount(0);
  expect((await mock.disk(page))['kalem.yaml']).toContain('Kapal Lentera (laptop)');
});

test("Kalem's own conflicting save is listed with source Kalem", async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, PD);
  await mock.conflictNext(page);
  await u.editor.click();
  await page.keyboard.press('Control+End');
  await page.keyboard.type(' Mine.');
  await waitForIpc(page, 'doc_write', { match: (e) => (e.result as { kind: string }).kind === 'conflict' });
  const list = (await page.evaluate(() => window.__kalemMock!.backend.handle('conflicts_list', {}))) as { source: string; title: string }[];
  expect(list).toEqual([expect.objectContaining({ source: 'kalem', title: PD })]);
  await closeProject(page);
  await openSample(page);
  await expect(u.conflictsBadge).toHaveAttribute('aria-label', '1 sync conflict');
  await openConflicts(page);
  await expect(u.conflictRow('kalem')).toContainText(PD);
});

test.describe('Indonesian', () => {
  test.use({ mockConfig: { settings: { locale: 'id' } } });
  test('the Conflicts tab in Bahasa Indonesia', async ({ page }) => {
    const u = await openSample(page);
    await mock.dropConflictOf(page, PD, 'dropbox');
    await mock.dropConflictOf(page, 'Cap Pos', 'dropbox');
    await expect(u.conflictsBadge).toHaveAttribute('aria-label', /2/);
    await openConflicts(page);
    await expect(u.historyTab('conflicts')).toHaveText(/Konflik/);
    await u.conflictRow('dropbox').first().click();
    await expect(u.conflictKeepMine).toHaveText('Pakai versiku');
    await expect(u.conflictTakeTheirs).toHaveText('Pakai versi lain');
  });
});

for (const locale of ['en', 'id'] as const) {
  test.describe(`Folder text merge (${locale})`, () => {
    test.use({ mockConfig: { settings: { locale } } });

    test('saves the text through the M3 conflict screen', async ({ page }) => {
      const u = await openSample(page);
      const disk = await mock.disk(page);
      const path = Object.keys(disk).find((key) => key.endsWith('Chapter 1 The Last Ferry/_folder.yaml'))!;
      const mine = disk[path];
      const saved = mine.replace(/^title: .*$/m, 'title: Saved folder');
      await mock.dropConflict(page, path.replace('_folder.yaml', '_folder.sync-conflict-20261022-101500.yaml'), saved);
      await openConflicts(page);
      await u.conflictRow('syncthing').click();
      await u.conflictMerge.click();
      await expect(u.conflictMergeText).toHaveValue(mine);
      const merged = mine.replace(/^title: .*$/m, 'title: Merged folder');
      await u.conflictMergeText.fill(merged);
      const mark = await ipcMark(page);
      await u.conflictMergeSave.click();
      const call = await waitForIpc(page, 'conflict_resolve', { since: mark });
      expect(call.args).toMatchObject({ resolution: { kind: 'merged', text: merged } });
      await expect(u.conflictsBadge).toHaveCount(0);
      expect((await mock.disk(page))[path]).toBe(merged);
      expect(nodeIn(await mock.tree(page), 'Merged folder').kind).toBe('folder');
    });
  });
}

test('outside a OneDrive folder, a OneDrive-looking name is a scene, not a conflict', async ({ page }) => {
  const u = await openSample(page);
  const info = await mock.dropConflictOf(page, 'Cap Pos', 'onedrive');
  expect(info).toBeNull();
  await expect(u.conflictsBadge).toHaveCount(0);
});

test('the conflict view: "+N −M" and both sides aligned paragraph by paragraph; a change far down is brought into view', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, PD);
  const body = (await mock.disk(page))[nodeIn(await mock.tree(page), PD).path].split('\n---\n')[1];
  const filler = Array.from({ length: 30 }, (_, i) => `Paragraph ${i + 1} of the long evening, the same on both devices.`).join('\n\n');
  await mock.externalEdit(page, (await mock.findId(page, PD))!, `${body}\n${filler}\n\nThe last line, as it was.\n`);
  await mock.dropConflictOf(page, PD, 'syncthing', `${body}\n${filler}\n\nThe last line, written on the laptop.\n`);
  await openConflicts(page);
  await u.conflictRow('syncthing').click();
  await expect(page.getByTestId('conflict-summary')).toContainText('+');
  await expect(page.getByTestId('conflict-summary')).toContainText('−');
  await expect(u.conflictView.locator('ins').first()).toBeInViewport();
  const head = u.conflictView.locator('header.chead');
  for (const el of [head.locator('h2'), page.getByTestId('conflict-keep-mine'), page.getByTestId('conflict-take-theirs'), page.getByTestId('conflict-merge')]) await expect(el).toBeInViewport();
  const headBottom = await head.evaluate((h) => h.getBoundingClientRect().bottom);
  const insTop = await u.conflictView.locator('ins').first().evaluate((e) => e.getBoundingClientRect().top);
  expect(insTop).toBeGreaterThan(headBottom);
  const tops = await u.conflictView.locator('.cell').evaluateAll((els) => els.map((e) => Math.round(e.getBoundingClientRect().top)));
  expect(tops.length).toBeGreaterThan(20);
  for (let i = 0; i < tops.length; i += 2) expect(tops[i + 1]).toBe(tops[i]);
  const widths = await u.conflictView.locator('.cell').evaluateAll((els) => els.slice(0, 2).map((e) => Math.round(e.getBoundingClientRect().width)));
  expect(widths[0]).toBe(widths[1]);
  await page.getByTestId('conflict-keep-mine').click();
  const ask = page.locator('.asking');
  await expect(page.getByTestId('conflict-keep-mine-confirm')).toBeFocused();
  await expect(ask).toBeInViewport({ ratio: 1 });
  const askTop = await ask.evaluate((e) => e.getBoundingClientRect().top);
  const headNow = await u.conflictView.locator('header.chead').evaluate((h) => h.getBoundingClientRect().bottom);
  expect(askTop).toBeGreaterThanOrEqual(headNow);
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('conflict-keep-mine')).toBeFocused();
  await page.getByTestId('conflict-merge').click();
  await expect(page.getByTestId('conflict-merge-text')).toBeFocused();
  expect(await page.locator('.view-col').evaluate((c) => c.scrollTop)).toBe(0);
  await expect(page.getByTestId('conflict-merge-text')).toBeInViewport();
});

