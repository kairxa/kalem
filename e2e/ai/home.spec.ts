import { expect, test } from '../fixtures';
import { aiText } from '../helpers/ai';
import { LARGE, aiTile, cmds, openHome, openSceneWithModel, openWithModel, panelOf, taskRequests } from '../helpers/aiTasks';
import { appCalls, ipcMark } from '../helpers/ipc';
import { selectText, ui } from '../helpers/ui';

test.use({ mockConfig: { seed: 'ai-memory' } });

test('the tile opens the list: no estimate, nothing sent; it is aria-expanded, never the place', async ({ page }) => {
  await openSceneWithModel(page, 'Platform at Dusk');
  const tile = aiTile(page);
  await expect(tile).toHaveAttribute('aria-expanded', 'false');
  await expect(tile).toHaveAttribute('aria-label', aiText('ai.spine.open'));
  const mark = await ipcMark(page);
  await tile.click();
  const panel = panelOf(page);
  await expect(panel).toHaveAttribute('data-view', 'home');
  await expect(tile).toHaveAttribute('aria-expanded', 'true');
  await expect(page.getByTestId('ai-home-feedback')).toBeFocused();
  expect((await cmds(page, mark)).filter((c) => c.startsWith('ai_task') || c === 'doc_write')).toEqual([]);
  expect(await taskRequests(page)).toEqual([]);
  await expect(page.locator('.spine [aria-current]')).toHaveCount(1);
  await expect(tile).not.toHaveAttribute('aria-current', /.*/);
  await tile.click();
  await expect(panel).toHaveCount(0);
  await expect(tile).toHaveAttribute('aria-expanded', 'false');
});

test('the list says what each task does; with no selection the scene tasks use the scene, with one the selection', async ({ page }) => {
  await openSceneWithModel(page, 'Platform at Dusk');
  await openHome(page);
  for (const task of ['feedback', 'edit', 'continuity', 'synopsis', 'unmark', 'codex']) {
    await expect(page.getByTestId(`ai-home-${task}`)).toContainText(aiText(`ai.home.${task}`));
  }
  await expect(page.getByTestId('ai-home-uses')).toHaveAttribute('data-uses', 'scene');
  await page.getByTestId('ai-home-feedback').click();
  await expect(panelOf(page)).toHaveAttribute('data-scope', 'scene');
  await expect(page.getByTestId('ai-panel-reads')).toHaveText(aiText('ai.reads.feedback'));
  await page.getByTestId('ai-panel-back').click();
  await expect(panelOf(page)).toHaveAttribute('data-view', 'home');
  await expect(page.getByTestId('ai-home-feedback')).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(panelOf(page)).toHaveCount(0);
  await selectText(page, 'Rain drummed');
  await aiTile(page).click();
  await expect(page.getByTestId('ai-home-uses')).toHaveAttribute('data-uses', 'selection');
  await page.getByTestId('ai-home-feedback').click();
  await expect(panelOf(page)).toHaveAttribute('data-scope', 'selection');
});

test('Ask is a row like the others: its view has the question box and Thinking; nothing is sent until Send', async ({ page }) => {
  await openSceneWithModel(page, 'Platform at Dusk', LARGE);
  await openHome(page);
  await expect(page.getByTestId('ai-home-ask')).toContainText(aiText('ai.home.ask'));
  await page.getByTestId('ai-home-ask').click();
  const panel = panelOf(page);
  await expect(panel).toHaveAttribute('data-task', 'ask');
  await expect(page.getByTestId('ai-ask-input')).toBeFocused();
  await expect(page.getByTestId('ai-panel-reads')).toHaveText(aiText('ai.reads.ask'));
  const mark = await ipcMark(page);
  await page.getByTestId('ai-ask-input').fill('When does the ferry first appear?');
  await expect(page.getByTestId('ai-send-tokens')).toBeVisible();
  const estimates = (await appCalls(page, mark)).filter((c) => c.cmd === 'ai_task_estimate');
  expect(estimates.length).toBeGreaterThanOrEqual(1);
  expect((estimates.at(-1)!.args as { task: { question: string } }).task.question).toBe('When does the ferry first appear?');
  expect(await taskRequests(page)).toEqual([]);
  await page.getByTestId('ai-panel-back').click();
  await expect(page.getByTestId('ai-home-ask')).toBeFocused();
});

