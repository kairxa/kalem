import { Annotation, ChangeSet, EditorState, Transaction, type Extension, type Text, type TransactionSpec } from '@codemirror/state';
import { isolateHistory } from '@codemirror/commands';
import { EditorView } from '@codemirror/view';
import { ipc, KalemError, type Counts, type DocChange, type ExternalChange } from '../ipc';
import type { SyncSaveStamp } from '../ipc/types/SyncSaveStamp';
import { t, type MessageKey } from '../i18n';
import { lineBreakOf, lineSeparatorFor } from '../editor/setup';
import { clampSelectionPastPrefixes } from '../editor/extensions/marks';
import { isSceneOpFrozen, onSceneOpUnfreeze } from '../editor/extensions/readAloudMark';
import { binder } from './binder.svelte';
import { stats } from './stats.svelte';
import { ui } from './ui.svelte';

export const AUTOSAVE_MS = 1000;
export const AUTOSAVE_MAX_MS = 2000;
export const UNSAVED_AFTER = 3;
const RETRY_MAX_MS = 30_000;
export const SECURE_MS = 3000;
export const DISCARD_WINDOW_MS = 10_000;

type SaveState = 'saved' | 'dirty' | 'saving' | 'unsaved';
type SaveError = 'locked' | 'disk_full' | 'permission' | 'missing' | 'other';

export interface DocEntry {
  id: string;
  title: string;
  hash: string;
  dirty: boolean;
  failures: number;
  save: SaveState;
  error: SaveError | null;
  orphan: boolean;
}

export const fromDisk = Annotation.define<boolean>();

type DocCountDeltaListener = (id: string, prev: Counts, next: Counts) => void;
const docCountDeltaListeners = new Set<DocCountDeltaListener>();

export function registerDocCountDeltaListener(fn: DocCountDeltaListener): () => void {
  docCountDeltaListeners.add(fn);
  return () => {
    docCountDeltaListeners.delete(fn);
  };
}

export const SAVE_HINT: Record<SaveError, MessageKey> = {
  locked: 'save.hint.locked',
  disk_full: 'save.hint.diskFull',
  permission: 'save.hint.permission',
  missing: 'save.hint.missing',
  other: 'save.hint.other',
};

export function saveErrorOf(e: unknown): SaveError {
  if (!(e instanceof KalemError)) return 'other';
  if (e.kind === 'busy') return 'locked';
  if (e.kind === 'not_found') return 'missing';
  if (e.kind !== 'io') return 'other';
  const m = e.message.toLowerCase();
  if (/os error (28|39|112)\b|no space|disk full|not enough space/.test(m)) return 'disk_full';
  if (/os error (1|5|13|30)\b|permission denied|access is denied|read-only/.test(m)) return 'permission';
  return 'other';
}

export const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

function minimalChange(a: string, b: string): { from: number; to: number; insert: string }[] {
  if (a === b) return [];
  let start = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start++;
  let endA = a.length;
  let endB = b.length;
  while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) {
    endA--;
    endB--;
  }
  return [{ from: start, to: endA, insert: b.slice(start, endB) }];
}

export function createDocState(body: string, baseExt: Extension, holdInputExt: Extension): EditorState {
  const state = EditorState.create({
    doc: body,
    extensions: [baseExt, lineSeparatorFor(body), holdInputExt],
  });
  const selection = clampSelectionPastPrefixes(state, true);
  return selection ? state.update({ selection, annotations: Transaction.addToHistory.of(false) }).state : state;
}

export function buildRebaseSpec(state: EditorState, base: string, disk: string): TransactionSpec | null {
  if (lineBreakOf(disk) !== state.lineBreak) return null;
  const a = state.toText(base).toString();
  const typed = ChangeSet.of(minimalChange(a, state.doc.toString()), a.length);
  const diskChange = ChangeSet.of(minimalChange(a, state.toText(disk).toString()), a.length);
  return {
    changes: diskChange.map(typed),
    annotations: [fromDisk.of(true), Transaction.addToHistory.of(true), isolateHistory.of('full')],
  };
}

function minimalTextChange(a: Text, b: Text): { from: number; to: number; insert: Text }[] {
  if (a.eq(b)) return [];
  const sa = a.toString();
  const sb = b.toString();
  let start = 0;
  while (start < sa.length && start < sb.length && sa[start] === sb[start]) start++;
  let endA = sa.length;
  let endB = sb.length;
  while (endA > start && endB > start && sa[endA - 1] === sb[endB - 1]) {
    endA--;
    endB--;
  }
  return [{ from: start, to: endA, insert: b.slice(start, endB) }];
}

