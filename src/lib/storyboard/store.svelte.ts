import { convertFileSrc } from '@tauri-apps/api/core';
import { resolveAsset } from '../assets';
import { t } from '../i18n';
import { ipc, onAssetsChanged, type AssetInfo } from '../ipc';
import type { ComicDocMeta } from '../ipc/types/ComicDocMeta';
import type { ComicMetaPatch } from '../ipc/types/ComicMetaPatch';
import type { RefreshDecision } from '../ipc/types/RefreshDecision';
import type { RefreshScanPlan } from '../ipc/types/RefreshScanPlan';
import type { UnusedRoughInfo } from '../ipc/types/UnusedRoughInfo';
import { binder } from '../stores/binder.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import { ui } from '../stores/ui.svelte';
import { buildRefreshTransaction, buildSetRoughSpec, refreshAlreadyApplied } from './mutations';

export type StoryboardViewMode = 'script' | 'storyboard' | 'read';

function fileToBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(new Error('Failed to read image file'));
    reader.onload = () => {
      const s = typeof reader.result === 'string' ? reader.result : '';
      const comma = s.indexOf(',');
      resolve(comma >= 0 ? s.slice(comma + 1) : s);
    };
    reader.readAsDataURL(file);
  });
}

function reportRoughError(err: unknown): void {
  const msg = err instanceof Error ? err.message : typeof err === 'string' ? err : '';
  if (msg.includes('decode_too_large')) {
    ui.toast(t('storyboard.errDecodeTooLarge'), 'error');
    return;
  }
  if (msg.toLowerCase().includes('heic')) {
    ui.toast(t('storyboard.errHeic'), 'error');
    return;
  }
  ui.report(err);
}

class StoryboardStore {
  mode = $state<StoryboardViewMode>('script');
  selectedBlock = $state<number | null>(0);
  roughs = $state.raw<AssetInfo[]>([]);
  roughsVersion = $state(0);
  refreshOpen = $state(false);
  sheetOpen = $state(false);
  pdfOpen = $state(false);
  layoutOpen = $state(false);
  attaching = $state(false);
  #listening = false;
  #unlisten: (() => void) | null = null;
  #roughPaths = $derived(new Set(this.roughs.map((r) => r.path)));

