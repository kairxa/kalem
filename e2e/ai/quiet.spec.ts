import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { ai, openAiSettings } from '../helpers/ai';
import { OLLAMA, TASK_ITEMS, openEditorMenu, openFormatMenu, openWithModel } from '../helpers/aiTasks';
import { appCalls, ipcMark, waitForIpc } from '../helpers/ipc';
import { pickOption } from '../helpers/select';
import { openScene, selectText, ui } from '../helpers/ui';

test.use({ mockConfig: { seed: 'ai-memory' } });

async function itemsShown(page: Page): Promise<{ bubble: string[]; editor: string[]; format: string[]; tile: number }> {
  await selectText(page, 'Rain drummed');
  await expect(page.getByTestId('format-bubble')).toBeVisible();
  const bubble = await page.locator('[data-testid="format-bubble"] [data-group="extension"], [data-testid^="format-ai-"]').evaluateAll((els) => els.map((e) => e.getAttribute('data-testid')!));
  const editor = await (await openEditorMenu(page)).locator('[data-testid^="editor-menu-ai-"]').evaluateAll((els) => els.map((e) => e.getAttribute('data-testid')!));
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('editor-menu')).toHaveCount(0);
  const format = await (await openFormatMenu(page)).locator('[data-testid^="format-menu-ai-"]').evaluateAll((els) => els.map((e) => e.getAttribute('data-testid')!));
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('format-menu')).toHaveCount(0);
  const tile = await page.getByTestId('ai-tile').count();
  return { bubble, editor, format, tile };
}

test('no model: no task item anywhere, nothing sent while opening, typing and saving, one ai_overview at start-up', async ({ page }) => {
  await openWithModel(page, null);
  await openScene(page, 'Platform at Dusk');
  expect(await itemsShown(page)).toEqual({ bubble: [], editor: [], format: [], tile: 0 });
  const mark = await ipcMark(page);
  await ui(page).editor.click();
  await page.keyboard.press('End');
  await page.keyboard.type(' The rain went on.');
  await waitForIpc(page, 'doc_write', { since: mark, timeout: 8_000 });
  expect(await ai(page).requests()).toEqual([]);
  const overviews = (await appCalls(page)).filter((e) => e.cmd === 'ai_overview');
  expect(overviews.length).toBe(1);
  const aiCmds = (await appCalls(page)).map((e) => e.cmd).filter((c) => c.startsWith('ai_task') || c === 'ai_place');
  expect(aiCmds).toEqual([]);
});

test('a model at start-up registers every task item in the editor menu, Edit and Feedback in the bubble, the spine tile; the Format menu stays formatting only', async ({ page }) => {
  await openWithModel(page, OLLAMA);
  await openScene(page, 'Platform at Dusk');
  const shown = await itemsShown(page);
  expect(shown.format).toEqual([]);
  expect(shown.tile).toBe(1);
  expect(shown.editor.sort()).toEqual(TASK_ITEMS.map((i) => `editor-menu-${i}`).sort());
  expect(shown.bubble.sort()).toEqual(['format-ai-edit', 'format-ai-feedback']);
  expect(await ai(page).requests()).toEqual([]);
});

test('choosing a model in Settings adds the items; clearing it removes them, with no reload', async ({ page }) => {
  await openWithModel(page, null);
  await openScene(page, 'Platform at Dusk');
  expect((await itemsShown(page)).tile).toBe(0);
  const loads: string[] = [];
  page.on('load', () => loads.push(page.url()));
  await openAiSettings(page);
  await pickOption(page, 'ai-model-select', 'ollama:llama3.2');
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('settings-sheet')).toHaveCount(0);
  await expect.poll(async () => (await itemsShown(page)).editor.length).toBe(TASK_ITEMS.length);
  expect((await itemsShown(page)).tile).toBe(1);
  await ai(page).model(null);
  await openAiSettings(page);
  const box = page.getByTestId('ai-memory-keep-fresh');
  await box.click();
  await expect.poll(async () => (await ai(page).state()).settings.keepFresh).toBe(true);
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('settings-sheet')).toHaveCount(0);
  await expect.poll(async () => (await itemsShown(page)).editor).toEqual([]);
  expect((await itemsShown(page)).tile).toBe(0);
  expect(loads).toEqual([]);
  expect((await ai(page).requests()).filter((r) => r.kind !== 'models')).toEqual([]);
});
