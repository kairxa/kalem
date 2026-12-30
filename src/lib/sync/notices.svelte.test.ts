import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import states from '../../dev/sync-state-fixtures.json';
import { sync } from '../ipc/sync';
import type { SyncNotices } from '../ipc/types/SyncNotices';
import type { SyncSnapshot } from '../ipc/types/SyncSnapshot';
import { serviceNotices } from './notices.svelte';
import { start, stop } from './runtime.svelte';
import { syncStatus } from './status.svelte';

const fixture = (name: keyof typeof states) => structuredClone(states[name]) as SyncSnapshot;

function noticesReply(rev: string): SyncNotices {
  return { rev, notices: [] };
}

describe('live notices_rev refresh', () => {
  let emit: (snapshot: SyncSnapshot) => void;
  let noticesSpy: ReturnType<typeof vi.spyOn>;

  beforeEach(async () => {
    noticesSpy = vi.spyOn(sync, 'syncNotices').mockResolvedValue(noticesReply('2027-01-05.1'));
    await syncStatus.start({
      listen: async (receive) => {
        emit = receive;
        return () => {};
      },
      read: async () => fixture('synced'),
    });
    vi.spyOn(syncStatus, 'start').mockResolvedValue();
    start({ pill: null, banner: null, onlineHistoryBound: false });
    flushSync();
    await vi.waitFor(() => expect(serviceNotices.rev).toBe('2027-01-05.1'));
  });

  afterEach(() => {
    stop();
    syncStatus.reset();
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  function push(snapshot: SyncSnapshot) {
    emit(snapshot);
    flushSync();
  }

  it('skips reload on matching live rev and reloads once when live rev advances', async () => {
    expect(noticesSpy).toHaveBeenCalledTimes(1);

    push({ ...fixture('synced'), notices_rev: '2027-01-05.1' });
    await Promise.resolve();
    expect(noticesSpy).toHaveBeenCalledTimes(1);

    noticesSpy.mockResolvedValueOnce(noticesReply('2027-01-06.1'));
    push({ ...fixture('synced'), notices_rev: '2027-01-06.1' });
    await vi.waitFor(() => expect(serviceNotices.rev).toBe('2027-01-06.1'));
    expect(noticesSpy).toHaveBeenCalledTimes(2);
  });

  it('does not spin on an hourly-cached reply and retries once after the cooldown', async () => {
    vi.useFakeTimers();
    expect(noticesSpy).toHaveBeenCalledTimes(1);

    noticesSpy.mockResolvedValueOnce(noticesReply('2027-01-05.1'));
    push({ ...fixture('synced'), notices_rev: '2027-01-06.1' });
    await vi.waitFor(() => expect(noticesSpy).toHaveBeenCalledTimes(2));
    flushSync();
    await Promise.resolve();
    expect(noticesSpy).toHaveBeenCalledTimes(2);
    expect(serviceNotices.rev).toBe('2027-01-05.1');

    noticesSpy.mockResolvedValueOnce(noticesReply('2027-01-06.1'));
    await vi.advanceTimersByTimeAsync(3_600_000);
    await vi.waitFor(() => expect(serviceNotices.rev).toBe('2027-01-06.1'));
    expect(noticesSpy).toHaveBeenCalledTimes(3);

    noticesSpy.mockResolvedValueOnce(noticesReply('2027-01-07.1'));
    push({ ...fixture('synced'), notices_rev: '2027-01-07.1' });
    await vi.waitFor(() => expect(serviceNotices.rev).toBe('2027-01-07.1'));
    expect(noticesSpy).toHaveBeenCalledTimes(4);
  });

  it('resets notices state on sign-out and on in-place account switch', async () => {
    push(fixture('keys-signed_out'));
    expect(serviceNotices.rev).toBeNull();

    noticesSpy.mockResolvedValueOnce(noticesReply('2027-01-08.1'));
    push({ ...fixture('synced'), notices_rev: '2027-01-08.1' });
    await vi.waitFor(() => expect(serviceNotices.rev).toBe('2027-01-08.1'));
    expect(noticesSpy).toHaveBeenCalledTimes(2);

    noticesSpy.mockResolvedValueOnce(noticesReply('2027-01-08.2'));
    syncStatus.accountEpoch++;
    flushSync();
    expect(serviceNotices.rev).toBeNull();
    await vi.waitFor(() => expect(serviceNotices.rev).toBe('2027-01-08.2'));
    expect(noticesSpy).toHaveBeenCalledTimes(3);
  });

  it('does not immediately retry a failed startup load for an already-present live rev', async () => {
    stop();
    syncStatus.reset();
    vi.restoreAllMocks();
    noticesSpy = vi.spyOn(sync, 'syncNotices').mockRejectedValueOnce(new Error('offline'));
    await syncStatus.start({
      listen: async (receive) => {
        emit = receive;
        return () => {};
      },
      read: async () => ({ ...fixture('synced'), notices_rev: '2027-01-09.1' }),
    });
    vi.spyOn(syncStatus, 'start').mockResolvedValue();
    start({ pill: null, banner: null, onlineHistoryBound: false });
    flushSync();
    await vi.waitFor(() => expect(noticesSpy).toHaveBeenCalledTimes(1));
    await vi.waitFor(() => expect(serviceNotices.loading).toBe(false));
    flushSync();
    await Promise.resolve();
    expect(noticesSpy).toHaveBeenCalledTimes(1);
    expect(serviceNotices.rev).toBeNull();
  });
});
