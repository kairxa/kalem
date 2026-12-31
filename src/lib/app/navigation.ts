import { tick } from 'svelte';
import type { BinderNode } from '../ipc';
import { mobile } from '../mobile/hooks.svelte';
import { binder } from '../stores/binder.svelte';
import { board, isBoardView } from '../stores/board.svelte';
import { codex } from '../stores/codex.svelte';
import { collections } from '../stores/collections.svelte';
import { conflicts } from '../stores/conflicts.svelte';
import { deskDock } from '../stores/deskDock.svelte';
import { editorialModals } from '../stores/editorialModals.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { history } from '../stores/history.svelte';
import { project } from '../stores/project.svelte';
import { clip } from '../stores/research.svelte';
import { revision } from '../stores/revision.svelte';
import { search } from '../stores/search.svelte';
import { sceneFind } from '../stores/sceneFind.svelte';
import { settings } from '../stores/settings.svelte';
import type { Room } from '../stores/spine';
import { ui, type TabView } from '../stores/ui.svelte';

export interface RoomNavDeps {
  showView: (view: TabView) => Promise<void>;
  openTimeline: () => void;
}

let pendingCodexFocus = false;
let prevContentsVisible = false;

export function syncSearchDrawerVisibility(open: boolean): void {
  if (open && !prevContentsVisible && search.open) search.show(true);
  else if (!open && prevContentsVisible && search.open) search.confirming = false;
  prevContentsVisible = open;
}

export function consumePendingCodexFocus(): boolean {
  if (!pendingCodexFocus) return false;
  pendingCodexFocus = false;
  return true;
}

function focusWriteDesk(): void {
  if (editorSession.activeId) editorSession.focus();
  else document.querySelector<HTMLElement>('[data-testid="editor-empty-book"] button')?.focus();
}

function focusRoomFallback(): void {
  if (ui.view === 'codex' || ui.view === 'names') {
    const el = document.querySelector<HTMLElement>('[data-testid="codex-view"] button, main.desk section.names button');
    if (el) {
      pendingCodexFocus = false;
      el.focus();
      return;
    }
    if (ui.view === 'codex') {
      pendingCodexFocus = true;
      return;
    }
  }
  pendingCodexFocus = false;
  const history = document.querySelector('[data-testid="history-view"]');
  const target =
    history?.querySelector<HTMLElement>('[data-testid="history-list"] [tabindex="0"]') ??
    history?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]');
  if (target) target.focus();
  else (document.activeElement as HTMLElement | null)?.blur();
}

export async function leaveSearchForNav(run: () => void | Promise<void>, onReturnFocus: () => void): Promise<void> {
  const fromSearch = search.open && (document.querySelector('[data-testid="search-panel"]')?.contains(document.activeElement) ?? false);
  pendingCodexFocus = false;
  search.invalidateJump();
  if (search.open) search.hide();
  await run();
  if (!fromSearch) return;
  await tick();
  const active = document.activeElement;
  if (!active || active === document.body || document.querySelector('[data-testid="search-panel"]')?.contains(active)) {
    onReturnFocus();
  }
}

export function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof Element)) return false;
  return !!target.closest('input, textarea, select, [contenteditable=""], [contenteditable="true"], .cm-editor');
}

export function isLocalQuestionOwner(): boolean {
  if (ui.view === 'plot' || ui.view === 'plan' || ui.view === 'timeline') return true;
  if (ui.comicDialogClose) return true;
  return !!document.querySelector('[role="menu"], [role="dialog"], [data-chrome="popover"]');
}

export function firstManuscriptDoc(node: BinderNode | null | undefined): string | null {
  if (!node) return null;
  if (node.kind === 'doc') return node.id;
  for (const child of node.children) {
    const found = firstManuscriptDoc(child);
    if (found) return found;
  }
  return null;
}

let lastSceneId: string | null = null;

export function resetLastScene(): void {
  lastSceneId = null;
}

export function rememberActiveScene(projectId: string | null = null): void {
  const id = editorSession.activeId;
  if (!id) return;
  const hit = binder.find(id);
  if (hit && !hit.inTrash && hit.node.kind === 'doc') {
    lastSceneId = id;
    if (projectId) settings.setLastScene(projectId, id);
  }
}

export function syncRoomSubs(): void {
  const v = ui.view;
  if (v === 'plot' || v === 'plan' || v === 'timeline') ui.plotSub = v;
  else if (v === 'names') ui.codexSub = 'names';
  else if (v === 'codex') ui.codexSub = ui.codexTab;
}

export async function leaveCodexEntry(): Promise<boolean> {
  const activeId = editorSession.activeId;
  if (!codex.isEntry(activeId)) return false;
  const remembered = lastSceneId ? binder.find(lastSceneId) : null;
  const target =
    remembered && !remembered.inTrash && remembered.node.kind === 'doc'
      ? lastSceneId
      : firstManuscriptDoc(binder.tree?.manuscript);
  ui.view = 'write';
  if (target) {
    binder.selectedId = target;
    await editorSession.open(target, { holdInput: true });
  } else if (activeId) {
    await editorSession.flush(activeId);
    if (editorSession.activeId === activeId) editorSession.close(activeId);
  }
  return true;
}

