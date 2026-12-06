import { Annotation, ChangeSet, EditorState, Prec, Transaction, type Extension, type TransactionSpec } from '@codemirror/state';
import { isolateHistory } from '@codemirror/commands';
import { EditorView } from '@codemirror/view';
import { ipc, KalemError, type DocChange, type ExternalChange } from '../ipc';
import { t, type MessageKey } from '../i18n';
import { applyEditorMode, editorExtensions, emptyState, lineBreakOf, lineSeparatorFor } from '../editor/setup';
import { clampSelectionPastPrefixes } from '../editor/extensions/marks';
import { HeldSceneInput, replaySceneInput } from '../editor/heldSceneInput';
import { binder } from './binder.svelte';
import { stats } from './stats.svelte';
import { ui } from './ui.svelte';
import { isMobileOs } from '../platform';
import { later } from '../timers';
import type { SyncSaveStamp } from '../ipc/types/SyncSaveStamp';

export const AUTOSAVE_MS = 1000;
export const AUTOSAVE_MAX_MS = 2000;
export const UNSAVED_AFTER = 3;
const RETRY_MAX_MS = 30_000;
export const SECURE_MS = 3000;
export const DISCARD_WINDOW_MS = 10_000;

type SaveState = 'saved' | 'dirty' | 'saving' | 'unsaved';
export type SaveError = 'locked' | 'disk_full' | 'permission' | 'missing' | 'other';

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

