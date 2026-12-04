import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { appCalls, diskFile, ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { openSample, openScene, pickTag, ui } from '../helpers/ui';

const fileLines = async (page: Page, title: string) => (await diskFile(page, `/${title}.md`))!.split('\n');

function lineDiff(a: string[], b: string[]) {
  return { added: b.filter((l) => !a.includes(l)), removed: a.filter((l) => !b.includes(l)) };
}

test.beforeEach(async ({ page }) => {
  await openSample(page);
});

test('the sample shows every status tint and its labels on the rows', async ({ page }) => {
  const u = ui(page);
  await expect(u.node('Platform at Dusk')).toHaveAttribute('data-status', 'done');
  await expect(u.node('Toko Alat Tulis Kisaragi')).toHaveAttribute('data-status', 'revised');
  await expect(u.node('Lanterns on the Water')).toHaveAttribute('data-status', 'draft');
  await expect(u.node('Kai Returns')).toHaveAttribute('data-status', 'todo');
  await expect(u.node('Lanterns on the Water')).toHaveAttribute('data-label', 'interlude');
  await expect(u.labelMark('Lanterns on the Water')).toBeVisible();
  await expect(u.labelMark('Cap Pos')).toBeVisible();
  await expect(u.labelMark('Platform at Dusk')).toHaveCount(0);
});

test('row menu: Status ▸ Draft, then No status; only the status line changes', async ({ page }) => {
  const u = ui(page);
  const before = await fileLines(page, 'Kai Returns');
  const mark = await ipcMark(page);
  await pickTag(page, 'Kai Returns', 'status', 'draft');
  await expect(u.node('Kai Returns')).toHaveAttribute('data-status', 'draft');
  const call = await waitForIpc(page, 'doc_set_meta', { since: mark });
  expect(call.args).toMatchObject({ patch: { status: 'draft' } });
  expect(Object.keys((call.args as { patch: object }).patch)).toEqual(['status']);
  let after = await fileLines(page, 'Kai Returns');
  expect(lineDiff(before, after)).toEqual({ added: ['status: draft'], removed: ['status: todo'] });

  await pickTag(page, 'Kai Returns', 'status', 'none');
  await expect(u.node('Kai Returns')).not.toHaveAttribute('data-status', /./);
  after = await fileLines(page, 'Kai Returns');
  expect(lineDiff(before, after)).toEqual({ added: [], removed: ['status: todo'] });
  expect((await appCalls(page, mark)).map((c) => c.cmd)).not.toContain('binder_tree');
});

test('row menu: Label ▸ a named label, then No label', async ({ page }) => {
  const u = ui(page);
  const before = await fileLines(page, 'Platform at Dusk');
  const mark = await ipcMark(page);
  await pickTag(page, 'Platform at Dusk', 'label', 'flashback');
  await expect(u.node('Platform at Dusk')).toHaveAttribute('data-label', 'flashback');
  await expect(u.labelMark('Platform at Dusk')).toBeVisible();
  const added = lineDiff(before, await fileLines(page, 'Platform at Dusk'));
  expect(added).toEqual({ added: ['label: flashback'], removed: [] });

  await pickTag(page, 'Platform at Dusk', 'label', 'none');
  await expect(u.node('Platform at Dusk')).not.toHaveAttribute('data-label', /./);
  await expect(u.labelMark('Platform at Dusk')).toHaveCount(0);
  expect(await fileLines(page, 'Platform at Dusk')).toEqual(before);
  expect((await appCalls(page, mark)).map((c) => c.cmd)).not.toContain('binder_tree');
});

test('the radio items show the current choice and translated names', async ({ page }) => {
  await pickTag(page, 'Cap Pos', 'status', 'revised');
  await ui(page).nodeMenu('Cap Pos').click();
  const item = page.getByTestId('binder-menu-status-revised');
  if (!(await item.isVisible())) await page.getByTestId('binder-menu-status').click();
  await expect(item).toHaveAttribute('aria-checked', 'true');
  await expect(item).toHaveText(/Revised/);
  await expect(page.getByTestId('binder-menu-status-draft')).toHaveAttribute('aria-checked', 'false');
  await page.keyboard.press('Escape');
});

test('kicker chip: shows the scene status and sets it through the same choices', async ({ page }) => {
  const u = await openScene(page, 'Cap Pos');
  await expect(u.statusChip).toHaveText(/Draft/);
  const mark = await ipcMark(page);
  await u.statusChip.click();
  await page.getByTestId('binder-menu-status-revised').or(page.getByRole('menuitemradio', { name: 'Revised' })).first().click();
  await expect(u.statusChip).toHaveText(/Revised/);
  await expect(u.node('Cap Pos')).toHaveAttribute('data-status', 'revised');
  await waitForIpc(page, 'doc_set_meta', { since: mark });
  expect(await fileLines(page, 'Cap Pos')).toContain('status: revised');
  expect((await appCalls(page, mark)).map((c) => c.cmd)).not.toContain('binder_tree');
});

test('a status kalem.yaml does not list shows as its id, in nezumi', async ({ page }) => {
  const u = await openScene(page, 'Cap Pos');
  const id = (await mock.findId(page, 'Cap Pos'))!;
  await mock.externalMetaEdit(page, id, { status: 'wip' });
  await expect(u.node('Cap Pos')).toHaveAttribute('data-status', 'wip');
  await expect(u.statusChip).toHaveText(/wip/);
  const color = await u.statusChip.evaluate((el) => getComputedStyle(el).color);
  const nezumi = await page.evaluate(() => {
    const probe = document.createElement('span');
    probe.style.color = 'var(--nezumi)';
    document.body.append(probe);
    const c = getComputedStyle(probe).color;
    probe.remove();
    return c;
  });
  expect(color).toBe(nezumi);
});

test('clicking the kicker chip again closes its menu', async ({ page }) => {
  const u = await openScene(page, 'Cap Pos');
  const menu = page.getByTestId('status-menu');
  await u.statusChip.click();
  await expect(menu).toBeVisible();
  await u.statusChip.click();
  await expect(menu).toBeHidden();
  await expect(u.statusChip).toHaveAttribute('aria-expanded', 'false');
});

test('a hand-typed `Draft` is the defined draft: tinted ai and listed once', async ({ page }) => {
  const u = await openScene(page, 'Kai Returns');
  const id = (await mock.findId(page, 'Kai Returns'))!;
  await mock.externalMetaEdit(page, id, { status: 'Draft' });
  await expect(u.node('Kai Returns')).toHaveAttribute('data-status', 'Draft');
  await expect(u.statusChip).toHaveClass(/c-ai/);
  await u.statusChip.click();
  await expect(page.getByRole('menuitemradio', { name: 'Draft', exact: true })).toHaveCount(1);
  await expect(page.getByRole('menuitemradio', { name: 'Draft', exact: true })).toHaveAttribute('aria-checked', 'true');
  await page.keyboard.press('Escape');
});
