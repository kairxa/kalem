import { invoke } from '@tauri-apps/api/core';
import { cleanup, render } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';

import stateFixtures from '../../dev/sync-state-fixtures.json';
import { setLocale } from '../i18n';
import { sync } from '../ipc/sync';
import type { SyncAccountView } from '../ipc/types/SyncAccountView';
import type { SyncMostSynced } from '../ipc/types/SyncMostSynced';
import type { SyncSnapshot } from '../ipc/types/SyncSnapshot';
import AccountBlock from './components/AccountBlock.svelte';
import MostSyncedList from './components/MostSyncedList.svelte';
import { ts } from './i18n';
import en from './i18n/en.json';
import id from './i18n/id.json';
import { syncStatus } from './status.svelte';
import {
  MOST_SYNCED_LIMIT,
  UTC_DAY_MS,
  mostSyncedCountKey,
  msUntilNextUtcDay,
  selectMostSynced,
  watchMostSyncedRefresh,
} from './mostSynced';

vi.mock('@tauri-apps/api/core', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@tauri-apps/api/core')>()),
  invoke: vi.fn(),
}));

describe('selectMostSynced', () => {
  it('prefers today when any file synced today, ordered descending and capped at 3', () => {
    const data: SyncMostSynced = {
      today: [
        { book: 'Book B', file: 'Scene 2', count: 3 },
        { book: 'Book A', file: 'Scene 1', count: 9 },
        { book: 'Book A', file: 'Scene 3', count: 3 },
        { book: 'Book C', file: 'Scene 4', count: 1 },
        { book: 'Book D', file: 'Zero', count: 0 },
      ],
      week: [{ book: 'Book Z', file: 'Older', count: 50 }],
    };
    expect(selectMostSynced(data)).toEqual({
      period: 'today',
      rows: [
        { book: 'Book A', file: 'Scene 1', count: 9 },
        { book: 'Book A', file: 'Scene 3', count: 3 },
        { book: 'Book B', file: 'Scene 2', count: 3 },
      ],
    });
    expect(selectMostSynced(data)?.rows).toHaveLength(MOST_SYNCED_LIMIT);
  });

  it('falls back to the last 7 days when today has no synced files', () => {
    const data: SyncMostSynced = {
      today: [],
      week: [
        { book: 'Book A', file: 'Harbor', count: 1 },
        { book: 'Book A', file: 'Pier', count: 12 },
      ],
    };
    expect(selectMostSynced(data)).toEqual({
      period: 'week',
      rows: [
        { book: 'Book A', file: 'Pier', count: 12 },
        { book: 'Book A', file: 'Harbor', count: 1 },
      ],
    });
  });

  it('returns null when both windows are empty or nullish', () => {
    expect(selectMostSynced(null)).toBeNull();
    expect(selectMostSynced(undefined)).toBeNull();
    expect(selectMostSynced({ today: [], week: [] })).toBeNull();
    expect(selectMostSynced({ today: [{ book: 'B', file: 'F', count: 0 }], week: [] })).toBeNull();
  });
});

describe('mostSyncedCountKey', () => {
  it('picks singular and plural keys for today and the 7-day window', () => {
    expect(mostSyncedCountKey('today', 1)).toBe('sync.mostSynced.todayOne');
    expect(mostSyncedCountKey('today', 2)).toBe('sync.mostSynced.todayMany');
    expect(mostSyncedCountKey('week', 1)).toBe('sync.mostSynced.weekOne');
    expect(mostSyncedCountKey('week', 14)).toBe('sync.mostSynced.weekMany');
  });
});

