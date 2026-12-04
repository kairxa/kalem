import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { EditorView } from '@codemirror/view';
import { setComposing } from '../test/dom';
import { codemirror } from '../editor/codemirror';
import { imageDocId } from '../editor/extensions/images';
import { revisionRanges } from '../editor/extensions/revision';
import { imeRebuild } from '../editor/ime';
import { editorExtensions } from '../editor/setup';
import { TestBackend } from '../test/mock-adapter';
import { ipc, type Diff } from '../ipc';
import type { Version } from '../ipc/types/Version';
import { binder } from './binder.svelte';
import { codex } from './codex.svelte';
import { editorSession } from './editorSession.svelte';
import { history } from './history.svelte';
import { project } from './project.svelte';
import { research } from './research.svelte';
import { MARKS_MS, revision } from './revision.svelte';
import { settings } from './settings.svelte';
import { ui } from './ui.svelte';

let backend: TestBackend;
let host: HTMLElement;
let action: { destroy(): void };
let view: EditorView;

const settle = async () => {
  for (let i = 0; i < 5; i++) await Promise.resolve();
  await vi.advanceTimersByTimeAsync(0);
};
const marksCalls = () => backend.callsOf('revision_marks');
const type = (text: string) => {
  const end = view.state.doc.length;
  view.dispatch({ changes: { from: end, insert: text }, selection: { anchor: end + text.length }, userEvent: 'input.type' });
};
const marks = () => revisionRanges(view.state).map((m) => [view.state.sliceDoc(m.from, m.to), m.round]);

beforeEach(async () => {
  vi.useFakeTimers();
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  backend = new TestBackend().install();
  backend.rounds = [
    { n: 1, started: '2026-10-01T21:00:00+07:00', baselines: {} },
    { n: 2, started: '2026-10-20T22:15:00+07:00', baselines: {} },
  ];
  backend.marksFor = (_id, body) => (body.startsWith('Lanterns') ? [{ from: 0, to: 8, round: 2 }] : []);
  editorSession.configure((id) => [editorExtensions(), imageDocId.of(id)]);
  host = document.createElement('div');
  document.body.append(host);
  action = codemirror(host) as { destroy(): void };
  view = EditorView.findFromDOM(host.querySelector('.cm-editor') as HTMLElement)!;
  ui.reset();
  settings.revisionMarks = true;
  await project.open('/home/me/lantern');
  await settle();
});