function openBoardRoom(): void {
  if (ui.view !== 'corkboard' && ui.view !== 'outliner') editorSession.cancelHeldInput();
  board.openDefault();
}

function openPlotRoom(deps: RoomNavDeps): Promise<void> | void {
  if (ui.plotSub === 'timeline') return deps.openTimeline();
  if (ui.plotSub === 'plan') {
    if (ui.view !== 'plan') editorSession.cancelHeldInput();
    ui.view = 'plan';
    return;
  }
  return deps.showView('plot');
}

function openCodexRoom(): void {
  if (ui.codexSub === 'names') {
    if (ui.view !== 'names') editorSession.cancelHeldInput();
    ui.view = 'names';
    return;
  }
  if (ui.view !== 'codex') editorSession.cancelHeldInput();
  ui.codexTab = ui.codexSub;
  ui.view = 'codex';
}

export function dispatchRoom(room: Room, deps: RoomNavDeps): Promise<void> | void {
  if (room !== 'write') deskDock.closeChapterFlowIfOpen();
  switch (room) {
    case 'write':
      return deps.showView('write');
    case 'board':
      return openBoardRoom();
    case 'plot':
      return openPlotRoom(deps);
    case 'codex':
      return openCodexRoom();
    case 'history':
      if (conflicts.count) history.tab = 'conflicts';
      return deps.showView('history');
  }
}

export function hasAppModal(): boolean {
  return (
    ui.switcherOpen ||
    ui.snapshotOpen ||
    !!collections.editing ||
    !!ui.templatePicker ||
    ui.compileOpen ||
    ui.publishOpen ||
    ui.quoteCardOpen ||
    !!ui.confirm ||
    ui.importOpen ||
    clip.open ||
    !!revision.compare ||
    !!ui.familyPanel ||
    ui.reportOpen ||
    !!ui.codexKindSheet ||
    !!ui.comicDialogClose ||
    editorialModals.anyOpen ||
    deskDock.hasDeskModal()
  );
}

export function hasOtherAppModal(): boolean {
  return (
    ui.snapshotOpen ||
    !!collections.editing ||
    !!ui.templatePicker ||
    ui.compileOpen ||
    ui.publishOpen ||
    ui.quoteCardOpen ||
    !!ui.confirm ||
    ui.importOpen ||
    clip.open ||
    !!revision.compare ||
    !!ui.familyPanel ||
    ui.reportOpen ||
    !!ui.codexKindSheet ||
    !!ui.comicDialogClose ||
    editorialModals.anyOpen ||
    deskDock.hasDeskModal() ||
    ui.hasViewModal
  );
}

export function hasNonSettingsModal(): boolean {
  return hasAppModal() || ui.hasViewModal;
}

export function toggleContentsShortcut(
  e: KeyboardEvent,
  opts: { hasProject: boolean; narrowContents: boolean; contentsOpen: boolean; giveKeysToView: () => void },
): void {
  if (!opts.hasProject || ui.focus) return;
  e.preventDefault();
  if (mobile.isCompact) {
    if (mobile.contentsOpen) mobile.closeContents();
    else mobile.openContents('manuscript');
    return;
  }
  const wasOpen = opts.contentsOpen;
  const hadFocus = !!document.getElementById('contents')?.contains(document.activeElement);
  if (opts.narrowContents) {
    if (search.open) search.hide();
    ui.narrowContentsOpen = !ui.narrowContentsOpen;
  } else {
    settings.toggleContents();
  }
  if (wasOpen && hadFocus) {
    void tick().then(() => opts.giveKeysToView());
  }
}

export function giveKeysToActiveView(): void {
  if (ui.view === 'write') return focusWriteDesk();
  if (isBoardView(ui.view)) {
    (document.activeElement as HTMLElement | null)?.blur();
    board.showSeq++;
    return;
  }
  if (ui.view === 'plot') {
    (document.activeElement as HTMLElement | null)?.blur();
    ui.plotShowSeq++;
    return;
  }
  if (ui.view === 'timeline') {
    document.querySelector<HTMLElement>('[data-timeline-room]')?.focus();
    return;
  }
  if (ui.view === 'plan') {
    const panel = document.querySelector<HTMLElement>('[data-testid="plan-panel"]');
    (panel?.querySelector<HTMLElement>('[data-plan-field]') ?? panel)?.focus();
    return;
  }
  focusRoomFallback();
}

export function dismissNarrowContents(giveKeysToView: () => void): void {
  const hadFocus = !!document.getElementById('contents')?.contains(document.activeElement);
  ui.narrowContentsOpen = false;
  if (search.open) search.hide();
  if (hadFocus) void tick().then(() => giveKeysToView());
}

