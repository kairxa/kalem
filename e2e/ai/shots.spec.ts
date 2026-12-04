import type { Page } from '@playwright/test';
import { copyFile, mkdir } from 'node:fs/promises';

import { expect, test } from '../fixtures';
import { ai, openAiSettings, openMemorySheet, openSampleWith } from '../helpers/ai';
import { AI_VIEWS, PANEL_VIEWS, showAiView, showPanelView, showSheetView, showTaggedWrite } from '../helpers/aiViews';
import { distinctFrames, frameStrip } from '../helpers/frameStrip';

test.use({ mockConfig: { seed: 'ai-memory' } });
const review = { tag: '@ai-review' } as const;

const out = () => `${test.info().project.outputDir}/design-review`;

async function shot(page: Page, name: string, scrollTo?: string) {
  await page.evaluate(() => document.fonts.ready);
  await page.mouse.move(0, 0);
  await page.waitForTimeout(600);
  if (scrollTo) await page.getByTestId(scrollTo).evaluate((el) => el.scrollIntoView({ block: 'start', behavior: 'instant' }));
  await page.waitForTimeout(150);
  await mkdir(out(), { recursive: true });
  await page.screenshot({ path: `${out()}/ai-${name}.png` });
}

for (const view of AI_VIEWS) {
  test(`settings ${view}`, review, async ({ page }) => {
    await showAiView(page, view);
    await shot(page, `settings-${view}`, 'ai-settings');
  });
}

test('settings connected, then the memory and kalem-mcp blocks', review, async ({ page }) => {
  await openSampleWith(page, async () => {
    await ai(page).connect('anthropic');
    await ai(page).connect('chatgpt');
    await ai(page).model({ provider: 'anthropic', model: 'anthropic-large' });
  });
  await openAiSettings(page);
  await shot(page, 'settings-connected', 'ai-settings');
  await shot(page, 'settings-memory', 'ai-memory');
  await shot(page, 'settings-mcp', 'ai-mcp');
});

for (const view of ['consent', 'estimate', 'running', 'partial'] as const) {
  test(`sheet ${view}`, review, async ({ page }) => {
    await showSheetView(page, view);
    await shot(page, view === 'consent' ? 'consent' : `memory-${view}`);
    if (view === 'running') await ai(page).release();
  });
}

test('sheet done', async ({ page }) => {
  await openSampleWith(page, () => ai(page).model({ provider: 'ollama', model: 'llama3.2' }));
  await openMemorySheet(page);
  await page.getByTestId('ai-memory-start').click();
  await expect(page.getByTestId('ai-memory-result')).toHaveAttribute('data-state', 'done');
  await shot(page, 'memory-done');
});

test.describe('light', () => {
  test.use({ colorScheme: 'light' });
  test('settings and consent in Utsuwa Light', review, async ({ page }) => {
    await showAiView(page, 'nothing');
    await shot(page, 'settings-light', 'ai-settings');
  });
});

test('the progress bar strip', { tag: '@motion' }, async ({ page }, testInfo) => {
  await openSampleWith(page, async () => {
    await ai(page).model({ provider: 'ollama', model: 'llama3.2' });
    await ai(page).holdBuild(1);
    await ai(page).sceneDelay(140);
  });
  await openMemorySheet(page);
  await page.locator('[data-testid="ai-memory-scope"][value="all"]').check();
  await expect(page.getByTestId('ai-memory-estimate-scenes')).toContainText('5');
  await page.getByTestId('ai-memory-start').click();
  const bar = page.getByTestId('ai-memory-progress');
  await expect(bar).toHaveAttribute('aria-valuenow', '1');
  await page.waitForTimeout(500);
  const box = (await bar.boundingBox())!;
  const strip = await frameStrip(page, testInfo, 'ai-memory-progress', () => ai(page).release(), {
    frames: 10,
    intervalMs: 30,
    columns: 5,
    tileWidth: 360,
    region: { x: box.x - 8, y: box.y - 8, width: box.width + 16, height: box.height + 16 },
  });
  await mkdir(out(), { recursive: true });
  await copyFile(strip.path, `${out()}/ai-memory-progress-strip.png`);
  expect(distinctFrames(strip)).toBeGreaterThanOrEqual(3);
});

for (const scheme of ['dark', 'light'] as const) {
  test.describe(`M9b panel, ${scheme}`, () => {
    test.use({ colorScheme: scheme });
    for (const view of PANEL_VIEWS) {
      test(`panel ${view} ${scheme}`, review, async ({ page }) => {
        await showPanelView(page, view);
        await shot(page, `panel-${view}${scheme === 'light' ? '-light' : ''}`);
        if (view === 'running') await ai(page).release();
      });
    }
  });
}

test.describe('M9b AI notes (seed tagged)', () => {
  test.use({ mockConfig: { seed: 'tagged' } });
  for (const scheme of ['dark', 'light'] as const) {
    test(`write notes ${scheme}`, review, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await showTaggedWrite(page);
      await shot(page, `write-notes${scheme === 'light' ? '-light' : ''}`);
    });
  }
});
