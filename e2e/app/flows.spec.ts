import { SAMPLE_ROOT } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { callsSince, diskFile, ipcCalls, ipcMark, mock, readIpcLog, waitForIpc, timers } from '../helpers/ipc';
import { childTitles, createScene, gotoWelcome, openSample, openScene, pointerDrag } from '../helpers/ui';

const CH1 = 'Chapter 1: The Last Ferry';
const CH1_SCENES = ['Platform at Dusk', 'Toko Alat Tulis Kisaragi', 'Lanterns on the Water'];

test.describe('project', () => {
  test('opens the sample project from Recent', async ({ page }) => {
    const u = await openSample(page);
    expect(await childTitles(page, CH1)).toEqual(CH1_SCENES);
    await expect(u.trashNode('Old Opening')).toBeVisible();
    await expect(u.editorEmpty).toBeVisible();
    expect((await ipcCalls(page, 'project_open')).at(-1)?.args).toEqual({ path: SAMPLE_ROOT });
  });

  test('opens a project through the folder dialog', async ({ page }) => {
    const u = await gotoWelcome(page);
    await mock.dialog(page, SAMPLE_ROOT);
    await u.welcomeOpen.click();
    await expect(u.node(CH1)).toBeVisible();
  });

  test('creates a new project from the welcome screen', async ({ page }) => {
    const u = await gotoWelcome(page);
    await mock.dialog(page, '/home/writer/kalem-projects');
    await u.welcomeTitle.fill('Novel Baru');
    await u.welcomeCreate.click();
    const call = await waitForIpc(page, 'project_create');
    expect(call.args).toMatchObject({ title: 'Novel Baru' });
    expect((call.args as { path: string }).path).toMatch(/^\/home\/writer\/kalem-projects\/.+/);
    await expect(u.tree).toBeVisible();
    await expect(page.getByText('No scenes yet.')).toBeVisible();
  });

  test('a cancelled dialog does nothing', async ({ page }) => {
    const u = await gotoWelcome(page);
    await mock.dialog(page, null);
    await u.welcomeOpen.click();
    await page.waitForTimeout(200);
    await expect(u.welcome).toBeVisible();
    expect(await ipcCalls(page, 'project_open')).toEqual([]);
  });
});

test.describe('editor and autosave', () => {
  test('create a scene, type, autosave about 1 s after the last key', async ({ page }) => {
    const u = await openSample(page);
    await u.node('Lanterns on the Water').click();
    const id = await createScene(page, 'Adegan Baru');
    await expect(u.sceneTitle).toHaveText('Adegan Baru');

    await u.editor.click();
    await page.keyboard.type('Malam itu hujan. The rain kept on.', { delay: 10 });
    await expect(u.saveState).toHaveAttribute('data-state', 'saved', { timeout: 15_000 });

    const mark = await ipcMark(page);
    await page.evaluate(() => {
      const w = window as unknown as { __flowKeys: number[] };
      w.__flowKeys = [];
      document.addEventListener('keydown', () => w.__flowKeys.push(performance.now()), { capture: true });
    });
    const writeSeen = page.evaluate(
      (m) =>
        new Promise<number>((resolve) => {
          const t0 = performance.now();
          const iv = setInterval(() => {
            const hit = (window.__kalemIpcLog ?? []).slice(m).find((e) => e.type === 'invoke' && e.cmd === 'doc_write' && e.error === undefined);
            if (hit) {
              clearInterval(iv);
              resolve(performance.now());
            } else if (performance.now() - t0 > 5000) {
              clearInterval(iv);
              resolve(-1);
            }
          }, 10);
        }),
      mark,
    );
    await page.keyboard.type(' Ya', { delay: 10 });
    await expect(u.saveState).toHaveAttribute('data-state', /dirty|saving/);

    const write = await waitForIpc(page, 'doc_write', { since: mark, timeout: 4000 });
    const writeAt = await writeSeen;
    const lastKey = await page.evaluate(() => Math.max(...(window as unknown as { __flowKeys: number[] }).__flowKeys));
    expect(writeAt, 'the write was seen in the page').toBeGreaterThan(0);
    expect(writeAt - lastKey).toBeGreaterThan(700);
    expect(writeAt - lastKey).toBeLessThan(2500);
    expect(write.args).toMatchObject({ id, body: expect.stringContaining('Malam itu hujan. The rain kept on. Ya') });
    expect((await readIpcLog(page)).slice(mark).filter((e) => e.cmd === 'doc_write')).toHaveLength(1);

    await expect(u.saveState).toHaveAttribute('data-state', 'saved');
    expect(await diskFile(page, '/Untitled scene.md')).toBeUndefined();
    const file = await diskFile(page, '/Adegan Baru.md');
    expect(file).toContain('title: "Adegan Baru"');
    expect(file).toMatch(/\n---\nMalam itu hujan\. The rain kept on\. Ya$/);
  });

  test('switching scenes keeps each text', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Kai Returns');
    await u.editor.click();
    await page.keyboard.type('Kai kembali.');
    await openScene(page, 'Cap Pos');
    await expect(u.editor).toContainText('Surat itu tiba');
    await waitForIpc(page, 'doc_write', { match: (e) => (e.args as { body: string }).body === 'Kai kembali.' });
    await openScene(page, 'Kai Returns');
    await expect(u.editor).toHaveText('Kai kembali.');
  });

  test('an external edit reloads a clean scene quietly', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Cap Pos');
    const id = (await mock.findId(page, 'Cap Pos'))!;
    await mock.externalEdit(page, id, 'Diubah di ponsel.\n');
    await expect(u.editor).toHaveText('Diubah di ponsel.');
    await expect(u.toasts).toHaveCount(0);
  });
});

