import { convertFileSrc } from '@tauri-apps/api/core';
import { resolveAsset } from '../assets';
import { t } from '../i18n';
import { ipc, onAssetsChanged, onSketchSaved, type AssetInfo, type SketchDoc } from '../ipc';
import type { ComicDocMeta } from '../ipc/types/ComicDocMeta';
import type { ComicFormat } from '../ipc/types/ComicFormat';
import type { ComicMetaPatch } from '../ipc/types/ComicMetaPatch';
import type { RefreshDecision } from '../ipc/types/RefreshDecision';
import type { RefreshScanPlan } from '../ipc/types/RefreshScanPlan';
import type { UnusedRoughInfo } from '../ipc/types/UnusedRoughInfo';
import { binder } from '../stores/binder.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import { ui } from '../stores/ui.svelte';
import { parseStoryboard, type BlockKind } from './index';
import {
  blockMutationBlocked,
  buildRefreshTransaction,
  buildSetRoughSpec,
  refreshAlreadyApplied,
  type BodyTextIssue,
} from './mutations';
import { isSketchPath, isValidSketchRelPath } from './sketch';
import { sketchToSvgDataUri } from './sketchRender';

export interface SketchTarget {
  docId: string;
  docPath: string;
  blockIndex: number;
  format: ComicFormat;
  initialUnderlayRel?: string | null;
  replaceRoughWithBlank?: boolean;
}

export interface SketchPrompt {
  docId: string;
  docPath: string;
  blockIndex: number;
  format: ComicFormat;
  roughRel: string;
  missing: boolean;
}

export function toRelativeRoughLink(docPath: string, assetRelPath: string): string {
  const docDir = docPath.split('/').slice(0, -1);
  const assetParts = assetRelPath.split('/');
  const assetDir = assetParts.slice(0, -1);
  let common = 0;
  while (common < docDir.length && common < assetDir.length && docDir[common] === assetDir[common]) {
    common++;
  }
  const ups = Array.from({ length: docDir.length - common }, () => '..');
  return [...ups, ...assetParts.slice(common)].join('/');
}

export type StoryboardViewMode = 'script' | 'storyboard' | 'read';
export type InspectorRefusedState = BodyTextIssue | 'changed' | 'blocked';

export interface HeldInspectorDraft {
  docId: string;
  blockIndex: number;
  blockKind: BlockKind;
  baseLabel: string | null;
  draft: string;
  base: string;
  refused: InspectorRefusedState;
}

