import { convertFileSrc } from '@tauri-apps/api/core';
import { resolveAsset } from '../assets';
import { t } from '../i18n';
import { ipc, onAssetsChanged, onSketchSaved, type AssetInfo, type SketchDoc } from '../ipc';
import type { ComicFormat } from '../ipc/types/ComicFormat';
import type { ComicMetaPatch } from '../ipc/types/ComicMetaPatch';
import type { RefreshDecision } from '../ipc/types/RefreshDecision';
import type { RefreshScanPlan } from '../ipc/types/RefreshScanPlan';
import type { UnusedRoughInfo } from '../ipc/types/UnusedRoughInfo';
import { isMobileOs } from '../platform';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import { ui } from '../stores/ui.svelte';
import { defaultComicMode } from './defaultMode';
import { parseStoryboard, type BlockKind, type SpreadLayout, type StoryboardDoc } from './index';
import { blockMutationBlocked, buildSetRoughSpec } from './mutations';
import { panelDrafts } from './panelDrafts.svelte';
import { isSketchPath, isValidSketchRelPath } from './sketch';
import { sketchToSvgDataUri } from './sketchRender';
import {
  aspectRatioCss,
  fileToBase64,
  HeldDraftBag,
  remapReorderIndex,
  reportRoughError,
  toRelativeRoughLink,
  type HeldInspectorDraft,
  type SketchPrompt,
  type SketchTarget,
  type StoryboardViewMode,
} from './storeHelpers';
import {
  applyAndCommitRefreshOp,
  blockIndexAtCaret,
  listUnusedRoughsOp,
  pruneUnusedRoughsOp,
  scanLinkedFolderOp,
  scrollScriptToBlock,
  updateLayoutOp,
} from './storeOps';

export {
  aspectRatioCss,
  remapReorderIndex,
  toRelativeRoughLink,
  type HeldInspectorDraft,
  type SketchPrompt,
  type SketchTarget,
  type StoryboardViewMode,
};

class StoryboardStore {
  mode = $state<StoryboardViewMode>('script');
  previewReturnMode = $state<'script' | 'storyboard'>('script');
  focusReturnMode = $state<'script' | 'storyboard' | null>(null);
  #focusReturnDocId: string | null = null;
  selectedBlock = $state<number | null>(0);
  activeDocId = $state<string | null>(null);
  activeDocPath = $state<string>('');
  activeFormat = $state<ComicFormat>('manga');
  parsed = $state.raw<StoryboardDoc | null>(null);
  spreadLayout = $state.raw<SpreadLayout | null>(null);
  menuClose = $state.raw<(() => void) | null>(null);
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
  #boardEnteredBlock: number | null = null;
  #listening = false;
  #unlisten: (() => void) | null = null;
  #unlistenSketch: (() => void) | null = null;
  #roughPaths = $derived(new Set(this.roughs.map((r) => r.path)));
  #sketchPreviews = new Map<string, string>();
  #sketchInflight = new Set<string>();
  #sketchListeners = new Set<(relPath: string) => void>();
  #sketchCacheEpoch = 0;
  #held = new HeldDraftBag();

  syncDoc(
    docId: string,
    docPath: string,
    format: ComicFormat,
    parsed: StoryboardDoc,
    spreadLayout: SpreadLayout,
  ): void {
    const docChanged = this.activeDocId !== docId;
    this.activeDocId = docId;
    this.activeDocPath = docPath;
    this.activeFormat = format;
    this.parsed = parsed;
    this.spreadLayout = spreadLayout;
    if (format === 'webtoon') {
      if (this.mode !== 'script') this.mode = 'script';
      if (this.previewReturnMode !== 'script') this.previewReturnMode = 'script';
    }
    if (docChanged) {
      const forcedScript = ui.comicScriptIntent === docId;
      ui.comicScriptIntent = null;
      this.mode = defaultComicMode(format, ui.focus, isMobileOs(), forcedScript);
      this.previewReturnMode = this.mode;
      this.focusReturnMode = null;
      this.#focusReturnDocId = null;
      this.selectedBlock = parsed.blocks.length ? 0 : null;
    } else if (
      this.selectedBlock !== null &&
      (this.selectedBlock < 0 || this.selectedBlock >= parsed.blocks.length)
    ) {
      this.selectedBlock = parsed.blocks.length ? Math.min(this.selectedBlock, parsed.blocks.length - 1) : null;
    }
  }

  clearDoc(): void {
    this.activeDocId = null;
    this.activeDocPath = '';
    this.parsed = null;
    this.spreadLayout = null;
  }

