import type { Page } from '@playwright/test';

import { SAMPLE_ROOT } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { AI_PROVIDERS, MCP_EXE, MCP_KINDS, aiCalls, aiFailureKinds, aiText, ai, expectedSnippet, ipcHolds, openAiSettings } from '../helpers/ai';
import { ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { optionsOf, pickOption } from '../helpers/select';
import { gotoWelcome, openSample } from '../helpers/ui';

test.use({ mockConfig: { seed: 'mockup' } });

const row = (page: Page, provider: string) => page.locator(`[data-testid="ai-provider"][data-provider="${provider}"]`);
const callsOf = async (page: Page, since: number, cmd: string) => (await aiCalls(page, since)).filter((e) => e.cmd === cmd);

test.describe('the section and what opening it asks', () => {
  test('its own page (alpha.2): the tab after General; seven provider rows in order, all off but Ollama', async ({ page }) => {
    await openSample(page);
    await page.getByTestId('settings-open').click();
    await page.getByTestId('settings-tab-ai').click();
    await expect(page.getByTestId('settings-page')).toHaveAttribute('data-page', 'ai');
    expect(await page.getByTestId('settings-tabs').locator('[role="tab"]').evaluateAll((els) => els.map((e) => e.textContent!.trim()))).toEqual(['General', 'AI', 'Sync', 'Help', 'About']);
    await openAiSettings(page);
    await expect(page.getByTestId('settings-writing')).toHaveCount(0);
    await expect(page.getByTestId('settings-about')).toHaveCount(0);
    const rows = page.getByTestId('ai-provider');
    await expect(rows).toHaveCount(7);
    expect(await rows.evaluateAll((els) => els.map((e) => e.getAttribute('data-provider')))).toEqual(AI_PROVIDERS);
    expect(await rows.evaluateAll((els) => els.map((e) => e.getAttribute('data-state')))).toEqual(['off', 'off', 'off', 'off', 'off', 'connected', 'off']);
  });

  test('opening with a project asks only ai_overview, ai_mcp_info, ai_memory_status and one ai_consent, and sends nothing', async ({ page }) => {
    await openSample(page);
    const mark = await ipcMark(page);
    await openAiSettings(page);
    await waitForIpc(page, 'ai_memory_status', { since: mark });
    await expect.poll(async () => (await aiCalls(page, mark)).length).toBeGreaterThanOrEqual(4);
    const calls = await aiCalls(page, mark);
    expect([...new Set(calls.map((c) => c.cmd))].sort()).toEqual(['ai_consent', 'ai_mcp_info', 'ai_memory_status', 'ai_overview']);
    expect(calls.filter((c) => c.cmd === 'ai_consent')).toHaveLength(1);
    expect(await ai(page).requests()).toEqual([]);
  });

  test.describe('no project', () => {
    test.use({ mockConfig: { seed: 'empty' } });
    test('opening without a project asks only ai_overview and ai_mcp_info; the memory block says to open a project', async ({ page }) => {
    await gotoWelcome(page);
    const mark = await ipcMark(page);
    await openAiSettings(page);
    await expect(page.getByTestId('ai-memory-noproject')).toBeVisible();
    const calls = await aiCalls(page, mark);
    expect([...new Set(calls.map((c) => c.cmd))].sort()).toEqual(['ai_mcp_info', 'ai_overview']);
    expect(await ai(page).requests()).toEqual([]);
    });
  });
});

test.describe('keys', () => {
  test.beforeEach(async ({ page }) => {
    await openSample(page);
    await openAiSettings(page);
  });

  test('a typed key goes to ai_key_set once, the row says Key saved, and the key is nowhere in the page or the answers', async ({ page }) => {
    const anthropic = row(page, 'anthropic');
    const mark = await ipcMark(page);
    await anthropic.getByTestId('ai-key-add').click();
    const input = page.getByTestId('ai-key-input');
    await expect(input).toBeFocused();
    await expect(input).toHaveAttribute('type', 'password');
    await expect(input).toHaveAttribute('autocomplete', 'off');
    await expect(input).toHaveAttribute('spellcheck', 'false');
    await page.keyboard.type('sk-ant-CANARY-123');
    await page.keyboard.press('Enter');

    await expect(anthropic).toHaveAttribute('data-state', 'connected');
    await expect(anthropic.getByTestId('ai-provider-state')).toHaveText(aiText('ai.state.keySaved'));
    await expect(page.getByTestId('ai-key-form')).toHaveCount(0);
    const sets = await callsOf(page, mark, 'ai_key_set');
    expect(sets).toHaveLength(1);
    expect(sets[0].args).toEqual({ provider: 'anthropic', key: '[redacted]' });
    expect(await ai(page).keychain('anthropic')).toBe('sk-ant-CANARY-123');
    expect(await page.evaluate(() => JSON.stringify(window.__kalemIpcLog))).not.toContain('CANARY');
    expect(await ipcHolds(page, 'CANARY')).toBe(false);
    expect(await page.content()).not.toContain('CANARY');
    const values = await page.evaluate(() => [...document.querySelectorAll('input,textarea')].map((e) => (e as HTMLInputElement).value));
    expect(values).not.toContain('sk-ant-CANARY-123');
    expect(JSON.stringify(await ai(page).state())).not.toContain('CANARY');
  });

  test('Esc closes the form and sends nothing; focus goes back to Add key', async ({ page }) => {
    const anthropic = row(page, 'anthropic');
    const mark = await ipcMark(page);
    await anthropic.getByTestId('ai-key-add').click();
    await expect(page.getByTestId('ai-key-input')).toBeFocused();
    await page.keyboard.type('x');
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('ai-key-form')).toHaveCount(0);
    await expect(page.getByTestId('settings-sheet')).toBeVisible();
    await expect(anthropic.getByTestId('ai-key-add')).toBeFocused();
    expect(await callsOf(page, mark, 'ai_key_set')).toEqual([]);
  });

  test('a key with a space is refused: the error shows, nothing is saved', async ({ page, guard }) => {
    guard.allow(/ai_key_set rejected/);
    const anthropic = row(page, 'anthropic');
    await anthropic.getByTestId('ai-key-add').click();
    await expect(page.getByTestId('ai-key-input')).toBeFocused();
    await page.keyboard.type('sk ant');
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('ai-key-error')).toBeVisible();
    await expect(anthropic).toHaveAttribute('data-state', 'off');
    expect((await ai(page).state()).keys).toEqual([]);
  });

  test('a blank key sends nothing', async ({ page }) => {
    const mark = await ipcMark(page);
    await row(page, 'gemini').getByTestId('ai-key-add').click();
    await expect(page.getByTestId('ai-key-input')).toBeFocused();
    await page.keyboard.type('   ');
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('ai-key-error')).toBeVisible();
    expect(await callsOf(page, mark, 'ai_key_set')).toEqual([]);
  });

  test('Remove key calls ai_key_clear once and the row is off again', async ({ page }) => {
    await ai(page).connect('openai');
    await openSample(page);
    await openAiSettings(page);
    const openai = row(page, 'openai');
    await expect(openai).toHaveAttribute('data-state', 'connected');
    const mark = await ipcMark(page);
    await openai.getByTestId('ai-key-remove').click();
    await expect(openai).toHaveAttribute('data-state', 'off');
    const clears = await callsOf(page, mark, 'ai_key_clear');
    expect(clears).toHaveLength(1);
    expect(clears[0].args).toEqual({ provider: 'openai' });
  });

  test('with 150 ms latency, Enter then an immediate Esc: once the late reply lands the row agrees with the keychain (connected)', async ({ page }) => {
    await page.evaluate(() => window.__kalemMock!.latency(150));
    const anthropic = row(page, 'anthropic');
    await anthropic.getByTestId('ai-key-add').click();
    await expect(page.getByTestId('ai-key-input')).toBeFocused();
    const mark = await ipcMark(page);
    await page.keyboard.type('sk-ant-late');
    await page.keyboard.press('Enter');
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('ai-key-form')).toHaveCount(0);
    await waitForIpc(page, 'ai_key_set', { since: mark });
    await page.evaluate(() => window.__kalemMock!.latency(0));
    expect(await ai(page).keychain('anthropic'), 'the Enter went out before the Esc').toBe('sk-ant-late');
    expect((await ai(page).state()).keys).toContain('anthropic');
    await expect(anthropic).toHaveAttribute('data-state', 'connected');
    await expect(anthropic.getByTestId('ai-key-remove')).toBeVisible();
    await expect(anthropic.getByTestId('ai-key-add')).toHaveCount(0);
  });
});

