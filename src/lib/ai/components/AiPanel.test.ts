import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import { TestBackend } from '../../test/mock-adapter';
import { binder } from '../../stores/binder.svelte';
import { editorSession } from '../../stores/editorSession.svelte';
import { project } from '../../stores/project.svelte';
import { ui } from '../../stores/ui.svelte';
import { setLocale } from '../../i18n';
import { failureText } from '../format';
import type { AiTaskAnswer } from '../ipc';
import { aiStore } from '../store.svelte';
import { aiTasks } from '../tasks.svelte';
import { FakeAi } from '../test/fake-ai';
import AiPanel from './AiPanel.svelte';

let backend: TestBackend;
let ai: FakeAi;

beforeEach(async () => {
  backend = new TestBackend();
  ai = new FakeAi().install((cmd, a) => backend.handle(cmd, a));
  ui.reset();
  await project.open('/home/me/lantern');
  ai.model = { provider: 'ollama', model: 'llama3.2' };
  aiStore.overview = ai.overview();
  await binder.select('s1');
});

afterEach(() => {
  cleanup();
  aiTasks.resetAll();
  aiStore.reset();
  editorSession.reset();
  binder.reset();
  project.info = null;
  ui.reset();
  clearMocks();
  setLocale('en');
  vi.restoreAllMocks();
});

const panel = () => screen.getByTestId('ai-panel');

async function openPanel(task: Parameters<typeof aiTasks.start>[0]) {
  render(AiPanel);
  await aiTasks.start(task, null);
  await waitFor(() => expect(panel().dataset.phase).toBe('estimate'));
}

describe('the panel', () => {
  it('a labelled region (no dialog, no modal); the estimate’s rows, tokens, cost and fit', async () => {
    ai.taskEstimate = { sends: ['scene_titles', 'scene_text', 'codex_entries', 'lore_entries'], entries: 18, lore: 1, words: 2140 };
    await openPanel('continuity');
    expect(panel().getAttribute('role')).toBe('region');
    expect(panel().getAttribute('aria-modal')).toBeNull();
    const label = document.getElementById(panel().getAttribute('aria-labelledby')!);
    expect(label?.textContent).toBe('Check continuity');
    await waitFor(() => expect(screen.getAllByTestId('ai-send-row')).toHaveLength(4));
    expect(screen.getAllByTestId('ai-send-row').map((r) => r.textContent)).toEqual(['Scene titles', 'This scene, 2,140 words', 'Codex: 18 entries', 'Lore: 1 entry']);
    expect(screen.getByTestId('ai-send-comments').textContent).toBe('Comments left out');
    expect(screen.getByTestId('ai-send-tokens').dataset).toMatchObject({ in: '2840', out: '700' });
    expect(screen.getByTestId('ai-send-tokens').textContent).toContain('about 2,800 tokens in');
    expect(screen.getByTestId('ai-send-cost').dataset.kind).toBe('local');
    expect(screen.getByTestId('ai-send-fits').dataset.fits).toBe('true');
    expect(screen.getByTestId('ai-send-model').textContent).toContain('llama3.2');
    expect(screen.getByTestId<HTMLButtonElement>('ai-panel-go').disabled).toBe(false);
  });

  it('Indonesian: rows and numbers in Indonesian', async () => {
    setLocale('id');
    ai.taskEstimate = { words: 2140 };
    await openPanel('feedback');
    await waitFor(() => expect(screen.getAllByTestId('ai-send-row')).toHaveLength(2));
    expect(screen.getAllByTestId('ai-send-row')[1].textContent).toBe('Adegan ini, 2.140 kata');
    expect(screen.getByTestId('ai-send-comments').textContent).toBe('Tanpa komentar');
  });

  it('a request that does not fit: Send disabled, described by the reason', async () => {
    ai.taskEstimate = { fits: false, reason: 'too_long' };
    await openPanel('edit');
    await waitFor(() => expect(screen.getByTestId('ai-send-fits').dataset.fits).toBe('false'));
    const go = screen.getByTestId<HTMLButtonElement>('ai-panel-go');
    expect(go.disabled).toBe(true);
    expect(document.getElementById(go.getAttribute('aria-describedby')!)?.textContent?.trim()).toBe(screen.getByTestId('ai-send-fits').textContent?.trim());
  });

  it('Esc closes it and gives the editor the focus', async () => {
    const focus = vi.spyOn(editorSession, 'focus');
    await openPanel('feedback');
    await waitFor(() => expect(document.activeElement).toBe(screen.getByTestId('ai-panel-prompt')));
    await fireEvent.keyDown(screen.getByTestId('ai-panel-prompt'), { key: 'Escape' });
    expect(screen.queryByTestId('ai-panel')).toBeNull();
    expect(focus).toHaveBeenCalled();
  });

  it('the result is announced once (aria-live polite)', async () => {
    ai.taskAnswer = () => ({
      state: 'done',
      result: { kind: 'notes', docs: [{ doc: 's1', base_hash: 'x', items: [{ kind: 'note', anchor: 'ferry', text: 'n', at: null }] }] },
    });
    await openPanel('feedback');
    await aiTasks.go();
    const live = screen.getByTestId('ai-announce');
    expect(live.getAttribute('aria-live')).toBe('polite');
    await waitFor(() => expect(live.textContent).toBe('1 note added.'));
    expect(screen.getByTestId('ai-result').dataset.state).toBe('done');
    expect(screen.getAllByTestId('ai-result-item').map((r) => r.dataset.outcome)).toEqual(['placed']);
  });

  it('an answer renders as text: markup in a reply stays text; its cites are buttons', async () => {
    const answer: Partial<AiTaskAnswer> = {
      state: 'done',
      result: {
        kind: 'answer',
        text: 'At dawn [1] <img src=x onerror="window.__pwned=1"> and later [2].',
        cites: [
          { doc: 's1', start: 4, end: 9, quote: 'ferry', found: true },
          { doc: 's2', start: 0, end: 0, quote: 'paraphrase', found: false },
        ],
      },
    };
    ai.taskAnswer = () => answer;
    await openPanel('ask');
    aiTasks.setPrompt('When?');
    await aiTasks.go();
    const box = await screen.findByTestId('ai-ask-answer');
    expect(box.querySelector('img')).toBeNull();
    expect(box.textContent).toContain('<img src=x onerror="window.__pwned=1">');
    const cites = screen.getAllByTestId('ai-ask-cite');
    expect(cites.map((c) => [c.dataset.doc, c.dataset.found])).toEqual([
      ['s1', 'true'],
      ['s2', 'false'],
    ]);
    expect(cites[0].tagName).toBe('BUTTON');
  });

  it('a failure: the provider’s words, data-failure, nothing placed, Send again', async () => {
    ai.taskAnswer = () => ({ state: 'failed', failure: 'network', result: null });
    await openPanel('continuity');
    await aiTasks.go();
    const result = await screen.findByTestId('ai-result');
    expect(result.dataset).toMatchObject({ state: 'failed', failure: 'network' });
    expect(screen.getByTestId('ai-result-text').textContent).toBe(failureText('network'));
    expect(screen.getByTestId<HTMLButtonElement>('ai-panel-go').disabled).toBe(false);
    expect(ai.of('ai_place')).toHaveLength(0);
  });
});
