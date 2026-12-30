import { untrack } from 'svelte';
import { editorView } from '../editor/codemirror';
import { NO_LENS, type CraftLensId } from '../editor/extensions/lens';
import { isComposing } from '../editor/ime';
import { setLensExtension } from '../editor/setup';
import { t } from '../i18n';
import { ipc } from '../ipc';
import type { IpcError } from '../ipc/types/IpcError';
import { binder } from './binder.svelte';
import { deskDock } from './deskDock.svelte';
import { drafting } from './drafting.svelte';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';
import { registerProjectRestoreHook } from './projectRestore';
import { registerStyleFlush } from './sketchFlush';
import { ui } from './ui.svelte';

const MAX_WATCH_WORDS = 500;
const MAX_WATCH_WORD_CHARS = 80;

function asIpcError(e: unknown): IpcError | null {
  if (typeof e !== 'object' || e === null || !('kind' in e) || !('message' in e)) return null;
  return e as IpcError;
}

function clearLensExtIfSafe(): void {
  const view = editorView();
  if (!view || !isComposing(view)) {
    setLensExtension(NO_LENS);
  }
}

class CraftLensesStore {
  active = $state<CraftLensId | null>(null);
  dialogueInvert = $state(false);
  noDialogueHere = $state(false);

  words = $state.raw<string[]>([]);
  rev = $state<string | null>(null);
  status = $state<'ok' | 'invalid'>('ok');
  error = $state<string | null>(null);
  loaded = $state(false);
  saving = $state(false);
  conflict = $state(false);
  saveFailed = $state(false);
  configVersion = $state(0);

  #loadSeq = 0;
  #queuedWords: string[] | null = null;
  #failedWords: string[] | null = null;
  #writing: Promise<boolean> | null = null;
  #hasPendingEdit = false;

  constructor() {
    drafting.onVeilChange((veilOn) => {
      if (veilOn && this.active !== null) {
        this.clear();
      }
    });
    project.onSession(() => {
      this.reset();
    });
    registerStyleFlush(() => this.flushPending());
    registerProjectRestoreHook(() => this.reloadStyle());
    deskDock.registerLensClear(() => {
      if (this.active === null || !this.activeDocIsProse) return false;
      this.clear();
      return true;
    });
  }

  get activeDocIsProse(): boolean {
    const id = editorSession.activeId;
    if (!id || ui.comicFullMode) return false;
    const found = binder.find(id);
    return found?.node.doc_type !== 'comic';
  }

  get activeOnProse(): boolean {
    return this.active !== null && this.activeDocIsProse;
  }

  get hasPendingWrites(): boolean {
    return this.#hasPendingEdit || this.#writing !== null || this.#queuedWords !== null || this.#failedWords !== null;
  }

  setLens(id: CraftLensId | null): void {
    if (id !== null && !this.activeDocIsProse) return;
    if (id !== null && drafting.veilActive) {
      drafting.clearVeil();
    }
    this.active = id;
    if (id !== 'dialogue') {
      this.noDialogueHere = false;
    }
    this.configVersion++;
    if (id === 'words' && !this.loaded && project.info) {
      void this.loadStyle();
    }
    if (id === null) {
      clearLensExtIfSafe();
    }
  }

  toggleDialogueInvert(): void {
    if (this.active !== 'dialogue') {
      if (!this.activeDocIsProse) return;
      this.dialogueInvert = true;
      this.setLens('dialogue');
      return;
    }
    this.dialogueInvert = !this.dialogueInvert;
    this.configVersion++;
  }

  setNoDialogue(empty: boolean): void {
    if (this.noDialogueHere !== empty) {
      this.noDialogueHere = empty;
    }
  }

  clear(): void {
    this.active = null;
    this.noDialogueHere = false;
    ui.lensPopoverOpen = false;
    this.configVersion++;
    clearLensExtIfSafe();
  }

