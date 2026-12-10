import { resolveAsset } from '../assets';
import { t } from '../i18n';
import {
  ipc,
  KalemError,
  onAssetsChanged,
  onConflictArrival,
  type CombineMode,
  type SketchConflictCopy,
  type SketchDoc,
  type SketchKind,
  type SketchRecoveryCopy,
} from '../ipc';
import type { ComicFormat } from '../ipc/types/ComicFormat';
import type { SketchLayerId } from '../ipc/types/SketchLayerId';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import { isSyncPending, registerSketchFlush, type SketchFlushOptions } from '../stores/sketchFlush';
import { ui } from '../stores/ui.svelte';
import { later } from '../timers';
import { parseStoryboard, type PageBlock } from './ast';
import { buildSetRoughSpec } from './mutations';
import {
  aspectForFormat,
  canonicalSketchHash,
  cloneSketchDoc,
  createEmptySketchDoc,
  isValidSketchRelPath,
  normalizeTombstones,
  sketchStemFromRelPath,
} from './sketch';
import { SketchHistory, type SketchCommand } from './sketchFrames';
import { storyboardStore, toRelativeRoughLink } from './store.svelte';

const AUTOSAVE_MS = 1_200;
const DISCARD_WINDOW_MS = 10_000;

export type SketchSessionStatus = 'idle' | 'loading' | 'ready' | 'missing' | 'error';

export function fingerprintBlock(blk: PageBlock): string {
  const label = blk.label ?? '';
  const firstLine = blk.panels[0]?.lines[0]?.text ?? '';
  return `${blk.kind}|${label}|${blk.panels.length}|${firstLine.slice(0, 48)}`;
}

let activeClosingFlush: Promise<unknown> | null = null;

function trackClosingFlush<T>(promise: Promise<T>): Promise<T> {
  const tracked = (activeClosingFlush ? activeClosingFlush.catch(() => {}) : Promise.resolve()).then(
    () => promise,
  );
  activeClosingFlush = tracked;
  void tracked.finally(() => {
    if (activeClosingFlush === tracked) activeClosingFlush = null;
  });
  return tracked;
}

interface PendingCreated {
  relPath: string;
  revHash: string;
  id: string;
  link: string;
}

interface UnmountSnapshot {
  doc: SketchDoc | null;
  genAtDispose: number;
  relPath: string | null;
  expectedHash: string | null;
  refCount: number;
  docId: string;
  docPath: string;
  blockIndex: number;
  sessionId: number;
  expectedRoughRaw: string | null;
  underlayRaw: string | null;
  blockFingerprint: string | null;
  needsDocFlush: boolean;
  prevInflight: Promise<void> | null;
}

