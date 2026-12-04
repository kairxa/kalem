import { cleanup, render } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, describe, expect, it } from 'vitest';

import type { SyncKeyNotice } from '../ipc/types/SyncKeyNotice';
import type { SyncSnapshot } from '../ipc/types/SyncSnapshot';
import stateFixtures from '../../dev/sync-state-fixtures.json';
import AskSheet from './components/sheets/AskSheet.svelte';
import {
  SYNCING_DELAY_MS,
  attention,
  heldCount,
  historyStatus,
  pillKeys,
  pillProblem,
  pillSentence,
  pillState,
  pillTone,
  pillVisible,
  stops,
  toastNotices,
} from './derive';

const states = stateFixtures as Record<string, SyncSnapshot>;
const clone = <T>(v: T): T => structuredClone(v);
const NOW = 1_800_000_601_000;
const OLD = NOW - SYNCING_DELAY_MS - 1;
const YOUNG = NOW - 1;

describe('capacity states', () => {
  const book = () => clone(states.synced);

  it('keeps normal use silent and near cap in Settings only', () => {
    expect(attention(book())).toEqual([]);
    const near = clone(states['limits-near-cap']);
    const pill = pillState(near, NOW, null);
    expect(pillTone(pill)).toBe('ok');
    expect(attention(near).map(({ line, billing }) => [line, billing])).toEqual([['sync.row.nearCap', true]]);
  });

  it.each([
    ['bytes', null, false, 'sync.history.reserveBytes', true],
    ['bytes', null, true, 'sync.history.firstBlocked', true],
    ['objects', null, false, 'sync.history.reserveObjects', true],
    ['writes', NOW + 60_000, false, 'sync.history.reserveWrites', false],
    ['writes', null, false, 'sync.history.reserveWritesNoTime', false],
    [null, null, true, 'sync.history.firstBlocked', true],
  ] as const)('keeps live Sync healthy during reserve %s / %s / first blocked %s', (resource, until, first_blocked, line, actionable) => {
    const snapshot = book();
    const publication = snapshot.book!.history_publication;
    Object.assign(publication, { enabled: true, reserve: resource === null ? null : { resource, until }, first_blocked });
    const trial = clone(states['stop-426'].account!.view!);
    expect(pillTone(pillState(snapshot, NOW, null))).toBe('ok');
    expect(pillState({ ...snapshot, book: { ...snapshot.book!, local_pending: true } }, NOW, null).kind).toBe('syncing');
    expect(stops(snapshot)).toEqual([]);
    expect(historyStatus(publication, !first_blocked)).toEqual(['sync.history.pausePill']);
    expect(attention(snapshot, trial)).toEqual([expect.objectContaining({
      kind: 'history_reserve', line, retry: actionable, billing: actionable,
      vars: until === null ? {} : { time: expect.any(String) },
    })]);
    expect(attention(snapshot, { ...trial, state: 'active' })[0]?.billing).toBe(false);
  });

  it('keeps hard quota and expired trial in their existing pill and Settings homes', () => {
    const quota = clone(states['limits-quota']);
    expect(pillState(quota, NOW, null).kind).toBe('quota');
    expect(pillTone(pillState(quota, NOW, null))).toBe('bad');
    expect(attention(quota)[0]).toMatchObject({ kind: 'quota', billing: true });
    const expired = clone(states['stop-402']);
    expect(pillState(expired, NOW, null).kind).toBe('payment');
    expect(stops(expired)).toContainEqual({ kind: 'payment' });
  });

  it('counts down thinning for this book and never adds an account stop', () => {
    const snapshot = book();
    snapshot.book!.thinning_until = NOW + 60_000;
    const waiting = pillState(snapshot, NOW, null);
    expect(waiting).toEqual({ kind: 'thinning', remaining: 60_000 });
    expect(pillTone(waiting)).toBe('warn');
    expect(pillKeys(waiting).desc).toBe('sync.history.thinningWait');
    expect(stops(snapshot)).toEqual([]);
    expect(attention(snapshot)).toEqual([]);
    expect(pillState(snapshot, NOW + 60_000, null).kind).toBe('synced');
    expect(pillState(book(), NOW, null).kind).toBe('synced');
  });

  it('shows owed uploads, saved versions, omissions and replay problems while consent is on', () => {
    const publication = { ...book().book!.history_publication, enabled: true };
    expect(historyStatus(publication, false)).toEqual([]);
    expect(historyStatus(publication, true)).toEqual(['sync.history.statusSaved']);
    expect(historyStatus({ ...publication, pending_uploads: 2 }, true)).toEqual(['sync.history.statusWaiting']);
    expect(historyStatus({ ...publication, gap: true }, true)).toEqual(['sync.history.statusSaved', 'sync.history.statusGap']);
    expect(historyStatus({ ...publication, exclusion: { reasons: ['too_large'], file_max: 5_000_000 } }, true))
      .toEqual(['sync.history.statusExcluded']);
    expect(historyStatus({ ...publication, parked_oid: 'opaque', gap: true, unprovable_signing_key: true }, true))
      .toEqual(['sync.history.statusUnprovable', 'sync.history.statusParked', 'sync.history.statusGap']);
    expect(historyStatus({ ...publication, enabled: false, pending_uploads: 2, reopen_pending: true }, true)).toEqual([]);
    expect(historyStatus({ ...publication, reopen_pending: true }, false)).toEqual([]);
  });
});

