import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import { setLocale } from '../../i18n';
import { ui } from '../../stores/ui.svelte';
import { aiStore } from '../store.svelte';
import { FakeAi, deferred } from '../test/fake-ai';
import { closeProject, openProject } from '../test/project';
import AiSettings from './AiSettings.svelte';

let ai: FakeAi;

const settle = async () => {
  for (let i = 0; i < 12; i++) await Promise.resolve();
  await tick();
};
const tid = (id: string) => screen.getByTestId(id);
const q = (id: string) => screen.queryByTestId(id);
const sheet = () => tid('ai-memory-sheet');

async function openSheet() {
  render(AiSettings);
  await settle();
  const build = tid('ai-memory-build');
  build.focus();
  await fireEvent.click(build);
  await settle();
  return build;
}

async function key(k: string, target: Element = document.activeElement ?? document.body) {
  const ev = new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true });
  target.dispatchEvent(ev);
  await settle();
  return ev;
}

beforeEach(() => {
  setLocale('en');
  ai = new FakeAi().install();
  openProject('p1', 'Lanterns');
});

afterEach(() => {
  cleanup();
  aiStore.reset();
  closeProject();
  ui.toasts = [];
  clearMocks();
  vi.restoreAllMocks();
});

describe('memory sheet: the estimate', () => {
  it('a modal dialog in <body>, estimating changed scenes first; nothing is sent', async () => {
    ai.model = { provider: 'ollama', model: 'llama3.2' };
    await openSheet();
    const s = sheet();
    expect(s.parentElement!.parentElement).toBe(document.body);
    expect(s.getAttribute('role')).toBe('dialog');
    expect(s.getAttribute('aria-modal')).toBe('true');
    expect(s.dataset.phase).toBe('estimate');
    expect(ai.of('ai_memory_estimate')).toEqual([{ model: ai.model, scope: 'stale' }]);
    expect(ai.of('ai_memory_build')).toEqual([]);
    expect(tid('ai-memory-estimate-scenes').textContent!.replace(/\s+/g, ' ').trim()).toBe('2 scenes to read · 12 already remembered');
    const tokens = tid('ai-memory-estimate-tokens');
    expect(tokens.textContent!.trim()).toBe('about 38,000 tokens in, 600 out');
    expect([tokens.dataset.in, tokens.dataset.out]).toEqual(['37812', '600']);
    expect(tid('ai-memory-estimate-cost').dataset.kind).toBe('local');
    expect(tid('ai-memory-estimate-cost').textContent).toBe('Free, runs on this computer');
    expect(tid('ai-memory-fits').dataset.fits).toBe('true');
    expect(tid('ai-memory-fits').textContent!.trim()).toBe('The whole book fits in this model (52,000 of 200,000 tokens)');
    expect(screen.getAllByTestId('ai-memory-send').map((e) => e.dataset.send)).toEqual(['scene_titles', 'scene_text', 'codex_entries']);
    expect(document.activeElement).toBe(tid('ai-memory-start'));
  });

  it('every scene, Indonesian numbers, cost kinds, too big', async () => {
    setLocale('id');
    ai.model = { provider: 'anthropic', model: 'claude-sonnet' };
    ai.set('anthropic', { connected: true });
    ai.estimate = { fits: false, book_tokens: 260_000 };
    await openSheet();
    const all = screen.getAllByTestId('ai-memory-scope').find((r) => (r as HTMLInputElement).value === 'all')!;
    await fireEvent.click(all);
    await settle();
    expect(ai.of('ai_memory_estimate').at(-1)).toEqual({ model: ai.model, scope: 'all' });
    expect(tid('ai-memory-estimate-tokens').textContent!.trim()).toBe('sekitar 38.000 token masuk, 4.200 keluar');
    expect(tid('ai-memory-estimate-cost').dataset.kind).toBe('usd');
    expect(tid('ai-memory-estimate-cost').textContent).toBe('sekitar $0,12');
    expect(tid('ai-memory-fits').dataset.fits).toBe('false');
    cleanup();
    aiStore.reset();
    ai.model = { provider: 'chatgpt', model: 'gpt-5' };
    ai.set('chatgpt', { connected: true, plan_usage: true });
    await openSheet();
    expect(tid('ai-memory-estimate-cost').dataset.kind).toBe('plan');
    cleanup();
    aiStore.reset();
    ai.model = { provider: 'gemini', model: 'gemini-x' };
    ai.estimate = { cost_usd: null };
    await openSheet();
    expect(q('ai-memory-estimate-cost')).toBeNull();
  });

  it('nothing built yet: every scene by default', async () => {
    ai.model = { provider: 'ollama', model: 'llama3.2' };
    ai.memory = { scenes: 3, built: 0, changed: 0, stale: 0, missing: 3, model: null, built_at: null };
    await openSheet();
    expect(ai.of('ai_memory_estimate')).toEqual([{ model: ai.model, scope: 'all' }]);
  });

  it('Esc closes it (not Settings) and focus goes back to Build', async () => {
    ai.model = { provider: 'ollama', model: 'llama3.2' };
    const build = await openSheet();
    const outer = vi.fn();
    window.addEventListener('keydown', outer);
    await key('Escape');
    window.removeEventListener('keydown', outer);
    expect(outer).not.toHaveBeenCalled();
    expect(q('ai-memory-sheet')).toBeNull();
    expect(document.activeElement).toBe(build);
  });

  it('Tab stays inside', async () => {
    ai.model = { provider: 'ollama', model: 'llama3.2' };
    await openSheet();
    [...sheet().querySelectorAll<HTMLElement>('button:not(:disabled), input:not(:disabled), select')].at(-1)!.focus();
    const ev = await key('Tab');
    expect(ev.defaultPrevented).toBe(true);
    expect(sheet().contains(document.activeElement)).toBe(true);
  });
});