export function remapReorderIndex(index: number, from: number, to: number): number {
  if (index === from) return to;
  if (from < to && index > from && index <= to) return index - 1;
  if (to < from && index >= to && index < from) return index + 1;
  return index;
}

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
  sketchVersions = $state.raw<Map<string, string>>(new Map());
  sketchTarget = $state.raw<SketchTarget | null>(null);
  sketchPrompt = $state.raw<SketchPrompt | null>(null);
  refreshOpen = $state(false);
  sheetOpen = $state(false);
  pdfOpen = $state(false);
  layoutOpen = $state(false);
  attaching = $state(false);
  heldDraftVersion = $state(0);
  #listening = false;
  #unlisten: (() => void) | null = null;
  #unlistenSketch: (() => void) | null = null;
  #roughPaths = $derived(new Set(this.roughs.map((r) => r.path)));
  #sketchPreviews = new Map<string, string>();
  #sketchInflight = new Set<string>();
  #sketchListeners = new Set<(relPath: string) => void>();
  #sketchCacheEpoch = 0;
  #heldDrafts = new Map<string, HeldInspectorDraft>();
  #heldSession = -1;

  #ensureHeldSession(): void {
    if (project.session !== this.#heldSession) {
      this.#heldDrafts.clear();
      this.#heldSession = project.session;
    }
  }

  #heldKey(docId: string, blockIndex: number, blockKind: BlockKind): string {
    return `${docId}:${blockIndex}:${blockKind}`;
  }

  getHeldDraft(docId: string, blockIndex: number, blockKind: BlockKind): HeldInspectorDraft | undefined {
    this.#ensureHeldSession();
    return this.#heldDrafts.get(this.#heldKey(docId, blockIndex, blockKind));
  }

  setHeldDraft(entry: HeldInspectorDraft): void {
    this.#ensureHeldSession();
    this.#heldDrafts.set(this.#heldKey(entry.docId, entry.blockIndex, entry.blockKind), entry);
  }

  deleteHeldDraft(docId: string, blockIndex: number, blockKind: BlockKind): void {
    this.#ensureHeldSession();
    this.#heldDrafts.delete(this.#heldKey(docId, blockIndex, blockKind));
  }

  updateHeldDraftLabel(
    docId: string,
    blockIndex: number,
    blockKind: BlockKind,
    expectedLabel: string | null,
    nextLabel: string | null,
  ): void {
    this.#ensureHeldSession();
    const key = this.#heldKey(docId, blockIndex, blockKind);
    const cur = this.#heldDrafts.get(key);
    if (cur && cur.baseLabel === expectedLabel) {
      this.#heldDrafts.set(key, { ...cur, baseLabel: nextLabel });
    }
  }

  remapHeldDrafts(docId: string, mapIndex: (idx: number) => number | null): void {
    this.#ensureHeldSession();
    const moved: HeldInspectorDraft[] = [];
    for (const [key, entry] of this.#heldDrafts) {
      if (entry.docId !== docId) continue;
      this.#heldDrafts.delete(key);
      const nextIdx = mapIndex(entry.blockIndex);
      if (nextIdx !== null && nextIdx >= 0) {
        moved.push({ ...entry, blockIndex: nextIdx });
      }
    }
    for (const entry of moved) {
      this.#heldDrafts.set(this.#heldKey(entry.docId, entry.blockIndex, entry.blockKind), entry);
    }
    this.heldDraftVersion += 1;
  }

  async ensureListening(): Promise<void> {
    if (this.#listening) return;
    this.#listening = true;
    await this.refreshRoughs();
    this.#unlisten = await onAssetsChanged(() => {
      void this.refreshRoughs().then(() => this.invalidateSketchPreviews());
    }).catch(() => null);
    this.#unlistenSketch = await onSketchSaved((ev) => {
      void this.#handleSketchSaved(ev.path, ev.rev_hash);
    }).catch(() => null);
  }

  reset(): void {
    this.mode = 'script';
    this.selectedBlock = 0;
    this.roughs = [];
    this.roughsVersion++;
    this.sketchTarget = null;
    this.sketchPrompt = null;
    this.#sketchCacheEpoch++;
    this.#sketchPreviews.clear();
    this.#sketchInflight.clear();
    this.sketchVersions = new Map();
    this.refreshOpen = false;
    this.sheetOpen = false;
    this.pdfOpen = false;
    this.layoutOpen = false;
    this.#heldDrafts.clear();
    this.#heldSession = -1;
    this.heldDraftVersion += 1;
  }

  dispose(): void {
    this.#unlisten?.();
    this.#unlisten = null;
    this.#unlistenSketch?.();
    this.#unlistenSketch = null;
    this.#listening = false;
  }

  openSketch(target: SketchTarget): void {
    this.sketchPrompt = null;
    this.sketchTarget = target;
  }

  requestSketchForBlock(
    docId: string,
    docPath: string,
    blockIndex: number,
    format: ComicFormat,
    existingRoughRaw: string | null,
  ): void {
    if (!this.checkAttachAllowed(docId, blockIndex)) return;
    if (existingRoughRaw && !isSketchPath(existingRoughRaw)) {
      const resolved = resolveAsset(docPath, existingRoughRaw);
      const missing = !(resolved && this.#roughPaths.has(resolved));
      this.sketchPrompt = {
        docId,
        docPath,
        blockIndex,
        format,
        roughRel: resolved ?? existingRoughRaw,
        missing,
      };
      return;
    }
    this.openSketch({ docId, docPath, blockIndex, format });
  }

  closeSketch(): void {
    this.sketchTarget = null;
  }

  isSketchPath(rawPath: string | null | undefined): boolean {
    return isSketchPath(rawPath);
  }

  onSketchPreviewChange(cb: (relPath: string) => void): () => void {
    this.#sketchListeners.add(cb);
    return () => {
      this.#sketchListeners.delete(cb);
    };
  }

  #notifySketchListeners(relPath: string): void {
    for (const cb of [...this.#sketchListeners]) {
      try {
        cb(relPath);
      } catch {
      }
    }
  }

  updateSketchPreview(relPath: string, revHash: string, sketch: SketchDoc): void {
    this.#sketchPreviews.set(relPath, sketchToSvgDataUri(sketch));
    const next = new Map(this.sketchVersions);
    next.set(relPath, revHash);
    this.sketchVersions = next;
    this.#notifySketchListeners(relPath);
  }

  invalidateSketchPreviews(): void {
    this.#sketchCacheEpoch++;
    const existing = [...this.#sketchPreviews.keys()];
    this.#sketchPreviews.clear();
    this.#sketchInflight.clear();
    this.sketchVersions = new Map();
    for (const rel of existing) this.#notifySketchListeners(rel);
    if (!existing.length) this.#notifySketchListeners('*');
  }

  async #handleSketchSaved(relPath: string, revHash: string): Promise<void> {
    if (!isValidSketchRelPath(relPath)) return;
    if (this.sketchVersions.get(relPath) === revHash && this.#sketchPreviews.has(relPath)) {
      return;
    }
    await this.#loadSketchPreview(relPath, true);
  }

  async #loadSketchPreview(relPath: string, force = false): Promise<void> {
    if (!project.info || !isValidSketchRelPath(relPath)) return;
    if (!force && this.#sketchInflight.has(relPath)) return;
    this.#sketchInflight.add(relPath);
    const epoch = this.#sketchCacheEpoch;
    try {
      const outcome = await ipc.storyboardSketchRead(relPath);
      if (epoch !== this.#sketchCacheEpoch) return;
      if (outcome.status === 'loaded') {
        this.updateSketchPreview(relPath, outcome.rev_hash, outcome.sketch);
      } else {
        this.#sketchPreviews.delete(relPath);
        const next = new Map(this.sketchVersions);
        next.delete(relPath);
        this.sketchVersions = next;
        this.#notifySketchListeners(relPath);
      }
    } catch {
    } finally {
      this.#sketchInflight.delete(relPath);
    }
  }

  sketchVersionOf(docPath: string, rawPath: string): string {
    const resolved = resolveAsset(docPath, rawPath);
    if (!resolved || !isValidSketchRelPath(resolved)) return '';
    return this.sketchVersions.get(resolved) ?? '';
  }

  sketchPreviewUri(docPath: string, rawPath: string): string | null {
    const resolved = resolveAsset(docPath, rawPath);
    if (!resolved || !isValidSketchRelPath(resolved)) return null;
    void this.sketchVersions.get(resolved);
    const cached = this.#sketchPreviews.get(resolved);
    if (cached !== undefined) return cached;
    if (this.#roughPaths.has(resolved)) {
      void this.#loadSketchPreview(resolved);
    }
    return null;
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

  roughImageSrc(docPath: string, rawPath: string): string | null {
    const resolved = resolveAsset(docPath, rawPath);
    if (!resolved || isSketchPath(resolved) || !this.#roughPaths.has(resolved)) return null;
    const url = convertFileSrc(resolved, 'kalem-asset');
    return url.startsWith('data:') ? url : `${url}?v=${this.roughsVersion}`;
  }

  checkAttachAllowed(docId: string, blockIndex: number): boolean {
    return this.#checkAttachAllowed(docId, blockIndex);
  }

  #checkAttachAllowed(docId: string, blockIndex: number): boolean {
    const body = editorSession.stateOf(docId)?.sliceDoc();
    if (body === undefined) return true;
    const parsed = parseStoryboard(body);
    const blk = parsed.blocks[blockIndex];
    if (!blk || blk.kind === 'blank') return false;
    const blocked = blockMutationBlocked(parsed, [blockIndex]);
    if (blocked === 'conflict') {
      ui.toast(t('storyboard.conflictNotice'), 'warn');
      return false;
    }
    if (blocked === 'unterminated') {
      ui.toast(t('storyboard.unterminatedCommentNotice'), 'warn');
      return false;
    }
    if (blocked === 'critic') {
      ui.toast(t('storyboard.criticBoundaryNotice'), 'warn');
      return false;
    }
    return true;
  }

  async attachRoughFromPath(docId: string, blockIndex: number, path: string): Promise<boolean> {
    if (this.attaching || !this.#checkAttachAllowed(docId, blockIndex)) return false;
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
    if (!list.length || this.attaching || !this.#checkAttachAllowed(docId, blockIndex)) return false;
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