test.describe('the Ollama address', () => {
  test.beforeEach(async ({ page }) => {
    await openSample(page);
    await openAiSettings(page);
  });

  const retype = async (page: Page, text: string) => {
    const input = page.getByTestId('ai-ollama-endpoint');
    await input.focus();
    await expect(input).toBeFocused();
    await page.keyboard.press('Control+A');
    await page.keyboard.type(text);
  };

  test('Enter commits one ai_settings_set with the new address', async ({ page }) => {
    const mark = await ipcMark(page);
    await retype(page, 'http://127.0.0.1:11500');
    await page.keyboard.press('Enter');
    await expect.poll(async () => (await ai(page).state()).settings.ollamaEndpoint).toBe('http://127.0.0.1:11500');
    const sets = await callsOf(page, mark, 'ai_settings_set');
    expect(sets).toHaveLength(1);
    expect(sets[0].args).toEqual({ patch: { ollama_endpoint: 'http://127.0.0.1:11500' } });
  });

  test('leaving the field (Tab) commits it the same way, once', async ({ page }) => {
    const mark = await ipcMark(page);
    await retype(page, 'http://127.0.0.1:11501');
    await page.keyboard.press('Tab');
    await expect.poll(async () => (await ai(page).state()).settings.ollamaEndpoint).toBe('http://127.0.0.1:11501');
    expect(await callsOf(page, mark, 'ai_settings_set')).toHaveLength(1);
  });

  test('an address with a path shows the error and changes nothing', async ({ page, guard }) => {
    guard.allow(/ai_settings_set rejected/);
    await retype(page, 'http://host/path');
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('ai-ollama-error')).toBeVisible();
    expect((await ai(page).state()).settings.ollamaEndpoint).toBe('http://127.0.0.1:11434');
  });

  test('leaving the field with a bad address puts the saved one back and clears the error', async ({ page, guard }) => {
    guard.allow(/ai_settings_set rejected/);
    const input = page.getByTestId('ai-ollama-endpoint');
    await retype(page, 'foo');
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('ai-ollama-error')).toBeVisible();
    await page.keyboard.press('Tab');
    await expect(page.getByTestId('ai-ollama-error')).toHaveCount(0);
    await expect(input).toHaveValue('http://127.0.0.1:11434');
    await expect(input).toHaveAttribute('aria-invalid', 'false');
    await retype(page, 'http://host/path');
    await page.keyboard.press('Tab');
    await expect(input).toHaveValue('http://127.0.0.1:11434');
    await expect(page.getByTestId('ai-ollama-error')).toHaveCount(0);
    expect((await ai(page).state()).settings.ollamaEndpoint).toBe('http://127.0.0.1:11434');
    const mark = await ipcMark(page);
    await input.fill('');
    await page.keyboard.press('Tab');
    await expect(input).toHaveValue('http://127.0.0.1:11434');
    await expect(page.getByTestId('ai-ollama-error')).toHaveCount(0);
    expect(await callsOf(page, mark, 'ai_settings_set')).toEqual([]);
  });

  test('the error goes when the field is back at the saved address', async ({ page, guard }) => {
    guard.allow(/ai_settings_set rejected/);
    const input = page.getByTestId('ai-ollama-endpoint');
    await retype(page, 'foo');
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('ai-ollama-error')).toBeVisible();
    await expect(input).toHaveAttribute('aria-invalid', 'true');
    const mark = await ipcMark(page);
    await retype(page, 'http://127.0.0.1:11434');
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('ai-ollama-error')).toHaveCount(0);
    await expect(input).toHaveAttribute('aria-invalid', 'false');
    expect(await callsOf(page, mark, 'ai_settings_set'), 'nothing to save').toEqual([]);
  });

  test('an Enter that belongs to an IME composition commits nothing', async ({ page }) => {
    const mark = await ipcMark(page);
    await retype(page, 'http://127.0.0.1:11502');
    await page.getByTestId('ai-ollama-endpoint').dispatchEvent('keydown', { key: 'Enter', isComposing: true });
    await page.waitForTimeout(150);
    expect(await callsOf(page, mark, 'ai_settings_set')).toEqual([]);
  });
});

