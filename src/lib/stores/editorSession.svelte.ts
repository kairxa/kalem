import { tick } from 'svelte';
import { EditorState, Prec, Transaction, type Extension, type TransactionSpec } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { ipc, type DocChange, type ExternalChange } from '../ipc';
import { applyEditorMode, editorExtensions, emptyState } from '../editor/setup';
import { HeldSceneInput, replaySceneInput } from '../editor/heldSceneInput';
import { ui } from './ui.svelte';
import { deskDock } from './deskDock.svelte';
import { isMobileOs } from '../platform';
import { later } from '../timers';
import { isDestructiveBlocked } from './sketchFlush';
import type { SyncSaveStamp } from '../ipc/types/SyncSaveStamp';
import { applySaveFailure, applySessionChanges, AUTOSAVE_MAX_MS, AUTOSAVE_MS, buildRebaseSpec, clearDeferredDiskUpdates, computeSelectionOffsets, createDocState, DISCARD_WINDOW_MS, dispatchDocSelection, fromDisk, handleExternalChange, notifyCloseRefused, SAVE_HINT, saveErrorOf, saveRecoveryCopy, SECURE_MS, UNSAVED_AFTER, type DocEntry, type SyncSessionHost } from './editorSessionHelpers';
import { adoptDiskBodyOnHost, clearOwnedSearchSelection, collectPinnedRoughs, dropGoneDocs, replaceBodyOnHost, revalidateLoadedDoc, runAtomicDocEdit, secureDocs, writeDocAttempt } from './editorSessionExtra';
export { AUTOSAVE_MAX_MS, AUTOSAVE_MS, DISCARD_WINDOW_MS, SAVE_HINT, saveErrorOf, SECURE_MS, UNSAVED_AFTER };
export class EditorSession {
  syncSave = $state.raw<SyncSaveStamp | null>(null);
  activeId = $state<string | null>(null);
  docs = $state<Record<string, DocEntry>>({});
  docRev = $state(0);
  composing = false;

  #states = new Map<string, EditorState>();
  #view: EditorView | null = null;
  #timers = new Map<string, () => void>();
  #inflight = new Map<string, Promise<void>>();
  #dirtySince = new Map<string, number>();
  #recovered = new Map<string, string>();
  #base = new Map<string, string>();
  #pending = new Map<string, number>();
  #openToken = 0;
  #heldInput: HeldSceneInput | undefined;
  #holdEditorInput = Prec.highest(EditorView.inputHandler.of((_view, from, to, text) =>
    this.#heldInput?.holdEditorChange(from, to, text) ?? false));
  #discardUntil = 0;
  #paused = 0;
  #saved = new Set<(id: string) => void>();
  #extensions: (id: string) => Extension = () => editorExtensions();
  #searchSelection: { id: string; from: number; to: number } | null = null;

  get active(): DocEntry | null {
    return this.activeId ? (this.docs[this.activeId] ?? null) : null;
  }

  get isPaused(): boolean {
    return this.#paused > 0;
  }

