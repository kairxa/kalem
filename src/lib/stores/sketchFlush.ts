export interface SketchFlushOptions {
  closing?: boolean;
  allowDiscard?: boolean;
  onCloseRefused?: (message: string) => void;
}

type SketchFlushFn = (opts?: SketchFlushOptions) => Promise<boolean>;

let activeFlush: SketchFlushFn | null = null;
let syncPendingProbe: (() => boolean) | null = null;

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