test.describe('the writer’s words for a backend failure (never the raw message), Indonesian', () => {
  test.use({ mockConfig: { seed: 'mockup', settings: { locale: 'id' } } });
  test('a key the keychain can’t store: the form says so in Indonesian, without the system’s English', async ({ page, guard }) => {
    guard.allow(/ai_key_set rejected/);
    await openSample(page);
    await openAiSettings(page);
    await mock.failNext(page, 'ai_key_set', 'io', 'D-Bus error: org.freedesktop.secrets was not provided');
    await row(page, 'anthropic').getByTestId('ai-key-add').click();
    await page.keyboard.type('sk-ant-x');
    await page.keyboard.press('Enter');
    const error = page.getByTestId('ai-key-error');
    await expect(error).toHaveText(aiText('ai.key.failed', 'id').replace('{reason}', aiText('ai.error.io', 'id')));
    await expect(error).not.toContainText('D-Bus');
  });
});

test.describe('the writer’s words for a backend failure (never the raw message)', () => {
  test('a custom model id that can’t be saved: a sentence, not the backend’s message', async ({ page, guard }) => {
    await gotoWelcome(page);
    guard.allow(/ai_settings_set rejected/);
    await ai(page).model({ provider: 'ollama', model: 'llama3.2' });
    await openSample(page);
    await openAiSettings(page);
    await mock.failNext(page, 'ai_settings_set', 'io', 'os error 5: access is denied: C:\\Users\\x\\ai.json');
    await page.getByTestId('ai-model-custom').fill('mine');
    await page.getByTestId('ai-model-custom-add').click();
    const error = page.getByTestId('ai-model-custom-error');
    await expect(error).toHaveText(aiText('ai.model.customFailed').replace('{reason}', aiText('ai.error.io')));
    await expect(error).not.toContainText('os error');
  });
});