test('Ask opened on a selection points to Feedback, which opens on that text', async ({ page }) => {
  await openSceneWithModel(page, 'Platform at Dusk');
  await selectText(page, 'Rain drummed');
  await page.keyboard.press('Control+Shift+A');
  await expect(panelOf(page)).toHaveAttribute('data-task', 'ask');
  await expect(page.getByTestId('ai-ask-selection')).toContainText(aiText('ai.ask.selection'));
  await page.getByTestId('ai-ask-to-feedback').click();
  await expect(panelOf(page)).toHaveAttribute('data-task', 'feedback');
  await expect(panelOf(page)).toHaveAttribute('data-scope', 'selection');
});

test('one thinking level, set on the list: the task views say it and their estimate carries it; memory tasks have none', async ({ page }) => {
  await openSceneWithModel(page, 'Platform at Dusk');
  await openHome(page);
  const think = page.getByTestId('ai-home-think');
  await expect(think.locator('input[data-think="low"]')).toBeChecked();
  await expect(think).toContainText(aiText('ai.home.thinkFor'));
  await think.locator('input[data-think="high"]').check();
  const mark = await ipcMark(page);
  await page.getByTestId('ai-home-feedback').click();
  await expect(page.getByTestId('ai-send-think')).toHaveAttribute('data-think', 'high');
  await expect(page.getByTestId('ai-panel-think')).toHaveCount(0);
  expect(((await appCalls(page, mark)).find((c) => c.cmd === 'ai_task_estimate')!.args as { think?: string }).think).toBe('high');
  await page.getByTestId('ai-panel-back').click();
  await page.getByTestId('ai-home-ask').click();
  await page.getByTestId('ai-ask-input').fill('Who waits?');
  await expect(page.getByTestId('ai-send-think')).toHaveAttribute('data-think', 'high');
  await page.getByTestId('ai-panel-back').click();
  await page.getByTestId('ai-home-synopsis').click();
  await expect(page.getByTestId('ai-send-tokens')).toBeVisible();
  await expect(page.getByTestId('ai-send-think')).toHaveCount(0);
});

test('on a narrow desk the panel folds Contents and gives them back on close, unless the writer reopened them', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 860 });
  await openSceneWithModel(page, 'Platform at Dusk');
  const toggle = ui(page).contentsToggle;
  await expect(toggle).toHaveAttribute('aria-expanded', 'true');
  await aiTile(page).click();
  await expect(toggle).toHaveAttribute('aria-expanded', 'false');
  await page.keyboard.press('Escape');
  await expect(toggle).toHaveAttribute('aria-expanded', 'true');
  await aiTile(page).click();
  await expect(toggle).toHaveAttribute('aria-expanded', 'false');
  await toggle.click();
  await expect(toggle).toHaveAttribute('aria-expanded', 'true');
  await expect(page.getByTestId('write-view')).toHaveClass(/tight/);
  await aiTile(page).click();
  await expect(panelOf(page)).toHaveCount(0);
  await expect(toggle).toHaveAttribute('aria-expanded', 'true');
  await expect(page.getByTestId('write-view')).not.toHaveClass(/tight/);
});

test('no scene open: the scene rows say so and do nothing; the book rows still work', async ({ page }) => {
  await openWithModel(page);
  await openHome(page);
  const row = page.getByTestId('ai-home-feedback');
  await expect(row).toHaveAttribute('aria-disabled', 'true');
  await expect(page.getByTestId('ai-home-uses')).toHaveText(aiText('ai.panel.noScene'));
  await row.dispatchEvent('click');
  await expect(panelOf(page)).toHaveAttribute('data-view', 'home');
  await page.getByTestId('ai-home-codex').click();
  await expect(panelOf(page)).toHaveAttribute('data-task', 'codex');
});
