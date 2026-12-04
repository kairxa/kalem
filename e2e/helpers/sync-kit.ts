import type { Page } from '@playwright/test';
import { expect } from '../fixtures';
import { ts } from './i18n';
import { callsSince, ipcMark } from './ipc';

export async function requestedKitGroup(page: Page): Promise<{ index: number; groups: string[] }> {
  const groupLabel = page.getByTestId('sync-kit-gate').locator('label[for]');
  const label = await groupLabel.innerText();
  const index = Number(label.match(/\b([1-7])\b/)?.[1]) - 1;
  expect(index).toBeGreaterThanOrEqual(0);
  const groups = (await page.getByTestId('sync-kit-key').innerText()).split('-');
  expect(groups).toHaveLength(7);
  return { index, groups };
}

export async function typeBack(page: Page): Promise<void> {
  const { index, groups } = await requestedKitGroup(page);
  const field = page.getByTestId('sync-kit-typeback');
  await field.fill(groups[index]);
  await field.press('Enter');
}

export async function expectKitRequiresTypeBack(page: Page, lang: 'en' | 'id'): Promise<void> {
  const gate = page.getByTestId('sync-kit-gate');
  const field = gate.getByTestId('sync-kit-typeback');
  const mark = await ipcMark(page);
  await expect(field).toBeVisible();
  await expect(gate.getByRole('checkbox')).toHaveCount(0);
  await field.press('Enter');
  await expect(gate.getByTestId('sync-kit-line')).toHaveText(ts(lang, 'sync.kit.groupMismatch'));
  expect(await callsSince(page, 'sync_kit_done', mark)).toHaveLength(0);
  await typeBack(page);
  await expect(gate).toHaveCount(0);
  expect(await callsSince(page, 'sync_kit_done', mark)).toHaveLength(1);
}
