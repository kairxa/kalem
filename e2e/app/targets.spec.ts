import type { Page } from '@playwright/test';

import { SAMPLE_TODAY } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { appCalls, diskFile, ipcMark, mock, timers, waitForIpc } from '../helpers/ipc';
import { caretAfter, digits, openSample, openScene, openSettings, ui } from '../helpers/ui';

const WORDS = { platform: 98, toko: 65, lanterns: 73, capPos: 53, ch1: 236, manuscript: 289 };
const CHARS = { platform: 431, ch1: 1141, manuscript: 1438 };

const count = async (page: Page, title: string) => digits(await ui(page).count(title).textContent());
const progressLine = (page: Page, testid: string) => page.getByTestId(testid).locator('[style*="--p"]');

test('binder rows show each scene count and each chapter sum; the meter shows the open scene', async ({ page }) => {
  const u = await openSample(page);
  expect(await count(page, 'Platform at Dusk')).toBe(WORDS.platform);
  expect(await count(page, 'Toko Alat Tulis Kisaragi')).toBe(WORDS.toko);
  expect(await count(page, 'Chapter 1: The Last Ferry')).toBe(WORDS.ch1);
  expect(await count(page, 'Kai Returns')).toBe(0);
  await openScene(page, 'Platform at Dusk');
  await expect(u.meterSceneCount).toContainText(String(WORDS.platform));
  await expect(u.meterSceneCount).toContainText(/words/);
  await expect(u.spineProgress).toContainText('289');
});

test.describe(() => {
  test.use({ mockConfig: { timers: { run: ['stats.refresh'], hold: ['editor.autosave'] } } });
test('counts update after an autosave without a binder_tree call', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  const mark = await ipcMark(page);
  await u.editor.click();
  await page.keyboard.press('Control+End');
  await page.keyboard.type(' Satu dua tiga empat.');
  expect(await timers.flush(page, 'editor.autosave')).toBe(1);
  const write = await waitForIpc(page, 'doc_write', { since: mark });
  expect(write.result).toMatchObject({ kind: 'written', counts: { words: WORDS.platform + 4 } });
  await expect.poll(() => count(page, 'Platform at Dusk')).toBe(WORDS.platform + 4);
  await expect.poll(() => count(page, 'Chapter 1: The Last Ferry')).toBe(WORDS.ch1 + 4);
  await expect(u.meterSceneCount).toContainText(String(WORDS.platform + 4));
  await expect(u.spineProgress).toContainText(String(WORDS.manuscript + 4));
  await expect(u.meterSession).toContainText(/^\D*4\D/);
  const cmds = (await appCalls(page, mark)).map((c) => c.cmd);
  expect(cmds).not.toContain('binder_tree');
  expect(cmds).toContain('session_status');
});
});

test('the unit toggle switches every count instantly, with no IPC besides targets_set', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await openSettings(page);
  const mark = await ipcMark(page);
  await u.choice('unit', 'chars').check();
  await expect.poll(() => count(page, 'Platform at Dusk')).toBe(CHARS.platform);
  expect(await count(page, 'Chapter 1: The Last Ferry')).toBe(CHARS.ch1);
  await expect(u.meterSceneCount).toContainText('431');
  await expect(u.meterSceneCount).toContainText(/characters/);
  await expect(u.spineProgress).toContainText('1,438');
  expect((await appCalls(page, mark)).map((c) => c.cmd)).toEqual(['targets_set']);
  expect((await diskFile(page, 'kalem.yaml'))!).toContain('targets: {project: 2000, session: 1000, unit: chars}');

  await u.choice('unit', 'words').check();
  await expect.poll(() => count(page, 'Platform at Dusk')).toBe(WORDS.platform);
  expect((await appCalls(page, mark)).map((c) => c.cmd)).toEqual(['targets_set', 'targets_set']);
});

test('the session toggle refetches session_status and changes the wording', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await expect(u.meterSession).toContainText(/this session/);
  await expect(u.meterSession).toContainText(/0 of 1,000/);
  await openSettings(page);
  const mark = await ipcMark(page);
  await u.choice('session', 'midnight').check();
  const call = await waitForIpc(page, 'session_status', { since: mark });
  expect(call.args).toEqual({ mode: 'midnight' });
  await page.keyboard.press('Escape');
  await expect(u.meterSession).toContainText(`${SAMPLE_TODAY.words} of 1,000`);
  await expect(u.meterSession).toContainText(/today/);
  expect(await mock.store(page)).toMatchObject({ sessionMode: 'midnight' });
});

