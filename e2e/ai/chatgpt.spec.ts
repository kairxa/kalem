import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { ai, aiCalls, aiText, openAiSettings, openSampleWith } from '../helpers/ai';
import { ipcMark, waitForIpc } from '../helpers/ipc';

test.use({ mockConfig: { seed: 'mockup' } });
test.beforeEach(async ({ page }) => {
  await openSampleWith(page);
  await openAiSettings(page);
});

const chatgpt = (page: Page) => page.locator('[data-testid="ai-provider"][data-provider="chatgpt"]');
const callsOf = async (page: Page, since: number, cmd: string) => (await aiCalls(page, since)).filter((e) => e.cmd === cmd);
async function reopen(page: Page, setup?: () => Promise<unknown>) {
  await openSampleWith(page, setup);
  await openAiSettings(page);
}

test('the button is "Continue with ChatGPT" with OpenAI’s logo', async ({ page }) => {
  const button = page.getByRole('button', { name: 'Continue with ChatGPT' });
  await expect(button).toBeVisible();
  await expect(button).toHaveAttribute('data-testid', 'ai-chatgpt-continue');
  await expect(button).toContainText(aiText('ai.chatgpt.continue'));
  const logo = button.getByTestId('ai-chatgpt-logo');
  await expect(logo).toBeVisible();
  const box = await logo.boundingBox();
  expect(box!.width).toBeGreaterThan(8);
  expect(box!.height).toBeGreaterThan(8);
  const decoded = await logo.locator('img').evaluateAll((imgs) => imgs.filter((i) => getComputedStyle(i).display !== 'none').map((i) => (i as HTMLImageElement).naturalWidth));
  expect(decoded.length).toBe(1);
  expect(decoded[0]).toBeGreaterThan(0);
});

test('waiting for the browser shows a cancel; Cancel sends ai_signin_cancel with the same job and leaves the row off', async ({ page }) => {
  await ai(page).signin('chatgpt', 'hold');
  const mark = await ipcMark(page);
  await page.getByTestId('ai-chatgpt-continue').click();
  await expect(page.getByTestId('ai-signin-waiting')).toBeVisible();
  await page.getByTestId('ai-signin-cancel').click();
  await expect(page.getByTestId('ai-signin-waiting')).toHaveCount(0);
  await waitForIpc(page, 'ai_signin', { since: mark });
  const signins = await callsOf(page, mark, 'ai_signin');
  expect(signins).toHaveLength(1);
  const job = (signins[0].args as { job: number }).job;
  expect(signins[0].args).toEqual({ provider: 'chatgpt', job });
  const cancels = await callsOf(page, mark, 'ai_signin_cancel');
  expect(cancels).toHaveLength(1);
  expect(cancels[0].args).toEqual({ job });
  await expect(chatgpt(page)).toHaveAttribute('data-state', 'off');
  await expect(page.locator('[data-testid="toast"][data-kind="error"]')).toHaveCount(0);
  await expect(page.getByTestId('ai-signin-error')).toHaveCount(0);
});

test('signed in: the account, OpenAI’s one-time line, and not again after a reload', async ({ page }) => {
  await page.getByTestId('ai-chatgpt-continue').click();
  const row = chatgpt(page);
  await expect(row).toHaveAttribute('data-state', 'connected');
  await expect(page.getByTestId('ai-chatgpt-account')).toContainText('writer@example.com');
  await expect(page.getByTestId('ai-chatgpt-disclosure')).toHaveText('Eligible usage in this app uses your ChatGPT plan. Manage usage in your ChatGPT settings.');
  await expect(page.getByTestId('ai-provider-state').nth(4)).toHaveText(aiText('ai.state.signedIn'));
  await reopen(page);
  await expect(chatgpt(page)).toHaveAttribute('data-state', 'connected');
  await expect(page.getByTestId('ai-chatgpt-disclosure')).toHaveCount(0);
});