test.describe('binder', () => {
  test('reorder by pointer drag', async ({ page }) => {
    const u = await openSample(page);
    const mark = await ipcMark(page);
    await pointerDrag(page, u.node('Platform at Dusk'), u.node('Lanterns on the Water'), 0.8);
    const move = await waitForIpc(page, 'node_move', { since: mark });
    expect(move.args).toMatchObject({ index: 2 });
    await expect.poll(() => childTitles(page, CH1)).toEqual([CH1_SCENES[1], CH1_SCENES[2], CH1_SCENES[0]]);
  });

  test('reorder by Alt+ArrowDown and Alt+ArrowUp', async ({ page }) => {
    const u = await openSample(page);
    await u.node('Platform at Dusk').click();
    await u.node('Platform at Dusk').press('Alt+ArrowDown');
    await expect.poll(() => childTitles(page, CH1)).toEqual([CH1_SCENES[1], CH1_SCENES[0], CH1_SCENES[2]]);
    await expect(u.node('Platform at Dusk')).toBeFocused();
    await u.node('Platform at Dusk').press('Alt+ArrowUp');
    await expect.poll(() => childTitles(page, CH1)).toEqual(CH1_SCENES);
    expect(await ipcCalls(page, 'node_move')).toHaveLength(2);
  });

  test('trash and restore', async ({ page }) => {
    const u = await openSample(page);
    await u.node('Lanterns on the Water').hover();
    await u.nodeMenu('Lanterns on the Water').click();
    await u.menuItem('Move to trash').click();
    await waitForIpc(page, 'node_trash');
    await expect(u.node('Lanterns on the Water')).toHaveCount(0);
    await expect(u.trashNode('Lanterns on the Water')).toBeVisible();

    await u.restore('Lanterns on the Water').click();
    await waitForIpc(page, 'node_restore');
    await expect(u.trashNode('Lanterns on the Water')).toHaveCount(0);
    expect(await childTitles(page, CH1)).toEqual(CH1_SCENES);
  });

  test('rename changes the title and, by default, the file name', async ({ page }) => {
    const u = await openSample(page);
    await u.node('Cap Pos').dblclick();
    await u.renameInput.fill('Perangko Laut');
    await u.renameInput.press('Enter');
    await expect(u.node('Perangko Laut')).toHaveAttribute('data-path', /\/Perangko Laut\.md$/);
    expect(await diskFile(page, '/Cap Pos.md')).toBeUndefined();
    expect(await diskFile(page, '/Perangko Laut.md')).toContain('title: "Perangko Laut"');
  });

  test('double-click rename keeps the keys while the scene loads', async ({ page }) => {
    const u = await openSample(page);
    await page.evaluate(() => window.__kalemMock!.latency(80));
    await u.node('Cap Pos').dblclick();
    await page.waitForTimeout(400);
    await expect(u.renameInput).toBeFocused();
    await page.keyboard.press('ControlOrMeta+a');
    await page.keyboard.type('Perangko Laut');
    await page.keyboard.press('Enter');
    await expect(u.node('Perangko Laut')).toBeVisible();
  });

  test('Rename from the row menu works for folders and scenes', async ({ page }) => {
    const u = await openSample(page);
    for (const [from, to] of [
      ['Part Two: Undertow', 'Bagian Dua'],
      ['Kai Returns', 'Kai Pulang'],
    ]) {
      const row = page.locator('[role="treeitem"]', { hasText: from });
      await row.hover();
      await row.getByTestId('binder-node-menu').click();
      await page.getByTestId('binder-menu-rename').click();
      await page.waitForTimeout(200);
      await expect(u.renameInput).toBeFocused();
      await page.keyboard.press('ControlOrMeta+a');
      await page.keyboard.type(to);
      await page.keyboard.press('Enter');
      await expect(u.node(to)).toBeVisible();
    }
  });

  test('clicking the scene title renames it; Esc cancels', async ({ page }) => {
    const u = await openScene(await openSample(page).then(() => page), 'Cap Pos');
    await u.sceneTitle.click();
    const input = page.getByTestId('scene-title-input');
    await expect(input).toBeFocused();
    await page.keyboard.press('ControlOrMeta+a');
    await page.keyboard.type('Perangko Laut');
    await page.keyboard.press('Enter');
    await expect(u.sceneTitle).toHaveText('Perangko Laut');
    await expect(u.node('Perangko Laut')).toHaveAttribute('data-path', /\/Perangko Laut\.md$/);
    expect(await diskFile(page, '/Perangko Laut.md')).toContain('title: "Perangko Laut"');
    await expect(page.locator('.cm-content')).toBeFocused();

    await u.sceneTitle.click();
    await page.keyboard.type(' x');
    await page.keyboard.press('Escape');
    await expect(u.sceneTitle).toHaveText('Perangko Laut');
  });

  test('Ctrl+\\ folds the Contents sheet', async ({ page }) => {
    const u = await openSample(page);
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'true');
    await page.keyboard.press('Control+Backslash');
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
    await expect(u.contents).toHaveAttribute('inert', '');
    await u.contentsToggle.click();
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'true');
  });
});