test.describe('keyboard', () => {
  test('Enter on Test connection keeps the focus there while it runs and after', async ({ page }) => {
    await gotoWelcome(page);
    await ai(page).connect('anthropic');
    await ai(page).model({ provider: 'anthropic', model: 'anthropic-small' });
    await openSample(page);
    await openAiSettings(page);
    await ai(page).reply({ hold: true });
    const button = page.getByTestId('ai-test');
    await button.focus();
    await page.keyboard.press('Enter');
    await expect(button).toHaveAttribute('aria-disabled', 'true');
    await expect(button).toBeFocused();
    await ai(page).release();
    await expect(page.getByTestId('ai-test-result')).toHaveAttribute('data-state', 'ok');
    await expect(button).toBeFocused();
    await expect(button).toHaveAttribute('aria-disabled', 'false');
  });

  test('Enter on Continue with ChatGPT moves the focus to the waiting row’s Cancel', async ({ page }) => {
    await openSample(page);
    await openAiSettings(page);
    await ai(page).signin('chatgpt', 'hold');
    await page.getByTestId('ai-chatgpt-continue').focus();
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('ai-signin-waiting')).toBeVisible();
    await expect(page.getByTestId('ai-signin-cancel')).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('ai-chatgpt-continue')).toBeFocused();
  });

  test('revoking the last permission puts the focus on the Permissions title, not the page', async ({ page }) => {
    await gotoWelcome(page);
    await ai(page).connect('anthropic');
    await ai(page).model({ provider: 'anthropic', model: 'anthropic-large' });
    await openSample(page);
    await openAiSettings(page);
    await page.getByTestId('ai-memory-build').click();
    await expect(page.getByTestId('ai-memory-start')).toBeEnabled();
    await page.getByTestId('ai-memory-start').click();
    await page.getByTestId('ai-consent-allow').click();
    await expect(page.getByTestId('ai-memory-sheet')).toHaveAttribute('data-phase', 'result');
    await page.getByTestId('ai-memory-close').click();
    const revoke = page.getByTestId('ai-consent-revoke');
    await expect(revoke).toHaveCount(1);
    await revoke.focus();
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('ai-consent-row')).toHaveCount(0);
    await expect(page.locator('[data-testid="ai-consents"] h4')).toBeFocused();
  });

  test('Tab visits the controls of the section in order and never leaves the sheet, lazy section included', async ({ page }) => {
    await openSample(page);
    await openAiSettings(page);
    const first = row(page, 'anthropic').getByTestId('ai-key-add');
    await first.focus();
    await expect(first).toBeFocused();
    const seen: string[] = [];
    for (let i = 0; i < 24; i++) {
      seen.push(await page.evaluate(() => `${document.activeElement?.getAttribute('data-testid') ?? document.activeElement?.tagName}|${document.activeElement?.closest('[data-testid="settings-sheet"]') ? 'in' : 'OUT'}`));
      await page.keyboard.press('Tab');
    }
    expect(seen.filter((s) => s.endsWith('|OUT'))).toEqual([]);
    const ids = seen.map((s) => s.split('|')[0]);
    const wanted = ['ai-key-add', 'ai-key-add', 'ai-key-add', 'ai-key-add', 'ai-openrouter-signin', 'ai-chatgpt-continue', 'ai-ollama-endpoint', 'ai-endpoint-setup', 'ai-model-select'];
    expect(ids.slice(0, wanted.length)).toEqual(wanted);
    expect(ids).toContain('ai-memory-keep-fresh');
    expect(ids).toContain('ai-mcp-client');
    expect(ids).toContain('ai-mcp-copy');
  });
});

test.describe('models and Test connection', () => {
  test.beforeEach(async ({ page }) => {
    await openSample(page);
    await ai(page).connect('anthropic');
    await ai(page).connect('chatgpt', { account: 'a@b.c', planUsage: true });
    await openSample(page);
    await openAiSettings(page);
  });

  test('the select lists the connected providers’ models in groups; choosing one saves it and shows its context', async ({ page }) => {
    const options = await optionsOf(page, 'ai-model-select');
    const values = options.map((o) => o.value);
    expect(values).toEqual(expect.arrayContaining(['anthropic:anthropic-small', 'anthropic:anthropic-large', 'chatgpt:gpt-mock', 'ollama:llama3.2']));
    expect(values).not.toContain('gemini:gemini-small');
    const groupOf = (v: string) => options.find((o) => o.value === v)?.group;
    expect(groupOf('anthropic:anthropic-large')).toBe(aiText('ai.provider.anthropic'));
    expect(groupOf('chatgpt:gpt-mock')).toBe(aiText('ai.provider.chatgpt'));
    expect(groupOf('ollama:llama3.2')).toBe(aiText('ai.provider.ollama'));
    const mark = await ipcMark(page);
    await pickOption(page, 'ai-model-select', 'anthropic:anthropic-large');
    await expect.poll(async () => (await callsOf(page, mark, 'ai_settings_set')).length).toBe(1);
    expect((await callsOf(page, mark, 'ai_settings_set'))[0].args).toEqual({ patch: { model: { provider: 'anthropic', model: 'anthropic-large' } } });
    await expect(page.getByTestId('ai-model-context')).toContainText('200,000');
  });

  test('a custom model id is added with add_custom, listed with a remove button and offered in the select', async ({ page }) => {
    await ai(page).model({ provider: 'anthropic', model: 'anthropic-small' });
    await openSample(page);
    await openAiSettings(page);
    const mark = await ipcMark(page);
    const custom = page.getByTestId('ai-model-custom');
    await custom.focus();
    await expect(custom).toBeFocused();
    await page.keyboard.type('my-model');
    await page.getByTestId('ai-model-custom-add').click();
    await expect(page.locator('[data-testid="ai-model-custom-row"][data-id="my-model"]')).toBeVisible();
    const sets = await callsOf(page, mark, 'ai_settings_set');
    expect(sets).toHaveLength(1);
    expect(sets[0].args).toEqual({ patch: { add_custom: { provider: 'anthropic', id: 'my-model', context: null } } });
    expect((await optionsOf(page, 'ai-model-select')).map((o) => o.value)).toContain('anthropic:my-model');
    await page.locator('[data-testid="ai-model-custom-row"][data-id="my-model"]').getByTestId('ai-model-custom-remove').click();
    await expect(page.getByTestId('ai-model-custom-row')).toHaveCount(0);
  });

  test('a blank custom id cannot be added', async ({ page }) => {
    await ai(page).model({ provider: 'anthropic', model: 'anthropic-small' });
    await openSample(page);
    await openAiSettings(page);
    await expect(page.getByTestId('ai-model-custom-add')).toBeDisabled();
    const mark = await ipcMark(page);
    await page.getByTestId('ai-model-custom').focus();
    await page.keyboard.press('Enter');
    expect(await callsOf(page, mark, 'ai_settings_set')).toEqual([]);
  });

  test('Refresh list asks ai_models again with refresh: true', async ({ page }) => {
    await optionsOf(page, 'ai-model-select');
    const mark = await ipcMark(page);
    await page.getByTestId('ai-model-refresh').click();
    await expect.poll(async () => (await callsOf(page, mark, 'ai_models')).length).toBeGreaterThan(0);
    const calls = await callsOf(page, mark, 'ai_models');
    expect(calls.every((c) => (c.args as { refresh: boolean }).refresh === true)).toBe(true);
    expect(calls.map((c) => (c.args as { provider: string }).provider).sort()).toEqual(['anthropic', 'chatgpt', 'ollama']);
  });

  test('a list that failed shows a note and the catalogue’s models', async ({ page }) => {
    await ai(page).models('gemini', { failure: 'network' });
    await ai(page).connect('gemini');
    await openSample(page);
    await openAiSettings(page);
    const options = await optionsOf(page, 'ai-model-select');
    expect(options.map((o) => o.value)).toEqual(expect.arrayContaining(['gemini:gemini-small', 'gemini:gemini-large']));
    const note = page.locator('[data-testid="ai-model-note"][data-provider="gemini"]');
    await expect(note).toBeVisible();
    await expect(note).toContainText(aiText('ai.failure.network'));
  });

  test('Test connection answers ok with the time, and one ai_test call', async ({ page }) => {
    await ai(page).model({ provider: 'anthropic', model: 'anthropic-small' });
    await openSample(page);
    await openAiSettings(page);
    await ai(page).reply({ text: 'OK' });
    const mark = await ipcMark(page);
    await page.getByTestId('ai-test').click();
    const result = page.getByTestId('ai-test-result');
    await expect(result).toHaveAttribute('data-state', 'ok');
    expect(await callsOf(page, mark, 'ai_test')).toHaveLength(1);
    expect((await callsOf(page, mark, 'ai_test'))[0].args).toEqual({ model: { provider: 'anthropic', model: 'anthropic-small' } });
  });

  test('every failure kind shows its own sentence', async ({ page }) => {
    await ai(page).model({ provider: 'anthropic', model: 'anthropic-small' });
    await openSample(page);
    await openAiSettings(page);
    const kinds = aiFailureKinds();
    expect(kinds).toHaveLength(21);
    for (const kind of kinds) {
      await ai(page).reply({ failure: kind as never });
      await page.getByTestId('ai-test').click();
      const result = page.locator(`[data-testid="ai-test-result"][data-state="failed"][data-failure="${kind}"]`);
      await expect(result, kind).toBeVisible();
      await expect(result, kind).toHaveText(aiText(`ai.failure.${kind}`));
    }
  });
});