const fromDisk = Annotation.define<boolean>();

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

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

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
    const state = EditorState.create({
      doc: body,
      extensions: [
        this.#extensions(id),
        lineSeparatorFor(body),
        this.#holdEditorInput,
      ],
    });
    const selection = clampSelectionPastPrefixes(state, true);
    return selection ? state.update({ selection, annotations: Transaction.addToHistory.of(false) }).state : state;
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
      const titles = unsafe.map((id) => `“${this.docs[id]?.title ?? id}”`).join(', ');
      const message = t('toast.closeRefused', { titles });
      if (!allowDiscard) {
        opts.onCloseRefused?.(message);
        return false;
      }
      this.#discardUntil = Date.now() + DISCARD_WINDOW_MS;
      ui.toast(`${message} ${t('toast.closeRefusedDiscard')}`, 'error', { key: 'close-refused', ms: DISCARD_WINDOW_MS });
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
    try {
      const path = await ipc.recoverySave(id, entry.title, body);
      this.#recovered.set(id, body);
      ui.toast(t('toast.recovered', { title: entry.title, path }), 'warn', { ms: 0 });
      return path;
    } catch (e) {
      console.warn('[kalem] recovery_save failed', id, e);
      return null;
    }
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
        if (res.sync_save && (this.syncSave?.instance !== res.sync_save.instance ||
          res.sync_save.generation > this.syncSave.generation)) this.syncSave = res.sync_save;
        entry.hash = res.hash;
        this.#base.set(id, body);
        entry.failures = 0;
        binder.setCounts(id, res.counts);
        stats.refreshSoon();
        for (const fn of this.#saved) fn(id);
        if (entry.error) ui.dismissKey(`save:${id}`);
        entry.error = null;
        if (this.bodyOf(id) === body) {
          entry.dirty = false;
          entry.save = 'saved';
        } else {
          entry.save = 'dirty';
          this.schedule(id);
        }
        return;
      case 'busy':
        this.#failed(entry, null);
        return;
      case 'conflict':
        entry.hash = res.theirs_hash;
        ui.toast(t('toast.conflict'), 'warn', {
          ms: 0,
          title: res.saved_to,
          action: { label: t('toast.conflictCompare'), run: () => ui.openConflict?.(res.saved_to.slice(res.saved_to.lastIndexOf('/') + 1)) },
        });
        if (attempt === 0) return this.#write(id, 1);
        this.#failed(entry, null);
        return;
    }
  }

  #failed(entry: DocEntry, error: unknown): void {
    entry.failures += 1;
    if (error === null) {
      entry.error = 'locked';
      entry.save = entry.failures >= UNSAVED_AFTER ? 'unsaved' : 'dirty';
      this.schedule(entry.id, AUTOSAVE_MS, true);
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
    this.schedule(entry.id, Math.min(AUTOSAVE_MS * 2 ** (entry.failures - 1), RETRY_MAX_MS), true);
  }

  async external(change: ExternalChange): Promise<void> {
    if (change.kind === 'tree_changed') return;
    const entry = this.docs[change.id];
    if (!entry) return;
    if (change.kind === 'doc_removed') {
      if (this.close(change.id)) return;
      entry.orphan = true;
      entry.error = 'missing';
      entry.save = 'unsaved';
      this.#clearTimer(change.id);
      ui.dismissKey(`save:${change.id}`);
      await this.#recover(change.id);
      return;
    }
    if (change.hash === entry.hash) return;
    if (entry.dirty) {
      ui.toast(t('toast.externalDirty', { title: entry.title }), 'warn', { key: `disk-dirty:${change.id}`, ms: 0 });
      return;
    }
    let read;
    try {
      read = await ipc.docRead(change.id);
    } catch (e) {
      if (this.docs[change.id] === entry) ui.report(e);
      return;
    }
    const now = this.docs[change.id];
    if (!now || now !== entry) return;
    if (now.dirty) {
      ui.toast(t('toast.externalDirty', { title: now.title }), 'warn', { key: `disk-dirty:${change.id}`, ms: 0 });
      return;
    }
    this.#replaceBody(change.id, read.body);
    this.#base.set(change.id, read.body);
    now.hash = read.hash;
    now.title = read.meta.title;
  }

  async applyChanges(changes: readonly DocChange[]): Promise<void> {
    for (const change of changes) {
      binder.setCounts(change.id, change.counts);
      const before = this.docs[change.id];
      if (!before) continue;
      let read;
      try {
        read = await ipc.docRead(change.id);
      } catch (e) {
        if (this.docs[change.id] === before) ui.report(e);
        continue;
      }
      if (this.docs[change.id] !== before) continue;
      await this.#inflight.get(change.id);
      const entry = this.docs[change.id];
      if (!entry || entry !== before) continue;
      const base = this.#base.get(change.id);
      const typed = base !== undefined && this.bodyOf(change.id) !== base;
      this.#base.set(change.id, read.body);
      entry.hash = read.hash;
      entry.title = read.meta.title;
      entry.failures = 0;
      entry.error = null;
      if (typed && this.#rebase(change.id, base, read.body)) {
        entry.dirty = true;
        entry.save = 'dirty';
        this.#dirtySince.set(change.id, Date.now());
        this.schedule(change.id);
        continue;
      }
      this.#clearTimer(change.id);
      this.#dirtySince.delete(change.id);
      this.#replaceBody(change.id, read.body, true);
      entry.dirty = false;
      entry.save = 'saved';
    }
    if (changes.length) stats.refreshSoon();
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
    if (!state || lineBreakOf(disk) !== state.lineBreak) return false;
    const a = state.toText(base).toString();
    const typed = ChangeSet.of(minimalChange(a, state.doc.toString()), a.length);
    const diskChange = ChangeSet.of(minimalChange(a, state.toText(disk).toString()), a.length);
    const spec: TransactionSpec = {
      changes: diskChange.map(typed),
      annotations: [fromDisk.of(true), Transaction.addToHistory.of(true), isolateHistory.of('full')],
    };
    if (id === this.activeId && this.#view) this.#view.dispatch(spec);
    else this.#states.set(id, state.update(spec).state);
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
    const raw = this.bodyOf(id) ?? '';
    const pos = (offset: number) => {
      const before = raw.slice(0, offset);
      return Math.min(this.#view!.state.doc.length, offset - (before.match(/\r\n/g)?.length ?? 0));
    };
    const anchor = pos(from);
    const head = pos(to);
    if (origin === 'search') {
      this.#searchSelection = { id, from: anchor, to: head };
      this.#view.dispatch({
        selection: { anchor, head },
        effects: EditorView.scrollIntoView(anchor, { y: 'nearest', yMargin: 96 }),
        annotations: Transaction.userEvent.of('select.search'),
      });
    } else {
      this.#searchSelection = null;
      this.#view.dispatch({ selection: { anchor, head }, effects: EditorView.scrollIntoView(anchor, { y: 'center' }) });
    }
  }

  #replaceBody(id: string, body: string, undoable = false): void {
    const state = this.stateOf(id);
    if (!state) return;
    if (lineBreakOf(body) !== state.lineBreak) {
      const fresh = this.#createState(id, body);
      if (id === this.activeId && this.#view) this.#show(fresh);
      else this.#states.set(id, fresh);
      return;
    }
    const changes = minimalChange(state.doc.toString(), state.toText(body).toString());
    if (!changes.length) return;
    const spec: TransactionSpec = {
      changes,
      annotations: [fromDisk.of(true), Transaction.addToHistory.of(undoable), ...(undoable ? [isolateHistory.of('full')] : [])],
    };
    if (id === this.activeId && this.#view) this.#view.dispatch(spec);
    else this.#states.set(id, state.update(spec).state);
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
