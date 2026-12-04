import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { ai, aiText, parseMemory } from '../helpers/ai';
import { cmds, expectEstimate, historyOf, openSceneWithModel, openTask, panelOf, sendAndWait, taskRequests } from '../helpers/aiTasks';
import { ipcMark } from '../helpers/ipc';
import { ui } from '../helpers/ui';

test.use({ mockConfig: { seed: 'ai-memory' } });

const SCENE = 'Platform at Dusk';
const synopsisOf = (page: Page, title: string) =>
  page.evaluate((t) => {
    const v = window.__kalemMock!.backend.aiView()!;
    const id = window.__kalemMock!.findId(t);
    return v.scenes.find((s) => s.id === id)?.synopsis ?? v.folders?.find((f) => f.id === id)?.synopsis ?? null;
  }, title);
const memorySummary = (page: Page, title: string) =>
  page.evaluate((t) => window.__kalemMock!.disk()[`.kalem/ai/scenes/${window.__kalemMock!.findId(t)}.json`], title).then((x) => parseMemory(x!).summary);

test('From story memory: the summary with 0 requests; Use is one doc_set_meta in an Apply version; Undo puts the old one back', async ({ page }) => {
  await openSceneWithModel(page, SCENE);
  const old = await synopsisOf(page, SCENE);
  const summary = await memorySummary(page, SCENE);
  await openTask(page, 'ai-synopsis');
  await page.getByTestId('ai-synopsis-proposal-memory').click();
  const p = page.getByTestId('ai-synopsis-proposal');
  await expect(p).toHaveCount(1);
  await expect(p).toContainText(summary);
  await expect(p).toContainText(old!);
  expect(await ai(page).requests()).toEqual([]);
  const mark = await ipcMark(page);
  await page.getByTestId('ai-synopsis-proposal-use').click();
  await expect(p).toHaveAttribute('data-state', 'used');
  await expect.poll(() => synopsisOf(page, SCENE)).toBe(summary);
  const order = (await cmds(page, mark)).filter((c) => ['history_checkpoint', 'doc_set_meta', 'ai_commit'].includes(c));
  expect(order).toEqual(['history_checkpoint', 'doc_set_meta', 'ai_commit']);
  expect((await historyOf(page)).at(-1)).toMatchObject({ kind: 'apply', origin: 'ai', title: aiText('ai.version.synopsis') });
  const toast = page.getByTestId('toast').filter({ hasText: aiText('ai.synopsis.replaced') });
  await expect(toast).toBeVisible();
  await toast.getByTestId('toast-action').click();
  await expect.poll(() => synopsisOf(page, SCENE)).toBe(old);
});

test('a stale memory (the scene changed since it was built) is not offered', async ({ page }) => {
  await openSceneWithModel(page, SCENE);
  await ui(page).editor.click();
  await page.keyboard.press('Control+End');
  await page.keyboard.type(' Then the rain stopped.');
  await openTask(page, 'ai-synopsis');
  await expect(page.getByTestId('ai-send-tokens')).toBeVisible();
  await expect(page.getByTestId('ai-synopsis-proposal-memory')).toHaveCount(0);
});

test('Discard writes nothing', async ({ page }) => {
  await openSceneWithModel(page, SCENE);
  const old = await synopsisOf(page, SCENE);
  await openTask(page, 'ai-synopsis');
  await expectEstimate(page);
  await ai(page).reply({ text: 'Mara waits on the platform.\n\nThe rain does not stop.' });
  await sendAndWait(page, 'done');
  const p = page.getByTestId('ai-synopsis-proposal');
  await expect(p).toContainText('Mara waits on the platform. The rain does not stop.');
  const mark = await ipcMark(page);
  await page.getByTestId('ai-synopsis-proposal-discard').click();
  await expect(p).toHaveAttribute('data-state', 'discarded');
  await page.waitForTimeout(300);
  expect((await cmds(page, mark)).filter((c) => c === 'doc_set_meta' || c === 'ai_commit' || c === 'history_checkpoint')).toEqual([]);
  expect(await synopsisOf(page, SCENE)).toBe(old);
});

test('a chapter: one proposal per scene and the chapter; Use all is one version; a scene changed meanwhile is stale and skipped', async ({ page }) => {
  await openSceneWithModel(page, SCENE);
  await openTask(page, 'ai-synopsis');
  await expectEstimate(page);
  await page.locator('[data-testid="ai-panel-scope"] input[value="chapter"]').check();
  await expect(panelOf(page)).toHaveAttribute('data-scope', 'chapter');
  await expect.poll(async () => (await page.getByTestId('ai-send-tokens').getAttribute('data-in')) !== null).toBe(true);
  await ai(page).replies([{ text: 'The chapter.' }, { text: 'One.' }, { text: 'Two.' }, { text: 'Three.' }]);
  await sendAndWait(page, 'done');
  expect((await taskRequests(page)).map((r) => r.text!.split('\n')[0])).toEqual([
    'Folder: Chapter 1: The Last Ferry',
    expect.stringMatching(/^Scene id: /),
    expect.stringMatching(/^Scene id: /),
    expect.stringMatching(/^Scene id: /),
  ]);
  const rows = page.getByTestId('ai-synopsis-proposal');
  await expect(rows).toHaveCount(4);
  await ui(page).editor.click();
  await page.keyboard.press('End');
  await page.keyboard.type(' Still raining.');
  const platform = rows.filter({ hasText: 'One.' });
  await expect(platform).toHaveAttribute('data-stale', 'true');
  const before = (await historyOf(page)).length;
  const mark = await ipcMark(page);
  await page.getByTestId('ai-synopsis-use-all').click();
  await expect(rows.filter({ hasText: 'Two.' })).toHaveAttribute('data-state', 'used');
  await expect(platform).toHaveAttribute('data-state', 'open');
  expect((await cmds(page, mark)).filter((c) => c === 'doc_set_meta')).toHaveLength(3);
  expect((await cmds(page, mark)).filter((c) => c === 'ai_commit')).toHaveLength(1);
  const h = await historyOf(page);
  expect(h.filter((v) => v.kind === 'apply').length).toBe((h.slice(0, before).filter((v) => v.kind === 'apply').length) + 1);
  expect(await synopsisOf(page, 'Chapter 1: The Last Ferry')).toBe('The chapter.');
  expect(await synopsisOf(page, SCENE)).not.toBe('One.');
});
