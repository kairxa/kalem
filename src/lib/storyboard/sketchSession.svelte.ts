import { resolveAsset } from '../assets';
import { t } from '../i18n';
import { ipc, KalemError, type CombineMode, type SketchConflictCopy, type SketchDoc, type SketchReadResult, type SketchRecoveryCopy } from '../ipc';
import type { SketchLayerId } from '../ipc/types/SketchLayerId';
import { isSyncPending, type SketchFlushOptions } from '../stores/sketchFlush';
import { later } from '../timers';
import type { PageBlock } from './index';
import { aspectForFormat, cloneSketchDoc, createEmptySketchDoc, isValidSketchRelPath, normalizeTombstones } from './sketch';
import { SketchHistory, type SketchCommand } from './sketchFrames';
import * as ops from './sketchSessionOps';
import type { OpenSketchArgs } from './sketchSessionOps';

export { type OpenSketchArgs };
export const fingerprintBlock = ops.fingerprintBlock;

const AUTOSAVE_MS = 1_200;
const DISCARD_WINDOW_MS = 10_000;

export type SketchSessionStatus = 'idle' | 'loading' | 'ready' | 'missing' | 'error';

export class SketchSession {
  status = $state<SketchSessionStatus>('idle');
  doc = $state.raw<SketchDoc | null>(null);
  relPath = $state<string | null>(null);
  refCount = $state(0);
  dirty = $state(false);
  saving = $state(false);
  resolving = $state(false);
  canUndo = $state(false);
  canRedo = $state(false);
  errorMessage = $state<string | null>(null);
  capWarning = $state<string | null>(null);
  liveConflict = $state(false);
  liveConflictDiskHash = $state<string | null>(null);
  conflictCopies = $state.raw<SketchConflictCopy[]>([]);
  recoveryCopies = $state.raw<SketchRecoveryCopy[]>([]);
  recoveryDismissed = $state(false);
  missingRelPath = $state<string | null>(null);
  renderRev = $state(0);

  #meta = ops.createEmptyMeta();
  #expectedHash: string | null = null;
  #trackers = ops.createEmptyTrackers();
  #handles = ops.createEmptyHandles();
  #disposed = false;
  #openSeq = 0;
  #editGen = 0;
  #needsDocFlush = false;
  #inflight: Promise<void> | null = null;
  #closingFlush: Promise<boolean> | null = null;
  #cancelAutosave: (() => void) | null = null;
  #recoveredHash: string | null = null;
  #discardUntil = 0;
  #history = new SketchHistory();

  get isSyncWaiting(): boolean { return isSyncPending(); }
  get hasBlockingConflict(): boolean { return this.liveConflict; }
  refreshBlockFingerprint(block: PageBlock | null): void {
    if (block && block.kind !== 'blank') this.#meta.blockFingerprint = fingerprintBlock(block);
  }

