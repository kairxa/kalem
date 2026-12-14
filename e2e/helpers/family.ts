import { expect, type Locator, type Page } from '@playwright/test';

import type { GeneratedName } from '../../src/lib/ipc/types/GeneratedName';
import { ipcMark, mock, waitForIpc } from './ipc';
import { ui } from './ui';

export const tid = (page: Page, id: string) => page.getByTestId(id);
export const panel = (page: Page) => tid(page, 'family-panel');

export const slot = (page: Page, role: string, side?: string): Locator =>
  page.locator(`[data-testid="family-slot"][data-role="${role}"]${side ? `[data-side="${side}"]` : ''}`);
export const addButton = (page: Page, role: string, side?: string): Locator =>
  page.locator(`[data-testid="family-add"][data-role="${role}"]${side ? `[data-side="${side}"]` : ''}`);

export interface Part {
  part: string;
  text: string;
  native: string;
  derived: boolean;
  locks: number;
}

export async function personParts(page: Page): Promise<{ part: string; text: string; native: string }[]> {
  return tid(page, 'family-person-part').evaluateAll((els) =>
    els.map((e) => ({ part: e.getAttribute('data-part') ?? '', text: e.getAttribute('data-text') ?? '', native: e.getAttribute('data-native') ?? '' })),
  );
}

export async function candidateParts(candidate: Locator): Promise<Part[]> {
  return candidate.getByTestId('family-candidate-part').evaluateAll((els) =>
    els.map((e) => ({
      part: e.getAttribute('data-part') ?? '',
      text: e.getAttribute('data-text') ?? '',
      native: e.getAttribute('data-native') ?? '',
      derived: e.getAttribute('data-derived') === 'true',
      locks: e.querySelectorAll('[data-testid="family-part-lock"]').length,
    })),
  );
}

export async function addSlot(page: Page, role: string, side?: string): Promise<Locator> {
  const mark = await ipcMark(page);
  const before = await slot(page, role, side).count();
  await addButton(page, role, side).click();
  const s = slot(page, role, side).nth(before);
  await expect(s).toHaveAttribute('data-state', 'choosing');
  await waitForIpc(page, 'family_suggest', { since: mark, match: (e) => (e.args as { request: { role: string } }).request.role === role });
  await expect(s.getByTestId('family-candidate').first()).toBeVisible();
  return s;
}

export async function chooseCandidate(slotLoc: Locator, i = 0): Promise<Part[]> {
  const cand = slotLoc.getByTestId('family-candidate').nth(i);
  const parts = await candidateParts(cand);
  await cand.getByTestId('family-candidate-choose').click();
  await expect(slotLoc).toHaveAttribute('data-state', 'chosen');
  return parts;
}

export async function onlyCulture(page: Page, code: string): Promise<GeneratedName[]> {
  const n = ui(page).names;
  const only = (e: { args?: unknown }) => JSON.stringify((e.args as { filter: { cultures: string[] } }).filter.cultures) === JSON.stringify([code]);
  const before = await ipcMark(page);
  if ((await n.culturesToggle.getAttribute('aria-expanded')) !== 'true') await n.culturesToggle.click();
  const pressed = await n.cultures.evaluateAll((els) => els.filter((e) => e.getAttribute('aria-pressed') === 'true').map((e) => e.getAttribute('data-culture')));
  let changed = false;
  for (const c of pressed) if (c !== code) (await n.culture(c!).click(), (changed = true));
  if ((await n.culture(code).getAttribute('aria-pressed')) !== 'true') (await n.culture(code).click(), (changed = true));
  await n.culturesToggle.click();
  if (changed) await waitForIpc(page, 'names_generate', { since: before, match: only });
  const mark = await ipcMark(page);
  await n.generate.click();
  const call = await waitForIpc(page, 'names_generate', { since: mark, match: only });
  const list = call.result as GeneratedName[];
  await expect(n.rows).toHaveCount(list.length);
  await expect(n.rows.first()).toHaveAttribute('data-display', list[0].display);
  return list;
}

export async function openFamilyFromRow(page: Page, row: Locator): Promise<void> {
  await row.hover();
  await row.getByTestId('name-family').click();
  await expect(panel(page)).toBeVisible();
  await expect(tid(page, 'family-person')).toBeVisible();
}

export async function lastSuggest(page: Page): Promise<{ request: any; result: { names: GeneratedName[]; derived: string[]; notes: string[] } }> {
  const log = (await mock.familyLog(page)).filter((e) => e.cmd === 'family_suggest');
  if (!log.length) throw new Error('no family_suggest call yet');
  return log[log.length - 1] as never;
}

export async function suggestCount(page: Page): Promise<number> {
  return (await mock.familyLog(page)).filter((e) => e.cmd === 'family_suggest').length;
}

export function familyPairs(text: string): [string, string][] {
  const line = text.split('\n').find((l) => l.startsWith('family:')) ?? '';
  return [...line.matchAll(/\{ relation: (\w+), of: (\w+) \}/g)].map((m) => [m[1], m[2]]);
}