test.describe('binder groups (seed series)', () => {
  test.use({ mockConfig: { seed: 'series' } });
  test.setTimeout(60_000);

  test('a row being renamed keeps its box and its keys when a scene syncs in above it', async ({ page }) => {
    test.slow();
    const u = await openSample(page);
    for (const index of [63, 64, 127]) {
      const id = await page.evaluate((i) => document.querySelectorAll<HTMLElement>('[role="treeitem"]')[i].dataset.nodeId!, index);
      const row = page.locator(`[role="treeitem"][data-node-id="${id}"]`);
      await row.scrollIntoViewIfNeeded();
      await row.focus();
      await row.press('F2');
      await expect(u.renameInput).toBeFocused();
      await u.renameInput.evaluate((el) => (el.dataset.probe = '1'));
      const mark = await ipcMark(page);
      await page.keyboard.press('ControlOrMeta+a');
      await page.keyboard.type('The Fe');
      await mock.externalAdd(page, CH1, `Synced ${index}`, '');
      await expect(u.node(`Synced ${index}`)).toBeAttached();
      expect(await page.evaluate((i) => document.querySelectorAll<HTMLElement>('[role="treeitem"]')[i + 1].dataset.nodeId, index)).toBe(id);
      await expect(u.renameInput).toBeFocused();
      expect(await u.renameInput.evaluate((el) => el.dataset.probe)).toBe('1');
      expect(await callsSince(page, 'node_rename', mark)).toEqual([]);
      await page.keyboard.type(`rry ${index}`);
      await page.keyboard.press('Enter');
      await expect(row.getByTestId('binder-node-title')).toHaveText(`The Ferry ${index}`);
      expect((await callsSince(page, 'node_rename', mark)).map((c) => (c.args as { title: string }).title)).toEqual([`The Ferry ${index}`]);
    }
  });
});

