import type { Page } from '@playwright/test';

import { SAMPLE_TITLE } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { ai } from '../helpers/ai';
import { cmds, openSceneWithModel, openTask, panelOf, taskRequests } from '../helpers/aiTasks';
import { ipcMark } from '../helpers/ipc';
import { cmSelection, openScene, setCaret, ui } from '../helpers/ui';

test.use({ mockConfig: { seed: 'ai-memory' } });

const ANSWER = 'Mara waits in the rain [S1 "Rain drummed on the platform roof"], and the lanterns drift [S3 "a sentence nobody wrote"].';
const kalemFiles = (page: Page) => page.evaluate(() => Object.keys(window.__kalemMock!.disk()).filter((k) => k.startsWith('.kalem/')).sort());

async function ask(page: Page, question = 'Where does Mara wait?'): Promise<void> {
  await openTask(page, 'ai-ask', 'key');
  const box = page.getByTestId('ai-ask-input');
  await expect(box).toBeFocused();
  await box.fill(question);
  await expect(page.getByTestId('ai-send-tokens')).toBeVisible();
}

test('the question is estimated live; Enter is one ai_task_run; two cites; the answer is text', async ({ page }) => {
  await openSceneWithModel(page, 'Platform at Dusk');
  const files = await kalemFiles(page);
  await ai(page).reply({ text: `${ANSWER} <img src=x onerror="window.__xss=1">` });
  await ask(page);
  await expect(panelOf(page)).toHaveAttribute('data-task', 'ask');
  await expect(panelOf(page)).toHaveAttribute('data-scope', 'book');
  const mark = await ipcMark(page);
  await page.getByTestId('ai-ask-input').press('Enter');
  await expect(page.getByTestId('ai-ask-answer')).toBeVisible();
  expect((await cmds(page, mark)).filter((c) => c === 'ai_task_run')).toHaveLength(1);
  const [r] = await taskRequests(page);
  expect(r.text).toBe('Question: Where does Mara wait?');
  expect(r.shared).toContain('## Scene S1: Platform at Dusk');
  const cites = page.getByTestId('ai-ask-cite');
  await expect(cites).toHaveCount(2);
  await expect(cites.nth(0)).toHaveAttribute('data-found', 'true');
  await expect(cites.nth(1)).toHaveAttribute('data-found', 'false');
  const answer = page.getByTestId('ai-ask-answer');
  await expect(answer).toContainText('<img src=x onerror="window.__xss=1">');
  await expect(answer.locator('img')).toHaveCount(0);
  expect(await page.evaluate(() => (window as unknown as { __xss?: number }).__xss)).toBeUndefined();
  expect(await kalemFiles(page)).toEqual(files);
});

test('a found cite selects the quote even after typing above it; an unfound one opens its scene', async ({ page }) => {
  await openSceneWithModel(page, 'Lanterns on the Water');
  await ai(page).reply({ text: ANSWER });
  await ask(page);
  await page.getByTestId('ai-panel-go').click();
  await expect(page.getByTestId('ai-ask-cite')).toHaveCount(2);
  await openScene(page, 'Toko Alat Tulis Kisaragi');
  await page.getByTestId('ai-ask-cite').nth(1).click();
  await expect(ui(page).sceneTitle).toHaveText('Lanterns on the Water');
  await openScene(page, 'Platform at Dusk');
  await setCaret(page, 0);
  await page.keyboard.type('Before it all. ');
  await page.getByTestId('ai-ask-cite').nth(0).click();
  await expect(ui(page).sceneTitle).toHaveText('Platform at Dusk');
  await expect.poll(async () => (await cmSelection(page)).text).toBe('Rain drummed on the platform roof');
  expect((await cmSelection(page)).from).toBe('Before it all. '.length);
});

test('a project change clears the answer', async ({ page }) => {
  await openSceneWithModel(page, 'Platform at Dusk');
  await ai(page).reply({ text: ANSWER });
  await ask(page);
  await page.getByTestId('ai-panel-go').click();
  await expect(page.getByTestId('ai-ask-answer')).toBeVisible();
  await page.getByTestId('project-close').click();
  await expect(ui(page).welcome).toBeVisible();
  await expect(page.getByTestId('ai-ask-answer')).toHaveCount(0);
  await ui(page).recent(SAMPLE_TITLE).click();
  await expect(ui(page).tree).toBeVisible();
  await openScene(page, 'Platform at Dusk');
  await openTask(page, 'ai-ask', 'key');
  await expect(page.getByTestId('ai-ask-answer')).toHaveCount(0);
  await expect(page.getByTestId('ai-ask-input')).toHaveValue('');
});