test('targets show as "N of 1,000" with a progress line, and settings survive a reload', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await expect(progressLine(page, 'target-meter')).toHaveCount(1);
  await expect(progressLine(page, 'spine-progress')).toHaveCount(1);
  await expect(u.spineProgress).toHaveAttribute('aria-label', '289 of 2,000 for the project');
  await openSettings(page);
  await u.projectTarget.fill('5000');
  await u.projectTarget.blur();
  await waitForIpc(page, 'targets_set', { match: (e) => (e.args as { targets: { project: number } }).targets.project === 5000 });
  await u.sessionTarget.fill('750');
  await u.sessionTarget.press('Enter');
  await waitForIpc(page, 'targets_set', { match: (e) => (e.args as { targets: { session: number } }).targets.session === 750 });
  await u.choice('unit', 'chars').check();
  await u.choice('session', 'midnight').check();
  await page.keyboard.press('Escape');
  await expect(u.meterSession).toContainText(`of 750`);
  expect((await diskFile(page, 'kalem.yaml'))!).toContain('targets: {project: 5000, session: 750, unit: chars}');

  await page.reload();
  await u.recentItems.first().click();
  await openScene(page, 'Platform at Dusk');
  await openSettings(page);
  await expect(u.projectTarget).toHaveValue('5000');
  await expect(u.sessionTarget).toHaveValue('750');
  await expect(u.choice('unit', 'chars')).toBeChecked();
  await expect(u.choice('session', 'midnight')).toBeChecked();
  await page.keyboard.press('Escape');
  await expect(u.meterSession).toContainText(`${SAMPLE_TODAY.chars.toLocaleString('en-US')} of 750`);
  await expect(u.meterSession).toContainText(/today/);
});

test('show targets off removes the meters (binder counts stay) and persists', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await expect(u.targetMeter).toBeVisible();
  await openSettings(page);
  await u.showTargets.uncheck();
  await page.keyboard.press('Escape');
  await expect(u.targetMeter).toHaveCount(0);
  await expect(u.spineProgress).toHaveCount(0);
  await page.keyboard.press('Control+Period');
  await expect(u.app).toHaveAttribute('data-focus', 'true');
  await expect(u.focusProgress).toHaveCount(0);
  await page.keyboard.press('Escape');
  expect(await count(page, 'Platform at Dusk')).toBe(WORDS.platform);

  await page.reload();
  await u.recentItems.first().click();
  await openScene(page, 'Platform at Dusk');
  await expect(u.targetMeter).toHaveCount(0);
  await expect(u.spineProgress).toHaveCount(0);
  expect(await mock.store(page)).toMatchObject({ showTargets: false });
});

test('with no targets set the meters show counts only, with no progress line', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await mock.externalProjectChange(page, { targets: { project: null, session: null, unit: 'words' } });
  await expect(u.meterSession).not.toContainText(/ of /);
  await expect(progressLine(page, 'target-meter')).toHaveCount(0);
  await expect(progressLine(page, 'spine-progress')).toHaveCount(0);
  await expect(u.spineProgress).toContainText('289');
});

test('a non-positive target is rejected inline, with no IPC', async ({ page }) => {
  const u = await openSample(page);
  await openSettings(page);
  const mark = await ipcMark(page);
  for (const bad of ['0', '-5']) {
    await u.projectTarget.fill(bad);
    await u.projectTarget.blur();
    await expect(u.projectTarget).toHaveAttribute('aria-invalid', 'true');
    const error = page.getByTestId('settings-project-target-error');
    await expect(error).toBeVisible();
    await expect(u.projectTarget).toHaveAttribute('aria-describedby', (await error.getAttribute('id'))!);
  }
  expect(await appCalls(page, mark), 'an invalid target reached the backend').toEqual([]);
  await u.projectTarget.fill('1200');
  await u.projectTarget.blur();
  await expect(u.projectTarget).not.toHaveAttribute('aria-invalid', 'true');
  await expect(page.getByTestId('settings-project-target-error')).toHaveCount(0);
  const set = await waitForIpc(page, 'targets_set', { since: mark });
  expect(set.args).toEqual({ targets: { project: 1200, session: 1000, unit: 'words' } });
});

test.describe('narrow window', () => {
  test.use({ viewport: { width: 1000, height: 700 } });
  test('typing at the end of a scene keeps the line above the meter', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await caretAfter(page, 'and stayed.');
    await page.keyboard.press('Control+End');
    for (let i = 0; i < 8; i++) {
      await page.keyboard.press('Enter');
      await page.keyboard.type('The ticket office, one more time, and then the long walk home.');
    }
    await expect(u.targetMeter).toBeVisible();
    const box = await page.evaluate(() => {
      const caret = document.querySelector('.cm-cursor')!.getBoundingClientRect();
      const meter = document.querySelector('[data-testid="target-meter"]')!.getBoundingClientRect();
      return { caret: caret.bottom, meter: meter.top };
    });
    expect(box.caret, JSON.stringify(box)).toBeLessThan(box.meter);
  });
});
