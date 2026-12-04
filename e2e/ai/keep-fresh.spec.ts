import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { ai, aiCalls, aiText, openAiSettings, openMemorySheet, openSampleWith } from '../helpers/ai';
import { ipcMark, callsSince } from '../helpers/ipc';
import { openScene, ui } from '../helpers/ui';

const OLLAMA = { provider: 'ollama', model: 'llama3.2' } as const;
const START = new Date('2026-10-25T10:00:00+07:00');

test.use({ mockConfig: { seed: 'ai-memory' } });
test.beforeEach(async ({ page }) => {
  await page.clock.install({ time: START });
});

const builds = async (page: Page, since: number) => (await aiCalls(page, since)).filter((e) => e.cmd === 'ai_memory_build');
const started = (page: Page, since: number) =>
  page.evaluate(
    (s) => new Set((window.__kalemIpcLog ?? []).slice(s).filter((e) => e.type === 'event' && e.cmd === 'kalem://ai-memory-progress').map((e) => (e.result as { job: number }).job)).size,
    since,
  );

async function typeAndSave(page: Page, title = 'Platform at Dusk', text = 'Abc'): Promise<number> {
  await openScene(page, title);
  const editor = ui(page).editor;
  await editor.click();
  await expect(editor).toBeFocused();
  const mark = await ipcMark(page);
  await page.keyboard.press('Control+End');
  await page.keyboard.type(text);
  for (let i = 0; i < 80 && (await callsSince(page, 'doc_write', mark)).length === 0; i++) await page.clock.runFor(100);
  expect((await callsSince(page, 'doc_write', mark)).length, 'the save went out').toBeGreaterThan(0);
  const savedAt = await page.evaluate(() => Date.now());
  await page.clock.runFor(100);
  return savedAt;
}

async function runTo(page: Page, at: number): Promise<void> {
  const now = await page.evaluate(() => Date.now());
  if (at > now) await page.clock.runFor(at - now);
}

async function ready(page: Page, setup: () => Promise<unknown> = () => ai(page).keepFresh(true)) {
  await openSampleWith(page, async () => {
    await ai(page).model(OLLAMA);
    await setup();
  });
}

test('the toggle sends one ai_settings_set with keep_fresh: true, and back', async ({ page }) => {
  await openSampleWith(page, () => ai(page).model(OLLAMA));
  await openAiSettings(page);
  const mark = await ipcMark(page);
  const box = page.getByTestId('ai-memory-keep-fresh');
  await box.check();
  await expect.poll(async () => (await ai(page).state()).settings.keepFresh).toBe(true);
  const sets = (await aiCalls(page, mark)).filter((e) => e.cmd === 'ai_settings_set');
  expect(sets).toHaveLength(1);
  expect(sets[0].args).toEqual({ patch: { keep_fresh: true } });
  await box.uncheck();
  await expect.poll(async () => (await ai(page).state()).settings.keepFresh).toBe(false);
});

test('59.9 s after the save answered nothing has run; just past 60 s exactly one stale build starts', async ({ page }) => {
  await ready(page);
  await page.clock.pauseAt((await page.evaluate(() => Date.now())) + 1_000);
  const savedAt = await typeAndSave(page);
  const mark = await ipcMark(page);
  await runTo(page, savedAt + 59_900);
  expect(await builds(page, mark)).toEqual([]);
  await runTo(page, savedAt + 60_300);
  await expect.poll(async () => (await builds(page, mark)).length).toBe(1);
  const call = (await builds(page, mark))[0];
  expect(call.args).toMatchObject({ model: OLLAMA, scope: 'stale' });
  expect(typeof (call.args as { job: number }).job).toBe('number');
  expect((await ai(page).requests()).length).toBeGreaterThan(0);
  await page.clock.runFor(120_000);
  expect(await builds(page, mark)).toHaveLength(1);
});

test('a key press 30 s in starts the wait over: still nothing at 75 s, a build after 60 s of quiet', async ({ page }) => {
  await ready(page);
  await typeAndSave(page);
  const mark = await ipcMark(page);
  await page.clock.runFor(30_000);
  await page.keyboard.press('ArrowLeft');
  await page.clock.runFor(45_000);
  expect(await builds(page, mark)).toEqual([]);
  await page.clock.runFor(16_500);
  await expect.poll(async () => (await builds(page, mark)).length).toBe(1);
});

test('never while the writer is typing: a key every 20 s for three minutes starts nothing', async ({ page }) => {
  await ready(page);
  await typeAndSave(page);
  const mark = await ipcMark(page);
  for (let i = 0; i < 9; i++) {
    await page.clock.runFor(20_000);
    await page.keyboard.press(i % 2 ? 'ArrowLeft' : 'ArrowRight');
  }
  expect(await builds(page, mark)).toEqual([]);
  await page.clock.runFor(61_000);
  await expect.poll(async () => (await builds(page, mark)).length).toBe(1);
});

