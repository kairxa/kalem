import { t } from '../i18n';
import { ipc, type BinderNode } from '../ipc';
import { binder } from '../stores/binder.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { history } from '../stores/history.svelte';
import { project } from '../stores/project.svelte';
import { topLevelTargets } from '../stores/selection';
import { blockDestructiveIds, hasDirtyOrFailedWrite } from '../stores/sketchFlush';
import { subtreeIds } from '../stores/tree';
import { ui } from '../stores/ui.svelte';
import { CONFIRM_MAX, confirmItem } from '../components/binder/trashConfirm';
import {
  batchState,
  emptyBatchOutcome,
  isBatchClosing,
  normalizeRemainingSelection,
  preflightBatch,
  runBatchLocked,
  type BatchOutcome,
} from './batchOps.svelte';

interface PlacedRoot {
  id: string;
  parentId: string;
  index: number;
  prevSiblingId: string | null;
  nextSiblingId: string | null;
}

interface BatchUndoSpec {
  session: number;
  nav: number;
  prevActiveId: string | null;
  roots: PlacedRoot[];
}

let undoSeq = 0;

function capturePlacements(targets: readonly string[]): PlacedRoot[] {
  const out: PlacedRoot[] = [];
  for (const id of targets) {
    const hit = binder.find(id);
    if (!hit || hit.inTrash || !hit.parent) continue;
    const siblings = hit.parent.children;
    out.push({
      id,
      parentId: hit.parent.id,
      index: hit.index,
      prevSiblingId: hit.index > 0 ? siblings[hit.index - 1].id : null,
      nextSiblingId: hit.index + 1 < siblings.length ? siblings[hit.index + 1].id : null,
    });
  }
  return out;
}

export function computeRestoreIndex(parent: BinderNode, root: PlacedRoot): number {
  const siblings = parent.children.filter((c) => c.id !== root.id);
  if (root.prevSiblingId) {
    const prevIdx = siblings.findIndex((c) => c.id === root.prevSiblingId);
    if (prevIdx >= 0) return prevIdx + 1;
  }
  if (root.nextSiblingId) {
    const nextIdx = siblings.findIndex((c) => c.id === root.nextSiblingId);
    if (nextIdx >= 0) return nextIdx;
  }
  return Math.min(root.index, siblings.length);
}

async function placeRestoredRoot(root: PlacedRoot, session: number): Promise<'ok' | 'unplaced'> {
  const parentHit = binder.find(root.parentId);
  if (!parentHit || parentHit.inTrash || parentHit.node.kind !== 'folder') return 'unplaced';
  const targetIdx = computeRestoreIndex(parentHit.node, root);
  const curIdx = parentHit.node.children.findIndex((c) => c.id === root.id);
  if (curIdx === targetIdx) return 'ok';
  let movedOk = false;
  await binder.runMoveJob(async () => {
    if (session !== project.session || project.busy) return;
    try {
      const moved = await ipc.nodeMove(root.id, root.parentId, targetIdx);
      if (session === project.session) {
        binder.setTree(moved);
        movedOk = true;
      }
    } catch (e) {
      ui.report(e);
      if (session === project.session) await binder.refresh();
    }
  });
  return movedOk ? 'ok' : 'unplaced';
}

async function restoreAndPlaceRoot(root: PlacedRoot, session: number): Promise<'ok' | 'unplaced' | 'failed'> {
  try {
    const tree = await ipc.nodeRestore(root.id);
    if (session !== project.session) return 'failed';
    binder.setTree(tree);
  } catch (e) {
    ui.report(e);
    if (session === project.session) await binder.refresh();
    return 'failed';
  }
  return placeRestoredRoot(root, session);
}

