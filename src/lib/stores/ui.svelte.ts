import { untrack } from 'svelte';
import { KalemError, type GeneratedName } from '../ipc';
import { t, type MessageKey } from '../i18n';
import { setFullscreen } from '../components/titlebar/window';
import type { IconName } from '../components/ui/icons';
import type { ContentsSection } from './spine';
import type { GrammarLint } from '../writing/text';

export type SettingsPage = 'general' | 'ai' | 'sync' | 'publish' | 'help' | 'about';
export type View = 'welcome' | 'write' | 'corkboard' | 'outliner' | 'history' | 'codex' | 'names' | 'research' | 'plot' | 'plan' | 'timeline';
export type TabView = 'write' | 'corkboard' | 'outliner' | 'history' | 'plot';
export const TAB_VIEWS: readonly TabView[] = ['write', 'corkboard', 'outliner', 'history', 'plot'];
export type CodexTab = 'cast' | 'family' | 'pinboard' | 'series';
type PlotSub = 'plot' | 'plan' | 'timeline';
export type CodexSub = CodexTab | 'names';
export type BoardView = 'corkboard' | 'outliner';
type ToastKind = 'info' | 'warn' | 'error';

export type SwitcherMode = 'all' | 'commands';
export interface RecentTarget {
  kind: 'scene' | 'codex' | 'research';
  key: string;
}

export interface CodexKindSheetRequest {
  mode: 'new' | 'rename' | 'delete';
  id?: string;
  opener: HTMLElement | null;
  then?: (key: string) => void;
}

interface ToastAction {
  label: string;
  run: () => void;
  keepOpen?: boolean;
}

export interface Toast {
  id: number;
  kind: ToastKind;
  text: string;
  key?: string;
  action?: ToastAction;
  title?: string;
  rawError?: string;
  onDismiss?: (hadFocus: boolean) => void;
  onClose?: () => void;
}

interface CodexCreateRequest {
  name: string;
  error: 'multiline' | 'blank' | null;
  left: number;
  top: number;
  bottom: number;
}

interface LinkPopoverRequest {
  left: number;
  top: number;
  bottom: number;
  url: string;
  existing: boolean;
}

interface ThesaurusPopoverRequest {
  left: number;
  right: number;
  top: number;
  bottom: number;
  from: number;
  to: number;
  word: string;
  focus: boolean;
}

interface GrammarPopoverRequest {
  left: number;
  right: number;
  top: number;
  bottom: number;
  lint: GrammarLint;
  focus: boolean;
}

export interface ConfirmItem {
  id: string;
  kind: 'doc' | 'folder' | 'entry' | 'file';
  title: string;
  icon: IconName;
  tint: string;
  detail?: string;
}

export interface ConfirmRequest {
  title: string;
  items: ConfirmItem[];
  more: number;
  note: string;
  ok: string;
  tone?: 'danger' | 'plain';
  run: () => unknown;
  afterRun?: () => void;
}

type TemplatePickerRequest =
  | { for: 'scene'; parent: string }
  | { for: 'entry'; kind?: string; selected?: string; pick?: (id: string) => void };

export interface FamilyPanelRequest {
  person: GeneratedName;
  entry: string | null;
  opener?: HTMLElement | null;
}

const TOAST_MS = 7000;

const ERROR_KIND_KEYS: Record<string, MessageKey> = {
  busy: 'toast.err.busy',
  not_found: 'toast.err.notFound',
  already_exists: 'toast.err.alreadyExists',
  conflict: 'toast.err.conflict',
  not_a_project: 'toast.err.notProject',
  no_project: 'toast.err.noProject',
  unsupported_version: 'toast.err.unsupportedVersion',
  backup_too_large: 'backup.tooLarge',
};

function describeError(e: unknown): { raw: string; text: string; key: string; expected: boolean; persist: boolean; ctx: string | null } {
  const raw = e instanceof KalemError ? e.message : e instanceof Error ? e.message : String(e);
  const kind = e instanceof KalemError ? e.kind : null;
  const ctx = e instanceof KalemError ? `${e.cmd}:${e.kind}` : null;
  const stripCmd = e instanceof KalemError ? raw.replace(new RegExp(`^${e.cmd.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}:\\s*`), '') : raw;
  const key = `err:${ctx ?? stripCmd}`;
  if (/disk is full|disk full|no space left/i.test(raw)) return { raw, text: t('toast.err.diskFull'), key, expected: true, persist: true, ctx };
  if (/permission denied|access is denied|read-only file system/i.test(raw)) return { raw, text: t('toast.err.permission'), key, expected: true, persist: true, ctx };
  if (kind && ERROR_KIND_KEYS[kind]) return { raw, text: t(ERROR_KIND_KEYS[kind]), key, expected: true, persist: false, ctx };
  if (kind === 'invalid') return { raw, text: stripCmd, key, expected: true, persist: false, ctx };
  return { raw, text: t('toast.error', { message: stripCmd }), key, expected: false, persist: true, ctx };
}