  pinnedRoughs(): string[] {
    return collectPinnedRoughs(this.#states, this.activeId, this.#view);
  }

  edit(id: string, buildSpec: (state: EditorState) => TransactionSpec | null, isCurrent: () => boolean): Promise<boolean> {
    return runAtomicDocEdit({
      isPaused: () => this.isPaused,
      hasState: (docId) => this.stateOf(docId) !== undefined,
      installLoaded: (docId, body, title, hash) => {
        this.#states.set(docId, this.#createState(docId, body));
        this.#base.set(docId, body);
        this.docs[docId] = { id: docId, title, hash, dirty: false, failures: 0, save: 'saved', error: null, orphan: false };
      },
      stateOf: (docId) => this.stateOf(docId),
      dispatch: (docId, spec) => {
        if (docId === this.activeId && this.#view) this.#view.dispatch(spec);
        else { const st = this.#states.get(docId); if (st) { this.#states.set(docId, st.update(spec).state); this.markDirty(docId); } }
        this.docRev++;
      },
    }, id, buildSpec, isCurrent);
  }

  configure(extensions: (id: string) => Extension): void {
    this.#extensions = extensions;
  }

  attach(view: EditorView): void {
    this.#view = view;
    const state = this.activeId ? this.#states.get(this.activeId) : undefined;
    if (state) this.#show(state);
    else view.setState(emptyState());
  }

  #show(state: EditorState): void {
    if (!this.#view) return;
    this.#view.setState(state);
    applyEditorMode(this.#view);
    this.docRev++;
    const id = this.activeId;
    if (id) for (const fn of this.#shown) fn(id);
  }

  onShow(fn: (id: string) => void): () => void {
    this.#shown.add(fn);
    return () => this.#shown.delete(fn);
  }
  #shown = new Set<(id: string) => void>();

  get view(): EditorView | null {
    return this.#view;
  }

  update(id: string, spec: TransactionSpec): void {
    if (id === this.activeId && this.#view) {
      this.#view.dispatch(spec);
      return;
    }
    const state = this.#states.get(id);
    if (state) {
      this.#states.set(id, state.update(spec).state);
      this.docRev++;
    }
  }

  detach(view: EditorView): void {
    if (this.#view !== view) return;
    this.cancelHeldInput();
    this.#stashActive();
    this.#view = null;
  }

  focus(): void {
    if (!this.activeId) return;
    if (ui.comicFocusBoard?.()) return;
    this.#view?.focus();
  }

  stateOf(id: string): EditorState | undefined {
    if (id === this.activeId && this.#view) return this.#view.state;
    return this.#states.get(id);
  }

  updateCached(fn: (state: EditorState) => EditorState): void {
    for (const [id, state] of this.#states) {
      if (id === this.activeId && this.#view) continue;
      this.#states.set(id, fn(state));
    }
  }

  bodyOf(id: string): string | undefined {
    return this.stateOf(id)?.sliceDoc();
  }

  #createState(id: string, body: string): EditorState {
    return createDocState(body, this.#extensions(id), this.#holdEditorInput);
  }

  isOpen(id: string): boolean { return id in this.docs; }
  get openingId(): string | null { return this.#openingId; }
  get openSeq(): number { return this.#openToken; }
  #openingId: string | null = null;

  cancelHeldInput(): void {
    this.#heldInput?.cancel();
    this.#heldInput = undefined;
  }

  holdInputForCreation(): { current: () => boolean; release: () => void } {
    this.#beginHeldInput();
    const token = ++this.#openToken;
    this.#openingId = null;
    const current = () => token === this.#openToken;
    return { current, release: () => { if (current()) this.cancelHeldInput(); } };
  }

  #beginHeldInput(): void {
    if (this.#view && !this.#heldInput?.retarget()) this.#heldInput = new HeldSceneInput(this.#view);
  }

  open(id: string, { holdInput = false, shouldApply }: { holdInput?: boolean; shouldApply?: () => boolean } = {}): Promise<void> {
    return this.#requestOpen(id, holdInput, undefined, shouldApply);
  }

  #requestOpen(id: string, holdInput: boolean, select?: () => void, shouldApply?: () => boolean): Promise<void> {
    if (isDestructiveBlocked(id)) return Promise.resolve();
    deskDock.closeChapterFlowIfOpen();
    if (id === this.activeId) {
      this.#openToken++;
      this.#pending.clear();
      this.#openingId = null;
      this.cancelHeldInput();
      return Promise.resolve();
    }
    if (!holdInput) this.cancelHeldInput();
    else if (!this.#states.has(id)) this.#beginHeldInput();
    else this.#heldInput?.retarget();
    const token = ++this.#openToken;
    this.#openingId = id;
    const opened = this.#open(id, token, select, shouldApply);
    const clear = () => {
      if (token !== this.#openToken) return;
      this.#openingId = null;
      this.cancelHeldInput();
    };
    opened.then(clear, clear);
    return opened;
  }

  async #open(id: string, token: number, select?: () => void, shouldApply?: () => boolean): Promise<void> {
    let revalidate = false;
    if (!this.#states.has(id)) {
      this.#pending.set(id, token);
      let read;
      try {
        read = await ipc.docRead(id);
      } catch (e) {
        if (this.#pending.get(id) === token) this.#pending.delete(id);
        if (token === this.#openToken) {
          this.cancelHeldInput();
          ui.report(e);
        }
        return;
      }
      if (this.#pending.get(id) !== token) return;
      this.#pending.delete(id);
      if (!this.#states.has(id)) {
        this.#states.set(id, this.#createState(id, read.body));
        this.#base.set(id, read.body);
        this.docs[id] = { id, title: read.meta.title, hash: read.hash, dirty: false, failures: 0, save: 'saved', error: null, orphan: false };
      }
    } else {
      revalidate = !this.docs[id]?.dirty;
    }
    if (token !== this.#openToken || (shouldApply && !shouldApply())) return;
    const prev = this.activeId;
    this.#stashActive();
    const edits = this.#heldInput?.finish();
    this.#heldInput = undefined;
    this.activeId = id;
    this.#show(this.#states.get(id)!);
    if (edits?.length && this.#view) {
      select?.();
      replaySceneInput(this.#view, edits);
    }
    if (prev) void this.flush(prev);
    if (revalidate) await this.#revalidate(id);
  }

  #revalidate(id: string): Promise<void> {
    return revalidateLoadedDoc(id, (k) => this.docs[k], (k, b) => this.#replaceBody(k, b), (k, b) => void this.#base.set(k, b));
  }

  close(id: string, { discard = false } = {}): boolean {
    if (!discard && !this.#isSafe(id)) return false;
    if (this.#openingId === id) this.cancelHeldInput();
    this.#pending.delete(id);
    this.#clearTimer(id);
    this.#dirtySince.delete(id);
    this.#recovered.delete(id);
    this.#base.delete(id);
    this.#states.delete(id);
    delete this.docs[id];
    if (this.activeId === id) {
      this.activeId = null;
      this.#view?.setState(emptyState());
    }
    return true;
  }

  async closeAll(opts: { allowDiscard?: boolean; onCloseRefused?: (message: string) => void } = {}): Promise<boolean> {
    const allowDiscard = opts.allowDiscard ?? true;
    const unsafe = await this.secure();
    if (unsafe.length && (!allowDiscard || Date.now() > this.#discardUntil)) {
      const until = notifyCloseRefused(unsafe, this.docs, allowDiscard, opts.onCloseRefused);
      if (until !== null) this.#discardUntil = until;
      return false;
    }
    this.#discardUntil = 0;
    this.cancelHeldInput();
    this.#pending.clear();
    for (const id of Object.keys(this.docs)) this.close(id, { discard: true });
    return true;
  }

  secure(ids: string[] = Object.keys(this.docs), ms = SECURE_MS): Promise<string[]> {
    return secureDocs(
      ids,
      ms,
      (id) => this.#isSafe(id),
      (id) => !!this.docs[id]?.orphan,
      (id) => this.flush(id, { force: true }),
      (id) => this.#recover(id),
    );
  }

  #isSafe(id: string): boolean {
    const entry = this.docs[id];
    if (!entry?.dirty) return true;
    const saved = this.#recovered.get(id);
    return saved !== undefined && saved === this.bodyOf(id);
  }

  async #recover(id: string): Promise<string | null> {
    const entry = this.docs[id];
    const body = this.bodyOf(id);
    if (!entry || body === undefined) return null;
    const path = await saveRecoveryCopy(id, entry.title, body);
    if (path !== null) this.#recovered.set(id, body);
    return path;
  }

  setTitle(id: string, title: string): void {
    const entry = this.docs[id];
    if (entry) entry.title = title;
  }

  revive(id: string): void {
    const entry = this.docs[id];
    if (!entry?.orphan) return;
    entry.orphan = false;
    entry.failures = 0;
    entry.error = null;
    if (entry.dirty) this.schedule(id);
  }

  onSaved(fn: (id: string) => void): () => void {
    this.#saved.add(fn);
    return () => this.#saved.delete(fn);
  }

  onTransactions(trs: readonly Transaction[]): void {
    const id = this.activeId;
    if (trs.some((tr) => (tr.selection || tr.docChanged) && !tr.isUserEvent('select.search'))) {
      this.#searchSelection = null;
    }
    if (id && trs.some((tr) => tr.docChanged && !tr.annotation(fromDisk))) this.markDirty(id);
    if (trs.some((tr) => tr.docChanged)) this.docRev++;
  }

  markDirty(id: string): void {
    const entry = this.docs[id];
    if (!entry) return;
    entry.dirty = true;
    if (entry.save !== 'unsaved') entry.save = 'dirty';
    if (!this.#dirtySince.has(id)) this.#dirtySince.set(id, Date.now());
    this.schedule(id);
  }

  schedule(id: string, ms = AUTOSAVE_MS, retry = false): void {
    const since = this.#dirtySince.get(id);
    const delay = retry || since === undefined ? ms : Math.max(0, Math.min(ms, since + AUTOSAVE_MAX_MS - Date.now()));
    this.#clearTimer(id);
    this.#timers.set(
      id,
      later(retry ? 'editor.saveRetry' : 'editor.autosave', delay, () => {
        this.#timers.delete(id);
        void this.flush(id);
      }),
    );
  }

  setComposing(on: boolean): void {
    this.composing = on;
    if (!on && this.activeId && this.docs[this.activeId]?.dirty) this.schedule(this.activeId);
  }

  #isComposing(id: string): boolean {
    if (id !== this.activeId) return false;
    if (isMobileOs()) return !!this.#view?.composing;
    return this.composing || !!this.#view?.composing;
  }

  #scheduleComposingRetry(id: string): void {
    this.#clearTimer(id);
    this.#timers.set(
      id,
      later('editor.composingRetry', 400, () => {
        this.#timers.delete(id);
        void this.flush(id);
      }),
    );
  }

  async flush(id: string, { force = false } = {}): Promise<boolean> {
    const running = this.#inflight.get(id);
    if (running) {
      await running;
      return this.flush(id, { force });
    }
    const entry = this.docs[id];
    if (!entry) return true;
    if (entry.orphan) return false;
    if (!entry.dirty) return true;
    if (!force && this.#isComposing(id)) {
      if (isMobileOs()) this.#scheduleComposingRetry(id);
      return false;
    }
    if (!force && this.#paused) return false;
    this.#clearTimer(id);
    const write = this.#write(id).finally(() => this.#inflight.delete(id));
    this.#inflight.set(id, write);
    await write;
    const after = this.docs[id];
    return after === entry && !after.dirty && !after.orphan;
  }

  async flushAll(opts: { force?: boolean } = {}): Promise<boolean> {
    const results = await Promise.all(Object.keys(this.docs).map((id) => this.flush(id, opts)));
    return results.every(Boolean);
  }

  async rewriting<T>(fn: () => Promise<T>): Promise<T> {
    await this.flushAll();
    this.#paused++;
    try {
      return await fn();
    } finally {
      this.#paused--;
      if (!this.#paused) {
        for (const [id, entry] of Object.entries(this.docs)) if (entry.dirty && !entry.orphan) this.schedule(id);
      }
    }
  }

  #write(id: string): Promise<void> {
    return writeDocAttempt({
      docs: this.docs, bodyOf: (k) => this.bodyOf(k), clearDirtySince: (k) => void this.#dirtySince.delete(k),
      setBase: (k, b) => void this.#base.set(k, b), getSyncSave: () => this.syncSave,
      setSyncSave: (s) => void (this.syncSave = s), saved: this.#saved, schedule: (k) => this.schedule(k),
      failed: (e, err) => this.#failed(e, err),
    }, id);
  }

  #failed(entry: DocEntry, error: unknown): void {
    applySaveFailure(entry, error, (id, ms, retry) => this.schedule(id, ms, retry));
  }

  #syncHost(): SyncSessionHost {
    return {
      docOf: (id) => this.docs[id],
      bodyOf: (id) => this.bodyOf(id),
      close: (id) => this.close(id),
      clearTimer: (id) => this.#clearTimer(id),
      recover: (id) => this.#recover(id),
      replaceBody: (id, body, undoable) => this.#replaceBody(id, body, undoable),
      setBase: (id, body) => void this.#base.set(id, body),
      getBase: (id) => this.#base.get(id),
      waitInflight: (id) => this.#inflight.get(id),
      rebase: (id, base, disk) => this.#rebase(id, base, disk),
      markDirtyNow: (id) => {
        this.#dirtySince.set(id, Date.now());
        this.schedule(id);
      },
      clearDirtySince: (id) => void this.#dirtySince.delete(id),
    };
  }

  external(change: ExternalChange): Promise<void> {
    return handleExternalChange(this.#syncHost(), change);
  }

  applyChanges(changes: readonly DocChange[]): Promise<void> {
    return applySessionChanges(this.#syncHost(), changes);
  }

  rebased(id: string, body: string, hash: string): void {
    const e = this.docs[id];
    if (!e) return;
    this.#base.set(id, body);
    e.hash = hash;
    e.dirty = this.bodyOf(id) !== body;
    e.save = e.dirty ? 'dirty' : 'saved';
  }

  #rebase(id: string, base: string, disk: string): boolean {
    const state = this.stateOf(id);
    const spec = state ? buildRebaseSpec(state, base, disk) : null;
    if (!spec) return false;
    this.update(id, spec);
    return true;
  }

  dropGone(exists: (id: string) => boolean): Promise<void> {
    return dropGoneDocs(this.docs, this.#base, exists, (id) => this.bodyOf(id), (id) => this.#recover(id), (id) => void this.close(id, { discard: true }));
  }

  async select(id: string, from: number, to: number, opts?: { origin?: 'search'; shouldApply?: () => boolean }): Promise<void> {
    const res = ui.revealComicScript(id);
    let selected = false;
    const select = () => {
      if (opts?.shouldApply && !opts.shouldApply()) return;
      this.#selectRange(id, from, to, opts?.origin);
      selected = true;
    };
    await this.#requestOpen(id, true, select, opts?.shouldApply);
    if (opts?.shouldApply && !opts.shouldApply()) {
      if (ui.comicScriptIntent === id) ui.comicScriptIntent = null;
      return;
    }
    const after = ui.comicExitToScript?.(id) ?? null;
    if (res === 'exited' || after === 'exited' || ui.comicScriptIntent === id) {
      await tick();
      this.#view?.requestMeasure();
    }
    if (after !== null && ui.comicScriptIntent === id) ui.comicScriptIntent = null;
    if (!selected) select();
    if (this.activeId === id) this.#view?.focus();
  }

  clearSearchSelection(): void {
    const owned = this.#searchSelection;
    this.#searchSelection = null;
    clearOwnedSearchSelection(owned, this.activeId, this.#view);
  }

  #selectRange(id: string, from: number, to: number, origin?: 'search'): void {
    if (this.activeId !== id || !this.#view) return;
    const { anchor, head } = computeSelectionOffsets(this.bodyOf(id) ?? '', this.#view.state.doc.length, from, to);
    this.#searchSelection = origin === 'search' ? { id, from: anchor, to: head } : null;
    dispatchDocSelection(this.#view, anchor, head, origin);
  }

  adoptDiskBody(id: string, body: string, hash: string, opts: { addToHistory?: boolean } = {}): void {
    adoptDiskBodyOnHost({ docs: this.docs, stateOf: (k) => this.stateOf(k), clearTimer: (k) => this.#clearTimer(k), clearDirtySince: (k) => void this.#dirtySince.delete(k), update: (k, s) => this.update(k, s), setBase: (k, b) => void this.#base.set(k, b), bumpRev: () => void this.docRev++ }, id, body, hash, opts.addToHistory ?? false);
  }

  #replaceBody(id: string, body: string, undoable = false): boolean {
    return replaceBodyOnHost({ stateOf: (k) => this.stateOf(k), createState: (k, b) => this.#createState(k, b), showOrStash: (k, st) => (k === this.activeId && this.#view ? this.#show(st) : void this.#states.set(k, st)), update: (k, s) => this.update(k, s), bumpRev: () => void this.docRev++ }, id, body, undoable);
  }

  #stashActive(): void {
    if (this.activeId && this.#view && this.#states.has(this.activeId)) this.#states.set(this.activeId, this.#view.state);
  }
  #clearTimer(id: string): void { this.#timers.get(id)?.(); this.#timers.delete(id); }

  reset(): void {
    clearDeferredDiskUpdates();
    for (const id of [...this.#timers.keys()]) this.#clearTimer(id);
    this.#openToken++;
    this.#pending.clear();
    this.#openingId = null;
    this.cancelHeldInput();
    this.#states.clear();
    this.#inflight.clear();
    this.#dirtySince.clear();
    this.#recovered.clear();
    this.#base.clear();
    this.#discardUntil = 0;
    this.#paused = 0;
    this.#searchSelection = null;
    this.docs = {};
    this.activeId = null;
    this.composing = false;
    if (this.#view) this.#view.setState(emptyState());
  }
}

export const editorSession = new EditorSession();