export function buildReplaceBodySpec(state: EditorState, body: string, undoable: boolean): TransactionSpec | 'recreate' | null {
  if (lineBreakOf(body) !== state.lineBreak) return 'recreate';
  const nextText = state.toText(body);
  const changes = minimalTextChange(state.doc, nextText);
  if (!changes.length) return null;
  return {
    changes,
    annotations: [fromDisk.of(true), Transaction.addToHistory.of(undoable), ...(undoable ? [isolateHistory.of('full')] : [])],
  };
}

export function computeSelectionOffsets(
  raw: string,
  docLength: number,
  from: number,
  to: number,
): { anchor: number; head: number } {
  const pos = (offset: number) => {
    const before = raw.slice(0, offset);
    return Math.min(docLength, offset - (before.match(/\r\n/g)?.length ?? 0));
  };
  return { anchor: pos(from), head: pos(to) };
}

export function dispatchDocSelection(view: EditorView, anchor: number, head: number, origin?: 'search'): void {
  if (origin === 'search') {
    view.dispatch({
      selection: { anchor, head },
      effects: EditorView.scrollIntoView(anchor, { y: 'nearest', yMargin: 96 }),
      annotations: Transaction.userEvent.of('select.search'),
    });
  } else {
    view.dispatch({ selection: { anchor, head }, effects: EditorView.scrollIntoView(anchor, { y: 'center' }) });
  }
}

export function toastWriteConflict(savedTo: string): void {
  ui.toast(t('toast.conflict'), 'warn', {
    ms: 0,
    title: savedTo,
    action: {
      label: t('toast.conflictCompare'),
      run: () => ui.openConflict?.(savedTo.slice(savedTo.lastIndexOf('/') + 1)),
    },
  });
}

function toastExternalDirty(id: string, title: string): void {
  ui.toast(t('toast.externalDirty', { title }), 'warn', { key: `disk-dirty:${id}`, ms: 0 });
}

export function notifyCloseRefused(
  unsafe: readonly string[],
  docs: Record<string, DocEntry>,
  allowDiscard: boolean,
  onCloseRefused?: (message: string) => void,
): number | null {
  const titles = unsafe.map((id) => `“${docs[id]?.title ?? id}”`).join(', ');
  const message = t('toast.closeRefused', { titles });
  if (!allowDiscard) {
    onCloseRefused?.(message);
    return null;
  }
  ui.toast(`${message} ${t('toast.closeRefusedDiscard')}`, 'error', { key: 'close-refused', ms: DISCARD_WINDOW_MS });
  return Date.now() + DISCARD_WINDOW_MS;
}

export function applyWrittenDoc(
  entry: DocEntry,
  id: string,
  res: { hash: string; counts: Counts; sync_save?: SyncSaveStamp | null },
  currentSyncSave: SyncSaveStamp | null,
  setSyncSave: (stamp: SyncSaveStamp) => void,
  setBase: () => void,
  savedListeners: Iterable<(id: string) => void>,
  isUnchanged: () => boolean,
  reschedule: () => void,
): void {
  if (res.sync_save && (currentSyncSave?.instance !== res.sync_save.instance || res.sync_save.generation > currentSyncSave.generation)) {
    setSyncSave(res.sync_save);
  }
  entry.hash = res.hash;
  setBase();
  entry.failures = 0;
  const hit = binder.find(id);
  const prevCounts = hit && !hit.inTrash && hit.node.kind === 'doc' ? { ...hit.node.counts } : null;
  binder.setCounts(id, res.counts);
  if (prevCounts) {
    for (const fn of docCountDeltaListeners) fn(id, prevCounts, res.counts);
  }
  stats.refreshSoon();
  for (const fn of savedListeners) fn(id);
  if (entry.error) ui.dismissKey(`save:${id}`);
  entry.error = null;
  if (isUnchanged()) {
    entry.dirty = false;
    entry.save = 'saved';
  } else {
    entry.save = 'dirty';
    reschedule();
  }
}

export function applySaveFailure(
  entry: DocEntry,
  error: unknown,
  schedule: (id: string, ms: number, retry: boolean) => void,
): void {
  entry.failures += 1;
  if (error === null) {
    entry.error = 'locked';
    entry.save = entry.failures >= UNSAVED_AFTER ? 'unsaved' : 'dirty';
    schedule(entry.id, AUTOSAVE_MS, true);
    return;
  }
  const kind = saveErrorOf(error);
  console.warn('[kalem] save failed', entry.id, error);
  if (entry.error !== kind) {
    const reason = t(SAVE_HINT[kind]);
    ui.toast(t('toast.saveFailed', { title: entry.title, reason }), 'error', { key: `save:${entry.id}`, ms: 0 });
  }
  entry.error = kind;
  entry.save = 'unsaved';
  schedule(entry.id, Math.min(AUTOSAVE_MS * 2 ** (entry.failures - 1), RETRY_MAX_MS), true);
}