  async ensureListening(): Promise<void> {
    if (this.#listening) return;
    this.#listening = true;
    await this.refreshRoughs();
    this.#unlisten = await onAssetsChanged(() => {
      void this.refreshRoughs();
    }).catch(() => null);
  }

  reset(): void {
    this.mode = 'script';
    this.selectedBlock = 0;
    this.roughs = [];
    this.roughsVersion++;
    this.refreshOpen = false;
    this.sheetOpen = false;
    this.pdfOpen = false;
    this.layoutOpen = false;
  }

  dispose(): void {
    this.#unlisten?.();
    this.#unlisten = null;
    this.#listening = false;
  }

  async refreshRoughs(): Promise<void> {
    if (!project.info) return;
    try {
      this.roughs = await ipc.storyboardRoughsList();
      this.roughsVersion++;
    } catch {
      this.roughs = [];
    }
  }

  hasRough(docPath: string, rawPath: string): boolean {
    const resolved = resolveAsset(docPath, rawPath);
    return Boolean(resolved && this.#roughPaths.has(resolved));
  }

  roughSrc(docPath: string, rawPath: string): string | null {
    const resolved = resolveAsset(docPath, rawPath);
    if (!resolved || !this.#roughPaths.has(resolved)) return null;
    const url = convertFileSrc(resolved, 'kalem-asset');
    return url.startsWith('data:') ? url : `${url}?v=${this.roughsVersion}`;
  }

  async attachRoughFromPath(docId: string, blockIndex: number, path: string): Promise<boolean> {
    if (this.attaching) return false;
    this.attaching = true;
    const expectedSession = project.session;
    try {
      const attached = await ipc.storyboardAttachRough(docId, { kind: 'path', path });
      const ok = await editorSession.edit(
        docId,
        (state) => buildSetRoughSpec(state, blockIndex, attached.rel_path),
        () => project.session === expectedSession,
      );
      await this.refreshRoughs();
      return ok;
    } catch (err) {
      reportRoughError(err);
      return false;
    } finally {
      this.attaching = false;
    }
  }

  async attachRoughFiles(docId: string, blockIndex: number, files: FileList | File[]): Promise<boolean> {
    const list = Array.from(files);
    if (!list.length || this.attaching) return false;
    this.attaching = true;
    const expectedSession = project.session;
    let applied = false;
    try {
      for (const file of list.slice(0, 1)) {
        const data_b64 = await fileToBase64(file);
        const attached = await ipc.storyboardAttachRough(docId, {
          kind: 'bytes',
          name: file.name || 'rough.png',
          data_b64,
        });
        const ok = await editorSession.edit(
          docId,
          (state) => buildSetRoughSpec(state, blockIndex, attached.rel_path),
          () => project.session === expectedSession,
        );
        applied = applied || ok;
      }
      await this.refreshRoughs();
      return applied;
    } catch (err) {
      reportRoughError(err);
      return false;
    } finally {
      this.attaching = false;
    }
  }

  async removeRough(docId: string, blockIndex: number): Promise<boolean> {
    const expectedSession = project.session;
    return editorSession.edit(
      docId,
      (state) => buildSetRoughSpec(state, blockIndex, null),
      () => project.session === expectedSession,
    );
  }

  async updateLayout(docId: string, patch: ComicMetaPatch): Promise<boolean> {
    const node = binder.find(docId)?.node;
    if (!node) return false;
    const prev: ComicDocMeta = { ...(node.comic ?? {}) };
    const ok = await binder.setMeta(docId, { comic: patch });
    if (!ok) return false;
    ui.toast(t('storyboard.layoutUpdated'), 'info', {
      action: {
        label: t('storyboard.undoLayout'),
        run: () => {
          void binder.setMeta(docId, {
            comic: {
              format: prev.format ?? null,
              first_page_side: prev.first_page_side ?? null,
              first_folio: prev.first_folio ?? null,
              page_target: prev.page_target ?? null,
            },
          });
        },
      },
    });
    return true;
  }

  async scanLinkedFolder(docId: string): Promise<RefreshScanPlan | null> {
    if (editorSession.isPaused) {
      ui.toast(t('storyboard.busyPaused'), 'info');
      return null;
    }
    const flushed = await editorSession.flush(docId, { force: true });
    if (!flushed || editorSession.isPaused) {
      ui.toast(t('storyboard.busyPaused'), 'error');
      return null;
    }
    return ipc.storyboardScanLinkedFolder(docId);
  }

  async applyAndCommitRefresh(
    docId: string,
    scanId: string,
    decisions: RefreshDecision[],
  ): Promise<boolean> {
    const expectedSession = project.session;
    const docPath = binder.find(docId)?.node.path;
    if (!docPath) return false;
    if (editorSession.isPaused) {
      ui.toast(t('storyboard.busyPaused'), 'info');
      return false;
    }
    const res = await ipc.storyboardApplyRefresh(docId, scanId, decisions);
    const applied = await editorSession.edit(
      docId,
      (state) => buildRefreshTransaction(state, docPath, res.replacements),
      () => project.session === expectedSession,
    );
    const liveBody = editorSession.bodyOf(docId) ?? '';
    const readyToSave = applied || refreshAlreadyApplied(liveBody, docPath, res.replacements);
    if (!readyToSave || editorSession.isPaused) {
      ui.toast(t('storyboard.refreshFailedSave'), 'error');
      return false;
    }
    const saved = await editorSession.flush(docId, { force: true });
    const entry = editorSession.docs[docId];
    const postBody = editorSession.bodyOf(docId) ?? '';
    const verified =
      saved &&
      !editorSession.isPaused &&
      project.session === expectedSession &&
      Boolean(entry && !entry.dirty && !entry.orphan && entry.save === 'saved') &&
      refreshAlreadyApplied(postBody, docPath, res.replacements);
    if (!verified) {
      ui.toast(t('storyboard.refreshFailedSave'), 'error');
      return false;
    }
    await ipc.storyboardCommitRefresh(res.token);
    await this.refreshRoughs();
    ui.toast(t('storyboard.refreshDone', { count: res.replacements.length }), 'info');
    return true;
  }

  async #ensureAllSavedForPrune(): Promise<boolean> {
    if (editorSession.isPaused) {
      ui.toast(t('storyboard.busyPaused'), 'info');
      return false;
    }
    const ok = await editorSession.flushAll({ force: true });
    const dirty = Object.values(editorSession.docs).find((d) => d.dirty || d.orphan);
    if (!ok || editorSession.isPaused || dirty) {
      ui.toast(
        dirty ? t('storyboard.pruneUnsavedRefusal', { title: dirty.title }) : t('storyboard.busyPaused'),
        'error',
      );
      return false;
    }
    return true;
  }

  async listUnusedRoughs(): Promise<UnusedRoughInfo[] | null> {
    if (!(await this.#ensureAllSavedForPrune())) return null;
    const exclude = editorSession.pinnedRoughs();
    return ipc.storyboardUnusedRoughs(exclude);
  }

  async pruneUnusedRoughs(paths: string[]): Promise<boolean> {
    if (!(await this.#ensureAllSavedForPrune())) return false;
    const exclude = editorSession.pinnedRoughs();
    const excludeSet = new Set(exclude);
    const safePaths = paths.filter((p) => !excludeSet.has(p));
    if (!safePaths.length) return false;
    const res = await ipc.storyboardPruneUnusedRoughs(safePaths, exclude);
    await this.refreshRoughs();
    if (res.history_on && res.deleted.length > 0) {
      ui.toast(t('storyboard.pruneDoneDeleted', { count: res.deleted.length }), 'info');
    } else if (res.kept.length > 0) {
      ui.toast(t('storyboard.pruneDoneKept', { count: res.kept.length }), 'info');
    }
    return true;
  }
}

export const storyboardStore = new StoryboardStore();
