import { describe, expect, it } from 'vitest';
import type { SyncSnapshot } from '../lib/ipc/types/SyncSnapshot';
import stateFixtures from './sync-state-fixtures.json';

const NAMES = [
  'synced',
  'syncing',
  'offline',
  'keys-signed_out',
  'keys-other_account',
  'keys-store',
  'window-off',
  'persist-full',
  'limits-day',
  'limits-quota',
  'limits-near-cap',
  'stop-401',
  'stop-401-deleted',
  'stop-402',
  'stop-426',
  'stop-held',
  'stop-410',
  'pause-no_resend',
  'notice-broken-local',
  'ask-bulk',
  'ask-bulk-reopened-nameless',
  'ask-discovery-then-first',
  'ask-different-book',
  'ask-different-book-reopened',
  'ask-different-book-sealed',
  'ask-first-covered',
  'ask-first-history-off',
  'ask-first-oversize',
  'ask-first-unverified',
  'ask-missing-named',
  'ask-missing-nameless',
] as const;

type Name = (typeof NAMES)[number];

const FIXTURE_CLOCK = 1_800_000_000_000;

function loadFixtures(): Record<Name, SyncSnapshot> {
  return stateFixtures as Record<Name, SyncSnapshot>;
}

const SNAPSHOT_KEYS = [
  'account',
  'answer_done',
  'ask',
  'book',
  'bound',
  'deleted_on',
  'enable',
  'enable_done',
  'fetch',
  'fetch_done',
  'keychain_ok',
  'limits_now',
  'notice_code',
  'offline',
  'run',
  'stop',
  'worker_session',
].sort();

describe('state fixtures', () => {
  it('holds exactly the named states, each shaped as a snapshot', () => {
    const fixtures = loadFixtures();
    expect(Object.keys(fixtures).sort()).toEqual([...NAMES].sort());
    for (const name of NAMES) {
      expect(Object.keys(fixtures[name]).sort(), name).toEqual(SNAPSHOT_KEYS);
      expect(typeof fixtures[name].offline, name).toBe('boolean');
      expect(typeof fixtures[name].bound, name).toBe('boolean');
      expect(fixtures[name].enable_done, name).toBe(name === 'ask-discovery-then-first' ? 1 : 0);
      expect(fixtures[name].fetch_done, name).toBe(0);
      expect(typeof fixtures[name].keychain_ok, name).toBe('boolean');
    }
  });

  it('reports wrong-book links through the same pause with no numbered question', () => {
    const fixtures = loadFixtures();
    for (const name of ['ask-different-book', 'ask-different-book-reopened', 'ask-different-book-sealed'] as const) {
      expect(fixtures[name]).toMatchObject({
        ask: null,
        bound: name === 'ask-different-book',
        book: { pause: { kind: 'different_book' } },
      });
    }
  });

  it('shows what each state claims', () => {
    const f = loadFixtures();
    expect(f['synced'].book?.keys).toBe('ok');
    expect(f['synced'].book?.stage).toBe('idle');
    expect(f['syncing'].book?.stage).toBe('execute');
    expect(f['syncing'].book?.last_settled).toBeNull();
    expect(f['offline'].offline).toBe(true);
    expect(f['keys-signed_out'].book?.keys_wait).toBe('signed_out');
    expect(f['keys-other_account'].book?.keys_wait).toBe('other_account');
    expect(f['keys-store'].book?.keys_wait).toBe('store');
    expect(f['window-off'].run).toEqual({ kind: 'off', reason: 'other_window' });
    expect(f['window-off'].bound).toBe(true);
    expect(f['window-off'].book).toBeNull();
    expect(f['persist-full'].book?.state_not_saved).toBe(true);
    expect(f['persist-full'].book?.state_error).toBe('disk_full');
    expect(f['limits-day'].limits_now?.day_paused_until).toBe(1800057600000);
    expect(f['limits-day'].limits_now?.quota).toBe(false);
    expect(f['limits-quota'].limits_now?.quota).toBe(true);
    expect(f['limits-quota'].limits_now?.near_cap).toBe(false);
    expect(f['limits-near-cap'].limits_now?.near_cap).toBe(true);
    expect(f['limits-near-cap'].limits_now?.quota).toBe(false);
    expect(f['stop-401'].stop).toBe('unauthorized');
    expect(f['stop-401'].deleted_on).toBeNull();
    expect(f['stop-401-deleted'].stop).toBe('unauthorized');
    expect(f['stop-401-deleted'].deleted_on).toBe(1799913600000);
    expect(f['stop-402'].stop).toBe('read_only');
    expect(f['stop-426'].stop).toBe('client_too_old');
    expect(f['stop-held'].stop).toBe('held');
    expect(f['stop-402'].account?.view?.state).toBe('read_only');
    expect(f['stop-402'].account?.view?.checkout).toBe(true);
    expect(f['stop-held'].account?.view?.state).toBe('read_only');
    expect(f['stop-held'].account?.view?.notice?.code).toEqual({ kind: 'held' });
    expect(f['stop-426'].account?.view?.state).toBe('trial');
    expect(f['stop-402'].account?.view?.delete_on ?? 0).toBeGreaterThan(FIXTURE_CLOCK);
    expect(f['stop-402'].account?.view?.delete_on ?? 0).toBeGreaterThan(
      f['stop-402'].account?.view?.paid_until ?? 0,
    );
    expect(f['stop-402'].account?.view?.paid_until ?? 0).toBeLessThan(FIXTURE_CLOCK);
    expect(f['stop-held'].account?.view?.delete_on ?? 0).toBeGreaterThan(FIXTURE_CLOCK);
    expect(f['stop-410'].stop).toBeNull();
    expect(f['stop-410'].book?.paused_410).toBe(true);
    expect(f['pause-no_resend'].book?.pause).toMatchObject({ kind: 'no_resend', status: 400 });
    const broken = f['notice-broken-local'].book?.key_notices.find((n) => n.kind === 'broken_local');
    expect(broken?.node_id).toBeTruthy();
    expect(broken?.node_id).not.toContain('manuscript');
    expect(broken?.node_id).not.toContain('Perjalanan');
    expect(broken?.name).toBe('Perjalanan');
    expect(f['ask-bulk'].ask).toMatchObject({ kind: 'bulk_delete', n: 6 });
    expect(
      ((f['ask-bulk'].ask as { titles?: string[] })?.titles ?? []).slice().sort(),
    ).toEqual(
      ['Rooftop 3', 'Rooftop 4', 'Rooftop 5', 'Rooftop 6', 'Rooftop 7', 'Rooftop 8'].sort(),
    );
    expect(f['ask-bulk-reopened-nameless'].ask).toMatchObject({ kind: 'bulk_delete', n: 6, titles: [] });
    expect(f['ask-discovery-then-first']).toMatchObject({
      ask: { kind: 'first_sync', question: 2 },
      answer_done: { question: 1, submission: 1, result: 'accepted' },
    });
    expect(f['ask-first-covered'].ask).toMatchObject({ cover: { kind: 'verified' } });
    expect(f['ask-first-history-off'].ask).toMatchObject({ cover: { kind: 'history_off' } });
    expect(f['ask-first-oversize'].ask).toMatchObject({ cover: { kind: 'oversize', n: 1 } });
    expect(f['ask-first-unverified'].ask).toMatchObject({ cover: { kind: 'unverified' }, covered: false });
    expect(f['ask-missing-named'].ask).toMatchObject({ kind: 'remote_missing', name: 'Perjalanan' });
    expect(f['ask-missing-nameless'].ask).toMatchObject({ kind: 'remote_missing', name: null });
  });
});
