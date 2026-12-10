import { t } from '../i18n';
import { ipc, type SketchDoc, type SketchReadResult } from '../ipc';
import type { ComicFormat } from '../ipc/types/ComicFormat';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import type { SketchFlushOptions } from '../stores/sketchFlush';
import { ui } from '../stores/ui.svelte';
import { buildSetRoughSpec } from './mutations';
import { panelDrafts } from './panelDrafts.svelte';
import { aspectForFormat, cloneSketchDoc, createEmptySketchDoc } from './sketch';
import {
  ensurePendingCreated,
  matchesBlockFingerprint,
  type OpenSketchArgs,
  type UnmountSnapshot,
  type UnmountTrackers,
} from './sketchSessionPersistence';
import { storyboardStore, toRelativeRoughLink } from './store.svelte';

export interface SessionMeta {
  docId: string;
  docPath: string;
  blockIndex: number;
  format: ComicFormat;
  kind: 'page' | 'spread';
  sessionId: number;
  expectedRoughRaw: string | null;
  underlayRaw: string | null;
  blockFingerprint: string | null;
}

export function createEmptyMeta(): SessionMeta {
  return {
    docId: '',
    docPath: '',
    blockIndex: 0,
    format: 'manga',
    kind: 'page',
    sessionId: 0,
    expectedRoughRaw: null,
    underlayRaw: null,
    blockFingerprint: null,
  };
}

export function metaFromArgs(args: OpenSketchArgs): SessionMeta {
  return {
    docId: args.docId,
    docPath: args.docPath,
    blockIndex: args.blockIndex,
    format: args.format,
    kind: args.blockKind,
    sessionId: project.session,
    expectedRoughRaw: args.existingRoughRaw,
    underlayRaw: args.existingUnderlayRaw,
    blockFingerprint: args.blockFingerprint ?? null,
  };
}

export function createBlankSessionDoc(args: OpenSketchArgs): { doc: SketchDoc; underlayRaw: string | null } {
  const underlayLeaf = args.initialUnderlayRel ? args.initialUnderlayRel.split('/').pop() ?? null : null;
  const doc = createEmptySketchDoc(args.blockKind, aspectForFormat(args.format), underlayLeaf);
  const underlayRaw = args.initialUnderlayRel
    ? toRelativeRoughLink(args.docPath, args.initialUnderlayRel)
    : args.replaceRoughWithBlank
      ? null
      : args.existingUnderlayRaw;
  return { doc, underlayRaw };
}

export function buildUnmountSnapshot(
  meta: SessionMeta,
  state: {
    doc: SketchDoc | null;
    editGen: number;
    relPath: string | null;
    expectedHash: string | null;
    refCount: number;
    needsDocFlush: boolean;
    inflight: Promise<void> | null;
  },
): UnmountSnapshot {
  return {
    doc: state.doc ? cloneSketchDoc(state.doc) : null,
    genAtDispose: state.editGen,
    relPath: state.relPath,
    expectedHash: state.expectedHash,
    refCount: state.refCount,
    docId: meta.docId,
    docPath: meta.docPath,
    blockIndex: meta.blockIndex,
    sessionId: meta.sessionId,
    expectedRoughRaw: meta.expectedRoughRaw,
    underlayRaw: meta.underlayRaw,
    blockFingerprint: meta.blockFingerprint,
    needsDocFlush: state.needsDocFlush,
    prevInflight: state.inflight,
  };
}

export function syncLoadedPreview(relPath: string, res: SketchReadResult): void {
  storyboardStore.updateSketchPreview(relPath, res.rev_hash, res.sketch);
}

export async function flushPanelDrafts(docId: string): Promise<void> {
  if (docId) await panelDrafts.flushDoc(docId);
}

export interface SessionLinkContext {
  docId: string;
  docPath: string;
  blockIndex: number;
  sessionId: number;
  expectedRoughRaw: string | null;
  underlayRaw: string | null;
  blockFingerprint: string | null;
  relPath: string | null;
  trackers: UnmountTrackers;
  isStale: () => boolean;
}