test.describe('kalem-mcp', () => {
  test.beforeEach(async ({ context, page }) => {
    await context.grantPermissions(['clipboard-read', 'clipboard-write']);
    await openSample(page);
    await openAiSettings(page);
  });

  test('each client shows the contract’s snippet for the open project', async ({ page }) => {
    const radios = page.getByTestId('ai-mcp-client');
    await expect(radios).toHaveCount(3);
    expect(await radios.evaluateAll((els) => els.map((e) => (e as HTMLInputElement).value))).toEqual(MCP_KINDS.map((k) => k.radio));
    for (const { radio, kind } of MCP_KINDS) {
      await page.locator(`[data-testid="ai-mcp-client"][value="${radio}"]`).check();
      await expect(page.getByTestId('ai-mcp-snippet')).toHaveText(expectedSnippet(kind, MCP_EXE, SAMPLE_ROOT));
    }
  });

  test('Copy puts the shown snippet on the clipboard and says so', async ({ page }) => {
    await page.locator('[data-testid="ai-mcp-client"][value="codex"]').check();
    await page.getByTestId('ai-mcp-copy').click();
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(expectedSnippet('codex', MCP_EXE, SAMPLE_ROOT));
    await expect(page.getByTestId('toast').filter({ hasText: aiText('ai.mcp.copied') })).toBeVisible();
  });

  test('a missing kalem-mcp.exe is said, the snippets stay', async ({ page }) => {
    await expect(page.getByTestId('ai-mcp-missing')).toHaveCount(0);
    await ai(page).mcpExists(false);
    await openSample(page);
    await openAiSettings(page);
    await expect(page.getByTestId('ai-mcp-missing')).toBeVisible();
    await expect(page.getByTestId('ai-mcp-snippet')).toContainText('mcpServers');
  });
});

