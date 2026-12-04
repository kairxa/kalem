import type { Locator, Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { t } from '../helpers/i18n';
import { appCalls, ipcCalls, ipcMark, mock, nodeIn, waitForIpc, timers } from '../helpers/ipc';
import { openRowMenu, openSample, openScene, showView, ui } from '../helpers/ui';
import { LANTERNS_ASSET } from '../helpers/images';

const OLD = 'Old Opening';
const AUTOSAVE_WAIT = 3_000;
const PRESS = { delay: 15 };

const deleteMenu = (page: Page, title: string) => ui(page).trash.rowMenu(title);
const toastsOf = (page: Page, kind: string) => page.locator(`[data-testid="toast"][data-kind="${kind}"]`);
const activeTestId = (page: Page) => page.evaluate(() => document.activeElement?.getAttribute('data-testid') ?? '');

async function openDeleteSheet(page: Page, title = OLD) {
  await deleteMenu(page, title).click();
  await ui(page).trash.delete.click();
  await expect(ui(page).confirm.sheet).toBeVisible();
}

async function fillTrash(page: Page) {
  const ids = await page.evaluate(async () => {
    const m = window.__kalemMock!;
    const b = m.backend;
    const entry = (await b.handle('codex_create', { kind: 'character', title: 'Temp Person', aliases: [], template: null })) as { id: string };
    const part = m.findId('Part Two: Undertow')!;
    const folder = (await b.handle('node_create', { parent: part, kind: 'folder', title: 'Bundle' })) as { id: string };
    const inFolder = [1, 2, 3].map((i) => m.externalAdd(folder.id, `Bundled ${i}`, `Text ${i}.\n`));
    const scenes = Array.from({ length: 10 }, (_, i) => m.externalAdd(part, `Spare ${i + 1}`, `Spare text ${i + 1}.\n`));
    return { entry: entry.id, folder: folder.id, inFolder, scenes };
  });
  await mock.externalTrash(page, ids.entry);
  await mock.externalTrash(page, ids.folder);
  for (const id of ids.scenes) await mock.externalTrash(page, id);
  return ids;
}

test.describe('the row menu and the Empty trash button (#14)', () => {
  test('every trash row has a ⋯ menu named "Actions for <title>" with Restore and Delete; Enter opens it and the arrows move', async ({ page }) => {
    const u = await openSample(page);
    const menu = deleteMenu(page, OLD);
    await expect(menu).toBeVisible();
    await expect(menu).toHaveAccessibleName(`Actions for ${OLD}`);
    await menu.focus();
    await page.keyboard.press('Enter');
    await expect(u.trash.restore).toBeVisible();
    await expect(u.trash.delete).toBeVisible();
    await expect(u.trash.delete).toHaveText(/Delete permanently/);
    const before = await activeTestId(page);
    await page.keyboard.press('ArrowDown');
    const after = await activeTestId(page);
    expect(after).not.toBe(before);
    expect(['binder-menu-restore', 'binder-menu-delete']).toContain(after);
    await page.keyboard.press('Escape');
    await expect(u.trash.delete).toBeHidden();
    await expect(menu).toBeFocused();
  });

  test('Delete permanently is in the danger ink (on hover, like every danger item): the same as "Move to trash" in a live row\'s menu, unlike Restore', async ({ page }) => {
    const u = await openSample(page);
    const colour = (loc: Locator) => loc.evaluate((el) => getComputedStyle(el).color);
    const hovered = async (loc: Locator) => {
      const rest = await colour(loc);
      await loc.hover();
      await expect.poll(() => colour(loc), { message: 'the hover ink differs from the resting ink' }).not.toBe(rest);
      let last = await colour(loc);
      await expect.poll(async () => ((await colour(loc)) === last ? true : ((last = await colour(loc)), false))).toBe(true);
      return last;
    };
    await deleteMenu(page, OLD).click();
    const dead = await hovered(u.trash.delete);
    const plain = await (async () => {
      await u.trash.restore.hover();
      await page.waitForTimeout(250);
      return colour(u.trash.restore);
    })();
    await page.keyboard.press('Escape');
    await openRowMenu(page, 'Cap Pos');
    const live = await hovered(u.menuItem('Move to trash'));
    expect(dead).toBe(live);
    expect(dead, 'Restore keeps the plain ink under the pointer').not.toBe(plain);
  });

  test('the open row menu stays inside the window (the last trash row sits near the bottom edge)', async ({ page }) => {
    const u = await openSample(page);
    await deleteMenu(page, OLD).click();
    await expect(u.trash.delete).toBeVisible();
    for (const item of [u.trash.restore, u.trash.delete]) {
      const b = (await item.boundingBox())!;
      expect(b.y, 'top').toBeGreaterThanOrEqual(0);
      expect(b.y + b.height, `bottom of the item vs the ${page.viewportSize()!.height} px window`).toBeLessThanOrEqual(page.viewportSize()!.height);
    }
  });

  test('Restore in the menu does what the restore button does', async ({ page }) => {
    const u = await openSample(page);
    await deleteMenu(page, OLD).click();
    await u.trash.restore.click();
    await expect(u.trashNode(OLD)).toHaveCount(0);
    await expect(u.node(OLD)).toBeVisible();
  });

  test('"Empty trash" shows only while the trash holds something', async ({ page }) => {
    const u = await openSample(page);
    await expect(u.trash.empty).toBeVisible();
    await expect(u.trash.empty).toHaveText(/Empty trash/);
    await u.restore(OLD).click();
    await expect(u.trashNode(OLD)).toHaveCount(0);
    await expect(u.trash.empty).toBeHidden();
    await mock.externalTrash(page, (await mock.findId(page, 'Cap Pos'))!);
    await expect(u.trash.empty).toBeVisible();
  });
});

test.describe('Delete permanently (#14)', () => {
  test('asks first: an alert dialog naming the item, a note about History, focus on Cancel and kept inside', async ({ page }) => {
    const u = await openSample(page);
    await openDeleteSheet(page);
    const sheet = u.confirm.sheet;
    await expect(sheet).toHaveAttribute('role', 'alertdialog');
    await expect(sheet).toHaveAttribute('aria-modal', 'true');
    const labelledBy = await sheet.getAttribute('aria-labelledby');
    expect(labelledBy).toBeTruthy();
    expect(await u.confirm.title.getAttribute('id')).toBe(labelledBy);
    await expect(u.confirm.title).toHaveText(`Delete “${OLD}” permanently?`);
    await expect(u.confirm.items).toHaveCount(1);
    await expect(u.confirm.items).toHaveAttribute('data-kind', 'doc');
    await expect(u.confirm.items).toContainText(OLD);
    await expect(u.confirm.note).toHaveText('You can still get it back from History (“Before deleting from the trash”).');
    await expect(u.confirm.cancel).toBeFocused();
    for (let i = 0; i < 4; i++) {
      await page.keyboard.press('Tab');
      expect(await sheet.evaluate((el) => el.contains(document.activeElement)), `Tab #${i + 1} left the sheet`).toBe(true);
    }
    await expect(u.confirm.ok).toHaveText('Delete permanently');
  });

  test('Escape and Cancel send nothing and give the focus back to the row\'s menu button', async ({ page }) => {
    const u = await openSample(page);
    for (const how of ['Escape', 'Cancel'] as const) {
      const mark = await ipcMark(page);
      await openDeleteSheet(page);
      if (how === 'Escape') await page.keyboard.press('Escape');
      else await u.confirm.cancel.click();
      await expect(u.confirm.sheet).toBeHidden();
      expect(await ipcCalls(page, 'trash_delete'), how).toEqual([]);
      expect((await appCalls(page, mark)).map((e) => e.cmd), how).not.toContain('trash_empty');
      await expect(deleteMenu(page, OLD), how).toBeFocused();
      await expect(u.trashNode(OLD)).toBeVisible();
    }
  });

  test('OK deletes once, removes the row, says History keeps a copy, and History gets a before_delete checkpoint', async ({ page }) => {
    const u = await openSample(page);
    const before = (await mock.history(page)).length;
    const id = nodeIn(await mock.tree(page), OLD).id;
    await openDeleteSheet(page);
    await u.confirm.ok.click();
    await waitForIpc(page, 'trash_delete');
    const calls = await ipcCalls(page, 'trash_delete');
    expect(calls).toHaveLength(1);
    expect(calls[0].args).toEqual({ id });
    await expect(u.confirm.sheet).toBeHidden();
    await expect(u.trashNode(OLD)).toHaveCount(0);
    await expect(toastsOf(page, 'info')).toContainText('Deleted permanently. History keeps a copy.');
    const history = await mock.history(page);
    expect(history).toHaveLength(before + 1);
    expect(history.at(-1)).toMatchObject({ kind: 'checkpoint', reason: 'before_delete' });
    expect(Object.keys(await mock.disk(page))).not.toContain('trash/Old Opening.md');
    await expect(u.trash.empty).toBeHidden();
  });

});

test.describe('images of a deleted scene', () => {
  test.use({ mockConfig: { seed: 'illustrated' } });

  test('the toast also says the one image nobody uses any more stays in _assets, and the file is still there', async ({ page }) => {
    const u = await openSample(page);
    await openRowMenu(page, 'Lanterns on the Water');
    await u.menuItem('Move to trash').click();
    await expect(u.trashNode('Lanterns on the Water')).toBeVisible();
    await openDeleteSheet(page, 'Lanterns on the Water');
    await u.confirm.ok.click();
    const toast = toastsOf(page, 'info');
    await expect(toast).toContainText('Deleted permanently. History keeps a copy.');
    await expect(toast).toContainText(t('en', 'trash.unusedImages1'));
    expect((await mock.assets(page)).map((a) => [a.path, a.refs])).toEqual([[LANTERNS_ASSET, 0]]);
  });
});

test.describe('without history', () => {
  test.use({ mockConfig: { historyLocation: 'broken' } });

  test('the note says it cannot be undone, the delete still happens and the toast does not promise a copy', async ({ page }) => {
    const u = await openSample(page);
    await openDeleteSheet(page);
    await expect(u.confirm.note).toHaveText("This can't be undone.");
    await u.confirm.ok.click();
    await expect(u.trashNode(OLD)).toHaveCount(0);
    await expect(toastsOf(page, 'info')).toContainText('Deleted permanently.');
    expect(((await toastsOf(page, 'info').first().innerText()) ?? '').trim()).toBe('Deleted permanently.');
    await expect(toastsOf(page, 'info')).not.toContainText('History keeps');
  });
});

test.describe('Empty trash (#14)', () => {
  test('lists the first 8 items with their kind, "and N more", then empties in one call', async ({ page }) => {
    const u = await openSample(page);
    const ids = await fillTrash(page);
    const top = (await mock.tree(page)).trash;
    expect(top.length).toBe(1 + 1 + 1 + ids.scenes.length);
    await expect(u.trashNode('Spare 10')).toBeVisible();
    await u.trash.empty.click();
    await expect(u.confirm.title).toHaveText('Empty the trash?');
    await expect(u.confirm.items).toHaveCount(8);
    await expect(u.confirm.more).toHaveText(`and ${top.length - 8} more`);
    const folder = u.confirm.items.filter({ hasText: 'Bundle' });
    await expect(folder).toHaveAttribute('data-kind', 'folder');
    await expect(folder).toContainText('with 3 scenes');
    const entry = u.confirm.items.filter({ hasText: 'Temp Person' });
    await expect(entry).toHaveAttribute('data-kind', 'entry');
    await expect(entry).toContainText('Character');
    await expect(u.confirm.items.first()).toHaveAttribute('data-kind', 'doc');
    await expect(u.confirm.ok).toHaveText('Empty trash');
    await u.confirm.ok.click();
    await waitForIpc(page, 'trash_empty');
    expect(await ipcCalls(page, 'trash_empty')).toHaveLength(1);
    await expect(u.trashList).toContainText('Trash is empty.');
    await expect(u.trash.empty).toBeHidden();
    expect((await mock.tree(page)).trash).toEqual([]);
    const disk = Object.keys(await mock.disk(page));
    expect(disk.filter((p) => p.startsWith('trash/'))).toEqual([]);
    expect((await mock.history(page)).at(-1)).toMatchObject({ reason: 'before_delete' });
  });

  test('after OK the focus never falls to the page: the editor when a scene is open, else the trash', async ({ page }) => {
    const u = await openSample(page);
    await u.trash.empty.click();
    await u.confirm.ok.click();
    await expect(u.trashList).toContainText('Trash is empty.');
    await expect.poll(() => activeTestId(page)).toBe('binder-trash');
    await openRowMenu(page, 'Platform at Dusk');
    await u.menuItem('Move to trash').click();
    await openScene(page, 'Lanterns on the Water');
    await openDeleteSheet(page, 'Platform at Dusk');
    await u.confirm.ok.click();
    await expect(u.trashNode('Platform at Dusk')).toHaveCount(0);
    await expect.poll(() => page.evaluate(() => !!document.activeElement?.closest('.cm-content'))).toBe(true);
    expect(await page.evaluate(() => document.activeElement === document.body)).toBe(false);
  });

  test('files History cannot hold are moved to .kalem/kept, and the toast says so', async ({ page }) => {
    const u = await openSample(page);
    const ids = await fillTrash(page);
    await mock.unheldFiles(page, ids.folder, ['scan.pdf', 'Bundled 1.sync-conflict-20261020-101010-ABCDEFG.md']);
    await expect(u.trashNode('Bundle')).toBeVisible();
    await u.trash.empty.click();
    await u.confirm.ok.click();
    await waitForIpc(page, 'trash_empty');
    const toast = toastsOf(page, 'info');
    await expect(toast).toContainText('Deleted permanently. History keeps a copy.');
    await expect(toast).toContainText(t('en', 'trash.kept', { count: 2 }));
  });

  test('with eight or fewer items there is no "and N more"', async ({ page }) => {
    const u = await openSample(page);
    await u.trash.empty.click();
    await expect(u.confirm.items).toHaveCount(1);
    await expect(u.confirm.more).toHaveCount(0);
  });

  test('a failure shows one error toast, refreshes the tree and keeps the rows', async ({ page, guard }) => {
    guard.allow(/trash_empty rejected/);
    guard.allow(/injected io/);
    const u = await openSample(page);
    await mock.failNext(page, 'trash_empty', 'io');
    const mark = await ipcMark(page);
    await u.trash.empty.click();
    await u.confirm.ok.click();
    await expect(toastsOf(page, 'error')).toHaveCount(1);
    await expect(u.trashNode(OLD)).toBeVisible();
    await waitForIpc(page, 'binder_tree', { since: mark });
    await expect(u.confirm.sheet).toBeHidden();
  });
});

test.describe('an open buffer of a deleted scene (#14)', () => {
  const PD = 'Platform at Dusk';

  async function dirtyPlatform(page: Page) {
    const u = await openSample(page);
    await openScene(page, PD);
    await timers.hold(page, 'editor.autosave');
    await u.editor.click();
    await page.keyboard.press('Control+End');
    await page.keyboard.type(' xyz', PRESS);
    const id = (await mock.findId(page, PD))!;
    return { u, id };
  }

  async function emptyFromHere(page: Page, id: string) {
    const u = ui(page);
    const mark = await ipcMark(page);
    await u.trash.empty.click();
    await u.confirm.ok.click();
    await waitForIpc(page, 'trash_empty', { since: mark });
    const cmds = await appCalls(page, mark);
    const names = cmds.map((e) => e.cmd);
    const write = names.findIndex((c, i) => c === 'doc_write' && (cmds[i].args as { id: string }).id === id);
    expect(write, 'doc_write of the open scene').toBeGreaterThanOrEqual(0);
    expect(write).toBeLessThan(names.indexOf('trash_empty'));
    await expect(u.editorEmpty).toBeVisible();
    expect(await timers.pending(page, 'editor.autosave')).toBe(0);
    await timers.release(page, 'editor.autosave');
    return ipcMark(page);
  }

  test('a scene moved to the trash from outside while it is being typed in: Empty trash writes it first, then shows the empty desk and writes nothing more', async ({ page }) => {
    const { u, id } = await dirtyPlatform(page);
    await mock.externalTrash(page, id);
    await expect(u.trashNode(PD)).toBeVisible();
    await expect(u.editor).toBeVisible();
    const afterEmpty = await emptyFromHere(page, id);
    await page.waitForTimeout(AUTOSAVE_WAIT);
    const later = (await appCalls(page, afterEmpty)).filter((e) => ['doc_write', 'recovery_save'].includes(e.cmd) && (e.args as { id?: string }).id === id);
    expect(later).toEqual([]);
    await expect(toastsOf(page, 'error')).toHaveCount(0);
    expect(Object.keys(await mock.disk(page)).filter((p) => p.startsWith('.kalem/recovery/'))).toEqual([]);
    expect((await mock.history(page)).at(-1)).toMatchObject({ reason: 'before_delete' });
  });

  test('the same when the scene\'s chapter is the thing that went to the trash', async ({ page }) => {
    const { u, id } = await dirtyPlatform(page);
    const chapter = (await mock.findId(page, 'Chapter 1: The Last Ferry'))!;
    await mock.externalTrash(page, chapter);
    await expect(u.trashNode('Chapter 1: The Last Ferry')).toBeVisible();
    await expect(u.editor).toBeVisible();
    const afterEmpty = await emptyFromHere(page, id);
    await page.waitForTimeout(AUTOSAVE_WAIT);
    const later = (await appCalls(page, afterEmpty)).filter((e) => ['doc_write', 'recovery_save'].includes(e.cmd));
    expect(later).toEqual([]);
    await expect(toastsOf(page, 'error')).toHaveCount(0);
  });
});

test.describe('recoverable from History (#15)', () => {
  for (const lang of ['en', 'id'] as const) {
    test.describe(lang, () => {
      test.use({ mockConfig: { settings: { locale: lang } } });

      test('after Empty trash History lists the checkpoint and restoring it brings the scene back', async ({ page }) => {
        const u = await openSample(page);
        await u.trash.empty.click();
        await u.confirm.ok.click();
        await waitForIpc(page, 'trash_empty');
        await expect(u.trashNode(OLD)).toHaveCount(0);
        await showView(page, 'history');
        await u.historyScope('project').check();
        const label = lang === 'en' ? 'before deleting from the trash' : 'sebelum menghapus dari Sampah';
        const row = page.locator('[data-testid="version-row"]').filter({ hasText: label });
        if (!(await row.first().isVisible())) {
          for (const toggle of await u.versionDayToggle.all()) if (await toggle.isVisible()) await toggle.click();
        }
        await expect(row.first()).toBeVisible();
        await row.first().click();
        const mark = await ipcMark(page);
        await u.restoreVersion.click();
        await u.restoreConfirm.click();
        await waitForIpc(page, 'history_restore', { since: mark });
        await showView(page, 'write');
        await expect(u.trashNode(OLD)).toBeVisible();
        const trashed = nodeIn(await mock.tree(page), OLD);
        const read = (await page.evaluate((id) => window.__kalemMock!.backend.handle('doc_read', { id }), trashed.id)) as { body: string };
        expect(read.body).toBe('It was a dark and stormy night.\n');
      });
    });
  }
});

test.describe('Indonesian (#27)', () => {
  test.use({ mockConfig: { settings: { locale: 'id' } } });

  test('the confirm sheet, its note and the toast are in Indonesian', async ({ page }) => {
    const u = await openSample(page);
    await u.trash.empty.click();
    await expect(u.confirm.title).toHaveText(t('id', 'confirm.emptyTitle'));
    await expect(u.confirm.note).toHaveText(t('id', 'confirm.noteHistory1'));
    await expect(u.confirm.cancel).toHaveText(t('id', 'confirm.cancel'));
    await expect(u.confirm.ok).toHaveText(t('id', 'trash.empty'));
    await u.confirm.cancel.click();
    await page.getByTestId('binder-trash-menu').first().click();
    await expect(u.trash.delete).toHaveText(t('id', 'trash.delete'));
    await u.trash.delete.click();
    await expect(u.confirm.title).toHaveText(t('id', 'confirm.deleteTitle', { title: OLD }));
    await u.confirm.ok.click();
    await expect(toastsOf(page, 'info')).toContainText(t('id', 'trash.deleted'));
  });
});

for (const scheme of ['dark', 'light'] as const) {
  test.describe(`axe, ${scheme} (#28)`, () => {
    test.use({ colorScheme: scheme });

    test('the confirm sheet for delete and for empty, and the open row menu', async ({ page }) => {
      const u = await openSample(page);
      await deleteMenu(page, OLD).click();
      await expect(u.trash.delete).toBeVisible();
      expect(await axe(page), 'row menu open').toEqual([]);
      await u.trash.delete.click();
      await expect(u.confirm.sheet).toBeVisible();
      expect(await axe(page), 'confirm delete').toEqual([]);
      await u.confirm.cancel.click();
      await u.trash.empty.click();
      await expect(u.confirm.sheet).toBeVisible();
      expect(await axe(page), 'confirm empty').toEqual([]);
    });
  });
}
