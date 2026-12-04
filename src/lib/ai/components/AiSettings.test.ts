import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, within } from '@testing-library/svelte';
import { tick } from 'svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import { setLocale } from '../../i18n';
import { ui } from '../../stores/ui.svelte';
import { AI_FAILURES } from '../failures';
import en from '../i18n/en.json';
import { aiStore } from '../store.svelte';
import { FakeAi, deferred, status } from '../test/fake-ai';
import { closeProject, openProject } from '../test/project';
import AiSettings from './AiSettings.svelte';

let ai: FakeAi;

const settle = async () => {
  for (let i = 0; i < 12; i++) await Promise.resolve();
  await tick();
};
const tid = (id: string) => screen.getByTestId(id);
const row = (p: string) => document.querySelector<HTMLElement>(`[data-testid="ai-provider"][data-provider="${p}"]`)!;
const inRow = (p: string, id: string) => row(p).querySelector<HTMLElement>(`[data-testid="${id}"]`);

async function mount() {
  render(AiSettings);
  await settle();
}

beforeEach(() => {
  setLocale('en');
  ai = new FakeAi().install();
  Object.defineProperty(navigator, 'clipboard', { value: { writeText: vi.fn(async () => {}) }, configurable: true });
});

afterEach(() => {
  cleanup();
  aiStore.reset();
  closeProject();
  ui.toasts = [];
  ui.confirm = null;
  clearMocks();
  vi.restoreAllMocks();
});

describe('Settings › AI: the section', () => {
  it('is a section titled AI with the hint, blocks in order, six providers in enum order', async () => {
    openProject();
    await mount();
    const section = tid('ai-settings');
    expect(section.tagName).toBe('SECTION');
    expect(section.getAttribute('aria-labelledby')).toBe(tid('ai-settings-title').id);
    expect(tid('ai-settings-title').textContent).toBe('AI');
    expect(tid('ai-settings-hint').textContent).toBe("Nothing is sent until you click. Keys stay in your system's keychain.");
    const order = [...section.querySelectorAll('[data-testid="ai-providers"], [data-testid="ai-model"], [data-testid="ai-memory"], [data-testid="ai-consents"], [data-testid="ai-mcp"]')].map((e) => e.getAttribute('data-testid'));
    expect(order).toEqual(['ai-providers', 'ai-model', 'ai-memory', 'ai-consents', 'ai-mcp']);
    const rows = screen.getAllByTestId('ai-provider');
    expect(rows.map((r) => [r.dataset.provider, r.dataset.state])).toEqual([
      ['anthropic', 'off'],
      ['openai', 'off'],
      ['gemini', 'off'],
      ['openrouter', 'off'],
      ['chatgpt', 'off'],
      ['ollama', 'connected'],
    ]);
    expect(rows.map((r) => within(r).getByTestId('ai-provider-name').textContent)).toEqual(['Anthropic', 'OpenAI', 'Google Gemini', 'OpenRouter', 'ChatGPT', 'Ollama (on this computer)']);
    expect(ai.calls.map((c) => c.cmd).sort()).toEqual(['ai_consent', 'ai_mcp_info', 'ai_memory_status', 'ai_overview']);
  });

  it('Indonesian names', async () => {
    setLocale('id');
    openProject();
    await mount();
    expect(inRow('anthropic', 'ai-key-add')!.textContent).toBe('Tambah API key');
    expect(tid('ai-test').textContent!.trim()).toBe('Uji koneksi');
    expect(tid('ai-memory-build').textContent).toBe('Buat memori cerita…');
    expect(tid('ai-memory-keep-fresh').parentElement!.textContent!.trim()).toBe('Perbarui setelah diedit');
    expect(tid('ai-memory').querySelector('h4')!.textContent).toBe('Memori cerita');
    expect(inRow('chatgpt', 'ai-chatgpt-continue')!.textContent!.trim()).toBe('Continue with ChatGPT');
  });
});

