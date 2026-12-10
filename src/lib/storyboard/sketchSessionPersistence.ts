import {
  ipc,
  onAssetsChanged,
  onConflictArrival,
  type CombineMode,
  type SketchConflictCopy,
  type SketchDoc,
  type SketchKind,
  type SketchReadResult,
  type SketchRecoveryCopy,
} from '../ipc';
import type { ComicFormat } from '../ipc/types/ComicFormat';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import { registerSketchFlush, type SketchFlushOptions } from '../stores/sketchFlush';
import { parseStoryboard, type PageBlock } from './ast';
import { buildSetRoughSpec } from './mutations';
import {
  canonicalSketchHash,
  cloneSketchDoc,
  normalizeTombstones,
  sketchStemFromRelPath,
} from './sketch';
import { storyboardStore, toRelativeRoughLink } from './store.svelte';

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

export interface PendingCreated {
  relPath: string;
  revHash: string;
  id: string;
  link: string;
}

export interface UnmountTrackers {
  pendingCreated: PendingCreated | null;
  lastSavedGen: number;
  lastSavedRelPath: string | null;
  lastSavedHash: string | null;
  lastLinkedRelPath: string | null;
  lastLinkedId: string | null;
}

export interface UnmountSnapshot {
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

export interface LifecycleHandles {
  unlistenFlush: (() => void) | null;
  unlistenAssets: (() => void) | null;
  unlistenConflicts: (() => void) | null;
  bindingAssets: boolean;
  bindingConflicts: boolean;
}

export function createEmptyTrackers(): UnmountTrackers {
  return {
    pendingCreated: null,
    lastSavedGen: 0,
    lastSavedRelPath: null,
    lastSavedHash: null,
    lastLinkedRelPath: null,
    lastLinkedId: null,
  };
}

export function createEmptyHandles(): LifecycleHandles {
  return {
    unlistenFlush: null,
    unlistenAssets: null,
    unlistenConflicts: null,
    bindingAssets: false,
    bindingConflicts: false,
  };
}

export function bindSketchLifecycle(
  handles: LifecycleHandles,
  isDisposed: () => boolean,
  onFlush: (opts?: SketchFlushOptions) => Promise<boolean>,
  onExternal: () => void,
): void {
  if (!handles.unlistenFlush) {
    handles.unlistenFlush = registerSketchFlush(onFlush);
  }
  if (!handles.unlistenAssets && !handles.bindingAssets) {
    handles.bindingAssets = true;
    void onAssetsChanged(onExternal)
      .then((off) => {
        handles.bindingAssets = false;
        if (isDisposed() || handles.unlistenAssets) off();
        else handles.unlistenAssets = off;
      })
      .catch(() => {
        handles.bindingAssets = false;
      });
  }
  if (!handles.unlistenConflicts && !handles.bindingConflicts) {
    handles.bindingConflicts = true;
    void onConflictArrival(onExternal)
      .then((off) => {
        handles.bindingConflicts = false;
        if (isDisposed() || handles.unlistenConflicts) off();
        else handles.unlistenConflicts = off;
      })
      .catch(() => {
        handles.bindingConflicts = false;
      });
  }
}

export function disposeSketchLifecycle(handles: LifecycleHandles): void {
  handles.unlistenFlush?.();
  handles.unlistenFlush = null;
  handles.unlistenAssets?.();
  handles.unlistenAssets = null;
  handles.bindingAssets = false;
  handles.unlistenConflicts?.();
  handles.unlistenConflicts = null;
  handles.bindingConflicts = false;
}

export function fingerprintBlock(blk: PageBlock): string {
  const label = blk.label ?? '';
  const firstLine = blk.panels[0]?.lines[0]?.text ?? '';
  return `${blk.kind}|${label}|${blk.panels.length}|${firstLine.slice(0, 48)}`;
}

export function matchesBlockFingerprint(
  docId: string,
  blockIndex: number,
  expectedFingerprint: string | null,
): boolean {
  if (expectedFingerprint === null) return true;
  const body = editorSession.stateOf(docId)?.sliceDoc();
  if (body === undefined) return true;
  const blk = parseStoryboard(body).blocks[blockIndex];
  if (!blk || blk.kind === 'blank') return false;
  return fingerprintBlock(blk) === expectedFingerprint;
}

let activeClosingFlush: Promise<unknown> | null = null;

export function awaitActiveClosingFlush(): Promise<unknown> | null {
  return activeClosingFlush;
}

export function trackClosingFlush<T>(promise: Promise<T>): Promise<T> {
  const tracked = (activeClosingFlush ? activeClosingFlush.catch(() => {}) : Promise.resolve()).then(
    () => promise,
  );
  activeClosingFlush = tracked;
  void tracked.finally(() => {
    if (activeClosingFlush === tracked) activeClosingFlush = null;
  });
  return tracked;
}

export async function ensurePendingCreated(
  trackers: UnmountTrackers,
  docPath: string,
  snapshot: SketchDoc,
  cloneFrom: string | null,
): Promise<PendingCreated> {
  if (trackers.pendingCreated) return trackers.pendingCreated;
  const created = await ipc.storyboardSketchCreate(
    snapshot.kind as SketchKind,
    snapshot.aspect,
    cloneFrom ? null : snapshot.underlay,
    null,
    cloneFrom,
  );
  trackers.pendingCreated = {
    relPath: created.rel_path,
    revHash: created.rev_hash,
    id: created.sketch.id,
    link: toRelativeRoughLink(docPath, created.rel_path),
  };
  return trackers.pendingCreated;
}

async function writeRecoveryFallback(
  relPath: string | null,
  trackers: UnmountTrackers,
  toSave: SketchDoc,
): Promise<void> {
  const targetRel = relPath ?? trackers.pendingCreated?.relPath ?? null;
  if (!targetRel) return;
  const targetStem =
    sketchStemFromRelPath(targetRel) ?? trackers.lastLinkedId ?? trackers.pendingCreated?.id ?? null;
  const recDoc = targetStem && toSave.id !== targetStem ? { ...toSave, id: targetStem } : toSave;
  await ipc.storyboardSketchKeepRecovery(targetRel, recDoc).catch(() => {});
}

async function linkForUnmount(
  snap: UnmountSnapshot,
  trackers: UnmountTrackers,
  toSave: SketchDoc,
  relPath: string | null,
): Promise<{ relPath: string; expectedHash: string } | null> {
  const isBlank = !relPath;
  const allowed =
    storyboardStore.checkAttachAllowed(snap.docId, snap.blockIndex) &&
    (!isBlank ||
      snap.expectedRoughRaw !== null ||
      matchesBlockFingerprint(snap.docId, snap.blockIndex, snap.blockFingerprint));
  if (!allowed) {
    await writeRecoveryFallback(null, trackers, toSave);
    return null;
  }
  const pending = await ensurePendingCreated(trackers, snap.docPath, toSave, isBlank ? null : relPath);
  const linked = await editorSession.edit(
    snap.docId,
    (state) =>
      buildSetRoughSpec(state, snap.blockIndex, pending.link, {
        expectedRough: snap.expectedRoughRaw,
        underlayPath: snap.underlayRaw,
        addToHistory: false,
      }),
    () => project.session === snap.sessionId,
  );
  if (!linked) {
    await writeRecoveryFallback(pending.relPath, trackers, toSave);
    return null;
  }
  toSave.id = pending.id;
  trackers.pendingCreated = null;
  return { relPath: pending.relPath, expectedHash: pending.revHash };
}

async function saveForUnmount(
  snap: UnmountSnapshot,
  trackers: UnmountTrackers,
  alreadyLinked: boolean,
  relPath: string | null,
  expectedHash: string | null,
): Promise<{ linked: boolean }> {
  const toSave = cloneSketchDoc(snap.doc!);
  toSave.tombstones = normalizeTombstones(toSave.tombstones);
  let targetRel = relPath;
  let targetHash = expectedHash;
  let linkedNow = false;
  try {
    if (!alreadyLinked && (!targetRel || snap.refCount > 1)) {
      const linked = await linkForUnmount(snap, trackers, toSave, targetRel);
      if (!linked) return { linked: false };
      targetRel = linked.relPath;
      targetHash = linked.expectedHash;
      linkedNow = true;
    }
    if (targetRel && targetHash) {
      const stem = sketchStemFromRelPath(targetRel) ?? trackers.lastLinkedId;
      if (stem) toSave.id = stem;
      const res = await ipc.storyboardSketchSave(targetRel, toSave, targetHash);
      trackers.lastSavedGen = snap.genAtDispose;
      trackers.lastSavedRelPath = targetRel;
      trackers.lastSavedHash = res.rev_hash;
      storyboardStore.updateSketchPreview(targetRel, res.rev_hash, toSave);
    }
  } catch {
    await writeRecoveryFallback(targetRel, trackers, toSave);
  }
  return { linked: linkedNow };
}

export async function runUnmountFlush(
  snap: UnmountSnapshot,
  trackers: UnmountTrackers,
): Promise<void> {
  if (snap.prevInflight) await snap.prevInflight.catch(() => {});
  if (project.session !== snap.sessionId) return;

  let needsDocFlush = snap.needsDocFlush || trackers.lastLinkedRelPath !== null;
  const alreadyLinked = Boolean(
    trackers.lastLinkedRelPath !== null ||
      (trackers.lastSavedRelPath !== null && trackers.lastSavedRelPath !== snap.relPath),
  );
  const relPath = trackers.lastLinkedRelPath ?? trackers.lastSavedRelPath ?? snap.relPath;
  const expectedHash = trackers.lastSavedHash ?? snap.expectedHash;

  if (snap.doc && trackers.lastSavedGen < snap.genAtDispose) {
    const res = await saveForUnmount(snap, trackers, alreadyLinked, relPath, expectedHash);
    if (res.linked) needsDocFlush = true;
  }

  if (needsDocFlush && snap.docId && project.session === snap.sessionId) {
    await editorSession.flush(snap.docId, { force: true }).catch(() => false);
  }
}

export async function backupSketchRecovery(
  doc: SketchDoc | null,
  relPath: string | null,
  trackers: UnmountTrackers,
  recoveredHash: string | null,
): Promise<
  | { status: 'already' | 'failed' }
  | { status: 'saved'; hash: string; entry: SketchRecoveryCopy }
> {
  const pending = trackers.pendingCreated;
  const targetRel = relPath ?? pending?.relPath ?? null;
  if (!doc || !targetRel) return { status: 'failed' };
  const recDoc = !doc.id && pending ? { ...doc, id: pending.id } : doc;
  const currentHash = canonicalSketchHash(recDoc);
  if (currentHash === recoveredHash) return { status: 'already' };
  try {
    const savedTo = await ipc.storyboardSketchKeepRecovery(targetRel, recDoc);
    return {
      status: 'saved',
      hash: currentHash,
      entry: { path: savedTo, name: savedTo.split('/').pop() ?? savedTo },
    };
  } catch {
    return { status: 'failed' };
  }
}

export async function readLiveConflictDiskMeta(
  relPath: string,
): Promise<{
  revHash: string;
  conflictCopies: SketchConflictCopy[];
  recoveryCopies: SketchRecoveryCopy[];
} | null> {
  try {
    const disk = await ipc.storyboardSketchRead(relPath);
    if (disk.status !== 'loaded') return null;
    return {
      revHash: disk.rev_hash,
      conflictCopies: disk.conflict_copies,
      recoveryCopies: disk.recovery_copies,
    };
  } catch {
    return null;
  }
}

export async function resolveLiveSketchIpc(
  relPath: string,
  doc: SketchDoc,
  cachedDiskHash: string | null,
  mode: CombineMode,
  isActive: () => boolean,
): Promise<SketchReadResult | null> {
  let diskHash = cachedDiskHash;
  if (!diskHash) {
    const read = await ipc.storyboardSketchRead(relPath);
    if (!isActive() || read.status !== 'loaded') return null;
    diskHash = read.rev_hash;
  }
  return ipc.storyboardSketchResolveLive(relPath, doc, diskHash, mode);
}
