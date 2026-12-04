import type { Page } from '@playwright/test';

import { MOCKUP_SCENE } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { aiText } from '../helpers/ai';
import { openSceneWithModel } from '../helpers/aiTasks';
import { ui } from '../helpers/ui';

const UNREVIEWED = (n: number) => aiText('ai.compile.unreviewed').replace('{n}', String(n));

async function openCompile(page: Page): Promise<void> {
  await ui(page).compile.open.click();
  await expect(ui(page).compile.sheet).toBeVisible();
}

test.describe('with AI suggestions (seed tagged)', () => {
  test.use({ mockConfig: { seed: 'tagged' } });

  test('the Compile sheet warns: 2 AI suggestions not reviewed', async ({ page }) => {
    await openSceneWithModel(page, MOCKUP_SCENE);
    await openCompile(page);
    await expect(page.getByTestId('compile-warning').filter({ hasText: UNREVIEWED(2) })).toBeVisible();
  });
});

test.describe('without (seed annotated: only the writer’s own suggestions)', () => {
  test.use({ mockConfig: { seed: 'annotated' } });

  test('no AI warning', async ({ page }) => {
    await openSceneWithModel(page, MOCKUP_SCENE);
    await openCompile(page);
    await expect(ui(page).compile.run).toBeVisible();
    await page.waitForTimeout(400);
    await expect(page.getByTestId('compile-warning').filter({ hasText: /AI suggestions? not reviewed/ })).toHaveCount(0);
  });
});