  async loadStyle(): Promise<void> {
    if (!project.info) return;
    if (this.hasPendingWrites) return;
    const inst = project.openContext?.instance ?? null;
    const mine = ++this.#loadSeq;
    try {
      const res = await ipc.styleRead();
      if (mine !== this.#loadSeq || (project.openContext?.instance ?? null) !== inst || this.hasPendingWrites) return;
      this.status = res.status;
      this.words = res.words;
      this.rev = res.rev;
      this.error = res.error ?? null;
      this.loaded = true;
      this.conflict = false;
      this.saveFailed = false;
      this.configVersion++;
    } catch {
      if (mine !== this.#loadSeq || (project.openContext?.instance ?? null) !== inst || this.hasPendingWrites) return;
      this.status = 'invalid';
      this.loaded = true;
    }
  }

  async reloadStyle(): Promise<void> {
    this.#loadSeq++;
    this.#queuedWords = null;
    this.#failedWords = null;
    this.#hasPendingEdit = false;
    this.conflict = false;
    this.saveFailed = false;
    await this.loadStyle();
  }

  async onExternalStyleChanged(): Promise<void> {
    if (!project.info) return;
    if (this.hasPendingWrites) {
      this.conflict = true;
      return;
    }
    await this.loadStyle();
  }

  addWord(raw: string): boolean {
    if (this.status === 'invalid') return false;
    const trimmed = raw.trim();
    if (!trimmed || trimmed.length > MAX_WATCH_WORD_CHARS) return false;
    if (/[\x00-\x1f\x7f]/.test(trimmed)) return false;
    const key = trimmed.toLowerCase();
    if (this.words.some((w) => w.toLowerCase() === key)) return false;
    if (this.words.length >= MAX_WATCH_WORDS) {
      ui.toast(t('lenses.wordsFull'));
      return false;
    }
    this.#scheduleWrite([...this.words, trimmed]);
    return true;
  }

  removeWord(word: string): boolean {
    if (this.status === 'invalid') return false;
    const key = word.toLowerCase();
    const next = this.words.filter((w) => w.toLowerCase() !== key);
    if (next.length === this.words.length) return false;
    this.#scheduleWrite(next);
    return true;
  }

  selectedEditorPhrase(): string {
    const view = editorView();
    if (!view) return '';
    const sel = view.state.selection.main;
    if (sel.empty) return '';
    const raw = view.state.sliceDoc(sel.from, Math.min(sel.to, sel.from + MAX_WATCH_WORD_CHARS + 1));
    if (raw.includes('\n') || raw.includes('\r')) return '';
    const trimmed = raw.trim();
    if (!trimmed || trimmed.length > MAX_WATCH_WORD_CHARS) return '';
    return trimmed;
  }

  addSelection(): boolean {
    const phrase = this.selectedEditorPhrase();
    if (!phrase) return false;
    const ok = this.addWord(phrase);
    if (ok && this.active !== 'words') {
      this.setLens('words');
    }
    return ok;
  }

  #scheduleWrite(next: string[]): void {
    this.#loadSeq++;
    this.words = next;
    this.configVersion++;
    this.#queuedWords = next;
    this.#failedWords = null;
    this.#hasPendingEdit = true;
    this.conflict = false;
    this.saveFailed = false;
    if (!this.#writing) {
      this.#writing = this.#drainWrites();
    }
  }

  #handleWriteError(e: unknown, batch: string[]): void {
    const ipcErr = asIpcError(e);
    const latest = this.#queuedWords ?? batch;
    this.#queuedWords = null;
    if (ipcErr?.kind === 'conflict') {
      this.#failedWords = latest;
      this.#hasPendingEdit = true;
      this.conflict = true;
      this.saveFailed = true;
      ui.toast(t('lenses.styleConflict'), 'warn');
      return;
    }
    if (ipcErr?.kind === 'format') {
      this.#failedWords = latest;
      this.#hasPendingEdit = true;
      this.status = 'invalid';
      this.error = ipcErr.message;
      this.saveFailed = true;
      return;
    }
    this.#failedWords = latest;
    this.#hasPendingEdit = true;
    this.saveFailed = true;
    ui.report(e);
  }

  async #writeBatch(inst: string, batch: string[]): Promise<'ok' | 'switched' | 'failed'> {
    try {
      const saved = await ipc.styleWrite(inst, this.rev, batch);
      if ((project.openContext?.instance ?? null) !== inst) return 'switched';
      this.rev = saved.rev;
      this.status = saved.status;
      this.error = saved.error ?? null;
      this.loaded = true;
      this.saveFailed = false;
      this.#failedWords = null;
      if (this.#queuedWords === null) {
        this.words = saved.words;
        this.#hasPendingEdit = false;
        this.configVersion++;
      }
      return 'ok';
    } catch (e) {
      if ((project.openContext?.instance ?? null) !== inst) return 'switched';
      this.#handleWriteError(e, batch);
      return 'failed';
    }
  }

  async #drainWrites(): Promise<boolean> {
    this.saving = true;
    let allOk = true;
    try {
      while (this.#queuedWords !== null) {
        const inst = project.openContext?.instance ?? null;
        if (!inst) {
          this.#queuedWords = null;
          this.#failedWords = null;
          this.#hasPendingEdit = false;
          this.saveFailed = false;
          return true;
        }
        const batch = this.#queuedWords;
        this.#queuedWords = null;
        const outcome = await this.#writeBatch(inst, batch);
        if (outcome === 'switched') return true;
        if (outcome === 'failed') {
          allOk = false;
          break;
        }
      }
      return allOk;
    } finally {
      this.saving = false;
      this.#writing = null;
      if (this.#queuedWords !== null) {
        this.#writing = this.#drainWrites();
      }
    }
  }

  async flushPending(): Promise<boolean> {
    if (this.#writing) {
      const ok = await this.#writing;
      if (!ok) return false;
    }
    if (this.#queuedWords !== null) {
      this.#writing = this.#drainWrites();
      return await this.#writing;
    }
    if (this.#failedWords !== null) {
      if (this.conflict || this.status === 'invalid') return false;
      this.#queuedWords = this.#failedWords;
      this.#failedWords = null;
      this.#writing = this.#drainWrites();
      return await this.#writing;
    }
    return true;
  }

  reset(): void {
    this.#loadSeq++;
    this.#queuedWords = null;
    this.#failedWords = null;
    this.#hasPendingEdit = false;
    untrack(() => {
      this.active = null;
      this.dialogueInvert = false;
      this.noDialogueHere = false;
      this.words = [];
      this.rev = null;
      this.status = 'ok';
      this.error = null;
      this.loaded = false;
      this.conflict = false;
      this.saveFailed = false;
      this.configVersion++;
      ui.lensPopoverOpen = false;
      clearLensExtIfSafe();
    });
  }
}

export const craftLenses = new CraftLensesStore();