describe('pillState', () => {
  it.each([
    ['synced', 'synced'],
    ['syncing', 'syncing'],
    ['offline', 'offline'],
    ['keys-signed_out', 'keys'],
    ['keys-other_account', 'keys'],
    ['keys-store', 'keys'],
    ['window-off', 'off'],
    ['persist-full', 'stateError'],
    ['limits-day', 'dayBudget'],
    ['limits-quota', 'quota'],
    ['limits-near-cap', 'synced'],
    ['stop-401', 'auth'],
    ['stop-401-deleted', 'auth'],
    ['stop-402', 'payment'],
    ['stop-426', 'update'],
    ['stop-held', 'held'],
    ['stop-410', 'paused410'],
    ['pause-no_resend', 'noResend'],
    ['notice-broken-local', 'syncing'],
    ['ask-bulk', 'ask'],
  ])('%s reads %s', (name, kind) => {
    expect(pillState(clone(states[name]), NOW, null).kind).toBe(kind);
  });

  it('nothing renders before the first snapshot, without a synced book, or for off/not-started at launch', () => {
    expect(pillState(null, NOW, null)).toEqual({ kind: 'none' });
    expect(pillState({ ...clone(states['synced']), book: null }, NOW, null)).toEqual({ kind: 'none' });
    const off = (reason: 'not_started' | 'keys_unavailable' | 'other_window' | 'no_lock_support', bound: boolean) =>
      pillState({ ...clone(states['window-off']), run: { kind: 'off', reason }, bound }, NOW, null);
    expect(off('not_started', true)).toEqual({ kind: 'none' });
    expect(off('keys_unavailable', true)).toEqual({ kind: 'none' });
    expect(off('other_window', true)).toEqual({ kind: 'off', reason: 'other_window' });
    expect(off('no_lock_support', true)).toEqual({ kind: 'off', reason: 'no_lock_support' });
    expect(off('other_window', false)).toEqual({ kind: 'none' });
  });

  it('the full order: 426, ask, 401, held, 402, 410, day, state, no-resend, offline, quota, keys, syncing, synced', () => {
    const base = clone(states['syncing']);
    const ask = clone(states['ask-bulk']).ask!;
    const withAsk = { ...clone(base), ask };
    expect(pillState({ ...withAsk, stop: 'client_too_old' }, NOW, OLD).kind).toBe('update');
    expect(pillState({ ...withAsk, book: null, stop: 'client_too_old' }, NOW, OLD).kind).toBe('update');
    for (const stop of ['unauthorized', 'held', 'read_only'] as const)
      expect(pillState({ ...withAsk, stop }, NOW, OLD).kind, stop).toBe('ask');
    expect(pillState({ ...clone(base), stop: 'unauthorized' }, NOW, OLD).kind).toBe('auth');
    expect(pillState({ ...clone(base), stop: 'held' }, NOW, OLD).kind).toBe('held');
    expect(pillState({ ...clone(base), stop: 'read_only' }, NOW, OLD).kind).toBe('payment');
    const booky = { ...clone(base), book: { ...clone(base).book!, paused_410: true, state_not_saved: true, state_error: 'other' as const } };
    expect(pillState({ ...booky, stop: 'read_only' }, NOW, OLD).kind).toBe('payment');
    expect(pillState(booky, NOW, OLD).kind).toBe('paused410');
    const both = clone(states['limits-day']);
    both.book = { ...both.book!, paused_410: true };
    expect(pillState(both, NOW, OLD).kind).toBe('paused410');
    expect(pillState({ ...clone(states['limits-day']), stop: 'read_only' }, NOW, OLD).kind).toBe('payment');
    const stately = { ...clone(base), book: { ...clone(base).book!, state_not_saved: true, state_error: 'denied' as const, pause: { kind: 'no_resend' as const, status: 400, app: 'x' } } };
    expect(pillState(stately, NOW, OLD).kind).toBe('stateError');
    const unpaused = { ...clone(base), book: { ...clone(base).book!, state_not_saved: false, pause: { kind: 'no_resend' as const, status: 400, app: 'x' } }, offline: true };
    expect(pillState(unpaused, NOW, OLD).kind).toBe('noResend');
    expect(pillState({ ...clone(base), offline: true, limits_now: { day_paused_until: null, quota: true, near_cap: false } }, NOW, OLD).kind).toBe('offline');
    const day = { ...clone(states['limits-day']), book: { ...clone(states['limits-day']).book!, state_not_saved: true, state_error: 'other' as const } };
    expect(pillState(day, NOW, OLD).kind).toBe('dayBudget');
    const quotaKeys = { ...clone(states['limits-quota']), book: { ...clone(states['limits-quota']).book!, keys: 'waiting' as const, keys_wait: 'store' as const, stage: 'execute' as const } };
    expect(pillState(quotaKeys, NOW, OLD).kind).toBe('quota');
    expect(pillState({ ...clone(states['keys-store']), book: { ...clone(states['keys-store']).book!, stage: 'execute' as const } }, NOW, OLD).kind).toBe('keys');
    expect(pillState(clone(states['syncing']), NOW, OLD).kind).toBe('syncing');
    expect(pillState(clone(states['synced']), NOW, OLD).kind).toBe('synced');
  });

  it('"Synced" never shows while an ask stands (every ask kind)', () => {
    const base = clone(states['synced']);
    const asks = [
      clone(states['ask-bulk']).ask!,
      { kind: 'first_sync', id: { kind: 'first_sync' }, question: 1, n: 3, covered: true, uncovered: 0, cover: { kind: 'verified' } },
      { kind: 'remote_missing', id: { kind: 'remote_missing', key: 'f/AAAAAAAAAAAAAAAAAAAAAAAAAA' }, question: 1, name: 'Gone' },
      { kind: 'join_existing', id: { kind: 'join_existing' }, question: 1, title: 'Elsewhere' },
    ] as const;
    for (const ask of asks) expect(pillState({ ...clone(base), ask: ask as never }, NOW, null).kind).toBe('ask');
  });

  it('the wrong-folder pause asks (it has no ask object); answered first-sync and bulk pauses count on Syncing', () => {
    const base = clone(states['synced']);
    const idle = { ...clone(base), book: { ...clone(base).book!, pause: { kind: 'different_book' as const } }, ask: null };
    expect(pillState(idle, NOW, OLD).kind).toBe('ask');
    for (const pause of [
      { kind: 'bulk_delete', n: 6 },
      { kind: 'first_sync', n: 3 },
    ] as const) {
      const running = { ...clone(base), book: { ...clone(base).book!, stage: 'execute' as const, pause }, ask: null };
      expect(pillState(running, NOW, OLD), pause.kind).toMatchObject({ kind: 'syncing', n: pause.n });
      expect(pillState(running, NOW, YOUNG), pause.kind).toEqual({ kind: 'syncing', n: pause.n });
    }
    expect(pillState(clone(states['pause-no_resend']), NOW, OLD).kind).toBe('noResend');
  });

  it('keeps smoothing background checks on a settled book', () => {
    const checking = clone(states.synced);
    checking.book!.stage = 'execute';
    expect(pillState(checking, NOW, null).kind).toBe('synced');
    expect(pillState(checking, NOW, YOUNG).kind).toBe('synced');
    expect(pillState(checking, NOW, NOW - SYNCING_DELAY_MS)).toEqual({ kind: 'syncing', n: null });
  });

  it('shows pending saves and initial reconciliation immediately', () => {
    expect(pillState(clone(states.syncing), NOW, YOUNG)).toEqual({ kind: 'syncing', n: null });
    const pending = clone(states.synced);
    pending.book!.local_pending = true;
    expect(pillState(pending, NOW, null)).toEqual({ kind: 'syncing', n: null });
    expect(pillState({ ...pending, offline: true }, NOW, null).kind).toBe('offline');
  });

  it('keeps a saved generation pending through stale and wrong-book snapshots', () => {
    const saved = { instance: 'this-open', generation: 2 };
    const snapshot = clone(states.synced);
    snapshot.book!.observed_save = { instance: saved.instance, generation: 1 };
    expect(pillState(snapshot, NOW, null, saved).kind).toBe('syncing');
    snapshot.book!.observed_save = { instance: 'other-open', generation: 3 };
    expect(pillState(snapshot, NOW, null, saved).kind).toBe('syncing');
    snapshot.book!.observed_save = saved;
    expect(pillState(snapshot, NOW, null, saved).kind).toBe('synced');
  });

  it('the scene count runs only for first sync and bulk (M4: an ordinary round shows bare "Syncing…")', () => {
    const first = clone(states['synced']);
    first.book = { ...first.book!, stage: 'execute', pause: { kind: 'first_sync', n: 1 }, last_settled: null };
    first.ask = null;
    expect(pillState(first, NOW, OLD)).toMatchObject({ kind: 'syncing', n: 1 });
    const bulk = clone(states['ask-bulk']);
    bulk.book = { ...bulk.book!, stage: 'execute' };
    bulk.ask = null;
    expect(pillState(bulk, NOW, OLD)).toMatchObject({ kind: 'syncing', n: 6 });
    const one = clone(bulk);
    one.book = { ...one.book!, pause: { kind: 'bulk_delete', n: 1 } };
    expect(pillState(one, NOW, OLD)).toMatchObject({ kind: 'syncing', n: 1 });
  });

  it('the keys wait reads by reason; the deleted 401 keeps the 401 pill', () => {
    expect(pillState(clone(states['keys-signed_out']), NOW, null)).toEqual({ kind: 'keys', wait: 'signed_out' });
    expect(pillState(clone(states['keys-other_account']), NOW, null)).toEqual({ kind: 'keys', wait: 'other_account' });
    expect(pillState(clone(states['keys-store']), NOW, null)).toEqual({ kind: 'keys', wait: 'store' });
    expect(pillState(clone(states['stop-401-deleted']), NOW, null)).toEqual({ kind: 'auth', deleted: true });
    expect(pillState(clone(states['stop-401']), NOW, null)).toEqual({ kind: 'auth', deleted: false });
  });

  it('tones: shu only where writing can\'t leave; syncing breathes; Sync off and a deliberate sign-out are plain', () => {
    for (const [name, tone] of [
      ['synced', 'ok'],
      ['notice-broken-local', 'busy'],
      ['syncing', 'busy'],
      ['offline', 'warn'],
      ['pause-no_resend', 'warn'],
      ['window-off', 'neutral'],
      ['stop-426', 'bad'],
      ['stop-401', 'bad'],
      ['stop-401-deleted', 'bad'],
      ['stop-402', 'bad'],
      ['stop-held', 'bad'],
      ['stop-410', 'bad'],
      ['limits-day', 'bad'],
      ['persist-full', 'bad'],
      ['limits-quota', 'bad'],
      ['keys-signed_out', 'neutral'],
      ['keys-other_account', 'bad'],
      ['keys-store', 'bad'],
      ['ask-bulk', 'bad'],
    ] as const)
      expect(pillTone(pillState(clone(states[name]), NOW, null)), name).toBe(tone);
    expect(pillTone(pillState(clone(states['syncing']), NOW, OLD))).toBe('busy');
    expect(pillTone({ kind: 'none' })).toBe('neutral');
  });

  it('problems announce; synced, syncing, off, a deliberate sign-out, and none stay routine-quiet', () => {
    expect(pillProblem(pillState(clone(states['stop-402']), NOW, null))).toBe(true);
    expect(pillProblem(pillState(clone(states['offline']), NOW, null))).toBe(true);
    expect(pillProblem(pillState(clone(states['ask-bulk']), NOW, null))).toBe(true);
    expect(pillProblem(pillState(clone(states['keys-other_account']), NOW, null))).toBe(true);
    expect(pillProblem(pillState(clone(states['synced']), NOW, null))).toBe(false);
    expect(pillProblem(pillState(clone(states['syncing']), NOW, OLD))).toBe(false);
    expect(pillProblem(pillState(clone(states['window-off']), NOW, null))).toBe(false);
    expect(pillProblem(pillState(clone(states['keys-signed_out']), NOW, null))).toBe(false);
    expect(pillProblem({ kind: 'none' })).toBe(false);
  });

  it('pill keys: the synced count flips the sentence at 1 (M4), syncing counts only first sync and bulk', () => {
    expect(pillKeys({ kind: 'synced', settledAt: 1, held: 0 })).toMatchObject({ text: 'sync.pill.syncedAgo', desc: 'sync.pill.syncedSentence' });
    expect(pillKeys({ kind: 'synced', settledAt: 1, held: 1 })).toMatchObject({ desc: 'sync.pill.syncedExceptOne', descVars: {} });
    expect(pillKeys({ kind: 'synced', settledAt: 1, held: 2 })).toMatchObject({ desc: 'sync.pill.syncedExcept', descVars: { n: 2 } });
    expect(pillKeys({ kind: 'syncing', n: null }).text).toBe('sync.pill.syncing');
    expect(pillKeys({ kind: 'syncing', n: 1 }).text).toBe('sync.pill.syncingOne');
    expect(pillKeys({ kind: 'syncing', n: 6 })).toMatchObject({ text: 'sync.pill.syncingN', textVars: { n: 6 } });
    expect(heldCount(clone(states['notice-broken-local']).book!)).toBe(1);
    expect(heldCount(clone(states['synced']).book!)).toBe(0);
  });
});

