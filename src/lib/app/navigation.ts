import type { BinderNode } from '../ipc';
import { binder } from '../stores/binder.svelte';
import { board } from '../stores/board.svelte';
import { codex } from '../stores/codex.svelte';
import { conflicts } from '../stores/conflicts.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { history } from '../stores/history.svelte';
import type { Room } from '../stores/spine';
import { ui, type TabView } from '../stores/ui.svelte';

export interface RoomNavDeps {
  showView: (view: TabView) => Promise<void>;
  openTimeline: () => void;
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

function firstManuscriptDoc(node: BinderNode | null | undefined): string | null {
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

export function rememberActiveScene(): void {
  const id = editorSession.activeId;
  if (!id) return;
  const hit = binder.find(id);
  if (hit && !hit.inTrash && hit.node.kind === 'doc') lastSceneId = id;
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