test.describe('save failures', () => {
  test('Busy three times shows "Not saved", then recovers', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Kai Returns');
    await page.evaluate(() => {
      const seen: string[] = ((window as unknown as { __saveMarks: string[] }).__saveMarks = []);
      const record = () => {
        const el = document.querySelector<HTMLElement>('[data-testid="save-state"]');
        const mark = el ? `${el.dataset.state}|${el.textContent?.trim()}` : 'none';
        if (seen.at(-1) !== mark) seen.push(mark);
      };
      new MutationObserver(record).observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true });
      record();
    });
    await mock.busy(page, 3);
    await u.editor.click();
    await page.keyboard.insertText('Terkunci.');
    const marks = () => page.evaluate(() => (window as unknown as { __saveMarks: string[] }).__saveMarks);
    await expect.poll(marks, { timeout: 8000 }).toContain('unsaved|Not saved');
    await expect(u.saveState).toHaveAttribute('data-state', 'saved', { timeout: 5000 });
    expect((await marks()).at(-1)).toBe('saved|Saved');
    expect(await diskFile(page, '/Kai Returns.md')).toMatch(/Terkunci\.$/);
    const writes = await ipcCalls(page, 'doc_write');
    expect(writes.map((w) => (w.result as { kind: string }).kind)).toEqual(['busy', 'busy', 'busy', 'written']);
  });

  test('alpha.2 (U1 review fix): Compare from focus mode leaves focus mode for History', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Cap Pos');
    await mock.conflictNext(page);
    await u.editor.click();
    await page.keyboard.press('End');
    await page.keyboard.type(' Versi saya.');
    const toast = u.toasts.filter({ hasText: 'compare both in History' });
    await expect(toast).toBeVisible({ timeout: 4000 });
    await page.keyboard.press('Control+Period');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await toast.getByTestId('toast-action').click();
    await expect(u.app).toHaveAttribute('data-focus', 'false');
    await expect(page.getByTestId('conflict-view')).toBeVisible();
  });

  test('Conflict keeps mine and shows a toast; its Compare opens both in History (alpha.2 U1)', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Cap Pos');
    await mock.conflictNext(page);
    await u.editor.click();
    await page.keyboard.press('End');
    await page.keyboard.insertText(' Versi saya.');
    const toast = u.toasts.filter({ hasText: 'This scene changed in another app too. Kalem kept your version; compare both in History.' });
    await expect(toast).toBeVisible({ timeout: 4000 });
    await expect(toast).not.toContainText('.kalem/conflicts/');
    await expect(toast.locator('p')).toHaveAttribute('title', /^\.kalem\/conflicts\/.+\.theirs\.md$/);
    await expect(u.saveState).toHaveAttribute('data-state', 'saved');
    const writes = await ipcCalls(page, 'doc_write');
    expect(writes.map((w) => (w.result as { kind: string }).kind)).toEqual(['conflict', 'written']);
    const conflict = writes[0].result as { theirs_hash: string; saved_to: string };
    expect((writes[1].args as { baseHash: string }).baseHash).toBe(conflict.theirs_hash);
    expect(await diskFile(page, '/Cap Pos.md')).toContain('Versi saya.');
    await toast.getByTestId('toast-action').click();
    await expect(toast).toHaveCount(0);
    await expect(page.getByTestId('conflict-view')).toBeVisible();
    await expect(page.getByTestId('conflict-view').locator('h2')).toHaveText('Cap Pos');
    await expect(page.getByTestId('conflict-keep-mine')).toBeVisible();
  });

  test('a failing command shows an error toast, not an exception', async ({ page, guard }) => {
    const u = await openSample(page);
    guard.allow(/injected io/);
    await mock.failNext(page, 'node_create', 'io', 'injected io');
    await u.newScene.click();
    await expect(u.toasts.filter({ hasText: 'injected io' })).toBeVisible();
  });
});

