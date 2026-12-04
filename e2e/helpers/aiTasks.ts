import { expect, type Locator, type Page } from '@playwright/test';

import { SAMPLE_TITLE } from '../../src/dev/mock-backend';
import type { AiModelRef } from '../../src/lib/ipc/types/AiModelRef';
import { ai, type AiRequest } from './ai';
import { appCalls } from './ipc';
import { gotoWelcome, openScene, settled, ui } from './ui';

export const OLLAMA = { provider: 'ollama', model: 'llama3.2' } as const satisfies AiModelRef;
export const LARGE = { provider: 'anthropic', model: 'anthropic-large' } as const satisfies AiModelRef;
export const TASK_ITEMS = ['ai-edit', 'ai-feedback', 'ai-continuity', 'ai-synopsis', 'ai-codex', 'ai-ask', 'ai-unmark'] as const;
export type TaskItem = (typeof TASK_ITEMS)[number];

export type TaskRequest = AiRequest & { task?: string; shared?: string; instructions?: string; maxOutput?: number | null };

export async function openWithModel(page: Page, model: AiModelRef | null = OLLAMA, setup?: () => Promise<unknown>): Promise<void> {
  await gotoWelcome(page);
  await ai(page).model(model);
  await setup?.();
  await page.reload();
  const u = ui(page);
  await expect(u.welcome).toBeVisible();
  await u.recent(SAMPLE_TITLE).click();
  await expect(u.tree).toBeVisible();
  await settled(page);
}

export async function openSceneWithModel(page: Page, title: string, model: AiModelRef | null = OLLAMA, setup?: () => Promise<unknown>): Promise<void> {
  await openWithModel(page, model, setup);
  await openScene(page, title);
}

export const panelOf = (page: Page): Locator => page.getByTestId('ai-panel');

export const aiTile = (page: Page): Locator => page.getByTestId('ai-tile');

export async function openHome(page: Page): Promise<Locator> {
  const panel = panelOf(page);
  if (await panel.isVisible()) {
    if ((await panel.getAttribute('data-view')) !== 'home') await page.getByTestId('ai-panel-back').click();
  } else {
    await aiTile(page).click();
  }
  await expect(panel).toHaveAttribute('data-view', 'home');
  return panel;
}

export async function openFormatMenu(page: Page): Promise<Locator> {
  await page.getByTestId('format-menu-open').click();
  const menu = page.getByTestId('format-menu');
  await expect(menu).toBeVisible();
  return menu;
}

export async function openEditorMenu(page: Page): Promise<Locator> {
  await page.keyboard.press('Shift+F10');
  const menu = page.getByTestId('editor-menu');
  await expect(menu).toBeVisible();
  return menu;
}

export async function openTask(page: Page, item: TaskItem, via: 'home' | 'editor' | 'bubble' | 'key' = 'home'): Promise<Locator> {
  if (via === 'home' && item === 'ai-ask') {
    await page.keyboard.press('Control+Shift+A');
  } else if (via === 'home') {
    await openHome(page);
    await page.getByTestId(`ai-home-${item.slice(3)}`).click();
    await expect(panelOf(page)).toHaveAttribute('data-view', 'task');
  } else if (via === 'editor') {
    await openEditorMenu(page);
    await page.getByTestId(`editor-menu-${item}`).click();
  } else if (via === 'bubble') {
    await expect(page.getByTestId('format-bubble')).toBeVisible();
    await page.getByTestId(`format-${item}`).click();
  } else {
    await page.keyboard.press('Control+Shift+A');
  }
  const panel = panelOf(page);
  await expect(panel).toBeVisible();
  return panel;
}

export async function expectEstimate(page: Page): Promise<Locator> {
  const panel = panelOf(page);
  await expect(panel).toHaveAttribute('data-phase', 'estimate');
  await expect(page.getByTestId('ai-send-tokens')).toBeVisible();
  return panel;
}

export async function sendAndWait(page: Page, state?: string): Promise<Locator> {
  await page.getByTestId('ai-panel-go').click();
  const result = page.getByTestId('ai-result');
  await expect(panelOf(page)).toHaveAttribute('data-phase', 'result', { timeout: 10_000 });
  if (state) await expect(result).toHaveAttribute('data-state', state);
  return result;
}

export async function taskRequests(page: Page): Promise<TaskRequest[]> {
  return ((await ai(page).requests()) as TaskRequest[]).filter((r) => r.kind === 'task');
}

export async function diskBody(page: Page, title: string): Promise<string> {
  return page.evaluate((t) => {
    const m = window.__kalemMock!;
    return (m.backend as unknown as { docBody(id: string): string | null }).docBody(m.findId(t)!)!;
  }, title);
}

export async function historyOf(page: Page): Promise<{ id: string; kind: string; reason: string | null; title: string | null; origin?: string | null }[]> {
  return page.evaluate(() => window.__kalemMock!.history());
}

export async function cmds(page: Page, since = 0): Promise<string[]> {
  return (await appCalls(page, since)).map((e) => e.cmd);
}

export async function lastResult<T>(page: Page, cmd: string): Promise<T> {
  const calls = (await appCalls(page)).filter((e) => e.cmd === cmd && e.error === undefined);
  return calls.at(-1)!.result as T;
}

export const json = (v: unknown) => ({ text: JSON.stringify(v) });

export const taggedNotes = (page: Page, tag = 'ai'): Locator => page.locator(`[data-testid="comment-note"][data-tag="${tag}"]`);
