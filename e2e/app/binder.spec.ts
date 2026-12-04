import { expect, test } from '../fixtures';
import { callsSince, ipcMark, mock, nodeIn, waitForIpc } from '../helpers/ipc';
import { openSample, openScene, showView } from '../helpers/ui';
import { EXTERNAL_CHANGE } from '../../src/lib/ipc/types/events';

test('WebKitGTK keeps the manuscript rows interactive after a remote restore', async ({ page }) => {
  await page.addInitScript(() => {
    Object.assign(window, { __KALEM_OS: 'linux' });
    Object.defineProperty(navigator, 'userAgent', {
      value: 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15',
    });
  });
  const active = 'Platform at Dusk';
  const restored = 'Old Opening';
  const u = await openSample(page);
  await openScene(page, active);
  const rows = u.tree.getByRole('treeitem');
  const before = await rows.count();
  const id = await mock.findId(page, restored);
  await expect(u.trashNode(restored)).toHaveCount(1);

  await page.evaluate(async ([id, event]) => {
    const { app, emit } = window.__kalemMock!;
    await app.ipc.nodeRestore(id!);
    await emit(event, { kind: 'tree_changed' });
  }, [id, EXTERNAL_CHANGE] as const);

  await expect(u.trashNode(restored)).toHaveCount(0);
  await expect(rows).toHaveCount(before + 1);
  await expect(u.sceneTitle).toHaveText(active);
  await expect(u.tree.locator('.chunk').first()).toHaveCSS('content-visibility', 'visible');
  await u.node(restored).click();
  await expect(u.sceneTitle).toHaveText(restored);
});

for (const entry of ['binder button', 'chapter menu'] as const) {
  test(`the ${entry} opens a new scene with the keys in Write`, async ({ page }) => {
    const u = await openSample(page);
    const since = await ipcMark(page);
    if (entry === 'binder button') {
      await u.newScene.press('Enter');
    } else {
      await showView(page, 'corkboard');
      await u.node('Chapter 1: The Last Ferry').press('Shift+F10');
      await page.getByRole('menuitem', { name: 'New scene', exact: true }).click();
    }

    const made = await waitForIpc(page, 'node_create', { since });
    const { id } = made.result as { id: string };
    const row = u.tree.locator(`[data-node-id="${id}"]`);
    await expect(u.editor).toBeFocused();
    await page.keyboard.type('A line in the new scene.');
    await expect(u.editor).toHaveText('A line in the new scene.');
    await expect(row).toHaveAttribute('aria-selected', 'true');
    await expect(row).toHaveAttribute('tabindex', '0');
    await expect(u.tree.locator('[tabindex="0"][role="treeitem"]')).toHaveCount(1);

    await showView(page, 'corkboard');
    await showView(page, 'write');
    await expect(u.editor).toBeFocused();
    await row.press('F2');
    await expect(u.renameInput).toBeFocused();
    await u.renameInput.press('Escape');
    await expect(row).toBeFocused();
    await row.press('ArrowUp');
    await expect(row).not.toBeFocused();
    await expect(u.tree.locator('[tabindex="0"][role="treeitem"]')).toBeFocused();
  });
}

test('clearing the selection makes New folder a top-level folder', async ({ page }) => {
  await openSample(page);
  const tree = await mock.tree(page);
  const root = tree.manuscript.id;
  const chapter = nodeIn(tree, 'Chapter 1: The Last Ferry');
  const row = page.getByTestId('binder-node').filter({ hasText: 'Chapter 1: The Last Ferry' });

  const parentOfNextFolder = async () => {
    const mark = await ipcMark(page);
    await page.getByTestId('new-folder').click();
    const calls = await callsSince(page, 'node_create', mark);
    return (calls[0]?.args as { parent?: string } | undefined)?.parent;
  };

  await row.click();
  expect(await parentOfNextFolder()).toBe(chapter.id);

  await page.locator('[data-section-head="manuscript"]').click();
  expect(await parentOfNextFolder()).toBe(root);

  await row.click();
  await row.focus();
  await page.keyboard.press('Escape');
  expect(await parentOfNextFolder()).toBe(root);
});