export type LinkForPersistResult =
  | { kind: 'ok'; relPath: string; revHash: string; link: string; id: string }
  | { kind: 'error'; message: string }
  | { kind: 'stale' };

export async function linkSketchForPersist(
  ctx: SessionLinkContext,
  snapshot: SketchDoc,
): Promise<LinkForPersistResult> {
  const isBlank = !ctx.relPath;
  if (!storyboardStore.checkAttachAllowed(ctx.docId, ctx.blockIndex)) {
    return { kind: 'error', message: t('storyboard.errBodySaveBlocked') };
  }
  if (
    isBlank &&
    ctx.expectedRoughRaw === null &&
    !matchesBlockFingerprint(ctx.docId, ctx.blockIndex, ctx.blockFingerprint)
  ) {
    return { kind: 'error', message: t('storyboard.sketchRelinkFailed') };
  }
  const pending = await ensurePendingCreated(
    ctx.trackers,
    ctx.docPath,
    snapshot,
    isBlank ? null : ctx.relPath,
  );
  if (ctx.isStale()) return { kind: 'stale' };
  const linked = await editorSession.edit(
    ctx.docId,
    (state) =>
      buildSetRoughSpec(state, ctx.blockIndex, pending.link, {
        expectedRough: ctx.expectedRoughRaw,
        underlayPath: ctx.underlayRaw,
        addToHistory: false,
      }),
    () => project.session === ctx.sessionId,
  );
  if (ctx.isStale()) {
    if (linked) {
      ctx.trackers.lastLinkedRelPath = pending.relPath;
      ctx.trackers.lastLinkedId = pending.id;
      ctx.trackers.lastSavedRelPath = null;
      ctx.trackers.lastSavedHash = pending.revHash;
      ctx.trackers.pendingCreated = null;
    }
    return { kind: 'stale' };
  }
  if (!linked) {
    return { kind: 'error', message: t('storyboard.sketchRelinkFailed') };
  }
  ctx.trackers.pendingCreated = null;
  return {
    kind: 'ok',
    relPath: pending.relPath,
    revHash: pending.revHash,
    link: pending.link,
    id: pending.id,
  };
}

export async function clearUnderlayInMarkdown(
  docId: string,
  docPath: string,
  blockIndex: number,
  sessionId: number,
  relPath: string,
  expectedRoughRaw: string | null,
): Promise<{ edited: boolean; link: string }> {
  const link = toRelativeRoughLink(docPath, relPath);
  const edited = await editorSession.edit(
    docId,
    (state) =>
      buildSetRoughSpec(state, blockIndex, link, {
        expectedRough: expectedRoughRaw,
        underlayPath: null,
        addToHistory: false,
      }),
    () => project.session === sessionId,
  );
  return { edited, link };
}

export async function removeMissingLinkInMarkdown(
  docId: string,
  blockIndex: number,
  sessionId: number,
  expectedRoughRaw: string | null,
  onLinkedCleared: () => void,
): Promise<boolean> {
  const ok = await editorSession.edit(
    docId,
    (state) =>
      buildSetRoughSpec(state, blockIndex, null, {
        expectedRough: expectedRoughRaw,
        addToHistory: false,
      }),
    () => project.session === sessionId,
  );
  if (ok) {
    onLinkedCleared();
    await editorSession.flush(docId, { force: true });
  }
  return ok;
}

export function evaluateDiscardClose(
  opts: SketchFlushOptions,
  discardUntil: number,
  windowMs: number,
): { allow: boolean; nextDiscardUntil: number } {
  if (!opts.closing || !opts.allowDiscard) {
    return { allow: false, nextDiscardUntil: discardUntil };
  }
  if (Date.now() <= discardUntil) {
    return { allow: true, nextDiscardUntil: 0 };
  }
  const msg = t('storyboard.sketchCloseRefused');
  if (opts.onCloseRefused) opts.onCloseRefused(msg);
  else ui.toast(msg, 'error', { key: 'sketch-close-refused' });
  return { allow: false, nextDiscardUntil: Date.now() + windowMs };
}

