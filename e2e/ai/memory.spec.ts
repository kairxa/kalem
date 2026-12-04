import type { Page } from '@playwright/test';

import { SAMPLE_TITLE } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { gotoWelcome } from '../helpers/ui';
import { MEMORY_KEYS, ai, aiCalls, aiText, changedPaths, grouped, memoryFiles, openAiSettings, openMemorySheet, openSampleWith, parseMemory } from '../helpers/ai';
import { appCalls, ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { pickOption } from '../helpers/select';
import { startProbe, stopProbe } from '../helpers/frameStrip';

const LARGE = { provider: 'anthropic', model: 'anthropic-large' } as const;
const OLLAMA = { provider: 'ollama', model: 'llama3.2' } as const;
const reply = (summary: string) => ({ text: JSON.stringify({ summary, who: [], where: [], when: '', changes: ['a change'] }) });

const sheetOf = (page: Page) => page.getByTestId('ai-memory-sheet');
const idOf = (page: Page, title: string) => page.evaluate((t) => window.__kalemMock!.findId(t)!, title);
const liveScenes = (page: Page) => page.evaluate(() => window.__kalemMock!.backend.aiView()!.scenes.map((s) => s.id));
const lastEstimate = async (page: Page) => {
  const calls = (await appCalls(page)).filter((e) => e.cmd === 'ai_memory_estimate' && e.error === undefined);
  return calls.at(-1)!.result as { scenes: number; input_tokens: number; output_tokens: number; fits: boolean; sends: string[]; cost_usd: number | null };
};

test.describe('consent (seed mockup, a cloud model)', () => {
  test.use({ mockConfig: { seed: 'mockup' } });
  test.beforeEach(async ({ page }) => {
    await openSampleWith(page, async () => {
      await ai(page).connect('anthropic');
      await ai(page).model(LARGE);
    });
    await openMemorySheet(page);
  });

  test('Build asks first: a dialog names the project and the provider and lists what is sent', async ({ page }) => {
    await page.getByTestId('ai-memory-start').click();
    const consent = page.getByTestId('ai-consent');
    await expect(consent).toBeVisible();
    await expect(consent).toHaveAttribute('role', 'dialog');
    await expect(consent).toHaveAttribute('aria-modal', 'true');
    await expect(page.getByTestId('ai-consent-title')).toContainText(SAMPLE_TITLE);
    await expect(page.getByTestId('ai-consent-title')).toContainText('Anthropic');
    const sent = await page.getByTestId('ai-consent-send').evaluateAll((els) => els.map((e) => e.getAttribute('data-send')));
    expect(sent).toEqual((await lastEstimate(page)).sends);
    expect(sent.length).toBeGreaterThan(1);
    expect(await ai(page).requests()).toEqual([]);
  });

  for (const how of ['Not now', 'Esc'] as const) {
    test(`${how} sends nothing and puts the focus back on Build`, async ({ page }) => {
      const mark = await ipcMark(page);
      await page.getByTestId('ai-memory-start').click();
      await expect(page.getByTestId('ai-consent')).toBeVisible();
      if (how === 'Esc') await page.keyboard.press('Escape');
      else await page.getByTestId('ai-consent-cancel').click();
      await expect(page.getByTestId('ai-consent')).toHaveCount(0);
      await expect(sheetOf(page)).toBeVisible();
      await expect(page.getByTestId('ai-memory-start')).toBeFocused();
      const cmds = (await aiCalls(page, mark)).map((e) => e.cmd);
      expect(cmds).not.toContain('ai_consent_grant');
      expect(cmds).not.toContain('ai_memory_build');
      expect(await ai(page).requests()).toEqual([]);
    });
  }

  test('Allow grants first, then builds; the next build asks nothing; revoking in Settings makes it ask again', async ({ page }) => {
    const mark = await ipcMark(page);
    await page.getByTestId('ai-memory-start').click();
    await page.getByTestId('ai-consent-allow').click();
    await expect(sheetOf(page)).toHaveAttribute('data-phase', 'result');
    const order = (await aiCalls(page, mark)).map((e) => e.cmd).filter((c) => c === 'ai_consent_grant' || c === 'ai_memory_build');
    expect(order).toEqual(['ai_consent_grant', 'ai_memory_build']);
    expect((await aiCalls(page, mark)).find((e) => e.cmd === 'ai_consent_grant')!.args).toEqual({ provider: 'anthropic', sends: (await lastEstimate(page)).sends });
    expect((await ai(page).requests()).length).toBeGreaterThan(0);

    await page.getByTestId('ai-memory-close').click();
    await expect(sheetOf(page)).toHaveCount(0);
    await expect(page.getByTestId('ai-memory-build')).toBeFocused();
    await expect(page.locator('[data-testid="ai-consent-row"][data-provider="anthropic"]')).toBeVisible();

    await page.getByTestId('ai-memory-build').click();
    await expect(page.getByTestId('ai-memory-estimate-scenes')).toBeVisible();
    await page.locator('[data-testid="ai-memory-scope"][value="all"]').check();
    await expect(page.getByTestId('ai-memory-start')).toBeEnabled();
    const mark2 = await ipcMark(page);
    await page.getByTestId('ai-memory-start').click();
    await expect(sheetOf(page)).toHaveAttribute('data-phase', 'result');
    await expect(page.getByTestId('ai-consent')).toHaveCount(0);
    expect((await aiCalls(page, mark2)).map((e) => e.cmd)).not.toContain('ai_consent_grant');
    await page.getByTestId('ai-memory-close').click();

    const mark3 = await ipcMark(page);
    await page.locator('[data-testid="ai-consent-row"][data-provider="anthropic"]').getByTestId('ai-consent-revoke').click();
    await expect(page.getByTestId('ai-consent-row')).toHaveCount(0);
    expect((await aiCalls(page, mark3)).filter((e) => e.cmd === 'ai_consent_revoke')).toHaveLength(1);
    await page.getByTestId('ai-memory-build').click();
    await expect(page.getByTestId('ai-memory-estimate-scenes')).toBeVisible();
    await page.locator('[data-testid="ai-memory-scope"][value="all"]').check();
    await page.getByTestId('ai-memory-start').click();
    await expect(page.getByTestId('ai-consent')).toBeVisible();
  });
});

test.describe('consent: a local model', () => {
  test.use({ mockConfig: { seed: 'mockup' } });
  test('Ollama on this computer never asks and never grants', async ({ page }) => {
    await openSampleWith(page, () => ai(page).model(OLLAMA));
    await openMemorySheet(page);
    const mark = await ipcMark(page);
    await page.getByTestId('ai-memory-start').click();
    await expect(sheetOf(page)).toHaveAttribute('data-phase', 'result');
    await expect(page.getByTestId('ai-consent')).toHaveCount(0);
    expect((await aiCalls(page, mark)).map((e) => e.cmd)).not.toContain('ai_consent_grant');
  });
});

test.describe('the estimate (seed ai-memory, Ollama)', () => {
  test.use({ mockConfig: { seed: 'ai-memory' } });
  test.beforeEach(async ({ page }) => {
    await openSampleWith(page, () => ai(page).model(OLLAMA));
  });

  test('opens on the changed scenes (2), asks one estimate, sends nothing; "every scene" asks again with all', async ({ page }) => {
    await openAiSettings(page);
    const mark = await ipcMark(page);
    await page.getByTestId('ai-memory-build').click();
    await expect(page.getByTestId('ai-memory-estimate-scenes')).toBeVisible();
    await expect(page.locator('[data-testid="ai-memory-scope"][value="stale"]')).toBeChecked();
    await expect(page.getByTestId('ai-memory-estimate-scenes')).toContainText('2');
    let estimates = (await aiCalls(page, mark)).filter((e) => e.cmd === 'ai_memory_estimate');
    expect(estimates).toHaveLength(1);
    expect(estimates[0].args).toEqual({ model: OLLAMA, scope: 'stale' });

    await page.locator('[data-testid="ai-memory-scope"][value="all"]').check();
    const live = (await liveScenes(page)).length;
    await expect(page.getByTestId('ai-memory-estimate-scenes')).toContainText(String(live));
    estimates = (await aiCalls(page, mark)).filter((e) => e.cmd === 'ai_memory_estimate');
    expect(estimates.at(-1)!.args).toEqual({ model: OLLAMA, scope: 'all' });
    expect((await lastEstimate(page)).scenes).toBe(live);
    expect((await aiCalls(page, mark)).map((e) => e.cmd)).not.toContain('ai_memory_build');
    expect(await ai(page).requests()).toEqual([]);
  });

  test('shows the tokens as the estimate counted them, grouped like the language', async ({ page }) => {
    await openMemorySheet(page);
    await page.locator('[data-testid="ai-memory-scope"][value="all"]').check();
    await expect(page.getByTestId('ai-memory-estimate-scenes')).toContainText('5');
    const est = await lastEstimate(page);
    const tokens = page.getByTestId('ai-memory-estimate-tokens');
    await expect(tokens).toHaveAttribute('data-in', String(est.input_tokens));
    await expect(tokens).toHaveAttribute('data-out', String(est.output_tokens));
    const text = (await tokens.textContent())!;
    const numbers = [...text.matchAll(/\d[\d,]*/g)].map((m) => Number(m[0].replace(/,/g, '')));
    expect(numbers).toHaveLength(2);
    expect(Math.abs(numbers[0] - est.input_tokens) / est.input_tokens).toBeLessThan(0.06);
    expect(numbers[1]).toBe(est.output_tokens);
    expect(text).toContain(grouped(numbers[1]));
  });

  test('the cost line follows the model: Free for Ollama, "about $" for a priced one, the plan for ChatGPT, nothing without a price', async ({ page }) => {
    await ai(page).connect('anthropic');
    await ai(page).connect('chatgpt');
    await openSampleWith(page);
    await openMemorySheet(page);
    const cost = page.getByTestId('ai-memory-estimate-cost');
    await expect(cost).toHaveAttribute('data-kind', 'local');
    await expect(cost).toHaveText(aiText('ai.sheet.costLocal'));
    await pickOption(page, 'ai-memory-model-select', 'anthropic:anthropic-large');
    await expect(cost).toHaveAttribute('data-kind', 'usd');
    await expect(cost).toContainText('about $');
    await pickOption(page, 'ai-memory-model-select', 'chatgpt:gpt-mock');
    await expect(cost).toHaveAttribute('data-kind', 'plan');
    await pickOption(page, 'ai-memory-model-select', 'anthropic:anthropic-small');
    await expect(page.getByTestId('ai-memory-estimate-scenes')).toBeVisible();
    await expect(cost).toHaveCount(0);
  });

  test('says whether the whole book fits, and what would be sent', async ({ page }) => {
    await openMemorySheet(page);
    const est = await lastEstimate(page);
    await expect(page.getByTestId('ai-memory-fits')).toHaveAttribute('data-fits', String(est.fits));
    const sends = await page.getByTestId('ai-memory-send').evaluateAll((els) => els.map((e) => e.getAttribute('data-send')));
    expect(sends).toEqual(est.sends);
  });

  test('with nothing changed, Build is disabled and the sheet says so', async ({ page }) => {
    await openMemorySheet(page);
    await page.getByTestId('ai-memory-start').click();
    await expect(sheetOf(page)).toHaveAttribute('data-phase', 'result');
    await page.getByTestId('ai-memory-close').click();
    await page.getByTestId('ai-memory-build').click();
    await expect(page.getByTestId('ai-memory-estimate-scenes')).toContainText('0');
    await expect(page.getByTestId('ai-memory-start')).toBeDisabled();
    await expect(sheetOf(page)).toContainText(aiText('ai.sheet.nothing'));
  });
});

test.describe('building (seed ai-memory, Ollama)', () => {
  test.use({ mockConfig: { seed: 'ai-memory' } });
  test.beforeEach(async ({ page }) => {
    await openSampleWith(page, () => ai(page).model(OLLAMA));
  });

  test('held before the first scene: the bar is at 0 and the label says "Scene 1 of 2", nothing sent yet', async ({ page }) => {
    await ai(page).replies([reply('First summary.'), reply('Second summary.')]);
    await ai(page).holdBuild(0);
    await openMemorySheet(page);
    await page.getByTestId('ai-memory-start').click();
    await expect(sheetOf(page)).toHaveAttribute('data-phase', 'running');
    await expect(page.getByTestId('ai-memory-progress')).toHaveAttribute('aria-valuenow', '0');
    await expect(page.getByTestId('ai-memory-progress-label')).toHaveText(aiText('ai.sheet.step').replace('{n}', '1').replace('{total}', '2'));
    expect(await ai(page).requests()).toHaveLength(0);
    await ai(page).release();
    await expect(page.getByTestId('ai-memory-result')).toHaveAttribute('data-state', 'done');
  });

  test('runs 0 → 1 → done: the bar steps, then "Remembered 2 scenes", the status updates and only the two files change', async ({ page }) => {
    await ai(page).replies([reply('First summary.'), reply('Second summary.')]);
    await ai(page).holdBuild(1);
    await openMemorySheet(page);
    const before = await mock.disk(page);
    const lanterns = await idOf(page, 'Lanterns on the Water');
    const mark = await ipcMark(page);
    await startProbe(page, `Number(document.querySelector('[data-testid="ai-memory-progress"]')?.getAttribute('aria-valuenow') ?? NaN)`);
    await page.getByTestId('ai-memory-start').click();
    await expect(sheetOf(page)).toHaveAttribute('data-phase', 'running');
    const bar = page.getByTestId('ai-memory-progress');
    await expect(bar).toHaveAttribute('role', 'progressbar');
    await expect(bar).toHaveAttribute('aria-valuemax', '2');
    await expect(bar).toHaveAttribute('aria-valuenow', '1');
    await expect(page.getByTestId('ai-memory-progress-label')).toHaveText(aiText('ai.sheet.step').replace('{n}', '2').replace('{total}', '2'));
    expect(await ai(page).requests()).toHaveLength(1);
    await ai(page).release();
    await expect(sheetOf(page)).toHaveAttribute('data-phase', 'result');
    const samples = (await stopProbe<number>(page)).filter((n) => !Number.isNaN(n));
    expect(samples).toContain(1);
    expect(samples).toEqual([...samples].sort((a, b) => a - b));
    expect(Math.max(...samples)).toBeLessThanOrEqual(2);

    const result = page.getByTestId('ai-memory-result');
    await expect(result).toHaveAttribute('data-state', 'done');
    await expect(result).toContainText(aiText('ai.sheet.done').replace('{n}', '2'));
    await expect(page.getByTestId('ai-memory-status')).toHaveAttribute('data-built', '5');
    await expect(page.getByTestId('ai-memory-status')).toHaveAttribute('data-stale', '0');

    const after = await mock.disk(page);
    const changed = changedPaths(before, after);
    const capPos = await idOf(page, 'Cap Pos');
    expect(changed).toEqual([`.kalem/ai/scenes/${capPos}.json`, `.kalem/ai/scenes/${lanterns}.json`].sort());
    const files = await memoryFiles(page);
    const first = parseMemory(files[`.kalem/ai/scenes/${lanterns}.json`]);
    expect(Object.keys(first)).toEqual(MEMORY_KEYS);
    expect(first).toMatchObject({ v: 1, id: lanterns, provider: 'ollama', model: 'llama3.2', summary: 'First summary.', changes: ['a change'], when: null });
    expect(parseMemory(files[`.kalem/ai/scenes/${capPos}.json`]).summary).toBe('Second summary.');
    const build = (await aiCalls(page, mark)).filter((e) => e.cmd === 'ai_memory_build');
    expect(build).toHaveLength(1);
    expect(build[0].args).toMatchObject({ model: OLLAMA, scope: 'stale' });
  });

  test('Stop calls ai_memory_cancel with the build’s job; the result says stopped, with one new file', async ({ page }) => {
    await ai(page).holdBuild(1);
    await openMemorySheet(page);
    const before = await mock.disk(page);
    const mark = await ipcMark(page);
    await page.getByTestId('ai-memory-start').click();
    await expect(page.getByTestId('ai-memory-progress')).toHaveAttribute('aria-valuenow', '1');
    await page.getByTestId('ai-memory-stop').click();
    await waitForIpc(page, 'ai_memory_cancel', { since: mark });
    await ai(page).release();
    await expect(page.getByTestId('ai-memory-result')).toHaveAttribute('data-state', 'cancelled');
    const calls = await aiCalls(page, mark);
    const job = (calls.find((e) => e.cmd === 'ai_memory_build')!.args as { job: number }).job;
    const cancels = calls.filter((e) => e.cmd === 'ai_memory_cancel');
    expect(cancels).toHaveLength(1);
    expect(cancels[0].args).toEqual({ job });
    expect(changedPaths(before, await mock.disk(page))).toHaveLength(1);
  });

  test('a scene whose answer is not JSON is listed as failed, the other is remembered (partial)', async ({ page }) => {
    await ai(page).replies([{ text: 'not json' }, reply('Fine.')]);
    await openMemorySheet(page);
    await page.getByTestId('ai-memory-start').click();
    const result = page.getByTestId('ai-memory-result');
    await expect(result).toHaveAttribute('data-state', 'partial');
    const failed = page.getByTestId('ai-memory-failed');
    await expect(failed).toHaveCount(1);
    await expect(failed).toHaveAttribute('data-failure', 'bad_response');
    await expect(failed).toHaveAttribute('data-id', await idOf(page, 'Lanterns on the Water'));
    await expect(failed).toContainText('Lanterns on the Water');
    await expect(failed).toContainText(aiText('ai.failure.bad_response'));
    await expect(page.getByTestId('ai-memory-status')).toHaveAttribute('data-built', '4');
  });

  test('a usage limit stops the build: the result says so and no file is written', async ({ page }) => {
    await ai(page).reply({ failure: 'usage_limit' });
    await openMemorySheet(page);
    const before = await mock.disk(page);
    await page.getByTestId('ai-memory-start').click();
    const result = page.getByTestId('ai-memory-result');
    await expect(result).toHaveAttribute('data-state', 'stopped');
    await expect(result).toContainText(aiText('ai.failure.usage_limit'));
    expect(changedPaths(before, await mock.disk(page))).toEqual([]);
    expect(await ai(page).requests()).toHaveLength(1);
  });

  test('closing the sheet during a build keeps it going and in reach: its step and Stop in Settings, the focus on Show progress, reopening shows it', async ({ page }) => {
    await ai(page).holdBuild(1);
    await openMemorySheet(page);
    await page.getByTestId('ai-memory-start').click();
    await expect(page.getByTestId('ai-memory-progress')).toHaveAttribute('aria-valuenow', '1');
    await page.getByTestId('ai-memory-close').click();
    await expect(sheetOf(page)).toHaveCount(0);
    await expect(page.getByTestId('ai-memory-build')).toBeDisabled();
    await expect(page.getByTestId('ai-memory-clear')).toBeDisabled();
    const running = page.getByTestId('ai-memory-running');
    await expect(running).toContainText(aiText('ai.sheet.step').replace('{n}', '2').replace('{total}', '2'));
    await expect(page.getByTestId('ai-memory-show')).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(sheetOf(page)).toHaveAttribute('data-phase', 'running');
    await expect(page.getByTestId('ai-memory-progress')).toHaveAttribute('aria-valuenow', '1');
    await ai(page).release();
    await expect(page.getByTestId('ai-memory-result')).toHaveAttribute('data-state', 'done');
    await expect(page.getByTestId('toast'), 'the open sheet shows the result itself').toHaveCount(0);
    await page.getByTestId('ai-memory-close').click();
    await expect(running).toHaveCount(0);
    await expect(page.getByTestId('ai-memory-build')).toBeEnabled();
    await expect(page.getByTestId('ai-memory-build')).toBeFocused();
    await expect(page.getByTestId('ai-memory-status')).toHaveAttribute('data-built', '5');
  });

  test('with the sheet closed: Stop in Settings cancels the build, and a toast says how it ended', async ({ page }) => {
    await ai(page).holdBuild(1);
    await openMemorySheet(page);
    const mark = await ipcMark(page);
    await page.getByTestId('ai-memory-start').click();
    await expect(page.getByTestId('ai-memory-progress')).toHaveAttribute('aria-valuenow', '1');
    await page.keyboard.press('Escape');
    await expect(sheetOf(page)).toHaveCount(0);
    await page.getByTestId('ai-memory-running-stop').click();
    await waitForIpc(page, 'ai_memory_cancel', { since: mark });
    await ai(page).release();
    const toast = page.getByTestId('toast');
    await expect(toast).toHaveCount(1);
    await expect(toast).toContainText(aiText('ai.sheet.cancelled').replace('{n}', '1'));
    await expect(page.getByTestId('ai-memory-running')).toHaveCount(0);
    await expect(page.getByTestId('ai-memory-build')).toBeEnabled();
    await page.getByTestId('ai-memory-build').click();
    await expect(sheetOf(page)).toHaveAttribute('data-phase', 'estimate');
  });

  test('a usage limit while the sheet is closed is not lost: a warning toast names it', async ({ page }) => {
    await ai(page).replies([reply('First.'), { failure: 'usage_limit' }]);
    await ai(page).holdBuild(1);
    await openMemorySheet(page);
    await page.getByTestId('ai-memory-start').click();
    await expect(page.getByTestId('ai-memory-progress')).toHaveAttribute('aria-valuenow', '1');
    await page.getByTestId('ai-memory-close').click();
    await ai(page).release();
    const toast = page.getByTestId('toast');
    await expect(toast).toHaveCount(1);
    await expect(toast).toHaveAttribute('data-kind', 'warn');
    await expect(toast).toContainText(aiText('ai.failure.usage_limit'));
  });

  test('the titlebar gear closes Settings and the sheet; Settings opens again without the sheet', async ({ page }) => {
    await openMemorySheet(page);
    await page.getByTestId('settings-open').click();
    await expect(page.getByTestId('settings-sheet')).toHaveCount(0);
    await expect(sheetOf(page)).toHaveCount(0);
    await openAiSettings(page);
    await expect(page.getByTestId('settings-sheet')).toBeVisible();
    await expect(sheetOf(page), 'the sheet does not come back by itself').toHaveCount(0);
  });

  test('clicking Build twice quickly starts one build', async ({ page }) => {
    await openMemorySheet(page);
    const mark = await ipcMark(page);
    await page.getByTestId('ai-memory-start').evaluate((b: HTMLButtonElement) => {
      b.click();
      b.click();
    });
    await expect(sheetOf(page)).toHaveAttribute('data-phase', 'result');
    expect((await aiCalls(page, mark)).filter((e) => e.cmd === 'ai_memory_build')).toHaveLength(1);
  });

  test('Forget story memory asks first, then clears: nothing built, no .kalem/ai files', async ({ page }) => {
    await openAiSettings(page);
    const mark = await ipcMark(page);
    await page.getByTestId('ai-memory-clear').click();
    await expect(page.getByTestId('confirm-sheet')).toBeVisible();
    expect((await aiCalls(page, mark)).map((e) => e.cmd)).not.toContain('ai_memory_clear');
    await page.getByTestId('confirm-ok').click();
    await waitForIpc(page, 'ai_memory_clear', { since: mark });
    await expect(page.getByTestId('ai-memory-status')).toHaveAttribute('data-built', '0');
    expect(await memoryFiles(page)).toEqual({});
    expect((await aiCalls(page, mark)).filter((e) => e.cmd === 'ai_memory_clear')).toHaveLength(1);
  });

  test('a scene with CRLF line ends is built: its file is written and the status is whole again', async ({ page }) => {
    const toko = await idOf(page, 'Toko Alat Tulis Kisaragi');
    expect((await memoryFiles(page))[`.kalem/ai/scenes/${toko}.json`]).toBeTruthy();
    await openAiSettings(page);
    await expect(page.getByTestId('ai-memory-status')).toHaveAttribute('data-built', '3');
    await page.getByTestId('ai-memory-build').click();
    await page.locator('[data-testid="ai-memory-scope"][value="all"]').check();
    await expect(page.getByTestId('ai-memory-estimate-scenes')).toContainText('5');
    await page.getByTestId('ai-memory-start').click();
    await expect(page.getByTestId('ai-memory-result')).toHaveAttribute('data-state', 'done');
    const req = (await ai(page).requests()).find((r) => r.sceneId === toko)!;
    expect(req.text).toContain('\r\n');
    await expect(page.getByTestId('ai-memory-status')).toHaveAttribute('data-built', '5');
  });
});

test.describe('the memory and closing the project', () => {
  test.use({ mockConfig: { seed: 'ai-memory' } });
  test('closing the project during a held build leaves no sheet on the Welcome screen; reopening shows the finished memory', async ({ page }) => {
    await openSampleWith(page, async () => {
      await ai(page).model(OLLAMA);
      await ai(page).holdBuild(1);
    });
    const capPos = await idOf(page, 'Cap Pos');
    await openMemorySheet(page);
    await page.getByTestId('ai-memory-start').click();
    await expect(page.getByTestId('ai-memory-progress')).toHaveAttribute('aria-valuenow', '1');
    await page.getByTestId('ai-memory-close').click();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('settings-sheet')).toHaveCount(0);
    await page.getByTestId('project-close').click();
    await expect(page.getByTestId('welcome')).toBeVisible();
    const before = await mock.disk(page);
    await ai(page).release();
    await expect.poll(async () => changedPaths(before, await mock.disk(page))).toEqual([`.kalem/ai/scenes/${capPos}.json`]);
    await expect(sheetOf(page)).toHaveCount(0);
    await openSampleWith(page);
    await openAiSettings(page);
    await expect(page.getByTestId('ai-memory-status')).toHaveAttribute('data-built', '5');
    await expect(page.getByTestId('ai-memory-build')).toBeEnabled();
  });
});

