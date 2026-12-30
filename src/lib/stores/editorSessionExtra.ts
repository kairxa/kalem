import { isolateHistory } from '@codemirror/commands';
import { Transaction, type EditorState, type TransactionSpec } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { ipc } from '../ipc';
import { pinnedRoughsField } from '../editor/extensions/comicMode';
import { isSceneOpFrozen, sceneOpAdoptAnnotation, setSceneOpFrozen } from '../editor/extensions/readAloudMark';
import { applyWrittenDoc, buildReplaceBodySpec, fromDisk, sleep, toastWriteConflict, type DocEntry } from './editorSessionHelpers';
import type { SyncSaveStamp } from '../ipc/types/SyncSaveStamp';
import { ui } from './ui.svelte';

export { setSceneOpFrozen };

export interface AdoptDiskHost {
  docs: Record<string, DocEntry>;
  stateOf: (id: string) => EditorState | undefined;
  clearTimer: (id: string) => void;
  clearDirtySince: (id: string) => void;
  update: (id: string, spec: TransactionSpec) => void;
  setBase: (id: string, body: string) => void;
  bumpRev: () => void;
}

export function adoptDiskBodyOnHost(
  host: AdoptDiskHost,
  id: string,
  body: string,
  hash: string,
  addToHistory = false,
): void {
  const entry = host.docs[id];
  const state = host.stateOf(id);
  if (!entry || !state) return;
  const spec = buildAdoptDiskBodySpec(state, body, addToHistory);
  if (spec) host.update(id, spec);
  host.clearTimer(id);
  host.clearDirtySince(id);
  host.setBase(id, body);
  entry.hash = hash;
  entry.dirty = false;
  entry.save = 'saved';
  host.bumpRev();
}

function buildAdoptDiskBodySpec(
  state: EditorState,
  body: string,
  addToHistory = false,
): TransactionSpec | null {
  const nextText = state.toText(body);
  if (state.doc.eq(nextText)) return null;
  const anns = [
    fromDisk.of(true),
    sceneOpAdoptAnnotation.of(true),
    Transaction.addToHistory.of(addToHistory),
    ...(addToHistory ? [isolateHistory.of('full')] : []),
  ];
  return {
    changes: { from: 0, to: state.doc.length, insert: nextText },
    annotations: anns,
  };
}

export interface ReplaceBodyHost {
  stateOf: (id: string) => EditorState | undefined;
  createState: (id: string, body: string) => EditorState;
  showOrStash: (id: string, state: EditorState) => void;
  update: (id: string, spec: TransactionSpec) => void;
  bumpRev: () => void;
}

export function replaceBodyOnHost(host: ReplaceBodyHost, id: string, body: string, undoable = false): boolean {
  if (isSceneOpFrozen()) return false;
  const state = host.stateOf(id);
  if (!state) return false;
  const spec = buildReplaceBodySpec(state, body, undoable);
  if (spec === 'recreate') {
    host.showOrStash(id, host.createState(id, body));
    host.bumpRev();
    return true;
  }
  if (spec) {
    host.update(id, spec);
    const after = host.stateOf(id);
    if (!after || !after.doc.eq(after.toText(body))) return false;
  }
  return true;
}

export function collectPinnedRoughs(
  states: Map<string, EditorState>,
  activeId: string | null,
  view: EditorView | null,
): string[] {
  const out = new Set<string>();
  const add = (st: EditorState | undefined) => {
    const set = st?.field(pinnedRoughsField, false);
    if (set) for (const p of set) out.add(p);
  };
  for (const [id, st] of states) {
    add(id === activeId && view ? view.state : st);
  }
  if (view) add(view.state);
  return [...out];
}

export interface AtomicEditHost {
  isPaused: () => boolean;
  hasState: (id: string) => boolean;
  installLoaded: (id: string, body: string, title: string, hash: string) => void;
  stateOf: (id: string) => EditorState | undefined;
  dispatch: (id: string, spec: TransactionSpec) => void;
}

export async function runAtomicDocEdit(
  host: AtomicEditHost,
  id: string,
  buildSpec: (state: EditorState) => TransactionSpec | null,
  isCurrent: () => boolean,
): Promise<boolean> {
  if (!isCurrent() || host.isPaused()) return false;
  if (!host.hasState(id)) {
    let read;
    try {
      read = await ipc.docRead(id);
    } catch (e) {
      ui.report(e);
      return false;
    }
    if (!isCurrent() || host.isPaused()) return false;
    if (!host.hasState(id)) host.installLoaded(id, read.body, read.meta.title, read.hash);
  }
  if (!isCurrent() || host.isPaused() || !host.hasState(id)) return false;
  const state = host.stateOf(id);
  if (!state) return false;
  const spec = buildSpec(state);
  if (!spec) return false;
  const ann = spec.annotations;
  const mergedAnn = ann === undefined
    ? isolateHistory.of('full')
    : Array.isArray(ann)
      ? [...ann, isolateHistory.of('full')]
      : [ann, isolateHistory.of('full')];
  host.dispatch(id, { ...spec, annotations: mergedAnn });
  return true;
}

