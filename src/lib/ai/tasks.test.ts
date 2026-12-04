import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { EditorView } from '@codemirror/view';
import '../test/dom';
import { codemirror } from '../editor/codemirror';
import { ipc } from '../ipc';
import { TestBackend } from '../test/mock-adapter';
import { binder } from '../stores/binder.svelte';
import { codex } from '../stores/codex.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { history } from '../stores/history.svelte';
import { project } from '../stores/project.svelte';
import { ui } from '../stores/ui.svelte';
import type { AiTaskAnswer } from './ipc';
import { aiStore } from './store.svelte';
import { aiTasks, PROMPT_MS } from './tasks.svelte';
import { FakeAi, deferred } from './test/fake-ai';

let backend: TestBackend;
let ai: FakeAi;
let log: string[];

const settle = async (n = 30) => {
  for (let i = 0; i < n; i++) await Promise.resolve();
};

beforeEach(async () => {
  backend = new TestBackend();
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
  ui.reset();
  await project.open('/home/me/lantern');
  ai.model = { provider: 'anthropic', model: 'claude-sonnet' };
  ai.set('anthropic', { connected: true });
  aiStore.overview = ai.overview();
  await binder.select('s1');
  await settle();
  log.length = 0;
});

afterEach(() => {
  aiTasks.resetAll();
  aiStore.reset();
  editorSession.reset();
  binder.reset();
  history.enabled = null;
  project.info = null;
  ui.reset();
  clearMocks();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

const notesAnswer = (items = 3): Partial<AiTaskAnswer> => ({
  state: 'done',
  result: { kind: 'notes', docs: [{ doc: 's1', base_hash: 'x', items: Array.from({ length: items }, (_, i) => ({ kind: 'note' as const, anchor: `q${i}`, text: `n${i}`, at: null })) }] },
});

function type(text: string): void {
  editorSession.update('s1', { changes: { from: 0, insert: text } });
  editorSession.markDirty('s1');
}

describe('opening a task', () => {
  it('one flush, one ai_task_estimate, nothing sent; the panel at estimate', async () => {
    type('Mara: ');
    await aiTasks.start('continuity', null);
    expect(log).toEqual(['doc_write', 'ai_task_estimate']);
    expect(aiTasks.open).toBe(true);
    expect(aiTasks.phase).toBe('estimate');
    expect(aiTasks.scope).toBe('scene');
    expect(aiTasks.scopes).toEqual(['scene', 'chapter']);
    expect(ai.of('ai_task_estimate')[0].task).toEqual({ kind: 'continuity', ids: ['s1'], range: null });
    expect(ai.of('ai_task_run')).toHaveLength(0);
  });

  it('a chapter scope sends the chapter; a synopsis list asks for its scenes, then itself', async () => {
    await aiTasks.start('continuity', null);
    aiTasks.setScope('chapter');
    await settle();
    expect(ai.of('ai_task_estimate').at(-1)!.task).toEqual({ kind: 'continuity', ids: ['ch1'], range: null });
    await aiTasks.start('synopsis', null);
    aiTasks.setScope('chapter');
    await settle();
    expect(ai.of('ai_task_estimate').at(-1)!.task).toEqual({ kind: 'synopsis', ids: ['s1', 's2', 'ch1'] });
  });

  it('typing in the panel re-estimates at most once per 300 ms, with the text typed', async () => {
    vi.useFakeTimers();
    await aiTasks.start('feedback', null);
    log.length = 0;
    for (const s of ['p', 'pa', 'pac', 'pacing']) {
      aiTasks.setPrompt(s);
      await vi.advanceTimersByTimeAsync(PROMPT_MS - 100);
    }
    expect(ai.of('ai_task_estimate')).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(100);
    await settle();
    expect(log.filter((c) => c === 'ai_task_estimate')).toHaveLength(1);
    expect(ai.of('ai_task_estimate').at(-1)!.task).toMatchObject({ kind: 'feedback', id: 's1', focus: 'pacing' });
  });

  it('not fitting: Send is blocked with the reason', async () => {
    ai.taskEstimate = { fits: false, reason: 'edit_too_long' };
    await aiTasks.start('edit', null);
    expect(aiTasks.blocked).toBe(true);
    expect(aiTasks.reason).toBe('Proposed edits work on up to 2,000 words. Select a passage first.');
    await aiTasks.go();
    expect(ai.of('ai_task_run')).toHaveLength(0);
  });
});

describe('the list (§14 #38)', () => {
  it('openHome reads only the memory status: no flush, no estimate', async () => {
    aiTasks.openHome();
    await settle();
    expect(aiTasks.open && aiTasks.home).toBe(true);
    expect(log.filter((c) => c.startsWith('ai_task') || c === 'doc_write')).toEqual([]);
  });

  it('pick opens the task on the scene with one estimate; back returns to the list and drops it', async () => {
    aiTasks.openHome();
    await aiTasks.pick('feedback', null);
    await settle();
    expect(aiTasks.home).toBe(false);
    expect(aiTasks.picked).toBe('feedback');
    expect(aiTasks.scope).toBe('scene');
    expect(log.filter((c) => c === 'ai_task_estimate')).toHaveLength(1);
    aiTasks.back();
    expect(aiTasks.home).toBe(true);
    expect(aiTasks.estimate).toBeNull();
  });

  it('Ask from the list opens its view with an empty question: nothing estimated until one is typed', async () => {
    aiTasks.openHome();
    await aiTasks.pick('ask', null);
    await settle();
    expect(aiTasks.home).toBe(false);
    expect(aiTasks.task).toBe('ask');
    expect(log.filter((c) => c === 'ai_task_estimate')).toEqual([]);
  });

  it('one thinking level for the four tasks, set on the list and remembered; it goes with the estimate only above low', async () => {
    localStorage.removeItem('kalem.ai.think');
    await aiTasks.start('feedback', null);
    await settle();
    expect(ai.of('ai_task_estimate').at(-1)).not.toHaveProperty('think');
    aiTasks.openHome();
    aiTasks.setThink('medium');
    expect(localStorage.getItem('kalem.ai.think')).toBe('medium');
    for (const task of ['feedback', 'ask'] as const) {
      await aiTasks.pick(task, null);
      await settle();
      expect(aiTasks.think).toBe('medium');
      aiTasks.back();
    }
    expect(ai.of('ai_task_estimate').at(-1)).toMatchObject({ think: 'medium' });
    await aiTasks.pick('synopsis', null);
    await settle();
    expect(ai.of('ai_task_estimate').at(-1)).not.toHaveProperty('think');
    localStorage.removeItem('kalem.ai.think');
  });

  it('a scope change keeps the last estimate on screen (no flash) and holds Send until the new one lands', async () => {
    await aiTasks.start('continuity', null);
    await settle();
    const other = aiTasks.scopes.find((x) => x !== aiTasks.scope);
    if (!other) return;
    expect(aiTasks.estimate).not.toBeNull();
    aiTasks.setScope(other);
    expect(aiTasks.estimate).not.toBeNull();
    expect(aiTasks.blocked).toBe(true);
    await settle();
    expect(aiTasks.refreshing).toBe(false);
    expect(aiTasks.blocked).toBe(false);
  });
});

describe('consent', () => {
  it('Send asks for the kinds not granted yet; Not now sends nothing', async () => {
    await aiTasks.start('feedback', null);
    await aiTasks.go();
    expect(aiTasks.consent).toEqual(['scene_titles', 'scene_text']);
    aiTasks.notNow();
    expect(aiTasks.consent).toBeNull();
    expect(ai.of('ai_task_run')).toHaveLength(0);
    expect(ai.of('ai_consent_grant')).toHaveLength(0);
  });

  it('an M9a grant covers the memory kinds: a synopsis task asks only for synopses', async () => {
    ai.granted = ['anthropic'];
    ai.taskEstimate = (task) => (task.kind === 'synopsis' ? { sends: ['scene_titles', 'scene_text', 'synopses'], missing_sends: ['synopses'], consent_needed: true } : {});
    await aiTasks.start('synopsis', null);
    await aiTasks.go();
    expect(aiTasks.consent).toEqual(['synopses']);
    await aiStore.grantConsent('anthropic', aiTasks.consent!);
    expect(ai.of('ai_consent_grant')[0]).toEqual({ provider: 'anthropic', sends: ['synopses'] });
  });
});

describe('a run and its placement', () => {
  it('flush → ai_task_run → flush → ai_place, then no further write; every item placed', async () => {
    ai.granted = ['anthropic'];
    ai.taskAnswer = () => notesAnswer(3);
    await aiTasks.start('continuity', null);
    log.length = 0;
    type('a');
    const run = aiTasks.go();
    await settle(5);
    type('b');
    await run;
    await settle();
    const order = log.filter((c) => ['doc_write', 'ai_task_run', 'ai_place'].includes(c));
    expect(order).toEqual(['doc_write', 'ai_task_run', 'doc_write', 'ai_place']);
    expect(aiTasks.phase).toBe('result');
    expect(aiTasks.state).toBe('done');
    expect(aiTasks.rows.map((r) => r.outcome)).toEqual(['placed', 'placed', 'placed']);
    expect(aiTasks.restore).toBe(true);
    expect(ai.of('ai_place')[0]).toMatchObject({ doc: 's1', baseHash: editorSession.docs.s1 ? expect.any(String) : 'x', title: 'Continuity notes' });
    expect(ai.of('ai_place')[0].baseHash).not.toBe('x');
  });

  it('an unplaceable quote is stale; History off: placed with no restore point', async () => {
    ai.granted = ['anthropic'];
    ai.taskAnswer = () => notesAnswer(2);
    ai.placed = (doc) => ({ change: { id: doc, hash: 'h2', counts: { words: 0, chars: 0 } }, version: null, items: [{ index: 0, outcome: 'placed' }, { index: 1, outcome: 'stale' }] });
    await aiTasks.start('feedback', null);
    await aiTasks.go();
    await settle();
    expect(aiTasks.rows).toEqual([
      { outcome: 'placed', text: 'q0' },
      { outcome: 'stale', text: 'q1' },
    ]);
    expect(aiTasks.restore).toBe(false);
  });

  it('Stop: one ai_task_cancel, cancelled, nothing placed even if the reply came back', async () => {
    ai.granted = ['anthropic'];
    ai.honourCancel = false;
    const hold = deferred<Partial<AiTaskAnswer>>();
    ai.taskAnswer = () => hold.promise;
    await aiTasks.start('continuity', null);
    const run = aiTasks.go();
    await settle();
    expect(aiTasks.phase).toBe('running');
    await aiTasks.stop();
    await aiTasks.stop();
    hold.resolve(notesAnswer(2));
    await run;
    expect(ai.of('ai_task_cancel')).toHaveLength(1);
    expect(aiTasks.state).toBe('cancelled');
    expect(ai.of('ai_place')).toHaveLength(0);
  });

  it('a failure is shown and places nothing; Send again is possible', async () => {
    ai.granted = ['anthropic'];
    ai.taskAnswer = () => ({ state: 'failed', failure: 'usage_limit', result: null });
    await aiTasks.start('edit', null);
    await aiTasks.go();
    expect(aiTasks.state).toBe('failed');
    expect(aiTasks.answer?.failure).toBe('usage_limit');
    expect(ai.of('ai_place')).toHaveLength(0);
    expect(aiTasks.blocked).toBe(false);
  });

  it('a batch: progress events of its own job; partial keeps the failed scenes', async () => {
    ai.granted = ['anthropic'];
    ai.taskEstimate = { requests: 2 };
    ai.taskProgress = [
      { done: 0, total: 2, id: 's1' },
      { done: 1, total: 2, id: 's2' },
    ];
    const hold = deferred<Partial<AiTaskAnswer>>();
    ai.taskAnswer = () => hold.promise;
    await aiTasks.start('continuity', null);
    aiTasks.setScope('chapter');
    await settle();
    const run = aiTasks.go();
    await settle(60);
    expect(aiTasks.progress).toMatchObject({ done: 1, total: 2, id: 's2' });
    hold.resolve({ ...notesAnswer(1), state: 'partial', failed: [{ id: 's2', failure: 'bad_response' }] });
    await run;
    expect(aiTasks.state).toBe('partial');
    expect(aiTasks.answer?.failed).toEqual([{ id: 's2', failure: 'bad_response' }]);
  });

  it('Remove AI notes: one ai_unmark for the scope', async () => {
    ai.unmarked = { removed: 2, changes: [], version: null };
    await aiTasks.start('unmark', null);
    expect(ai.of('ai_task_estimate')).toHaveLength(0);
    aiTasks.setScope('chapter');
    await aiTasks.go();
    expect(ai.of('ai_unmark')).toEqual([{ ids: ['ch1'], title: 'Removed AI notes' }]);
    expect(aiTasks.removed).toBe(2);
    expect(aiTasks.state).toBe('done');
  });
});

describe('synopses', () => {
  it('Use: a restore point, one doc_set_meta, ai_commit; a stale proposal is skipped', async () => {
    ai.granted = ['anthropic'];
    ai.grantedSends.anthropic = ['scene_titles', 'scene_text', 'synopses'];
    ai.taskAnswer = () => ({
      state: 'done',
      result: { kind: 'synopsis', items: [{ id: 's1', text: 'The ferry is late.', current: null, base_hash: null }, { id: 's2', text: 'Lanterns.', current: 'old', base_hash: null }] },
    });
    await aiTasks.start('synopsis', null);
    aiTasks.setScope('chapter');
    await settle();
    await aiTasks.go();
    expect(aiTasks.proposals.map((p) => p.id)).toEqual(['s1', 's2']);
    expect(aiTasks.stale(aiTasks.proposals[1])).toBe(true);
    log.length = 0;
    await aiTasks.use(aiTasks.proposals);
    expect(log.filter((c) => ['history_status', 'history_checkpoint', 'doc_set_meta', 'ai_commit'].includes(c))).toEqual(['history_status', 'history_checkpoint', 'doc_set_meta', 'ai_commit']);
    expect(backend.callsOf('history_checkpoint')).toEqual([{ reason: 'before_apply' }]);
    expect(backend.callsOf('doc_set_meta')).toEqual([{ id: 's1', patch: { synopsis: 'The ferry is late.' } }]);
    expect(aiTasks.proposals[0].state).toBe('used');
    const toast = ui.toasts.at(-1)!;
    expect(toast.text).toBe('Synopsis replaced');
    toast.action!.run();
    await settle();
    expect(backend.callsOf('doc_set_meta').at(-1)).toEqual({ id: 's1', patch: { synopsis: null } });
  });

  it('typing in a proposal’s scene makes it stale', async () => {
    ai.granted = ['anthropic'];
    ai.grantedSends.anthropic = ['scene_titles', 'scene_text'];
    ai.taskAnswer = () => ({ state: 'done', result: { kind: 'synopsis', items: [{ id: 's1', text: 'New.', current: null, base_hash: null }] } });
    await aiTasks.start('synopsis', null);
    await aiTasks.go();
    expect(aiTasks.stale(aiTasks.proposals[0])).toBe(false);
    type('x');
    expect(aiTasks.stale(aiTasks.proposals[0])).toBe(true);
  });
});

describe('Codex suggestions', () => {
  it('candidates with no request; Create, Alias (the old aliases kept) and Dismiss', async () => {
    backend.addEntry('e-mara', 'character', 'Mara', [{ text: 'Kisaragi', case: 'auto', disabled: false }]);
    await codex.load();
    ai.candidates = [
      { name: 'Harbourmaster', scenes: 3, snippet: 'the Harbourmaster waved' },
      { name: 'Mari', scenes: 2, snippet: 'Mari laughed' },
      { name: 'Gull', scenes: 2, snippet: 'a gull' },
    ];
    await aiTasks.start('codex', null);
    expect(ai.of('ai_task_estimate')).toHaveLength(0);
    expect(ai.of('ai_task_run')).toHaveLength(0);
    expect(aiTasks.candidates.map((c) => c.name)).toEqual(['Harbourmaster', 'Mari', 'Gull']);
    ai.granted = ['anthropic'];
    ai.grantedSends.anthropic = ['codex_entries'];
    ai.taskAnswer = () => ({ state: 'done', result: { kind: 'codex', ideas: [{ name: 'harbourmaster', kind: 'place', of: null }, { name: 'Mari', kind: 'character', of: 'e-mara' }] } });
    await aiTasks.askModel();
    expect(aiTasks.phase).toBe('estimate');
    await aiTasks.go();
    expect(aiTasks.idea('Harbourmaster')?.kind).toBe('place');
    await aiTasks.create(aiTasks.candidates[0]);
    expect(backend.callsOf('codex_create')[0]).toMatchObject({ kind: 'place', title: 'Harbourmaster' });
    await aiTasks.alias(aiTasks.candidates.find((c) => c.name === 'Mari')!);
    expect(backend.callsOf('codex_set')[0]).toEqual({
      id: 'e-mara',
      patch: { aliases: [{ text: 'Kisaragi', case: 'auto', disabled: false }, { text: 'Mari', case: 'auto', disabled: false }] },
    });
    expect(ai.of('ai_commit')).toHaveLength(2);
    await aiTasks.dismiss(aiTasks.candidates[0]);
    expect(ai.dismissed).toEqual(['Gull']);
    expect(aiTasks.candidates).toEqual([]);
  });

  it('without story memory: the panel offers the memory sheet, no candidates read', async () => {
    ai.memory = { scenes: 4, built: 0, changed: 0, stale: 0, missing: 4, model: null, built_at: null };
    await aiTasks.start('codex', null);
    expect(aiTasks.noMemory).toBe(true);
    expect(aiTasks.memorySheet).toBe(true);
    expect(ai.of('ai_codex_candidates')).toHaveLength(0);
  });
});

describe('review fixes', () => {
  it('Stop during the flush: ai_task_run is never called; cancelled', async () => {
    ai.granted = ['anthropic'];
    await aiTasks.start('continuity', null);
    type('a');
    const run = aiTasks.go();
    expect(aiTasks.phase).toBe('running');
    void aiTasks.stop();
    await run;
    expect(ai.of('ai_task_run')).toHaveLength(0);
    expect(aiTasks.state).toBe('cancelled');
  });

  it('a project switch mid-run: cancelled, and the late answer lands nowhere', async () => {
    ai.granted = ['anthropic'];
    ai.honourCancel = false;
    const hold = deferred<Partial<AiTaskAnswer>>();
    ai.taskAnswer = () => hold.promise;
    await aiTasks.start('continuity', null);
    const run = aiTasks.go();
    await settle();
    expect(aiTasks.phase).toBe('running');
    aiTasks.projectChanged('another');
    expect(ai.of('ai_task_cancel')).toHaveLength(1);
    hold.resolve(notesAnswer(2));
    await run;
    await settle();
    expect(ai.of('ai_place')).toHaveLength(0);
    expect(aiTasks.rows).toEqual([]);
    expect(aiTasks.state).toBeNull();
    expect(aiTasks.phase).toBe('estimate');
  });

  it('a selection follows the typing above it: the run and the placement use where it is now', async () => {
    const host = document.createElement('div');
    document.body.append(host);
    const action = codemirror(host, editorSession) as { destroy(): void };
    try {
      const view = EditorView.findFromDOM(host.querySelector('.cm-editor') as HTMLElement)!;
      await editorSession.open('s1');
      const body = view.state.sliceDoc();
      const from = body.indexOf('was late');
      view.dispatch({ selection: { anchor: from, head: from + 'was late'.length } });
      ai.granted = ['anthropic'];
      const hold = deferred<Partial<AiTaskAnswer>>();
      ai.taskAnswer = () => hold.promise;
      await aiTasks.start('feedback', view);
      expect(aiTasks.scope).toBe('selection');
      view.dispatch({ changes: { from: 0, insert: 'Rain. ' } });
      const run = aiTasks.go();
      await settle(60);
      expect(ai.of('ai_task_run')[0].task).toMatchObject({ range: { start: from + 6, end: from + 14 } });
      view.dispatch({ changes: { from: 0, insert: 'Ah. ' } });
      hold.resolve({ state: 'done', result: { kind: 'notes', docs: [{ doc: 's1', base_hash: 'x', items: [{ kind: 'note', anchor: null, text: 'n', at: from + 14 }] }] } });
      await run;
      await settle();
      const place = ai.of('ai_place')[0];
      expect(place.range).toEqual({ start: from + 10, end: from + 18 });
      expect((place.items as { at: number }[])[0].at).toBe(from + 18);
      expect(place.baseHash).toBe(editorSession.docs.s1.hash);
    } finally {
      action.destroy();
      host.remove();
    }
  });

  it('a closed scene changed since its synopsis was made: Use skips it', async () => {
    ai.granted = ['anthropic'];
    ai.grantedSends.anthropic = ['scene_titles', 'scene_text', 'synopses'];
    const s2 = (await ipc.docRead('s2')).hash;
    ai.taskAnswer = () => ({
      state: 'done',
      result: { kind: 'synopsis', items: [{ id: 's2', text: 'Lanterns drift.', current: null, base_hash: 'h-before' }] },
    });
    await aiTasks.start('synopsis', null);
    aiTasks.setScope('chapter');
    await settle();
    await aiTasks.go();
    expect(editorSession.docs.s2).toBeUndefined();
    await aiTasks.use(aiTasks.proposals);
    expect(backend.callsOf('doc_set_meta')).toEqual([]);
    aiTasks.proposals = aiTasks.proposals.map((p) => ({ ...p, base: s2 }));
    await aiTasks.use(aiTasks.proposals);
    expect(backend.callsOf('doc_set_meta')).toEqual([{ id: 's2', patch: { synopsis: 'Lanterns drift.' } }]);
  });
});

describe('Ask', () => {
  it('a project change clears the answer', async () => {
    ai.granted = ['anthropic'];
    ai.grantedSends.anthropic = ['scene_titles', 'scene_text', 'codex_entries', 'synopses'];
    ai.taskAnswer = () => ({ state: 'done', result: { kind: 'answer', text: 'At dawn [1].', cites: [{ doc: 's1', start: 4, end: 9, quote: 'ferry', found: true }] } });
    await aiTasks.start('ask', null);
    aiTasks.setPrompt('When?');
    await aiTasks.go();
    expect(aiTasks.answer?.result?.kind).toBe('answer');
    aiTasks.projectChanged('another');
    expect(aiTasks.answer).toBeNull();
    expect(aiTasks.open).toBe(false);
  });

  it('a blank question cannot be sent', async () => {
    await aiTasks.start('ask', null);
    expect(aiTasks.blocked).toBe(true);
    aiTasks.setPrompt('  ');
    expect(aiTasks.blocked).toBe(true);
  });
});