test.describe('a long series (seed series, 2,000 scenes)', () => {
  test.use({ mockConfig: { seed: 'series' } });
  test('the estimate for every scene is on screen within a second of opening the sheet', async ({ page }, testInfo) => {
    const u = await gotoWelcome(page);
    await ai(page).model(OLLAMA);
    await u.recent(SAMPLE_TITLE).click();
    await expect(u.tree).toBeVisible();
    await openAiSettings(page);
    await expect(page.getByTestId('ai-memory-status')).toHaveAttribute('data-scenes', /^\d{4}$/);
    const scenes = await page.getByTestId('ai-memory-status').getAttribute('data-scenes');
    await page.getByTestId('ai-memory-build').click();
    await expect(page.getByTestId('ai-memory-sheet')).toBeVisible();
    await page.locator('[data-testid="ai-memory-scope"][value="all"]').check();
    const t0 = Date.now();
    await expect(page.getByTestId('ai-memory-estimate-scenes')).toContainText(Number(scenes).toLocaleString('en-GB'));
    const ms = Date.now() - t0;
    console.log(`series: estimate for ${scenes} scenes on screen ${ms} ms after choosing "every scene"`);
    await testInfo.attach('estimate-ms.txt', { body: String(ms), contentType: 'text/plain' });
    expect(ms).toBeLessThan(1000);
    expect(await ai(page).requests()).toEqual([]);
  });
});
