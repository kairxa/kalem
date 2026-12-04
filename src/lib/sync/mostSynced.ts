import type { SyncMostSynced } from '../ipc/types/SyncMostSynced';
import type { SyncMostSyncedRow } from '../ipc/types/SyncMostSyncedRow';
import type { SyncSnapshot } from '../ipc/types/SyncSnapshot';
import { later } from '../timers';
import type { SyncMessageKey } from './i18n';
import { syncStatus } from './status.svelte';

export const MOST_SYNCED_LIMIT = 3;
export const UTC_DAY_MS = 86_400_000;
const ROLLOVER_GRACE_MS = 50;

export type MostSyncedPeriod = 'today' | 'week';

export interface MostSyncedSelection {
  period: MostSyncedPeriod;
  rows: SyncMostSyncedRow[];
}

function topRows(rows: readonly SyncMostSyncedRow[]): SyncMostSyncedRow[] {
  return rows
    .filter((row) => row.count > 0 && row.file.trim().length > 0)
    .slice()
    .sort((a, b) => b.count - a.count || a.book.localeCompare(b.book) || a.file.localeCompare(b.file))
    .slice(0, MOST_SYNCED_LIMIT);
}

export function selectMostSynced(data: SyncMostSynced | null | undefined): MostSyncedSelection | null {
  if (!data) return null;
  const today = topRows(data.today);
  if (today.length > 0) return { period: 'today', rows: today };
  const week = topRows(data.week);
  if (week.length > 0) return { period: 'week', rows: week };
  return null;
}

export function mostSyncedCountKey(period: MostSyncedPeriod, count: number): SyncMessageKey {
  if (period === 'today') return count === 1 ? 'sync.mostSynced.todayOne' : 'sync.mostSynced.todayMany';
  return count === 1 ? 'sync.mostSynced.weekOne' : 'sync.mostSynced.weekMany';
}

export function msUntilNextUtcDay(nowMs: number): number {
  const rem = ((nowMs % UTC_DAY_MS) + UTC_DAY_MS) % UTC_DAY_MS;
  return UTC_DAY_MS - rem;
}

export interface MostSyncedWatchDeps {
  now?: () => number;
  observe?: (cb: (snapshot: SyncSnapshot) => void) => () => void;
  currentSnapshot?: () => SyncSnapshot | null;
}

export function watchMostSyncedRefresh(onRefresh: () => void, deps: MostSyncedWatchDeps = {}): () => void {
  const now = deps.now ?? (() => Date.now());
  const observe = deps.observe ?? ((cb: (s: SyncSnapshot) => void) => syncStatus.observe(cb));
  const initial = (deps.currentSnapshot ?? (() => syncStatus.snapshot))();

  let disposed = false;
  let cancelTimer: (() => void) | null = null;
  const armRollover = () => {
    cancelTimer?.();
    cancelTimer = later('sync.mostSyncedRollover', msUntilNextUtcDay(now()) + ROLLOVER_GRACE_MS, () => {
      if (disposed) return;
      onRefresh();
      armRollover();
    });
  };
  armRollover();

  const onVisibility = () => {
    if (!disposed && typeof document !== 'undefined' && document.visibilityState === 'visible') {
      onRefresh();
    }
  };
  const onFocus = () => {
    if (!disposed) onRefresh();
  };
  if (typeof document !== 'undefined') document.addEventListener('visibilitychange', onVisibility);
  if (typeof window !== 'undefined') window.addEventListener('focus', onFocus);

  let prevStage = initial?.book?.stage ?? null;
  let prevSettled = initial?.book?.last_settled ?? null;
  let prevBytes = initial?.book?.book_bytes ?? null;
  const offSync = observe((snap) => {
    if (disposed) return;
    const stage = snap.book?.stage ?? null;
    const settled = snap.book?.last_settled ?? null;
    const bytes = snap.book?.book_bytes ?? null;
    const settledNow =
      (prevStage !== null && prevStage !== 'idle' && stage === 'idle') ||
      (settled !== null && settled !== prevSettled) ||
      (prevBytes !== null && bytes !== null && bytes !== prevBytes);
    prevStage = stage;
    prevSettled = settled;
    prevBytes = bytes;
    if (settledNow) onRefresh();
  });

  return () => {
    disposed = true;
    cancelTimer?.();
    cancelTimer = null;
    if (typeof document !== 'undefined') document.removeEventListener('visibilitychange', onVisibility);
    if (typeof window !== 'undefined') window.removeEventListener('focus', onFocus);
    offSync();
  };
}