describe('memory sheet: consent', () => {
  beforeEach(() => {
    ai.model = { provider: 'anthropic', model: 'claude-sonnet' };
    ai.set('anthropic', { connected: true });
  });

  it('a cloud provider without permission asks first; Not now sends nothing and returns to Build', async () => {
    await openSheet();
    await fireEvent.click(tid('ai-memory-start'));
    await settle();
    const c = tid('ai-consent');
    expect(c.getAttribute('aria-modal')).toBe('true');
    expect(tid('ai-consent-title').textContent).toBe('Send text from “Lanterns” to Anthropic?');
    expect(screen.getAllByTestId('ai-consent-send').map((e) => e.dataset.send)).toEqual(['scene_titles', 'scene_text', 'codex_entries']);
    expect(c.textContent).toContain("Nothing is sent to Kalem. Anthropic's own terms apply.");
    expect(tid('ai-consent-allow').textContent).toBe('Allow for this project');
    expect(tid('ai-consent-cancel').textContent).toBe('Not now');
    await fireEvent.click(tid('ai-consent-cancel'));
    await settle();
    expect(q('ai-consent')).toBeNull();
    expect(ai.of('ai_consent_grant')).toEqual([]);
    expect(ai.of('ai_memory_build')).toEqual([]);
    expect(document.activeElement).toBe(tid('ai-memory-start'));
    await fireEvent.click(tid('ai-memory-start'));
    await settle();
    await key('Escape', tid('ai-consent'));
    expect(q('ai-consent')).toBeNull();
    expect(q('ai-memory-sheet')).not.toBeNull();
    expect(document.activeElement).toBe(tid('ai-memory-start'));
  });

  it('Allow grants, then builds; the next build asks no more', async () => {
    await openSheet();
    await fireEvent.click(tid('ai-memory-start'));
    await settle();
    await fireEvent.click(tid('ai-consent-allow'));
    await settle();
    await vi.waitFor(() => expect(tid('ai-memory-sheet').dataset.phase).toBe('result'));
    expect(ai.calls.filter((c) => c.cmd === 'ai_consent_grant' || c.cmd === 'ai_memory_build').map((c) => c.cmd)).toEqual(['ai_consent_grant', 'ai_memory_build']);
    expect(ai.of('ai_memory_build')[0]).toMatchObject({ model: ai.model, scope: 'stale' });
    await fireEvent.click(tid('ai-memory-close'));
    await settle();
    await fireEvent.click(tid('ai-memory-build'));
    await settle();
    await fireEvent.click(screen.getAllByTestId('ai-memory-scope').find((r) => (r as HTMLInputElement).value === 'all')!);
    await settle();
    await fireEvent.click(tid('ai-memory-start'));
    await settle();
    expect(q('ai-consent')).toBeNull();
    await vi.waitFor(() => expect(ai.of('ai_memory_build')).toHaveLength(2));
  });
});