  #clearUiState(): void {
    this.#cancelTimer();
    this.#history.clear();
    this.canUndo = this.canRedo = this.dirty = this.saving = this.resolving = false;
    this.liveConflict = this.recoveryDismissed = this.#needsDocFlush = false;
    this.errorMessage = this.capWarning = this.liveConflictDiskHash = this.missingRelPath = null;
    this.conflictCopies = [];
    this.recoveryCopies = [];
    this.#recoveredHash = null;
    this.#discardUntil = 0;
  }

  #applyLoaded(relPath: string, res: SketchReadResult, clearHistory: boolean): void {
    this.doc = cloneSketchDoc(res.sketch);
    this.#expectedHash = res.rev_hash;
    this.refCount = res.ref_count;
    this.conflictCopies = res.conflict_copies;
    this.recoveryCopies = res.recovery_copies;
    this.missingRelPath = null;
    this.status = 'ready';
    if (clearHistory) {
      this.#history.clear();
      this.#syncHistoryFlags();
    }
    this.renderRev++;
    ops.syncLoadedPreview(relPath, res);
  }

  #setMissing(relPath: string, conflictCopies: SketchConflictCopy[], recoveryCopies: SketchRecoveryCopy[], clearHist: boolean): void {
    this.status = 'missing';
    this.doc = null;
    this.missingRelPath = relPath;
    this.conflictCopies = conflictCopies;
    this.recoveryCopies = recoveryCopies;
    if (clearHist) {
      this.#history.clear();
      this.#syncHistoryFlags();
    }
  }

  async #loadExistingSketch(resolvedExisting: string, openSeq: number): Promise<void> {
    this.status = 'loading';
    this.relPath = resolvedExisting;
    try {
      const outcome = await ipc.storyboardSketchRead(resolvedExisting);
      if (openSeq !== this.#openSeq || this.#disposed) return;
      if (outcome.status === 'missing') this.#setMissing(outcome.rel_path, outcome.conflict_copies, outcome.recovery_copies, false);
      else this.#applyLoaded(resolvedExisting, outcome, false);
    } catch (e) {
      if (openSeq !== this.#openSeq || this.#disposed) return;
      this.status = 'error';
      this.doc = null;
      this.errorMessage = e instanceof Error ? e.message : String(e);
    }
  }

  async open(args: OpenSketchArgs): Promise<void> {
    const openSeq = ++this.#openSeq;
    this.#disposed = false;
    const ok = await ops.awaitPriorSessionWork(
      () => this.#closingFlush,
      () => this.#inflight,
      ops.awaitActiveClosingFlush(),
      () => openSeq === this.#openSeq && !this.#disposed,
    );
    if (!ok) return;

    this.#clearUiState();
    this.#editGen = 0;
    this.#trackers = ops.createEmptyTrackers();
    this.#meta = ops.metaFromArgs(args);
    this.#expectedHash = null;

    ops.bindSketchLifecycle(this.#handles, () => this.#disposed, (opts) => this.flush(opts), () => void this.#reloadIfClean());

    const resolvedExisting = args.existingRoughRaw ? resolveAsset(args.docPath, args.existingRoughRaw) : null;
    if (!args.replaceRoughWithBlank && !args.initialUnderlayRel && resolvedExisting && isValidSketchRelPath(resolvedExisting)) {
      await this.#loadExistingSketch(resolvedExisting, openSeq);
      return;
    }

    const blank = ops.createBlankSessionDoc(args);
    this.relPath = null;
    this.refCount = 0;
    this.doc = blank.doc;
    this.#meta.underlayRaw = blank.underlayRaw;
    this.status = 'ready';
    this.renderRev++;
  }

  dispose(): void {
    const shouldFlush =
      (this.dirty && this.status === 'ready' && this.doc !== null && !this.liveConflict) ||
      this.#needsDocFlush;
    const snap = shouldFlush
      ? ops.buildUnmountSnapshot(this.#meta, {
          doc: this.doc,
          editGen: this.#editGen,
          relPath: this.relPath,
          expectedHash: this.#expectedHash,
          refCount: this.refCount,
          needsDocFlush: this.#needsDocFlush,
          inflight: this.#inflight,
        })
      : null;

    this.#disposed = true;
    this.#openSeq++;
    ops.disposeSketchLifecycle(this.#handles);
    this.#clearUiState();
    this.status = 'idle';
    this.doc = null;
    this.relPath = null;
    if (snap) void ops.trackClosingFlush(ops.runUnmountFlush(snap, this.#trackers));
  }

  #cancelTimer(): void {
    this.#cancelAutosave?.();
    this.#cancelAutosave = null;
  }

  #syncHistoryFlags(): void {
    this.canUndo = this.#history.canUndo;
    this.canRedo = this.#history.canRedo;
  }

  #markDirty(): void {
    this.#editGen++;
    this.dirty = true;
    this.capWarning = null;
    this.#discardUntil = 0;
    this.renderRev++;
    this.#cancelTimer();
    this.#cancelAutosave = later('storyboard.sketchAutosave', AUTOSAVE_MS, () => {
      this.#cancelAutosave = null;
      void this.#runSaveQueue();
    });
  }

  #isUntouchedBlank(): boolean {
    return Boolean(
      !this.relPath && !this.#trackers.pendingCreated && !this.dirty && this.doc && !this.doc.strokes.length && !this.doc.frames.length,
    );
  }

  commitCommand(cmd: SketchCommand): boolean {
    if (this.status !== 'ready' || !this.doc || this.resolving) return false;
    const next = this.#history.commit(this.doc, cmd);
    if (!next) {
      this.capWarning = t('storyboard.sketchCapReached');
      return false;
    }
    this.doc = next;
    this.#syncHistoryFlags();
    this.#markDirty();
    return true;
  }

  #stepHistory(dir: 'undo' | 'redo'): boolean {
    if (this.status !== 'ready' || !this.doc || this.resolving) return false;
    const untouched = this.#isUntouchedBlank();
    const next = dir === 'undo' ? this.#history.undo(this.doc) : this.#history.redo(this.doc);
    if (!next) return false;
    this.doc = next;
    this.#syncHistoryFlags();
    if (untouched) this.renderRev++;
    else this.#markDirty();
    return true;
  }

  undo(): boolean { return this.#stepHistory('undo'); }
  redo(): boolean { return this.#stepHistory('redo'); }

  #commitLayerPref(cmd: SketchCommand): void {
    if (!this.doc) return;
    if (!this.#isUntouchedBlank()) { this.commitCommand(cmd); return; }
    const next = this.#history.commit(this.doc, cmd);
    if (next) {
      this.doc = next;
      this.#syncHistoryFlags();
      this.renderRev++;
    }
  }

  toggleLayerVisible(layer: SketchLayerId): void {
    if (this.status !== 'ready' || !this.doc || this.resolving) return;
    const cur = this.doc.layers[layer];
    this.#commitLayerPref({ kind: 'layer_state', layer, before: { ...cur }, after: { ...cur, visible: !cur.visible } });
  }

  ensureLayerVisible(layer: SketchLayerId): boolean {
    if (this.status !== 'ready' || !this.doc || this.resolving) return false;
    const cur = this.doc.layers[layer];
    if (cur.visible) return false;
    this.#commitLayerPref({ kind: 'layer_state', layer, before: { ...cur }, after: { ...cur, visible: true } });
    return true;
  }

  setLayerOpacity(layer: SketchLayerId, opacity: number): void {
    if (this.status !== 'ready' || !this.doc || this.resolving) return;
    const clamped = Math.max(0, Math.min(100, Math.round(opacity)));
    const cur = this.doc.layers[layer];
    if (cur.opacity !== clamped) {
      this.#commitLayerPref({ kind: 'layer_state', layer, before: { ...cur }, after: { ...cur, opacity: clamped } });
    }
  }

  clearLayer(layer: SketchLayerId): boolean {
    if (this.status !== 'ready' || !this.doc || this.resolving) return false;
    const strokes = this.doc.strokes.filter((s) => s.layer === layer);
    const frames = this.doc.frames.filter((f) => f.layer === layer);
    return strokes.length || frames.length ? this.commitCommand({ kind: 'clear_layer', layer, strokes, frames }) : false;
  }

  #updateUnderlay(patch: Partial<Pick<SketchDoc, 'underlay_visible' | 'underlay_opacity'>>): void {
    if (this.status !== 'ready' || !this.doc?.underlay || this.resolving) return;
    const untouched = this.#isUntouchedBlank();
    this.doc = { ...this.doc, ...patch };
    if (untouched) this.renderRev++;
    else this.#markDirty();
  }

  toggleUnderlayVisible(): void {
    if (this.doc?.underlay) this.#updateUnderlay({ underlay_visible: !this.doc.underlay_visible });
  }

  setUnderlayOpacity(opacity: number): void {
    const clamped = Math.max(0, Math.min(100, Math.round(opacity)));
    if (this.doc?.underlay && this.doc.underlay_opacity !== clamped) {
      this.#updateUnderlay({ underlay_opacity: clamped });
    }
  }

  async clearUnderlay(): Promise<boolean> {
    if (this.status !== 'ready' || !this.doc?.underlay || this.resolving) return false;
    let ok = false;
    const openSeq = this.#openSeq;
    await this.#enqueue(async () => {
      if (this.#disposed || openSeq !== this.#openSeq || this.status !== 'ready' || !this.doc?.underlay) return;
      const untouched = this.#isUntouchedBlank();
      if (this.relPath) {
        const res = await ops.clearUnderlayInMarkdown(this.#meta.docId, this.#meta.docPath, this.#meta.blockIndex, this.#meta.sessionId, this.relPath, this.#meta.expectedRoughRaw);
        if (this.#disposed || openSeq !== this.#openSeq) return;
        if (!res.edited) {
          this.errorMessage = t('storyboard.sketchRelinkFailed');
          return;
        }
        this.#meta.expectedRoughRaw = res.link;
        this.#needsDocFlush = true;
      }
      this.doc = { ...this.doc, underlay: null, underlay_rev: this.doc.underlay_rev + 1 };
      this.#meta.underlayRaw = null;
      if (untouched) this.renderRev++;
      else this.#markDirty();
      ok = true;
    });
    return ok;
  }

  async removeMissingLink(): Promise<boolean> {
    if (this.status !== 'missing') return false;
    const ok = await ops.removeMissingLinkInMarkdown(
      this.#meta.docId,
      this.#meta.blockIndex,
      this.#meta.sessionId,
      this.#meta.expectedRoughRaw,
      () => {
        this.#meta.expectedRoughRaw = null;
        this.#meta.underlayRaw = null;
        this.#needsDocFlush = true;
      },
    );
    if (ok) {
      this.#needsDocFlush = false;
      this.status = 'idle';
      this.missingRelPath = null;
    }
    return ok;
  }

  startNewAfterMissing(): void {
    if (this.status !== 'missing') return;
    this.relPath = null;
    this.missingRelPath = null;
    this.refCount = 0;
    this.conflictCopies = [];
    this.recoveryCopies = [];
    this.doc = createEmptySketchDoc(this.#meta.kind, aspectForFormat(this.#meta.format), null);
    this.#meta.underlayRaw = null;
    this.status = 'ready';
    this.renderRev++;
  }

  async #reloadIfClean(): Promise<void> {
    if (!ops.isCleanReloadEligible({ status: this.status, dirty: this.dirty, inflight: this.#inflight, resolving: this.resolving, relPath: this.relPath, liveConflict: this.liveConflict })) {
      return;
    }
    const target = this.relPath!;
    const openSeq = this.#openSeq;
    try {
      const outcome = await ipc.storyboardSketchRead(target);
      if (this.#disposed || openSeq !== this.#openSeq || this.relPath !== target || this.dirty || this.#inflight || this.resolving) return;
      if (outcome.status === 'missing') {
        this.#setMissing(outcome.rel_path, outcome.conflict_copies, outcome.recovery_copies, true);
        return;
      }
      this.#applyLoaded(target, outcome, outcome.rev_hash !== this.#expectedHash || this.status === 'missing');
    } catch {
    }
  }

  async #enqueue(task: () => Promise<void>): Promise<void> {
    return ops.runQueuedTask(
      () => this.#inflight,
      (p) => {
        this.#inflight = p;
      },
      task,
    );
  }

  async #persistOnce(): Promise<void> {
    if (this.status !== 'ready' || !this.doc || !this.dirty || this.liveConflict) return;
    const openSeq = this.#openSeq;
    const genAtStart = this.#editGen;
    const snapshot = cloneSketchDoc(this.doc);
    snapshot.tombstones = normalizeTombstones(snapshot.tombstones);
    if (!this.relPath || this.refCount > 1) {
      const linked = await ops.linkSketchForPersist({ ...this.#meta, relPath: this.relPath, trackers: this.#trackers, isStale: () => this.#disposed || openSeq !== this.#openSeq }, snapshot);
      if (linked.kind === 'stale') return;
      if (linked.kind === 'error') {
        this.errorMessage = linked.message;
        return;
      }
      this.relPath = linked.relPath;
      this.#expectedHash = linked.revHash;
      this.#meta.expectedRoughRaw = linked.link;
      this.refCount = 1;
      this.#needsDocFlush = true;
      snapshot.id = linked.id;
      if (this.doc) this.doc = { ...this.doc, id: linked.id };
    }
    if (!this.relPath || !this.#expectedHash) return;
    const nextHash = await ops.saveSketchToDisk(this.relPath, snapshot, this.#expectedHash, genAtStart, this.#trackers);
    if (this.#disposed || openSeq !== this.#openSeq) return;
    this.#expectedHash = nextHash;
    this.errorMessage = null;
    this.#recoveredHash = null;
    this.#discardUntil = 0;
    if (this.#editGen === genAtStart) this.dirty = false;
  }

  async #backupRecovery(): Promise<'already' | 'saved' | 'failed'> {
    const out = await ops.backupSketchRecovery(this.doc, this.relPath, this.#trackers, this.#recoveredHash);
    if (out.status !== 'saved') return out.status;
    this.#recoveredHash = out.hash;
    this.recoveryCopies = [...this.recoveryCopies.filter((c) => c.path !== out.entry.path), out.entry];
    return 'saved';
  }

  async #handleSaveError(err: unknown): Promise<void> {
    if (err instanceof KalemError && err.kind === 'conflict' && this.relPath) {
      ops.toastRecoveryIfSaved(await this.#backupRecovery());
      this.liveConflict = true;
      const meta = await ops.readLiveConflictDiskMeta(this.relPath);
      if (meta) {
        this.liveConflictDiskHash = meta.revHash;
        this.conflictCopies = meta.conflictCopies;
        this.recoveryCopies = meta.recoveryCopies;
      }
      return;
    }
    this.errorMessage = err instanceof Error ? err.message : String(err);
    ops.toastRecoveryIfSaved(await this.#backupRecovery());
  }

  async #runSaveQueue(): Promise<boolean> {
    if (!this.dirty) return true;
    if (this.liveConflict) return false;
    this.#cancelTimer();
    let failed = false;
    await this.#enqueue(async () => {
      failed = await ops.drainSaveQueueLoop({
        shouldContinue: () => this.dirty && !this.liveConflict && this.status === 'ready',
        setSaving: (v) => { this.saving = v; },
        persistOnce: () => this.#persistOnce(),
        hasError: () => Boolean(this.errorMessage),
        onError: (err) => this.#handleSaveError(err),
      });
    });
    return !failed && !this.dirty && !this.liveConflict;
  }

  async #settleCleanFlush(): Promise<boolean> {
    const needed = this.#needsDocFlush;
    this.#needsDocFlush = false;
    await ops.flushLinkedMarkdownIfNeeded(this.#meta.docId, needed);
    if (this.dirty) return false;
    this.#recoveredHash = null;
    this.#discardUntil = 0;
    return true;
  }

  async #runFlush(opts: SketchFlushOptions): Promise<boolean> {
    await ops.flushPanelDrafts(this.#meta.docId);
    if (this.status !== 'ready' || !this.doc) return true;
    this.#cancelTimer();
    if (!this.dirty && !this.#inflight) return this.#settleCleanFlush();
    if (this.#inflight) await this.#inflight.catch(() => {});
    if (this.dirty && !this.liveConflict) await this.#runSaveQueue();
    if (!this.dirty && !this.liveConflict && !this.errorMessage) return this.#settleCleanFlush();

    const genBeforeRecovery = this.#editGen;
    const backed = await this.#backupRecovery();
    ops.toastRecoveryIfSaved(backed);
    if (this.#editGen !== genBeforeRecovery) return false;
    if (this.relPath && (backed === 'already' || backed === 'saved')) return true;
    const verdict = ops.evaluateDiscardClose(opts, this.#discardUntil, DISCARD_WINDOW_MS);
    this.#discardUntil = verdict.nextDiscardUntil;
    return verdict.allow;
  }

  async flush(opts: SketchFlushOptions = {}): Promise<boolean> {
    const p = this.#runFlush(opts);
    if (!opts.closing) return p;
    this.#closingFlush = p;
    const tracked = ops.trackClosingFlush(p);
    try {
      return await tracked;
    } finally {
      if (this.#closingFlush === p) this.#closingFlush = null;
    }
  }

  async #runResolution(
    action: (relPath: string, isActive: () => boolean) => Promise<SketchReadResult | null>,
  ): Promise<boolean> {
    if (!this.relPath || this.resolving) return false;
    this.#cancelTimer();
    this.resolving = true;
    let ok = false;
    const openSeq = this.#openSeq;
    const isActive = () => Boolean(this.relPath && !this.#disposed && openSeq === this.#openSeq);
    try {
      await this.#enqueue(async () => {
        ok = await ops.runResolutionBody({
          isActive,
          setSaving: (v) => { this.saving = v; },
          run: () => action(this.relPath!, isActive),
          onSuccess: (res) => {
            this.liveConflict = this.dirty = false;
            this.liveConflictDiskHash = this.errorMessage = this.#recoveredHash = null;
            this.#discardUntil = 0;
            this.#applyLoaded(this.relPath!, res, true);
          },
          onError: (msg) => { this.errorMessage = msg; },
        });
      });
    } finally {
      this.resolving = false;
    }
    return ok;
  }

  async resolveLive(mode: CombineMode): Promise<boolean> {
    return this.doc
      ? this.#runResolution((relPath, isActive) =>
          this.doc ? ops.resolveLiveSketchIpc(relPath, this.doc, this.liveConflictDiskHash, mode, isActive) : Promise.resolve(null),
        )
      : false;
  }

  async resolveConflictCopy(conflictId: string, mode: CombineMode): Promise<boolean> {
    return this.#runResolution((relPath) =>
      ipc.storyboardSketchCombine(relPath, conflictId, null, mode, this.dirty && this.doc ? this.doc : null),
    );
  }

  async combineRecovery(recoveryName: string): Promise<boolean> {
    return this.#runResolution((relPath) =>
      ipc.storyboardSketchCombineRecovery(relPath, recoveryName, this.dirty && this.doc ? this.doc : null),
    );
  }
}