describe('MostSyncedList strings and rendering', () => {
  const keys = [
    'sync.mostSynced.heading',
    'sync.mostSynced.item',
    'sync.mostSynced.todayOne',
    'sync.mostSynced.todayMany',
    'sync.mostSynced.weekOne',
    'sync.mostSynced.weekMany',
    'sync.mostSynced.empty',
  ] as const;

  afterEach(() => {
    cleanup();
    setLocale('en');
  });

  it('defines all new strings in English and Indonesian following the voice rules', () => {
    for (const key of keys) {
      expect(en[key].trim(), `en ${key}`).not.toBe('');
      expect(id[key].trim(), `id ${key}`).not.toBe('');
      expect(en[key], `en voice ${key}`).not.toMatch(/quiet|calm/i);
      expect(id[key], `id voice ${key}`).not.toMatch(/quiet|calm/i);
      expect(id[key], `id naming ${key}`).not.toMatch(/\bHistory\b|\bSinkron\b/);
    }
  });

  for (const lang of ['en', 'id'] as const) {
    it(`renders today rows, 7-day fallback, and empty line in ${lang}`, () => {
      setLocale(lang);
      const todayData: SyncMostSynced = {
        today: [
          { book: 'Lantern Ferry', file: 'Harbor Arrival', count: 14 },
          { book: 'Lantern Ferry', file: 'kalem.yaml', count: 1 },
        ],
        week: [{ book: 'Lantern Ferry', file: 'Older', count: 40 }],
      };
      const first = render(MostSyncedList, { data: todayData, testid: 'list' });
      expect(first.container.textContent).toContain(ts('sync.mostSynced.heading'));
      expect(first.container.textContent).toContain(
        ts('sync.mostSynced.item', { book: 'Lantern Ferry', file: 'Harbor Arrival' }),
      );
      expect(first.container.textContent).toContain(ts('sync.mostSynced.todayMany', { n: '14' }));
      expect(first.container.textContent).toContain(ts('sync.mostSynced.todayOne'));
      expect(first.container.textContent).not.toContain('Older');
      cleanup();

      const weekData: SyncMostSynced = {
        today: [],
        week: [
          { book: 'Lantern Ferry', file: 'Pier at Dawn', count: 7 },
          { book: 'Lantern Ferry', file: 'Notes', count: 1 },
        ],
      };
      const second = render(MostSyncedList, { data: weekData, testid: 'list' });
      expect(second.container.textContent).toContain(ts('sync.mostSynced.weekMany', { n: '7' }));
      expect(second.container.textContent).toContain(ts('sync.mostSynced.weekOne'));
      cleanup();

      const hiddenEmpty = render(MostSyncedList, { data: { today: [], week: [] }, testid: 'list', showEmpty: false });
      expect(hiddenEmpty.container.textContent?.trim()).toBe('');
      cleanup();

      const shownEmpty = render(MostSyncedList, { data: { today: [], week: [] }, testid: 'list', showEmpty: true });
      expect(shownEmpty.container.textContent).toContain(ts('sync.mostSynced.heading'));
      expect(shownEmpty.container.textContent).toContain(ts('sync.mostSynced.empty'));
    });
  }

  it('renders rows with duplicate book and file labels without throwing', () => {
    const dup: SyncMostSynced = {
      today: [
        { book: 'Lantern Ferry', file: 'Opening', count: 9 },
        { book: 'Lantern Ferry', file: 'Opening', count: 4 },
      ],
      week: [],
    };
    const { container } = render(MostSyncedList, { data: dup, testid: 'dup-list' });
    expect(container.querySelectorAll('li')).toHaveLength(2);
  });

  it('scopes the Storage empty line to this book in English and Indonesian', () => {
    expect(en['sync.mostSynced.empty']).toContain('this book');
    expect(id['sync.mostSynced.empty']).toContain('buku ini');
  });
});

describe('watchMostSyncedRefresh', () => {
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it('computes milliseconds until the next UTC day rollover', () => {
    expect(msUntilNextUtcDay(0)).toBe(UTC_DAY_MS);
    expect(msUntilNextUtcDay(UTC_DAY_MS - 1_000)).toBe(1_000);
    expect(msUntilNextUtcDay(12 * 3_600_000)).toBe(12 * 3_600_000);
  });

  it('refreshes on UTC rollover, visibility/focus regain, and sync completion', () => {
    vi.useFakeTimers();
    const observers = new Set<(snap: SyncSnapshot) => void>();
    const emit = (s: SyncSnapshot) => { for (const cb of observers) cb(s); };
    const onRefresh = vi.fn();
    const snap = (stage: 'execute' | 'idle', lastSettled: number | null, bookBytes = 100): SyncSnapshot =>
      ({
        book: { stage, last_settled: lastSettled, book_bytes: bookBytes },
      }) as unknown as SyncSnapshot;

    const stop = watchMostSyncedRefresh(onRefresh, {
      now: () => UTC_DAY_MS - 500,
      observe: (cb) => {
        observers.add(cb);
        return () => { observers.delete(cb); };
      },
      currentSnapshot: () => snap('execute', 1_000, 100),
    });

    vi.advanceTimersByTime(560);
    expect(onRefresh).toHaveBeenCalledTimes(1);

    Object.defineProperty(document, 'visibilityState', { value: 'visible', configurable: true });
    document.dispatchEvent(new Event('visibilitychange'));
    expect(onRefresh).toHaveBeenCalledTimes(2);
    window.dispatchEvent(new Event('focus'));
    expect(onRefresh).toHaveBeenCalledTimes(3);

    emit(snap('idle', 1_000, 100));
    expect(onRefresh).toHaveBeenCalledTimes(4);
    emit(snap('idle', 1_000, 100));
    expect(onRefresh).toHaveBeenCalledTimes(4);
    emit(snap('idle', 2_000, 100));
    expect(onRefresh).toHaveBeenCalledTimes(5);

    stop();
    window.dispatchEvent(new Event('focus'));
    expect(onRefresh).toHaveBeenCalledTimes(5);
  });
});

