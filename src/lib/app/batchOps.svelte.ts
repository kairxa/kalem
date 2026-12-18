import { t } from '../i18n';
import { ipc, type BinderNode, type MetaPatch } from '../ipc';
import { binder } from '../stores/binder.svelte';
import { board } from '../stores/board.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import { eligibleBatchTargets, topLevelTargets, type MultiSurface } from '../stores/selection';
import {
  dispatchInlineCommit,
  flushSketch,
  flushStoryboardDrafts,
  hasDirtyOrFailedWrite,
  isBatchLockedForTeardown,
  registerBatchSettler,
  settleInlineSaves,
} from '../stores/sketchFlush';
import { subtreeIds } from '../stores/tree';
import { ui } from '../stores/ui.svelte';

export const batchState = $state({ busy: false });

export interface BatchOutcome {
  succeeded: string[];
  failed: string[];
  skipped: string[];
  unattempted: string[];
  aborted: boolean;
}

let activeBatch: Promise<void> | null = null;
let closingBatch = false;

export function isBatchClosing(): boolean {
  return closingBatch || isBatchLockedForTeardown();
}

export function emptyBatchOutcome(aborted = false): BatchOutcome {
  return { succeeded: [], failed: [], skipped: [], unattempted: [], aborted };
}

async function settleBatch(): Promise<void> {
  closingBatch = true;
  try {
    while (activeBatch) {
      await activeBatch.catch(() => {});
    }
  } finally {
    closingBatch = false;
  }
}

registerBatchSettler(settleBatch, () => activeBatch !== null);

export async function runBatchLocked<T>(fn: () => Promise<T>, fallback: T): Promise<T> {
  if (isBatchClosing() || activeBatch || project.busy || !project.info) return fallback;
  let release!: () => void;
  activeBatch = new Promise<void>((r) => {
    release = r;
  });
  batchState.busy = true;
  try {
    return await fn();
  } finally {
    batchState.busy = false;
    activeBatch = null;
    release();
  }
}

function collectAffectedDocs(rootIds: readonly string[]): { docIds: string[]; hasComic: boolean } {
  const docIds: string[] = [];
  let hasComic = false;
  for (const id of rootIds) {
    const hit = binder.find(id);
    if (!hit || hit.inTrash) continue;
    for (const subId of subtreeIds(hit.node)) {
      const sub = binder.find(subId);
      if (!sub || sub.node.kind !== 'doc') continue;
      docIds.push(subId);
      if (sub.node.doc_type === 'comic') hasComic = true;
    }
  }
  return { docIds, hasComic };
}

async function flushOpenTargets(targetRoots: readonly string[]): Promise<boolean> {
  const { docIds, hasComic } = collectAffectedDocs(targetRoots);
  if (editorSession.openingId !== null && docIds.includes(editorSession.openingId)) return false;
  const activeNode = editorSession.activeId ? binder.find(editorSession.activeId)?.node : null;
  if ((hasComic || activeNode?.doc_type === 'comic') && !(await flushSketch({ closing: false, allowDiscard: false }))) {
    return false;
  }
  if (!(await binder.settleMeta())) return false;
  const affectedOpen = docIds.filter((id) => editorSession.isOpen(id));
  if (!affectedOpen.length) return true;
  const unsafe = await editorSession.secure(affectedOpen);
  return unsafe.length === 0 && !hasDirtyOrFailedWrite(editorSession.docs, affectedOpen);
}

export async function preflightBatch(targetRoots: readonly string[], session: number): Promise<boolean> {
  if (session !== project.session || project.busy || !binder.tree) return false;
  const commitOk = await dispatchInlineCommit();
  const inlineOk = await settleInlineSaves();
  if (!commitOk || !inlineOk) {
    await binder.settleMeta();
    return false;
  }
  if (!(await flushStoryboardDrafts())) return false;
  if (!(await flushOpenTargets(targetRoots))) return false;
  return session === project.session && !project.busy && !!binder.tree;
}