async function reopenRestoredActive(spec: BatchUndoSpec, restored: readonly PlacedRoot[]): Promise<void> {
  if (
    project.session !== spec.session ||
    !spec.prevActiveId ||
    editorSession.activeId ||
    editorSession.openingId !== null ||
    editorSession.openSeq !== spec.nav
  ) {
    return;
  }
  const activeId = spec.prevActiveId;
  const inRestored = restored.some((r) => {
    const hit = binder.find(r.id);
    return hit ? subtreeIds(hit.node).includes(activeId) : false;
  });
  const live = binder.find(activeId);
  if (!inRestored || !live || live.inTrash || live.node.kind !== 'doc') return;
  await editorSession.open(activeId, {
    shouldApply: () => project.session === spec.session && !editorSession.activeId,
  });
  if (project.session === spec.session && editorSession.activeId === activeId) {
    binder.selectedId = activeId;
  }
}

async function undoBatchTrash(spec: BatchUndoSpec, onAccepted: () => void): Promise<void> {
  await runBatchLocked(async () => {
    if (project.session !== spec.session || project.busy || !binder.tree) return;
    onAccepted();
    const inTrash = new Set(binder.tree.trash.map((n) => n.id));
    const surviving = spec.roots.filter((r) => inTrash.has(r.id));
    if (surviving.length === 0) return;

    const restored: PlacedRoot[] = [];
    let incomplete = surviving.length < spec.roots.length;
    for (const root of surviving) {
      if (project.session !== spec.session || project.busy) {
        incomplete = true;
        break;
      }
      const res = await restoreAndPlaceRoot(root, spec.session);
      if (res === 'failed') {
        incomplete = true;
        break;
      }
      restored.push(root);
      if (res === 'unplaced') incomplete = true;
    }

    await reopenRestoredActive(spec, restored);

    const msg = incomplete
      ? t('toast.restoredPartial', { count: restored.length, total: spec.roots.length })
      : t('toast.restoredMany', { count: restored.length });
    ui.toast(msg, incomplete ? 'warn' : 'info', { key: 'batch-op' });
  }, undefined);
}

async function trashOneTarget(id: string, session: number): Promise<boolean> {
  const hit = binder.find(id);
  if (!hit || hit.inTrash) return false;
  const subIds = subtreeIds(hit.node);
  if (editorSession.openingId !== null && subIds.includes(editorSession.openingId)) return false;
  const openSubtree = subIds.filter((sub) => editorSession.isOpen(sub));
  if (openSubtree.length && hasDirtyOrFailedWrite(editorSession.docs, openSubtree)) return false;
  const unblock = blockDestructiveIds(subIds);
  try {
    const nextTree = await ipc.nodeTrash(id);
    if (session !== project.session) return false;
    binder.setTree(nextTree);
    const stillOpen = subIds.filter((sub) => editorSession.isOpen(sub));
    if (stillOpen.length) {
      const unsafe = await editorSession.secure(stillOpen);
      if (session !== project.session) return true;
      for (const openId of stillOpen) editorSession.close(openId);
      if (unsafe.length) {
        const title = editorSession.docs[unsafe[0]]?.title ?? hit.node.title;
        ui.toast(t('toast.trashedUnsavedKept', { title }), 'error', { key: `trash:${id}` });
      }
    }
    return true;
  } catch (e) {
    ui.report(e);
    return false;
  } finally {
    unblock();
  }
}

function emitBatchUndoToast(spec: BatchUndoSpec): void {
  let undone = false;
  const key = `trash-undo:batch:${++undoSeq}`;
  const text = t('toast.trashedMany', { count: spec.roots.length });
  ui.toast(text, 'info', {
    key,
    ms: 8000,
    action: {
      label: t('toast.undo'),
      keepOpen: true,
      run: () => {
        if (undone || batchState.busy || isBatchClosing() || project.busy) return;
        void undoBatchTrash(spec, () => {
          undone = true;
          ui.dismissKey(key);
        });
      },
    },
  });
}