describe('Settings › AI: keys', () => {
  it('Add key → a password field; Enter saves once; the key leaves no trace', async () => {
    await mount();
    await fireEvent.click(inRow('anthropic', 'ai-key-add')!);
    await settle();
    const input = tid('ai-key-input') as HTMLInputElement;
    expect(input.type).toBe('password');
    expect(input.getAttribute('autocomplete')).toBe('off');
    expect(input.getAttribute('spellcheck')).toBe('false');
    expect(document.activeElement).toBe(input);
    const key = 'sk-ant-canary-1234567890';
    input.value = key;
    await fireEvent.submit(tid('ai-key-form'));
    await settle();
    expect(ai.of('ai_key_set')).toEqual([{ provider: 'anthropic', key }]);
    expect(row('anthropic').dataset.state).toBe('connected');
    expect(inRow('anthropic', 'ai-provider-state')!.textContent).toBe('Key saved');
    expect(screen.queryByTestId('ai-key-form')).toBeNull();
    expect(document.activeElement).toBe(inRow('anthropic', 'ai-key-remove'));
    expect(document.documentElement.outerHTML).not.toContain(key);
    for (const el of document.querySelectorAll('input')) expect(el.value).not.toContain(key);
    expect(JSON.stringify(aiStore.overview)).not.toContain(key);
  });

  it('Esc cancels with nothing sent and keeps the Settings sheet open', async () => {
    await mount();
    await fireEvent.click(inRow('openai', 'ai-key-add')!);
    await settle();
    (tid('ai-key-input') as HTMLInputElement).value = 'sk-x';
    const outer = vi.fn();
    document.addEventListener('keydown', outer);
    const ev = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true });
    tid('ai-key-input').dispatchEvent(ev);
    await settle();
    document.removeEventListener('keydown', outer);
    expect(ev.defaultPrevented).toBe(true);
    expect(screen.queryByTestId('ai-key-form')).toBeNull();
    expect(ai.of('ai_key_set')).toEqual([]);
    expect(document.activeElement).toBe(inRow('openai', 'ai-key-add'));
  });

  it('a key with a space → the inline error', async () => {
    await mount();
    await fireEvent.click(inRow('gemini', 'ai-key-add')!);
    await settle();
    (tid('ai-key-input') as HTMLInputElement).value = 'AIza bad key';
    await fireEvent.click(tid('ai-key-save'));
    await settle();
    expect(tid('ai-key-error').textContent).toBe("That doesn't look like a key. Paste it again, without spaces.");
    expect(tid('ai-key-input').getAttribute('aria-invalid')).toBe('true');
    expect(row('gemini').dataset.state).toBe('off');
  });

  it('a blank key sends nothing', async () => {
    await mount();
    await fireEvent.click(inRow('gemini', 'ai-key-add')!);
    await settle();
    await fireEvent.click(tid('ai-key-save'));
    await settle();
    expect(ai.of('ai_key_set')).toEqual([]);
    expect(screen.getByTestId('ai-key-error')).toBeTruthy();
  });

  it('Remove key → ai_key_clear', async () => {
    ai.set('openai', { connected: true });
    await mount();
    await fireEvent.click(inRow('openai', 'ai-key-remove')!);
    await settle();
    expect(ai.of('ai_key_clear')).toEqual([{ provider: 'openai' }]);
    expect(row('openai').dataset.state).toBe('off');
  });
});