class UiStore {
  #view = $state<View>('welcome');
  viewSeq = 0;
  get view(): View {
    return this.#view;
  }
  set view(next: View) {
    if (this.#view !== next) this.viewSeq++;
    this.#view = next;
  }
  codexReturn = $state(false);
  toasts = $state<Toast[]>([]);
  perfOverlay = $state(false);
  plotShowSeq = $state(0);
  timelineFocus = $state<string | null>(null);
  timelineSheet = $state(false);
  comicMarginTab = $state<'page' | 'notes'>('page');
  comicFullMode = $state(false);
  comicScriptIntent = $state<string | null>(null);
  comicDialogClose = $state<(() => void) | null>(null);
  comicReadExit = $state<(() => void) | null>(null);
  comicScriptBack = $state<(() => void) | null>(null);
  comicExitToScript: ((docId: string, opts?: { marginTab?: 'page' | 'notes' }) => 'exited' | 'already-script' | null) | null = null;
  comicFocusBoard: (() => boolean) | null = null;
  pendingComicBoardFocus = $state<string | null>(null);
  viewModalCount = $state(0);
  viewModalLockedCount = $state(0);
  focus = $state(false);
  veilPopoverOpen = $state(false);
  sprintPopoverOpen = $state(false);
  lensPopoverOpen = $state(false);
  sprintAnchor = $state<'focus' | 'meter' | 'mobile' | 'center'>('center');
  quoteCardOpen = $state(false);
  quoteCardInitialText = $state('');
  quoteCardDocId = $state<string | null>(null);
  quoteCardOpener: HTMLElement | null = null;
  narrowContentsOpen = $state(false);
  titlebarMoreOpen = $state(false);
  settingsOpen = $state(false);
  switcherOpen = $state(false);
  switcherMode = $state<SwitcherMode>('all');
  recentTargets = $state<RecentTarget[]>([]);
  closeSwitcherWithFocus: (() => void) | null = null;
  openConflict: ((id: string, instance?: string) => void) | null = null;
  modalOpen: () => boolean = () => false;
  focusView: (() => void) | null = null;
  requestFocus: ((on: boolean) => Promise<void>) | null = null;

  closeNarrowContents(): void {
    this.narrowContentsOpen = false;
  }

  openSwitcher(mode: SwitcherMode = 'all'): void {
    this.switcherMode = mode;
    this.switcherOpen = true;
  }

  closeSwitcher(): void {
    this.switcherOpen = false;
  }

  recordRecent(target: RecentTarget): void {
    untrack(() => {
      const first = this.recentTargets[0];
      if (first && first.kind === target.kind && first.key === target.key) return;
      const next = [target, ...this.recentTargets.filter((r) => !(r.kind === target.kind && r.key === target.key))].slice(0, 8);
      this.recentTargets = next;
    });
  }

  get hasViewModal(): boolean {
    return this.viewModalCount > 0;
  }

  get hasLockedViewModal(): boolean {
    return this.viewModalLockedCount > 0;
  }

  revealComicScript(docId: string, marginTab?: 'page' | 'notes'): 'exited' | 'already-script' | 'pending' {
    const res = this.comicExitToScript?.(docId, { marginTab }) ?? null;
    if (res !== null) {
      if (this.comicScriptIntent === docId) this.comicScriptIntent = null;
      return res;
    }
    this.comicScriptIntent = docId;
    if (marginTab) this.comicMarginTab = marginTab;
    return 'pending';
  }

  acquireViewModal(): () => void {
    const epoch = this.#viewModalEpoch;
    untrack(() => {
      this.viewModalCount++;
    });
    let done = false;
    return () => {
      if (done) return;
      done = true;
      if (epoch !== this.#viewModalEpoch) return;
      untrack(() => {
        this.viewModalCount = Math.max(0, this.viewModalCount - 1);
      });
    };
  }

  acquireViewModalLock(): () => void {
    const epoch = this.#viewModalEpoch;
    untrack(() => {
      this.viewModalLockedCount++;
    });
    let done = false;
    return () => {
      if (done) return;
      done = true;
      if (epoch !== this.#viewModalEpoch) return;
      untrack(() => {
        this.viewModalLockedCount = Math.max(0, this.viewModalLockedCount - 1);
      });
    };
  }
  openSettings: ((page: SettingsPage) => void) | null = null;
  syncPill = $state.raw<HTMLElement | null>(null);
  settingsPage = $state<SettingsPage>('general');
  helpQuery = $state('');
  showMessage = $state('');
  snapshotOpen = $state(false);
  codexCreate = $state.raw<CodexCreateRequest | null>(null);
  templatePicker = $state.raw<TemplatePickerRequest | null>(null);
  editorMenu = $state.raw<{ x: number; y: number; above?: number } | null>(null);
  linkPopover = $state.raw<LinkPopoverRequest | null>(null);
  thesaurusPopover = $state.raw<ThesaurusPopoverRequest | null>(null);
  grammarPopover = $state.raw<GrammarPopoverRequest | null>(null);
  compileOpen = $state(false);
  publishOpen = $state(false);
  confirm = $state.raw<ConfirmRequest | null>(null);
  importOpen = $state(false);
  reportOpen = $state(false);
  reportOpener = $state.raw<HTMLElement | null>(null);

  reportReturn = $state.raw<(() => void) | null>(null);
  reportContext = $state<string | null>(null);

  openReport(opener: HTMLElement | null, returnFocus: (() => void) | null = null, context: string | null = null): void {
    this.reportOpener = opener;
    this.reportReturn = returnFocus;
    this.reportContext = context;
    this.reportOpen = true;
  }
  familyPanel = $state.raw<FamilyPanelRequest | null>(null);
  codexKindSheet = $state.raw<CodexKindSheetRequest | null>(null);
  codexTab = $state<CodexTab>('cast');
  plotSub = $state<PlotSub>('plot');
  codexSub = $state<CodexSub>('cast');
  codexReturnId = $state<string | null>(null);
  fieldReveal = $state.raw<{ id: string; field: 'title' | 'synopsis'; start: number; end: number; seq: number } | null>(null);
  contentsSection = $state<ContentsSection>('manuscript');
  contentsPin: { section: ContentsSection; top: number } | null = null;
  #rereadSection: (() => void) | null = null;
  #focusListeners = new Set<(on: boolean) => void>();
  #next = 1;
  #viewModalEpoch = 0;
  #timers = new Map<number, { handle: ReturnType<typeof setTimeout> | null; remaining: number; startedAt: number; hover: boolean; focus: boolean }>();

  openTimeline(sceneId?: string): void {
    this.timelineFocus = sceneId ?? null;
    this.timelineSheet = false;
    this.plotSub = 'timeline';
    this.view = 'timeline';
  }

  registerFocusListener(fn: (on: boolean) => void): () => void {
    this.#focusListeners.add(fn);
    return () => {
      this.#focusListeners.delete(fn);
    };
  }

  openQuoteCard(text: string, opener: HTMLElement | null = null, docId: string | null = null): void {
    this.veilPopoverOpen = false;
    this.sprintPopoverOpen = false;
    this.lensPopoverOpen = false;
    this.editorMenu = null;
    this.linkPopover = null;
    this.thesaurusPopover = null;
    this.grammarPopover = null;
    this.quoteCardInitialText = text;
    this.quoteCardDocId = docId;
    this.quoteCardOpener = opener;
    this.quoteCardOpen = true;
  }

  closeQuoteCard(): void {
    this.quoteCardOpen = false;
    this.quoteCardInitialText = '';
    this.quoteCardDocId = null;
    this.quoteCardOpener = null;
  }

  setFocus(on: boolean): void {
    if (this.focus === on) return;
    this.focus = on;
    this.veilPopoverOpen = false;
    this.sprintPopoverOpen = false;
    this.lensPopoverOpen = false;
    for (const fn of this.#focusListeners) fn(on);
    void setFullscreen(on);
  }

  toast(
    text: string,
    kind: ToastKind = 'info',
    opts: { key?: string; ms?: number; action?: ToastAction; title?: string; rawError?: string; onDismiss?: Toast['onDismiss']; onClose?: Toast['onClose'] } = {},
  ): number {
    const id = this.#next++;
    if (opts.key) this.dismissKey(opts.key);
    if (kind === 'error' && opts.key?.startsWith('err:')) {
      const errIds = this.toasts.filter((x) => x.kind === 'error' && x.key?.startsWith('err:')).map((x) => x.id);
      for (const dropId of errIds.slice(0, Math.max(0, errIds.length - 2))) this.dismiss(dropId);
    }
    this.toasts = [
      ...this.toasts,
      { id, kind, text, key: opts.key, action: opts.action, title: opts.title, rawError: opts.rawError, onDismiss: opts.onDismiss, onClose: opts.onClose },
    ];
    const ms = opts.ms ?? TOAST_MS;
    if (ms > 0) {
      const entry = {
        handle: setTimeout(() => this.dismiss(id), ms),
        remaining: ms,
        startedAt: Date.now(),
        hover: false,
        focus: false,
      };
      this.#timers.set(id, entry);
    }
    return id;
  }

  setToastPause(id: number, source: 'hover' | 'focus', active: boolean): void {
    const entry = this.#timers.get(id);
    if (!entry) return;
    const wasPaused = entry.hover || entry.focus;
    entry[source] = active;
    const paused = entry.hover || entry.focus;
    if (paused === wasPaused) return;
    if (paused) {
      if (entry.handle !== null) {
        clearTimeout(entry.handle);
        entry.handle = null;
      }
      entry.remaining = Math.max(1000, entry.remaining - (Date.now() - entry.startedAt));
    } else {
      entry.startedAt = Date.now();
      entry.handle = setTimeout(() => this.dismiss(id), entry.remaining);
    }
  }

  dismiss(id: number): void {
    const entry = this.#timers.get(id);
    if (entry) {
      if (entry.handle !== null) clearTimeout(entry.handle);
      this.#timers.delete(id);
    }
    const toast = this.toasts.find((x) => x.id === id);
    const hadFocus = toast?.onDismiss ? !!document.querySelector(`[data-toast-id="${id}"]`)?.contains(document.activeElement) : false;
    this.toasts = this.toasts.filter((x) => x.id !== id);
    toast?.onDismiss?.(hadFocus);
  }

  dismissKey(key: string): void {
    for (const toast of this.toasts) if (toast.key === key) this.dismiss(toast.id);
  }

  clearTransientToasts(): void {
    for (const toast of [...this.toasts]) {
      if (toast.key?.startsWith('trash-undo:') || toast.key?.startsWith('err:')) this.dismiss(toast.id);
    }
  }

  report(e: unknown): void {
    console.warn('[kalem]', e);
    const { raw, text, key, expected, persist, ctx } = describeError(e);
    if (this.reportOpen || this.hasLockedViewModal || expected) {
      this.toast(text, 'error', { key, ms: persist ? 0 : undefined, rawError: raw });
      return;
    }
    this.toast(text, 'error', {
      key,
      ms: 0,
      rawError: raw,
      action: {
        label: t('report.this'),
        run: () => {
          if (this.hasLockedViewModal) return;
          const active = document.activeElement;
          const prev = active instanceof HTMLElement && active !== document.body ? active : null;
          this.settingsOpen = false;
          this.openReport(prev, prev ? null : () => this.focusView?.(), ctx);
        },
      },
    });
  }

  reset(): void {
    this.view = 'welcome';
    this.timelineFocus = null;
    this.timelineSheet = false;
    this.#viewModalEpoch++;
    this.viewModalCount = 0;
    this.viewModalLockedCount = 0;
    for (const entry of this.#timers.values()) {
      if (entry.handle !== null) clearTimeout(entry.handle);
    }
    this.#timers.clear();
    this.toasts = [];
    this.perfOverlay = false;
    if (this.focus) this.setFocus(false);
    this.veilPopoverOpen = false;
    this.sprintPopoverOpen = false;
    this.lensPopoverOpen = false;
    this.sprintAnchor = 'center';
    this.quoteCardOpen = false;
    this.quoteCardInitialText = '';
    this.quoteCardDocId = null;
    this.quoteCardOpener = null;
    this.settingsOpen = false;
    this.switcherOpen = false;
    this.switcherMode = 'all';
    this.recentTargets = [];
    this.settingsPage = 'general';
    this.helpQuery = '';
    this.showMessage = '';
    this.snapshotOpen = false;
    this.codexCreate = null;
    this.templatePicker = null;
    this.editorMenu = null;
    this.linkPopover = null;
    this.thesaurusPopover = null;
    this.grammarPopover = null;
    this.compileOpen = false;
    this.publishOpen = false;
    this.confirm = null;
    this.importOpen = false;
    this.reportOpen = false;
    this.reportOpener = null;
    this.reportReturn = null;
    this.reportContext = null;
    this.familyPanel = null;
    this.codexKindSheet = null;
    this.fieldReveal = null;
    this.comicScriptIntent = null;
    this.comicScriptBack = null;
    this.contentsSection = 'manuscript';
    this.contentsPin = null;
    this.narrowContentsOpen = false;
    this.titlebarMoreOpen = false;
    this.plotSub = 'plot';
    this.codexSub = 'cast';
  }

  pinSection(section: ContentsSection, top: number): void {
    this.contentsSection = section;
    this.contentsPin = { section, top };
  }

  unpinSection(): void {
    if (!this.contentsPin) return;
    this.contentsPin = null;
    this.#rereadSection?.();
  }

  watchSection(reread: () => void): () => void {
    this.#rereadSection = reread;
    return () => {
      if (this.#rereadSection === reread) this.#rereadSection = null;
    };
  }
}

export const ui = new UiStore();
