import type { EditorView } from '@codemirror/view';
import { openEntry, openMention } from '../components/codex/open';
import { onViewUpdate } from '../editor/viewUpdates';
import { ipc, type CodexKind } from '../ipc';
import { binder } from '../stores/binder.svelte';
import { codex } from '../stores/codex.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { history } from '../stores/history.svelte';
import { locate } from '../stores/tree';
import { ui } from '../stores/ui.svelte';
import { findQuote } from './find';
import { ta } from './i18n';
import { aiIpc, type AiCite, type AiCodexCandidate, type AiCodexIdea, type AiPlaceItem, type AiRange } from './ipc';
import {
  composed,
  sameText,
  VERSION_TITLE,
  type PanelTask,
  type Proposal,
  type ResultRow,
  type TaskContext,
  type TrackedSelection,
} from './taskHelpers';

export function isProposalStale(p: Proposal): boolean {
  const node = binder.find(p.id)?.node;
  if (!node) return true;
  if (!sameText(node.synopsis, p.current)) return true;
  const d = editorSession.docs[p.id];
  return !!d && (d.dirty || (p.base !== null && p.base !== d.hash));
}

async function isProposalStaleOnDisk(p: Proposal): Promise<boolean> {
  if (isProposalStale(p)) return true;
  if (p.base === null || editorSession.docs[p.id]) return false;
  try {
    return (await ipc.docRead(p.id)).hash !== p.base;
  } catch {
    return true;
  }
}

export async function applySynopsisProposals(list: Proposal[]): Promise<string[] | null> {
  const open = list.filter((p) => p.state === 'open');
  const gone = await Promise.all(open.map((p) => isProposalStaleOnDisk(p)));
  const take = open.filter((_, i) => !gone[i]);
  if (!take.length) return null;
  const before = take.map((p) => ({ id: p.id, synopsis: binder.find(p.id)?.node.synopsis ?? null }));
  try {
    if (await history.checkEnabled()) await ipc.historyCheckpoint('before_apply');
    const done: string[] = [];
    for (const p of take) if (await binder.setMeta(p.id, { synopsis: p.text })) done.push(p.id);
    await aiIpc.aiCommit(ta('ai.version.synopsis'));
    const text = done.length === 1 ? ta('ai.synopsis.replaced') : ta('ai.synopsis.replacedMany', { n: done.length });
    ui.toast(text, 'info', {
      key: 'ai-synopsis',
      action: {
        label: ta('ai.synopsis.undo'),
        run: () => {
          for (const b of before) if (done.includes(b.id)) void binder.setMeta(b.id, { synopsis: b.synopsis });
        },
      },
    });
    return done;
  } catch (e) {
    ui.report(e);
    return null;
  }
}

export async function createCodexFromCandidate(c: AiCodexCandidate, idea: AiCodexIdea | null): Promise<boolean> {
  const kind = (idea?.kind ?? 'character') as CodexKind;
  try {
    if (await history.checkEnabled()) await ipc.historyCheckpoint('before_apply');
    const id = await codex.create(kind, c.name);
    if (!id) return false;
    await aiIpc.aiCommit(ta('ai.version.codex'));
    ui.toast(ta('ai.codex.created', { title: c.name }), 'info', { key: 'ai-codex' });
    return true;
  } catch (e) {
    ui.report(e);
    return false;
  }
}

export async function aliasCodexFromCandidate(c: AiCodexCandidate, idea: AiCodexIdea | null): Promise<boolean> {
  const of = idea?.of;
  const entry = of ? codex.find(of) : null;
  if (!entry) return false;
  try {
    if (await history.checkEnabled()) await ipc.historyCheckpoint('before_apply');
    if (!(await codex.set(entry.id, { aliases: [...entry.aliases, { text: c.name, case: 'auto', disabled: false }] }))) return false;
    await aiIpc.aiCommit(ta('ai.version.codex'));
    ui.toast(ta('ai.codex.aliased', { name: c.name, title: entry.title }), 'info', { key: 'ai-codex' });
    return true;
  } catch (e) {
    ui.report(e);
    return false;
  }
}

export async function dismissCodexCandidate(c: AiCodexCandidate): Promise<boolean> {
  try {
    await aiIpc.aiCodexDismiss([c.name]);
    return true;
  } catch (e) {
    ui.report(e);
    return false;
  }
}

export function buildMemoryProposal(id: string, title: string, summary: string): Proposal {
  const d = editorSession.docs[id];
  return {
    id,
    title,
    text: summary,
    current: binder.find(id)?.node.synopsis ?? null,
    base: d && !d.dirty ? d.hash : null,
    state: 'open',
  };
}

export async function readMemorySummary(id: string): Promise<string | null> {
  try {
    const m = await aiIpc.aiMemoryRead(id);
    return m?.summary.trim() || null;
  } catch {
    return null;
  }
}

export async function loadCodexOpenState(): Promise<{ kind: 'no_memory' } | { kind: 'loaded'; candidates: AiCodexCandidate[] } | null> {
  try {
    const status = await aiIpc.aiMemoryStatus();
    if (!status.built && !status.stale) return { kind: 'no_memory' };
    return { kind: 'loaded', candidates: await aiIpc.aiCodexCandidates() };
  } catch (e) {
    ui.report(e);
    return null;
  }
}