describe('AccountBlock most-synced list across an account change (review v2 H1)', () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  const heavyView = (): SyncAccountView => ({
    ...structuredClone((stateFixtures as Record<string, SyncSnapshot>)['stop-426'].account!.view!),
    notice: { code: { kind: 'heavy_use' }, day: '2054-11-02', act_by: '2054-11-15' },
  });
  const rows = (book: string): SyncMostSynced => ({
    today: [{ book, file: 'Loop', count: 7 }],
    week: [{ book, file: 'Loop', count: 9 }],
  });
  const deferred = () => {
    let resolve!: (value: SyncMostSynced) => void;
    const promise = new Promise<SyncMostSynced>((done) => { resolve = done; });
    return { promise, resolve };
  };
  const settle = async () => {
    for (let i = 0; i < 5; i++) await Promise.resolve();
    flushSync();
  };

  it("clears A's rows at once and never shows A's late answer under B", async () => {
    const first = deferred();
    const second = deferred();
    const third = deferred();
    const calls = vi
      .spyOn(sync, 'syncMostSynced')
      .mockReturnValueOnce(first.promise)
      .mockReturnValueOnce(second.promise)
      .mockReturnValueOnce(third.promise);
    const { container } = render(AccountBlock, { view: heavyView(), unavailable: null, failed: false, onRetry: () => {} });
    first.resolve(rows('Book A'));
    await settle();
    expect(container.textContent).toContain('Book A');

    syncStatus.accountEpoch++;
    await settle();
    expect(calls).toHaveBeenCalledTimes(2);
    expect(container.textContent).not.toContain('Book A');

    syncStatus.accountEpoch++;
    await settle();
    second.resolve(rows('Book A'));
    await settle();
    expect(container.textContent).not.toContain('Book A');
    third.resolve(rows('Book B'));
    await settle();
    expect(container.textContent).toContain('Book B');
    expect(container.textContent).not.toContain('Book A');
  });
  for (const [name, start, reply] of [
    ['sign-in', () => sync.syncSignin('b@example.invalid', 'pw'), { kind: 'signed_in' }],
    ['deletion', () => sync.syncAccountDelete('pw'), { kind: 'deleted' }],
  ] as const) {
    it(`drops a list held across a real ${name} call`, async () => {
      const held = deferred();
      const during = deferred();
      const after = deferred();
      const calls = vi
        .spyOn(sync, 'syncMostSynced')
        .mockReturnValueOnce(held.promise)
        .mockReturnValueOnce(during.promise)
        .mockReturnValueOnce(after.promise);
      let answer!: (value: unknown) => void;
      vi.mocked(invoke).mockReturnValueOnce(new Promise((done) => { answer = done; }));
      const { container } = render(AccountBlock, { view: heavyView(), unavailable: null, failed: false, onRetry: () => {} });
      await settle();
      const call = start();
      await settle();
      held.resolve(rows('Book A'));
      await settle();
      expect(container.textContent, 'read before the call').not.toContain('Book A');
      answer(reply);
      await call;
      await settle();
      during.resolve(rows('Book A'));
      await settle();
      expect(container.textContent, 'read while the call was out').not.toContain('Book A');
      expect(calls).toHaveBeenCalledTimes(3);
      after.resolve(rows('Book B'));
      await settle();
      expect(container.textContent).toContain('Book B');
    });
  }

  it('drops a list held across a replaced worker', async () => {
    const snapshot = (stateFixtures as Record<string, SyncSnapshot>)['stop-426'];
    syncStatus.snapshot = { ...snapshot, worker_session: 1 };
    const held = deferred();
    const after = deferred();
    vi.spyOn(sync, 'syncMostSynced').mockReturnValueOnce(held.promise).mockReturnValueOnce(after.promise);
    const { container } = render(AccountBlock, { view: heavyView(), unavailable: null, failed: false, onRetry: () => {} });
    await settle();
    syncStatus.snapshot = { ...snapshot, worker_session: 2 };
    await settle();
    held.resolve(rows('Book A'));
    await settle();
    expect(container.textContent).not.toContain('Book A');
    after.resolve(rows('Book B'));
    await settle();
    expect(container.textContent).toContain('Book B');
    syncStatus.snapshot = null;
  });
});