function dismissModalEscape(
  e: KeyboardEvent,
  opts: { closeSettings: () => Promise<void>; closeSwitcher?: () => void },
): boolean {
  if (!e.defaultPrevented && ui.switcherOpen) {
    e.preventDefault();
    if (opts.closeSwitcher) opts.closeSwitcher();
    else ui.closeSwitcher();
    return true;
  }
  if (!e.defaultPrevented && ui.quoteCardOpen) {
    e.preventDefault();
    const opener = ui.quoteCardOpener;
    ui.closeQuoteCard();
    void tick().then(() => {
      if (opener?.isConnected) opener.focus();
      else giveKeysToActiveView();
    });
    return true;
  }
  if (!e.defaultPrevented && ui.view === 'write' && ui.comicDialogClose) {
    e.preventDefault();
    ui.comicDialogClose();
    return true;
  }
  if (!e.defaultPrevented && deskDock.hasDeskModal()) {
    if (deskDock.dismissDeskModal()) {
      e.preventDefault();
      return true;
    }
  }
  if (ui.settingsOpen && !hasNonSettingsModal()) {
    if (!e.defaultPrevented) {
      e.preventDefault();
      void opts.closeSettings();
    }
    return true;
  }
  return false;
}

export function canOpenSceneFind(): boolean {
  return !!project.info && ui.view === 'write' && !!editorSession.activeId && !ui.comicFullMode && !deskDock.isChapterFlowOpen();
}

export function openSceneFind(replace = false): void {
  if (canOpenSceneFind()) sceneFind.openFromSelection(replace);
}

export function handleSceneFindShortcut(
  e: KeyboardEvent,
  s: { kind: 'sceneFind'; replace: boolean } | { kind: 'sceneFindNav'; dir: 1 | -1 },
): void {
  if (s.kind === 'sceneFind') {
    if (!canOpenSceneFind()) return;
    e.preventDefault();
    sceneFind.openFromSelection(s.replace);
    return;
  }
  if (!sceneFind.open) return;
  e.preventDefault();
  sceneFind.step(s.dir);
}

export function handleQuestionHelp(e: KeyboardEvent, blocked: boolean, openHelp: () => void): void {
  if (e.defaultPrevented || blocked || isEditableTarget(e.target) || isLocalQuestionOwner()) return;
  e.preventDefault();
  openHelp();
}

function dismissFocusPopovers(e: KeyboardEvent, giveKeysToView: () => void): boolean {
  if (ui.lensPopoverOpen) {
    e.preventDefault();
    ui.lensPopoverOpen = false;
    void tick().then(() => giveKeysToView());
    return true;
  }
  if (ui.veilPopoverOpen) {
    e.preventDefault();
    ui.veilPopoverOpen = false;
    void tick().then(() => giveKeysToView());
    return true;
  }
  if (ui.sprintPopoverOpen) {
    e.preventDefault();
    ui.sprintPopoverOpen = false;
    void tick().then(() => {
      const target = [
        ...document.querySelectorAll<HTMLElement>(
          '[data-testid="focus-sprint-btn"], [data-testid="target-meter-sprint-btn"], [data-testid="sprint-floating-pill"], [data-testid="mobile-focus-sprint"], [data-testid="mobile-session-count"]',
        ),
      ].find(
        (el) =>
          el.getClientRects().length > 0 &&
          getComputedStyle(el).visibility !== 'hidden' &&
          !el.closest('[inert]'),
      );
      if (target) target.focus();
      else giveKeysToView();
    });
    return true;
  }
  return false;
}

export function handleEscapeKey(
  e: KeyboardEvent,
  opts: {
    narrowContents: boolean;
    closeSettings: () => Promise<void>;
    closeSwitcher?: () => void;
    exitFocus: () => Promise<void>;
    giveKeysToView: () => void;
  },
): void {
  if (dismissModalEscape(e, opts) || e.defaultPrevented) return;
  if (hasNonSettingsModal()) return;
  if (mobile.formatMoreOpen) {
    e.preventDefault();
    mobile.formatMoreOpen = false;
    return;
  }
  if (ui.view === 'write' && ui.comicReadExit) {
    e.preventDefault();
    ui.comicReadExit();
    return;
  }
  if (sceneFind.open) {
    e.preventDefault();
    sceneFind.close(true);
    return;
  }
  if (!ui.focus && opts.narrowContents && ui.narrowContentsOpen) {
    e.preventDefault();
    dismissNarrowContents(opts.giveKeysToView);
    return;
  }
  if (dismissFocusPopovers(e, opts.giveKeysToView)) return;
  if (deskDock.closeCuttingsIfActive()) {
    e.preventDefault();
    return;
  }
  if (deskDock.stopReadAloudIfVisible()) {
    e.preventDefault();
    return;
  }
  if (deskDock.closeChapterFlowIfOpen()) {
    e.preventDefault();
    return;
  }
  if (ui.view === 'write' && deskDock.clearActiveLens()) {
    e.preventDefault();
    return;
  }
  if (ui.focus) {
    e.preventDefault();
    void opts.exitFocus();
  }
}
