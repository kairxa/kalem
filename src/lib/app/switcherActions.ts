import { tick } from 'svelte';
import type { SwitcherCommandId } from './quickSwitcher';
import { giveKeysToActiveView, hasOtherAppModal, leaveSearchForNav } from './navigation';
import { editorView } from '../editor/codemirror';
import { formatHooks } from '../editor/formatKeys';
import { isMobileOs } from '../platform';
import { mobile } from '../mobile/hooks.svelte';
import { activeParagraph } from '../editor/extensions/focus';
import { editorMode } from '../editor/setup';
import { extractQuoteText } from '../quoteCard/extract';
import { publishHooks } from '../publish/hooks';
import { syncHooks } from '../sync/hooks';
import { resolveWebCopyScope } from '../components/titlebar/titlebarMenus';
import { binder } from '../stores/binder.svelte';
import { board } from '../stores/board.svelte';
import { chapterFlow } from '../stores/chapterFlow.svelte';
import { codex } from '../stores/codex.svelte';
import { compile } from '../stores/compile.svelte';
import { craftLenses } from '../stores/craftLenses.svelte';
import { cuttings } from '../stores/cuttings.svelte';
import { drafting } from '../stores/drafting.svelte';
import { editorialModals } from '../stores/editorialModals.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { history } from '../stores/history.svelte';
import { keepBeside } from '../stores/keepBeside.svelte';
import { project } from '../stores/project.svelte';
import { confirmAndExportBackup } from '../stores/projectBackup';
import { readAloud } from '../stores/readAloud.svelte';
import { research } from '../stores/research.svelte';
import { sceneOps } from '../stores/sceneOps.svelte';
import { series } from '../stores/series.svelte';
import { settings } from '../stores/settings.svelte';
import { ui, type SettingsPage, type SwitcherMode, type TabView } from '../stores/ui.svelte';
import type { Room } from '../stores/spine';

export interface SwitcherCommandDeps {
  showView: (v: TabView) => Promise<void>;
  openRoom: (r: Room) => void | Promise<void>;
  openTimeline: () => void;
  openSnapshot: () => void;
  openCompile: () => void;
  openSettings: (page?: SettingsPage) => void | Promise<void>;
  setFocus: (on: boolean) => Promise<void>;
  openSearch: () => void;
  openSceneFind: (replace?: boolean) => void;
  showSettingsPage: (page: SettingsPage) => void;
  narrowContents: () => boolean;
}

export function createSwitcherController(restore: (el: HTMLElement | null) => void) {
  let opener: HTMLElement | null = null;

  const close = (restoreFocus: boolean) => {
    const target = opener;
    opener = null;
    ui.closeSwitcher();
    if (restoreFocus) void tick().then(() => restore(target));
  };

  const open = (mode: SwitcherMode = 'all') => {
    if (!project.info || project.busy) return;
    if (ui.switcherOpen) {
      if (ui.switcherMode === mode) close(true);
      else ui.switcherMode = mode;
      return;
    }
    if (ui.settingsOpen || hasOtherAppModal()) return;
    const el = document.activeElement;
    opener = el instanceof HTMLElement && el !== document.body ? el : null;
    ui.openSwitcher(mode);
  };

  const getOpener = () => opener;
  const clearOpener = () => {
    opener = null;
  };

  return { open, close, getOpener, clearOpener };
}

export function recordRecentActive(id: string | null): void {
  if (!id || !project.info) return;
  if (codex.isEntry(id)) ui.recordRecent({ kind: 'codex', key: id });
  else if (research.note(id)) ui.recordRecent({ kind: 'research', key: id });
  else {
    const hit = binder.find(id);
    if (hit && !hit.inTrash && hit.node.kind === 'doc') ui.recordRecent({ kind: 'scene', key: id });
  }
}

export function recordRecentResearch(): void {
  const item = research.currentItem;
  if (item && project.info) ui.recordRecent({ kind: 'research', key: item.id ?? item.path });
}

async function createAndOpenNode(kind: 'doc' | 'folder', docType?: 'prose' | 'comic'): Promise<void> {
  if (!binder.tree) return;
  const id = await binder.create(kind, docType ? { docType } : undefined);
  if (!id || kind === 'doc') return;
  binder.renamingId = null;
  board.open({ kind: 'folder', id });
}

