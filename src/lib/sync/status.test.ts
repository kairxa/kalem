import { afterEach, describe, expect, it, vi } from 'vitest';

import { sync } from '../ipc/sync';
import type { SyncSnapshot } from '../ipc/types/SyncSnapshot';
import stateFixtures from '../../dev/sync-state-fixtures.json';
import { SYNCING_DELAY_MS } from './derive';
import { RETRY_BUSY_MS, syncStatus, type StatusDeps } from './status.svelte';

const states = stateFixtures as Record<string, SyncSnapshot>;
const clone = <T>(v: T): T => structuredClone(v);

afterEach(() => {
  syncStatus.reset();
  vi.restoreAllMocks();
});

function deps(read: () => Promise<SyncSnapshot>): StatusDeps & { emit: (s: SyncSnapshot) => void; order: string[] } {
  const order: string[] = [];
  let cb: ((s: SyncSnapshot) => void) | null = null;
  return {
    order,
    emit: (s) => cb?.(clone(s)),
    read: async () => {
      order.push('read');
      return read();
    },
    listen: async (c) => {
      order.push('listen');
      cb = c;
      return () => {};
    },
  };
}

describe('syncStatus', () => {
  it('subscribes before it reads, then holds the read', async () => {
    const d = deps(async () => clone(states['synced']));
    await syncStatus.start(d);
    expect(d.order).toEqual(['listen', 'read']);
    expect(syncStatus.snapshot?.book?.stage).toBe('idle');
    expect(syncStatus.roundActiveSince).toBeNull();
  });

  it('an event that lands during the read wins; the stale read is dropped', async () => {
    let release!: (s: SyncSnapshot) => void;
    const d = deps(() => new Promise<SyncSnapshot>((resolve) => (release = resolve)));
    const started = syncStatus.start(d);
    await vi.waitFor(() => expect(d.order).toEqual(['listen', 'read']));
    d.emit(clone(states['stop-402']));
    release(clone(states['synced']));
    await started;
    expect(syncStatus.snapshot?.stop).toBe('read_only');
  });

  it('preserves account scope while the worker is off and ignores a late exit from the old session', async () => {
    const running = clone(states['synced']);
    const d = deps(async () => running);
    await syncStatus.start(d);
    const epoch = syncStatus.accountEpoch;
    const stopped = { ...clone(states['window-off']), worker_session: running.worker_session };
    d.emit(stopped);
    expect(syncStatus.snapshot?.run.kind).toBe('off');
    expect(syncStatus.accountEpoch).toBe(epoch);

    const restarted = { ...running, worker_session: running.worker_session + 1 };
    d.emit(restarted);
    d.emit(stopped);
    expect(syncStatus.snapshot).toEqual(restarted);
    expect(syncStatus.accountEpoch).toBe(epoch);

    d.emit({ ...restarted, account: null });
    expect(syncStatus.accountEpoch).toBe(epoch + 1);
  });

  it('a failed read or listen leaves the store empty, never loud', async () => {
    await syncStatus.start(deps(async () => Promise.reject(new Error('down'))));
    expect(syncStatus.snapshot).toBeNull();
    syncStatus.reset();
    const d = deps(async () => clone(states['synced']));
    d.listen = async () => Promise.reject(new Error('down'));
    await syncStatus.start(d);
    expect(syncStatus.snapshot).toBeNull();
  });

  it('watches the round\'s active edge for the Syncing delay', async () => {
    const d = deps(async () => clone(states['synced']));
    await syncStatus.start(d);
    expect(syncStatus.roundActiveSince).toBeNull();
    d.emit(clone(states['syncing']));
    const since = syncStatus.roundActiveSince;
    expect(typeof since).toBe('number');
    d.emit(clone(states['syncing']));
    expect(syncStatus.roundActiveSince).toBe(since);
    d.emit(clone(states['synced']));
    expect(syncStatus.roundActiveSince).toBeNull();
  });

  it('Retry is busy until the next snapshot; a failed Retry clears and rethrows', async () => {
    const send = vi.spyOn(sync, 'syncRetry').mockResolvedValue(undefined);
    const d = deps(async () => clone(states['synced']));
    await syncStatus.start(d);
    await syncStatus.retry();
    expect(send).toHaveBeenCalledTimes(1);
    expect(syncStatus.retryBusy).toBe(true);
    d.emit(clone(states['synced']));
    expect(syncStatus.retryBusy).toBe(false);
    send.mockRejectedValueOnce(new Error('down'));
    await expect(syncStatus.retry()).rejects.toThrow('down');
    expect(syncStatus.retryBusy).toBe(false);
  });

  it('Retry clears itself after a few seconds when no snapshot comes (the worker emits only on change)', async () => {
    vi.useFakeTimers();
    try {
      const send = vi.spyOn(sync, 'syncRetry').mockResolvedValue(undefined);
      const d = deps(async () => clone(states['synced']));
      await syncStatus.start(d);
      await syncStatus.retry();
      expect(syncStatus.retryBusy).toBe(true);
      await vi.advanceTimersByTimeAsync(RETRY_BUSY_MS - 1);
      expect(syncStatus.retryBusy).toBe(true);
      await vi.advanceTimersByTimeAsync(1);
      expect(syncStatus.retryBusy).toBe(false);
      expect(send).toHaveBeenCalledTimes(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it('a round matures past the delay without a new snapshot (the shared Syncing clock)', async () => {
    vi.useFakeTimers();
    try {
      const d = deps(async () => clone(states['synced']));
      await syncStatus.start(d);
      d.emit(clone(states['syncing']));
      const since = syncStatus.roundActiveSince;
      expect(since).not.toBeNull();
      expect(Date.now() - since!).toBeLessThan(SYNCING_DELAY_MS);
      await vi.advanceTimersByTimeAsync(SYNCING_DELAY_MS - 1);
      expect(syncStatus.roundActiveSince).toBe(since);
      await vi.advanceTimersByTimeAsync(1);
      expect(syncStatus.roundActiveSince).toBe(0);
      d.emit(clone(states['synced']));
      expect(syncStatus.roundActiveSince).toBeNull();
      d.emit(clone(states['syncing']));
      expect(syncStatus.roundActiveSince).not.toBe(0);
      await vi.advanceTimersByTimeAsync(SYNCING_DELAY_MS);
      expect(syncStatus.roundActiveSince).toBe(0);
    } finally {
      vi.useRealTimers();
    }
  });
});