afterEach(() => {
  editorSession.reset();
  revision.reset();
  research.reset();
  codex.reset();
  binder.reset();
  history.reset();
  project.info = null;
  action.destroy();
  host.remove();
  clearMocks();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe('fetching marks (DoD M6b #5)', () => {
  it('loads the status when the project opens', () => {
    expect(revision.current).toBe(2);
    expect(backend.callsOf('revision_status')).toHaveLength(1);
  });

  it('showing a manuscript scene: one call with its body; the answer colours it', async () => {
    await editorSession.open('s2');
    await settle();
    expect(marksCalls()).toEqual([{ id: 's2', body: 'Lanterns on the water.' }]);
    expect(marks()).toEqual([['Lanterns', 2]]);
    const el = view.contentDOM.querySelector<HTMLElement>('.cm-rev')!;
    expect(el.dataset.round).toBe('2');
  });

  it('typing: one call 400 ms (± 50) after the last key, none while typing faster', async () => {
    await editorSession.open('s2');
    await settle();
    const before = marksCalls().length;
    for (let i = 0; i < 5; i++) {
      type('x');
      await vi.advanceTimersByTimeAsync(300);
    }
    expect(marksCalls()).toHaveLength(before);
    await vi.advanceTimersByTimeAsync(MARKS_MS - 300 - 50);
    expect(marksCalls()).toHaveLength(before);
    await vi.advanceTimersByTimeAsync(100);
    await settle();
    expect(marksCalls()).toHaveLength(before + 1);
    expect(marksCalls().at(-1)).toEqual({ id: 's2', body: 'Lanterns on the water.xxxxx' });
  });

  it('typed text is coloured with the current round at once, before any answer', async () => {
    await editorSession.open('s2');
    await settle();
    type(' Slowly.');
    expect(marks()).toEqual([
      ['Lanterns', 2],
      [' Slowly.', 2],
    ]);
  });

  it('none while composing; one after the composition ends (restarted)', async () => {
    await editorSession.open('s1');
    await settle();
    const before = marksCalls().length;
    setComposing(view, true);
    view.dispatch({ changes: { from: 0, insert: 'に' }, userEvent: 'input.type.compose' });
    await vi.advanceTimersByTimeAsync(1000);
    view.dispatch({ changes: { from: 0, to: 1, insert: '日本' }, userEvent: 'input.type.compose' });
    await vi.advanceTimersByTimeAsync(1000);
    expect(marksCalls()).toHaveLength(before);
    setComposing(view, false);
    view.dispatch({ effects: imeRebuild.of(null) });
    await vi.advanceTimersByTimeAsync(MARKS_MS - 50);
    expect(marksCalls()).toHaveLength(before);
    await vi.advanceTimersByTimeAsync(100);
    await settle();
    expect(marksCalls()).toHaveLength(before + 1);
    expect(marksCalls().at(-1)?.body).toBe('日本The ferry was late.');
  });

  it('a slow answer that lands after more typing is dropped, and a new call follows', async () => {
    await editorSession.open('s1');
    await settle();
    backend.marksFor = (_id, body) => [{ from: 0, to: body.length, round: 1 }];
    let release!: () => void;
    backend.marksGate = new Promise((r) => (release = r));
    type('A');
    await vi.advanceTimersByTimeAsync(MARKS_MS);
    await settle();
    const asked = marksCalls().length;
    type('B');
    expect(marks()).toEqual([['AB', 2]]);
    release();
    backend.marksGate = null;
    await settle();
    expect(marks()).toEqual([['AB', 2]]);
    await vi.advanceTimersByTimeAsync(MARKS_MS);
    await settle();
    expect(marksCalls()).toHaveLength(asked + 1);
    expect(marks()).toEqual([['The ferry was late.AB', 1]]);
  });

  it('REVISIONS_CHANGED, start and the toggle coming back on: one call each', async () => {
    await editorSession.open('s2');
    await settle();
    let n = marksCalls().length;
    backend.rounds.push({ n: 3, started: '2026-10-22T08:00:00+07:00', baselines: {} });
    revision.replace(backend.revisionStatus());
    await settle();
    expect(marksCalls()).toHaveLength(++n);
    expect(revision.current).toBe(3);

    await revision.start();
    await settle();
    expect(backend.callsOf('revision_start')).toHaveLength(1);
    expect(revision.current).toBe(4);
    expect(marksCalls()).toHaveLength(++n);
    expect(ui.toasts.at(-1)?.text).toBe('Revision 4 started. New text shows in its colour.');
    type('y');
    expect(marks().at(-1)).toEqual(['y', 4]);

    revision.setShow(false);
    expect(view.contentDOM.querySelector('.cm-rev')).toBeNull();
    expect(revisionRanges(view.state)).toEqual([]);
    type('zz');
    await vi.advanceTimersByTimeAsync(2000);
    await settle();
    expect(marksCalls()).toHaveLength(n);
    revision.setShow(true);
    await settle();
    expect(marksCalls()).toHaveLength(n + 1);
    expect(marks()).toEqual([['Lanterns', 2]]);
  });

  it('start flushes dirty buffers before revision_start', async () => {
    await editorSession.open('s1');
    await settle();
    type(' Again.');
    await revision.start();
    const order = backend.calls.map((c) => c.cmd).filter((c) => c === 'doc_write' || c === 'revision_start');
    expect(order).toEqual(['doc_write', 'revision_start']);
  });

  it('finishing: the confirm sheet, then one revision_end; the marks go, nothing more is asked', async () => {
    await editorSession.open('s2');
    await settle();
    const n = marksCalls().length;
    await revision.confirmEnd();
    expect(ui.confirm?.title).toBe('Finish revising?');
    expect(ui.confirm?.note).toContain('Before finishing the revision');
    await ui.confirm!.run();
    await settle();
    expect(backend.callsOf('revision_end')).toHaveLength(1);
    expect(revision.current).toBeNull();
    expect(view.contentDOM.querySelector('.cm-rev')).toBeNull();
    expect((await backend.call<Version[]>('history_list', { id: null }))[0]).toMatchObject({ reason: 'before_revision_end' });
    type('q');
    await vi.advanceTimersByTimeAsync(2000);
    await settle();
    expect(marksCalls()).toHaveLength(n);
  });

  it('review fix: Start asks first while a round runs (the plain tone); round 1 starts at once', async () => {
    revision.confirmStart();
    expect(backend.callsOf('revision_start')).toHaveLength(0);
    expect(ui.confirm).toMatchObject({ title: 'Start revision 3?', ok: 'Start revision 3', tone: 'plain' });
    expect(ui.confirm?.note).toContain("revision 3's colour");
    await ui.confirm!.run();
    await settle();
    expect(backend.callsOf('revision_start')).toHaveLength(1);
    expect(revision.current).toBe(3);
    ui.confirm = null;
    backend.rounds = [];
    revision.replace(backend.revisionStatus());
    revision.confirmStart();
    await settle();
    expect(ui.confirm).toBeNull();
    expect(backend.callsOf('revision_start')).toHaveLength(2);
    expect(revision.current).toBe(1);
  });

  it("finishing with History off says it can't be undone", async () => {
    backend.historyEnabled = false;
    await revision.confirmEnd();
    expect(ui.confirm?.note).toBe("This can't be undone.");
  });

  it('none for a Codex entry, a research note or a trashed scene', async () => {
    backend.addEntry('kaia0001', 'character', 'Kai Asano', [], {}, 'Kai, the ferryman.');
    backend.addResearch('research/Lantern festival notes.md', { id: 'note0001', title: 'Lantern festival notes' }, 'Notes.');
    await codex.load();
    await research.load();
    const before = marksCalls().length;
    await editorSession.open('kaia0001');
    type('x');
    await editorSession.open('note0001');
    type('y');
    await vi.advanceTimersByTimeAsync(2000);
    await settle();
    expect(marksCalls()).toHaveLength(before);
    expect(revisionRanges(view.state)).toEqual([]);
    await binder.trash('s4');
    await settle();
    await editorSession.open('s4');
    type('z');
    await vi.advanceTimersByTimeAsync(2000);
    await settle();
    expect(marksCalls()).toHaveLength(before);
  });

  it('switching scenes keeps each cached state’s marks', async () => {
    await editorSession.open('s2');
    await settle();
    await editorSession.open('s1');
    await settle();
    await editorSession.open('s2');
    expect(marks()).toEqual([['Lanterns', 2]]);
  });

  it('compare: flushes, then revision_compare(id, current, word); granularity asks again', async () => {
    await editorSession.open('s2');
    await settle();
    type('!');
    expect(await revision.openCompare()).toBe(true);
    expect(backend.callsOf('doc_write').length).toBeGreaterThan(0);
    expect(backend.callsOf('revision_compare')).toEqual([{ id: 's2', round: 2, granularity: 'word' }]);
    expect(revision.compare?.round).toBe(2);
    await revision.setGranularity('char');
    expect(backend.callsOf('revision_compare').at(-1)).toEqual({ id: 's2', round: 2, granularity: 'char' });
    revision.closeCompare();
    expect(revision.compare).toBeNull();
  });

  it('no round: nothing is asked and nothing is coloured', async () => {
    backend.rounds = [];
    revision.replace(backend.revisionStatus());
    await editorSession.open('s2');
    type('x');
    await vi.advanceTimersByTimeAsync(2000);
    await settle();
    expect(marksCalls()).toHaveLength(0);
    expect(revisionRanges(view.state)).toEqual([]);
  });

  it('fast Words -> Letters -> Words switching settles on Words and ignores late Letters response', async () => {
    await editorSession.open('s2');
    await settle();
    expect(await revision.openCompare('word')).toBe(true);

    const pending: { granularity: string; resolve: (d: Diff) => void; reject: (e: Error) => void }[] = [];
    vi.spyOn(ipc, 'revisionCompare').mockImplementation(
      (_id, _round, granularity) =>
        new Promise<Diff>((resolve, reject) => {
          pending.push({ granularity, resolve, reject });
        }),
    );

    const pChar = revision.setGranularity('char');
    expect(revision.compare?.granularity).toBe('char');
    const pWord = revision.setGranularity('word');
    expect(revision.compare?.granularity).toBe('word');
    expect(pending.map((p) => p.granularity)).toEqual(['char', 'word']);

    const charDiff: Diff = { ops: [{ kind: 'insert', text: 'C' }], inserted: { words: 1, chars: 1 }, deleted: { words: 0, chars: 0 } };
    const wordDiff: Diff = { ops: [{ kind: 'insert', text: 'W' }], inserted: { words: 1, chars: 1 }, deleted: { words: 0, chars: 0 } };
    pending[0].resolve(charDiff);
    await pChar;
    expect(revision.compare?.granularity).toBe('word');
    expect(revision.compare?.diff).not.toEqual(charDiff);

    pending[1].resolve(wordDiff);
    await pWord;
    expect(revision.compare?.granularity).toBe('word');
    expect(revision.compare?.diff).toEqual(wordDiff);

    const pFail = revision.setGranularity('char');
    expect(revision.compare?.granularity).toBe('char');
    pending[2].reject(new Error('boom'));
    await pFail;
    expect(revision.compare?.granularity).toBe('word');
  });
});
