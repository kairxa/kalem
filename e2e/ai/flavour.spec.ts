import { expect, test } from '../fixtures';
import { gotoWelcome, openSample } from '../helpers/ui';

test('the AI flavour: data-flavour is ai and the mock has its AI controls', async ({ page }) => {
  await gotoWelcome(page);
  await expect(page.locator('html')).toHaveAttribute('data-flavour', 'ai');
  expect(await page.evaluate(() => Object.keys(window.__kalemMock!.ai ?? {}).sort())).toEqual(
    expect.arrayContaining(['chatgptAvailable', 'connect', 'endpoint', 'holdBuild', 'mcpExists', 'release', 'reply', 'replies', 'requests', 'signin', 'state', 'models']),
  );
});

test('the AI flavour answers ai_overview through the real wrapper path', async ({ page }) => {
  await gotoWelcome(page);
  const kinds = await page.evaluate(async () => {
    const { call } = window.__kalemMock!.app;
    const o = (await call('ai_overview')) as { providers: { id: string }[] };
    return o.providers.map((p) => p.id);
  });
  expect(kinds).toEqual(['anthropic', 'openai', 'gemini', 'openrouter', 'chatgpt', 'ollama', 'custom']);
});

test('M10 #15: About names the edition "With AI" (from the AI chunk), the flavour ai', async ({ page }) => {
  await openSample(page);
  await page.keyboard.press('Control+,');
  await page.getByTestId('settings-tab-about').click();
  const edition = page.locator('[data-testid="about-edition"]');
  await expect(edition).toHaveAttribute('data-flavour', 'ai');
  await expect(edition).toContainText('With AI');
});