test.describe('data safety', () => {
  test('a scene removed on disk while dirty keeps its text and backs it up', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Cap Pos');
    const id = (await mock.findId(page, 'Cap Pos'))!;
    await timers.hold(page, 'editor.autosave');
    await u.editor.click();
    await page.keyboard.press('Control+End');
    await page.keyboard.type(' Paragraf yang belum tersimpan.');
    await mock.externalRemove(page, id);
    await expect(u.toasts.filter({ hasText: '.kalem/recovery/' })).toBeVisible();
    await timers.release(page, 'editor.autosave');
    await expect(u.editor).toContainText('Paragraf yang belum tersimpan.');
    await expect(u.saveState).toHaveAttribute('data-state', 'unsaved');
    const disk = await mock.disk(page);
    const backup = Object.entries(disk).find(([p]) => p.startsWith('.kalem/recovery/Cap Pos.'));
    expect(backup?.[1]).toContain('Paragraf yang belum tersimpan.');
  });

  test('closing the project with a locked scene saves the text to a recovery file', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Cap Pos');
    await mock.busy(page, Infinity);
    await u.editor.click();
    await page.keyboard.type(' Teks terkunci.');
    await u.projectMenuOpen.click();
    await u.projectClose.click();
    await expect(u.welcome).toBeVisible({ timeout: 8000 });
    const disk = await mock.disk(page);
    const backup = Object.entries(disk).find(([p]) => p.startsWith('.kalem/recovery/'));
    expect(backup?.[1]).toContain('Teks terkunci.');
  });

  test('a title changed on another device shows in the Write view', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Cap Pos');
    const id = (await mock.findId(page, 'Cap Pos'))!;
    await mock.externalMetaEdit(page, id, { title: 'Cap Pos (dari ponsel)' });
    await expect(u.sceneTitle).toHaveText('Cap Pos (dari ponsel)');
    await expect(u.node('Cap Pos (dari ponsel)')).toBeVisible();
  });

  test('a locked file on open shows an error toast, not a crash', async ({ page, guard }) => {
    guard.allow(/file is busy/);
    const u = await openSample(page);
    await mock.busyRead(page, 1);
    await u.node('Cap Pos').click();
    const toast = u.toasts.filter({ hasText: 'Another file operation is still finishing. Try again in a moment.' });
    await expect(toast).toBeVisible();
    await expect(toast).toHaveAttribute('data-raw-error', /file is busy/);
    await u.node('Cap Pos').click();
    await expect(u.sceneTitle).toHaveText('Cap Pos');
  });

  test('releasing a drag over the editor moves nothing', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    const before = await childTitles(page, 'Chapter 1: The Last Ferry');
    const s = (await u.node('Kai Returns').boundingBox())!;
    const e = (await u.editor.boundingBox())!;
    await page.mouse.move(s.x + s.width / 2, s.y + s.height / 2);
    await page.mouse.down();
    await page.mouse.move(s.x + s.width / 2, s.y + s.height / 2 + 8, { steps: 3 });
    await page.mouse.move(e.x + e.width / 2, s.y + s.height / 2 - 60, { steps: 12 });
    await page.mouse.up();
    await page.waitForTimeout(200);
    expect(await ipcCalls(page, 'node_move')).toEqual([]);
    expect(await childTitles(page, 'Chapter 1: The Last Ferry')).toEqual(before);
  });
});

test('every M1a command used by the flows is logged with timing', async ({ page }) => {
  await openSample(page);
  const log = await readIpcLog(page);
  expect(log.length).toBeGreaterThan(0);
  for (const e of log) expect(e).toHaveProperty('ms');
  expect(log.map((e) => e.cmd)).toEqual(expect.arrayContaining(['recent_projects', 'project_open']));
});