function runQuoteCardAction(): void {
  if (ui.view !== 'write' || chapterFlow.open || ui.comicFullMode || !editorSession.activeId) return;
  const hit = binder.find(editorSession.activeId);
  if (!hit || hit.inTrash || hit.node.kind !== 'doc' || hit.node.doc_type === 'comic') return;
  if (editorMode.isComic(editorSession.activeId)) return;
  const view = editorView();
  if (!view) return;
  const sel = view.state.selection.main;
  let text = '';
  if (!sel.empty) {
    text = extractQuoteText(view.state, sel.from, sel.to);
  } else {
    const [first, last] = activeParagraph(view.state);
    const from = view.state.doc.line(first).from;
    const to = view.state.doc.line(last).to;
    text = extractQuoteText(view.state, from, to);
    if (!text) text = extractQuoteText(view.state, 0, Math.min(view.state.doc.length, 800));
  }
  ui.openQuoteCard(text, view.contentDOM, editorSession.activeId);
}

function runBookStudioAction(deps: SwitcherCommandDeps): void {
  if (isMobileOs() || mobile.active || !project.info || project.busy || compile.running || compile.coverBusy) return;
  if (ui.compileOpen && compile.drafts?.pdf) {
    compile.setFormat('pdf');
    editorialModals.openBookStudio();
    return;
  }
  editorialModals.queueBookStudio(project.session);
  deps.openCompile();
  if (!ui.compileOpen) editorialModals.clearQueuedBookStudio();
}

function runMergeNextAction(): void {
  if (ui.view !== 'write' || chapterFlow.open || ui.comicFullMode) return;
  const activeId = editorSession.activeId;
  if (!activeId) return;
  const hit = binder.find(activeId);
  if (!hit || hit.inTrash || hit.node.kind !== 'doc' || (hit.node.doc_type && hit.node.doc_type !== 'prose')) return;
  const siblings = hit.parent?.children ?? [];
  const idx = siblings.findIndex((c) => c.id === activeId);
  const next = idx >= 0 ? siblings[idx + 1] : undefined;
  if (!next || next.kind !== 'doc' || (next.doc_type && next.doc_type !== 'prose')) return;
  void sceneOps.openMergeWithNext(activeId);
}

function runFuriganaAction(): void {
  if (ui.view !== 'write' || chapterFlow.open || ui.comicFullMode || !editorSession.activeId) return;
  const hit = binder.find(editorSession.activeId);
  if (!hit || hit.inTrash || hit.node.kind !== 'doc' || (hit.node.doc_type && hit.node.doc_type !== 'prose')) return;
  const view = editorView();
  if (!view || view.composing) return;
  formatHooks.furigana(view);
}