export async function openAiCite(c: AiCite): Promise<void> {
  try {
    await editorSession.flushAll();
    const body = editorSession.bodyOf(c.doc) ?? (c.found ? (await ipc.docRead(c.doc)).body : null);
    const at = c.found && body !== null ? findQuote(body, c.quote) : null;
    if (at) await openMention(c.doc, at.start, at.end);
    else {
      binder.selectedId = c.doc;
      await openEntry(c.doc);
    }
  } catch (e) {
    ui.report(e);
  }
}

export async function unmarkScenes(ids: string[]) {
  try {
    return await editorSession.rewriting(async () => {
      const res = await aiIpc.aiUnmark(ids, ta('ai.version.unmark'));
      await composed();
      await editorSession.applyChanges(res.changes);
      return res;
    });
  } catch (e) {
    ui.report(e);
    return null;
  }
}

export function createSelectionTracker(doc: string, view: EditorView, from: number, to: number): TrackedSelection {
  const t: TrackedSelection = { doc, from, to, text: view.state.doc, off: () => {} };
  t.off = onViewUpdate((u) => {
    if (!u.docChanged || u.startState.doc !== t.text) return;
    t.from = u.changes.mapPos(t.from, 1);
    t.to = Math.max(t.from, u.changes.mapPos(t.to, -1));
    t.text = u.state.doc;
  });
  return t;
}

export function liveTrackedRange(t: TrackedSelection | null): AiRange | null {
  const state = t && editorSession.stateOf(t.doc);
  if (!t || !state || state.doc !== t.text) return null;
  const start = state.sliceDoc(0, t.from).length;
  return { start, end: start + state.sliceDoc(t.from, t.to).length };
}

export function resolveTaskContext(
  view: EditorView | null,
  onTrack: (doc: string, view: EditorView, from: number, to: number) => void,
): TaskContext {
  const doc = editorSession.activeId;
  const tree = binder.tree;
  const at = doc && tree ? locate(tree, doc) : null;
  if (!doc || !at || at.inTrash || at.node.kind !== 'doc') return { doc: null, range: null, chapter: null, part: null };
  const root = tree!.manuscript.id;
  const chapter = at.parent && at.parent.id !== root ? at.parent : null;
  const up = chapter ? locate(tree!, chapter.id) : null;
  const part = up?.parent && up.parent.id !== root ? up.parent : null;
  let range: AiRange | null = null;
  const sel = view?.state.selection.main;
  if (view && sel && !sel.empty) {
    const start = view.state.sliceDoc(0, sel.from).length;
    range = { start, end: start + view.state.sliceDoc(sel.from, sel.to).length };
    onTrack(doc, view, sel.from, sel.to);
  }
  return { doc, range, chapter, part };
}

interface PlaceOptions {
  task: PanelTask;
  doc: string;
  baseHash: string;
  items: AiPlaceItem[];
  sent: { doc: string; range: AiRange } | null;
  tracked: TrackedSelection | null;
  isActive: () => boolean;
}

export async function placeTaskItems(opts: PlaceOptions): Promise<{ rows: ResultRow[]; restoredVersion: boolean | null }> {
  const { task, doc, baseHash, items, sent, tracked, isActive } = opts;
  if (!items.length) return { rows: [], restoredVersion: null };
  const kind = task === 'edit' ? 'edit' : task === 'feedback' ? 'feedback' : 'continuity';
  try {
    await composed();
    const placed = await editorSession.rewriting(async () => {
      if (!isActive()) return null;
      const entry = editorSession.docs[doc];
      const body = entry && !entry.dirty ? editorSession.bodyOf(doc) : undefined;
      const scoped = sent?.doc === doc ? sent.range : null;
      const live = scoped ? liveTrackedRange(tracked) : null;
      let hash = baseHash;
      let range: AiRange | null = scoped;
      let end: number | null = null;
      if (entry && body !== undefined && (!scoped || (live && tracked?.doc === doc))) {
        hash = entry.hash;
        range = live;
        end = live ? live.end : body.length;
      }
      const send = end === null ? items : items.map((i) => (i.kind === 'note' && !i.anchor && i.at !== null ? { ...i, at: end } : i));
      const res = await aiIpc.aiPlace(doc, hash, send, ta(VERSION_TITLE[kind]), range);
      await composed();
      if (res.change) await editorSession.applyChanges([res.change]);
      return res;
    });
    if (!placed) return { rows: [], restoredVersion: null };
    const restoredVersion = placed.items.some((i) => i.outcome === 'placed') ? !!placed.version : null;
    const rows = placed.items.map((i) => {
      const item = items[i.index];
      return item?.kind === 'edit'
        ? { outcome: i.outcome, text: item.old, replacement: item.new }
        : { outcome: i.outcome, text: item?.anchor ?? item?.text ?? '' };
    });
    return { rows, restoredVersion };
  } catch (e) {
    ui.report(e);
    return { rows: [], restoredVersion: null };
  }
}
