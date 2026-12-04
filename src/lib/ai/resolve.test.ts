import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { EditorView } from '@codemirror/view';
import { undo } from '@codemirror/commands';
import '../test/dom';
import { codemirror } from '../editor/codemirror';
import { acceptAll, acceptSuggestion, rejectSuggestion } from '../editor/suggestions';
import { TestBackend } from '../test/mock-adapter';
import { hashBody as hashOf } from '../../dev/mock-backend';
import { editorSession } from '../stores/editorSession.svelte';
import { ui } from '../stores/ui.svelte';
import { listenResolves, RETRY_MS } from './resolve';
import { FakeAi } from './test/fake-ai';

let backend: TestBackend;
let ai: FakeAi;
let view: EditorView;
let host: HTMLElement;
let action: { destroy(): void };
let off: () => void;
let log: string[];

const settle = async () => {
  for (let i = 0; i < 20; i++) await Promise.resolve();
  await vi.advanceTimersByTimeAsync(0);
};

const BODY = 'Mara {~~walked~>ran~~}{>>@ai: livelier<<} home. {++Then++} rain.';

beforeEach(async () => {
  vi.useFakeTimers();
  backend = new TestBackend();
  backend.bodies.set('s1', BODY);
  log = [];
  ai = new FakeAi();
  ai.install((cmd, a) => {
    log.push(cmd);
    return backend.handle(cmd, a);
  });
  const handle = ai.handle.bind(ai);
  ai.handle = (cmd, a) => {
    log.push(cmd);
    return handle(cmd, a);
  };
  await backend.openSeed();
  ui.reset();
  host = document.createElement('div');
  document.body.append(host);
  action = codemirror(host, editorSession) as { destroy(): void };
  view = EditorView.findFromDOM(host.querySelector('.cm-editor') as HTMLElement)!;
  await editorSession.open('s1');
  off = listenResolves();
  log.length = 0;
});

afterEach(() => {
  off();
  editorSession.reset();
  action.destroy();
  host.remove();
  clearMocks();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

const at = (text: string) => view.state.doc.toString().indexOf(text) + 1;

describe('an AI suggestion, accepted or rejected', () => {
  it('accept: the note goes too; the earlier text is saved first, then ai_resolve; nothing more', async () => {
    view.dispatch({ changes: { from: view.state.doc.length, insert: ' Typed.' } });
    acceptSuggestion(view, at('walked'));
    expect(view.state.sliceDoc()).toBe('Mara ran home. {++Then++} rain. Typed.');
    await settle();
    expect(log).toEqual(['doc_write', 'ai_resolve']);
    expect(backend.callsOf('doc_write')[0].body).toBe(`${BODY} Typed.`);
    expect(ai.of('ai_resolve')[0]).toMatchObject({ doc: 's1', body: 'Mara ran home. {++Then++} rain. Typed.', accepted: true, title: 'Accepted AI suggestion' });
    expect(editorSession.docs.s1.dirty).toBe(false);
    expect(editorSession.docs.s1.hash).toBe('h-s1-resolved');
    await vi.advanceTimersByTimeAsync(5000);
    expect(log).toEqual(['doc_write', 'ai_resolve']);
  });

  it('reject: the old text, the note gone, accepted false', async () => {
    rejectSuggestion(view, at('walked'));
    expect(view.state.sliceDoc()).toBe('Mara walked home. {++Then++} rain.');
    await settle();
    expect(ai.of('ai_resolve')[0]).toMatchObject({ body: 'Mara walked home. {++Then++} rain.', accepted: false });
  });

  it('Accept all is one ai_resolve with every hunk resolved', async () => {
    acceptAll(view);
    await settle();
    expect(ai.of('ai_resolve')).toHaveLength(1);
    expect(ai.of('ai_resolve')[0].body).toBe('Mara ran home. Then rain.');
  });

  it('a human suggestion (no `@ai` follower) is the writer’s edit: autosave as usual, no ai_resolve', async () => {
    acceptSuggestion(view, at('Then'));
    await settle();
    expect(log).toEqual([]);
    await vi.advanceTimersByTimeAsync(2500);
    expect(log).toEqual(['doc_write']);
    expect(ai.of('ai_resolve')).toHaveLength(0);
  });
});

describe('review fixes', () => {
  const docWrites = () => backend.callsOf('doc_write').map((c) => c.body as string);

  it('an AI resolve is not an undo step: Ctrl+Z leaves it, and autosave writes nothing', async () => {
    acceptSuggestion(view, at('walked'));
    await settle();
    undo(view);
    expect(view.state.sliceDoc()).toBe('Mara ran home. {++Then++} rain.');
    await vi.advanceTimersByTimeAsync(5000);
    expect(log).toEqual(['doc_write', 'ai_resolve']);
  });

  it('two quick accepts run one after the other', async () => {
    const handle = ai.handle;
    ai.handle = async (cmd, a) => {
      const r = (await handle(cmd, a)) as { change: { hash: string } };
      if (cmd !== 'ai_resolve') return r;
      backend.bodies.set(a.doc as string, a.body as string);
      return { ...r, change: { ...r.change, hash: hashOf(a.body as string) } };
    };
    backend.bodies.set('s2', 'A {~~b~>c~~}{>>@ai: one<<} d {~~e~>f~~}{>>@ai: two<<} g.');
    await editorSession.open('s2');
    log.length = 0;
    acceptSuggestion(view, view.state.doc.toString().indexOf('b~>') + 1);
    acceptSuggestion(view, view.state.doc.toString().indexOf('e~>') + 1);
    await settle();
    await vi.advanceTimersByTimeAsync(0);
    await settle();
    expect(log).toEqual(['doc_write', 'ai_resolve', 'doc_write', 'ai_resolve']);
    expect(ai.of('ai_resolve').map((c) => c.body)).toEqual(['A c d {~~e~>f~~}{>>@ai: two<<} g.', 'A c d f g.']);
    expect(ai.of('ai_resolve')[1].baseHash).toBe(hashOf('A c d {~~e~>f~~}{>>@ai: two<<} g.'));
    expect(editorSession.docs.s2.dirty).toBe(false);
  });

  it('a busy file is retried; then it goes through', async () => {
    ai.fail = { cmd: 'ai_resolve', kind: 'busy', message: 'locked' };
    acceptSuggestion(view, at('walked'));
    await settle();
    await vi.advanceTimersByTimeAsync(RETRY_MS[0]);
    await settle();
    expect(ai.of('ai_resolve')).toHaveLength(2);
    expect(editorSession.docs.s1.hash).toBe('h-s1-resolved');
    expect(ui.toasts).toHaveLength(0);
  });

  it('a resolve that cannot be written is taken back in the buffer (typing kept), never autosaved', async () => {
    const handle = ai.handle;
    ai.handle = (cmd, a) => {
      if (cmd === 'ai_resolve') ai.fail = { cmd, kind: 'conflict', message: 'changed' };
      return handle(cmd, a);
    };
    acceptSuggestion(view, at('walked'));
    view.dispatch({ changes: { from: view.state.doc.length, insert: ' Typed.' } });
    await settle();
    expect(view.state.sliceDoc()).toBe(`${BODY} Typed.`);
    expect(ui.toasts.length).toBeGreaterThan(0);
    await vi.advanceTimersByTimeAsync(5000);
    for (const b of docWrites()) expect(b).not.toContain('Mara ran');
  });
});