test('plan usage off: the row says so and Enable plan usage signs in again', async ({ page }) => {
  await ai(page).signin('chatgpt', 'no_plan');
  await page.getByTestId('ai-chatgpt-continue').click();
  await expect(chatgpt(page)).toHaveAttribute('data-state', 'plan-off');
  await expect(chatgpt(page).getByTestId('ai-provider-state')).toHaveText(aiText('ai.state.planOff'));
  const enable = page.getByTestId('ai-chatgpt-enable');
  await expect(enable).toBeVisible();
  await expect(page.getByTestId('ai-chatgpt-disclosure')).toHaveCount(0);
  const mark = await ipcMark(page);
  await enable.click();
  await expect(chatgpt(page)).toHaveAttribute('data-state', 'connected');
  await expect(page.getByTestId('ai-chatgpt-disclosure')).toBeVisible();
  expect(await callsOf(page, mark, 'ai_signin')).toHaveLength(1);
});

for (const outcome of ['denied', 'timeout', 'not_eligible'] as const) {
  test(`${outcome}: the row says why in words and stays not set up`, async ({ page }) => {
    await ai(page).signin('chatgpt', outcome);
    await page.getByTestId('ai-chatgpt-continue').click();
    const error = page.getByTestId('ai-signin-error');
    await expect(error).toBeVisible();
    await expect(error).toHaveAttribute('data-failure', outcome);
    await expect(error).toHaveText(aiText(`ai.failure.${outcome}`));
    await expect(chatgpt(page)).toHaveAttribute('data-state', 'off');
    await expect(page.getByTestId('ai-chatgpt-continue')).toBeVisible();
  });
}

test('Sign out sends one ai_signout and the row is off again', async ({ page }) => {
  await ai(page).connect('chatgpt');
  await reopen(page);
  const mark = await ipcMark(page);
  await page.getByTestId('ai-signout').click();
  await expect(chatgpt(page)).toHaveAttribute('data-state', 'off');
  const outs = await callsOf(page, mark, 'ai_signout');
  expect(outs).toHaveLength(1);
  expect(outs[0].args).toEqual({ provider: 'chatgpt' });
  await expect(page.getByTestId('ai-signout-note')).toHaveCount(0);
});

test('when OpenAI does not confirm the revoke, a note says so', async ({ page }) => {
  await ai(page).connect('chatgpt');
  await ai(page).revokeFails(true);
  await reopen(page);
  await page.getByTestId('ai-signout').click();
  await expect(chatgpt(page)).toHaveAttribute('data-state', 'off');
  await expect(page.getByTestId('ai-signout-note')).toHaveText(aiText('ai.signout.note'));
});

test('while OpenAI keeps the sign-in closed to Kalem the row says "Not available yet" and has no button', async ({ page }) => {
  await ai(page).chatgptAvailable(false);
  await reopen(page);
  await expect(chatgpt(page)).toHaveAttribute('data-state', 'unavailable');
  await expect(chatgpt(page).getByTestId('ai-provider-state')).toHaveText('Not available yet');
  await expect(page.getByTestId('ai-chatgpt-continue')).toHaveCount(0);
});

test('OpenRouter’s sign-in saves a key like a typed one', async ({ page }) => {
  await ai(page).signin('openrouter', 'ok');
  const mark = await ipcMark(page);
  await page.getByTestId('ai-openrouter-signin').click();
  const row = page.locator('[data-testid="ai-provider"][data-provider="openrouter"]');
  await expect(row).toHaveAttribute('data-state', 'connected');
  await expect(row.getByTestId('ai-provider-state')).toHaveText(aiText('ai.state.keySaved'));
  const signins = await callsOf(page, mark, 'ai_signin');
  expect(signins).toHaveLength(1);
  expect(signins[0].args).toMatchObject({ provider: 'openrouter' });
  await expect(row.getByTestId('ai-key-remove')).toBeVisible();
});