test.describe('your own endpoint (§14 #40)', () => {
  const custom = (page: Page) => row(page, 'custom');

  test('Set up… saves a name, an address and a format; the row shows where Kalem sends, then the key flow', async ({ page }) => {
    await openSample(page);
    await openAiSettings(page);
    await expect(custom(page).getByTestId('ai-provider-name')).toHaveText(aiText('ai.provider.custom'));
    await expect(custom(page).getByTestId('ai-provider-state')).toHaveText(aiText('ai.state.off'));
    await custom(page).getByTestId('ai-endpoint-setup').click();
    await expect(page.getByTestId('ai-endpoint-name')).toBeFocused();
    await page.getByTestId('ai-endpoint-name').fill('Studio server');
    await page.getByTestId('ai-endpoint-url').fill('http://127.0.0.1:1234');
    await expect(page.getByTestId('ai-endpoint-preview')).toHaveText(aiText('ai.endpoint.sendsTo').replace('{url}', 'http://127.0.0.1:1234/v1/chat/completions'));
    await page.locator('[data-testid="ai-endpoint-format"] input[data-format="anthropic_messages"]').check();
    await expect(page.getByTestId('ai-endpoint-preview')).toContainText('http://127.0.0.1:1234/v1/messages');
    await page.locator('[data-testid="ai-endpoint-format"] input[data-format="openai_chat"]').check();
    const mark = await ipcMark(page);
    await page.getByTestId('ai-endpoint-save').click();
    await expect.poll(async () => (await callsOf(page, mark, 'ai_settings_set')).length).toBe(1);
    expect((await callsOf(page, mark, 'ai_settings_set'))[0].args).toEqual({ patch: { set_endpoint: { name: 'Studio server', base_url: 'http://127.0.0.1:1234', format: 'openai_chat' } } });
    await expect(custom(page).getByTestId('ai-provider-name')).toHaveText('Studio server');
    await expect(custom(page).getByTestId('ai-provider-state')).toHaveText(aiText('ai.state.local'));
    await expect(custom(page).getByTestId('ai-endpoint-address')).toHaveText('http://127.0.0.1:1234/v1/chat/completions');
    await expect(custom(page).getByTestId('ai-endpoint-local-hint')).toHaveText(aiText('ai.endpoint.localHint'));
    await expect(custom(page).getByTestId('ai-key-add')).toBeFocused();
    const key = 'sk-endpoint-CANARY-4040';
    await custom(page).getByTestId('ai-key-add').click();
    await expect(custom(page)).toContainText(aiText('ai.endpoint.keyHint'));
    await page.getByTestId('ai-key-input').fill(key);
    await page.getByTestId('ai-key-save').click();
    await expect(custom(page).getByTestId('ai-key-remove')).toBeFocused();
    expect(await ai(page).keychain('custom')).toBe(key);
    expect(await ipcHolds(page, key)).toBe(false);
    const values = (await optionsOf(page, 'ai-model-select')).map((o) => o.value);
    expect(values).toContain('custom:local-model');
  });

  test('a blank name, a bad address and Esc save nothing', async ({ page }) => {
    await openSample(page);
    await openAiSettings(page);
    await custom(page).getByTestId('ai-endpoint-setup').click();
    const mark = await ipcMark(page);
    await page.getByTestId('ai-endpoint-url').fill('http://127.0.0.1:1234/v1');
    await page.getByTestId('ai-endpoint-save').click();
    await expect(page.getByTestId('ai-endpoint-name-error')).toHaveText(aiText('ai.endpoint.nameMissing'));
    await expect(page.getByTestId('ai-endpoint-name')).toBeFocused();
    await page.getByTestId('ai-endpoint-name').fill('Studio\u200Dserver');
    await page.getByTestId('ai-endpoint-save').click();
    await expect(page.getByTestId('ai-endpoint-name-error')).toHaveText(aiText('ai.endpoint.nameInvalid'));
    await page.getByTestId('ai-endpoint-name').fill('Studio');
    for (const bad of ['ftp://host/v1', 'https://user@host/v1', 'https://host/v1?key=1', 'host:1234']) {
      await page.getByTestId('ai-endpoint-url').fill(bad);
      await expect(page.getByTestId('ai-endpoint-preview')).toHaveCount(0);
      await page.getByTestId('ai-endpoint-save').click();
      await expect(page.getByTestId('ai-endpoint-url-error'), bad).toHaveText(aiText('ai.endpoint.invalid'));
      await expect(page.getByTestId('ai-endpoint-url')).toBeFocused();
      await expect(page.getByTestId('ai-endpoint-url')).toHaveAttribute('aria-invalid', 'true');
    }
    await page.getByTestId('ai-endpoint-url').fill('http://192.168.1.5:1234/v1');
    await expect(page.getByTestId('ai-endpoint-http-note')).toHaveText(aiText('ai.endpoint.insecure'));
    await page.getByTestId('ai-endpoint-url').press('Escape');
    await expect(page.getByTestId('ai-endpoint-form')).toHaveCount(0);
    await expect(custom(page).getByTestId('ai-endpoint-setup')).toBeFocused();
    await expect(page.getByTestId('settings-sheet')).toBeVisible();
    expect(await callsOf(page, mark, 'ai_settings_set')).toEqual([]);
  });

  test('a cloud endpoint asks each project; the sheet names it and its host; a new address asks again', async ({ page }) => {
    await openSample(page);
    await ai(page).endpoint({ name: 'Gateway', baseUrl: 'https://llm.example.org/v1', format: 'openai_chat' });
    await ai(page).model({ provider: 'custom', model: 'local-model' });
    await openSample(page);
    await openAiSettings(page);
    await expect(custom(page).getByTestId('ai-provider-state')).toHaveText(aiText('ai.state.online').replace('{host}', 'llm.example.org'));
    await expect(custom(page).getByTestId('ai-endpoint-privacy')).toHaveText(aiText('ai.endpoint.privacy'));
    await page.getByTestId('ai-memory-build').click();
    await page.getByTestId('ai-memory-start').click();
    const consent = page.getByTestId('ai-consent');
    await expect(consent).toBeVisible();
    await expect(page.getByTestId('ai-consent-title')).toContainText('Gateway');
    await expect(page.getByTestId('ai-consent-host')).toHaveText('llm.example.org');
    await expect(consent).toContainText(aiText('ai.consent.staysCustom').replace('{host}', 'llm.example.org'));
    await page.getByTestId('ai-consent-allow').click();
    await expect(consent).toHaveCount(0);
    expect(Object.values((await ai(page).state()).consents).flat()).toContain('custom');
    await page.getByTestId('ai-memory-close').click();
    await custom(page).getByTestId('ai-endpoint-edit').click();
    await expect(page.getByTestId('ai-endpoint-name')).toHaveValue('Gateway');
    await page.getByTestId('ai-endpoint-url').fill('https://llm.example.org/openai/v1');
    await expect(page.getByTestId('ai-endpoint-change-note')).toHaveText(aiText('ai.endpoint.addressChange'));
    await page.getByTestId('ai-endpoint-save').click();
    await expect(custom(page).getByTestId('ai-endpoint-edit')).toBeFocused();
    expect(Object.values((await ai(page).state()).consents).flat()).not.toContain('custom');
  });

  test('no list: the model id is typed with its context; Remove endpoint asks first and takes everything with it', async ({ page }) => {
    await openSample(page);
    await ai(page).connect('custom');
    await ai(page).connect('anthropic');
    await ai(page).models('custom', []);
    await openSample(page);
    await openAiSettings(page);
    await page.getByTestId('ai-model-refresh').click();
    await expect(page.locator('[data-testid="ai-model-note"][data-provider="custom"]')).toHaveText(aiText('ai.model.emptyCustom').replace('{provider}', 'Studio server'));
    await expect(page.getByTestId('ai-custom-provider')).toContainText('Studio server');
    await page.getByTestId('ai-model-custom').fill('qwen3-32b');
    await page.getByTestId('ai-model-custom-context').fill('100');
    await page.getByTestId('ai-model-custom-add').click();
    await expect(page.getByTestId('ai-model-custom-context-error')).toHaveText(aiText('ai.model.contextInvalid'));
    const mark = await ipcMark(page);
    await page.getByTestId('ai-model-custom-context').fill('40,960');
    await page.getByTestId('ai-model-custom-add').click();
    await expect.poll(async () => (await callsOf(page, mark, 'ai_settings_set')).length).toBe(1);
    expect((await callsOf(page, mark, 'ai_settings_set'))[0].args).toEqual({ patch: { add_custom: { provider: 'custom', id: 'qwen3-32b', context: 40960 } } });
    await pickOption(page, 'ai-model-select', 'custom:qwen3-32b');
    await expect(page.getByTestId('ai-model-context')).toContainText('40,960');
    await custom(page).getByTestId('ai-endpoint-remove').click();
    await expect(page.getByTestId('confirm-title')).toHaveText(aiText('ai.endpoint.removeTitle').replace('{name}', 'Studio server'));
    await page.getByTestId('confirm-ok').click();
    await expect(custom(page).getByTestId('ai-endpoint-setup')).toBeFocused();
    const st = await ai(page).state();
    expect(st.settings.model).toBeNull();
    expect(st.settings.custom.filter((c) => c.provider === 'custom')).toEqual([]);
  });

  test('a later build’s format: Not available yet, and Remove endpoint still works', async ({ page }) => {
    await openSample(page);
    await ai(page).endpoint({ name: 'Later', baseUrl: 'https://x.example', format: 'gemini_native' });
    await openSample(page);
    await openAiSettings(page);
    await expect(custom(page)).toHaveAttribute('data-state', 'unavailable');
    await expect(custom(page).getByTestId('ai-provider-state')).toHaveText(aiText('ai.state.unavailable'));
    await expect(custom(page).getByTestId('ai-endpoint-edit')).toHaveCount(0);
    await custom(page).getByTestId('ai-endpoint-remove').click();
    await page.getByTestId('confirm-ok').click();
    await expect(custom(page)).toHaveAttribute('data-state', 'off');
  });
});

