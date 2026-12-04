import { expect, type Locator, type Page } from '@playwright/test';

import { openPlot, openPlotEmpty, tid } from './plot';
import { openSample, settled, ui, type Ui } from './ui';

export { tid };

export const FIRST_FIELD = {
  1: 'plan-logline',
  2: 'plan-synopsis',
  3: 'plan-character-summary',
  4: 'plan-folder-synopsis',
  5: 'plan-chart-field',
  6: 'plan-scene-title',
  7: 'plan-note-synopsis',
} as const;

export type StepNo = 1 | 2 | 3 | 4 | 5 | 6 | 7;

export const planView = (page: Page) => tid(page, 'plan-view');
export const planPanel = (page: Page) => tid(page, 'plan-panel');
export const railStep = (page: Page, n: StepNo) => page.locator(`[data-testid="plan-step"][data-step="${n}"]`);

export async function openPlanFromPlot(page: Page, via: 'toolbar' | 'hint' = 'toolbar'): Promise<Ui> {
  const u = ui(page);
  if (via === 'hint') {
    await expect(tid(page, 'plot-empty-plan')).toBeVisible();
    await tid(page, 'plot-empty-plan').click();
  } else await tid(page, 'plot-plan').click();
  await expect(u.app).toHaveAttribute('data-view', 'plan');
  await expect(planView(page)).toBeVisible();
  await settled(page);
  return u;
}

export async function openPlan(page: Page): Promise<Ui> {
  await openSample(page);
  await openPlot(page);
  return openPlanFromPlot(page);
}

export async function openPlanEmpty(page: Page): Promise<Ui> {
  await openPlotEmpty(page);
  await openPlot(page);
  return openPlanFromPlot(page, 'hint');
}

export async function toStep(page: Page, n: StepNo): Promise<void> {
  await railStep(page, n).click();
  await expect(planView(page)).toHaveAttribute('data-step', String(n));
  await expect(planPanel(page)).toHaveAttribute('data-step', String(n));
  await settled(page);
}

export async function rail(page: Page): Promise<{ step: number; state: string; count: string; current: boolean }[]> {
  return page.getByTestId('plan-step').evaluateAll((els) =>
    els.map((el) => ({
      step: Number(el.getAttribute('data-step')),
      state: el.getAttribute('data-state') ?? '',
      count: el.querySelector('[data-testid="plan-step-count"]')?.textContent?.trim() ?? '',
      current: el.getAttribute('aria-current') === 'step',
    })),
  );
}

export const active = (page: Page) =>
  page.evaluate(() => {
    const e = document.activeElement as HTMLElement | null;
    return { tid: e?.dataset.testid ?? '', id: e?.dataset.id ?? '', key: e?.dataset.key ?? '', inPanel: !!e?.closest('[data-testid="plan-panel"]') };
  });

export async function typeAndEnter(page: Page, field: Locator, text: string, { replace = true } = {}): Promise<void> {
  await expect(field).toBeFocused();
  if (replace) await page.keyboard.press('Control+a');
  await page.keyboard.type(text);
  await page.keyboard.press('Enter');
}

export async function fillAndEnter(page: Page, field: Locator, text: string): Promise<void> {
  await field.click();
  await typeAndEnter(page, field, text);
}