export function normalizeRemainingSelection(
  surface: MultiSurface | null,
  remaining: readonly string[],
  onSingleOutliner?: (id: string) => void,
): void {
  if (remaining.length >= 2 && surface) {
    binder.setMulti(surface, remaining, remaining[0], remaining[0]);
    return;
  }
  binder.clearMulti();
  if (remaining.length !== 1) return;
  const sole = remaining[0];
  if (surface === 'outliner') {
    board.focusId = sole;
    onSingleOutliner?.(sole);
  } else if (surface === 'binder') {
    void binder.select(sole);
  }
}

async function runSequentialTargets(
  targets: readonly string[],
  skipped: readonly string[],
  session: number,
  surface: MultiSurface | null,
  apply: (id: string) => Promise<boolean>,
  onSingleOutliner?: (id: string) => void,
): Promise<BatchOutcome> {
  const succeeded: string[] = [];
  const failed: string[] = [];
  const unattempted: string[] = [];
  for (let i = 0; i < targets.length; i++) {
    const id = targets[i];
    if (session !== project.session || project.busy) {
      unattempted.push(...targets.slice(i));
      break;
    }
    if (!(await apply(id))) {
      binder.acknowledgeMetaFailure(id);
      failed.push(id);
      unattempted.push(...targets.slice(i + 1));
      break;
    }
    succeeded.push(id);
  }
  if (failed.length || unattempted.length) {
    normalizeRemainingSelection(surface, [...failed, ...unattempted], onSingleOutliner);
    const msg = t('batch.partialFailed', { done: succeeded.length, total: targets.length });
    ui.toast(msg, 'error', { key: 'batch-op' });
    return { succeeded, failed, skipped: [...skipped], unattempted, aborted: true };
  }
  const msg =
    skipped.length > 0
      ? t('batch.updatedWithSkipped', { count: succeeded.length, skipped: skipped.length })
      : t('batch.updated', { count: succeeded.length });
  ui.toast(msg, 'info', { key: 'batch-op' });
  return { succeeded, failed, skipped: [...skipped], unattempted, aborted: false };
}

export async function batchSetMeta(
  ids: readonly string[],
  patch: MetaPatch,
  kind: 'status' | 'label',
  onSingleOutliner?: (id: string) => void,
): Promise<BatchOutcome> {
  return runBatchLocked(async () => {
    const session = project.session;
    const surface = binder.multiSurface;
    if (!binder.tree) return emptyBatchOutcome(true);
    const { all, docs, folders } = eligibleBatchTargets(ids, binder.tree);
    const targets = kind === 'status' ? docs : all;
    const skipped = kind === 'status' ? folders : [];
    if (targets.length === 0) return { ...emptyBatchOutcome(false), skipped };
    if (!(await preflightBatch(targets, session))) {
      ui.toast(t('batch.saveFailed'), 'error', { key: 'batch-op' });
      return { ...emptyBatchOutcome(true), skipped, unattempted: [...targets] };
    }
    return runSequentialTargets(targets, skipped, session, surface, (id) => binder.setMeta(id, patch), onSingleOutliner);
  }, emptyBatchOutcome(true));
}

export async function batchSetCompile(
  ids: readonly string[],
  include: boolean,
  onSingleOutliner?: (id: string) => void,
): Promise<BatchOutcome> {
  return runBatchLocked(async () => {
    const session = project.session;
    const surface = binder.multiSurface;
    if (!binder.tree) return emptyBatchOutcome(true);
    const { all } = eligibleBatchTargets(ids, binder.tree);
    if (all.length === 0) return emptyBatchOutcome(false);
    if (!(await preflightBatch(all, session))) {
      ui.toast(t('batch.saveFailed'), 'error', { key: 'batch-op' });
      return { ...emptyBatchOutcome(true), unattempted: [...all] };
    }
    return runSequentialTargets(all, [], session, surface, (id) => binder.setCompile(id, include), onSingleOutliner);
  }, emptyBatchOutcome(true));
}