describe('memory sheet: running and the result', () => {
  beforeEach(() => {
    ai.model = { provider: 'ollama', model: 'llama3.2' };
  });

  it('progress 0 → 1 → 2 with its label, then done; Build is off meanwhile', async () => {
    const gates = [deferred(), deferred()];
    let n = 0;
    ai.gate = () => gates[n++].promise;
    await openSheet();
    await fireEvent.click(tid('ai-memory-start'));
    await settle();
    expect(sheet().dataset.phase).toBe('running');
    const bar = tid('ai-memory-progress');
    await vi.waitFor(() => expect(bar.getAttribute('aria-valuenow')).toBe('0'));
    expect(bar.getAttribute('aria-valuemax')).toBe('2');
    expect(tid('ai-memory-progress-label').textContent).toBe('Scene 1 of 2');
    expect(document.activeElement).toBe(tid('ai-memory-stop'));
    expect((tid('ai-memory-build') as HTMLButtonElement).disabled).toBe(true);
    gates[0].resolve();
    await vi.waitFor(() => expect(bar.getAttribute('aria-valuenow')).toBe('1'));
    expect(tid('ai-memory-progress-label').textContent).toBe('Scene 2 of 2');
    expect(bar.querySelector('i')!.style.transform).toBe('scaleX(0.5)');
    gates[1].resolve();
    await vi.waitFor(() => expect(sheet().dataset.phase).toBe('result'));
    expect(tid('ai-memory-result').dataset.state).toBe('done');
    expect(tid('ai-memory-result').textContent).toContain('Remembered 2 scenes');
    expect(tid('ai-memory-result-status').textContent!.trim()).toBe('14 of 14 scenes remembered');
    expect(document.activeElement).toBe(tid('ai-memory-close'));
    expect(tid('ai-memory-status').dataset.stale).toBe('0');
  });

  it('Stop cancels the job → cancelled', async () => {
    const gate = deferred();
    ai.gate = () => gate.promise;
    await openSheet();
    await fireEvent.click(tid('ai-memory-start'));
    await settle();
    await fireEvent.click(tid('ai-memory-stop'));
    await settle();
    expect(ai.of('ai_memory_cancel')).toEqual([{ job: ai.of('ai_memory_build')[0].job }]);
    gate.resolve();
    await vi.waitFor(() => expect(sheet().dataset.phase).toBe('result'));
    expect(tid('ai-memory-result').dataset.state).toBe('cancelled');
  });

  it('a failing scene → partial with its row', async () => {
    ai.scenes = [
      { id: 'a', failure: null },
      { id: 'b', failure: 'bad_response' },
    ];
    await openSheet();
    await fireEvent.click(tid('ai-memory-start'));
    await vi.waitFor(() => expect(sheet().dataset.phase).toBe('result'));
    expect(tid('ai-memory-result').dataset.state).toBe('partial');
    const failed = tid('ai-memory-failed');
    expect([failed.dataset.id, failed.dataset.failure]).toEqual(['b', 'bad_response']);
    expect(failed.textContent).toContain("The provider's answer couldn't be read.");
  });

  it('usage limit → stopped with its words', async () => {
    ai.scenes = [
      { id: 'a', failure: null },
      { id: 'b', failure: 'usage_limit' },
      { id: 'c', failure: null },
    ];
    await openSheet();
    await fireEvent.click(tid('ai-memory-start'));
    await vi.waitFor(() => expect(sheet().dataset.phase).toBe('result'));
    expect(tid('ai-memory-result').dataset.state).toBe('stopped');
    expect(tid('ai-memory-result').textContent).toContain("You've reached a usage limit");
  });

  it('every scene remembered: Build is off', async () => {
    ai.memory = { scenes: 4, built: 4, changed: 0, stale: 0, missing: 0, model: null, built_at: null };
    await openSheet();
    expect((tid('ai-memory-start') as HTMLButtonElement).disabled).toBe(true);
    expect(sheet().textContent).toContain('Every scene is remembered already.');
  });
});