test.describe('when it must not run', () => {
  test('a cloud model the project has not allowed starts nothing, and Settings says it waits for the permission', async ({ page }) => {
    await openSampleWith(page, async () => {
      await ai(page).connect('anthropic');
      await ai(page).model({ provider: 'anthropic', model: 'anthropic-large' });
      await ai(page).keepFresh(true);
    });
    await typeAndSave(page);
    const mark = await ipcMark(page);
    await page.clock.runFor(61_000);
    expect(await builds(page, mark)).toEqual([]);
    expect(await ai(page).requests()).toEqual([]);
    await openAiSettings(page);
    const note = page.getByTestId('ai-memory-keep-fresh-consent');
    await expect(note).toHaveText(aiText('ai.memory.keepFreshConsent').replace('{provider}', 'Anthropic'));
    await expect(page.getByTestId('ai-memory-keep-fresh')).toHaveAttribute('aria-describedby', new RegExp(`${await note.getAttribute('id')}$`));
  });

  test('a local model needs no permission: no such note', async ({ page }) => {
    await ready(page);
    await openAiSettings(page);
    await expect(page.getByTestId('ai-memory-keep-fresh')).toBeChecked();
    await expect(page.getByTestId('ai-memory-keep-fresh-consent')).toHaveCount(0);
  });

  test('no model chosen starts nothing', async ({ page }) => {
    await openSampleWith(page, () => ai(page).keepFresh(true));
    await typeAndSave(page);
    const mark = await ipcMark(page);
    await page.clock.runFor(61_000);
    expect(await builds(page, mark)).toEqual([]);
  });

  test('switched off starts nothing', async ({ page }) => {
    await ready(page, () => ai(page).keepFresh(false));
    await typeAndSave(page);
    const mark = await ipcMark(page);
    await page.clock.runFor(61_000);
    expect(await builds(page, mark)).toEqual([]);
  });
});

test('edits saved while a refresh runs are refreshed after the next quiet minute (not left stale)', async ({ page }) => {
  await ready(page);
  await ai(page).holdBuild(1);
  await typeAndSave(page, 'Platform at Dusk');
  const mark = await ipcMark(page);
  await page.clock.runFor(61_000);
  await expect.poll(() => started(page, mark)).toBe(1);
  expect(await builds(page, mark), 'still running').toEqual([]);
  await typeAndSave(page, 'Kai Returns');
  const kai = await page.evaluate(() => window.__kalemMock!.findId('Kai Returns')!);
  await ai(page).release();
  await expect.poll(async () => (await builds(page, mark)).length).toBe(1);
  expect(await started(page, mark)).toBe(1);
  await page.clock.runFor(61_000);
  await expect.poll(async () => (await builds(page, mark)).length).toBe(2);
  expect((await ai(page).requests()).filter((r) => r.kind === 'memory' && r.sceneId === kai)).toHaveLength(1);
  expect(((await builds(page, mark))[1].result as { status: { stale: number; missing: number } }).status).toMatchObject({ stale: 0, missing: 0 });
  await page.clock.runFor(200_000);
  expect(await builds(page, mark), 'and no more').toHaveLength(2);
});

test('the memory sheet open when the minute is up: the quiet build waits (the sheet stays on its estimate), then runs a minute after it closes', async ({ page }) => {
  await ready(page);
  await typeAndSave(page);
  const mark = await ipcMark(page);
  await openMemorySheet(page);
  const sheet = page.getByTestId('ai-memory-sheet');
  await expect(sheet).toHaveAttribute('data-phase', 'estimate');
  await page.clock.runFor(61_000);
  expect(await builds(page, mark)).toEqual([]);
  await expect(sheet).toHaveAttribute('data-phase', 'estimate');
  await page.getByTestId('ai-memory-close').click();
  await page.clock.runFor(61_000);
  await expect.poll(async () => (await builds(page, mark)).length).toBe(1);
});

test('a quiet build in progress: Settings says it is refreshing and holds Build until it ends', async ({ page }) => {
  await ready(page);
  await ai(page).holdBuild(1);
  await typeAndSave(page);
  const mark = await ipcMark(page);
  await page.clock.runFor(61_000);
  await expect.poll(() => started(page, mark)).toBe(1);
  await openAiSettings(page);
  await expect(page.getByTestId('ai-memory-refreshing')).toBeVisible();
  await expect(page.getByTestId('ai-memory-running'), 'not the sheet’s build: no Show progress or Stop').toHaveCount(0);
  await expect(page.getByTestId('ai-memory-build')).toBeDisabled();
  await ai(page).release();
  await expect(page.getByTestId('ai-memory-refreshing')).toHaveCount(0);
  await expect(page.getByTestId('ai-memory-build')).toBeEnabled();
  await expect(page.getByTestId('toast')).toHaveCount(0);
});

test('a failed refresh shows one quiet toast and is not retried', async ({ page }) => {
  await ready(page);
  await ai(page).replies([{ failure: 'network' }]);
  await typeAndSave(page);
  const mark = await ipcMark(page);
  await page.clock.runFor(61_000);
  await expect.poll(async () => (await builds(page, mark)).length).toBe(1);
  const toasts = page.getByTestId('toast');
  await expect(toasts).toHaveCount(1);
  await expect(toasts.first()).toHaveAttribute('data-kind', 'info');
  await expect(toasts.first()).toContainText(aiText('ai.failure.network'));
  await page.clock.runFor(180_000);
  expect(await builds(page, mark)).toHaveLength(1);
  await expect(toasts).toHaveCount(0);
});

test('after a failure it rests 5 minutes: a save meanwhile starts nothing; later it tries again, and the same failure is not toasted twice', async ({ page }) => {
  await ready(page);
  await ai(page).replies([{ failure: 'network' }]);
  await typeAndSave(page);
  const mark = await ipcMark(page);
  await page.clock.runFor(61_000);
  await expect.poll(async () => (await builds(page, mark)).length).toBe(1);
  await expect(page.getByTestId('toast')).toHaveCount(1);
  await page.clock.runFor(10_000);
  await typeAndSave(page, 'Platform at Dusk', 'D');
  await page.clock.runFor(120_000);
  expect(await builds(page, mark)).toHaveLength(1);
  await page.clock.runFor(180_000);
  await ai(page).replies([{ failure: 'network' }]);
  await typeAndSave(page, 'Platform at Dusk', 'E');
  await page.clock.runFor(61_000);
  await expect.poll(async () => (await builds(page, mark)).length).toBe(2);
  await page.clock.runFor(1_000);
  await expect(page.getByTestId('toast'), 'the same failure again: no second toast').toHaveCount(0);
});
