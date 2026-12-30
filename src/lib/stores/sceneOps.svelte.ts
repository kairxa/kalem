import { tick } from 'svelte';
import { t } from '../i18n';
import {
  ipc,
  KalemError,
  type MergeCompileChoice,
  type MergeSeparator,
  type ScenesMergePreview,
} from '../ipc';
import { preflightBatch, runBatchLocked } from '../app/batchOps.svelte';
import { describeSceneOpsError } from '../writing/sceneOpsErrors';
import { binder } from './binder.svelte';
import { deskDock } from './deskDock.svelte';
import { editorSession } from './editorSession.svelte';
import { setSceneOpFrozen } from './editorSessionExtra';
import { keepBeside } from './keepBeside.svelte';
import { project } from './project.svelte';
import { ui } from './ui.svelte';

interface SplitModalState {
  docId: string;
  splitUtf16: number;
  part1Words: number;
  part2Words: number;
  part2Preview: string;
  defaultTitle: string;
}

function countWords(text: string): number {
  const trimmed = text.trim();
  return trimmed ? trimmed.split(/\s+/).length : 0;
}

function previewStillMatches(expected: ScenesMergePreview, fresh: ScenesMergePreview): boolean {
  if (expected.ordered_ids.length !== fresh.ordered_ids.length) return false;
  for (let i = 0; i < expected.ordered_ids.length; i++) {
    if (expected.ordered_ids[i] !== fresh.ordered_ids[i]) return false;
  }
  if (expected.items.length !== fresh.items.length) return false;
  for (let i = 0; i < expected.items.length; i++) {
    if (
      expected.items[i].id !== fresh.items[i].id ||
      expected.items[i].body_hash !== fresh.items[i].body_hash ||
      expected.items[i].file_hash !== fresh.items[i].file_hash
    ) {
      return false;
    }
  }
  return true;
}

class SceneOpsStore {
  splitModal = $state<SplitModalState | null>(null);
  mergeModal = $state<ScenesMergePreview | null>(null);
  modalError = $state<string | null>(null);
  busy = $state(false);
  #activeUndoToastId: number | null = null;
  #activeUndoToken: string | null = null;
  #undoTree: unknown = null;

  constructor() {
    const hook = () => this.reset();
    if (typeof project?.onSession === 'function') project.onSession(hook);
    else queueMicrotask(() => project?.onSession?.(hook));
    deskDock.registerSceneOpsModal(
      () => this.hasModal,
      () => {
        if (this.busy) return false;
        return this.closeModals();
      },
    );
  }

  get hasModal(): boolean {
    return this.splitModal !== null || this.mergeModal !== null;
  }

  invalidateUndo(): void {
    this.#activeUndoToken = null;
    this.#undoTree = null;
    if (this.#activeUndoToastId !== null) {
      ui.dismiss(this.#activeUndoToastId);
      this.#activeUndoToastId = null;
    }
  }

  onTreeChanged(tree: unknown): void {
    if (this.#activeUndoToken && tree !== this.#undoTree) {
      this.invalidateUndo();
    }
  }

  closeModals(): boolean {
    this.modalError = null;
    if (this.splitModal) {
      this.splitModal = null;
      return true;
    }
    if (this.mergeModal) {
      this.mergeModal = null;
      return true;
    }
    return false;
  }

  openSplitModal(): boolean {
    if (deskDock.isChapterFlowOpen()) return false;
    const id = editorSession.activeId;
    const view = editorSession.view;
    if (!id || !view) return false;
    const hit = binder.find(id);
    if (!hit || hit.inTrash || hit.node.kind !== 'doc') return false;
    if (hit.node.doc_type && hit.node.doc_type !== 'prose') {
      ui.toast(t('sceneOps.proseOnly'));
      return false;
    }
    const text = view.state.doc.toString();
    const pos = view.state.selection.main.from;
    const part1 = text.slice(0, pos);
    const part2 = text.slice(pos);
    if (!part1.trim() || !part2.trim()) {
      ui.toast(t('sceneOps.moveCursorBetween'));
      return false;
    }
    const previewWords = part2.trim().split(/\s+/).slice(0, 12).join(' ');
    this.modalError = null;
    this.splitModal = {
      docId: id,
      splitUtf16: pos,
      part1Words: countWords(part1),
      part2Words: countWords(part2),
      part2Preview: previewWords.length > 90 ? `${previewWords.slice(0, 90)}…` : previewWords,
      defaultTitle: `${hit.node.title} (2)`,
    };
    return true;
  }

  async openMergeModal(ids: string[]): Promise<boolean> {
    if (ids.length < 2) return false;
    const session = project.session;
    const ok = await runBatchLocked(async () => {
      if (!(await preflightBatch(ids, session))) return null;
      try {
        return await ipc.scenesMergePreview(ids);
      } catch (e) {
        ui.toast(describeSceneOpsError(e), 'error');
        return null;
      }
    }, null);
    if (!ok) return false;
    if (session !== project.session) return false;
    this.modalError = null;
    this.mergeModal = ok;
    return true;
  }

  async openMergeWithNext(id: string): Promise<boolean> {
    const hit = binder.find(id);
    if (!hit || hit.inTrash || hit.node.kind !== 'doc' || !hit.parent) return false;
    const siblings = hit.parent.children;
    const idx = siblings.findIndex((c) => c.id === id);
    if (idx < 0 || idx + 1 >= siblings.length) return false;
    const next = siblings[idx + 1];
    if (next.kind !== 'doc' || (next.doc_type && next.doc_type !== 'prose')) return false;
    return this.openMergeModal([id, next.id]);
  }

  #snapshotCleanOpenRefs(ids: string[]): Map<string, unknown> | null {
    if (editorSession.view?.composing) return null;
    const refs = new Map<string, unknown>();
    for (const id of ids) {
      if (editorSession.docs[id]?.dirty) return null;
      const st = editorSession.stateOf(id);
      if (st) refs.set(id, st.doc);
    }
    return refs;
  }

