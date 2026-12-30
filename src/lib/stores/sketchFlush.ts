export interface SketchFlushOptions {
  closing?: boolean;
  allowDiscard?: boolean;
  onCloseRefused?: (message: string) => void;
}

type SketchFlushFn = (opts?: SketchFlushOptions) => Promise<boolean>;
type StoryboardDraftFlushFn = () => Promise<unknown>;

let activeFlush: SketchFlushFn | null = null;
let boardsFlush: (() => Promise<boolean>) | null = null;
let styleFlush: (() => Promise<boolean>) | null = null;
let syncPendingProbe: (() => boolean) | null = null;
let batchSettler: (() => Promise<void>) | null = null;
let batchActiveProbe: (() => boolean) | null = null;
let teardownLocks = 0;
const destructiveBlocked = new Map<string, number>();
const draftFlushers = new Set<StoryboardDraftFlushFn>();
const pendingInlineSaves = new Set<Promise<boolean>>();
const failedInlineSaves = new Set<string>();
const backupFailedInlineSaves = new Set<string>();

export interface DocDirtyState {
  dirty: boolean;
  orphan: boolean;
  failures: number;
  error: unknown;
}

export function blockDestructiveIds(ids: readonly string[]): () => void {
  for (const id of ids) destructiveBlocked.set(id, (destructiveBlocked.get(id) ?? 0) + 1);
  let released = false;
  return () => {
    if (released) return;
    released = true;
    for (const id of ids) {
      const next = (destructiveBlocked.get(id) ?? 1) - 1;
      if (next <= 0) destructiveBlocked.delete(id);
      else destructiveBlocked.set(id, next);
    }
  };
}

export function isDestructiveBlocked(id: string): boolean {
  return (destructiveBlocked.get(id) ?? 0) > 0;
}

export function registerStyleFlush(fn: () => Promise<boolean>): void {
  styleFlush = fn;
}

export async function flushStyle(): Promise<boolean> {
  if (!styleFlush) return true;
  try {
    return await styleFlush();
  } catch {
    return false;
  }
}

export function registerBatchSettler(fn: () => Promise<void>, isActive?: () => boolean): void {
  batchSettler = fn;
  batchActiveProbe = isActive ?? null;
}

export function hasActiveBatch(): boolean {
  return batchActiveProbe ? batchActiveProbe() : false;
}

export function acquireBatchTeardownLock(): () => void {
  teardownLocks += 1;
  let released = false;
  return () => {
    if (released) return;
    released = true;
    teardownLocks = Math.max(0, teardownLocks - 1);
  };
}

export async function settleBatch(): Promise<void> {
  if (batchSettler) await batchSettler();
}

export async function lockBatchForTeardown(): Promise<() => void> {
  const release = acquireBatchTeardownLock();
  try {
    await settleBatch();
  } catch (e) {
    release();
    throw e;
  }
  return release;
}

export function isBatchLockedForTeardown(): boolean {
  return teardownLocks > 0;
}

export function hasDirtyOrFailedWrite(
  docs: Record<string, DocDirtyState | undefined>,
  ids: readonly string[],
): boolean {
  for (const id of ids) {
    const entry = docs[id];
    if (!entry) continue;
    if (entry.dirty || entry.orphan || entry.failures > 0 || entry.error !== null) return true;
  }
  return false;
}

export function dispatchInlineCommit(): Promise<boolean> {
  const el = document.activeElement;
  if (!(el instanceof HTMLElement) || el === document.body) return Promise.resolve(true);
  let settled = false;
  let resolveDone!: (ok: boolean) => void;
  const pending = new Promise<boolean>((r) => {
    resolveDone = (ok: boolean) => {
      if (settled) return;
      settled = true;
      r(ok);
    };
  });
  const ev = new CustomEvent('kalem-commit', {
    bubbles: true,
    cancelable: true,
    detail: {
      done: (p: Promise<boolean> | boolean) => {
        void Promise.resolve(p).then(
          (ok) => resolveDone(ok),
          () => resolveDone(false),
        );
      },
    },
  });
  el.dispatchEvent(ev);
  if (ev.defaultPrevented) return pending;
  el.blur();
  return Promise.resolve(true);
}

export function registerStoryboardDraftFlush(fn: StoryboardDraftFlushFn): () => void {
  draftFlushers.add(fn);
  return () => {
    draftFlushers.delete(fn);
  };
}

export function hasStoryboardDraftFlush(): boolean {
  return draftFlushers.size > 0;
}

export async function flushStoryboardDrafts(): Promise<boolean> {
  if (!draftFlushers.size) return true;
  const settled = await Promise.allSettled([...draftFlushers].map((fn) => fn()));
  return settled.every((r) => r.status === 'fulfilled' && r.value !== false);
}

export function trackInlineSave(promise: Promise<boolean>, key = 'default'): Promise<boolean> {
  const tracked = promise.then(
    (ok) => {
      if (ok) {
        failedInlineSaves.delete(key);
        backupFailedInlineSaves.delete(key);
      } else {
        failedInlineSaves.add(key);
        backupFailedInlineSaves.add(key);
      }
      return ok;
    },
    () => {
      failedInlineSaves.add(key);
      backupFailedInlineSaves.add(key);
      return false;
    },
  );
  pendingInlineSaves.add(tracked);
  void tracked.finally(() => {
    pendingInlineSaves.delete(tracked);
  });
  return tracked;
}

export async function settleInlineSaves(opts?: { consume?: boolean }): Promise<boolean> {
  while (pendingInlineSaves.size) {
    await Promise.all([...pendingInlineSaves]);
  }
  if (opts?.consume === false) {
    return backupFailedInlineSaves.size === 0;
  }
  const ok = failedInlineSaves.size === 0;
  failedInlineSaves.clear();
  return ok;
}

export function resetInlineSaveState(): void {
  pendingInlineSaves.clear();
  failedInlineSaves.clear();
  backupFailedInlineSaves.clear();
}

export function registerBoardsFlush(fn: () => Promise<boolean>): void {
  boardsFlush = fn;
}

export async function flushBoards(): Promise<boolean> {
  if (!boardsFlush) return true;
  try {
    return await boardsFlush();
  } catch {
    return false;
  }
}

export function registerSketchFlush(fn: SketchFlushFn): () => void {
  activeFlush = fn;
  return () => {
    if (activeFlush === fn) activeFlush = null;
  };
}

export function hasSketchFlush(): boolean {
  return activeFlush !== null;
}

export async function flushSketch(opts?: SketchFlushOptions): Promise<boolean> {
  if (!activeFlush) return true;
  try {
    return await activeFlush(opts);
  } catch {
    return false;
  }
}

export function registerSyncPendingProbe(fn: () => boolean): () => void {
  syncPendingProbe = fn;
  return () => {
    if (syncPendingProbe === fn) syncPendingProbe = null;
  };
}

export function isSyncPending(): boolean {
  try {
    return syncPendingProbe ? syncPendingProbe() : false;
  } catch {
    return false;
  }
}
