import { untrack } from 'svelte';
import { KalemError, type GeneratedName } from '../ipc';
import { t } from '../i18n';
import { setFullscreen } from '../components/titlebar/window';
import type { IconName } from '../components/ui/icons';
import type { ContentsSection } from './spine';
import type { GrammarLint } from '../writing/text';

export type SettingsPage = 'general' | 'ai' | 'sync' | 'publish' | 'help' | 'about';
export type View = 'welcome' | 'write' | 'corkboard' | 'outliner' | 'history' | 'codex' | 'names' | 'research' | 'plot' | 'plan' | 'timeline';
export type TabView = 'write' | 'corkboard' | 'outliner' | 'history' | 'plot';
export const TAB_VIEWS: readonly TabView[] = ['write', 'corkboard', 'outliner', 'history', 'plot'];
export type CodexTab = 'cast' | 'family' | 'pinboard';
type PlotSub = 'plot' | 'plan' | 'timeline';
export type CodexSub = CodexTab | 'names';
export type BoardView = 'corkboard' | 'outliner';
type ToastKind = 'info' | 'warn' | 'error';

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

interface Toast {
  id: number;
  kind: ToastKind;
  text: string;
  key?: string;
  action?: ToastAction;
  title?: string;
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
  comicScriptIntent = $state<string | null>(null);
  comicDialogClose = $state<(() => void) | null>(null);
  comicReadExit = $state<(() => void) | null>(null);
  comicExitToScript: ((docId: string, opts?: { marginTab?: 'page' | 'notes' }) => 'exited' | 'already-script' | null) | null = null;
  comicFocusBoard: (() => boolean) | null = null;
  viewModalCount = $state(0);
  viewModalLockedCount = $state(0);
  focus = $state(false);
  narrowContentsOpen = $state(false);
  titlebarMoreOpen = $state(false);
  settingsOpen = $state(false);
  openConflict: ((id: string, instance?: string) => void) | null = null;
  modalOpen: () => boolean = () => false;
  focusView: (() => void) | null = null;

  closeNarrowContents(): void {
    this.narrowContentsOpen = false;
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
  #next = 1;
  #viewModalEpoch = 0;

  openTimeline(sceneId?: string): void {
    this.timelineFocus = sceneId ?? null;
    this.timelineSheet = false;
    this.plotSub = 'timeline';
    this.view = 'timeline';
  }

  setFocus(on: boolean): void {
    if (this.focus === on) return;
    this.focus = on;
    void setFullscreen(on);
  }

  toast(text: string, kind: ToastKind = 'info', opts: { key?: string; ms?: number; action?: ToastAction; title?: string; onDismiss?: Toast['onDismiss']; onClose?: Toast['onClose'] } = {}): number {
    const id = this.#next++;
    const rest = opts.key ? this.toasts.filter((x) => x.key !== opts.key) : this.toasts;
    this.toasts = [...rest, { id, kind, text, key: opts.key, action: opts.action, title: opts.title, onDismiss: opts.onDismiss, onClose: opts.onClose }];
    const ms = opts.ms ?? TOAST_MS;
    if (ms > 0) setTimeout(() => this.dismiss(id), ms);
    return id;
  }

  dismiss(id: number): void {
    const toast = this.toasts.find((x) => x.id === id);
    const hadFocus = toast?.onDismiss ? !!document.querySelector(`[data-toast-id="${id}"]`)?.contains(document.activeElement) : false;
    this.toasts = this.toasts.filter((x) => x.id !== id);
    toast?.onDismiss?.(hadFocus);
  }

  dismissKey(key: string): void {
    for (const toast of this.toasts) if (toast.key === key) this.dismiss(toast.id);
  }

  report(e: unknown): void {
    const message = e instanceof KalemError ? e.message : e instanceof Error ? e.message : String(e);
    console.warn('[kalem]', e);
    const expectedKinds = new Set(['no_project', 'not_a_project', 'not_found', 'already_exists', 'invalid', 'busy', 'conflict']);
    const isExpected =
      (e instanceof KalemError && expectedKinds.has(e.kind)) ||
      /disk is full|no space left|permission denied|access is denied|read-only file system/i.test(message);
    const ctx = e instanceof KalemError ? `${e.cmd}:${e.kind}` : null;
    this.toast(
      t('toast.error', { message }),
      'error',
      this.reportOpen || this.hasLockedViewModal || isExpected
        ? {}
        : {
            ms: 14_000,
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
          },
    );
  }

  reset(): void {
    this.view = 'welcome';
    this.timelineFocus = null;
    this.timelineSheet = false;
    this.#viewModalEpoch++;
    this.viewModalCount = 0;
    this.viewModalLockedCount = 0;
    this.toasts = [];
    this.perfOverlay = false;
    if (this.focus) this.setFocus(false);
    this.settingsOpen = false;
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