export interface OpenSketchArgs {
  docId: string;
  docPath: string;
  blockIndex: number;
  format: ComicFormat;
  blockKind: 'page' | 'spread';
  existingRoughRaw: string | null;
  existingUnderlayRaw: string | null;
  blockFingerprint?: string | null;
  initialUnderlayRel?: string | null;
  replaceRoughWithBlank?: boolean;
}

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

  #docId = '';
  #docPath = '';
  #blockIndex = 0;
  #format: ComicFormat = 'manga';
  #kind: SketchKind = 'page';
  #expectedRoughRaw: string | null = null;
  #underlayRaw: string | null = null;
  #blockFingerprint: string | null = null;
  #expectedHash: string | null = null;
  #pendingCreated: PendingCreated | null = null;
  #lastSavedGen = 0;
  #lastSavedRelPath: string | null = null;
  #lastSavedHash: string | null = null;
  #lastLinkedRelPath: string | null = null;
  #lastLinkedId: string | null = null;
  #bindingAssets = false;
  #bindingConflicts = false;
  #disposed = false;
  #sessionId = 0;
  #openSeq = 0;
  #editGen = 0;
  #needsDocFlush = false;
  #inflight: Promise<void> | null = null;
  #closingFlush: Promise<boolean> | null = null;
  #cancelAutosave: (() => void) | null = null;
  #recoveredHash: string | null = null;
  #discardUntil = 0;
  #history = new SketchHistory();
  #unlistenFlush: (() => void) | null = null;
  #unlistenAssets: (() => void) | null = null;
  #unlistenConflicts: (() => void) | null = null;

  get isSyncWaiting(): boolean {
    return isSyncPending();
  }

  get hasBlockingConflict(): boolean {
    return this.liveConflict;
  }

  async open(args: OpenSketchArgs): Promise<void> {
    const openSeq = ++this.#openSeq;
    this.#disposed = false;
    if (activeClosingFlush) {
      await activeClosingFlush.catch(() => false);
      if (openSeq !== this.#openSeq || this.#disposed) return;
    }
    if (this.#closingFlush) {
      await this.#closingFlush.catch(() => false);
      if (openSeq !== this.#openSeq || this.#disposed) return;
    }
    if (this.#inflight) {
      await this.#inflight.catch(() => {});
      if (openSeq !== this.#openSeq || this.#disposed) return;
    }

    this.#cancelTimer();
    this.#history.clear();
    this.canUndo = false;
    this.canRedo = false;
    this.dirty = false;
    this.saving = false;
    this.resolving = false;
    this.errorMessage = null;
    this.capWarning = null;
    this.liveConflict = false;
    this.liveConflictDiskHash = null;
    this.conflictCopies = [];
    this.recoveryCopies = [];
    this.recoveryDismissed = false;
    this.missingRelPath = null;
    this.#recoveredHash = null;
    this.#discardUntil = 0;
    this.#editGen = 0;
    this.#lastSavedGen = 0;
    this.#lastSavedRelPath = null;
    this.#lastSavedHash = null;
    this.#lastLinkedRelPath = null;
    this.#lastLinkedId = null;
    this.#pendingCreated = null;
    this.#needsDocFlush = false;

    this.#docId = args.docId;
    this.#docPath = args.docPath;
    this.#blockIndex = args.blockIndex;
    this.#format = args.format;
    this.#kind = args.blockKind;
    this.#sessionId = project.session;
    this.#expectedRoughRaw = args.existingRoughRaw;
    this.#underlayRaw = args.existingUnderlayRaw;
    this.#blockFingerprint = args.blockFingerprint ?? null;
    this.#expectedHash = null;

    this.#bindLifecycle();

    const resolvedExisting = args.existingRoughRaw
      ? resolveAsset(args.docPath, args.existingRoughRaw)
      : null;

    if (!args.replaceRoughWithBlank && !args.initialUnderlayRel && resolvedExisting && isValidSketchRelPath(resolvedExisting)) {
      this.status = 'loading';
      this.relPath = resolvedExisting;
      try {
        const outcome = await ipc.storyboardSketchRead(resolvedExisting);
        if (openSeq !== this.#openSeq || this.#disposed) return;
        if (outcome.status === 'missing') {
          this.status = 'missing';
          this.doc = null;
          this.missingRelPath = outcome.rel_path;
          this.conflictCopies = outcome.conflict_copies;
          this.recoveryCopies = outcome.recovery_copies;
          return;
        }
        this.doc = cloneSketchDoc(outcome.sketch);
        this.#expectedHash = outcome.rev_hash;
        this.refCount = outcome.ref_count;
        this.conflictCopies = outcome.conflict_copies;
        this.recoveryCopies = outcome.recovery_copies;
        this.status = 'ready';
        this.renderRev++;
        storyboardStore.updateSketchPreview(resolvedExisting, outcome.rev_hash, outcome.sketch);
      } catch (e) {
        if (openSeq !== this.#openSeq || this.#disposed) return;
        this.status = 'error';
        this.doc = null;
        this.errorMessage = e instanceof Error ? e.message : String(e);
      }
      return;
    }

    const underlayLeaf = args.initialUnderlayRel
      ? args.initialUnderlayRel.split('/').pop() ?? null
      : null;
    this.relPath = null;
    this.refCount = 0;
    this.doc = createEmptySketchDoc(args.blockKind, aspectForFormat(args.format), underlayLeaf);
    if (args.initialUnderlayRel) {
      this.#underlayRaw = toRelativeRoughLink(args.docPath, args.initialUnderlayRel);
    } else if (args.replaceRoughWithBlank) {
      this.#underlayRaw = null;
    }
    this.status = 'ready';
    this.renderRev++;
  }

  #bindLifecycle(): void {
    if (!this.#unlistenFlush) {
      this.#unlistenFlush = registerSketchFlush((opts) => this.flush(opts));
    }
    if (!this.#unlistenAssets && !this.#bindingAssets) {
      this.#bindingAssets = true;
      void onAssetsChanged(() => {
        void this.#reloadIfClean();
      })
        .then((off) => {
          this.#bindingAssets = false;
          if (this.#disposed || this.#unlistenAssets) {
            off();
            return;
          }
          this.#unlistenAssets = off;
        })
        .catch(() => {
          this.#bindingAssets = false;
        });
    }
    if (!this.#unlistenConflicts && !this.#bindingConflicts) {
      this.#bindingConflicts = true;
      void onConflictArrival(() => {
        void this.#reloadIfClean();
      })
        .then((off) => {
          this.#bindingConflicts = false;
          if (this.#disposed || this.#unlistenConflicts) {
            off();
            return;
          }
          this.#unlistenConflicts = off;
        })
        .catch(() => {
          this.#bindingConflicts = false;
        });
    }
  }

  dispose(): void {
    const shouldFlush =
      (this.dirty && this.status === 'ready' && this.doc !== null && !this.liveConflict) ||
      this.#needsDocFlush;
    const snap: UnmountSnapshot | null = shouldFlush
      ? {
          doc: this.doc ? cloneSketchDoc(this.doc) : null,
          genAtDispose: this.#editGen,
          relPath: this.relPath,
          expectedHash: this.#expectedHash,
          refCount: this.refCount,
          docId: this.#docId,
          docPath: this.#docPath,
          blockIndex: this.#blockIndex,
          sessionId: this.#sessionId,
          expectedRoughRaw: this.#expectedRoughRaw,
          underlayRaw: this.#underlayRaw,
          blockFingerprint: this.#blockFingerprint,
          needsDocFlush: this.#needsDocFlush,
          prevInflight: this.#inflight,
        }
      : null;

    this.#disposed = true;
    this.#openSeq++;
    this.#cancelTimer();
    this.#unlistenFlush?.();
    this.#unlistenFlush = null;
    this.#unlistenAssets?.();
    this.#unlistenAssets = null;
    this.#bindingAssets = false;
    this.#unlistenConflicts?.();
    this.#unlistenConflicts = null;
    this.#bindingConflicts = false;
    this.status = 'idle';
    this.doc = null;
    this.relPath = null;
    this.dirty = false;
    this.saving = false;
    this.resolving = false;
    this.liveConflict = false;
    this.liveConflictDiskHash = null;
    this.conflictCopies = [];
    this.recoveryCopies = [];
    this.missingRelPath = null;
    this.errorMessage = null;
    this.capWarning = null;
    this.#history.clear();
    this.canUndo = false;
    this.canRedo = false;
    this.#recoveredHash = null;
    this.#discardUntil = 0;
    this.#needsDocFlush = false;

    if (snap) {
      void trackClosingFlush(this.#runUnmountFlush(snap));
    }
  }

  #matchesBlockFingerprint(docId: string, blockIndex: number, expectedFingerprint: string | null): boolean {
    if (expectedFingerprint === null) return true;
    const body = editorSession.stateOf(docId)?.sliceDoc();
    if (body === undefined) return true;
    const blk = parseStoryboard(body).blocks[blockIndex];
    if (!blk || blk.kind === 'blank') return false;
    return fingerprintBlock(blk) === expectedFingerprint;
  }

  async #runUnmountFlush(snap: UnmountSnapshot): Promise<void> {
    if (snap.prevInflight) {
      await snap.prevInflight.catch(() => {});
    }
    if (project.session !== snap.sessionId) return;

    let needsDocFlush = snap.needsDocFlush || this.#lastLinkedRelPath !== null;
    const alreadyLinked = Boolean(
      this.#lastLinkedRelPath !== null ||
        (this.#lastSavedRelPath !== null && this.#lastSavedRelPath !== snap.relPath),
    );
    let relPath = this.#lastLinkedRelPath ?? this.#lastSavedRelPath ?? snap.relPath;
    let expectedHash = this.#lastSavedHash ?? snap.expectedHash;

    if (snap.doc && this.#lastSavedGen < snap.genAtDispose) {
      const toSave = cloneSketchDoc(snap.doc);
      toSave.tombstones = normalizeTombstones(toSave.tombstones);
      try {
        if (!alreadyLinked && (!relPath || snap.refCount > 1)) {
          const isBlank = !relPath;
          if (
            !storyboardStore.checkAttachAllowed(snap.docId, snap.blockIndex) ||
            (isBlank &&
              snap.expectedRoughRaw === null &&
              !this.#matchesBlockFingerprint(snap.docId, snap.blockIndex, snap.blockFingerprint))
          ) {
            if (this.#pendingCreated) {
              await ipc
                .storyboardSketchKeepRecovery(this.#pendingCreated.relPath, {
                  ...toSave,
                  id: this.#pendingCreated.id,
                })
                .catch(() => {});
            }
            return;
          }
          if (!this.#pendingCreated) {
            const created = await ipc.storyboardSketchCreate(
              toSave.kind,
              toSave.aspect,
              isBlank ? toSave.underlay : null,
              null,
              isBlank ? null : relPath,
            );
            this.#pendingCreated = {
              relPath: created.rel_path,
              revHash: created.rev_hash,
              id: created.sketch.id,
              link: toRelativeRoughLink(snap.docPath, created.rel_path),
            };
          }
          const pending = this.#pendingCreated;
          const linked = await editorSession.edit(
            snap.docId,
            (state) =>
              buildSetRoughSpec(state, snap.blockIndex, pending.link, {
                expectedRough: snap.expectedRoughRaw,
                underlayPath: snap.underlayRaw,
              }),
            () => project.session === snap.sessionId,
          );
          if (!linked) {
            await ipc
              .storyboardSketchKeepRecovery(pending.relPath, { ...toSave, id: pending.id })
              .catch(() => {});
            return;
          }
          relPath = pending.relPath;
          expectedHash = pending.revHash;
          toSave.id = pending.id;
          this.#pendingCreated = null;
          needsDocFlush = true;
        }

        if (relPath && expectedHash) {
          const stem = sketchStemFromRelPath(relPath) ?? this.#lastLinkedId;
          if (stem) toSave.id = stem;
          const res = await ipc.storyboardSketchSave(relPath, toSave, expectedHash);
          this.#lastSavedGen = snap.genAtDispose;
          this.#lastSavedRelPath = relPath;
          this.#lastSavedHash = res.rev_hash;
          storyboardStore.updateSketchPreview(relPath, res.rev_hash, toSave);
        }
      } catch {
        const targetRel = relPath ?? this.#pendingCreated?.relPath ?? null;
        if (targetRel) {
          const targetStem =
            sketchStemFromRelPath(targetRel) ?? this.#lastLinkedId ?? this.#pendingCreated?.id ?? null;
          const recDoc =
            targetStem && toSave.id !== targetStem ? { ...toSave, id: targetStem } : toSave;
          await ipc.storyboardSketchKeepRecovery(targetRel, recDoc).catch(() => {});
        }
      }
    }

    if (needsDocFlush && snap.docId && project.session === snap.sessionId) {
      await editorSession.flush(snap.docId, { force: true }).catch(() => false);
    }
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
    this.renderRev++;
    this.#scheduleAutosave();
  }

  #scheduleAutosave(): void {
    this.#cancelTimer();
    this.#cancelAutosave = later('storyboard.sketchAutosave', AUTOSAVE_MS, () => {
      this.#cancelAutosave = null;
      void this.#runSaveQueue();
    });
  }

  #isUntouchedBlank(): boolean {
    return Boolean(
      !this.relPath &&
        !this.#pendingCreated &&
        !this.dirty &&
        this.doc &&
        this.doc.strokes.length === 0 &&
        this.doc.frames.length === 0,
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

  undo(): boolean {
    if (this.status !== 'ready' || !this.doc || this.resolving) return false;
    const untouched = this.#isUntouchedBlank();
    const next = this.#history.undo(this.doc);
    if (!next) return false;
    this.doc = next;
    this.#syncHistoryFlags();
    if (untouched) {
      this.renderRev++;
    } else {
      this.#markDirty();
    }
    return true;
  }

  redo(): boolean {
    if (this.status !== 'ready' || !this.doc || this.resolving) return false;
    const untouched = this.#isUntouchedBlank();
    const next = this.#history.redo(this.doc);
    if (!next) return false;
    this.doc = next;
    this.#syncHistoryFlags();
    if (untouched) {
      this.renderRev++;
    } else {
      this.#markDirty();
    }
    return true;
  }

  toggleLayerVisible(layer: SketchLayerId): void {
    if (this.status !== 'ready' || !this.doc || this.resolving) return;
    const untouched = this.#isUntouchedBlank();
    const cur = this.doc.layers[layer];
    const cmd: SketchCommand = {
      kind: 'layer_state',
      layer,
      before: { ...cur },
      after: { ...cur, visible: !cur.visible },
    };
    if (untouched) {
      const next = this.#history.commit(this.doc, cmd);
      if (next) {
        this.doc = next;
        this.#syncHistoryFlags();
        this.renderRev++;
      }
      return;
    }
    this.commitCommand(cmd);
  }

  setLayerOpacity(layer: SketchLayerId, opacity: number): void {
    if (this.status !== 'ready' || !this.doc || this.resolving) return;
    const clamped = Math.max(0, Math.min(100, Math.round(opacity)));
    const cur = this.doc.layers[layer];
    if (cur.opacity === clamped) return;
    const untouched = this.#isUntouchedBlank();
    const cmd: SketchCommand = {
      kind: 'layer_state',
      layer,
      before: { ...cur },
      after: { ...cur, opacity: clamped },
    };
    if (untouched) {
      const next = this.#history.commit(this.doc, cmd);
      if (next) {
        this.doc = next;
        this.#syncHistoryFlags();
        this.renderRev++;
      }
      return;
    }
    this.commitCommand(cmd);
  }

  clearLayer(layer: SketchLayerId): boolean {
    if (this.status !== 'ready' || !this.doc || this.resolving) return false;
    const strokes = this.doc.strokes.filter((s) => s.layer === layer);
    const frames = this.doc.frames.filter((f) => f.layer === layer);
    if (!strokes.length && !frames.length) return false;
    return this.commitCommand({ kind: 'clear_layer', layer, strokes, frames });
  }

  toggleUnderlayVisible(): void {
    if (this.status !== 'ready' || !this.doc || !this.doc.underlay || this.resolving) return;
    const untouched = this.#isUntouchedBlank();
    this.doc = { ...this.doc, underlay_visible: !this.doc.underlay_visible };
    if (untouched) {
      this.renderRev++;
    } else {
      this.#markDirty();
    }
  }

  setUnderlayOpacity(opacity: number): void {
    if (this.status !== 'ready' || !this.doc || !this.doc.underlay || this.resolving) return;
    const clamped = Math.max(0, Math.min(100, Math.round(opacity)));
    if (this.doc.underlay_opacity === clamped) return;
    const untouched = this.#isUntouchedBlank();
    this.doc = { ...this.doc, underlay_opacity: clamped };
    if (untouched) {
      this.renderRev++;
    } else {
      this.#markDirty();
    }
  }

  async clearUnderlay(): Promise<boolean> {
    if (this.status !== 'ready' || !this.doc || !this.doc.underlay || this.resolving) return false;
    let ok = false;
    const openSeq = this.#openSeq;
    await this.#enqueue(async () => {
      if (this.#disposed || openSeq !== this.#openSeq || this.status !== 'ready' || !this.doc || !this.doc.underlay) {
        return;
      }
      const untouched = this.#isUntouchedBlank();
      if (this.relPath) {
        const link = toRelativeRoughLink(this.#docPath, this.relPath);
        const expectedSession = this.#sessionId;
        const edited = await editorSession.edit(
          this.#docId,
          (state) =>
            buildSetRoughSpec(state, this.#blockIndex, link, {
              expectedRough: this.#expectedRoughRaw,
              underlayPath: null,
            }),
          () => project.session === expectedSession,
        );
        if (this.#disposed || openSeq !== this.#openSeq) return;
        if (!edited) {
          this.errorMessage = t('storyboard.sketchRelinkFailed');
          return;
        }
        this.#expectedRoughRaw = link;
        this.#needsDocFlush = true;
      }
      this.doc = {
        ...this.doc,
        underlay: null,
        underlay_rev: this.doc.underlay_rev + 1,
      };
      this.#underlayRaw = null;
      if (untouched) {
        this.renderRev++;
      } else {
        this.#markDirty();
      }
      ok = true;
    });
    return ok;
  }

  async removeMissingLink(): Promise<boolean> {
    if (this.status !== 'missing') return false;
    const expectedSession = this.#sessionId;
    const ok = await editorSession.edit(
      this.#docId,
      (state) =>
        buildSetRoughSpec(state, this.#blockIndex, null, {
          expectedRough: this.#expectedRoughRaw,
        }),
      () => project.session === expectedSession,
    );
    if (ok) {
      this.#expectedRoughRaw = null;
      this.#underlayRaw = null;
      this.#needsDocFlush = true;
      await editorSession.flush(this.#docId, { force: true });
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
    this.doc = createEmptySketchDoc(this.#kind, aspectForFormat(this.#format), null);
    this.#underlayRaw = null;
    this.status = 'ready';
    this.renderRev++;
  }

  async #reloadIfClean(): Promise<void> {
    if (
      (this.status !== 'ready' && this.status !== 'missing') ||
      this.dirty ||
      this.#inflight ||
      this.resolving ||
      !this.relPath ||
      this.liveConflict
    ) {
      return;
    }
    const target = this.relPath;
    const openSeq = this.#openSeq;
    try {
      const outcome = await ipc.storyboardSketchRead(target);
      if (
        this.#disposed ||
        openSeq !== this.#openSeq ||
        this.relPath !== target ||
        this.dirty ||
        this.#inflight ||
        this.resolving
      ) {
        return;
      }
      if (outcome.status === 'missing') {
        this.status = 'missing';
        this.doc = null;
        this.missingRelPath = outcome.rel_path;
        this.conflictCopies = outcome.conflict_copies;
        this.recoveryCopies = outcome.recovery_copies;
        this.#history.clear();
        this.#syncHistoryFlags();
        return;
      }
      const changed = outcome.rev_hash !== this.#expectedHash || this.status === 'missing';
      this.doc = cloneSketchDoc(outcome.sketch);
      this.#expectedHash = outcome.rev_hash;
      this.refCount = outcome.ref_count;
      this.conflictCopies = outcome.conflict_copies;
      this.recoveryCopies = outcome.recovery_copies;
      this.missingRelPath = null;
      this.status = 'ready';
      if (changed) {
        this.#history.clear();
        this.#syncHistoryFlags();
      }
      this.renderRev++;
      storyboardStore.updateSketchPreview(target, outcome.rev_hash, outcome.sketch);
    } catch {
    }
  }

  async #enqueue(task: () => Promise<void>): Promise<void> {
    const prev = this.#inflight ?? Promise.resolve();
    const next = prev.catch(() => {}).then(task);
    this.#inflight = next;
    try {
      await next;
    } finally {
      if (this.#inflight === next) this.#inflight = null;
    }
  }

  async #persistOnce(): Promise<void> {
    if (this.status !== 'ready' || !this.doc || !this.dirty || this.liveConflict) return;
    const openSeq = this.#openSeq;
    const genAtStart = this.#editGen;
    const snapshot = cloneSketchDoc(this.doc);
    snapshot.tombstones = normalizeTombstones(snapshot.tombstones);

    if (!this.relPath || this.refCount > 1) {
      const isBlank = !this.relPath;
      if (!storyboardStore.checkAttachAllowed(this.#docId, this.#blockIndex)) {
        this.errorMessage = t('storyboard.errBodySaveBlocked');
        return;
      }
      if (
        isBlank &&
        this.#expectedRoughRaw === null &&
        !this.#matchesBlockFingerprint(this.#docId, this.#blockIndex, this.#blockFingerprint)
      ) {
        this.errorMessage = t('storyboard.sketchRelinkFailed');
        return;
      }
      if (!this.#pendingCreated) {
        const created = await ipc.storyboardSketchCreate(
          snapshot.kind,
          snapshot.aspect,
          isBlank ? snapshot.underlay : null,
          null,
          isBlank ? null : this.relPath,
        );
        this.#pendingCreated = {
          relPath: created.rel_path,
          revHash: created.rev_hash,
          id: created.sketch.id,
          link: toRelativeRoughLink(this.#docPath, created.rel_path),
        };
        if (this.#disposed || openSeq !== this.#openSeq) return;
      }
      const pending = this.#pendingCreated;
      const expectedSession = this.#sessionId;
      const linked = await editorSession.edit(
        this.#docId,
        (state) =>
          buildSetRoughSpec(state, this.#blockIndex, pending.link, {
            expectedRough: this.#expectedRoughRaw,
            underlayPath: this.#underlayRaw,
          }),
        () => project.session === expectedSession,
      );
      if (this.#disposed || openSeq !== this.#openSeq) {
        if (linked) {
          this.#lastLinkedRelPath = pending.relPath;
          this.#lastLinkedId = pending.id;
          this.#lastSavedRelPath = null;
          this.#lastSavedHash = pending.revHash;
          this.#pendingCreated = null;
        }
        return;
      }
      if (!linked) {
        this.errorMessage = t('storyboard.sketchRelinkFailed');
        return;
      }
      this.relPath = pending.relPath;
      this.#expectedHash = pending.revHash;
      this.#expectedRoughRaw = pending.link;
      this.refCount = 1;
      this.#pendingCreated = null;
      this.#needsDocFlush = true;
      snapshot.id = pending.id;
      if (this.doc) this.doc = { ...this.doc, id: pending.id };
    }

    if (!this.relPath || !this.#expectedHash) return;
    const targetRel = this.relPath;
    const expectedHash = this.#expectedHash;
    const res = await ipc.storyboardSketchSave(targetRel, snapshot, expectedHash);
    this.#lastSavedGen = genAtStart;
    this.#lastSavedRelPath = targetRel;
    this.#lastSavedHash = res.rev_hash;
    storyboardStore.updateSketchPreview(targetRel, res.rev_hash, snapshot);
    if (this.#disposed || openSeq !== this.#openSeq) return;
    this.#expectedHash = res.rev_hash;
    this.errorMessage = null;
    this.#recoveredHash = null;
    this.#discardUntil = 0;
    if (this.#editGen === genAtStart) {
      this.dirty = false;
    }
  }

  async #backupRecovery(): Promise<'already' | 'saved' | 'failed'> {
    const targetRel = this.relPath ?? this.#pendingCreated?.relPath ?? null;
    if (!this.doc || !targetRel) return 'failed';
    const recDoc =
      !this.doc.id && this.#pendingCreated
        ? { ...this.doc, id: this.#pendingCreated.id }
        : this.doc;
    const currentHash = canonicalSketchHash(recDoc);
    if (currentHash === this.#recoveredHash) return 'already';
    try {
      const savedTo = await ipc.storyboardSketchKeepRecovery(targetRel, recDoc);
      this.#recoveredHash = currentHash;
      this.recoveryCopies = [
        ...this.recoveryCopies.filter((c) => c.path !== savedTo),
        { path: savedTo, name: savedTo.split('/').pop() ?? savedTo },
      ];
      return 'saved';
    } catch {
      return 'failed';
    }
  }

  async #runSaveQueue(): Promise<boolean> {
    if (!this.dirty) return true;
    if (this.liveConflict) return false;
    this.#cancelTimer();
    let failed = false;
    await this.#enqueue(async () => {
      while (this.dirty && !this.liveConflict && this.status === 'ready') {
        this.saving = true;
        try {
          await this.#persistOnce();
          if (this.errorMessage) {
            failed = true;
            break;
          }
        } catch (err) {
          failed = true;
          if (err instanceof KalemError && err.kind === 'conflict' && this.relPath) {
            const backed = await this.#backupRecovery();
            if (backed === 'saved') {
              ui.toast(t('storyboard.sketchRecoverySaved'), 'warn', { key: 'sketch-recovery' });
            }
            this.liveConflict = true;
            try {
              const disk = await ipc.storyboardSketchRead(this.relPath);
              if (disk.status === 'loaded') {
                this.liveConflictDiskHash = disk.rev_hash;
                this.conflictCopies = disk.conflict_copies;
                this.recoveryCopies = disk.recovery_copies;
              }
            } catch {
            }
          } else {
            this.errorMessage = err instanceof Error ? err.message : String(err);
            const backed = await this.#backupRecovery();
            if (backed === 'saved') {
              ui.toast(t('storyboard.sketchRecoverySaved'), 'warn', { key: 'sketch-recovery' });
            }
          }
          break;
        } finally {
          this.saving = false;
        }
      }
    });
    return !failed && !this.dirty && !this.liveConflict;
  }

  async flush(opts: SketchFlushOptions = {}): Promise<boolean> {
    const closing = opts.closing ?? false;
    const allowDiscard = opts.allowDiscard ?? false;

    const run = async (): Promise<boolean> => {
      if (this.status !== 'ready' || !this.doc) return true;
      this.#cancelTimer();

      if (!this.dirty && !this.#inflight) {
        if (this.#needsDocFlush && this.#docId) {
          this.#needsDocFlush = false;
          await editorSession.flush(this.#docId, { force: true }).catch(() => false);
        }
        this.#recoveredHash = null;
        this.#discardUntil = 0;
        return true;
      }

      if (this.#inflight) {
        await this.#inflight.catch(() => {});
      }

      if (this.dirty && !this.liveConflict) {
        await this.#runSaveQueue();
      }

      if (!this.dirty && !this.liveConflict && !this.errorMessage) {
        if (this.#needsDocFlush && this.#docId) {
          this.#needsDocFlush = false;
          await editorSession.flush(this.#docId, { force: true }).catch(() => false);
        }
        this.#recoveredHash = null;
        this.#discardUntil = 0;
        return true;
      }

      const backed = await this.#backupRecovery();
      if (backed === 'saved') {
        ui.toast(t('storyboard.sketchRecoverySaved'), 'warn', { key: 'sketch-recovery' });
      }
      if (this.relPath && (backed === 'already' || backed === 'saved')) {
        return true;
      }

      if (closing && allowDiscard) {
        if (Date.now() <= this.#discardUntil) {
          this.#discardUntil = 0;
          return true;
        }
        this.#discardUntil = Date.now() + DISCARD_WINDOW_MS;
        const msg = t('storyboard.sketchCloseRefused');
        if (opts.onCloseRefused) opts.onCloseRefused(msg);
        else ui.toast(msg, 'error', { key: 'sketch-close-refused' });
        return false;
      }
      return false;
    };

    const p = run();
    if (closing) {
      this.#closingFlush = p;
      const tracked = trackClosingFlush(p);
      try {
        return await tracked;
      } finally {
        if (this.#closingFlush === p) this.#closingFlush = null;
      }
    }
    return p;
  }

  async resolveLive(mode: CombineMode): Promise<boolean> {
    if (!this.relPath || !this.doc || this.resolving) return false;
    this.#cancelTimer();
    this.resolving = true;
    let ok = false;
    const openSeq = this.#openSeq;
    try {
      await this.#enqueue(async () => {
        if (!this.relPath || !this.doc || this.#disposed || openSeq !== this.#openSeq) return;
        this.saving = true;
        try {
          let diskHash = this.liveConflictDiskHash;
          if (!diskHash) {
            const read = await ipc.storyboardSketchRead(this.relPath);
            if (this.#disposed || openSeq !== this.#openSeq || read.status !== 'loaded') return;
            diskHash = read.rev_hash;
          }
          const res = await ipc.storyboardSketchResolveLive(this.relPath, this.doc, diskHash, mode);
          if (this.#disposed || openSeq !== this.#openSeq) return;
          this.doc = cloneSketchDoc(res.sketch);
          this.#expectedHash = res.rev_hash;
          this.refCount = res.ref_count;
          this.conflictCopies = res.conflict_copies;
          this.recoveryCopies = res.recovery_copies;
          this.missingRelPath = null;
          this.status = 'ready';
          this.liveConflict = false;
          this.liveConflictDiskHash = null;
          this.dirty = false;
          this.errorMessage = null;
          this.#recoveredHash = null;
          this.#discardUntil = 0;
          this.#history.clear();
          this.#syncHistoryFlags();
          this.renderRev++;
          storyboardStore.updateSketchPreview(this.relPath, res.rev_hash, res.sketch);
          ok = true;
        } catch (e) {
          if (!this.#disposed && openSeq === this.#openSeq) {
            this.errorMessage = e instanceof Error ? e.message : String(e);
          }
        } finally {
          this.saving = false;
        }
      });
    } finally {
      this.resolving = false;
    }
    return ok;
  }

  async resolveConflictCopy(conflictId: string, mode: CombineMode): Promise<boolean> {
    if (!this.relPath || this.resolving) return false;
    this.#cancelTimer();
    this.resolving = true;
    let ok = false;
    const openSeq = this.#openSeq;
    try {
      await this.#enqueue(async () => {
        if (!this.relPath || this.#disposed || openSeq !== this.#openSeq) return;
        this.saving = true;
        try {
          const local = this.dirty && this.doc ? this.doc : null;
          const res = await ipc.storyboardSketchCombine(this.relPath, conflictId, null, mode, local);
          if (this.#disposed || openSeq !== this.#openSeq) return;
          this.doc = cloneSketchDoc(res.sketch);
          this.#expectedHash = res.rev_hash;
          this.refCount = res.ref_count;
          this.conflictCopies = res.conflict_copies;
          this.recoveryCopies = res.recovery_copies;
          this.missingRelPath = null;
          this.status = 'ready';
          this.liveConflict = false;
          this.liveConflictDiskHash = null;
          this.dirty = false;
          this.errorMessage = null;
          this.#recoveredHash = null;
          this.#discardUntil = 0;
          this.#history.clear();
          this.#syncHistoryFlags();
          this.renderRev++;
          storyboardStore.updateSketchPreview(this.relPath, res.rev_hash, res.sketch);
          ok = true;
        } catch (e) {
          if (!this.#disposed && openSeq === this.#openSeq) {
            this.errorMessage = e instanceof Error ? e.message : String(e);
          }
        } finally {
          this.saving = false;
        }
      });
    } finally {
      this.resolving = false;
    }
    return ok;
  }

  async combineRecovery(recoveryName: string): Promise<boolean> {
    if (!this.relPath || this.resolving) return false;
    this.#cancelTimer();
    this.resolving = true;
    let ok = false;
    const openSeq = this.#openSeq;
    try {
      await this.#enqueue(async () => {
        if (!this.relPath || this.#disposed || openSeq !== this.#openSeq) return;
        this.saving = true;
        try {
          const local = this.dirty && this.doc ? this.doc : null;
          const res = await ipc.storyboardSketchCombineRecovery(this.relPath, recoveryName, local);
          if (this.#disposed || openSeq !== this.#openSeq) return;
          this.doc = cloneSketchDoc(res.sketch);
          this.#expectedHash = res.rev_hash;
          this.refCount = res.ref_count;
          this.conflictCopies = res.conflict_copies;
          this.recoveryCopies = res.recovery_copies;
          this.missingRelPath = null;
          this.status = 'ready';
          this.liveConflict = false;
          this.liveConflictDiskHash = null;
          this.dirty = false;
          this.errorMessage = null;
          this.#recoveredHash = null;
          this.#discardUntil = 0;
          this.#history.clear();
          this.#syncHistoryFlags();
          this.renderRev++;
          storyboardStore.updateSketchPreview(this.relPath, res.rev_hash, res.sketch);
          ok = true;
        } catch (e) {
          if (!this.#disposed && openSeq === this.#openSeq) {
            this.errorMessage = e instanceof Error ? e.message : String(e);
          }
        } finally {
          this.saving = false;
        }
      });
    } finally {
      this.resolving = false;
    }
    return ok;
  }
}