export async function revalidateLoadedDoc(
  id: string,
  docOf: (id: string) => DocEntry | undefined,
  replaceBody: (id: string, body: string) => void,
  setBase: (id: string, body: string) => void,
): Promise<void> {
  const before = docOf(id);
  let read;
  try {
    read = await ipc.docRead(id);
  } catch (e) {
    console.warn('[kalem] revalidate', id, e);
    return;
  }
  const entry = docOf(id);
  if (!entry || entry !== before || entry.dirty || entry.orphan || read.hash === entry.hash) return;
  replaceBody(id, read.body);
  setBase(id, read.body);
  entry.hash = read.hash;
  entry.title = read.meta.title;
}

export async function secureDocs(
  ids: string[],
  ms: number,
  isSafe: (id: string) => boolean,
  isOrphan: (id: string) => boolean,
  flush: (id: string) => Promise<boolean>,
  recover: (id: string) => Promise<string | null>,
): Promise<string[]> {
  const unsafe = () => ids.filter((id) => !isSafe(id));
  const deadline = Date.now() + ms;
  for (let wait = 200; ; wait *= 2) {
    const todo = unsafe().filter((id) => !isOrphan(id));
    await Promise.all(todo.map(flush));
    const left = deadline - Date.now();
    if (!unsafe().some((id) => !isOrphan(id)) || left <= 0) break;
    await sleep(Math.min(wait, left));
  }
  const still: string[] = [];
  for (const id of unsafe()) if (!(await recover(id))) still.push(id);
  return still;
}

export function clearOwnedSearchSelection(
  owned: { id: string; from: number; to: number } | null,
  activeId: string | null,
  view: EditorView | null,
): void {
  if (!owned || owned.id !== activeId || !view) return;
  const sel = view.state.selection.main;
  if (sel.from === owned.from && sel.to === owned.to) {
    view.dispatch({
      selection: { anchor: owned.from, head: owned.from },
      annotations: Transaction.userEvent.of('select.search'),
    });
  }
}

export async function dropGoneDocs(
  docs: Record<string, DocEntry>,
  base: Map<string, string>,
  exists: (id: string) => boolean,
  bodyOf: (id: string) => string | undefined,
  recover: (id: string) => Promise<string | null>,
  close: (id: string) => void,
): Promise<void> {
  for (const id of Object.keys(docs)) {
    if (exists(id)) continue;
    const entry = docs[id];
    if (entry.dirty && bodyOf(id) !== base.get(id)) await recover(id);
    close(id);
  }
}

export interface WriteHost {
  docs: Record<string, DocEntry>;
  bodyOf: (id: string) => string | undefined;
  clearDirtySince: (id: string) => void;
  setBase: (id: string, body: string) => void;
  getSyncSave: () => SyncSaveStamp | null;
  setSyncSave: (s: SyncSaveStamp | null) => void;
  saved: Set<(id: string) => void>;
  schedule: (id: string) => void;
  failed: (entry: DocEntry, error: unknown) => void;
}

export async function writeDocAttempt(host: WriteHost, id: string, attempt = 0): Promise<void> {
  const entry = host.docs[id];
  const body = host.bodyOf(id);
  if (!entry || body === undefined) return;
  entry.save = 'saving';
  host.clearDirtySince(id);
  let res;
  try {
    res = await ipc.docWrite(id, body, entry.hash);
  } catch (e) {
    if (host.docs[id]) host.failed(entry, e);
    return;
  }
  if (host.docs[id] !== entry) return;
  switch (res.kind) {
    case 'written':
      applyWrittenDoc(
        entry,
        id,
        res,
        host.getSyncSave(),
        host.setSyncSave,
        () => host.setBase(id, body),
        host.saved,
        () => host.bodyOf(id) === body,
        () => host.schedule(id),
      );
      return;
    case 'busy':
      host.failed(entry, null);
      return;
    case 'conflict':
      entry.hash = res.theirs_hash;
      toastWriteConflict(res.saved_to);
      if (attempt === 0) return writeDocAttempt(host, id, 1);
      host.failed(entry, null);
      return;
  }
}