describe('Settings › AI: sign-ins', () => {
  it('Continue with ChatGPT: logo, waiting + cancel', async () => {
    ai.signin = () => new Promise(() => {});
    await mount();
    const button = inRow('chatgpt', 'ai-chatgpt-continue')!;
    expect(button.textContent!.trim()).toBe('Continue with ChatGPT');
    expect(button.querySelector('[data-testid="ai-chatgpt-logo"]')!.querySelectorAll('img')).toHaveLength(2);
    await fireEvent.click(button);
    await settle();
    expect(inRow('chatgpt', 'ai-signin-waiting')!.textContent).toBe('Finish signing in in your browser…');
    await fireEvent.click(inRow('chatgpt', 'ai-signin-cancel')!);
    await settle();
    expect(ai.of('ai_signin_cancel')).toEqual([{ job: ai.of('ai_signin')[0].job }]);
    expect(inRow('chatgpt', 'ai-signin-waiting')).toBeNull();
    expect(inRow('chatgpt', 'ai-signin-error')).toBeNull();
  });

  it('signed in: account, the disclosure once, sign-out with an unconfirmed revoke', async () => {
    await mount();
    await fireEvent.click(inRow('chatgpt', 'ai-chatgpt-continue')!);
    await settle();
    expect(row('chatgpt').dataset.state).toBe('connected');
    expect(inRow('chatgpt', 'ai-chatgpt-account')!.textContent).toBe('writer@example.com');
    expect(inRow('chatgpt', 'ai-chatgpt-disclosure')!.textContent).toBe('Eligible usage in this app uses your ChatGPT plan. Manage usage in your ChatGPT settings.');
    cleanup();
    aiStore.close();
    await mount();
    expect(inRow('chatgpt', 'ai-chatgpt-disclosure')).toBeNull();
    ai.signedOut = false;
    await fireEvent.click(inRow('chatgpt', 'ai-signout')!);
    await settle();
    expect(row('chatgpt').dataset.state).toBe('off');
    expect(inRow('chatgpt', 'ai-signout-note')).not.toBeNull();
  });

  it('plan usage off → enable signs in again', async () => {
    ai.set('chatgpt', { connected: true, plan_usage: false, account: 'me@example.com' });
    await mount();
    expect(row('chatgpt').dataset.state).toBe('plan-off');
    expect(row('chatgpt').textContent).toContain("ChatGPT plan usage isn't enabled");
    await fireEvent.click(inRow('chatgpt', 'ai-chatgpt-enable')!);
    await settle();
    expect(ai.of('ai_signin')).toHaveLength(1);
    expect(row('chatgpt').dataset.state).toBe('connected');
  });

  it.each(['denied', 'timeout', 'not_eligible'] as const)('a failed sign-in (%s) says why', async (failure) => {
    ai.signin = () => ({ kind: 'failed', failure, detail: null });
    await mount();
    await fireEvent.click(inRow('chatgpt', 'ai-chatgpt-continue')!);
    await settle();
    const error = inRow('chatgpt', 'ai-signin-error')!;
    expect(error.dataset.failure).toBe(failure);
    expect(error.textContent).toBe(en[`ai.failure.${failure}`]);
  });

  it('not available yet: the word, no button', async () => {
    ai.set('chatgpt', { available: false });
    await mount();
    expect(row('chatgpt').dataset.state).toBe('unavailable');
    expect(inRow('chatgpt', 'ai-provider-state')!.textContent).toBe('Not available yet');
    expect(inRow('chatgpt', 'ai-chatgpt-continue')).toBeNull();
  });

  it('OpenRouter sign-in → Key saved', async () => {
    await mount();
    await fireEvent.click(inRow('openrouter', 'ai-openrouter-signin')!);
    await settle();
    expect(ai.of('ai_signin')[0]).toMatchObject({ provider: 'openrouter' });
    expect(inRow('openrouter', 'ai-provider-state')!.textContent).toBe('Key saved');
  });
});

describe('Settings › AI: Ollama', () => {
  it('the address commits on Enter and on blur, once; a bad one shows the error', async () => {
    await mount();
    const input = tid('ai-ollama-endpoint') as HTMLInputElement;
    expect(input.value).toBe('http://127.0.0.1:11434');
    input.value = 'http://192.168.1.5:11434';
    await fireEvent.keyDown(input, { key: 'Enter' });
    await fireEvent.blur(input);
    await settle();
    expect(ai.of('ai_settings_set')).toEqual([{ patch: { ollama_endpoint: 'http://192.168.1.5:11434' } }]);
    expect(inRow('ollama', 'ai-provider-state')!.textContent).toBe('Over your network');
    input.focus();
    input.value = 'http://host/path';
    await fireEvent.keyDown(input, { key: 'Enter' });
    await settle();
    expect(tid('ai-ollama-error')).toBeTruthy();
    expect(input.getAttribute('aria-invalid')).toBe('true');
    input.value = 'http://host/pat';
    await fireEvent.input(input);
    expect(screen.queryByTestId('ai-ollama-error')).toBeNull();
    input.value = 'http://host/path';
    await fireEvent.keyDown(input, { key: 'Enter' });
    await settle();
    expect(tid('ai-ollama-error')).toBeTruthy();
    input.blur();
    await fireEvent.blur(input);
    await settle();
    expect(screen.queryByTestId('ai-ollama-error')).toBeNull();
    expect(input.value).toBe('http://192.168.1.5:11434');
    expect(input.getAttribute('aria-invalid')).toBe('false');
    const calls = ai.of('ai_settings_set').length;
    input.focus();
    input.value = '';
    input.blur();
    await fireEvent.blur(input);
    await settle();
    expect(input.value).toBe('http://192.168.1.5:11434');
    expect(screen.queryByTestId('ai-ollama-error')).toBeNull();
    expect(ai.of('ai_settings_set')).toHaveLength(calls);
  });
});