test.describe('OpenRouter routing', () => {
  const DEEPSEEK = { provider: 'openrouter' as const, model: 'deepseek/deepseek-v4.1-flash-1017' };
  test.beforeEach(async ({ page }) => {
    await openSample(page);
    await ai(page).connect('openrouter');
    await openSample(page);
  });

  test('the privacy box is on by default; unticking it saves private: false and keeps the rest', async ({ page }) => {
    await openAiSettings(page);
    const box = row(page, 'openrouter').getByTestId('ai-openrouter-private');
    await expect(box).toBeChecked();
    await expect(row(page, 'openrouter')).toContainText(aiText('ai.openrouter.private'));
    const mark = await ipcMark(page);
    await box.uncheck();
    await expect.poll(async () => (await callsOf(page, mark, 'ai_settings_set')).length).toBe(1);
    expect((await callsOf(page, mark, 'ai_settings_set'))[0].args).toEqual({ patch: { openrouter: { private: false, pin: null } } });
    await expect(box).not.toBeChecked();
  });

  test('Advanced is folded; with no OpenRouter model it says to choose one and lists nothing', async ({ page }) => {
    await openAiSettings(page);
    const toggle = row(page, 'openrouter').getByTestId('ai-openrouter-advanced');
    await expect(toggle).toHaveAttribute('aria-expanded', 'false');
    await expect(page.getByTestId('ai-openrouter-advanced-body')).toHaveCount(0);
    const mark = await ipcMark(page);
    await toggle.click();
    await expect(toggle).toHaveAttribute('aria-expanded', 'true');
    await expect(page.getByTestId('ai-openrouter-advanced-body')).toContainText(aiText('ai.openrouter.chooseModel'));
    expect(await callsOf(page, mark, 'ai_openrouter_hosts')).toEqual([]);
  });

  test('with the box on, Advanced lists only hosts that keep nothing and says how many it hides', async ({ page }) => {
    await ai(page).model(DEEPSEEK);
    await openSample(page);
    await openAiSettings(page);
    const mark = await ipcMark(page);
    await row(page, 'openrouter').getByTestId('ai-openrouter-advanced').click();
    await expect.poll(async () => (await callsOf(page, mark, 'ai_openrouter_hosts')).length).toBe(1);
    expect((await callsOf(page, mark, 'ai_openrouter_hosts'))[0].args).toEqual({ model: DEEPSEEK.model });
    expect((await optionsOf(page, 'ai-openrouter-host')).map((o) => o.label)).toEqual([aiText('ai.openrouter.hostAny'), 'DeepInfra', 'Together']);
    await expect(page.getByTestId('ai-openrouter-hosts-filtered')).toHaveText(aiText('ai.openrouter.hostsFiltered').replace('{shown}', '2').replace('{total}', '3'));
    await row(page, 'openrouter').getByTestId('ai-openrouter-private').uncheck();
    await expect.poll(async () => (await optionsOf(page, 'ai-openrouter-host')).length).toBe(4);
    await expect(page.getByTestId('ai-openrouter-hosts-filtered')).toHaveCount(0);
  });

  test('pinning DeepSeek (box off): saved for the model and shown folded; ticking the box sends it back to Any and says why', async ({ page }) => {
    await ai(page).model(DEEPSEEK);
    await openSample(page);
    await openAiSettings(page);
    const box = row(page, 'openrouter').getByTestId('ai-openrouter-private');
    const mark = await ipcMark(page);
    await box.uncheck();
    await row(page, 'openrouter').getByTestId('ai-openrouter-advanced').click();
    await pickOption(page, 'ai-openrouter-host', 'deepseek');
    await expect.poll(async () => (await callsOf(page, mark, 'ai_settings_set')).length).toBe(2);
    expect((await callsOf(page, mark, 'ai_settings_set'))[1].args).toEqual({
      patch: { openrouter: { private: false, pin: { model: DEEPSEEK.model, host: 'deepseek', label: 'DeepSeek' } } },
    });
    await expect(page.getByTestId('ai-openrouter-advanced-body')).toContainText(aiText('ai.openrouter.hostPinnedHint'));
    await row(page, 'openrouter').getByTestId('ai-openrouter-advanced').click();
    await expect(page.getByTestId('ai-openrouter-pinned')).toHaveText(aiText('ai.openrouter.pinned').replace('{host}', 'DeepSeek'));
    await box.check();
    await expect.poll(async () => (await callsOf(page, mark, 'ai_settings_set')).length).toBe(3);
    expect((await callsOf(page, mark, 'ai_settings_set'))[2].args).toEqual({ patch: { openrouter: { private: true, pin: null } } });
    await expect(page.getByTestId('ai-openrouter-pin-dropped')).toHaveText(aiText('ai.openrouter.pinDropped').replace('{host}', 'DeepSeek'));
    await expect(page.getByTestId('ai-openrouter-pinned')).toHaveCount(0);
  });

  test('a host that keeps nothing stays pinned when the box is ticked', async ({ page }) => {
    await ai(page).model(DEEPSEEK);
    await openSample(page);
    await openAiSettings(page);
    const mark = await ipcMark(page);
    await row(page, 'openrouter').getByTestId('ai-openrouter-advanced').click();
    await pickOption(page, 'ai-openrouter-host', 'together');
    await row(page, 'openrouter').getByTestId('ai-openrouter-private').uncheck();
    await row(page, 'openrouter').getByTestId('ai-openrouter-private').check();
    await expect.poll(async () => (await callsOf(page, mark, 'ai_settings_set')).length).toBe(3);
    const pinned = { model: DEEPSEEK.model, host: 'together', label: 'Together' };
    expect((await callsOf(page, mark, 'ai_settings_set'))[2].args).toEqual({ patch: { openrouter: { private: true, pin: pinned } } });
    await expect(page.getByTestId('ai-openrouter-pin-dropped')).toHaveCount(0);
  });

  test('a host list that fails says why and keeps Any', async ({ page }) => {
    await ai(page).model(DEEPSEEK);
    await ai(page).hostsFailure('network');
    await openSample(page);
    await openAiSettings(page);
    await row(page, 'openrouter').getByTestId('ai-openrouter-advanced').click();
    await expect(page.getByTestId('ai-openrouter-hosts-note')).toContainText(aiText('ai.failure.network'));
    expect((await optionsOf(page, 'ai-openrouter-host')).map((o) => o.value)).toEqual(['']);
  });
});
