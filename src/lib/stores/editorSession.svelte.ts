import { EditorState, Prec, Transaction, type Extension, type TransactionSpec } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { ipc, type DocChange, type ExternalChange } from '../ipc';
import { applyEditorMode, editorExtensions, emptyState } from '../editor/setup';
import { HeldSceneInput, replaySceneInput } from '../editor/heldSceneInput';
import { ui } from './ui.svelte';
import { isMobileOs } from '../platform';
import { later } from '../timers';
import type { SyncSaveStamp } from '../ipc/types/SyncSaveStamp';
import { applySaveFailure, applySessionChanges, applyWrittenDoc, AUTOSAVE_MAX_MS, AUTOSAVE_MS, buildRebaseSpec, buildReplaceBodySpec, computeSelectionOffsets, createDocState, DISCARD_WINDOW_MS, dispatchDocSelection, fromDisk, handleExternalChange, notifyCloseRefused, SAVE_HINT, saveErrorOf, saveRecoveryCopy, SECURE_MS, sleep, toastWriteConflict, UNSAVED_AFTER, type DocEntry, type SyncSessionHost } from './editorSessionHelpers';

export { AUTOSAVE_MAX_MS, AUTOSAVE_MS, DISCARD_WINDOW_MS, SAVE_HINT, saveErrorOf, SECURE_MS, UNSAVED_AFTER };

export class EditorSession {
  syncSave = $state.raw<SyncSaveStamp | null>(null);
  activeId = $state<string | null>(null);
  docs = $state<Record<string, DocEntry>>({});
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
    if (state) this.#states.set(id, state.update(spec).state);
  }

  detach(view: EditorView): void {
    if (this.#view !== view) return;
    this.cancelHeldInput();
    this.#stashActive();
    this.#view = null;
  }

  focus(): void {
    if (this.activeId) this.#view?.focus();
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

  isOpen(id: string): boolean {
    return id in this.docs;
  }

  get openingId(): string | null {
    return this.#openingId;
  }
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

  async #revalidate(id: string): Promise<void> {
    const before = this.docs[id];
    let read;
    try {
      read = await ipc.docRead(id);
    } catch (e) {
      console.warn('[kalem] revalidate', id, e);
      return;
    }
    const entry = this.docs[id];
    if (!entry || entry !== before || entry.dirty || entry.orphan || read.hash === entry.hash) return;
    this.#replaceBody(id, read.body);
    this.#base.set(id, read.body);
    entry.hash = read.hash;
    entry.title = read.meta.title;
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

  async secure(ids: string[] = Object.keys(this.docs), ms = SECURE_MS): Promise<string[]> {
    const unsafe = () => ids.filter((id) => !this.#isSafe(id));
    const deadline = Date.now() + ms;
    for (let wait = 200; ; wait *= 2) {
      const todo = unsafe().filter((id) => !this.docs[id].orphan);
      await Promise.all(todo.map((id) => this.flush(id, { force: true })));
      const left = deadline - Date.now();
      if (!unsafe().some((id) => !this.docs[id].orphan) || left <= 0) break;
      await sleep(Math.min(wait, left));
    }
    const still: string[] = [];
    for (const id of unsafe()) if (!(await this.#recover(id))) still.push(id);
    return still;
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

  async flush(id: string, { force = false } = {}): Promise<void> {
    const running = this.#inflight.get(id);
    if (running) {
      await running;
      return this.flush(id, { force });
    }
    const entry = this.docs[id];
    if (!entry?.dirty || entry.orphan) return;
    if (!force && this.#isComposing(id)) {
      if (isMobileOs()) this.#scheduleComposingRetry(id);
      return;
    }
    if (!force && this.#paused) return;
    this.#clearTimer(id);
    const write = this.#write(id).finally(() => this.#inflight.delete(id));
    this.#inflight.set(id, write);
    await write;
  }

  async flushAll(opts: { force?: boolean } = {}): Promise<void> {
    await Promise.all(Object.keys(this.docs).map((id) => this.flush(id, opts)));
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

  async #write(id: string, attempt = 0): Promise<void> {
    const entry = this.docs[id];
    const body = this.bodyOf(id);
    if (!entry || body === undefined) return;
    entry.save = 'saving';
    this.#dirtySince.delete(id);
    let res;
    try {
      res = await ipc.docWrite(id, body, entry.hash);
    } catch (e) {
      if (this.docs[id]) this.#failed(entry, e);
      return;
    }
    if (this.docs[id] !== entry) return;
    switch (res.kind) {
      case 'written':
        applyWrittenDoc(entry, id, res, this.syncSave, (s) => (this.syncSave = s), () => this.#base.set(id, body), this.#saved, () => this.bodyOf(id) === body, () => this.schedule(id));
        return;
      case 'busy':
        this.#failed(entry, null);
        return;
      case 'conflict':
        entry.hash = res.theirs_hash;
        toastWriteConflict(res.saved_to);
        if (attempt === 0) return this.#write(id, 1);
        this.#failed(entry, null);
        return;
    }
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

  async dropGone(exists: (id: string) => boolean): Promise<void> {
    for (const id of Object.keys(this.docs)) {
      if (exists(id)) continue;
      const entry = this.docs[id];
      const base = this.#base.get(id);
      if (entry.dirty && this.bodyOf(id) !== base) await this.#recover(id);
      this.close(id, { discard: true });
    }
  }

  async select(id: string, from: number, to: number, opts?: { origin?: 'search'; shouldApply?: () => boolean }): Promise<void> {
    let selected = false;
    const select = () => {
      if (opts?.shouldApply && !opts.shouldApply()) return;
      this.#selectRange(id, from, to, opts?.origin);
      selected = true;
    };
    await this.#requestOpen(id, true, select, opts?.shouldApply);
    if (opts?.shouldApply && !opts.shouldApply()) return;
    if (!selected) select();
    if (this.activeId === id) this.#view?.focus();
  }

  clearSearchSelection(): void {
    const owned = this.#searchSelection;
    this.#searchSelection = null;
    if (!owned || owned.id !== this.activeId || !this.#view) return;
    const sel = this.#view.state.selection.main;
    if (sel.from === owned.from && sel.to === owned.to) {
      this.#view.dispatch({
        selection: { anchor: owned.from, head: owned.from },
        annotations: Transaction.userEvent.of('select.search'),
      });
    }
  }

  #selectRange(id: string, from: number, to: number, origin?: 'search'): void {
    if (this.activeId !== id || !this.#view) return;
    const { anchor, head } = computeSelectionOffsets(this.bodyOf(id) ?? '', this.#view.state.doc.length, from, to);
    this.#searchSelection = origin === 'search' ? { id, from: anchor, to: head } : null;
    dispatchDocSelection(this.#view, anchor, head, origin);
  }

  #replaceBody(id: string, body: string, undoable = false): void {
    const state = this.stateOf(id);
    if (!state) return;
    const spec = buildReplaceBodySpec(state, body, undoable);
    if (spec === 'recreate') {
      const fresh = this.#createState(id, body);
      if (id === this.activeId && this.#view) this.#show(fresh);
      else this.#states.set(id, fresh);
      return;
    }
    if (spec) this.update(id, spec);
  }

  #stashActive(): void {
    if (this.activeId && this.#view && this.#states.has(this.activeId)) {
      this.#states.set(this.activeId, this.#view.state);
    }
  }

  #clearTimer(id: string): void {
    this.#timers.get(id)?.();
    this.#timers.delete(id);
  }

  reset(): void {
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
