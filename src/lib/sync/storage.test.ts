import { cleanup, render, waitFor } from '@testing-library/svelte';
import { flushSync, tick } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import fixtures from '../../dev/sync-state-fixtures.json';
import { sync } from '../ipc/sync';
import type { SyncSizes } from '../ipc/types/SyncSizes';
import type { SyncSnapshot } from '../ipc/types/SyncSnapshot';
import { project } from '../stores/project.svelte';
import Storage from './components/Storage.svelte';
import { syncStatus } from './status.svelte';
import { onlineHistoryKey, openBookBinding } from './storage';

const synced = () => structuredClone(fixtures.synced) as SyncSnapshot;

afterEach(() => {
  cleanup();
  project.openContext = null;
  syncStatus.reset();
  vi.restoreAllMocks();
});

describe('Storage figures', () => {
  it('rejects late online figures after another book opens and figures without a binding', () => {
    const book = (fixtures as Record<string, SyncSnapshot>).synced.book!;
    expect(openBookBinding(book, book.book_instance)).toBe(book.binding_nonce);
    expect(openBookBinding(book, 'different-open-instance')).toBeNull();
    expect(openBookBinding(book, null)).toBeNull();
    expect(openBookBinding({ ...book, binding_nonce: null }, book.book_instance)).toBeNull();
  });

  it('discards a local-size reply and an online snapshot for the previous book', async () => {
    const open = (instance: string) => {
      project.session++;
      project.openContext = { instance, binding: 'matching_on' };
    };
    const snapshot = (instance: string, bytes: number) => {
      const status = synced();
      Object.assign(status.book!, {
        book_instance: instance, binding_nonce: instance,
        hosted_usage: { bytes, objects: 1, observed_at: 1_800_000_000_000 },
      });
      return status;
    };
    const a = snapshot('book-a', 775_000_000);
    const b = snapshot('book-b', 850_000_000);
    let finishA!: (sizes: SyncSizes) => void;
    const sizesA = new Promise<SyncSizes>((resolve) => { finishA = resolve; });
    const load = vi.spyOn(sync, 'syncSizes').mockReturnValueOnce(sizesA)
      .mockResolvedValueOnce({ book: 200_000, history: 300_000 });

    open('book-a');
    syncStatus.snapshot = a;
    const { container } = render(Storage, { view: null });
    flushSync();
    expect(container.textContent).toContain('775 MB');
    expect(load).toHaveBeenCalledExactlyOnceWith('book-a');

    open('book-b');
    flushSync();
    expect(container.textContent).not.toContain('775 MB');
    expect(load).toHaveBeenCalledTimes(1);

    syncStatus.snapshot = b;
    flushSync();
    await waitFor(() => expect(container.textContent).toContain('200 KB'));
    finishA({ book: 900_000, history: 950_000 });
    await sizesA;
    await tick();
    expect(load).toHaveBeenLastCalledWith('book-b');
    expect(container.textContent).toContain('850 MB');
    expect(container.textContent).toContain('200 KB');
    expect(container.textContent).not.toContain('900 KB');

    syncStatus.snapshot = a;
    flushSync();
    expect(container.textContent).not.toContain('775 MB');
    expect(container.textContent).not.toContain('900 KB');
    expect(container.textContent).toContain('850 MB');
    expect(container.textContent).toContain('200 KB');
  });

  it.each([
    ['complete', true, 5_000_000, 'sync.storage.historyAtLeast'],
    ['cached', true, 5_000_000, 'sync.storage.historyAtLeastCached'],
    ['unknown', true, null, 'sync.storage.historyUnknown'],
    ['none', false, 0, 'sync.storage.historyNone'],
    ['complete', false, 0, 'sync.storage.historyNone'],
    ['cached', false, 0, 'sync.storage.historyUnknown'],
  ] as const)('uses the history inventory basis for %s with confirmed=%s and bytes=%s', (freshness, confirmed, bytes, key) => {
    expect(onlineHistoryKey({ freshness, confirmed, bytes })).toBe(key);
  });
});