export function dispatchSwitcherCommand(id: SwitcherCommandId, deps: SwitcherCommandDeps): void {
  const table: Record<SwitcherCommandId, () => void> = {
    'view:write': () => void deps.showView('write'),
    'view:corkboard': () => void deps.showView('corkboard'),
    'view:outliner': () => void deps.showView('outliner'),
    'view:plot': () => void deps.showView('plot'),
    'view:plan': () =>
      void leaveSearchForNav(() => {
        ui.closeNarrowContents();
        ui.plotSub = 'plan';
        ui.view = 'plan';
      }, giveKeysToActiveView),
    'view:timeline': () => deps.openTimeline(),
    'view:codex': () => { ui.codexTab = 'cast'; ui.codexSub = 'cast'; void deps.openRoom('codex'); },
    'view:family': () => { ui.codexTab = 'family'; ui.codexSub = 'family'; void deps.openRoom('codex'); },
    'view:pinboard': () => { ui.codexTab = 'pinboard'; ui.codexSub = 'pinboard'; void deps.openRoom('codex'); },
    'view:series': () => { series.codexSubView = 'codex'; ui.codexTab = 'series'; ui.codexSub = 'series'; void deps.openRoom('codex'); },
    'view:series-timeline': () => {
      if (!series.currentSeries) return;
      series.codexSubView = 'timeline';
      ui.codexTab = 'series';
      ui.codexSub = 'series';
      void deps.openRoom('codex');
    },
    'view:names': () =>
      void leaveSearchForNav(() => {
        ui.closeNarrowContents();
        ui.codexSub = 'names';
        ui.view = 'names';
      }, giveKeysToActiveView),
    'view:history': () => void deps.showView('history'),
    'view:history-online': () => {
      if (!syncHooks.onlineHistoryAvailable) return;
      history.tab = 'online';
      void deps.showView('history');
    },
    'view:research': () =>
      void leaveSearchForNav(() => {
        ui.closeNarrowContents();
        if (!research.currentItem && research.items.length > 0) void research.open(research.items[0]);
        else ui.view = 'research';
      }, giveKeysToActiveView),
    'action:new-scene': () => void createAndOpenNode('doc', 'prose'),
    'action:new-comic-chapter': () => void createAndOpenNode('doc', 'comic'),
    'action:new-chapter': () => void createAndOpenNode('folder'),
    'action:snapshot': () => deps.openSnapshot(),
    'action:compile': () => deps.openCompile(),
    'action:book-studio': () => runBookStudioAction(deps),
    'action:web-copy': () => {
      const scope = resolveWebCopyScope();
      if (scope) editorialModals.openWebCopy(scope);
    },
    'action:docx-review': () => {
      if (!isMobileOs() && project.info && !project.busy) editorialModals.openDocxReview();
    },
    'action:backup-save': () => {
      if (project.info && !project.busy) confirmAndExportBackup(() => project.exportBackup());
    },
    'action:publish': () => publishHooks.openSheet(),
    'action:settings': () => void deps.openSettings(),
    'action:focus': () => void deps.setFocus(!ui.focus),
    'action:veil': () => {
      if (!ui.focus) void deps.setFocus(true).then(() => ui.focus && drafting.setVeil(true));
      else drafting.toggleVeil();
    },
    'action:typewriter': () => settings.set('typewriterScroll', !settings.typewriterScroll),
    'action:sprint': () => {
      ui.veilPopoverOpen = false;
      ui.sprintAnchor = ui.focus ? 'focus' : 'meter';
      ui.sprintPopoverOpen = true;
    },
    'action:quote-card': () => runQuoteCardAction(),
    'action:contents': () => {
      if (deps.narrowContents()) ui.narrowContentsOpen = !ui.narrowContentsOpen;
      else settings.toggleContents();
    },
    'action:scene-find': () => deps.openSceneFind(false),
    'action:keep-beside-current': () => keepBeside.pinActive(),
    'action:keep-beside-swap': () => void keepBeside.swap(),
    'action:keep-beside-close': () => keepBeside.close(),
    'action:lens-dialogue': () => {
      if (ui.view !== 'write') void deps.showView('write');
      craftLenses.setLens('dialogue');
    },
    'action:lens-repeats': () => {
      if (ui.view !== 'write') void deps.showView('write');
      craftLenses.setLens('repeats');
    },
    'action:lens-words': () => {
      if (ui.view !== 'write') void deps.showView('write');
      craftLenses.setLens('words');
      ui.lensPopoverOpen = true;
    },
    'action:lens-off': () => craftLenses.clear(),
    'action:cuttings': () => {
      if (ui.view !== 'write') void deps.showView('write');
      cuttings.toggle(mobile.isCompact);
    },
    'action:split-scene': () => {
      if (ui.view !== 'write') void deps.showView('write');
      sceneOps.openSplitModal();
    },
    'action:merge-next': () => runMergeNextAction(),
    'action:furigana': () => runFuriganaAction(),
    'action:chapter-flow': () => {
      if (ui.view !== 'write') void deps.showView('write');
      void chapterFlow.openForActiveScene();
    },
    'action:read-aloud': () => {
      if (ui.view !== 'write') void deps.showView('write');
      void readAloud.startFromEditor(false);
    },
    'action:search': () => deps.openSearch(),
    'action:series': () => series.openModal(),
    'action:help': () => deps.showSettingsPage('help'),
  };
  table[id]();
}