export async function saveSketchToDisk(
  targetRel: string,
  snapshot: SketchDoc,
  expectedHash: string,
  genAtStart: number,
  trackers: UnmountTrackers,
): Promise<string> {
  const res = await ipc.storyboardSketchSave(targetRel, snapshot, expectedHash);
  trackers.lastSavedGen = genAtStart;
  trackers.lastSavedRelPath = targetRel;
  trackers.lastSavedHash = res.rev_hash;
  storyboardStore.updateSketchPreview(targetRel, res.rev_hash, snapshot);
  return res.rev_hash;
}

export {
  awaitActiveClosingFlush,
  backupSketchRecovery,
  bindSketchLifecycle,
  createEmptyHandles,
  createEmptyTrackers,
  disposeSketchLifecycle,
  fingerprintBlock,
  readLiveConflictDiskMeta,
  resolveLiveSketchIpc,
  runUnmountFlush,
  trackClosingFlush,
  type OpenSketchArgs,
} from './sketchSessionPersistence';

export function isCleanReloadEligible(state: {
  status: string;
  dirty: boolean;
  inflight: Promise<void> | null;
  resolving: boolean;
  relPath: string | null;
  liveConflict: boolean;
}): boolean {
  if (state.status !== 'ready' && state.status !== 'missing') return false;
  return !state.dirty && !state.inflight && !state.resolving && Boolean(state.relPath) && !state.liveConflict;
}

export async function runQueuedTask(
  getInflight: () => Promise<void> | null,
  setInflight: (p: Promise<void> | null) => void,
  task: () => Promise<void>,
): Promise<void> {
  const prev = getInflight() ?? Promise.resolve();
  const next = prev.catch(() => {}).then(task);
  setInflight(next);
  try {
    await next;
  } finally {
    if (getInflight() === next) setInflight(null);
  }
}

export async function flushLinkedMarkdownIfNeeded(docId: string, needed: boolean): Promise<void> {
  if (needed && docId) {
    await editorSession.flush(docId, { force: true }).catch(() => false);
  }
}

export async function awaitPriorSessionWork(
  getClosing: () => Promise<boolean> | null,
  getInflight: () => Promise<void> | null,
  activeGlobal: Promise<unknown> | null,
  isCurrent: () => boolean,
): Promise<boolean> {
  if (activeGlobal) await activeGlobal.catch(() => false);
  if (!isCurrent()) return false;
  const localClosing = getClosing();
  if (localClosing) await localClosing.catch(() => false);
  if (!isCurrent()) return false;
  const inflight = getInflight();
  if (inflight) await inflight.catch(() => {});
  return isCurrent();
}

export function toastRecoveryIfSaved(status: 'already' | 'saved' | 'failed'): void {
  if (status === 'saved') {
    ui.toast(t('storyboard.sketchRecoverySaved'), 'warn', { key: 'sketch-recovery' });
  }
}

export async function drainSaveQueueLoop(hooks: {
  shouldContinue: () => boolean;
  setSaving: (v: boolean) => void;
  persistOnce: () => Promise<void>;
  hasError: () => boolean;
  onError: (err: unknown) => Promise<void>;
}): Promise<boolean> {
  let failed = false;
  while (hooks.shouldContinue()) {
    hooks.setSaving(true);
    try {
      await hooks.persistOnce();
      if (hooks.hasError()) {
        failed = true;
        break;
      }
    } catch (err) {
      failed = true;
      await hooks.onError(err);
      break;
    } finally {
      hooks.setSaving(false);
    }
  }
  return failed;
}

export async function runResolutionBody(hooks: {
  isActive: () => boolean;
  setSaving: (v: boolean) => void;
  run: () => Promise<SketchReadResult | null>;
  onSuccess: (res: SketchReadResult) => void;
  onError: (msg: string) => void;
}): Promise<boolean> {
  if (!hooks.isActive()) return false;
  hooks.setSaving(true);
  try {
    const res = await hooks.run();
    if (!res || !hooks.isActive()) return false;
    hooks.onSuccess(res);
    return true;
  } catch (e) {
    if (hooks.isActive()) hooks.onError(e instanceof Error ? e.message : String(e));
    return false;
  } finally {
    hooks.setSaving(false);
  }
}