  #collectVerifiedHashes(
    fresh: ScenesMergePreview,
    openRefs: Map<string, unknown>,
  ): { bodyHashes: Record<string, string>; fileHashes: Record<string, string> } | null {
    const bodyHashes: Record<string, string> = {};
    const fileHashes: Record<string, string> = {};
    for (const item of fresh.items) {
      const curSt = editorSession.stateOf(item.id);
      if (openRefs.has(item.id) && curSt?.doc !== openRefs.get(item.id)) return null;
      bodyHashes[item.id] = item.body_hash;
      fileHashes[item.id] = item.file_hash;
    }
    return { bodyHashes, fileHashes };
  }

  #adoptOrWarn(id: string, body: string, hash: string, openRefs: Map<string, unknown>): void {
    const st = editorSession.stateOf(id);
    if (!st) return;
    if (!openRefs.has(id) || st.doc === openRefs.get(id)) {
      editorSession.adoptDiskBody(id, body, hash, { addToHistory: false });
    } else {
      ui.toast(t('sceneOps.sceneChanged'));
    }
  }

  async confirmSplit(newTitle: string): Promise<boolean> {
    const modal = this.splitModal;
    const instance = project.openContext?.instance;
    if (!modal || !instance || this.busy) return false;
    const session = project.session;
    this.modalError = null;
    this.busy = true;
    try {
      return await runBatchLocked(async () => {
        if (!(await preflightBatch([modal.docId], session))) {
          this.modalError = t('sceneOps.operationFailed');
          return false;
        }
        return await editorSession.rewriting(async () => {
          setSceneOpFrozen(true);
          try {
            const entryBefore = editorSession.docs[modal.docId];
            const openRefs = this.#snapshotCleanOpenRefs([modal.docId]);
            const docRefBefore = openRefs?.get(modal.docId);
            const seqBefore = editorSession.openSeq;
            if (!entryBefore || !docRefBefore) {
              this.modalError = t('sceneOps.sceneChanged');
              return false;
            }
            const readFresh = await ipc.docRead(modal.docId);
            const unchanged =
              session === project.session &&
              editorSession.openSeq === seqBefore &&
              editorSession.stateOf(modal.docId)?.doc === docRefBefore &&
              readFresh.hash === entryBefore.hash;
            if (!unchanged) {
              this.modalError = t('sceneOps.sceneChanged');
              return false;
            }
            const res = await ipc.sceneSplit(
              instance,
              modal.docId,
              modal.splitUtf16,
              newTitle.trim() || modal.defaultTitle,
              readFresh.hash,
              null,
            );
            if (session !== project.session) return false;
            this.#adoptOrWarn(modal.docId, res.original_body, res.original_hash, openRefs!);
            this.#undoTree = res.tree;
            binder.setTree(res.tree);
            keepBeside.bumpReload();
            this.splitModal = null;
            this.modalError = null;
            await tick();
            await editorSession.open(res.new_node.id);
            if (res.durability_warnings.length > 0) ui.toast(t('sceneOps.durabilityWarning'));
            else if (res.undo_token) this.#showUndoToast(t('sceneOps.splitDone'), res.undo_token);
            return true;
          } catch (e) {
            this.modalError = describeSceneOpsError(e);
            return false;
          } finally {
            setSceneOpFrozen(false);
          }
        });
      }, false);
    } finally {
      this.busy = false;
    }
  }

  async confirmMerge(
    separator: MergeSeparator,
    compileChoice: MergeCompileChoice | null,
  ): Promise<boolean> {
    const modal = this.mergeModal;
    const instance = project.openContext?.instance;
    if (!modal || !instance || this.busy) return false;
    const session = project.session;
    this.modalError = null;
    this.busy = true;
    try {
      return await runBatchLocked(async () => {
        if (!(await preflightBatch(modal.ordered_ids, session))) {
          this.modalError = t('sceneOps.operationFailed');
          return false;
        }
        return await editorSession.rewriting(async () => {
          setSceneOpFrozen(true);
          try {
            const seqBefore = editorSession.openSeq;
            const openRefs = this.#snapshotCleanOpenRefs(modal.ordered_ids);
            if (!openRefs) {
              this.modalError = t('sceneOps.sceneChanged');
              return false;
            }
            const fresh = await ipc.scenesMergePreview(modal.ordered_ids);
            const verified =
              session === project.session &&
              editorSession.openSeq === seqBefore &&
              previewStillMatches(modal, fresh)
                ? this.#collectVerifiedHashes(fresh, openRefs)
                : null;
            if (!verified) {
              this.modalError = t('sceneOps.sceneChanged');
              return false;
            }
            const res = await ipc.scenesMerge(
              instance,
              fresh.ordered_ids,
              separator,
              compileChoice,
              verified.bodyHashes,
              verified.fileHashes,
            );
            if (session !== project.session) return false;
            this.#adoptOrWarn(res.target_id, res.target_body, res.target_hash, openRefs);
            for (const tid of res.trashed_ids) {
              if (editorSession.docs[tid] && !editorSession.docs[tid].dirty) editorSession.close(tid);
            }
            this.#undoTree = res.tree;
            binder.setTree(res.tree);
            binder.clearMulti();
            keepBeside.bumpReload();
            this.mergeModal = null;
            this.modalError = null;
            await tick();
            await editorSession.open(res.target_id);
            const hadPartial = res.remaining_ids.length > 0 || res.collections_failed;
            if (hadPartial) ui.toast(t('sceneOps.partialMerge'));
            else if (res.durability_warnings.length > 0) ui.toast(t('sceneOps.durabilityWarning'));
            else if (res.undo_token) this.#showUndoToast(t('sceneOps.mergeDone'), res.undo_token);
            return true;
          } catch (e) {
            this.modalError = describeSceneOpsError(e);
            return false;
          } finally {
            setSceneOpFrozen(false);
          }
        });
      }, false);
    } finally {
      this.busy = false;
    }
  }

  #showUndoToast(msg: string, token: string): void {
    this.invalidateUndo();
    this.#activeUndoToken = token;
    this.#activeUndoToastId = ui.toast(msg, 'info', {
      ms: 8000,
      action: {
        label: t('common.undo'),
        run: () => {
          void this.undoLast(token);
        },
      },
    });
  }

  async undoLast(token: string): Promise<boolean> {
    const instance = project.openContext?.instance;
    if (!instance || this.#activeUndoToken !== token) return false;
    const session = project.session;
    this.invalidateUndo();
    return runBatchLocked(async () => {
      if (!(await preflightBatch(Object.keys(editorSession.docs), session))) return false;
      return editorSession.rewriting(async () => {
        setSceneOpFrozen(true);
        try {
          const openRefs = new Map<string, unknown>();
          for (const id of Object.keys(editorSession.docs)) {
            const st = editorSession.stateOf(id);
            if (st) openRefs.set(id, st.doc);
          }
          const res = await ipc.sceneUndoLast(instance, token);
          if (session !== project.session) return false;
          for (const b of res.bodies) {
            const st = editorSession.stateOf(b.id);
            if (st && (!openRefs.has(b.id) || st.doc === openRefs.get(b.id))) {
              editorSession.adoptDiskBody(b.id, b.body, b.hash, { addToHistory: false });
            }
          }
          for (const rid of res.removed_ids) {
            const entry = editorSession.docs[rid];
            if (entry && !entry.dirty) editorSession.close(rid);
          }
          binder.setTree(res.tree);
          keepBeside.bumpReload();
          if (res.restored_ids[0]) await editorSession.open(res.restored_ids[0]);
          if (res.partial_failures.length > 0 || res.durability_warnings.length > 0) {
            ui.toast(t('sceneOps.durabilityWarning'));
          }
          return true;
        } catch (e) {
          if (e instanceof KalemError && e.kind === 'conflict') {
            ui.toast(t('sceneOps.undoRefused'));
          } else {
            ui.toast(describeSceneOpsError(e), 'error');
          }
          return false;
        } finally {
          setSceneOpFrozen(false);
        }
      });
    }, false);
  }

  reset(): void {
    this.splitModal = null;
    this.mergeModal = null;
    this.modalError = null;
    this.busy = false;
    this.invalidateUndo();
  }
}

export const sceneOps = new SceneOpsStore();