  setMode(next: StoryboardViewMode): void {
    this.menuClose?.();
    this.layoutOpen = false;
    if (this.activeFormat === 'webtoon' && next !== 'script') {
      this.mode = 'script';
      this.previewReturnMode = 'script';
      return;
    }
    if (next === 'read') {
      this.enterPreview();
      return;
    }
    if (next === 'storyboard') {
      if (this.mode !== 'storyboard') {
        this.#boardEnteredBlock = this.selectedBlock;
      }
      this.mode = 'storyboard';
      return;
    }
    const wasBoard = this.mode === 'storyboard';
    this.mode = 'script';
    if (
      wasBoard &&
      this.activeDocId &&
      this.selectedBlock !== null &&
      this.selectedBlock !== this.#boardEnteredBlock
    ) {
      void this.jumpToScript(this.activeDocId, this.selectedBlock);
    }
  }

  exitToScriptSilent(): boolean {
    this.menuClose?.();
    this.layoutOpen = false;
    if (this.mode === 'script') return false;
    this.mode = 'script';
    return true;
  }

  enterFocus(docId: string): void {
    if (this.focusReturnMode === null) {
      this.focusReturnMode = this.mode === 'read' ? this.previewReturnMode : this.mode;
      this.#focusReturnDocId = docId;
    }
    this.menuClose?.();
    this.layoutOpen = false;
    this.mode = 'script';
  }

  exitFocus(docId: string): void {
    const saved = this.#focusReturnDocId === docId ? this.focusReturnMode : null;
    this.focusReturnMode = null;
    this.#focusReturnDocId = null;
    if (saved !== null) {
      this.mode = this.activeFormat === 'webtoon' || isMobileOs() ? 'script' : saved;
    } else {
      this.mode = defaultComicMode(this.activeFormat, false, isMobileOs(), false);
    }
  }

  enterPreview(): void {
    if (this.activeFormat === 'webtoon') return;
    this.menuClose?.();
    this.layoutOpen = false;
    if (this.mode !== 'read') {
      this.previewReturnMode = this.mode;
    }
    this.mode = 'read';
  }

  exitPreview(): void {
    this.menuClose?.();
    this.mode = this.activeFormat === 'webtoon' ? 'script' : this.previewReturnMode;
  }

  syncBlockFromCaret(docId: string, pos: number): void {
    if (this.activeDocId !== docId || this.mode !== 'script') return;
    const found = blockIndexAtCaret(this.parsed, pos);
    if (found !== null && this.selectedBlock !== found) {
      this.selectedBlock = found;
    }
  }

  async jumpToScript(docId: string, blockIndex: number, posOverride?: number): Promise<void> {
    this.menuClose?.();
    this.layoutOpen = false;
    this.selectedBlock = blockIndex;
    this.mode = 'script';
    await scrollScriptToBlock(
      docId,
      blockIndex,
      this.activeDocId === docId ? this.parsed : null,
      posOverride,
    );
  }

  getHeldDraft(docId: string, blockIndex: number, blockKind: BlockKind): HeldInspectorDraft | undefined {
    return this.#held.get(project.session, docId, blockIndex, blockKind);
  }

  setHeldDraft(entry: HeldInspectorDraft): void {
    this.#held.set(project.session, entry);
  }

  deleteHeldDraft(docId: string, blockIndex: number, blockKind: BlockKind): void {
    this.#held.delete(project.session, docId, blockIndex, blockKind);
  }

  remapHeldDrafts(docId: string, mapIndex: (idx: number) => number | null): void {
    this.#held.remap(project.session, docId, mapIndex);
    panelDrafts.remapBlocks(docId, mapIndex);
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
    this.previewReturnMode = 'script';
    this.focusReturnMode = null;
    this.#focusReturnDocId = null;
    this.selectedBlock = 0;
    this.activeDocId = null;
    this.activeDocPath = '';
    this.activeFormat = 'manga';
    this.parsed = null;
    this.spreadLayout = null;
    this.menuClose = null;
    this.#boardEnteredBlock = null;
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
    this.#held.clear();
    panelDrafts.reset();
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

  updateLayout(docId: string, patch: ComicMetaPatch): Promise<boolean> {
    return updateLayoutOp(docId, patch);
  }

  scanLinkedFolder(docId: string): Promise<RefreshScanPlan | null> {
    return scanLinkedFolderOp(docId);
  }

  applyAndCommitRefresh(
    docId: string,
    scanId: string,
    decisions: RefreshDecision[],
  ): Promise<boolean> {
    return applyAndCommitRefreshOp(docId, scanId, decisions, () => this.refreshRoughs());
  }

  listUnusedRoughs(): Promise<UnusedRoughInfo[] | null> {
    return listUnusedRoughsOp();
  }

  pruneUnusedRoughs(paths: string[]): Promise<boolean> {
    return pruneUnusedRoughsOp(paths, () => this.refreshRoughs());
  }
}

export const storyboardStore = new StoryboardStore();