function isDescendantOrSelf(node: BinderNode, targetId: string): boolean {
  return subtreeIds(node).includes(targetId);
}

function partitionMoveTargets(topLevel: readonly string[], destFolderId: string): { toMove: string[]; skipped: string[] } | null {
  const destHit = binder.find(destFolderId);
  if (!destHit || destHit.inTrash || destHit.node.kind !== 'folder') return null;
  const toMove: string[] = [];
  const skipped: string[] = [];
  for (const id of topLevel) {
    const hit = binder.find(id);
    if (!hit || hit.inTrash) continue;
    if (isDescendantOrSelf(hit.node, destFolderId)) return null;
    if (hit.parent?.id === destFolderId) skipped.push(id);
    else toMove.push(id);
  }
  return { toMove, skipped };
}

async function moveOneTarget(id: string, destFolderId: string, session: number): Promise<'moved' | 'skipped' | 'failed'> {
  const liveNode = binder.find(id);
  const liveDest = binder.find(destFolderId);
  if (!liveNode || liveNode.inTrash || !liveDest || liveDest.inTrash || liveDest.node.kind !== 'folder') return 'failed';
  if (isDescendantOrSelf(liveNode.node, destFolderId)) return 'failed';
  if (liveNode.parent?.id === destFolderId) return 'skipped';
  try {
    const nextTree = await ipc.nodeMove(id, destFolderId, liveDest.node.children.length);
    if (session !== project.session) return 'failed';
    binder.setTree(nextTree);
    return 'moved';
  } catch (e) {
    ui.report(e);
    if (session === project.session) await binder.refresh();
    return 'failed';
  }
}

export async function batchMoveToFolder(
  ids: readonly string[],
  destFolderId: string,
  onSingleOutliner?: (id: string) => void,
): Promise<BatchOutcome> {
  return runBatchLocked(async () => {
    const session = project.session;
    const surface = binder.multiSurface;
    if (!binder.tree) return emptyBatchOutcome(true);
    const partitioned = partitionMoveTargets(topLevelTargets(ids, binder.tree), destFolderId);
    if (!partitioned) return emptyBatchOutcome(true);
    const { toMove, skipped } = partitioned;
    if (toMove.length === 0) {
      binder.clearMulti();
      return { ...emptyBatchOutcome(false), skipped };
    }
    if (!(await preflightBatch(toMove, session))) {
      ui.toast(t('batch.saveFailed'), 'error', { key: 'batch-op' });
      return { ...emptyBatchOutcome(true), skipped, unattempted: [...toMove] };
    }
    const succeeded: string[] = [];
    const failed: string[] = [];
    const unattempted: string[] = [];
    await binder.runMoveJob(async () => {
      for (let i = 0; i < toMove.length; i++) {
        const id = toMove[i];
        if (session !== project.session || project.busy || !binder.tree) {
          unattempted.push(...toMove.slice(i));
          break;
        }
        const status = await moveOneTarget(id, destFolderId, session);
        if (status === 'moved') succeeded.push(id);
        else if (status === 'skipped') skipped.push(id);
        else {
          failed.push(id);
          unattempted.push(...toMove.slice(i + 1));
          break;
        }
      }
    });
    if (failed.length || unattempted.length) {
      normalizeRemainingSelection(surface, [...failed, ...unattempted], onSingleOutliner);
      const msg = t('batch.partialFailed', { done: succeeded.length, total: toMove.length });
      ui.toast(msg, 'error', { key: 'batch-op' });
      return { succeeded, failed, skipped, unattempted, aborted: true };
    }
    binder.toggle(destFolderId, true);
    binder.clearMulti();
    const msg = t('batch.moved', { count: succeeded.length });
    ui.toast(msg, 'info', { key: 'batch-op' });
    return { succeeded, failed, skipped, unattempted, aborted: false };
  }, emptyBatchOutcome(true));
}