describe('Settings › AI: model and test', () => {
  it('the picker loads lists when reached, grouped; choosing saves it and shows the context', async () => {
    ai.set('anthropic', { connected: true });
    await mount();
    expect(ai.of('ai_models')).toEqual([]);
    const select = tid('ai-model-select');
    await fireEvent.focusIn(select);
    await settle();
    expect(ai.of('ai_models').map((a) => a.provider)).toEqual(['anthropic', 'ollama']);
    await fireEvent.click(select);
    await settle();
    const options = screen.getAllByTestId('ai-model-select-option');
    expect(options.map((o) => o.dataset.value)).toEqual(['', 'anthropic:claude-sonnet', 'anthropic:claude-haiku', 'ollama:llama3.2']);
    await fireEvent.click(options[1]);
    await settle();
    expect(ai.of('ai_settings_set')).toEqual([{ patch: { model: { provider: 'anthropic', model: 'claude-sonnet' } } }]);
    expect(tid('ai-model-context').textContent).toBe('Context: 200,000 tokens');
    await fireEvent.click(tid('ai-model-refresh'));
    await settle();
    expect(ai.of('ai_models').slice(2)).toEqual([
      { provider: 'anthropic', refresh: true },
      { provider: 'ollama', refresh: true },
    ]);
  });

  it('a failed list → the note', async () => {
    ai.models.ollama = { provider: 'ollama', models: [{ id: 'llama3.2', label: 'Llama 3.2', context: 8192, source: 'catalogue' }], failure: 'network' };
    await mount();
    await fireEvent.focusIn(tid('ai-model-select'));
    await settle();
    expect(tid('ai-model-note').textContent!.trim()).toBe("Ollama (on this computer)'s list couldn't be loaded (The provider couldn't be reached. Check your connection.), so these are the models Kalem knows.");
  });

  it('custom ids: add for the chosen provider, remove', async () => {
    ai.model = { provider: 'ollama', model: 'llama3.2' };
    await mount();
    const input = tid('ai-model-custom') as HTMLInputElement;
    input.value = 'qwen3:8b';
    await fireEvent.input(input);
    await fireEvent.click(tid('ai-model-custom-add'));
    await settle();
    expect(ai.of('ai_settings_set')).toEqual([{ patch: { add_custom: { provider: 'ollama', id: 'qwen3:8b', context: null } } }]);
    const r = tid('ai-model-custom-row');
    expect(r.dataset.id).toBe('qwen3:8b');
    await fireEvent.click(within(r).getByTestId('ai-model-custom-remove'));
    await settle();
    expect(ai.of('ai_settings_set')[1]).toEqual({ patch: { remove_custom: { provider: 'ollama', model: 'qwen3:8b' } } });
    expect(screen.queryByTestId('ai-model-custom-row')).toBeNull();
  });

  it('Test connection: ok, and every failure in words', async () => {
    ai.model = { provider: 'ollama', model: 'llama3.2' };
    await mount();
    await fireEvent.click(tid('ai-test'));
    await settle();
    expect(tid('ai-test-result').dataset.state).toBe('ok');
    expect(tid('ai-test-result').textContent).toBe('Answered in 0.8 s');
    for (const failure of AI_FAILURES) {
      ai.test = { kind: 'failed', failure, detail: null };
      await fireEvent.click(tid('ai-test'));
      await settle();
      const result = tid('ai-test-result');
      expect(result.dataset.state).toBe('failed');
      expect(result.dataset.failure).toBe(failure);
      expect(result.textContent).toBe(en[`ai.failure.${failure}`]);
    }
  });
});