describe('pill text', () => {
  it('the visible line: synced with its ago and held count, every other state its short line', () => {
    expect(pillVisible({ kind: 'synced', settledAt: null, held: 0 }, 'just now')).toBe('Synced · just now');
    expect(pillVisible({ kind: 'synced', settledAt: null, held: 1 }, 'just now')).toBe('Synced · just now · 1 file needs attention.');
    expect(pillVisible({ kind: 'synced', settledAt: null, held: 2 }, '5 minutes ago')).toBe('Synced · 5 minutes ago · 2 files need attention.');
    expect(pillVisible({ kind: 'syncing', n: null }, '')).toBe('Syncing…');
    expect(pillVisible({ kind: 'syncing', n: 1 }, '')).toBe('Syncing 1 scene…');
    expect(pillVisible({ kind: 'syncing', n: 6 }, '')).toBe('Syncing 6 scenes…');
    expect(pillVisible({ kind: 'offline' }, '')).toBe('Offline');
    expect(pillVisible({ kind: 'off', reason: 'other_window' }, '')).toBe('Sync off');
    expect(pillVisible({ kind: 'ask' }, '')).toBe('Sync has a question');
    expect(pillVisible({ kind: 'quota' }, '')).toBe('Sync storage is full');
    expect(pillVisible({ kind: 'keys', wait: 'store' }, '')).toBe("Kalem can't reach the system keychain.");
    expect(pillVisible({ kind: 'update' }, '')).toBe('Update Kalem to keep syncing');
  });

  it('the sentence: the tooltip and page line per state', () => {
    expect(pillSentence({ kind: 'synced', settledAt: null, held: 0 }, null)).toBe('Synced. Your book is the same on every device.');
    expect(pillSentence({ kind: 'synced', settledAt: null, held: 2 }, null)).toBe('Synced, except 2 files.');
    expect(pillSentence({ kind: 'offline' }, null)).toBe("Offline. Your writing is saved here and syncs when you're back online.");
    expect(pillSentence({ kind: 'off', reason: 'no_lock_support' }, null)).toBe("Sync is off because this disk can't lock files.");
    expect(pillSentence({ kind: 'stateError', error: 'disk_full' }, null)).toBe("Sync can't save its own files (the disk is full). Nothing uploads until it can.");
    const day = pillSentence({ kind: 'dayBudget' }, clone(states['limits-day']));
    expect(day).toMatch(/^Today's sync budget is spent\. Kalem continues at \d{2}[.:]\d{2}\.$/);
    const deleted = pillSentence({ kind: 'auth', deleted: true }, clone(states['stop-401-deleted']));
    expect(deleted).toMatch(/^This account was deleted on .+\. The files on this device are untouched\.$/);
  });

  it('held after a refused flush shows item 1, never Syncing… or Synced, and adds its stop screen', () => {
    const base = clone(states['synced']);
    const heldSynced = { ...clone(base), book: { ...clone(base).book!, flush_refused: true } };
    const heldPending = {
      ...clone(states['syncing']),
      book: {
        ...clone(states['syncing']).book!,
        flush_refused: true,
        local_pending: true,
        last_settled: null,
        stage: 'execute' as const,
        pause: { kind: 'first_sync' as const, n: 3 },
      },
      offline: true,
    };
    const saved = { instance: 'this-open', generation: 4 };
    for (const snap of [heldSynced, heldPending]) {
      const pill = pillState(snap, NOW, OLD, saved);
      expect(pill).toEqual({ kind: 'flushRefused' });
      expect(pillTone(pill)).toBe('bad');
      expect(pillProblem(pill)).toBe(true);
      const visible = pillVisible(pill, 'just now');
      expect(visible).toBe('Sync paused for this book');
      expect(visible).not.toContain('Syncing');
      expect(visible).not.toContain('Synced');
      expect(pillSentence(pill, snap)).toBe(
        "Your disk didn't confirm that the latest changes are stored for good, so Kalem paused syncing this book. Your writing is still here. Close the book and open it again to try once more.",
      );
      expect(stops(snap)).toContainEqual({ kind: 'flushRefused' });
    }
  });
});

describe('stops', () => {
  it.each([
    ['stop-426', [{ kind: 'update' }]],
    ['stop-401', [{ kind: 'auth', deletedOn: null }]],
    ['stop-401-deleted', [{ kind: 'auth', deletedOn: 1799913600000 }]],
    ['stop-402', [{ kind: 'payment' }]],
    ['stop-held', [{ kind: 'held' }]],
    ['stop-410', [{ kind: 'paused410' }]],
    ['limits-day', [{ kind: 'dayBudget', until: 1800057600000 }]],
    ['persist-full', [{ kind: 'stateError', error: 'disk_full' }]],
    ['pause-no_resend', [{ kind: 'noResend' }]],
    ['offline', [{ kind: 'offline' }]],
    ['synced', []],
    ['window-off', []],
    ['ask-bulk', []],
  ])('%s shows %j', (name, want) => {
    expect(stops(clone(states[name as string]))).toEqual(want);
  });

  it('the account stop and the book stops stand together, in pill order', () => {
    const s = clone(states['stop-402']);
    s.book = { ...s.book!, paused_410: true, state_not_saved: true, state_error: 'denied' };
    s.offline = true;
    expect(stops(s)).toEqual([
      { kind: 'payment' },
      { kind: 'paused410' },
      { kind: 'stateError', error: 'denied' },
      { kind: 'offline' },
    ]);
  });

  it('nothing stands before the first snapshot', () => {
    expect(stops(null)).toEqual([]);
  });
});

describe('attention', () => {
  const key = (kind: SyncKeyNotice['kind'], name: string | null, node_id: string | null = 'wn8dj6kh', home: SyncKeyNotice['home'] = 'row'): SyncKeyNotice => ({ kind, home, name, node_id });

  it('the broken-local fixture reads one review row with its scene', () => {
    expect(attention(clone(states['notice-broken-local']))).toEqual([
      { id: 'key:0:broken_local', kind: 'broken_local', line: 'sync.row.brokenLocal', vars: { file: 'Perjalanan' }, nodeId: 'wn8dj6kh', navigate: 'review', retry: false, download: false, billing: false },
    ]);
  });

  it('every row carries a unique id: same-titled notices, nameless doubles, and a key failed_apply beside a round one', () => {
    const s = clone(states['synced']);
    s.book!.key_notices = [key('broken_local', 'Untitled'), key('broken_local', 'Untitled'), key('frozen_behind_held', null, null), key('frozen_behind_held', null, null), key('failed_apply', null, null)];
    s.book!.round_notices = [{ kind: 'failed_apply', home: 'row', text: 'an apply failed persistently' }];
    const rows = attention(s);
    expect(rows).toHaveLength(6);
    expect(new Set(rows.map((r) => r.id)).size).toBe(6);
    expect(rows.map((r) => r.id)).toEqual([
      'key:0:broken_local',
      'key:1:broken_local',
      'key:2:frozen_behind_held',
      'key:3:frozen_behind_held',
      'key:4:failed_apply',
      'round:0:failed_apply',
    ]);
  });

  it('a log_only kind shows no row (with a row-homed kind beside it as the positive control)', () => {
    const s = clone(states['notice-broken-local']);
    s.book!.key_notices = [key('parked_sends_nothing', 'Gone'), key('broken_local', 'Perjalanan')];
    s.book!.round_notices = [{ kind: 'lost_write_resend', home: 'log_only', text: 'a write was lost, resending it' }];
    expect(attention(s).map((r) => r.kind)).toEqual(['broken_local']);
  });

  it('a null name takes the no-name form with no action', () => {
    const s = clone(states['synced']);
    s.book!.key_notices = [key('unreadable_file', null, null)];
    expect(attention(s)).toEqual([
      { id: 'key:0:unreadable_file', kind: 'unreadable_file', line: 'sync.row.unreadableNoname', vars: {}, nodeId: null, navigate: null, retry: false, download: false, billing: false },
    ]);
  });

  it('a named row without a scene id takes the no-action form (research, _folder.yaml)', () => {
    const s = clone(states['synced']);
    s.book!.key_notices = [key('case_folder', 'Research file', null)];
    expect(attention(s)).toEqual([
      { id: 'key:0:case_folder', kind: 'case_folder', line: 'sync.row.caseFolder', vars: { file: 'Research file' }, nodeId: null, navigate: null, retry: false, download: false, billing: false },
    ]);
  });

  it('twins always read the no-name line (the other name never crosses), opening the known twin where it resolves', () => {
    const s = clone(states['synced']);
    s.book!.key_notices = [key('case_twins', 'Bab Satu'), key('case_twins', null, null)];
    expect(attention(s)).toEqual([
      { id: 'key:0:case_twins', kind: 'case_twins', line: 'sync.row.caseTwinsNoname', vars: {}, nodeId: 'wn8dj6kh', navigate: 'open', retry: false, download: false, billing: false },
      { id: 'key:1:case_twins', kind: 'case_twins', line: 'sync.row.caseTwinsNoname', vars: {}, nodeId: null, navigate: null, retry: false, download: false, billing: false },
    ]);
  });

  it('round rows take the no-name form (round notices carry no name)', () => {
    const s = clone(states['synced']);
    s.book!.round_notices = [
      { kind: 'failed_apply', home: 'row', text: 'an apply failed persistently' },
      { kind: 'writes_parked413', home: 'row', text: 'writes parked until they fit' },
    ];
    expect(attention(s)).toEqual([
      { id: 'round:0:failed_apply', kind: 'failed_apply', line: 'sync.row.failedApplyNoname', vars: {}, nodeId: null, navigate: null, retry: true, download: false, billing: false },
      { id: 'round:1:writes_parked413', kind: 'writes_parked413', line: 'sync.row.parked413Noname', vars: {}, nodeId: null, navigate: null, retry: false, download: false, billing: false },
    ]);
  });

  it('the parked-reads row carries the download text; the pill homes never row', () => {
    expect(attention(clone(states['pause-no_resend']))).toEqual([
      { id: 'round:0:reads_parked_update', kind: 'reads_parked_update', line: 'sync.row.needsUpdate', vars: {}, nodeId: null, navigate: null, retry: false, download: true, billing: false },
    ]);
    expect(attention(clone(states['stop-410']))).toEqual([]);
  });

  it('a standing round row reaches the pill: never V\'s sentence beside it', () => {
    for (const kind of ['failed_apply', 'writes_parked413', 'reads_parked_update'] as const) {
      const s = clone(states['synced']);
      s.book!.round_notices = [{ kind, home: kind === 'reads_parked_update' ? 'row_and_pill' : 'row', text: 'standing' }];
      const pill = pillState(s, NOW, null);
      expect(pill, kind).toMatchObject({ kind: 'synced', held: 1 });
      expect(pillSentence(pill, s), kind).toBe('Synced, except 1 file.');
      expect(heldCount(s.book!)).toBe(1);
    }
    const edge = clone(states['synced']);
    edge.book!.round_notices = [{ kind: 'edge_paused', home: 'pill', text: 'sync paused' }];
    expect(heldCount(edge.book!)).toBe(0);
    expect(pillState(edge, NOW, null)).toMatchObject({ kind: 'synced', held: 0 });
  });

  it('quota and near-cap read their rows, the only rows with billing jumps (3a-2)', () => {
    expect(attention(clone(states['limits-quota']))).toEqual([
      { id: 'limits:quota', kind: 'quota', line: 'sync.row.quota', vars: {}, nodeId: null, navigate: null, retry: false, download: false, billing: true },
    ]);
    expect(attention(clone(states['limits-near-cap']))).toEqual([
      { id: 'limits:near_cap', kind: 'near_cap', line: 'sync.row.nearCap', vars: {}, nodeId: null, navigate: null, retry: false, download: false, billing: true },
    ]);
    expect(attention(clone(states['synced']))).toEqual([]);
  });

  it('retry rides held_rewrite, the wait-behinds, unplaced, and failed_apply', () => {
    const s = clone(states['synced']);
    s.book!.key_notices = [key('held_rewrite', 'A'), key('claim_waits_held', 'B'), key('deferred', 'C'), key('failed_apply', 'D'), key('unsafe_name', 'E')];
    expect(attention(s).map((r) => [r.kind, r.retry])).toEqual([
      ['held_rewrite', true],
      ['claim_waits_held', true],
      ['deferred', true],
      ['failed_apply', true],
      ['unsafe_name', false],
    ]);
  });

  it('the repaired file toasts once per standing, never as a row', () => {
    const s = clone(states['synced']);
    s.book!.key_notices = [key('repaired_from_vault', 'Fixed', null, 'toast')];
    expect(attention(s)).toEqual([]);
    expect(toastNotices(s.book!)).toEqual([{ key: 'repaired_from_vault:Fixed', line: 'sync.row.repairedToast', vars: { file: 'Fixed' } }]);
    expect(toastNotices(null)).toEqual([]);
  });
});

describe('History waits', () => {
  it.each([
    ['reading', false, 'syncing', 'sync.pill.syncing', 'sync.pill.syncing', 'busy'],
    ['reading', true, 'provisional', 'sync.pill.syncing', 'sync.history.provisional', 'busy'],
    ['damaged', false, 'historyDamaged', 'sync.history.damagedPill', 'sync.history.damaged', 'warn'],
    ['damaged', true, 'historyDamaged', 'sync.history.damagedPill', 'sync.history.damaged', 'warn'],
    ['needs_update', true, 'historyUpdate', 'sync.stop.noResendPill', 'sync.row.needsUpdate', 'bad'],
    ['capacity', true, 'historyCapacity', 'sync.stop.paused410Pill', 'sync.row.historyEvidenceCapacity', 'bad'],
  ] as const)('%s with provisional=%s shows %s on cold and warm devices', (history_wait, provisional, kind, text, desc, tone) => {
    for (const last_settled of [null, NOW - 120_000]) {
      const s = clone(states.synced);
      s.book = { ...s.book!, history_wait, provisional, last_settled };
      const pill = pillState(s, NOW, null);
      expect(pill.kind).toBe(kind);
      expect(pillKeys(pill).text).toBe(text);
      expect(pillKeys(pill).desc).toBe(desc);
      expect(pillTone(pill)).toBe(tone);
      expect(stops(s)).toEqual([]);
    }
  });

  it.each([
    ['offline', 'offline'],
    ['limits-day', 'dayBudget'],
    ['persist-full', 'stateError'],
    ['keys-store', 'keys'],
    ['stop-410', 'paused410'],
    ['stop-426', 'update'],
    ['pause-no_resend', 'noResend'],
  ])('%s keeps priority over a vault History wait', (fixture, expected) => {
    const s = clone(states[fixture]);
    s.book = { ...s.book!, history_wait: 'damaged', provisional: true };
    expect(pillState(s, NOW, null).kind).toBe(expected);
  });

  it('clock_exhausted and thinning take priority over damaged History warning', () => {
    const exhausted = clone(states.synced);
    exhausted.book = { ...exhausted.book!, history_wait: 'damaged', write_stop: 'clock_exhausted' };
    expect(pillState(exhausted, NOW, null).kind).toBe('clockExhausted');

    const thinning = clone(states.synced);
    thinning.book = { ...thinning.book!, history_wait: 'damaged', thinning_until: NOW + 60_000 };
    expect(pillState(thinning, NOW, null).kind).toBe('thinning');
  });

  it('shows both damaged and provisional rows, hiding only history_wait rows under a wait', () => {
    const s = clone(states.synced);
    const book = s.book!;
    book.history_wait = 'damaged';
    book.provisional = true;
    book.round_notices = [{ kind: 'history_evidence_capacity', home: 'row', text: '' }];
    book.key_notices = [
      { kind: 'history_wait', home: 'row', name: 'Wait', node_id: 'file-wait' },
      { kind: 'deferred', home: 'row', name: 'One', node_id: 'file-one' },
      { kind: 'older_copy', home: 'row', name: 'Old', node_id: 'file-old' },
      { kind: 'unplaced', home: 'row', name: 'Two', node_id: 'file-two' },
    ];
    expect(attention(s).map((row) => [row.kind, row.line])).toEqual([
      ['deferred', 'sync.row.unplaced'],
      ['older_copy', 'sync.row.olderCopy'],
      ['unplaced', 'sync.row.unplaced'],
      ['history_evidence_capacity', 'sync.row.historyEvidenceCapacity'],
      ['history_damaged', 'sync.history.damaged'],
      ['history_provisional', 'sync.history.provisional'],
    ]);
    book.history_wait = null;
    expect(attention(s).map((row) => [row.kind, row.line])).toEqual([
      ['history_wait', 'sync.row.unplaced'],
      ['deferred', 'sync.row.unplaced'],
      ['older_copy', 'sync.row.olderCopy'],
      ['unplaced', 'sync.row.unplaced'],
      ['history_evidence_capacity', 'sync.row.historyEvidenceCapacity'],
    ]);
  });

  it('offers the existing download action when History requires a newer Kalem', () => {
    const s = clone(states.synced);
    s.book = { ...s.book!, history_wait: 'needs_update', provisional: false };
    expect(attention(s)).toMatchObject([{ line: 'sync.row.needsUpdate', download: true }]);
    expect(stops(s)).toEqual([]);
  });

  it('the clock-exhausted pill outranks Synced and Syncing and renders as a stop', () => {
    for (const fixtureName of ['synced', 'syncing'] as const) {
      const s = clone(states[fixtureName]);
      s.book = { ...s.book!, write_stop: 'clock_exhausted' };
      const pill = pillState(s, NOW, OLD);
      expect(pill).toEqual({ kind: 'clockExhausted' });
      expect(pillTone(pill)).toBe('bad');
      expect(pillKeys(pill)).toMatchObject({
        text: 'sync.stop.clockPill',
        desc: 'sync.stop.clockScreen',
      });
      expect(stops(s)).toEqual([{ kind: 'clockExhausted' }]);
    }
  });
});

describe('AskSheet older-copy', () => {
  afterEach(() => cleanup());

  it('renders no default button for older_copy while remote_missing keeps its default', async () => {
    const older = render(AskSheet, {
      props: {
        ask: {
          kind: 'older_copy',
          id: { kind: 'older_copy', key: 'f/aaaaaaaaaaaaaaaaaaaaaaaaaa' },
          question: 1,
          name: 'Chapter 1',
          present: false,
        },
        busy: false,
        line: '',
        answer: () => {},
        dismiss: () => {},
        returnFocus: () => {},
      },
    });
    await tick();
    const olderSheet = document.querySelector('[data-testid="sync-older-copy-sheet"]')!;
    expect(olderSheet).not.toBeNull();
    expect(olderSheet.querySelector('[data-safe-choice]')).toBeNull();
    const uploadOlder = olderSheet.querySelector('[data-testid="sync-choice-upload_older"]')!;
    const dismissOlder = olderSheet.querySelector('[data-testid="sync-choice-dismiss"]')!;
    expect(uploadOlder).not.toBeNull();
    expect(dismissOlder).not.toBeNull();
    expect(uploadOlder.classList.contains('btn-action')).toBe(false);
    expect(dismissOlder.classList.contains('btn-action')).toBe(false);
    expect(document.activeElement).not.toBe(uploadOlder);
    older.unmount();

    const missing = render(AskSheet, {
      props: {
        ask: {
          kind: 'remote_missing',
          id: { kind: 'remote_missing', key: 'f/aaaaaaaaaaaaaaaaaaaaaaaaaa' },
          question: 2,
          name: 'Chapter 1',
        },
        busy: false,
        line: '',
        answer: () => {},
        dismiss: () => {},
        returnFocus: () => {},
      },
    });
    await tick();
    const missingSheet = document.querySelector('[data-testid="sync-remote-missing-sheet"]')!;
    expect(missingSheet.querySelector('[data-safe-choice]')).toBe(
      missingSheet.querySelector('[data-testid="sync-choice-reupload"]'),
    );
    missing.unmount();
  });
});
