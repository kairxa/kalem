import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { flushSync } from 'svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import { compileChecks, noteTag, resolveListeners } from '../editor/extensions';
import { formatItems, formatMenuItems } from '../editor/formatItems';
import { TestBackend } from '../test/mock-adapter';
import { project } from '../stores/project.svelte';
import { ui } from '../stores/ui.svelte';
import { setLocale } from '../i18n';
import { ASK_KEY, registerTasks, taskItems, unreviewed } from './items';
import { whileModel } from './model.svelte';
import { aiStore } from './store.svelte';
import { panelRef } from './tile.svelte';
import { FakeAi, deferred } from './test/fake-ai';

const IDS = ['ai-edit', 'ai-feedback', 'ai-continuity', 'ai-synopsis', 'ai-codex', 'ai-ask', 'ai-unmark'];
const ids = () => formatItems().filter((i) => i.group === 'extension').map((i) => i.id);

let backend: TestBackend;
let ai: FakeAi;

beforeEach(async () => {
  backend = new TestBackend();
  ai = new FakeAi().install((cmd, a) => backend.handle(cmd, a));
  ui.reset();
});

afterEach(() => {
  aiStore.reset();
  project.info = null;
  clearMocks();
  setLocale('en');
});

describe('the task items', () => {
  it('in the extension group, after review, in the menus with their own words', () => {
    const off = registerTasks();
    expect(ids()).toEqual(IDS);
    const menu = formatMenuItems(() => null);
    expect(menu.slice(-7).map((i) => i.label)).toEqual(['Suggest edits', 'Feedback', 'Check continuity', 'Synopsis…', 'Codex suggestions…', 'Ask your manuscript', 'Remove AI notes']);
    expect(menu.find((i) => i.id === 'ai-ask')).toMatchObject({ keys: 'Ctrl Shift A', ariaKeys: ASK_KEY.aria });
    expect(menu.find((i) => i.id === 'ai-edit')!.separator).toBe(true);
    setLocale('id');
    expect(formatMenuItems(() => null).slice(-7).map((i) => i.label)).toEqual(['Sarankan suntingan', 'Masukan', 'Periksa kesinambungan', 'Sinopsis…', 'Saran Kodeks…', 'Tanya naskahmu', 'Hapus catatan AI']);
    off();
    expect(ids()).toEqual([]);
  });

  it('the bubble gets Suggest edits and Feedback (icons), the rest are menu items', () => {
    expect(taskItems().filter((i) => i.bubble).map((i) => i.id)).toEqual(['ai-edit', 'ai-feedback']);
    expect(taskItems().every((i) => i.group === 'extension' && i.text && !i.label)).toBe(true);
  });

  it('the `@ai` tag, the resolve listener and the Compile check come and go with them', () => {
    const before = { listeners: resolveListeners.size, checks: compileChecks.size };
    const off = registerTasks();
    expect(noteTag('@ai: the tide')?.def?.label()).toBe('AI note');
    expect(resolveListeners.size).toBe(before.listeners + 1);
    expect(compileChecks.size).toBe(before.checks + 1);
    expect(document.head.querySelector('style[data-kalem-ai="notes"]')).toBeTruthy();
    off();
    expect(noteTag('@ai: the tide')?.def).toBeUndefined();
    expect(resolveListeners.size).toBe(before.listeners);
    expect(compileChecks.size).toBe(before.checks);
    expect(document.head.querySelector('style[data-kalem-ai="notes"]')).toBeNull();
  });

  it('only while a model is chosen: choosing adds them, clearing removes them (no reload)', () => {
    aiStore.overview = ai.overview();
    const stop = whileModel(registerTasks);
    flushSync();
    expect(ids()).toEqual([]);
    aiStore.overview = { ...ai.overview(), model: { provider: 'ollama', model: 'llama3.2' } };
    flushSync();
    expect(ids()).toEqual(IDS);
    aiStore.overview = { ...ai.overview(), model: null };
    flushSync();
    expect(ids()).toEqual([]);
    stop();
  });

  it('start-up: one ai_overview, and nothing registered before it answers', async () => {
    ai.model = { provider: 'ollama', model: 'llama3.2' };
    const gate = deferred();
    const handle = ai.handle.bind(ai);
    ai.handle = async (cmd, a) => {
      if (cmd === 'ai_overview') await gate.promise;
      return handle(cmd, a);
    };
    const { start } = await import('./start');
    start();
    await new Promise((r) => setTimeout(r, 10));
    expect(ids()).toEqual([]);
    gate.resolve();
    await new Promise((r) => setTimeout(r, 10));
    flushSync();
    expect(ids()).toEqual(IDS);
    expect(ai.of('ai_overview')).toHaveLength(1);
    aiStore.overview = { ...aiStore.overview!, model: null };
    flushSync();
    expect(ids()).toEqual([]);
  });

  it('Ctrl+Shift+A does not open Ask or steal focus while a Horizon picker menuitem is focused', async () => {
    await project.open('/home/me/lantern');
    const off = registerTasks();
    const menu = document.createElement('div');
    menu.setAttribute('role', 'menu');
    menu.dataset.testid = 'timeline-pin-picker';
    const item = document.createElement('button');
    item.type = 'button';
    item.setAttribute('role', 'menuitem');
    item.textContent = 'Platform at Dusk';
    menu.append(item);
    document.body.append(menu);
    item.focus();
    try {
      const ev = new KeyboardEvent('keydown', { key: 'a', code: 'KeyA', ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true });
      item.dispatchEvent(ev);
      await new Promise((r) => setTimeout(r, 20));
      expect(ev.defaultPrevented).toBe(false);
      expect(panelRef.tasks?.open ?? false).toBe(false);
      expect(document.activeElement).toBe(item);
    } finally {
      off();
      menu.remove();
    }
  });
});

describe('the Compile check', () => {
  it('counts the AI suggestions (an `@ai` comment right after a suggestion) in the scope', async () => {
    await project.open('/home/me/lantern');
    backend.bodies.set('s1', 'a {~~old~>new~~}{>>@ai: why<<} b {++x++}{>>@ai: more<<}');
    backend.bodies.set('s2', 'c {++y++}{>>mine<<} {==q==}{>>@ai: a note<<}');
    expect(await unreviewed({ kind: 'manuscript' })).toEqual(['2 AI suggestions not reviewed. They compile as Suggestions says.']);
    const q = backend.callsOf('search').at(-1)!.query as { text: string; regex: boolean; scope: unknown };
    expect(q).toMatchObject({ regex: true, scope: { kind: 'manuscript' } });
    await unreviewed({ kind: 'folder', id: 'ch2' });
    expect((backend.callsOf('search').at(-1)!.query as { scope: unknown }).scope).toEqual({ kind: 'folders', ids: ['ch2'] });
    backend.bodies.set('s1', 'plain');
    expect(await unreviewed({ kind: 'manuscript' })).toEqual([]);
  });
});