describe('Settings › AI: story memory and permissions', () => {
  it('status line with its numbers', async () => {
    openProject();
    await mount();
    const s = tid('ai-memory-status');
    expect(s.textContent!.replace(/\s+/g, ' ').trim()).toBe('12 of 14 scenes remembered · 2 need rebuilding');
    expect([s.dataset.scenes, s.dataset.built, s.dataset.stale, s.dataset.missing]).toEqual(['14', '12', '2', '0']);
  });

  it('§14 #39: scenes edited a little since are said apart from those that need rebuilding', async () => {
    openProject();
    ai.memory = { ...ai.memory, built: 12, changed: 3, stale: 2 };
    await mount();
    expect(tid('ai-memory-status').textContent!.replace(/\s+/g, ' ').trim()).toBe('12 of 14 scenes remembered · 3 edited a little · 2 need rebuilding');
  });

  it('no project: the note, no build', async () => {
    await mount();
    expect(tid('ai-memory-noproject')).toBeTruthy();
    expect(screen.queryByTestId('ai-memory-build')).toBeNull();
  });

  it('Build is disabled without a model; keep-fresh names the provider', async () => {
    openProject();
    await mount();
    expect((tid('ai-memory-build') as HTMLButtonElement).disabled).toBe(true);
    cleanup();
    aiStore.reset();
    ai.model = { provider: 'anthropic', model: 'claude-sonnet' };
    await mount();
    expect((tid('ai-memory-build') as HTMLButtonElement).disabled).toBe(false);
    const box = tid('ai-memory-keep-fresh') as HTMLInputElement;
    expect(document.getElementById(box.getAttribute('aria-describedby')!)!.textContent).toBe('A minute after you stop typing, changed scenes are sent to Anthropic.');
    await fireEvent.click(box);
    await settle();
    expect(ai.of('ai_settings_set')).toEqual([{ patch: { keep_fresh: true } }]);
  });

  it('Forget asks through the confirm sheet, then clears', async () => {
    openProject();
    await mount();
    await fireEvent.click(tid('ai-memory-clear'));
    expect(ui.confirm?.title).toBe("Forget this project's story memory?");
    expect(ai.of('ai_memory_clear')).toEqual([]);
    await ui.confirm!.run();
    await settle();
    expect(ai.of('ai_memory_clear')).toHaveLength(1);
    expect(tid('ai-memory-status').dataset.built).toBe('0');
  });

  it('granted providers are listed and can be revoked', async () => {
    openProject();
    ai.granted = ['anthropic', 'openrouter'];
    await mount();
    expect(screen.getAllByTestId('ai-consent-row').map((r) => r.dataset.provider)).toEqual(['anthropic', 'openrouter']);
    await fireEvent.click(screen.getAllByTestId('ai-consent-revoke')[0]);
    await settle();
    expect(ai.of('ai_consent_revoke')).toEqual([{ provider: 'anthropic' }]);
    expect(screen.getAllByTestId('ai-consent-row').map((r) => r.dataset.provider)).toEqual(['openrouter']);
  });
});

describe('Settings › AI: kalem-mcp', () => {
  it('the client radios switch the exact snippet; copy writes it and toasts', async () => {
    await mount();
    const snippet = tid('ai-mcp-snippet');
    expect(snippet.textContent).toBe(ai.mcp.claude_desktop);
    const radio = (v: string) => screen.getAllByTestId('ai-mcp-client').find((r) => (r as HTMLInputElement).value === v)!;
    expect(screen.getAllByTestId('ai-mcp-client').map((r) => (r as HTMLInputElement).value)).toEqual(['claude-desktop', 'claude-code', 'codex']);
    await fireEvent.click(radio('claude-code'));
    expect(tid('ai-mcp-snippet').textContent).toBe(ai.mcp.claude_code);
    await fireEvent.click(radio('codex'));
    expect(tid('ai-mcp-snippet').textContent).toBe(ai.mcp.codex);
    await fireEvent.click(tid('ai-mcp-copy'));
    await settle();
    expect(navigator.clipboard.writeText).toHaveBeenCalledWith(ai.mcp.codex);
    expect(ui.toasts.map((t) => t.text)).toEqual(['Copied to the clipboard']);
    expect(screen.queryByTestId('ai-mcp-missing')).toBeNull();
  });

  it('a missing kalem-mcp.exe says so', async () => {
    ai.mcp.exists = false;
    await mount();
    expect(tid('ai-mcp-missing')).toBeTruthy();
  });
});

describe('Settings › AI: the sign-in holds no secret in the page', () => {
  it('nothing secret-like in the rendered section after a sign-in', async () => {
    const gate = deferred();
    ai.signin = async (p) => {
      await gate.promise;
      return { kind: 'ok', status: status(p, { connected: true, account: 'me@example.com', plan_usage: true }) };
    };
    await mount();
    await fireEvent.click(inRow('chatgpt', 'ai-chatgpt-continue')!);
    gate.resolve();
    await settle();
    expect(tid('ai-settings').innerHTML).not.toMatch(/(access|refresh|id)_token|token=|bearer|code_verifier/i);
  });
});