export async function trashManyWithUndo(
  ids: readonly string[],
  historyEnabled: boolean,
  onSingleOutliner?: (id: string) => void,
): Promise<BatchOutcome> {
  return runBatchLocked(async () => {
    const session = project.session;
    const surface = binder.multiSurface;
    if (!binder.tree) return emptyBatchOutcome(true);
    const targets = topLevelTargets(ids, binder.tree);
    if (targets.length === 0) return emptyBatchOutcome(false);

    if (!(await preflightBatch(targets, session))) {
      ui.toast(t('batch.saveFailed'), 'error', { key: 'batch-op' });
      return { ...emptyBatchOutcome(true), unattempted: [...targets] };
    }
    if (historyEnabled) {
      try {
        await ipc.historyCheckpoint('before_delete');
      } catch (e) {
        ui.report(e);
        return { ...emptyBatchOutcome(true), unattempted: [...targets] };
      }
    }

    const placementById = new Map(capturePlacements(targets).map((p) => [p.id, p]));
    const prevActiveId = editorSession.activeId;
    const nav = editorSession.openSeq;
    const succeededSet = new Set<string>();
    const failed: string[] = [];
    const unattempted: string[] = [];
    const reverseOrder = [...targets].reverse();

    for (let i = 0; i < reverseOrder.length; i++) {
      const id = reverseOrder[i];
      if (session !== project.session || project.busy || !binder.tree) {
        unattempted.push(...reverseOrder.slice(i));
        break;
      }
      if (await trashOneTarget(id, session)) {
        succeededSet.add(id);
      } else {
        failed.push(id);
        unattempted.push(...reverseOrder.slice(i + 1));
        break;
      }
    }

    const succeededForward = targets.filter((id) => succeededSet.has(id));
    const succeededRoots = succeededForward
      .map((id) => placementById.get(id))
      .filter((p): p is PlacedRoot => p !== undefined);

    if (succeededRoots.length > 0 && session === project.session) {
      emitBatchUndoToast({ session, nav, prevActiveId, roots: succeededRoots });
    }
    if (failed.length || unattempted.length) {
      const remaining = targets.filter((id) => failed.includes(id) || unattempted.includes(id));
      normalizeRemainingSelection(surface, remaining, onSingleOutliner);
      const msg = t('batch.partialFailed', { done: succeededRoots.length, total: targets.length });
      ui.toast(msg, 'error', { key: 'batch-op' });
      return { succeeded: succeededForward, failed, skipped: [], unattempted, aborted: true };
    }
    binder.clearMulti();
    return { succeeded: succeededForward, failed: [], skipped: [], unattempted: [], aborted: false };
  }, emptyBatchOutcome(true));
}

export async function confirmBatchTrash(
  ids: readonly string[],
  opener: HTMLElement | null = null,
  onSingleOutliner?: (id: string) => void,
): Promise<void> {
  if (batchState.busy || isBatchClosing() || project.busy || !binder.tree) return;
  const session = project.session;
  const surface = binder.multiSurface;
  const targets = topLevelTargets(ids, binder.tree);
  if (targets.length === 0) return;

  const historyEnabled = await history.checkEnabled({ fresh: true });
  if (session !== project.session || project.busy || batchState.busy || isBatchClosing() || !binder.tree) return;
  if (historyEnabled === null) {
    ui.toast(t('batch.historyUnknown'), 'error', { key: 'batch-op' });
    return;
  }

  const liveTargets = topLevelTargets(targets, binder.tree);
  const nodes = liveTargets
    .map((id) => binder.find(id)?.node)
    .filter((n): n is BinderNode => n !== undefined);
  if (nodes.length === 0) return;
  const items = nodes.slice(0, CONFIRM_MAX).map(confirmItem);

  ui.confirm = {
    title: t('batch.trashTitle', { count: nodes.length }),
    note: historyEnabled ? t('batch.trashBody') : t('batch.trashBodyNoHistory'),
    items,
    more: Math.max(0, nodes.length - items.length),
    ok: t('batch.trashAction'),
    tone: 'danger',
    run: async () => {
      if (project.session !== session || project.busy) return false;
      const outcome = await trashManyWithUndo(liveTargets, historyEnabled, onSingleOutliner);
      return outcome.succeeded.length > 0;
    },
    afterRun: () => {
      if (project.session !== session) return;
      if (opener?.isConnected) opener.focus();
      else {
        const selector = surface === 'outliner' ? '[data-testid="outliner-row"] [tabindex="0"]' : '[role="treeitem"][tabindex="0"]';
        document.querySelector<HTMLElement>(selector)?.focus();
      }
    },
  };
}
