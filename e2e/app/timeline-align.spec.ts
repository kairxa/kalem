import type { Page } from '@playwright/test';

import { SAMPLE_TITLE } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { mock } from '../helpers/ipc';
import { gotoWelcome, openTimeline as openTimelineView, settled } from '../helpers/ui';

const SIZES = [
  { width: 1440, height: 900 },
  { width: 900, height: 700 },
];

async function openTimeline(page: Page) {
  await openTimelineView(page);
  await expect(page.getByTestId('timeline-view')).toBeVisible();
  await settled(page);
}

async function leftOf(page: Page, selector: string) {
  const box = await page.locator(`[data-testid="timeline-view"] ${selector}`).first().boundingBox();
  expect(box, selector).not.toBeNull();
  return box!.x;
}

async function expectAligned(page: Page, selectors: string[]) {
  const title = await leftOf(page, '.head h1');
  for (const sel of selectors) expect(Math.abs((await leftOf(page, sel)) - title), `${sel} starts at the title's left edge`).toBeLessThanOrEqual(2);
}

for (const size of SIZES) {
  test(`#19 Timeline body starts at the title's left edge, empty and populated (${size.width}×${size.height})`, async ({ page }) => {
    await page.setViewportSize(size);

    const u = await gotoWelcome(page);
    await mock.dialog(page, '/home/writer/kalem-projects');
    await u.welcomeTitle.fill('Buku Baru');
    await u.welcomeCreate.click();
    await expect(u.tree).toBeVisible();
    await openTimeline(page);
    await expect(page.getByTestId('timeline-empty')).toBeVisible();
    await expectAligned(page, ['.empty']);

    const v = await gotoWelcome(page);
    await v.recent(SAMPLE_TITLE).click();
    await expect(v.welcome).toBeHidden();
    await settled(page);
    await openTimeline(page);
    await expect(page.getByTestId('timeline-slip').first()).toBeVisible();
    await expectAligned(page, ['[data-testid="timeline-horizon"]', '.folio']);

    await page.getByTestId('timeline-filter-toggle').click();
    await expect(page.getByTestId('timeline-filter')).toBeVisible();
    await expectAligned(page, ['[data-testid="timeline-filter"]']);
  });
}
