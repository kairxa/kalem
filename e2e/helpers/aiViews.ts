import { expect, type Locator, type Page } from '@playwright/test';

import { ai, openAiSettings, openMemorySheet, openSampleWith } from './ai';
import { openHome, expectEstimate, openSceneWithModel, openTask, panelOf, taggedNotes } from './aiTasks';

export const AI_VIEWS = ['nothing', 'key-form', 'chatgpt-waiting', 'signed-in', 'plan-off', 'unavailable', 'test-failed'] as const;
export type AiView = (typeof AI_VIEWS)[number];

const LARGE = { provider: 'anthropic', model: 'anthropic-large' } as const;
const OLLAMA = { provider: 'ollama', model: 'llama3.2' } as const;

export async function showAiView(page: Page, view: AiView): Promise<Locator> {
  await openSampleWith(page, async () => {
    if (view === 'unavailable') await ai(page).chatgptAvailable(false);
    if (view === 'test-failed') {
      await ai(page).connect('anthropic');
      await ai(page).model({ provider: 'anthropic', model: 'anthropic-small' });
      await ai(page).reply({ failure: 'usage_limit', detail: '429' });
    }
  });
  const section = await openAiSettings(page);
  switch (view) {
    case 'key-form':
      await page.locator('[data-testid="ai-provider"][data-provider="anthropic"]').getByTestId('ai-key-add').click();
      await expect(page.getByTestId('ai-key-input')).toBeFocused();
      break;
    case 'chatgpt-waiting':
      await ai(page).signin('chatgpt', 'hold');
      await page.getByTestId('ai-chatgpt-continue').click();
      await expect(page.getByTestId('ai-signin-waiting')).toBeVisible();
      break;
    case 'signed-in':
      await page.getByTestId('ai-chatgpt-continue').click();
      await expect(page.getByTestId('ai-chatgpt-disclosure')).toBeVisible();
      break;
    case 'plan-off':
      await ai(page).signin('chatgpt', 'no_plan');
      await page.getByTestId('ai-chatgpt-continue').click();
      await expect(page.getByTestId('ai-chatgpt-enable')).toBeVisible();
      break;
    case 'unavailable':
      await expect(page.locator('[data-testid="ai-provider"][data-provider="chatgpt"]')).toHaveAttribute('data-state', 'unavailable');
      break;
    case 'test-failed':
      await page.getByTestId('ai-test').click();
      await expect(page.getByTestId('ai-test-result')).toHaveAttribute('data-state', 'failed');
      break;
  }
  return section;
}

export type SheetView = 'consent' | 'estimate' | 'running' | 'partial';

export async function showSheetView(page: Page, view: SheetView): Promise<Locator> {
  await openSampleWith(page, async () => {
    if (view === 'consent') {
      await ai(page).connect('anthropic');
      await ai(page).model(LARGE);
    } else {
      await ai(page).model(OLLAMA);
    }
    if (view === 'running') await ai(page).holdBuild(1);
    if (view === 'partial') await ai(page).replies([{ text: 'not json' }, { text: JSON.stringify({ summary: 'Fine.' }) }]);
  });
  await openMemorySheet(page);
  const sheet = page.getByTestId('ai-memory-sheet');
  if (view === 'estimate') return sheet;
  await page.getByTestId('ai-memory-start').click();
  if (view === 'consent') {
    const consent = page.getByTestId('ai-consent');
    await expect(consent).toBeVisible();
    return consent;
  }
  if (view === 'running') {
    await expect(sheet).toHaveAttribute('data-phase', 'running');
    await expect(page.getByTestId('ai-memory-progress')).toHaveAttribute('aria-valuenow', '1');
  } else {
    await expect(page.getByTestId('ai-memory-result')).toHaveAttribute('data-state', 'partial');
  }
  return sheet;
}

export const PANEL_VIEWS = ['home', 'estimate', 'running', 'notes', 'edits', 'synopsis', 'answer', 'codex'] as const;
export type PanelView = (typeof PANEL_VIEWS)[number];

const PANEL_SCENE = 'Lanterns on the Water';
const NOTE_REPLY = JSON.stringify([
  { quote: 'The ferry was late', problem: 'Chapter 1 has the last ferry leaving at dusk.', entries: ['Kai'] },
  { quote: 'brass lantern', problem: 'The Codex calls it a paper lantern.', entries: ['brasslnt'] },
  { quote: 'Eleven years', problem: 'Kai left in 1978, more than eleven years before.', entries: ['Kai Asano'] },
]);
const EDIT_REPLY = JSON.stringify([
  { old: 'close enough', new: 'near enough', why: 'Avoids “close” twice.' },
  { old: 'like it owed him money', new: 'as if it owed him money', why: 'Matches “as if” above.' },
]);

export async function showPanelView(page: Page, view: PanelView): Promise<Locator> {
  await openSceneWithModel(page, view === 'synopsis' ? 'Platform at Dusk' : PANEL_SCENE, OLLAMA);
  const panel = panelOf(page);
  const result = page.getByTestId('ai-result');
  switch (view) {
    case 'home':
      await openHome(page);
      break;
    case 'estimate':
      await openTask(page, 'ai-continuity');
      await expectEstimate(page);
      break;
    case 'running':
      await openTask(page, 'ai-feedback');
      await expectEstimate(page);
      await ai(page).hold('task');
      await page.getByTestId('ai-panel-go').click();
      await expect(panel).toHaveAttribute('data-phase', 'running');
      break;
    case 'notes':
      await ai(page).reply({ text: NOTE_REPLY });
      await openTask(page, 'ai-continuity');
      await expectEstimate(page);
      await page.getByTestId('ai-panel-go').click();
      await expect(result).toHaveAttribute('data-state', 'done');
      await expect(page.locator('[data-testid="comment-note"][data-tag="ai"]')).toHaveCount(3);
      break;
    case 'edits':
      await ai(page).reply({ text: EDIT_REPLY });
      await openTask(page, 'ai-edit');
      await expectEstimate(page);
      await page.getByTestId('ai-panel-go').click();
      await expect(result).toHaveAttribute('data-state', 'done');
      break;
    case 'synopsis':
      await ai(page).reply({ text: 'Mara waits for the last ferry in the rain; the ticket clerk knows Kai is not coming, and she stays anyway.' });
      await openTask(page, 'ai-synopsis');
      await expectEstimate(page);
      await page.getByTestId('ai-panel-go').click();
      await expect(page.getByTestId('ai-synopsis-proposal')).toHaveCount(1);
      break;
    case 'answer':
      await ai(page).reply({ text: 'Mara waits on the pier [S3 "stood at the end of the pier"]; in the first chapter she waits on the platform [S1 "Rain drummed on the platform roof"].' });
      await openTask(page, 'ai-ask', 'key');
      await page.getByTestId('ai-ask-input').fill('Where does Mara wait?');
      await expect(page.getByTestId('ai-send-tokens')).toBeVisible();
      await page.getByTestId('ai-panel-go').click();
      await expect(page.getByTestId('ai-ask-cite')).toHaveCount(2);
      break;
    case 'codex':
      await openTask(page, 'ai-codex');
      await expect(page.getByTestId('ai-codex-suggestion')).toHaveCount(3);
      break;
  }
  return panel;
}

export async function showTaggedWrite(page: Page): Promise<Locator> {
  await openSceneWithModel(page, PANEL_SCENE, OLLAMA);
  const notes = taggedNotes(page);
  await expect(notes).toHaveCount(4);
  await expect(notes.first().locator('.nh span')).toHaveText('AI note');
  return page.getByTestId('write-view');
}
