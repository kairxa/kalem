import { Transaction, type ChangeSet, type EditorState, type Text } from '@codemirror/state';
import { ipc, KalemError } from '../ipc';
import { noteTag, onSuggestionResolve, type Resolve } from '../editor/extensions';
import { onViewUpdate } from '../editor/viewUpdates';
import { binder } from '../stores/binder.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { stats } from '../stores/stats.svelte';
import { ui } from '../stores/ui.svelte';
import { ta } from './i18n';
import { aiIpc } from './ipc';

export const AI_TAG = 'ai';

export const RETRY_MS = [500, 1000, 2000];

const pending = new WeakMap<Resolve, { doc: string; before: string }>();
const chains = new Map<string, Promise<void>>();

const isAi = (r: Resolve) => r.spans.filter((s) => s.follower && noteTag(s.follower.text)?.tag === AI_TAG);

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const retryable = (e: unknown) => e instanceof KalemError && (e.kind === 'busy' || e.kind === 'io');

function changes(r: Resolve) {
  const ai = isAi(r);
  const doc = editorSession.activeId;
  if (!ai.length || !doc) return [];
  pending.set(r, { doc, before: r.state.sliceDoc() });
  r.undoable = false;
  return ai.map((s) => ({ from: s.follower!.comment.from, to: s.follower!.comment.to }));
}

interface Undo {
  set: ChangeSet | null;
  text: Text;
  off: () => void;
}

function follow(r: Resolve, state: EditorState): Undo {
  const u: Undo = { set: r.applied ? r.applied.invert(r.state.doc) : null, text: state.doc, off: () => {} };
  u.off = onViewUpdate((v) => {
    if (!u.set || !v.docChanged || v.startState.doc !== u.text) return;
    u.set = u.set.map(v.changes);
    u.text = v.state.doc;
  });
  return u;
}

function after(r: Resolve, state: EditorState): Promise<void> {
  const p = pending.get(r);
  if (!p) return Promise.resolve();
  pending.delete(r);
  const { doc, before } = p;
  const body = state.sliceDoc();
  const entry = editorSession.docs[doc];
  if (!entry) return Promise.resolve();
  entry.dirty = false;
  const undo = follow(r, state);
  const prev = chains.get(doc) ?? Promise.resolve();
  const run = editorSession
    .rewriting(async () => {
      await prev;
      await resolveOne(doc, before, body, r.accept, undo);
    })
    .finally(() => {
      undo.off();
      if (chains.get(doc) === run) chains.delete(doc);
    });
  chains.set(doc, run);
  return run;
}

async function writeBeforeResolve(doc: string, before: string, expectedHash: string): Promise<string> {
  const w = await ipc.docWrite(doc, before, expectedHash);
  if (w.kind === 'busy') throw new KalemError('doc_write', 'busy', 'the scene is locked');
  if (w.kind === 'conflict') throw new KalemError('doc_write', 'conflict', 'the scene changed on disk');
  binder.setCounts(doc, w.counts);
  editorSession.rebased(doc, before, w.hash);
  return w.hash;
}

async function resolveOne(doc: string, before: string, body: string, accept: boolean, undo: Undo): Promise<void> {
  let saved: string | null = null;
  try {
    for (let i = 0; ; i++) {
      try {
        const entry = editorSession.docs[doc];
        if (!entry) return;
        if (saved === null) saved = await writeBeforeResolve(doc, before, entry.hash);
        const res = await aiIpc.aiResolve(doc, saved, body, accept, ta('ai.version.accepted'));
        if (res.change) {
          binder.setCounts(doc, res.change.counts);
          editorSession.rebased(doc, body, res.change.hash);
        }
        stats.refreshSoon();
        return;
      } catch (e) {
        if (!retryable(e) || i >= RETRY_MS.length) throw e;
        await sleep(RETRY_MS[i]);
      }
    }
  } catch (e) {
    takeBack(doc, undo, saved, before);
    ui.report(e);
  }
}

function takeBack(doc: string, undo: Undo, saved: string | null, before: string): void {
  const state = editorSession.stateOf(doc);
  if (undo.set && state && state.doc === undo.text) {
    editorSession.update(doc, { changes: undo.set, annotations: Transaction.addToHistory.of(false) });
  }
  if (saved !== null) editorSession.rebased(doc, before, saved);
  else editorSession.markDirty(doc);
}

export const listenResolves = () => onSuggestionResolve({ changes, after });