export async function saveRecoveryCopy(id: string, title: string, body: string): Promise<string | null> {
  try {
    const path = await ipc.recoverySave(id, title, body);
    ui.toast(t('toast.recovered', { title, path }), 'warn', { ms: 0 });
    return path;
  } catch (e) {
    console.warn('[kalem] recovery_save failed', id, e);
    return null;
  }
}

export interface SyncSessionHost {
  docOf(id: string): DocEntry | undefined;
  bodyOf(id: string): string | undefined;
  close(id: string): boolean;
  clearTimer(id: string): void;
  recover(id: string): Promise<string | null>;
  replaceBody(id: string, body: string, undoable?: boolean): boolean;
  setBase(id: string, body: string): void;
  getBase(id: string): string | undefined;
  waitInflight(id: string): Promise<void> | undefined;
  rebase(id: string, base: string, disk: string): boolean;
  markDirtyNow(id: string): void;
  clearDirtySince(id: string): void;
}

const deferredDiskTasks: (() => Promise<void>)[] = [];
let unfreezeUnsub: (() => void) | null = null;

function deferDiskTask(task: () => Promise<void>): void {
  deferredDiskTasks.push(task);
  if (!unfreezeUnsub) {
    unfreezeUnsub = onSceneOpUnfreeze(() => {
      const pending = deferredDiskTasks.splice(0);
      for (const fn of pending) void fn();
    });
  }
}

export function clearDeferredDiskUpdates(): void {
  deferredDiskTasks.length = 0;
}

export async function handleExternalChange(host: SyncSessionHost, change: ExternalChange): Promise<void> {
  if (change.kind === 'tree_changed') return;
  if (isSceneOpFrozen()) {
    deferDiskTask(() => handleExternalChange(host, change));
    return;
  }
  const entry = host.docOf(change.id);
  if (!entry) return;
  if (change.kind === 'doc_removed') {
    if (host.close(change.id)) return;
    entry.orphan = true;
    entry.error = 'missing';
    entry.save = 'unsaved';
    host.clearTimer(change.id);
    ui.dismissKey(`save:${change.id}`);
    await host.recover(change.id);
    return;
  }
  if (change.hash === entry.hash) return;
  if (entry.dirty) {
    toastExternalDirty(change.id, entry.title);
    return;
  }
  let read;
  try {
    read = await ipc.docRead(change.id);
  } catch (e) {
    if (host.docOf(change.id) === entry) ui.report(e);
    return;
  }
  if (isSceneOpFrozen()) {
    deferDiskTask(() => handleExternalChange(host, change));
    return;
  }
  const now = host.docOf(change.id);
  if (!now || now !== entry) return;
  if (now.dirty) {
    toastExternalDirty(change.id, now.title);
    return;
  }
  if (!host.replaceBody(change.id, read.body)) return;
  host.setBase(change.id, read.body);
  now.hash = read.hash;
  now.title = read.meta.title;
}

export async function applySessionChanges(host: SyncSessionHost, changes: readonly DocChange[]): Promise<void> {
  if (isSceneOpFrozen()) {
    deferDiskTask(() => applySessionChanges(host, changes));
    return;
  }
  for (const change of changes) {
    binder.setCounts(change.id, change.counts);
    const before = host.docOf(change.id);
    if (!before) continue;
    let read;
    try {
      read = await ipc.docRead(change.id);
    } catch (e) {
      if (host.docOf(change.id) === before) ui.report(e);
      continue;
    }
    if (host.docOf(change.id) !== before) continue;
    await host.waitInflight(change.id);
    if (isSceneOpFrozen()) {
      deferDiskTask(() => applySessionChanges(host, [change]));
      continue;
    }
    const entry = host.docOf(change.id);
    if (!entry || entry !== before) continue;
    const base = host.getBase(change.id);
    const typed = base !== undefined && host.bodyOf(change.id) !== base;
    if (typed && host.rebase(change.id, base, read.body)) {
      host.setBase(change.id, read.body);
      entry.hash = read.hash;
      entry.title = read.meta.title;
      entry.failures = 0;
      entry.error = null;
      entry.dirty = true;
      entry.save = 'dirty';
      host.markDirtyNow(change.id);
      continue;
    }
    if (!host.replaceBody(change.id, read.body, true)) continue;
    host.setBase(change.id, read.body);
    entry.hash = read.hash;
    entry.title = read.meta.title;
    entry.failures = 0;
    entry.error = null;
    host.clearTimer(change.id);
    host.clearDirtySince(change.id);
    entry.dirty = false;
    entry.save = 'saved';
  }
  if (changes.length) stats.refreshSoon();
}
